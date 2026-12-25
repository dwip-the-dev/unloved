//! `MTLLibrary`, `MTLFunction`, `MTLRenderPipelineState`, sampler and depth
//! stencil state objects.

use std::collections::HashMap;
use std::ptr;

use unloved_objc::{register_native_class, Id, ObjcObject, Sel};

use crate::descriptors::{
    snapshot_vertex_descriptor, vertex_layout0_stride, VertexAttributeState, VertexLayoutState,
    PIPELINE_ATTACHMENTS, PIPELINE_DESCRIPTORS,
};
use crate::raster::BlendMode;
use crate::store::Store;
use crate::{alloc_instance_of, cfstring_ref, cfstring_to_string};

#[derive(Clone, Debug, Default)]
#[allow(dead_code)]
pub(crate) struct LibraryState {
    pub(crate) source: String,
    pub(crate) functions: HashMap<String, usize>,
    pub(crate) label: String,
}

#[derive(Clone, Debug, Default)]
#[allow(dead_code)]
pub(crate) struct FunctionState {
    pub(crate) name: String,
    pub(crate) library: usize,
}

/// Shader kind derived directly from the pipeline's Metal Shading Language source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FragmentKind {
    SolidVertexColor,
    CircleEdge,
    AlphaMaskTexture,
    ColorTexture,
    ColorTextureBlend,
    /// Skia shadow/blur geometry (`GrShadowGeoShader` / `GrRRectBlurEffect`)
    /// where vertex color carries the shadow RGBA and alpha.
    ShadowTexture,
}

/// Byte offsets of Skia-style fields inside the `buffer(0)` uniform struct.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct UniformLayout {
    pub(crate) has_rt_adjust: bool,
    pub(crate) atlas_inv_offset: Option<usize>,
    pub(crate) umatrix_offset: Option<usize>,
    pub(crate) ucolor_offset: Option<usize>,
    pub(crate) ublend_offset: Option<usize>,
    pub(crate) inner_rect_offset: Option<usize>,
    pub(crate) radius_plus_half_offset: Option<usize>,
    pub(crate) rt_flip_offset: Option<usize>,
}

/// Color attachment blending configuration snapshotted from Metal.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BlendState {
    pub(crate) enabled: bool,
    pub(crate) src_rgb: usize,
    pub(crate) dst_rgb: usize,
    pub(crate) src_alpha: usize,
    pub(crate) dst_alpha: usize,
}

impl Default for BlendState {
    fn default() -> Self {
        Self {
            enabled: false,
            src_rgb: 1, // MTLBlendFactorOne
            dst_rgb: 0, // MTLBlendFactorZero
            src_alpha: 1,
            dst_alpha: 0,
        }
    }
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub(crate) struct PipelineState {
    /// Byte stride between vertices in buffer 0 (from `MTLVertexDescriptor`).
    pub(crate) vertex_stride: usize,
    pub(crate) vertex_attributes: Vec<VertexAttributeState>,
    pub(crate) vertex_layouts: Vec<VertexLayoutState>,
    pub(crate) blend: BlendMode,
    pub(crate) blend_state: BlendState,
    pub(crate) fragment_kind: FragmentKind,
    pub(crate) uniforms: UniformLayout,
    pub(crate) vertex_uniforms: UniformLayout,
    pub(crate) fragment_uniforms: UniformLayout,
    pub(crate) has_rt_adjust: bool,
    pub(crate) atlas_inv_offset: Option<usize>,
    /// True when vertex attribute 1 carries texture/local coordinates instead of color.
    pub(crate) attr1_is_uv: bool,
    /// True when `ColorTexture` multiplies sampled RGBA by interpolated vertex color.
    pub(crate) color_tex_mul_vertex: bool,
    /// True when `ColorTextureBlend` multiplies sampled RGBA by vertex alpha before blending.
    pub(crate) color_blend_mul_alpha: bool,
    /// True when fragment shader evaluates Skia `vinShadowParams_S0` against a 1D LUT.
    pub(crate) is_shadow_lut: bool,
    pub(crate) vertex_function: String,
    pub(crate) fragment_function: String,
    pub(crate) vertex_source: String,
    pub(crate) fragment_source: String,
    pub(crate) label: String,
}

impl Default for PipelineState {
    fn default() -> Self {
        Self {
            vertex_stride: 16,
            vertex_attributes: Vec::new(),
            vertex_layouts: Vec::new(),
            blend: BlendMode::Replace,
            blend_state: BlendState::default(),
            fragment_kind: FragmentKind::SolidVertexColor,
            uniforms: UniformLayout::default(),
            vertex_uniforms: UniformLayout::default(),
            fragment_uniforms: UniformLayout::default(),
            has_rt_adjust: false,
            atlas_inv_offset: None,
            attr1_is_uv: false,
            color_tex_mul_vertex: false,
            color_blend_mul_alpha: false,
            is_shadow_lut: false,
            vertex_function: String::new(),
            fragment_function: String::new(),
            vertex_source: String::new(),
            fragment_source: String::new(),
            label: String::new(),
        }
    }
}

fn classify_fragment_source(src: &str) -> FragmentKind {
    if src.contains("inCircleEdge") || src.contains("vinCircleEdge") {
        FragmentKind::CircleEdge
    } else if src.contains("uTextureSampler") {
        // Skia emits `.xxxx` on single-channel alpha mask / glyph atlas samples.
        if src.contains(").xxxx") || src.contains(").rrrr") || src.contains(").aaaa") {
            FragmentKind::AlphaMaskTexture
        } else if src.contains("ublend_S1") {
            FragmentKind::ColorTextureBlend
        } else {
            FragmentKind::ColorTexture
        }
    } else {
        FragmentKind::SolidVertexColor
    }
}

fn detect_uniform_layout(vert_src: &str) -> UniformLayout {
    let mut layout = UniformLayout::default();
    let Some(start) = vert_src.find("struct uniformBuffer {") else {
        return layout;
    };
    let rest = &vert_src[start + "struct uniformBuffer {".len()..];
    let Some(end) = rest.find("};") else {
        return layout;
    };
    let body = &rest[..end];
    let mut offset = 0usize;
    for raw in body.lines() {
        let line = raw.trim().trim_end_matches(';').trim();
        if line.is_empty() {
            continue;
        }
        let (align, size) = if line.starts_with("float4x4 ") {
            (16, 64)
        } else if line.starts_with("float4 ") {
            (16, 16)
        } else if line.starts_with("float3x3 ") {
            (16, 48)
        } else if line.starts_with("float3 ") {
            (16, 16)
        } else if line.starts_with("float2x2 ") {
            (8, 16)
        } else if line.starts_with("float2 ") {
            (8, 8)
        } else if line.starts_with("float ")
            || line.starts_with("int ")
            || line.starts_with("uint ")
        {
            (4, 4)
        } else if line.starts_with("half4 ") {
            (8, 8)
        } else if line.starts_with("half3x3 ") {
            (8, 24)
        } else if line.starts_with("half3 ") {
            (8, 8)
        } else if line.starts_with("half2 ") {
            (4, 4)
        } else if line.starts_with("half ") {
            (2, 2)
        } else if line.starts_with("bool ") {
            (1, 1)
        } else if line.starts_with("char ") {
            if let (Some(lb), Some(rb)) = (line.find('['), line.find(']')) {
                let n = line[lb + 1..rb].parse::<usize>().unwrap_or(0);
                (1, n)
            } else {
                (1, 1)
            }
        } else {
            continue;
        };
        if align > 1 {
            offset = (offset + align - 1) & !(align - 1);
        }
        if line.contains("sk_RTAdjust") {
            layout.has_rt_adjust = true;
        } else if line.contains("uAtlasSizeInv") {
            layout.atlas_inv_offset = Some(offset);
        } else if line.contains("umatrix_") {
            layout.umatrix_offset = Some(offset);
        } else if line.contains("ucolor_") {
            layout.ucolor_offset = Some(offset);
        } else if line.contains("ublend_") {
            layout.ublend_offset = Some(offset);
        } else if line.contains("uinnerRect_") {
            layout.inner_rect_offset = Some(offset);
        } else if line.contains("uradiusPlusHalf_") {
            layout.radius_plus_half_offset = Some(offset);
        } else if line.contains("u_skRTFlip") {
            layout.rt_flip_offset = Some(offset);
        }
        offset += size;
    }
    layout
}

pub(crate) static LIBRARIES: Store<LibraryState> = Store::new();
pub(crate) static FUNCTIONS: Store<FunctionState> = Store::new();
pub(crate) static PIPELINES: Store<PipelineState> = Store::new();

pub(crate) fn function_name(func: Id) -> String {
    FUNCTIONS.with(func, |f| f.name.clone()).unwrap_or_default()
}

/// Creates an `MTLLibrary` from source code (the source is retained for
/// diagnostics only: shaders are executed by the CPU rasterizer).
pub(crate) fn create_library(source: &str) -> Id {
    let lib = alloc_instance_of("MTLLibrary");
    LIBRARIES.insert(
        lib,
        LibraryState {
            source: source.to_string(),
            functions: HashMap::new(),
            label: String::new(),
        },
    );
    lib
}

extern "C" fn library_new_function(this: Id, _cmd: Sel, name: Id) -> Id {
    let name = cfstring_to_string(name);
    if let Some(existing) = LIBRARIES
        .with(this, |l| l.functions.get(&name).copied())
        .flatten()
    {
        return existing as Id;
    }
    let func = alloc_instance_of("MTLFunction");
    FUNCTIONS.insert(
        func,
        FunctionState {
            name: name.clone(),
            library: this as usize,
        },
    );
    LIBRARIES.with_or_default(this, |l| {
        l.functions.insert(name, func as usize);
    });
    func
}

extern "C" fn library_function_names(this: Id, _cmd: Sel) -> Id {
    let names: Vec<Id> = LIBRARIES
        .with(this, |l| {
            l.functions.keys().map(|k| cfstring_ref(k)).collect()
        })
        .unwrap_or_default();
    let ptrs: Vec<*const std::ffi::c_void> = names.iter().map(|&n| n as *const _).collect();
    unsafe {
        unloved_corefoundation::cf_array_create(
            ptr::null(),
            ptrs.as_ptr(),
            ptrs.len() as isize,
            ptr::null(),
        )
    }
    .cast_mut()
    .cast()
}

extern "C" fn library_label(this: Id, _cmd: Sel) -> Id {
    LIBRARIES
        .with(this, |l| cfstring_ref(&l.label))
        .unwrap_or(ptr::null_mut())
}

extern "C" fn library_set_label(this: Id, _cmd: Sel, label: Id) {
    let text = cfstring_to_string(label);
    LIBRARIES.with_or_default(this, |l| l.label = text);
}

extern "C" fn function_name_getter(this: Id, _cmd: Sel) -> Id {
    let name = FUNCTIONS.with(this, |f| f.name.clone()).unwrap_or_default();
    cfstring_ref(&name)
}

/// Creates a render pipeline state from an `MTLRenderPipelineDescriptor`.
pub(crate) fn create_pipeline_state(descriptor: Id) -> Id {
    let desc = PIPELINE_DESCRIPTORS
        .with(descriptor, Clone::clone)
        .unwrap_or_default();
    let stride = {
        let s = vertex_layout0_stride(desc.vertex_descriptor as Id);
        if s == 0 {
            16
        } else {
            s
        }
    };
    let blend_state = desc
        .color_attachments
        .first()
        .and_then(|&a| {
            PIPELINE_ATTACHMENTS.with(a as Id, |a| BlendState {
                enabled: a.blending_enabled,
                src_rgb: a.source_rgb,
                dst_rgb: a.destination_rgb,
                src_alpha: a.source_alpha,
                dst_alpha: a.destination_alpha,
            })
        })
        .unwrap_or_default();
    let blend = if blend_state.enabled {
        BlendMode::SourceOver
    } else {
        BlendMode::Replace
    };
    let (vertex_attributes, vertex_layouts) =
        snapshot_vertex_descriptor(desc.vertex_descriptor as Id);
    let vertex_source = FUNCTIONS
        .with(desc.vertex_function as Id, |f| f.library)
        .and_then(|lib| LIBRARIES.with(lib as Id, |l| l.source.clone()))
        .unwrap_or_default();
    let fragment_source = FUNCTIONS
        .with(desc.fragment_function as Id, |f| f.library)
        .and_then(|lib| LIBRARIES.with(lib as Id, |l| l.source.clone()))
        .unwrap_or_default();
    let fragment_kind = classify_fragment_source(&fragment_source);
    let vertex_uniforms = detect_uniform_layout(&vertex_source);
    let fragment_uniforms = detect_uniform_layout(&fragment_source);
    let mut uniforms = vertex_uniforms;
    if uniforms.inner_rect_offset.is_none() {
        uniforms.inner_rect_offset = fragment_uniforms.inner_rect_offset;
    }
    if uniforms.radius_plus_half_offset.is_none() {
        uniforms.radius_plus_half_offset = fragment_uniforms.radius_plus_half_offset;
    }
    if uniforms.rt_flip_offset.is_none() {
        uniforms.rt_flip_offset = fragment_uniforms.rt_flip_offset;
    }
    if uniforms.ucolor_offset.is_none() {
        uniforms.ucolor_offset = fragment_uniforms.ucolor_offset;
    }
    if uniforms.ublend_offset.is_none() {
        uniforms.ublend_offset = fragment_uniforms.ublend_offset;
    }
    if uniforms.umatrix_offset.is_none() {
        uniforms.umatrix_offset = fragment_uniforms.umatrix_offset;
    }
    if uniforms.atlas_inv_offset.is_none() {
        uniforms.atlas_inv_offset = fragment_uniforms.atlas_inv_offset;
    }
    let color_tex_mul_vertex = fragment_kind == FragmentKind::ColorTexture
        && fragment_source.contains("* outputColor_S0;");
    let color_blend_mul_alpha = fragment_kind == FragmentKind::ColorTextureBlend
        && fragment_source.contains("* outputColor_S0.w;");
    let is_shadow_lut = fragment_source.contains("vinShadowParams_S0");
    let has_attr2 = vertex_attributes.get(2).is_some_and(|a| a.format != 0);
    let attr2_fmt = vertex_attributes.get(2).map_or(0, |a| a.format);
    let attr1_fmt = vertex_attributes.get(1).map_or(0, |a| a.format);
    let attr1_is_vec2 = matches!(attr1_fmt, 13 | 14 | 25 | 29);
    let attr1_is_uv = !has_attr2
        && attr1_is_vec2
        && matches!(
            fragment_kind,
            FragmentKind::AlphaMaskTexture
                | FragmentKind::ColorTexture
                | FragmentKind::ColorTextureBlend
        );
    // Skia's drop-shadow and rounded-rect blur pipelines sample a 1D/radial
    // shadow LUT using fragment coords or Float3 edge params, carrying the
    // shadow color/opacity in vertex attribute 1 (`uchar4`). Treating them as
    // opaque `ColorTexture` blits paints solid black rectangles and corners.
    let is_shadow_pipeline = is_shadow_lut
        || (fragment_kind == FragmentKind::ColorTexture
            && ((!has_attr2 && !attr1_is_uv) || attr2_fmt == 30));
    let fragment_kind = if is_shadow_pipeline {
        FragmentKind::ShadowTexture
    } else {
        fragment_kind
    };
    let state = PipelineState {
        vertex_stride: stride,
        vertex_attributes,
        vertex_layouts,
        blend,
        blend_state,
        fragment_kind,
        uniforms,
        vertex_uniforms,
        fragment_uniforms,
        has_rt_adjust: uniforms.has_rt_adjust,
        atlas_inv_offset: uniforms.atlas_inv_offset,
        attr1_is_uv,
        color_tex_mul_vertex,
        color_blend_mul_alpha,
        is_shadow_lut,
        vertex_function: function_name(desc.vertex_function as Id),
        fragment_function: function_name(desc.fragment_function as Id),
        vertex_source,
        fragment_source,
        label: desc.label.clone(),
    };
    let pipeline = alloc_instance_of("MTLRenderPipelineState");
    PIPELINES.insert(pipeline, state);
    pipeline
}

extern "C" fn pipeline_label(this: Id, _cmd: Sel) -> Id {
    PIPELINES
        .with(this, |p| cfstring_ref(&p.label))
        .unwrap_or(ptr::null_mut())
}

extern "C" fn pipeline_set_label(this: Id, _cmd: Sel, label: Id) {
    let text = cfstring_to_string(label);
    PIPELINES.with_or_default(this, |p| p.label = text);
}

/// Simple labelled opaque objects (samplers, depth stencil states).
pub(crate) static SAMPLERS: Store<String> = Store::new();
pub(crate) static DEPTH_STENCIL_STATES: Store<String> = Store::new();

extern "C" fn sampler_label(this: Id, _cmd: Sel) -> Id {
    SAMPLERS
        .with(this, |l| cfstring_ref(l))
        .unwrap_or(ptr::null_mut())
}
extern "C" fn sampler_set_label(this: Id, _cmd: Sel, label: Id) {
    let text = cfstring_to_string(label);
    SAMPLERS.insert(this, text);
}
extern "C" fn depth_label(this: Id, _cmd: Sel) -> Id {
    DEPTH_STENCIL_STATES
        .with(this, |l| cfstring_ref(l))
        .unwrap_or(ptr::null_mut())
}
extern "C" fn depth_set_label(this: Id, _cmd: Sel, label: Id) {
    let text = cfstring_to_string(label);
    DEPTH_STENCIL_STATES.insert(this, text);
}

pub(crate) fn register_pipeline_classes() {
    let size = std::mem::size_of::<ObjcObject>();
    register_native_class(
        "MTLLibrary",
        Some("NSObject"),
        size,
        &[
            (
                "newFunctionWithName:",
                library_new_function as *const () as usize,
            ),
            (
                "functionNames",
                library_function_names as *const () as usize,
            ),
            ("label", library_label as *const () as usize),
            ("setLabel:", library_set_label as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "MTLFunction",
        Some("NSObject"),
        size,
        &[("name", function_name_getter as *const () as usize)],
        &[],
    );
    register_native_class(
        "MTLRenderPipelineState",
        Some("NSObject"),
        size,
        &[
            ("label", pipeline_label as *const () as usize),
            ("setLabel:", pipeline_set_label as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "MTLSamplerState",
        Some("NSObject"),
        size,
        &[
            ("label", sampler_label as *const () as usize),
            ("setLabel:", sampler_set_label as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "MTLDepthStencilState",
        Some("NSObject"),
        size,
        &[
            ("label", depth_label as *const () as usize),
            ("setLabel:", depth_set_label as *const () as usize),
        ],
        &[],
    );
}

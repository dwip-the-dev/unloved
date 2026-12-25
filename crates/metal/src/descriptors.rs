//! Metal descriptor objects: textures, vertex layouts, render pipelines and
//! render passes.

use std::ffi::c_void;
use std::ptr;

use unloved_objc::{register_native_class, Id, ObjcObject, Sel};

use crate::image::PIXEL_FORMAT_BGRA8_UNORM;
use crate::resources::TEXTURES;
use crate::store::Store;
use crate::types::MTLClearColor;
use crate::{alloc_instance_of, cfstring_ref, cfstring_to_string};

// ---- MTLTextureDescriptor ----

#[derive(Clone, Debug)]
pub(crate) struct TextureDescriptorState {
    pub(crate) texture_type: usize,
    pub(crate) pixel_format: usize,
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) depth: usize,
    pub(crate) mipmap_level_count: usize,
    pub(crate) sample_count: usize,
    pub(crate) usage: usize,
    pub(crate) storage_mode: usize,
    pub(crate) resource_options: usize,
    pub(crate) array_length: usize,
    pub(crate) label: String,
}

impl Default for TextureDescriptorState {
    fn default() -> Self {
        Self {
            texture_type: 2, // MTLTextureType2D
            pixel_format: PIXEL_FORMAT_BGRA8_UNORM,
            width: 1,
            height: 1,
            depth: 1,
            mipmap_level_count: 1,
            sample_count: 1,
            usage: 0,
            storage_mode: 0,
            resource_options: 0,
            array_length: 1,
            label: String::new(),
        }
    }
}

pub(crate) static TEXTURE_DESCRIPTORS: Store<TextureDescriptorState> = Store::new();

// ---- Vertex descriptor ----

#[derive(Clone, Debug, Default)]
pub(crate) struct VertexLayoutState {
    pub(crate) stride: usize,
    pub(crate) step_function: usize,
    pub(crate) step_rate: usize,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct VertexAttributeState {
    pub(crate) format: usize,
    pub(crate) offset: usize,
    pub(crate) buffer_index: usize,
}

pub(crate) static VERTEX_LAYOUTS: Store<VertexLayoutState> = Store::new();
pub(crate) static VERTEX_ATTRIBUTES: Store<VertexAttributeState> = Store::new();

#[derive(Clone, Debug, Default)]
pub(crate) struct VertexDescriptorState {
    pub(crate) layouts: Vec<usize>,
    pub(crate) attributes: Vec<usize>,
}

pub(crate) static VERTEX_DESCRIPTORS: Store<VertexDescriptorState> = Store::new();

fn ensure_vertex_descriptor(this: Id) -> VertexDescriptorState {
    VERTEX_DESCRIPTORS
        .with(this, Clone::clone)
        .unwrap_or_else(|| {
            let state = VertexDescriptorState {
                layouts: (0..31)
                    .map(|_| alloc_instance_of("MTLVertexBufferLayoutDescriptor") as usize)
                    .collect(),
                attributes: (0..31)
                    .map(|_| alloc_instance_of("MTLVertexAttributeDescriptor") as usize)
                    .collect(),
            };
            VERTEX_DESCRIPTORS.insert(this, state.clone());
            state
        })
}

/// Snapshot of a vertex descriptor's configured attributes and layouts.
pub(crate) fn snapshot_vertex_descriptor(
    descriptor: Id,
) -> (Vec<VertexAttributeState>, Vec<VertexLayoutState>) {
    if descriptor.is_null() {
        return (Vec::new(), Vec::new());
    }
    let Some(state) = VERTEX_DESCRIPTORS.with(descriptor, Clone::clone) else {
        return (Vec::new(), Vec::new());
    };
    let attrs = state
        .attributes
        .iter()
        .map(|&a| {
            VERTEX_ATTRIBUTES
                .with(a as Id, Clone::clone)
                .unwrap_or_default()
        })
        .collect();
    let layouts = state
        .layouts
        .iter()
        .map(|&l| {
            VERTEX_LAYOUTS
                .with(l as Id, Clone::clone)
                .unwrap_or_default()
        })
        .collect();
    (attrs, layouts)
}

/// Reads the stride of vertex layout 0 for a vertex descriptor.
pub(crate) fn vertex_layout0_stride(descriptor: Id) -> usize {
    if descriptor.is_null() {
        return 0;
    }
    let layouts = VERTEX_DESCRIPTORS
        .with(descriptor, |d| d.layouts.clone())
        .unwrap_or_default();
    layouts
        .first()
        .and_then(|&l| VERTEX_LAYOUTS.with(l as Id, |s| s.stride))
        .unwrap_or(0)
}

// ---- Render pipeline descriptor ----

#[derive(Clone, Debug)]
pub(crate) struct PipelineAttachmentState {
    pub(crate) pixel_format: usize,
    pub(crate) blending_enabled: bool,
    pub(crate) source_rgb: usize,
    pub(crate) destination_rgb: usize,
    pub(crate) source_alpha: usize,
    pub(crate) destination_alpha: usize,
    pub(crate) write_mask: usize,
}

impl Default for PipelineAttachmentState {
    fn default() -> Self {
        Self {
            pixel_format: PIXEL_FORMAT_BGRA8_UNORM,
            blending_enabled: false,
            source_rgb: 1,      // MTLBlendFactorOne
            destination_rgb: 0, // MTLBlendFactorZero
            source_alpha: 1,
            destination_alpha: 0,
            write_mask: 0xf,
        }
    }
}

pub(crate) static PIPELINE_ATTACHMENTS: Store<PipelineAttachmentState> = Store::new();

#[derive(Clone, Debug)]
pub(crate) struct PipelineDescriptorState {
    pub(crate) vertex_function: usize,
    pub(crate) fragment_function: usize,
    pub(crate) vertex_descriptor: usize,
    pub(crate) color_attachments: Vec<usize>,
    pub(crate) depth_attachment_pixel_format: usize,
    pub(crate) stencil_attachment_pixel_format: usize,
    pub(crate) sample_count: usize,
    pub(crate) alpha_to_coverage: bool,
    pub(crate) label: String,
}

impl Default for PipelineDescriptorState {
    fn default() -> Self {
        Self {
            vertex_function: 0,
            fragment_function: 0,
            vertex_descriptor: 0,
            color_attachments: Vec::new(),
            depth_attachment_pixel_format: 0,
            stencil_attachment_pixel_format: 0,
            sample_count: 1,
            alpha_to_coverage: false,
            label: String::new(),
        }
    }
}

pub(crate) static PIPELINE_DESCRIPTORS: Store<PipelineDescriptorState> = Store::new();

fn ensure_pipeline_descriptor(this: Id) -> PipelineDescriptorState {
    PIPELINE_DESCRIPTORS
        .with(this, Clone::clone)
        .unwrap_or_else(|| {
            let state = PipelineDescriptorState {
                color_attachments: (0..8)
                    .map(|_| {
                        alloc_instance_of("MTLRenderPipelineColorAttachmentDescriptor") as usize
                    })
                    .collect(),
                ..PipelineDescriptorState::default()
            };
            PIPELINE_DESCRIPTORS.insert(this, state.clone());
            state
        })
}

// ---- Render pass descriptor ----

#[derive(Clone, Debug)]
pub(crate) struct AttachmentState {
    pub(crate) texture: usize,
    pub(crate) level: usize,
    pub(crate) slice: usize,
    pub(crate) resolve_texture: usize,
    pub(crate) resolve_level: usize,
    pub(crate) resolve_slice: usize,
    pub(crate) resolve_depth_plane: usize,
    pub(crate) load_action: usize,
    pub(crate) store_action: usize,
    pub(crate) clear_color: MTLClearColor,
    pub(crate) clear_depth: f64,
}

impl Default for AttachmentState {
    fn default() -> Self {
        Self {
            texture: 0,
            level: 0,
            slice: 0,
            resolve_texture: 0,
            resolve_level: 0,
            resolve_slice: 0,
            resolve_depth_plane: 0,
            load_action: 0,
            store_action: 1, // MTLStoreActionStore
            clear_color: MTLClearColor::default(),
            clear_depth: 1.0,
        }
    }
}

pub(crate) static ATTACHMENTS: Store<AttachmentState> = Store::new();

#[derive(Clone, Debug)]
pub(crate) struct PassDescriptorState {
    pub(crate) color_attachments: Vec<usize>,
    pub(crate) depth_attachment: usize,
    pub(crate) stencil_attachment: usize,
    pub(crate) render_target_width: usize,
    pub(crate) render_target_height: usize,
    pub(crate) render_target_array_length: usize,
}

impl Default for PassDescriptorState {
    fn default() -> Self {
        Self {
            color_attachments: Vec::new(),
            depth_attachment: 0,
            stencil_attachment: 0,
            render_target_width: 0,
            render_target_height: 0,
            render_target_array_length: 1,
        }
    }
}

pub(crate) static PASS_DESCRIPTORS: Store<PassDescriptorState> = Store::new();

fn ensure_pass_descriptor(this: Id) -> PassDescriptorState {
    PASS_DESCRIPTORS
        .with(this, Clone::clone)
        .unwrap_or_else(|| {
            let color_attachments: Vec<usize> = (0..8)
                .map(|_| {
                    let att = alloc_instance_of("MTLRenderPassColorAttachmentDescriptor");
                    ATTACHMENTS.insert(att, AttachmentState::default());
                    att as usize
                })
                .collect();
            let state = PassDescriptorState {
                color_attachments,
                ..PassDescriptorState::default()
            };
            PASS_DESCRIPTORS.insert(this, state.clone());
            state
        })
}

/// Snapshot of a render pass descriptor taken when an encoder is created.
#[derive(Clone, Debug)]
#[allow(dead_code)]
pub(crate) struct PassSnapshot {
    /// `(texture, level, load_action, store_action, clear_color)`.
    pub(crate) color: Vec<(usize, usize, usize, usize, MTLClearColor)>,
    pub(crate) depth: Option<usize>,
    pub(crate) width: usize,
    pub(crate) height: usize,
}

/// Captures the current state of a render pass descriptor for encoding.
pub(crate) fn snapshot_pass(desc: Id) -> PassSnapshot {
    let state = ensure_pass_descriptor(desc);
    let mut color = Vec::new();
    for &att in &state.color_attachments {
        if let Some(a) = ATTACHMENTS.with(att as Id, |a| {
            (
                a.texture,
                a.level,
                a.load_action,
                a.store_action,
                a.clear_color,
            )
        }) {
            if a.0 != 0 {
                color.push(a);
            }
        }
    }
    let depth = ATTACHMENTS
        .with(state.depth_attachment as Id, |a| a.texture)
        .filter(|&t| t != 0);
    let (w, h) = {
        let tw = color
            .first()
            .and_then(|&(tex, ..)| TEXTURES.with(tex as Id, |t| t.image.width))
            .unwrap_or(0);
        let th = color
            .first()
            .and_then(|&(tex, ..)| TEXTURES.with(tex as Id, |t| t.image.height))
            .unwrap_or(0);
        let w = if state.render_target_width > 0 {
            state.render_target_width
        } else {
            tw
        };
        let h = if state.render_target_height > 0 {
            state.render_target_height
        } else {
            th
        };
        (w, h)
    };
    PassSnapshot {
        color,
        depth,
        width: w,
        height: h,
    }
}

// ---- C callbacks ----

extern "C" fn tex_desc_new(this: Id, _cmd: Sel) -> Id {
    TEXTURE_DESCRIPTORS.insert(this, TextureDescriptorState::default());
    this
}

macro_rules! tex_desc_accessors {
    ($get:ident, $set:ident, $field:ident, $ty:ty) => {
        extern "C" fn $get(this: Id, _cmd: Sel) -> $ty {
            TEXTURE_DESCRIPTORS.with_or_default(this, |d| d.$field)
        }
        extern "C" fn $set(this: Id, _cmd: Sel, value: $ty) {
            TEXTURE_DESCRIPTORS.with_or_default(this, |d| d.$field = value);
        }
    };
}

tex_desc_accessors!(td_texture_type, td_set_texture_type, texture_type, usize);
tex_desc_accessors!(td_pixel_format, td_set_pixel_format, pixel_format, usize);
tex_desc_accessors!(td_width, td_set_width, width, usize);
tex_desc_accessors!(td_height, td_set_height, height, usize);
tex_desc_accessors!(td_depth, td_set_depth, depth, usize);
tex_desc_accessors!(td_mipmaps, td_set_mipmaps, mipmap_level_count, usize);
tex_desc_accessors!(td_samples, td_set_samples, sample_count, usize);
tex_desc_accessors!(td_usage, td_set_usage, usage, usize);
tex_desc_accessors!(td_storage_mode, td_set_storage_mode, storage_mode, usize);
tex_desc_accessors!(
    td_resource_options,
    td_set_resource_options,
    resource_options,
    usize
);
tex_desc_accessors!(td_array_length, td_set_array_length, array_length, usize);

extern "C" fn td_label(this: Id, _cmd: Sel) -> Id {
    TEXTURE_DESCRIPTORS.with_or_default(this, |d| cfstring_ref(&d.label))
}

extern "C" fn td_set_label(this: Id, _cmd: Sel, label: Id) {
    let text = cfstring_to_string(label);
    TEXTURE_DESCRIPTORS.with_or_default(this, |d| d.label = text);
}

extern "C" fn vertex_descriptor_layouts(this: Id, _cmd: Sel) -> Id {
    let state = ensure_vertex_descriptor(this);
    let ptrs: Vec<*const c_void> = state.layouts.iter().map(|&l| l as *const c_void).collect();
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

extern "C" fn vertex_descriptor_set_layouts(this: Id, _cmd: Sel, _array: Id) {
    let _ = ensure_vertex_descriptor(this);
}

extern "C" fn vertex_descriptor_attributes(this: Id, _cmd: Sel) -> Id {
    let state = ensure_vertex_descriptor(this);
    let ptrs: Vec<*const c_void> = state
        .attributes
        .iter()
        .map(|&a| a as *const c_void)
        .collect();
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

extern "C" fn vertex_descriptor_set_attributes(this: Id, _cmd: Sel, _array: Id) {
    let _ = ensure_vertex_descriptor(this);
}

extern "C" fn vertex_layout_stride(this: Id, _cmd: Sel) -> usize {
    VERTEX_LAYOUTS.with_or_default(this, |l| l.stride)
}
extern "C" fn vertex_layout_set_stride(this: Id, _cmd: Sel, stride: usize) {
    VERTEX_LAYOUTS.with_or_default(this, |l| l.stride = stride);
}
extern "C" fn vertex_layout_step_function(this: Id, _cmd: Sel) -> usize {
    VERTEX_LAYOUTS.with_or_default(this, |l| l.step_function)
}
extern "C" fn vertex_layout_set_step_function(this: Id, _cmd: Sel, f: usize) {
    VERTEX_LAYOUTS.with_or_default(this, |l| l.step_function = f);
}
extern "C" fn vertex_layout_step_rate(this: Id, _cmd: Sel) -> usize {
    VERTEX_LAYOUTS.with_or_default(this, |l| l.step_rate)
}
extern "C" fn vertex_layout_set_step_rate(this: Id, _cmd: Sel, r: usize) {
    VERTEX_LAYOUTS.with_or_default(this, |l| l.step_rate = r);
}

extern "C" fn vertex_attribute_format(this: Id, _cmd: Sel) -> usize {
    VERTEX_ATTRIBUTES.with_or_default(this, |a| a.format)
}
extern "C" fn vertex_attribute_set_format(this: Id, _cmd: Sel, f: usize) {
    VERTEX_ATTRIBUTES.with_or_default(this, |a| a.format = f);
}
extern "C" fn vertex_attribute_offset(this: Id, _cmd: Sel) -> usize {
    VERTEX_ATTRIBUTES.with_or_default(this, |a| a.offset)
}
extern "C" fn vertex_attribute_set_offset(this: Id, _cmd: Sel, o: usize) {
    VERTEX_ATTRIBUTES.with_or_default(this, |a| a.offset = o);
}
extern "C" fn vertex_attribute_buffer_index(this: Id, _cmd: Sel) -> usize {
    VERTEX_ATTRIBUTES.with_or_default(this, |a| a.buffer_index)
}
extern "C" fn vertex_attribute_set_buffer_index(this: Id, _cmd: Sel, i: usize) {
    VERTEX_ATTRIBUTES.with_or_default(this, |a| a.buffer_index = i);
}

// ---- Render pipeline descriptor ----

extern "C" fn rp_descriptor_new(this: Id, _cmd: Sel) -> Id {
    ensure_pipeline_descriptor(this);
    this
}

extern "C" fn rp_descriptor_color_attachments(this: Id, _cmd: Sel) -> Id {
    let state = ensure_pipeline_descriptor(this);
    let ptrs: Vec<*const c_void> = state
        .color_attachments
        .iter()
        .map(|&a| a as *const c_void)
        .collect();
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

extern "C" fn rp_descriptor_vertex_function(this: Id, _cmd: Sel) -> Id {
    let _ = ensure_pipeline_descriptor(this);
    PIPELINE_DESCRIPTORS.with_or_default(this, |d| d.vertex_function as Id)
}
extern "C" fn rp_descriptor_set_vertex_function(this: Id, _cmd: Sel, func: Id) {
    let _ = ensure_pipeline_descriptor(this);
    PIPELINE_DESCRIPTORS.with_or_default(this, |d| d.vertex_function = func as usize);
}
extern "C" fn rp_descriptor_fragment_function(this: Id, _cmd: Sel) -> Id {
    let _ = ensure_pipeline_descriptor(this);
    PIPELINE_DESCRIPTORS.with_or_default(this, |d| d.fragment_function as Id)
}
extern "C" fn rp_descriptor_set_fragment_function(this: Id, _cmd: Sel, func: Id) {
    let _ = ensure_pipeline_descriptor(this);
    PIPELINE_DESCRIPTORS.with_or_default(this, |d| d.fragment_function = func as usize);
}
extern "C" fn rp_descriptor_set_vertex_descriptor(this: Id, _cmd: Sel, vd: Id) {
    let _ = ensure_pipeline_descriptor(this);
    PIPELINE_DESCRIPTORS.with_or_default(this, |d| d.vertex_descriptor = vd as usize);
}
extern "C" fn rp_descriptor_set_depth_format(this: Id, _cmd: Sel, fmt: usize) {
    let _ = ensure_pipeline_descriptor(this);
    PIPELINE_DESCRIPTORS.with_or_default(this, |d| d.depth_attachment_pixel_format = fmt);
}
extern "C" fn rp_descriptor_set_stencil_format(this: Id, _cmd: Sel, fmt: usize) {
    let _ = ensure_pipeline_descriptor(this);
    PIPELINE_DESCRIPTORS.with_or_default(this, |d| d.stencil_attachment_pixel_format = fmt);
}
extern "C" fn rp_descriptor_stencil_format(this: Id, _cmd: Sel) -> usize {
    let _ = ensure_pipeline_descriptor(this);
    PIPELINE_DESCRIPTORS.with_or_default(this, |d| d.stencil_attachment_pixel_format)
}
extern "C" fn rp_descriptor_sample_count(this: Id, _cmd: Sel) -> usize {
    let _ = ensure_pipeline_descriptor(this);
    PIPELINE_DESCRIPTORS.with_or_default(this, |d| d.sample_count)
}
extern "C" fn rp_descriptor_set_sample_count(this: Id, _cmd: Sel, count: usize) {
    let _ = ensure_pipeline_descriptor(this);
    PIPELINE_DESCRIPTORS.with_or_default(this, |d| d.sample_count = count);
}
extern "C" fn rp_descriptor_set_alpha_to_coverage(this: Id, _cmd: Sel, enabled: bool) {
    let _ = ensure_pipeline_descriptor(this);
    PIPELINE_DESCRIPTORS.with_or_default(this, |d| d.alpha_to_coverage = enabled);
}
extern "C" fn rp_descriptor_set_label(this: Id, _cmd: Sel, label: Id) {
    let _ = ensure_pipeline_descriptor(this);
    let text = cfstring_to_string(label);
    PIPELINE_DESCRIPTORS.with_or_default(this, |d| d.label = text);
}
extern "C" fn rp_descriptor_label(this: Id, _cmd: Sel) -> Id {
    let state = ensure_pipeline_descriptor(this);
    cfstring_ref(&state.label)
}

extern "C" fn rp_attachment_pixel_format(this: Id, _cmd: Sel) -> usize {
    PIPELINE_ATTACHMENTS.with_or_default(this, |a| a.pixel_format)
}
extern "C" fn rp_attachment_set_pixel_format(this: Id, _cmd: Sel, fmt: usize) {
    PIPELINE_ATTACHMENTS.with_or_default(this, |a| a.pixel_format = fmt);
}
extern "C" fn rp_attachment_blending_enabled(this: Id, _cmd: Sel) -> bool {
    PIPELINE_ATTACHMENTS.with_or_default(this, |a| a.blending_enabled)
}
extern "C" fn rp_attachment_set_blending_enabled(this: Id, _cmd: Sel, v: bool) {
    PIPELINE_ATTACHMENTS.with_or_default(this, |a| a.blending_enabled = v);
}
extern "C" fn rp_attachment_source_rgb(this: Id, _cmd: Sel) -> usize {
    PIPELINE_ATTACHMENTS.with_or_default(this, |a| a.source_rgb)
}
extern "C" fn rp_attachment_dest_rgb(this: Id, _cmd: Sel) -> usize {
    PIPELINE_ATTACHMENTS.with_or_default(this, |a| a.destination_rgb)
}
extern "C" fn rp_attachment_source_alpha(this: Id, _cmd: Sel) -> usize {
    PIPELINE_ATTACHMENTS.with_or_default(this, |a| a.source_alpha)
}
extern "C" fn rp_attachment_dest_alpha(this: Id, _cmd: Sel) -> usize {
    PIPELINE_ATTACHMENTS.with_or_default(this, |a| a.destination_alpha)
}
extern "C" fn rp_attachment_blend_op(_this: Id, _cmd: Sel) -> usize {
    0 // MTLBlendOperationAdd
}
extern "C" fn rp_attachment_set_source_rgb(this: Id, _cmd: Sel, v: usize) {
    PIPELINE_ATTACHMENTS.with_or_default(this, |a| a.source_rgb = v);
}
extern "C" fn rp_attachment_set_dest_rgb(this: Id, _cmd: Sel, v: usize) {
    PIPELINE_ATTACHMENTS.with_or_default(this, |a| a.destination_rgb = v);
}
extern "C" fn rp_attachment_set_source_alpha(this: Id, _cmd: Sel, v: usize) {
    PIPELINE_ATTACHMENTS.with_or_default(this, |a| a.source_alpha = v);
}
extern "C" fn rp_attachment_set_dest_alpha(this: Id, _cmd: Sel, v: usize) {
    PIPELINE_ATTACHMENTS.with_or_default(this, |a| a.destination_alpha = v);
}
extern "C" fn rp_attachment_set_write_mask(this: Id, _cmd: Sel, v: usize) {
    PIPELINE_ATTACHMENTS.with_or_default(this, |a| a.write_mask = v);
}
extern "C" fn rp_attachment_set_rgb_op(_this: Id, _cmd: Sel, _v: usize) {}
extern "C" fn rp_attachment_set_alpha_op(_this: Id, _cmd: Sel, _v: usize) {}

// ---- Render pass descriptor methods ----

extern "C" fn pass_new(this: Id, _cmd: Sel) -> Id {
    let _ = ensure_pass_descriptor(this);
    this
}

extern "C" fn pass_color_attachments(this: Id, _cmd: Sel) -> Id {
    let state = ensure_pass_descriptor(this);
    let ptrs: Vec<*const c_void> = state
        .color_attachments
        .iter()
        .map(|&a| a as *const c_void)
        .collect();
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

extern "C" fn pass_set_color_attachments(_this: Id, _cmd: Sel, _array: Id) {}

extern "C" fn pass_depth_attachment(this: Id, _cmd: Sel) -> Id {
    let state = ensure_pass_descriptor(this);
    if state.depth_attachment != 0 {
        return state.depth_attachment as Id;
    }
    let att = alloc_instance_of("MTLRenderPassDepthAttachmentDescriptor");
    ATTACHMENTS.insert(att, AttachmentState::default());
    PASS_DESCRIPTORS.with_or_default(this, |p| p.depth_attachment = att as usize);
    att
}

extern "C" fn pass_stencil_attachment(this: Id, _cmd: Sel) -> Id {
    let state = ensure_pass_descriptor(this);
    if state.stencil_attachment != 0 {
        return state.stencil_attachment as Id;
    }
    let att = alloc_instance_of("MTLRenderPassStencilAttachmentDescriptor");
    ATTACHMENTS.insert(att, AttachmentState::default());
    PASS_DESCRIPTORS.with_or_default(this, |p| p.stencil_attachment = att as usize);
    att
}

extern "C" fn pass_set_depth_attachment(this: Id, _cmd: Sel, att: Id) {
    let _ = ensure_pass_descriptor(this);
    PASS_DESCRIPTORS.with_or_default(this, |p| p.depth_attachment = att as usize);
}
extern "C" fn pass_set_stencil_attachment(this: Id, _cmd: Sel, att: Id) {
    let _ = ensure_pass_descriptor(this);
    PASS_DESCRIPTORS.with_or_default(this, |p| p.stencil_attachment = att as usize);
}
extern "C" fn pass_render_target_width(this: Id, _cmd: Sel) -> usize {
    let state = ensure_pass_descriptor(this);
    state.render_target_width
}
extern "C" fn pass_render_target_height(this: Id, _cmd: Sel) -> usize {
    let state = ensure_pass_descriptor(this);
    state.render_target_height
}
extern "C" fn pass_set_render_target_width(this: Id, _cmd: Sel, w: usize) {
    let _ = ensure_pass_descriptor(this);
    PASS_DESCRIPTORS.with_or_default(this, |p| p.render_target_width = w);
}
extern "C" fn pass_set_render_target_height(this: Id, _cmd: Sel, h: usize) {
    let _ = ensure_pass_descriptor(this);
    PASS_DESCRIPTORS.with_or_default(this, |p| p.render_target_height = h);
}
extern "C" fn pass_set_render_target_array_length(this: Id, _cmd: Sel, l: usize) {
    let _ = ensure_pass_descriptor(this);
    PASS_DESCRIPTORS.with_or_default(this, |p| p.render_target_array_length = l);
}

// ---- Attachment descriptor methods ----

extern "C" fn att_texture(this: Id, _cmd: Sel) -> Id {
    ATTACHMENTS.with_or_default(this, |a| a.texture as Id)
}
extern "C" fn att_set_texture(this: Id, _cmd: Sel, texture: Id) {
    ATTACHMENTS.with_or_default(this, |a| a.texture = texture as usize);
}
extern "C" fn att_level(this: Id, _cmd: Sel) -> usize {
    ATTACHMENTS.with_or_default(this, |a| a.level)
}
extern "C" fn att_set_level(this: Id, _cmd: Sel, v: usize) {
    ATTACHMENTS.with_or_default(this, |a| a.level = v);
}
extern "C" fn att_slice(this: Id, _cmd: Sel) -> usize {
    ATTACHMENTS.with_or_default(this, |a| a.slice)
}
extern "C" fn att_resolve_texture(this: Id, _cmd: Sel) -> Id {
    ATTACHMENTS.with_or_default(this, |a| a.resolve_texture as Id)
}
extern "C" fn att_set_resolve_texture(this: Id, _cmd: Sel, tex: Id) {
    ATTACHMENTS.with_or_default(this, |a| a.resolve_texture = tex as usize);
}
extern "C" fn att_resolve_level(this: Id, _cmd: Sel) -> usize {
    ATTACHMENTS.with_or_default(this, |a| a.resolve_level)
}
extern "C" fn att_set_resolve_level(this: Id, _cmd: Sel, v: usize) {
    ATTACHMENTS.with_or_default(this, |a| a.resolve_level = v);
}
extern "C" fn att_resolve_slice(this: Id, _cmd: Sel) -> usize {
    ATTACHMENTS.with_or_default(this, |a| a.resolve_slice)
}
extern "C" fn att_set_resolve_slice(this: Id, _cmd: Sel, v: usize) {
    ATTACHMENTS.with_or_default(this, |a| a.resolve_slice = v);
}
extern "C" fn att_resolve_depth_plane(this: Id, _cmd: Sel) -> usize {
    ATTACHMENTS.with_or_default(this, |a| a.resolve_depth_plane)
}
extern "C" fn att_set_resolve_depth_plane(this: Id, _cmd: Sel, v: usize) {
    ATTACHMENTS.with_or_default(this, |a| a.resolve_depth_plane = v);
}
extern "C" fn att_set_slice(this: Id, _cmd: Sel, v: usize) {
    ATTACHMENTS.with_or_default(this, |a| a.slice = v);
}
extern "C" fn att_load_action(this: Id, _cmd: Sel) -> usize {
    ATTACHMENTS.with_or_default(this, |a| a.load_action)
}
extern "C" fn att_set_load_action(this: Id, _cmd: Sel, v: usize) {
    ATTACHMENTS.with_or_default(this, |a| a.load_action = v);
}
extern "C" fn att_store_action(this: Id, _cmd: Sel) -> usize {
    ATTACHMENTS.with_or_default(this, |a| a.store_action)
}
extern "C" fn att_set_store_action(this: Id, _cmd: Sel, v: usize) {
    ATTACHMENTS.with_or_default(this, |a| a.store_action = v);
}
extern "C" fn att_clear_color(this: Id, _cmd: Sel) -> MTLClearColor {
    ATTACHMENTS.with_or_default(this, |a| a.clear_color)
}
extern "C" fn att_set_clear_color(this: Id, _cmd: Sel, color: MTLClearColor) {
    ATTACHMENTS.with_or_default(this, |a| a.clear_color = color);
}
extern "C" fn att_clear_depth(this: Id, _cmd: Sel) -> f64 {
    ATTACHMENTS.with_or_default(this, |a| a.clear_depth)
}
extern "C" fn att_set_clear_depth(this: Id, _cmd: Sel, v: f64) {
    ATTACHMENTS.with_or_default(this, |a| a.clear_depth = v);
}
extern "C" fn att_set_clear_stencil(_this: Id, _cmd: Sel, _v: u32) {}

/// Registers every descriptor class with the Objective-C runtime.
pub(crate) fn register_descriptor_classes() {
    let size = std::mem::size_of::<ObjcObject>();
    register_native_class(
        "MTLTextureDescriptor",
        Some("NSObject"),
        size,
        &[
            ("textureType", td_texture_type as *const () as usize),
            ("setTextureType:", td_set_texture_type as *const () as usize),
            ("pixelFormat", td_pixel_format as *const () as usize),
            ("setPixelFormat:", td_set_pixel_format as *const () as usize),
            ("width", td_width as *const () as usize),
            ("setWidth:", td_set_width as *const () as usize),
            ("height", td_height as *const () as usize),
            ("setHeight:", td_set_height as *const () as usize),
            ("depth", td_depth as *const () as usize),
            ("setDepth:", td_set_depth as *const () as usize),
            ("mipmapLevelCount", td_mipmaps as *const () as usize),
            ("setMipmapLevelCount:", td_set_mipmaps as *const () as usize),
            ("sampleCount", td_samples as *const () as usize),
            ("setSampleCount:", td_set_samples as *const () as usize),
            ("usage", td_usage as *const () as usize),
            ("setUsage:", td_set_usage as *const () as usize),
            ("storageMode", td_storage_mode as *const () as usize),
            ("setStorageMode:", td_set_storage_mode as *const () as usize),
            ("resourceOptions", td_resource_options as *const () as usize),
            (
                "setResourceOptions:",
                td_set_resource_options as *const () as usize,
            ),
            ("arrayLength", td_array_length as *const () as usize),
            ("setArrayLength:", td_set_array_length as *const () as usize),
            ("init", tex_desc_new as *const () as usize),
            ("label", td_label as *const () as usize),
            ("setLabel:", td_set_label as *const () as usize),
        ],
        &[(
            "texture2DDescriptorWithPixelFormat:width:height:mipmapped:",
            tex_desc_2d_factory as *const () as usize,
        )],
    );

    register_native_class(
        "MTLVertexDescriptor",
        Some("NSObject"),
        size,
        &[
            ("layouts", vertex_descriptor_layouts as *const () as usize),
            (
                "setLayouts:",
                vertex_descriptor_set_layouts as *const () as usize,
            ),
            (
                "attributes",
                vertex_descriptor_attributes as *const () as usize,
            ),
            (
                "setAttributes:",
                vertex_descriptor_set_attributes as *const () as usize,
            ),
        ],
        &[(
            "vertexDescriptor",
            vertex_descriptor_factory as *const () as usize,
        )],
    );
    register_native_class(
        "MTLVertexBufferLayoutDescriptor",
        Some("NSObject"),
        size,
        &[
            ("stride", vertex_layout_stride as *const () as usize),
            ("setStride:", vertex_layout_set_stride as *const () as usize),
            (
                "stepFunction",
                vertex_layout_step_function as *const () as usize,
            ),
            (
                "setStepFunction:",
                vertex_layout_set_step_function as *const () as usize,
            ),
            ("stepRate", vertex_layout_step_rate as *const () as usize),
            (
                "setStepRate:",
                vertex_layout_set_step_rate as *const () as usize,
            ),
        ],
        &[],
    );
    register_native_class(
        "MTLVertexAttributeDescriptor",
        Some("NSObject"),
        size,
        &[
            ("format", vertex_attribute_format as *const () as usize),
            (
                "setFormat:",
                vertex_attribute_set_format as *const () as usize,
            ),
            ("offset", vertex_attribute_offset as *const () as usize),
            (
                "setOffset:",
                vertex_attribute_set_offset as *const () as usize,
            ),
            (
                "bufferIndex",
                vertex_attribute_buffer_index as *const () as usize,
            ),
            (
                "setBufferIndex:",
                vertex_attribute_set_buffer_index as *const () as usize,
            ),
        ],
        &[],
    );

    register_native_class(
        "MTLRenderPipelineDescriptor",
        Some("NSObject"),
        size,
        &[
            (
                "colorAttachments",
                rp_descriptor_color_attachments as *const () as usize,
            ),
            (
                "vertexFunction",
                rp_descriptor_vertex_function as *const () as usize,
            ),
            (
                "setVertexFunction:",
                rp_descriptor_set_vertex_function as *const () as usize,
            ),
            (
                "fragmentFunction",
                rp_descriptor_fragment_function as *const () as usize,
            ),
            (
                "setFragmentFunction:",
                rp_descriptor_set_fragment_function as *const () as usize,
            ),
            (
                "setVertexDescriptor:",
                rp_descriptor_set_vertex_descriptor as *const () as usize,
            ),
            (
                "setDepthAttachmentPixelFormat:",
                rp_descriptor_set_depth_format as *const () as usize,
            ),
            (
                "stencilAttachmentPixelFormat",
                rp_descriptor_stencil_format as *const () as usize,
            ),
            (
                "setStencilAttachmentPixelFormat:",
                rp_descriptor_set_stencil_format as *const () as usize,
            ),
            (
                "setSampleCount:",
                rp_descriptor_set_sample_count as *const () as usize,
            ),
            (
                "rasterSampleCount",
                rp_descriptor_sample_count as *const () as usize,
            ),
            (
                "setRasterSampleCount:",
                rp_descriptor_set_sample_count as *const () as usize,
            ),
            (
                "setAlphaToCoverageEnabled:",
                rp_descriptor_set_alpha_to_coverage as *const () as usize,
            ),
            ("init", rp_descriptor_new as *const () as usize),
            ("label", rp_descriptor_label as *const () as usize),
            ("setLabel:", rp_descriptor_set_label as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "MTLRenderPipelineColorAttachmentDescriptor",
        Some("NSObject"),
        size,
        &[
            (
                "pixelFormat",
                rp_attachment_pixel_format as *const () as usize,
            ),
            (
                "setPixelFormat:",
                rp_attachment_set_pixel_format as *const () as usize,
            ),
            (
                "blendingEnabled",
                rp_attachment_blending_enabled as *const () as usize,
            ),
            (
                "isBlendingEnabled",
                rp_attachment_blending_enabled as *const () as usize,
            ),
            (
                "setBlendingEnabled:",
                rp_attachment_set_blending_enabled as *const () as usize,
            ),
            (
                "sourceRGBBlendFactor",
                rp_attachment_source_rgb as *const () as usize,
            ),
            (
                "setSourceRGBBlendFactor:",
                rp_attachment_set_source_rgb as *const () as usize,
            ),
            (
                "destinationRGBBlendFactor",
                rp_attachment_dest_rgb as *const () as usize,
            ),
            (
                "setDestinationRGBBlendFactor:",
                rp_attachment_set_dest_rgb as *const () as usize,
            ),
            (
                "sourceAlphaBlendFactor",
                rp_attachment_source_alpha as *const () as usize,
            ),
            (
                "setSourceAlphaBlendFactor:",
                rp_attachment_set_source_alpha as *const () as usize,
            ),
            (
                "destinationAlphaBlendFactor",
                rp_attachment_dest_alpha as *const () as usize,
            ),
            (
                "setDestinationAlphaBlendFactor:",
                rp_attachment_set_dest_alpha as *const () as usize,
            ),
            (
                "rgbBlendOperation",
                rp_attachment_blend_op as *const () as usize,
            ),
            (
                "setRgbBlendOperation:",
                rp_attachment_set_rgb_op as *const () as usize,
            ),
            (
                "alphaBlendOperation",
                rp_attachment_blend_op as *const () as usize,
            ),
            (
                "setAlphaBlendOperation:",
                rp_attachment_set_alpha_op as *const () as usize,
            ),
            (
                "setWriteMask:",
                rp_attachment_set_write_mask as *const () as usize,
            ),
        ],
        &[],
    );

    register_native_class(
        "MTLRenderPassDescriptor",
        Some("NSObject"),
        size,
        &[
            (
                "colorAttachments",
                pass_color_attachments as *const () as usize,
            ),
            (
                "setColorAttachments:",
                pass_set_color_attachments as *const () as usize,
            ),
            (
                "depthAttachment",
                pass_depth_attachment as *const () as usize,
            ),
            (
                "setDepthAttachment:",
                pass_set_depth_attachment as *const () as usize,
            ),
            (
                "stencilAttachment",
                pass_stencil_attachment as *const () as usize,
            ),
            (
                "setStencilAttachment:",
                pass_set_stencil_attachment as *const () as usize,
            ),
            (
                "renderTargetWidth",
                pass_render_target_width as *const () as usize,
            ),
            (
                "setRenderTargetWidth:",
                pass_set_render_target_width as *const () as usize,
            ),
            (
                "renderTargetHeight",
                pass_render_target_height as *const () as usize,
            ),
            (
                "setRenderTargetHeight:",
                pass_set_render_target_height as *const () as usize,
            ),
            (
                "setRenderTargetArrayLength:",
                pass_set_render_target_array_length as *const () as usize,
            ),
            ("init", pass_new as *const () as usize),
        ],
        &[("renderPassDescriptor", pass_factory as *const () as usize)],
    );
    for cls in [
        "MTLRenderPassColorAttachmentDescriptor",
        "MTLRenderPassDepthAttachmentDescriptor",
        "MTLRenderPassStencilAttachmentDescriptor",
    ] {
        register_native_class(
            cls,
            Some("NSObject"),
            size,
            &[
                ("texture", att_texture as *const () as usize),
                ("setTexture:", att_set_texture as *const () as usize),
                ("level", att_level as *const () as usize),
                ("setLevel:", att_set_level as *const () as usize),
                ("slice", att_slice as *const () as usize),
                ("setSlice:", att_set_slice as *const () as usize),
                ("resolveTexture", att_resolve_texture as *const () as usize),
                (
                    "setResolveTexture:",
                    att_set_resolve_texture as *const () as usize,
                ),
                ("resolveLevel", att_resolve_level as *const () as usize),
                (
                    "setResolveLevel:",
                    att_set_resolve_level as *const () as usize,
                ),
                ("resolveSlice", att_resolve_slice as *const () as usize),
                (
                    "setResolveSlice:",
                    att_set_resolve_slice as *const () as usize,
                ),
                (
                    "resolveDepthPlane",
                    att_resolve_depth_plane as *const () as usize,
                ),
                (
                    "setResolveDepthPlane:",
                    att_set_resolve_depth_plane as *const () as usize,
                ),
                ("loadAction", att_load_action as *const () as usize),
                ("setLoadAction:", att_set_load_action as *const () as usize),
                ("storeAction", att_store_action as *const () as usize),
                (
                    "setStoreAction:",
                    att_set_store_action as *const () as usize,
                ),
                ("clearColor", att_clear_color as *const () as usize),
                ("setClearColor:", att_set_clear_color as *const () as usize),
                ("clearDepth", att_clear_depth as *const () as usize),
                ("setClearDepth:", att_set_clear_depth as *const () as usize),
                (
                    "setClearStencil:",
                    att_set_clear_stencil as *const () as usize,
                ),
            ],
            &[],
        );
    }

    extern "C" fn co_noop(_this: Id, _cmd: Sel, _arg: usize) {}
    extern "C" fn co_noop_bool(_this: Id, _cmd: Sel, _arg: bool) {}
    extern "C" fn co_zero(_this: Id, _cmd: Sel) -> usize {
        0
    }
    extern "C" fn co_true(_this: Id, _cmd: Sel) -> bool {
        true
    }
    register_native_class(
        "MTLCompileOptions",
        Some("NSObject"),
        size,
        &[
            ("languageVersion", co_zero as *const () as usize),
            ("setLanguageVersion:", co_noop as *const () as usize),
            ("fastMathEnabled", co_true as *const () as usize),
            ("setFastMathEnabled:", co_noop_bool as *const () as usize),
            ("preprocessorMacros", co_zero as *const () as usize),
            ("setPreprocessorMacros:", co_noop as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "MTLSamplerDescriptor",
        Some("NSObject"),
        size,
        &[
            ("rAddressMode", co_zero as *const () as usize),
            ("setRAddressMode:", co_noop as *const () as usize),
            ("sAddressMode", co_zero as *const () as usize),
            ("setSAddressMode:", co_noop as *const () as usize),
            ("tAddressMode", co_zero as *const () as usize),
            ("setTAddressMode:", co_noop as *const () as usize),
            ("magFilter", co_zero as *const () as usize),
            ("setMagFilter:", co_noop as *const () as usize),
            ("minFilter", co_zero as *const () as usize),
            ("setMinFilter:", co_noop as *const () as usize),
            ("mipFilter", co_zero as *const () as usize),
            ("setMipFilter:", co_noop as *const () as usize),
            ("lodMinClamp", co_zero as *const () as usize),
            ("setLodMinClamp:", co_noop as *const () as usize),
            ("lodMaxClamp", co_zero as *const () as usize),
            ("setLodMaxClamp:", co_noop as *const () as usize),
            ("maxAnisotropy", co_zero as *const () as usize),
            ("setMaxAnisotropy:", co_noop as *const () as usize),
            ("normalizedCoordinates", co_true as *const () as usize),
            (
                "setNormalizedCoordinates:",
                co_noop_bool as *const () as usize,
            ),
            ("compareFunction", co_zero as *const () as usize),
            ("setCompareFunction:", co_noop as *const () as usize),
        ],
        &[],
    );
}

extern "C" fn tex_desc_2d_factory(
    cls: Id,
    _cmd: Sel,
    pixel_format: usize,
    width: usize,
    height: usize,
    _mipmapped: bool,
) -> Id {
    let obj = unloved_objc::objc_alloc_instance(cls.cast());
    TEXTURE_DESCRIPTORS.insert(
        obj,
        TextureDescriptorState {
            pixel_format,
            width,
            height,
            mipmap_level_count: 1,
            ..TextureDescriptorState::default()
        },
    );
    obj
}

extern "C" fn vertex_descriptor_factory(cls: Id, _cmd: Sel) -> Id {
    let obj = unloved_objc::objc_alloc_instance(cls.cast());
    let _ = ensure_vertex_descriptor(obj);
    obj
}

extern "C" fn pass_factory(cls: Id, _cmd: Sel) -> Id {
    let obj = unloved_objc::objc_alloc_instance(cls.cast());
    let _ = ensure_pass_descriptor(obj);
    obj
}

// Keep the unused macro-generated import referenced for the `c_void` helpers.
#[allow(dead_code)]
fn _assert_imports(_: *const c_void) {}

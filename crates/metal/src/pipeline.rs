//! `MTLLibrary`, `MTLFunction`, `MTLRenderPipelineState`, sampler and depth
//! stencil state objects.

use std::collections::HashMap;
use std::ptr;

use unloved_objc::{register_native_class, Id, ObjcObject, Sel};

use crate::descriptors::{
    vertex_layout0_stride, PIPELINE_ATTACHMENTS, PIPELINE_DESCRIPTORS,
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

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub(crate) struct PipelineState {
    /// Byte stride between vertices in buffer 0 (from `MTLVertexDescriptor`).
    pub(crate) vertex_stride: usize,
    pub(crate) blend: BlendMode,
    pub(crate) vertex_function: String,
    pub(crate) fragment_function: String,
    pub(crate) label: String,
}

impl Default for PipelineState {
    fn default() -> Self {
        Self {
            vertex_stride: 16,
            blend: BlendMode::Replace,
            vertex_function: String::new(),
            fragment_function: String::new(),
            label: String::new(),
        }
    }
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
    if let Some(existing) = LIBRARIES.with(this, |l| l.functions.get(&name).copied()).flatten() {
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
        .with(this, |l| l.functions.keys().map(|k| cfstring_ref(k)).collect())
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
    let name = FUNCTIONS
        .with(this, |f| f.name.clone())
        .unwrap_or_default();
    cfstring_ref(&name)
}

/// Creates a render pipeline state from an `MTLRenderPipelineDescriptor`.
pub(crate) fn create_pipeline_state(descriptor: Id) -> Id {
    let desc = PIPELINE_DESCRIPTORS
        .with(descriptor, Clone::clone)
        .unwrap_or_default();
    let stride = {
        let s = vertex_layout0_stride(desc.vertex_descriptor as Id);
        if s == 0 { 16 } else { s }
    };
    let blend = desc
        .color_attachments
        .first()
        .and_then(|&a| PIPELINE_ATTACHMENTS.with(a as Id, |a| a.blending_enabled))
        .map_or(BlendMode::Replace, |enabled| {
            if enabled { BlendMode::SourceOver } else { BlendMode::Replace }
        });
    let state = PipelineState {
        vertex_stride: stride,
        blend,
        vertex_function: function_name(desc.vertex_function as Id),
        fragment_function: function_name(desc.fragment_function as Id),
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
    SAMPLERS.with(this, |l| cfstring_ref(l)).unwrap_or(ptr::null_mut())
}
extern "C" fn sampler_set_label(this: Id, _cmd: Sel, label: Id) {
    let text = cfstring_to_string(label);
    SAMPLERS.insert(this, text);
}
extern "C" fn depth_label(this: Id, _cmd: Sel) -> Id {
    DEPTH_STENCIL_STATES.with(this, |l| cfstring_ref(l)).unwrap_or(ptr::null_mut())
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
            ("newFunctionWithName:", library_new_function as *const () as usize),
            ("functionNames", library_function_names as *const () as usize),
            ("label", library_label as *const () as usize),
            ("setLabel:", library_set_label as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "MTLFunction",
        Some("NSObject"),
        size,
        &[
            ("name", function_name_getter as *const () as usize),
        ],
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
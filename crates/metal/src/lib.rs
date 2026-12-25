//! Apple `Metal.framework`, `IOSurface.framework` and `CoreVideo.framework`
//! compatibility subsystem for Unloved.
//!
//! The implementation is a CPU-backed Metal device: descriptors and resources
//! keep real state, command buffers record render/blit work and execute it on
//! commit through the software rasterizer, and `CAMetalLayer` drawables publish
//! finished frames to the Linux window compositor.
//!
//! Module map:
//! - [`types`]      — geometry / Metal value types
//! - [`store`]      — per-object state registries
//! - [`image`]      — pixel formats and canonical RGBA8 images
//! - [`raster`]     — software triangle rasterizer
//! - [`resources`]  — `MTLTexture`, `MTLBuffer`
//! - [`descriptors`]— texture / vertex / pipeline / render pass descriptors
//! - [`pipeline`]   — libraries, functions, pipeline states
//! - [`encoder`]    — command queues, command buffers, render/blit encoders
//! - [`layer`]      — `CAMetalLayer`, `CAMetalDrawable`
//! - [`surface`]    — `IOSurface`, `CVPixelBuffer`, `CVMetalTextureCache`
//! - [`corevideo`]  — `CVDisplayLink`

#![allow(clippy::not_unsafe_ptr_arg_deref)]

pub mod corevideo;
pub mod descriptors;
pub mod encoder;
pub mod image;
pub mod layer;
pub mod pipeline;
pub mod raster;
pub mod resources;
pub mod store;
pub mod surface;
pub mod types;

use std::collections::HashMap;
use std::ffi::{c_char, c_void, CString};
use std::ptr;
use std::sync::{Mutex, Once, OnceLock};

use thiserror::Error;
use unloved_corefoundation::{cfstring_from_str, CFTypeRef};
use unloved_objc::{objc_alloc_instance, register_native_class, Id, ObjcClass, ObjcObject, Sel};

use crate::descriptors::{TextureDescriptorState, TEXTURE_DESCRIPTORS};
use crate::encoder::{CommandQueueState, COMMAND_QUEUES};
use crate::image::Image;
use crate::pipeline::{create_library, create_pipeline_state, DEPTH_STENCIL_STATES, SAMPLERS};
use crate::resources::{create_buffer, create_buffer_with_bytes, create_texture, TextureState};

// Public surface-surface API kept stable for the AppKit/QuartzCore bridge.
pub use crate::surface::{iosurface_create, iosurface_create_with_size, publish_iosurface};

#[derive(Debug, Error)]
pub enum MetalError {
    #[error("Metal operation is not yet supported: {0}")]
    Unsupported(&'static str),
}

static INIT_METAL: Once = Once::new();

const METAL_CONST_STRINGS: &[&str] = &[
    "kIOSurfaceAllocSize",
    "kIOSurfaceBytesPerElement",
    "kIOSurfaceBytesPerRow",
    "kIOSurfaceColorSpace",
    "kIOSurfaceHeight",
    "kIOSurfacePixelFormat",
    "kIOSurfaceWidth",
    "kCVPixelBufferPixelFormatTypeKey",
    "kCVPixelBufferWidthKey",
    "kCVPixelBufferHeightKey",
    "kCVPixelBufferMetalCompatibilityKey",
    "kCVPixelBufferIOSurfacePropertiesKey",
    "MTLCommandBufferErrorDomain",
    "MTLCommandBufferEncoderInfoErrorKey",
    "MTLLibraryErrorDomain",
];

fn const_table() -> &'static Mutex<HashMap<&'static str, usize>> {
    static TABLE: OnceLock<Mutex<HashMap<&'static str, usize>>> = OnceLock::new();
    TABLE.get_or_init(|| Mutex::new(HashMap::new()))
}

// ---- helpers shared by the API modules ----

/// Returns the Objective-C class registered under `name`.
pub(crate) fn class_named(name: &str) -> *mut ObjcClass {
    let cstr = CString::new(name).unwrap_or_default();
    // SAFETY: `cstr` is a valid NUL-terminated string for the duration of the call.
    unsafe { unloved_objc::objc_get_class(cstr.as_ptr()) }
}

/// Allocates an instance of a registered class.
pub(crate) fn alloc_instance_of(name: &str) -> Id {
    objc_alloc_instance(class_named(name))
}

/// Interns `text` as a CoreFoundation string and returns it as an object.
pub(crate) fn cfstring_ref(text: &str) -> Id {
    cfstring_from_str(text).cast_mut().cast()
}

/// Converts an `NSString` object into a Rust `String` (empty for null).
pub(crate) fn cfstring_to_string(obj: Id) -> String {
    if obj.is_null() {
        return String::new();
    }
    unloved_corefoundation::cfstring_to_rust(obj.cast_const().cast()).unwrap_or_default()
}

// ---- MTLDevice ----

extern "C" fn device_name(_this: Id, _cmd: Sel) -> Id {
    cfstring_ref("Unloved Virtual Metal GPU")
}

/// `maxThreadsPerThreadgroup` returns an `MTLSize` by value.
extern "C" fn device_max_threads(_this: Id, _cmd: Sel) -> types::MTLSize {
    types::MTLSize::new(1024, 1024, 64)
}

extern "C" fn device_supports_family(_this: Id, _cmd: Sel, _family: isize) -> bool {
    true
}

extern "C" fn device_supports_sample_count(_this: Id, _cmd: Sel, count: usize) -> bool {
    count <= 1
}

extern "C" fn device_registry_id(_this: Id, _cmd: Sel) -> u64 {
    1
}

extern "C" fn device_true(_this: Id, _cmd: Sel) -> bool {
    true
}

extern "C" fn device_false(_this: Id, _cmd: Sel) -> bool {
    false
}

fn create_command_queue(device: Id) -> Id {
    let queue = alloc_instance_of("MTLCommandQueue");
    COMMAND_QUEUES.insert(
        queue,
        CommandQueueState {
            device: device as usize,
            label: String::new(),
        },
    );
    queue
}

extern "C" fn device_new_command_queue(this: Id, _cmd: Sel) -> Id {
    create_command_queue(this)
}

extern "C" fn device_new_command_queue_count(this: Id, _cmd: Sel, _count: usize) -> Id {
    create_command_queue(this)
}

extern "C" fn device_new_buffer_with_length(
    _this: Id,
    _cmd: Sel,
    length: usize,
    options: usize,
) -> Id {
    create_buffer(length, options)
}

extern "C" fn device_new_buffer_with_bytes(
    _this: Id,
    _cmd: Sel,
    bytes: *const c_void,
    length: usize,
    options: usize,
) -> Id {
    let data = unsafe { image::bytes_from_ptr(bytes, length.min(256 * 1024 * 1024)) };
    create_buffer_with_bytes(data, options)
}

extern "C" fn device_new_buffer_with_bytes_no_copy(
    this: Id,
    _cmd: Sel,
    bytes: *const c_void,
    length: usize,
    options: usize,
    _deallocator: *mut c_void,
) -> Id {
    device_new_buffer_with_bytes(this, ptr::null_mut(), bytes, length, options)
}

extern "C" fn device_new_texture_with_descriptor(_this: Id, _cmd: Sel, descriptor: Id) -> Id {
    let desc = TEXTURE_DESCRIPTORS
        .with(descriptor, Clone::clone)
        .unwrap_or_default();
    let width = desc.width.max(1);
    let height = desc.height.max(1);
    create_texture(TextureState {
        image: std::sync::Arc::new(Image::new(width, height, desc.pixel_format)),
        usage: desc.usage,
        storage_mode: desc.storage_mode,
        mipmap_levels: desc.mipmap_level_count.max(1),
        sample_count: desc.sample_count.max(1),
        label: desc.label,
        iosurface: 0,
    })
}

extern "C" fn device_new_texture_with_descriptor_options(
    this: Id,
    _cmd: Sel,
    descriptor: Id,
    _options: usize,
) -> Id {
    device_new_texture_with_descriptor(this, ptr::null_mut(), descriptor)
}

extern "C" fn device_new_texture_with_descriptor_iosurface_plane(
    _this: Id,
    _cmd: Sel,
    descriptor: Id,
    iosurface: *mut c_void,
    _plane: usize,
) -> Id {
    let desc = TEXTURE_DESCRIPTORS
        .with(descriptor, Clone::clone)
        .unwrap_or_default();
    let width = desc.width.max(1);
    let height = desc.height.max(1);
    create_texture(TextureState {
        image: std::sync::Arc::new(Image::new(width, height, desc.pixel_format)),
        usage: desc.usage,
        storage_mode: desc.storage_mode,
        mipmap_levels: desc.mipmap_level_count.max(1),
        sample_count: desc.sample_count.max(1),
        label: desc.label,
        iosurface: iosurface as usize,
    })
}

fn clear_out_error(error: *mut Id) {
    if !error.is_null() {
        // SAFETY: caller provided a writable NSError** out pointer.
        unsafe { *error = ptr::null_mut() };
    }
}

extern "C" fn device_new_default_library(_this: Id, _cmd: Sel) -> Id {
    create_library("")
}

extern "C" fn device_new_default_library_with_bundle(
    _this: Id,
    _cmd: Sel,
    _bundle: Id,
    error: *mut Id,
) -> Id {
    clear_out_error(error);
    create_library("")
}

extern "C" fn device_new_library_with_source(
    _this: Id,
    _cmd: Sel,
    source: Id,
    _options: Id,
    error: *mut Id,
) -> Id {
    clear_out_error(error);
    create_library(&cfstring_to_string(source))
}

extern "C" fn device_new_library_with_data(_this: Id, _cmd: Sel, _data: Id, error: *mut Id) -> Id {
    clear_out_error(error);
    create_library("")
}

extern "C" fn device_new_library_with_url(_this: Id, _cmd: Sel, _url: Id, error: *mut Id) -> Id {
    clear_out_error(error);
    create_library("")
}

extern "C" fn device_new_library_with_file(_this: Id, _cmd: Sel, _path: Id, error: *mut Id) -> Id {
    clear_out_error(error);
    create_library("")
}

extern "C" fn device_new_render_pipeline_state(
    _this: Id,
    _cmd: Sel,
    descriptor: Id,
    error: *mut Id,
) -> Id {
    clear_out_error(error);
    create_pipeline_state(descriptor)
}

extern "C" fn device_new_render_pipeline_state_options(
    _this: Id,
    _cmd: Sel,
    descriptor: Id,
    _options: usize,
    reflection: *mut Id,
    error: *mut Id,
) -> Id {
    if !reflection.is_null() {
        // SAFETY: caller provided a writable reflection out pointer.
        unsafe { *reflection = ptr::null_mut() };
    }
    clear_out_error(error);
    create_pipeline_state(descriptor)
}

extern "C" fn device_new_compute_pipeline_state(
    _this: Id,
    _cmd: Sel,
    _function: Id,
    error: *mut Id,
) -> Id {
    clear_out_error(error);
    alloc_instance_of("MTLComputePipelineState")
}

extern "C" fn compute_pipeline_device(_this: Id, _cmd: Sel) -> Id {
    mtl_create_system_default_device()
}

extern "C" fn compute_pipeline_max_threads(_this: Id, _cmd: Sel) -> usize {
    1024
}

extern "C" fn compute_pipeline_execution_width(_this: Id, _cmd: Sel) -> usize {
    32
}

extern "C" fn compute_pipeline_label(_this: Id, _cmd: Sel) -> Id {
    cfstring_ref("")
}

extern "C" fn device_new_depth_stencil_state(_this: Id, _cmd: Sel, _descriptor: Id) -> Id {
    let state = alloc_instance_of("MTLDepthStencilState");
    DEPTH_STENCIL_STATES.insert(state, String::new());
    state
}

extern "C" fn device_new_sampler_state(_this: Id, _cmd: Sel, _descriptor: Id) -> Id {
    let state = alloc_instance_of("MTLSamplerState");
    SAMPLERS.insert(state, String::new());
    state
}

extern "C" fn device_self_id(this: Id, _cmd: Sel) -> Id {
    this
}

// ---- MTLDevice creation ----

/// Creates (or returns the singleton) virtual Metal device.
pub extern "C" fn mtl_create_system_default_device() -> Id {
    ensure_metal_initialized();
    static DEVICE: OnceLock<usize> = OnceLock::new();
    *DEVICE.get_or_init(|| {
        let cls = class_named("MTLDevice");
        objc_alloc_instance(cls) as usize
    }) as Id
}

/// `MTLCopyAllDevices()` — an array containing the virtual device.
pub extern "C" fn mtl_copy_all_devices() -> CFTypeRef {
    let device = mtl_create_system_default_device()
        .cast_const()
        .cast::<c_void>();
    unsafe {
        unloved_corefoundation::cf_array_create(ptr::null(), &raw const device, 1, ptr::null())
    }
}

extern "C" fn capture_manager_shared(cls: Id, _cmd: Sel) -> Id {
    objc_alloc_instance(cls.cast())
}

extern "C" fn noop_void(_this: Id, _cmd: Sel) {}

/// `CVBufferRetain` / `CVPixelBufferRetain` — returns the same handle.
pub(crate) extern "C" fn noop_self_return(ptr: *mut c_void) -> *mut c_void {
    ptr
}

/// Registers every Metal / CoreVideo class and initializes the constant table.
pub fn ensure_metal_initialized() {
    INIT_METAL.call_once(|| {
        {
            let mut table = const_table().lock().unwrap();
            for &name in METAL_CONST_STRINGS {
                let cf = cfstring_from_str(name) as usize;
                // The constant symbol must address a slot holding the CFString
                // pointer, so keep the boxed pointer alive for the process.
                let slot = Box::into_raw(Box::new(cf)) as usize;
                table.insert(name, slot);
            }
        }

        let size = std::mem::size_of::<ObjcObject>();
        register_native_class(
            "MTLDevice",
            Some("NSObject"),
            size,
            &[
                ("name", device_name as *const () as usize),
                ("retain", device_self_id as *const () as usize),
                ("release", noop_void as *const () as usize),
                (
                    "supportsFamily:",
                    device_supports_family as *const () as usize,
                ),
                (
                    "supportsTextureSampleCount:",
                    device_supports_sample_count as *const () as usize,
                ),
                (
                    "maxThreadsPerThreadgroup",
                    device_max_threads as *const () as usize,
                ),
                ("registryID", device_registry_id as *const () as usize),
                ("hasUnifiedMemory", device_true as *const () as usize),
                ("isLowPower", device_false as *const () as usize),
                ("isHeadless", device_false as *const () as usize),
                ("isRemovable", device_false as *const () as usize),
                (
                    "isDepth24Stencil8PixelFormatSupported",
                    device_false as *const () as usize,
                ),
                (
                    "newCommandQueue",
                    device_new_command_queue as *const () as usize,
                ),
                (
                    "newCommandQueueWithMaxCommandBufferCount:",
                    device_new_command_queue_count as *const () as usize,
                ),
                (
                    "newBufferWithLength:options:",
                    device_new_buffer_with_length as *const () as usize,
                ),
                (
                    "newBufferWithBytes:length:options:",
                    device_new_buffer_with_bytes as *const () as usize,
                ),
                (
                    "newBufferWithBytesNoCopy:length:options:deallocator:",
                    device_new_buffer_with_bytes_no_copy as *const () as usize,
                ),
                (
                    "newTextureWithDescriptor:",
                    device_new_texture_with_descriptor as *const () as usize,
                ),
                (
                    "newTextureWithDescriptor:options:",
                    device_new_texture_with_descriptor_options as *const () as usize,
                ),
                (
                    "newTextureWithDescriptor:iosurface:plane:",
                    device_new_texture_with_descriptor_iosurface_plane as *const () as usize,
                ),
                (
                    "newDefaultLibrary",
                    device_new_default_library as *const () as usize,
                ),
                (
                    "newDefaultLibraryWithBundle:error:",
                    device_new_default_library_with_bundle as *const () as usize,
                ),
                (
                    "newLibraryWithSource:options:error:",
                    device_new_library_with_source as *const () as usize,
                ),
                (
                    "newLibraryWithData:error:",
                    device_new_library_with_data as *const () as usize,
                ),
                (
                    "newLibraryWithURL:error:",
                    device_new_library_with_url as *const () as usize,
                ),
                (
                    "newLibraryWithFile:error:",
                    device_new_library_with_file as *const () as usize,
                ),
                (
                    "newRenderPipelineStateWithDescriptor:error:",
                    device_new_render_pipeline_state as *const () as usize,
                ),
                (
                    "newRenderPipelineStateWithDescriptor:options:reflection:error:",
                    device_new_render_pipeline_state_options as *const () as usize,
                ),
                (
                    "newComputePipelineStateWithFunction:error:",
                    device_new_compute_pipeline_state as *const () as usize,
                ),
                (
                    "newDepthStencilStateWithDescriptor:",
                    device_new_depth_stencil_state as *const () as usize,
                ),
                (
                    "newSamplerStateWithDescriptor:",
                    device_new_sampler_state as *const () as usize,
                ),
                ("device", device_self_id as *const () as usize),
            ],
            &[],
        );
        register_native_class(
            "MTLCaptureManager",
            Some("NSObject"),
            size,
            &[("isCapturing", device_false as *const () as usize)],
            &[(
                "sharedCaptureManager",
                capture_manager_shared as *const () as usize,
            )],
        );
        register_native_class(
            "MTLComputePipelineState",
            Some("NSObject"),
            size,
            &[
                ("device", compute_pipeline_device as *const () as usize),
                ("label", compute_pipeline_label as *const () as usize),
                (
                    "maxTotalThreadsPerThreadgroup",
                    compute_pipeline_max_threads as *const () as usize,
                ),
                (
                    "threadExecutionWidth",
                    compute_pipeline_execution_width as *const () as usize,
                ),
            ],
            &[],
        );

        resources::register_resource_classes();
        descriptors::register_descriptor_classes();
        pipeline::register_pipeline_classes();
        encoder::register_encoder_classes();
        layer::register_layer_classes();
    });
}

/// Resolves `Metal.framework`, `IOSurface.framework` and `CoreVideo.framework`
/// symbols by name (without the leading underscore).
#[must_use]
pub fn resolve_metal_symbol(symbol_name: &str) -> Option<usize> {
    ensure_metal_initialized();
    let normalized = symbol_name.strip_prefix('_').unwrap_or(symbol_name);

    if let Some(&slot) = const_table().lock().unwrap().get(normalized) {
        return Some(slot);
    }
    if let Some(addr) = surface::resolve_surface_symbol(normalized) {
        return Some(addr);
    }
    if let Some(addr) = corevideo::resolve_corevideo_symbol(normalized) {
        return Some(addr);
    }
    let addr: usize = match normalized {
        "MTLCreateSystemDefaultDevice" => mtl_create_system_default_device as *const () as usize,
        "MTLCopyAllDevices" => mtl_copy_all_devices as *const () as usize,
        _ => return None,
    };
    let _keep: c_char = 0;
    Some(addr)
}

// Keep the unused descriptors import referenced.
#[allow(dead_code)]
fn _texture_descriptor_default() -> TextureDescriptorState {
    TextureDescriptorState::default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::PIXEL_FORMAT_BGRA8_UNORM;

    #[test]
    fn device_and_iosurface_work() {
        let dev = mtl_create_system_default_device();
        assert!(!dev.is_null());
        let surf = surface::iosurface_create_with_size(128, 64, 4);
        assert_eq!(surface::iosurface_get_width_for_test(surf), 128);
        assert_eq!(surface::iosurface_get_height_for_test(surf), 64);
        assert!(surface::iosurface_base_for_test(surf).is_some());
    }

    #[test]
    fn texture_descriptor_drives_texture_size() {
        ensure_metal_initialized();
        let desc = alloc_instance_of("MTLTextureDescriptor");
        TEXTURE_DESCRIPTORS.insert(
            desc,
            TextureDescriptorState {
                width: 64,
                height: 32,
                pixel_format: PIXEL_FORMAT_BGRA8_UNORM,
                ..TextureDescriptorState::default()
            },
        );
        let tex = device_new_texture_with_descriptor(ptr::null_mut(), ptr::null_mut(), desc);
        assert_eq!(resources::TEXTURES.with(tex, |t| t.image.width), Some(64));
        assert_eq!(resources::TEXTURES.with(tex, |t| t.image.height), Some(32));
        assert_eq!(
            resources::TEXTURES.with(tex, |t| t.image.pixel_format),
            Some(PIXEL_FORMAT_BGRA8_UNORM)
        );
    }
}

//! Apple `Metal.framework`, `MetalPerformanceShaders`, `IOSurface.framework`,
//! and `CoreVideo.framework` compatibility subsystem for Unloved.
//!
//! Provides Objective-C descriptor/resource classes (`MTLTextureDescriptor`,
//! `MTLRenderPipelineDescriptor`, `CAMetalLayer`, `MPSImageBilinearScale`, etc.),
//! CPU-backed `IOSurface` pixel surfaces, `CVPixelBuffer` & `CVDisplayLink`,
//! and explicit `MTLCreateSystemDefaultDevice` diagnostics.

#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, Once, OnceLock};

use thiserror::Error;
use unloved_corefoundation::{cfstring_from_str, CFTypeRef};
use unloved_graphics::Framebuffer;
use unloved_objc::{objc_alloc_instance, register_native_class, Id, ObjcObject, Sel};

#[derive(Debug, Error)]
pub enum MetalError {
    #[error("Metal operation is not yet supported: {0}")]
    Unsupported(&'static str),
}

static INIT_METAL: Once = Once::new();
static NEXT_SURFACE_ID: AtomicU32 = AtomicU32::new(1);

struct IoSurfaceEntry {
    id: u32,
    width: usize,
    height: usize,
    bytes_per_element: usize,
    bytes_per_row: usize,
    pixels: Vec<u8>,
}

struct MetalState {
    default_device: usize,
    surfaces: HashMap<usize, IoSurfaceEntry>,
    consts: HashMap<&'static str, usize>,
}

static METAL_STATE: OnceLock<Mutex<MetalState>> = OnceLock::new();

fn state() -> &'static Mutex<MetalState> {
    METAL_STATE.get_or_init(|| {
        Mutex::new(MetalState {
            default_device: 0,
            surfaces: HashMap::new(),
            consts: HashMap::new(),
        })
    })
}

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

extern "C" fn mtl_noop_void(_this: Id, _cmd: Sel) {}
extern "C" fn mtl_noop_id(_this: Id, _cmd: Sel) -> Id {
    ptr::null_mut()
}
extern "C" fn mtl_device_name(_this: Id, _cmd: Sel) -> Id {
    cfstring_from_str("Unloved Virtual Metal GPU")
        .cast_mut()
        .cast()
}
extern "C" fn mtl_device_max_threads(_this: Id, _cmd: Sel) -> usize {
    1024
}
extern "C" fn mtl_supports_family(_this: Id, _cmd: Sel, _family: isize) -> bool {
    true
}
extern "C" fn mtl_new_command_queue(_this: Id, _cmd: Sel) -> Id {
    let cls = unsafe { unloved_objc::objc_get_class(c"MTLCommandQueue".as_ptr()) };
    objc_alloc_instance(cls)
}
extern "C" fn mtl_new_buffer_with_length(_this: Id, _cmd: Sel, len: usize, _opts: usize) -> Id {
    let cls = unsafe { unloved_objc::objc_get_class(c"MTLBuffer".as_ptr()) };
    let obj = objc_alloc_instance(cls);
    let _ = len;
    obj
}
extern "C" fn mtl_new_texture_with_desc(_this: Id, _cmd: Sel, _desc: Id) -> Id {
    let cls = unsafe { unloved_objc::objc_get_class(c"MTLTexture".as_ptr()) };
    objc_alloc_instance(cls)
}
extern "C" fn mtl_capture_shared(cls: Id, _cmd: Sel) -> Id {
    objc_alloc_instance(cls.cast())
}
extern "C" fn mtl_desc_new(cls: Id, _cmd: Sel) -> Id {
    objc_alloc_instance(cls.cast())
}

/// Ensures Metal, IOSurface, CoreVideo, and `CAMetalLayer` Objective-C classes
/// and string constants are registered.
pub fn ensure_metal_initialized() {
    INIT_METAL.call_once(|| {
        {
            let mut st = state().lock().unwrap();
            for &name in METAL_CONST_STRINGS {
                let cf = cfstring_from_str(name) as usize;
                let slot = Box::into_raw(Box::new(cf)) as usize;
                st.consts.insert(name, slot);
            }
        }

        let obj_sz = std::mem::size_of::<ObjcObject>();
        register_native_class(
            "MTLDevice",
            Some("NSObject"),
            obj_sz,
            &[
                ("name", mtl_device_name as *const () as usize),
                ("supportsFamily:", mtl_supports_family as *const () as usize),
                (
                    "maxThreadsPerThreadgroup",
                    mtl_device_max_threads as *const () as usize,
                ),
                (
                    "newCommandQueue",
                    mtl_new_command_queue as *const () as usize,
                ),
                (
                    "newBufferWithLength:options:",
                    mtl_new_buffer_with_length as *const () as usize,
                ),
                (
                    "newTextureWithDescriptor:",
                    mtl_new_texture_with_desc as *const () as usize,
                ),
            ],
            &[],
        );
        register_native_class(
            "MTLCaptureManager",
            Some("NSObject"),
            obj_sz,
            &[("isCapturing", mtl_noop_void as *const () as usize)],
            &[(
                "sharedCaptureManager",
                mtl_capture_shared as *const () as usize,
            )],
        );

        for cls in [
            "MTLCommandQueue",
            "MTLCommandBuffer",
            "MTLBuffer",
            "MTLTexture",
            "MTLLibrary",
            "CAMetalLayer",
            "MPSImageBilinearScale",
        ] {
            register_native_class(
                cls,
                Some("NSObject"),
                obj_sz,
                &[
                    ("description", mtl_noop_id as *const () as usize),
                    ("commit", mtl_noop_void as *const () as usize),
                    ("presentDrawable:", mtl_noop_void as *const () as usize),
                ],
                &[],
            );
        }

        for desc_cls in [
            "MTLCommandBufferDescriptor",
            "MTLCompileOptions",
            "MTLComputePipelineDescriptor",
            "MTLDepthStencilDescriptor",
            "MTLFunctionConstantValues",
            "MTLRenderPassDescriptor",
            "MTLRenderPipelineColorAttachmentDescriptor",
            "MTLRenderPipelineDescriptor",
            "MTLSamplerDescriptor",
            "MTLStencilDescriptor",
            "MTLTextureDescriptor",
            "MTLVertexDescriptor",
        ] {
            register_native_class(
                desc_cls,
                Some("NSObject"),
                obj_sz,
                &[
                    ("reset", mtl_noop_void as *const () as usize),
                    ("description", mtl_noop_id as *const () as usize),
                ],
                &[
                    ("renderPassDescriptor", mtl_desc_new as *const () as usize),
                    (
                        "texture2DDescriptorWithPixelFormat:width:height:mipmapped:",
                        mtl_desc_new as *const () as usize,
                    ),
                ],
            );
        }

        let dev_cls = unsafe { unloved_objc::objc_get_class(c"MTLDevice".as_ptr()) };
        let dev = objc_alloc_instance(dev_cls);
        state().lock().unwrap().default_device = dev as usize;
    });
}

pub extern "C" fn mtl_create_system_default_device() -> Id {
    ensure_metal_initialized();
    state().lock().unwrap().default_device as Id
}

pub extern "C" fn mtl_copy_all_devices() -> CFTypeRef {
    ensure_metal_initialized();
    let dev = mtl_create_system_default_device()
        .cast_const()
        .cast::<c_void>();
    unsafe { unloved_corefoundation::cf_array_create(ptr::null(), &raw const dev, 1, ptr::null()) }
}

// ---- IOSurface ----

pub extern "C" fn iosurface_create(_properties: CFTypeRef) -> *mut c_void {
    iosurface_create_with_size(64, 64, 4)
}

pub fn iosurface_create_with_size(width: usize, height: usize, bpp: usize) -> *mut c_void {
    ensure_metal_initialized();
    let w = width.max(1);
    let h = height.max(1);
    let bpe = bpp.max(1);
    let bpr = w * bpe;
    let total = bpr * h;
    let id = NEXT_SURFACE_ID.fetch_add(1, Ordering::Relaxed);
    let handle = Box::into_raw(Box::new(Framebuffer::new(w, h))) as usize;
    state().lock().unwrap().surfaces.insert(
        handle,
        IoSurfaceEntry {
            id,
            width: w,
            height: h,
            bytes_per_element: bpe,
            bytes_per_row: bpr,
            pixels: vec![0u8; total],
        },
    );
    handle as *mut c_void
}

pub extern "C" fn iosurface_get_width(surface: *const c_void) -> usize {
    state()
        .lock()
        .ok()
        .and_then(|st| st.surfaces.get(&(surface as usize)).map(|s| s.width))
        .unwrap_or(0)
}

pub extern "C" fn iosurface_get_height(surface: *const c_void) -> usize {
    state()
        .lock()
        .ok()
        .and_then(|st| st.surfaces.get(&(surface as usize)).map(|s| s.height))
        .unwrap_or(0)
}

pub extern "C" fn iosurface_get_bytes_per_row(surface: *const c_void) -> usize {
    state()
        .lock()
        .ok()
        .and_then(|st| {
            st.surfaces
                .get(&(surface as usize))
                .map(|s| s.bytes_per_row)
        })
        .unwrap_or(0)
}

pub extern "C" fn iosurface_get_bytes_per_element(surface: *const c_void) -> usize {
    state()
        .lock()
        .ok()
        .and_then(|st| {
            st.surfaces
                .get(&(surface as usize))
                .map(|s| s.bytes_per_element)
        })
        .unwrap_or(4)
}

pub extern "C" fn iosurface_get_base_address(surface: *mut c_void) -> *mut c_void {
    state()
        .lock()
        .ok()
        .and_then(|mut st| {
            st.surfaces
                .get_mut(&(surface as usize))
                .map(|s| s.pixels.as_mut_ptr().cast())
        })
        .unwrap_or(ptr::null_mut())
}

pub extern "C" fn iosurface_get_id(surface: *const c_void) -> u32 {
    state()
        .lock()
        .ok()
        .and_then(|st| st.surfaces.get(&(surface as usize)).map(|s| s.id))
        .unwrap_or(0)
}

pub extern "C" fn iosurface_lock(_surface: *mut c_void, _opts: u32, _seed: *mut u32) -> c_int {
    0
}

pub extern "C" fn iosurface_unlock(_surface: *mut c_void, _opts: u32, _seed: *mut u32) -> c_int {
    0
}

pub extern "C" fn iosurface_align_property(_prop: *const c_void, value: usize) -> usize {
    value
}

pub extern "C" fn iosurface_is_in_use(_surface: *const c_void) -> bool {
    false
}

pub extern "C" fn iosurface_set_value(
    _surface: *mut c_void,
    _key: *const c_void,
    _val: *const c_void,
) {
}

// ---- CoreVideo CVDisplayLink ----

type DisplayLinkCb = unsafe extern "C" fn(
    display_link: *mut c_void,
    in_now: *const c_void,
    in_output_time: *const c_void,
    flags_in: u64,
    flags_out: *mut u64,
    user_info: *mut c_void,
) -> c_int;

struct DisplayLink {
    running: Arc<AtomicBool>,
    callback: Option<DisplayLinkCb>,
    user_info: usize,
}

/// # Safety
/// `display_link_out` must be writable.
pub unsafe extern "C" fn cv_display_link_create_with_active_cg_displays(
    display_link_out: *mut *mut c_void,
) -> c_int {
    if display_link_out.is_null() {
        return -6661; // kCVReturnInvalidArgument
    }
    let dl = Box::into_raw(Box::new(DisplayLink {
        running: Arc::new(AtomicBool::new(false)),
        callback: None,
        user_info: 0,
    }));
    // SAFETY: Caller passes writable output slot.
    unsafe { *display_link_out = dl.cast() };
    0
}

pub extern "C" fn cv_display_link_set_output_callback(
    dl_ptr: *mut c_void,
    cb: Option<DisplayLinkCb>,
    user_info: *mut c_void,
) -> c_int {
    if dl_ptr.is_null() {
        return -6661;
    }
    // SAFETY: `dl_ptr` allocated by `cv_display_link_create_with_active_cg_displays`.
    let dl = unsafe { &mut *dl_ptr.cast::<DisplayLink>() };
    dl.callback = cb;
    dl.user_info = user_info as usize;
    0
}

pub extern "C" fn cv_display_link_start(dl_ptr: *mut c_void) -> c_int {
    if dl_ptr.is_null() {
        return -6661;
    }
    // SAFETY: Valid `DisplayLink`.
    let dl = unsafe { &mut *dl_ptr.cast::<DisplayLink>() };
    if dl.running.swap(true, Ordering::AcqRel) {
        return 0;
    }
    let running = Arc::clone(&dl.running);
    let cb = dl.callback;
    let user_info = dl.user_info;
    let dl_addr = dl_ptr as usize;
    std::thread::spawn(move || {
        while running.load(Ordering::Acquire) {
            if let Some(f) = cb {
                let mut flags_out = 0u64;
                let dummy_time = [0u64; 8];
                // SAFETY: Guest display-link callback with valid stack timestamps.
                unsafe {
                    f(
                        dl_addr as *mut c_void,
                        dummy_time.as_ptr().cast(),
                        dummy_time.as_ptr().cast(),
                        0,
                        &raw mut flags_out,
                        user_info as *mut c_void,
                    );
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
    });
    0
}

pub extern "C" fn cv_display_link_stop(dl_ptr: *mut c_void) -> c_int {
    if dl_ptr.is_null() {
        return -6661;
    }
    // SAFETY: Valid `DisplayLink`.
    let dl = unsafe { &*dl_ptr.cast::<DisplayLink>() };
    dl.running.store(false, Ordering::Release);
    0
}

pub extern "C" fn cv_display_link_release(dl_ptr: *mut c_void) {
    if !dl_ptr.is_null() {
        cv_display_link_stop(dl_ptr);
        // SAFETY: Allocated by `Box::into_raw`.
        unsafe { drop(Box::from_raw(dl_ptr.cast::<DisplayLink>())) };
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CvTime {
    pub time_value: i64,
    pub time_scale: i32,
    pub flags: i32,
}

#[derive(Clone)]
struct CvPixelBuffer {
    width: usize,
    height: usize,
    pixel_format: u32,
}

struct CvMetalTexture {
    mtl_texture: usize,
}

fn cv_buffers() -> &'static Mutex<HashMap<usize, CvPixelBuffer>> {
    static MAP: OnceLock<Mutex<HashMap<usize, CvPixelBuffer>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn cv_mtl_textures() -> &'static Mutex<HashMap<usize, CvMetalTexture>> {
    static MAP: OnceLock<Mutex<HashMap<usize, CvMetalTexture>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

pub extern "C" fn cv_get_host_clock_frequency() -> f64 {
    1_000_000_000.0
}

pub extern "C" fn cv_display_link_create_with_cg_display(
    _display: u32,
    display_link_out: *mut *mut c_void,
) -> c_int {
    unsafe { cv_display_link_create_with_active_cg_displays(display_link_out) }
}

pub extern "C" fn cv_display_link_get_nominal_refresh(dl_ptr: *mut c_void) -> CvTime {
    let _ = dl_ptr;
    CvTime {
        time_value: 16_666_667,
        time_scale: 1_000_000_000,
        flags: 0,
    }
}

pub extern "C" fn cv_display_link_is_running(dl_ptr: *mut c_void) -> u8 {
    if dl_ptr.is_null() {
        return 0;
    }
    let dl = unsafe { &*dl_ptr.cast::<DisplayLink>() };
    u8::from(dl.running.load(Ordering::Acquire))
}

pub extern "C" fn cv_display_link_set_output_handler(
    dl_ptr: *mut c_void,
    _block: *mut c_void,
) -> c_int {
    if dl_ptr.is_null() {
        -6661
    } else {
        0
    }
}

pub extern "C" fn cv_buffer_release(buf: *mut c_void) {
    if !buf.is_null() {
        cv_buffers().lock().unwrap().remove(&(buf as usize));
        cv_mtl_textures().lock().unwrap().remove(&(buf as usize));
    }
}

pub extern "C" fn cv_pixel_buffer_get_width(pb: *const c_void) -> usize {
    if let Some(entry) = cv_buffers().lock().unwrap().get(&(pb as usize)) {
        return entry.width;
    }
    if iosurface_get_width(pb.cast()) > 0 {
        return iosurface_get_width(pb.cast());
    }
    0
}

pub extern "C" fn cv_pixel_buffer_get_height(pb: *const c_void) -> usize {
    if let Some(entry) = cv_buffers().lock().unwrap().get(&(pb as usize)) {
        return entry.height;
    }
    if iosurface_get_height(pb.cast()) > 0 {
        return iosurface_get_height(pb.cast());
    }
    0
}

pub extern "C" fn cv_pixel_buffer_get_width_of_plane(pb: *const c_void, _plane: usize) -> usize {
    cv_pixel_buffer_get_width(pb)
}

pub extern "C" fn cv_pixel_buffer_get_height_of_plane(pb: *const c_void, _plane: usize) -> usize {
    cv_pixel_buffer_get_height(pb)
}

pub extern "C" fn cv_pixel_buffer_get_pixel_format_type(pb: *const c_void) -> u32 {
    cv_buffers()
        .lock()
        .unwrap()
        .get(&(pb as usize))
        .map_or(0x4247_5241 /* 'BGRA' */, |e| e.pixel_format)
}

pub extern "C" fn cv_metal_texture_cache_create(
    _allocator: *const c_void,
    _cache_attrs: *const c_void,
    metal_device: *const c_void,
    _tex_attrs: *const c_void,
    cache_out: *mut *mut c_void,
) -> c_int {
    if cache_out.is_null() {
        return -6661;
    }
    let cache = Box::into_raw(Box::new(metal_device as usize)).cast::<c_void>();
    unsafe { *cache_out = cache };
    0
}

pub extern "C" fn cv_metal_texture_cache_create_texture_from_image(
    _allocator: *const c_void,
    _cache: *const c_void,
    source_image: *const c_void,
    _tex_attrs: *const c_void,
    _pixel_format: usize,
    _width: usize,
    _height: usize,
    _plane_index: usize,
    tex_out: *mut *mut c_void,
) -> c_int {
    if tex_out.is_null() {
        return -6661;
    }
    let mtl_cls = unsafe { unloved_objc::objc_get_class(c"MTLTextureDescriptor".as_ptr()) };
    let tex = objc_alloc_instance(mtl_cls) as usize;
    let cv_tex = Box::into_raw(Box::new(source_image as usize)) as usize;
    cv_mtl_textures()
        .lock()
        .unwrap()
        .insert(cv_tex, CvMetalTexture { mtl_texture: tex });
    unsafe { *tex_out = cv_tex as *mut c_void };
    0
}

pub extern "C" fn cv_metal_texture_cache_flush(_cache: *mut c_void, _options: u64) {}

pub extern "C" fn cv_metal_texture_get_texture(cv_tex: *const c_void) -> *mut c_void {
    cv_mtl_textures()
        .lock()
        .unwrap()
        .get(&(cv_tex as usize))
        .map_or(ptr::null_mut(), |t| t.mtl_texture as *mut c_void)
}

/// Resolves `Metal.framework`, `MetalPerformanceShaders`, `IOSurface.framework`,
/// and `CoreVideo.framework` symbols.
#[must_use]
pub fn resolve_metal_symbol(symbol_name: &str) -> Option<usize> {
    ensure_metal_initialized();

    let normalized = symbol_name.strip_prefix('_').unwrap_or(symbol_name);
    if let Some(&slot) = state().lock().unwrap().consts.get(normalized) {
        return Some(slot);
    }

    let addr: usize = match normalized {
        "MTLCreateSystemDefaultDevice" => mtl_create_system_default_device as *const () as usize,
        "MTLCopyAllDevices" => mtl_copy_all_devices as *const () as usize,
        "IOSurfaceCreate" => iosurface_create as *const () as usize,
        "IOSurfaceGetWidth" => iosurface_get_width as *const () as usize,
        "IOSurfaceGetHeight" => iosurface_get_height as *const () as usize,
        "IOSurfaceGetBytesPerRow" => iosurface_get_bytes_per_row as *const () as usize,
        "IOSurfaceGetBytesPerElement" => iosurface_get_bytes_per_element as *const () as usize,
        "IOSurfaceGetBaseAddress" => iosurface_get_base_address as *const () as usize,
        "IOSurfaceGetID" => iosurface_get_id as *const () as usize,
        "IOSurfaceLock" => iosurface_lock as *const () as usize,
        "IOSurfaceUnlock" => iosurface_unlock as *const () as usize,
        "IOSurfaceAlignProperty" => iosurface_align_property as *const () as usize,
        "IOSurfaceIsInUse" => iosurface_is_in_use as *const () as usize,
        "IOSurfaceSetValue" => iosurface_set_value as *const () as usize,
        "CVBufferRelease" | "CVPixelBufferRelease" => cv_buffer_release as *const () as usize,
        "CVGetHostClockFrequency" => cv_get_host_clock_frequency as *const () as usize,
        "CVDisplayLinkCreateWithActiveCGDisplays" => {
            cv_display_link_create_with_active_cg_displays as *const () as usize
        }
        "CVDisplayLinkCreateWithCGDisplay" => {
            cv_display_link_create_with_cg_display as *const () as usize
        }
        "CVDisplayLinkGetNominalOutputVideoRefreshPeriod" => {
            cv_display_link_get_nominal_refresh as *const () as usize
        }
        "CVDisplayLinkIsRunning" => cv_display_link_is_running as *const () as usize,
        "CVDisplayLinkSetOutputCallback" => {
            cv_display_link_set_output_callback as *const () as usize
        }
        "CVDisplayLinkSetOutputHandler" => cv_display_link_set_output_handler as *const () as usize,
        "CVDisplayLinkStart" => cv_display_link_start as *const () as usize,
        "CVDisplayLinkStop" => cv_display_link_stop as *const () as usize,
        "CVDisplayLinkRelease" => cv_display_link_release as *const () as usize,
        "CVPixelBufferGetWidth" => cv_pixel_buffer_get_width as *const () as usize,
        "CVPixelBufferGetHeight" => cv_pixel_buffer_get_height as *const () as usize,
        "CVPixelBufferGetWidthOfPlane" => cv_pixel_buffer_get_width_of_plane as *const () as usize,
        "CVPixelBufferGetHeightOfPlane" => {
            cv_pixel_buffer_get_height_of_plane as *const () as usize
        }
        "CVPixelBufferGetPixelFormatType" => {
            cv_pixel_buffer_get_pixel_format_type as *const () as usize
        }
        "CVMetalTextureCacheCreate" => cv_metal_texture_cache_create as *const () as usize,
        "CVMetalTextureCacheCreateTextureFromImage" => {
            cv_metal_texture_cache_create_texture_from_image as *const () as usize
        }
        "CVMetalTextureCacheFlush" => cv_metal_texture_cache_flush as *const () as usize,
        "CVMetalTextureGetTexture" => cv_metal_texture_get_texture as *const () as usize,
        _ => return None,
    };
    let _keep: c_char = 0;
    Some(addr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metal_device_and_iosurface_work() {
        let dev = mtl_create_system_default_device();
        assert!(!dev.is_null());

        let surf = iosurface_create_with_size(128, 64, 4);
        assert_eq!(iosurface_get_width(surf), 128);
        assert_eq!(iosurface_get_height(surf), 64);
        assert_eq!(iosurface_get_bytes_per_row(surf), 512);
        assert!(!iosurface_get_base_address(surf).is_null());
        assert!(iosurface_get_id(surf) >= 1);
    }
}

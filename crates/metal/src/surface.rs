//! `IOSurface` and `CVPixelBuffer` CPU-backed surfaces.
//!
//! Both are plain C handles (not Objective-C objects) created with
//! `Box::into_raw`; their state lives in [`SURFACES`] keyed by the handle
//! address.

use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use unloved_corefoundation::{CFTypeRef, CfPayload};
use unloved_objc::Id;

use crate::image::PresentedFrame;
use crate::image::{decode_pixel, PIXEL_FORMAT_BGRA8_UNORM};
use crate::layer::publish_frame;
use crate::store::Store;
use crate::types::MTLRegion;

static NEXT_SURFACE_ID: AtomicU32 = AtomicU32::new(1);

#[derive(Clone, Debug)]
pub(crate) struct SurfaceState {
    pub(crate) id: u32,
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) bytes_per_element: usize,
    pub(crate) bytes_per_row: usize,
    /// `MTLPixelFormat`-style description of the pixel layout.
    pub(crate) pixel_format: usize,
    pub(crate) pixels: Vec<u8>,
}

pub(crate) static SURFACES: Store<SurfaceState> = Store::new();

/// `CVPixelBuffer` handles are thin wrappers around an IOSurface state.
pub(crate) static PIXEL_BUFFERS: Store<SurfaceState> = Store::new();
pub(crate) static CVMETAL_TEXTURES: Store<usize> = Store::new();

fn pixel_buffer_wrants_bgra() -> u32 {
    // kCVPixelFormatType_32BGRA
    0x4247_5241
}

/// Creates an `IOSurface` handle from an `IOSurfaceCreate` property dictionary.
pub extern "C" fn iosurface_create(properties: CFTypeRef) -> *mut c_void {
    let mut width = 64usize;
    let mut height = 64usize;
    let mut bpe = 4usize;
    let mut bpr: Option<usize> = None;
    let mut pixel_format = PIXEL_FORMAT_BGRA8_UNORM;
    if let Some(CfPayload::Dictionary(map)) =
        unsafe { unloved_corefoundation::cf_payload_ref(properties) }
    {
        for (key, &value) in map {
            let payload = unsafe { unloved_corefoundation::cf_payload_ref(value as CFTypeRef) };
            let number = match payload {
                Some(CfPayload::NumberI64(n)) => *n as usize,
                Some(CfPayload::NumberF64(f)) if *f >= 0.0 => *f as usize,
                Some(CfPayload::Boolean(b)) => usize::from(*b),
                _ => continue,
            };
            match key.as_str() {
                "kIOSurfaceWidth" | "IOSurfaceWidth" => width = number,
                "kIOSurfaceHeight" | "IOSurfaceHeight" => height = number,
                "kIOSurfaceBytesPerElement" | "IOSurfaceBytesPerElement" => bpe = number.max(1),
                "kIOSurfaceBytesPerRow" | "IOSurfaceBytesPerRow" => bpr = Some(number),
                "kIOSurfacePixelFormat" | "IOSurfacePixelFormat" => {
                    // 'BGRA' (0x42475241) and 'RGBA' (0x52474241) are common.
                    if number == 0x5247_4241 {
                        pixel_format = crate::image::PIXEL_FORMAT_RGBA8_UNORM;
                    }
                }
                _ => {}
            }
        }
    }
    iosurface_create_with_format(width, height, bpe, bpr, pixel_format)
}

/// Allocates a CPU-backed `IOSurface` with the given geometry.
pub fn iosurface_create_with_format(
    width: usize,
    height: usize,
    bytes_per_element: usize,
    bytes_per_row: Option<usize>,
    pixel_format: usize,
) -> *mut c_void {
    let width = width.clamp(1, 16384);
    let height = height.clamp(1, 16384);
    let bpe = bytes_per_element.max(1);
    let bpr = bytes_per_row.unwrap_or(width * bpe).max(width * bpe);
    let total = bpr.saturating_mul(height);
    let id = NEXT_SURFACE_ID.fetch_add(1, Ordering::Relaxed);
    let handle = Box::into_raw(Box::new(0u64)).cast::<c_void>() as Id;
    SURFACES.insert(
        handle,
        SurfaceState {
            id,
            width,
            height,
            bytes_per_element: bpe,
            bytes_per_row: bpr,
            pixel_format,
            pixels: vec![0u8; total],
        },
    );
    handle.cast()
}

/// Convenience helper used by tests and callers that only know the geometry.
pub fn iosurface_create_with_size(width: usize, height: usize, bpp: usize) -> *mut c_void {
    iosurface_create_with_format(width, height, bpp, None, PIXEL_FORMAT_BGRA8_UNORM)
}

/// Publishes an IOSurface's (or CVPixelBuffer-backed surface's) pixels to the window compositor as RGBA8.
pub fn publish_iosurface(surface: usize) -> bool {
    let state = SURFACES
        .with(surface as Id, Clone::clone)
        .or_else(|| PIXEL_BUFFERS.with(surface as Id, Clone::clone));
    let Some(state) = state else {
        return false;
    };
    let mut rgba = Vec::with_capacity(state.width * state.height * 4);
    let bpp = state.bytes_per_element.max(1);
    for row in 0..state.height {
        for col in 0..state.width {
            let offset = row * state.bytes_per_row + col * bpp;
            let px = state.pixels.get(offset..offset + bpp).unwrap_or(&[]);
            rgba.extend_from_slice(&decode_pixel(state.pixel_format, px));
        }
    }
    static LOGGED_PUBLISH: AtomicBool = AtomicBool::new(false);
    if !LOGGED_PUBLISH.swap(true, Ordering::Relaxed) {
        let non_zero = rgba.iter().any(|&b| b != 0);
        tracing::info!(
            target: "unloved_metal::surface",
            width = state.width,
            height = state.height,
            bytes_per_row = state.bytes_per_row,
            pixel_format = state.pixel_format,
            non_zero,
            "first publish_iosurface"
        );
    }
    publish_frame(PresentedFrame::from_rgba(state.width, state.height, rgba));
    true
}

/// Copies a canonical RGBA8 image into a surface (used to sync textures that
/// are backed by an IOSurface or CVPixelBuffer back into the surface memory).
pub(crate) fn write_image_to_surface(surface: Id, width: usize, height: usize, rgba: &[u8]) {
    let written = SURFACES.with_mut(surface, |s| {
        write_into_state(s, width, height, rgba);
    });
    if written.is_none() {
        PIXEL_BUFFERS.with_mut(surface, |s| {
            write_into_state(s, width, height, rgba);
        });
    }
}

fn write_into_state(s: &mut SurfaceState, width: usize, height: usize, rgba: &[u8]) {
    {
        let bpp = s.bytes_per_element.max(1);
        let mut encoded = [0u8; 8];
        for row in 0..height.min(s.height) {
            for col in 0..width.min(s.width) {
                let si = (row * width + col) * 4;
                if si + 4 > rgba.len() {
                    continue;
                }
                crate::image::encode_pixel(
                    s.pixel_format,
                    [rgba[si], rgba[si + 1], rgba[si + 2], rgba[si + 3]],
                    &mut encoded,
                );
                let di = row * s.bytes_per_row + col * bpp;
                if di + bpp <= s.pixels.len() {
                    s.pixels[di..di + bpp].copy_from_slice(&encoded[..bpp]);
                }
            }
        }
    }
}

/// Test helper: width of an IOSurface handle.
#[cfg(test)]
pub(crate) fn iosurface_get_width_for_test(surface: *const c_void) -> usize {
    iosurface_get_width(surface)
}
/// Test helper: height of an IOSurface handle.
#[cfg(test)]
pub(crate) fn iosurface_get_height_for_test(surface: *const c_void) -> usize {
    iosurface_get_height(surface)
}
/// Test helper: whether the surface has backing storage.
#[cfg(test)]
pub(crate) fn iosurface_base_for_test(surface: *mut c_void) -> Option<*mut c_void> {
    let p = iosurface_get_base_address(surface);
    if p.is_null() {
        None
    } else {
        Some(p)
    }
}

extern "C" fn iosurface_get_width(surface: *const c_void) -> usize {
    SURFACES
        .with(surface as Id, |s| s.width)
        .or_else(|| PIXEL_BUFFERS.with(surface as Id, |s| s.width))
        .unwrap_or(0)
}
extern "C" fn iosurface_get_height(surface: *const c_void) -> usize {
    SURFACES
        .with(surface as Id, |s| s.height)
        .or_else(|| PIXEL_BUFFERS.with(surface as Id, |s| s.height))
        .unwrap_or(0)
}
extern "C" fn iosurface_get_bytes_per_row(surface: *const c_void) -> usize {
    SURFACES
        .with(surface as Id, |s| s.bytes_per_row)
        .or_else(|| PIXEL_BUFFERS.with(surface as Id, |s| s.bytes_per_row))
        .unwrap_or(0)
}
extern "C" fn iosurface_get_bytes_per_element(surface: *const c_void) -> usize {
    SURFACES
        .with(surface as Id, |s| s.bytes_per_element)
        .or_else(|| PIXEL_BUFFERS.with(surface as Id, |s| s.bytes_per_element))
        .unwrap_or(4)
}
extern "C" fn iosurface_get_base_address(surface: *mut c_void) -> *mut c_void {
    SURFACES
        .with_mut(surface as Id, |s| s.pixels.as_mut_ptr().cast::<c_void>())
        .or_else(|| {
            PIXEL_BUFFERS.with_mut(surface as Id, |s| s.pixels.as_mut_ptr().cast::<c_void>())
        })
        .unwrap_or(ptr::null_mut())
}
extern "C" fn iosurface_get_id(surface: *const c_void) -> u32 {
    SURFACES
        .with(surface as Id, |s| s.id)
        .or_else(|| PIXEL_BUFFERS.with(surface as Id, |s| s.id))
        .unwrap_or(0)
}
extern "C" fn iosurface_get_pixel_format(surface: *const c_void) -> u32 {
    match SURFACES
        .with(surface as Id, |s| s.pixel_format)
        .or_else(|| PIXEL_BUFFERS.with(surface as Id, |s| s.pixel_format))
    {
        Some(crate::image::PIXEL_FORMAT_RGBA8_UNORM) => 0x5247_4241,
        _ => 0x4247_5241,
    }
}
extern "C" fn iosurface_get_alloc_size(surface: *const c_void) -> usize {
    SURFACES
        .with(surface as Id, |s| s.pixels.len())
        .or_else(|| PIXEL_BUFFERS.with(surface as Id, |s| s.pixels.len()))
        .unwrap_or(0)
}
extern "C" fn iosurface_get_property_maximum(_property: *const c_void) -> usize {
    16384
}
extern "C" fn iosurface_get_width_of_plane(surface: *const c_void, _plane: usize) -> usize {
    iosurface_get_width(surface)
}
extern "C" fn iosurface_get_height_of_plane(surface: *const c_void, _plane: usize) -> usize {
    iosurface_get_height(surface)
}
extern "C" fn iosurface_get_bytes_per_row_of_plane(surface: *const c_void, _plane: usize) -> usize {
    iosurface_get_bytes_per_row(surface)
}
extern "C" fn iosurface_get_base_address_of_plane(
    surface: *mut c_void,
    _plane: usize,
) -> *mut c_void {
    iosurface_get_base_address(surface)
}
extern "C" fn iosurface_get_plane_count(_surface: *const c_void) -> usize {
    0
}
extern "C" fn iosurface_get_seed(surface: *const c_void) -> u32 {
    iosurface_get_id(surface)
}
extern "C" fn iosurface_lock(_surface: *mut c_void, _opts: u32, _seed: *mut u32) -> i32 {
    0
}
extern "C" fn iosurface_unlock(_surface: *mut c_void, _opts: u32, _seed: *mut u32) -> i32 {
    0
}
extern "C" fn iosurface_align_property(_prop: *const c_void, value: usize) -> usize {
    value
}
extern "C" fn iosurface_is_in_use(_surface: *const c_void) -> bool {
    false
}
extern "C" fn iosurface_set_value(_surface: *mut c_void, _key: *const c_void, _val: *const c_void) {
}
extern "C" fn iosurface_set_name(_surface: *mut c_void, _name: *const c_void) {}
extern "C" fn iosurface_increment_use_count(_surface: *mut c_void) {}
extern "C" fn iosurface_decrement_use_count(_surface: *mut c_void) {}

/// Number of surfaces alive (used by tests).
#[must_use]
pub fn live_surface_count() -> usize {
    let mut count = 0;
    SURFACES.for_each(|_, _| count += 1);
    count
}

// ---- CVPixelBuffer ----

/// `CVPixelBufferCreate(allocator, width, height, pixelFormatType, attributes, out)`
pub extern "C" fn cv_pixel_buffer_create(
    _allocator: *const c_void,
    width: usize,
    height: usize,
    pixel_format: u32,
    _attributes: CFTypeRef,
    out: *mut *mut c_void,
) -> i32 {
    if out.is_null() {
        return -6661;
    }
    let handle = Box::into_raw(Box::new(0u64)).cast::<c_void>() as Id;
    let bpr = width.max(1) * 4;
    PIXEL_BUFFERS.insert(
        handle,
        SurfaceState {
            id: NEXT_SURFACE_ID.fetch_add(1, Ordering::Relaxed),
            width: width.max(1),
            height: height.max(1),
            bytes_per_element: 4,
            bytes_per_row: bpr,
            pixel_format: if pixel_format == pixel_buffer_wrants_bgra() || pixel_format == 0 {
                PIXEL_FORMAT_BGRA8_UNORM
            } else {
                crate::image::PIXEL_FORMAT_RGBA8_UNORM
            },
            pixels: vec![0u8; bpr * height.max(1)],
        },
    );
    // SAFETY: caller provided a writable out pointer.
    unsafe { *out = handle.cast() };
    0
}

extern "C" fn cv_pixel_buffer_create_with_bytes(
    _allocator: *const c_void,
    width: usize,
    height: usize,
    pixel_format: u32,
    base_address: *mut c_void,
    bytes_per_row: usize,
    _release_callback: *const c_void,
    _release_ref_con: *mut c_void,
    _attributes: CFTypeRef,
    out: *mut *mut c_void,
) -> i32 {
    if out.is_null() || base_address.is_null() {
        return -6661;
    }
    let w = width.max(1);
    let h = height.max(1);
    let min_bpr = w * 4;
    if bytes_per_row < min_bpr {
        return -6661;
    }
    let total = match bytes_per_row.checked_mul(h) {
        Some(n) if n <= 256 * 1024 * 1024 => n,
        _ => return -6661,
    };
    let mut pixels = vec![0u8; total];
    // SAFETY: caller supplied `base_address` covering `bytes_per_row * height` bytes.
    unsafe {
        ptr::copy_nonoverlapping(base_address.cast::<u8>(), pixels.as_mut_ptr(), total);
    }
    let handle = Box::into_raw(Box::new(0u64)).cast::<c_void>() as Id;
    PIXEL_BUFFERS.insert(
        handle,
        SurfaceState {
            id: NEXT_SURFACE_ID.fetch_add(1, Ordering::Relaxed),
            width: w,
            height: h,
            bytes_per_element: 4,
            bytes_per_row,
            pixel_format: if pixel_format == pixel_buffer_wrants_bgra() || pixel_format == 0 {
                PIXEL_FORMAT_BGRA8_UNORM
            } else {
                crate::image::PIXEL_FORMAT_RGBA8_UNORM
            },
            pixels,
        },
    );
    // SAFETY: caller provided a writable out pointer.
    unsafe { *out = handle.cast() };
    0
}

extern "C" fn cv_pixel_buffer_create_with_io_surface(
    _allocator: *const c_void,
    surface: *const c_void,
    _attributes: CFTypeRef,
    out: *mut *mut c_void,
) -> i32 {
    if out.is_null() || surface.is_null() {
        return -6661;
    }
    let Some(state) = SURFACES
        .with(surface as Id, Clone::clone)
        .or_else(|| PIXEL_BUFFERS.with(surface as Id, Clone::clone))
    else {
        return -6661;
    };
    let handle = Box::into_raw(Box::new(0u64)).cast::<c_void>() as Id;
    PIXEL_BUFFERS.insert(handle, state);
    // SAFETY: caller provided a writable out pointer.
    unsafe { *out = handle.cast() };
    0
}

pub extern "C" fn cv_pixel_buffer_release(buf: *mut c_void) {
    if !buf.is_null() {
        PIXEL_BUFFERS.remove(buf as Id);
    }
}

extern "C" fn cv_pixel_buffer_get_width(pb: *const c_void) -> usize {
    PIXEL_BUFFERS.with(pb as Id, |s| s.width).unwrap_or(0)
}
extern "C" fn cv_pixel_buffer_get_height(pb: *const c_void) -> usize {
    PIXEL_BUFFERS.with(pb as Id, |s| s.height).unwrap_or(0)
}
extern "C" fn cv_pixel_buffer_get_width_of_plane(pb: *const c_void, _plane: usize) -> usize {
    cv_pixel_buffer_get_width(pb)
}
extern "C" fn cv_pixel_buffer_get_height_of_plane(pb: *const c_void, _plane: usize) -> usize {
    cv_pixel_buffer_get_height(pb)
}
extern "C" fn cv_pixel_buffer_get_pixel_format_type(pb: *const c_void) -> u32 {
    match PIXEL_BUFFERS.with(pb as Id, |s| s.pixel_format) {
        Some(crate::image::PIXEL_FORMAT_BGRA8_UNORM) | None => 0x4247_5241,
        Some(_) => 0x5247_4241,
    }
}
extern "C" fn cv_pixel_buffer_get_bytes_per_row(pb: *const c_void) -> usize {
    PIXEL_BUFFERS
        .with(pb as Id, |s| s.bytes_per_row)
        .unwrap_or(0)
}
extern "C" fn cv_pixel_buffer_get_base_address(pb: *mut c_void) -> *mut c_void {
    PIXEL_BUFFERS
        .with_mut(pb as Id, |s| s.pixels.as_mut_ptr().cast::<c_void>())
        .unwrap_or(ptr::null_mut())
}
extern "C" fn cv_pixel_buffer_lock_base_address(pb: *mut c_void, _flags: u64) -> i32 {
    if pb.is_null() {
        return -6661;
    }
    0
}
extern "C" fn cv_pixel_buffer_unlock_base_address(pb: *mut c_void, _flags: u64) -> i32 {
    if pb.is_null() {
        return -6661;
    }
    0
}
extern "C" fn cv_pixel_buffer_get_io_surface(pb: *mut c_void) -> *mut c_void {
    pb
}
extern "C" fn cv_get_host_clock_frequency() -> f64 {
    1_000_000_000.0
}

// ---- CVMetalTextureCache ----

pub extern "C" fn cv_metal_texture_cache_create(
    _allocator: *const c_void,
    _cache_attributes: *const c_void,
    metal_device: *const c_void,
    _texture_attributes: *const c_void,
    cache_out: *mut *mut c_void,
) -> i32 {
    if cache_out.is_null() {
        return -6661;
    }
    let cache = Box::into_raw(Box::new(metal_device as usize)).cast::<c_void>();
    // SAFETY: caller provided a writable out pointer.
    unsafe { *cache_out = cache };
    0
}

pub extern "C" fn cv_metal_texture_cache_create_texture_from_image(
    _allocator: *const c_void,
    _cache: *const c_void,
    source_image: *const c_void,
    _texture_attributes: *const c_void,
    pixel_format: usize,
    _width: usize,
    _height: usize,
    _plane_index: usize,
    texture_out: *mut *mut c_void,
) -> i32 {
    if texture_out.is_null() || source_image.is_null() {
        return -6661;
    }
    let Some(state) = PIXEL_BUFFERS.with(source_image as Id, Clone::clone) else {
        return -6661;
    };
    let format = if pixel_format == 0 {
        state.pixel_format
    } else {
        match pixel_format {
            80 => crate::image::PIXEL_FORMAT_BGRA8_UNORM,
            70 => crate::image::PIXEL_FORMAT_RGBA8_UNORM,
            _ => state.pixel_format,
        }
    };
    let mut image = crate::image::Image::new(state.width, state.height, format);
    let _ = image.replace_region(
        0,
        0,
        state.width,
        state.height,
        &state.pixels,
        state.bytes_per_row,
    );
    let texture = crate::resources::create_texture(crate::resources::TextureState {
        image: std::sync::Arc::new(image),
        usage: 0,
        storage_mode: 0,
        mipmap_levels: 1,
        sample_count: 1,
        label: String::new(),
        iosurface: source_image as usize,
    });
    let cv_texture = Box::into_raw(Box::new(0u64)).cast::<c_void>() as Id;
    CVMETAL_TEXTURES.insert(cv_texture, texture as usize);
    // SAFETY: caller provided a writable out pointer.
    unsafe { *texture_out = cv_texture.cast() };
    0
}

pub extern "C" fn cv_metal_texture_cache_flush(_cache: *mut c_void, _options: u64) {}

pub extern "C" fn cv_metal_texture_get_texture(cv_texture: *const c_void) -> *mut c_void {
    CVMETAL_TEXTURES
        .with(cv_texture as Id, |&t| t as *mut c_void)
        .unwrap_or(ptr::null_mut())
}

extern "C" fn cv_metal_texture_is_flipped(_cv_texture: *const c_void) -> u8 {
    0
}

extern "C" fn cv_metal_texture_get_clean_tex_coords(
    _cv_texture: *const c_void,
    lower_left: *mut f32,
    lower_right: *mut f32,
    upper_right: *mut f32,
    upper_left: *mut f32,
) {
    // SAFETY: each non-null pointer points to a `float[2]` per CoreVideo API.
    unsafe {
        if !lower_left.is_null() {
            ptr::copy_nonoverlapping([0.0f32, 0.0f32].as_ptr(), lower_left, 2);
        }
        if !lower_right.is_null() {
            ptr::copy_nonoverlapping([1.0f32, 0.0f32].as_ptr(), lower_right, 2);
        }
        if !upper_right.is_null() {
            ptr::copy_nonoverlapping([1.0f32, 1.0f32].as_ptr(), upper_right, 2);
        }
        if !upper_left.is_null() {
            ptr::copy_nonoverlapping([0.0f32, 1.0f32].as_ptr(), upper_left, 2);
        }
    }
}

/// Registers the IOSurface / CoreVideo C symbols.
pub(crate) fn resolve_surface_symbol(name: &str) -> Option<usize> {
    let addr: usize = match name {
        "IOSurfaceCreate" => iosurface_create as *const () as usize,
        "IOSurfaceGetWidth" => iosurface_get_width as *const () as usize,
        "IOSurfaceGetHeight" => iosurface_get_height as *const () as usize,
        "IOSurfaceGetBytesPerRow" => iosurface_get_bytes_per_row as *const () as usize,
        "IOSurfaceGetBytesPerElement" => iosurface_get_bytes_per_element as *const () as usize,
        "IOSurfaceGetBaseAddress" => iosurface_get_base_address as *const () as usize,
        "IOSurfaceGetID" => iosurface_get_id as *const () as usize,
        "IOSurfaceGetPixelFormat" => iosurface_get_pixel_format as *const () as usize,
        "IOSurfaceGetAllocSize" => iosurface_get_alloc_size as *const () as usize,
        "IOSurfaceGetPropertyMaximum" => iosurface_get_property_maximum as *const () as usize,
        "IOSurfaceGetWidthOfPlane" => iosurface_get_width_of_plane as *const () as usize,
        "IOSurfaceGetHeightOfPlane" => iosurface_get_height_of_plane as *const () as usize,
        "IOSurfaceGetBytesPerRowOfPlane" => {
            iosurface_get_bytes_per_row_of_plane as *const () as usize
        }
        "IOSurfaceGetBaseAddressOfPlane" => {
            iosurface_get_base_address_of_plane as *const () as usize
        }
        "IOSurfaceGetPlaneCount" => iosurface_get_plane_count as *const () as usize,
        "IOSurfaceGetSeed" => iosurface_get_seed as *const () as usize,
        "IOSurfaceLock" => iosurface_lock as *const () as usize,
        "IOSurfaceUnlock" => iosurface_unlock as *const () as usize,
        "IOSurfaceAlignProperty" => iosurface_align_property as *const () as usize,
        "IOSurfaceIsInUse" => iosurface_is_in_use as *const () as usize,
        "IOSurfaceSetValue" => iosurface_set_value as *const () as usize,
        "IOSurfaceSetName" => iosurface_set_name as *const () as usize,
        "IOSurfaceIncrementUseCount" => iosurface_increment_use_count as *const () as usize,
        "IOSurfaceDecrementUseCount" => iosurface_decrement_use_count as *const () as usize,
        "CVBufferRelease" | "CVPixelBufferRelease" => cv_pixel_buffer_release as *const () as usize,
        "CVBufferRetain" | "CVPixelBufferRetain" => crate::noop_self_return as *const () as usize,
        "CVPixelBufferCreate" => cv_pixel_buffer_create as *const () as usize,
        "CVPixelBufferCreateWithBytes" => cv_pixel_buffer_create_with_bytes as *const () as usize,
        "CVPixelBufferCreateWithIOSurface" => {
            cv_pixel_buffer_create_with_io_surface as *const () as usize
        }
        "CVPixelBufferGetWidth" => cv_pixel_buffer_get_width as *const () as usize,
        "CVPixelBufferGetHeight" => cv_pixel_buffer_get_height as *const () as usize,
        "CVPixelBufferGetWidthOfPlane" => cv_pixel_buffer_get_width_of_plane as *const () as usize,
        "CVPixelBufferGetHeightOfPlane" => {
            cv_pixel_buffer_get_height_of_plane as *const () as usize
        }
        "CVPixelBufferGetPixelFormatType" => {
            cv_pixel_buffer_get_pixel_format_type as *const () as usize
        }
        "CVPixelBufferGetBytesPerRow" => cv_pixel_buffer_get_bytes_per_row as *const () as usize,
        "CVPixelBufferGetBaseAddress" => cv_pixel_buffer_get_base_address as *const () as usize,
        "CVPixelBufferLockBaseAddress" => cv_pixel_buffer_lock_base_address as *const () as usize,
        "CVPixelBufferUnlockBaseAddress" => {
            cv_pixel_buffer_unlock_base_address as *const () as usize
        }
        "CVPixelBufferGetIOSurface" => cv_pixel_buffer_get_io_surface as *const () as usize,
        "CVGetHostClockFrequency" => cv_get_host_clock_frequency as *const () as usize,
        "CVMetalTextureCacheCreate" => cv_metal_texture_cache_create as *const () as usize,
        "CVMetalTextureCacheCreateTextureFromImage" => {
            cv_metal_texture_cache_create_texture_from_image as *const () as usize
        }
        "CVMetalTextureCacheFlush" => cv_metal_texture_cache_flush as *const () as usize,
        "CVMetalTextureGetTexture" => cv_metal_texture_get_texture as *const () as usize,
        "CVMetalTextureIsFlipped" => cv_metal_texture_is_flipped as *const () as usize,
        "CVMetalTextureGetCleanTexCoords" => {
            cv_metal_texture_get_clean_tex_coords as *const () as usize
        }
        _ => return None,
    };
    Some(addr)
}

#[allow(dead_code)]
fn _unused(_: MTLRegion) {}

//! `MTLTexture` and `MTLBuffer` resource objects.

use std::ffi::c_void;
use std::ptr;
use std::sync::Arc;

use unloved_objc::{register_native_class, Id, ObjcObject, Sel};

use crate::image::{bytes_per_pixel, Image, PIXEL_FORMAT_RGBA8_UNORM};
use crate::store::Store;
use crate::types::MTLRegion;
use crate::{alloc_instance_of, cfstring_ref};

/// State backing an `MTLTexture`.
#[derive(Clone, Debug)]
pub(crate) struct TextureState {
    pub(crate) image: Arc<Image>,
    pub(crate) usage: usize,
    pub(crate) storage_mode: usize,
    pub(crate) mipmap_levels: usize,
    pub(crate) sample_count: usize,
    pub(crate) label: String,
    /// Non-zero when the texture is backed by an `IOSurface`.
    pub(crate) iosurface: usize,
}

impl Default for TextureState {
    fn default() -> Self {
        Self {
            image: Arc::new(Image::new(1, 1, PIXEL_FORMAT_RGBA8_UNORM)),
            usage: 0,
            storage_mode: 0,
            mipmap_levels: 1,
            sample_count: 1,
            label: String::new(),
            iosurface: 0,
        }
    }
}

/// State backing an `MTLBuffer`.
#[derive(Clone, Debug, Default)]
pub(crate) struct BufferState {
    pub(crate) bytes: Vec<u8>,
    pub(crate) storage_mode: usize,
    pub(crate) label: String,
}

pub(crate) static TEXTURES: Store<TextureState> = Store::new();
pub(crate) static BUFFERS: Store<BufferState> = Store::new();

/// Reads the bytes of a buffer that has inline vertex/fragment data.
pub(crate) fn buffer_bytes(buffer: Id) -> Option<Vec<u8>> {
    BUFFERS.with(buffer, |b| b.bytes.clone())
}

/// Replaces the backing bytes of a buffer (used by the public helper API).
pub(crate) fn set_buffer_bytes(buffer: Id, bytes: Vec<u8>) {
    BUFFERS.with_or_default(buffer, |b| b.bytes = bytes);
}

/// Creates a fully initialised `MTLTexture` object from the given state.
pub(crate) fn create_texture(state: TextureState) -> Id {
    let tex = alloc_instance_of("MTLTexture");
    TEXTURES.insert(tex, state);
    tex
}

// ---- MTLTexture methods ----

extern "C" fn texture_width(this: Id, _cmd: Sel) -> usize {
    TEXTURES.with(this, |t| t.image.width).unwrap_or(0)
}
extern "C" fn texture_height(this: Id, _cmd: Sel) -> usize {
    TEXTURES.with(this, |t| t.image.height).unwrap_or(0)
}
extern "C" fn texture_depth(_this: Id, _cmd: Sel) -> usize {
    1
}
extern "C" fn texture_pixel_format(this: Id, _cmd: Sel) -> usize {
    TEXTURES
        .with(this, |t| t.image.pixel_format)
        .unwrap_or(PIXEL_FORMAT_RGBA8_UNORM)
}
extern "C" fn texture_mipmap_count(this: Id, _cmd: Sel) -> usize {
    TEXTURES.with(this, |t| t.mipmap_levels).unwrap_or(1)
}
extern "C" fn texture_sample_count(this: Id, _cmd: Sel) -> usize {
    TEXTURES.with(this, |t| t.sample_count).unwrap_or(1)
}
extern "C" fn texture_usage(this: Id, _cmd: Sel) -> usize {
    TEXTURES.with(this, |t| t.usage).unwrap_or(0)
}
extern "C" fn texture_storage_mode(this: Id, _cmd: Sel) -> usize {
    TEXTURES.with(this, |t| t.storage_mode).unwrap_or(0)
}
extern "C" fn texture_iosurface(this: Id, _cmd: Sel) -> Id {
    TEXTURES
        .with(this, |t| t.iosurface as Id)
        .unwrap_or(ptr::null_mut())
}
extern "C" fn texture_label(this: Id, _cmd: Sel) -> Id {
    TEXTURES
        .with(this, |t| cfstring_ref(&t.label))
        .unwrap_or(ptr::null_mut())
}
extern "C" fn texture_set_label(this: Id, _cmd: Sel, label: Id) {
    let text =
        unloved_corefoundation::cfstring_to_rust(label.cast_const().cast()).unwrap_or_default();
    TEXTURES.with_or_default(this, |t| t.label = text);
}

extern "C" fn texture_replace_region(
    this: Id,
    _cmd: Sel,
    region: MTLRegion,
    mipmap_level: usize,
    bytes: *const c_void,
    bytes_per_row: usize,
) {
    if mipmap_level > 0 || bytes.is_null() || bytes_per_row == 0 {
        return;
    }
    let bpp = TEXTURES
        .with(this, |t| bytes_per_pixel(t.image.pixel_format).max(1))
        .unwrap_or(4);
    let total = bytes_per_row.saturating_mul(region.size.height);
    if total == 0 || total > 512 * 1024 * 1024 {
        return;
    }
    // SAFETY: the guest guarantees `bytes` points to at least
    // `bytes_per_row * height` readable bytes.
    let src = unsafe { std::slice::from_raw_parts(bytes.cast::<u8>(), total) };
    let width = region.size.width.min(4096);
    let height = region.size.height.min(4096);
    let _ = bpp;
    TEXTURES.with_or_default(this, |t| {
        Arc::make_mut(&mut t.image).replace_region(
            region.origin.x,
            region.origin.y,
            width,
            height,
            src,
            bytes_per_row,
        );
    });
}

extern "C" fn texture_replace_region_slice(
    this: Id,
    cmd: Sel,
    region: MTLRegion,
    mipmap_level: usize,
    _slice: usize,
    bytes: *const c_void,
    bytes_per_row: usize,
    _bytes_per_image: usize,
) {
    texture_replace_region(this, cmd, region, mipmap_level, bytes, bytes_per_row);
}

extern "C" fn texture_get_bytes(
    this: Id,
    _cmd: Sel,
    bytes: *mut c_void,
    bytes_per_row: usize,
    region: MTLRegion,
) {
    if bytes.is_null() || bytes_per_row == 0 {
        return;
    }
    let total = bytes_per_row.saturating_mul(region.size.height);
    if total == 0 || total > 512 * 1024 * 1024 {
        return;
    }
    // SAFETY: the guest guarantees `bytes` points to at least
    // `bytes_per_row * height` writable bytes.
    let dst = unsafe { std::slice::from_raw_parts_mut(bytes.cast::<u8>(), total) };
    TEXTURES.with_or_default(this, |t| {
        t.image.get_region(
            region.origin.x,
            region.origin.y,
            region.size.width,
            region.size.height,
            dst,
            bytes_per_row,
        );
    });
}

extern "C" fn texture_get_bytes_ex(
    this: Id,
    _cmd: Sel,
    bytes: *mut c_void,
    bytes_per_row: usize,
    region: MTLRegion,
    _mipmap_level: usize,
) {
    texture_get_bytes(this, ptr::null_mut(), bytes, bytes_per_row, region);
}

extern "C" fn texture_new_view(this: Id, _cmd: Sel, pixel_format: usize) -> Id {
    let state = TEXTURES
        .with(this, |t| TextureState {
            image: Arc::new(Image {
                width: t.image.width,
                height: t.image.height,
                pixel_format,
                rgba: t.image.rgba.clone(),
            }),
            ..t.clone()
        })
        .unwrap_or_default();
    create_texture(state)
}

extern "C" fn texture_is_shared(_this: Id, _cmd: Sel) -> bool {
    false
}

extern "C" fn texture_noop(this: Id, _cmd: Sel) {
    let _ = this;
}

// ---- MTLBuffer methods ----

extern "C" fn buffer_contents(this: Id, _cmd: Sel) -> *mut c_void {
    BUFFERS.with_or_default(this, |b| b.bytes.as_mut_ptr().cast::<c_void>())
}

extern "C" fn buffer_length(this: Id, _cmd: Sel) -> usize {
    BUFFERS.with(this, |b| b.bytes.len()).unwrap_or(0)
}

extern "C" fn buffer_set_label(this: Id, _cmd: Sel, label: Id) {
    let text =
        unloved_corefoundation::cfstring_to_rust(label.cast_const().cast()).unwrap_or_default();
    BUFFERS.with_or_default(this, |b| b.label = text);
}

extern "C" fn buffer_label(this: Id, _cmd: Sel) -> Id {
    BUFFERS
        .with(this, |b| cfstring_ref(&b.label))
        .unwrap_or(ptr::null_mut())
}

extern "C" fn buffer_storage_mode(this: Id, _cmd: Sel) -> usize {
    BUFFERS.with(this, |b| b.storage_mode).unwrap_or(0)
}

extern "C" fn buffer_remote_storage(_this: Id, _cmd: Sel) -> Id {
    ptr::null_mut()
}

/// Creates a zero-filled `MTLBuffer` of `length` bytes.
pub(crate) fn create_buffer(length: usize, storage_mode: usize) -> Id {
    let buf = alloc_instance_of("MTLBuffer");
    let len = length.min(256 * 1024 * 1024);
    BUFFERS.insert(
        buf,
        BufferState {
            bytes: vec![0u8; len],
            storage_mode,
            label: String::new(),
        },
    );
    buf
}

/// Creates an `MTLBuffer` initialised with a copy of `bytes`.
pub(crate) fn create_buffer_with_bytes(bytes: &[u8], storage_mode: usize) -> Id {
    let buf = alloc_instance_of("MTLBuffer");
    let len = bytes.len().min(256 * 1024 * 1024);
    BUFFERS.insert(
        buf,
        BufferState {
            bytes: bytes[..len].to_vec(),
            storage_mode,
            label: String::new(),
        },
    );
    buf
}

pub(crate) fn register_resource_classes() {
    let size = std::mem::size_of::<ObjcObject>();
    register_native_class(
        "MTLTexture",
        Some("NSObject"),
        size,
        &[
            ("width", texture_width as *const () as usize),
            ("height", texture_height as *const () as usize),
            ("depth", texture_depth as *const () as usize),
            ("pixelFormat", texture_pixel_format as *const () as usize),
            (
                "mipmapLevelCount",
                texture_mipmap_count as *const () as usize,
            ),
            ("sampleCount", texture_sample_count as *const () as usize),
            ("usage", texture_usage as *const () as usize),
            ("storageMode", texture_storage_mode as *const () as usize),
            ("iosurface", texture_iosurface as *const () as usize),
            ("iosurfacePlane", texture_depth as *const () as usize),
            ("isFramebufferOnly", texture_is_shared as *const () as usize),
            ("label", texture_label as *const () as usize),
            ("setLabel:", texture_set_label as *const () as usize),
            (
                "replaceRegion:mipmapLevel:withBytes:bytesPerRow:",
                texture_replace_region as *const () as usize,
            ),
            (
                "replaceRegion:mipmapLevel:slice:withBytes:bytesPerRow:bytesPerImage:",
                texture_replace_region_slice as *const () as usize,
            ),
            (
                "getBytes:bytesPerRow:region:",
                texture_get_bytes as *const () as usize,
            ),
            (
                "getBytes:bytesPerRow:fromRegion:mipmapLevel:",
                texture_get_bytes_ex as *const () as usize,
            ),
            (
                "newTextureViewWithPixelFormat:",
                texture_new_view as *const () as usize,
            ),
            (
                "newTextureViewWithPixelFormat:textureType:levels:slices:",
                texture_new_view as *const () as usize,
            ),
            ("setPurgeableState:", texture_noop as *const () as usize),
            ("removeAllDebugMarkers", texture_noop as *const () as usize),
        ],
        &[],
    );

    register_native_class(
        "MTLBuffer",
        Some("NSObject"),
        size,
        &[
            ("contents", buffer_contents as *const () as usize),
            ("length", buffer_length as *const () as usize),
            ("storageMode", buffer_storage_mode as *const () as usize),
            (
                "remoteStorageBuffer",
                buffer_remote_storage as *const () as usize,
            ),
            (
                "didModifyRange:",
                buffer_set_label_ignored as *const () as usize,
            ),
            ("setLabel:", buffer_set_label as *const () as usize),
            ("label", buffer_label as *const () as usize),
            (
                "addDebugMarker:range:",
                buffer_set_label_ignored as *const () as usize,
            ),
            ("removeAllDebugMarkers", texture_noop as *const () as usize),
        ],
        &[],
    );
}

extern "C" fn buffer_set_label_ignored(_this: Id, _cmd: Sel, _a: usize, _b: usize) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::PIXEL_FORMAT_BGRA8_UNORM;

    #[test]
    fn texture_round_trips_through_replace_and_get_bytes() {
        crate::ensure_metal_initialized();
        let state = TextureState {
            image: Arc::new(Image::new(4, 4, PIXEL_FORMAT_BGRA8_UNORM)),
            ..TextureState::default()
        };
        let tex = create_texture(state);
        let src: Vec<u8> = (0..64).collect();
        texture_replace_region(
            tex,
            ptr::null_mut(),
            MTLRegion::new(0, 0, 4, 4),
            0,
            src.as_ptr().cast(),
            16,
        );
        let mut out = vec![0u8; 64];
        texture_get_bytes(
            tex,
            ptr::null_mut(),
            out.as_mut_ptr().cast(),
            16,
            MTLRegion::new(0, 0, 4, 4),
        );
        assert_eq!(out, src);
        assert_eq!(texture_width(tex, ptr::null_mut()), 4);
        assert_eq!(
            texture_pixel_format(tex, ptr::null_mut()),
            PIXEL_FORMAT_BGRA8_UNORM
        );
    }

    #[test]
    fn buffer_contents_point_to_stable_memory() {
        crate::ensure_metal_initialized();
        let buf = create_buffer_with_bytes(&[1, 2, 3, 4], 0);
        let p = buffer_contents(buf, ptr::null_mut());
        assert!(!p.is_null());
        // Allocating another buffer must not move the first buffer's storage.
        let _other = create_buffer(4096, 0);
        let p2 = buffer_contents(buf, ptr::null_mut());
        assert_eq!(p, p2);
        assert_eq!(buffer_length(buf, ptr::null_mut()), 4);
        // SAFETY: 4 bytes were allocated.
        unsafe { *p.cast::<u8>() = 9 };
        assert_eq!(BUFFERS.with(buf, |b| b.bytes[0]), Some(9));
    }
}

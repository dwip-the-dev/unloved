//! `CAMetalLayer` and `CAMetalDrawable` — the bridge between a guest Metal
//! swapchain and the Linux window compositor.

use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

use unloved_objc::{register_native_class, Id, ObjcObject, Sel};

use crate::image::{Image, PresentedFrame, PIXEL_FORMAT_BGRA8_UNORM};
use crate::resources::{
    buffer_bytes, create_texture, set_buffer_bytes as store_buffer_bytes, TextureState, TEXTURES,
};
use crate::store::Store;
use crate::types::{CGRect, CGSize};
use crate::{
    alloc_instance_of, cfstring_ref, cfstring_to_string, mtl_create_system_default_device,
};

pub use crate::image::PresentedFrame as Frame;

/// Geometry and configuration of a `CAMetalLayer`.
#[derive(Clone, Debug)]
pub(crate) struct LayerState {
    pub(crate) device: usize,
    pub(crate) pixel_format: usize,
    /// Layer bounds in points (the layer's own geometry).
    pub(crate) bounds: CGRect,
    /// Explicit `drawableSize` override; when `None` the drawable size follows
    /// `bounds * contentsScale` like a real `CAMetalLayer`.
    pub(crate) drawable_size: Option<CGSize>,
    pub(crate) contents_scale: f64,
    pub(crate) maximum_drawable_count: usize,
    pub(crate) framebuffer_only: bool,
    pub(crate) opaque: bool,
    pub(crate) colorspace: usize,
    pub(crate) presents_with_transaction: bool,
    pub(crate) display_sync_enabled: bool,
    pub(crate) next_drawable_id: u32,
    pub(crate) label: String,
}

impl Default for LayerState {
    fn default() -> Self {
        Self {
            device: 0,
            pixel_format: PIXEL_FORMAT_BGRA8_UNORM,
            bounds: CGRect::with_size(1000.0, 700.0),
            drawable_size: None,
            contents_scale: 1.0,
            maximum_drawable_count: 3,
            framebuffer_only: true,
            opaque: true,
            colorspace: 0,
            presents_with_transaction: false,
            display_sync_enabled: true,
            next_drawable_id: 1,
            label: String::new(),
        }
    }
}

impl LayerState {
    /// The effective drawable size in pixels.
    fn resolved_drawable_size(&self) -> CGSize {
        if let Some(size) = self.drawable_size {
            return size;
        }
        let scale = if self.contents_scale.is_finite() && self.contents_scale > 0.0 {
            self.contents_scale
        } else {
            1.0
        };
        CGSize {
            width: self.bounds.size.width * scale,
            height: self.bounds.size.height * scale,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct DrawableState {
    pub(crate) texture: usize,
    pub(crate) layer: usize,
    pub(crate) drawable_id: u32,
}

pub(crate) static LAYERS: Store<LayerState> = Store::new();
pub(crate) static DRAWABLES: Store<DrawableState> = Store::new();

/// The latest frame published to the Linux window (RGBA8).
static LAST_FRAME: Mutex<Option<PresentedFrame>> = Mutex::new(None);

/// Monotonic generation counter incremented every time a new frame is published.
static FRAME_GENERATION: AtomicU64 = AtomicU64::new(0);

/// Returns the most recently presented frame, if any.
///
/// This is intentionally non-destructive: the window compositor samples it
/// every render tick and would flicker if the frame were consumed.
#[must_use]
pub fn take_presented_frame() -> Option<PresentedFrame> {
    LAST_FRAME.lock().unwrap().clone()
}

/// Returns a clone of the most recently presented frame only when its
/// generation is strictly newer than `last_gen`, updating `last_gen`.
///
/// Avoids cloning multi-megabyte framebuffers on ticks where no new Metal frame
/// has been published.
#[must_use]
pub fn take_presented_frame_if_newer(last_gen: &mut u64) -> Option<PresentedFrame> {
    let cur = FRAME_GENERATION.load(Ordering::Acquire);
    if cur == *last_gen {
        return None;
    }
    let guard = LAST_FRAME.lock().unwrap();
    let frame = guard.clone();
    if frame.is_some() {
        *last_gen = cur;
    }
    frame
}

/// Publishes an RGBA frame as the latest presented frame.
pub fn publish_frame(frame: PresentedFrame) {
    *LAST_FRAME.lock().unwrap() = Some(frame);
    FRAME_GENERATION.fetch_add(1, Ordering::Release);
}

/// Publishes the texture of a `CAMetalDrawable` to the window.
pub fn present_drawable(drawable: Id) {
    let Some(state) = DRAWABLES.with(drawable, Clone::clone) else {
        return;
    };
    if let Some(frame) = TEXTURES.with(state.texture as Id, |t| {
        PresentedFrame::from_image(&t.image)
    }) {
        static LOGGED_PRESENT: AtomicBool = AtomicBool::new(false);
        if !LOGGED_PRESENT.swap(true, Ordering::Relaxed) {
            tracing::info!(
                target: "unloved_metal::layer",
                width = frame.width,
                height = frame.height,
                drawable_id = state.drawable_id,
                "first CAMetalDrawable present_drawable"
            );
        }
        publish_frame(frame);
    }
}

/// Publishes the first drawable of a layer (used when a layer is detached).
pub fn present_layer(layer: Id) {
    let _ = layer;
}

/// Compatibility helper retained for callers that store buffer bytes directly.
pub fn set_buffer_bytes(buffer: Id, bytes: Vec<u8>) {
    store_buffer_bytes(buffer, bytes);
}

/// Compatibility helper retained for callers that installed a CPU frame for a
/// texture directly.
pub fn set_texture_frame(texture: Id, frame: PresentedFrame) {
    TEXTURES.with_or_default(texture, |t| {
        t.image = std::sync::Arc::new(Image {
            width: frame.width,
            height: frame.height,
            pixel_format: t.image.pixel_format,
            rgba: frame.rgba,
        });
    });
}

/// Returns the CPU bytes of a buffer (helper for host-side tests).
#[must_use]
pub fn buffer_bytes_snapshot(buffer: Id) -> Option<Vec<u8>> {
    buffer_bytes(buffer)
}

// ---- CAMetalLayer methods ----

fn layer_defaults(this: Id) -> LayerState {
    LAYERS.with_or_default(this, |l| {
        if l.device == 0 {
            l.device = mtl_create_system_default_device() as usize;
        }
        l.clone()
    })
}

extern "C" fn layer_class_layer(cls: Id, _cmd: Sel) -> Id {
    let layer = unloved_objc::objc_alloc_instance(cls.cast());
    let state = LayerState {
        device: mtl_create_system_default_device() as usize,
        ..LayerState::default()
    };
    LAYERS.insert(layer, state);
    layer
}

extern "C" fn layer_new(cls: Id, _cmd: Sel) -> Id {
    layer_class_layer(cls, ptr::null_mut())
}

extern "C" fn layer_init(this: Id, _cmd: Sel) -> Id {
    if !LAYERS.contains(this) {
        let state = LayerState {
            device: mtl_create_system_default_device() as usize,
            ..LayerState::default()
        };
        LAYERS.insert(this, state);
    }
    this
}

extern "C" fn layer_device(this: Id, _cmd: Sel) -> Id {
    let state = layer_defaults(this);
    state.device as Id
}
extern "C" fn layer_set_device(this: Id, _cmd: Sel, device: Id) {
    let _ = layer_defaults(this);
    LAYERS.with_or_default(this, |l| l.device = device as usize);
}
extern "C" fn layer_pixel_format(this: Id, _cmd: Sel) -> usize {
    layer_defaults(this).pixel_format
}
extern "C" fn layer_set_pixel_format(this: Id, _cmd: Sel, format: usize) {
    let _ = layer_defaults(this);
    LAYERS.with_or_default(this, |l| l.pixel_format = format);
}
extern "C" fn layer_drawable_size(this: Id, _cmd: Sel) -> CGSize {
    layer_defaults(this).resolved_drawable_size()
}
extern "C" fn layer_set_drawable_size(this: Id, _cmd: Sel, size: CGSize) {
    let _ = layer_defaults(this);
    LAYERS.with_or_default(this, |l| l.drawable_size = Some(size));
}
extern "C" fn layer_contents_scale(this: Id, _cmd: Sel) -> f64 {
    layer_defaults(this).contents_scale
}
extern "C" fn layer_set_contents_scale(this: Id, _cmd: Sel, scale: f64) {
    let _ = layer_defaults(this);
    LAYERS.with_or_default(this, |l| {
        l.contents_scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
    });
}
extern "C" fn layer_bounds(this: Id, _cmd: Sel) -> CGRect {
    layer_defaults(this).bounds
}
extern "C" fn layer_set_bounds(this: Id, _cmd: Sel, rect: CGRect) {
    let _ = layer_defaults(this);
    LAYERS.with_or_default(this, |l| l.bounds = rect);
}
extern "C" fn layer_frame(this: Id, _cmd: Sel) -> CGRect {
    layer_bounds(this, ptr::null_mut())
}
extern "C" fn layer_set_frame(this: Id, _cmd: Sel, rect: CGRect) {
    layer_set_bounds(this, ptr::null_mut(), rect);
}
extern "C" fn layer_framebuffer_only(this: Id, _cmd: Sel) -> bool {
    layer_defaults(this).framebuffer_only
}
extern "C" fn layer_set_framebuffer_only(this: Id, _cmd: Sel, value: bool) {
    let _ = layer_defaults(this);
    LAYERS.with_or_default(this, |l| l.framebuffer_only = value);
}
extern "C" fn layer_opaque(this: Id, _cmd: Sel) -> bool {
    layer_defaults(this).opaque
}
extern "C" fn layer_set_opaque(this: Id, _cmd: Sel, value: bool) {
    let _ = layer_defaults(this);
    LAYERS.with_or_default(this, |l| l.opaque = value);
}
extern "C" fn layer_colorspace(this: Id, _cmd: Sel) -> Id {
    layer_defaults(this).colorspace as Id
}
extern "C" fn layer_set_colorspace(this: Id, _cmd: Sel, value: Id) {
    let _ = layer_defaults(this);
    LAYERS.with_or_default(this, |l| l.colorspace = value as usize);
}
extern "C" fn layer_presents_with_transaction(this: Id, _cmd: Sel) -> bool {
    layer_defaults(this).presents_with_transaction
}
extern "C" fn layer_set_presents_with_transaction(this: Id, _cmd: Sel, value: bool) {
    let _ = layer_defaults(this);
    LAYERS.with_or_default(this, |l| l.presents_with_transaction = value);
}
extern "C" fn layer_display_sync_enabled(this: Id, _cmd: Sel) -> bool {
    layer_defaults(this).display_sync_enabled
}
extern "C" fn layer_set_display_sync_enabled(this: Id, _cmd: Sel, value: bool) {
    let _ = layer_defaults(this);
    LAYERS.with_or_default(this, |l| l.display_sync_enabled = value);
}
extern "C" fn layer_maximum_drawables(this: Id, _cmd: Sel) -> usize {
    layer_defaults(this).maximum_drawable_count
}
extern "C" fn layer_set_maximum_drawables(this: Id, _cmd: Sel, count: usize) {
    let _ = layer_defaults(this);
    LAYERS.with_or_default(this, |l| l.maximum_drawable_count = count.max(1));
}
extern "C" fn layer_label(this: Id, _cmd: Sel) -> Id {
    let state = layer_defaults(this);
    cfstring_ref(&state.label)
}
extern "C" fn layer_set_label(this: Id, _cmd: Sel, label: Id) {
    let _ = layer_defaults(this);
    let text = cfstring_to_string(label);
    LAYERS.with_or_default(this, |l| l.label = text);
}

extern "C" fn layer_noop(_this: Id, _cmd: Sel) {}
extern "C" fn layer_noop_id(_this: Id, _cmd: Sel, _arg: Id) {}
extern "C" fn layer_noop_bool(_this: Id, _cmd: Sel, _arg: bool) {}
extern "C" fn layer_noop_uint(_this: Id, _cmd: Sel, _arg: usize) {}
extern "C" fn layer_noop_float(_this: Id, _cmd: Sel, _arg: f64) {}

extern "C" fn layer_next_drawable(this: Id, _cmd: Sel) -> Id {
    let state = {
        let cloned = layer_defaults(this);
        let size = cloned.resolved_drawable_size();
        let mut id = 0;
        LAYERS.with_or_default(this, |l| {
            id = l.next_drawable_id;
            l.next_drawable_id = l.next_drawable_id.wrapping_add(1).max(1);
        });
        (cloned, size, id)
    };
    let (mut state, size, drawable_id) = state;
    let width = (size.width.round() as usize).clamp(1, 8192);
    let height = (size.height.round() as usize).clamp(1, 8192);
    static LOGGED_NEXT_DRAWABLE: AtomicBool = AtomicBool::new(false);
    if !LOGGED_NEXT_DRAWABLE.swap(true, Ordering::Relaxed) {
        tracing::info!(
            target: "unloved_metal::layer",
            width,
            height,
            pixel_format = state.pixel_format,
            drawable_id,
            "first CAMetalLayer nextDrawable"
        );
    }
    let texture = create_texture(TextureState {
        image: std::sync::Arc::new(Image::new(width, height, state.pixel_format)),
        usage: 0,
        storage_mode: 0,
        mipmap_levels: 1,
        sample_count: 1,
        label: String::new(),
        iosurface: 0,
    });
    let drawable = alloc_instance_of("CAMetalDrawable");
    DRAWABLES.insert(
        drawable,
        DrawableState {
            texture: texture as usize,
            layer: this as usize,
            drawable_id,
        },
    );
    state.device = state.device.max(1);
    drawable
}

// ---- CAMetalDrawable methods ----

extern "C" fn drawable_texture(this: Id, _cmd: Sel) -> Id {
    DRAWABLES
        .with(this, |d| d.texture as Id)
        .unwrap_or(ptr::null_mut())
}
extern "C" fn drawable_layer(this: Id, _cmd: Sel) -> Id {
    DRAWABLES
        .with(this, |d| d.layer as Id)
        .unwrap_or(ptr::null_mut())
}
extern "C" fn drawable_id(this: Id, _cmd: Sel) -> u64 {
    u64::from(DRAWABLES.with(this, |d| d.drawable_id).unwrap_or(0))
}
extern "C" fn drawable_present(this: Id, _cmd: Sel) {
    present_drawable(this);
}

/// Registers `CAMetalLayer` and `CAMetalDrawable`.
pub(crate) fn register_layer_classes() {
    let size = std::mem::size_of::<ObjcObject>();
    register_native_class(
        "CAMetalLayer",
        Some("CALayer"),
        size,
        &[
            ("init", layer_init as *const () as usize),
            ("device", layer_device as *const () as usize),
            ("setDevice:", layer_set_device as *const () as usize),
            ("pixelFormat", layer_pixel_format as *const () as usize),
            (
                "setPixelFormat:",
                layer_set_pixel_format as *const () as usize,
            ),
            ("drawableSize", layer_drawable_size as *const () as usize),
            (
                "setDrawableSize:",
                layer_set_drawable_size as *const () as usize,
            ),
            ("contentsScale", layer_contents_scale as *const () as usize),
            (
                "setContentsScale:",
                layer_set_contents_scale as *const () as usize,
            ),
            ("bounds", layer_bounds as *const () as usize),
            ("setBounds:", layer_set_bounds as *const () as usize),
            ("frame", layer_frame as *const () as usize),
            ("setFrame:", layer_set_frame as *const () as usize),
            (
                "framebufferOnly",
                layer_framebuffer_only as *const () as usize,
            ),
            (
                "setFramebufferOnly:",
                layer_set_framebuffer_only as *const () as usize,
            ),
            (
                "maximumDrawableCount",
                layer_maximum_drawables as *const () as usize,
            ),
            (
                "setMaximumDrawableCount:",
                layer_set_maximum_drawables as *const () as usize,
            ),
            ("label", layer_label as *const () as usize),
            ("setLabel:", layer_set_label as *const () as usize),
            ("nextDrawable", layer_next_drawable as *const () as usize),
            ("isOpaque", layer_opaque as *const () as usize),
            ("opaque", layer_opaque as *const () as usize),
            ("setOpaque:", layer_set_opaque as *const () as usize),
            (
                "presentsWithTransaction",
                layer_presents_with_transaction as *const () as usize,
            ),
            (
                "setPresentsWithTransaction:",
                layer_set_presents_with_transaction as *const () as usize,
            ),
            (
                "wantsExtendedDynamicRangeContent",
                layer_noop_bool as *const () as usize,
            ),
            (
                "setWantsExtendedDynamicRangeContent:",
                layer_noop_bool as *const () as usize,
            ),
            ("colorspace", layer_colorspace as *const () as usize),
            ("setColorspace:", layer_set_colorspace as *const () as usize),
            (
                "setEdgeAntialiasingMask:",
                layer_noop_uint as *const () as usize,
            ),
            (
                "setAllowsNextDrawableTimeout:",
                layer_noop_bool as *const () as usize,
            ),
            (
                "displaySyncEnabled",
                layer_display_sync_enabled as *const () as usize,
            ),
            (
                "setDisplaySyncEnabled:",
                layer_set_display_sync_enabled as *const () as usize,
            ),
            (
                "setFrameOnlyGeometryViewportClip:",
                layer_noop_bool as *const () as usize,
            ),
            ("setContentsGravity:", layer_noop_id as *const () as usize),
            (
                "setMagnificationFilter:",
                layer_noop_uint as *const () as usize,
            ),
            (
                "setMinificationFilter:",
                layer_noop_uint as *const () as usize,
            ),
            (
                "setRasterizationScale:",
                layer_noop_float as *const () as usize,
            ),
            (
                "setValidatesDrawables:",
                layer_noop_bool as *const () as usize,
            ),
            ("removeFromSuperlayer", layer_noop as *const () as usize),
        ],
        &[
            ("layer", layer_class_layer as *const () as usize),
            ("new", layer_new as *const () as usize),
        ],
    );
    register_native_class(
        "CAMetalDrawable",
        Some("NSObject"),
        size,
        &[
            ("texture", drawable_texture as *const () as usize),
            ("layer", drawable_layer as *const () as usize),
            ("drawableID", drawable_id as *const () as usize),
            ("present", drawable_present as *const () as usize),
            ("presentAtTime:", drawable_present as *const () as usize),
            (
                "presentAfterMinimumDuration:",
                drawable_present as *const () as usize,
            ),
        ],
        &[],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawable_size_follows_bounds_and_contents_scale() {
        crate::ensure_metal_initialized();
        let layer = alloc_instance_of("CAMetalLayer");
        LAYERS.insert(layer, LayerState::default());
        let mut size = layer_drawable_size(layer, ptr::null_mut());
        assert_eq!((size.width, size.height), (1000.0, 700.0));
        layer_set_bounds(layer, ptr::null_mut(), CGRect::with_size(200.0, 100.0));
        layer_set_contents_scale(layer, ptr::null_mut(), 2.0);
        size = layer_drawable_size(layer, ptr::null_mut());
        assert_eq!((size.width, size.height), (400.0, 200.0));
        // Explicit drawableSize wins over bounds * scale.
        layer_set_drawable_size(
            layer,
            ptr::null_mut(),
            CGSize {
                width: 64.0,
                height: 32.0,
            },
        );
        size = layer_drawable_size(layer, ptr::null_mut());
        assert_eq!((size.width, size.height), (64.0, 32.0));
    }

    #[test]
    fn next_drawable_uses_the_layer_format() {
        crate::ensure_metal_initialized();
        let layer = alloc_instance_of("CAMetalLayer");
        LAYERS.insert(
            layer,
            LayerState {
                drawable_size: Some(CGSize {
                    width: 32.0,
                    height: 16.0,
                }),
                ..LayerState::default()
            },
        );
        let drawable = layer_next_drawable(layer, ptr::null_mut());
        let texture = drawable_texture(drawable, ptr::null_mut());
        assert_eq!(TEXTURES.with(texture, |t| t.image.width), Some(32));
        assert_eq!(TEXTURES.with(texture, |t| t.image.height), Some(16));
        // Presenting publishes the texture contents as the latest frame.
        TEXTURES.with_mut(texture, |t| {
            std::sync::Arc::make_mut(&mut t.image).clear([1, 2, 3, 255])
        });
        drawable_present(drawable, ptr::null_mut());
        let frame = take_presented_frame().expect("frame published");
        assert_eq!((frame.width, frame.height), (32, 16));
        assert_eq!(&frame.rgba[..4], &[1, 2, 3, 255]);
    }
}

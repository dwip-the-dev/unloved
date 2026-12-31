//! CoreGraphics framework compatibility subsystem for Unloved.
//!
//! Implements `CGPoint`, `CGSize`, `CGRect`, `CGAffineTransform`,
//! `CGColorSpace`, `CGContext` (backed by `unloved_graphics::Framebuffer`),
//! `CGImage`, and basic `CGDisplay` metadata.

#![allow(clippy::not_unsafe_ptr_arg_deref)]

pub mod path_image;

use std::cell::Cell;
use std::ffi::{c_int, c_void};
use std::ptr;

use thiserror::Error;
use unloved_graphics::{Framebuffer, RgbaColor};

/// Errors produced by CoreGraphics compatibility APIs.
#[derive(Debug, Error)]
pub enum CoreGraphicsError {
    #[error("CoreGraphics API is not yet implemented: {0}")]
    NotImplemented(&'static str),
}

pub type CGFloat = f64;
pub type CGDirectDisplayID = u32;
pub type CGContextRef = *mut CGContext;
pub type CGColorSpaceRef = *const c_void;
pub type CGImageRef = *const c_void;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CGPoint {
    pub x: CGFloat,
    pub y: CGFloat,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CGSize {
    pub width: CGFloat,
    pub height: CGFloat,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CGRect {
    pub origin: CGPoint,
    pub size: CGSize,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CGAffineTransform {
    pub a: CGFloat,
    pub b: CGFloat,
    pub c: CGFloat,
    pub d: CGFloat,
    pub tx: CGFloat,
    pub ty: CGFloat,
}

#[unsafe(no_mangle)]
pub static CG_AFFINE_TRANSFORM_IDENTITY: CGAffineTransform = CGAffineTransform {
    a: 1.0,
    b: 0.0,
    c: 0.0,
    d: 1.0,
    tx: 0.0,
    ty: 0.0,
};

#[unsafe(no_mangle)]
pub static CG_RECT_ZERO: CGRect = CGRect {
    origin: CGPoint { x: 0.0, y: 0.0 },
    size: CGSize {
        width: 0.0,
        height: 0.0,
    },
};

#[derive(Clone, Copy)]
struct GState {
    fill: RgbaColor,
    stroke: RgbaColor,
    line_width: f64,
    ctm: CGAffineTransform,
}

impl Default for GState {
    fn default() -> Self {
        Self {
            fill: RgbaColor {
                r: 0,
                g: 0,
                b: 0,
                a: 255,
            },
            stroke: RgbaColor {
                r: 0,
                g: 0,
                b: 0,
                a: 255,
            },
            line_width: 1.0,
            ctm: CG_AFFINE_TRANSFORM_IDENTITY,
        }
    }
}

/// CoreGraphics 2D drawing context backed by an owned, borrowed [`Framebuffer`],
/// or a caller-supplied bitmap buffer (used by Skia's `CoreText` rasterizer).
pub struct CGContext {
    owned_fb: Option<Framebuffer>,
    borrowed_fb: *mut Framebuffer,
    ext_data: *mut u8,
    ext_width: usize,
    ext_height: usize,
    ext_bytes_per_row: usize,
    ext_bits_per_component: usize,
    ext_bitmap_info: u32,
    state: GState,
    stack: Vec<GState>,
}

impl CGContext {
    /// Creates a temporary context wrapping a borrowed [`Framebuffer`] (e.g. for `NSView::drawRect:`).
    #[must_use]
    pub fn from_borrowed_framebuffer(fb: &mut Framebuffer) -> Self {
        Self {
            owned_fb: None,
            borrowed_fb: fb as *mut Framebuffer,
            ext_data: ptr::null_mut(),
            ext_width: 0,
            ext_height: 0,
            ext_bytes_per_row: 0,
            ext_bits_per_component: 0,
            ext_bitmap_info: 0,
            state: GState::default(),
            stack: Vec::new(),
        }
    }

    /// Returns `(width, height)` of the backing target.
    #[must_use]
    pub fn target_size(&self) -> (usize, usize) {
        if !self.ext_data.is_null() {
            (self.ext_width, self.ext_height)
        } else if let Some(ref fb) = self.owned_fb {
            (fb.width(), fb.height())
        } else if !self.borrowed_fb.is_null() {
            let fb = unsafe { &*self.borrowed_fb };
            (fb.width(), fb.height())
        } else {
            (0, 0)
        }
    }

    /// Returns the current CTM (`CGAffineTransform`).
    #[must_use]
    pub fn ctm(&self) -> CGAffineTransform {
        self.state.ctm
    }

    /// Writes an anti-aliased glyph coverage pixel (`0.0..=1.0`) at top-left
    /// pixel coordinates `(x, y)` using the context's fill color and bitmap format.
    pub fn blend_glyph_pixel(&mut self, x: i32, y: i32, cov: f32) {
        if x < 0 || y < 0 || cov <= 0.0 {
            return;
        }
        let cov = cov.clamp(0.0, 1.0);
        let fill = self.state.fill;
        let (ux, uy) = (x as usize, y as usize);
        if !self.ext_data.is_null() {
            if ux >= self.ext_width || uy >= self.ext_height {
                return;
            }
            let bpc = self.ext_bits_per_component.max(8);
            let bpr = self.ext_bytes_per_row;
            if bpc != 8 {
                return;
            }
            let bpp = bpr.checked_div(self.ext_width).unwrap_or(0);
            let row_off = uy * bpr;
            let a = (cov * 255.0).round().clamp(0.0, 255.0) as u8;
            // Alpha-only or grayscale 1-byte bitmap.
            if bpp == 1 {
                let dst = unsafe { self.ext_data.add(row_off + ux) };
                let prev = unsafe { *dst };
                unsafe { *dst = prev.max(a) };
                return;
            }
            // BGRA / RGBA 4-byte bitmap (CoreGraphics premultiplied).
            if bpp >= 4 {
                let dst = unsafe { self.ext_data.add(row_off + ux * bpp) };
                let eff_a = f32::from(fill.a) / 255.0 * cov;
                let inv = 1.0 - eff_a;
                let byte_order = self.ext_bitmap_info & 0x7000; // kCGBitmapByteOrderMask
                let is_bgra = byte_order == 0x2000; // kCGBitmapByteOrder32Little (BGRA on x86_64)
                let (r_i, g_i, b_i, a_i) = if is_bgra { (2, 1, 0, 3) } else { (0, 1, 2, 3) };
                let pr = f32::from(fill.r) * eff_a;
                let pg = f32::from(fill.g) * eff_a;
                let pb = f32::from(fill.b) * eff_a;
                let pa = 255.0 * eff_a;
                unsafe {
                    let dr = f32::from(*dst.add(r_i));
                    let dg = f32::from(*dst.add(g_i));
                    let db = f32::from(*dst.add(b_i));
                    let da = f32::from(*dst.add(a_i));
                    *dst.add(r_i) = (pr + dr * inv).round().clamp(0.0, 255.0) as u8;
                    *dst.add(g_i) = (pg + dg * inv).round().clamp(0.0, 255.0) as u8;
                    *dst.add(b_i) = (pb + db * inv).round().clamp(0.0, 255.0) as u8;
                    *dst.add(a_i) = (pa + da * inv).round().clamp(0.0, 255.0) as u8;
                }
            }
            return;
        }
        if let Some(fb) = self.fb_mut() {
            let eff_a = (f32::from(fill.a) * cov).round().clamp(0.0, 255.0) as u8;
            if eff_a > 0 {
                fb.blend_pixel(
                    x as isize,
                    y as isize,
                    RgbaColor {
                        r: fill.r,
                        g: fill.g,
                        b: fill.b,
                        a: eff_a,
                    },
                );
            }
        }
    }

    fn fb_mut(&mut self) -> Option<&mut Framebuffer> {
        if let Some(ref mut fb) = self.owned_fb {
            Some(fb)
        } else if !self.borrowed_fb.is_null() {
            // SAFETY: Caller keeps borrowed framebuffer valid for the context's draw pass.
            Some(unsafe { &mut *self.borrowed_fb })
        } else {
            None
        }
    }
}

thread_local! {
    static CURRENT_CG_CONTEXT: Cell<*mut CGContext> = const { Cell::new(ptr::null_mut()) };
}

/// Sets the active thread-local `CGContext` used by AppKit drawing (`[NSColor setFill]`, `NSBezierPath`).
pub fn set_current_cg_context(ctx: *mut CGContext) {
    CURRENT_CG_CONTEXT.with(|c| c.set(ctx));
}

#[must_use]
pub fn current_cg_context() -> *mut CGContext {
    CURRENT_CG_CONTEXT.with(|c| c.get())
}

// ---- CGAffineTransform ----

pub extern "C" fn cg_affine_transform_make_scale(sx: CGFloat, sy: CGFloat) -> CGAffineTransform {
    CGAffineTransform {
        a: sx,
        b: 0.0,
        c: 0.0,
        d: sy,
        tx: 0.0,
        ty: 0.0,
    }
}

pub extern "C" fn cg_affine_transform_make_translation(
    tx: CGFloat,
    ty: CGFloat,
) -> CGAffineTransform {
    CGAffineTransform {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        tx,
        ty,
    }
}

pub extern "C" fn cg_affine_transform_scale(
    t: CGAffineTransform,
    sx: CGFloat,
    sy: CGFloat,
) -> CGAffineTransform {
    cg_affine_transform_concat(cg_affine_transform_make_scale(sx, sy), t)
}

pub extern "C" fn cg_affine_transform_translate(
    t: CGAffineTransform,
    tx: CGFloat,
    ty: CGFloat,
) -> CGAffineTransform {
    cg_affine_transform_concat(cg_affine_transform_make_translation(tx, ty), t)
}

pub extern "C" fn cg_size_apply_affine_transform(s: CGSize, t: CGAffineTransform) -> CGSize {
    CGSize {
        width: s.width * t.a + s.height * t.c,
        height: s.width * t.b + s.height * t.d,
    }
}

pub extern "C" fn cg_affine_transform_concat(
    t1: CGAffineTransform,
    t2: CGAffineTransform,
) -> CGAffineTransform {
    CGAffineTransform {
        a: t1.a * t2.a + t1.b * t2.c,
        b: t1.a * t2.b + t1.b * t2.d,
        c: t1.c * t2.a + t1.d * t2.c,
        d: t1.c * t2.b + t1.d * t2.d,
        tx: t1.tx * t2.a + t1.ty * t2.c + t2.tx,
        ty: t1.tx * t2.b + t1.ty * t2.d + t2.ty,
    }
}

pub extern "C" fn cg_affine_transform_is_identity(t: CGAffineTransform) -> bool {
    t == CG_AFFINE_TRANSFORM_IDENTITY
}

pub extern "C" fn cg_affine_transform_invert(t: CGAffineTransform) -> CGAffineTransform {
    let det = t.a * t.d - t.b * t.c;
    if det.abs() < f64::EPSILON {
        return t;
    }
    let inv = 1.0 / det;
    CGAffineTransform {
        a: t.d * inv,
        b: -t.b * inv,
        c: -t.c * inv,
        d: t.a * inv,
        tx: (t.c * t.ty - t.d * t.tx) * inv,
        ty: (t.b * t.tx - t.a * t.ty) * inv,
    }
}

// ---- CGColorSpace & CGContext ----

static DEVICE_RGB_TOKEN: usize = 1;
static K_CG_COLOR_SPACE_SRGB: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

fn cg_color_space_srgb_sym() -> usize {
    *K_CG_COLOR_SPACE_SRGB
        .get_or_init(|| unloved_corefoundation::cfstring_from_str("kCGColorSpaceSRGB") as usize)
}

#[repr(C)]
pub struct CGColorObj {
    pub r: CGFloat,
    pub g: CGFloat,
    pub b: CGFloat,
    pub a: CGFloat,
}

pub extern "C" fn cg_color_space_create_device_rgb() -> CGColorSpaceRef {
    (&raw const DEVICE_RGB_TOKEN).cast()
}

pub extern "C" fn cg_color_space_create_with_name(_name: *const c_void) -> CGColorSpaceRef {
    (&raw const DEVICE_RGB_TOKEN).cast()
}

pub extern "C" fn cg_color_space_release(_cs: CGColorSpaceRef) {}

pub extern "C" fn cg_color_create_generic_rgb(
    r: CGFloat,
    g: CGFloat,
    b: CGFloat,
    a: CGFloat,
) -> *mut CGColorObj {
    Box::into_raw(Box::new(CGColorObj { r, g, b, a }))
}

/// # Safety
/// `components` must be null or point to 4 RGBA floats.
pub unsafe extern "C" fn cg_color_create(
    _space: CGColorSpaceRef,
    components: *const CGFloat,
) -> *mut CGColorObj {
    let (r, g, b, a) = if components.is_null() {
        (0.0, 0.0, 0.0, 1.0)
    } else {
        // SAFETY: RGBA components array has 4 entries for RGB colorspace.
        unsafe {
            (
                *components,
                *components.add(1),
                *components.add(2),
                *components.add(3),
            )
        }
    };
    cg_color_create_generic_rgb(r, g, b, a)
}

pub extern "C" fn cg_color_release(color: *mut CGColorObj) {
    if !color.is_null() {
        // SAFETY: `color` allocated by `cg_color_create_generic_rgb`.
        unsafe { drop(Box::from_raw(color)) };
    }
}

pub extern "C" fn cg_context_set_fill_color_with_color(
    ctx: CGContextRef,
    color: *const CGColorObj,
) {
    if !color.is_null() {
        // SAFETY: Caller passes valid `CGColorObj`.
        let c = unsafe { &*color };
        cg_context_set_rgb_fill_color(ctx, c.r, c.g, c.b, c.a);
    }
}

pub extern "C" fn cg_context_noop_u32(_ctx: CGContextRef, _arg: u32) {}

pub extern "C" fn cg_bitmap_context_create(
    data: *mut c_void,
    width: usize,
    height: usize,
    bits_per_component: usize,
    bytes_per_row: usize,
    _space: CGColorSpaceRef,
    bitmap_info: u32,
) -> CGContextRef {
    let owned_fb = if data.is_null() {
        Some(Framebuffer::new(width.max(1), height.max(1)))
    } else {
        None
    };
    let eff_bpr = if bytes_per_row > 0 {
        bytes_per_row
    } else {
        width.saturating_mul(4)
    };
    Box::into_raw(Box::new(CGContext {
        owned_fb,
        borrowed_fb: ptr::null_mut(),
        ext_data: data.cast::<u8>(),
        ext_width: width,
        ext_height: height,
        ext_bytes_per_row: eff_bpr,
        ext_bits_per_component: bits_per_component.max(8),
        ext_bitmap_info: bitmap_info,
        state: GState::default(),
        stack: Vec::new(),
    }))
}

pub extern "C" fn cg_context_release(ctx: CGContextRef) {
    if !ctx.is_null() {
        // SAFETY: `ctx` was allocated via `Box::into_raw`.
        unsafe { drop(Box::from_raw(ctx)) };
    }
}

pub extern "C" fn cg_context_save_gstate(ctx: CGContextRef) {
    if ctx.is_null() {
        return;
    }
    // SAFETY: Caller passes valid `CGContextRef`.
    let c = unsafe { &mut *ctx };
    c.stack.push(c.state);
}

pub extern "C" fn cg_context_restore_gstate(ctx: CGContextRef) {
    if ctx.is_null() {
        return;
    }
    // SAFETY: Caller passes valid `CGContextRef`.
    let c = unsafe { &mut *ctx };
    if let Some(prev) = c.stack.pop() {
        c.state = prev;
    }
}

pub extern "C" fn cg_context_set_rgb_fill_color(
    ctx: CGContextRef,
    r: CGFloat,
    g: CGFloat,
    b: CGFloat,
    a: CGFloat,
) {
    if ctx.is_null() {
        return;
    }
    // SAFETY: Caller passes valid `CGContextRef`.
    unsafe { (*ctx).state.fill = RgbaColor::from_f64(r, g, b, a) };
}

pub extern "C" fn cg_context_set_rgb_stroke_color(
    ctx: CGContextRef,
    r: CGFloat,
    g: CGFloat,
    b: CGFloat,
    a: CGFloat,
) {
    if ctx.is_null() {
        return;
    }
    // SAFETY: Caller passes valid `CGContextRef`.
    unsafe { (*ctx).state.stroke = RgbaColor::from_f64(r, g, b, a) };
}

pub extern "C" fn cg_context_set_line_width(ctx: CGContextRef, width: CGFloat) {
    if !ctx.is_null() {
        // SAFETY: Caller passes valid `CGContextRef`.
        unsafe { (*ctx).state.line_width = width };
    }
}

pub extern "C" fn cg_context_translate_ctm(ctx: CGContextRef, tx: CGFloat, ty: CGFloat) {
    if !ctx.is_null() {
        // SAFETY: Caller passes valid `CGContextRef`.
        let c = unsafe { &mut *ctx };
        c.state.ctm =
            cg_affine_transform_concat(cg_affine_transform_make_translation(tx, ty), c.state.ctm);
    }
}

pub extern "C" fn cg_context_scale_ctm(ctx: CGContextRef, sx: CGFloat, sy: CGFloat) {
    if !ctx.is_null() {
        // SAFETY: Caller passes valid `CGContextRef`.
        let c = unsafe { &mut *ctx };
        c.state.ctm =
            cg_affine_transform_concat(cg_affine_transform_make_scale(sx, sy), c.state.ctm);
    }
}

pub extern "C" fn cg_context_fill_rect(ctx: CGContextRef, rect: CGRect) {
    if ctx.is_null() {
        return;
    }
    // SAFETY: Caller passes valid `CGContextRef`.
    let c = unsafe { &mut *ctx };
    let color = c.state.fill;
    let ctm = c.state.ctm;
    let x = (rect.origin.x * ctm.a + ctm.tx).round() as isize;
    let y = (rect.origin.y * ctm.d + ctm.ty).round() as isize;
    let w = (rect.size.width * ctm.a).round() as isize;
    let h = (rect.size.height * ctm.d).round() as isize;
    if let Some(fb) = c.fb_mut() {
        // Flip Cocoa bottom-left Y coordinates to top-left framebuffer Y coordinates.
        let flipped_y = (fb.height() as isize) - y - h;
        fb.fill_rect(x, flipped_y, w, h, color);
    }
}

pub extern "C" fn cg_context_stroke_rect(ctx: CGContextRef, rect: CGRect) {
    if ctx.is_null() {
        return;
    }
    // SAFETY: Caller passes valid `CGContextRef`.
    let c = unsafe { &mut *ctx };
    let color = c.state.stroke;
    let lw = c.state.line_width.round() as isize;
    let ctm = c.state.ctm;
    let x = (rect.origin.x * ctm.a + ctm.tx).round() as isize;
    let y = (rect.origin.y * ctm.d + ctm.ty).round() as isize;
    let w = (rect.size.width * ctm.a).round() as isize;
    let h = (rect.size.height * ctm.d).round() as isize;
    if let Some(fb) = c.fb_mut() {
        let flipped_y = (fb.height() as isize) - y - h;
        fb.stroke_rect(x, flipped_y, w, h, lw, color);
    }
}

pub extern "C" fn cg_context_clear_rect(ctx: CGContextRef, rect: CGRect) {
    if ctx.is_null() {
        return;
    }
    // SAFETY: Caller passes valid `CGContextRef`.
    let c = unsafe { &mut *ctx };
    let ctm = c.state.ctm;
    let x = (rect.origin.x * ctm.a + ctm.tx).round() as isize;
    let y = (rect.origin.y * ctm.d + ctm.ty).round() as isize;
    let w = (rect.size.width * ctm.a).round() as isize;
    let h = (rect.size.height * ctm.d).round() as isize;
    if let Some(fb) = c.fb_mut() {
        let flipped_y = (fb.height() as isize) - y - h;
        fb.fill_rect(
            x,
            flipped_y,
            w,
            h,
            RgbaColor {
                r: 255,
                g: 255,
                b: 255,
                a: 255,
            },
        );
    }
}

// ---- CGDisplay ----

pub extern "C" fn cg_main_display_id() -> CGDirectDisplayID {
    1
}

pub extern "C" fn cg_display_pixels_wide(_display: CGDirectDisplayID) -> usize {
    1920
}

pub extern "C" fn cg_display_pixels_high(_display: CGDirectDisplayID) -> usize {
    1080
}

pub extern "C" fn cg_display_bounds(_display: CGDirectDisplayID) -> CGRect {
    CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size: CGSize {
            width: 1920.0,
            height: 1080.0,
        },
    }
}

pub extern "C" fn cg_display_is_active(_display: CGDirectDisplayID) -> c_int {
    1
}

/// Resolves CoreGraphics framework symbols (`CoreGraphics.framework`).
#[must_use]
pub fn resolve_coregraphics_symbol(symbol_name: &str) -> Option<usize> {
    let normalized = symbol_name.strip_prefix('_').unwrap_or(symbol_name);
    let addr: usize = match normalized {
        "CGAffineTransformIdentity" => (&raw const CG_AFFINE_TRANSFORM_IDENTITY) as usize,
        "CGRectZero" => (&raw const CG_RECT_ZERO) as usize,
        "CGRectNull" => (&raw const path_image::CG_RECT_NULL) as usize,
        "CGSizeZero" => (&raw const path_image::CG_SIZE_ZERO) as usize,
        "CGRectIsNull" => path_image::cg_rect_is_null as *const () as usize,
        "CGRectIsEmpty" => path_image::cg_rect_is_empty as *const () as usize,
        "CGRectIntersectsRect" => path_image::cg_rect_intersects_rect as *const () as usize,
        "CGRectOffset" => path_image::cg_rect_offset as *const () as usize,
        "CGRectUnion" => path_image::cg_rect_union as *const () as usize,
        "CGRectEqualToRect" => path_image::cg_rect_equal_to_rect as *const () as usize,
        "CGRectContainsPoint" => path_image::cg_rect_contains_point as *const () as usize,
        "CGRectIntersection" => path_image::cg_rect_intersection as *const () as usize,
        "CGRectApplyAffineTransform" => {
            path_image::cg_rect_apply_affine_transform as *const () as usize
        }
        "CGSizeApplyAffineTransform" => cg_size_apply_affine_transform as *const () as usize,
        "CGPathCreateMutable" => path_image::cg_path_create_mutable as *const () as usize,
        "CGPathRelease" => path_image::cg_path_release as *const () as usize,
        "CGPathMoveToPoint" => path_image::cg_path_move_to_point as *const () as usize,
        "CGPathAddLineToPoint" => path_image::cg_path_add_line_to_point as *const () as usize,
        "CGPathAddCurveToPoint" => path_image::cg_path_add_curve_to_point as *const () as usize,
        "CGPathCloseSubpath" => path_image::cg_path_close_subpath as *const () as usize,
        "CGPathCreateWithRect" => path_image::cg_path_create_with_rect as *const () as usize,
        "CGPathCreateWithEllipseInRect" => {
            path_image::cg_path_create_with_ellipse_in_rect as *const () as usize
        }
        "CGPathCreateCopyByTransformingPath" => {
            path_image::cg_path_create_copy_by_transforming as *const () as usize
        }
        "CGPathIsEmpty" => path_image::cg_path_is_empty as *const () as usize,
        "CGPathGetBoundingBox" => path_image::cg_path_get_bounding_box as *const () as usize,
        "CGPathApply" => path_image::cg_path_apply as *const () as usize,
        "CGDataProviderCreateWithData" => {
            path_image::cg_data_provider_create_with_data as *const () as usize
        }
        "CGContextSetGrayFillColor" => {
            path_image::cg_context_set_gray_fill_color as *const () as usize
        }
        "CGContextSetTextMatrix" => path_image::cg_context_set_text_matrix as *const () as usize,
        "CGContextAddPath" => path_image::cg_context_add_path as *const () as usize,
        "CGContextIsPathEmpty" => path_image::cg_context_is_path_empty as *const () as usize,
        "CGContextRotateCTM" | "CGContextSetFontSize" => {
            cg_context_rotate_or_size as *const () as usize
        }
        "CGContextSetFont" => cg_context_noop_ptr as *const () as usize,
        "CGContextStrokeRectWithWidth" => cg_context_stroke_rect_with_width as *const () as usize,
        "CGContextConvertPointToDeviceSpace" | "CGContextConvertPointToUserSpace" => {
            cg_context_convert_point_identity as *const () as usize
        }
        "CGContextSetTextDrawingMode" => cg_context_noop_u32 as *const () as usize,
        "CGContextDrawImage" => path_image::cg_context_draw_image as *const () as usize,
        "CGAffineTransformMakeScale" => cg_affine_transform_make_scale as *const () as usize,
        "CGAffineTransformScale" => cg_affine_transform_scale as *const () as usize,
        "CGAffineTransformMakeTranslation" => {
            cg_affine_transform_make_translation as *const () as usize
        }
        "CGAffineTransformTranslate" => cg_affine_transform_translate as *const () as usize,
        "CGAffineTransformConcat" => cg_affine_transform_concat as *const () as usize,
        "CGAffineTransformIsIdentity" => cg_affine_transform_is_identity as *const () as usize,
        "CGAffineTransformInvert" => cg_affine_transform_invert as *const () as usize,
        "kCGColorSpaceSRGB" => cg_color_space_srgb_sym(),
        "CGColorSpaceCreateDeviceRGB" => cg_color_space_create_device_rgb as *const () as usize,
        "CGColorSpaceCreateWithName" | "CGColorSpaceCreateICCBased" => {
            cg_color_space_create_with_name as *const () as usize
        }
        "CGColorSpaceRelease" => cg_color_space_release as *const () as usize,
        "CGColorCreate" => cg_color_create as *const () as usize,
        "CGColorCreateGenericRGB" => cg_color_create_generic_rgb as *const () as usize,
        "CGColorRelease" => cg_color_release as *const () as usize,
        "CGColorGetColorSpace" => cg_color_get_color_space as *const () as usize,
        "CGColorSpaceCopyName" => cg_color_space_copy_name as *const () as usize,
        "CGEventCreateKeyboardEvent" => cg_event_noop_null as *const () as usize,
        "CGEventPost" => cg_event_noop_void as *const () as usize,
        "CGEventSetFlags" => cg_event_noop_void as *const () as usize,
        "CGEventSourceCreate" => cg_event_noop_null as *const () as usize,
        "CGEventSourceSecondsSinceLastEventType" => cg_event_zero_f64 as *const () as usize,
        "CGEventSourceSetLocalEventsFilterDuringSuppressionState" => {
            cg_event_noop_void as *const () as usize
        }
        "CGWindowListCopyWindowInfo" => cg_window_list_copy_info as *const () as usize,
        "CGContextSetFillColorWithColor" => {
            cg_context_set_fill_color_with_color as *const () as usize
        }
        "CGContextSetShouldAntialias"
        | "CGContextSetBlendMode"
        | "CGContextSetShouldSmoothFonts"
        | "CGContextSetAllowsFontSubpixelPositioning"
        | "CGContextSetAllowsFontSubpixelQuantization"
        | "CGContextSetShouldSubpixelPositionFonts"
        | "CGContextSetShouldSubpixelQuantizeFonts" => cg_context_noop_u32 as *const () as usize,
        "CGBitmapContextCreate" => cg_bitmap_context_create as *const () as usize,
        "CGContextRelease" => cg_context_release as *const () as usize,
        "CGContextSaveGState" => cg_context_save_gstate as *const () as usize,
        "CGContextRestoreGState" => cg_context_restore_gstate as *const () as usize,
        "CGContextSetRGBFillColor" => cg_context_set_rgb_fill_color as *const () as usize,
        "CGContextSetRGBStrokeColor" => cg_context_set_rgb_stroke_color as *const () as usize,
        "CGContextSetLineWidth" => cg_context_set_line_width as *const () as usize,
        "CGContextTranslateCTM" => cg_context_translate_ctm as *const () as usize,
        "CGContextScaleCTM" => cg_context_scale_ctm as *const () as usize,
        "CGContextFillRect" => cg_context_fill_rect as *const () as usize,
        "CGContextStrokeRect" => cg_context_stroke_rect as *const () as usize,
        "CGContextClearRect" => cg_context_clear_rect as *const () as usize,
        "CGMainDisplayID" => cg_main_display_id as *const () as usize,
        "CGDisplayPixelsWide" => cg_display_pixels_wide as *const () as usize,
        "CGDisplayPixelsHigh" => cg_display_pixels_high as *const () as usize,
        "CGDisplayBounds" => cg_display_bounds as *const () as usize,
        "CGDisplayIsActive" => cg_display_is_active as *const () as usize,
        _ => return None,
    };
    Some(addr)
}

extern "C" fn cg_color_get_color_space(_color: *const c_void) -> *const c_void {
    cg_color_space_create_device_rgb()
}

extern "C" fn cg_color_space_copy_name(_space: *const c_void) -> *const c_void {
    unloved_corefoundation::cfstring_from_str("kCGColorSpaceSRGB")
}

extern "C" fn cg_event_noop_null() -> *const c_void {
    ptr::null()
}

extern "C" fn cg_event_noop_void() {}

extern "C" fn cg_event_zero_f64() -> f64 {
    0.0
}

extern "C" fn cg_window_list_copy_info(_options: u32, _relative_to: u32) -> *const c_void {
    unsafe { unloved_corefoundation::cf_array_create(ptr::null(), ptr::null(), 0, ptr::null()) }
}

extern "C" fn cg_context_rotate_or_size(_ctx: CGContextRef, _v: CGFloat) {}

extern "C" fn cg_context_noop_ptr(_ctx: CGContextRef, _p: *const c_void) {}

extern "C" fn cg_context_stroke_rect_with_width(ctx: CGContextRef, rect: CGRect, width: CGFloat) {
    cg_context_set_line_width(ctx, width);
    cg_context_stroke_rect(ctx, rect);
}

extern "C" fn cg_context_convert_point_identity(_ctx: CGContextRef, p: CGPoint) -> CGPoint {
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cgcontext_fills_flipped_cocoa_rect() {
        let mut fb = Framebuffer::new(100, 100);
        let mut ctx = CGContext::from_borrowed_framebuffer(&mut fb);
        cg_context_set_rgb_fill_color(&raw mut ctx, 1.0, 0.0, 0.0, 1.0);
        cg_context_fill_rect(
            &raw mut ctx,
            CGRect {
                origin: CGPoint { x: 10.0, y: 10.0 },
                size: CGSize {
                    width: 20.0,
                    height: 20.0,
                },
            },
        );
        // Cocoa y=10..30 flips to Linux y=70..90.
        assert_eq!(fb.pixels()[75 * 100 + 15], 0x00ff_0000);
    }
}

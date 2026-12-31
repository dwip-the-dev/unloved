//! CoreGraphics paths (`CGPath`), data providers (`CGDataProvider`), bitmap
//! images (`CGImage`), geometry helpers (`CGRect*`), and text drawing state.

use std::ffi::c_void;
use std::ptr;

use crate::{CGAffineTransform, CGContext, CGContextRef, CGFloat, CGPoint, CGRect, CGSize};

pub static CG_SIZE_ZERO: CGSize = CGSize {
    width: 0.0,
    height: 0.0,
};

pub static CG_RECT_NULL: CGRect = CGRect {
    origin: CGPoint {
        x: f64::INFINITY,
        y: f64::INFINITY,
    },
    size: CGSize {
        width: 0.0,
        height: 0.0,
    },
};

#[derive(Clone, Copy)]
pub enum PathElem {
    MoveTo(CGPoint),
    LineTo(CGPoint),
    CurveTo(CGPoint, CGPoint, CGPoint),
    Close,
}

#[repr(C)]
#[derive(Default)]
pub struct CGPath {
    pub elements: Vec<PathElem>,
}

#[repr(C)]
pub struct CGDataProvider {
    pub bytes: Vec<u8>,
}

#[repr(C)]
pub struct CGImageObj {
    pub width: usize,
    pub height: usize,
    pub bytes_per_row: usize,
    pub data: Vec<u8>,
}

#[repr(C)]
pub struct CGPathElementC {
    pub element_type: u32,
    pub points: *mut CGPoint,
}

pub extern "C" fn cg_path_create_mutable() -> *mut CGPath {
    Box::into_raw(Box::new(CGPath::default()))
}

pub extern "C" fn cg_path_release(path: *mut CGPath) {
    if !path.is_null() {
        // SAFETY: Allocated by `Box::into_raw`.
        unsafe { drop(Box::from_raw(path)) };
    }
}

pub extern "C" fn cg_path_move_to_point(
    path: *mut CGPath,
    transform: *const CGAffineTransform,
    x: CGFloat,
    y: CGFloat,
) {
    if path.is_null() {
        return;
    }
    let pt = apply_xform(transform, CGPoint { x, y });
    unsafe { (*path).elements.push(PathElem::MoveTo(pt)) };
}

pub extern "C" fn cg_path_add_line_to_point(
    path: *mut CGPath,
    transform: *const CGAffineTransform,
    x: CGFloat,
    y: CGFloat,
) {
    if path.is_null() {
        return;
    }
    let pt = apply_xform(transform, CGPoint { x, y });
    unsafe { (*path).elements.push(PathElem::LineTo(pt)) };
}

pub extern "C" fn cg_path_add_curve_to_point(
    path: *mut CGPath,
    transform: *const CGAffineTransform,
    cp1x: CGFloat,
    cp1y: CGFloat,
    cp2x: CGFloat,
    cp2y: CGFloat,
    x: CGFloat,
    y: CGFloat,
) {
    if path.is_null() {
        return;
    }
    let p1 = apply_xform(transform, CGPoint { x: cp1x, y: cp1y });
    let p2 = apply_xform(transform, CGPoint { x: cp2x, y: cp2y });
    let p3 = apply_xform(transform, CGPoint { x, y });
    unsafe { (*path).elements.push(PathElem::CurveTo(p1, p2, p3)) };
}

pub extern "C" fn cg_path_close_subpath(path: *mut CGPath) {
    if !path.is_null() {
        unsafe { (*path).elements.push(PathElem::Close) };
    }
}

pub extern "C" fn cg_path_create_with_rect(
    rect: CGRect,
    transform: *const CGAffineTransform,
) -> *mut CGPath {
    let p = cg_path_create_mutable();
    let x0 = rect.origin.x;
    let y0 = rect.origin.y;
    let x1 = x0 + rect.size.width;
    let y1 = y0 + rect.size.height;
    cg_path_move_to_point(p, transform, x0, y0);
    cg_path_add_line_to_point(p, transform, x1, y0);
    cg_path_add_line_to_point(p, transform, x1, y1);
    cg_path_add_line_to_point(p, transform, x0, y1);
    cg_path_close_subpath(p);
    p
}

pub extern "C" fn cg_path_create_copy_by_transforming(
    path: *const CGPath,
    transform: *const CGAffineTransform,
) -> *mut CGPath {
    let out = cg_path_create_mutable();
    if path.is_null() {
        return out;
    }
    let src = unsafe { &*path };
    for &elem in &src.elements {
        let mapped = match elem {
            PathElem::MoveTo(p) => PathElem::MoveTo(apply_xform(transform, p)),
            PathElem::LineTo(p) => PathElem::LineTo(apply_xform(transform, p)),
            PathElem::CurveTo(a, b, c) => PathElem::CurveTo(
                apply_xform(transform, a),
                apply_xform(transform, b),
                apply_xform(transform, c),
            ),
            PathElem::Close => PathElem::Close,
        };
        unsafe { (*out).elements.push(mapped) };
    }
    out
}

pub extern "C" fn cg_path_is_empty(path: *const CGPath) -> bool {
    if path.is_null() {
        return true;
    }
    unsafe { (*path).elements.is_empty() }
}

pub extern "C" fn cg_path_get_bounding_box(path: *const CGPath) -> CGRect {
    if path.is_null() {
        return CG_RECT_NULL;
    }
    let elems = unsafe { &(*path).elements };
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for &el in elems {
        let pts: &[CGPoint] = match el {
            PathElem::MoveTo(p) | PathElem::LineTo(p) => &[p],
            PathElem::CurveTo(a, b, c) => &[a, b, c],
            PathElem::Close => &[],
        };
        for p in pts {
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
    }
    if min_x.is_infinite() {
        return CG_RECT_NULL;
    }
    CGRect {
        origin: CGPoint { x: min_x, y: min_y },
        size: CGSize {
            width: max_x - min_x,
            height: max_y - min_y,
        },
    }
}

pub extern "C" fn cg_path_apply(
    path: *const CGPath,
    info: *mut c_void,
    function: Option<unsafe extern "C" fn(*mut c_void, *const CGPathElementC)>,
) {
    let (Some(f), false) = (function, path.is_null()) else {
        return;
    };
    let elems = unsafe { &(*path).elements };
    for &el in elems {
        let mut buf = [CGPoint::default(); 3];
        let typ = match el {
            PathElem::MoveTo(p) => {
                buf[0] = p;
                0
            }
            PathElem::LineTo(p) => {
                buf[0] = p;
                1
            }
            PathElem::CurveTo(a, b, c) => {
                buf[0] = a;
                buf[1] = b;
                buf[2] = c;
                3
            }
            PathElem::Close => 4,
        };
        let c_elem = CGPathElementC {
            element_type: typ,
            points: buf.as_mut_ptr(),
        };
        unsafe { f(info, &raw const c_elem) };
    }
}

fn apply_xform(t: *const CGAffineTransform, p: CGPoint) -> CGPoint {
    if t.is_null() {
        return p;
    }
    let m = unsafe { &*t };
    CGPoint {
        x: m.a * p.x + m.c * p.y + m.tx,
        y: m.b * p.x + m.d * p.y + m.ty,
    }
}

pub extern "C" fn cg_rect_is_null(r: CGRect) -> bool {
    r.origin.x.is_infinite() || r.origin.y.is_infinite()
}

pub extern "C" fn cg_rect_equal_to_rect(a: CGRect, b: CGRect) -> bool {
    a == b
}

pub extern "C" fn cg_rect_contains_point(r: CGRect, p: CGPoint) -> bool {
    p.x >= r.origin.x
        && p.x < r.origin.x + r.size.width
        && p.y >= r.origin.y
        && p.y < r.origin.y + r.size.height
}

pub extern "C" fn cg_rect_is_empty(r: CGRect) -> bool {
    cg_rect_is_null(r) || r.size.width <= 0.0 || r.size.height <= 0.0
}

pub extern "C" fn cg_rect_intersects_rect(a: CGRect, b: CGRect) -> bool {
    !cg_rect_is_empty(cg_rect_intersection(a, b))
}

pub extern "C" fn cg_rect_offset(r: CGRect, dx: CGFloat, dy: CGFloat) -> CGRect {
    if cg_rect_is_null(r) {
        return r;
    }
    CGRect {
        origin: CGPoint {
            x: r.origin.x + dx,
            y: r.origin.y + dy,
        },
        size: r.size,
    }
}

pub extern "C" fn cg_rect_union(a: CGRect, b: CGRect) -> CGRect {
    if cg_rect_is_null(a) {
        return b;
    }
    if cg_rect_is_null(b) {
        return a;
    }
    let x0 = a.origin.x.min(b.origin.x);
    let y0 = a.origin.y.min(b.origin.y);
    let x1 = (a.origin.x + a.size.width).max(b.origin.x + b.size.width);
    let y1 = (a.origin.y + a.size.height).max(b.origin.y + b.size.height);
    CGRect {
        origin: CGPoint { x: x0, y: y0 },
        size: CGSize {
            width: x1 - x0,
            height: y1 - y0,
        },
    }
}

pub extern "C" fn cg_path_create_with_ellipse_in_rect(
    rect: CGRect,
    transform: *const CGAffineTransform,
) -> *const c_void {
    cg_path_create_with_rect(rect, transform).cast()
}

pub extern "C" fn cg_rect_intersection(a: CGRect, b: CGRect) -> CGRect {
    let x0 = a.origin.x.max(b.origin.x);
    let y0 = a.origin.y.max(b.origin.y);
    let x1 = (a.origin.x + a.size.width).min(b.origin.x + b.size.width);
    let y1 = (a.origin.y + a.size.height).min(b.origin.y + b.size.height);
    if x1 <= x0 || y1 <= y0 {
        return CG_RECT_NULL;
    }
    CGRect {
        origin: CGPoint { x: x0, y: y0 },
        size: CGSize {
            width: x1 - x0,
            height: y1 - y0,
        },
    }
}

pub extern "C" fn cg_rect_apply_affine_transform(r: CGRect, t: CGAffineTransform) -> CGRect {
    let corners = [
        apply_xform(&raw const t, r.origin),
        apply_xform(
            &raw const t,
            CGPoint {
                x: r.origin.x + r.size.width,
                y: r.origin.y,
            },
        ),
        apply_xform(
            &raw const t,
            CGPoint {
                x: r.origin.x,
                y: r.origin.y + r.size.height,
            },
        ),
        apply_xform(
            &raw const t,
            CGPoint {
                x: r.origin.x + r.size.width,
                y: r.origin.y + r.size.height,
            },
        ),
    ];
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for c in corners {
        min_x = min_x.min(c.x);
        min_y = min_y.min(c.y);
        max_x = max_x.max(c.x);
        max_y = max_y.max(c.y);
    }
    CGRect {
        origin: CGPoint { x: min_x, y: min_y },
        size: CGSize {
            width: max_x - min_x,
            height: max_y - min_y,
        },
    }
}

/// # Safety
/// `data` must be readable for `size` bytes when non-null.
pub unsafe extern "C" fn cg_data_provider_create_with_data(
    _info: *mut c_void,
    data: *const u8,
    size: usize,
    _release: *const c_void,
) -> *mut CGDataProvider {
    let bytes = if !data.is_null() && size > 0 {
        unsafe { std::slice::from_raw_parts(data, size) }.to_vec()
    } else {
        Vec::new()
    };
    Box::into_raw(Box::new(CGDataProvider { bytes }))
}

pub extern "C" fn cg_context_set_gray_fill_color(ctx: CGContextRef, gray: CGFloat, alpha: CGFloat) {
    crate::cg_context_set_rgb_fill_color(ctx, gray, gray, gray, alpha);
}

pub extern "C" fn cg_context_set_text_matrix(_ctx: CGContextRef, _t: CGAffineTransform) {}

pub extern "C" fn cg_context_add_path(_ctx: CGContextRef, _path: *const c_void) {}

pub extern "C" fn cg_context_is_path_empty(_ctx: CGContextRef) -> bool {
    true
}

pub extern "C" fn cg_context_draw_image(
    _ctx: CGContextRef,
    _rect: CGRect,
    _image: *const CGImageObj,
) {
    let _ = ptr::null::<CGContext>();
}

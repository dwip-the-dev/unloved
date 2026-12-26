//! Software 2D renderer for `unloved-swiftui` using `ab_glyph` for crisp
//! anti-aliased system typography plus alpha-blended rounded rectangles,
//! borders, dividers, and scrolling clips.

use std::sync::OnceLock;

use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};
use unloved_graphics::Framebuffer;

use crate::{LayoutRect, SwiftColor};

const FONT_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
];

fn system_font_bytes() -> Option<&'static [u8]> {
    static BYTES: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    BYTES
        .get_or_init(|| {
            for path in FONT_CANDIDATES {
                if let Ok(data) = std::fs::read(path) {
                    if FontRef::try_from_slice(&data).is_ok() {
                        return Some(data);
                    }
                }
            }
            None
        })
        .as_deref()
}

fn system_font() -> Option<FontRef<'static>> {
    system_font_bytes().and_then(|b| FontRef::try_from_slice(b).ok())
}

/// Blends an ARGB color `(a, r, g, b)` onto pixel `dst` (`0x00RRGGBB`).
#[inline]
pub fn blend_pixel_u32(dst: u32, r: u8, g: u8, b: u8, alpha: u8) -> u32 {
    if alpha == 0 {
        return dst;
    }
    if alpha == 255 {
        return (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b);
    }
    let a = u32::from(alpha);
    let inv = 255 - a;
    let dr = (dst >> 16) & 0xFF;
    let dg = (dst >> 8) & 0xFF;
    let db = dst & 0xFF;
    let nr = (u32::from(r) * a + dr * inv + 127) / 255;
    let ng = (u32::from(g) * a + dg * inv + 127) / 255;
    let nb = (u32::from(b) * a + db * inv + 127) / 255;
    (nr << 16) | (ng << 8) | nb
}

fn color_parts(c: SwiftColor) -> (u8, u8, u8, u8) {
    (
        (c.r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (c.g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (c.b.clamp(0.0, 1.0) * 255.0).round() as u8,
        (c.a.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

/// Fills an axis-aligned rectangle with alpha blending.
pub fn fill_rect_alpha(fb: &mut Framebuffer, r: LayoutRect, color: SwiftColor) {
    let (cr, cg, cb, ca) = color_parts(color);
    if ca == 0 {
        return;
    }
    let w = fb.width();
    let h = fb.height();
    let x0 = r.x.max(0.0).floor() as usize;
    let y0 = r.y.max(0.0).floor() as usize;
    let x1 = (r.x + r.w).max(0.0).ceil().min(w as f64) as usize;
    let y1 = (r.y + r.h).max(0.0).ceil().min(h as f64) as usize;
    let pixels = fb.pixels_mut();
    for y in y0..y1 {
        let row = y * w;
        for x in x0..x1 {
            pixels[row + x] = blend_pixel_u32(pixels[row + x], cr, cg, cb, ca);
        }
    }
}

/// Fills an anti-aliased rounded rectangle using signed distance coverage.
pub fn fill_rounded_rect(fb: &mut Framebuffer, r: LayoutRect, radius: f64, color: SwiftColor) {
    let (cr, cg, cb, ca) = color_parts(color);
    if ca == 0 || r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    let rad = radius.min(r.w * 0.5).min(r.h * 0.5).max(0.0);
    let w = fb.width();
    let h = fb.height();
    let x0 = r.x.max(0.0).floor() as i32;
    let y0 = r.y.max(0.0).floor() as i32;
    let x1 = (r.x + r.w).max(0.0).ceil().min(w as f64) as i32;
    let y1 = (r.y + r.h).max(0.0).ceil().min(h as f64) as i32;
    let cx = r.x + r.w * 0.5;
    let cy = r.y + r.h * 0.5;
    let hx = r.w * 0.5 - rad;
    let hy = r.h * 0.5 - rad;
    let pixels = fb.pixels_mut();
    for y in y0..y1 {
        let py = y as f64 + 0.5;
        let qy = (py - cy).abs() - hy;
        let row = y as usize * w;
        for x in x0..x1 {
            let px = x as f64 + 0.5;
            let qx = (px - cx).abs() - hx;
            let ox = qx.max(0.0);
            let oy = qy.max(0.0);
            let dist = (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - rad;
            let cov = (0.5 - dist).clamp(0.0, 1.0);
            if cov > 0.0 {
                let eff_a = (f64::from(ca) * cov).round() as u8;
                pixels[row + x as usize] =
                    blend_pixel_u32(pixels[row + x as usize], cr, cg, cb, eff_a);
            }
        }
    }
}

/// Draws a 1px anti-aliased rounded rectangle border.
pub fn stroke_rounded_rect(
    fb: &mut Framebuffer,
    r: LayoutRect,
    radius: f64,
    thickness: f64,
    color: SwiftColor,
) {
    let (cr, cg, cb, ca) = color_parts(color);
    if ca == 0 || r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    let rad = radius.min(r.w * 0.5).min(r.h * 0.5).max(0.0);
    let w = fb.width();
    let h = fb.height();
    let x0 = r.x.max(0.0).floor() as i32;
    let y0 = r.y.max(0.0).floor() as i32;
    let x1 = (r.x + r.w).max(0.0).ceil().min(w as f64) as i32;
    let y1 = (r.y + r.h).max(0.0).ceil().min(h as f64) as i32;
    let cx = r.x + r.w * 0.5;
    let cy = r.y + r.h * 0.5;
    let hx = r.w * 0.5 - rad;
    let hy = r.h * 0.5 - rad;
    let half_t = thickness * 0.5;
    let pixels = fb.pixels_mut();
    for y in y0..y1 {
        let py = y as f64 + 0.5;
        let qy = (py - cy).abs() - hy;
        let row = y as usize * w;
        for x in x0..x1 {
            let px = x as f64 + 0.5;
            let qx = (px - cx).abs() - hx;
            let ox = qx.max(0.0);
            let oy = qy.max(0.0);
            let dist = (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - rad;
            let edge = dist.abs() - half_t;
            let cov = (0.5 - edge).clamp(0.0, 1.0);
            if cov > 0.0 {
                let eff_a = (f64::from(ca) * cov).round() as u8;
                pixels[row + x as usize] =
                    blend_pixel_u32(pixels[row + x as usize], cr, cg, cb, eff_a);
            }
        }
    }
}

/// Measures single-line UTF-8 text width in pixels at `font_size`.
#[must_use]
pub fn measure_text(text: &str, font_size: f64) -> f64 {
    let Some(font) = system_font() else {
        return text.chars().count() as f64 * font_size * 0.56;
    };
    let scaled = font.as_scaled(PxScale::from(font_size as f32));
    let mut width = 0.0f32;
    let mut prev = None;
    for ch in text.chars() {
        let gid = font.glyph_id(ch);
        if let Some(p) = prev {
            width += scaled.kern(p, gid);
        }
        width += scaled.h_advance(gid);
        prev = Some(gid);
    }
    f64::from(width)
}

/// Draws single-line anti-aliased text clipped to `max_width` (with ellipsis
/// truncation when exceeded). `y` is the top edge of the line box.
pub fn draw_text(
    fb: &mut Framebuffer,
    text: &str,
    x: f64,
    y: f64,
    font_size: f64,
    color: SwiftColor,
    max_width: f64,
) {
    let Some(font) = system_font() else {
        return;
    };
    if max_width <= 4.0 || text.is_empty() {
        return;
    }
    let (cr, cg, cb, ca) = color_parts(color);
    if ca == 0 {
        return;
    }
    let scale = PxScale::from(font_size as f32);
    let scaled = font.as_scaled(scale);
    let baseline = y as f32 + scaled.ascent();

    // Truncate with ellipsis if text exceeds `max_width`.
    let render_text = if measure_text(text, font_size) > max_width {
        let ell_w = measure_text("…", font_size);
        let target = (max_width - ell_w).max(0.0);
        let mut out = String::new();
        let mut w = 0.0;
        for ch in text.chars() {
            let cw = measure_text(&ch.to_string(), font_size);
            if w + cw > target {
                break;
            }
            out.push(ch);
            w += cw;
        }
        out.push('…');
        out
    } else {
        text.to_string()
    };

    let fb_w = fb.width() as i32;
    let fb_h = fb.height() as i32;
    let pixels = fb.pixels_mut();
    let mut pen_x = x as f32;
    let mut prev = None;
    for ch in render_text.chars() {
        let gid = font.glyph_id(ch);
        if let Some(p) = prev {
            pen_x += scaled.kern(p, gid);
        }
        let glyph = gid.with_scale_and_position(scale, point(pen_x, baseline));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bb = outlined.px_bounds();
            outlined.draw(|gx, gy, cov| {
                let px = bb.min.x as i32 + gx as i32;
                let py = bb.min.y as i32 + gy as i32;
                if px >= 0 && px < fb_w && py >= 0 && py < fb_h && cov > 0.004 {
                    let eff_a = (f32::from(ca) * cov).clamp(0.0, 255.0).round() as u8;
                    let idx = py as usize * fb_w as usize + px as usize;
                    pixels[idx] = blend_pixel_u32(pixels[idx], cr, cg, cb, eff_a);
                }
            });
        }
        pen_x += scaled.h_advance(gid);
        prev = Some(gid);
    }
}

//! Software rasterizer used by the CPU-backed Metal render command encoder.
//!
//! The rasterizer consumes screen-space vertices (already transformed by the
//! encoder's viewport) and fills triangles into an [`Image`].  It is
//! deliberately small: correctness and predictability matter more than
//! throughput, because it only needs to cover the primitives that the guest
//! applications produce through our compatibility pipelines.

use crate::image::Image;
use crate::types::{MTLScissorRect, MTLViewport};

/// How a fragment combines with the destination pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlendMode {
    /// Overwrite the destination pixel.
    Replace,
    /// Standard source-over alpha blending.
    SourceOver,
}

/// A 2D point in framebuffer pixel space (subpixel coordinates allowed).
pub type ScreenPoint = (f64, f64);

/// Bounding box clipped to both the image and an optional scissor rectangle.
struct ClipRect {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
}

impl ClipRect {
    fn new(image: &Image, scissor: Option<MTLScissorRect>) -> Self {
        let mut r = ClipRect {
            x0: 0,
            y0: 0,
            x1: image.width,
            y1: image.height,
        };
        if let Some(s) = scissor {
            r.x0 = r.x0.max(s.x.min(image.width));
            r.y0 = r.y0.max(s.y.min(image.height));
            r.x1 = r.x1.min(s.x.saturating_add(s.width));
            r.y1 = r.y1.min(s.y.saturating_add(s.height));
        }
        Self {
            x0: r.x0,
            y0: r.y0,
            x1: r.x1.max(r.x0),
            y1: r.y1.max(r.y0),
        }
    }

    fn is_empty(&self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }

    /// Clamps a float bounding box into integer pixel bounds.
    fn clamp_span(&self, min_x: f64, max_x: f64, min_y: f64, max_y: f64) -> Option<[usize; 4]> {
        let x0 = (min_x.floor().max(self.x0 as f64)) as usize;
        let y0 = (min_y.floor().max(self.y0 as f64)) as usize;
        let x1 = (max_x.ceil().min(self.x1 as f64)).max(0.0) as usize;
        let y1 = (max_y.ceil().min(self.y1 as f64)).max(0.0) as usize;
        if x0 >= x1 || y0 >= y1 {
            None
        } else {
            Some([x0, y0, x1, y1])
        }
    }
}

/// Maps Metal normalized device coordinates (`-1..1`, y up) into the
/// framebuffer pixel space described by `viewport`.
#[must_use]
pub fn ndc_to_pixel(viewport: &MTLViewport, ndc_x: f64, ndc_y: f64) -> ScreenPoint {
    let sx = viewport.origin_x + (ndc_x + 1.0) * 0.5 * viewport.width;
    let sy = viewport.origin_y + (1.0 - ndc_y) * 0.5 * viewport.height;
    (sx, sy)
}

/// Sets a single destination pixel honoring the blend mode.
#[inline]
fn write_pixel(image: &mut Image, x: usize, y: usize, color: [u8; 4], blend: BlendMode) {
    if blend == BlendMode::SourceOver {
        image.blend_pixel(x, y, color);
        return;
    }
    if x < image.width && y < image.height {
        let i = (y * image.width + x) * 4;
        image.rgba[i..i + 4].copy_from_slice(&color);
    }
}

/// Fills a single triangle given in screen-space pixel coordinates.
pub fn fill_triangle(
    image: &mut Image,
    p: [ScreenPoint; 3],
    color: [u8; 4],
    blend: BlendMode,
    scissor: Option<MTLScissorRect>,
) {
    let clip = ClipRect::new(image, scissor);
    if clip.is_empty() {
        return;
    }
    let min_x = p.iter().map(|v| v.0).fold(f64::INFINITY, f64::min);
    let max_x = p.iter().map(|v| v.0).fold(f64::NEG_INFINITY, f64::max);
    let min_y = p.iter().map(|v| v.1).fold(f64::INFINITY, f64::min);
    let max_y = p.iter().map(|v| v.1).fold(f64::NEG_INFINITY, f64::max);
    if !min_x.is_finite() || !min_y.is_finite() || !max_x.is_finite() || !max_y.is_finite() {
        return;
    }
    let Some([x0, y0, x1, y1]) = clip.clamp_span(min_x, max_x, min_y, max_y) else {
        return;
    };

    // Twice the signed area of the triangle.
    let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[1].1 - p[0].1) * (p[2].0 - p[0].0);
    if area.abs() < 1e-9 {
        return; // degenerate
    }
    let inv_area = 1.0 / area;

    // Edge functions: e_i(q) = (b_i - a_i) x (q - a_i).
    let edge = |a: ScreenPoint, b: ScreenPoint, qx: f64, qy: f64| -> f64 {
        (b.0 - a.0) * (qy - a.1) - (b.1 - a.1) * (qx - a.0)
    };
    let inside_sign = area.signum();
    let eps = 1e-6 * area.abs();

    for y in y0..y1 {
        let qy = y as f64 + 0.5;
        for x in x0..x1 {
            let qx = x as f64 + 0.5;
            let w0 = edge(p[1], p[2], qx, qy) * inv_area;
            let w1 = edge(p[2], p[0], qx, qy) * inv_area;
            let w2 = 1.0 - w0 - w1;
            let (e0, e1, e2) = if inside_sign > 0.0 {
                (w0, w1, w2)
            } else {
                (-w0, -w1, -w2)
            };
            let tol = eps * inv_area.abs();
            if e0 >= -tol && e1 >= -tol && e2 >= -tol {
                write_pixel(image, x, y, color, blend);
            }
        }
    }
}

/// Fills a list of screen-space triangles (triangles, strips, or fans).
pub fn fill_primitives(
    image: &mut Image,
    primitive_type: usize,
    points: &[ScreenPoint],
    color: [u8; 4],
    blend: BlendMode,
    scissor: Option<MTLScissorRect>,
) {
    use crate::types::primitive_type as pt;
    match primitive_type {
        pt::TRIANGLE => {
            for tri in points.chunks_exact(3) {
                fill_triangle(image, [tri[0], tri[1], tri[2]], color, blend, scissor);
            }
        }
        pt::TRIANGLE_STRIP => {
            for i in 0..points.len().saturating_sub(2) {
                // Alternate winding to keep the strip front-facing.
                let tri = if i % 2 == 0 {
                    [points[i], points[i + 1], points[i + 2]]
                } else {
                    [points[i + 1], points[i], points[i + 2]]
                };
                fill_triangle(image, tri, color, blend, scissor);
            }
        }
        pt::LINE => {
            for pair in points.chunks_exact(2) {
                stroke_line(image, pair[0], pair[1], color, blend, scissor);
            }
        }
        pt::LINE_STRIP => {
            for pair in points.windows(2) {
                stroke_line(image, pair[0], pair[1], color, blend, scissor);
            }
        }
        pt::POINT => {
            for &(x, y) in points {
                if x.is_finite() && y.is_finite() && x >= 0.0 && y >= 0.0 {
                    write_pixel(image, x as usize, y as usize, color, blend);
                }
            }
        }
        _ => {
            for tri in points.chunks_exact(3) {
                fill_triangle(image, [tri[0], tri[1], tri[2]], color, blend, scissor);
            }
        }
    }
}

/// Draws a 1-pixel line using DDA.
pub fn stroke_line(
    image: &mut Image,
    a: ScreenPoint,
    b: ScreenPoint,
    color: [u8; 4],
    blend: BlendMode,
    scissor: Option<MTLScissorRect>,
) {
    let clip = ClipRect::new(image, scissor);
    if clip.is_empty()
        || !a.0.is_finite()
        || !a.1.is_finite()
        || !b.0.is_finite()
        || !b.1.is_finite()
    {
        return;
    }
    let steps = (b.0 - a.0).abs().max((b.1 - a.1).abs()).ceil() as usize;
    let steps = steps.clamp(1, 1 << 20);
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let x = a.0 + (b.0 - a.0) * t;
        let y = a.1 + (b.1 - a.1) * t;
        if x < 0.0 || y < 0.0 {
            continue;
        }
        let (xi, yi) = (x as usize, y as usize);
        if xi >= clip.x0 && xi < clip.x1 && yi >= clip.y0 && yi < clip.y1 {
            write_pixel(image, xi, yi, color, blend);
        }
    }
}

/// A single vertex carrying screen-space position and interpolated shader varyings.
#[derive(Clone, Copy, Debug)]
pub struct ShaderVertex {
    pub pos: ScreenPoint,
    /// Linear RGBA in `0.0..=1.0`.
    pub color: [f32; 4],
    /// Normalized texture coordinates (when bound).
    pub uv: [f32; 2],
    /// Skia circle/rounded-rect SDF edge parameters `(dx, dy, outer_scale, inner_ratio)`.
    pub circle_edge: [f32; 4],
}

/// Skia `CircularRRectEffect` SDF clip parameters (`uinnerRect`, `uradiusPlusHalf`, `u_skRTFlip`).
#[derive(Clone, Copy, Debug)]
pub struct RRectClip {
    pub inner_rect: [f32; 4],
    pub radius_plus_half: f32,
    pub rt_flip: [f32; 2],
}

/// Evaluates one Metal blend factor (`MTLBlendFactor`).
#[inline]
fn blend_factor(factor: usize, src: [f32; 4], dst: [f32; 4]) -> [f32; 4] {
    match factor {
        0 => [0.0; 4],                                                 // Zero
        1 => [1.0; 4],                                                 // One
        2 => src,                                                      // SourceColor
        3 => [1.0 - src[0], 1.0 - src[1], 1.0 - src[2], 1.0 - src[3]], // OneMinusSourceColor
        4 => [src[3]; 4],                                              // SourceAlpha
        5 => [1.0 - src[3]; 4],                                        // OneMinusSourceAlpha
        6 => dst,                                                      // DestinationColor
        7 => [1.0 - dst[0], 1.0 - dst[1], 1.0 - dst[2], 1.0 - dst[3]], // OneMinusDestinationColor
        8 => [dst[3]; 4],                                              // DestinationAlpha
        9 => [1.0 - dst[3]; 4],                                        // OneMinusDestinationAlpha
        10 => [src[3].min(1.0 - dst[3]); 4],                           // SourceAlphaSaturated
        _ => [1.0; 4],
    }
}

/// Blends a premultiplied/shader-output linear RGBA fragment into `dst`.
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn blend_rgba(
    dst: &mut Image,
    x: usize,
    y: usize,
    src: [f32; 4],
    enabled: bool,
    src_rgb: usize,
    dst_rgb: usize,
    src_alpha: usize,
    dst_alpha: usize,
) {
    if x >= dst.width || y >= dst.height {
        return;
    }
    let idx = (y * dst.width + x) * 4;
    let out = if !enabled {
        src
    } else {
        let d = [
            f32::from(dst.rgba[idx]) / 255.0,
            f32::from(dst.rgba[idx + 1]) / 255.0,
            f32::from(dst.rgba[idx + 2]) / 255.0,
            f32::from(dst.rgba[idx + 3]) / 255.0,
        ];
        let sf_rgb = blend_factor(src_rgb, src, d);
        let df_rgb = blend_factor(dst_rgb, src, d);
        let sf_a = blend_factor(src_alpha, src, d)[3];
        let df_a = blend_factor(dst_alpha, src, d)[3];
        [
            src[0] * sf_rgb[0] + d[0] * df_rgb[0],
            src[1] * sf_rgb[1] + d[1] * df_rgb[1],
            src[2] * sf_rgb[2] + d[2] * df_rgb[2],
            src[3] * sf_a + d[3] * df_a,
        ]
    };
    for c in 0..4 {
        dst.rgba[idx + c] = (out[c].clamp(0.0, 1.0) * 255.0).round() as u8;
    }
}

#[inline]
fn sample_bilinear_f32(src: &Image, u: f32, v: f32) -> [f32; 4] {
    if src.width == 0 || src.height == 0 {
        return [0.0; 4];
    }
    let max_x = src.width.saturating_sub(1) as f32;
    let max_y = src.height.saturating_sub(1) as f32;
    let fx = (u * max_x).clamp(0.0, max_x);
    let fy = (v * max_y).clamp(0.0, max_y);
    let x0 = fx.floor() as usize;
    let y0 = fy.floor() as usize;
    let x1 = (x0 + 1).min(src.width - 1);
    let y1 = (y0 + 1).min(src.height - 1);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;
    let p00 = src.pixel(x0, y0);
    let p10 = src.pixel(x1, y0);
    let p01 = src.pixel(x0, y1);
    let p11 = src.pixel(x1, y1);
    let mut out = [0.0f32; 4];
    for c in 0..4 {
        let top = f32::from(p00[c]) * (1.0 - tx) + f32::from(p10[c]) * tx;
        let bot = f32::from(p01[c]) * (1.0 - tx) + f32::from(p11[c]) * tx;
        out[c] = (top * (1.0 - ty) + bot * ty) / 255.0;
    }
    out
}

/// Fragment sampling mode matching the compiled Metal shader.
#[derive(Clone, Copy, Debug)]
pub enum TextureMode {
    None,
    AlphaMask,
    ColorDirect {
        mul_vertex_color: bool,
    },
    ColorBlend {
        ucolor: [f32; 4],
        ublend: [f32; 4],
        mul_vertex_alpha: bool,
    },
    /// Skia drop-shadow / RRect blur geometry (`vinShadowParams_S0` LUT or fallback).
    Shadow {
        use_lut: bool,
    },
}

/// Fast path for axis-aligned solid-color rectangles (common for clears,
/// backgrounds, panels, and borders).
#[allow(clippy::too_many_arguments)]
pub fn fill_solid_rect(
    image: &mut Image,
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
    color: [f32; 4],
    blend_enabled: bool,
    src_rgb: usize,
    dst_rgb: usize,
    src_alpha: usize,
    dst_alpha: usize,
    scissor: Option<MTLScissorRect>,
) {
    let clip = ClipRect::new(image, scissor);
    if clip.is_empty()
        || !min_x.is_finite()
        || !min_y.is_finite()
        || !max_x.is_finite()
        || !max_y.is_finite()
    {
        return;
    }
    let Some([x0, y0, x1, y1]) = clip.clamp_span(min_x, max_x, min_y, max_y) else {
        return;
    };
    let mut eff_blend = blend_enabled;
    let mut eff_src_rgb = src_rgb;
    let mut eff_dst_rgb = dst_rgb;
    let mut eff_src_a = src_alpha;
    let mut eff_dst_a = dst_alpha;
    if !eff_blend && color[3] < 0.999 {
        if color[3] <= 0.0 {
            return;
        }
        eff_blend = true;
        eff_src_rgb = 1;
        eff_dst_rgb = 5;
        eff_src_a = 1;
        eff_dst_a = 5;
    }
    let w = image.width;
    let opaque_replace =
        !eff_blend || (eff_src_rgb == 1 && eff_dst_rgb == 0 && eff_src_a == 1 && eff_dst_a == 0);
    if opaque_replace {
        let px = [
            (color[0].clamp(0.0, 1.0) * 255.0).round() as u8,
            (color[1].clamp(0.0, 1.0) * 255.0).round() as u8,
            (color[2].clamp(0.0, 1.0) * 255.0).round() as u8,
            (color[3].clamp(0.0, 1.0) * 255.0).round() as u8,
        ];
        for y in y0..y1 {
            let start = (y * w + x0) * 4;
            let end = (y * w + x1) * 4;
            for chunk in image.rgba[start..end].chunks_exact_mut(4) {
                chunk.copy_from_slice(&px);
            }
        }
        return;
    }
    // Common fast path: premultiplied SrcOver (One, OneMinusSourceAlpha).
    if eff_src_rgb == 1 && eff_dst_rgb == 5 && eff_src_a == 1 && eff_dst_a == 5 {
        if color[3] <= 0.0 && color[0] <= 0.0 && color[1] <= 0.0 && color[2] <= 0.0 {
            return;
        }
        let inv_a = 1.0 - color[3].clamp(0.0, 1.0);
        if inv_a <= 0.0 {
            let px = [
                (color[0].clamp(0.0, 1.0) * 255.0).round() as u8,
                (color[1].clamp(0.0, 1.0) * 255.0).round() as u8,
                (color[2].clamp(0.0, 1.0) * 255.0).round() as u8,
                (color[3].clamp(0.0, 1.0) * 255.0).round() as u8,
            ];
            for y in y0..y1 {
                let start = (y * w + x0) * 4;
                let end = (y * w + x1) * 4;
                for chunk in image.rgba[start..end].chunks_exact_mut(4) {
                    chunk.copy_from_slice(&px);
                }
            }
            return;
        }
        let sr = (color[0].clamp(0.0, 1.0) * 255.0).round() as u32;
        let sg = (color[1].clamp(0.0, 1.0) * 255.0).round() as u32;
        let sb = (color[2].clamp(0.0, 1.0) * 255.0).round() as u32;
        let sa = (color[3].clamp(0.0, 1.0) * 255.0).round() as u32;
        let inv = 255u32.saturating_sub(sa);
        for y in y0..y1 {
            let start = (y * w + x0) * 4;
            let end = (y * w + x1) * 4;
            for chunk in image.rgba[start..end].chunks_exact_mut(4) {
                chunk[0] = (sr + (u32::from(chunk[0]) * inv + 127) / 255).min(255) as u8;
                chunk[1] = (sg + (u32::from(chunk[1]) * inv + 127) / 255).min(255) as u8;
                chunk[2] = (sb + (u32::from(chunk[2]) * inv + 127) / 255).min(255) as u8;
                chunk[3] = (sa + (u32::from(chunk[3]) * inv + 127) / 255).min(255) as u8;
            }
        }
        return;
    }
    for y in y0..y1 {
        for x in x0..x1 {
            blend_rgba(
                image,
                x,
                y,
                color,
                eff_blend,
                eff_src_rgb,
                eff_dst_rgb,
                eff_src_a,
                eff_dst_a,
            );
        }
    }
}

/// Rasterizes a shaded triangle using incremental barycentric stepping of
/// vertex color, UV coordinates, and SDF circle-edge coverage.
#[allow(clippy::too_many_arguments)]
pub fn fill_shaded_triangle(
    image: &mut Image,
    v: [ShaderVertex; 3],
    tex: Option<&Image>,
    tex_mode: TextureMode,
    is_circle_edge: bool,
    rrect_clip: Option<RRectClip>,
    blend_enabled: bool,
    src_rgb: usize,
    dst_rgb: usize,
    src_alpha: usize,
    dst_alpha: usize,
    scissor: Option<MTLScissorRect>,
) {
    let clip = ClipRect::new(image, scissor);
    if clip.is_empty() {
        return;
    }
    let min_x = v[0].pos.0.min(v[1].pos.0).min(v[2].pos.0);
    let max_x = v[0].pos.0.max(v[1].pos.0).max(v[2].pos.0);
    let min_y = v[0].pos.1.min(v[1].pos.1).min(v[2].pos.1);
    let max_y = v[0].pos.1.max(v[1].pos.1).max(v[2].pos.1);
    if !min_x.is_finite() || !min_y.is_finite() || !max_x.is_finite() || !max_y.is_finite() {
        return;
    }
    let Some([x0, y0, x1, y1]) = clip.clamp_span(min_x, max_x, min_y, max_y) else {
        return;
    };
    let area = (v[1].pos.0 - v[0].pos.0) * (v[2].pos.1 - v[0].pos.1)
        - (v[1].pos.1 - v[0].pos.1) * (v[2].pos.0 - v[0].pos.0);
    if area.abs() < 1e-6 {
        return;
    }
    let inv_area = 1.0 / area;
    let tol = -1e-6;

    // Precompute linear edge gradients (normalized by area):
    // e(qx, qy) = ((b.x - a.x)*(qy - a.y) - (b.y - a.y)*(qx - a.x)) * inv_area
    let p0 = v[0].pos;
    let p1 = v[1].pos;
    let p2 = v[2].pos;
    let de0_dx = (p1.1 - p2.1) * inv_area;
    let de0_dy = (p2.0 - p1.0) * inv_area;
    let de1_dx = (p2.1 - p0.1) * inv_area;
    let de1_dy = (p0.0 - p2.0) * inv_area;

    let qx0 = x0 as f64 + 0.5;
    let qy0 = y0 as f64 + 0.5;
    let mut e0_row = ((p2.0 - p1.0) * (qy0 - p1.1) - (p2.1 - p1.1) * (qx0 - p1.0)) * inv_area;
    let mut e1_row = ((p0.0 - p2.0) * (qy0 - p2.1) - (p0.1 - p2.1) * (qx0 - p2.0)) * inv_area;

    let w = image.width;
    let has_tex = matches!(tex_mode, TextureMode::Shadow { .. })
        || (tex.is_some() && !matches!(tex_mode, TextureMode::None));
    let is_solid_uniform = !is_circle_edge
        && rrect_clip.is_none()
        && !has_tex
        && v[0].color == v[1].color
        && v[1].color == v[2].color;
    if is_solid_uniform && !blend_enabled && v[0].color[3] <= 0.0 {
        return;
    }
    let solid_one_minus_src_a = is_solid_uniform
        && ((blend_enabled && src_rgb == 1 && dst_rgb == 5 && src_alpha == 1 && dst_alpha == 5)
            || (!blend_enabled && v[0].color[3] < 0.999));
    let solid_replace = is_solid_uniform
        && (!blend_enabled && v[0].color[3] >= 0.999
            || (blend_enabled && src_rgb == 1 && dst_rgb == 0 && src_alpha == 1 && dst_alpha == 0));
    let solid_px = if is_solid_uniform {
        [
            (v[0].color[0].clamp(0.0, 1.0) * 255.0).round() as u8,
            (v[0].color[1].clamp(0.0, 1.0) * 255.0).round() as u8,
            (v[0].color[2].clamp(0.0, 1.0) * 255.0).round() as u8,
            (v[0].color[3].clamp(0.0, 1.0) * 255.0).round() as u8,
        ]
    } else {
        [0; 4]
    };

    for y in y0..y1 {
        let mut e0 = e0_row;
        let mut e1 = e1_row;
        let row_off = y * w;
        let mut entered = false;
        for x in x0..x1 {
            let e2 = 1.0 - e0 - e1;
            if e0 >= tol && e1 >= tol && e2 >= tol {
                entered = true;
                if solid_replace {
                    let i = (row_off + x) * 4;
                    image.rgba[i..i + 4].copy_from_slice(&solid_px);
                } else if solid_one_minus_src_a {
                    let i = (row_off + x) * 4;
                    let inv = 255u32.saturating_sub(u32::from(solid_px[3]));
                    image.rgba[i] = (u32::from(solid_px[0])
                        + (u32::from(image.rgba[i]) * inv + 127) / 255)
                        .min(255) as u8;
                    image.rgba[i + 1] = (u32::from(solid_px[1])
                        + (u32::from(image.rgba[i + 1]) * inv + 127) / 255)
                        .min(255) as u8;
                    image.rgba[i + 2] = (u32::from(solid_px[2])
                        + (u32::from(image.rgba[i + 2]) * inv + 127) / 255)
                        .min(255) as u8;
                    image.rgba[i + 3] = (u32::from(solid_px[3])
                        + (u32::from(image.rgba[i + 3]) * inv + 127) / 255)
                        .min(255) as u8;
                } else {
                    let (b0, b1, b2) = (e0 as f32, e1 as f32, e2 as f32);
                    let mut color = [
                        v[0].color[0] * b0 + v[1].color[0] * b1 + v[2].color[0] * b2,
                        v[0].color[1] * b0 + v[1].color[1] * b1 + v[2].color[1] * b2,
                        v[0].color[2] * b0 + v[1].color[2] * b1 + v[2].color[2] * b2,
                        v[0].color[3] * b0 + v[1].color[3] * b1 + v[2].color[3] * b2,
                    ];
                    let mut eff_blend = blend_enabled;
                    let mut eff_src_rgb = src_rgb;
                    let mut eff_dst_rgb = dst_rgb;
                    let mut eff_src_a = src_alpha;
                    let mut eff_dst_a = dst_alpha;
                    let mut skip = false;
                    if is_circle_edge {
                        let ce = [
                            v[0].circle_edge[0] * b0
                                + v[1].circle_edge[0] * b1
                                + v[2].circle_edge[0] * b2,
                            v[0].circle_edge[1] * b0
                                + v[1].circle_edge[1] * b1
                                + v[2].circle_edge[1] * b2,
                            v[0].circle_edge[2] * b0
                                + v[1].circle_edge[2] * b1
                                + v[2].circle_edge[2] * b2,
                            v[0].circle_edge[3] * b0
                                + v[1].circle_edge[3] * b1
                                + v[2].circle_edge[3] * b2,
                        ];
                        let d = (ce[0] * ce[0] + ce[1] * ce[1]).sqrt();
                        let outer = (ce[2] * (1.0 - d)).clamp(0.0, 1.0);
                        let inner = (ce[2] * (d - ce[3])).clamp(0.0, 1.0);
                        let alpha = outer * inner;
                        if alpha <= 0.0 {
                            skip = true;
                        } else {
                            color = [
                                color[0] * alpha,
                                color[1] * alpha,
                                color[2] * alpha,
                                color[3] * alpha,
                            ];
                            if !eff_blend && color[3] < 0.999 {
                                eff_blend = true;
                                eff_src_rgb = 1;
                                eff_dst_rgb = 5;
                                eff_src_a = 1;
                                eff_dst_a = 5;
                            }
                        }
                    } else if matches!(tex_mode, TextureMode::Shadow { .. }) {
                        let use_lut = matches!(tex_mode, TextureMode::Shadow { use_lut: true });
                        let cov = if use_lut {
                            let sp = [
                                v[0].circle_edge[0] * b0
                                    + v[1].circle_edge[0] * b1
                                    + v[2].circle_edge[0] * b2,
                                v[0].circle_edge[1] * b0
                                    + v[1].circle_edge[1] * b1
                                    + v[2].circle_edge[1] * b2,
                                v[0].circle_edge[2] * b0
                                    + v[1].circle_edge[2] * b1
                                    + v[2].circle_edge[2] * b2,
                            ];
                            let d = (sp[0] * sp[0] + sp[1] * sp[1]).sqrt();
                            let u = (sp[2] * (1.0 - d)).clamp(0.0, 1.0);
                            if let Some(img) = tex {
                                sample_bilinear_f32(img, u, 0.5)[0]
                            } else {
                                u
                            }
                        } else {
                            (color[3].clamp(0.0, 1.0) * 0.20).clamp(0.0, 0.10)
                        };
                        if cov <= 0.0 || color[3] <= 0.0 {
                            skip = true;
                        } else {
                            color = if use_lut {
                                [
                                    color[0] * cov,
                                    color[1] * cov,
                                    color[2] * cov,
                                    color[3] * cov,
                                ]
                            } else {
                                [color[0] * cov, color[1] * cov, color[2] * cov, cov]
                            };
                            if !eff_blend {
                                eff_blend = true;
                                eff_src_rgb = 1;
                                eff_dst_rgb = 5;
                                eff_src_a = 1;
                                eff_dst_a = 5;
                            }
                        }
                    } else if let Some(img) = tex.filter(|_| !matches!(tex_mode, TextureMode::None))
                    {
                        match tex_mode {
                            TextureMode::AlphaMask => {
                                let u = v[0].uv[0] * b0 + v[1].uv[0] * b1 + v[2].uv[0] * b2;
                                let tv = v[0].uv[1] * b0 + v[1].uv[1] * b1 + v[2].uv[1] * b2;
                                let s = sample_bilinear_f32(img, u, tv);
                                let cov = s[0];
                                if cov <= 0.0 {
                                    skip = true;
                                } else {
                                    color = [
                                        color[0] * cov,
                                        color[1] * cov,
                                        color[2] * cov,
                                        color[3] * cov,
                                    ];
                                    if !eff_blend {
                                        eff_blend = true;
                                        eff_src_rgb = 1;
                                        eff_dst_rgb = 5;
                                        eff_src_a = 1;
                                        eff_dst_a = 5;
                                    }
                                }
                            }
                            TextureMode::ColorDirect { mul_vertex_color } => {
                                let u = v[0].uv[0] * b0 + v[1].uv[0] * b1 + v[2].uv[0] * b2;
                                let tv = v[0].uv[1] * b0 + v[1].uv[1] * b1 + v[2].uv[1] * b2;
                                let s = sample_bilinear_f32(img, u, tv);
                                color = if mul_vertex_color {
                                    [
                                        s[0] * color[0],
                                        s[1] * color[1],
                                        s[2] * color[2],
                                        s[3] * color[3],
                                    ]
                                } else {
                                    s
                                };
                                if !eff_blend && color[3] < 0.999 {
                                    if color[3] <= 0.0 {
                                        skip = true;
                                    } else {
                                        eff_blend = true;
                                        eff_src_rgb = 1;
                                        eff_dst_rgb = 5;
                                        eff_src_a = 1;
                                        eff_dst_a = 5;
                                    }
                                }
                            }
                            TextureMode::ColorBlend {
                                ucolor,
                                ublend,
                                mul_vertex_alpha,
                            } => {
                                let u = v[0].uv[0] * b0 + v[1].uv[0] * b1 + v[2].uv[0] * b2;
                                let tv = v[0].uv[1] * b0 + v[1].uv[1] * b1 + v[2].uv[1] * b2;
                                let mut s = sample_bilinear_f32(img, u, tv);
                                if mul_vertex_alpha {
                                    let va = color[3].clamp(0.0, 1.0);
                                    s = [s[0] * va, s[1] * va, s[2] * va, s[3] * va];
                                }
                                let d0 = ublend[0] + ublend[2] * s[3];
                                let d1 = ublend[1] + ublend[3] * ucolor[3];
                                color = [
                                    ucolor[0] * d0 + s[0] * d1,
                                    ucolor[1] * d0 + s[1] * d1,
                                    ucolor[2] * d0 + s[2] * d1,
                                    ucolor[3] * d0 + s[3] * d1,
                                ];
                                if !eff_blend && color[3] < 0.999 {
                                    if color[3] <= 0.0 {
                                        skip = true;
                                    } else {
                                        eff_blend = true;
                                        eff_src_rgb = 1;
                                        eff_dst_rgb = 5;
                                        eff_src_a = 1;
                                        eff_dst_a = 5;
                                    }
                                }
                            }
                            TextureMode::Shadow { .. } | TextureMode::None => {}
                        }
                    } else if !eff_blend && color[3] < 0.999 {
                        if color[3] <= 0.0 {
                            skip = true;
                        } else {
                            eff_blend = true;
                            eff_src_rgb = 1;
                            eff_dst_rgb = 5;
                            eff_src_a = 1;
                            eff_dst_a = 5;
                        }
                    }
                    if !skip {
                        if let Some(rc) = rrect_clip {
                            let fx = x as f32 + 0.5;
                            let fy = rc.rt_flip[0] + rc.rt_flip[1] * (y as f32 + 0.5);
                            let dx = (rc.inner_rect[0] - fx).max(fx - rc.inner_rect[2]).max(0.0);
                            let dy = (rc.inner_rect[1] - fy).max(fy - rc.inner_rect[3]).max(0.0);
                            let r_alpha =
                                (rc.radius_plus_half - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
                            if r_alpha <= 0.0 {
                                skip = true;
                            } else {
                                color = [
                                    color[0] * r_alpha,
                                    color[1] * r_alpha,
                                    color[2] * r_alpha,
                                    color[3] * r_alpha,
                                ];
                                if !eff_blend && color[3] < 0.999 {
                                    eff_blend = true;
                                    eff_src_rgb = 1;
                                    eff_dst_rgb = 5;
                                    eff_src_a = 1;
                                    eff_dst_a = 5;
                                }
                            }
                        }
                    }
                    if !skip {
                        blend_rgba(
                            image,
                            x,
                            y,
                            color,
                            eff_blend,
                            eff_src_rgb,
                            eff_dst_rgb,
                            eff_src_a,
                            eff_dst_a,
                        );
                    }
                }
            } else if entered {
                // Triangles are convex: once we exit a scanline span, the rest
                // of this row is guaranteed outside.
                break;
            }
            e0 += de0_dx;
            e1 += de1_dx;
        }
        e0_row += de0_dy;
        e1_row += de1_dy;
    }
}

/// Computes the default Metal viewport covering an image.
#[must_use]
pub fn full_viewport(image: &Image) -> MTLViewport {
    MTLViewport {
        origin_x: 0.0,
        origin_y: 0.0,
        width: image.width as f64,
        height: image.height as f64,
        znear: 0.0,
        zfar: 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::{Image, PIXEL_FORMAT_RGBA8_UNORM};
    use crate::types::MTLScissorRect;

    #[test]
    fn fills_triangle_interior() {
        let mut img = Image::new(8, 8, PIXEL_FORMAT_RGBA8_UNORM);
        fill_triangle(
            &mut img,
            [(0.0, 0.0), (8.0, 0.0), (0.0, 8.0)],
            [255, 0, 0, 255],
            BlendMode::Replace,
            None,
        );
        assert_eq!(img.pixel(1, 1), [255, 0, 0, 255]);
        assert_eq!(img.pixel(0, 0), [255, 0, 0, 255]);
        assert_eq!(img.pixel(7, 7), [0, 0, 0, 0]);
    }

    #[test]
    fn scissor_clips_output() {
        let mut img = Image::new(8, 8, PIXEL_FORMAT_RGBA8_UNORM);
        let scissor = MTLScissorRect {
            x: 4,
            y: 4,
            width: 4,
            height: 4,
        };
        fill_triangle(
            &mut img,
            [(0.0, 0.0), (16.0, 0.0), (0.0, 16.0)],
            [0, 255, 0, 255],
            BlendMode::Replace,
            Some(scissor),
        );
        assert_eq!(img.pixel(0, 0), [0, 0, 0, 0]);
        assert_eq!(img.pixel(5, 5), [0, 255, 0, 255]);
    }

    #[test]
    fn circle_edge_blends_translucent_interior() {
        let mut img = Image::new(8, 8, PIXEL_FORMAT_RGBA8_UNORM);
        img.clear([200, 220, 210, 255]);
        let v = [
            ShaderVertex {
                pos: (0.0, 0.0),
                color: [0.0, 0.0, 0.0, 0.1],
                uv: [0.0, 0.0],
                circle_edge: [0.0, 0.0, 10.0, -1.0],
            },
            ShaderVertex {
                pos: (8.0, 0.0),
                color: [0.0, 0.0, 0.0, 0.1],
                uv: [0.0, 0.0],
                circle_edge: [0.0, 0.0, 10.0, -1.0],
            },
            ShaderVertex {
                pos: (0.0, 8.0),
                color: [0.0, 0.0, 0.0, 0.1],
                uv: [0.0, 0.0],
                circle_edge: [0.0, 0.0, 10.0, -1.0],
            },
        ];
        fill_shaded_triangle(
            &mut img,
            v,
            None,
            TextureMode::None,
            true,
            None,
            false,
            1,
            0,
            1,
            0,
            None,
        );
        // Translucent black ripple over light background must stay bright gray, not black.
        let p = img.pixel(1, 1);
        assert!(p[0] > 150 && p[1] > 150 && p[2] > 150, "got {p:?}");
        assert_eq!(p[3], 255);
    }

    #[test]
    fn ndc_mapping_flips_y() {
        let vp = MTLViewport {
            origin_x: 0.0,
            origin_y: 0.0,
            width: 100.0,
            height: 50.0,
            znear: 0.0,
            zfar: 1.0,
        };
        assert_eq!(ndc_to_pixel(&vp, -1.0, 1.0), (0.0, 0.0));
        assert_eq!(ndc_to_pixel(&vp, 1.0, -1.0), (100.0, 50.0));
        assert_eq!(ndc_to_pixel(&vp, 0.0, 0.0), (50.0, 25.0));
    }
}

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
        Self { x0: r.x0, y0: r.y0, x1: r.x1.max(r.x0), y1: r.y1.max(r.y0) }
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
    if clip.is_empty() || !a.0.is_finite() || !a.1.is_finite() || !b.0.is_finite() || !b.1.is_finite()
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
    use crate::image::{PIXEL_FORMAT_RGBA8_UNORM, Image};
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
        let scissor = MTLScissorRect { x: 4, y: 4, width: 4, height: 4 };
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
    fn ndc_mapping_flips_y() {
        let vp = MTLViewport { origin_x: 0.0, origin_y: 0.0, width: 100.0, height: 50.0, znear: 0.0, zfar: 1.0 };
        assert_eq!(ndc_to_pixel(&vp, -1.0, 1.0), (0.0, 0.0));
        assert_eq!(ndc_to_pixel(&vp, 1.0, -1.0), (100.0, 50.0));
        assert_eq!(ndc_to_pixel(&vp, 0.0, 0.0), (50.0, 25.0));
    }
}

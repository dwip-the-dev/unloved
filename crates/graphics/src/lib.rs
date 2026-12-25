//! Graphics framebuffer and 2D software rasterization backend for Unloved.
//!
//! Stores pixels in `0x00RRGGBB` layout compatible with `softbuffer` surfaces
//! on Linux Wayland/X11 and provides clipped RGBA fill/stroke/blit primitives
//! for `CoreGraphics` (`CGContext`).

pub mod gpu;
pub mod vsync;

use thiserror::Error;

/// Errors produced by the graphics subsystem.
#[derive(Debug, Error)]
pub enum GraphicsError {
    #[error("graphics operation is not yet implemented: {0}")]
    NotImplemented(&'static str),
}

/// RGBA color with 8-bit channels (`0..=255`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RgbaColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl RgbaColor {
    #[must_use]
    pub fn from_f64(r: f64, g: f64, b: f64, a: f64) -> Self {
        let clamp = |v: f64| -> u8 { (v.clamp(0.0, 1.0) * 255.0).round() as u8 };
        Self {
            r: clamp(r),
            g: clamp(g),
            b: clamp(b),
            a: clamp(a),
        }
    }

    #[must_use]
    pub const fn to_xrgb8888(self) -> u32 {
        ((self.r as u32) << 16) | ((self.g as u32) << 8) | (self.b as u32)
    }
}

/// Offscreen software pixel buffer in `0x00RRGGBB` format.
#[derive(Debug, Clone)]
pub struct Framebuffer {
    width: usize,
    height: usize,
    pixels: Vec<u32>,
}

impl Framebuffer {
    /// Creates a zero-initialized framebuffer of `width x height`.
    #[must_use]
    pub fn new(width: usize, height: usize) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        Self {
            width: w,
            height: h,
            pixels: vec![0x00ff_ffff; w.saturating_mul(h)],
        }
    }

    #[must_use]
    pub fn width(&self) -> usize {
        self.width
    }

    #[must_use]
    pub fn height(&self) -> usize {
        self.height
    }

    #[must_use]
    pub fn pixels(&self) -> &[u32] {
        &self.pixels
    }

    pub fn pixels_mut(&mut self) -> &mut [u32] {
        &mut self.pixels
    }

    /// Resizes the framebuffer if dimensions changed, preserving nothing.
    pub fn resize(&mut self, width: usize, height: usize) {
        let w = width.max(1);
        let h = height.max(1);
        if self.width != w || self.height != h {
            self.width = w;
            self.height = h;
            self.pixels.resize(w.saturating_mul(h), 0x00ff_ffff);
        }
    }

    /// Clears the entire framebuffer to `color`.
    pub fn clear(&mut self, color: RgbaColor) {
        self.pixels.fill(color.to_xrgb8888());
    }

    /// Alpha-blends a single pixel at `(x, y)`.
    pub fn blend_pixel(&mut self, x: isize, y: isize, color: RgbaColor) {
        if x < 0 || y < 0 || (x as usize) >= self.width || (y as usize) >= self.height {
            return;
        }
        if color.a == 0 {
            return;
        }
        let idx = (y as usize) * self.width + (x as usize);
        if color.a == 255 {
            self.pixels[idx] = color.to_xrgb8888();
            return;
        }
        let dst = self.pixels[idx];
        let dr = (dst >> 16) & 0xff;
        let dg = (dst >> 8) & 0xff;
        let db = dst & 0xff;
        let sa = u32::from(color.a);
        let inv = 255 - sa;
        let r = (u32::from(color.r) * sa + dr * inv) / 255;
        let g = (u32::from(color.g) * sa + dg * inv) / 255;
        let b = (u32::from(color.b) * sa + db * inv) / 255;
        self.pixels[idx] = (r << 16) | (g << 8) | b;
    }

    /// Fills a rectangle `[x, x + w) x [y, y + h)` clipped to framebuffer bounds.
    pub fn fill_rect(&mut self, x: isize, y: isize, w: isize, h: isize, color: RgbaColor) {
        if w <= 0 || h <= 0 || color.a == 0 {
            return;
        }
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = x.saturating_add(w).min(self.width as isize);
        let y1 = y.saturating_add(h).min(self.height as isize);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        if color.a == 255 {
            let px = color.to_xrgb8888();
            for py in y0..y1 {
                let row_start = (py as usize) * self.width + (x0 as usize);
                let row_len = (x1 - x0) as usize;
                self.pixels[row_start..row_start + row_len].fill(px);
            }
        } else {
            for py in y0..y1 {
                for px in x0..x1 {
                    self.blend_pixel(px, py, color);
                }
            }
        }
    }

    /// Draws an outlined rectangle border of thickness `stroke_w`.
    pub fn stroke_rect(
        &mut self,
        x: isize,
        y: isize,
        w: isize,
        h: isize,
        stroke_w: isize,
        color: RgbaColor,
    ) {
        let t = stroke_w.max(1);
        self.fill_rect(x, y, w, t, color);
        self.fill_rect(x, y + h - t, w, t, color);
        self.fill_rect(x, y, t, h, color);
        self.fill_rect(x + w - t, y, t, h, color);
    }

    /// Copies pixels into a `softbuffer` destination slice.
    /// Converts the XRGB pixels into tightly packed RGBA8 bytes for GPU upload.
    pub fn copy_rgba8_into(&self, dst: &mut Vec<u8>) {
        dst.resize(self.pixels.len() * 4, 0xff);
        for (&px, chunk) in self.pixels.iter().zip(dst.chunks_exact_mut(4)) {
            chunk[0] = ((px >> 16) & 0xff) as u8;
            chunk[1] = ((px >> 8) & 0xff) as u8;
            chunk[2] = (px & 0xff) as u8;
            chunk[3] = 0xff;
        }
    }

    pub fn copy_into_slice(&self, dst: &mut [u32]) {
        let len = dst.len().min(self.pixels.len());
        dst[..len].copy_from_slice(&self.pixels[..len]);
    }

    /// Writes the framebuffer to a binary PPM (`P6`) image file for headless inspection.
    pub fn write_ppm(&self, path: &std::path::Path) -> std::io::Result<()> {
        use std::io::Write;
        let mut buf = Vec::with_capacity(32 + self.pixels.len() * 3);
        write!(&mut buf, "P6\n{} {}\n255\n", self.width, self.height)?;
        for &px in &self.pixels {
            buf.push(((px >> 16) & 0xff) as u8);
            buf.push(((px >> 8) & 0xff) as u8);
            buf.push((px & 0xff) as u8);
        }
        std::fs::write(path, buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_and_clips_framebuffer_rectangles() {
        let mut fb = Framebuffer::new(100, 80);
        fb.clear(RgbaColor {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        });
        fb.fill_rect(
            -10,
            10,
            30,
            20,
            RgbaColor {
                r: 255,
                g: 128,
                b: 64,
                a: 255,
            },
        );
        assert_eq!(fb.pixels()[10 * 100], 0x00ff_8040);
        assert_eq!(fb.pixels()[10 * 100 + 25], 0);
    }
}

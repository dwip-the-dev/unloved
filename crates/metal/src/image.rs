//! Pixel formats and the canonical CPU image representation.
//!
//! Every Metal texture keeps its pixels in a canonical, tightly packed RGBA8
//! buffer.  Guest-visible pixel formats (`BGRA8Unorm`, `RGBA8Unorm`, the sRGB
//! variants, ...) are converted at the API boundary (`replaceRegion:`,
//! `getBytes:`, drawable presentation), which keeps the rasterizer free of
//! format-specific code paths.

use std::ffi::c_void;

/// A CPU-backed RGBA8 image, the canonical pixel store for Metal textures.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    /// The declared `MTLPixelFormat` this image is exposed as.
    pub pixel_format: usize,
    /// Canonical RGBA8 pixels, `width * height * 4` bytes.
    pub rgba: Vec<u8>,
}

impl Image {
    /// Creates an image filled with transparent black.
    #[must_use]
    pub fn new(width: usize, height: usize, pixel_format: usize) -> Self {
        let (width, height) = (width.max(1), height.max(1));
        Self {
            width,
            height,
            pixel_format,
            rgba: vec![0u8; width * height * 4],
        }
    }

    /// Replaces every pixel with `rgba`.
    pub fn clear(&mut self, rgba: [u8; 4]) {
        for px in self.rgba.chunks_exact_mut(4) {
            px.copy_from_slice(&rgba);
        }
    }

    /// Returns the RGBA pixel at `(x, y)` (transparent black when out of bounds).
    #[must_use]
    pub fn pixel(&self, x: usize, y: usize) -> [u8; 4] {
        if x >= self.width || y >= self.height {
            return [0, 0, 0, 0];
        }
        let i = (y * self.width + x) * 4;
        [
            self.rgba[i],
            self.rgba[i + 1],
            self.rgba[i + 2],
            self.rgba[i + 3],
        ]
    }

    /// Alpha-blends `rgba` over the pixel at `(x, y)` (source-over).
    pub fn blend_pixel(&mut self, x: usize, y: usize, rgba: [u8; 4]) {
        if x >= self.width || y >= self.height {
            return;
        }
        let i = (y * self.width + x) * 4;
        let a = u32::from(rgba[3]);
        if a == 0 {
            return;
        }
        if a == 255 {
            self.rgba[i..i + 4].copy_from_slice(&rgba);
            return;
        }
        let inv = 255 - a;
        for c in 0..3 {
            let dst = u32::from(self.rgba[i + c]);
            self.rgba[i + c] = ((u32::from(rgba[c]) * a + dst * inv + 127) / 255) as u8;
        }
        let dst_a = u32::from(self.rgba[i + 3]);
        self.rgba[i + 3] = ((a * 255 + dst_a * inv + 127) / 255) as u8;
    }

    /// Copies CPU bytes into a sub-region, converting from the texture's
    /// declared pixel format into the canonical RGBA8 layout.
    ///
    /// Returns `false` when the request is out of bounds or malformed.
    pub fn replace_region(
        &mut self,
        x: usize,
        y: usize,
        width: usize,
        height: usize,
        bytes: &[u8],
        bytes_per_row: usize,
    ) -> bool {
        if bytes_per_row == 0 || width == 0 || height == 0 {
            return false;
        }
        let bpp = bytes_per_pixel(self.pixel_format).max(1);
        if bytes_per_row < width * bpp {
            return false;
        }
        // Reject truncated sources up front instead of partially copying.
        // Allow the final row to be tightly packed (`width * bpp`) without trailing stride padding.
        let required = (height - 1)
            .saturating_mul(bytes_per_row)
            .saturating_add(width.saturating_mul(bpp));
        if required > bytes.len() {
            return false;
        }
        let mut wrote = false;
        for row in 0..height {
            let dst_y = y + row;
            if dst_y >= self.height {
                break;
            }
            let src_start = row * bytes_per_row;
            if src_start + width * bpp > bytes.len() {
                break;
            }
            for col in 0..width {
                let dst_x = x + col;
                if dst_x >= self.width {
                    break;
                }
                let src = &bytes[src_start + col * bpp..src_start + (col + 1) * bpp];
                let rgba = decode_pixel(self.pixel_format, src);
                let di = (dst_y * self.width + dst_x) * 4;
                self.rgba[di..di + 4].copy_from_slice(&rgba);
                wrote = true;
            }
        }
        wrote
    }

    /// Copies a sub-region out into `dst`, encoding in the declared pixel format.
    ///
    /// Returns `false` when the destination is too small.
    pub fn get_region(
        &self,
        x: usize,
        y: usize,
        width: usize,
        height: usize,
        dst: &mut [u8],
        bytes_per_row: usize,
    ) -> bool {
        let bpp = bytes_per_pixel(self.pixel_format).max(1);
        if bytes_per_row < width * bpp || height == 0 || width == 0 {
            return false;
        }
        // SAFETY-free check that the whole destination is addressable.
        if bytes_per_row.saturating_mul(height) > dst.len() {
            return false;
        }
        for row in 0..height {
            let src_y = y + row;
            if src_y >= self.height {
                break;
            }
            for col in 0..width {
                let src_x = x + col;
                if src_x >= self.width {
                    break;
                }
                let rgba = self.pixel(src_x, src_y);
                let di = row * bytes_per_row + col * bpp;
                encode_pixel(self.pixel_format, rgba, &mut dst[di..di + bpp]);
            }
        }
        true
    }
}

/// A finished frame handed to the Linux window compositor (always RGBA8).
#[derive(Clone, Debug)]
pub struct PresentedFrame {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl PresentedFrame {
    #[must_use]
    pub fn new(width: usize, height: usize, fill: [u8; 4]) -> Self {
        let width = width.clamp(1, 8192);
        let height = height.clamp(1, 8192);
        Self {
            width,
            height,
            rgba: fill.repeat(width * height),
        }
    }

    #[must_use]
    pub fn from_rgba(width: usize, height: usize, rgba: Vec<u8>) -> Self {
        Self {
            width,
            height,
            rgba,
        }
    }

    #[must_use]
    pub fn from_image(image: &Image) -> Self {
        Self {
            width: image.width,
            height: image.height,
            rgba: image.rgba.clone(),
        }
    }
}

// ---- pixel formats ----

/// `MTLPixelFormatBGRA8Unorm` — the default `CAMetalLayer` format.
pub const PIXEL_FORMAT_BGRA8_UNORM: usize = 80;
/// `MTLPixelFormatBGRA8Unorm_sRGB`.
pub const PIXEL_FORMAT_BGRA8_UNORM_SRGB: usize = 81;
/// `MTLPixelFormatRGBA8Unorm`.
pub const PIXEL_FORMAT_RGBA8_UNORM: usize = 70;
/// `MTLPixelFormatRGBA8Unorm_sRGB`.
pub const PIXEL_FORMAT_RGBA8_UNORM_SRGB: usize = 71;
/// `MTLPixelFormatA8Unorm`.
pub const PIXEL_FORMAT_A8_UNORM: usize = 1;
/// `MTLPixelFormatR8Unorm`.
pub const PIXEL_FORMAT_R8_UNORM: usize = 10;
/// `MTLPixelFormatRGBA16Float`.
pub const PIXEL_FORMAT_RGBA16_FLOAT: usize = 115;

/// Bytes per pixel for the pixel formats Unloved understands.
#[must_use]
pub fn bytes_per_pixel(pixel_format: usize) -> usize {
    match pixel_format {
        1 | PIXEL_FORMAT_R8_UNORM | 253 => 1, // A8Unorm, R8Unorm, Stencil8
        30 => 2,                              // RG8Unorm
        PIXEL_FORMAT_RGBA16_FLOAT => 8,
        _ => 4,
    }
}

/// Decodes one pixel of `pixel_format` into canonical RGBA8.
#[must_use]
pub fn decode_pixel(pixel_format: usize, src: &[u8]) -> [u8; 4] {
    match pixel_format {
        PIXEL_FORMAT_BGRA8_UNORM | PIXEL_FORMAT_BGRA8_UNORM_SRGB => [
            src.get(2).copied().unwrap_or(0),
            src.get(1).copied().unwrap_or(0),
            src.first().copied().unwrap_or(0),
            src.get(3).copied().unwrap_or(255),
        ],
        PIXEL_FORMAT_A8_UNORM => {
            let v = src.first().copied().unwrap_or(0);
            [v, v, v, v]
        }
        PIXEL_FORMAT_R8_UNORM => {
            let v = src.first().copied().unwrap_or(0);
            [v, v, v, 255]
        }
        PIXEL_FORMAT_RGBA16_FLOAT => {
            let f = |i: usize| -> f32 {
                let lo = src.get(i * 2).copied().unwrap_or(0);
                let hi = src.get(i * 2 + 1).copied().unwrap_or(0);
                f16_to_f32(u16::from_le_bytes([lo, hi]))
            };
            let to_u8 = |v: f32| -> u8 { (v.clamp(0.0, 1.0) * 255.0).round() as u8 };
            [to_u8(f(0)), to_u8(f(1)), to_u8(f(2)), to_u8(f(3))]
        }
        // RGBA8Unorm, RGBA8Unorm_sRGB and any unknown format: store as-is.
        _ => [
            src.first().copied().unwrap_or(0),
            src.get(1).copied().unwrap_or(0),
            src.get(2).copied().unwrap_or(0),
            src.get(3).copied().unwrap_or(255),
        ],
    }
}

/// Encodes canonical RGBA8 into `pixel_format`.
pub fn encode_pixel(pixel_format: usize, rgba: [u8; 4], dst: &mut [u8]) {
    match pixel_format {
        PIXEL_FORMAT_BGRA8_UNORM | PIXEL_FORMAT_BGRA8_UNORM_SRGB => {
            if dst.len() >= 4 {
                dst[0] = rgba[2];
                dst[1] = rgba[1];
                dst[2] = rgba[0];
                dst[3] = rgba[3];
            }
        }
        PIXEL_FORMAT_A8_UNORM => {
            if let Some(d) = dst.first_mut() {
                *d = rgba[3];
            }
        }
        PIXEL_FORMAT_R8_UNORM => {
            if let Some(d) = dst.first_mut() {
                *d = ((u32::from(rgba[0]) + u32::from(rgba[1]) + u32::from(rgba[2])) / 3) as u8;
            }
        }
        PIXEL_FORMAT_RGBA16_FLOAT => {
            for (i, c) in rgba.iter().enumerate() {
                let bits = f32_to_f16(f32::from(*c) / 255.0);
                if let Some(slot) = dst.get_mut(i * 2..i * 2 + 2) {
                    slot.copy_from_slice(&bits.to_le_bytes());
                }
            }
        }
        _ => {
            if dst.len() >= 4 {
                dst[..4].copy_from_slice(&rgba);
            }
        }
    }
}

/// Minimal IEEE-754 half-precision decoder (sufficient for pixel values).
#[must_use]
pub fn f16_to_f32(bits: u16) -> f32 {
    let sign = f32::from(bits >> 15) * -2.0 + 1.0;
    let exp = (bits >> 10) & 0x1f;
    let man = f32::from(bits & 0x3ff);
    if exp == 0 {
        sign * man * 2.0_f32.powi(-24)
    } else if exp == 31 {
        if man == 0.0 {
            sign * f32::INFINITY
        } else {
            f32::NAN
        }
    } else {
        sign * (1.0 + man / 1024.0) * 2.0_f32.powi(i32::from(exp) - 15)
    }
}

/// Minimal IEEE-754 half-precision encoder.
#[must_use]
pub fn f32_to_f16(value: f32) -> u16 {
    let v = value.clamp(-65504.0, 65504.0);
    let bits = v.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let mut exp = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    let man = (bits >> 13) & 0x3ff;
    if exp <= 0 {
        if exp < -10 {
            return sign;
        }
        let m = (man | 0x400) >> (1 - exp);
        return sign | (m as u16);
    }
    if exp >= 31 {
        return sign | 0x7c00;
    }
    exp = exp.clamp(1, 30);
    sign | ((exp as u16) << 10) | (man as u16)
}

/// Reads a `u8` slice from a guest pointer of `len` bytes.
///
/// Returns an empty slice for null pointers instead of panicking.
///
/// # Safety
/// `ptr` must either be null or point to `len` readable bytes.
pub(crate) unsafe fn bytes_from_ptr<'a>(ptr: *const c_void, len: usize) -> &'a [u8] {
    if ptr.is_null() || len == 0 {
        &[]
    } else {
        // SAFETY: guaranteed by the caller.
        unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), len) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bgra_replace_region_converts_to_canonical_rgba() {
        let mut img = Image::new(2, 2, PIXEL_FORMAT_BGRA8_UNORM);
        // Two BGRA pixels: (B=10,G=20,R=30,A=255) and (B=40,G=50,R=60,A=128).
        let src = [10u8, 20, 30, 255, 40, 50, 60, 128];
        assert!(img.replace_region(0, 0, 2, 1, &src, 8));
        assert_eq!(img.pixel(0, 0), [30, 20, 10, 255]);
        assert_eq!(img.pixel(1, 0), [60, 50, 40, 128]);
    }

    #[test]
    fn get_region_round_trips_bgra() {
        let mut img = Image::new(1, 1, PIXEL_FORMAT_BGRA8_UNORM);
        let src = [1u8, 2, 3, 4];
        assert!(img.replace_region(0, 0, 1, 1, &src, 4));
        let mut out = [0u8; 4];
        assert!(img.get_region(0, 0, 1, 1, &mut out, 4));
        assert_eq!(out, src);
    }

    #[test]
    fn replace_region_rejects_truncated_input() {
        let mut img = Image::new(4, 4, PIXEL_FORMAT_RGBA8_UNORM);
        assert!(!img.replace_region(0, 0, 2, 2, &[0u8; 8], 8));
    }

    #[test]
    fn replace_region_allows_tightly_packed_last_row() {
        let mut img = Image::new(2, 2, PIXEL_FORMAT_R8_UNORM);
        // Stride is 4, height is 2, last row only has width=2 bytes (total 6 bytes).
        let src = [10u8, 20, 0, 0, 30, 40];
        assert!(img.replace_region(0, 0, 2, 2, &src, 4));
        assert_eq!(img.pixel(0, 0)[0], 10);
        assert_eq!(img.pixel(1, 0)[0], 20);
        assert_eq!(img.pixel(0, 1)[0], 30);
        assert_eq!(img.pixel(1, 1)[0], 40);
    }

    #[test]
    fn half_float_round_trip() {
        for v in [0.0f32, 0.25, 0.5, 1.0] {
            let back = f16_to_f32(f32_to_f16(v));
            assert!((back - v).abs() < 0.01, "{v} -> {back}");
        }
    }
}

//! Geometry and value types shared across the Metal / CoreVideo compatible API.
//!
//! All of these mirror the exact layout of their Apple counterparts on
//! `x86_64`, because guest code passes them by value across the ABI boundary.

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CGPoint {
    pub x: f64,
    pub y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CGSize {
    pub width: f64,
    pub height: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CGRect {
    pub origin: CGPoint,
    pub size: CGSize,
}

impl CGRect {
    /// Rectangle covering `size` anchored at the origin.
    #[must_use]
    pub const fn with_size(width: f64, height: f64) -> Self {
        Self {
            origin: CGPoint { x: 0.0, y: 0.0 },
            size: CGSize { width, height },
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MTLOrigin {
    pub x: usize,
    pub y: usize,
    pub z: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MTLSize {
    pub width: usize,
    pub height: usize,
    pub depth: usize,
}

impl MTLSize {
    #[must_use]
    pub const fn new(width: usize, height: usize, depth: usize) -> Self {
        Self {
            width,
            height,
            depth,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MTLRegion {
    pub origin: MTLOrigin,
    pub size: MTLSize,
}

impl MTLRegion {
    #[must_use]
    pub const fn new(x: usize, y: usize, width: usize, height: usize) -> Self {
        Self {
            origin: MTLOrigin { x, y, z: 0 },
            size: MTLSize::new(width, height, 1),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MTLViewport {
    pub origin_x: f64,
    pub origin_y: f64,
    pub width: f64,
    pub height: f64,
    pub znear: f64,
    pub zfar: f64,
}

impl Default for MTLViewport {
    fn default() -> Self {
        Self {
            origin_x: 0.0,
            origin_y: 0.0,
            width: 0.0,
            height: 0.0,
            znear: 0.0,
            zfar: 1.0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MTLScissorRect {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MTLClearColor {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    pub alpha: f64,
}

impl Default for MTLClearColor {
    fn default() -> Self {
        Self {
            red: 0.0,
            green: 0.0,
            blue: 0.0,
            alpha: 1.0,
        }
    }
}

impl MTLClearColor {
    /// Converts the normalized clear color into 8-bit RGBA, clamped to `0..=1`.
    #[must_use]
    pub fn to_rgba8(self) -> [u8; 4] {
        let c = |v: f64| -> u8 {
            if v.is_nan() {
                0
            } else {
                (v.clamp(0.0, 1.0) * 255.0).round() as u8
            }
        };
        [c(self.red), c(self.green), c(self.blue), c(self.alpha)]
    }
}

/// `MTLPrimitiveType` values used by the command encoder.
pub mod primitive_type {
    pub const POINT: usize = 0;
    pub const LINE: usize = 1;
    pub const LINE_STRIP: usize = 2;
    pub const TRIANGLE: usize = 3;
    pub const TRIANGLE_STRIP: usize = 4;
}

/// `MTLLoadAction` values.
pub mod load_action {
    pub const DONT_CARE: usize = 0;
    pub const LOAD: usize = 1;
    pub const CLEAR: usize = 2;
}

/// `MTLStoreAction` values.
pub mod store_action {
    pub const DONT_CARE: usize = 0;
    pub const STORE: usize = 1;
    pub const MULTISAMPLE_RESOLVE: usize = 2;
    pub const STORE_AND_MULTISAMPLE_RESOLVE: usize = 3;
}

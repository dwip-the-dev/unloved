//! SwiftUI & Observation runtime foundations (`ViewNode`, `ObservationRegistrar`,
//! `Color`, `Font`, `EdgeInsets`, `ScenePhase`, `ButtonRole`, `ControlSize`,
//! and basic framebuffer layout/painting).

pub mod builders;
pub mod clipboard_ui;
pub mod compat_syms;
pub mod dynamic;
pub mod engine;
pub mod metadata;
pub mod render;
pub mod styles;
pub mod symbols;
pub mod trace;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use unloved_graphics::Framebuffer;

/// RGBA color in linear `[0.0, 1.0]` space.
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C)]
pub struct SwiftColor {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

impl SwiftColor {
    pub const CLEAR: Self = Self {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };
    pub const PRIMARY: Self = Self {
        r: 0.1,
        g: 0.1,
        b: 0.1,
        a: 1.0,
    };
    pub const SECONDARY: Self = Self {
        r: 0.45,
        g: 0.45,
        b: 0.48,
        a: 1.0,
    };
    pub const WHITE: Self = Self {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };
    pub const ACCENT: Self = Self {
        r: 0.0,
        g: 0.48,
        b: 0.45,
        a: 1.0,
    };

    #[must_use]
    pub fn to_argb_u32(self) -> u32 {
        let a = (self.a.clamp(0.0, 1.0) * 255.0).round() as u32;
        let r = (self.r.clamp(0.0, 1.0) * 255.0).round() as u32;
        let g = (self.g.clamp(0.0, 1.0) * 255.0).round() as u32;
        let b = (self.b.clamp(0.0, 1.0) * 255.0).round() as u32;
        (a << 24) | (r << 16) | (g << 8) | b
    }
}

/// Edge padding values matching `SwiftUI.EdgeInsets`.
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C)]
pub struct EdgeInsets {
    pub top: f64,
    pub leading: f64,
    pub bottom: f64,
    pub trailing: f64,
}

/// Declarative SwiftUI scene-graph node.
#[derive(Debug, Clone)]
pub enum ViewNode {
    Empty,
    Text {
        value: String,
        color: SwiftColor,
        font_size: f64,
    },
    Divider,
    Spacer {
        min_length: f64,
    },
    VStack {
        spacing: f64,
        children: Vec<ViewNode>,
    },
    HStack {
        spacing: f64,
        children: Vec<ViewNode>,
    },
    Padding {
        insets: EdgeInsets,
        child: Box<ViewNode>,
    },
    Background {
        color: SwiftColor,
        child: Box<ViewNode>,
    },
    ZStack {
        children: Vec<ViewNode>,
    },
    TextField {
        placeholder: String,
        value: String,
        focused: bool,
    },
    Button {
        id: u64,
        label: String,
    },
    Frame {
        width: Option<f64>,
        height: Option<f64>,
        child: Box<ViewNode>,
    },
    Opacity {
        alpha: f64,
        child: Box<ViewNode>,
    },
    Border {
        color: SwiftColor,
        radius: f64,
        width: f64,
        child: Box<ViewNode>,
    },
    Badge {
        label: String,
    },
}

/// Measured bounding rectangle during layout.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl ViewNode {
    /// Computes intrinsic `(width, height)` for simple stack/padding layouts.
    #[must_use]
    pub fn measure(&self) -> (f64, f64) {
        match self {
            ViewNode::Empty | ViewNode::Spacer { .. } => (0.0, 0.0),
            ViewNode::Divider => (1.0, 1.0),
            ViewNode::Text {
                value, font_size, ..
            } => (render::measure_text(value, *font_size), font_size * 1.35),
            ViewNode::Button { label, .. } => (render::measure_text(label, 13.0) + 24.0, 28.0),
            ViewNode::Badge { label } => (render::measure_text(label, 11.0) + 12.0, 20.0),
            ViewNode::TextField { .. } => (200.0, 32.0),
            ViewNode::Frame {
                width,
                height,
                child,
            } => {
                let (cw, ch) = child.measure();
                (width.unwrap_or(cw), height.unwrap_or(ch))
            }
            ViewNode::Opacity { child, .. } | ViewNode::Border { child, .. } => child.measure(),
            ViewNode::ZStack { children } => {
                let mut max_w = 0.0f64;
                let mut max_h = 0.0f64;
                for ch in children {
                    let (cw, ch_h) = ch.measure();
                    max_w = max_w.max(cw);
                    max_h = max_h.max(ch_h);
                }
                (max_w, max_h)
            }
            ViewNode::VStack { spacing, children } => {
                let mut max_w = 0.0f64;
                let mut total_h = 0.0f64;
                for (i, ch) in children.iter().enumerate() {
                    let (cw, ch_h) = ch.measure();
                    max_w = max_w.max(cw);
                    total_h += ch_h;
                    if i + 1 < children.len() {
                        total_h += *spacing;
                    }
                }
                (max_w, total_h)
            }
            ViewNode::HStack { spacing, children } => {
                let mut total_w = 0.0f64;
                let mut max_h = 0.0f64;
                for (i, ch) in children.iter().enumerate() {
                    let (cw, ch_h) = ch.measure();
                    total_w += cw;
                    max_h = max_h.max(ch_h);
                    if i + 1 < children.len() {
                        total_w += *spacing;
                    }
                }
                (total_w, max_h)
            }
            ViewNode::Padding { insets, child } => {
                let (cw, ch) = child.measure();
                (
                    cw + insets.leading + insets.trailing,
                    ch + insets.top + insets.bottom,
                )
            }
            ViewNode::Background { child, .. } => child.measure(),
        }
    }

    /// Paints background/divider/button primitives into `fb` within `bounds`.
    pub fn paint(&self, fb: &mut Framebuffer, bounds: LayoutRect) {
        match self {
            ViewNode::Background { color, child } => {
                fill_rect(fb, bounds, color.to_argb_u32());
                child.paint(fb, bounds);
            }
            ViewNode::Divider => {
                fill_rect(
                    fb,
                    LayoutRect {
                        x: bounds.x,
                        y: bounds.y,
                        w: bounds.w,
                        h: 1.0,
                    },
                    0xFFD8D8DC,
                );
            }
            ViewNode::Padding { insets, child } => {
                let inner = LayoutRect {
                    x: bounds.x + insets.leading,
                    y: bounds.y + insets.top,
                    w: (bounds.w - insets.leading - insets.trailing).max(0.0),
                    h: (bounds.h - insets.top - insets.bottom).max(0.0),
                };
                child.paint(fb, inner);
            }
            ViewNode::VStack { spacing, children } => {
                let total_gaps = if children.len() > 1 {
                    *spacing * (children.len() - 1) as f64
                } else {
                    0.0
                };
                let mut fixed_h = 0.0f64;
                let mut spacers = 0usize;
                for ch in children {
                    if matches!(ch, ViewNode::Spacer { .. }) {
                        spacers += 1;
                    } else {
                        fixed_h += ch.measure().1;
                    }
                }
                let spacer_h = if spacers > 0 {
                    ((bounds.h - fixed_h - total_gaps) / spacers as f64).max(0.0)
                } else {
                    0.0
                };
                let mut y = bounds.y;
                for ch in children {
                    let h = if let ViewNode::Spacer { min_length } = ch {
                        spacer_h.max(*min_length)
                    } else {
                        ch.measure().1
                    };
                    ch.paint(
                        fb,
                        LayoutRect {
                            x: bounds.x,
                            y,
                            w: bounds.w,
                            h,
                        },
                    );
                    y += h + *spacing;
                }
            }
            ViewNode::HStack { spacing, children } => {
                let total_gaps = if children.len() > 1 {
                    *spacing * (children.len() - 1) as f64
                } else {
                    0.0
                };
                let mut fixed_w = 0.0f64;
                let mut spacers = 0usize;
                for ch in children {
                    if matches!(ch, ViewNode::Spacer { .. }) {
                        spacers += 1;
                    } else {
                        fixed_w += ch.measure().0;
                    }
                }
                let spacer_w = if spacers > 0 {
                    ((bounds.w - fixed_w - total_gaps) / spacers as f64).max(0.0)
                } else {
                    0.0
                };
                let mut x = bounds.x;
                for ch in children {
                    let w = if let ViewNode::Spacer { min_length } = ch {
                        spacer_w.max(*min_length)
                    } else {
                        ch.measure().0
                    };
                    ch.paint(
                        fb,
                        LayoutRect {
                            x,
                            y: bounds.y,
                            w,
                            h: bounds.h,
                        },
                    );
                    x += w + *spacing;
                }
            }
            ViewNode::Frame {
                width,
                height,
                child,
            } => {
                let target = LayoutRect {
                    x: bounds.x,
                    y: bounds.y,
                    w: width.unwrap_or(bounds.w),
                    h: height.unwrap_or(bounds.h),
                };
                child.paint(fb, target);
            }
            ViewNode::Opacity { alpha, child } => {
                if *alpha > 0.01 {
                    child.paint(fb, bounds);
                }
            }
            ViewNode::Border {
                color,
                radius,
                width,
                child,
            } => {
                child.paint(fb, bounds);
                render::stroke_rounded_rect(fb, bounds, *radius, *width, *color);
            }
            ViewNode::Badge { label } => {
                render::fill_rounded_rect(
                    fb,
                    bounds,
                    4.0,
                    SwiftColor {
                        r: 0.90,
                        g: 0.91,
                        b: 0.94,
                        a: 1.0,
                    },
                );
                let tw = render::measure_text(label, 11.0);
                let tx = bounds.x + ((bounds.w - tw) * 0.5).max(4.0);
                let ty = bounds.y + ((bounds.h - 13.0) * 0.5).max(2.0);
                render::draw_text(
                    fb,
                    label,
                    tx,
                    ty,
                    11.0,
                    SwiftColor::SECONDARY,
                    (bounds.w - 6.0).max(4.0),
                );
            }
            ViewNode::ZStack { children } => {
                for ch in children {
                    ch.paint(fb, bounds);
                }
            }
            ViewNode::TextField {
                placeholder,
                value,
                focused,
            } => {
                render::fill_rounded_rect(fb, bounds, 7.0, SwiftColor::WHITE);
                let border = if *focused {
                    SwiftColor::ACCENT
                } else {
                    SwiftColor {
                        r: 0.80,
                        g: 0.81,
                        b: 0.85,
                        a: 1.0,
                    }
                };
                render::stroke_rounded_rect(fb, bounds, 7.0, 1.0, border);
                let (txt, col) = if value.is_empty() {
                    (placeholder.as_str(), SwiftColor::SECONDARY)
                } else {
                    (value.as_str(), SwiftColor::PRIMARY)
                };
                let ty = bounds.y + ((bounds.h - 16.0) * 0.5).max(4.0);
                render::draw_text(
                    fb,
                    txt,
                    bounds.x + 10.0,
                    ty,
                    13.0,
                    col,
                    (bounds.w - 20.0).max(8.0),
                );
            }
            ViewNode::Button { label, .. } => {
                render::fill_rounded_rect(fb, bounds, 6.0, SwiftColor::ACCENT);
                let tw = render::measure_text(label, 13.0);
                let tx = bounds.x + ((bounds.w - tw) * 0.5).max(8.0);
                let ty = bounds.y + ((bounds.h - 16.0) * 0.5).max(2.0);
                render::draw_text(fb, label, tx, ty, 13.0, SwiftColor::WHITE, bounds.w - 8.0);
            }
            ViewNode::Text {
                value,
                color,
                font_size,
            } => {
                render::draw_text(fb, value, bounds.x, bounds.y, *font_size, *color, bounds.w);
            }
            ViewNode::Empty | ViewNode::Spacer { .. } => {}
        }
    }
}

fn fill_rect(fb: &mut Framebuffer, r: LayoutRect, argb: u32) {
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
            pixels[row + x] = argb & 0x00FF_FFFF;
        }
    }
}

/// Real `Observation.ObservationRegistrar` tracking `(object, key_path)` listeners.
type ObserverCb = Box<dyn FnOnce() + Send>;

#[derive(Default)]
struct ObservationState {
    next_id: u64,
    listeners: HashMap<(usize, usize), Vec<ObserverCb>>,
}

fn observation_state() -> &'static Mutex<ObservationState> {
    static STATE: OnceLock<Mutex<ObservationState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(ObservationState::default()))
}

static NEXT_REGISTRAR_ID: AtomicU64 = AtomicU64::new(1);

pub fn observation_register_listener(obj: usize, key_path: usize, cb: ObserverCb) {
    if let Ok(mut st) = observation_state().lock() {
        st.next_id += 1;
        st.listeners.entry((obj, key_path)).or_default().push(cb);
    }
}

pub fn observation_notify_change(obj: usize, key_path: usize) -> usize {
    let cbs = observation_state()
        .lock()
        .ok()
        .and_then(|mut st| st.listeners.remove(&(obj, key_path)))
        .unwrap_or_default();
    let count = cbs.len();
    for cb in cbs {
        cb();
    }
    count
}

extern "C" fn obs_registrar_init() -> u64 {
    NEXT_REGISTRAR_ID.fetch_add(1, Ordering::Relaxed)
}

extern "C" fn obs_registrar_noop() {}

extern "C" fn obs_registrar_did_set(obj: usize, key_path: usize) {
    let _ = observation_notify_change(obj, key_path);
}

#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
extern "C" fn obs_registrar_with_mutation() {
    // Swift `swiftcc` x86_64 ABI for:
    //   ObservationRegistrar.withMutation<T, Member, MutationResult>(
    //       of subject: T, keyPath: KeyPath<T, Member>, _ mutation: () throws -> MutationResult
    //   ) rethrows -> MutationResult
    // Entry registers: rax = sret (if indirect), rdi = &subject, rsi = keyPath,
    //   rdx = mutation fn ptr, rcx = mutation closure context, r12 = swifterror, r13 = registrar.
    core::arch::naked_asm!(
        "push r13",
        "push rdi",
        "push rsi",
        "mov r13, rcx",
        "call rdx",
        "test r12, r12",
        "jnz 2f",
        "push rax",
        "push rdx",
        "mov rdi, [rsp + 24]",
        "mov rsi, [rsp + 16]",
        "call {did_set}",
        "pop rdx",
        "pop rax",
        "2:",
        "pop rsi",
        "pop rdi",
        "pop r13",
        "ret",
        did_set = sym obs_registrar_did_set,
    );
}

#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
extern "C" fn obs_with_observation_tracking() {
    // Swift `swiftcc` x86_64 ABI for:
    //   withObservationTracking<T>(_ apply: () -> T, onChange: @autoclosure () -> @Sendable () -> Void) -> T
    // Entry registers: rax = sret (if indirect), rdi = apply fn ptr, rsi = apply closure context.
    core::arch::naked_asm!("push r13", "mov r13, rsi", "call rdi", "pop r13", "ret",);
}

/// Resolves `SwiftUI.framework` and `libswiftObservation.dylib` symbols.
#[must_use]
pub fn resolve_swiftui_symbol(symbol_name: &str) -> Option<usize> {
    let normalized = symbol_name.strip_prefix('_').unwrap_or(symbol_name);

    // `Observation` (`libswiftObservation.dylib`)
    if normalized.starts_with("$s11Observation") {
        let addr = match normalized {
            "$s11Observation0A9RegistrarVACycfC" => obs_registrar_init as *const () as usize,
            "$s11Observation0A9RegistrarV6access_7keyPathyx_s03KeyE0Cyxq_GtAA10ObservableRzr0_lF"
            | "$s11Observation0A9RegistrarV7willSet_7keyPathyx_s03KeyF0Cyxq_GtAA10ObservableRzr0_lF" => {
                obs_registrar_noop as *const () as usize
            }
            "$s11Observation0A9RegistrarV12withMutation2of7keyPath_q0_x_s03KeyG0Cyxq_Gq0_yKXEtKAA10ObservableRzr1_lF" => {
                #[cfg(target_arch = "x86_64")]
                {
                    obs_registrar_with_mutation as *const () as usize
                }
                #[cfg(not(target_arch = "x86_64"))]
                {
                    obs_registrar_noop as *const () as usize
                }
            }
            "$s11Observation04withA8Tracking_8onChangexxyXE_yyYbcyXKtlF" => {
                #[cfg(target_arch = "x86_64")]
                {
                    obs_with_observation_tracking as *const () as usize
                }
                #[cfg(not(target_arch = "x86_64"))]
                {
                    obs_registrar_noop as *const () as usize
                }
            }
            "$s11Observation0A9RegistrarV6didSet_7keyPathyx_s03KeyF0Cyxq_GtAA10ObservableRzr0_lF" => {
                obs_registrar_did_set as *const () as usize
            }
            _ => return None,
        };
        return Some(addr);
    }

    symbols::resolve_swiftui_framework_symbol(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn view_layout_and_background_paint_work() {
        let tree = ViewNode::Background {
            color: SwiftColor::WHITE,
            child: Box::new(ViewNode::Padding {
                insets: EdgeInsets {
                    top: 8.0,
                    leading: 8.0,
                    bottom: 8.0,
                    trailing: 8.0,
                },
                child: Box::new(ViewNode::VStack {
                    spacing: 4.0,
                    children: vec![
                        ViewNode::Text {
                            value: "Maccy".into(),
                            color: SwiftColor::PRIMARY,
                            font_size: 14.0,
                        },
                        ViewNode::Divider,
                        ViewNode::Button {
                            id: 1,
                            label: "Copy".into(),
                        },
                    ],
                }),
            }),
        };
        let (w, h) = tree.measure();
        assert!(w > 50.0 && h > 50.0);

        let mut fb = Framebuffer::new(200, 120);
        tree.paint(
            &mut fb,
            LayoutRect {
                x: 0.0,
                y: 0.0,
                w: 200.0,
                h: 120.0,
            },
        );
        assert_eq!(fb.pixels()[0], 0x00FF_FFFF);
    }

    #[test]
    fn observation_registrar_fires_listeners_once() {
        let fired = Arc::new(AtomicU64::new(0));
        let f2 = Arc::clone(&fired);
        observation_register_listener(
            0x1000,
            0x2000,
            Box::new(move || {
                f2.fetch_add(1, Ordering::Relaxed);
            }),
        );
        assert_eq!(observation_notify_change(0x1000, 0x2000), 1);
        assert_eq!(fired.load(Ordering::Relaxed), 1);
        assert_eq!(observation_notify_change(0x1000, 0x2000), 0);
    }
}

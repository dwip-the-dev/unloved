//! AppKit framework compatibility subsystem for Unloved.
//!
//! Registers `NSApplication`, `NSWindow`, `NSView`, `NSColor`, `NSBezierPath`,
//! `NSScreen`, `NSEvent`, and `NSApplicationMain` in `unloved-objc`, bridging
//! Cocoa windows and `NSView::drawRect:` directly onto Linux Wayland/X11
//! windows via `unloved-window` + `unloved-graphics` + `unloved-coregraphics`.

#![allow(clippy::not_unsafe_ptr_arg_deref)]

pub mod file_panel;
pub mod flutter_runloop;
pub mod hosting;
pub mod nib_loader;
pub mod pasteboard;
pub mod quartzcore;
pub mod view_renderer;
pub mod application;
pub mod color;
pub mod event_loop;
pub mod state;
pub mod view;
pub mod window;

pub use application::appkit_nsapplication_main;
use application::*;
use color::*;
use crate::event_loop::nsapp_run;
use state::*;
use view::*;
use window::*;

use std::collections::HashMap;
use std::ffi::{c_char, c_int};
use std::ptr;
use std::sync::{Mutex, Once, OnceLock};

use thiserror::Error;
use tracing::{info, warn};
use unloved_corefoundation::cfstring_to_rust;
use unloved_coregraphics::{
    cg_context_fill_rect, cg_context_set_rgb_fill_color, current_cg_context,
    set_current_cg_context, CGContext, CGPoint, CGRect, CGSize,
};
use unloved_foundation::ensure_foundation_initialized;
use unloved_graphics::RgbaColor;
use unloved_objc::msg_send::unloved_objc_msgSend;
use unloved_objc::{
    objc_alloc_instance, register_native_class, sel_register_name, Id, ObjcObject, Sel,
};
use unloved_window::{
    detect_display_backend, run_window_interactive, InputEvent, MouseButtonKind, WindowSpec,
};

/// Errors produced by AppKit compatibility APIs.
#[derive(Debug, Error)]
pub enum AppKitError {
    #[error("AppKit API is not yet implemented: {0}")]
    NotImplemented(&'static str),
}

static INIT_APPKIT: Once = Once::new();

#[derive(Clone)]
struct WindowState {
    title: String,
    frame: CGRect,
    content_view: usize,
    content_view_controller: usize,
    first_responder: usize,
    visible: bool,
}

#[derive(Clone)]
struct ViewState {
    frame: CGRect,
    bounds: Option<CGRect>,
    superview: usize,
    subviews: Vec<usize>,
    layer: usize,
    wants_layer: bool,
    autoresizing_mask: usize,
    identifier: Option<String>,
}

#[derive(Clone, Copy)]
struct ColorState {
    r: f64,
    g: f64,
    b: f64,
    a: f64,
}

struct AppKitState {
    ns_app: usize,
    delegate: usize,
    windows: Vec<usize>,
    window_data: HashMap<usize, WindowState>,
    view_data: HashMap<usize, ViewState>,
    color_data: HashMap<usize, ColorState>,
    auto_close_frames: Option<u32>,
    bundle_title: Option<String>,
}

fn state() -> &'static Mutex<AppKitState> {
    static STATE: OnceLock<Mutex<AppKitState>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(AppKitState {
            ns_app: 0,
            delegate: 0,
            windows: Vec::new(),
            window_data: HashMap::new(),
            view_data: HashMap::new(),
            color_data: HashMap::new(),
            auto_close_frames: None,
            bundle_title: None,
        })
    })
}

/// Optional test hook: exit the AppKit event loop cleanly after presenting `N` frames.
pub fn set_auto_close_after_frames(frames: Option<u32>) {
    if let Ok(mut st) = state().lock() {
        st.auto_close_frames = frames;
    }
}

#[unsafe(no_mangle)]
/// Returns the active app bundle display name (e.g. from `Info.plist`), if set.
#[must_use]
pub fn bundle_title() -> Option<String> {
    state().lock().ok().and_then(|st| st.bundle_title.clone())
}

/// Ensures all AppKit Objective-C classes (`NSApplication`, `NSWindow`, `NSView`, etc.)
/// are registered.
pub fn ensure_appkit_initialized() {
    ensure_foundation_initialized();
    INIT_APPKIT.call_once(|| {
        register_nsapplication();
        register_nswindow();
        register_nsview();
        color::register_nscolor();
        color::register_nsbezierpath();
        color::register_nsscreen();
        quartzcore::register_quartzcore_and_extended_appkit();
        file_panel::register_file_panel_classes();
    });
}

// ---- NSWindow ----

extern "C" fn nswindow_init(
    this: Id,
    _cmd: Sel,
    content_rect: CGRect,
    _style_mask: usize,
    _backing: usize,
    _defer: bool,
) -> Id {
    if let Ok(mut st) = state().lock() {
        let id = this as usize;
        if !st.windows.contains(&id) {
            st.windows.push(id);
        }
        st.window_data.insert(
            id,
            WindowState {
                title: "Unloved Window".to_string(),
                frame: content_rect,
                content_view: 0,
                content_view_controller: 0,
                first_responder: 0,
                visible: false,
            },
        );
    }
    this
}

extern "C" fn nswindow_set_title(this: Id, _cmd: Sel, title: Id) {
    let title_str = cfstring_to_rust(title.cast()).unwrap_or_default();
    if let Ok(mut st) = state().lock() {
        if let Some(w) = st.window_data.get_mut(&(this as usize)) {
            w.title = title_str;
        }
    }
}

fn default_view_state(frame: CGRect) -> ViewState {
    ViewState {
        frame,
        bounds: None,
        superview: 0,
        subviews: Vec::new(),
        layer: 0,
        wants_layer: false,
        autoresizing_mask: 0,
        identifier: None,
    }
}

/// Resolves the deepest `NSView` that can handle `sel` for an incoming event.
///
/// For pointer events, performs a reverse-order subview hit test; for keyboard
/// events, prefers the window's `firstResponder`, then falls back to the
/// deepest view implementing `sel` (such as `FlutterView` inside a container).
fn find_event_target(
    win_id: usize,
    content_view: usize,
    loc: CGPoint,
    is_key: bool,
    sel: Sel,
) -> usize {
    let (first_resp, content_vc) = if win_id != 0 {
        state()
            .lock()
            .ok()
            .and_then(|st| {
                st.window_data
                    .get(&win_id)
                    .map(|w| (w.first_responder, w.content_view_controller))
            })
            .unwrap_or((0, 0))
    } else {
        (0, 0)
    };

    if is_key
        && first_resp != 0
        && first_resp != win_id
        && unloved_objc::objc_lookup_imp_quiet(first_resp as Id, sel) != 0
    {
        return first_resp;
    }

    // Collect view hierarchy snapshot recursively (depth-first, reverse subview order).
    fn walk_hit(view: usize, pt: CGPoint, depth: usize, check_bounds: bool) -> Vec<usize> {
        if view == 0 || depth > 16 {
            return Vec::new();
        }
        let (frame, subviews) = match state().lock() {
            Ok(st) => match st.view_data.get(&view) {
                Some(v) => (v.frame, v.subviews.clone()),
                None => return vec![view],
            },
            Err(_) => return vec![view],
        };
        if check_bounds
            && frame.size.width > 0.0
            && frame.size.height > 0.0
            && (pt.x < frame.origin.x
                || pt.y < frame.origin.y
                || pt.x > frame.origin.x + frame.size.width
                || pt.y > frame.origin.y + frame.size.height)
        {
            return Vec::new();
        }
        let local = CGPoint {
            x: pt.x - frame.origin.x,
            y: pt.y - frame.origin.y,
        };
        let mut order = Vec::new();
        for &sub in subviews.iter().rev() {
            order.extend(walk_hit(sub, local, depth + 1, check_bounds));
        }
        order.push(view);
        order
    }

    let mut candidates = if content_view == 0 {
        Vec::new()
    } else if is_key {
        walk_hit(content_view, loc, 0, false)
    } else {
        let hit = walk_hit(content_view, loc, 0, true);
        if hit.is_empty() {
            walk_hit(content_view, loc, 0, false)
        } else {
            hit
        }
    };

    // Real Cocoa responder chain: after the view hierarchy, check the
    // window's contentViewController (e.g. FlutterViewController) and window.
    if content_vc != 0 && !candidates.contains(&content_vc) {
        candidates.push(content_vc);
    }
    if win_id != 0 && !candidates.contains(&win_id) {
        candidates.push(win_id);
    }

    // Prefer the first responder in the chain that actually implements `sel`.
    for &view in &candidates {
        if unloved_objc::objc_lookup_imp_quiet(view as Id, sel) != 0 {
            return view;
        }
    }
    0
}

fn sync_layer_frame(layer: usize, size: CGSize) {
    if layer == 0 || size.width <= 0.0 || size.height <= 0.0 {
        return;
    }
    let set_frame: extern "C" fn(Id, Sel, CGRect) =
        unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
    let rect = CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size,
    };
    set_frame(layer as Id, sel_register_name(c"setFrame:".as_ptr()), rect);
    set_frame(layer as Id, sel_register_name(c"setBounds:".as_ptr()), rect);
}

fn propagate_view_frame(view_id: usize, new_frame: CGRect, is_root: bool) {
    if view_id == 0 {
        return;
    }
    let (layer_to_sync, children) = {
        let Ok(mut st) = state().lock() else {
            return;
        };
        let (layer_id, subviews, child_rect) = {
            let entry = st
                .view_data
                .entry(view_id)
                .or_insert_with(|| default_view_state(new_frame));
            let prev_size = entry.frame.size;
            let was_empty = prev_size.width <= 0.0 || prev_size.height <= 0.0;
            let updated_frame = if is_root || was_empty {
                new_frame
            } else {
                let mut f = entry.frame;
                if (entry.autoresizing_mask & 2) != 0 {
                    f.size.width = new_frame.size.width;
                }
                if (entry.autoresizing_mask & 16) != 0 {
                    f.size.height = new_frame.size.height;
                }
                f
            };
            entry.frame = updated_frame;
            if let Some(ref mut b) = entry.bounds {
                b.size = updated_frame.size;
            }
            let child_rect = CGRect {
                origin: CGPoint { x: 0.0, y: 0.0 },
                size: updated_frame.size,
            };
            (entry.layer, entry.subviews.clone(), child_rect)
        };
        let n_subs = subviews.len();
        let children: Vec<(usize, bool)> = subviews
            .into_iter()
            .filter_map(|sub| {
                if sub == 0 {
                    return None;
                }
                let sub_st = st.view_data.get(&sub);
                let empty = sub_st
                    .map(|v| v.frame.size.width <= 0.0 || v.frame.size.height <= 0.0)
                    .unwrap_or(true);
                let resizable = sub_st
                    .map(|v| (v.autoresizing_mask & (2 | 16)) != 0)
                    .unwrap_or(false);
                if empty || resizable || n_subs == 1 {
                    Some((sub, empty || n_subs == 1))
                } else {
                    None
                }
            })
            .collect();
        ((layer_id, child_rect.size), (child_rect, children))
    };
    sync_layer_frame(layer_to_sync.0, layer_to_sync.1);
    for (sub, empty) in children.1 {
        propagate_view_frame(sub, children.0, empty);
    }
}

extern "C" fn nswindow_set_content_view(this: Id, _cmd: Sel, view: Id) {
    if !view.is_null() {
        let _ = unloved_objc::objc_retain(view);
    }
    let view_frame = if !view.is_null() {
        state()
            .lock()
            .ok()
            .and_then(|st| st.view_data.get(&(view as usize)).map(|v| v.frame))
    } else {
        None
    };
    let win_frame = if let Ok(mut st) = state().lock() {
        // Guest NSWindow subclasses (Maccy's FloatingPanel) may set their
        // content view without going through our initWithContentRect: hook.
        if !st.window_data.contains_key(&(this as usize)) {
            if !st.windows.contains(&(this as usize)) {
                st.windows.push(this as usize);
            }
            let frame = if let Some(f) = view_frame {
                f
            } else {
                CGRect {
                    origin: CGPoint { x: 0.0, y: 0.0 },
                    size: CGSize {
                        width: 450.0,
                        height: 800.0,
                    },
                }
            };
            st.window_data.insert(
                this as usize,
                WindowState {
                    title: String::new(),
                    frame,
                    content_view: 0,
                    content_view_controller: 0,
                    first_responder: 0,
                    visible: false,
                },
            );
        }
        if let Some(w) = st.window_data.get_mut(&(this as usize)) {
            w.content_view = view as usize;
            Some(w.frame)
        } else {
            None
        }
    } else {
        None
    };
    if !view.is_null() {
        if let Some(f) = win_frame {
            if f.size.width > 0.0 && f.size.height > 0.0 {
                propagate_view_frame(
                    view as usize,
                    CGRect {
                        origin: CGPoint { x: 0.0, y: 0.0 },
                        size: f.size,
                    },
                    true,
                );
            }
        }
    }
}

extern "C" fn nswindow_content_view(this: Id, _cmd: Sel) -> Id {
    state()
        .lock()
        .ok()
        .and_then(|st| {
            st.window_data
                .get(&(this as usize))
                .map(|w| w.content_view as Id)
        })
        .unwrap_or(ptr::null_mut())
}

extern "C" fn nswindow_make_key_and_order_front(this: Id, _cmd: Sel, _sender: Id) {
    if let Ok(mut st) = state().lock() {
        let id = this as usize;
        if let Some(w) = st.window_data.get_mut(&id) {
            w.visible = true;
        }
        st.windows.retain(|&w| w != id);
        st.windows.push(id);
    }
    view_renderer::mark_dirty();
}

extern "C" fn nswindow_order_front_regardless(this: Id, _cmd: Sel) {
    if let Ok(mut st) = state().lock() {
        if !st.windows.contains(&(this as usize)) {
            st.windows.push(this as usize);
        }
        let id = this as usize;
        st.window_data.entry(id).or_insert_with(|| WindowState {
            title: String::new(),
            frame: CGRect {
                origin: CGPoint { x: 0.0, y: 0.0 },
                size: CGSize {
                    width: 450.0,
                    height: 800.0,
                },
            },
            content_view: 0,
            content_view_controller: 0,
            first_responder: 0,
            visible: false,
        });
        if let Some(w) = st.window_data.get_mut(&id) {
            w.visible = true;
        }
    }
}

extern "C" fn nswindow_center(_this: Id, _cmd: Sel) {}

extern "C" fn nswindow_close(this: Id, _cmd: Sel) {
    if let Ok(mut st) = state().lock() {
        if let Some(w) = st.window_data.get_mut(&(this as usize)) {
            w.visible = false;
        }
    }
    view_renderer::mark_dirty();
}

extern "C" fn nswindow_set_frame_origin(this: Id, _cmd: Sel, origin: CGPoint) {
    if let Ok(mut st) = state().lock() {
        if let Some(w) = st.window_data.get_mut(&(this as usize)) {
            w.frame.origin = origin;
        }
    }
}

extern "C" fn nswindow_frame(this: Id, _cmd: Sel) -> CGRect {
    state()
        .lock()
        .ok()
        .and_then(|st| st.window_data.get(&(this as usize)).map(|w| w.frame))
        .unwrap_or(unloved_coregraphics::CG_RECT_ZERO)
}

extern "C" fn nswindow_set_frame_display(this: Id, _cmd: Sel, frame: CGRect, _display: bool) {
    let content_view = if let Ok(mut st) = state().lock() {
        if let Some(w) = st.window_data.get_mut(&(this as usize)) {
            w.frame = frame;
            w.content_view
        } else {
            0
        }
    } else {
        0
    };
    if content_view != 0 && frame.size.width > 0.0 && frame.size.height > 0.0 {
        propagate_view_frame(
            content_view,
            CGRect {
                origin: CGPoint { x: 0.0, y: 0.0 },
                size: frame.size,
            },
            true,
        );
    }
}

extern "C" fn nswindow_set_content_view_controller(this: Id, _cmd: Sel, vc: Id) {
    if !vc.is_null() {
        // Retain controller for the lifetime of the window so FlutterViewController is not disposed.
        let _ = unloved_objc::objc_retain(vc);
        if let Ok(mut st) = state().lock() {
            if let Some(w) = st.window_data.get_mut(&(this as usize)) {
                w.content_view_controller = vc as usize;
            }
        }
        let view_sel = sel_register_name(c"view".as_ptr());
        let get_view: extern "C" fn(Id, Sel) -> Id =
            unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
        let send0: extern "C" fn(Id, Sel) =
            unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
        let view = get_view(vc, view_sel);
        if !view.is_null() {
            nswindow_set_content_view(this, ptr::null(), view);
        }
        send0(vc, sel_register_name(c"viewDidLoad".as_ptr()));
        send0(vc, sel_register_name(c"viewWillAppear".as_ptr()));
        send0(vc, sel_register_name(c"viewDidAppear".as_ptr()));
    }
}

extern "C" fn nswindow_content_view_controller(this: Id, _cmd: Sel) -> Id {
    state()
        .lock()
        .ok()
        .and_then(|st| {
            st.window_data
                .get(&(this as usize))
                .map(|w| w.content_view_controller as Id)
        })
        .unwrap_or(ptr::null_mut())
}

extern "C" fn nswindow_scale_factor(_this: Id, _cmd: Sel) -> f64 {
    1.0
}

extern "C" fn nswindow_screen(_this: Id, _cmd: Sel) -> Id {
    let cls = unsafe { unloved_objc::objc_get_class(c"NSScreen".as_ptr()) };
    if cls.is_null() {
        return ptr::null_mut();
    }
    nsscreen_main(cls.cast(), ptr::null())
}

extern "C" fn nswindow_make_first_responder(this: Id, _cmd: Sel, resp: Id) -> bool {
    if let Ok(mut st) = state().lock() {
        if let Some(w) = st.window_data.get_mut(&(this as usize)) {
            w.first_responder = resp as usize;
        }
    }
    true
}
extern "C" fn nswindow_first_responder(this: Id, _cmd: Sel) -> Id {
    state()
        .lock()
        .ok()
        .and_then(|st| {
            st.window_data
                .get(&(this as usize))
                .map(|w| w.first_responder as Id)
        })
        .unwrap_or(ptr::null_mut())
}
extern "C" fn nswindow_window_number(_this: Id, _cmd: Sel) -> isize {
    1
}
extern "C" fn nswindow_convert_point_screen(_this: Id, _cmd: Sel, pt: CGPoint) -> CGPoint {
    pt
}
extern "C" fn nswindow_convert_rect_screen(_this: Id, _cmd: Sel, r: CGRect) -> CGRect {
    r
}
extern "C" fn nswindow_false(_this: Id, _cmd: Sel) -> bool {
    false
}
extern "C" fn nswindow_true(_this: Id, _cmd: Sel) -> bool {
    true
}
extern "C" fn nswindow_true_id(_this: Id, _cmd: Sel, _arg: Id) -> bool {
    true
}
extern "C" fn nswindow_false_id(_this: Id, _cmd: Sel, _arg: Id) -> bool {
    false
}
extern "C" fn nswindow_noop(_this: Id, _cmd: Sel) {}
extern "C" fn nswindow_noop_id(_this: Id, _cmd: Sel, _arg: Id) {}
extern "C" fn nswindow_noop_bool(_this: Id, _cmd: Sel, _arg: bool) {}
extern "C" fn nswindow_noop_size(_this: Id, _cmd: Sel, _size: CGSize) {}
extern "C" fn nspasteboard_general(cls: Id, _cmd: Sel) -> Id {
    static PB: OnceLock<usize> = OnceLock::new();
    *PB.get_or_init(|| objc_alloc_instance(cls.cast()) as usize) as Id
}

fn register_nswindow() {
    register_native_class(
        "NSPasteboard",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
            (
                "changeCount",
                pasteboard::nspasteboard_change_count as *const () as usize,
            ),
            (
                "stringForType:",
                pasteboard::nspasteboard_string_for_type as *const () as usize,
            ),
            (
                "dataForType:",
                pasteboard::nspasteboard_data_for_type as *const () as usize,
            ),
            (
                "types",
                pasteboard::nspasteboard_types as *const () as usize,
            ),
            (
                "clearContents",
                pasteboard::nspasteboard_clear as *const () as usize,
            ),
            (
                "setString:forType:",
                pasteboard::nspasteboard_set_str as *const () as usize,
            ),
            (
                "writeObjects:",
                pasteboard::nspasteboard_write_objects as *const () as usize,
            ),
        ],
        &[(
            "generalPasteboard",
            nspasteboard_general as *const () as usize,
        )],
    );
    register_native_class(
        "NSWindow",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
            (
                "initWithContentRect:styleMask:backing:defer:",
                nswindow_init as *const () as usize,
            ),
            ("awakeFromNib", nswindow_noop as *const () as usize),
            ("setDelegate:", nswindow_noop_id as *const () as usize),
            ("setTitle:", nswindow_set_title as *const () as usize),
            (
                "setContentView:",
                nswindow_set_content_view as *const () as usize,
            ),
            (
                "setContentViewController:",
                nswindow_set_content_view_controller as *const () as usize,
            ),
            (
                "contentViewController",
                nswindow_content_view_controller as *const () as usize,
            ),
            (
                "setFrame:display:",
                nswindow_set_frame_display as *const () as usize,
            ),
            ("contentView", nswindow_content_view as *const () as usize),
            (
                "makeKeyAndOrderFront:",
                nswindow_make_key_and_order_front as *const () as usize,
            ),
            (
                "orderFrontRegardless",
                nswindow_order_front_regardless as *const () as usize,
            ),
            (
                "orderFront:",
                nswindow_order_front_regardless as *const () as usize,
            ),
            (
                "makeKey",
                nswindow_order_front_regardless as *const () as usize,
            ),
            (
                "makeFirstResponder:",
                nswindow_make_first_responder as *const () as usize,
            ),
            (
                "firstResponder",
                nswindow_first_responder as *const () as usize,
            ),
            ("windowNumber", nswindow_window_number as *const () as usize),
            (
                "convertPointToScreen:",
                nswindow_convert_point_screen as *const () as usize,
            ),
            (
                "convertPointFromScreen:",
                nswindow_convert_point_screen as *const () as usize,
            ),
            (
                "convertRectToScreen:",
                nswindow_convert_rect_screen as *const () as usize,
            ),
            (
                "convertRectFromScreen:",
                nswindow_convert_rect_screen as *const () as usize,
            ),
            ("isMiniaturized", nswindow_false as *const () as usize),
            ("isKeyWindow", nswindow_true as *const () as usize),
            ("isVisible", nswindow_true as *const () as usize),
            ("setIsVisible:", nswindow_noop_bool as *const () as usize),
            ("setLevel:", nswindow_noop_id as *const () as usize),
            ("setToolbar:", nswindow_noop_id as *const () as usize),
            (
                "setBackgroundColor:",
                nswindow_noop_id as *const () as usize,
            ),
            ("setRestorable:", nswindow_noop_bool as *const () as usize),
            (
                "setAnimationBehavior:",
                nswindow_noop_id as *const () as usize,
            ),
            (
                "setTitlebarAppearsTransparent:",
                nswindow_noop_bool as *const () as usize,
            ),
            (
                "setReleasedWhenClosed:",
                nswindow_noop_bool as *const () as usize,
            ),
            (
                "setFrameOrigin:",
                nswindow_set_frame_origin as *const () as usize,
            ),
            ("setMinSize:", nswindow_noop_size as *const () as usize),
            ("setMaxSize:", nswindow_noop_size as *const () as usize),
            (
                "setFrameUsingName:",
                nswindow_false_id as *const () as usize,
            ),
            (
                "setFrameAutosaveName:",
                nswindow_true_id as *const () as usize,
            ),
            (
                "saveFrameUsingName:",
                nswindow_noop_id as *const () as usize,
            ),
            ("center", nswindow_center as *const () as usize),
            ("close", nswindow_close as *const () as usize),
            ("frame", nswindow_frame as *const () as usize),
            ("screen", nswindow_screen as *const () as usize),
            (
                "backingScaleFactor",
                nswindow_scale_factor as *const () as usize,
            ),
        ],
        &[],
    );
}

// ---- NSView ----

extern "C" fn nsview_init_with_frame(this: Id, _cmd: Sel, frame: CGRect) -> Id {
    if let Ok(mut st) = state().lock() {
        st.view_data
            .insert(this as usize, default_view_state(frame));
    }
    this
}

extern "C" fn nsview_frame(this: Id, _cmd: Sel) -> CGRect {
    state()
        .lock()
        .ok()
        .and_then(|st| st.view_data.get(&(this as usize)).map(|v| v.frame))
        .unwrap_or(unloved_coregraphics::CG_RECT_ZERO)
}

extern "C" fn nsview_bounds(this: Id, _cmd: Sel) -> CGRect {
    state()
        .lock()
        .ok()
        .and_then(|st| {
            st.view_data.get(&(this as usize)).map(|v| {
                v.bounds.unwrap_or(CGRect {
                    origin: CGPoint { x: 0.0, y: 0.0 },
                    size: v.frame.size,
                })
            })
        })
        .unwrap_or(unloved_coregraphics::CG_RECT_ZERO)
}

extern "C" fn nsview_set_frame(this: Id, _cmd: Sel, frame: CGRect) {
    propagate_view_frame(this as usize, frame, true);
}

extern "C" fn nsview_set_frame_size(this: Id, _cmd: Sel, size: CGSize) {
    let origin = state()
        .lock()
        .ok()
        .and_then(|st| st.view_data.get(&(this as usize)).map(|v| v.frame.origin))
        .unwrap_or(CGPoint { x: 0.0, y: 0.0 });
    propagate_view_frame(this as usize, CGRect { origin, size }, true);
}

extern "C" fn nsview_set_frame_origin(this: Id, _cmd: Sel, origin: CGPoint) {
    if let Ok(mut st) = state().lock() {
        let entry = st
            .view_data
            .entry(this as usize)
            .or_insert_with(|| default_view_state(unloved_coregraphics::CG_RECT_ZERO));
        entry.frame.origin = origin;
    }
}

extern "C" fn nsview_set_bounds(this: Id, _cmd: Sel, bounds: CGRect) {
    if let Ok(mut st) = state().lock() {
        let entry = st
            .view_data
            .entry(this as usize)
            .or_insert_with(|| default_view_state(unloved_coregraphics::CG_RECT_ZERO));
        entry.bounds = Some(bounds);
    }
}

extern "C" fn nsview_set_autoresizing_mask(this: Id, _cmd: Sel, mask: usize) {
    if let Ok(mut st) = state().lock() {
        let entry = st
            .view_data
            .entry(this as usize)
            .or_insert_with(|| default_view_state(unloved_coregraphics::CG_RECT_ZERO));
        entry.autoresizing_mask = mask;
    }
}

extern "C" fn nsview_autoresizing_mask(this: Id, _cmd: Sel) -> usize {
    state()
        .lock()
        .ok()
        .and_then(|st| {
            st.view_data
                .get(&(this as usize))
                .map(|v| v.autoresizing_mask)
        })
        .unwrap_or(0)
}

extern "C" fn nsview_subviews(this: Id, _cmd: Sel) -> Id {
    let subs: Vec<*const std::ffi::c_void> = state()
        .lock()
        .ok()
        .and_then(|st| {
            st.view_data.get(&(this as usize)).map(|v| {
                v.subviews
                    .iter()
                    .map(|&p| p as *const std::ffi::c_void)
                    .collect()
            })
        })
        .unwrap_or_default();
    unsafe {
        unloved_corefoundation::cf_array_create(
            ptr::null(),
            subs.as_ptr(),
            subs.len() as isize,
            ptr::null(),
        )
    }
    .cast_mut()
    .cast()
}

extern "C" fn nsview_add_subview(this: Id, _cmd: Sel, subview: Id) {
    if !subview.is_null() {
        let _ = unloved_objc::objc_retain(subview);
    }
    let parent_size = if let Ok(mut st) = state().lock() {
        let entry = st
            .view_data
            .entry(this as usize)
            .or_insert_with(|| default_view_state(unloved_coregraphics::CG_RECT_ZERO));
        if !subview.is_null() && !entry.subviews.contains(&(subview as usize)) {
            entry.subviews.push(subview as usize);
        }
        let sz = entry.frame.size;
        if !subview.is_null() {
            let sub_entry = st
                .view_data
                .entry(subview as usize)
                .or_insert_with(|| default_view_state(unloved_coregraphics::CG_RECT_ZERO));
            sub_entry.superview = this as usize;
        }
        sz
    } else {
        CGSize {
            width: 0.0,
            height: 0.0,
        }
    };
    if !subview.is_null() && parent_size.width > 0.0 && parent_size.height > 0.0 {
        let sub_empty = state()
            .lock()
            .ok()
            .and_then(|st| {
                st.view_data
                    .get(&(subview as usize))
                    .map(|v| v.frame.size.width <= 0.0 || v.frame.size.height <= 0.0)
            })
            .unwrap_or(true);
        if sub_empty {
            propagate_view_frame(
                subview as usize,
                CGRect {
                    origin: CGPoint { x: 0.0, y: 0.0 },
                    size: parent_size,
                },
                true,
            );
        }
    }
}

extern "C" fn nsview_set_identifier(this: Id, _cmd: Sel, identifier: Id) {
    let value = if identifier.is_null() {
        None
    } else {
        Some(cfstring_to_rust(identifier.cast()).unwrap_or_default())
    };
    if let Ok(mut st) = state().lock() {
        let entry = st
            .view_data
            .entry(this as usize)
            .or_insert_with(|| default_view_state(unloved_coregraphics::CG_RECT_ZERO));
        entry.identifier = value;
    }
}

extern "C" fn nsview_identifier(this: Id, _cmd: Sel) -> Id {
    state()
        .lock()
        .ok()
        .and_then(|st| {
            st.view_data
                .get(&(this as usize))
                .and_then(|v| v.identifier.clone())
        })
        .map(|s| {
            unloved_corefoundation::cfstring_from_str(&s)
                .cast_mut()
                .cast()
        })
        .unwrap_or(ptr::null_mut())
}

extern "C" fn nsview_set_wants_layer(this: Id, _cmd: Sel, flag: bool) {
    if let Ok(mut st) = state().lock() {
        let entry = st
            .view_data
            .entry(this as usize)
            .or_insert_with(|| default_view_state(unloved_coregraphics::CG_RECT_ZERO));
        entry.wants_layer = flag;
    }
}

extern "C" fn nsview_wants_layer(this: Id, _cmd: Sel) -> bool {
    state()
        .lock()
        .ok()
        .and_then(|st| st.view_data.get(&(this as usize)).map(|v| v.wants_layer))
        .unwrap_or(false)
}

extern "C" fn nsview_set_layer(this: Id, _cmd: Sel, layer: Id) {
    if !layer.is_null() {
        let _ = unloved_objc::objc_retain(layer);
        view_renderer::bind_layer_to_view(layer as usize, this as usize);
    }
    let size = if let Ok(mut st) = state().lock() {
        let entry = st
            .view_data
            .entry(this as usize)
            .or_insert_with(|| default_view_state(unloved_coregraphics::CG_RECT_ZERO));
        entry.wants_layer = true;
        entry.layer = layer as usize;
        entry.frame.size
    } else {
        CGSize {
            width: 0.0,
            height: 0.0,
        }
    };
    sync_layer_frame(layer as usize, size);
}

extern "C" fn nsview_make_backing_layer(_this: Id, _cmd: Sel) -> Id {
    let cls = unsafe { unloved_objc::objc_get_class(c"CALayer".as_ptr()) };
    if cls.is_null() {
        ptr::null_mut()
    } else {
        objc_alloc_instance(cls)
    }
}

extern "C" fn nsview_layer(this: Id, _cmd: Sel) -> Id {
    if let Ok(st) = state().lock() {
        if let Some(v) = st.view_data.get(&(this as usize)) {
            if v.layer != 0 {
                return v.layer as Id;
            }
        }
    }
    // Check if subclass overrides `makeBackingLayer` (e.g. FlutterView returns CAMetalLayer).
    let make_sel = sel_register_name(c"makeBackingLayer".as_ptr());
    let imp = unloved_objc::unloved_objc_resolve_imp(this, make_sel);
    let layer = if imp != 0 {
        let f: extern "C" fn(Id, Sel) -> Id = unsafe { std::mem::transmute(imp) };
        f(this, make_sel)
    } else {
        nsview_make_backing_layer(this, ptr::null())
    };
    if !layer.is_null() {
        nsview_set_layer(this, ptr::null(), layer);
    }
    layer
}

extern "C" fn nsview_window(this: Id, _cmd: Sel) -> Id {
    if let Ok(st) = state().lock() {
        for (&win_id, w) in &st.window_data {
            if w.content_view == this as usize {
                return win_id as Id;
            }
        }
        if let Some(&first_win) = st.windows.first() {
            return first_win as Id;
        }
    }
    ptr::null_mut()
}

extern "C" fn nsview_superview(this: Id, _cmd: Sel) -> Id {
    state()
        .lock()
        .ok()
        .and_then(|st| {
            st.view_data
                .get(&(this as usize))
                .map(|v| v.superview as Id)
        })
        .unwrap_or(ptr::null_mut())
}
fn nsview_origin_in_window(view: usize) -> CGPoint {
    let mut ox = 0.0;
    let mut oy = 0.0;
    let mut cur = view;
    let Ok(st) = state().lock() else {
        return CGPoint { x: 0.0, y: 0.0 };
    };
    for _ in 0..32 {
        let Some(v) = st.view_data.get(&cur) else {
            break;
        };
        ox += v.frame.origin.x;
        oy += v.frame.origin.y;
        if v.superview == 0 {
            break;
        }
        cur = v.superview;
    }
    CGPoint { x: ox, y: oy }
}
extern "C" fn nsview_is_flipped(_this: Id, _cmd: Sel) -> bool {
    false
}

fn view_is_flipped(view: usize) -> bool {
    if view == 0 {
        return false;
    }
    let sel = sel_register_name(c"isFlipped".as_ptr());
    let imp = unloved_objc::objc_lookup_imp_quiet(view as Id, sel);
    if imp == 0 {
        return false;
    }
    let f: extern "C" fn(Id, Sel) -> bool = unsafe { std::mem::transmute(imp) };
    f(view as Id, sel)
}

fn view_size(view: usize) -> CGSize {
    state()
        .lock()
        .ok()
        .and_then(|st| {
            st.view_data
                .get(&view)
                .map(|v| v.bounds.map(|b| b.size).unwrap_or(v.frame.size))
        })
        .unwrap_or(CGSize {
            width: 0.0,
            height: 0.0,
        })
}

extern "C" fn nsview_convert_point_from_view(
    this: Id,
    _cmd: Sel,
    pt: CGPoint,
    from_view: Id,
) -> CGPoint {
    let win_pt = if from_view.is_null() {
        pt
    } else {
        let from_id = from_view as usize;
        let from_o = nsview_origin_in_window(from_id);
        let from_y = if view_is_flipped(from_id) {
            let h = view_size(from_id).height;
            h - pt.y
        } else {
            pt.y
        };
        CGPoint {
            x: pt.x + from_o.x,
            y: from_y + from_o.y,
        }
    };
    let to_id = this as usize;
    let to_o = nsview_origin_in_window(to_id);
    let local_x = win_pt.x - to_o.x;
    let mut local_y = win_pt.y - to_o.y;
    if view_is_flipped(to_id) {
        let h = view_size(to_id).height;
        if h > 0.0 {
            local_y = h - local_y;
        }
    }
    CGPoint {
        x: local_x,
        y: local_y,
    }
}
extern "C" fn nsview_convert_point_to_view(
    this: Id,
    _cmd: Sel,
    pt: CGPoint,
    to_view: Id,
) -> CGPoint {
    let from_id = this as usize;
    let from_o = nsview_origin_in_window(from_id);
    let from_y = if view_is_flipped(from_id) {
        let h = view_size(from_id).height;
        if h > 0.0 {
            h - pt.y
        } else {
            pt.y
        }
    } else {
        pt.y
    };
    let win_pt = CGPoint {
        x: pt.x + from_o.x,
        y: from_y + from_o.y,
    };
    if to_view.is_null() {
        return win_pt;
    }
    let to_id = to_view as usize;
    let to_o = nsview_origin_in_window(to_id);
    let mut out_y = win_pt.y - to_o.y;
    if view_is_flipped(to_id) {
        let h = view_size(to_id).height;
        if h > 0.0 {
            out_y = h - out_y;
        }
    }
    CGPoint {
        x: win_pt.x - to_o.x,
        y: out_y,
    }
}
extern "C" fn nsview_hit_test(this: Id, _cmd: Sel, pt: CGPoint) -> Id {
    let (frame, subviews) = match state().lock() {
        Ok(st) => match st.view_data.get(&(this as usize)) {
            Some(v) => (v.frame, v.subviews.clone()),
            None => return this,
        },
        Err(_) => return this,
    };
    if frame.size.width > 0.0
        && frame.size.height > 0.0
        && (pt.x < frame.origin.x
            || pt.y < frame.origin.y
            || pt.x > frame.origin.x + frame.size.width
            || pt.y > frame.origin.y + frame.size.height)
    {
        return ptr::null_mut();
    }
    let local = CGPoint {
        x: pt.x - frame.origin.x,
        y: pt.y - frame.origin.y,
    };
    let hit_sel = sel_register_name(c"hitTest:".as_ptr());
    for &sub in subviews.iter().rev() {
        let imp = unloved_objc::objc_lookup_imp_quiet(sub as Id, hit_sel);
        if imp != 0 {
            let f: extern "C" fn(Id, Sel, CGPoint) -> Id = unsafe { std::mem::transmute(imp) };
            let r = f(sub as Id, hit_sel, local);
            if !r.is_null() {
                return r;
            }
        }
    }
    this
}
extern "C" fn nsview_next_responder(this: Id, _cmd: Sel) -> Id {
    let Ok(st) = state().lock() else {
        return ptr::null_mut();
    };
    if let Some(v) = st.view_data.get(&(this as usize)) {
        if v.superview != 0 {
            return v.superview as Id;
        }
    }
    for (&win_id, w) in &st.window_data {
        if w.content_view == this as usize {
            if w.content_view_controller != 0 {
                return w.content_view_controller as Id;
            }
            return win_id as Id;
        }
    }
    ptr::null_mut()
}
extern "C" fn nsview_accepts_first_responder(_this: Id, _cmd: Sel) -> bool {
    true
}
extern "C" fn nsview_draw_rect(_this: Id, _cmd: Sel, _dirty: CGRect) {}
extern "C" fn nsview_set_needs_display(_this: Id, _cmd: Sel, _flag: bool) {}
extern "C" fn nsview_noop_arg(_this: Id, _cmd: Sel, _arg: usize) {}
extern "C" fn nsview_convert_rect_to_backing(_this: Id, _cmd: Sel, rect: CGRect) -> CGRect {
    rect
}
extern "C" fn nsview_convert_point_backing(this: Id, _cmd: Sel, pt: CGPoint) -> CGPoint {
    // AppKit's backing coordinate system is unflipped (bottom-left); converting
    // a flipped view's point into backing coordinates negates Y relative to
    // the view's top-left origin.
    if view_is_flipped(this as usize) {
        CGPoint { x: pt.x, y: -pt.y }
    } else {
        pt
    }
}

extern "C" fn nsview_noop_ret_nil(_this: Id, _cmd: Sel) -> Id {
    ptr::null_mut()
}

extern "C" fn nsview_set_alpha_value(_this: Id, _cmd: Sel, _alpha: f64) {}

pub(crate) fn lookup_color_rgba(color_id: usize) -> Option<(u8, u8, u8, u8)> {
    state().lock().ok().and_then(|st| {
        st.color_data.get(&color_id).map(|c| {
            (
                (c.r.clamp(0.0, 1.0) * 255.0).round() as u8,
                (c.g.clamp(0.0, 1.0) * 255.0).round() as u8,
                (c.b.clamp(0.0, 1.0) * 255.0).round() as u8,
                (c.a.clamp(0.0, 1.0) * 255.0).round() as u8,
            )
        })
    })
}

pub(crate) fn register_subview_link(parent_id: usize, subview_id: usize) {
    if parent_id == 0 || subview_id == 0 {
        return;
    }
    if let Ok(mut st) = state().lock() {
        let p = st
            .view_data
            .entry(parent_id)
            .or_insert_with(|| default_view_state(unloved_coregraphics::CG_RECT_ZERO));
        if !p.subviews.contains(&subview_id) {
            p.subviews.push(subview_id);
        }
        let s = st
            .view_data
            .entry(subview_id)
            .or_insert_with(|| default_view_state(unloved_coregraphics::CG_RECT_ZERO));
        s.superview = parent_id;
    }
    view_renderer::mark_dirty();
}

pub(crate) fn set_single_subview(parent_id: usize, child_id: usize) {
    if parent_id == 0 {
        return;
    }
    if let Ok(mut st) = state().lock() {
        let old = st
            .view_data
            .get(&parent_id)
            .map(|v| v.subviews.clone())
            .unwrap_or_default();
        for o in old {
            if o != child_id {
                if let Some(ov) = st.view_data.get_mut(&o) {
                    if ov.superview == parent_id {
                        ov.superview = 0;
                    }
                }
            }
        }
        let p = st
            .view_data
            .entry(parent_id)
            .or_insert_with(|| default_view_state(unloved_coregraphics::CG_RECT_ZERO));
        p.subviews.clear();
        if child_id != 0 {
            p.subviews.push(child_id);
            let s = st
                .view_data
                .entry(child_id)
                .or_insert_with(|| default_view_state(unloved_coregraphics::CG_RECT_ZERO));
            s.superview = parent_id;
        }
    }
    view_renderer::mark_dirty();
}

extern "C" fn nsview_set_hidden(this: Id, _cmd: Sel, hidden: bool) {
    view_renderer::update_props(this as usize, |p| p.hidden = hidden);
}

extern "C" fn nsview_is_hidden(this: Id, _cmd: Sel) -> bool {
    view_renderer::get_props(this as usize).hidden
}

extern "C" fn nsview_remove_from_superview(this: Id, _cmd: Sel) {
    let view_id = this as usize;
    if view_id == 0 {
        return;
    }
    let parent_id = if let Ok(mut st) = state().lock() {
        let parent = st
            .view_data
            .get_mut(&view_id)
            .map(|v| {
                let p = v.superview;
                v.superview = 0;
                p
            })
            .unwrap_or(0);
        if parent != 0 {
            if let Some(pv) = st.view_data.get_mut(&parent) {
                pv.subviews.retain(|&id| id != view_id);
            }
        }
        parent
    } else {
        0
    };
    if parent_id != 0 {
        view_renderer::update_props(parent_id, |p| {
            p.arranged_subviews.retain(|&id| id != view_id);
            for row in &mut p.grid_rows {
                row.retain(|&id| id != view_id);
            }
        });
    }
    view_renderer::mark_dirty();
}

extern "C" fn nsview_add_subview_pos(this: Id, cmd: Sel, subview: Id, _place: isize, _rel: Id) {
    nsview_add_subview(this, cmd, subview);
}

fn register_nsview() {
    register_native_class(
        "NSView",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
            (
                "initWithFrame:",
                nsview_init_with_frame as *const () as usize,
            ),
            ("frame", nsview_frame as *const () as usize),
            ("setFrame:", nsview_set_frame as *const () as usize),
            ("setFrameSize:", nsview_set_frame_size as *const () as usize),
            (
                "setFrameOrigin:",
                nsview_set_frame_origin as *const () as usize,
            ),
            ("bounds", nsview_bounds as *const () as usize),
            ("setBounds:", nsview_set_bounds as *const () as usize),
            ("isFlipped", nsview_is_flipped as *const () as usize),
            ("superview", nsview_superview as *const () as usize),
            ("subviews", nsview_subviews as *const () as usize),
            (
                "convertPoint:fromView:",
                nsview_convert_point_from_view as *const () as usize,
            ),
            (
                "convertPoint:toView:",
                nsview_convert_point_to_view as *const () as usize,
            ),
            ("hitTest:", nsview_hit_test as *const () as usize),
            (
                "acceptsFirstResponder",
                nsview_accepts_first_responder as *const () as usize,
            ),
            ("nextResponder", nsview_next_responder as *const () as usize),
            (
                "convertRectToBacking:",
                nsview_convert_rect_to_backing as *const () as usize,
            ),
            (
                "convertPointToBacking:",
                nsview_convert_point_backing as *const () as usize,
            ),
            (
                "convertPointFromBacking:",
                nsview_convert_point_backing as *const () as usize,
            ),
            ("window", nsview_window as *const () as usize),
            (
                "setIdentifier:",
                nsview_set_identifier as *const () as usize,
            ),
            ("identifier", nsview_identifier as *const () as usize),
            ("addSubview:", nsview_add_subview as *const () as usize),
            (
                "addSubview:positioned:relativeTo:",
                nsview_add_subview_pos as *const () as usize,
            ),
            ("setToolTip:", nswindow_noop_id as *const () as usize),
            (
                "effectiveAppearance",
                nswindow_content_view as *const () as usize,
            ),
            (
                "removeFromSuperview",
                nsview_remove_from_superview as *const () as usize,
            ),
            ("setHidden:", nsview_set_hidden as *const () as usize),
            ("isHidden", nsview_is_hidden as *const () as usize),
            (
                "addGestureRecognizer:",
                nsview_set_needs_display as *const () as usize,
            ),
            (
                "setAlphaValue:",
                nsview_set_alpha_value as *const () as usize,
            ),
            (
                "setContentHuggingPriority:forOrientation:",
                nsview_set_needs_display as *const () as usize,
            ),
            ("drawRect:", nsview_draw_rect as *const () as usize),
            (
                "setNeedsDisplay:",
                nsview_set_needs_display as *const () as usize,
            ),
            (
                "setWantsRestingTouches:",
                nsview_noop_arg as *const () as usize,
            ),
            (
                "setAllowedTouchTypes:",
                nsview_noop_arg as *const () as usize,
            ),
            (
                "setWantsLayer:",
                nsview_set_wants_layer as *const () as usize,
            ),
            ("wantsLayer", nsview_wants_layer as *const () as usize),
            ("layer", nsview_layer as *const () as usize),
            (
                "makeBackingLayer",
                nsview_make_backing_layer as *const () as usize,
            ),
            ("setLayer:", nsview_set_layer as *const () as usize),
            (
                "setLayerContentsRedrawPolicy:",
                nsview_noop_arg as *const () as usize,
            ),
            (
                "setAutoresizingMask:",
                nsview_set_autoresizing_mask as *const () as usize,
            ),
            (
                "autoresizingMask",
                nsview_autoresizing_mask as *const () as usize,
            ),
            ("addTrackingArea:", nsview_noop_arg as *const () as usize),
            ("removeTrackingArea:", nsview_noop_arg as *const () as usize),
            (
                "setAccessibilityElement:",
                nsview_noop_arg as *const () as usize,
            ),
            (
                "setTranslatesAutoresizingMaskIntoConstraints:",
                nsview_noop_arg as *const () as usize,
            ),
            ("widthAnchor", nsview_noop_ret_nil as *const () as usize),
            ("heightAnchor", nsview_noop_ret_nil as *const () as usize),
            ("topAnchor", nsview_noop_ret_nil as *const () as usize),
            ("bottomAnchor", nsview_noop_ret_nil as *const () as usize),
            ("leadingAnchor", nsview_noop_ret_nil as *const () as usize),
            ("trailingAnchor", nsview_noop_ret_nil as *const () as usize),
            ("leftAnchor", nsview_noop_ret_nil as *const () as usize),
            ("rightAnchor", nsview_noop_ret_nil as *const () as usize),
            ("centerXAnchor", nsview_noop_ret_nil as *const () as usize),
            ("centerYAnchor", nsview_noop_ret_nil as *const () as usize),
            (
                "registerForDraggedTypes:",
                nsview_noop_arg as *const () as usize,
            ),
            (
                "unregisterDraggedTypes",
                nsview_noop_arg as *const () as usize,
            ),
        ],
        &[],
    );
}


/// Resolves AppKit / Cocoa framework symbols.
#[must_use]
pub fn resolve_appkit_symbol(symbol_name: &str) -> Option<usize> {
    ensure_appkit_initialized();

    if let Some(addr) = unloved_coregraphics::resolve_coregraphics_symbol(symbol_name) {
        return Some(addr);
    }
    if let Some(addr) = unloved_foundation::resolve_foundation_symbol(symbol_name) {
        return Some(addr);
    }

    let normalized = symbol_name.strip_prefix('_').unwrap_or(symbol_name);
    if let Some(addr) = quartzcore::resolve_quartzcore_or_extended_appkit(normalized) {
        return Some(addr);
    }

    let addr: usize = match normalized {
        "NSApplicationMain" => appkit_nsapplication_main as *const () as usize,
        "NSApp" => (&raw const NS_APP) as usize,
        "NSRectFill" => {
            extern "C" fn ns_rect_fill(rect: CGRect) {
                let ctx = current_cg_context();
                if !ctx.is_null() {
                    cg_context_fill_rect(ctx, rect);
                }
            }
            ns_rect_fill as *const () as usize
        }
        _ => return None,
    };
    Some(addr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_appkit_classes_and_window_state() {
        ensure_appkit_initialized();
        let win_cls = unsafe { unloved_objc::objc_get_class(c"NSWindow".as_ptr()) };
        assert!(!win_cls.is_null());
        let app_cls = unsafe { unloved_objc::objc_get_class(c"NSApplication".as_ptr()) };
        assert!(!app_cls.is_null());
    }
}
//! AppKit framework compatibility subsystem for Unloved.
//!
//! Registers `NSApplication`, `NSWindow`, `NSView`, `NSColor`, `NSBezierPath`,
//! `NSScreen`, `NSEvent`, and `NSApplicationMain` in `unloved-objc`, bridging
//! Cocoa windows and `NSView::drawRect:` directly onto Linux Wayland/X11
//! windows via `unloved-window` + `unloved-graphics` + `unloved-coregraphics`.

#![allow(clippy::not_unsafe_ptr_arg_deref)]

pub mod nib_loader;
pub mod quartzcore;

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
use unloved_window::{detect_display_backend, run_window, WindowSpec};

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
    visible: bool,
}

#[derive(Clone)]
struct ViewState {
    frame: CGRect,
    subviews: Vec<usize>,
    layer: usize,
    wants_layer: bool,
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
pub static mut NS_APP: usize = 0;

/// Ensures all AppKit Objective-C classes (`NSApplication`, `NSWindow`, `NSView`, etc.)
/// are registered.
pub fn ensure_appkit_initialized() {
    ensure_foundation_initialized();
    INIT_APPKIT.call_once(|| {
        register_nsapplication();
        register_nswindow();
        register_nsview();
        register_nscolor();
        register_nsbezierpath();
        register_nsscreen();
        quartzcore::register_quartzcore_and_extended_appkit();
    });
}

// ---- NSApplication ----

extern "C" fn nsapp_shared(cls: Id, _cmd: Sel) -> Id {
    let mut st = state().lock().unwrap();
    if st.ns_app == 0 {
        let obj = objc_alloc_instance(cls.cast());
        st.ns_app = obj as usize;
        unsafe { NS_APP = st.ns_app };
    }
    st.ns_app as Id
}

extern "C" fn nsapp_set_delegate(_this: Id, _cmd: Sel, delegate: Id) {
    if let Ok(mut st) = state().lock() {
        st.delegate = delegate as usize;
    }
}

extern "C" fn nsapp_delegate(_this: Id, _cmd: Sel) -> Id {
    state()
        .lock()
        .map(|st| st.delegate as Id)
        .unwrap_or(ptr::null_mut())
}

extern "C" fn nsapp_set_activation_policy(_this: Id, _cmd: Sel, _policy: isize) -> bool {
    true
}

extern "C" fn nsapp_activate(_this: Id, _cmd: Sel, _flag: bool) {}

extern "C" fn nsapp_run(this: Id, _cmd: Sel) {
    let (delegate_ptr, spec, content_view, auto_close) = {
        let st = state().lock().unwrap();
        let win_id = st
            .windows
            .iter()
            .rev()
            .find(|id| st.window_data.get(id).is_some_and(|w| w.visible))
            .or_else(|| st.windows.first())
            .copied();

        let (spec, content_view) = win_id
            .and_then(|id| st.window_data.get(&id))
            .map(|w| {
                (
                    WindowSpec {
                        title: w.title.clone(),
                        width: (w.frame.size.width.max(100.0)) as u32,
                        height: (w.frame.size.height.max(100.0)) as u32,
                        resizable: true,
                    },
                    w.content_view,
                )
            })
            .unwrap_or_else(|| {
                let mut spec = WindowSpec::default();
                if let Some(ref bt) = st.bundle_title {
                    spec.title = bt.clone();
                }
                (spec, 0)
            });

        (
            st.delegate as Id,
            spec,
            content_view,
            st.auto_close_frames.or_else(|| {
                std::env::var("UNLOVED_MAX_FRAMES")
                    .ok()
                    .and_then(|v| v.parse().ok())
            }),
        )
    };

    // Notify delegate `applicationWillFinishLaunching:` & `applicationDidFinishLaunching:`
    if !delegate_ptr.is_null() {
        let send1: extern "C" fn(Id, Sel, Id) =
            unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
        let will_sel = sel_register_name(c"applicationWillFinishLaunching:".as_ptr());
        let did_sel = sel_register_name(c"applicationDidFinishLaunching:".as_ptr());
        send1(delegate_ptr, will_sel, this);
        send1(delegate_ptr, did_sel, this);
    }

    if detect_display_backend().is_none() {
        warn!("No Wayland or X11 display detected ($WAYLAND_DISPLAY / $DISPLAY unset); skipping GUI event loop");
        return;
    }

    let draw_sel = sel_register_name(c"drawRect:".as_ptr());
    let draw_fn: extern "C" fn(Id, Sel, CGRect) =
        unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };

    let dump_frame_path = std::env::var_os("UNLOVED_DUMP_FRAME").map(std::path::PathBuf::from);
    let mut dumped_frame = false;

    info!("Starting AppKit/winit event loop for '{}'", spec.title);
    let res = run_window(
        spec,
        auto_close,
        Box::new(move |fb| {
            unloved_corefoundation::runloop::pump_main_runloop();
            fb.clear(RgbaColor {
                r: 245,
                g: 246,
                b: 250,
                a: 255,
            });
            if let Some(frame) = unloved_metal::layer::take_presented_frame() {
                let w = fb.width().min(frame.width);
                let h = fb.height().min(frame.height);
                let fb_width = fb.width();
                let dst = fb.pixels_mut();
                for y in 0..h {
                    for x in 0..w {
                        let i = (y * frame.width + x) * 4;
                        let color = RgbaColor {
                            r: frame.rgba[i],
                            g: frame.rgba[i + 1],
                            b: frame.rgba[i + 2],
                            a: frame.rgba[i + 3],
                        };
                        dst[y * fb_width + x] = color.to_xrgb8888();
                    }
                }
            }
            if content_view != 0 {
                let mut cg_ctx = CGContext::from_borrowed_framebuffer(fb);
                set_current_cg_context(&raw mut cg_ctx);
                let rect = CGRect {
                    origin: CGPoint { x: 0.0, y: 0.0 },
                    size: CGSize {
                        width: fb.width() as f64,
                        height: fb.height() as f64,
                    },
                };
                tracing::debug!("calling guest drawRect:");
                draw_fn(content_view as Id, draw_sel, rect);
                tracing::debug!("guest drawRect: returned");
                set_current_cg_context(ptr::null_mut());
            }
            if !dumped_frame {
                if let Some(ref p) = dump_frame_path {
                    if let Err(err) = fb.write_ppm(p) {
                        warn!("Failed to dump framebuffer to {}: {err}", p.display());
                    } else {
                        info!("Dumped framebuffer snapshot to {}", p.display());
                    }
                    dumped_frame = true;
                }
            }
        }),
    );

    if let Err(err) = res {
        warn!("Linux window event loop exited with error: {err}");
    }
}

extern "C" fn nsapp_set_services_provider(_this: Id, _cmd: Sel, _provider: Id) {}

extern "C" fn nsapp_main_menu(_this: Id, _cmd: Sel) -> Id {
    ptr::null_mut()
}

extern "C" fn nsapp_terminate(_this: Id, _cmd: Sel, _sender: Id) {
    unloved_darwin::darwin_exit(0);
}

fn register_nsapplication() {
    register_native_class(
        "NSApplication",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
            ("setDelegate:", nsapp_set_delegate as *const () as usize),
            ("delegate", nsapp_delegate as *const () as usize),
            ("mainMenu", nsapp_main_menu as *const () as usize),
            (
                "setActivationPolicy:",
                nsapp_set_activation_policy as *const () as usize,
            ),
            (
                "activateIgnoringOtherApps:",
                nsapp_activate as *const () as usize,
            ),
            ("run", nsapp_run as *const () as usize),
            (
                "setServicesProvider:",
                nsapp_set_services_provider as *const () as usize,
            ),
            ("terminate:", nsapp_terminate as *const () as usize),
        ],
        &[("sharedApplication", nsapp_shared as *const () as usize)],
    );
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

extern "C" fn nswindow_set_content_view(this: Id, _cmd: Sel, view: Id) {
    if !view.is_null() {
        let _ = unloved_objc::objc_retain(view);
    }
    if let Ok(mut st) = state().lock() {
        if let Some(w) = st.window_data.get_mut(&(this as usize)) {
            w.content_view = view as usize;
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
        if let Some(w) = st.window_data.get_mut(&(this as usize)) {
            w.visible = true;
        }
    }
}

extern "C" fn nswindow_center(_this: Id, _cmd: Sel) {}

extern "C" fn nswindow_frame(this: Id, _cmd: Sel) -> CGRect {
    state()
        .lock()
        .ok()
        .and_then(|st| st.window_data.get(&(this as usize)).map(|w| w.frame))
        .unwrap_or(unloved_coregraphics::CG_RECT_ZERO)
}

extern "C" fn nswindow_set_frame_display(this: Id, _cmd: Sel, frame: CGRect, _display: bool) {
    if let Ok(mut st) = state().lock() {
        if let Some(w) = st.window_data.get_mut(&(this as usize)) {
            w.frame = frame;
        }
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

fn register_nswindow() {
    register_native_class(
        "NSWindow",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
            (
                "initWithContentRect:styleMask:backing:defer:",
                nswindow_init as *const () as usize,
            ),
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
            ("center", nswindow_center as *const () as usize),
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
        st.view_data.insert(
            this as usize,
            ViewState {
                frame,
                subviews: Vec::new(),
                layer: 0,
                wants_layer: false,
            },
        );
    }
    this
}

extern "C" fn nsview_bounds_or_frame(this: Id, _cmd: Sel) -> CGRect {
    state()
        .lock()
        .ok()
        .and_then(|st| st.view_data.get(&(this as usize)).map(|v| v.frame))
        .unwrap_or(unloved_coregraphics::CG_RECT_ZERO)
}

extern "C" fn nsview_add_subview(this: Id, _cmd: Sel, subview: Id) {
    if !subview.is_null() {
        let _ = unloved_objc::objc_retain(subview);
    }
    if let Ok(mut st) = state().lock() {
        let entry = st.view_data.entry(this as usize).or_insert(ViewState {
            frame: unloved_coregraphics::CG_RECT_ZERO,
            subviews: Vec::new(),
            layer: 0,
            wants_layer: false,
        });
        entry.subviews.push(subview as usize);
    }
}

extern "C" fn nsview_set_wants_layer(this: Id, _cmd: Sel, flag: bool) {
    if let Ok(mut st) = state().lock() {
        let entry = st.view_data.entry(this as usize).or_insert(ViewState {
            frame: unloved_coregraphics::CG_RECT_ZERO,
            subviews: Vec::new(),
            layer: 0,
            wants_layer: false,
        });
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
    }
    if let Ok(mut st) = state().lock() {
        let entry = st.view_data.entry(this as usize).or_insert(ViewState {
            frame: unloved_coregraphics::CG_RECT_ZERO,
            subviews: Vec::new(),
            layer: 0,
            wants_layer: true,
        });
        entry.layer = layer as usize;
    }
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

extern "C" fn nsview_draw_rect(_this: Id, _cmd: Sel, _dirty: CGRect) {}
extern "C" fn nsview_set_needs_display(_this: Id, _cmd: Sel, _flag: bool) {}
extern "C" fn nsview_noop_arg(_this: Id, _cmd: Sel, _arg: usize) {}
extern "C" fn nsview_convert_rect_to_backing(_this: Id, _cmd: Sel, rect: CGRect) -> CGRect {
    rect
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
            ("frame", nsview_bounds_or_frame as *const () as usize),
            ("bounds", nsview_bounds_or_frame as *const () as usize),
            (
                "convertRectToBacking:",
                nsview_convert_rect_to_backing as *const () as usize,
            ),
            ("window", nsview_window as *const () as usize),
            ("addSubview:", nsview_add_subview as *const () as usize),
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
                nsview_noop_arg as *const () as usize,
            ),
            ("addTrackingArea:", nsview_noop_arg as *const () as usize),
            ("removeTrackingArea:", nsview_noop_arg as *const () as usize),
        ],
        &[],
    );
}

// ---- NSColor & NSBezierPath & NSScreen ----

fn make_nscolor(cls: Id, r: f64, g: f64, b: f64, a: f64) -> Id {
    let obj = objc_alloc_instance(cls.cast());
    if let Ok(mut st) = state().lock() {
        st.color_data
            .insert(obj as usize, ColorState { r, g, b, a });
    }
    obj
}

extern "C" fn nscolor_rgba(cls: Id, _cmd: Sel, r: f64, g: f64, b: f64, a: f64) -> Id {
    make_nscolor(cls, r, g, b, a)
}
extern "C" fn nscolor_red(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 1.0, 0.0, 0.0, 1.0)
}
extern "C" fn nscolor_green(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 0.0, 1.0, 0.0, 1.0)
}
extern "C" fn nscolor_blue(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 0.0, 0.0, 1.0, 1.0)
}
extern "C" fn nscolor_white(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 1.0, 1.0, 1.0, 1.0)
}
extern "C" fn nscolor_black(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 0.0, 0.0, 0.0, 1.0)
}

extern "C" fn nscolor_set_fill(this: Id, _cmd: Sel) {
    let ctx = current_cg_context();
    if ctx.is_null() {
        return;
    }
    if let Ok(st) = state().lock() {
        if let Some(c) = st.color_data.get(&(this as usize)) {
            cg_context_set_rgb_fill_color(ctx, c.r, c.g, c.b, c.a);
        }
    }
}

extern "C" fn nscolor_cgcolor(this: Id, _cmd: Sel) -> *mut std::ffi::c_void {
    let (r, g, b, a) = state()
        .lock()
        .ok()
        .and_then(|st| {
            st.color_data
                .get(&(this as usize))
                .map(|c| (c.r, c.g, c.b, c.a))
        })
        .unwrap_or((1.0, 1.0, 1.0, 1.0));
    let _ = (r, g, b, a);
    ptr::null_mut()
}

fn register_nscolor() {
    register_native_class(
        "NSColor",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
            ("setFill", nscolor_set_fill as *const () as usize),
            ("set", nscolor_set_fill as *const () as usize),
            ("CGColor", nscolor_cgcolor as *const () as usize),
        ],
        &[
            (
                "colorWithRed:green:blue:alpha:",
                nscolor_rgba as *const () as usize,
            ),
            ("redColor", nscolor_red as *const () as usize),
            ("greenColor", nscolor_green as *const () as usize),
            ("blueColor", nscolor_blue as *const () as usize),
            ("whiteColor", nscolor_white as *const () as usize),
            ("blackColor", nscolor_black as *const () as usize),
        ],
    );
}

extern "C" fn nsbezier_fill_rect(_cls: Id, _cmd: Sel, rect: CGRect) {
    let ctx = current_cg_context();
    if !ctx.is_null() {
        cg_context_fill_rect(ctx, rect);
    }
}

fn register_nsbezierpath() {
    register_native_class(
        "NSBezierPath",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[],
        &[("fillRect:", nsbezier_fill_rect as *const () as usize)],
    );
}

extern "C" fn nsscreen_main(cls: Id, _cmd: Sel) -> Id {
    objc_alloc_instance(cls.cast())
}

extern "C" fn nsscreen_frame(_this: Id, _cmd: Sel) -> CGRect {
    CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size: CGSize {
            width: 1920.0,
            height: 1080.0,
        },
    }
}

extern "C" fn nsscreen_scale(_this: Id, _cmd: Sel) -> f64 {
    1.0
}

extern "C" fn nsscreen_screens(cls: Id, _cmd: Sel) -> Id {
    let main = nsscreen_main(cls, ptr::null()) as *const std::ffi::c_void;
    unsafe { unloved_corefoundation::cf_array_create(ptr::null(), &raw const main, 1, ptr::null()) }
        .cast_mut()
        .cast()
}

extern "C" fn nsscreen_device_description(_this: Id, _cmd: Sel) -> Id {
    unloved_corefoundation::cf_dictionary_create_mutable(ptr::null(), 0, ptr::null(), ptr::null())
        .cast()
}

fn register_nsscreen() {
    register_native_class(
        "NSScreen",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
            ("frame", nsscreen_frame as *const () as usize),
            ("visibleFrame", nsscreen_frame as *const () as usize),
            ("backingScaleFactor", nsscreen_scale as *const () as usize),
            (
                "deviceDescription",
                nsscreen_device_description as *const () as usize,
            ),
        ],
        &[
            ("mainScreen", nsscreen_main as *const () as usize),
            ("screens", nsscreen_screens as *const () as usize),
        ],
    );
}

/// Cocoa `NSApplicationMain(int argc, const char *argv[])`.
pub extern "C" fn appkit_nsapplication_main(_argc: c_int, _argv: *const *const c_char) -> c_int {
    ensure_appkit_initialized();
    let cls = unsafe { unloved_objc::objc_get_class(c"NSApplication".as_ptr()) };
    let app = nsapp_shared(cls.cast(), ptr::null());
    if let Some(bundle_title) = nib_loader::load_main_nib_if_present(app) {
        if let Ok(mut st) = state().lock() {
            if let Some(first_win) = st.windows.first().copied() {
                if let Some(w) = st.window_data.get_mut(&first_win) {
                    if w.title == "Unloved Application"
                        || w.title == "Unloved Window"
                        || w.title.is_empty()
                    {
                        w.title = bundle_title.clone();
                    }
                }
            }
            st.bundle_title = Some(bundle_title);
        }
    }
    nsapp_run(app, ptr::null());
    0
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

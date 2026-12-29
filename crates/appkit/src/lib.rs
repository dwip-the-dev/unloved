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
pub static mut NS_APP: usize = 0;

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
        register_nscolor();
        register_nsbezierpath();
        register_nsscreen();
        quartzcore::register_quartzcore_and_extended_appkit();
        file_panel::register_file_panel_classes();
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
    // Notify delegate `applicationWillFinishLaunching:` & `applicationDidFinishLaunching:`
    // before snapshotting the active window and content view.
    let delegate_ptr = state()
        .lock()
        .map(|st| st.delegate as Id)
        .unwrap_or(ptr::null_mut());
    if !delegate_ptr.is_null() {
        let send1: extern "C" fn(Id, Sel, Id) =
            unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
        let will_sel = sel_register_name(c"applicationWillFinishLaunching:".as_ptr());
        let did_sel = sel_register_name(c"applicationDidFinishLaunching:".as_ptr());
        if unloved_objc::objc_lookup_imp_quiet(delegate_ptr, will_sel) != 0 {
            send1(delegate_ptr, will_sel, this);
        }
        if unloved_objc::objc_lookup_imp_quiet(delegate_ptr, did_sel) != 0 {
            send1(delegate_ptr, did_sel, this);
        }
    }

    let (win_id, spec, content_view, auto_close) = {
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
                let title = if w.title.is_empty() || w.title == "Unloved Window" {
                    st.bundle_title
                        .clone()
                        .unwrap_or_else(|| "Unloved Window".to_string())
                } else {
                    w.title.clone()
                };
                let w_val = if w.frame.size.width <= 1.0 {
                    900.0
                } else {
                    w.frame.size.width.max(100.0)
                };
                let h_val = if w.frame.size.height <= 1.0 {
                    600.0
                } else {
                    w.frame.size.height.max(100.0)
                };
                (
                    WindowSpec {
                        title,
                        width: w_val as u32,
                        height: h_val as u32,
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
            win_id.unwrap_or(0),
            spec,
            content_view,
            st.auto_close_frames.or_else(|| {
                std::env::var("UNLOVED_MAX_FRAMES")
                    .ok()
                    .and_then(|v| v.parse().ok())
            }),
        )
    };

    if detect_display_backend().is_none() {
        warn!("No Wayland or X11 display detected ($WAYLAND_DISPLAY / $DISPLAY unset); skipping GUI event loop");
        return;
    }

    let draw_sel = sel_register_name(c"drawRect:".as_ptr());
    let draw_fn: extern "C" fn(Id, Sel, CGRect) =
        unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };

    let dump_frame_path = std::env::var_os("UNLOVED_DUMP_FRAME").map(std::path::PathBuf::from);
    let mut dumped_blank = false;
    let mut metal_frames_seen: u32 = 0;
    let mut last_metal_gen: u64 = 0;
    let mut logged_metal_frame = false;
    let mut last_frame: Option<unloved_metal::image::PresentedFrame> = None;
    let win_height_init = f64::from(spec.height);

    // Shared input state updated on each desktop event.
    let mut cursor_x = 0.0f64;
    let mut cursor_y = win_height_init;
    let mut modifier_flags = 0u64;
    let mut left_down = false;
    let mut right_down = false;
    let mut other_down = false;
    let win_height_shared =
        std::sync::Arc::new(std::sync::atomic::AtomicU64::new(win_height_init.to_bits()));
    let win_height_render = std::sync::Arc::clone(&win_height_shared);
    let win_width_shared = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(
        f64::from(spec.width).to_bits(),
    ));
    let win_width_render = std::sync::Arc::clone(&win_width_shared);

    let initial_title = spec.title.clone();
    let on_render: unloved_window::InteractiveRenderCallback = Box::new(
        move |fb, force_present| {
            let fb_w = fb.width() as f64;
            let fb_h = fb.height() as f64;
            win_width_render.store(fb_w.to_bits(), std::sync::atomic::Ordering::Relaxed);
            win_height_render.store(fb_h.to_bits(), std::sync::atomic::Ordering::Relaxed);
            let (active_win, active_content, active_title, cur_delegate) = state()
                .lock()
                .ok()
                .map(|st| {
                    let vis = st
                        .windows
                        .iter()
                        .rev()
                        .find(|id| st.window_data.get(id).is_some_and(|w| w.visible))
                        .copied()
                        .unwrap_or(0);
                    let cv = if vis != 0 {
                        st.window_data
                            .get(&vis)
                            .map(|w| w.content_view)
                            .unwrap_or(0)
                    } else {
                        0
                    };
                    let title = st.bundle_title.clone().unwrap_or_else(|| {
                        initial_title
                            .strip_suffix(" Setup")
                            .unwrap_or(&initial_title)
                            .to_string()
                    });
                    (vis, cv, title, st.delegate)
                })
                .unwrap_or((0, 0, initial_title.clone(), 0));
            let active_win_id = if active_win != 0 { active_win } else { win_id };
            // Keep the guest window and root content view frame synchronized with the
            // actual Linux surface size so AppKit hit-testing and Y-flipping match pixels.
            if active_content != 0 {
                let needs_resize = state().lock().ok().is_none_or(|st| {
                    st.view_data.get(&active_content).is_none_or(|v| {
                        (v.frame.size.width - fb_w).abs() > 0.5
                            || (v.frame.size.height - fb_h).abs() > 0.5
                    })
                });
                if needs_resize {
                    info!(
                        "Syncing root content_view {:#x} frame to {}x{}",
                        active_content, fb_w, fb_h
                    );
                    if let Ok(mut st) = state().lock() {
                        if let Some(w) = st.window_data.get_mut(&active_win_id) {
                            w.frame.size = CGSize {
                                width: fb_w,
                                height: fb_h,
                            };
                        }
                    }
                    propagate_view_frame(
                        active_content,
                        CGRect {
                            origin: CGPoint { x: 0.0, y: 0.0 },
                            size: CGSize {
                                width: fb_w,
                                height: fb_h,
                            },
                        },
                        true,
                    );
                }
            }
            flutter_runloop::flush_pending_tasks();
            unloved_corefoundation::runloop::pump_main_runloop();
            let mut got_new_metal = false;
            if let Some(frame) =
                unloved_metal::layer::take_presented_frame_if_newer(&mut last_metal_gen)
            {
                if !logged_metal_frame {
                    info!(
                        "Received presented Metal frame {}x{} ({} bytes)",
                        frame.width,
                        frame.height,
                        frame.rgba.len()
                    );
                    logged_metal_frame = true;
                }
                last_frame = Some(frame);
                got_new_metal = true;
                metal_frames_seen = metal_frames_seen.saturating_add(1);
            }
            let host_adapter = hosting::get_hosting_view_adapter(content_view);
            let host_dirty = host_adapter.as_ref().is_some_and(|a| a.needs_redraw());
            let appkit_dirty =
                host_adapter.is_none() && last_frame.is_none() && view_renderer::take_dirty();
            // Only copy the framebuffer and run drawRect: when a new frame arrived,
            // a hosting view requested a repaint, native AppKit controls changed,
            // or the host surface resized.
            if !got_new_metal && !force_present && !host_dirty && !appkit_dirty {
                return false;
            }
            if let Some(ref frame) = last_frame {
                let w = fb.width().min(frame.width);
                let h = fb.height().min(frame.height);
                let fb_width = fb.width();
                let src = &frame.rgba;
                let src_stride = frame.width * 4;
                let dst = fb.pixels_mut();
                for y in 0..h {
                    let row_src = &src[y * src_stride..y * src_stride + w * 4];
                    let row_dst = &mut dst[y * fb_width..y * fb_width + w];
                    for (px_dst, px_src) in row_dst.iter_mut().zip(row_src.chunks_exact(4)) {
                        *px_dst = (u32::from(px_src[0]) << 16)
                            | (u32::from(px_src[1]) << 8)
                            | u32::from(px_src[2]);
                    }
                }
            } else {
                fb.clear(RgbaColor {
                    r: 245,
                    g: 246,
                    b: 250,
                    a: 255,
                });
            }
            if content_view != 0 && std::env::var_os("UNLOVED_DUMP_VIEW_TREE").is_some() {
                if let Ok(st) = state().lock() {
                    info!("View tree root={content_view:#x}:");
                    for (&id, v) in st.view_data.iter() {
                        let cls = unloved_objc::object_get_class(id as Id);
                        let name = if cls.is_null() {
                            "?".to_string()
                        } else {
                            unsafe { std::ffi::CStr::from_ptr(unloved_objc::class_get_name(cls)) }
                                .to_string_lossy()
                                .into_owned()
                        };
                        info!(
                            "  view {id:#x} {name} frame=({:.0},{:.0},{:.0},{:.0}) subs={:?} layer={:#x} wants_layer={} {}",
                            v.frame.origin.x, v.frame.origin.y, v.frame.size.width,
                            v.frame.size.height, v.subviews, v.layer, v.wants_layer,
                            view_renderer::describe_props(id)
                        );
                    }
                    for (&id, w) in st.window_data.iter() {
                        info!(
                            "  window {id:#x} '{}' content={:#x} visible={}",
                            w.title, w.content_view, w.visible
                        );
                    }
                }
            }
            if let Some(ref adapter) = host_adapter {
                adapter.paint(fb);
            } else if last_frame.is_none() {
                view_renderer::paint_view_tree(
                    active_content,
                    &active_title,
                    cur_delegate,
                    fb,
                    &|id| {
                        state().lock().ok().and_then(|st| {
                            st.view_data.get(&id).map(|v| (v.frame, v.subviews.clone()))
                        })
                    },
                );
                if active_content != 0 {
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
                    draw_fn(active_content as Id, draw_sel, rect);
                    tracing::debug!("guest drawRect: returned");
                    set_current_cg_context(ptr::null_mut());
                }
            } else if content_view != 0 {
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
            if let Some(ref p) = dump_frame_path {
                let dump_every = std::env::var("UNLOVED_DUMP_EVERY")
                    .ok()
                    .and_then(|v| v.parse::<u32>().ok());
                let should_dump = (!dumped_blank && last_frame.is_none())
                    || (got_new_metal
                        && (matches!(metal_frames_seen, 1 | 2 | 3 | 5 | 10 | 20 | 40 | 80)
                            || dump_every.is_some_and(|n| n > 0 && metal_frames_seen % n == 0)));
                if should_dump {
                    if let Err(err) = fb.write_ppm(p) {
                        warn!("Failed to dump framebuffer to {}: {err}", p.display());
                    } else {
                        info!(
                            "Dumped framebuffer snapshot #{} to {}",
                            metal_frames_seen,
                            p.display()
                        );
                    }
                    if last_frame.is_none() {
                        dumped_blank = true;
                    }
                }
            }
            true
        },
    );

    let on_input: unloved_window::InputCallback = Box::new(move |ev| {
        let win_h = f64::from_bits(win_height_shared.load(std::sync::atomic::Ordering::Relaxed));
        let dispatch_event = |ev_type: usize,
                              sel_name: &std::ffi::CStr,
                              loc: CGPoint,
                              mod_flags: u64,
                              btn: isize,
                              click_count: isize,
                              dx: f64,
                              dy: f64,
                              precise: bool,
                              key_code: u16,
                              chars: String,
                              chars_no_mods: String,
                              repeat: bool,
                              is_key: bool| {
            let event = quartzcore::create_nsevent(quartzcore::EventState {
                event_type: ev_type,
                location_in_window: loc,
                window: win_id,
                window_number: 1,
                timestamp: quartzcore::ca_current_media_time(),
                modifier_flags: mod_flags,
                button_number: btn,
                click_count,
                scrolling_delta_x: dx,
                scrolling_delta_y: dy,
                has_precise_scrolling_deltas: precise,
                key_code,
                characters: chars,
                characters_ignoring_modifiers: chars_no_mods,
                is_a_repeat: repeat,
            });
            if event.is_null() {
                return;
            }
            let sel = sel_register_name(sel_name.as_ptr());
            let target = find_event_target(win_id, content_view, loc, is_key, sel);
            if target != 0 {
                // Ensure the target view and its immediate subviews match the window size if
                // left at a stale initial size (e.g. NIB 400x500 placeholder).
                if ev_type == 1 || ev_type == 5 || ev_type == 6 {
                    let win_w =
                        f64::from_bits(win_width_shared.load(std::sync::atomic::Ordering::Relaxed));
                    let cur_sz = state()
                        .lock()
                        .ok()
                        .and_then(|st| st.view_data.get(&target).map(|v| v.frame.size));
                    if cur_sz.is_some_and(|s| s.width < win_w - 1.0 || s.height < win_h - 1.0) {
                        tracing::debug!(
                            "Expanding stale target view {:#x} from {:?} to {}x{}",
                            target,
                            cur_sz,
                            win_w,
                            win_h
                        );
                        let full = CGRect {
                            origin: CGPoint { x: 0.0, y: 0.0 },
                            size: CGSize {
                                width: win_w,
                                height: win_h,
                            },
                        };
                        let subs: Vec<usize> = state()
                            .lock()
                            .ok()
                            .and_then(|st| st.view_data.get(&target).map(|v| v.subviews.clone()))
                            .unwrap_or_default();
                        propagate_view_frame(target, full, true);
                        for sub in subs {
                            let sub_sz = state()
                                .lock()
                                .ok()
                                .and_then(|st| st.view_data.get(&sub).map(|v| v.frame.size));
                            if sub_sz
                                .is_none_or(|s| s.width < win_w - 1.0 || s.height < win_h - 1.0)
                            {
                                propagate_view_frame(sub, full, true);
                            }
                        }
                    }
                }
                // Ensure the view receives focus on mouse clicks.
                if ev_type == 1 || ev_type == 3 || ev_type == 25 {
                    if let Ok(mut st) = state().lock() {
                        if let Some(w) = st.window_data.get_mut(&win_id) {
                            w.first_responder = target;
                        }
                    }
                }
                let imp = unloved_objc::objc_lookup_imp_quiet(target as Id, sel);
                if imp != 0 {
                    let f: extern "C" fn(Id, Sel, Id) = unsafe { std::mem::transmute(imp) };
                    f(target as Id, sel, event);
                }
            }
            unloved_objc::objc_release(event);
        };

        match ev {
            InputEvent::CursorMoved { x, y } => {
                cursor_x = x;
                cursor_y = (win_h - y).max(0.0);
                if let Some(adapter) = hosting::get_hosting_view_adapter(content_view) {
                    let _ = adapter.on_pointer_move(x, y);
                }
                quartzcore::set_mouse_location(cursor_x, cursor_y);
                let loc = CGPoint {
                    x: cursor_x,
                    y: cursor_y,
                };
                if left_down {
                    dispatch_event(
                        6, // NSEventTypeLeftMouseDragged
                        c"mouseDragged:",
                        loc,
                        modifier_flags,
                        0,
                        1,
                        0.0,
                        0.0,
                        false,
                        0,
                        String::new(),
                        String::new(),
                        false,
                        false,
                    );
                } else if right_down {
                    dispatch_event(
                        7, // NSEventTypeRightMouseDragged
                        c"rightMouseDragged:",
                        loc,
                        modifier_flags,
                        1,
                        1,
                        0.0,
                        0.0,
                        false,
                        0,
                        String::new(),
                        String::new(),
                        false,
                        false,
                    );
                } else if other_down {
                    dispatch_event(
                        27, // NSEventTypeOtherMouseDragged
                        c"otherMouseDragged:",
                        loc,
                        modifier_flags,
                        2,
                        1,
                        0.0,
                        0.0,
                        false,
                        0,
                        String::new(),
                        String::new(),
                        false,
                        false,
                    );
                } else {
                    dispatch_event(
                        5, // NSEventTypeMouseMoved
                        c"mouseMoved:",
                        loc,
                        modifier_flags,
                        0,
                        0,
                        0.0,
                        0.0,
                        false,
                        0,
                        String::new(),
                        String::new(),
                        false,
                        false,
                    );
                }
            }
            InputEvent::CursorEntered => {
                let loc = CGPoint {
                    x: cursor_x,
                    y: cursor_y,
                };
                dispatch_event(
                    8, // NSEventTypeMouseEntered
                    c"mouseEntered:",
                    loc,
                    modifier_flags,
                    0,
                    0,
                    0.0,
                    0.0,
                    false,
                    0,
                    String::new(),
                    String::new(),
                    false,
                    false,
                );
            }
            InputEvent::CursorLeft => {
                let loc = CGPoint {
                    x: cursor_x,
                    y: cursor_y,
                };
                dispatch_event(
                    9, // NSEventTypeMouseExited
                    c"mouseExited:",
                    loc,
                    modifier_flags,
                    0,
                    0,
                    0.0,
                    0.0,
                    false,
                    0,
                    String::new(),
                    String::new(),
                    false,
                    false,
                );
            }
            InputEvent::MouseButton {
                button,
                pressed,
                click_count,
            } => {
                if pressed && button == MouseButtonKind::Left {
                    let top_y = (win_h - cursor_y).max(0.0);
                    if let Some(adapter) = hosting::get_hosting_view_adapter(content_view) {
                        let _ = adapter.on_click(cursor_x, top_y);
                    } else {
                        let _ = view_renderer::handle_click(cursor_x, top_y);
                    }
                }
                let loc = CGPoint {
                    x: cursor_x,
                    y: cursor_y,
                };
                let (ev_type, sel, btn_num) = match (button, pressed) {
                    (MouseButtonKind::Left, true) => {
                        left_down = true;
                        (1, c"mouseDown:", 0)
                    }
                    (MouseButtonKind::Left, false) => {
                        left_down = false;
                        (2, c"mouseUp:", 0)
                    }
                    (MouseButtonKind::Right, true) => {
                        right_down = true;
                        (3, c"rightMouseDown:", 1)
                    }
                    (MouseButtonKind::Right, false) => {
                        right_down = false;
                        (4, c"rightMouseUp:", 1)
                    }
                    (MouseButtonKind::Middle, true) => {
                        other_down = true;
                        (25, c"otherMouseDown:", 2)
                    }
                    (MouseButtonKind::Middle, false) => {
                        other_down = false;
                        (26, c"otherMouseUp:", 2)
                    }
                    (MouseButtonKind::Other(n), true) => {
                        other_down = true;
                        (25, c"otherMouseDown:", n as isize)
                    }
                    (MouseButtonKind::Other(n), false) => {
                        other_down = false;
                        (26, c"otherMouseUp:", n as isize)
                    }
                };
                dispatch_event(
                    ev_type,
                    sel,
                    loc,
                    modifier_flags,
                    btn_num,
                    click_count as isize,
                    0.0,
                    0.0,
                    false,
                    0,
                    String::new(),
                    String::new(),
                    false,
                    false,
                );
            }
            InputEvent::MouseWheel { dx, dy, precise } => {
                if let Some(adapter) = hosting::get_hosting_view_adapter(content_view) {
                    let _ = adapter.on_scroll(dy);
                }
                let loc = CGPoint {
                    x: cursor_x,
                    y: cursor_y,
                };
                dispatch_event(
                    22, // NSEventTypeScrollWheel
                    c"scrollWheel:",
                    loc,
                    modifier_flags,
                    0,
                    0,
                    dx,
                    dy,
                    precise,
                    0,
                    String::new(),
                    String::new(),
                    false,
                    false,
                );
            }
            InputEvent::ModifiersChanged { flags } => {
                modifier_flags = flags;
                let loc = CGPoint {
                    x: cursor_x,
                    y: cursor_y,
                };
                dispatch_event(
                    12, // NSEventTypeFlagsChanged
                    c"flagsChanged:",
                    loc,
                    modifier_flags,
                    0,
                    0,
                    0.0,
                    0.0,
                    false,
                    0,
                    String::new(),
                    String::new(),
                    false,
                    true,
                );
            }
            InputEvent::Key {
                key_code,
                chars,
                chars_no_mods,
                pressed,
                repeat,
            } => {
                if pressed && !repeat {
                    unloved_darwin::hotkey::dispatch_key(
                        i32::from(key_code),
                        unloved_darwin::hotkey::carbon_modifiers(modifier_flags),
                    );
                }
                if pressed {
                    if let Some(adapter) = hosting::get_hosting_view_adapter(content_view) {
                        let _ = adapter.on_key_down(key_code, &chars, modifier_flags);
                    }
                }
                let loc = CGPoint {
                    x: cursor_x,
                    y: cursor_y,
                };
                let (ev_type, sel) = if pressed {
                    (10, c"keyDown:")
                } else {
                    (11, c"keyUp:")
                };
                dispatch_event(
                    ev_type,
                    sel,
                    loc,
                    modifier_flags,
                    0,
                    0,
                    0.0,
                    0.0,
                    false,
                    key_code,
                    chars,
                    chars_no_mods,
                    repeat,
                    true,
                );
            }
        }
    });

    info!("Starting AppKit/winit event loop for '{}'", spec.title);
    let res = run_window_interactive(spec, auto_close, on_render, Some(on_input));

    if let Err(err) = res {
        warn!("Linux window event loop exited with error: {err}");
    }
}

extern "C" fn nsapp_set_services_provider(_this: Id, _cmd: Sel, _provider: Id) {}
extern "C" fn nsapp_set_application_icon_image(_this: Id, _cmd: Sel, _image: Id) {}
extern "C" fn nsdock_tile_noop(_this: Id, _cmd: Sel, _arg: Id) {}
extern "C" fn nsdock_tile_display(_this: Id, _cmd: Sel) {}
extern "C" fn nsdock_tile_badge_label(_this: Id, _cmd: Sel) -> Id {
    ptr::null_mut()
}
extern "C" fn nsapp_dock_tile(_this: Id, _cmd: Sel) -> Id {
    let cls = unsafe { unloved_objc::objc_get_class(c"NSDockTile".as_ptr()) };
    if cls.is_null() {
        return ptr::null_mut();
    }
    unloved_objc::objc_alloc_instance(cls)
}

extern "C" fn nsapp_main_menu(_this: Id, _cmd: Sel) -> Id {
    ptr::null_mut()
}

extern "C" fn nsapp_main_or_key_window(_this: Id, _cmd: Sel) -> Id {
    state()
        .lock()
        .ok()
        .and_then(|st| {
            st.windows
                .iter()
                .rev()
                .find(|id| st.window_data.get(id).is_some_and(|w| w.visible))
                .or_else(|| st.windows.first())
                .copied()
        })
        .unwrap_or(0) as Id
}

extern "C" fn nsapp_windows(_this: Id, _cmd: Sel) -> Id {
    let wins: Vec<*const std::ffi::c_void> = state()
        .lock()
        .ok()
        .map(|st| {
            st.windows
                .iter()
                .map(|&w| w as *const std::ffi::c_void)
                .collect()
        })
        .unwrap_or_default();
    unsafe {
        unloved_corefoundation::cf_array_create(
            ptr::null(),
            wins.as_ptr(),
            wins.len() as isize,
            ptr::null(),
        )
    }
    .cast_mut()
    .cast()
}

extern "C" fn nsapp_terminate(_this: Id, _cmd: Sel, _sender: Id) {
    unloved_darwin::darwin_exit(0);
}

extern "C" fn nsapp_layout_direction(_this: Id, _cmd: Sel) -> isize {
    0 // NSUserInterfaceLayoutDirectionLeftToRight
}

fn register_nsapplication() {
    register_native_class(
        "NSDockTile",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
            ("setBadgeLabel:", nsdock_tile_noop as *const () as usize),
            ("setContentView:", nsdock_tile_noop as *const () as usize),
            ("display", nsdock_tile_display as *const () as usize),
            ("badgeLabel", nsdock_tile_badge_label as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "NSApplication",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
            ("setDelegate:", nsapp_set_delegate as *const () as usize),
            ("delegate", nsapp_delegate as *const () as usize),
            ("mainMenu", nsapp_main_menu as *const () as usize),
            (
                "userInterfaceLayoutDirection",
                nsapp_layout_direction as *const () as usize,
            ),
            ("mainWindow", nsapp_main_or_key_window as *const () as usize),
            ("keyWindow", nsapp_main_or_key_window as *const () as usize),
            ("windows", nsapp_windows as *const () as usize),
            (
                "setActivationPolicy:",
                nsapp_set_activation_policy as *const () as usize,
            ),
            ("activationPolicy", nswindow_false as *const () as usize),
            (
                "activateIgnoringOtherApps:",
                nsapp_activate as *const () as usize,
            ),
            ("run", nsapp_run as *const () as usize),
            (
                "setServicesProvider:",
                nsapp_set_services_provider as *const () as usize,
            ),
            (
                "setApplicationIconImage:",
                nsapp_set_application_icon_image as *const () as usize,
            ),
            ("dockTile", nsapp_dock_tile as *const () as usize),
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
extern "C" fn nscolor_orange(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 1.0, 0.58, 0.0, 1.0)
}
extern "C" fn nscolor_yellow(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 1.0, 0.80, 0.0, 1.0)
}
extern "C" fn nscolor_pink(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 1.0, 0.18, 0.33, 1.0)
}
extern "C" fn nscolor_purple(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 0.69, 0.32, 0.87, 1.0)
}
extern "C" fn nscolor_teal(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 0.19, 0.69, 0.78, 1.0)
}
extern "C" fn nscolor_indigo(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 0.35, 0.34, 0.84, 1.0)
}
extern "C" fn nscolor_brown(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 0.64, 0.52, 0.37, 1.0)
}
extern "C" fn nscolor_gray(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 0.56, 0.56, 0.58, 1.0)
}
extern "C" fn nscolor_light_gray(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 0.67, 0.67, 0.67, 1.0)
}
extern "C" fn nscolor_dark_gray(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 0.33, 0.33, 0.33, 1.0)
}
extern "C" fn nscolor_cyan(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 0.0, 1.0, 1.0, 1.0)
}
extern "C" fn nscolor_magenta(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 1.0, 0.0, 1.0, 1.0)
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
    if this.is_null() {
        ptr::null_mut()
    } else {
        this.cast()
    }
}

extern "C" fn nscolor_control_accent(cls: Id, _cmd: Sel) -> Id {
    nscolor_rgba(cls, ptr::null(), 0.0, 0.478, 1.0, 1.0)
}

extern "C" fn nscolor_clear(cls: Id, _cmd: Sel) -> Id {
    nscolor_rgba(cls, ptr::null(), 0.0, 0.0, 0.0, 0.0)
}

extern "C" fn nscolor_window_bg(cls: Id, _cmd: Sel) -> Id {
    nscolor_rgba(cls, ptr::null(), 0.96, 0.96, 0.98, 1.0)
}

extern "C" fn nscolor_using_color_space(this: Id, _cmd: Sel, _space: Id) -> Id {
    this
}

fn nscolor_components(this: Id) -> (f64, f64, f64, f64) {
    state()
        .lock()
        .ok()
        .and_then(|st| {
            st.color_data
                .get(&(this as usize))
                .map(|c| (c.r, c.g, c.b, c.a))
        })
        .unwrap_or((0.0, 0.478, 1.0, 1.0))
}

extern "C" fn nscolor_red_component(this: Id, _cmd: Sel) -> f64 {
    nscolor_components(this).0
}
extern "C" fn nscolor_green_component(this: Id, _cmd: Sel) -> f64 {
    nscolor_components(this).1
}
extern "C" fn nscolor_blue_component(this: Id, _cmd: Sel) -> f64 {
    nscolor_components(this).2
}
extern "C" fn nscolor_alpha_component(this: Id, _cmd: Sel) -> f64 {
    nscolor_components(this).3
}
extern "C" fn nscolor_get_rgba(
    this: Id,
    _cmd: Sel,
    r: *mut f64,
    g: *mut f64,
    b: *mut f64,
    a: *mut f64,
) {
    let (cr, cg, cb, ca) = nscolor_components(this);
    unsafe {
        if !r.is_null() {
            *r = cr;
        }
        if !g.is_null() {
            *g = cg;
        }
        if !b.is_null() {
            *b = cb;
        }
        if !a.is_null() {
            *a = ca;
        }
    }
}

extern "C" fn nscolor_with_alpha(this: Id, _cmd: Sel, alpha: f64) -> Id {
    let (r, g, b, _) = nscolor_components(this);
    let cls = unsafe { unloved_objc::objc_get_class(c"NSColor".as_ptr()) };
    make_nscolor(cls.cast(), r, g, b, alpha)
}

extern "C" fn nscolorspace_srgb(cls: Id, _cmd: Sel) -> Id {
    static SRGB: OnceLock<usize> = OnceLock::new();
    *SRGB.get_or_init(|| objc_alloc_instance(cls.cast()) as usize) as Id
}

extern "C" fn nscolor_white_alpha(cls: Id, cmd: Sel, w: f64, a: f64) -> Id {
    nscolor_rgba(cls, cmd, w, w, w, a)
}

fn register_nscolor() {
    register_native_class(
        "NSColorSpace",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[],
        &[
            ("sRGBColorSpace", nscolorspace_srgb as *const () as usize),
            (
                "deviceRGBColorSpace",
                nscolorspace_srgb as *const () as usize,
            ),
            (
                "genericRGBColorSpace",
                nscolorspace_srgb as *const () as usize,
            ),
        ],
    );
    register_native_class(
        "NSColor",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
            ("setFill", nscolor_set_fill as *const () as usize),
            ("set", nscolor_set_fill as *const () as usize),
            ("CGColor", nscolor_cgcolor as *const () as usize),
            (
                "colorUsingColorSpace:",
                nscolor_using_color_space as *const () as usize,
            ),
            (
                "colorWithAlphaComponent:",
                nscolor_with_alpha as *const () as usize,
            ),
            (
                "colorUsingColorSpaceName:",
                nscolor_using_color_space as *const () as usize,
            ),
            (
                "getRed:green:blue:alpha:",
                nscolor_get_rgba as *const () as usize,
            ),
            ("redComponent", nscolor_red_component as *const () as usize),
            (
                "greenComponent",
                nscolor_green_component as *const () as usize,
            ),
            (
                "blueComponent",
                nscolor_blue_component as *const () as usize,
            ),
            (
                "alphaComponent",
                nscolor_alpha_component as *const () as usize,
            ),
        ],
        &[
            (
                "colorWithRed:green:blue:alpha:",
                nscolor_rgba as *const () as usize,
            ),
            (
                "colorWithSRGBRed:green:blue:alpha:",
                nscolor_rgba as *const () as usize,
            ),
            (
                "colorWithWhite:alpha:",
                nscolor_white_alpha as *const () as usize,
            ),
            (
                "colorWithCalibratedWhite:alpha:",
                nscolor_white_alpha as *const () as usize,
            ),
            (
                "colorWithDeviceWhite:alpha:",
                nscolor_white_alpha as *const () as usize,
            ),
            (
                "colorWithCalibratedRed:green:blue:alpha:",
                nscolor_rgba as *const () as usize,
            ),
            ("redColor", nscolor_red as *const () as usize),
            ("greenColor", nscolor_green as *const () as usize),
            ("blueColor", nscolor_blue as *const () as usize),
            ("whiteColor", nscolor_white as *const () as usize),
            ("blackColor", nscolor_black as *const () as usize),
            ("clearColor", nscolor_clear as *const () as usize),
            (
                "controlAccentColor",
                nscolor_control_accent as *const () as usize,
            ),
            (
                "selectedContentBackgroundColor",
                nscolor_control_accent as *const () as usize,
            ),
            (
                "systemBlueColor",
                nscolor_control_accent as *const () as usize,
            ),
            ("labelColor", nscolor_black as *const () as usize),
            ("secondaryLabelColor", nscolor_black as *const () as usize),
            (
                "quaternaryLabelColor",
                nscolor_light_gray as *const () as usize,
            ),
            (
                "tertiaryLabelColor",
                nscolor_light_gray as *const () as usize,
            ),
            ("separatorColor", nscolor_light_gray as *const () as usize),
            ("gridColor", nscolor_light_gray as *const () as usize),
            (
                "placeholderTextColor",
                nscolor_light_gray as *const () as usize,
            ),
            ("textColor", nscolor_black as *const () as usize),
            (
                "windowBackgroundColor",
                nscolor_window_bg as *const () as usize,
            ),
            ("systemRedColor", nscolor_red as *const () as usize),
            ("systemGreenColor", nscolor_green as *const () as usize),
            ("systemOrangeColor", nscolor_orange as *const () as usize),
            ("systemYellowColor", nscolor_yellow as *const () as usize),
            ("systemPinkColor", nscolor_pink as *const () as usize),
            ("systemPurpleColor", nscolor_purple as *const () as usize),
            ("systemTealColor", nscolor_teal as *const () as usize),
            ("systemIndigoColor", nscolor_indigo as *const () as usize),
            ("systemBrownColor", nscolor_brown as *const () as usize),
            ("systemGrayColor", nscolor_gray as *const () as usize),
            ("orangeColor", nscolor_orange as *const () as usize),
            ("yellowColor", nscolor_yellow as *const () as usize),
            ("purpleColor", nscolor_purple as *const () as usize),
            ("grayColor", nscolor_gray as *const () as usize),
            ("lightGrayColor", nscolor_light_gray as *const () as usize),
            ("darkGrayColor", nscolor_dark_gray as *const () as usize),
            ("cyanColor", nscolor_cyan as *const () as usize),
            ("magentaColor", nscolor_magenta as *const () as usize),
            ("brownColor", nscolor_brown as *const () as usize),
        ],
    );
}

extern "C" fn nsbezier_fill_rect(_cls: Id, _cmd: Sel, rect: CGRect) {
    let ctx = current_cg_context();
    if !ctx.is_null() {
        cg_context_fill_rect(ctx, rect);
    }
}

extern "C" fn nsbezier_noop_point(_this: Id, _cmd: Sel, _pt: CGPoint) {}
extern "C" fn nsbezier_noop_f64(_this: Id, _cmd: Sel, _v: f64) {}
extern "C" fn nsbezier_noop(_this: Id, _cmd: Sel) {}

fn register_nsbezierpath() {
    register_native_class(
        "NSBezierPath",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
            ("moveToPoint:", nsbezier_noop_point as *const () as usize),
            ("lineToPoint:", nsbezier_noop_point as *const () as usize),
            ("setLineWidth:", nsbezier_noop_f64 as *const () as usize),
            ("stroke", nsbezier_noop as *const () as usize),
            ("fill", nsbezier_noop as *const () as usize),
        ],
        &[("fillRect:", nsbezier_fill_rect as *const () as usize)],
    );
}

/// `NSScreen` must have a stable identity: Flutter's `_FlutterDisplayLink`
/// compares the window's screen against the screen it attached its
/// `CVDisplayLink` to.  Allocating a fresh object per call makes every
/// comparison fail and tears the display link down, leaving the app with no
/// vsync source (a permanently blank window).
static NSS_CREEN_SINGLETON: OnceLock<usize> = OnceLock::new();

extern "C" fn nsscreen_main(cls: Id, _cmd: Sel) -> Id {
    let ptr = *NSS_CREEN_SINGLETON.get_or_init(|| objc_alloc_instance(cls.cast()) as usize);
    ptr as Id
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

extern "C" fn nsscreen_localized_name(_this: Id, _cmd: Sel) -> Id {
    unloved_corefoundation::cfstring_from_str("Unloved Display")
        .cast_mut()
        .cast()
}

extern "C" fn nsscreen_screens(cls: Id, _cmd: Sel) -> Id {
    let main = nsscreen_main(cls, ptr::null()) as *const std::ffi::c_void;
    unsafe { unloved_corefoundation::cf_array_create(ptr::null(), &raw const main, 1, ptr::null()) }
        .cast_mut()
        .cast()
}

extern "C" fn nsscreen_device_description(_this: Id, _cmd: Sel) -> Id {
    // AppKit exposes the CoreGraphics display id as `NSScreenNumber` in the
    // device description dictionary. Frameworks (Flutter's display link,
    // Metal layer sizing) read it to bind to a CGDirectDisplayID.
    let dict = unloved_corefoundation::cf_dictionary_create_mutable(
        ptr::null(),
        1,
        ptr::null(),
        ptr::null(),
    );
    let key = unloved_corefoundation::cfstring_from_str("NSScreenNumber");
    let mut display_id: i32 = 1; // kCGDirectMainDisplay
    let value = unsafe {
        unloved_corefoundation::cf_number_create(
            ptr::null(),
            3, // kCFNumberSInt32Type
            (&raw mut display_id).cast::<std::ffi::c_void>(),
        )
    };
    unloved_corefoundation::cf_dictionary_set_value(dict, key, value);
    dict.cast()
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
                "localizedName",
                nsscreen_localized_name as *const () as usize,
            ),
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

use super::*;

// ---- NSWindow ----

pub(crate) extern "C" fn nswindow_init(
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

pub(crate) extern "C" fn nswindow_set_title(this: Id, _cmd: Sel, title: Id) {
    let title_str = cfstring_to_rust(title.cast()).unwrap_or_default();
    if let Ok(mut st) = state().lock() {
        if let Some(w) = st.window_data.get_mut(&(this as usize)) {
            w.title = title_str;
        }
    }
}

pub(crate) fn default_view_state(frame: CGRect) -> ViewState {
    ViewState {
        frame,
        bounds: None,
        superview: 0,
        subviews: Vec::new(),
        layer: 0,
        wants_layer: false,
        autoresizing_mask: 0,
        identifier: None,
        flipped: false,
    }
}

/// Resolves the deepest `NSView` that can handle `sel` for an incoming event.
///
/// For pointer events, performs a reverse-order subview hit test; for keyboard
/// events, prefers the window's `firstResponder`, then falls back to the
/// deepest view implementing `sel` (such as `FlutterView` inside a container).
pub(crate) fn find_event_target(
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

pub(crate) fn sync_layer_frame(layer: usize, size: CGSize) {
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

pub(crate) fn propagate_view_frame(view_id: usize, new_frame: CGRect, is_root: bool) {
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

pub(crate) extern "C" fn nswindow_set_content_view(this: Id, _cmd: Sel, view: Id) {
    if !view.is_null() {
        let _ = unloved_objc::objc_retain(view);
    }
    let prev_view = if let Ok(st) = state().lock() {
        st.window_data
            .get(&(this as usize))
            .map(|w| w.content_view)
            .unwrap_or(0)
    } else {
        0
    };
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
    if prev_view != 0 && prev_view != view as usize {
        unloved_objc::objc_release(prev_view as Id);
    }
}

pub(crate) extern "C" fn nswindow_content_view(this: Id, _cmd: Sel) -> Id {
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

pub(crate) extern "C" fn nswindow_make_key_and_order_front(this: Id, _cmd: Sel, _sender: Id) {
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

pub(crate) extern "C" fn nswindow_order_front_regardless(this: Id, _cmd: Sel) {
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

pub(crate) extern "C" fn nswindow_center(_this: Id, _cmd: Sel) {}

pub(crate) extern "C" fn nswindow_close(this: Id, _cmd: Sel) {
    if let Ok(mut st) = state().lock() {
        if let Some(w) = st.window_data.get_mut(&(this as usize)) {
            w.visible = false;
        }
    }
    view_renderer::mark_dirty();
}

pub(crate) extern "C" fn nswindow_set_frame_origin(this: Id, _cmd: Sel, origin: CGPoint) {
    if let Ok(mut st) = state().lock() {
        if let Some(w) = st.window_data.get_mut(&(this as usize)) {
            w.frame.origin = origin;
        }
    }
}

pub(crate) extern "C" fn nswindow_frame(this: Id, _cmd: Sel) -> CGRect {
    state()
        .lock()
        .ok()
        .and_then(|st| st.window_data.get(&(this as usize)).map(|w| w.frame))
        .unwrap_or(unloved_coregraphics::CG_RECT_ZERO)
}

pub(crate) extern "C" fn nswindow_set_frame_display(
    this: Id,
    _cmd: Sel,
    frame: CGRect,
    _display: bool,
) {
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

pub(crate) extern "C" fn nswindow_set_content_view_controller(this: Id, _cmd: Sel, vc: Id) {
    let prev_vc = if let Ok(st) = state().lock() {
        st.window_data
            .get(&(this as usize))
            .map(|w| w.content_view_controller)
            .unwrap_or(0)
    } else {
        0
    };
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
        crate::quartzcore::call_view_did_load_once(vc);
        send0(vc, sel_register_name(c"viewWillAppear".as_ptr()));
        send0(vc, sel_register_name(c"viewDidAppear".as_ptr()));
    }
    if prev_vc != 0 && prev_vc != vc as usize {
        unloved_objc::objc_release(prev_vc as Id);
    }
}

pub(crate) extern "C" fn nswindow_content_view_controller(this: Id, _cmd: Sel) -> Id {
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

pub(crate) extern "C" fn nswindow_scale_factor(_this: Id, _cmd: Sel) -> f64 {
    1.0
}

pub(crate) extern "C" fn nswindow_screen(this: Id, _cmd: Sel) -> Id {
    if let Ok(mut st) = state().lock() {
        if let Some(w) = st.window_data.get(&(this as usize)) {
            st.host_size = Some((w.frame.size.width, w.frame.size.height));
        }
    }
    let cls = unsafe { unloved_objc::objc_get_class(c"NSScreen".as_ptr()) };
    if cls.is_null() {
        return ptr::null_mut();
    }
    nsscreen_main(cls.cast(), ptr::null())
}

pub(crate) extern "C" fn nswindow_make_first_responder(this: Id, _cmd: Sel, resp: Id) -> bool {
    if let Ok(mut st) = state().lock() {
        if let Some(w) = st.window_data.get_mut(&(this as usize)) {
            w.first_responder = resp as usize;
        }
    }
    true
}
pub(crate) extern "C" fn nswindow_first_responder(this: Id, _cmd: Sel) -> Id {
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
pub(crate) extern "C" fn nswindow_window_number(_this: Id, _cmd: Sel) -> isize {
    1
}
pub(crate) extern "C" fn nswindow_convert_point_screen(
    _this: Id,
    _cmd: Sel,
    pt: CGPoint,
) -> CGPoint {
    pt
}
pub(crate) extern "C" fn nswindow_convert_rect_screen(_this: Id, _cmd: Sel, r: CGRect) -> CGRect {
    r
}
pub(crate) extern "C" fn nswindow_false(_this: Id, _cmd: Sel) -> bool {
    false
}
pub(crate) extern "C" fn nswindow_true(_this: Id, _cmd: Sel) -> bool {
    true
}
pub(crate) extern "C" fn nswindow_true_id(_this: Id, _cmd: Sel, _arg: Id) -> bool {
    true
}
pub(crate) extern "C" fn nswindow_false_id(_this: Id, _cmd: Sel, _arg: Id) -> bool {
    false
}
pub(crate) extern "C" fn nswindow_noop(_this: Id, _cmd: Sel) {}
pub(crate) extern "C" fn nswindow_noop_id(_this: Id, _cmd: Sel, _arg: Id) {}
pub(crate) extern "C" fn nswindow_noop_bool(_this: Id, _cmd: Sel, _arg: bool) {}
pub(crate) extern "C" fn nswindow_next_event_mouse_up(this: Id, _cmd: Sel, _mask: usize) -> Id {
    crate::quartzcore::create_nsevent(crate::quartzcore::EventState {
        event_type: 2, // NSEventTypeLeftMouseUp
        location_in_window: CGPoint { x: 0.0, y: 0.0 },
        window: this as usize,
        window_number: 1,
        timestamp: 0.0,
        modifier_flags: 0,
        button_number: 0,
        click_count: 1,
        scrolling_delta_x: 0.0,
        scrolling_delta_y: 0.0,
        has_precise_scrolling_deltas: false,
        key_code: 0,
        characters: String::new(),
        characters_ignoring_modifiers: String::new(),
        is_a_repeat: false,
    })
}
pub(crate) extern "C" fn nswindow_noop_size(_this: Id, _cmd: Sel, _size: CGSize) {}
pub(crate) extern "C" fn nspasteboard_general(cls: Id, _cmd: Sel) -> Id {
    static PB: OnceLock<usize> = OnceLock::new();
    *PB.get_or_init(|| objc_alloc_instance(cls.cast()) as usize) as Id
}

pub(crate) fn register_nswindow() {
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
        &[
            (
                "generalPasteboard",
                nspasteboard_general as *const () as usize,
            ),
            (
                "pasteboardWithName:",
                nspasteboard_general as *const () as usize,
            ),
        ],
    );
    fn nswindow_toolbars() -> &'static std::sync::Mutex<std::collections::HashMap<usize, usize>> {
        static MAP: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<usize, usize>>> =
            std::sync::OnceLock::new();
        MAP.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
    }

    fn nswindow_appearances() -> &'static std::sync::Mutex<std::collections::HashMap<usize, usize>>
    {
        static MAP: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<usize, usize>>> =
            std::sync::OnceLock::new();
        MAP.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
    }

    extern "C" fn nswindow_set_toolbar(this: Id, _cmd: Sel, toolbar: Id) {
        if !toolbar.is_null() {
            let _ = unloved_objc::objc_retain(toolbar);
        }
        if let Ok(mut m) = nswindow_toolbars().lock() {
            m.insert(this as usize, toolbar as usize);
        }
    }

    extern "C" fn nswindow_toolbar(this: Id, _cmd: Sel) -> Id {
        nswindow_toolbars()
            .lock()
            .ok()
            .and_then(|m| m.get(&(this as usize)).copied())
            .unwrap_or(0) as Id
    }

    extern "C" fn nswindow_set_appearance(this: Id, _cmd: Sel, appearance: Id) {
        if !appearance.is_null() {
            let _ = unloved_objc::objc_retain(appearance);
        }
        if let Ok(mut m) = nswindow_appearances().lock() {
            m.insert(this as usize, appearance as usize);
        }
    }

    extern "C" fn nswindow_appearance(this: Id, _cmd: Sel) -> Id {
        nswindow_appearances()
            .lock()
            .ok()
            .and_then(|m| m.get(&(this as usize)).copied())
            .unwrap_or(0) as Id
    }

    extern "C" fn nswindow_cascade_top_left(
        _this: Id,
        _cmd: Sel,
        pt: unloved_coregraphics::CGPoint,
    ) -> unloved_coregraphics::CGPoint {
        unloved_coregraphics::CGPoint {
            x: pt.x + 22.0,
            y: (pt.y - 22.0).max(40.0),
        }
    }

    extern "C" fn nswindow_style_mask(_this: Id, _cmd: Sel) -> usize {
        15 // titled | closable | miniaturizable | resizable
    }

    extern "C" fn nswindow_min_size(_this: Id, _cmd: Sel) -> unloved_coregraphics::CGSize {
        unloved_coregraphics::CGSize {
            width: 400.0,
            height: 300.0,
        }
    }

    extern "C" fn nswindow_with_content_view_controller(cls: Id, _cmd: Sel, vc: Id) -> Id {
        let cls_ptr = if cls.is_null() {
            unsafe { unloved_objc::objc_get_class(c"NSWindow".as_ptr()) }
        } else {
            cls.cast()
        };
        let win = objc_alloc_instance(cls_ptr);
        if win.is_null() {
            return ptr::null_mut();
        }
        let rect = unloved_coregraphics::CGRect {
            origin: unloved_coregraphics::CGPoint { x: 100.0, y: 100.0 },
            size: unloved_coregraphics::CGSize {
                width: 800.0,
                height: 600.0,
            },
        };
        let win = nswindow_init(win, ptr::null(), rect, 15, 2, false);
        if !vc.is_null() {
            nswindow_set_content_view_controller(win, ptr::null(), vc);
        }
        win
    }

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
            ("setHasShadow:", nswindow_noop_bool as *const () as usize),
            (
                "setIgnoresMouseEvents:",
                nswindow_noop_bool as *const () as usize,
            ),
            (
                "setMovableByWindowBackground:",
                nswindow_noop_bool as *const () as usize,
            ),
            (
                "nextEventMatchingMask:",
                nswindow_next_event_mouse_up as *const () as usize,
            ),
            ("orderOut:", nswindow_noop_id as *const () as usize),
            ("setOpaque:", nswindow_noop_bool as *const () as usize),
            ("occlusionState", nswindow_true as *const () as usize),
            (
                "setFrameTopLeftPoint:",
                nswindow_noop_id as *const () as usize,
            ),
            ("invalidateShadow", nswindow_noop as *const () as usize),
            ("setLevel:", nswindow_noop_id as *const () as usize),
            ("setToolbar:", nswindow_set_toolbar as *const () as usize),
            ("toolbar", nswindow_toolbar as *const () as usize),
            (
                "setAppearance:",
                nswindow_set_appearance as *const () as usize,
            ),
            ("appearance", nswindow_appearance as *const () as usize),
            (
                "effectiveAppearance",
                nswindow_appearance as *const () as usize,
            ),
            ("setTabbingMode:", nswindow_noop_id as *const () as usize),
            ("tabbingMode", nswindow_false as *const () as usize),
            (
                "setTabbingIdentifier:",
                nswindow_noop_id as *const () as usize,
            ),
            ("tabbingIdentifier", nswindow_noop_id as *const () as usize),
            (
                "cascadeTopLeftFromPoint:",
                nswindow_cascade_top_left as *const () as usize,
            ),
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
            ("minSize", nswindow_min_size as *const () as usize),
            ("styleMask", nswindow_style_mask as *const () as usize),
            ("setStyleMask:", nswindow_noop_id as *const () as usize),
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
        &[
            (
                "windowWithContentViewController:",
                nswindow_with_content_view_controller as *const () as usize,
            ),
            (
                "userTabbingPreference",
                nswindow_false as *const () as usize,
            ),
        ],
    );
}

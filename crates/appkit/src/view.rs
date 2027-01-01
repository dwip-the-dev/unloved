use super::*;

// ---- NSView ----

pub(crate) extern "C" fn nsview_init_with_frame(this: Id, _cmd: Sel, frame: CGRect) -> Id {
    if let Ok(mut st) = state().lock() {
        st.view_data
            .insert(this as usize, default_view_state(frame));
    }
    this
}

pub(crate) extern "C" fn nsview_frame(this: Id, _cmd: Sel) -> CGRect {
    state()
        .lock()
        .ok()
        .and_then(|st| st.view_data.get(&(this as usize)).map(|v| v.frame))
        .unwrap_or(unloved_coregraphics::CG_RECT_ZERO)
}

pub(crate) extern "C" fn nsview_bounds(this: Id, _cmd: Sel) -> CGRect {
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

pub(crate) extern "C" fn nsview_set_frame(this: Id, _cmd: Sel, frame: CGRect) {
    propagate_view_frame(this as usize, frame, true);
}

pub(crate) extern "C" fn nsview_set_frame_size(this: Id, _cmd: Sel, size: CGSize) {
    let origin = state()
        .lock()
        .ok()
        .and_then(|st| st.view_data.get(&(this as usize)).map(|v| v.frame.origin))
        .unwrap_or(CGPoint { x: 0.0, y: 0.0 });
    propagate_view_frame(this as usize, CGRect { origin, size }, true);
}

pub(crate) extern "C" fn nsview_set_frame_origin(this: Id, _cmd: Sel, origin: CGPoint) {
    if let Ok(mut st) = state().lock() {
        let entry = st
            .view_data
            .entry(this as usize)
            .or_insert_with(|| default_view_state(unloved_coregraphics::CG_RECT_ZERO));
        entry.frame.origin = origin;
    }
}

pub(crate) extern "C" fn nsview_set_bounds(this: Id, _cmd: Sel, bounds: CGRect) {
    if let Ok(mut st) = state().lock() {
        let entry = st
            .view_data
            .entry(this as usize)
            .or_insert_with(|| default_view_state(unloved_coregraphics::CG_RECT_ZERO));
        entry.bounds = Some(bounds);
    }
}

pub(crate) extern "C" fn nsview_set_autoresizing_mask(this: Id, _cmd: Sel, mask: usize) {
    if let Ok(mut st) = state().lock() {
        let entry = st
            .view_data
            .entry(this as usize)
            .or_insert_with(|| default_view_state(unloved_coregraphics::CG_RECT_ZERO));
        entry.autoresizing_mask = mask;
    }
}

pub(crate) extern "C" fn nsview_autoresizing_mask(this: Id, _cmd: Sel) -> usize {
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

pub(crate) extern "C" fn nsview_subviews(this: Id, _cmd: Sel) -> Id {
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

pub(crate) extern "C" fn nsview_add_subview(this: Id, _cmd: Sel, subview: Id) {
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

pub(crate) extern "C" fn nsview_set_identifier(this: Id, _cmd: Sel, identifier: Id) {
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

pub(crate) extern "C" fn nsview_identifier(this: Id, _cmd: Sel) -> Id {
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

pub(crate) extern "C" fn nsview_set_wants_layer(this: Id, _cmd: Sel, flag: bool) {
    if let Ok(mut st) = state().lock() {
        let entry = st
            .view_data
            .entry(this as usize)
            .or_insert_with(|| default_view_state(unloved_coregraphics::CG_RECT_ZERO));
        entry.wants_layer = flag;
    }
}

pub(crate) extern "C" fn nsview_wants_layer(this: Id, _cmd: Sel) -> bool {
    state()
        .lock()
        .ok()
        .and_then(|st| st.view_data.get(&(this as usize)).map(|v| v.wants_layer))
        .unwrap_or(false)
}

pub(crate) extern "C" fn nsview_set_layer(this: Id, _cmd: Sel, layer: Id) {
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

pub(crate) extern "C" fn nsview_make_backing_layer(_this: Id, _cmd: Sel) -> Id {
    let cls = unsafe { unloved_objc::objc_get_class(c"CALayer".as_ptr()) };
    if cls.is_null() {
        ptr::null_mut()
    } else {
        objc_alloc_instance(cls)
    }
}

pub(crate) extern "C" fn nsview_layer(this: Id, _cmd: Sel) -> Id {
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

pub(crate) extern "C" fn nsview_window(this: Id, _cmd: Sel) -> Id {
    // Walk the superview chain to find the owning window's content view.
    let mut chain: Vec<usize> = Vec::new();
    let mut cur = this as usize;
    for _ in 0..64 {
        if cur == 0 {
            break;
        }
        if chain.contains(&cur) {
            break;
        }
        chain.push(cur);
        let next = state()
            .lock()
            .ok()
            .and_then(|st| st.view_data.get(&cur).map(|v| v.superview))
            .unwrap_or(0);
        cur = next;
    }
    if let Ok(st) = state().lock() {
        for view in &chain {
            for (&win_id, w) in &st.window_data {
                if w.content_view == *view {
                    return win_id as Id;
                }
            }
        }
    }
    ptr::null_mut()
}

pub(crate) extern "C" fn nsview_superview(this: Id, _cmd: Sel) -> Id {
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
pub(crate) fn nsview_origin_in_window(view: usize) -> CGPoint {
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
pub(crate) extern "C" fn nsview_is_flipped(this: Id, _cmd: Sel) -> bool {
    state()
        .lock()
        .ok()
        .and_then(|st| st.view_data.get(&(this as usize)).map(|v| v.flipped))
        .unwrap_or(false)
}

pub(crate) extern "C" fn nsview_set_flipped(this: Id, _cmd: Sel, flipped: bool) {
    if let Ok(mut st) = state().lock() {
        let entry = st
            .view_data
            .entry(this as usize)
            .or_insert_with(|| default_view_state(unloved_coregraphics::CG_RECT_ZERO));
        entry.flipped = flipped;
    }
}

pub(crate) fn view_is_flipped(view: usize) -> bool {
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

pub(crate) fn view_size(view: usize) -> CGSize {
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

pub(crate) extern "C" fn nsview_convert_point_from_view(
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
pub(crate) extern "C" fn nsview_convert_point_to_view(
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
pub(crate) extern "C" fn nsview_hit_test(this: Id, _cmd: Sel, pt: CGPoint) -> Id {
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
pub(crate) extern "C" fn nsview_next_responder(this: Id, _cmd: Sel) -> Id {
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
pub(crate) extern "C" fn nsview_accepts_first_responder(_this: Id, _cmd: Sel) -> bool {
    true
}
pub(crate) extern "C" fn nsview_draw_rect(_this: Id, _cmd: Sel, _dirty: CGRect) {}
pub(crate) extern "C" fn nsview_set_needs_display(_this: Id, _cmd: Sel, _flag: bool) {}
pub(crate) extern "C" fn nsview_noop_arg(_this: Id, _cmd: Sel, _arg: usize) {}
pub(crate) extern "C" fn nsview_convert_rect_to_backing(
    _this: Id,
    _cmd: Sel,
    rect: CGRect,
) -> CGRect {
    rect
}
pub(crate) extern "C" fn nsview_convert_point_backing(this: Id, _cmd: Sel, pt: CGPoint) -> CGPoint {
    // AppKit's backing coordinate system is unflipped (bottom-left); converting
    // a flipped view's point into backing coordinates negates Y relative to
    // the view's top-left origin.
    if view_is_flipped(this as usize) {
        CGPoint { x: pt.x, y: -pt.y }
    } else {
        pt
    }
}

pub(crate) extern "C" fn nsview_noop_ret_nil(_this: Id, _cmd: Sel) -> Id {
    ptr::null_mut()
}

pub(crate) extern "C" fn nsview_set_alpha_value(_this: Id, _cmd: Sel, _alpha: f64) {}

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

pub(crate) extern "C" fn nsview_set_hidden(this: Id, _cmd: Sel, hidden: bool) {
    view_renderer::update_props(this as usize, |p| p.hidden = hidden);
}

pub(crate) extern "C" fn nsview_is_hidden(this: Id, _cmd: Sel) -> bool {
    view_renderer::get_props(this as usize).hidden
}

pub(crate) extern "C" fn nsview_remove_from_superview(this: Id, _cmd: Sel) {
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

pub(crate) extern "C" fn nsview_add_subview_pos(
    this: Id,
    cmd: Sel,
    subview: Id,
    _place: isize,
    _rel: Id,
) {
    nsview_add_subview(this, cmd, subview);
}

pub(crate) extern "C" fn nsview_init(this: Id, _cmd: Sel) -> Id {
    let sel = sel_register_name(c"initWithFrame:".as_ptr());
    let imp = unloved_objc::objc_lookup_imp_quiet(this, sel);
    if imp != 0 {
        let zero = CGRect {
            origin: CGPoint { x: 0.0, y: 0.0 },
            size: CGSize {
                width: 0.0,
                height: 0.0,
            },
        };
        let f: extern "C" fn(Id, Sel, CGRect) -> Id = unsafe { std::mem::transmute(imp) };
        return f(this, sel, zero);
    }
    nsview_init_with_frame(
        this,
        sel,
        CGRect {
            origin: CGPoint { x: 0.0, y: 0.0 },
            size: CGSize {
                width: 0.0,
                height: 0.0,
            },
        },
    )
}

pub(crate) extern "C" fn nsview_convert_rect(_this: Id, _cmd: Sel, r: CGRect, _v: Id) -> CGRect {
    r
}

pub(crate) fn register_nsview() {
    register_native_class(
        "NSView",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
            ("init", nsview_init as *const () as usize),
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
            ("setFlipped:", nsview_set_flipped as *const () as usize),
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
            (
                "convertSize:toView:",
                nsview_convert_point_to_view as *const () as usize,
            ),
            (
                "convertSize:fromView:",
                nsview_convert_point_from_view as *const () as usize,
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
            ("setNeedsLayout:", nswindow_noop_bool as *const () as usize),
            ("addConstraints:", nswindow_noop_id as *const () as usize),
            ("addConstraint:", nswindow_noop_id as *const () as usize),
            ("setSubviews:", nswindow_noop_id as *const () as usize),
            (
                "bind:toObject:withKeyPath:options:",
                nswindow_noop_id as *const () as usize,
            ),
            ("unbind:", nswindow_noop_id as *const () as usize),
            ("setArrowMidX:", nswindow_noop_id as *const () as usize),
            (
                "convertRect:fromView:",
                nsview_convert_rect as *const () as usize,
            ),
            (
                "convertRect:toView:",
                nsview_convert_rect as *const () as usize,
            ),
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
                "setAccessibilityRole:",
                nsview_noop_arg as *const () as usize,
            ),
            (
                "setAccessibilityLabel:",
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

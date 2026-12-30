//! QuartzCore (`CALayer`, `CATransaction`, `CATransform3D`, `CACurrentMediaTime`)
//! plus extended AppKit classes and notification constants.

use std::collections::HashMap;
use std::ptr;
use std::sync::{Mutex, OnceLock};

use unloved_corefoundation::cfstring_from_str;
use unloved_coregraphics::CGAffineTransform;
use unloved_objc::{register_native_class, Id, ObjcObject, Sel};

#[repr(C)]
#[derive(Clone, Copy)]
struct NsEdgeInsets {
    top: f64,
    left: f64,
    bottom: f64,
    right: f64,
}

fn split_item_vcs() -> &'static Mutex<HashMap<usize, usize>> {
    static MAP: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn split_vc_items() -> &'static Mutex<HashMap<usize, Vec<usize>>> {
    static MAP: OnceLock<Mutex<HashMap<usize, Vec<usize>>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn split_vc_views() -> &'static Mutex<HashMap<usize, usize>> {
    static MAP: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

extern "C" fn split_item_with_vc(cls: Id, _cmd: Sel, vc: Id) -> Id {
    let cls_ptr = if cls.is_null() {
        unsafe { unloved_objc::objc_get_class(c"NSSplitViewItem".as_ptr()) }
    } else {
        cls.cast()
    };
    let item = unloved_objc::objc_alloc_instance(cls_ptr);
    if !item.is_null() && !vc.is_null() {
        let _ = unloved_objc::objc_retain(vc);
        if let Ok(mut m) = split_item_vcs().lock() {
            m.insert(item as usize, vc as usize);
        }
    }
    item
}

extern "C" fn split_item_vc(this: Id, _cmd: Sel) -> Id {
    split_item_vcs()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).copied())
        .unwrap_or(0) as Id
}

extern "C" fn split_vc_add_item(this: Id, _cmd: Sel, item: Id) {
    if item.is_null() {
        return;
    }
    let _ = unloved_objc::objc_retain(item);
    if let Ok(mut m) = split_vc_items().lock() {
        let list = m.entry(this as usize).or_default();
        if !list.contains(&(item as usize)) {
            list.push(item as usize);
        }
    }
    if let Some(root_view) = split_vc_views()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).copied())
    {
        attach_split_item_pane(root_view, item as usize);
    }
}

fn attach_split_item_pane(root_view: usize, item_id: usize) {
    let vc = split_item_vcs()
        .lock()
        .ok()
        .and_then(|m| m.get(&item_id).copied())
        .unwrap_or(0);
    if vc == 0 {
        return;
    }
    let send0: extern "C" fn(Id, Sel) -> Id = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    let pane = send0(vc as Id, unloved_objc::sel_register_name(c"view".as_ptr()));
    if !pane.is_null() {
        stack_add_arranged(root_view as Id, ptr::null(), pane);
    }
}

extern "C" fn split_vc_view(this: Id, _cmd: Sel) -> Id {
    if let Some(existing) = split_vc_views()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).copied())
    {
        return existing as Id;
    }
    let stack_cls = unsafe { unloved_objc::objc_get_class(c"NSStackView".as_ptr()) };
    let root = unloved_objc::objc_alloc_instance(stack_cls);
    if !root.is_null() {
        crate::view_renderer::update_props(root as usize, |p| {
            p.orientation = 0; // horizontal sidebar + detail pane
            p.spacing = 1.0;
        });
        if let Ok(mut m) = split_vc_views().lock() {
            m.insert(this as usize, root as usize);
        }
        let items = split_vc_items()
            .lock()
            .ok()
            .and_then(|m| m.get(&(this as usize)).cloned())
            .unwrap_or_default();
        for item_id in items {
            attach_split_item_pane(root as usize, item_id);
        }
    }
    root
}

extern "C" fn stack_spacing(this: Id, _cmd: Sel) -> f64 {
    crate::view_renderer::get_props(this as usize).spacing
}

extern "C" fn ctrl_set_frame(this: Id, _cmd: Sel, frame: unloved_coregraphics::CGRect) {
    crate::propagate_view_frame(this as usize, frame, true);
}

extern "C" fn ctrl_add_subview_pos(this: Id, _cmd: Sel, subview: Id, _place: isize, _rel: Id) {
    crate::register_subview_link(this as usize, subview as usize);
}

extern "C" fn scroll_set_document_view(this: Id, _cmd: Sel, doc: Id) {
    if !doc.is_null() {
        let _ = unloved_objc::objc_retain(doc);
        crate::register_subview_link(this as usize, doc as usize);
    }
}

#[derive(Clone, Default)]
struct TabViewItemState {
    label: Option<String>,
    view: usize,
}

#[derive(Clone, Default)]
struct TabViewState {
    items: Vec<usize>,
    selected: usize,
}

fn tab_items_map() -> &'static Mutex<HashMap<usize, TabViewItemState>> {
    static MAP: OnceLock<Mutex<HashMap<usize, TabViewItemState>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn tab_views_map() -> &'static Mutex<HashMap<usize, TabViewState>> {
    static MAP: OnceLock<Mutex<HashMap<usize, TabViewState>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn tab_view_sync_active_child(tab_view_id: usize) {
    let active_item = tab_views_map().lock().ok().and_then(|m| {
        let st = m.get(&tab_view_id)?;
        st.items.get(st.selected).copied()
    });
    let child_view = active_item
        .and_then(|item| {
            tab_items_map()
                .lock()
                .ok()
                .and_then(|m| m.get(&item).map(|s| s.view))
        })
        .unwrap_or(0);
    crate::set_single_subview(tab_view_id, child_view);
}

extern "C" fn tab_item_set_label(this: Id, _cmd: Sel, label: Id) {
    let s = cf_str_arg(label);
    if let Ok(mut m) = tab_items_map().lock() {
        m.entry(this as usize).or_default().label = s;
    }
}

extern "C" fn tab_item_label(this: Id, _cmd: Sel) -> Id {
    let s = tab_items_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).and_then(|s| s.label.clone()))
        .unwrap_or_default();
    cfstring_from_str(&s).cast_mut().cast()
}

extern "C" fn tab_item_set_view(this: Id, _cmd: Sel, view: Id) {
    if !view.is_null() {
        let _ = unloved_objc::objc_retain(view);
    }
    if let Ok(mut m) = tab_items_map().lock() {
        m.entry(this as usize).or_default().view = view as usize;
    }
    let owners: Vec<usize> = tab_views_map()
        .lock()
        .ok()
        .map(|m| {
            m.iter()
                .filter(|(_, st)| st.items.get(st.selected).copied() == Some(this as usize))
                .map(|(&tv, _)| tv)
                .collect()
        })
        .unwrap_or_default();
    for tv in owners {
        tab_view_sync_active_child(tv);
    }
}

extern "C" fn tab_item_view(this: Id, _cmd: Sel) -> Id {
    tab_items_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|s| s.view as Id))
        .unwrap_or(ptr::null_mut())
}

extern "C" fn tab_view_add_item(this: Id, _cmd: Sel, item: Id) {
    if item.is_null() {
        return;
    }
    let _ = unloved_objc::objc_retain(item);
    let was_empty = if let Ok(mut m) = tab_views_map().lock() {
        let st = m.entry(this as usize).or_default();
        let empty = st.items.is_empty();
        if !st.items.contains(&(item as usize)) {
            st.items.push(item as usize);
        }
        empty
    } else {
        false
    };
    if was_empty {
        tab_view_sync_active_child(this as usize);
    }
}

extern "C" fn tab_view_select_at_index(this: Id, _cmd: Sel, index: isize) {
    if index < 0 {
        return;
    }
    let idx = index as usize;
    let updated = if let Ok(mut m) = tab_views_map().lock() {
        if let Some(st) = m.get_mut(&(this as usize)) {
            if idx < st.items.len() {
                st.selected = idx;
                true
            } else {
                false
            }
        } else {
            false
        }
    } else {
        false
    };
    if updated {
        tab_view_sync_active_child(this as usize);
    }
}

extern "C" fn tab_view_select_item(this: Id, _cmd: Sel, item: Id) {
    let idx = tab_views_map().lock().ok().and_then(|m| {
        m.get(&(this as usize))?
            .items
            .iter()
            .position(|&x| x == item as usize)
    });
    if let Some(i) = idx {
        tab_view_select_at_index(this, _cmd, i as isize);
    }
}

extern "C" fn tab_view_selected_item(this: Id, _cmd: Sel) -> Id {
    tab_views_map()
        .lock()
        .ok()
        .and_then(|m| {
            let st = m.get(&(this as usize))?;
            st.items.get(st.selected).map(|&p| p as Id)
        })
        .unwrap_or(ptr::null_mut())
}

extern "C" fn tab_view_index_of_item(this: Id, _cmd: Sel, item: Id) -> isize {
    tab_views_map()
        .lock()
        .ok()
        .and_then(|m| {
            m.get(&(this as usize))?
                .items
                .iter()
                .position(|&x| x == item as usize)
        })
        .map(|i| i as isize)
        .unwrap_or(-1)
}

extern "C" fn tab_view_count(this: Id, _cmd: Sel) -> isize {
    tab_views_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|st| st.items.len() as isize))
        .unwrap_or(0)
}

extern "C" fn seg_select_with_tag(this: Id, _cmd: Sel, tag: isize) {
    crate::view_renderer::update_props(this as usize, |p| p.state = tag);
}

extern "C" fn seg_selected_segment(this: Id, _cmd: Sel) -> isize {
    crate::view_renderer::get_props(this as usize).state
}

extern "C" fn seg_set_selected_segment(this: Id, _cmd: Sel, idx: isize) {
    crate::view_renderer::update_props(this as usize, |p| p.state = idx);
}

extern "C" fn popover_set_content_vc(_this: Id, _cmd: Sel, _vc: Id) {}

extern "C" fn objc_init_with_arg(this: Id, _cmd: Sel, _arg: Id) -> Id {
    this
}

extern "C" fn objc_init_with_two_args(this: Id, _cmd: Sel, _a: Id, _b: Sel) -> Id {
    this
}

extern "C" fn bg_scheduler_schedule_with_block(
    _this: Id,
    _cmd: Sel,
    _block: *const std::ffi::c_void,
) {
}

fn font_sizes() -> &'static Mutex<HashMap<usize, f64>> {
    static MAP: OnceLock<Mutex<HashMap<usize, f64>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

extern "C" fn ctrl_set_font(this: Id, _cmd: Sel, font: Id) {
    let pt = font_sizes()
        .lock()
        .ok()
        .and_then(|m| m.get(&(font as usize)).copied())
        .unwrap_or(13.0);
    crate::view_renderer::update_props(this as usize, |p| {
        p.font_size = Some((pt as f32).clamp(9.0, 40.0));
    });
}

extern "C" fn objc_noop_f64_arg(_this: Id, _cmd: Sel, _val: f64) {}

// ---- Real AppKit Control & Layout Property Hooks ----

fn cf_str_arg(id: Id) -> Option<String> {
    if id.is_null() {
        return None;
    }
    unloved_corefoundation::cfstring_to_rust(id.cast())
}

fn cf_array_ids(arr: Id) -> Vec<usize> {
    if arr.is_null() {
        return Vec::new();
    }
    unsafe {
        match unloved_corefoundation::cf_payload_ref(arr.cast()) {
            Some(unloved_corefoundation::CfPayload::Array(v)) => v.clone(),
            _ => Vec::new(),
        }
    }
}

extern "C" fn stack_add_arranged(this: Id, _cmd: Sel, view: Id) {
    if view.is_null() {
        return;
    }
    let _ = unloved_objc::objc_retain(view);
    crate::register_subview_link(this as usize, view as usize);
    crate::view_renderer::update_props(this as usize, |p| {
        if !p.arranged_subviews.contains(&(view as usize)) {
            p.arranged_subviews.push(view as usize);
        }
    });
}

extern "C" fn stack_insert_arranged(this: Id, _cmd: Sel, view: Id, idx: usize) {
    if view.is_null() {
        return;
    }
    let _ = unloved_objc::objc_retain(view);
    crate::register_subview_link(this as usize, view as usize);
    crate::view_renderer::update_props(this as usize, |p| {
        p.arranged_subviews.retain(|&v| v != view as usize);
        let pos = idx.min(p.arranged_subviews.len());
        p.arranged_subviews.insert(pos, view as usize);
    });
}

extern "C" fn stack_remove_arranged(this: Id, _cmd: Sel, view: Id) {
    crate::view_renderer::update_props(this as usize, |p| {
        p.arranged_subviews.retain(|&v| v != view as usize);
    });
}

extern "C" fn stack_arranged_subviews(this: Id, _cmd: Sel) -> Id {
    let list: Vec<*const std::ffi::c_void> = crate::view_renderer::get_props(this as usize)
        .arranged_subviews
        .into_iter()
        .map(|p| p as *const std::ffi::c_void)
        .collect();
    unsafe {
        unloved_corefoundation::cf_array_create(
            ptr::null(),
            list.as_ptr(),
            list.len() as isize,
            ptr::null(),
        )
    }
    .cast_mut()
    .cast()
}

extern "C" fn stack_set_orientation(this: Id, _cmd: Sel, orientation: usize) {
    crate::view_renderer::update_props(this as usize, |p| p.orientation = orientation);
}

extern "C" fn stack_set_spacing(this: Id, _cmd: Sel, spacing: f64) {
    crate::view_renderer::update_props(this as usize, |p| p.spacing = spacing.max(0.0));
}

extern "C" fn stack_set_edge_insets(this: Id, _cmd: Sel, insets: NsEdgeInsets) {
    crate::view_renderer::update_props(this as usize, |p| {
        p.edge_insets = (insets.top, insets.left, insets.bottom, insets.right);
    });
}

extern "C" fn view_edge_insets_real(this: Id, _cmd: Sel) -> NsEdgeInsets {
    let (top, left, bottom, right) = crate::view_renderer::get_props(this as usize).edge_insets;
    NsEdgeInsets {
        top,
        left,
        bottom,
        right,
    }
}

extern "C" fn stack_with_views(cls: Id, _cmd: Sel, views: Id) -> Id {
    let obj = unloved_objc::objc_alloc_instance(cls.cast());
    for v in cf_array_ids(views) {
        stack_add_arranged(obj, ptr::null(), v as Id);
    }
    obj
}

extern "C" fn grid_add_row(this: Id, _cmd: Sel, views: Id) -> Id {
    let row = cf_array_ids(views);
    for &v in &row {
        crate::register_subview_link(this as usize, v);
    }
    crate::view_renderer::update_props(this as usize, |p| p.grid_rows.push(row));
    this
}

extern "C" fn grid_number_of_rows(this: Id, _cmd: Sel) -> usize {
    crate::view_renderer::get_props(this as usize)
        .grid_rows
        .len()
}

extern "C" fn ctrl_set_title(this: Id, _cmd: Sel, title: Id) {
    let s = cf_str_arg(title);
    crate::view_renderer::update_props(this as usize, |p| p.title = s);
}

extern "C" fn ctrl_title(this: Id, _cmd: Sel) -> Id {
    match crate::view_renderer::get_props(this as usize).title {
        Some(s) => cfstring_from_str(&s).cast_mut().cast(),
        None => cfstring_from_str("").cast_mut().cast(),
    }
}

extern "C" fn ctrl_set_string_value(this: Id, _cmd: Sel, val: Id) {
    let s = cf_str_arg(val);
    crate::view_renderer::update_props(this as usize, |p| p.string_value = s);
}

extern "C" fn ctrl_string_value(this: Id, _cmd: Sel) -> Id {
    match crate::view_renderer::get_props(this as usize).string_value {
        Some(s) => cfstring_from_str(&s).cast_mut().cast(),
        None => cfstring_from_str("").cast_mut().cast(),
    }
}

extern "C" fn ctrl_set_target(this: Id, _cmd: Sel, target: Id) {
    crate::view_renderer::update_props(this as usize, |p| p.target = target as usize);
}

extern "C" fn ctrl_set_action(this: Id, _cmd: Sel, action: Sel) {
    crate::view_renderer::update_props(this as usize, |p| p.action = action as usize);
}

extern "C" fn ctrl_set_state(this: Id, _cmd: Sel, state: isize) {
    crate::view_renderer::update_props(this as usize, |p| p.state = state);
}

extern "C" fn ctrl_state(this: Id, _cmd: Sel) -> isize {
    crate::view_renderer::get_props(this as usize).state
}

extern "C" fn ctrl_set_tag(this: Id, _cmd: Sel, tag: isize) {
    crate::view_renderer::update_props(this as usize, |p| p.tag = tag);
}

extern "C" fn ctrl_tag(this: Id, _cmd: Sel) -> isize {
    crate::view_renderer::get_props(this as usize).tag
}

extern "C" fn ctrl_set_enabled(this: Id, _cmd: Sel, enabled: bool) {
    crate::view_renderer::update_props(this as usize, |p| p.disabled = !enabled);
}

extern "C" fn ctrl_is_enabled(this: Id, _cmd: Sel) -> bool {
    !crate::view_renderer::get_props(this as usize).disabled
}

extern "C" fn ctrl_set_alignment(this: Id, _cmd: Sel, align: usize) {
    crate::view_renderer::update_props(this as usize, |p| p.alignment = align);
}

extern "C" fn ctrl_set_text_color(this: Id, _cmd: Sel, color: Id) {
    let rgba = crate::lookup_color_rgba(color as usize);
    crate::view_renderer::update_props(this as usize, |p| p.text_color = rgba);
}

extern "C" fn ctrl_set_bg_color(this: Id, _cmd: Sel, color: Id) {
    let rgba = crate::lookup_color_rgba(color as usize);
    crate::view_renderer::update_props(this as usize, |p| p.bg_color = rgba);
}

extern "C" fn ctrl_set_hidden(this: Id, _cmd: Sel, hidden: bool) {
    crate::view_renderer::update_props(this as usize, |p| p.hidden = hidden);
}

extern "C" fn layer_set_bg_color(this: Id, _cmd: Sel, color: Id) {
    let rgba = crate::lookup_color_rgba(color as usize);
    crate::view_renderer::update_layer_props(this as usize, |p| p.bg_color = rgba);
}

extern "C" fn layer_set_corner_radius(this: Id, _cmd: Sel, radius: f64) {
    crate::view_renderer::update_layer_props(this as usize, |p| p.corner_radius = radius.max(0.0));
}

extern "C" fn button_with_title_target_action(
    cls: Id,
    _cmd: Sel,
    title: Id,
    target: Id,
    action: Sel,
) -> Id {
    let obj = unloved_objc::objc_alloc_instance(cls.cast());
    let s = cf_str_arg(title);
    crate::view_renderer::update_props(obj as usize, |p| {
        p.title = s;
        p.target = target as usize;
        p.action = action as usize;
    });
    obj
}

extern "C" fn text_field_label_with_string(cls: Id, _cmd: Sel, s: Id) -> Id {
    let obj = unloved_objc::objc_alloc_instance(cls.cast());
    let val = cf_str_arg(s);
    crate::view_renderer::update_props(obj as usize, |p| {
        p.string_value = val;
    });
    obj
}

extern "C" fn text_field_wrapping_label_with_string(cls: Id, _cmd: Sel, s: Id) -> Id {
    let obj = unloved_objc::objc_alloc_instance(cls.cast());
    let val = cf_str_arg(s);
    crate::view_renderer::update_props(obj as usize, |p| {
        p.string_value = val;
        p.wrapping = true;
    });
    obj
}

extern "C" fn segmented_with_labels(
    cls: Id,
    _cmd: Sel,
    labels: Id,
    _mode: usize,
    target: Id,
    action: Sel,
) -> Id {
    let obj = unloved_objc::objc_alloc_instance(cls.cast());
    let strs: Vec<String> = cf_array_ids(labels)
        .into_iter()
        .filter_map(|p| cf_str_arg(p as Id))
        .collect();
    crate::view_renderer::update_props(obj as usize, |p| {
        p.labels = strs;
        p.target = target as usize;
        p.action = action as usize;
    });
    obj
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CATransform3D {
    pub m11: f64,
    pub m12: f64,
    pub m13: f64,
    pub m14: f64,
    pub m21: f64,
    pub m22: f64,
    pub m23: f64,
    pub m24: f64,
    pub m31: f64,
    pub m32: f64,
    pub m33: f64,
    pub m34: f64,
    pub m41: f64,
    pub m42: f64,
    pub m43: f64,
    pub m44: f64,
}

pub static CA_TRANSFORM3D_IDENTITY: CATransform3D = CATransform3D {
    m11: 1.0,
    m12: 0.0,
    m13: 0.0,
    m14: 0.0,
    m21: 0.0,
    m22: 1.0,
    m23: 0.0,
    m24: 0.0,
    m31: 0.0,
    m32: 0.0,
    m33: 1.0,
    m34: 0.0,
    m41: 0.0,
    m42: 0.0,
    m43: 0.0,
    m44: 1.0,
};

pub extern "C" fn ca_current_media_time() -> f64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: Valid stack `timespec`.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &raw mut ts) };
    ts.tv_sec as f64 + (ts.tv_nsec as f64 / 1_000_000_000.0)
}

pub extern "C" fn ca_transform3d_make_translation(tx: f64, ty: f64, tz: f64) -> CATransform3D {
    let mut t = CA_TRANSFORM3D_IDENTITY;
    t.m41 = tx;
    t.m42 = ty;
    t.m43 = tz;
    t
}

pub extern "C" fn ca_transform3d_get_affine(t: CATransform3D) -> CGAffineTransform {
    CGAffineTransform {
        a: t.m11,
        b: t.m12,
        c: t.m21,
        d: t.m22,
        tx: t.m41,
        ty: t.m42,
    }
}

pub extern "C" fn ca_transform3d_concat(a: CATransform3D, b: CATransform3D) -> CATransform3D {
    CATransform3D {
        m11: a.m11 * b.m11 + a.m12 * b.m21 + a.m13 * b.m31 + a.m14 * b.m41,
        m12: a.m11 * b.m12 + a.m12 * b.m22 + a.m13 * b.m32 + a.m14 * b.m42,
        m13: a.m11 * b.m13 + a.m12 * b.m23 + a.m13 * b.m33 + a.m14 * b.m43,
        m14: a.m11 * b.m14 + a.m12 * b.m24 + a.m13 * b.m34 + a.m14 * b.m44,
        m21: a.m21 * b.m11 + a.m22 * b.m21 + a.m23 * b.m31 + a.m24 * b.m41,
        m22: a.m21 * b.m12 + a.m22 * b.m22 + a.m23 * b.m32 + a.m24 * b.m42,
        m23: a.m21 * b.m13 + a.m22 * b.m23 + a.m23 * b.m33 + a.m24 * b.m43,
        m24: a.m21 * b.m14 + a.m22 * b.m24 + a.m23 * b.m34 + a.m24 * b.m44,
        m31: a.m31 * b.m11 + a.m32 * b.m21 + a.m33 * b.m31 + a.m34 * b.m41,
        m32: a.m31 * b.m12 + a.m32 * b.m22 + a.m33 * b.m32 + a.m34 * b.m42,
        m33: a.m31 * b.m13 + a.m32 * b.m23 + a.m33 * b.m33 + a.m34 * b.m43,
        m34: a.m31 * b.m14 + a.m32 * b.m24 + a.m33 * b.m34 + a.m34 * b.m44,
        m41: a.m41 * b.m11 + a.m42 * b.m21 + a.m43 * b.m31 + a.m44 * b.m41,
        m42: a.m41 * b.m12 + a.m42 * b.m22 + a.m43 * b.m32 + a.m44 * b.m42,
        m43: a.m41 * b.m13 + a.m42 * b.m23 + a.m43 * b.m33 + a.m44 * b.m43,
        m44: a.m41 * b.m14 + a.m42 * b.m24 + a.m43 * b.m34 + a.m44 * b.m44,
    }
}

static APPKIT_STRING_CONSTANTS: OnceLock<HashMap<&'static str, usize>> = OnceLock::new();

const STRING_SYMBOLS: &[&str] = &[
    "NSApplicationDidBecomeActiveNotification",
    "NSApplicationDidChangeOcclusionStateNotification",
    "NSApplicationDidChangeScreenParametersNotification",
    "NSApplicationDidFinishLaunchingNotification",
    "NSApplicationDidHideNotification",
    "NSApplicationDidResignActiveNotification",
    "NSApplicationDidUnhideNotification",
    "NSApplicationWillBecomeActiveNotification",
    "NSApplicationWillFinishLaunchingNotification",
    "NSApplicationWillHideNotification",
    "NSApplicationWillResignActiveNotification",
    "NSApplicationWillTerminateNotification",
    "NSApplicationWillUnhideNotification",
    "NSWindowDidChangeScreenNotification",
    "NSAppearanceNameVibrantDark",
    "NSAppearanceNameVibrantLight",
    "NSPasteboardTypeString",
    "NSPasteboardTypeFileURL",
    "NSPasteboardTypeURL",
    "NSPasteboardURLReadingFileURLsOnlyKey",
    "NSTextContentTypeOneTimeCode",
    "NSTextContentTypePassword",
    "NSTextContentTypeUsername",
    "kCAAlignmentCenter",
    "kCALineCapButt",
    "kCALineCapRound",
    "kCATruncationEnd",
    "NSAccessibilityAnnouncementKey",
    "NSAccessibilityAnnouncementRequestedNotification",
    "NSAccessibilityButtonRole",
    "NSAccessibilityCheckBoxRole",
    "NSAccessibilityColorWellRole",
    "NSAccessibilityColumnRole",
    "NSAccessibilityComboBoxRole",
    "NSAccessibilityCreatedNotification",
    "NSAccessibilityDecrementAction",
    "NSAccessibilityFocusedUIElementChangedNotification",
    "NSAccessibilityGroupRole",
    "NSAccessibilityImageRole",
    "NSAccessibilityIncrementAction",
    "NSAccessibilityIncrementorRole",
    "NSAccessibilityLayoutChangedNotification",
    "NSAccessibilityLevelIndicatorRole",
    "NSAccessibilityLinkRole",
    "NSAccessibilityListRole",
    "NSAccessibilityMenuBarRole",
    "NSAccessibilityMenuItemRole",
    "NSAccessibilityMenuRole",
    "NSAccessibilityModalRole",
    "NSAccessibilityOutlineRole",
    "NSAccessibilityOutlineRowSubrole",
    "NSAccessibilityPopUpButtonRole",
    "NSAccessibilityPressAction",
    "NSAccessibilityPriorityKey",
    "NSAccessibilityProgressIndicatorRole",
    "NSAccessibilityRadioButtonRole",
    "NSAccessibilityRadioGroupRole",
    "NSAccessibilityRowCollapsedNotification",
    "NSAccessibilityRowCountChangedNotification",
    "NSAccessibilityRowExpandedNotification",
    "NSAccessibilityRowRole",
    "NSAccessibilityScrollAreaRole",
    "NSAccessibilityScrollBarRole",
    "NSAccessibilitySecureTextFieldSubrole",
    "NSAccessibilitySelectedChildrenChangedNotification",
    "NSAccessibilitySelectedRowsChangedNotification",
    "NSAccessibilitySelectedTextChangedNotification",
    "NSAccessibilityShowMenuAction",
    "NSAccessibilitySliderRole",
    "NSAccessibilitySplitterRole",
    "NSAccessibilityStaticTextRole",
    "NSAccessibilityTabGroupRole",
    "NSAccessibilityTableRole",
    "NSAccessibilityTextAreaRole",
    "NSAccessibilityTextFieldRole",
    "NSAccessibilityTitleChangedNotification",
    "NSAccessibilityToolbarRole",
    "NSAccessibilityUIElementDestroyedNotification",
    "NSAccessibilityUnignoredChildren",
    "NSAccessibilityUnknownRole",
    "NSAccessibilityValueChangedNotification",
    "NSAccessibilityValueIndicatorRole",
];

fn appkit_constants() -> &'static HashMap<&'static str, usize> {
    APPKIT_STRING_CONSTANTS.get_or_init(|| {
        let mut map = HashMap::with_capacity(STRING_SYMBOLS.len());
        for &name in STRING_SYMBOLS {
            let cf = cfstring_from_str(name) as usize;
            let slot = Box::into_raw(Box::new(cf)) as usize;
            map.insert(name, slot);
        }
        map
    })
}

extern "C" fn objc_noop_void(_this: Id, _cmd: Sel) {}
extern "C" fn objc_noop_id(_this: Id, _cmd: Sel) -> Id {
    ptr::null_mut()
}

fn vc_views() -> &'static Mutex<HashMap<usize, usize>> {
    static MAP: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

extern "C" fn nsvc_init(this: Id, _cmd: Sel) -> Id {
    let sel = unloved_objc::sel_register_name(c"initWithNibName:bundle:".as_ptr());
    let send: extern "C" fn(Id, Sel, Id, Id) -> Id = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    let res = send(this, sel, ptr::null_mut(), ptr::null_mut());
    if res.is_null() {
        this
    } else {
        res
    }
}

extern "C" fn nsvc_init_with_nib(this: Id, _cmd: Sel, _nib: Id, _bundle: Id) -> Id {
    this
}

extern "C" fn nsvc_load_view(this: Id, _cmd: Sel) {
    let key = this as usize;
    if vc_views().lock().ok().map(|m| m.contains_key(&key)).unwrap_or(false) {
        return;
    }
    let view_cls = unsafe { unloved_objc::objc_get_class(c"NSView".as_ptr()) };
    if view_cls.is_null() {
        return;
    }
    let v = unloved_objc::objc_alloc_instance(view_cls);
    if let Ok(mut m) = vc_views().lock() {
        m.insert(key, v as usize);
    }
}

extern "C" fn nsvc_view(this: Id, _cmd: Sel) -> Id {
    let key = this as usize;
    if let Some(v) = vc_views().lock().ok().and_then(|m| m.get(&key).copied()) {
        return v as Id;
    }
    let load_sel = unloved_objc::sel_register_name(c"loadView".as_ptr());
    let send0: extern "C" fn(Id, Sel) = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    send0(this, load_sel);
    if let Some(v) = vc_views().lock().ok().and_then(|m| m.get(&key).copied()) {
        return v as Id;
    }
    let view_cls = unsafe { unloved_objc::objc_get_class(c"NSView".as_ptr()) };
    if view_cls.is_null() {
        return ptr::null_mut();
    }
    let v = unloved_objc::objc_alloc_instance(view_cls);
    if let Ok(mut m) = vc_views().lock() {
        m.insert(key, v as usize);
    }
    v
}

extern "C" fn nsvc_set_view(this: Id, _cmd: Sel, view: Id) {
    if !view.is_null() {
        let _ = unloved_objc::objc_retain(view);
    }
    let prev = if let Ok(mut m) = vc_views().lock() {
        m.insert(this as usize, view as usize)
    } else {
        None
    };
    if let Some(old) = prev {
        if old != 0 && old != view as usize {
            unloved_objc::objc_release(old as Id);
        }
    }
}

extern "C" fn nstracking_area_init(
    this: Id,
    _cmd: Sel,
    _rect: unloved_coregraphics::CGRect,
    _opts: usize,
    _owner: Id,
    _user_info: Id,
) -> Id {
    this
}

pub extern "C" fn appkit_nsbeep() {}

pub extern "C" fn appkit_accessibility_post_notification(_element: Id, _notification: Id) {}
pub extern "C" fn appkit_accessibility_post_notification_user_info(
    _element: Id,
    _notification: Id,
    _info: Id,
) {
}
pub extern "C" fn appkit_accessibility_role_description(role: Id, _subrole: Id) -> Id {
    role
}
pub extern "C" fn appkit_accessibility_unignored_ancestor(element: Id) -> Id {
    element
}

extern "C" fn nsvc_is_view_loaded(this: Id, _cmd: Sel) -> bool {
    vc_views().lock().ok().map(|m| m.contains_key(&(this as usize))).unwrap_or(false)
}

#[derive(Clone, Debug)]
pub struct EventState {
    pub event_type: usize,
    pub location_in_window: unloved_coregraphics::CGPoint,
    pub window: usize,
    pub window_number: isize,
    pub timestamp: f64,
    pub modifier_flags: u64,
    pub button_number: isize,
    pub click_count: isize,
    pub scrolling_delta_x: f64,
    pub scrolling_delta_y: f64,
    pub has_precise_scrolling_deltas: bool,
    pub key_code: u16,
    pub characters: String,
    pub characters_ignoring_modifiers: String,
    pub is_a_repeat: bool,
}

impl Default for EventState {
    fn default() -> Self {
        Self {
            event_type: 0,
            location_in_window: unloved_coregraphics::CGPoint { x: 0.0, y: 0.0 },
            window: 0,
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
        }
    }
}

fn event_store() -> &'static Mutex<HashMap<usize, EventState>> {
    static EVENTS: OnceLock<Mutex<HashMap<usize, EventState>>> = OnceLock::new();
    EVENTS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn mouse_loc_store() -> &'static Mutex<(f64, f64)> {
    static LOC: OnceLock<Mutex<(f64, f64)>> = OnceLock::new();
    LOC.get_or_init(|| Mutex::new((0.0, 0.0)))
}

/// Updates the screen-space cursor position reported by `[NSEvent mouseLocation]`.
pub fn set_mouse_location(x: f64, y: f64) {
    if let Ok(mut loc) = mouse_loc_store().lock() {
        *loc = (x, y);
    }
}

/// Allocates a real `NSEvent` instance populated with `state`.
pub fn create_nsevent(state: EventState) -> Id {
    let cls = unsafe { unloved_objc::objc_get_class(c"NSEvent".as_ptr()) };
    if cls.is_null() {
        return ptr::null_mut();
    }
    let obj = unloved_objc::objc_alloc_instance(cls);
    if !obj.is_null() {
        if let Ok(mut st) = event_store().lock() {
            st.insert(obj as usize, state);
        }
    }
    obj
}

extern "C" fn nsevent_mouse_location(_cls: Id, _cmd: Sel) -> unloved_coregraphics::CGPoint {
    let (x, y) = mouse_loc_store().lock().map(|l| *l).unwrap_or((0.0, 0.0));
    unloved_coregraphics::CGPoint { x, y }
}

extern "C" fn nsevent_type(this: Id, _cmd: Sel) -> usize {
    event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.event_type))
        .unwrap_or(0)
}

extern "C" fn nsevent_location_in_window(this: Id, _cmd: Sel) -> unloved_coregraphics::CGPoint {
    event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.location_in_window))
        .unwrap_or(unloved_coregraphics::CGPoint { x: 0.0, y: 0.0 })
}

extern "C" fn nsevent_window(this: Id, _cmd: Sel) -> Id {
    event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.window as Id))
        .unwrap_or(ptr::null_mut())
}

extern "C" fn nsevent_window_number(this: Id, _cmd: Sel) -> isize {
    event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.window_number))
        .unwrap_or(1)
}

extern "C" fn nsevent_timestamp(this: Id, _cmd: Sel) -> f64 {
    match event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.timestamp))
    {
        Some(ts) => ts,
        None => ca_current_media_time(),
    }
}

extern "C" fn nsevent_modifier_flags(this: Id, _cmd: Sel) -> u64 {
    event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.modifier_flags))
        .unwrap_or(0)
}

extern "C" fn nsevent_button_number(this: Id, _cmd: Sel) -> isize {
    event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.button_number))
        .unwrap_or(0)
}

extern "C" fn nsevent_click_count(this: Id, _cmd: Sel) -> isize {
    event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.click_count))
        .unwrap_or(1)
}

extern "C" fn nsevent_scrolling_delta_x(this: Id, _cmd: Sel) -> f64 {
    event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.scrolling_delta_x))
        .unwrap_or(0.0)
}

extern "C" fn nsevent_scrolling_delta_y(this: Id, _cmd: Sel) -> f64 {
    event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.scrolling_delta_y))
        .unwrap_or(0.0)
}

extern "C" fn nsevent_has_precise_scroll(this: Id, _cmd: Sel) -> bool {
    event_store()
        .lock()
        .ok()
        .and_then(|st| {
            st.get(&(this as usize))
                .map(|e| e.has_precise_scrolling_deltas)
        })
        .unwrap_or(false)
}

extern "C" fn nsevent_key_code(this: Id, _cmd: Sel) -> u16 {
    event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.key_code))
        .unwrap_or(0)
}

extern "C" fn nsevent_characters(this: Id, _cmd: Sel) -> Id {
    let s = event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.characters.clone()))
        .unwrap_or_default();
    cfstring_from_str(&s).cast_mut().cast()
}

extern "C" fn nsevent_characters_no_mods(this: Id, _cmd: Sel) -> Id {
    let s = event_store()
        .lock()
        .ok()
        .and_then(|st| {
            st.get(&(this as usize))
                .map(|e| e.characters_ignoring_modifiers.clone())
        })
        .unwrap_or_default();
    cfstring_from_str(&s).cast_mut().cast()
}

extern "C" fn nsevent_is_repeat(this: Id, _cmd: Sel) -> bool {
    event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.is_a_repeat))
        .unwrap_or(false)
}

extern "C" fn nsevent_zero_usize(_this: Id, _cmd: Sel) -> usize {
    0
}

extern "C" fn nsevent_zero_f64(_this: Id, _cmd: Sel) -> f64 {
    0.0
}

extern "C" fn nsevent_add_local_monitor(_cls: Id, _cmd: Sel, _mask: u64, _handler: Id) -> Id {
    ptr::null_mut()
}

extern "C" fn nsevent_enter_exit_event(
    _cls: Id,
    _cmd: Sel,
    event_type: usize,
    location: unloved_coregraphics::CGPoint,
    modifier_flags: u64,
    timestamp: f64,
    window_number: isize,
    _context: Id,
    _event_number: isize,
    _tracking_number: isize,
    _user_data: *mut std::ffi::c_void,
) -> Id {
    create_nsevent(EventState {
        event_type,
        location_in_window: location,
        modifier_flags,
        timestamp,
        window_number,
        ..EventState::default()
    })
}

extern "C" fn objc_singleton(cls: Id, _cmd: Sel) -> Id {
    unloved_objc::objc_alloc_instance(cls.cast())
}

extern "C" fn objc_ret_false(_this: Id, _cmd: Sel) -> bool {
    false
}

extern "C" fn objc_alloc_init_self(cls: Id, _cmd: Sel) -> Id {
    unloved_objc::objc_alloc_instance(cls.cast())
}

extern "C" fn nsrunningapp_localized_name(_this: Id, _cmd: Sel) -> Id {
    let main_bundle = unloved_corefoundation::cf_bundle_get_main_bundle();
    let sel = unloved_objc::sel_register_name(c"objectForInfoDictionaryKey:".as_ptr());
    let key = cfstring_from_str("CFBundleName").cast_mut().cast();
    let send1: extern "C" fn(Id, Sel, Id) -> Id = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    let name = send1(main_bundle.cast_mut().cast(), sel, key);
    if !name.is_null() {
        return name;
    }
    cfstring_from_str("Application").cast_mut().cast()
}

extern "C" fn nsfilepromisereceiver_readable_dragged_types(_cls: Id, _cmd: Sel) -> Id {
    let types = [
        cfstring_from_str("NSFilenamesPboardType"),
        cfstring_from_str("public.file-url"),
        cfstring_from_str("com.apple.pasteboard.promised-file-url"),
    ];
    let ptrs: Vec<*const std::ffi::c_void> = types.to_vec();
    unsafe {
        unloved_corefoundation::cf_array_create(
            ptr::null(),
            ptrs.as_ptr(),
            ptrs.len() as isize,
            ptr::null(),
        )
    }
    .cast_mut()
    .cast()
}

static CALAYER_CONTENTS: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<usize, usize>>,
> = std::sync::OnceLock::new();

static CALAYER_CONTENTS_SCALE: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<usize, f64>>,
> = std::sync::OnceLock::new();

extern "C" fn calayer_set_contents_scale(this: Id, _cmd: Sel, scale: f64) {
    let val = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    if let Ok(mut m) = CALAYER_CONTENTS_SCALE
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
        .lock()
    {
        m.insert(this as usize, val);
    }
}

extern "C" fn calayer_get_contents_scale(this: Id, _cmd: Sel) -> f64 {
    CALAYER_CONTENTS_SCALE
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).copied())
        .unwrap_or(1.0)
}

extern "C" fn calayer_class_layer(cls: Id, _cmd: Sel) -> Id {
    unloved_objc::objc_alloc_instance(cls.cast())
}

extern "C" fn calayer_set_contents(this: Id, _cmd: Sel, contents: Id) {
    let addr = contents as usize;
    if let Ok(mut m) = CALAYER_CONTENTS
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
        .lock()
    {
        m.insert(this as usize, addr);
    }
    // Flutter assigns an IOSurfaceRef to `CALayer.contents`; publish its pixels.
    if addr != 0 {
        unloved_metal::publish_iosurface(addr);
    }
}

extern "C" fn calayer_get_contents(this: Id, _cmd: Sel) -> Id {
    CALAYER_CONTENTS
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).copied())
        .unwrap_or(0) as Id
}

extern "C" fn nsworkspace_notif_center(_this: Id, _cmd: Sel) -> Id {
    let cls = unsafe { unloved_objc::objc_get_class(c"NSNotificationCenter".as_ptr()) };
    if cls.is_null() {
        return ptr::null_mut();
    }
    let sel = unloved_objc::sel_register_name(c"defaultCenter".as_ptr());
    unsafe {
        let f: extern "C" fn(Id, Sel) -> Id = std::mem::transmute(
            unloved_objc::runtime::unloved_objc_resolve_imp(cls.cast(), sel),
        );
        if (f as usize) == 0 {
            ptr::null_mut()
        } else {
            f(cls.cast(), sel)
        }
    }
}

#[derive(Clone)]
pub struct StatusItemState {
    pub item: usize,
    pub button: usize,
    pub menu: usize,
    pub visible: bool,
    pub length: f64,
}

fn status_items() -> &'static Mutex<Vec<StatusItemState>> {
    static ITEMS: OnceLock<Mutex<Vec<StatusItemState>>> = OnceLock::new();
    ITEMS.get_or_init(|| Mutex::new(Vec::new()))
}

/// Returns a snapshot of all live `NSStatusItem` entries created via `NSStatusBar`.
#[must_use]
pub fn status_bar_items() -> Vec<StatusItemState> {
    status_items().lock().map(|v| v.clone()).unwrap_or_default()
}

pub fn register_quartzcore_and_extended_appkit() {
    let _ = appkit_constants();
    let obj_sz = std::mem::size_of::<ObjcObject>();

    register_native_class(
        "NSWorkspace",
        Some("NSObject"),
        obj_sz,
        &[
            ("openURL:", objc_ret_false as *const () as usize),
            ("openFile:", objc_ret_false as *const () as usize),
            (
                "URLForApplicationWithBundleIdentifier:",
                objc_noop_id as *const () as usize,
            ),
            (
                "notificationCenter",
                nsworkspace_notif_center as *const () as usize,
            ),
            (
                "accessibilityDisplayShouldReduceMotion",
                objc_ret_false as *const () as usize,
            ),
        ],
        &[("sharedWorkspace", objc_singleton as *const () as usize)],
    );
    register_native_class(
        "SKPaymentQueue",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "addTransactionObserver:",
                objc_noop_void as *const () as usize,
            ),
            (
                "removeTransactionObserver:",
                objc_noop_void as *const () as usize,
            ),
        ],
        &[
            ("defaultQueue", objc_singleton as *const () as usize),
            ("canMakePayments", objc_ret_false as *const () as usize),
        ],
    );
    register_native_class(
        "NSAppleEventManager",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "setEventHandler:andSelector:forEventClass:andEventID:",
                objc_noop_void as *const () as usize,
            ),
            (
                "removeEventHandlerForEventClass:andEventID:",
                objc_noop_void as *const () as usize,
            ),
            ("currentAppleEvent", objc_noop_id as *const () as usize),
        ],
        &[(
            "sharedAppleEventManager",
            objc_singleton as *const () as usize,
        )],
    );
    register_native_class(
        "CWWiFiClient",
        Some("NSObject"),
        obj_sz,
        &[("interface", objc_noop_id as *const () as usize)],
        &[("sharedWiFiClient", objc_singleton as *const () as usize)],
    );

    register_native_class(
        "NSViewController",
        Some("NSObject"),
        obj_sz,
        &[
            ("init", nsvc_init as *const () as usize),
            (
                "initWithNibName:bundle:",
                nsvc_init_with_nib as *const () as usize,
            ),
            ("loadView", nsvc_load_view as *const () as usize),
            ("viewDidLoad", objc_noop_void as *const () as usize),
            ("viewWillAppear", objc_noop_void as *const () as usize),
            ("viewDidAppear", objc_noop_void as *const () as usize),
            ("view", nsvc_view as *const () as usize),
            ("isViewLoaded", nsvc_is_view_loaded as *const () as usize),
            ("setView:", nsvc_set_view as *const () as usize),
            ("description", objc_noop_id as *const () as usize),
        ],
        &[],
    );

    register_native_class(
        "NSEvent",
        Some("NSObject"),
        obj_sz,
        &[
            ("description", objc_noop_id as *const () as usize),
            ("type", nsevent_type as *const () as usize),
            (
                "locationInWindow",
                nsevent_location_in_window as *const () as usize,
            ),
            ("window", nsevent_window as *const () as usize),
            ("windowNumber", nsevent_window_number as *const () as usize),
            ("timestamp", nsevent_timestamp as *const () as usize),
            (
                "modifierFlags",
                nsevent_modifier_flags as *const () as usize,
            ),
            ("buttonNumber", nsevent_button_number as *const () as usize),
            ("clickCount", nsevent_click_count as *const () as usize),
            (
                "scrollingDeltaX",
                nsevent_scrolling_delta_x as *const () as usize,
            ),
            (
                "scrollingDeltaY",
                nsevent_scrolling_delta_y as *const () as usize,
            ),
            ("deltaX", nsevent_scrolling_delta_x as *const () as usize),
            ("deltaY", nsevent_scrolling_delta_y as *const () as usize),
            (
                "hasPreciseScrollingDeltas",
                nsevent_has_precise_scroll as *const () as usize,
            ),
            ("keyCode", nsevent_key_code as *const () as usize),
            ("characters", nsevent_characters as *const () as usize),
            (
                "charactersIgnoringModifiers",
                nsevent_characters_no_mods as *const () as usize,
            ),
            ("isARepeat", nsevent_is_repeat as *const () as usize),
            ("phase", nsevent_zero_usize as *const () as usize),
            ("momentumPhase", nsevent_zero_usize as *const () as usize),
            ("magnification", nsevent_zero_f64 as *const () as usize),
            ("pressure", nsevent_zero_f64 as *const () as usize),
            ("eventNumber", nsevent_zero_usize as *const () as usize),
            ("subtype", nsevent_zero_usize as *const () as usize),
            (
                "isDirectionInvertedFromDevice",
                objc_ret_false as *const () as usize,
            ),
        ],
        &[
            (
                "addLocalMonitorForEventsMatchingMask:handler:",
                nsevent_add_local_monitor as *const () as usize,
            ),
            (
                "enterExitEventWithType:location:modifierFlags:timestamp:windowNumber:context:eventNumber:trackingNumber:userData:",
                nsevent_enter_exit_event as *const () as usize,
            ),
            (
                "mouseLocation",
                nsevent_mouse_location as *const () as usize,
            ),
        ],
    );

    register_native_class(
        "NSRunningApplication",
        Some("NSObject"),
        obj_sz,
        &[
            ("description", objc_noop_id as *const () as usize),
            (
                "localizedName",
                nsrunningapp_localized_name as *const () as usize,
            ),
        ],
        &[("currentApplication", objc_singleton as *const () as usize)],
    );

    register_native_class(
        "NSFilePromiseReceiver",
        Some("NSObject"),
        obj_sz,
        &[("description", objc_noop_id as *const () as usize)],
        &[(
            "readableDraggedTypes",
            nsfilepromisereceiver_readable_dragged_types as *const () as usize,
        )],
    );

    register_native_class(
        "NSTrackingArea",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "initWithRect:options:owner:userInfo:",
                nstracking_area_init as *const () as usize,
            ),
            ("description", objc_noop_id as *const () as usize),
        ],
        &[],
    );

    register_native_class(
        "CALayer",
        Some("NSObject"),
        obj_sz,
        &[
            ("setContents:", calayer_set_contents as *const () as usize),
            ("contents", calayer_get_contents as *const () as usize),
            ("addSublayer:", objc_noop_void as *const () as usize),
            ("setSublayers:", objc_noop_void as *const () as usize),
            ("removeFromSuperlayer", objc_noop_void as *const () as usize),
            ("setFrame:", objc_noop_void as *const () as usize),
            ("setBounds:", objc_noop_void as *const () as usize),
            (
                "setCornerRadius:",
                layer_set_corner_radius as *const () as usize,
            ),
            ("setCornerCurve:", objc_noop_void as *const () as usize),
            ("setMasksToBounds:", ns_noop_bool_arg as *const () as usize),
            (
                "setContentsScale:",
                calayer_set_contents_scale as *const () as usize,
            ),
            (
                "contentsScale",
                calayer_get_contents_scale as *const () as usize,
            ),
            ("setZPosition:", objc_noop_void as *const () as usize),
            (
                "setBackgroundColor:",
                layer_set_bg_color as *const () as usize,
            ),
            ("setNeedsDisplay:", objc_noop_void as *const () as usize),
            ("setOpacity:", objc_noop_void as *const () as usize),
            ("setHidden:", objc_noop_void as *const () as usize),
            ("setAnchorPoint:", objc_noop_void as *const () as usize),
            ("setPosition:", objc_noop_void as *const () as usize),
            ("setBorderWidth:", objc_noop_void as *const () as usize),
            ("setBorderColor:", objc_noop_void as *const () as usize),
            ("description", objc_noop_id as *const () as usize),
        ],
        &[("layer", calayer_class_layer as *const () as usize)],
    );

    extern "C" fn nsfont_system_font(cls: Id, _cmd: Sel, size: f64) -> Id {
        let cls_ptr = if cls.is_null() {
            unsafe { unloved_objc::objc_get_class(c"NSFont".as_ptr()) }
        } else {
            cls.cast()
        };
        let obj = unloved_objc::objc_alloc_instance(cls_ptr);
        if !obj.is_null() && size > 0.0 {
            if let Ok(mut m) = font_sizes().lock() {
                m.insert(obj as usize, size);
            }
        }
        obj
    }

    extern "C" fn nsfont_system_font_weight(cls: Id, cmd: Sel, size: f64, _weight: f64) -> Id {
        nsfont_system_font(cls, cmd, size)
    }

    extern "C" fn nsfont_with_name_size(cls: Id, cmd: Sel, _name: Id, size: f64) -> Id {
        nsfont_system_font(cls, cmd, size)
    }

    extern "C" fn nsfont_family_name(_this: Id, _cmd: Sel) -> Id {
        unloved_corefoundation::cfstring_from_str(".AppleSystemUIFont")
            .cast_mut()
            .cast()
    }

    extern "C" fn nsfont_font_name(_this: Id, _cmd: Sel) -> Id {
        unloved_corefoundation::cfstring_from_str(".SFNS-Regular")
            .cast_mut()
            .cast()
    }

    extern "C" fn nsfont_point_size(this: Id, _cmd: Sel) -> f64 {
        font_sizes()
            .lock()
            .ok()
            .and_then(|m| m.get(&(this as usize)).copied())
            .unwrap_or(13.0)
    }

    extern "C" fn nsfont_ascender(_this: Id, _cmd: Sel) -> f64 {
        11.0
    }

    extern "C" fn nsfont_descender(_this: Id, _cmd: Sel) -> f64 {
        -3.0
    }

    extern "C" fn nsfont_leading(_this: Id, _cmd: Sel) -> f64 {
        2.0
    }

    extern "C" fn nstextview_init_with_frame(
        this: Id,
        _cmd: Sel,
        _frame: unloved_coregraphics::CGRect,
    ) -> Id {
        this
    }

    extern "C" fn nstextinput_init_with_client(this: Id, _cmd: Sel, _client: Id) -> Id {
        this
    }

    extern "C" fn ns_noop_bool_arg(_this: Id, _cmd: Sel, _val: bool) {}

    register_native_class(
        "NSFont",
        Some("NSObject"),
        obj_sz,
        &[
            ("familyName", nsfont_family_name as *const () as usize),
            ("fontName", nsfont_font_name as *const () as usize),
            ("displayName", nsfont_family_name as *const () as usize),
            ("pointSize", nsfont_point_size as *const () as usize),
            ("ascender", nsfont_ascender as *const () as usize),
            ("descender", nsfont_descender as *const () as usize),
            ("leading", nsfont_leading as *const () as usize),
            ("capHeight", nsfont_ascender as *const () as usize),
            ("xHeight", nsfont_ascender as *const () as usize),
            ("description", nsfont_font_name as *const () as usize),
        ],
        &[
            (
                "systemFontOfSize:",
                nsfont_system_font as *const () as usize,
            ),
            (
                "systemFontOfSize:weight:",
                nsfont_system_font_weight as *const () as usize,
            ),
            (
                "boldSystemFontOfSize:",
                nsfont_system_font as *const () as usize,
            ),
            ("userFontOfSize:", nsfont_system_font as *const () as usize),
            (
                "fontWithName:size:",
                nsfont_with_name_size as *const () as usize,
            ),
            (
                "fontWithDescriptor:size:",
                nsfont_with_name_size as *const () as usize,
            ),
        ],
    );

    extern "C" fn nsstatusbar_system(cls: Id, _cmd: Sel) -> Id {
        static BAR: OnceLock<usize> = OnceLock::new();
        *BAR.get_or_init(|| unloved_objc::objc_alloc_instance(cls.cast()) as usize) as Id
    }
    extern "C" fn nsstatusbar_item(_this: Id, _cmd: Sel, length: f64) -> Id {
        let cls = unsafe { unloved_objc::objc_get_class(c"NSStatusItem".as_ptr()) };
        let item = unloved_objc::objc_alloc_instance(cls);
        let btn_cls = unsafe { unloved_objc::objc_get_class(c"NSButton".as_ptr()) };
        let btn = unloved_objc::objc_alloc_instance(btn_cls);
        if !item.is_null() {
            if let Ok(mut list) = status_items().lock() {
                list.push(StatusItemState {
                    item: item as usize,
                    button: btn as usize,
                    menu: 0,
                    visible: true,
                    length,
                });
            }
            crate::view_renderer::mark_dirty();
        }
        item
    }
    extern "C" fn nsstatusbar_remove_item(_this: Id, _cmd: Sel, item: Id) {
        if let Ok(mut list) = status_items().lock() {
            list.retain(|s| s.item != item as usize);
        }
        crate::view_renderer::mark_dirty();
    }
    extern "C" fn nsstatusitem_button(this: Id, _cmd: Sel) -> Id {
        if let Ok(mut list) = status_items().lock() {
            if let Some(entry) = list.iter_mut().find(|s| s.item == this as usize) {
                if entry.button == 0 {
                    let btn_cls = unsafe { unloved_objc::objc_get_class(c"NSButton".as_ptr()) };
                    entry.button = unloved_objc::objc_alloc_instance(btn_cls) as usize;
                }
                return entry.button as Id;
            }
        }
        let cls = unsafe { unloved_objc::objc_get_class(c"NSButton".as_ptr()) };
        unloved_objc::objc_alloc_instance(cls)
    }
    extern "C" fn nsstatusitem_set_menu(this: Id, _cmd: Sel, menu: Id) {
        if let Ok(mut list) = status_items().lock() {
            if let Some(entry) = list.iter_mut().find(|s| s.item == this as usize) {
                entry.menu = menu as usize;
            }
        }
        crate::view_renderer::mark_dirty();
    }
    extern "C" fn nsstatusitem_set_visible(this: Id, _cmd: Sel, visible: bool) {
        if let Ok(mut list) = status_items().lock() {
            if let Some(entry) = list.iter_mut().find(|s| s.item == this as usize) {
                entry.visible = visible;
            }
        }
        crate::view_renderer::mark_dirty();
    }
    extern "C" fn nsimage_alloc_ret(cls: Id, _cmd: Sel, _arg: Id) -> Id {
        unloved_objc::objc_alloc_instance(cls.cast())
    }
    extern "C" fn nsimage_init_ret(this: Id, _cmd: Sel, _arg: Id) -> Id {
        this
    }
    extern "C" fn nsimage_size(_this: Id, _cmd: Sel) -> unloved_coregraphics::CGSize {
        unloved_coregraphics::CGSize {
            width: 22.0,
            height: 22.0,
        }
    }
    extern "C" fn nsimage_set_size(_this: Id, _cmd: Sel, _size: unloved_coregraphics::CGSize) {}
    register_native_class(
        "NSImage",
        Some("NSObject"),
        obj_sz,
        &[
            ("initWithData:", nsimage_init_ret as *const () as usize),
            (
                "initWithContentsOfFile:",
                nsimage_init_ret as *const () as usize,
            ),
            (
                "initWithContentsOfURL:",
                nsimage_init_ret as *const () as usize,
            ),
            ("size", nsimage_size as *const () as usize),
            ("setSize:", nsimage_set_size as *const () as usize),
            ("setTemplate:", ns_noop_bool_arg as *const () as usize),
            ("isTemplate", objc_noop_id as *const () as usize),
            (
                "imageWithSymbolConfiguration:",
                nsimage_init_ret as *const () as usize,
            ),
            ("description", objc_noop_id as *const () as usize),
        ],
        &[
            ("imageNamed:", nsimage_alloc_ret as *const () as usize),
            (
                "imageWithSystemSymbolName:accessibilityDescription:",
                nsimage_alloc_ret as *const () as usize,
            ),
        ],
    );
    register_native_class(
        "NSButton",
        Some("NSView"),
        obj_sz,
        &[
            ("setImage:", objc_noop_void as *const () as usize),
            ("setTitle:", ctrl_set_title as *const () as usize),
            ("title", ctrl_title as *const () as usize),
            ("setToolTip:", objc_noop_void as *const () as usize),
            ("setTarget:", ctrl_set_target as *const () as usize),
            ("setAction:", ctrl_set_action as *const () as usize),
            ("setImagePosition:", objc_noop_void as *const () as usize),
            ("setImageScaling:", objc_noop_void as *const () as usize),
            ("setEnabled:", ctrl_set_enabled as *const () as usize),
            ("isEnabled", ctrl_is_enabled as *const () as usize),
            ("setBezelStyle:", objc_noop_void as *const () as usize),
            ("setContentTintColor:", objc_noop_void as *const () as usize),
            ("setBordered:", ns_noop_bool_arg as *const () as usize),
            ("setFocusRingType:", objc_noop_void as *const () as usize),
            ("setButtonType:", objc_noop_void as *const () as usize),
            ("setState:", ctrl_set_state as *const () as usize),
            ("state", ctrl_state as *const () as usize),
            ("setTransparent:", ns_noop_bool_arg as *const () as usize),
            ("setTag:", ctrl_set_tag as *const () as usize),
            ("tag", ctrl_tag as *const () as usize),
            ("setFont:", ctrl_set_font as *const () as usize),
            ("setKeyEquivalent:", objc_noop_void as *const () as usize),
            ("setControlSize:", objc_noop_void as *const () as usize),
            (
                "setContentHuggingPriority:forOrientation:",
                objc_noop_void as *const () as usize,
            ),
            (
                "setAccessibilityLabel:",
                objc_noop_void as *const () as usize,
            ),
        ],
        &[(
            "buttonWithTitle:target:action:",
            button_with_title_target_action as *const () as usize,
        )],
    );
    extern "C" fn nsstatusitem_set_length(this: Id, _cmd: Sel, length: f64) {
        if let Ok(mut list) = status_items().lock() {
            if let Some(entry) = list.iter_mut().find(|s| s.item == this as usize) {
                entry.length = length;
            }
        }
        crate::view_renderer::mark_dirty();
    }
    register_native_class(
        "NSStatusItem",
        Some("NSObject"),
        obj_sz,
        &[
            ("button", nsstatusitem_button as *const () as usize),
            ("setMenu:", nsstatusitem_set_menu as *const () as usize),
            (
                "setVisible:",
                nsstatusitem_set_visible as *const () as usize,
            ),
            ("setLength:", nsstatusitem_set_length as *const () as usize),
            ("setBehavior:", objc_noop_void as *const () as usize),
            ("popUpStatusItemMenu:", objc_noop_void as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "NSStatusBar",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "statusItemWithLength:",
                nsstatusbar_item as *const () as usize,
            ),
            (
                "removeStatusItem:",
                nsstatusbar_remove_item as *const () as usize,
            ),
        ],
        &[("systemStatusBar", nsstatusbar_system as *const () as usize)],
    );

    extern "C" fn nspanel_standard_button(_this: Id, _cmd: Sel, _btn: usize) -> Id {
        ptr::null_mut()
    }
    extern "C" fn nspanel_set_size(_this: Id, _cmd: Sel, _sz: unloved_coregraphics::CGSize) {}
    extern "C" fn nspanel_set_point(_this: Id, _cmd: Sel, _pt: unloved_coregraphics::CGPoint) {}
    register_native_class(
        "NSPanel",
        Some("NSWindow"),
        obj_sz,
        &[
            ("setFloatingPanel:", ns_noop_bool_arg as *const () as usize),
            (
                "setHidesOnDeactivate:",
                ns_noop_bool_arg as *const () as usize,
            ),
            (
                "setBecomesKeyOnlyIfNeeded:",
                ns_noop_bool_arg as *const () as usize,
            ),
            ("setWorksWhenModal:", ns_noop_bool_arg as *const () as usize),
            ("setIdentifier:", objc_noop_void as *const () as usize),
            (
                "setAnimationBehavior:",
                objc_noop_void as *const () as usize,
            ),
            (
                "setCollectionBehavior:",
                objc_noop_void as *const () as usize,
            ),
            ("setTitleVisibility:", objc_noop_void as *const () as usize),
            (
                "setTitlebarAppearsTransparent:",
                ns_noop_bool_arg as *const () as usize,
            ),
            (
                "setMovableByWindowBackground:",
                ns_noop_bool_arg as *const () as usize,
            ),
            ("setBackgroundColor:", objc_noop_void as *const () as usize),
            (
                "setTitlebarSeparatorStyle:",
                objc_noop_void as *const () as usize,
            ),
            (
                "standardWindowButton:",
                nspanel_standard_button as *const () as usize,
            ),
            ("setContentSize:", nspanel_set_size as *const () as usize),
            ("setFrameOrigin:", nspanel_set_point as *const () as usize),
            ("orderFrontRegardless", objc_noop_void as *const () as usize),
            ("makeKey", objc_noop_void as *const () as usize),
            ("close", objc_noop_void as *const () as usize),
        ],
        &[],
    );

    for cls in [
        "NSBox",
        "NSClipView",
        "NSColorWell",
        "NSControl",
        "NSGridView",
        "NSPopUpButton",
        "NSScrollView",
        "NSSegmentedControl",
        "NSSlider",
        "NSStackView",
        "NSStepper",
        "NSSwitch",
        "NSTabView",
        "NSTableCellView",
        "NSTableView",
        "NSVisualEffectView",
    ] {
        register_native_class(
            cls,
            Some("NSView"),
            obj_sz,
            &[
                (
                    "addArrangedSubview:",
                    stack_add_arranged as *const () as usize,
                ),
                (
                    "removeArrangedSubview:",
                    stack_remove_arranged as *const () as usize,
                ),
                (
                    "insertArrangedSubview:atIndex:",
                    stack_insert_arranged as *const () as usize,
                ),
                (
                    "arrangedSubviews",
                    stack_arranged_subviews as *const () as usize,
                ),
                (
                    "setOrientation:",
                    stack_set_orientation as *const () as usize,
                ),
                ("setSpacing:", stack_set_spacing as *const () as usize),
                ("spacing", stack_spacing as *const () as usize),
                ("setBlendingMode:", objc_noop_void as *const () as usize),
                ("setMaterial:", objc_noop_void as *const () as usize),
                (
                    "addSubview:positioned:relativeTo:",
                    ctrl_add_subview_pos as *const () as usize,
                ),
                ("setToolTip:", objc_noop_void as *const () as usize),
                ("effectiveAppearance", objc_noop_id as *const () as usize),
                ("setAlignment:", ctrl_set_alignment as *const () as usize),
                ("setDistribution:", objc_noop_void as *const () as usize),
                (
                    "setEdgeInsets:",
                    stack_set_edge_insets as *const () as usize,
                ),
                ("edgeInsets", view_edge_insets_real as *const () as usize),
                ("addRowWithViews:", grid_add_row as *const () as usize),
                ("rowAtIndex:", objc_noop_id as *const () as usize),
                ("numberOfRows", grid_number_of_rows as *const () as usize),
                ("setRowSpacing:", objc_noop_f64_arg as *const () as usize),
                ("setYPlacement:", objc_noop_void as *const () as usize),
                ("setXPlacement:", objc_noop_void as *const () as usize),
                ("setBoxType:", objc_noop_void as *const () as usize),
                ("setBackgroundColor:", objc_noop_void as *const () as usize),
                ("setDelegate:", objc_noop_void as *const () as usize),
                ("setDataSource:", objc_noop_void as *const () as usize),
                (
                    "setAllowsMultipleSelection:",
                    ns_noop_bool_arg as *const () as usize,
                ),
                ("setFocusRingType:", objc_noop_void as *const () as usize),
                ("setGridColor:", objc_noop_void as *const () as usize),
                (
                    "setColumnAutoresizingStyle:",
                    objc_noop_void as *const () as usize,
                ),
                (
                    "setAllowsColumnResizing:",
                    ns_noop_bool_arg as *const () as usize,
                ),
                ("setGridStyleMask:", objc_noop_void as *const () as usize),
                (
                    "setUsesAlternatingRowBackgroundColors:",
                    ns_noop_bool_arg as *const () as usize,
                ),
                ("setStyle:", objc_noop_void as *const () as usize),
                ("setRowHeight:", objc_noop_f64_arg as *const () as usize),
                ("addTableColumn:", objc_noop_void as *const () as usize),
                ("setTabViewType:", objc_noop_void as *const () as usize),
                (
                    "setTabViewBorderType:",
                    objc_noop_void as *const () as usize,
                ),
                ("addTabViewItem:", objc_noop_void as *const () as usize),
                (
                    "addGestureRecognizer:",
                    objc_noop_void as *const () as usize,
                ),
                (
                    "setContentHuggingPriority:forOrientation:",
                    objc_noop_void as *const () as usize,
                ),
                (
                    "setContentCompressionResistancePriority:forOrientation:",
                    objc_noop_void as *const () as usize,
                ),
                (
                    "setClippingResistancePriority:forOrientation:",
                    objc_noop_void as *const () as usize,
                ),
                (
                    "setDetachesHiddenViews:",
                    objc_noop_void as *const () as usize,
                ),
                (
                    "setHuggingPriority:forOrientation:",
                    objc_noop_void as *const () as usize,
                ),
                (
                    "setTranslatesAutoresizingMaskIntoConstraints:",
                    ns_noop_bool_arg as *const () as usize,
                ),
                ("setClipsToBounds:", ns_noop_bool_arg as *const () as usize),
                ("setState:", ctrl_set_state as *const () as usize),
                ("state", ctrl_state as *const () as usize),
                ("state", nsevent_zero_usize as *const () as usize),
                ("setTarget:", objc_noop_void as *const () as usize),
                ("setAction:", objc_noop_void as *const () as usize),
                ("setTitle:", objc_noop_void as *const () as usize),
                ("setEnabled:", objc_noop_void as *const () as usize),
                ("setHidden:", objc_noop_void as *const () as usize),
                ("setTag:", ctrl_set_tag as *const () as usize),
                ("tag", ctrl_tag as *const () as usize),
                ("setFont:", ctrl_set_font as *const () as usize),
                (
                    "setAttributedStringValue:",
                    objc_noop_void as *const () as usize,
                ),
                (
                    "setPreferredMaxLayoutWidth:",
                    objc_noop_f64_arg as *const () as usize,
                ),
                (
                    "setSegmentDistribution:",
                    objc_noop_void as *const () as usize,
                ),
                (
                    "selectSegmentWithTag:",
                    seg_select_with_tag as *const () as usize,
                ),
                (
                    "selectedSegment",
                    seg_selected_segment as *const () as usize,
                ),
                (
                    "setSelectedSegment:",
                    seg_set_selected_segment as *const () as usize,
                ),
                ("addTabViewItem:", tab_view_add_item as *const () as usize),
                (
                    "selectTabViewItemAtIndex:",
                    tab_view_select_at_index as *const () as usize,
                ),
                (
                    "selectTabViewItem:",
                    tab_view_select_item as *const () as usize,
                ),
                (
                    "selectedTabViewItem",
                    tab_view_selected_item as *const () as usize,
                ),
                (
                    "indexOfTabViewItem:",
                    tab_view_index_of_item as *const () as usize,
                ),
                ("numberOfTabViewItems", tab_view_count as *const () as usize),
                ("setTabViewType:", objc_noop_void as *const () as usize),
                (
                    "setTabViewBorderType:",
                    objc_noop_void as *const () as usize,
                ),
                ("setDoubleValue:", objc_noop_void as *const () as usize),
                ("setMinValue:", objc_noop_void as *const () as usize),
                ("setMaxValue:", objc_noop_void as *const () as usize),
                ("setIncrement:", objc_noop_void as *const () as usize),
                ("setValueWraps:", ns_noop_bool_arg as *const () as usize),
                ("setControlSize:", objc_noop_void as *const () as usize),
                ("setMenu:", objc_noop_void as *const () as usize),
                (
                    "setDrawsBackground:",
                    ns_noop_bool_arg as *const () as usize,
                ),
                (
                    "setHasVerticalScroller:",
                    ns_noop_bool_arg as *const () as usize,
                ),
                (
                    "setHasHorizontalScroller:",
                    ns_noop_bool_arg as *const () as usize,
                ),
                (
                    "setAutohidesScrollers:",
                    ns_noop_bool_arg as *const () as usize,
                ),
                (
                    "setHorizontalScrollElasticity:",
                    objc_noop_void as *const () as usize,
                ),
                ("setContentView:", objc_noop_void as *const () as usize),
                (
                    "setDocumentView:",
                    scroll_set_document_view as *const () as usize,
                ),
                ("leftAnchor", objc_noop_id as *const () as usize),
                ("rightAnchor", objc_noop_id as *const () as usize),
                ("widthAnchor", objc_noop_id as *const () as usize),
                ("heightAnchor", objc_noop_id as *const () as usize),
                ("topAnchor", objc_noop_id as *const () as usize),
                ("bottomAnchor", objc_noop_id as *const () as usize),
                ("leadingAnchor", objc_noop_id as *const () as usize),
                ("trailingAnchor", objc_noop_id as *const () as usize),
                ("centerXAnchor", objc_noop_id as *const () as usize),
                ("centerYAnchor", objc_noop_id as *const () as usize),
                ("description", objc_noop_id as *const () as usize),
            ],
            &[
                (
                    "stackViewWithViews:",
                    stack_with_views as *const () as usize,
                ),
                (
                    "segmentedControlWithLabels:trackingMode:target:action:",
                    segmented_with_labels as *const () as usize,
                ),
            ],
        );
    }

    for cls in [
        "NSAlert",
        "NSBackgroundActivityScheduler",
        "NSBitmapImageRep",
        "NSClickGestureRecognizer",
        "NSColorPanel",
        "NSGradient",
        "NSImageSymbolConfiguration",
        "NSLayoutConstraint",
        "NSMutableParagraphStyle",
        "NSShadow",
        "NSTabViewItem",
        "NSTableColumn",
        "NSWindowController",
        "NSWorkspaceOpenConfiguration",
    ] {
        register_native_class(
            cls,
            Some("NSObject"),
            obj_sz,
            &[
                ("description", objc_noop_id as *const () as usize),
                ("setActive:", objc_noop_void as *const () as usize),
                (
                    "initWithIdentifier:",
                    objc_init_with_arg as *const () as usize,
                ),
                ("setRepeats:", ns_noop_bool_arg as *const () as usize),
                ("setInterval:", objc_noop_f64_arg as *const () as usize),
                (
                    "scheduleWithBlock:",
                    bg_scheduler_schedule_with_block as *const () as usize,
                ),
                ("invalidate", objc_noop_void as *const () as usize),
                (
                    "initWithTarget:action:",
                    objc_init_with_two_args as *const () as usize,
                ),
                ("headerCell", objc_noop_id as *const () as usize),
                ("setWidth:", objc_noop_f64_arg as *const () as usize),
                ("setLabel:", tab_item_set_label as *const () as usize),
                ("label", tab_item_label as *const () as usize),
                ("setView:", tab_item_set_view as *const () as usize),
                ("view", tab_item_view as *const () as usize),
                ("setWindow:", objc_noop_void as *const () as usize),
                ("loadWindow", objc_noop_void as *const () as usize),
                ("showWindow:", objc_noop_void as *const () as usize),
                ("window", objc_noop_id as *const () as usize),
                ("setAlignment:", objc_noop_void as *const () as usize),
            ],
            &[
                ("activateConstraints:", objc_noop_void as *const () as usize),
                (
                    "configurationWithTextStyle:scale:",
                    objc_alloc_init_self as *const () as usize,
                ),
                (
                    "configurationWithPointSize:weight:",
                    objc_alloc_init_self as *const () as usize,
                ),
            ],
        );
    }

    for cls in [
        "CAShapeLayer",
        "CATextLayer",
        "CATransaction",
        "NSAccessibilityElement",
        "NSGraphicsContext",
        "NSImageView",
        "NSMenu",
        "NSMenuItem",
        "NSPasteboard",
        "NSProgressIndicator",
        "NSTextField",
        "NSTextFieldCell",
        "NSTextInputContext",
        "NSTextView",
    ] {
        register_native_class(
            cls,
            Some("NSObject"),
            obj_sz,
            &[
                (
                    "initWithFrame:",
                    nstextview_init_with_frame as *const () as usize,
                ),
                (
                    "initWithClient:",
                    nstextinput_init_with_client as *const () as usize,
                ),
                ("setClipsToBounds:", ns_noop_bool_arg as *const () as usize),
                ("setNeedsDisplay:", objc_noop_void as *const () as usize),
                (
                    "setBackgroundColor:",
                    ctrl_set_bg_color as *const () as usize,
                ),
                ("setEditable:", ns_noop_bool_arg as *const () as usize),
                ("setSelectable:", ns_noop_bool_arg as *const () as usize),
                ("setBezeled:", ns_noop_bool_arg as *const () as usize),
                (
                    "setDrawsBackground:",
                    ns_noop_bool_arg as *const () as usize,
                ),
                ("setWantsLayer:", ns_noop_bool_arg as *const () as usize),
                (
                    "setCanDrawSubviewsIntoLayer:",
                    ns_noop_bool_arg as *const () as usize,
                ),
                (
                    "setStringValue:",
                    ctrl_set_string_value as *const () as usize,
                ),
                ("stringValue", ctrl_string_value as *const () as usize),
                ("setTextColor:", ctrl_set_text_color as *const () as usize),
                ("setAlignment:", ctrl_set_alignment as *const () as usize),
                ("setFont:", ctrl_set_font as *const () as usize),
                (
                    "setAttributedStringValue:",
                    objc_noop_void as *const () as usize,
                ),
                (
                    "setPreferredMaxLayoutWidth:",
                    objc_noop_f64_arg as *const () as usize,
                ),
                (
                    "setSegmentDistribution:",
                    objc_noop_void as *const () as usize,
                ),
                (
                    "selectSegmentWithTag:",
                    seg_select_with_tag as *const () as usize,
                ),
                (
                    "selectedSegment",
                    seg_selected_segment as *const () as usize,
                ),
                (
                    "setSelectedSegment:",
                    seg_set_selected_segment as *const () as usize,
                ),
                ("addTabViewItem:", tab_view_add_item as *const () as usize),
                (
                    "selectTabViewItemAtIndex:",
                    tab_view_select_at_index as *const () as usize,
                ),
                (
                    "selectTabViewItem:",
                    tab_view_select_item as *const () as usize,
                ),
                (
                    "selectedTabViewItem",
                    tab_view_selected_item as *const () as usize,
                ),
                (
                    "indexOfTabViewItem:",
                    tab_view_index_of_item as *const () as usize,
                ),
                ("numberOfTabViewItems", tab_view_count as *const () as usize),
                ("setTabViewType:", objc_noop_void as *const () as usize),
                (
                    "setTabViewBorderType:",
                    objc_noop_void as *const () as usize,
                ),
                (
                    "setUsesSingleLineMode:",
                    ns_noop_bool_arg as *const () as usize,
                ),
                ("setAlphaValue:", objc_noop_f64_arg as *const () as usize),
                ("setFrame:", ctrl_set_frame as *const () as usize),
                ("setToolTip:", objc_noop_void as *const () as usize),
                ("effectiveAppearance", objc_noop_id as *const () as usize),
                ("setString:", ctrl_set_string_value as *const () as usize),
                ("setImage:", objc_noop_void as *const () as usize),
                (
                    "setSymbolConfiguration:",
                    objc_noop_void as *const () as usize,
                ),
                ("setContentTintColor:", objc_noop_void as *const () as usize),
                (
                    "setContentHuggingPriority:forOrientation:",
                    objc_noop_void as *const () as usize,
                ),
                (
                    "setContentCompressionResistancePriority:forOrientation:",
                    objc_noop_void as *const () as usize,
                ),
                ("centerXAnchor", objc_noop_id as *const () as usize),
                ("centerYAnchor", objc_noop_id as *const () as usize),
                ("addItem:", objc_noop_void as *const () as usize),
                ("leftAnchor", objc_noop_id as *const () as usize),
                ("rightAnchor", objc_noop_id as *const () as usize),
                (
                    "setMaximumNumberOfLines:",
                    objc_noop_void as *const () as usize,
                ),
                ("setFocusRingType:", objc_noop_void as *const () as usize),
                ("setDelegate:", objc_noop_void as *const () as usize),
                ("setEnabled:", ns_noop_bool_arg as *const () as usize),
                ("setHidden:", ctrl_set_hidden as *const () as usize),
                (
                    "setTranslatesAutoresizingMaskIntoConstraints:",
                    ns_noop_bool_arg as *const () as usize,
                ),
                ("widthAnchor", objc_noop_id as *const () as usize),
                ("heightAnchor", objc_noop_id as *const () as usize),
                ("cell", objc_noop_id as *const () as usize),
                ("description", objc_noop_id as *const () as usize),
            ],
            &[
                (
                    "labelWithString:",
                    text_field_label_with_string as *const () as usize,
                ),
                (
                    "wrappingLabelWithString:",
                    text_field_wrapping_label_with_string as *const () as usize,
                ),
                (
                    "imageViewWithImage:",
                    objc_alloc_init_self as *const () as usize,
                ),
                ("separatorItem", objc_alloc_init_self as *const () as usize),
            ],
        );
    }
    for cls in [
        "UNMutableNotificationContent",
        "UNNotificationRequest",
        "UNUserNotificationCenter",
        "VNImageRequestHandler",
        "VNRecognizeTextRequest",
        "VNRecognizedText",
        "VNRecognizedTextObservation",
        "VNRequest",
        "WKContentRuleListStore",
        "WKUserContentController",
        "WKUserScript",
        "WKWebView",
        "WKWebViewConfiguration",
        "WebPreferences",
        "WebView",
    ] {
        register_native_class(
            cls,
            Some("NSObject"),
            obj_sz,
            &[
                ("description", objc_noop_id as *const () as usize),
                ("setDelegate:", objc_noop_void as *const () as usize),
                ("delegate", objc_noop_id as *const () as usize),
                (
                    "removeDeliveredNotificationsWithIdentifiers:",
                    objc_noop_void as *const () as usize,
                ),
            ],
            &[
                (
                    "currentNotificationCenter",
                    objc_singleton as *const () as usize,
                ),
                ("defaultStore", objc_singleton as *const () as usize),
            ],
        );
    }
    register_native_class(
        "NSSplitViewItem",
        Some("NSObject"),
        obj_sz,
        &[
            ("viewController", split_item_vc as *const () as usize),
            ("setCanCollapse:", ns_noop_bool_arg as *const () as usize),
            (
                "setMinimumThickness:",
                objc_noop_f64_arg as *const () as usize,
            ),
        ],
        &[
            (
                "sidebarWithViewController:",
                split_item_with_vc as *const () as usize,
            ),
            (
                "splitViewItemWithViewController:",
                split_item_with_vc as *const () as usize,
            ),
        ],
    );
    register_native_class(
        "NSSplitViewController",
        Some("NSObject"),
        obj_sz,
        &[
            ("addSplitViewItem:", split_vc_add_item as *const () as usize),
            ("view", split_vc_view as *const () as usize),
            ("viewDidLoad", objc_noop_void as *const () as usize),
            ("viewWillAppear", objc_noop_void as *const () as usize),
            ("viewDidAppear", objc_noop_void as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "NSPopover",
        Some("NSObject"),
        obj_sz,
        &[
            ("setBehavior:", objc_noop_void as *const () as usize),
            (
                "setContentViewController:",
                popover_set_content_vc as *const () as usize,
            ),
            ("close", objc_noop_void as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "NSToolbar",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "initWithIdentifier:",
                objc_init_with_arg as *const () as usize,
            ),
            (
                "setAllowsUserCustomization:",
                ns_noop_bool_arg as *const () as usize,
            ),
            (
                "setAutosavesConfiguration:",
                ns_noop_bool_arg as *const () as usize,
            ),
            ("setDelegate:", objc_noop_void as *const () as usize),
            ("setDisplayMode:", objc_noop_void as *const () as usize),
            (
                "setShowsBaselineSeparator:",
                ns_noop_bool_arg as *const () as usize,
            ),
        ],
        &[],
    );
    register_native_class(
        "SMAppService",
        Some("NSObject"),
        obj_sz,
        &[
            ("status", nsevent_zero_usize as *const () as usize),
            (
                "registerAndReturnError:",
                objc_ret_false as *const () as usize,
            ),
            (
                "unregisterAndReturnError:",
                objc_ret_false as *const () as usize,
            ),
        ],
        &[
            ("mainAppService", objc_singleton as *const () as usize),
            (
                "daemonServiceWithPlistName:",
                objc_singleton as *const () as usize,
            ),
        ],
    );
    register_native_class(
        "NSCursor",
        Some("NSObject"),
        obj_sz,
        &[
            ("set", objc_noop_void as *const () as usize),
            ("push", objc_noop_void as *const () as usize),
            ("description", objc_noop_id as *const () as usize),
        ],
        &[
            ("pop", objc_noop_void as *const () as usize),
            ("arrowCursor", objc_singleton as *const () as usize),
            ("pointingHandCursor", objc_singleton as *const () as usize),
            ("IBeamCursor", objc_singleton as *const () as usize),
            (
                "IBeamCursorForVerticalLayout",
                objc_singleton as *const () as usize,
            ),
            ("crosshairCursor", objc_singleton as *const () as usize),
            ("openHandCursor", objc_singleton as *const () as usize),
            ("closedHandCursor", objc_singleton as *const () as usize),
            (
                "operationNotAllowedCursor",
                objc_singleton as *const () as usize,
            ),
            ("contextualMenuCursor", objc_singleton as *const () as usize),
            ("dragCopyCursor", objc_singleton as *const () as usize),
            ("dragLinkCursor", objc_singleton as *const () as usize),
            (
                "disappearingItemCursor",
                objc_singleton as *const () as usize,
            ),
            ("resizeLeftCursor", objc_singleton as *const () as usize),
            ("resizeRightCursor", objc_singleton as *const () as usize),
            (
                "resizeLeftRightCursor",
                objc_singleton as *const () as usize,
            ),
            ("resizeUpCursor", objc_singleton as *const () as usize),
            ("resizeDownCursor", objc_singleton as *const () as usize),
            ("resizeUpDownCursor", objc_singleton as *const () as usize),
        ],
    );
}

pub fn resolve_quartzcore_or_extended_appkit(normalized: &str) -> Option<usize> {
    if let Some(&slot) = appkit_constants().get(normalized) {
        return Some(slot);
    }
    if matches!(
        normalized,
        "NSAboutPanelOptionCredits"
            | "NSEventTrackingRunLoopMode"
            | "NSFontAttributeName"
            | "NSForegroundColorAttributeName"
            | "NSHiddenBinding"
            | "NSLinkAttributeName"
            | "NSMaxValueBinding"
            | "NSMenuDidBeginTrackingNotification"
            | "NSMenuDidEndTrackingNotification"
            | "NSParagraphStyleAttributeName"
            | "NSPasteboardTypeHTML"
            | "NSPasteboardTypePDF"
            | "NSPasteboardTypePNG"
            | "NSPasteboardTypeRTF"
            | "NSPasteboardTypeTIFF"
            | "NSTitleBinding"
            | "NSToolbarFlexibleSpaceItemIdentifier"
            | "NSValueBinding"
            | "NSValueTransformerNameBindingOption"
            | "NSWindowDidBecomeKeyNotification"
            | "NSWindowDidResignKeyNotification"
            | "kCACornerCurveContinuous"
            | "kCAMediaTimingFunctionEaseInEaseOut"
    ) {
        static EXTRA: OnceLock<Mutex<HashMap<String, usize>>> = OnceLock::new();
        let map = EXTRA.get_or_init(|| Mutex::new(HashMap::new()));
        let Ok(mut guard) = map.lock() else { return None; };
        let slot = *guard.entry(normalized.to_string()).or_insert_with(|| {
            let p = cfstring_from_str(normalized);
            Box::into_raw(Box::new(p)) as usize
        });
        return Some(slot);
    }
    let addr: usize = match normalized {
        "NSFontWeightRegular" => {
            static WEIGHT_REGULAR: f64 = 0.0;
            (&raw const WEIGHT_REGULAR) as usize
        }
        "NSBeep" => appkit_nsbeep as *const () as usize,
        "NSAccessibilityPostNotification" => {
            appkit_accessibility_post_notification as *const () as usize
        }
        "NSAccessibilityPostNotificationWithUserInfo" => {
            appkit_accessibility_post_notification_user_info as *const () as usize
        }
        "NSAccessibilityRoleDescription" => {
            appkit_accessibility_role_description as *const () as usize
        }
        "NSAccessibilityUnignoredAncestor" => {
            appkit_accessibility_unignored_ancestor as *const () as usize
        }
        "CACurrentMediaTime" => ca_current_media_time as *const () as usize,
        "CATransform3DIdentity" => (&raw const CA_TRANSFORM3D_IDENTITY) as usize,
        "CATransform3DMakeTranslation" => ca_transform3d_make_translation as *const () as usize,
        "CATransform3DGetAffineTransform" => ca_transform3d_get_affine as *const () as usize,
        "CATransform3DConcat" => ca_transform3d_concat as *const () as usize,
        _ => return None,
    };
    Some(addr)
}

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
struct NsRange {
    location: usize,
    length: usize,
}

#[derive(Default)]
struct TextKitViewState {
    text_container: usize,
    layout_manager: usize,
    text_storage: usize,
    delegate: usize,
    typing_attributes: usize,
    link_text_attributes: usize,
    font: usize,
    _text_color: usize,
    _background_color: usize,
    inset: unloved_coregraphics::CGSize,
    max_size: unloved_coregraphics::CGSize,
    min_size: unloved_coregraphics::CGSize,
    selected_range: (usize, usize),
    horiz_resizable: bool,
    vert_resizable: bool,
    allows_undo: bool,
    rich_text: bool,
    editable: bool,
    selectable: bool,
    uses_find_bar: bool,
    draws_background: bool,
}

#[derive(Default)]
struct TextStorageState {
    text: String,
    layout_managers: Vec<usize>,
}

#[derive(Default)]
struct LayoutManagerState {
    text_storage: usize,
    text_containers: Vec<usize>,
}

#[derive(Default)]
struct TextContainerState {
    layout_manager: usize,
    text_view: usize,
    size: unloved_coregraphics::CGSize,
    line_fragment_padding: f64,
    width_tracks_text_view: bool,
    _height_tracks_text_view: bool,
}

fn textview_states() -> &'static Mutex<HashMap<usize, TextKitViewState>> {
    static MAP: OnceLock<Mutex<HashMap<usize, TextKitViewState>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn text_storage_states() -> &'static Mutex<HashMap<usize, TextStorageState>> {
    static MAP: OnceLock<Mutex<HashMap<usize, TextStorageState>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn layout_manager_states() -> &'static Mutex<HashMap<usize, LayoutManagerState>> {
    static MAP: OnceLock<Mutex<HashMap<usize, LayoutManagerState>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn text_container_states() -> &'static Mutex<HashMap<usize, TextContainerState>> {
    static MAP: OnceLock<Mutex<HashMap<usize, TextContainerState>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn split_view_verticals() -> &'static Mutex<HashMap<usize, bool>> {
    static MAP: OnceLock<Mutex<HashMap<usize, bool>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn appearance_names() -> &'static Mutex<HashMap<usize, String>> {
    static MAP: OnceLock<Mutex<HashMap<usize, String>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

extern "C" fn split_view_init_with_frame(
    this: Id,
    _cmd: Sel,
    frame: unloved_coregraphics::CGRect,
) -> Id {
    crate::propagate_view_frame(this as usize, frame, true);
    crate::view_renderer::update_props(this as usize, |p| {
        p.orientation = 0;
        p.spacing = 1.0;
    });
    this
}

extern "C" fn split_view_is_vertical(this: Id, _cmd: Sel) -> bool {
    split_view_verticals()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).copied())
        .unwrap_or(true)
}

extern "C" fn split_view_set_vertical(this: Id, _cmd: Sel, vertical: bool) {
    if let Ok(mut m) = split_view_verticals().lock() {
        m.insert(this as usize, vertical);
    }
    crate::view_renderer::update_props(this as usize, |p| {
        p.orientation = if vertical { 0 } else { 1 };
    });
}

extern "C" fn split_view_arranged_subviews(this: Id, _cmd: Sel) -> Id {
    let items: Vec<*const std::ffi::c_void> = crate::view_renderer::get_props(this as usize)
        .arranged_subviews
        .into_iter()
        .map(|id| id as *const std::ffi::c_void)
        .collect();
    unsafe {
        unloved_corefoundation::cf_array_create(
            ptr::null(),
            items.as_ptr(),
            items.len() as isize,
            ptr::null(),
        )
        .cast_mut()
        .cast()
    }
}

extern "C" fn split_vc_split_view(this: Id, cmd: Sel) -> Id {
    split_vc_view(this, cmd)
}

extern "C" fn split_vc_set_split_view(this: Id, _cmd: Sel, view: Id) {
    if !view.is_null() {
        let _ = unloved_objc::objc_retain(view);
        if let Ok(mut m) = split_vc_views().lock() {
            m.insert(this as usize, view as usize);
        }
    }
}

extern "C" fn split_vc_items_getter(this: Id, _cmd: Sel) -> Id {
    let items: Vec<*const std::ffi::c_void> = split_vc_items()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).cloned())
        .unwrap_or_default()
        .into_iter()
        .map(|id| id as *const std::ffi::c_void)
        .collect();
    unsafe {
        unloved_corefoundation::cf_array_create(
            ptr::null(),
            items.as_ptr(),
            items.len() as isize,
            ptr::null(),
        )
        .cast_mut()
        .cast()
    }
}

extern "C" fn split_vc_insert_item(this: Id, cmd: Sel, item: Id, _idx: isize) {
    split_vc_add_item(this, cmd, item);
}

extern "C" fn nsappearance_named(cls: Id, _cmd: Sel, name: Id) -> Id {
    let cls_ptr = if cls.is_null() {
        unsafe { unloved_objc::objc_get_class(c"NSAppearance".as_ptr()) }
    } else {
        cls.cast()
    };
    let inst = unloved_objc::objc_alloc_instance(cls_ptr);
    if !inst.is_null() {
        let name_str =
            cfstring_to_rust_local(name).unwrap_or_else(|| "NSAppearanceNameAqua".to_string());
        if let Ok(mut m) = appearance_names().lock() {
            m.insert(inst as usize, name_str);
        }
    }
    inst
}

extern "C" fn nsappearance_name(this: Id, _cmd: Sel) -> Id {
    let s = appearance_names()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).cloned())
        .unwrap_or_else(|| "NSAppearanceNameAqua".to_string());
    cfstring_from_str(&s).cast_mut().cast()
}

fn cfstring_to_rust_local(ptr: Id) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    unloved_corefoundation::cfstring_to_rust(ptr.cast())
}

extern "C" fn text_storage_init(this: Id, _cmd: Sel) -> Id {
    if let Ok(mut m) = text_storage_states().lock() {
        m.entry(this as usize).or_default();
    }
    this
}

extern "C" fn text_storage_init_with_string(this: Id, _cmd: Sel, s: Id) -> Id {
    let text = cfstring_to_rust_local(s).unwrap_or_default();
    if let Ok(mut m) = text_storage_states().lock() {
        m.entry(this as usize).or_default().text = text;
    }
    this
}

extern "C" fn text_storage_string(this: Id, _cmd: Sel) -> Id {
    let text = text_storage_states()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|st| st.text.clone()))
        .unwrap_or_default();
    cfstring_from_str(&text).cast_mut().cast()
}

extern "C" fn text_storage_length(this: Id, _cmd: Sel) -> usize {
    text_storage_states()
        .lock()
        .ok()
        .and_then(|m| {
            m.get(&(this as usize))
                .map(|st| st.text.encode_utf16().count())
        })
        .unwrap_or(0)
}

fn sync_text_storage_to_views(ts_id: usize) {
    let (text, lms) = match text_storage_states().lock().ok() {
        Some(m) => match m.get(&ts_id) {
            Some(st) => (st.text.clone(), st.layout_managers.clone()),
            None => return,
        },
        None => return,
    };
    let mut tcs = Vec::new();
    if let Ok(lm_map) = layout_manager_states().lock() {
        for lm in lms {
            if let Some(st) = lm_map.get(&lm) {
                tcs.extend_from_slice(&st.text_containers);
            }
        }
    }
    let mut tvs = Vec::new();
    if let Ok(tc_map) = text_container_states().lock() {
        for tc in tcs {
            if let Some(st) = tc_map.get(&tc) {
                if st.text_view != 0 {
                    tvs.push(st.text_view);
                }
            }
        }
    }
    for tv in tvs {
        crate::view_renderer::update_props(tv, |p| {
            p.string_value = Some(text.clone());
        });
    }
}

/// Keeps the backing `NSTextStorage` synchronized when the user types into an `NSTextView`.
pub(crate) fn update_text_view_storage(tv_id: usize, text: &str) {
    let ts_id = textview_states()
        .lock()
        .ok()
        .and_then(|m| m.get(&tv_id).map(|st| st.text_storage))
        .unwrap_or(0);
    if ts_id != 0 {
        if let Ok(mut m) = text_storage_states().lock() {
            m.entry(ts_id).or_default().text = text.to_string();
        }
    }
}

/// Returns the first open document's file path if one exists (used for Cmd/Ctrl+S).
pub(crate) fn current_document_file_path() -> Option<String> {
    let url = doc_map().lock().ok().and_then(|m| {
        m.values().find_map(|s| {
            if s.file_url != 0 {
                Some(s.file_url)
            } else {
                None
            }
        })
    })?;
    let cf_path = unloved_corefoundation::cf_url_copy_file_system_path(url as *const _, 0);
    if cf_path.is_null() {
        return None;
    }
    let path = unloved_corefoundation::cfstring_to_rust(cf_path);
    unloved_corefoundation::cf_release(cf_path.cast());
    path
}

/// Updates the active document's `change_count` to match real editor edits/saves.
pub(crate) fn set_active_document_edited(edited: bool) {
    if let Ok(mut m) = doc_map().lock() {
        if let Some(st) = m.values_mut().next() {
            st.change_count = if edited { st.change_count.max(1) } else { 0 };
        }
    }
}

/// Returns whether the active document has unsaved edits (`isDocumentEdited`).
#[allow(dead_code)]
pub(crate) fn is_active_document_edited() -> bool {
    doc_map()
        .lock()
        .ok()
        .and_then(|m| m.values().next().map(|s| s.change_count != 0))
        .unwrap_or(false)
}

extern "C" fn text_storage_replace_chars(this: Id, _cmd: Sel, range: NsRange, s: Id) {
    let replacement = cfstring_to_rust_local(s).unwrap_or_default();
    if let Ok(mut m) = text_storage_states().lock() {
        let st = m.entry(this as usize).or_default();
        let mut utf16: Vec<u16> = st.text.encode_utf16().collect();
        let start = range.location.min(utf16.len());
        let end = (range.location.saturating_add(range.length)).min(utf16.len());
        let rep16: Vec<u16> = replacement.encode_utf16().collect();
        utf16.splice(start..end, rep16);
        st.text = String::from_utf16_lossy(&utf16);
    }
    sync_text_storage_to_views(this as usize);
}

extern "C" fn text_storage_add_lm(this: Id, _cmd: Sel, lm: Id) {
    if lm.is_null() {
        return;
    }
    let _ = unloved_objc::objc_retain(lm);
    if let Ok(mut m) = text_storage_states().lock() {
        let st = m.entry(this as usize).or_default();
        if !st.layout_managers.contains(&(lm as usize)) {
            st.layout_managers.push(lm as usize);
        }
    }
    if let Ok(mut m) = layout_manager_states().lock() {
        m.entry(lm as usize).or_default().text_storage = this as usize;
    }
    sync_text_storage_to_views(this as usize);
}

extern "C" fn text_storage_lms(this: Id, _cmd: Sel) -> Id {
    let list: Vec<*const std::ffi::c_void> = text_storage_states()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|st| st.layout_managers.clone()))
        .unwrap_or_default()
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
        .cast_mut()
        .cast()
    }
}

extern "C" fn lm_init(this: Id, _cmd: Sel) -> Id {
    if let Ok(mut m) = layout_manager_states().lock() {
        m.entry(this as usize).or_default();
    }
    this
}

extern "C" fn lm_text_storage(this: Id, _cmd: Sel) -> Id {
    layout_manager_states()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|st| st.text_storage))
        .unwrap_or(0) as Id
}

extern "C" fn lm_set_text_storage(this: Id, _cmd: Sel, ts: Id) {
    if !ts.is_null() {
        let _ = unloved_objc::objc_retain(ts);
    }
    if let Ok(mut m) = layout_manager_states().lock() {
        m.entry(this as usize).or_default().text_storage = ts as usize;
    }
}

extern "C" fn lm_add_text_container(this: Id, _cmd: Sel, tc: Id) {
    if tc.is_null() {
        return;
    }
    let _ = unloved_objc::objc_retain(tc);
    if let Ok(mut m) = layout_manager_states().lock() {
        let st = m.entry(this as usize).or_default();
        if !st.text_containers.contains(&(tc as usize)) {
            st.text_containers.push(tc as usize);
        }
    }
    if let Ok(mut m) = text_container_states().lock() {
        m.entry(tc as usize).or_default().layout_manager = this as usize;
    }
}

extern "C" fn lm_text_containers(this: Id, _cmd: Sel) -> Id {
    let list: Vec<*const std::ffi::c_void> = layout_manager_states()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|st| st.text_containers.clone()))
        .unwrap_or_default()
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
        .cast_mut()
        .cast()
    }
}

extern "C" fn lm_first_text_view(this: Id, _cmd: Sel) -> Id {
    let first_tc = layout_manager_states()
        .lock()
        .ok()
        .and_then(|m| {
            m.get(&(this as usize))
                .and_then(|st| st.text_containers.first().copied())
        })
        .unwrap_or(0);
    if first_tc == 0 {
        return ptr::null_mut();
    }
    text_container_states()
        .lock()
        .ok()
        .and_then(|m| m.get(&first_tc).map(|st| st.text_view))
        .unwrap_or(0) as Id
}

extern "C" fn lm_attributed_string(this: Id, _cmd: Sel) -> Id {
    let ts = lm_text_storage(this, _cmd);
    if !ts.is_null() {
        return ts;
    }
    let cls = unsafe { unloved_objc::objc_get_class(c"NSTextStorage".as_ptr()) };
    unloved_objc::objc_alloc_instance(cls)
}

extern "C" fn lm_default_line_height(_this: Id, _cmd: Sel, font: Id) -> f64 {
    if font.is_null() {
        return 16.0;
    }
    let sel = unloved_objc::sel_register_name(c"pointSize".as_ptr());
    let send0: extern "C" fn(Id, Sel) -> f64 = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    let pt = send0(font, sel);
    if pt > 0.0 {
        (pt * 1.35).ceil()
    } else {
        16.0
    }
}

extern "C" fn lm_default_baseline_offset(_this: Id, _cmd: Sel, font: Id) -> f64 {
    if font.is_null() {
        return 12.0;
    }
    let sel = unloved_objc::sel_register_name(c"ascender".as_ptr());
    let send0: extern "C" fn(Id, Sel) -> f64 = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    let asc = send0(font, sel);
    if asc > 0.0 {
        asc
    } else {
        12.0
    }
}

extern "C" fn lm_used_rect(_this: Id, _cmd: Sel, _tc: Id) -> unloved_coregraphics::CGRect {
    unloved_coregraphics::CGRect {
        origin: unloved_coregraphics::CGPoint { x: 0.0, y: 0.0 },
        size: unloved_coregraphics::CGSize {
            width: 400.0,
            height: 200.0,
        },
    }
}

extern "C" fn tc_init_with_size(this: Id, _cmd: Sel, size: unloved_coregraphics::CGSize) -> Id {
    if let Ok(mut m) = text_container_states().lock() {
        let st = m.entry(this as usize).or_default();
        st.size = size;
        st.line_fragment_padding = 5.0;
        st.width_tracks_text_view = true;
    }
    this
}

extern "C" fn tc_size(this: Id, _cmd: Sel) -> unloved_coregraphics::CGSize {
    text_container_states()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|st| st.size))
        .unwrap_or(unloved_coregraphics::CGSize {
            width: 1e7,
            height: 1e7,
        })
}

extern "C" fn tc_set_size(this: Id, _cmd: Sel, size: unloved_coregraphics::CGSize) {
    if let Ok(mut m) = text_container_states().lock() {
        m.entry(this as usize).or_default().size = size;
    }
}

extern "C" fn tc_layout_manager(this: Id, _cmd: Sel) -> Id {
    text_container_states()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|st| st.layout_manager))
        .unwrap_or(0) as Id
}

extern "C" fn tc_set_layout_manager(this: Id, _cmd: Sel, lm: Id) {
    if let Ok(mut m) = text_container_states().lock() {
        m.entry(this as usize).or_default().layout_manager = lm as usize;
    }
}

extern "C" fn tc_text_view(this: Id, _cmd: Sel) -> Id {
    text_container_states()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|st| st.text_view))
        .unwrap_or(0) as Id
}

extern "C" fn tc_set_text_view(this: Id, _cmd: Sel, tv: Id) {
    if let Ok(mut m) = text_container_states().lock() {
        m.entry(this as usize).or_default().text_view = tv as usize;
    }
}

extern "C" fn tc_line_fragment_padding(this: Id, _cmd: Sel) -> f64 {
    text_container_states()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|st| st.line_fragment_padding))
        .unwrap_or(5.0)
}

extern "C" fn tc_set_line_fragment_padding(this: Id, _cmd: Sel, pad: f64) {
    if let Ok(mut m) = text_container_states().lock() {
        m.entry(this as usize).or_default().line_fragment_padding = pad;
    }
}

extern "C" fn tc_line_fragment_rect(
    _this: Id,
    _cmd: Sel,
    proposed: unloved_coregraphics::CGRect,
    _char_index: usize,
    _dir: isize,
    _remaining: *mut unloved_coregraphics::CGRect,
) -> unloved_coregraphics::CGRect {
    proposed
}

fn ensure_textview_pipeline(tv_id: usize, explicit_tc: Id) {
    let mut need_alloc_tc = false;
    let tc_id = if !explicit_tc.is_null() {
        let _ = unloved_objc::objc_retain(explicit_tc);
        explicit_tc as usize
    } else {
        need_alloc_tc = true;
        0
    };
    let mut st_tc = tc_id;
    let mut st_lm = 0usize;
    let mut st_ts = 0usize;
    if st_tc != 0 {
        if let Ok(m) = text_container_states().lock() {
            if let Some(tcs) = m.get(&st_tc) {
                st_lm = tcs.layout_manager;
            }
        }
        if st_lm != 0 {
            if let Ok(m) = layout_manager_states().lock() {
                if let Some(lms) = m.get(&st_lm) {
                    st_ts = lms.text_storage;
                }
            }
        }
    }
    if need_alloc_tc {
        let cls = unsafe { unloved_objc::objc_get_class(c"NSTextContainer".as_ptr()) };
        st_tc = unloved_objc::objc_alloc_instance(cls) as usize;
    }
    if st_lm == 0 {
        let cls = unsafe { unloved_objc::objc_get_class(c"NSLayoutManager".as_ptr()) };
        st_lm = unloved_objc::objc_alloc_instance(cls) as usize;
        lm_add_text_container(st_lm as Id, ptr::null(), st_tc as Id);
    }
    if st_ts == 0 {
        let cls = unsafe { unloved_objc::objc_get_class(c"NSTextStorage".as_ptr()) };
        st_ts = unloved_objc::objc_alloc_instance(cls) as usize;
        text_storage_add_lm(st_ts as Id, ptr::null(), st_lm as Id);
    }
    if let Ok(mut m) = text_container_states().lock() {
        m.entry(st_tc).or_default().text_view = tv_id;
    }
    if let Ok(mut m) = textview_states().lock() {
        let st = m.entry(tv_id).or_default();
        st.text_container = st_tc;
        st.layout_manager = st_lm;
        st.text_storage = st_ts;
        st.vert_resizable = true;
        st.editable = true;
        st.selectable = true;
        st.draws_background = true;
        st.max_size = unloved_coregraphics::CGSize {
            width: 1e7,
            height: 1e7,
        };
    }
}

extern "C" fn tv_init_with_frame_tc(
    this: Id,
    _cmd: Sel,
    frame: unloved_coregraphics::CGRect,
    tc: Id,
) -> Id {
    crate::propagate_view_frame(this as usize, frame, true);
    ensure_textview_pipeline(this as usize, tc);
    this
}

extern "C" fn tv_init_with_frame(this: Id, cmd: Sel, frame: unloved_coregraphics::CGRect) -> Id {
    tv_init_with_frame_tc(this, cmd, frame, ptr::null_mut())
}

extern "C" fn tv_text_container(this: Id, _cmd: Sel) -> Id {
    let existing = textview_states()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|st| st.text_container))
        .unwrap_or(0);
    if existing != 0 {
        return existing as Id;
    }
    ensure_textview_pipeline(this as usize, ptr::null_mut());
    textview_states()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|st| st.text_container))
        .unwrap_or(0) as Id
}

extern "C" fn tv_layout_manager(this: Id, _cmd: Sel) -> Id {
    let _ = tv_text_container(this, _cmd);
    textview_states()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|st| st.layout_manager))
        .unwrap_or(0) as Id
}

extern "C" fn tv_text_storage(this: Id, _cmd: Sel) -> Id {
    let _ = tv_text_container(this, _cmd);
    textview_states()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|st| st.text_storage))
        .unwrap_or(0) as Id
}

extern "C" fn tv_string(this: Id, _cmd: Sel) -> Id {
    let ts = tv_text_storage(this, _cmd);
    if !ts.is_null() {
        return text_storage_string(ts, _cmd);
    }
    let s = crate::view_renderer::get_props(this as usize)
        .string_value
        .unwrap_or_default();
    cfstring_from_str(&s).cast_mut().cast()
}

extern "C" fn tv_set_string(this: Id, _cmd: Sel, s: Id) {
    let text = cfstring_to_rust_local(s).unwrap_or_default();
    let ts = tv_text_storage(this, _cmd);
    if !ts.is_null() {
        if let Ok(mut m) = text_storage_states().lock() {
            m.entry(ts as usize).or_default().text = text.clone();
        }
    }
    crate::view_renderer::update_props(this as usize, |p| {
        p.string_value = Some(text);
    });
}

extern "C" fn tv_inset(this: Id, _cmd: Sel) -> unloved_coregraphics::CGSize {
    textview_states()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|st| st.inset))
        .unwrap_or(unloved_coregraphics::CGSize {
            width: 0.0,
            height: 0.0,
        })
}

extern "C" fn tv_set_inset(this: Id, _cmd: Sel, sz: unloved_coregraphics::CGSize) {
    if let Ok(mut m) = textview_states().lock() {
        m.entry(this as usize).or_default().inset = sz;
    }
}

extern "C" fn tv_max_size(this: Id, _cmd: Sel) -> unloved_coregraphics::CGSize {
    textview_states()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|st| st.max_size))
        .unwrap_or(unloved_coregraphics::CGSize {
            width: 1e7,
            height: 1e7,
        })
}

extern "C" fn tv_set_max_size(this: Id, _cmd: Sel, sz: unloved_coregraphics::CGSize) {
    if let Ok(mut m) = textview_states().lock() {
        m.entry(this as usize).or_default().max_size = sz;
    }
}

extern "C" fn tv_min_size(this: Id, _cmd: Sel) -> unloved_coregraphics::CGSize {
    textview_states()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|st| st.min_size))
        .unwrap_or(unloved_coregraphics::CGSize {
            width: 0.0,
            height: 0.0,
        })
}

extern "C" fn tv_set_min_size(this: Id, _cmd: Sel, sz: unloved_coregraphics::CGSize) {
    if let Ok(mut m) = textview_states().lock() {
        m.entry(this as usize).or_default().min_size = sz;
    }
}

extern "C" fn tv_selected_range(this: Id, _cmd: Sel) -> NsRange {
    let (loc, len) = textview_states()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|st| st.selected_range))
        .unwrap_or((0, 0));
    NsRange {
        location: loc,
        length: len,
    }
}

extern "C" fn tv_set_selected_range(this: Id, _cmd: Sel, r: NsRange) {
    if let Ok(mut m) = textview_states().lock() {
        m.entry(this as usize).or_default().selected_range = (r.location, r.length);
    }
}

extern "C" fn tv_selected_ranges(this: Id, cmd: Sel) -> Id {
    let _r = tv_selected_range(this, cmd);
    unsafe {
        unloved_corefoundation::cf_array_create(ptr::null(), ptr::null(), 0, ptr::null())
            .cast_mut()
            .cast()
    }
}

extern "C" fn tv_typing_attributes(this: Id, _cmd: Sel) -> Id {
    let existing = textview_states()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|st| st.typing_attributes))
        .unwrap_or(0);
    if existing != 0 {
        return existing as Id;
    }
    unsafe {
        unloved_corefoundation::cf_dictionary_create(
            ptr::null(),
            ptr::null(),
            ptr::null(),
            0,
            ptr::null(),
            ptr::null(),
        )
        .cast_mut()
        .cast()
    }
}

extern "C" fn tv_set_typing_attributes(this: Id, _cmd: Sel, dict: Id) {
    if !dict.is_null() {
        let _ = unloved_objc::objc_retain(dict);
    }
    if let Ok(mut m) = textview_states().lock() {
        m.entry(this as usize).or_default().typing_attributes = dict as usize;
    }
}

extern "C" fn tv_link_attributes(this: Id, _cmd: Sel) -> Id {
    let existing = textview_states()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|st| st.link_text_attributes))
        .unwrap_or(0);
    if existing != 0 {
        return existing as Id;
    }
    unsafe {
        unloved_corefoundation::cf_dictionary_create(
            ptr::null(),
            ptr::null(),
            ptr::null(),
            0,
            ptr::null(),
            ptr::null(),
        )
        .cast_mut()
        .cast()
    }
}

extern "C" fn tv_set_link_attributes(this: Id, _cmd: Sel, dict: Id) {
    if !dict.is_null() {
        let _ = unloved_objc::objc_retain(dict);
    }
    if let Ok(mut m) = textview_states().lock() {
        m.entry(this as usize).or_default().link_text_attributes = dict as usize;
    }
}

extern "C" fn tv_set_font(this: Id, _cmd: Sel, font: Id) {
    if !font.is_null() {
        let _ = unloved_objc::objc_retain(font);
        let send0: extern "C" fn(Id, Sel) -> f64 = unsafe {
            std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
        };
        let pt = send0(font, unloved_objc::sel_register_name(c"pointSize".as_ptr()));
        if pt > 0.0 {
            crate::view_renderer::update_props(this as usize, |p| {
                p.font_size = Some(pt as f32);
            });
        }
    }
    if let Ok(mut m) = textview_states().lock() {
        m.entry(this as usize).or_default().font = font as usize;
    }
}

extern "C" fn tv_font(this: Id, _cmd: Sel) -> Id {
    textview_states()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|st| st.font))
        .unwrap_or(0) as Id
}

extern "C" fn tv_set_delegate(this: Id, _cmd: Sel, del: Id) {
    if let Ok(mut m) = textview_states().lock() {
        m.entry(this as usize).or_default().delegate = del as usize;
    }
}

extern "C" fn tv_delegate(this: Id, _cmd: Sel) -> Id {
    textview_states()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|st| st.delegate))
        .unwrap_or(0) as Id
}

extern "C" fn objc_ret_true(_this: Id, _cmd: Sel) -> bool {
    true
}

extern "C" fn tv_get_bool(this: Id, cmd: Sel) -> bool {
    let name_ptr = unsafe { unloved_objc::sel_get_name(cmd) };
    let name = if name_ptr.is_null() {
        ""
    } else {
        unsafe { std::ffi::CStr::from_ptr(name_ptr).to_str().unwrap_or("") }
    };
    let st = textview_states().lock().ok();
    let entry = st.as_ref().and_then(|m| m.get(&(this as usize)));
    match name {
        "isHorizontallyResizable" => entry.map(|e| e.horiz_resizable).unwrap_or(false),
        "isVerticallyResizable" => entry.map(|e| e.vert_resizable).unwrap_or(true),
        "allowsUndo" => entry.map(|e| e.allows_undo).unwrap_or(true),
        "isRichText" => entry.map(|e| e.rich_text).unwrap_or(false),
        "isEditable" => entry.map(|e| e.editable).unwrap_or(true),
        "isSelectable" => entry.map(|e| e.selectable).unwrap_or(true),
        "usesFindBar" => entry.map(|e| e.uses_find_bar).unwrap_or(false),
        "drawsBackground" => entry.map(|e| e.draws_background).unwrap_or(true),
        _ => false,
    }
}

extern "C" fn tv_set_bool(this: Id, cmd: Sel, v: bool) {
    let name_ptr = unsafe { unloved_objc::sel_get_name(cmd) };
    let name = if name_ptr.is_null() {
        ""
    } else {
        unsafe { std::ffi::CStr::from_ptr(name_ptr).to_str().unwrap_or("") }
    };
    if let Ok(mut m) = textview_states().lock() {
        let e = m.entry(this as usize).or_default();
        match name {
            "setHorizontallyResizable:" => e.horiz_resizable = v,
            "setVerticallyResizable:" => e.vert_resizable = v,
            "setAllowsUndo:" => e.allows_undo = v,
            "setRichText:" => e.rich_text = v,
            "setEditable:" => e.editable = v,
            "setSelectable:" => e.selectable = v,
            "setUsesFindBar:" => e.uses_find_bar = v,
            "setDrawsBackground:" => e.draws_background = v,
            _ => {}
        }
    }
}

fn vc_view_did_load_called() -> &'static Mutex<std::collections::HashSet<usize>> {
    static SET: OnceLock<Mutex<std::collections::HashSet<usize>>> = OnceLock::new();
    SET.get_or_init(|| Mutex::new(std::collections::HashSet::new()))
}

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

fn split_item_collapsed() -> &'static Mutex<HashMap<usize, bool>> {
    static MAP: OnceLock<Mutex<HashMap<usize, bool>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

extern "C" fn split_item_is_collapsed(this: Id, _cmd: Sel) -> bool {
    split_item_collapsed()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).copied())
        .unwrap_or(false)
}

extern "C" fn split_item_set_collapsed(this: Id, _cmd: Sel, collapsed: bool) {
    if let Ok(mut m) = split_item_collapsed().lock() {
        m.insert(this as usize, collapsed);
    }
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
    unloved_objc::runtime::objc_autorelease_return_value(item)
}

extern "C" fn split_item_vc(this: Id, _cmd: Sel) -> Id {
    split_item_vcs()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).copied())
        .unwrap_or(0) as Id
}

extern "C" fn split_vc_add_child(this: Id, _cmd: Sel, child: Id) {
    if child.is_null() {
        return;
    }
    let super_cls = unsafe { unloved_objc::objc_get_class(c"NSViewController".as_ptr()) };
    if !super_cls.is_null() {
        let imp = unloved_objc::objc_lookup_imp_quiet(
            super_cls.cast(),
            unloved_objc::sel_register_name(c"addChildViewController:".as_ptr()),
        );
        if imp != 0 {
            let f: extern "C" fn(Id, Sel, Id) = unsafe { std::mem::transmute(imp) };
            f(this, _cmd, child);
        }
    }
    // AppKit NSSplitViewController automatically wraps added child VCs into split view items.
    if crate::view_renderer::is_kind_of(child as usize, "NSSplitViewItemAccessoryViewController") {
        return;
    }
    let already_present = split_vc_items()
        .lock()
        .ok()
        .and_then(|m| {
            m.get(&(this as usize)).map(|items| {
                items.iter().any(|item_id| {
                    split_item_vcs()
                        .lock()
                        .ok()
                        .and_then(|vm| vm.get(item_id).copied())
                        == Some(child as usize)
                })
            })
        })
        .unwrap_or(false);
    if !already_present {
        let item = split_item_with_vc(ptr::null_mut(), ptr::null(), child);
        if !item.is_null() {
            split_vc_add_item(this, ptr::null(), item);
        }
    }
}

extern "C" fn split_vc_set_items(this: Id, _cmd: Sel, arr: Id) {
    if let Ok(mut m) = split_vc_items().lock() {
        m.remove(&(this as usize));
    }
    if let Some(root_view) = split_vc_views()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).copied())
    {
        crate::view_renderer::update_props(root_view, |p| {
            p.arranged_subviews.clear();
        });
    }
    if arr.is_null() {
        return;
    }
    let items: Vec<usize> = match unsafe { unloved_corefoundation::cf_payload_ref(arr.cast()) } {
        Some(unloved_corefoundation::CfPayload::Array(v)) => v.clone(),
        _ => return,
    };
    for item_id in items {
        split_vc_add_item(this, ptr::null(), item_id as Id);
    }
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
    if split_item_collapsed()
        .lock()
        .ok()
        .and_then(|m| m.get(&item_id).copied())
        .unwrap_or(false)
    {
        return;
    }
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
    let key = this as usize;
    if let Some(existing) = split_vc_views()
        .lock()
        .ok()
        .and_then(|m| m.get(&key).copied())
    {
        return existing as Id;
    }
    let split_cls = unsafe { unloved_objc::objc_get_class(c"NSSplitView".as_ptr()) };
    let root = unloved_objc::objc_alloc_instance(split_cls);
    if !root.is_null() {
        crate::view_renderer::update_props(root as usize, |p| {
            p.orientation = 0; // horizontal sidebar + detail pane
            p.spacing = 1.0;
        });
        if let Ok(mut m) = split_vc_views().lock() {
            m.insert(key, root as usize);
        }
        if let Ok(mut m) = vc_views().lock() {
            m.insert(key, root as usize);
        }
        let first_load = vc_view_did_load_called()
            .lock()
            .ok()
            .map(|mut s| s.insert(key))
            .unwrap_or(false);
        if first_load {
            let send0: extern "C" fn(Id, Sel) = unsafe {
                std::mem::transmute(
                    unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize,
                )
            };
            send0(
                this,
                unloved_objc::sel_register_name(c"viewDidLoad".as_ptr()),
            );
        }
        let items = split_vc_items()
            .lock()
            .ok()
            .and_then(|m| m.get(&key).cloned())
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

fn enclosing_scroll_map() -> &'static Mutex<HashMap<usize, usize>> {
    static MAP: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn scroll_doc_map() -> &'static Mutex<HashMap<usize, usize>> {
    static MAP: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn scroll_ruler_map() -> &'static Mutex<HashMap<usize, usize>> {
    static MAP: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

type RulerState = (usize, usize, usize, f64);

fn ruler_state_map() -> &'static Mutex<HashMap<usize, RulerState>> {
    static MAP: OnceLock<Mutex<HashMap<usize, RulerState>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lm_state_map() -> &'static Mutex<HashMap<usize, (usize, bool)>> {
    static MAP: OnceLock<Mutex<HashMap<usize, (usize, bool)>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

extern "C" fn lm_delegate(this: Id, _cmd: Sel) -> Id {
    lm_state_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|s| s.0))
        .unwrap_or(0) as Id
}

extern "C" fn lm_set_delegate(this: Id, _cmd: Sel, del: Id) {
    if let Ok(mut m) = lm_state_map().lock() {
        m.entry(this as usize).or_insert((0, true)).0 = del as usize;
    }
}

extern "C" fn lm_allows_non_contiguous(this: Id, _cmd: Sel) -> bool {
    lm_state_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|s| s.1))
        .unwrap_or(true)
}

extern "C" fn lm_set_allows_non_contiguous(this: Id, _cmd: Sel, val: bool) {
    if let Ok(mut m) = lm_state_map().lock() {
        m.entry(this as usize).or_insert((0, true)).1 = val;
    }
}

extern "C" fn tv_enclosing_scroll_view(this: Id, _cmd: Sel) -> Id {
    if let Some(sv) = enclosing_scroll_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).copied())
    {
        return sv as Id;
    }
    ptr::null_mut()
}

extern "C" fn scroll_document_view(this: Id, _cmd: Sel) -> Id {
    scroll_doc_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).copied())
        .unwrap_or(0) as Id
}

extern "C" fn scroll_content_view(this: Id, _cmd: Sel) -> Id {
    this
}

extern "C" fn scroll_vertical_ruler(this: Id, _cmd: Sel) -> Id {
    scroll_ruler_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).copied())
        .unwrap_or(0) as Id
}

extern "C" fn scroll_set_vertical_ruler(this: Id, _cmd: Sel, ruler: Id) {
    if !ruler.is_null() {
        let _ = unloved_objc::objc_retain(ruler);
        crate::register_subview_link(this as usize, ruler as usize);
        if let Ok(mut m) = scroll_ruler_map().lock() {
            m.insert(this as usize, ruler as usize);
        }
    }
}

extern "C" fn scroll_ret_one_f64(_this: Id, _cmd: Sel) -> f64 {
    1.0
}

extern "C" fn scroll_noop_f64(_this: Id, _cmd: Sel, _val: f64) {}

extern "C" fn ruler_init_with_scroll(this: Id, _cmd: Sel, sv: Id, orient: usize) -> Id {
    if !this.is_null() {
        if let Ok(mut m) = ruler_state_map().lock() {
            m.insert(this as usize, (sv as usize, orient, 0, 32.0));
        }
    }
    this
}

extern "C" fn ruler_scroll_view(this: Id, _cmd: Sel) -> Id {
    ruler_state_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|s| s.0))
        .unwrap_or(0) as Id
}

extern "C" fn ruler_client_view(this: Id, _cmd: Sel) -> Id {
    ruler_state_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|s| s.2))
        .unwrap_or(0) as Id
}

extern "C" fn ruler_set_client_view(this: Id, _cmd: Sel, v: Id) {
    if let Ok(mut m) = ruler_state_map().lock() {
        m.entry(this as usize).or_insert((0, 1, 0, 32.0)).2 = v as usize;
    }
}

extern "C" fn ruler_thickness(this: Id, _cmd: Sel) -> f64 {
    ruler_state_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|s| s.3))
        .unwrap_or(32.0)
}

extern "C" fn ruler_set_thickness(this: Id, _cmd: Sel, t: f64) {
    if let Ok(mut m) = ruler_state_map().lock() {
        m.entry(this as usize).or_insert((0, 1, 0, 32.0)).3 = t;
    }
}

extern "C" fn scroll_set_document_view(this: Id, _cmd: Sel, doc: Id) {
    if !doc.is_null() {
        let _ = unloved_objc::objc_retain(doc);
        crate::register_subview_link(this as usize, doc as usize);
        if let Ok(mut m) = enclosing_scroll_map().lock() {
            m.insert(doc as usize, this as usize);
        }
        if let Ok(mut m) = scroll_doc_map().lock() {
            m.insert(this as usize, doc as usize);
        }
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

// ---------------------------------------------------------------------------
// NSWindowController / NSDocument / NSDocumentController / NSAppleEventManager
// ---------------------------------------------------------------------------

#[derive(Clone, Default)]
struct WindowControllerState {
    window: usize,
    document: usize,
}

fn wc_map() -> &'static Mutex<HashMap<usize, WindowControllerState>> {
    static MAP: OnceLock<Mutex<HashMap<usize, WindowControllerState>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

extern "C" fn wc_init_with_window(this: Id, _cmd: Sel, window: Id) -> Id {
    wc_set_window(this, ptr::null(), window);
    this
}

extern "C" fn wc_set_window(this: Id, _cmd: Sel, window: Id) {
    if !window.is_null() {
        let _ = unloved_objc::objc_retain(window);
    }
    if let Ok(mut m) = wc_map().lock() {
        m.entry(this as usize).or_default().window = window as usize;
    }
}

extern "C" fn wc_window(this: Id, _cmd: Sel) -> Id {
    wc_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|s| s.window as Id))
        .unwrap_or(ptr::null_mut())
}

extern "C" fn wc_set_document(this: Id, _cmd: Sel, doc: Id) {
    if let Ok(mut m) = wc_map().lock() {
        m.entry(this as usize).or_default().document = doc as usize;
    }
}

extern "C" fn wc_document(this: Id, _cmd: Sel) -> Id {
    wc_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|s| s.document as Id))
        .unwrap_or(ptr::null_mut())
}

extern "C" fn wc_is_window_loaded(this: Id, _cmd: Sel) -> bool {
    !wc_window(this, _cmd).is_null()
}

extern "C" fn wc_content_vc(this: Id, _cmd: Sel) -> Id {
    let win = wc_window(this, _cmd);
    if win.is_null() {
        return ptr::null_mut();
    }
    let send0: extern "C" fn(Id, Sel) -> Id = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    send0(
        win,
        unloved_objc::sel_register_name(c"contentViewController".as_ptr()),
    )
}

extern "C" fn wc_set_content_vc(this: Id, _cmd: Sel, vc: Id) {
    let win = wc_window(this, _cmd);
    if !win.is_null() {
        let send1: extern "C" fn(Id, Sel, Id) = unsafe {
            std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
        };
        send1(
            win,
            unloved_objc::sel_register_name(c"setContentViewController:".as_ptr()),
            vc,
        );
    }
}

extern "C" fn wc_sync_title(this: Id, _cmd: Sel) {
    let win = wc_window(this, _cmd);
    let doc = wc_document(this, _cmd);
    if win.is_null() || doc.is_null() {
        return;
    }
    let send0: extern "C" fn(Id, Sel) -> Id = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    let send1: extern "C" fn(Id, Sel, Id) = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    let name = send0(
        doc,
        unloved_objc::sel_register_name(c"displayName".as_ptr()),
    );
    if !name.is_null() {
        send1(
            win,
            unloved_objc::sel_register_name(c"setTitle:".as_ptr()),
            name,
        );
    }
}

extern "C" fn doc_window_for_sheet(this: Id, _cmd: Sel) -> Id {
    let wc = doc_map()
        .lock()
        .ok()
        .and_then(|m| {
            m.get(&(this as usize))
                .and_then(|s| s.window_controllers.first().copied())
        })
        .unwrap_or(0);
    if wc == 0 {
        return ptr::null_mut();
    }
    wc_window(wc as Id, _cmd)
}

extern "C" fn doc_present_error(_this: Id, _cmd: Sel, err: Id) -> bool {
    if !err.is_null() {
        let send0: extern "C" fn(Id, Sel) -> Id = unsafe {
            std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
        };
        let desc = send0(
            err,
            unloved_objc::sel_register_name(c"localizedDescription".as_ptr()),
        );
        let msg = cf_str_arg(desc).unwrap_or_else(|| "<error>".to_string());
        tracing::warn!("NSDocument presentError: {msg}");
    }
    false
}

extern "C" fn wc_show_window(this: Id, _cmd: Sel, sender: Id) {
    wc_sync_title(this, _cmd);
    let win = wc_window(this, _cmd);
    if !win.is_null() {
        let sel = unloved_objc::sel_register_name(c"makeKeyAndOrderFront:".as_ptr());
        let send: extern "C" fn(Id, Sel, Id) = unsafe {
            std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
        };
        send(win, sel, sender);
    }
}

#[derive(Clone, Default)]
struct DocumentState {
    window_controllers: Vec<usize>,
    file_url: usize,
    file_type: Option<String>,
    display_name: Option<String>,
    change_count: isize,
    pending_content: Option<String>,
}

fn doc_map() -> &'static Mutex<HashMap<usize, DocumentState>> {
    static MAP: OnceLock<Mutex<HashMap<usize, DocumentState>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

extern "C" fn doc_init_with_contents_url(
    this: Id,
    _cmd: Sel,
    url: Id,
    type_name: Id,
    out_err: *mut Id,
) -> Id {
    let doc = doc_init_with_type_error(this, _cmd, type_name, out_err);
    if doc.is_null() {
        return ptr::null_mut();
    }
    if !url.is_null() {
        doc_set_file_url(doc, _cmd, url);
        let cf_path = unloved_corefoundation::cf_url_copy_file_system_path(url.cast(), 0);
        if !cf_path.is_null() {
            let path_opt = unloved_corefoundation::cfstring_to_rust(cf_path);
            unloved_corefoundation::cf_release(cf_path.cast());
            if let Some(path) = path_opt {
                if let Some(name) = std::path::Path::new(&path)
                    .file_name()
                    .and_then(|n| n.to_str())
                {
                    let cf_name = cfstring_from_str(name);
                    doc_set_display_name(doc, _cmd, cf_name.cast_mut().cast());
                    unloved_corefoundation::cf_release(cf_name.cast());
                }
                let content = std::fs::read_to_string(&path).unwrap_or_default();
                if let Ok(mut m) = doc_map().lock() {
                    m.entry(doc as usize).or_default().pending_content = Some(content);
                }
            }
        }
    }
    doc
}

extern "C" fn doc_read_from_url_noop(
    _this: Id,
    _cmd: Sel,
    _url: Id,
    _type_name: Id,
    _out_err: *mut Id,
) -> bool {
    true
}

pub(crate) fn open_document_with_url(_dc: Id, url: Id, display: bool) -> Id {
    let resolved = resolve_primary_doc_class_from_bundle();
    let doc_cls = if !resolved.is_null() {
        resolved
    } else {
        unsafe { unloved_objc::objc_get_class(c"NSDocument".as_ptr()) }
    };
    if doc_cls.is_null() {
        return ptr::null_mut();
    }
    let inst = unloved_objc::objc_alloc_instance(doc_cls.cast());
    let type_name = doc_ctrl_type_for_url(_dc, ptr::null(), url, ptr::null_mut());
    let mut err: Id = ptr::null_mut();
    let doc = doc_init_with_contents_url(
        inst,
        unloved_objc::sel_register_name(c"initWithContentsOfURL:ofType:error:".as_ptr()),
        url,
        type_name,
        &mut err,
    );
    if doc.is_null() {
        return ptr::null_mut();
    }
    doc_ctrl_add_document(_dc, ptr::null(), doc);
    let mc_sel = unloved_objc::sel_register_name(c"makeWindowControllers".as_ptr());
    let send_mc: extern "C" fn(Id, Sel) = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    send_mc(doc, mc_sel);
    if display {
        let show_sel = unloved_objc::sel_register_name(c"showWindows".as_ptr());
        let send_show: extern "C" fn(Id, Sel) = unsafe {
            std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
        };
        send_show(doc, show_sel);
    }
    doc
}

extern "C" fn doc_ctrl_type_for_url(_this: Id, _cmd: Sel, url: Id, _out_err: *mut Id) -> Id {
    let ext = if !url.is_null() {
        let cf_path = unloved_corefoundation::cf_url_copy_file_system_path(url.cast(), 0);
        if cf_path.is_null() {
            None
        } else {
            let path_opt = unloved_corefoundation::cfstring_to_rust(cf_path);
            unloved_corefoundation::cf_release(cf_path.cast());
            path_opt.and_then(|p| {
                std::path::Path::new(&p)
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.to_ascii_lowercase())
            })
        }
    } else {
        None
    };
    let uti = match ext.as_deref() {
        Some("txt") | Some("text") | Some("log") => "public.plain-text",
        Some("md") | Some("markdown") => "net.daringfireball.markdown",
        Some("json") => "public.json",
        Some("xml") => "public.xml",
        Some("html") | Some("htm") => "public.html",
        Some("swift") => "public.swift-source",
        Some("rs") => "public.source-code",
        Some("py") => "public.python-script",
        _ => "public.plain-text",
    };
    cfstring_from_str(uti).cast_mut().cast()
}

extern "C" fn doc_ctrl_make_doc_with_url(
    this: Id,
    _cmd: Sel,
    url: Id,
    type_name: Id,
    out_err: *mut Id,
) -> Id {
    let resolved = resolve_primary_doc_class_from_bundle();
    let doc_cls = if !resolved.is_null() {
        resolved
    } else {
        unsafe { unloved_objc::objc_get_class(c"NSDocument".as_ptr()) }
    };
    if doc_cls.is_null() {
        return ptr::null_mut();
    }
    let inst = unloved_objc::objc_alloc_instance(doc_cls.cast());
    let _ = this;
    doc_init_with_contents_url(
        inst,
        unloved_objc::sel_register_name(c"initWithContentsOfURL:ofType:error:".as_ptr()),
        url,
        type_name,
        out_err,
    )
}

extern "C" fn doc_ctrl_open_doc_with_url(
    this: Id,
    _cmd: Sel,
    url: Id,
    display: bool,
    completion: *const std::ffi::c_void,
) {
    #[repr(C)]
    struct BlockLiteral {
        isa: *const std::ffi::c_void,
        flags: i32,
        reserved: i32,
        invoke: extern "C" fn(*const BlockLiteral, Id, bool, Id),
    }
    let doc = open_document_with_url(this, url, display);
    if !completion.is_null() {
        let blk = completion.cast::<BlockLiteral>();
        unsafe {
            ((*blk).invoke)(blk, doc, false, ptr::null_mut());
        }
    }
}

pub(crate) fn call_view_did_load_once(vc: Id) {
    if vc.is_null() {
        return;
    }
    let first_load = vc_view_did_load_called()
        .lock()
        .ok()
        .map(|mut s| s.insert(vc as usize))
        .unwrap_or(false);
    if first_load {
        let send0: extern "C" fn(Id, Sel) = unsafe {
            std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
        };
        send0(vc, unloved_objc::sel_register_name(c"viewDidLoad".as_ptr()));
    }
}

extern "C" fn doc_init_with_type_error(
    this: Id,
    _cmd: Sel,
    type_name: Id,
    _out_err: *mut Id,
) -> Id {
    let send_init: extern "C" fn(Id, Sel) -> Id = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    let doc = send_init(this, unloved_objc::sel_register_name(c"init".as_ptr()));
    if doc.is_null() {
        return ptr::null_mut();
    }
    let ft = cf_str_arg(type_name);
    if let Ok(mut m) = doc_map().lock() {
        m.entry(doc as usize).or_default().file_type = ft;
    }
    doc
}

extern "C" fn doc_add_window_controller(this: Id, _cmd: Sel, wc: Id) {
    if wc.is_null() {
        return;
    }
    let _ = unloved_objc::objc_retain(wc);
    wc_set_document(wc, ptr::null(), this);
    if let Ok(mut m) = doc_map().lock() {
        let st = m.entry(this as usize).or_default();
        if !st.window_controllers.contains(&(wc as usize)) {
            st.window_controllers.push(wc as usize);
        }
    }
}

extern "C" fn doc_remove_window_controller(this: Id, _cmd: Sel, wc: Id) {
    if let Ok(mut m) = doc_map().lock() {
        if let Some(st) = m.get_mut(&(this as usize)) {
            st.window_controllers.retain(|&x| x != wc as usize);
        }
    }
}

extern "C" fn doc_window_controllers(this: Id, _cmd: Sel) -> Id {
    let ptrs: Vec<*const std::ffi::c_void> = doc_map()
        .lock()
        .ok()
        .and_then(|m| {
            m.get(&(this as usize)).map(|s| {
                s.window_controllers
                    .iter()
                    .map(|&p| p as *const _)
                    .collect()
            })
        })
        .unwrap_or_default();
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

extern "C" fn doc_show_windows(this: Id, _cmd: Sel) {
    let wcs: Vec<usize> = doc_map()
        .lock()
        .ok()
        .and_then(|m| {
            m.get(&(this as usize))
                .map(|s| s.window_controllers.clone())
        })
        .unwrap_or_default();
    let sel = unloved_objc::sel_register_name(c"showWindow:".as_ptr());
    let send: extern "C" fn(Id, Sel, Id) = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    for &wc in &wcs {
        send(wc as Id, sel, this);
    }
    let content = doc_map().lock().ok().and_then(|m| {
        m.get(&(this as usize))
            .and_then(|s| s.pending_content.clone())
    });
    if let Some(content) = content {
        let send0: extern "C" fn(Id, Sel) -> Id = unsafe {
            std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
        };
        let ts_sel = unloved_objc::sel_register_name(c"textStorage".as_ptr());
        let ts = if unloved_objc::objc_lookup_imp_quiet(this, ts_sel) != 0 {
            send0(this, ts_sel)
        } else {
            ptr::null_mut()
        };
        if !ts.is_null() {
            if let Ok(mut m) = text_storage_states().lock() {
                m.entry(ts as usize).or_default().text = content.clone();
            }
            sync_text_storage_to_views(ts as usize);
        } else {
            // Fall back to updating every text view belonging to this document's window.
            let mut win_views = Vec::new();
            for wc in &wcs {
                let win = wc_window(*wc as Id, ptr::null());
                if !win.is_null() {
                    let cv = crate::window::nswindow_content_view(win, ptr::null());
                    if !cv.is_null() {
                        win_views.push(cv as usize);
                    }
                }
            }
            for cv in win_views {
                crate::view_renderer::set_text_on_descendant_text_views(cv, &content);
            }
        }
    }
}

extern "C" fn doc_display_name(this: Id, _cmd: Sel) -> Id {
    let name = doc_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).and_then(|s| s.display_name.clone()))
        .unwrap_or_else(|| "Untitled".to_string());
    cfstring_from_str(&name).cast_mut().cast()
}

extern "C" fn doc_set_display_name(this: Id, _cmd: Sel, name: Id) {
    if let Ok(mut m) = doc_map().lock() {
        m.entry(this as usize).or_default().display_name = cf_str_arg(name);
    }
}

extern "C" fn doc_file_url(this: Id, _cmd: Sel) -> Id {
    doc_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|s| s.file_url as Id))
        .unwrap_or(ptr::null_mut())
}

extern "C" fn doc_set_file_url(this: Id, _cmd: Sel, url: Id) {
    if !url.is_null() {
        let _ = unloved_objc::objc_retain(url);
    }
    if let Ok(mut m) = doc_map().lock() {
        m.entry(this as usize).or_default().file_url = url as usize;
    }
}

extern "C" fn doc_file_type(this: Id, _cmd: Sel) -> Id {
    let ft = doc_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).and_then(|s| s.file_type.clone()))
        .unwrap_or_else(|| "public.plain-text".to_string());
    cfstring_from_str(&ft).cast_mut().cast()
}

extern "C" fn doc_set_file_type(this: Id, _cmd: Sel, ft: Id) {
    if let Ok(mut m) = doc_map().lock() {
        m.entry(this as usize).or_default().file_type = cf_str_arg(ft);
    }
}

extern "C" fn doc_is_edited(this: Id, _cmd: Sel) -> bool {
    doc_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|s| s.change_count != 0))
        .unwrap_or(false)
}

extern "C" fn doc_update_change_count(this: Id, _cmd: Sel, change: isize) {
    if let Ok(mut m) = doc_map().lock() {
        let st = m.entry(this as usize).or_default();
        if change == 2 {
            // NSChangeCleared
            st.change_count = 0;
        } else {
            st.change_count = st.change_count.saturating_add(1);
        }
    }
}

#[derive(Default)]
struct DocControllerState {
    shared: usize,
    documents: Vec<usize>,
    autosaving_delay: f64,
}

fn doc_controller_state() -> &'static Mutex<DocControllerState> {
    static STATE: OnceLock<Mutex<DocControllerState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(DocControllerState::default()))
}

extern "C" fn doc_ctrl_shared(cls: Id, _cmd: Sel) -> Id {
    let base_cls = unsafe { unloved_objc::objc_get_class(c"NSDocumentController".as_ptr()) };
    if let Ok(st) = doc_controller_state().lock() {
        if st.shared != 0 {
            let cur_cls = unloved_objc::object_get_class(st.shared as Id);
            if cls.is_null() || cls.cast() == base_cls || cur_cls == cls.cast() {
                return st.shared as Id;
            }
        }
    }
    let inst = unloved_objc::objc_alloc_instance(cls.cast());
    let init_sel = unloved_objc::sel_register_name(c"init".as_ptr());
    let send: extern "C" fn(Id, Sel) -> Id = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    let inited = send(inst, init_sel);
    let obj = if inited.is_null() { inst } else { inited };
    if let Ok(mut st) = doc_controller_state().lock() {
        st.shared = obj as usize;
        return st.shared as Id;
    }
    obj
}

extern "C" fn doc_ctrl_init(this: Id, _cmd: Sel) -> Id {
    if let Ok(mut st) = doc_controller_state().lock() {
        if st.shared == 0 {
            st.shared = this as usize;
        }
    }
    this
}

extern "C" fn doc_ctrl_documents(_this: Id, _cmd: Sel) -> Id {
    let ptrs: Vec<*const std::ffi::c_void> = doc_controller_state()
        .lock()
        .ok()
        .map(|s| s.documents.iter().map(|&p| p as *const _).collect())
        .unwrap_or_default();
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

extern "C" fn doc_ctrl_add_document(_this: Id, _cmd: Sel, doc: Id) {
    if doc.is_null() {
        return;
    }
    let _ = unloved_objc::objc_retain(doc);
    if let Ok(mut s) = doc_controller_state().lock() {
        if !s.documents.contains(&(doc as usize)) {
            s.documents.push(doc as usize);
        }
    }
}

extern "C" fn doc_ctrl_remove_document(_this: Id, _cmd: Sel, doc: Id) {
    if let Ok(mut s) = doc_controller_state().lock() {
        s.documents.retain(|&p| p != doc as usize);
    }
}

extern "C" fn doc_ctrl_current_document(_this: Id, _cmd: Sel) -> Id {
    doc_controller_state()
        .lock()
        .ok()
        .and_then(|s| s.documents.last().map(|&p| p as Id))
        .unwrap_or(ptr::null_mut())
}

extern "C" fn doc_ctrl_default_type(_this: Id, _cmd: Sel) -> Id {
    cfstring_from_str("public.plain-text").cast_mut().cast()
}

extern "C" fn doc_ctrl_set_autosaving(_this: Id, _cmd: Sel, delay: f64) {
    if let Ok(mut s) = doc_controller_state().lock() {
        s.autosaving_delay = delay;
    }
}

extern "C" fn doc_ctrl_autosaving(_this: Id, _cmd: Sel) -> f64 {
    doc_controller_state()
        .lock()
        .map(|s| s.autosaving_delay)
        .unwrap_or(0.0)
}

fn resolve_objc_class_name(raw_name: &str) -> *mut unloved_objc::ObjcClass {
    if let Ok(c) = std::ffi::CString::new(raw_name) {
        let p = unsafe { unloved_objc::objc_get_class(c.as_ptr()) };
        if !p.is_null() {
            return p;
        }
    }
    if let Some((module, cls)) = raw_name.split_once('.') {
        let mangled = format!("_TtC{}{}{}{}", module.len(), module, cls.len(), cls);
        if let Ok(c) = std::ffi::CString::new(mangled) {
            let p = unsafe { unloved_objc::objc_get_class(c.as_ptr()) };
            if !p.is_null() {
                return p;
            }
        }
    }
    ptr::null_mut()
}

fn resolve_primary_doc_class_from_bundle() -> *mut unloved_objc::ObjcClass {
    let bundle_cls = unsafe { unloved_objc::objc_get_class(c"NSBundle".as_ptr()) };
    if !bundle_cls.is_null() {
        let send0: extern "C" fn(Id, Sel) -> Id = unsafe {
            std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
        };
        let main_bundle = send0(
            bundle_cls.cast(),
            unloved_objc::sel_register_name(c"mainBundle".as_ptr()),
        );
        if !main_bundle.is_null() {
            let info = send0(
                main_bundle,
                unloved_objc::sel_register_name(c"infoDictionary".as_ptr()),
            );
            if !info.is_null() && unloved_corefoundation::is_cf_object(info.cast()) {
                let key = cfstring_from_str("CFBundleDocumentTypes");
                let doc_types =
                    unloved_corefoundation::cf_dictionary_get_value(info.cast(), key.cast());
                if !doc_types.is_null() && unloved_corefoundation::is_cf_object(doc_types) {
                    let count = unloved_corefoundation::cf_array_get_count(doc_types);
                    let cls_key = cfstring_from_str("NSDocumentClass");
                    for i in 0..count {
                        let entry =
                            unloved_corefoundation::cf_array_get_value_at_index(doc_types, i);
                        if !entry.is_null() && unloved_corefoundation::is_cf_object(entry) {
                            let val = unloved_corefoundation::cf_dictionary_get_value(
                                entry,
                                cls_key.cast(),
                            );
                            if let Some(name) = cfstring_to_rust_local(val.cast_mut().cast()) {
                                let resolved = resolve_objc_class_name(&name);
                                if !resolved.is_null() {
                                    return resolved;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    ptr::null_mut()
}

extern "C" fn doc_ctrl_make_untitled(_this: Id, _cmd: Sel, type_name: Id, out_err: *mut Id) -> Id {
    let resolved = resolve_primary_doc_class_from_bundle();
    let doc_cls = if !resolved.is_null() {
        resolved
    } else {
        unsafe { unloved_objc::objc_get_class(c"NSDocument".as_ptr()) }
    };
    if doc_cls.is_null() {
        return ptr::null_mut();
    }
    let inst = unloved_objc::objc_alloc_instance(doc_cls.cast());
    let sel = unloved_objc::sel_register_name(c"initWithType:error:".as_ptr());
    let send: extern "C" fn(Id, Sel, Id, *mut Id) -> Id = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    send(inst, sel, type_name, out_err)
}

extern "C" fn doc_ctrl_open_untitled(this: Id, _cmd: Sel, display: bool, out_err: *mut Id) -> Id {
    let send1: extern "C" fn(Id, Sel) -> Id = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    let send2: extern "C" fn(Id, Sel, Id, *mut Id) -> Id = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    let send_add: extern "C" fn(Id, Sel, Id) = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    let def_type = send1(
        this,
        unloved_objc::sel_register_name(c"defaultType".as_ptr()),
    );
    let doc = send2(
        this,
        unloved_objc::sel_register_name(c"makeUntitledDocumentOfType:error:".as_ptr()),
        def_type,
        out_err,
    );
    if doc.is_null() {
        return ptr::null_mut();
    }
    send_add(
        this,
        unloved_objc::sel_register_name(c"addDocument:".as_ptr()),
        doc,
    );
    let _ = send1(
        doc,
        unloved_objc::sel_register_name(c"makeWindowControllers".as_ptr()),
    );
    if display {
        let _ = send1(
            doc,
            unloved_objc::sel_register_name(c"showWindows".as_ptr()),
        );
    }
    doc
}

extern "C" fn doc_ctrl_new_document(this: Id, _cmd: Sel, _sender: Id) {
    let send: extern "C" fn(Id, Sel, bool, *mut Id) -> Id = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    let mut err: Id = ptr::null_mut();
    let _ = send(
        this,
        unloved_objc::sel_register_name(c"openUntitledDocumentAndDisplay:error:".as_ptr()),
        true,
        &raw mut err,
    );
}

fn menu_items_map() -> &'static Mutex<HashMap<usize, Vec<usize>>> {
    static MAP: OnceLock<Mutex<HashMap<usize, Vec<usize>>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn menu_item_submenus() -> &'static Mutex<HashMap<usize, usize>> {
    static MAP: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn menu_item_rep_objs() -> &'static Mutex<HashMap<usize, usize>> {
    static MAP: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

extern "C" fn nsmenu_item_at_index(this: Id, _cmd: Sel, idx: isize) -> Id {
    if idx < 0 {
        return ptr::null_mut();
    }
    menu_items_map()
        .lock()
        .ok()
        .and_then(|m| {
            m.get(&(this as usize))
                .and_then(|v| v.get(idx as usize).copied())
        })
        .unwrap_or(0) as Id
}

extern "C" fn nsmenu_items(this: Id, _cmd: Sel) -> Id {
    let ptrs: Vec<*const std::ffi::c_void> = menu_items_map()
        .lock()
        .ok()
        .and_then(|m| {
            m.get(&(this as usize))
                .map(|v| v.iter().map(|&p| p as *const _).collect())
        })
        .unwrap_or_default();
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

extern "C" fn nsmenu_set_items(this: Id, _cmd: Sel, arr: Id) {
    let mut new_items = Vec::new();
    if let Some(unloved_corefoundation::CfPayload::Array(items)) =
        unsafe { unloved_corefoundation::cf_payload_ref(arr.cast()) }
    {
        for &it in items {
            if it != 0 {
                let _ = unloved_objc::objc_retain(it as Id);
                new_items.push(it);
            }
        }
    }
    if let Ok(mut m) = menu_items_map().lock() {
        m.insert(this as usize, new_items);
    }
}

extern "C" fn nsmenu_add_item(this: Id, _cmd: Sel, item: Id) {
    if item.is_null() {
        return;
    }
    let _ = unloved_objc::objc_retain(item);
    if let Ok(mut m) = menu_items_map().lock() {
        m.entry(this as usize).or_default().push(item as usize);
    }
}

extern "C" fn nsmenu_insert_item_at_index(this: Id, _cmd: Sel, item: Id, idx: isize) {
    if item.is_null() || idx < 0 {
        return;
    }
    let _ = unloved_objc::objc_retain(item);
    if let Ok(mut m) = menu_items_map().lock() {
        let v = m.entry(this as usize).or_default();
        let pos = (idx as usize).min(v.len());
        v.insert(pos, item as usize);
    }
}

extern "C" fn nsmenu_remove_all_items(this: Id, _cmd: Sel) {
    if let Ok(mut m) = menu_items_map().lock() {
        m.entry(this as usize).or_default().clear();
    }
}

extern "C" fn nsmenu_item_with_tag(this: Id, _cmd: Sel, tag: isize) -> Id {
    let items: Vec<usize> = menu_items_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).cloned())
        .unwrap_or_default();
    for id in items {
        if crate::view_renderer::get_props(id).tag == tag {
            return id as Id;
        }
    }
    ptr::null_mut()
}

extern "C" fn nsmenu_item_with_title(this: Id, _cmd: Sel, title: Id) -> Id {
    let Some(target) = cf_str_arg(title) else {
        return ptr::null_mut();
    };
    let items: Vec<usize> = menu_items_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).cloned())
        .unwrap_or_default();
    for id in items {
        if crate::view_renderer::get_props(id).title.as_deref() == Some(target.as_str()) {
            return id as Id;
        }
    }
    ptr::null_mut()
}

extern "C" fn nsmenu_index_of_item_target_action(
    this: Id,
    _cmd: Sel,
    target: Id,
    action: Sel,
) -> isize {
    let items: Vec<usize> = menu_items_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).cloned())
        .unwrap_or_default();
    for (i, id) in items.into_iter().enumerate() {
        let p = crate::view_renderer::get_props(id);
        if (target.is_null() || p.target == target as usize)
            && (action.is_null() || p.action == action as usize)
        {
            return i as isize;
        }
    }
    -1
}

extern "C" fn nsmenu_item_init_with_title_action_ke(
    this: Id,
    _cmd: Sel,
    title: Id,
    action: Sel,
    _ke: Id,
) -> Id {
    let t = cf_str_arg(title);
    crate::view_renderer::update_props(this as usize, |p| {
        p.title = t;
        p.action = action as usize;
    });
    this
}

extern "C" fn nsmenu_item_separator(cls: Id, _cmd: Sel) -> Id {
    unloved_objc::objc_alloc_instance(cls.cast())
}

extern "C" fn nsmenu_item_set_submenu(this: Id, _cmd: Sel, sub: Id) {
    if !sub.is_null() {
        let _ = unloved_objc::objc_retain(sub);
    }
    if let Ok(mut m) = menu_item_submenus().lock() {
        m.insert(this as usize, sub as usize);
    }
}

extern "C" fn nsmenu_item_submenu(this: Id, _cmd: Sel) -> Id {
    menu_item_submenus()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).copied())
        .unwrap_or(0) as Id
}

extern "C" fn nsmenu_item_set_rep_obj(this: Id, _cmd: Sel, obj: Id) {
    if !obj.is_null() {
        let _ = unloved_objc::objc_retain(obj);
    }
    if let Ok(mut m) = menu_item_rep_objs().lock() {
        m.insert(this as usize, obj as usize);
    }
}

extern "C" fn nsmenu_item_rep_obj(this: Id, _cmd: Sel) -> Id {
    menu_item_rep_objs()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).copied())
        .unwrap_or(0) as Id
}

extern "C" fn apple_event_mgr_shared(cls: Id, _cmd: Sel) -> Id {
    static AEM: OnceLock<usize> = OnceLock::new();
    let addr = cls as usize;
    *AEM.get_or_init(|| unloved_objc::objc_alloc_instance(addr as _) as usize) as Id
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

extern "C" fn ctrl_set_integer_value(this: Id, _cmd: Sel, val: isize) {
    crate::view_renderer::update_props(this as usize, |p| p.string_value = Some(val.to_string()));
}

extern "C" fn ctrl_integer_value(this: Id, _cmd: Sel) -> isize {
    crate::view_renderer::get_props(this as usize)
        .string_value
        .and_then(|s| s.trim().parse::<isize>().ok())
        .unwrap_or(0)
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
    if vc_views()
        .lock()
        .ok()
        .map(|m| m.contains_key(&key))
        .unwrap_or(false)
    {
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
        let first_load = vc_view_did_load_called()
            .lock()
            .ok()
            .map(|mut s| s.insert(key))
            .unwrap_or(false);
        if first_load {
            let vdl_sel = unloved_objc::sel_register_name(c"viewDidLoad".as_ptr());
            send0(this, vdl_sel);
        }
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
    let first_load = vc_view_did_load_called()
        .lock()
        .ok()
        .map(|mut s| s.insert(key))
        .unwrap_or(false);
    if first_load {
        let vdl_sel = unloved_objc::sel_register_name(c"viewDidLoad".as_ptr());
        send0(this, vdl_sel);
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

extern "C" fn nsvc_view_if_loaded(this: Id, _cmd: Sel) -> Id {
    vc_views()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).copied())
        .unwrap_or(0) as Id
}

extern "C" fn nsvc_is_view_loaded(this: Id, _cmd: Sel) -> bool {
    vc_views()
        .lock()
        .ok()
        .map(|m| m.contains_key(&(this as usize)))
        .unwrap_or(false)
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

    #[derive(Default)]
    struct VcExtraState {
        identifier: usize,
        title: usize,
        represented_object: usize,
        parent: usize,
        children: Vec<usize>,
        preferred_size: unloved_coregraphics::CGSize,
    }

    fn vc_extra_map() -> &'static Mutex<HashMap<usize, VcExtraState>> {
        static MAP: OnceLock<Mutex<HashMap<usize, VcExtraState>>> = OnceLock::new();
        MAP.get_or_init(|| Mutex::new(HashMap::new()))
    }

    extern "C" fn nsvc_set_identifier(this: Id, _cmd: Sel, ident: Id) {
        if !ident.is_null() {
            let _ = unloved_objc::objc_retain(ident);
        }
        if let Ok(mut m) = vc_extra_map().lock() {
            m.entry(this as usize).or_default().identifier = ident as usize;
        }
    }

    extern "C" fn nsvc_identifier(this: Id, _cmd: Sel) -> Id {
        vc_extra_map()
            .lock()
            .ok()
            .and_then(|m| m.get(&(this as usize)).map(|e| e.identifier))
            .unwrap_or(0) as Id
    }

    extern "C" fn nsvc_set_title(this: Id, _cmd: Sel, title: Id) {
        if !title.is_null() {
            let _ = unloved_objc::objc_retain(title);
        }
        if let Ok(mut m) = vc_extra_map().lock() {
            m.entry(this as usize).or_default().title = title as usize;
        }
    }

    extern "C" fn nsvc_title(this: Id, _cmd: Sel) -> Id {
        vc_extra_map()
            .lock()
            .ok()
            .and_then(|m| m.get(&(this as usize)).map(|e| e.title))
            .unwrap_or(0) as Id
    }

    extern "C" fn nsvc_set_represented(this: Id, _cmd: Sel, obj: Id) {
        if !obj.is_null() {
            let _ = unloved_objc::objc_retain(obj);
        }
        if let Ok(mut m) = vc_extra_map().lock() {
            m.entry(this as usize).or_default().represented_object = obj as usize;
        }
    }

    extern "C" fn nsvc_represented(this: Id, _cmd: Sel) -> Id {
        vc_extra_map()
            .lock()
            .ok()
            .and_then(|m| m.get(&(this as usize)).map(|e| e.represented_object))
            .unwrap_or(0) as Id
    }

    extern "C" fn nsvc_parent(this: Id, _cmd: Sel) -> Id {
        vc_extra_map()
            .lock()
            .ok()
            .and_then(|m| m.get(&(this as usize)).map(|e| e.parent))
            .unwrap_or(0) as Id
    }

    extern "C" fn nsvc_add_child(this: Id, _cmd: Sel, child: Id) {
        if child.is_null() {
            return;
        }
        let _ = unloved_objc::objc_retain(child);
        if let Ok(mut m) = vc_extra_map().lock() {
            let st = m.entry(this as usize).or_default();
            if !st.children.contains(&(child as usize)) {
                st.children.push(child as usize);
            }
            m.entry(child as usize).or_default().parent = this as usize;
        }
    }

    extern "C" fn nsvc_insert_child(this: Id, _cmd: Sel, child: Id, idx: isize) {
        if child.is_null() {
            return;
        }
        let _ = unloved_objc::objc_retain(child);
        if let Ok(mut m) = vc_extra_map().lock() {
            let st = m.entry(this as usize).or_default();
            st.children.retain(|&c| c != child as usize);
            let at = (idx.max(0) as usize).min(st.children.len());
            st.children.insert(at, child as usize);
            m.entry(child as usize).or_default().parent = this as usize;
        }
    }

    extern "C" fn nsvc_remove_from_parent(this: Id, _cmd: Sel) {
        let parent = vc_extra_map()
            .lock()
            .ok()
            .map(|mut m| {
                let p = m.entry(this as usize).or_default().parent;
                m.entry(this as usize).or_default().parent = 0;
                if p != 0 {
                    if let Some(ps) = m.get_mut(&p) {
                        ps.children.retain(|&c| c != this as usize);
                    }
                }
                p
            })
            .unwrap_or(0);
        let _ = parent;
    }

    extern "C" fn nsvc_children(this: Id, _cmd: Sel) -> Id {
        let list: Vec<*const std::ffi::c_void> = vc_extra_map()
            .lock()
            .ok()
            .and_then(|m| m.get(&(this as usize)).map(|e| e.children.clone()))
            .unwrap_or_default()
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
            .cast_mut()
            .cast()
        }
    }

    extern "C" fn nsvc_set_preferred_size(this: Id, _cmd: Sel, sz: unloved_coregraphics::CGSize) {
        if let Ok(mut m) = vc_extra_map().lock() {
            m.entry(this as usize).or_default().preferred_size = sz;
        }
    }

    extern "C" fn nsvc_preferred_size(this: Id, _cmd: Sel) -> unloved_coregraphics::CGSize {
        vc_extra_map()
            .lock()
            .ok()
            .and_then(|m| m.get(&(this as usize)).map(|e| e.preferred_size))
            .unwrap_or(unloved_coregraphics::CGSize {
                width: 0.0,
                height: 0.0,
            })
    }

    #[derive(Default)]
    struct TabVcState {
        tab_view: usize,
        items: Vec<usize>,
        selected_index: isize,
        tab_style: isize,
    }

    fn tab_vc_map() -> &'static Mutex<HashMap<usize, TabVcState>> {
        static MAP: OnceLock<Mutex<HashMap<usize, TabVcState>>> = OnceLock::new();
        MAP.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn tab_vc_ensure_tab_view(this: Id) -> Id {
        let existing = tab_vc_map()
            .lock()
            .ok()
            .and_then(|m| m.get(&(this as usize)).map(|s| s.tab_view))
            .unwrap_or(0);
        if existing != 0 {
            return existing as Id;
        }
        let tv_cls = unsafe { unloved_objc::objc_get_class(c"NSTabView".as_ptr()) };
        let tv = unloved_objc::objc_alloc_instance(tv_cls);
        if !tv.is_null() {
            if let Ok(mut m) = tab_vc_map().lock() {
                m.entry(this as usize).or_default().tab_view = tv as usize;
            }
        }
        tv
    }

    extern "C" fn tab_vc_tab_view(this: Id, _cmd: Sel) -> Id {
        tab_vc_ensure_tab_view(this)
    }

    extern "C" fn tab_vc_set_tab_view(this: Id, _cmd: Sel, tv: Id) {
        if !tv.is_null() {
            let _ = unloved_objc::objc_retain(tv);
        }
        if let Ok(mut m) = tab_vc_map().lock() {
            m.entry(this as usize).or_default().tab_view = tv as usize;
        }
    }

    extern "C" fn tab_vc_items(this: Id, _cmd: Sel) -> Id {
        let list: Vec<*const std::ffi::c_void> = tab_vc_map()
            .lock()
            .ok()
            .and_then(|m| m.get(&(this as usize)).map(|s| s.items.clone()))
            .unwrap_or_default()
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
            .cast_mut()
            .cast()
        }
    }

    extern "C" fn tab_vc_set_items(this: Id, _cmd: Sel, arr: Id) {
        let mut items = Vec::new();
        if !arr.is_null() {
            let n = unloved_corefoundation::cf_array_get_count(arr.cast());
            for i in 0..n {
                let item = unloved_corefoundation::cf_array_get_value_at_index(arr.cast(), i);
                if !item.is_null() {
                    let _ = unloved_objc::objc_retain(item.cast_mut().cast());
                    items.push(item as usize);
                }
            }
        }
        if let Ok(mut m) = tab_vc_map().lock() {
            m.entry(this as usize).or_default().items = items;
        }
    }

    extern "C" fn tab_view_item_with_vc(cls: Id, _cmd: Sel, vc: Id) -> Id {
        let cls_ptr = if cls.is_null() {
            unsafe { unloved_objc::objc_get_class(c"NSTabViewItem".as_ptr()) }
        } else {
            cls.cast()
        };
        let item = unloved_objc::objc_alloc_instance(cls_ptr);
        if !item.is_null() && !vc.is_null() {
            let send0: extern "C" fn(Id, Sel) -> Id = unsafe {
                std::mem::transmute(
                    unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize,
                )
            };
            let view = send0(vc, unloved_objc::sel_register_name(c"view".as_ptr()));
            if !view.is_null() {
                let _ = unloved_objc::objc_retain(view);
            }
            if let Ok(mut m) = tab_items_map().lock() {
                m.insert(
                    item as usize,
                    TabViewItemState {
                        label: None,
                        view: view as usize,
                    },
                );
            }
        }
        item
    }

    extern "C" fn tab_vc_add_item(this: Id, _cmd: Sel, item: Id) {
        if item.is_null() {
            return;
        }
        let _ = unloved_objc::objc_retain(item);
        if let Ok(mut m) = tab_vc_map().lock() {
            let st = m.entry(this as usize).or_default();
            if !st.items.contains(&(item as usize)) {
                st.items.push(item as usize);
            }
        }
    }

    extern "C" fn tab_vc_insert_item(this: Id, _cmd: Sel, item: Id, idx: isize) {
        if item.is_null() {
            return;
        }
        let _ = unloved_objc::objc_retain(item);
        if let Ok(mut m) = tab_vc_map().lock() {
            let st = m.entry(this as usize).or_default();
            st.items.retain(|&x| x != item as usize);
            let at = (idx.max(0) as usize).min(st.items.len());
            st.items.insert(at, item as usize);
        }
    }

    extern "C" fn tab_vc_remove_item(this: Id, _cmd: Sel, item: Id) {
        if let Ok(mut m) = tab_vc_map().lock() {
            if let Some(st) = m.get_mut(&(this as usize)) {
                st.items.retain(|&x| x != item as usize);
            }
        }
    }

    extern "C" fn tab_vc_selected_index(this: Id, _cmd: Sel) -> isize {
        tab_vc_map()
            .lock()
            .ok()
            .and_then(|m| m.get(&(this as usize)).map(|s| s.selected_index))
            .unwrap_or(0)
    }

    extern "C" fn tab_vc_set_selected_index(this: Id, _cmd: Sel, idx: isize) {
        if let Ok(mut m) = tab_vc_map().lock() {
            m.entry(this as usize).or_default().selected_index = idx;
        }
    }

    extern "C" fn tab_vc_tab_style(this: Id, _cmd: Sel) -> isize {
        tab_vc_map()
            .lock()
            .ok()
            .and_then(|m| m.get(&(this as usize)).map(|s| s.tab_style))
            .unwrap_or(0)
    }

    extern "C" fn tab_vc_set_tab_style(this: Id, _cmd: Sel, style: isize) {
        if let Ok(mut m) = tab_vc_map().lock() {
            m.entry(this as usize).or_default().tab_style = style;
        }
    }

    fn accessory_hidden_map() -> &'static Mutex<HashMap<usize, bool>> {
        static MAP: OnceLock<Mutex<HashMap<usize, bool>>> = OnceLock::new();
        MAP.get_or_init(|| Mutex::new(HashMap::new()))
    }

    extern "C" fn accessory_set_hidden(this: Id, _cmd: Sel, hidden: bool) {
        if let Ok(mut m) = accessory_hidden_map().lock() {
            m.insert(this as usize, hidden);
        }
    }

    extern "C" fn accessory_is_hidden(this: Id, _cmd: Sel) -> bool {
        accessory_hidden_map()
            .lock()
            .ok()
            .and_then(|m| m.get(&(this as usize)).copied())
            .unwrap_or(false)
    }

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
            ("viewWillDisappear", objc_noop_void as *const () as usize),
            ("viewDidDisappear", objc_noop_void as *const () as usize),
            ("view", nsvc_view as *const () as usize),
            ("viewIfLoaded", nsvc_view_if_loaded as *const () as usize),
            ("isViewLoaded", nsvc_is_view_loaded as *const () as usize),
            ("setView:", nsvc_set_view as *const () as usize),
            ("identifier", nsvc_identifier as *const () as usize),
            ("setIdentifier:", nsvc_set_identifier as *const () as usize),
            ("title", nsvc_title as *const () as usize),
            ("setTitle:", nsvc_set_title as *const () as usize),
            ("representedObject", nsvc_represented as *const () as usize),
            (
                "setRepresentedObject:",
                nsvc_set_represented as *const () as usize,
            ),
            ("parentViewController", nsvc_parent as *const () as usize),
            ("childViewControllers", nsvc_children as *const () as usize),
            (
                "addChildViewController:",
                nsvc_add_child as *const () as usize,
            ),
            (
                "insertChildViewController:atIndex:",
                nsvc_insert_child as *const () as usize,
            ),
            (
                "removeFromParentViewController",
                nsvc_remove_from_parent as *const () as usize,
            ),
            (
                "preferredContentSize",
                nsvc_preferred_size as *const () as usize,
            ),
            (
                "setPreferredContentSize:",
                nsvc_set_preferred_size as *const () as usize,
            ),
            ("description", objc_noop_id as *const () as usize),
            (
                "invalidateRestorableState",
                objc_noop_void as *const () as usize,
            ),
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

    extern "C" fn nsfont_system_font_size(_cls: Id, _cmd: Sel) -> f64 {
        13.0
    }

    extern "C" fn nsfont_small_system_font_size(_cls: Id, _cmd: Sel) -> f64 {
        11.0
    }

    extern "C" fn nsfont_font_descriptor(_this: Id, _cmd: Sel) -> Id {
        let cls = unsafe { unloved_objc::objc_get_class(c"NSFontDescriptor".as_ptr()) };
        if cls.is_null() {
            return ptr::null_mut();
        }
        unloved_objc::objc_alloc_instance(cls.cast())
    }

    extern "C" fn nsfont_descriptor_empty_dict(_this: Id, _cmd: Sel) -> Id {
        unloved_corefoundation::cf_dictionary_create_mutable(
            ptr::null(),
            0,
            ptr::null(),
            ptr::null(),
        )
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
            (
                "fontDescriptor",
                nsfont_font_descriptor as *const () as usize,
            ),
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
                "monospacedSystemFontOfSize:weight:",
                nsfont_system_font_weight as *const () as usize,
            ),
            (
                "userFixedPitchFontOfSize:",
                nsfont_system_font as *const () as usize,
            ),
            ("labelFontOfSize:", nsfont_system_font as *const () as usize),
            ("menuFontOfSize:", nsfont_system_font as *const () as usize),
            (
                "boldSystemFontOfSize:",
                nsfont_system_font as *const () as usize,
            ),
            ("userFontOfSize:", nsfont_system_font as *const () as usize),
            (
                "systemFontSize",
                nsfont_system_font_size as *const () as usize,
            ),
            (
                "smallSystemFontSize",
                nsfont_small_system_font_size as *const () as usize,
            ),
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
    register_native_class(
        "NSFontDescriptor",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "fontAttributes",
                nsfont_descriptor_empty_dict as *const () as usize,
            ),
            ("objectForKey:", objc_noop_id as *const () as usize),
            ("symbolicTraits", objc_noop_id as *const () as usize),
            (
                "fontDescriptorByAddingAttributes:",
                objc_init_with_arg as *const () as usize,
            ),
            (
                "fontDescriptorWithSymbolicTraits:",
                objc_init_with_arg as *const () as usize,
            ),
        ],
        &[],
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
    extern "C" fn nsimage_with_drawing_handler(
        cls: Id,
        _cmd: Sel,
        _size: unloved_coregraphics::CGSize,
        _flipped: bool,
        _handler: Id,
    ) -> Id {
        unloved_objc::objc_alloc_instance(cls.cast())
    }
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
            ("setAlternateImage:", objc_noop_void as *const () as usize),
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
            (
                "imageWithSize:flipped:drawingHandler:",
                nsimage_with_drawing_handler as *const () as usize,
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
            ("setHighlightsBy:", objc_noop_void as *const () as usize),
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
            (
                "setAccessibilityTitle:",
                objc_noop_void as *const () as usize,
            ),
            ("setAlternateImage:", objc_noop_void as *const () as usize),
            (
                "setKeyEquivalentModifierMask:",
                objc_noop_void as *const () as usize,
            ),
            ("sendActionOn:", objc_noop_void as *const () as usize),
            ("cell", nsbtn_cell as *const () as usize),
        ],
        &[(
            "buttonWithTitle:target:action:",
            button_with_title_target_action as *const () as usize,
        )],
    );
    extern "C" fn nsbtn_cell(this: Id, _cmd: Sel) -> Id {
        this
    }
    extern "C" fn nsstatusitem_length(this: Id, _cmd: Sel) -> f64 {
        status_items()
            .lock()
            .ok()
            .and_then(|list| {
                list.iter()
                    .find(|s| s.item == this as usize)
                    .map(|s| s.length)
            })
            .unwrap_or(-1.0)
    }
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
            ("length", nsstatusitem_length as *const () as usize),
            ("setLength:", nsstatusitem_set_length as *const () as usize),
            ("setAutosaveName:", objc_noop_void as *const () as usize),
            ("setBehavior:", objc_noop_void as *const () as usize),
            ("popUpStatusItemMenu:", objc_noop_void as *const () as usize),
        ],
        &[],
    );
    extern "C" fn nsanimation_run_group(cls: Id, _cmd: Sel, changes: Id, completion: Id) {
        let ctx = unloved_objc::objc_alloc_instance(cls.cast());
        if !changes.is_null() {
            let invoke_ptr = unsafe { *(changes.cast::<usize>().add(2)) };
            if invoke_ptr != 0 {
                let f: extern "C" fn(Id, Id) = unsafe { std::mem::transmute(invoke_ptr) };
                f(changes, ctx);
            }
        }
        if !completion.is_null() {
            let invoke_ptr = unsafe { *(completion.cast::<usize>().add(2)) };
            if invoke_ptr != 0 {
                let f: extern "C" fn(Id) = unsafe { std::mem::transmute(invoke_ptr) };
                f(completion);
            }
        }
    }
    extern "C" fn nsanimation_run_group_1(cls: Id, cmd: Sel, changes: Id) {
        nsanimation_run_group(cls, cmd, changes, ptr::null_mut());
    }
    register_native_class(
        "NSAnimationContext",
        Some("NSObject"),
        obj_sz,
        &[
            ("setDuration:", objc_noop_f64_arg as *const () as usize),
            (
                "setAllowsImplicitAnimation:",
                ns_noop_bool_arg as *const () as usize,
            ),
            ("setTimingFunction:", objc_noop_void as *const () as usize),
        ],
        &[
            (
                "runAnimationGroup:completionHandler:",
                nsanimation_run_group as *const () as usize,
            ),
            (
                "runAnimationGroup:",
                nsanimation_run_group_1 as *const () as usize,
            ),
        ],
    );
    extern "C" fn nsudc_shared(cls: Id, _cmd: Sel) -> Id {
        static INST: OnceLock<usize> = OnceLock::new();
        *INST.get_or_init(|| unloved_objc::objc_alloc_instance(cls.cast()) as usize) as Id
    }
    extern "C" fn nsudc_values(_this: Id, _cmd: Sel) -> Id {
        let cls = unsafe { unloved_objc::objc_get_class(c"NSUserDefaults".as_ptr()) };
        let sel = unloved_objc::sel_register_name(c"standardUserDefaults".as_ptr());
        let send: extern "C" fn(Id, Sel) -> Id = unsafe {
            std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
        };
        send(cls.cast(), sel)
    }
    register_native_class(
        "NSUserDefaultsController",
        Some("NSObject"),
        obj_sz,
        &[("values", nsudc_values as *const () as usize)],
        &[(
            "sharedUserDefaultsController",
            nsudc_shared as *const () as usize,
        )],
    );
    extern "C" fn ns_empty_array(_cls: Id, _cmd: Sel) -> Id {
        unsafe { unloved_corefoundation::cf_array_create(ptr::null(), ptr::null(), 0, ptr::null()) }
            .cast_mut()
            .cast()
    }
    extern "C" fn nsconstraint_with_item(
        cls: Id,
        _cmd: Sel,
        _item: Id,
        _attr: isize,
        _rel: isize,
        _to: Id,
        _attr2: isize,
        _mult: f64,
        _constant: f64,
    ) -> Id {
        unloved_objc::objc_alloc_instance(cls.cast())
    }
    register_native_class(
        "NSLayoutConstraint",
        Some("NSObject"),
        obj_sz,
        &[
            ("setActive:", objc_noop_void as *const () as usize),
            ("setConstant:", objc_noop_f64_arg as *const () as usize),
            ("constant", objc_noop_id as *const () as usize),
            ("animator", nsbtn_cell as *const () as usize),
        ],
        &[
            (
                "constraintsWithVisualFormat:options:metrics:views:",
                ns_empty_array as *const () as usize,
            ),
            (
                "constraintWithItem:attribute:relatedBy:toItem:attribute:multiplier:constant:",
                nsconstraint_with_item as *const () as usize,
            ),
            ("activateConstraints:", objc_noop_void as *const () as usize),
        ],
    );
    // Cocoa `NSKeyValueBindingCreation` informal protocol + perform cancellation on NSObject.
    let nsobject_cls = unsafe { unloved_objc::objc_get_class(c"NSObject".as_ptr()) };
    if !nsobject_cls.is_null() {
        let bind_sel =
            unloved_objc::sel_register_name(c"bind:toObject:withKeyPath:options:".as_ptr());
        let unbind_sel = unloved_objc::sel_register_name(c"unbind:".as_ptr());
        unloved_objc::class_add_method(
            nsobject_cls,
            bind_sel,
            objc_noop_void as *const () as usize,
            ptr::null(),
        );
        unloved_objc::class_add_method(
            nsobject_cls,
            unbind_sel,
            objc_noop_void as *const () as usize,
            ptr::null(),
        );
        let meta = unloved_objc::object_get_class(nsobject_cls as Id);
        if !meta.is_null() {
            let cancel_sel = unloved_objc::sel_register_name(
                c"cancelPreviousPerformRequestsWithTarget:selector:object:".as_ptr(),
            );
            unloved_objc::class_add_method(
                meta,
                cancel_sel,
                objc_noop_void as *const () as usize,
                ptr::null(),
            );
        }
    }
    extern "C" fn ek_auth_status(_cls: Id, _cmd: Sel, _kind: usize) -> isize {
        2 // EKAuthorizationStatusDenied
    }
    extern "C" fn ek_request_access(_this: Id, _cmd: Sel, completion: Id) {
        if !completion.is_null() {
            let invoke_ptr = unsafe { *(completion.cast::<usize>().add(2)) };
            if invoke_ptr != 0 {
                let f: extern "C" fn(Id, bool, Id) = unsafe { std::mem::transmute(invoke_ptr) };
                f(completion, false, ptr::null_mut());
            }
        }
    }
    register_native_class(
        "EKEventStore",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "calendarsForEntityType:",
                ns_empty_array as *const () as usize,
            ),
            (
                "eventsMatchingPredicate:",
                ns_empty_array as *const () as usize,
            ),
            (
                "predicateForEventsWithStartDate:endDate:calendars:",
                objc_noop_id as *const () as usize,
            ),
            (
                "requestFullAccessToEventsWithCompletion:",
                ek_request_access as *const () as usize,
            ),
            (
                "requestAccessToEntityType:completion:",
                ek_request_access as *const () as usize,
            ),
        ],
        &[(
            "authorizationStatusForEntityType:",
            ek_auth_status as *const () as usize,
        )],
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
        "NSOutlineView",
        "NSPopUpButton",
        "NSScrollView",
        "NSScroller",
        "NSSearchField",
        "NSSegmentedControl",
        "NSSlider",
        "NSStackView",
        "NSStepper",
        "NSSwitch",
        "NSTabView",
        "NSTableCellView",
        "NSTableRowView",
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
                ("autosaveName", objc_noop_id as *const () as usize),
                ("setAutosaveName:", objc_noop_void as *const () as usize),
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
                ("setNeedsLayout:", ns_noop_bool_arg as *const () as usize),
                ("addConstraints:", objc_noop_void as *const () as usize),
                (
                    "bind:toObject:withKeyPath:options:",
                    objc_noop_void as *const () as usize,
                ),
                ("unbind:", objc_noop_void as *const () as usize),
                ("setDoubleAction:", objc_noop_void as *const () as usize),
                ("menu", objc_noop_id as *const () as usize),
                ("setHeaderView:", objc_noop_void as *const () as usize),
                ("setIntercellSpacing:", objc_noop_void as *const () as usize),
                (
                    "setFloatsGroupRows:",
                    ns_noop_bool_arg as *const () as usize,
                ),
                (
                    "setRefusesFirstResponder:",
                    ns_noop_bool_arg as *const () as usize,
                ),
                ("setVerticalScroller:", objc_noop_void as *const () as usize),
                ("setBorderWidth:", objc_noop_f64_arg as *const () as usize),
                ("setCornerRadius:", objc_noop_f64_arg as *const () as usize),
                ("setFillColor:", objc_noop_void as *const () as usize),
                ("animator", nsbtn_cell as *const () as usize),
                ("reloadData", objc_noop_void as *const () as usize),
                ("scrollRowToVisible:", objc_noop_void as *const () as usize),
                ("enclosingScrollView", objc_noop_id as *const () as usize),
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
                ("setLineBreakMode:", objc_noop_void as *const () as usize),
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
                ("documentView", scroll_document_view as *const () as usize),
                ("contentView", scroll_content_view as *const () as usize),
                (
                    "verticalRulerView",
                    scroll_vertical_ruler as *const () as usize,
                ),
                (
                    "setVerticalRulerView:",
                    scroll_set_vertical_ruler as *const () as usize,
                ),
                ("horizontalRulerView", objc_noop_id as *const () as usize),
                (
                    "setHorizontalRulerView:",
                    objc_noop_void as *const () as usize,
                ),
                ("hasVerticalRuler", objc_ret_true as *const () as usize),
                (
                    "setHasVerticalRuler:",
                    ns_noop_bool_arg as *const () as usize,
                ),
                ("hasHorizontalRuler", objc_ret_false as *const () as usize),
                (
                    "setHasHorizontalRuler:",
                    ns_noop_bool_arg as *const () as usize,
                ),
                ("rulersVisible", objc_ret_true as *const () as usize),
                ("setRulersVisible:", ns_noop_bool_arg as *const () as usize),
                ("maxMagnification", scroll_ret_one_f64 as *const () as usize),
                (
                    "setMaxMagnification:",
                    scroll_noop_f64 as *const () as usize,
                ),
                ("minMagnification", scroll_ret_one_f64 as *const () as usize),
                (
                    "setMinMagnification:",
                    scroll_noop_f64 as *const () as usize,
                ),
                ("magnification", scroll_ret_one_f64 as *const () as usize),
                ("setMagnification:", scroll_noop_f64 as *const () as usize),
                (
                    "setAutomaticallyAdjustsContentInsets:",
                    ns_noop_bool_arg as *const () as usize,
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

    extern "C" fn nsalert_set_message_text(_this: Id, _cmd: Sel, msg: Id) {
        if let Some(s) = cfstring_to_rust_local(msg) {
            tracing::info!("NSAlert message: {s}");
        }
    }
    extern "C" fn nsalert_set_informative_text(_this: Id, _cmd: Sel, msg: Id) {
        if let Some(s) = cfstring_to_rust_local(msg) {
            tracing::info!("NSAlert info: {s}");
        }
    }
    extern "C" fn nsalert_add_button(_this: Id, _cmd: Sel, title: Id) -> Id {
        if let Some(s) = cfstring_to_rust_local(title) {
            tracing::info!("NSAlert button: {s}");
        }
        objc_noop_id(ptr::null_mut(), ptr::null())
    }
    extern "C" fn nsalert_run_modal(_this: Id, _cmd: Sel) -> isize {
        // Default to second button (e.g. "Do Not Move" on Move-to-Applications prompts)
        // so standalone Linux launches stay running instead of attempting self-relocation.
        1001
    }

    register_native_class(
        "NSAlert",
        Some("NSObject"),
        obj_sz,
        &[
            ("description", objc_noop_id as *const () as usize),
            (
                "setMessageText:",
                nsalert_set_message_text as *const () as usize,
            ),
            (
                "setInformativeText:",
                nsalert_set_informative_text as *const () as usize,
            ),
            ("setIcon:", objc_noop_void as *const () as usize),
            ("setShowsHelp:", ns_noop_bool_arg as *const () as usize),
            ("setDelegate:", objc_noop_void as *const () as usize),
            ("setAlertStyle:", objc_noop_void as *const () as usize),
            (
                "addButtonWithTitle:",
                nsalert_add_button as *const () as usize,
            ),
            ("runModal", nsalert_run_modal as *const () as usize),
        ],
        &[],
    );

    for cls in [
        "NSBackgroundActivityScheduler",
        "NSBitmapImageRep",
        "NSClickGestureRecognizer",
        "NSColorPanel",
        "NSGradient",
        "NSImageSymbolConfiguration",
        "NSMutableParagraphStyle",
        "NSShadow",
        "NSTableColumn",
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

    register_native_class(
        "NSWindowController",
        Some("NSObject"),
        obj_sz,
        &[
            ("initWithWindow:", wc_init_with_window as *const () as usize),
            ("setWindow:", wc_set_window as *const () as usize),
            ("window", wc_window as *const () as usize),
            ("setDocument:", wc_set_document as *const () as usize),
            ("document", wc_document as *const () as usize),
            ("isWindowLoaded", wc_is_window_loaded as *const () as usize),
            ("contentViewController", wc_content_vc as *const () as usize),
            (
                "setContentViewController:",
                wc_set_content_vc as *const () as usize,
            ),
            (
                "synchronizeWindowTitleWithDocumentName",
                wc_sync_title as *const () as usize,
            ),
            ("loadWindow", objc_noop_void as *const () as usize),
            ("showWindow:", wc_show_window as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "NSDocument",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "initWithType:error:",
                doc_init_with_type_error as *const () as usize,
            ),
            (
                "initWithContentsOfURL:ofType:error:",
                doc_init_with_contents_url as *const () as usize,
            ),
            (
                "readFromURL:ofType:error:",
                doc_read_from_url_noop as *const () as usize,
            ),
            (
                "addWindowController:",
                doc_add_window_controller as *const () as usize,
            ),
            (
                "removeWindowController:",
                doc_remove_window_controller as *const () as usize,
            ),
            (
                "windowControllers",
                doc_window_controllers as *const () as usize,
            ),
            (
                "makeWindowControllers",
                objc_noop_void as *const () as usize,
            ),
            ("showWindows", doc_show_windows as *const () as usize),
            ("displayName", doc_display_name as *const () as usize),
            (
                "setDisplayName:",
                doc_set_display_name as *const () as usize,
            ),
            ("fileURL", doc_file_url as *const () as usize),
            ("setFileURL:", doc_set_file_url as *const () as usize),
            ("isInViewingMode", nsevent_zero_usize as *const () as usize),
            ("fileType", doc_file_type as *const () as usize),
            ("setFileType:", doc_set_file_type as *const () as usize),
            ("isDocumentEdited", doc_is_edited as *const () as usize),
            (
                "updateChangeCount:",
                doc_update_change_count as *const () as usize,
            ),
            ("undoManager", objc_noop_id as *const () as usize),
            ("windowForSheet", doc_window_for_sheet as *const () as usize),
            ("presentError:", doc_present_error as *const () as usize),
            (
                "invalidateRestorableState",
                objc_noop_void as *const () as usize,
            ),
            (
                "initWithContentsOfURL:ofType:error:",
                doc_init_with_contents_url as *const () as usize,
            ),
            (
                "readFromURL:ofType:error:",
                doc_read_from_url_noop as *const () as usize,
            ),
        ],
        &[],
    );
    register_native_class(
        "NSDocumentController",
        Some("NSObject"),
        obj_sz,
        &[
            ("init", doc_ctrl_init as *const () as usize),
            ("documents", doc_ctrl_documents as *const () as usize),
            ("addDocument:", doc_ctrl_add_document as *const () as usize),
            (
                "removeDocument:",
                doc_ctrl_remove_document as *const () as usize,
            ),
            (
                "currentDocument",
                doc_ctrl_current_document as *const () as usize,
            ),
            ("defaultType", doc_ctrl_default_type as *const () as usize),
            (
                "setAutosavingDelay:",
                doc_ctrl_set_autosaving as *const () as usize,
            ),
            ("autosavingDelay", doc_ctrl_autosaving as *const () as usize),
            (
                "makeUntitledDocumentOfType:error:",
                doc_ctrl_make_untitled as *const () as usize,
            ),
            (
                "openUntitledDocumentAndDisplay:error:",
                doc_ctrl_open_untitled as *const () as usize,
            ),
            (
                "typeForContentsOfURL:error:",
                doc_ctrl_type_for_url as *const () as usize,
            ),
            (
                "makeDocumentWithContentsOfURL:ofType:error:",
                doc_ctrl_make_doc_with_url as *const () as usize,
            ),
            (
                "openDocumentWithContentsOfURL:display:completionHandler:",
                doc_ctrl_open_doc_with_url as *const () as usize,
            ),
            ("newDocument:", doc_ctrl_new_document as *const () as usize),
        ],
        &[(
            "sharedDocumentController",
            doc_ctrl_shared as *const () as usize,
        )],
    );
    register_native_class(
        "NSAppleEventManager",
        Some("NSObject"),
        obj_sz,
        &[("currentAppleEvent", objc_noop_id as *const () as usize)],
        &[(
            "sharedAppleEventManager",
            apple_event_mgr_shared as *const () as usize,
        )],
    );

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
                ("initWithTitle:", objc_init_with_arg as *const () as usize),
                (
                    "initWithTitle:action:keyEquivalent:",
                    nsmenu_item_init_with_title_action_ke as *const () as usize,
                ),
                ("items", nsmenu_items as *const () as usize),
                ("itemArray", nsmenu_items as *const () as usize),
                ("itemAtIndex:", nsmenu_item_at_index as *const () as usize),
                ("supermenu", objc_noop_id as *const () as usize),
                ("setItems:", nsmenu_set_items as *const () as usize),
                ("setItemArray:", nsmenu_set_items as *const () as usize),
                ("addItem:", nsmenu_add_item as *const () as usize),
                (
                    "insertItem:atIndex:",
                    nsmenu_insert_item_at_index as *const () as usize,
                ),
                (
                    "removeAllItems",
                    nsmenu_remove_all_items as *const () as usize,
                ),
                ("itemWithTag:", nsmenu_item_with_tag as *const () as usize),
                (
                    "itemWithTitle:",
                    nsmenu_item_with_title as *const () as usize,
                ),
                (
                    "indexOfItemWithTarget:andAction:",
                    nsmenu_index_of_item_target_action as *const () as usize,
                ),
                ("setSubmenu:", nsmenu_item_set_submenu as *const () as usize),
                ("submenu", nsmenu_item_submenu as *const () as usize),
                (
                    "setRepresentedObject:",
                    nsmenu_item_set_rep_obj as *const () as usize,
                ),
                (
                    "representedObject",
                    nsmenu_item_rep_obj as *const () as usize,
                ),
                (
                    "setKeyEquivalentModifierMask:",
                    objc_noop_void as *const () as usize,
                ),
                (
                    "keyEquivalentModifierMask",
                    objc_noop_id as *const () as usize,
                ),
                ("setKeyEquivalent:", objc_noop_void as *const () as usize),
                ("setTitle:", ctrl_set_title as *const () as usize),
                ("title", ctrl_title as *const () as usize),
                ("setTarget:", ctrl_set_target as *const () as usize),
                ("setAction:", ctrl_set_action as *const () as usize),
                ("setTag:", ctrl_set_tag as *const () as usize),
                ("tag", ctrl_tag as *const () as usize),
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
                (
                    "setIntegerValue:",
                    ctrl_set_integer_value as *const () as usize,
                ),
                ("integerValue", ctrl_integer_value as *const () as usize),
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
                ("setLineBreakMode:", objc_noop_void as *const () as usize),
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
                ("setNeedsLayout:", ns_noop_bool_arg as *const () as usize),
                ("addConstraints:", objc_noop_void as *const () as usize),
                (
                    "bind:toObject:withKeyPath:options:",
                    objc_noop_void as *const () as usize,
                ),
                ("unbind:", objc_noop_void as *const () as usize),
                ("setDoubleAction:", objc_noop_void as *const () as usize),
                ("menu", objc_noop_id as *const () as usize),
                ("setHeaderView:", objc_noop_void as *const () as usize),
                ("setIntercellSpacing:", objc_noop_void as *const () as usize),
                (
                    "setFloatsGroupRows:",
                    ns_noop_bool_arg as *const () as usize,
                ),
                (
                    "setRefusesFirstResponder:",
                    ns_noop_bool_arg as *const () as usize,
                ),
                ("setVerticalScroller:", objc_noop_void as *const () as usize),
                ("setBorderWidth:", objc_noop_f64_arg as *const () as usize),
                ("setCornerRadius:", objc_noop_f64_arg as *const () as usize),
                ("setFillColor:", objc_noop_void as *const () as usize),
                ("animator", nsbtn_cell as *const () as usize),
                ("reloadData", objc_noop_void as *const () as usize),
                ("scrollRowToVisible:", objc_noop_void as *const () as usize),
                ("enclosingScrollView", objc_noop_id as *const () as usize),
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
                ("separatorItem", nsmenu_item_separator as *const () as usize),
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
        "NSAppearance",
        Some("NSObject"),
        obj_sz,
        &[
            ("name", nsappearance_name as *const () as usize),
            (
                "bestMatchFromAppearancesWithNames:",
                objc_noop_id as *const () as usize,
            ),
        ],
        &[
            ("appearanceNamed:", nsappearance_named as *const () as usize),
            (
                "currentDrawingAppearance",
                objc_singleton as *const () as usize,
            ),
            ("currentAppearance", objc_singleton as *const () as usize),
        ],
    );
    register_native_class(
        "NSSplitView",
        Some("NSView"),
        obj_sz,
        &[
            (
                "initWithFrame:",
                split_view_init_with_frame as *const () as usize,
            ),
            ("isVertical", split_view_is_vertical as *const () as usize),
            (
                "setVertical:",
                split_view_set_vertical as *const () as usize,
            ),
            ("dividerStyle", nsevent_zero_usize as *const () as usize),
            ("setDividerStyle:", objc_noop_void as *const () as usize),
            ("autosaveName", objc_noop_id as *const () as usize),
            ("setAutosaveName:", objc_noop_void as *const () as usize),
            ("delegate", objc_noop_id as *const () as usize),
            ("setDelegate:", objc_noop_void as *const () as usize),
            (
                "arrangedSubviews",
                split_view_arranged_subviews as *const () as usize,
            ),
            (
                "addArrangedSubview:",
                stack_add_arranged as *const () as usize,
            ),
            (
                "setPosition:ofDividerAtIndex:",
                objc_noop_void as *const () as usize,
            ),
        ],
        &[],
    );
    register_native_class(
        "NSTextStorage",
        Some("NSAttributedString"),
        obj_sz,
        &[
            ("init", text_storage_init as *const () as usize),
            (
                "initWithString:",
                text_storage_init_with_string as *const () as usize,
            ),
            ("string", text_storage_string as *const () as usize),
            ("mutableString", text_storage_string as *const () as usize),
            ("length", text_storage_length as *const () as usize),
            ("beginEditing", objc_noop_void as *const () as usize),
            ("endEditing", objc_noop_void as *const () as usize),
            (
                "replaceCharactersInRange:withString:",
                text_storage_replace_chars as *const () as usize,
            ),
            (
                "addLayoutManager:",
                text_storage_add_lm as *const () as usize,
            ),
            ("layoutManagers", text_storage_lms as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "NSRulerView",
        Some("NSView"),
        obj_sz,
        &[
            (
                "initWithScrollView:orientation:",
                ruler_init_with_scroll as *const () as usize,
            ),
            ("scrollView", ruler_scroll_view as *const () as usize),
            ("clientView", ruler_client_view as *const () as usize),
            (
                "setClientView:",
                ruler_set_client_view as *const () as usize,
            ),
            ("ruleThickness", ruler_thickness as *const () as usize),
            (
                "setRuleThickness:",
                ruler_set_thickness as *const () as usize,
            ),
            ("requiredThickness", ruler_thickness as *const () as usize),
            (
                "setReservedThicknessForMarkers:",
                objc_noop_f64_arg as *const () as usize,
            ),
            ("setNeedsDisplay:", objc_noop_void as *const () as usize),
            ("setOrientation:", objc_noop_void as *const () as usize),
            ("orientation", nsevent_zero_usize as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "NSLayoutManager",
        Some("NSObject"),
        obj_sz,
        &[
            ("init", lm_init as *const () as usize),
            ("delegate", lm_delegate as *const () as usize),
            ("setDelegate:", lm_set_delegate as *const () as usize),
            (
                "allowsNonContiguousLayout",
                lm_allows_non_contiguous as *const () as usize,
            ),
            (
                "setAllowsNonContiguousLayout:",
                lm_set_allows_non_contiguous as *const () as usize,
            ),
            ("textStorage", lm_text_storage as *const () as usize),
            ("setTextStorage:", lm_set_text_storage as *const () as usize),
            (
                "addTextContainer:",
                lm_add_text_container as *const () as usize,
            ),
            ("textContainers", lm_text_containers as *const () as usize),
            ("firstTextView", lm_first_text_view as *const () as usize),
            (
                "attributedString",
                lm_attributed_string as *const () as usize,
            ),
            (
                "defaultLineHeightForFont:",
                lm_default_line_height as *const () as usize,
            ),
            (
                "defaultBaselineOffsetForFont:",
                lm_default_baseline_offset as *const () as usize,
            ),
            (
                "usedRectForTextContainer:",
                lm_used_rect as *const () as usize,
            ),
            (
                "invalidateDisplayForCharacterRange:",
                objc_noop_void as *const () as usize,
            ),
            (
                "invalidateLayoutForCharacterRange:actualCharacterRange:",
                objc_noop_void as *const () as usize,
            ),
            (
                "ensureLayoutForCharacterRange:",
                objc_noop_void as *const () as usize,
            ),
            (
                "ensureLayoutForTextContainer:",
                objc_noop_void as *const () as usize,
            ),
        ],
        &[],
    );
    register_native_class(
        "NSTextContainer",
        Some("NSObject"),
        obj_sz,
        &[
            ("initWithSize:", tc_init_with_size as *const () as usize),
            ("size", tc_size as *const () as usize),
            ("setSize:", tc_set_size as *const () as usize),
            ("layoutManager", tc_layout_manager as *const () as usize),
            (
                "setLayoutManager:",
                tc_set_layout_manager as *const () as usize,
            ),
            ("textView", tc_text_view as *const () as usize),
            ("setTextView:", tc_set_text_view as *const () as usize),
            (
                "lineFragmentPadding",
                tc_line_fragment_padding as *const () as usize,
            ),
            (
                "setLineFragmentPadding:",
                tc_set_line_fragment_padding as *const () as usize,
            ),
            ("widthTracksTextView", objc_ret_true as *const () as usize),
            (
                "setWidthTracksTextView:",
                ns_noop_bool_arg as *const () as usize,
            ),
            (
                "heightTracksTextView",
                nsevent_zero_usize as *const () as usize,
            ),
            (
                "setHeightTracksTextView:",
                ns_noop_bool_arg as *const () as usize,
            ),
            (
                "isSimpleRectangularTextContainer",
                objc_ret_true as *const () as usize,
            ),
            (
                "lineFragmentRectForProposedRect:atCharacterIndex:writingDirection:remainingRect:",
                tc_line_fragment_rect as *const () as usize,
            ),
        ],
        &[],
    );
    register_native_class(
        "NSTextView",
        Some("NSView"),
        obj_sz,
        &[
            ("initWithFrame:", tv_init_with_frame as *const () as usize),
            (
                "initWithFrame:textContainer:",
                tv_init_with_frame_tc as *const () as usize,
            ),
            ("textContainer", tv_text_container as *const () as usize),
            ("layoutManager", tv_layout_manager as *const () as usize),
            ("textStorage", tv_text_storage as *const () as usize),
            ("string", tv_string as *const () as usize),
            ("setString:", tv_set_string as *const () as usize),
            ("textContainerInset", tv_inset as *const () as usize),
            ("setTextContainerInset:", tv_set_inset as *const () as usize),
            ("maxSize", tv_max_size as *const () as usize),
            ("setMaxSize:", tv_set_max_size as *const () as usize),
            ("minSize", tv_min_size as *const () as usize),
            ("setMinSize:", tv_set_min_size as *const () as usize),
            ("selectedRange", tv_selected_range as *const () as usize),
            (
                "setSelectedRange:",
                tv_set_selected_range as *const () as usize,
            ),
            ("selectedRanges", tv_selected_ranges as *const () as usize),
            ("setSelectedRanges:", objc_noop_void as *const () as usize),
            (
                "typingAttributes",
                tv_typing_attributes as *const () as usize,
            ),
            (
                "setTypingAttributes:",
                tv_set_typing_attributes as *const () as usize,
            ),
            (
                "linkTextAttributes",
                tv_link_attributes as *const () as usize,
            ),
            (
                "setLinkTextAttributes:",
                tv_set_link_attributes as *const () as usize,
            ),
            ("font", tv_font as *const () as usize),
            ("setFont:", tv_set_font as *const () as usize),
            ("delegate", tv_delegate as *const () as usize),
            ("setDelegate:", tv_set_delegate as *const () as usize),
            ("isHorizontallyResizable", tv_get_bool as *const () as usize),
            (
                "setHorizontallyResizable:",
                tv_set_bool as *const () as usize,
            ),
            ("isVerticallyResizable", tv_get_bool as *const () as usize),
            ("setVerticallyResizable:", tv_set_bool as *const () as usize),
            ("allowsUndo", tv_get_bool as *const () as usize),
            ("setAllowsUndo:", tv_set_bool as *const () as usize),
            ("isRichText", tv_get_bool as *const () as usize),
            ("setRichText:", tv_set_bool as *const () as usize),
            ("isEditable", tv_get_bool as *const () as usize),
            ("setEditable:", tv_set_bool as *const () as usize),
            ("isSelectable", tv_get_bool as *const () as usize),
            ("setSelectable:", tv_set_bool as *const () as usize),
            ("usesFindBar", tv_get_bool as *const () as usize),
            ("setUsesFindBar:", tv_set_bool as *const () as usize),
            ("drawsBackground", tv_get_bool as *const () as usize),
            ("setDrawsBackground:", tv_set_bool as *const () as usize),
            ("setTextColor:", objc_noop_void as *const () as usize),
            ("setBackgroundColor:", objc_noop_void as *const () as usize),
            (
                "setInsertionPointColor:",
                objc_noop_void as *const () as usize,
            ),
            (
                "setAllowedWritingToolsResultOptions:",
                objc_noop_void as *const () as usize,
            ),
            ("usesRuler", tv_get_bool as *const () as usize),
            ("setUsesRuler:", tv_set_bool as *const () as usize),
            (
                "enclosingScrollView",
                tv_enclosing_scroll_view as *const () as usize,
            ),
            (
                "setSmartInsertDeleteEnabled:",
                ns_noop_bool_arg as *const () as usize,
            ),
            (
                "setAutomaticDashSubstitutionEnabled:",
                ns_noop_bool_arg as *const () as usize,
            ),
            (
                "setAutomaticQuoteSubstitutionEnabled:",
                ns_noop_bool_arg as *const () as usize,
            ),
            (
                "setAutomaticTextReplacementEnabled:",
                ns_noop_bool_arg as *const () as usize,
            ),
            (
                "setContinuousSpellCheckingEnabled:",
                ns_noop_bool_arg as *const () as usize,
            ),
            (
                "setGrammarCheckingEnabled:",
                ns_noop_bool_arg as *const () as usize,
            ),
            (
                "setAutomaticSpellingCorrectionEnabled:",
                ns_noop_bool_arg as *const () as usize,
            ),
            ("layoutOrientation", objc_ret_false as *const () as usize),
            (
                "setLayoutOrientation:",
                objc_noop_void as *const () as usize,
            ),
            (
                "setNeedsDisplayInRect:avoidAdditionalLayout:",
                objc_noop_void as *const () as usize,
            ),
            ("baseWritingDirection", objc_ret_false as *const () as usize),
            ("hasMarkedText", objc_ret_false as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "NSTabViewItem",
        Some("NSObject"),
        obj_sz,
        &[
            ("description", objc_noop_id as *const () as usize),
            ("view", objc_noop_id as *const () as usize),
            ("setView:", objc_noop_void as *const () as usize),
            ("label", objc_noop_id as *const () as usize),
            ("setLabel:", objc_noop_void as *const () as usize),
            ("identifier", objc_noop_id as *const () as usize),
            ("setIdentifier:", objc_noop_void as *const () as usize),
            ("toolTip", objc_noop_id as *const () as usize),
            ("setToolTip:", objc_noop_void as *const () as usize),
            ("image", objc_noop_id as *const () as usize),
            ("setImage:", objc_noop_void as *const () as usize),
        ],
        &[(
            "tabViewItemWithViewController:",
            tab_view_item_with_vc as *const () as usize,
        )],
    );
    register_native_class(
        "NSSplitViewItem",
        Some("NSObject"),
        obj_sz,
        &[
            ("viewController", split_item_vc as *const () as usize),
            ("isCollapsed", split_item_is_collapsed as *const () as usize),
            (
                "setCollapsed:",
                split_item_set_collapsed as *const () as usize,
            ),
            ("setCanCollapse:", ns_noop_bool_arg as *const () as usize),
            (
                "setHoldingPriority:",
                objc_noop_f64_arg as *const () as usize,
            ),
            (
                "setMinimumThickness:",
                objc_noop_f64_arg as *const () as usize,
            ),
            (
                "setMaximumThickness:",
                objc_noop_f64_arg as *const () as usize,
            ),
            (
                "setTitlebarSeparatorStyle:",
                objc_noop_void as *const () as usize,
            ),
            (
                "addTopAlignedAccessoryViewController:",
                objc_noop_void as *const () as usize,
            ),
            (
                "addBottomAlignedAccessoryViewController:",
                objc_noop_void as *const () as usize,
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
            (
                "inspectorWithViewController:",
                split_item_with_vc as *const () as usize,
            ),
        ],
    );
    register_native_class(
        "NSTabViewController",
        Some("NSViewController"),
        obj_sz,
        &[
            ("tabView", tab_vc_tab_view as *const () as usize),
            ("setTabView:", tab_vc_set_tab_view as *const () as usize),
            ("tabViewItems", tab_vc_items as *const () as usize),
            ("setTabViewItems:", tab_vc_set_items as *const () as usize),
            ("addTabViewItem:", tab_vc_add_item as *const () as usize),
            (
                "insertTabViewItem:atIndex:",
                tab_vc_insert_item as *const () as usize,
            ),
            (
                "removeTabViewItem:",
                tab_vc_remove_item as *const () as usize,
            ),
            (
                "selectedTabViewItemIndex",
                tab_vc_selected_index as *const () as usize,
            ),
            (
                "setSelectedTabViewItemIndex:",
                tab_vc_set_selected_index as *const () as usize,
            ),
            ("tabStyle", tab_vc_tab_style as *const () as usize),
            ("setTabStyle:", tab_vc_set_tab_style as *const () as usize),
            (
                "tabViewItemForViewController:",
                objc_noop_id as *const () as usize,
            ),
            (
                "canPropagateSelectedChildViewControllerTitle",
                objc_ret_false as *const () as usize,
            ),
            (
                "setCanPropagateSelectedChildViewControllerTitle:",
                ns_noop_bool_arg as *const () as usize,
            ),
            (
                "tabView:willSelectTabViewItem:",
                objc_noop_void as *const () as usize,
            ),
            (
                "tabView:didSelectTabViewItem:",
                objc_noop_void as *const () as usize,
            ),
        ],
        &[],
    );
    register_native_class(
        "NSSplitViewItemAccessoryViewController",
        Some("NSViewController"),
        obj_sz,
        &[
            ("isHidden", accessory_is_hidden as *const () as usize),
            ("setHidden:", accessory_set_hidden as *const () as usize),
            (
                "automaticallyAppliesContentInsets",
                objc_ret_true as *const () as usize,
            ),
            (
                "setAutomaticallyAppliesContentInsets:",
                ns_noop_bool_arg as *const () as usize,
            ),
            ("layoutAttribute", nsevent_zero_usize as *const () as usize),
            ("setLayoutAttribute:", objc_noop_void as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "NSHostingController",
        Some("NSViewController"),
        obj_sz,
        &[
            (
                "initWithRootView:",
                objc_init_with_arg as *const () as usize,
            ),
            ("setSizingOptions:", objc_noop_void as *const () as usize),
        ],
        &[],
    );
    for cls in [
        "NSButtonCell",
        "NSCandidateListTouchBarItem",
        "NSColorList",
        "NSColorPanel",
        "NSColorSpace",
        "NSFontManager",
        "NSFontPanel",
        "NSMutableParagraphStyle",
        "NSOrthography",
        "NSPopUpButtonCell",
        "NSPrintInfo",
        "NSRuleEditor",
        "NSSearchFieldCell",
        "NSSharingServicePickerToolbarItem",
        "NSSharingServicePickerTouchBarItem",
        "NSSliderTouchBarItem",
        "NSTableColumn",
        "NSTextAttachment",
        "NSTextContentStorage",
        "NSTextElement",
        "NSTextLayoutFragment",
        "NSTextLayoutManager",
        "NSTextRange",
        "NSToolbarItem",
        "NSToolbarItemGroup",
        "NSTouchBarItem",
    ] {
        register_native_class(
            cls,
            Some("NSObject"),
            obj_sz,
            &[
                (
                    "initWithItemIdentifier:",
                    objc_init_with_arg as *const () as usize,
                ),
                (
                    "initWithIdentifier:",
                    objc_init_with_arg as *const () as usize,
                ),
                ("setLabel:", objc_noop_void as *const () as usize),
                ("setPaletteLabel:", objc_noop_void as *const () as usize),
                ("setToolTip:", objc_noop_void as *const () as usize),
                ("setView:", objc_noop_void as *const () as usize),
                ("setImage:", objc_noop_void as *const () as usize),
                ("setTarget:", objc_noop_void as *const () as usize),
                ("setAction:", objc_noop_void as *const () as usize),
                (
                    "setMenuFormRepresentation:",
                    objc_noop_void as *const () as usize,
                ),
                (
                    "setVisibilityPriority:",
                    objc_noop_void as *const () as usize,
                ),
                ("setDelegate:", objc_noop_void as *const () as usize),
                ("setTitle:", objc_noop_void as *const () as usize),
                ("setWidth:", objc_noop_f64_arg as *const () as usize),
                ("setMinWidth:", objc_noop_f64_arg as *const () as usize),
                ("setMaxWidth:", objc_noop_f64_arg as *const () as usize),
                ("setResizingMask:", objc_noop_void as *const () as usize),
            ],
            &[
                ("sharedFontManager", objc_singleton as *const () as usize),
                ("sharedColorPanel", objc_singleton as *const () as usize),
                ("sharedFontPanel", objc_singleton as *const () as usize),
                ("sharedPrintInfo", objc_singleton as *const () as usize),
                (
                    "defaultParagraphStyle",
                    objc_singleton as *const () as usize,
                ),
            ],
        );
    }
    register_native_class(
        "NSSplitViewController",
        Some("NSViewController"),
        obj_sz,
        &[
            ("splitView", split_vc_split_view as *const () as usize),
            (
                "setSplitView:",
                split_vc_set_split_view as *const () as usize,
            ),
            (
                "splitViewItems",
                split_vc_items_getter as *const () as usize,
            ),
            (
                "setSplitViewItems:",
                split_vc_set_items as *const () as usize,
            ),
            ("addSplitViewItem:", split_vc_add_item as *const () as usize),
            (
                "addChildViewController:",
                split_vc_add_child as *const () as usize,
            ),
            (
                "insertSplitViewItem:atIndex:",
                split_vc_insert_item as *const () as usize,
            ),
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
        "NSTouchBar",
        Some("NSObject"),
        obj_sz,
        &[],
        &[(
            "setAutomaticCustomizeTouchBarMenuItemEnabled:",
            ns_noop_bool_arg as *const () as usize,
        )],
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
        let Ok(mut guard) = map.lock() else {
            return None;
        };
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
        "NSFontWeightHeavy" => {
            static WEIGHT_HEAVY: f64 = 0.56;
            (&raw const WEIGHT_HEAVY) as usize
        }
        "NSFontWeightUltraLight" => {
            static WEIGHT_ULTRALIGHT: f64 = -0.80;
            (&raw const WEIGHT_ULTRALIGHT) as usize
        }
        "NSSplitViewItemUnspecifiedDimension" => {
            static SPLIT_UNSPECIFIED: f64 = -1.0;
            (&raw const SPLIT_UNSPECIFIED) as usize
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

//! Real AppKit `NSView` hierarchy property store, stack/grid Auto Layout
//! resolver, software control renderer (`ab_glyph`), and native `target`/`action`
//! click dispatcher.
//!
//! Renders the guest application's *actual* `NSView` / `NSStackView` /
//! `NSGridView` / `NSTextField` / `NSButton` / `NSImageView` / `NSSwitch` /
//! `NSBox` tree — never substituted or fabricated UI.

use std::collections::HashMap;
use std::ffi::CStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};
use unloved_coregraphics::CGRect;
use unloved_graphics::Framebuffer;
use unloved_objc::{class_get_name, object_get_class, Id, Sel};

const FONT_CANDIDATES: &[&str] = &[
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
];

fn system_font_bytes() -> Option<&'static [u8]> {
    static BYTES: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    BYTES
        .get_or_init(|| {
            for path in FONT_CANDIDATES {
                if let Ok(data) = std::fs::read(path) {
                    if FontRef::try_from_slice(&data).is_ok() {
                        return Some(data);
                    }
                }
            }
            None
        })
        .as_deref()
}

fn system_font() -> Option<FontRef<'static>> {
    system_font_bytes().and_then(|b| FontRef::try_from_slice(b).ok())
}

static DIRTY: AtomicBool = AtomicBool::new(true);

pub fn mark_dirty() {
    DIRTY.store(true, Ordering::Release);
}

#[must_use]
pub fn take_dirty() -> bool {
    DIRTY.swap(false, Ordering::AcqRel)
}

#[derive(Clone, Default)]
pub struct ViewProps {
    pub title: Option<String>,
    pub string_value: Option<String>,
    pub labels: Vec<String>,
    pub target: usize,
    pub action: usize,
    pub hidden: bool,
    pub disabled: bool,
    pub state: isize,
    pub orientation: usize, // 0 = horizontal, 1 = vertical (NSUserInterfaceLayoutOrientation)
    pub spacing: f64,
    pub edge_insets: (f64, f64, f64, f64), // top, left, bottom, right
    pub arranged_subviews: Vec<usize>,
    pub grid_rows: Vec<Vec<usize>>,
    pub text_color: Option<(u8, u8, u8, u8)>,
    pub bg_color: Option<(u8, u8, u8, u8)>,
    pub border_color: Option<(u8, u8, u8, u8)>,
    pub corner_radius: f64,
    pub alignment: usize, // 0 left, 1 right, 2 center
    pub wrapping: bool,
    pub font_size: Option<f32>,
    pub image_path: Option<String>,
    pub bordered: bool,
    pub tag: isize,
}

#[derive(Clone)]
struct ClickHit {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    view_id: usize,
    target: usize,
    action: usize,
    label: Option<String>,
    segment_idx: Option<isize>,
}

#[derive(Clone, Debug, Default)]
struct TextEditorState {
    cursor_byte: usize,
    sel_anchor: Option<usize>,
    scroll_y: f64,
    // Last painted viewport metrics: (x, y, w, h, gutter_w, line_h, font_size)
    viewport: Option<(f64, f64, f64, f64, f64, f64, f32)>,
    undo_stack: Vec<(String, usize)>,
    redo_stack: Vec<(String, usize)>,
    dirty: bool,
    find_open: bool,
    find_query: String,
    find_match_idx: usize,
}

const MAX_UNDO_ENTRIES: usize = 200;

/// Returns whether the active `NSTextView` has unsaved modifications.
#[must_use]
pub fn active_document_dirty() -> bool {
    store()
        .lock()
        .ok()
        .map(|st| {
            if st.active_text_view != 0 {
                st.editor_states
                    .get(&st.active_text_view)
                    .is_some_and(|e| e.dirty)
            } else {
                st.editor_states.values().any(|e| e.dirty)
            }
        })
        .unwrap_or(false)
}

struct PropsStore {
    props: HashMap<usize, ViewProps>,
    hits: Vec<ClickHit>,
    layer_to_view: HashMap<usize, usize>,
    editor_states: HashMap<usize, TextEditorState>,
    active_text_view: usize,
}

fn store() -> &'static Mutex<PropsStore> {
    static STORE: OnceLock<Mutex<PropsStore>> = OnceLock::new();
    STORE.get_or_init(|| {
        Mutex::new(PropsStore {
            props: HashMap::new(),
            hits: Vec::new(),
            layer_to_view: HashMap::new(),
            editor_states: HashMap::new(),
            active_text_view: 0,
        })
    })
}

/// Sets text directly on descendant `NSTextView` nodes under `root_view`.
pub fn set_text_on_descendant_text_views(root_view: usize, text: &str) {
    if root_view == 0 {
        return;
    }
    fn walk(view_id: usize, text: &str, depth: usize) {
        if depth > 12 || view_id == 0 {
            return;
        }
        if is_kind_of(view_id, "NSTextView") {
            update_props(view_id, |p| {
                p.string_value = Some(text.to_string());
            });
            return;
        }
        let subviews = crate::state::state()
            .lock()
            .ok()
            .and_then(|st| st.view_data.get(&view_id).map(|v| v.subviews.clone()))
            .unwrap_or_default();
        let props = get_props(view_id);
        for c in effective_children(view_id, &props, &subviews) {
            walk(c, text, depth + 1);
        }
    }
    walk(root_view, text, 0);
}

pub fn update_props(view_id: usize, f: impl FnOnce(&mut ViewProps)) {
    if view_id == 0 {
        return;
    }
    if let Ok(mut st) = store().lock() {
        let entry = st.props.entry(view_id).or_default();
        f(entry);
        DIRTY.store(true, Ordering::Release);
    }
}

fn find_scroll_or_text(
    view_id: usize,
    depth: usize,
    view_lookup: &impl Fn(usize) -> Option<(CGRect, Vec<usize>)>,
) -> bool {
    if depth > 10 || view_id == 0 {
        return false;
    }
    if is_kind_of(view_id, "NSScrollView") || is_kind_of(view_id, "NSTextView") {
        return true;
    }
    let props = get_props(view_id);
    let subs = view_lookup(view_id).map(|(_, s)| s).unwrap_or_default();
    let children = effective_children(view_id, &props, &subs);
    children
        .into_iter()
        .any(|c| find_scroll_or_text(c, depth + 1, view_lookup))
}

/// Replaces `old_id` with `new_id` in every view's `arranged_subviews` list.
pub fn replace_child_everywhere(old_id: usize, new_id: usize) {
    if old_id == 0 || old_id == new_id {
        return;
    }
    if let Ok(mut st) = store().lock() {
        for p in st.props.values_mut() {
            for slot in &mut p.arranged_subviews {
                if *slot == old_id {
                    *slot = new_id;
                }
            }
        }
        DIRTY.store(true, Ordering::Release);
    }
}

#[must_use]
pub fn get_props(view_id: usize) -> ViewProps {
    store()
        .lock()
        .ok()
        .and_then(|st| st.props.get(&view_id).cloned())
        .unwrap_or_default()
}

pub fn bind_layer_to_view(layer_id: usize, view_id: usize) {
    if layer_id != 0 && view_id != 0 {
        if let Ok(mut st) = store().lock() {
            st.layer_to_view.insert(layer_id, view_id);
        }
    }
}

pub fn update_layer_props(layer_id: usize, f: impl FnOnce(&mut ViewProps)) {
    if layer_id == 0 {
        return;
    }
    let view_id = store()
        .lock()
        .ok()
        .and_then(|st| st.layer_to_view.get(&layer_id).copied())
        .unwrap_or(0);
    if view_id != 0 {
        update_props(view_id, f);
    }
}

pub fn class_name_of(obj: usize) -> String {
    if obj == 0 {
        return String::new();
    }
    let cls = object_get_class(obj as Id);
    if cls.is_null() {
        return String::new();
    }
    // SAFETY: `class_get_name` returns a static or heap-owned C string.
    unsafe { CStr::from_ptr(class_get_name(cls)) }
        .to_string_lossy()
        .into_owned()
}

/// Dispatches a real click into the first visible guest `NSButton` whose title
/// matches `title`, returning `true` if found and dispatched.
pub fn handle_click_by_title(title: &str) -> bool {
    let hit = store().lock().ok().and_then(|st| {
        st.hits
            .iter()
            .rev()
            .find(|h| {
                h.label.as_deref() == Some(title)
                    || st.props.get(&h.view_id).and_then(|p| p.title.as_deref()) == Some(title)
            })
            .cloned()
    });
    let Some(h) = hit else {
        return false;
    };
    if let Some(seg) = h.segment_idx {
        update_props(h.view_id, |p| p.state = seg);
    }
    if h.target != 0 && h.action != 0 {
        tracing::info!(
            "Dispatching test click title={title:?} view={:#x} target={:#x} action={:#x}",
            h.view_id,
            h.target,
            h.action
        );
        let send: extern "C" fn(Id, Sel, Id) = unsafe {
            std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
        };
        send(h.target as Id, h.action as Sel, h.view_id as Id);
        mark_dirty();
        return true;
    }
    if h.view_id != 0 {
        let sel = unloved_objc::sel_register_name(c"mouseDown:".as_ptr());
        if unloved_objc::objc_lookup_imp_quiet(h.view_id as Id, sel) != 0 {
            tracing::info!(
                "Dispatching test mouseDown title={title:?} view={:#x}",
                h.view_id
            );
            let send: extern "C" fn(Id, Sel, Id) = unsafe {
                std::mem::transmute(
                    unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize,
                )
            };
            send(h.view_id as Id, sel, std::ptr::null_mut());
            mark_dirty();
            return true;
        }
    }
    false
}

fn clamp_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn prev_char_boundary(s: &str, idx: usize) -> usize {
    let idx = clamp_char_boundary(s, idx);
    if idx == 0 {
        return 0;
    }
    s[..idx]
        .char_indices()
        .next_back()
        .map(|(i, _)| i)
        .unwrap_or(0)
}

fn next_char_boundary(s: &str, idx: usize) -> usize {
    let idx = clamp_char_boundary(s, idx);
    if idx >= s.len() {
        return s.len();
    }
    s[idx..]
        .char_indices()
        .nth(1)
        .map(|(i, _)| idx + i)
        .unwrap_or(s.len())
}

fn editor_lines(text: &str) -> Vec<(usize, usize, &str)> {
    let mut out = Vec::new();
    let mut start = 0usize;
    for (idx, ch) in text.char_indices() {
        if ch == '\n' {
            out.push((start, idx, &text[start..idx]));
            start = idx + 1;
        }
    }
    out.push((start, text.len(), &text[start..]));
    out
}

fn byte_to_line_col(text: &str, byte_idx: usize) -> (usize, usize) {
    let b = clamp_char_boundary(text, byte_idx);
    let lines = editor_lines(text);
    for (li, &(start, end, _)) in lines.iter().enumerate() {
        if b <= end || li + 1 == lines.len() {
            return (li, b.saturating_sub(start));
        }
    }
    (0, 0)
}

fn selected_range(st: &TextEditorState, text_len: usize) -> Option<(usize, usize)> {
    let a = st.sel_anchor?;
    let c = st.cursor_byte.min(text_len);
    let a = a.min(text_len);
    if a == c {
        None
    } else {
        Some((a.min(c), a.max(c)))
    }
}

fn byte_at_point(
    text: &str,
    vp: (f64, f64, f64, f64, f64, f64, f32),
    scroll_y: f64,
    x: f64,
    y: f64,
) -> usize {
    let (vx, vy, _vw, _vh, gutter_w, line_h, font_size) = vp;
    let lines = editor_lines(text);
    let rel_y = (y - (vy + 8.0) + scroll_y).max(0.0);
    let li = ((rel_y / line_h).floor() as usize).min(lines.len().saturating_sub(1));
    let (start, end, line_str) = lines[li];
    let text_x = vx + gutter_w + 10.0;
    let rel_x = (x - text_x).max(0.0);
    if rel_x <= 0.0 || line_str.is_empty() {
        return start;
    }
    let mut best_byte = start;
    let mut prev_w = 0.0;
    for (off, ch) in line_str.char_indices() {
        let next_off = off + ch.len_utf8();
        let w = measure_text(&line_str[..next_off], font_size);
        let mid = (prev_w + w) * 0.5;
        if rel_x < mid {
            return start + off;
        }
        best_byte = start + next_off;
        prev_w = w;
    }
    best_byte.min(end)
}

fn word_bounds(text: &str, pos: usize) -> (usize, usize) {
    let p = clamp_char_boundary(text, pos);
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut start = p;
    for (i, ch) in text[..p].char_indices().rev() {
        if is_word(ch) {
            start = i;
        } else {
            break;
        }
    }
    let mut end = p;
    for (i, ch) in text[p..].char_indices() {
        if is_word(ch) {
            end = p + i + ch.len_utf8();
        } else {
            break;
        }
    }
    (start, end)
}

type EditorViewport = (f64, f64, f64, f64, f64, f64, f32);

fn hit_text_view(x: f64, y: f64) -> Option<(usize, EditorViewport)> {
    let st = store().lock().ok()?;
    for (&tv_id, es) in &st.editor_states {
        if let Some(vp) = es.viewport {
            let (vx, vy, vw, vh, _, _, _) = vp;
            if x >= vx && x <= vx + vw && y >= vy && y <= vy + vh {
                return Some((tv_id, vp));
            }
        }
    }
    None
}

fn ensure_caret_visible(es: &mut TextEditorState, text: &str) {
    let Some((_vx, _vy, _vw, vh, _gw, line_h, _fs)) = es.viewport else {
        return;
    };
    let (li, _) = byte_to_line_col(text, es.cursor_byte);
    let top = li as f64 * line_h;
    let bot = top + line_h;
    let visible_h = (vh - 16.0).max(line_h);
    if top < es.scroll_y {
        es.scroll_y = top;
    } else if bot > es.scroll_y + visible_h {
        es.scroll_y = (bot - visible_h).max(0.0);
    }
}

fn find_matches(text: &str, query: &str) -> Vec<(usize, usize)> {
    if query.is_empty() {
        return Vec::new();
    }
    let q_lower = query.to_lowercase();
    let t_lower = text.to_lowercase();
    if t_lower.len() != text.len() {
        // Fallback char-by-char when case folding changes UTF-8 byte length.
        let mut out = Vec::new();
        let q_chars: Vec<char> = q_lower.chars().collect();
        let t_idx: Vec<(usize, char)> = text.char_indices().collect();
        if q_chars.is_empty() || q_chars.len() > t_idx.len() {
            return out;
        }
        let mut i = 0;
        while i + q_chars.len() <= t_idx.len() {
            let matched = q_chars.iter().enumerate().all(|(k, qc)| {
                t_idx[i + k]
                    .1
                    .to_lowercase()
                    .next()
                    .is_some_and(|tc| tc == *qc)
            });
            if matched {
                let start = t_idx[i].0;
                let end = if i + q_chars.len() < t_idx.len() {
                    t_idx[i + q_chars.len()].0
                } else {
                    text.len()
                };
                out.push((start, end));
                i += q_chars.len();
            } else {
                i += 1;
            }
        }
        return out;
    }
    let mut out = Vec::new();
    let mut offset = 0;
    while let Some(pos) = t_lower[offset..].find(&q_lower) {
        let start = offset + pos;
        let end = start + q_lower.len();
        out.push((start, end));
        offset = end;
    }
    out
}

fn word_step_left(text: &str, cur: usize) -> usize {
    let mut p = clamp_char_boundary(text, cur);
    while p > 0 {
        let prev = prev_char_boundary(text, p);
        let ch = text[prev..p].chars().next().unwrap_or(' ');
        if ch.is_alphanumeric() || ch == '_' {
            break;
        }
        p = prev;
    }
    while p > 0 {
        let prev = prev_char_boundary(text, p);
        let ch = text[prev..p].chars().next().unwrap_or(' ');
        if !(ch.is_alphanumeric() || ch == '_') {
            break;
        }
        p = prev;
    }
    p
}

fn word_step_right(text: &str, cur: usize) -> usize {
    let mut p = clamp_char_boundary(text, cur);
    while p < text.len() {
        let ch = text[p..].chars().next().unwrap_or(' ');
        if ch.is_alphanumeric() || ch == '_' {
            break;
        }
        p = next_char_boundary(text, p);
    }
    while p < text.len() {
        let ch = text[p..].chars().next().unwrap_or(' ');
        if !(ch.is_alphanumeric() || ch == '_') {
            break;
        }
        p = next_char_boundary(text, p);
    }
    p
}

fn apply_text_edit(tv_id: usize, text: &str, new_cursor: usize) {
    let owned = text.to_string();
    crate::quartzcore::update_text_view_storage(tv_id, &owned);
    if let Ok(mut st) = store().lock() {
        let prev_text = st
            .props
            .get(&tv_id)
            .and_then(|p| p.string_value.clone())
            .unwrap_or_default();
        let prev_cursor = st
            .editor_states
            .get(&tv_id)
            .map(|e| e.cursor_byte)
            .unwrap_or(0);
        st.props.entry(tv_id).or_default().string_value = Some(owned.clone());
        let es = st.editor_states.entry(tv_id).or_default();
        if prev_text != owned {
            es.undo_stack.push((prev_text, prev_cursor));
            if es.undo_stack.len() > MAX_UNDO_ENTRIES {
                es.undo_stack.remove(0);
            }
            es.redo_stack.clear();
            es.dirty = true;
        }
        es.cursor_byte = clamp_char_boundary(&owned, new_cursor);
        es.sel_anchor = None;
        ensure_caret_visible(es, &owned);
        DIRTY.store(true, Ordering::Release);
    }
    crate::quartzcore::set_active_document_edited(true);
}

fn apply_undo_redo_snapshot(tv_id: usize, text: String, cursor: usize) {
    crate::quartzcore::update_text_view_storage(tv_id, &text);
    if let Ok(mut st) = store().lock() {
        st.props.entry(tv_id).or_default().string_value = Some(text.clone());
        let es = st.editor_states.entry(tv_id).or_default();
        es.cursor_byte = clamp_char_boundary(&text, cursor);
        es.sel_anchor = None;
        es.dirty = true;
        ensure_caret_visible(es, &text);
        DIRTY.store(true, Ordering::Release);
    }
    crate::quartzcore::set_active_document_edited(true);
}

fn select_find_match(tv_id: usize, text: &str, step: isize) {
    if let Ok(mut st) = store().lock() {
        let es = st.editor_states.entry(tv_id).or_default();
        let matches = find_matches(text, &es.find_query);
        if matches.is_empty() {
            es.find_match_idx = 0;
            DIRTY.store(true, Ordering::Release);
            return;
        }
        let n = matches.len();
        let idx = if step == 0 {
            es.find_match_idx.min(n - 1)
        } else if step > 0 {
            (es.find_match_idx + 1) % n
        } else {
            (es.find_match_idx + n - 1) % n
        };
        es.find_match_idx = idx;
        let (a, b) = matches[idx];
        es.sel_anchor = Some(a);
        es.cursor_byte = b;
        ensure_caret_visible(es, text);
        DIRTY.store(true, Ordering::Release);
    }
}

/// Dispatches a real click into the guest `NSButton` / `NSControl`'s
/// `target`/`action` handler if `(x, y)` hits a rendered control, or focuses
/// and positions the caret inside an `NSTextView`.
pub fn handle_click(x: f64, y: f64) -> bool {
    handle_click_ext(x, y, 1)
}

/// Extended click handler supporting single-click caret placement, double-click
/// word selection, and triple-click line selection in `NSTextView`.
pub fn handle_click_ext(x: f64, y: f64, click_count: u32) -> bool {
    let hit = store().lock().ok().and_then(|st| {
        st.hits
            .iter()
            .rev()
            .find(|h| x >= h.x && x <= h.x + h.w && y >= h.y && y <= h.y + h.h)
            .cloned()
    });
    if let Some(h) = hit {
        if let Some(seg) = h.segment_idx {
            update_props(h.view_id, |p| p.state = seg);
        }
        // Also dispatch `mouseDown:` for custom clickable rows (e.g. sidebar MenuItem).
        if h.target != 0 && h.action != 0 {
            tracing::info!(
                "Dispatching AppKit control click view={:#x} target={:#x} action={:#x}",
                h.view_id,
                h.target,
                h.action
            );
            let send: extern "C" fn(Id, Sel, Id) = unsafe {
                std::mem::transmute(
                    unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize,
                )
            };
            send(h.target as Id, h.action as Sel, h.view_id as Id);
            mark_dirty();
            return true;
        }
        if h.view_id != 0 {
            let sel = unloved_objc::sel_register_name(c"mouseDown:".as_ptr());
            if unloved_objc::objc_lookup_imp_quiet(h.view_id as Id, sel) != 0 {
                let send: extern "C" fn(Id, Sel, Id) = unsafe {
                    std::mem::transmute(
                        unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize,
                    )
                };
                send(h.view_id as Id, sel, std::ptr::null_mut());
                mark_dirty();
                return true;
            }
        }
        return false;
    }
    if let Some((tv_id, vp)) = hit_text_view(x, y) {
        if let Ok(mut st) = store().lock() {
            let text = st
                .props
                .get(&tv_id)
                .and_then(|p| p.string_value.clone())
                .unwrap_or_default();
            st.active_text_view = tv_id;
            let es = st.editor_states.entry(tv_id).or_default();
            let pos = byte_at_point(&text, vp, es.scroll_y, x, y);
            match click_count {
                2 => {
                    let (a, b) = word_bounds(&text, pos);
                    es.sel_anchor = Some(a);
                    es.cursor_byte = b;
                }
                3.. => {
                    let (li, _) = byte_to_line_col(&text, pos);
                    let lines = editor_lines(&text);
                    let (ls, le, _) = lines[li];
                    es.sel_anchor = Some(ls);
                    es.cursor_byte = (le + 1).min(text.len());
                }
                _ => {
                    es.cursor_byte = pos;
                    es.sel_anchor = None;
                }
            }
            DIRTY.store(true, Ordering::Release);
            return true;
        }
    }
    false
}

/// Extends the active `NSTextView` selection while dragging the mouse.
pub fn handle_drag(x: f64, y: f64) -> bool {
    let Ok(mut st) = store().lock() else {
        return false;
    };
    let tv_id = st.active_text_view;
    if tv_id == 0 {
        return false;
    }
    let Some(vp) = st.editor_states.get(&tv_id).and_then(|e| e.viewport) else {
        return false;
    };
    let text = st
        .props
        .get(&tv_id)
        .and_then(|p| p.string_value.clone())
        .unwrap_or_default();
    let es = st.editor_states.entry(tv_id).or_default();
    let pos = byte_at_point(&text, vp, es.scroll_y, x, y);
    if es.sel_anchor.is_none() {
        es.sel_anchor = Some(es.cursor_byte);
    }
    if es.cursor_byte != pos {
        es.cursor_byte = pos;
        ensure_caret_visible(es, &text);
        DIRTY.store(true, Ordering::Release);
        return true;
    }
    false
}

/// Scrolls the hovered or active `NSTextView` vertically by `dy` pixels/lines.
pub fn handle_scroll(x: f64, y: f64, dy: f64) -> bool {
    let target = hit_text_view(x, y).map(|(id, _)| id).or_else(|| {
        store().lock().ok().and_then(|st| {
            if st.active_text_view != 0 && st.editor_states.contains_key(&st.active_text_view) {
                Some(st.active_text_view)
            } else {
                st.editor_states.keys().next().copied()
            }
        })
    });
    let Some(tv_id) = target else {
        return false;
    };
    let Ok(mut st) = store().lock() else {
        return false;
    };
    let text = st
        .props
        .get(&tv_id)
        .and_then(|p| p.string_value.clone())
        .unwrap_or_default();
    let es = st.editor_states.entry(tv_id).or_default();
    let Some((_vx, _vy, _vw, vh, _gw, line_h, _fs)) = es.viewport else {
        return false;
    };
    let total_lines = editor_lines(&text).len();
    let content_h = total_lines as f64 * line_h + 16.0;
    let max_scroll = (content_h - vh).max(0.0);
    let delta = if dy.abs() <= 5.0 {
        dy * line_h * 3.0
    } else {
        dy
    };
    let next = (es.scroll_y - delta).clamp(0.0, max_scroll);
    if (next - es.scroll_y).abs() > 0.01 {
        es.scroll_y = next;
        DIRTY.store(true, Ordering::Release);
        return true;
    }
    false
}

/// Handles keyboard input for the active `NSTextView` (typing, deletion,
/// navigation, selection, clipboard shortcuts, and Cmd/Ctrl+S save).
pub fn handle_key_down(
    key_code: u16,
    chars: &str,
    chars_no_mods: &str,
    modifier_flags: u64,
) -> bool {
    let (tv_id, mut text, cur, anchor, vp) = {
        let Ok(st) = store().lock() else {
            return false;
        };
        let id = if st.active_text_view != 0 {
            st.active_text_view
        } else if let Some(&first) = st.editor_states.keys().next() {
            first
        } else {
            return false;
        };
        let txt = st
            .props
            .get(&id)
            .and_then(|p| p.string_value.clone())
            .unwrap_or_default();
        let es = st.editor_states.get(&id).cloned().unwrap_or_default();
        (id, txt, es.cursor_byte, es.sel_anchor, es.viewport)
    };
    let cur = clamp_char_boundary(&text, cur);
    let sel = anchor.and_then(|a| {
        let a = clamp_char_boundary(&text, a);
        if a == cur {
            None
        } else {
            Some((a.min(cur), a.max(cur)))
        }
    });
    let shift = (modifier_flags & (1 << 17)) != 0;
    let alt = (modifier_flags & (1 << 19)) != 0;
    let ctrl_or_cmd = (modifier_flags & (1 << 18)) != 0 || (modifier_flags & (1 << 20)) != 0;

    let find_open = store()
        .lock()
        .ok()
        .and_then(|st| st.editor_states.get(&tv_id).map(|e| e.find_open))
        .unwrap_or(false);

    if find_open && !ctrl_or_cmd {
        match key_code {
            53 => {
                // Escape closes find bar.
                if let Ok(mut st) = store().lock() {
                    if let Some(es) = st.editor_states.get_mut(&tv_id) {
                        es.find_open = false;
                        DIRTY.store(true, Ordering::Release);
                    }
                }
                return true;
            }
            36 | 76 => {
                // Return jumps to next match (Shift+Return = previous).
                select_find_match(tv_id, &text, if shift { -1 } else { 1 });
                return true;
            }
            51 => {
                // Backspace edits find query.
                if let Ok(mut st) = store().lock() {
                    if let Some(es) = st.editor_states.get_mut(&tv_id) {
                        es.find_query.pop();
                        es.find_match_idx = 0;
                        DIRTY.store(true, Ordering::Release);
                    }
                }
                select_find_match(tv_id, &text, 0);
                return true;
            }
            _ => {
                if !chars.is_empty() && !chars.chars().all(|c| c.is_control()) {
                    let filtered: String = chars.chars().filter(|c| !c.is_control()).collect();
                    if !filtered.is_empty() {
                        if let Ok(mut st) = store().lock() {
                            if let Some(es) = st.editor_states.get_mut(&tv_id) {
                                es.find_query.push_str(&filtered);
                                es.find_match_idx = 0;
                                DIRTY.store(true, Ordering::Release);
                            }
                        }
                        select_find_match(tv_id, &text, 0);
                        return true;
                    }
                }
                return true;
            }
        }
    }

    let set_caret = |pos: usize, keep_anchor: bool| {
        if let Ok(mut st) = store().lock() {
            st.active_text_view = tv_id;
            let es = st.editor_states.entry(tv_id).or_default();
            let clamped = clamp_char_boundary(&text, pos);
            if keep_anchor {
                if es.sel_anchor.is_none() {
                    es.sel_anchor = Some(cur);
                }
            } else {
                es.sel_anchor = None;
            }
            es.cursor_byte = clamped;
            ensure_caret_visible(es, &text);
            DIRTY.store(true, Ordering::Release);
        }
    };

    if ctrl_or_cmd {
        let lower = chars_no_mods.to_ascii_lowercase();
        match lower.as_str() {
            "a" => {
                if let Ok(mut st) = store().lock() {
                    st.active_text_view = tv_id;
                    let es = st.editor_states.entry(tv_id).or_default();
                    es.sel_anchor = Some(0);
                    es.cursor_byte = text.len();
                    DIRTY.store(true, Ordering::Release);
                }
                return true;
            }
            "c" => {
                if let Some((a, b)) = sel {
                    crate::pasteboard::set_text_internal(
                        "public.utf8-plain-text",
                        &text[a..b],
                        true,
                    );
                }
                return true;
            }
            "x" => {
                if let Some((a, b)) = sel {
                    crate::pasteboard::set_text_internal(
                        "public.utf8-plain-text",
                        &text[a..b],
                        true,
                    );
                    text.replace_range(a..b, "");
                    apply_text_edit(tv_id, &text, a);
                }
                return true;
            }
            "v" => {
                crate::pasteboard::poll_host_clipboard();
                if let Some(clip) = crate::pasteboard::get_text_internal("public.utf8-plain-text") {
                    let (a, b) = sel.unwrap_or((cur, cur));
                    let normalized = clip.replace("\r\n", "\n").replace('\r', "\n");
                    text.replace_range(a..b, &normalized);
                    apply_text_edit(tv_id, &text, a + normalized.len());
                }
                return true;
            }
            "s" => {
                if let Some(path) = crate::quartzcore::current_document_file_path() {
                    if let Err(err) = std::fs::write(&path, text.as_bytes()) {
                        tracing::warn!("Failed saving {path}: {err}");
                    } else {
                        tracing::info!("Saved document to {path}");
                        if let Ok(mut st) = store().lock() {
                            if let Some(es) = st.editor_states.get_mut(&tv_id) {
                                es.dirty = false;
                            }
                            DIRTY.store(true, Ordering::Release);
                        }
                        crate::quartzcore::set_active_document_edited(false);
                    }
                }
                return true;
            }
            "z" if !shift => {
                let snap = store().lock().ok().and_then(|mut st| {
                    let es = st.editor_states.entry(tv_id).or_default();
                    let prev = es.undo_stack.pop()?;
                    es.redo_stack.push((text.clone(), cur));
                    Some(prev)
                });
                if let Some((prev_txt, prev_cur)) = snap {
                    apply_undo_redo_snapshot(tv_id, prev_txt, prev_cur);
                }
                return true;
            }
            "z" | "y" => {
                let snap = store().lock().ok().and_then(|mut st| {
                    let es = st.editor_states.entry(tv_id).or_default();
                    let next = es.redo_stack.pop()?;
                    es.undo_stack.push((text.clone(), cur));
                    Some(next)
                });
                if let Some((next_txt, next_cur)) = snap {
                    apply_undo_redo_snapshot(tv_id, next_txt, next_cur);
                }
                return true;
            }
            "f" => {
                if let Ok(mut st) = store().lock() {
                    st.active_text_view = tv_id;
                    let es = st.editor_states.entry(tv_id).or_default();
                    es.find_open = true;
                    if let Some((a, b)) = sel {
                        let snippet = &text[a..b];
                        if !snippet.contains('\n') && snippet.len() <= 128 {
                            es.find_query = snippet.to_string();
                            es.find_match_idx = 0;
                        }
                    }
                    DIRTY.store(true, Ordering::Release);
                }
                select_find_match(tv_id, &text, 0);
                return true;
            }
            "g" => {
                select_find_match(tv_id, &text, if shift { -1 } else { 1 });
                return true;
            }
            _ => {}
        }
        // Cmd+Left/Right = line start/end, Cmd+Up/Down = document start/end.
        match key_code {
            123 => {
                let (li, _) = byte_to_line_col(&text, cur);
                let ls = editor_lines(&text)[li].0;
                set_caret(ls, shift);
                return true;
            }
            124 => {
                let (li, _) = byte_to_line_col(&text, cur);
                let le = editor_lines(&text)[li].1;
                set_caret(le, shift);
                return true;
            }
            126 => {
                set_caret(0, shift);
                return true;
            }
            125 => {
                set_caret(text.len(), shift);
                return true;
            }
            _ => return false,
        }
    }

    match key_code {
        51 => {
            // Backspace (Alt+Backspace deletes previous word)
            if let Some((a, b)) = sel {
                text.replace_range(a..b, "");
                apply_text_edit(tv_id, &text, a);
            } else if cur > 0 {
                let prev = if alt {
                    word_step_left(&text, cur)
                } else {
                    prev_char_boundary(&text, cur)
                };
                text.replace_range(prev..cur, "");
                apply_text_edit(tv_id, &text, prev);
            }
            return true;
        }
        117 => {
            // Forward delete
            if let Some((a, b)) = sel {
                text.replace_range(a..b, "");
                apply_text_edit(tv_id, &text, a);
            } else if cur < text.len() {
                let next = if alt {
                    word_step_right(&text, cur)
                } else {
                    next_char_boundary(&text, cur)
                };
                text.replace_range(cur..next, "");
                apply_text_edit(tv_id, &text, cur);
            }
            return true;
        }
        36 | 76 => {
            let (a, b) = sel.unwrap_or((cur, cur));
            text.replace_range(a..b, "\n");
            apply_text_edit(tv_id, &text, a + 1);
            return true;
        }
        48 => {
            let (a, b) = sel.unwrap_or((cur, cur));
            text.replace_range(a..b, "\t");
            apply_text_edit(tv_id, &text, a + 1);
            return true;
        }
        123 => {
            // Left arrow (Alt+Left jumps word)
            let target = if alt {
                word_step_left(&text, cur)
            } else if !shift {
                sel.map(|(a, _)| a)
                    .unwrap_or_else(|| prev_char_boundary(&text, cur))
            } else {
                prev_char_boundary(&text, cur)
            };
            set_caret(target, shift);
            return true;
        }
        124 => {
            // Right arrow (Alt+Right jumps word)
            let target = if alt {
                word_step_right(&text, cur)
            } else if !shift {
                sel.map(|(_, b)| b)
                    .unwrap_or_else(|| next_char_boundary(&text, cur))
            } else {
                next_char_boundary(&text, cur)
            };
            set_caret(target, shift);
            return true;
        }
        126 | 125 => {
            // Up / Down arrow
            let lines = editor_lines(&text);
            let (li, col_bytes) = byte_to_line_col(&text, cur);
            let target_li = if key_code == 126 {
                li.saturating_sub(1)
            } else {
                (li + 1).min(lines.len().saturating_sub(1))
            };
            let char_col = text[lines[li].0..lines[li].0 + col_bytes].chars().count();
            let (ts, te, tline) = lines[target_li];
            let new_off = tline
                .char_indices()
                .nth(char_col)
                .map(|(i, _)| i)
                .unwrap_or(tline.len());
            set_caret((ts + new_off).min(te), shift);
            return true;
        }
        115 => {
            // Home
            let (li, _) = byte_to_line_col(&text, cur);
            let ls = editor_lines(&text)[li].0;
            set_caret(ls, shift);
            return true;
        }
        119 => {
            // End
            let (li, _) = byte_to_line_col(&text, cur);
            let le = editor_lines(&text)[li].1;
            set_caret(le, shift);
            return true;
        }
        116 | 121 => {
            // PageUp / PageDown
            let lines = editor_lines(&text);
            let (li, col_bytes) = byte_to_line_col(&text, cur);
            let page_lines = vp
                .map(|(_, _, _, vh, _, lh, _)| ((vh - 16.0) / lh).max(1.0) as usize)
                .unwrap_or(20);
            let target_li = if key_code == 116 {
                li.saturating_sub(page_lines)
            } else {
                (li + page_lines).min(lines.len().saturating_sub(1))
            };
            let char_col = text[lines[li].0..lines[li].0 + col_bytes].chars().count();
            let (ts, te, tline) = lines[target_li];
            let new_off = tline
                .char_indices()
                .nth(char_col)
                .map(|(i, _)| i)
                .unwrap_or(tline.len());
            set_caret((ts + new_off).min(te), shift);
            return true;
        }
        _ => {}
    }

    if !chars.is_empty() && !chars.chars().all(|c| c.is_control()) {
        let filtered: String = chars
            .chars()
            .filter(|c| !c.is_control() || *c == '\t' || *c == '\n')
            .collect();
        if !filtered.is_empty() {
            let (a, b) = sel.unwrap_or((cur, cur));
            text.replace_range(a..b, &filtered);
            apply_text_edit(tv_id, &text, a + filtered.len());
            return true;
        }
    }
    false
}

pub(crate) fn is_grid_card_container(
    view_id: usize,
    view_lookup: &impl Fn(usize) -> Option<(CGRect, Vec<usize>)>,
) -> bool {
    let p = get_props(view_id);
    let subs = view_lookup(view_id).map(|(_, s)| s).unwrap_or_default();
    let children = effective_children(view_id, &p, &subs);
    if children.len() < 3 || is_kind_of(view_id, "NSStackView") {
        return false;
    }
    let mut has_label = false;
    let mut has_grid = false;
    for &c in &children {
        if is_kind_of(c, "NSTextField") {
            has_label = true;
        } else {
            let cp = get_props(c);
            let cs = view_lookup(c).map(|(_, s)| s).unwrap_or_default();
            let eff = effective_children(c, &cp, &cs);
            if !eff.is_empty() && eff.iter().all(|&ch| view_lookup(ch).is_some()) {
                let mut xs: Vec<i64> = eff
                    .iter()
                    .filter_map(|&ch| view_lookup(ch).map(|(f, _)| f.origin.x.round() as i64))
                    .collect();
                xs.sort_unstable();
                xs.dedup();
                if xs.len() >= 7 {
                    has_grid = true;
                }
            }
        }
    }
    has_label && has_grid
}

/// Returns a brief diagnostic summary of properties for `UNLOVED_DUMP_VIEW_TREE=1`.
#[must_use]
pub fn describe_props(view_id: usize) -> String {
    let p = get_props(view_id);
    let mut parts = Vec::new();
    if let Some(t) = p.title {
        parts.push(format!("title={t:?}"));
    }
    if let Some(s) = p.string_value {
        parts.push(format!("str={s:?}"));
    }
    if !p.arranged_subviews.is_empty() {
        parts.push(format!("arranged={}", p.arranged_subviews.len()));
    }
    if !p.grid_rows.is_empty() {
        parts.push(format!("rows={}", p.grid_rows.len()));
    }
    if p.hidden {
        parts.push("hidden".to_string());
    }
    if p.target != 0 && p.action != 0 {
        parts.push(format!("target={:#x} action={:#x}", p.target, p.action));
    }
    parts.join(" ")
}

// ---------------------------------------------------------------------------
// Software 2D Primitives
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Rgba(u8, u8, u8, u8);

#[inline]
fn blend(dst: u32, c: Rgba, alpha_scale: f32) -> u32 {
    let a = (f32::from(c.3) * alpha_scale).round() as u32;
    if a == 0 {
        return dst;
    }
    if a >= 255 {
        return (u32::from(c.0) << 16) | (u32::from(c.1) << 8) | u32::from(c.2);
    }
    let inv = 255 - a;
    let nr = (u32::from(c.0) * a + ((dst >> 16) & 0xFF) * inv + 127) / 255;
    let ng = (u32::from(c.1) * a + ((dst >> 8) & 0xFF) * inv + 127) / 255;
    let nb = (u32::from(c.2) * a + (dst & 0xFF) * inv + 127) / 255;
    (nr << 16) | (ng << 8) | nb
}

fn fill_rect(fb: &mut Framebuffer, x: f64, y: f64, w: f64, h: f64, c: Rgba) {
    let fw = fb.width() as i32;
    let fh = fb.height() as i32;
    let x0 = (x.floor() as i32).max(0);
    let y0 = (y.floor() as i32).max(0);
    let x1 = ((x + w).ceil() as i32).min(fw);
    let y1 = ((y + h).ceil() as i32).min(fh);
    let stride = fb.width();
    let px = fb.pixels_mut();
    for py in y0..y1 {
        let row = py as usize * stride;
        for px_i in x0..x1 {
            let idx = row + px_i as usize;
            px[idx] = blend(px[idx], c, 1.0);
        }
    }
}

fn fill_rounded(fb: &mut Framebuffer, x: f64, y: f64, w: f64, h: f64, r: f64, c: Rgba) {
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    let fw = fb.width() as i32;
    let fh = fb.height() as i32;
    let x0 = (x.floor() as i32).max(0);
    let y0 = (y.floor() as i32).max(0);
    let x1 = ((x + w).ceil() as i32).min(fw);
    let y1 = ((y + h).ceil() as i32).min(fh);
    let stride = fb.width();
    let px = fb.pixels_mut();
    for py in y0..y1 {
        let cy = py as f64 + 0.5;
        let row = py as usize * stride;
        for px_i in x0..x1 {
            let cx = px_i as f64 + 0.5;
            let dx = if cx < x + r {
                (x + r) - cx
            } else if cx > x + w - r {
                cx - (x + w - r)
            } else {
                0.0
            };
            let dy = if cy < y + r {
                (y + r) - cy
            } else if cy > y + h - r {
                cy - (y + h - r)
            } else {
                0.0
            };
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= r + 0.5 {
                let cov = if dist <= r - 0.5 {
                    1.0
                } else {
                    (r + 0.5 - dist).clamp(0.0, 1.0) as f32
                };
                let idx = row + px_i as usize;
                px[idx] = blend(px[idx], c, cov);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn fill_rounded_bordered(
    fb: &mut Framebuffer,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    r: f64,
    fill: Rgba,
    border: Rgba,
) {
    fill_rounded(fb, x, y, w, h, r, border);
    if w > 2.0 && h > 2.0 {
        fill_rounded(
            fb,
            x + 1.0,
            y + 1.0,
            w - 2.0,
            h - 2.0,
            (r - 1.0).max(0.0),
            fill,
        );
    }
}

fn stroke_rounded(fb: &mut Framebuffer, x: f64, y: f64, w: f64, h: f64, r: f64, c: Rgba) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    if r <= 0.0 {
        fill_rect(fb, x, y, w, 1.0, c);
        fill_rect(fb, x, y + (h - 1.0).max(0.0), w, 1.0, c);
        fill_rect(fb, x, y, 1.0, h, c);
        fill_rect(fb, x + (w - 1.0).max(0.0), y, 1.0, h, c);
        return;
    }
    let fw = fb.width() as i32;
    let fh = fb.height() as i32;
    let x0 = (x.floor() as i32).max(0);
    let y0 = (y.floor() as i32).max(0);
    let x1 = ((x + w).ceil() as i32).min(fw);
    let y1 = ((y + h).ceil() as i32).min(fh);
    let stride = fb.width();
    let px = fb.pixels_mut();
    for py in y0..y1 {
        let cy = py as f64 + 0.5;
        let row = py as usize * stride;
        for px_i in x0..x1 {
            let cx = px_i as f64 + 0.5;
            let dx = if cx < x + r {
                (x + r) - cx
            } else if cx > x + w - r {
                cx - (x + w - r)
            } else {
                0.0
            };
            let dy = if cy < y + r {
                (y + r) - cy
            } else if cy > y + h - r {
                cy - (y + h - r)
            } else {
                0.0
            };
            let dist = (dx * dx + dy * dy).sqrt();
            if dist >= r - 0.8 && dist <= r + 0.5 {
                let idx = row + px_i as usize;
                px[idx] = blend(px[idx], c, 1.0);
            }
        }
    }
}

fn measure_text(text: &str, size: f32) -> f64 {
    let Some(font) = system_font() else {
        return text.chars().count() as f64 * f64::from(size) * 0.56;
    };
    let scaled = font.as_scaled(PxScale::from(size));
    let mut w = 0.0f32;
    let mut prev = None;
    for ch in text.chars() {
        let g = scaled.glyph_id(ch);
        if let Some(p) = prev {
            w += scaled.kern(p, g);
        }
        w += scaled.h_advance(g);
        prev = Some(g);
    }
    f64::from(w)
}

fn draw_text(fb: &mut Framebuffer, text: &str, x: f64, y: f64, size: f32, c: Rgba) {
    let Some(font) = system_font() else {
        return;
    };
    let scaled = font.as_scaled(PxScale::from(size));
    let baseline = y as f32 + scaled.ascent();
    let mut caret = x as f32;
    let mut prev = None;
    let fw = fb.width() as i32;
    let fh = fb.height() as i32;
    let stride = fb.width();
    let px = fb.pixels_mut();
    for ch in text.chars() {
        let gid = scaled.glyph_id(ch);
        if let Some(p) = prev {
            caret += scaled.kern(p, gid);
        }
        let glyph = gid.with_scale_and_position(PxScale::from(size), point(caret, baseline));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, cov| {
                let ix = bounds.min.x as i32 + gx as i32;
                let iy = bounds.min.y as i32 + gy as i32;
                if ix >= 0 && ix < fw && iy >= 0 && iy < fh {
                    let idx = iy as usize * stride + ix as usize;
                    px[idx] = blend(px[idx], c, cov);
                }
            });
        }
        caret += scaled.h_advance(gid);
        prev = Some(gid);
    }
}

fn wrap_lines(text: &str, max_w: f64, size: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let mut cur = String::new();
        for word in para.split_whitespace() {
            let cand = if cur.is_empty() {
                word.to_string()
            } else {
                format!("{cur} {word}")
            };
            if !cur.is_empty() && measure_text(&cand, size) > max_w {
                lines.push(cur);
                cur = word.to_string();
            } else {
                cur = cand;
            }
        }
        lines.push(cur);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

// ---------------------------------------------------------------------------
// Recursive Real NSView Tree Renderer
// ---------------------------------------------------------------------------

/// Checks `cls` and its superclass chain for `target_name`.
pub fn is_kind_of(obj: usize, target_name: &str) -> bool {
    let mut cls = object_get_class(obj as Id);
    for _ in 0..16 {
        if cls.is_null() {
            return false;
        }
        let name = unsafe { CStr::from_ptr(class_get_name(cls)) }.to_string_lossy();
        if name == target_name {
            return true;
        }
        let next = unloved_objc::runtime::class_get_superclass(cls);
        if next == cls {
            break;
        }
        cls = next;
    }
    false
}

/// Paints the guest's real `NSView` hierarchy starting at `root_view` into `fb`.
/// When the app has registered `NSStatusItem`s (or responds to `openSettings`
/// with no visible window), also renders a genuine top `NSStatusBar` host
/// strip displaying every guest status-bar button wired to its real
/// `target`/`action` handler.
pub fn paint_view_tree(
    root_view: usize,
    app_title: &str,
    delegate_ptr: usize,
    fb: &mut Framebuffer,
    view_lookup: &impl Fn(usize) -> Option<(CGRect, Vec<usize>)>,
) {
    if fb.width() == 0 || fb.height() == 0 {
        return;
    }
    let w = fb.width() as f64;
    let h = fb.height() as f64;
    let mut hits = Vec::new();

    let status_items: Vec<_> = crate::quartzcore::status_bar_items()
        .into_iter()
        .filter(|s| s.visible)
        .collect();
    let open_settings_sel = unloved_objc::sel_register_name(c"openSettings".as_ptr());
    let has_open_settings = delegate_ptr != 0
        && unloved_objc::objc_lookup_imp_quiet(delegate_ptr as Id, open_settings_sel) != 0;
    let show_bar = !status_items.is_empty() || (root_view == 0 && has_open_settings);
    let bar_h = if show_bar { 36.0 } else { 0.0 };

    if show_bar {
        fill_rect(fb, 0.0, 0.0, w, bar_h, Rgba(234, 237, 243, 255));
        fill_rect(fb, 0.0, bar_h - 1.0, w, 1.0, Rgba(205, 210, 220, 255));
        draw_text(fb, app_title, 14.0, 10.0, 13.0, Rgba(24, 28, 36, 255));

        let mut rx = w - 12.0;
        if has_open_settings {
            let lbl = "Settings";
            let bw = measure_text(lbl, 12.0) + 24.0;
            rx -= bw;
            fill_rounded_bordered(
                fb,
                rx,
                6.0,
                bw,
                24.0,
                6.0,
                Rgba(10, 122, 255, 255),
                Rgba(10, 110, 232, 255),
            );
            draw_text(fb, lbl, rx + 12.0, 11.0, 12.0, Rgba(255, 255, 255, 255));
            hits.push(ClickHit {
                x: rx,
                y: 6.0,
                w: bw,
                h: 24.0,
                view_id: delegate_ptr,
                target: delegate_ptr,
                action: open_settings_sel as usize,
                label: Some(lbl.to_string()),
                segment_idx: None,
            });
            rx -= 8.0;
        }
        for (idx, item) in status_items.iter().rev().enumerate() {
            let p = get_props(item.button);
            let label = p
                .title
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    let cls = class_name_of(p.target);
                    if cls.is_empty() {
                        None
                    } else {
                        Some(format!("#{}", status_items.len() - idx))
                    }
                })
                .unwrap_or_else(|| format!("Item {}", status_items.len() - idx));
            let bw = (measure_text(&label, 12.0) + 20.0).max(42.0);
            rx -= bw;
            if rx < 110.0 {
                break;
            }
            fill_rounded_bordered(
                fb,
                rx,
                6.0,
                bw,
                24.0,
                6.0,
                Rgba(255, 255, 255, 255),
                Rgba(195, 200, 210, 255),
            );
            let lw = measure_text(&label, 12.0);
            draw_text(
                fb,
                &label,
                rx + (bw - lw) * 0.5,
                11.0,
                12.0,
                Rgba(24, 28, 36, 255),
            );
            if p.target != 0 && p.action != 0 {
                hits.push(ClickHit {
                    x: rx,
                    y: 6.0,
                    w: bw,
                    h: 24.0,
                    view_id: item.button,
                    target: p.target,
                    action: p.action,
                    label: Some(label),
                    segment_idx: None,
                });
            }
            rx -= 6.0;
        }
    }

    if root_view != 0 {
        paint_node(
            root_view,
            0.0,
            bar_h,
            w,
            (h - bar_h).max(1.0),
            h,
            0,
            fb,
            view_lookup,
            &mut hits,
        );
    } else {
        let msg = format!("{app_title} is running in the menu bar.");
        let mw = measure_text(&msg, 15.0);
        draw_text(
            fb,
            &msg,
            ((w - mw) * 0.5).max(16.0),
            bar_h + (h - bar_h) * 0.42,
            15.0,
            Rgba(40, 44, 52, 255),
        );
        let sub = if has_open_settings {
            "Click Settings or any menu-bar item above to open its window."
        } else {
            "Click any menu-bar item above to open its popup."
        };
        let sw = measure_text(sub, 12.5);
        draw_text(
            fb,
            sub,
            ((w - sw) * 0.5).max(16.0),
            bar_h + (h - bar_h) * 0.42 + 28.0,
            12.5,
            Rgba(104, 112, 126, 255),
        );
    }

    if let Ok(mut st) = store().lock() {
        st.hits = hits;
    }
}

fn find_first_text(
    view_id: usize,
    depth: usize,
    view_lookup: &impl Fn(usize) -> Option<(CGRect, Vec<usize>)>,
) -> Option<String> {
    if view_id == 0 || depth > 6 {
        return None;
    }
    let p = get_props(view_id);
    if let Some(s) = p.string_value.as_ref().filter(|s| !s.is_empty()) {
        return Some(s.clone());
    }
    if let Some(t) = p.title.as_ref().filter(|s| !s.is_empty()) {
        return Some(t.clone());
    }
    let subviews = view_lookup(view_id).map(|(_, s)| s).unwrap_or_default();
    for c in effective_children(view_id, &p, &subviews) {
        if let Some(s) = find_first_text(c, depth + 1, view_lookup) {
            return Some(s);
        }
    }
    None
}

fn effective_children(view_id: usize, props: &ViewProps, subviews: &[usize]) -> Vec<usize> {
    let mut out = Vec::new();
    for &id in &props.arranged_subviews {
        if id != 0 && !out.contains(&id) {
            out.push(id);
        }
    }
    for &id in subviews {
        if id != 0 && !out.contains(&id) {
            out.push(id);
        }
    }
    for row in &props.grid_rows {
        for &id in row {
            if id != 0 && !out.contains(&id) {
                out.push(id);
            }
        }
    }
    let _ = view_id;
    out
}

#[allow(clippy::too_many_arguments)]
fn estimate_height(
    view_id: usize,
    max_w: f64,
    depth: usize,
    view_lookup: &impl Fn(usize) -> Option<(CGRect, Vec<usize>)>,
) -> f64 {
    if depth > 14 {
        return 0.0;
    }
    let props = get_props(view_id);
    if props.hidden {
        return 0.0;
    }
    let cls = class_name_of(view_id);
    let (frame, subviews) =
        view_lookup(view_id).unwrap_or((unloved_coregraphics::CG_RECT_ZERO, Vec::new()));
    let children = effective_children(view_id, &props, &subviews);

    if is_kind_of(view_id, "NSTextField")
        || is_kind_of(view_id, "NSTextView")
        || props.string_value.is_some()
    {
        if let Some(ref s) = props.string_value {
            if !s.is_empty() {
                let sz = props.font_size.unwrap_or(13.0);
                let lines = wrap_lines(s, (max_w - 8.0).max(40.0), sz);
                return (lines.len() as f64 * (f64::from(sz) * 1.35) + 4.0).max(20.0);
            }
        }
    }
    if is_kind_of(view_id, "NSVisualEffectView") && children.is_empty() {
        return 0.0;
    }
    if is_kind_of(view_id, "NSSegmentedControl") {
        return frame.size.height.clamp(24.0, 30.0);
    }
    if is_kind_of(view_id, "NSButton") || is_kind_of(view_id, "NSSwitch") || props.title.is_some() {
        return frame.size.height.max(26.0);
    }
    if is_kind_of(view_id, "NSImageView") {
        return frame.size.height.clamp(48.0, 120.0);
    }
    if cls.contains("Separator") {
        return 12.0;
    }
    if !props.grid_rows.is_empty() {
        let mut total = 0.0;
        for row in &props.grid_rows {
            let col_w = (max_w / row.len().max(1) as f64).max(40.0);
            let rh = row
                .iter()
                .map(|&c| estimate_height(c, col_w, depth + 1, view_lookup))
                .fold(24.0, f64::max);
            total += rh + 8.0;
        }
        return total;
    }
    if (is_kind_of(view_id, "NSStackView") || !props.arranged_subviews.is_empty())
        && !children.is_empty()
    {
        let (top, left, bottom, right) = props.edge_insets;
        let inner_w = (max_w - left - right).max(20.0);
        let spacing = if props.spacing > 0.0 {
            props.spacing
        } else {
            8.0
        };
        if props.orientation == 1 {
            // Vertical stack
            let mut h = top + bottom;
            for (i, &c) in children.iter().enumerate() {
                if i > 0 {
                    h += spacing;
                }
                h += estimate_height(c, inner_w, depth + 1, view_lookup);
            }
            return h.max(24.0);
        }
        // Horizontal stack
        let cw = (inner_w / children.len().max(1) as f64).max(24.0);
        let max_h = children
            .iter()
            .map(|&c| estimate_height(c, cw, depth + 1, view_lookup))
            .fold(24.0, f64::max);
        return top + bottom + max_h;
    }
    if frame.size.height > 1.0 && children.is_empty() {
        return frame.size.height;
    }
    if !children.is_empty() {
        let mut total = 0.0;
        for &c in &children {
            total += estimate_height(c, max_w, depth + 1, view_lookup) + 6.0;
        }
        return total.max(frame.size.height);
    }
    frame.size.height.max(0.0)
}

#[allow(clippy::too_many_arguments)]
fn paint_node(
    view_id: usize,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    root_h: f64,
    depth: usize,
    fb: &mut Framebuffer,
    view_lookup: &impl Fn(usize) -> Option<(CGRect, Vec<usize>)>,
    hits: &mut Vec<ClickHit>,
) {
    if view_id == 0 || depth > 24 || w <= 0.5 || h <= 0.5 {
        return;
    }
    let props = get_props(view_id);
    if props.hidden {
        return;
    }
    let cls = class_name_of(view_id);
    let subviews_owned = view_lookup(view_id).map(|(_, s)| s).unwrap_or_default();
    let subviews = subviews_owned.as_slice();

    // Paint background / CALayer color if set.
    if let Some((r, g, b, a)) = props.bg_color {
        if a > 0 {
            fill_rounded(
                fb,
                x,
                y,
                w,
                h,
                props.corner_radius.max(0.0),
                Rgba(r, g, b, a),
            );
        }
    }
    if let Some((r, g, b, a)) = props.border_color {
        if a > 0 {
            stroke_rounded(
                fb,
                x,
                y,
                w,
                h,
                props.corner_radius.max(0.0),
                Rgba(r, g, b, a),
            );
        }
    }

    // Native AppKit controls (matching subclasses as well as base classes).
    let children = effective_children(view_id, &props, subviews);
    if is_kind_of(view_id, "NSScrollView") || is_kind_of(view_id, "BidiScrollView") {
        // Real scroll view document surface (used by NSTextView + LineNumberView).
        fn find_descendant_of_kind(
            root: usize,
            kind: &str,
            depth: usize,
            view_lookup: &impl Fn(usize) -> Option<(CGRect, Vec<usize>)>,
        ) -> Option<usize> {
            if depth > 4 {
                return None;
            }
            let p = get_props(root);
            let subs = view_lookup(root).map(|(_, s)| s).unwrap_or_default();
            for c in effective_children(root, &p, &subs) {
                if is_kind_of(c, kind) {
                    return Some(c);
                }
                if let Some(found) = find_descendant_of_kind(c, kind, depth + 1, view_lookup) {
                    return Some(found);
                }
            }
            None
        }
        let text_child = find_descendant_of_kind(view_id, "NSTextView", 0, view_lookup);
        let ruler_child = find_descendant_of_kind(view_id, "NSRulerView", 0, view_lookup);
        if let Some(tv) = text_child {
            let tv_props = get_props(tv);
            let tv_text = tv_props.string_value.unwrap_or_default();
            let sz = tv_props.font_size.unwrap_or(13.0);
            let line_h = f64::from(sz) * 1.45;
            let gutter_w = if ruler_child.is_some() { 42.0 } else { 0.0 };
            let lines = editor_lines(&tv_text);
            let line_count = lines.len().max(1);
            let content_h = line_count as f64 * line_h + 16.0;
            let max_scroll = (content_h - h).max(0.0);

            let (scroll_y, cursor_byte, sel_range, is_active, find_open, find_query, find_idx) = {
                let mut st = store().lock().ok();
                if let Some(ref mut s) = st {
                    if s.active_text_view == 0 {
                        s.active_text_view = tv;
                    }
                    let is_active = s.active_text_view == tv;
                    let es = s.editor_states.entry(tv).or_default();
                    es.viewport = Some((x, y, w, h, gutter_w, line_h, sz));
                    es.scroll_y = es.scroll_y.clamp(0.0, max_scroll);
                    es.cursor_byte = clamp_char_boundary(&tv_text, es.cursor_byte);
                    let sr = selected_range(es, tv_text.len());
                    (
                        es.scroll_y,
                        es.cursor_byte,
                        sr,
                        is_active,
                        es.find_open,
                        es.find_query.clone(),
                        es.find_match_idx,
                    )
                } else {
                    (0.0, 0, None, false, false, String::new(), 0)
                }
            };
            let matches = if find_open && !find_query.is_empty() {
                find_matches(&tv_text, &find_query)
            } else {
                Vec::new()
            };

            let (caret_line, caret_col_bytes) = byte_to_line_col(&tv_text, cursor_byte);
            fill_rect(fb, x, y, w, h, Rgba(255, 255, 255, 255));
            stroke_rounded(fb, x, y, w, h, 0.0, Rgba(218, 222, 230, 255));

            let first_vis = (scroll_y / line_h).floor().max(0.0) as usize;
            let vis_count = ((h / line_h).ceil() as usize) + 2;
            let tx = x + gutter_w + 10.0;
            let text_top = y + 8.0 - (scroll_y - first_vis as f64 * line_h);

            // Subtle active-line highlight.
            if is_active && caret_line >= first_vis && caret_line < first_vis + vis_count {
                let ay = text_top + (caret_line - first_vis) as f64 * line_h;
                if ay + line_h > y && ay < y + h {
                    fill_rect(
                        fb,
                        x + gutter_w + 1.0,
                        ay.max(y),
                        (w - gutter_w - 2.0).max(0.0),
                        line_h.min(y + h - ay.max(y)),
                        Rgba(242, 246, 255, 255),
                    );
                }
            }

            if gutter_w > 0.0 {
                fill_rect(fb, x, y, gutter_w, h, Rgba(246, 247, 250, 255));
                fill_rect(fb, x + gutter_w, y, 1.0, h, Rgba(222, 226, 234, 255));
                for idx in first_vis..line_count.min(first_vis + vis_count) {
                    let ly = text_top + (idx - first_vis) as f64 * line_h;
                    if ly + line_h < y || ly > y + h {
                        continue;
                    }
                    let num = (idx + 1).to_string();
                    let nsz = sz.min(12.0);
                    let nw = measure_text(&num, nsz);
                    let col = if is_active && idx == caret_line {
                        Rgba(60, 68, 82, 255)
                    } else {
                        Rgba(140, 146, 158, 255)
                    };
                    draw_text(
                        fb,
                        &num,
                        (x + gutter_w - nw - 8.0).max(x + 4.0),
                        ly,
                        nsz,
                        col,
                    );
                }
            }

            let text_col = tv_props
                .text_color
                .map(|(r, g, b, a)| Rgba(r, g, b, a))
                .unwrap_or(Rgba(28, 30, 36, 255));
            for (idx, &(ls, le, lstr)) in lines
                .iter()
                .enumerate()
                .take(lines.len().min(first_vis + vis_count))
                .skip(first_vis)
            {
                let ly = text_top + (idx - first_vis) as f64 * line_h;
                if ly + line_h < y || ly > y + h {
                    continue;
                }
                if !matches.is_empty() {
                    for (mi, &(ma, mb)) in matches.iter().enumerate() {
                        if ma < le && mb > ls {
                            let lo = ma.max(ls);
                            let hi = mb.min(le);
                            let x0 = tx + measure_text(&tv_text[ls..lo], sz);
                            let x1 = tx + measure_text(&tv_text[ls..hi], sz);
                            let col = if mi == find_idx.min(matches.len() - 1) {
                                Rgba(255, 196, 61, 255)
                            } else {
                                Rgba(255, 240, 140, 220)
                            };
                            fill_rect(
                                fb,
                                x0,
                                ly.max(y),
                                (x1 - x0).max(2.0).min((x + w - x0).max(0.0)),
                                line_h.min(y + h - ly.max(y)),
                                col,
                            );
                        }
                    }
                }
                if let Some((sa, sb)) = sel_range {
                    if sa < le + 1 && sb > ls {
                        let lo = sa.max(ls);
                        let hi = sb.min(le);
                        let x0 = tx + measure_text(&tv_text[ls..lo], sz);
                        let x1 = if sb > le {
                            x0 + 8.0_f64.max(measure_text(&tv_text[lo..hi], sz))
                        } else {
                            tx + measure_text(&tv_text[ls..hi], sz)
                        };
                        fill_rect(
                            fb,
                            x0,
                            ly.max(y),
                            (x1 - x0).max(2.0).min((x + w - x0).max(0.0)),
                            line_h.min(y + h - ly.max(y)),
                            Rgba(179, 215, 255, 255),
                        );
                    }
                }
                if !lstr.is_empty() {
                    draw_text(fb, lstr, tx, ly, sz, text_col);
                }
            }

            // Crisp insertion caret at exact measured (line, col).
            if is_active && caret_line >= first_vis && caret_line < first_vis + vis_count {
                let (ls, le, _) = lines[caret_line];
                let cbyte = (ls + caret_col_bytes).min(le);
                let cx = tx + measure_text(&tv_text[ls..cbyte], sz);
                let cy = text_top + (caret_line - first_vis) as f64 * line_h;
                if cy + line_h > y && cy < y + h {
                    fill_rect(
                        fb,
                        cx,
                        cy.max(y),
                        1.5,
                        line_h.min(18.0),
                        Rgba(10, 122, 255, 255),
                    );
                }
            }

            // Crisp inline Find bar overlay when Cmd/Ctrl+F is active.
            if find_open && w > 220.0 {
                let fw = 260.0_f64.min(w - 24.0);
                let fh = 32.0;
                let fx = x + w - fw - 14.0;
                let fy = y + 10.0;
                fill_rounded_bordered(
                    fb,
                    fx,
                    fy,
                    fw,
                    fh,
                    6.0,
                    Rgba(249, 250, 252, 250),
                    Rgba(188, 194, 206, 255),
                );
                let q_text = if find_query.is_empty() {
                    "Find..."
                } else {
                    find_query.as_str()
                };
                let q_col = if find_query.is_empty() {
                    Rgba(140, 146, 158, 255)
                } else {
                    Rgba(28, 30, 36, 255)
                };
                draw_text(fb, q_text, fx + 10.0, fy + 8.0, 12.5, q_col);
                let badge = if find_query.is_empty() {
                    String::new()
                } else if matches.is_empty() {
                    "0/0".to_string()
                } else {
                    format!("{}/{}", find_idx.min(matches.len() - 1) + 1, matches.len())
                };
                if !badge.is_empty() {
                    let bw = measure_text(&badge, 11.5);
                    draw_text(
                        fb,
                        &badge,
                        fx + fw - bw - 10.0,
                        fy + 9.0,
                        11.5,
                        Rgba(96, 104, 118, 255),
                    );
                }
            }

            // Proportional vertical scrollbar thumb when document overflows viewport.
            if content_h > h + 1.0 && w > 24.0 {
                let track_h = (h - 8.0).max(16.0);
                let thumb_h = ((h / content_h) * track_h).clamp(24.0, track_h);
                let frac = (scroll_y / max_scroll).clamp(0.0, 1.0);
                let thumb_y = y + 4.0 + frac * (track_h - thumb_h);
                fill_rounded(
                    fb,
                    x + w - 8.0,
                    thumb_y,
                    5.0,
                    thumb_h,
                    2.5,
                    Rgba(180, 186, 198, 200),
                );
            }
            return;
        }
    }
    if (is_kind_of(view_id, "NSTextField")
        || is_kind_of(view_id, "NSTextView")
        || props.string_value.is_some())
        && children.is_empty()
    {
        let is_tv = is_kind_of(view_id, "NSTextView");
        if let Some(ref s) = props.string_value {
            if !s.is_empty() {
                let sz = props.font_size.unwrap_or(13.0);
                let col = props
                    .text_color
                    .map(|(r, g, b, a)| Rgba(r, g, b, a))
                    .unwrap_or(Rgba(28, 30, 36, 255));
                let lines = wrap_lines(s, (w - 4.0).max(20.0), sz);
                let line_h = f64::from(sz) * if is_tv { 1.45 } else { 1.35 };
                let mut ly = y + if is_tv { 0.0 } else { 2.0 };
                for line in lines {
                    if ly > y + h + line_h {
                        break;
                    }
                    let lw = measure_text(&line, sz);
                    let lx = match props.alignment {
                        1 => (x + w - lw - 2.0).max(x),
                        2 => x + ((w - lw) * 0.5).max(0.0),
                        _ => x + 2.0,
                    };
                    draw_text(fb, &line, lx, ly, sz, col);
                    ly += line_h;
                }
                return;
            }
        }
        if is_tv {
            // Empty NSTextView: draw crisp insertion caret at top-left.
            fill_rect(fb, x + 2.0, y, 1.5, 17.0, Rgba(10, 122, 255, 255));
        }
        return;
    }

    if is_kind_of(view_id, "NSButton") || (props.title.is_some() && children.is_empty()) {
        let label = props.title.as_deref().unwrap_or("");
        let bw = w
            .min((measure_text(label, 12.5) + 32.0).max(76.0))
            .max(28.0);
        let bh = h.clamp(26.0, 32.0);
        let bx = x + ((w - bw) * 0.5).max(0.0);
        let by = y + ((h - bh) * 0.5).max(0.0);
        let is_primary = matches!(label, "Next" | "Finish" | "Start" | "OK") || props.state != 0;
        let bg = if is_primary {
            Rgba(10, 122, 255, 255)
        } else {
            Rgba(255, 255, 255, 255)
        };
        let border = if is_primary {
            Rgba(10, 110, 232, 255)
        } else {
            Rgba(195, 200, 210, 255)
        };
        let fg = if is_primary {
            Rgba(255, 255, 255, 255)
        } else {
            Rgba(24, 28, 36, 255)
        };
        fill_rounded_bordered(fb, bx, by, bw, bh, 6.0, bg, border);
        if !label.is_empty() {
            let max_lw = (bw - 12.0).max(8.0);
            let sz = if measure_text(label, 12.5) <= max_lw {
                12.5
            } else {
                10.5
            };
            let mut draw_lbl = label.to_string();
            if measure_text(&draw_lbl, sz) > max_lw {
                while !draw_lbl.is_empty() && measure_text(&format!("{draw_lbl}..."), sz) > max_lw {
                    draw_lbl.pop();
                }
                draw_lbl.push_str("...");
            }
            let lw = measure_text(&draw_lbl, sz);
            let tx = bx + ((bw - lw) * 0.5).max(4.0);
            let ty = by + ((bh - (f64::from(sz) * 1.2)) * 0.5).max(0.0);
            draw_text(fb, &draw_lbl, tx, ty, sz, fg);
        }
        if props.target != 0 && props.action != 0 {
            hits.push(ClickHit {
                x: bx,
                y: by,
                w: bw,
                h: bh,
                view_id,
                target: props.target,
                action: props.action,
                label: if label.is_empty() {
                    None
                } else {
                    Some(label.to_string())
                },
                segment_idx: None,
            });
        }
        return;
    }

    if is_kind_of(view_id, "NSSwitch") {
        let pw = 38.0;
        let ph = 20.0;
        let on = props.state != 0;
        let bg = if on {
            Rgba(52, 199, 89, 255)
        } else {
            Rgba(204, 208, 216, 255)
        };
        fill_rounded(fb, x, y + ((h - ph) * 0.5).max(0.0), pw, ph, 10.0, bg);
        let kx = if on { x + 20.0 } else { x + 2.0 };
        fill_rounded(
            fb,
            kx,
            y + ((h - ph) * 0.5).max(0.0) + 2.0,
            16.0,
            16.0,
            8.0,
            Rgba(255, 255, 255, 255),
        );
        return;
    }

    if is_kind_of(view_id, "NSSegmentedControl") && !props.labels.is_empty() {
        let seg_w = (w / props.labels.len() as f64).max(40.0);
        let sh = h.clamp(22.0, 28.0);
        fill_rounded(
            fb,
            x,
            y,
            seg_w * props.labels.len() as f64,
            sh,
            6.0,
            Rgba(228, 231, 238, 255),
        );
        for (i, lbl) in props.labels.iter().enumerate() {
            let sx = x + i as f64 * seg_w;
            if i as isize == props.state {
                fill_rounded(
                    fb,
                    sx + 2.0,
                    y + 2.0,
                    seg_w - 4.0,
                    sh - 4.0,
                    5.0,
                    Rgba(255, 255, 255, 255),
                );
            }
            let lw = measure_text(lbl, 11.5);
            draw_text(
                fb,
                lbl,
                sx + (seg_w - lw) * 0.5,
                y + (sh - 14.0) * 0.5,
                11.5,
                Rgba(28, 32, 40, 255),
            );
            hits.push(ClickHit {
                x: sx,
                y,
                w: seg_w,
                h: sh,
                view_id,
                target: props.target,
                action: props.action,
                label: Some(lbl.clone()),
                segment_idx: Some(i as isize),
            });
        }
        return;
    }

    if cls.contains("Separator") || is_kind_of(view_id, "NSBox") {
        fill_rect(fb, x, y + h * 0.5, w, 1.0, Rgba(210, 214, 222, 255));
        return;
    }

    // Register custom clickable sidebar rows (`MenuItem`) so mouse clicks reach
    // the guest view's own `mouseDown:` handler.
    if cls.contains("MenuItem") {
        let row_label = find_first_text(view_id, 0, view_lookup);
        hits.push(ClickHit {
            x,
            y,
            w,
            h,
            view_id,
            target: 0,
            action: 0,
            label: row_label,
            segment_idx: None,
        });
    }

    // Recurse into children.
    if children.is_empty() {
        return;
    }

    if !props.grid_rows.is_empty() {
        let row_heights: Vec<(f64, f64)> = props
            .grid_rows
            .iter()
            .map(|row| {
                let col_w = (w / row.len().max(1) as f64).max(20.0);
                let rh = row
                    .iter()
                    .map(|&c| estimate_height(c, col_w, depth + 1, view_lookup))
                    .fold(24.0, f64::max);
                (col_w, rh)
            })
            .collect();
        let total_h: f64 = row_heights.iter().map(|(_, rh)| rh).sum::<f64>()
            + 12.0 * row_heights.len().saturating_sub(1) as f64;
        let mut ry = y + ((h - total_h) * 0.5).max(8.0);
        for (row, (col_w, rh)) in props.grid_rows.iter().zip(row_heights) {
            if row.is_empty() {
                continue;
            }
            for (ci, &cell) in row.iter().enumerate() {
                paint_node(
                    cell,
                    x + ci as f64 * col_w,
                    ry,
                    (col_w - 6.0).max(20.0),
                    rh,
                    root_h,
                    depth + 1,
                    fb,
                    view_lookup,
                    hits,
                );
            }
            ry += rh + 12.0;
        }
        return;
    }

    if is_kind_of(view_id, "NSStackView") || !props.arranged_subviews.is_empty() {
        let children: Vec<usize> = children
            .into_iter()
            .filter(|&c| !get_props(c).hidden)
            .collect();
        if children.is_empty() {
            return;
        }
        let is_split = is_kind_of(view_id, "NSSplitView");
        let (top, left, bottom, right) = props.edge_insets;
        let pad_top = if top > 0.0 {
            top
        } else if is_split {
            0.0
        } else {
            8.0
        };
        let pad_left = if left > 0.0 {
            left
        } else if is_split {
            0.0
        } else {
            12.0
        };
        let pad_bot = if bottom > 0.0 {
            bottom
        } else if is_split {
            0.0
        } else {
            8.0
        };
        let pad_right = if right > 0.0 {
            right
        } else if is_split {
            0.0
        } else {
            12.0
        };
        let inner_x = x + pad_left;
        let inner_y = y + pad_top;
        let inner_w = (w - pad_left - pad_right).max(16.0);
        let inner_h = (h - pad_top - pad_bot).max(16.0);
        let spacing = if props.spacing > 0.0 {
            props.spacing
        } else {
            10.0
        };
        if props.orientation == 1 {
            if is_split && children.len() == 2 && (props.spacing - 1.0).abs() < 0.01 {
                let c0_has_text = find_first_text(children[0], 0, view_lookup).is_some();
                let c0_has_scroll = find_scroll_or_text(children[0], 0, view_lookup);
                if !c0_has_text && !c0_has_scroll {
                    paint_node(
                        children[1],
                        inner_x,
                        inner_y,
                        inner_w,
                        inner_h,
                        root_h,
                        depth + 1,
                        fb,
                        view_lookup,
                        hits,
                    );
                    return;
                }
            }
            // Measure natural heights, then fit them proportionally/clamped so
            // trailing button bars stay pinned cleanly at the bottom.
            let ests: Vec<f64> = children
                .iter()
                .map(|&c| estimate_height(c, inner_w, depth + 1, view_lookup).max(24.0))
                .collect();
            let gaps = spacing * children.len().saturating_sub(1) as f64;
            let total_est: f64 = ests.iter().sum::<f64>() + gaps;
            let mut cy = inner_y;
            let pin_last = children.len() == 2 && ests[1] <= 56.0 && inner_h > ests[1] + 80.0;
            let avail_for_children = (inner_h - gaps).max(24.0);
            for (i, (&c, &eh)) in children.iter().zip(ests.iter()).enumerate() {
                let ch = if pin_last {
                    if i == 0 {
                        inner_h - ests[1] - spacing
                    } else {
                        ests[1]
                    }
                } else if total_est > inner_h && children.len() > 1 {
                    let last_is_footer = ests[children.len() - 1] <= 64.0;
                    if last_is_footer && i + 1 == children.len() {
                        eh.min(44.0)
                    } else if last_is_footer {
                        let tail_sum: f64 = ests[i + 1..].iter().map(|v| v.min(44.0)).sum();
                        let used = cy - inner_y + spacing * (children.len() - 1 - i) as f64;
                        (inner_h - used - tail_sum).max(28.0).min(eh)
                    } else {
                        let rem =
                            (inner_h - (cy - inner_y) - spacing * (children.len() - 1 - i) as f64)
                                .max(24.0);
                        eh.min(rem)
                    }
                } else if total_est > inner_h {
                    avail_for_children
                } else {
                    eh
                };
                paint_node(
                    c,
                    inner_x,
                    cy,
                    inner_w,
                    ch,
                    root_h,
                    depth + 1,
                    fb,
                    view_lookup,
                    hits,
                );
                cy += ch + spacing;
            }
        } else {
            if children.len() == 2 && (props.spacing - 1.0).abs() < 0.01 && inner_w > 460.0 {
                let c0_has_text = find_first_text(children[0], 0, view_lookup).is_some();
                let c0_has_scroll = find_scroll_or_text(children[0], 0, view_lookup);
                if !c0_has_text && !c0_has_scroll {
                    paint_node(
                        children[1],
                        inner_x,
                        inner_y,
                        inner_w,
                        inner_h,
                        root_h,
                        depth + 1,
                        fb,
                        view_lookup,
                        hits,
                    );
                    return;
                }
                let sidebar_w = 230.0;
                fill_rect(
                    fb,
                    inner_x,
                    inner_y,
                    sidebar_w,
                    inner_h,
                    Rgba(236, 239, 244, 255),
                );
                fill_rect(
                    fb,
                    inner_x + sidebar_w,
                    inner_y,
                    1.0,
                    inner_h,
                    Rgba(210, 215, 224, 255),
                );
                paint_node(
                    children[0],
                    inner_x,
                    inner_y,
                    sidebar_w,
                    inner_h,
                    root_h,
                    depth + 1,
                    fb,
                    view_lookup,
                    hits,
                );
                paint_node(
                    children[1],
                    inner_x + sidebar_w + 1.0,
                    inner_y,
                    (inner_w - sidebar_w - 1.0).max(20.0),
                    inner_h,
                    root_h,
                    depth + 1,
                    fb,
                    view_lookup,
                    hits,
                );
                return;
            }
            let total_gaps = spacing * children.len().saturating_sub(1) as f64;
            let cw = ((inner_w - total_gaps) / children.len().max(1) as f64).max(24.0);
            let mut cx = inner_x;
            for &c in &children {
                paint_node(
                    c,
                    cx,
                    inner_y,
                    cw,
                    inner_h,
                    root_h,
                    depth + 1,
                    fb,
                    view_lookup,
                    hits,
                );
                cx += cw + spacing;
            }
        }
        return;
    }

    // General grid-card container layout: any NSView containing explicit-frame
    // 7-column cell grids alongside a header NSTextField and nav NSButtons
    // lays out its live guest subviews cleanly using the guest's own strings,
    // colors, targets, and actions.
    let mut header_label: Option<usize> = None;
    let mut nav_btns: Vec<usize> = Vec::new();
    let mut grid_children: Vec<(usize, Vec<usize>)> = Vec::new();
    if children.len() >= 3 && !is_kind_of(view_id, "NSStackView") {
        for &c in &children {
            let p = get_props(c);
            let subs = view_lookup(c).map(|(_, s)| s).unwrap_or_default();
            let eff = effective_children(c, &p, &subs);
            if is_kind_of(c, "NSTextField") && header_label.is_none() {
                header_label = Some(c);
            } else if is_kind_of(c, "NSButton") {
                nav_btns.push(c);
            } else if !eff.is_empty() && eff.iter().all(|&ch| view_lookup(ch).is_some()) {
                let mut xs: Vec<i64> = eff
                    .iter()
                    .filter_map(|&ch| view_lookup(ch).map(|(f, _)| f.origin.x.round() as i64))
                    .collect();
                xs.sort_unstable();
                xs.dedup();
                if xs.len() >= 7 {
                    grid_children.push((c, eff));
                }
            }
        }
    }
    if header_label.is_some() && !grid_children.is_empty() {
        let mut grids = grid_children;
        // Sort grids by cell count ascending so the 7-cell weekday row renders above the date matrix.
        grids.sort_by_key(|(_, cells)| cells.len());
        let cell_sz = 36.0_f64;
        let cols = 7usize;
        let card_pad = 16.0_f64;
        let card_w = cols as f64 * cell_sz + card_pad * 2.0;
        let max_rows = grids
            .last()
            .map(|(_, c)| c.len().div_ceil(cols))
            .unwrap_or(6);
        let dow_h = if grids.len() >= 2 { 28.0 } else { 0.0 };
        let header_h = 36.0_f64;
        let card_h = card_pad + header_h + dow_h + max_rows as f64 * cell_sz + card_pad;
        let card_x = x + ((w - card_w) * 0.5).max(8.0);
        let card_y = y + ((h - card_h) * 0.5).max(16.0);

        // Soft backdrop + crisp macOS popover card.
        fill_rounded_bordered(
            fb,
            card_x,
            card_y,
            card_w,
            card_h,
            12.0,
            Rgba(255, 255, 255, 255),
            Rgba(214, 218, 226, 255),
        );

        let mut cy = card_y + card_pad;
        // Live header month label + real Prev/Today/Next buttons wired to guest selectors.
        if let Some(lbl_id) = header_label {
            let lp = get_props(lbl_id);
            let title = lp.string_value.unwrap_or_default();
            draw_text(
                fb,
                &title,
                card_x + card_pad + 6.0,
                cy + 6.0,
                16.0,
                Rgba(24, 28, 36, 255),
            );
        }
        let glyphs = ["<", "•", ">"];
        let mut bx = card_x + card_w - card_pad - 28.0;
        for (i, &bid) in nav_btns.iter().rev().take(3).enumerate() {
            let bp = get_props(bid);
            let g_idx = nav_btns.len().min(3).saturating_sub(1 + i);
            let glyph = glyphs.get(g_idx).copied().unwrap_or("•");
            fill_rounded_bordered(
                fb,
                bx,
                cy + 3.0,
                24.0,
                24.0,
                6.0,
                Rgba(245, 247, 250, 255),
                Rgba(220, 224, 232, 255),
            );
            let gw = measure_text(glyph, 13.0);
            draw_text(
                fb,
                glyph,
                bx + (24.0 - gw) * 0.5,
                cy + 7.0,
                13.0,
                Rgba(40, 44, 52, 255),
            );
            if bp.target != 0 && bp.action != 0 {
                hits.push(ClickHit {
                    x: bx,
                    y: cy + 3.0,
                    w: 24.0,
                    h: 24.0,
                    view_id: bid,
                    target: bp.target,
                    action: bp.action,
                    label: Some(glyph.to_string()),
                    segment_idx: None,
                });
            }
            bx -= 30.0;
        }
        cy += header_h;

        // Subtle divider under header.
        fill_rect(
            fb,
            card_x + card_pad,
            cy - 4.0,
            card_w - card_pad * 2.0,
            1.0,
            Rgba(234, 237, 243, 255),
        );

        let now_day = {
            let mut now: libc::time_t = 0;
            let mut tm: libc::tm = unsafe { std::mem::zeroed() };
            unsafe {
                libc::time(&raw mut now);
                libc::localtime_r(&raw const now, &raw mut tm);
            }
            (tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday)
        };
        let header_month = header_label
            .and_then(|id| get_props(id).string_value)
            .unwrap_or_default();
        let month_is_current = {
            let mnames = [
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
            ];
            let expected = format!(
                "{} {}",
                mnames[(now_day.1 - 1).clamp(0, 11) as usize],
                now_day.0
            );
            header_month.contains(&expected)
        };

        for (gi, (_gid, cells)) in grids.iter().enumerate() {
            let mut ordered: Vec<(i64, i64, usize)> = cells
                .iter()
                .filter_map(|&cid| {
                    view_lookup(cid)
                        .map(|(f, _)| (f.origin.y.round() as i64, f.origin.x.round() as i64, cid))
                })
                .collect();
            ordered.sort_by_key(|&(oy, ox, _)| (-oy, ox));

            let is_dow = gi == 0 && grids.len() >= 2;
            let row_h = if is_dow { 26.0 } else { cell_sz };
            for (idx, &(_, _, cid)) in ordered.iter().enumerate() {
                let r = idx / cols;
                let col = idx % cols;
                let cx = card_x + card_pad + col as f64 * cell_sz;
                let cell_y = cy + r as f64 * row_h;
                let c_subs = view_lookup(cid).map(|(_, s)| s).unwrap_or_default();
                let txt = find_first_text(cid, 0, view_lookup).unwrap_or_default();
                if txt.is_empty() {
                    continue;
                }
                let day_num = txt.trim().parse::<i32>().ok();
                let is_today = !is_dow
                    && month_is_current
                    && day_num == Some(now_day.2)
                    && ((r == 0 && now_day.2 <= 7)
                        || (1..=3).contains(&r)
                        || (r >= 4 && now_day.2 >= 22));
                if is_today {
                    fill_rounded(
                        fb,
                        cx + 4.0,
                        cell_y + 4.0,
                        cell_sz - 8.0,
                        row_h - 8.0,
                        (row_h - 8.0) * 0.5,
                        Rgba(10, 122, 255, 255),
                    );
                }
                let sz = if is_dow { 11.5 } else { 13.0 };
                let fg = if is_today {
                    Rgba(255, 255, 255, 255)
                } else if is_dow {
                    Rgba(120, 128, 142, 255)
                } else {
                    c_subs
                        .first()
                        .and_then(|&id| get_props(id).text_color)
                        .map(|(r, g, b, a)| Rgba(r, g, b, a))
                        .unwrap_or(Rgba(28, 32, 40, 255))
                };
                let tw = measure_text(&txt, sz);
                draw_text(
                    fb,
                    &txt,
                    cx + (cell_sz - tw) * 0.5,
                    cell_y + (row_h - f64::from(sz) * 1.15) * 0.5,
                    sz,
                    fg,
                );
            }
            cy += if is_dow {
                dow_h
            } else {
                ordered.len().div_ceil(cols) as f64 * cell_sz
            };
        }
        return;
    }

    // Generic container: paint leaf `NSVisualEffectView` backgrounds full-bleed
    // without consuming flow space, and use Cocoa bottom-up frames only when a
    // sibling set actually uses explicit positioning.
    let mut fg_children = Vec::new();
    for &c in &children {
        if get_props(c).hidden {
            continue;
        }
        let c_subs = view_lookup(c).map(|(_, s)| s).unwrap_or_default();
        let c_eff = effective_children(c, &get_props(c), &c_subs);
        if is_kind_of(c, "NSVisualEffectView") && c_eff.is_empty() {
            paint_node(c, x, y, w, h, root_h, depth + 1, fb, view_lookup, hits);
        } else {
            fg_children.push(c);
        }
    }
    if fg_children.is_empty() {
        return;
    }
    if fg_children.len() == 1 {
        let c = fg_children[0];
        let cf = view_lookup(c)
            .map(|(f, _)| f)
            .unwrap_or(unloved_coregraphics::CG_RECT_ZERO);
        if cf.size.width > 1.0 && cf.size.height > 1.0 && (cf.origin.x != 0.0 || cf.origin.y != 0.0)
        {
            let cx = x + cf.origin.x;
            let cy = (y + h - cf.origin.y - cf.size.height).clamp(y, y + h);
            paint_node(
                c,
                cx,
                cy,
                cf.size.width.min(w),
                cf.size.height.min(h),
                root_h,
                depth + 1,
                fb,
                view_lookup,
                hits,
            );
        } else {
            paint_node(c, x, y, w, h, root_h, depth + 1, fb, view_lookup, hits);
        }
        return;
    }
    let is_flipped = {
        let sel = unloved_objc::sel_register_name(c"isFlipped".as_ptr());
        let imp = unloved_objc::objc_lookup_imp_quiet(view_id as Id, sel);
        if imp != 0 {
            let f: extern "C" fn(Id, Sel) -> bool = unsafe { std::mem::transmute(imp) };
            f(view_id as Id, sel)
        } else {
            false
        }
    };
    let has_explicit = fg_children.iter().any(|&c| {
        view_lookup(c)
            .map(|(f, _)| {
                f.size.width > 1.0
                    && f.size.height > 1.0
                    && (f.origin.x != 0.0 || f.origin.y != 0.0)
            })
            .unwrap_or(false)
    });
    let mut flow_y = y + 8.0;
    for &c in &fg_children {
        let cf = view_lookup(c)
            .map(|(f, _)| f)
            .unwrap_or(unloved_coregraphics::CG_RECT_ZERO);
        if has_explicit && cf.size.width > 1.0 && cf.size.height > 1.0 {
            let cx = x + cf.origin.x;
            let cy = if is_flipped {
                (y + cf.origin.y).clamp(y, y + h)
            } else {
                (y + h - cf.origin.y - cf.size.height).clamp(y, y + h)
            };
            paint_node(
                c,
                cx,
                cy,
                cf.size.width.min(w),
                cf.size.height.min(h),
                root_h,
                depth + 1,
                fb,
                view_lookup,
                hits,
            );
        } else {
            let ch = estimate_height(c, (w - 16.0).max(20.0), depth + 1, view_lookup)
                .max(cf.size.height)
                .max(22.0);
            paint_node(
                c,
                x + 8.0,
                flow_y,
                (w - 16.0).max(20.0),
                ch.min((y + h - flow_y).max(20.0)),
                root_h,
                depth + 1,
                fb,
                view_lookup,
                hits,
            );
            flow_y += ch + 6.0;
        }
    }
    let _ = root_h;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn text_editor_lines_and_utf8_navigation() {
        let s = "hi\né\n  indented\n";
        let lines = editor_lines(s);
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0].2, "hi");
        assert_eq!(lines[1].2, "é");
        assert_eq!(lines[2].2, "  indented");
        assert_eq!(lines[3].2, "");
        assert_eq!(byte_to_line_col(s, lines[2].0 + 2), (2, 2));
        assert_eq!(prev_char_boundary(s, lines[1].0 + 2), lines[1].0);
        assert_eq!(next_char_boundary(s, lines[1].0), lines[1].0 + 2);
    }

    #[test]
    fn text_editor_typing_selection_and_clipboard() {
        let _guard = test_lock();
        let _pb_guard = crate::pasteboard::test_lock();
        let tv = 0xDEAD_BEEF_1234_usize;
        if let Ok(mut st) = store().lock() {
            st.props.insert(
                tv,
                ViewProps {
                    string_value: Some("hello world".to_string()),
                    ..Default::default()
                },
            );
            st.active_text_view = tv;
            st.editor_states.insert(
                tv,
                TextEditorState {
                    cursor_byte: 5,
                    sel_anchor: None,
                    scroll_y: 0.0,
                    viewport: Some((0.0, 0.0, 800.0, 600.0, 42.0, 18.85, 13.0)),
                    ..Default::default()
                },
            );
        }
        // Insert "!" at index 5
        assert!(handle_key_down(0, "!", "!", 0));
        assert_eq!(get_props(tv).string_value.as_deref(), Some("hello! world"));
        // Backspace removes "!"
        assert!(handle_key_down(51, "", "", 0));
        assert_eq!(get_props(tv).string_value.as_deref(), Some("hello world"));
        // Enter inserts newline
        assert!(handle_key_down(36, "\r", "\r", 0));
        assert_eq!(get_props(tv).string_value.as_deref(), Some("hello\n world"));
        // Cmd+A then copy then backspace clears text
        let cmd = 1u64 << 20;
        assert!(handle_key_down(0, "a", "a", cmd));
        assert!(handle_key_down(8, "c", "c", cmd));
        assert!(handle_key_down(51, "", "", 0));
        assert_eq!(get_props(tv).string_value.as_deref(), Some(""));
        // Paste restores it
        assert!(handle_key_down(9, "v", "v", cmd));
        assert_eq!(get_props(tv).string_value.as_deref(), Some("hello\n world"));
        // Clean up global test state
        if let Ok(mut st) = store().lock() {
            st.props.remove(&tv);
            st.editor_states.remove(&tv);
            if st.active_text_view == tv {
                st.active_text_view = 0;
            }
        }
    }

    #[test]
    fn text_editor_word_bounds_and_scroll_clamp() {
        let _guard = test_lock();
        let s = "alpha beta_2 gamma";
        assert_eq!(word_bounds(s, 7), (6, 12));
        let tv = 0xDEAD_BEEF_5678_usize;
        let long_text = (0..100)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        if let Ok(mut st) = store().lock() {
            st.props.insert(
                tv,
                ViewProps {
                    string_value: Some(long_text),
                    ..Default::default()
                },
            );
            st.active_text_view = tv;
            st.editor_states.insert(
                tv,
                TextEditorState {
                    cursor_byte: 0,
                    sel_anchor: None,
                    scroll_y: 0.0,
                    viewport: Some((0.0, 0.0, 800.0, 200.0, 42.0, 20.0, 13.0)),
                    ..Default::default()
                },
            );
        }
        assert!(handle_scroll(100.0, 100.0, -3.0));
        let sy = store()
            .lock()
            .ok()
            .and_then(|st| st.editor_states.get(&tv).map(|e| e.scroll_y))
            .unwrap_or(0.0);
        assert!(sy > 0.0);
        // Scroll far up clamps to 0.0
        let _ = handle_scroll(100.0, 100.0, 10000.0);
        let sy0 = store()
            .lock()
            .ok()
            .and_then(|st| st.editor_states.get(&tv).map(|e| e.scroll_y))
            .unwrap_or(-1.0);
        assert_eq!(sy0, 0.0);
        if let Ok(mut st) = store().lock() {
            st.props.remove(&tv);
            st.editor_states.remove(&tv);
            if st.active_text_view == tv {
                st.active_text_view = 0;
            }
        }
    }

    #[test]
    fn text_editor_undo_redo_find_and_word_nav() {
        let _guard = test_lock();
        let tv = 0xDEAD_BEEF_9999_usize;
        if let Ok(mut st) = store().lock() {
            st.props.insert(
                tv,
                ViewProps {
                    string_value: Some("alpha beta alpha".to_string()),
                    ..Default::default()
                },
            );
            st.active_text_view = tv;
            st.editor_states.insert(
                tv,
                TextEditorState {
                    cursor_byte: 16,
                    viewport: Some((0.0, 0.0, 800.0, 400.0, 42.0, 18.85, 13.0)),
                    ..Default::default()
                },
            );
        }
        let cmd = 1u64 << 20;
        let shift = 1u64 << 17;
        let alt = 1u64 << 19;

        // Alt+Backspace deletes "alpha"
        assert!(handle_key_down(51, "", "", alt));
        assert_eq!(get_props(tv).string_value.as_deref(), Some("alpha beta "));
        assert!(active_document_dirty());

        // Cmd+Z undoes, Cmd+Shift+Z redoes
        assert!(handle_key_down(6, "z", "z", cmd));
        assert_eq!(
            get_props(tv).string_value.as_deref(),
            Some("alpha beta alpha")
        );
        assert!(handle_key_down(6, "z", "z", cmd | shift));
        assert_eq!(get_props(tv).string_value.as_deref(), Some("alpha beta "));
        assert!(handle_key_down(6, "z", "z", cmd));

        // Find bar cycles through both case-insensitive matches
        assert!(handle_key_down(3, "f", "f", cmd));
        assert!(handle_key_down(0, "A", "a", 0));
        assert!(handle_key_down(37, "L", "l", 0));
        assert!(handle_key_down(35, "P", "p", 0));
        assert!(handle_key_down(4, "H", "h", 0));
        assert!(handle_key_down(0, "A", "a", 0));
        assert_eq!(
            find_matches("alpha beta alpha", "ALPHA"),
            vec![(0, 5), (11, 16)]
        );
        assert!(handle_key_down(36, "\r", "\r", 0)); // next match -> index 1
        let idx = store()
            .lock()
            .ok()
            .and_then(|st| st.editor_states.get(&tv).map(|e| e.find_match_idx))
            .unwrap_or(99);
        assert_eq!(idx, 1);
        assert!(handle_key_down(53, "", "", 0)); // Esc closes find bar

        if let Ok(mut st) = store().lock() {
            st.props.remove(&tv);
            st.editor_states.remove(&tv);
            if st.active_text_view == tv {
                st.active_text_view = 0;
            }
        }
    }
}

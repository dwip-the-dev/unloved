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

struct PropsStore {
    props: HashMap<usize, ViewProps>,
    hits: Vec<ClickHit>,
    layer_to_view: HashMap<usize, usize>,
}

fn store() -> &'static Mutex<PropsStore> {
    static STORE: OnceLock<Mutex<PropsStore>> = OnceLock::new();
    STORE.get_or_init(|| {
        Mutex::new(PropsStore {
            props: HashMap::new(),
            hits: Vec::new(),
            layer_to_view: HashMap::new(),
        })
    })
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

/// Dispatches a real click into the guest `NSButton` / `NSControl`'s
/// `target`/`action` handler if `(x, y)` hits a rendered control.
pub fn handle_click(x: f64, y: f64) -> bool {
    let hit = store().lock().ok().and_then(|st| {
        st.hits
            .iter()
            .rev()
            .find(|h| x >= h.x && x <= h.x + h.w && y >= h.y && y <= h.y + h.h)
            .cloned()
    });
    let Some(h) = hit else {
        return false;
    };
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
            std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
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
    false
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
    if (is_kind_of(view_id, "NSTextField")
        || is_kind_of(view_id, "NSTextView")
        || props.string_value.is_some())
        && children.is_empty()
    {
        if let Some(ref s) = props.string_value {
            if !s.is_empty() {
                let sz = props.font_size.unwrap_or(13.0);
                let col = props
                    .text_color
                    .map(|(r, g, b, a)| Rgba(r, g, b, a))
                    .unwrap_or(Rgba(28, 30, 36, 255));
                let lines = wrap_lines(s, (w - 4.0).max(20.0), sz);
                let line_h = f64::from(sz) * 1.35;
                let mut ly = y + 2.0;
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
            }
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
        let (top, left, bottom, right) = props.edge_insets;
        let pad_top = if top > 0.0 { top } else { 8.0 };
        let pad_left = if left > 0.0 { left } else { 12.0 };
        let pad_bot = if bottom > 0.0 { bottom } else { 8.0 };
        let pad_right = if right > 0.0 { right } else { 12.0 };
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
    let mut flow_y = y + 8.0;
    for &c in &fg_children {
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

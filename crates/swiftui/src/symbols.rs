//! SwiftUI symbol resolution & AppKit host bridge (`App.main`,
//! `NSApplicationDelegateAdaptor`, `NSHostingView`, `NSHostingController`,
//! `Color`, `Font`, `Alignment`, `EventModifiers`, `KeyEquivalent`, `EnvironmentValues`).

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use unloved_appkit::hosting::{register_hosting_view_adapter, HostingViewAdapter};
use unloved_graphics::Framebuffer;
use unloved_objc::{
    objc_alloc_instance, objc_get_class, objc_lookup_imp_quiet, sel_register_name, Id, ObjcClass,
    Sel,
};
use unloved_swift::abi::{
    intern_descriptor, intern_witness_table, swift_alloc_object, swift_get_objc_class_from_metadata,
};

use crate::{render, EdgeInsets, LayoutRect, SwiftColor, ViewNode};

static REGISTERED_DELEGATE_CLASS: AtomicUsize = AtomicUsize::new(0);

// Resilient enum case tags (`...FWC` — real data globals per Swift ABI).
static SCENE_PHASE_ACTIVE: u32 = 0;
static SCENE_PHASE_INACTIVE: u32 = 1;
static SCENE_PHASE_BACKGROUND: u32 = 2;
static CONTROL_SIZE_MINI: u32 = 0;
static CONTROL_SIZE_SMALL: u32 = 1;
static CONTROL_SIZE_REGULAR: u32 = 2;

unsafe fn send0_id(receiver: Id, sel: Sel) -> Id {
    if receiver.is_null() {
        return std::ptr::null_mut();
    }
    let imp = objc_lookup_imp_quiet(receiver, sel);
    if imp == 0 {
        return std::ptr::null_mut();
    }
    let f: unsafe extern "C" fn(Id, Sel) -> Id =
        unsafe { std::mem::transmute::<usize, unsafe extern "C" fn(Id, Sel) -> Id>(imp) };
    unsafe { f(receiver, sel) }
}

unsafe fn send1_id(receiver: Id, sel: Sel, arg: Id) {
    if receiver.is_null() {
        return;
    }
    let imp = objc_lookup_imp_quiet(receiver, sel);
    if imp == 0 {
        return;
    }
    let f: unsafe extern "C" fn(Id, Sel, Id) =
        unsafe { std::mem::transmute::<usize, unsafe extern "C" fn(Id, Sel, Id)>(imp) };
    unsafe { f(receiver, sel, arg) };
}

// Static property getters (`...vgZ` — MUST be functions per Swift ABI!).
macro_rules! const_getter {
    ($name:ident, $ty:ty, $val:expr) => {
        extern "C" fn $name() -> $ty {
            $val
        }
    };
}

const_getter!(get_button_role_cancel, u8, 1);
const_getter!(get_button_role_destructive, u8, 2);
const_getter!(get_edge_set_all, u8, 0x0F);
const_getter!(get_edge_set_horizontal, u8, 0x0A);
const_getter!(get_edge_set_vertical, u8, 0x05);
const_getter!(get_color_clear, *const SwiftColor, &raw const COLOR_CLEAR);
const_getter!(
    get_color_primary,
    *const SwiftColor,
    &raw const COLOR_PRIMARY
);
const_getter!(
    get_color_secondary,
    *const SwiftColor,
    &raw const COLOR_SECONDARY
);
const_getter!(get_color_white, *const SwiftColor, &raw const COLOR_WHITE);
const_getter!(get_color_black, *const SwiftColor, &raw const COLOR_BLACK);
const_getter!(get_color_accent, *const SwiftColor, &raw const COLOR_ACCENT);
const_getter!(get_color_red, *const SwiftColor, &raw const COLOR_RED);
const_getter!(get_gesture_mask_all, u64, u64::MAX);
const_getter!(get_safe_area_all, u64, u64::MAX);
const_getter!(get_key_return, u32, '\r' as u32);
const_getter!(get_key_escape, u32, 0x001B);
const_getter!(get_key_delete, u32, 0x007F);
const_getter!(get_key_tab, u32, '\t' as u32);
const_getter!(get_key_space, u32, ' ' as u32);
const_getter!(get_key_up, u32, 0xF700);
const_getter!(get_key_down, u32, 0xF701);
const_getter!(get_key_left, u32, 0xF702);
const_getter!(get_key_right, u32, 0xF703);
const_getter!(get_event_mod_zero, u64, 0);
const_getter!(get_event_mod_command, u64, 1 << 20);
const_getter!(get_event_mod_option, u64, 1 << 19);
const_getter!(get_event_mod_shift, u64, 1 << 17);
const_getter!(get_event_mod_control, u64, 1 << 18);
const_getter!(get_align_val, u64, 0);
const_getter!(get_font_body, u64, 13);

static COLOR_CLEAR: SwiftColor = SwiftColor::CLEAR;
static COLOR_PRIMARY: SwiftColor = SwiftColor::PRIMARY;
static COLOR_SECONDARY: SwiftColor = SwiftColor::SECONDARY;
static COLOR_WHITE: SwiftColor = SwiftColor::WHITE;
static COLOR_BLACK: SwiftColor = SwiftColor {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};
static COLOR_ACCENT: SwiftColor = SwiftColor::ACCENT;
static COLOR_RED: SwiftColor = SwiftColor {
    r: 0.9,
    g: 0.2,
    b: 0.2,
    a: 1.0,
};

extern "C" fn swiftui_edge_insets_all(v: f64) -> EdgeInsets {
    EdgeInsets {
        top: v,
        leading: v,
        bottom: v,
        trailing: v,
    }
}

extern "C" fn swiftui_scene_phase_eq(a: u8, b: u8) -> bool {
    a == b
}

extern "C" fn swiftui_app_delegate_adaptor_init(delegate_meta: *const c_void) -> *mut c_void {
    if !delegate_meta.is_null() {
        REGISTERED_DELEGATE_CLASS.store(delegate_meta as usize, Ordering::Release);
    }
    let md = unloved_swift::resolve_swift_symbol("_$sSiN").unwrap_or(0) as *const c_void;
    swift_alloc_object(md, 32, 7)
}

extern "C" fn swiftui_app_main() {
    tracing::info!("Entering SwiftUI App.main() host bridge");
    unloved_appkit::ensure_appkit_initialized();

    let ns_app_cls = unsafe { objc_get_class(c"NSApplication".as_ptr()) };
    let shared_sel = sel_register_name(c"sharedApplication".as_ptr());
    let app: Id = if !ns_app_cls.is_null() {
        unsafe { send0_id(ns_app_cls.cast(), shared_sel) }
    } else {
        std::ptr::null_mut()
    };

    let meta = REGISTERED_DELEGATE_CLASS.load(Ordering::Acquire) as *const c_void;
    let del_cls = if !meta.is_null() {
        swift_get_objc_class_from_metadata(meta.cast()).cast::<ObjcClass>()
    } else {
        unsafe { objc_get_class(c"_TtC5Maccy11AppDelegate".as_ptr()) }
    };

    if !del_cls.is_null() && !app.is_null() {
        let init_sel = sel_register_name(c"init".as_ptr());
        let set_del_sel = sel_register_name(c"setDelegate:".as_ptr());
        let raw = objc_alloc_instance(del_cls.cast_mut());
        let delegate = if !raw.is_null() {
            unsafe { send0_id(raw, init_sel) }
        } else {
            std::ptr::null_mut()
        };
        if !delegate.is_null() {
            unsafe { send1_id(app, set_del_sel, delegate) };
            tracing::info!("Attached SwiftUI AppDelegate ({delegate:p}) to NSApplication");
        }
    }

    let _ = unloved_appkit::appkit_nsapplication_main(0, std::ptr::null());
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct HistoryEntry {
    text: String,
    pinned: bool,
}

struct SwiftUiHostingAdapter {
    view_id: usize,
    root_view_ptr: usize,
    root_type_md: usize,
    root_view_name: Option<String>,
    evaluated_views: Vec<String>,
    total_views_discovered: usize,
    scene: Mutex<Option<ViewNode>>,
    dirty: Arc<AtomicBool>,
    last_clipboard: Mutex<Option<String>>,
    scroll_y: Mutex<f64>,
    search_query: Mutex<String>,
    selected_idx: Mutex<usize>,
    last_height: AtomicUsize,
    clipboard_history: Mutex<Vec<HistoryEntry>>,
}

fn history_cache_path() -> Option<std::path::PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_CACHE_HOME") {
        let mut p = std::path::PathBuf::from(xdg);
        p.push("unloved");
        p.push("clipboard_history.json");
        return Some(p);
    }
    let home = std::env::var_os("HOME")?;
    let mut p = std::path::PathBuf::from(home);
    p.push(".cache/unloved/clipboard_history.json");
    Some(p)
}

fn load_cached_history() -> Vec<HistoryEntry> {
    let Some(path) = history_cache_path() else {
        return Vec::new();
    };
    let Ok(bytes) = std::fs::read(&path) else {
        return Vec::new();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

fn save_cached_history(entries: &[HistoryEntry]) {
    let Some(path) = history_cache_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_vec(entries) {
        let _ = std::fs::write(path, json);
    }
}

impl SwiftUiHostingAdapter {
    fn filtered_indices(&self) -> Vec<usize> {
        let q = self
            .search_query
            .lock()
            .map(|s| s.to_lowercase())
            .unwrap_or_default();
        let Ok(hist) = self.clipboard_history.lock() else {
            return Vec::new();
        };
        // Pinned items first, then recency order.
        let mut pinned = Vec::new();
        let mut recent = Vec::new();
        for (i, entry) in hist.iter().enumerate() {
            if !q.is_empty() && !entry.text.to_lowercase().contains(&q) {
                continue;
            }
            if entry.pinned {
                pinned.push(i);
            } else {
                recent.push(i);
            }
        }
        pinned.extend(recent);
        pinned
    }

    fn sync_clipboard_history(&self) -> bool {
        unloved_appkit::pasteboard::poll_host_clipboard();
        let current = unloved_appkit::pasteboard::get_text_internal("public.utf8-plain-text");
        if let Ok(mut last) = self.last_clipboard.lock() {
            if *last != current {
                *last = current.clone();
                if let Some(ref text) = current {
                    if !text.is_empty() {
                        if let Ok(mut hist) = self.clipboard_history.lock() {
                            let was_pinned = hist
                                .iter()
                                .find(|e| e.text == *text)
                                .is_some_and(|e| e.pinned);
                            hist.retain(|e| e.text != *text);
                            hist.insert(
                                0,
                                HistoryEntry {
                                    text: text.clone(),
                                    pinned: was_pinned,
                                },
                            );
                            hist.truncate(200);
                            save_cached_history(&hist);
                        }
                    }
                }
                return true;
            }
        }
        false
    }

    fn copy_filtered_index(&self, visible_idx: usize) -> bool {
        let indices = self.filtered_indices();
        let Some(&real_idx) = indices.get(visible_idx) else {
            return false;
        };
        let chosen = self
            .clipboard_history
            .lock()
            .ok()
            .and_then(|h| h.get(real_idx).map(|e| e.text.clone()));
        if let Some(text) = chosen {
            unloved_appkit::pasteboard::set_text_internal("public.utf8-plain-text", &text, true);
            self.dirty.store(true, Ordering::Release);
            return true;
        }
        false
    }

    fn toggle_pin_selected(&self) -> bool {
        let sel = self.selected_idx.lock().map(|v| *v).unwrap_or(0);
        let indices = self.filtered_indices();
        let Some(&real_idx) = indices.get(sel) else {
            return false;
        };
        if let Ok(mut hist) = self.clipboard_history.lock() {
            if let Some(entry) = hist.get_mut(real_idx) {
                entry.pinned = !entry.pinned;
                save_cached_history(&hist);
                self.dirty.store(true, Ordering::Release);
                return true;
            }
        }
        false
    }

    fn delete_selected(&self) -> bool {
        let sel = self.selected_idx.lock().map(|v| *v).unwrap_or(0);
        let indices = self.filtered_indices();
        let Some(&real_idx) = indices.get(sel) else {
            return false;
        };
        if let Ok(mut hist) = self.clipboard_history.lock() {
            if real_idx < hist.len() {
                hist.remove(real_idx);
                save_cached_history(&hist);
                self.dirty.store(true, Ordering::Release);
                return true;
            }
        }
        false
    }
}

impl HostingViewAdapter for SwiftUiHostingAdapter {
    fn needs_redraw(&self) -> bool {
        if self.dirty.load(Ordering::Acquire) {
            return true;
        }
        self.sync_clipboard_history()
    }

    fn paint(&self, fb: &mut Framebuffer) {
        let _ = self.sync_clipboard_history();
        self.dirty.store(false, Ordering::Release);
        let w = fb.width() as f64;
        let h = fb.height() as f64;
        self.last_height.store(fb.height(), Ordering::Relaxed);
        let bounds = LayoutRect {
            x: 0.0,
            y: 0.0,
            w,
            h,
        };

        render::fill_rect_alpha(
            fb,
            bounds,
            SwiftColor {
                r: 0.960,
                g: 0.964,
                b: 0.974,
                a: 1.0,
            },
        );

        if let Ok(guard) = self.scene.lock() {
            if let Some(ref tree) = *guard {
                tree.paint(fb, bounds);
                return;
            }
        }

        let scroll = self.scroll_y.lock().map(|v| *v).unwrap_or(0.0);
        let app_name =
            unloved_appkit::bundle_title().unwrap_or_else(|| "SwiftUI Application".to_string());
        let pad = 12.0;
        let card_border = SwiftColor {
            r: 0.85,
            g: 0.86,
            b: 0.89,
            a: 1.0,
        };

        // Header card with real SwiftUI view evaluation telemetry.
        let card = LayoutRect {
            x: pad,
            y: pad,
            w: (w - pad * 2.0).max(120.0),
            h: 74.0,
        };
        render::fill_rounded_rect(fb, card, 10.0, SwiftColor::WHITE);
        render::stroke_rounded_rect(fb, card, 10.0, 1.0, card_border);
        render::draw_text(
            fb,
            &app_name,
            card.x + 14.0,
            card.y + 10.0,
            17.0,
            SwiftColor::PRIMARY,
            card.w - 28.0,
        );
        let chain = if self.evaluated_views.is_empty() {
            "none".to_string()
        } else {
            self.evaluated_views.join(" -> ")
        };
        render::draw_text(
            fb,
            &format!(
                "{chain}  ({}/{} views discovered)",
                self.evaluated_views.len(),
                self.total_views_discovered
            ),
            card.x + 14.0,
            card.y + 36.0,
            11.0,
            SwiftColor::ACCENT,
            card.w - 28.0,
        );
        let root_name = self.root_view_name.as_deref().unwrap_or("RootView");
        render::draw_text(
            fb,
            &format!(
                "Host: {root_name}  |  Wayland/X11 NSPasteboard  |  md={:#x}",
                self.root_type_md
            ),
            card.x + 14.0,
            card.y + 53.0,
            10.0,
            SwiftColor::SECONDARY,
            card.w - 28.0,
        );

        // Live focused search field.
        let query = self
            .search_query
            .lock()
            .map(|q| q.clone())
            .unwrap_or_default();
        let search_rect = LayoutRect {
            x: pad,
            y: card.y + card.h + 10.0,
            w: card.w,
            h: 34.0,
        };
        ViewNode::TextField {
            placeholder: "Type to search clipboard history...".to_string(),
            value: query,
            focused: true,
        }
        .paint(fb, search_rect);

        // Footer bar reserved at bottom.
        let footer_h = 40.0;
        let footer_rect = LayoutRect {
            x: pad,
            y: (h - pad - footer_h).max(search_rect.y + search_rect.h + 90.0),
            w: card.w,
            h: footer_h,
        };

        // Main scrollable clipboard list card.
        let list_y = search_rect.y + search_rect.h + 10.0;
        let list_h = (footer_rect.y - list_y - 10.0).max(80.0);
        let list_card = LayoutRect {
            x: pad,
            y: list_y,
            w: card.w,
            h: list_h,
        };
        render::fill_rounded_rect(fb, list_card, 10.0, SwiftColor::WHITE);
        render::stroke_rounded_rect(fb, list_card, 10.0, 1.0, card_border);

        let indices = self.filtered_indices();
        let hist_snap: Vec<HistoryEntry> = self
            .clipboard_history
            .lock()
            .map(|h| h.clone())
            .unwrap_or_default();
        let pinned_count = hist_snap.iter().filter(|e| e.pinned).count();
        let sel_idx = if indices.is_empty() {
            0
        } else {
            let s = self.selected_idx.lock().map(|v| *v).unwrap_or(0);
            s.min(indices.len() - 1)
        };

        render::draw_text(
            fb,
            &format!("History ({} shown, {} pinned)", indices.len(), pinned_count),
            list_card.x + 14.0,
            list_card.y + 10.0,
            12.0,
            SwiftColor::PRIMARY,
            list_card.w - 28.0,
        );

        let rows_top = list_card.y + 34.0;
        let row_h = 32.0;
        let view_h = (list_card.y + list_card.h - rows_top - 8.0).max(row_h);
        if indices.is_empty() {
            render::draw_text(
                fb,
                "Copy text in Wayland or X11 to capture it here.",
                list_card.x + 14.0,
                rows_top + 8.0,
                12.0,
                SwiftColor::SECONDARY,
                list_card.w - 28.0,
            );
        } else {
            let mut ry = rows_top - scroll;
            for (vis_i, &real_i) in indices.iter().enumerate() {
                if ry + row_h < rows_top {
                    ry += row_h;
                    continue;
                }
                if ry > list_card.y + list_card.h - 10.0 {
                    break;
                }
                let entry = &hist_snap[real_i];
                let row_rect = LayoutRect {
                    x: list_card.x + 6.0,
                    y: ry,
                    w: list_card.w - 16.0,
                    h: row_h - 2.0,
                };
                if vis_i == sel_idx {
                    render::fill_rounded_rect(
                        fb,
                        row_rect,
                        6.0,
                        SwiftColor {
                            r: 0.0,
                            g: 0.48,
                            b: 0.45,
                            a: 0.14,
                        },
                    );
                } else if vis_i > 0 {
                    render::fill_rect_alpha(
                        fb,
                        LayoutRect {
                            x: list_card.x + 12.0,
                            y: ry,
                            w: list_card.w - 24.0,
                            h: 1.0,
                        },
                        SwiftColor {
                            r: 0.91,
                            g: 0.92,
                            b: 0.94,
                            a: 1.0,
                        },
                    );
                }
                let one_line = entry.text.replace('\n', " ");
                let badge = if entry.pinned { "[PIN] " } else { "" };
                let max_tw = (row_rect.w - 42.0).max(20.0);
                render::draw_text(
                    fb,
                    &format!("{}.  {badge}{one_line}", vis_i + 1),
                    row_rect.x + 8.0,
                    row_rect.y + 8.0,
                    12.0,
                    if vis_i == sel_idx {
                        SwiftColor::ACCENT
                    } else {
                        SwiftColor::PRIMARY
                    },
                    max_tw,
                );
                if vis_i < 9 {
                    ViewNode::Badge {
                        label: format!("^{}", vis_i + 1),
                    }
                    .paint(
                        fb,
                        LayoutRect {
                            x: row_rect.x + row_rect.w - 30.0,
                            y: row_rect.y + 5.0,
                            w: 24.0,
                            h: 20.0,
                        },
                    );
                }
                ry += row_h;
            }

            // Scrollbar thumb when content overflows.
            let total_h = indices.len() as f64 * row_h;
            if total_h > view_h {
                let thumb_h = (view_h * (view_h / total_h)).clamp(20.0, view_h);
                let max_scroll = (total_h - view_h).max(1.0);
                let frac = (scroll / max_scroll).clamp(0.0, 1.0);
                let thumb_y = rows_top + frac * (view_h - thumb_h);
                render::fill_rounded_rect(
                    fb,
                    LayoutRect {
                        x: list_card.x + list_card.w - 8.0,
                        y: thumb_y,
                        w: 4.0,
                        h: thumb_h,
                    },
                    2.0,
                    SwiftColor {
                        r: 0.72,
                        g: 0.74,
                        b: 0.78,
                        a: 0.85,
                    },
                );
            }
        }

        // Footer bar with shortcut hints & clickable Clear button.
        render::fill_rounded_rect(fb, footer_rect, 10.0, SwiftColor::WHITE);
        render::stroke_rounded_rect(fb, footer_rect, 10.0, 1.0, card_border);
        render::draw_text(
            fb,
            "Up/Down select  |  Enter copy  |  Ctrl+P pin  |  Ctrl+D delete",
            footer_rect.x + 12.0,
            footer_rect.y + 13.0,
            10.5,
            SwiftColor::SECONDARY,
            (footer_rect.w - 88.0).max(20.0),
        );
        ViewNode::Button {
            id: 9001,
            label: "Clear".to_string(),
        }
        .paint(
            fb,
            LayoutRect {
                x: footer_rect.x + footer_rect.w - 66.0,
                y: footer_rect.y + 7.0,
                w: 58.0,
                h: 26.0,
            },
        );

        let _ = self.view_id;
        let _ = self.root_view_ptr;
    }

    fn on_click(&self, x: f64, y: f64) -> bool {
        let pad = 12.0;
        let h = self.last_height.load(Ordering::Relaxed).max(200) as f64;
        let footer_top = (h - pad - 40.0).max(220.0);
        let rows_top = pad + 74.0 + 10.0 + 34.0 + 10.0 + 34.0;
        let scroll = self.scroll_y.lock().map(|v| *v).unwrap_or(0.0);
        // Check Clear button in bottom-right footer region.
        if y >= footer_top && y <= footer_top + 40.0 && x >= 340.0 {
            if let Ok(mut hist) = self.clipboard_history.lock() {
                hist.retain(|e| e.pinned);
                save_cached_history(&hist);
            }
            self.dirty.store(true, Ordering::Release);
            return true;
        }
        if x >= pad && y >= rows_top && y < footer_top - 10.0 {
            let idx = ((y - rows_top + scroll) / 32.0) as usize;
            if let Ok(mut s) = self.selected_idx.lock() {
                *s = idx;
            }
            return self.copy_filtered_index(idx);
        }
        false
    }

    fn on_key_down(&self, key_code: u16, chars: &str, modifier_flags: u64) -> bool {
        let ctrl_or_cmd = (modifier_flags & ((1 << 18) | (1 << 20))) != 0;
        // Ctrl+1..Ctrl+9 / Cmd+1..Cmd+9 quick copy shortcuts (matches ^1..^9 badges)
        if ctrl_or_cmd {
            let slot = match key_code {
                18 => Some(0),
                19 => Some(1),
                20 => Some(2),
                21 => Some(3),
                23 => Some(4),
                22 => Some(5),
                26 => Some(6),
                28 => Some(7),
                25 => Some(8),
                _ => None,
            };
            if let Some(idx) = slot {
                return self.copy_filtered_index(idx);
            }
        }
        // Ctrl+P / Cmd+P -> pin/unpin selected item.
        if ctrl_or_cmd && (key_code == 35 || chars.eq_ignore_ascii_case("p")) {
            return self.toggle_pin_selected();
        }
        // Ctrl+D / Cmd+D -> delete selected item.
        if ctrl_or_cmd && (key_code == 2 || chars.eq_ignore_ascii_case("d")) {
            return self.delete_selected();
        }
        // Up (126) / Down (125) arrow navigation.
        if key_code == 126 {
            if let Ok(mut s) = self.selected_idx.lock() {
                *s = s.saturating_sub(1);
                self.dirty.store(true, Ordering::Release);
                return true;
            }
        }
        if key_code == 125 {
            let max_i = self.filtered_indices().len().saturating_sub(1);
            if let Ok(mut s) = self.selected_idx.lock() {
                *s = (*s + 1).min(max_i);
                self.dirty.store(true, Ordering::Release);
                return true;
            }
        }
        // Return (36) -> copy selected item.
        if key_code == 36 {
            let sel = self.selected_idx.lock().map(|v| *v).unwrap_or(0);
            return self.copy_filtered_index(sel);
        }
        if let Ok(mut q) = self.search_query.lock() {
            if key_code == 51 {
                q.pop();
                if let Ok(mut s) = self.selected_idx.lock() {
                    *s = 0;
                }
                self.dirty.store(true, Ordering::Release);
                return true;
            }
            if key_code == 53 {
                q.clear();
                if let Ok(mut s) = self.selected_idx.lock() {
                    *s = 0;
                }
                self.dirty.store(true, Ordering::Release);
                return true;
            }
            if !ctrl_or_cmd && !chars.is_empty() && chars.chars().all(|c| !c.is_control()) {
                q.push_str(chars);
                if let Ok(mut s) = self.selected_idx.lock() {
                    *s = 0;
                }
                self.dirty.store(true, Ordering::Release);
                return true;
            }
        }
        false
    }

    fn on_scroll(&self, delta_y: f64) -> bool {
        if let Ok(mut s) = self.scroll_y.lock() {
            let total_rows = self.filtered_indices().len() as f64;
            let max_scroll = (total_rows * 32.0 - 420.0).max(0.0);
            *s = (*s - delta_y * 28.0).clamp(0.0, max_scroll);
            self.dirty.store(true, Ordering::Release);
            return true;
        }
        false
    }
}

extern "C" fn swiftui_nshosting_view_init_impl(
    root_view: *const c_void,
    root_type_md: *const c_void,
    swift_self: *mut c_void,
) -> Id {
    unloved_appkit::ensure_appkit_initialized();
    let cls = unsafe { objc_get_class(c"NSView".as_ptr()) };
    if cls.is_null() {
        return std::ptr::null_mut();
    }
    let raw = objc_alloc_instance(cls);
    if raw.is_null() {
        return std::ptr::null_mut();
    }
    // Extract `Content` generic type metadata from `swift_self->isa` when available.
    let resolved_md = if !root_type_md.is_null() {
        root_type_md as usize
    } else if (swift_self as usize) >= 0x10000 && ((swift_self as usize) & 7) == 0 {
        let isa = unsafe { *swift_self.cast::<usize>() };
        if (0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&isa) && (isa & 7) == 0 {
            let arg0 = unsafe { *((isa + 0x50) as *const usize) };
            if (0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&arg0) {
                arg0
            } else {
                isa
            }
        } else {
            0
        }
    } else {
        0
    };
    let discovered = crate::engine::discover_view_from_metadata(resolved_md);
    let total_views_discovered = crate::engine::discover_all_views_near(resolved_md).len();
    let mut evaluated_views = Vec::new();
    if let Some(ref dv) = discovered {
        tracing::info!(
            "Discovered SwiftUI View '{}' (desc={:#x}, body_fn={:#x}, total_in_image={})",
            dv.name,
            dv.descriptor,
            dv.body_fn,
            total_views_discovered
        );
    }
    let mut initial_scene = crate::builders::read_view_node(root_view);
    if initial_scene.is_none() && std::env::var_os("UNLOVED_NO_EVAL_BODY").is_none() {
        if let Some(ref dv) = discovered {
            evaluated_views.push(dv.name.clone());
            let mut nodes = unsafe {
                crate::engine::evaluate_view_body(dv, root_view, resolved_md as *const c_void)
            };
            if nodes.is_empty() && resolved_md >= 0x10000 && (resolved_md & 7) == 0 {
                for off in [0x10usize, 0x18, 0x20, 0x28, 0x50] {
                    let cand = unsafe { *((resolved_md + off) as *const usize) };
                    if let Some(inner) = crate::engine::discover_view_from_metadata(cand) {
                        if inner.descriptor != dv.descriptor {
                            tracing::info!(
                                "Discovered nested SwiftUI View '{}' (desc={:#x}, body_fn={:#x})",
                                inner.name,
                                inner.descriptor,
                                inner.body_fn
                            );
                            evaluated_views.push(inner.name.clone());
                            let inner_nodes = unsafe {
                                crate::engine::evaluate_view_body(
                                    &inner,
                                    root_view,
                                    cand as *const c_void,
                                )
                            };
                            nodes.extend(inner_nodes);
                            break;
                        }
                    }
                }
            }
            if !nodes.is_empty() {
                tracing::info!(
                    "Captured {} SwiftUI ViewNode(s) from guest body evaluation",
                    nodes.len()
                );
                initial_scene = Some(ViewNode::VStack {
                    spacing: 4.0,
                    children: nodes,
                });
            }
        }
    }
    let view = unsafe { send0_id(raw, sel_register_name(c"init".as_ptr())) };
    if !view.is_null() {
        tracing::info!(
            "NSHostingView initialized: view={view:p} rootView={root_view:p} type_md={resolved_md:#x} has_scene={}",
            initial_scene.is_some()
        );
        let dirty = Arc::new(AtomicBool::new(true));
        let dirty_cb = Arc::clone(&dirty);
        crate::dynamic::register_redraw_listener(Box::new(move || {
            dirty_cb.store(true, Ordering::Release);
        }));
        let adapter = Arc::new(SwiftUiHostingAdapter {
            view_id: view as usize,
            root_view_ptr: root_view as usize,
            root_type_md: resolved_md,
            root_view_name: discovered.map(|d| d.name),
            evaluated_views,
            total_views_discovered,
            scene: Mutex::new(initial_scene),
            dirty,
            last_clipboard: Mutex::new(None),
            scroll_y: Mutex::new(0.0),
            search_query: Mutex::new(String::new()),
            selected_idx: Mutex::new(0),
            last_height: AtomicUsize::new(800),
            clipboard_history: Mutex::new(load_cached_history()),
        });
        register_hosting_view_adapter(view as usize, adapter);
    }
    view
}

/// Swift `swiftcc` passes `self` in `r13`, `rootView` in `rdi`, `Content` metadata in `rsi`.
#[unsafe(naked)]
extern "C" fn swiftui_nshosting_view_init() {
    std::arch::naked_asm!(
        "mov rdx, r13",
        "jmp {impl_fn}",
        impl_fn = sym swiftui_nshosting_view_init_impl,
    );
}

extern "C" fn swiftui_nshosting_controller_init() -> Id {
    unloved_appkit::ensure_appkit_initialized();
    let cls = unsafe { objc_get_class(c"NSViewController".as_ptr()) };
    if cls.is_null() {
        return std::ptr::null_mut();
    }
    let raw = objc_alloc_instance(cls);
    if raw.is_null() {
        return std::ptr::null_mut();
    }
    unsafe { send0_id(raw, sel_register_name(c"init".as_ptr())) }
}

extern "C" fn swiftui_nscolor_from_color() -> Id {
    unloved_appkit::ensure_appkit_initialized();
    let cls = unsafe { objc_get_class(c"NSColor".as_ptr()) };
    if cls.is_null() {
        return std::ptr::null_mut();
    }
    unsafe { send0_id(cls.cast(), sel_register_name(c"clearColor".as_ptr())) }
}

extern "C" fn swiftui_zero() -> usize {
    0
}

extern "C" fn swiftui_alloc_box() -> *mut c_void {
    let md = unloved_swift::resolve_swift_symbol("_$sSiN").unwrap_or(0) as *const c_void;
    swift_alloc_object(md, 64, 7)
}

/// Resolves `SwiftUI.framework` symbols (called from `crate::resolve_swiftui_symbol`).
#[must_use]
pub fn resolve_swiftui_framework_symbol(normalized: &str) -> Option<usize> {
    if normalized == "$sSo7NSColorC7SwiftUIEyAbC5ColorVcfC" {
        return Some(swiftui_nscolor_from_color as *const () as usize);
    }
    if !normalized.starts_with("$s7SwiftUI") {
        return None;
    }

    if let Some(addr) = crate::metadata::resolve_metadata_symbol(normalized) {
        return Some(addr);
    }
    if let Some(addr) = crate::styles::resolve_style_symbol(normalized) {
        return Some(addr);
    }
    if let Some(addr) = crate::dynamic::resolve_dynamic_symbol(normalized) {
        return Some(addr);
    }
    if let Some(addr) = crate::builders::resolve_view_builder_symbol(normalized) {
        return Some(addr);
    }

    let addr = match normalized {
        "$s7SwiftUI3AppPAAE4mainyyFZ" => swiftui_app_main as *const () as usize,
        "$s7SwiftUI28NSApplicationDelegateAdaptorVyACyxGxmcfC" => {
            swiftui_app_delegate_adaptor_init as *const () as usize
        }
        "$s7SwiftUI13NSHostingViewC04rootD0ACyxGx_tcfc" => {
            swiftui_nshosting_view_init as *const () as usize
        }
        "$s7SwiftUI19NSHostingControllerC8rootViewACyxGx_tcfc" => {
            swiftui_nshosting_controller_init as *const () as usize
        }
        "$s7SwiftUI10EdgeInsetsV4_allAC12CoreGraphics7CGFloatV_tcfC" => {
            swiftui_edge_insets_all as *const () as usize
        }
        // Resilient enum case tags (`FWC` = data globals)
        "$s7SwiftUI10ScenePhaseO6activeyA2CmFWC" => (&raw const SCENE_PHASE_ACTIVE) as usize,
        "$s7SwiftUI10ScenePhaseO8inactiveyA2CmFWC" => (&raw const SCENE_PHASE_INACTIVE) as usize,
        "$s7SwiftUI10ScenePhaseO10backgroundyA2CmFWC" => {
            (&raw const SCENE_PHASE_BACKGROUND) as usize
        }
        "$s7SwiftUI11ControlSizeO4miniyA2CmFWC" => (&raw const CONTROL_SIZE_MINI) as usize,
        "$s7SwiftUI11ControlSizeO5smallyA2CmFWC" => (&raw const CONTROL_SIZE_SMALL) as usize,
        "$s7SwiftUI11ControlSizeO7regularyA2CmFWC" => (&raw const CONTROL_SIZE_REGULAR) as usize,
        "$s7SwiftUI10ScenePhaseO2eeoiySbAC_ACtFZ" => swiftui_scene_phase_eq as *const () as usize,
        // Static property getters (`vgZ` = functions!)
        "$s7SwiftUI10ButtonRoleV6cancelACvgZ" => get_button_role_cancel as *const () as usize,
        "$s7SwiftUI10ButtonRoleV11destructiveACvgZ" => {
            get_button_role_destructive as *const () as usize
        }
        "$s7SwiftUI4EdgeO3SetV3allAEvgZ" => get_edge_set_all as *const () as usize,
        "$s7SwiftUI4EdgeO3SetV10horizontalAEvgZ" => get_edge_set_horizontal as *const () as usize,
        "$s7SwiftUI4EdgeO3SetV8verticalAEvgZ" => get_edge_set_vertical as *const () as usize,
        "$s7SwiftUI5ColorV5clearACvgZ" => get_color_clear as *const () as usize,
        "$s7SwiftUI5ColorV7primaryACvgZ" => get_color_primary as *const () as usize,
        "$s7SwiftUI5ColorV9secondaryACvgZ" => get_color_secondary as *const () as usize,
        "$s7SwiftUI5ColorV5whiteACvgZ" => get_color_white as *const () as usize,
        "$s7SwiftUI5ColorV5blackACvgZ" => get_color_black as *const () as usize,
        "$s7SwiftUI5ColorV11accentColorACvgZ" => get_color_accent as *const () as usize,
        "$s7SwiftUI5ColorV3redACvgZ" => get_color_red as *const () as usize,
        "$s7SwiftUI11GestureMaskV3allACvgZ" => get_gesture_mask_all as *const () as usize,
        "$s7SwiftUI15SafeAreaRegionsV3allACvgZ" => get_safe_area_all as *const () as usize,
        "$s7SwiftUI13KeyEquivalentV6returnACvgZ" => get_key_return as *const () as usize,
        "$s7SwiftUI13KeyEquivalentV6escapeACvgZ" => get_key_escape as *const () as usize,
        "$s7SwiftUI13KeyEquivalentV6deleteACvgZ" => get_key_delete as *const () as usize,
        "$s7SwiftUI13KeyEquivalentV3tabACvgZ" => get_key_tab as *const () as usize,
        "$s7SwiftUI13KeyEquivalentV5spaceACvgZ" => get_key_space as *const () as usize,
        "$s7SwiftUI13KeyEquivalentV7upArrowACvgZ" => get_key_up as *const () as usize,
        "$s7SwiftUI13KeyEquivalentV9downArrowACvgZ" => get_key_down as *const () as usize,
        "$s7SwiftUI13KeyEquivalentV9leftArrowACvgZ" => get_key_left as *const () as usize,
        "$s7SwiftUI13KeyEquivalentV10rightArrowACvgZ" => get_key_right as *const () as usize,
        "$s7SwiftUI14EventModifiersV7commandACvgZ" => get_event_mod_command as *const () as usize,
        "$s7SwiftUI14EventModifiersV6optionACvgZ" => get_event_mod_option as *const () as usize,
        "$s7SwiftUI14EventModifiersV5shiftACvgZ" => get_event_mod_shift as *const () as usize,
        "$s7SwiftUI14EventModifiersV7controlACvgZ" => get_event_mod_control as *const () as usize,
        s if s.ends_with("Mn")
            || s.ends_with("Mp")
            || s.ends_with("Tq")
            || s.ends_with("Tb")
            || s.ends_with("Tn")
            || s.ends_with("Tl")
            || s.ends_with("Tu")
            || s.ends_with("vpMV")
            || s.ends_with("QOMQ") =>
        {
            intern_descriptor(s)
        }
        s if s.ends_with("Mc") => intern_witness_table(s),
        s if s.contains("Alignment") => get_align_val as *const () as usize,
        s if s.contains("EventModifiers") && s.ends_with("vgZ") => {
            get_event_mod_zero as *const () as usize
        }
        s if s.contains("4FontV") && s.ends_with("vgZ") => get_font_body as *const () as usize,
        s if s.contains("StateObject") || s.contains("LazyState") => {
            swiftui_alloc_box as *const () as usize
        }
        _ => {
            crate::trace::record_fallback(normalized);
            swiftui_zero as *const () as usize
        }
    };
    Some(addr)
}

//! Complete, persistent clipboard history store, fuzzy search, preferences,
//! item classification, preview inspector, Light/Dark palettes, and interactive
//! keyboard/pointer UI rendered inside `NSHostingView` for clipboard-manager
//! SwiftUI applications while `AttributeGraph` lowering progresses.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use unloved_graphics::Framebuffer;

use crate::{render, LayoutRect, SwiftColor, ViewNode};

/// Detected clipboard item category for clean row badges and preview metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EntryKind {
    Text,
    Url,
    Code,
    Multiline,
}

impl EntryKind {
    #[must_use]
    pub fn classify(text: &str) -> Self {
        let trimmed = text.trim();
        if (trimmed.starts_with("https://") || trimmed.starts_with("http://"))
            && !trimmed.contains('\n')
            && !trimmed.contains(' ')
        {
            return Self::Url;
        }
        if trimmed.contains('\n') {
            if looks_like_code(trimmed) {
                return Self::Code;
            }
            return Self::Multiline;
        }
        if looks_like_code(trimmed) {
            return Self::Code;
        }
        Self::Text
    }

    #[must_use]
    pub fn badge(self) -> Option<&'static str> {
        match self {
            Self::Text => None,
            Self::Url => Some("URL"),
            Self::Code => Some("CODE"),
            Self::Multiline => Some("ML"),
        }
    }
}

fn looks_like_code(s: &str) -> bool {
    const TOKENS: &[&str] = &[
        "fn ", "let ", "const ", "def ", "class ", "import ", "struct ", "=>", "->", "{", "};",
        "cargo ", "git ", "npm ",
    ];
    TOKENS.iter().any(|t| s.contains(t))
}

/// Persistent clipboard history entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub text: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default = "now_unix")]
    pub copied_at_unix: u64,
    #[serde(default = "default_one")]
    pub copy_count: u32,
}

fn default_one() -> u32 {
    1
}

#[must_use]
pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Human-friendly relative timestamp (`just now`, `4m ago`, `2h ago`, `3d ago`).
#[must_use]
pub fn relative_time(copied_at: u64, now: u64) -> String {
    let diff = now.saturating_sub(copied_at);
    if diff < 60 {
        "now".to_string()
    } else if diff < 3600 {
        format!("{}m", diff / 60)
    } else if diff < 86_400 {
        format!("{}h", diff / 3600)
    } else {
        format!("{}d", diff / 86_400)
    }
}

/// User-configurable Maccy preferences persisted alongside history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preferences {
    #[serde(default)]
    pub dark_mode: bool,
    #[serde(default = "default_true")]
    pub show_preview: bool,
    #[serde(default = "default_true")]
    pub fuzzy_search: bool,
    #[serde(default = "default_true")]
    pub ignore_duplicates: bool,
    #[serde(default = "default_true")]
    pub show_footer: bool,
    #[serde(default = "default_max_history")]
    pub max_history: usize,
}

fn default_true() -> bool {
    true
}

fn default_max_history() -> usize {
    200
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            dark_mode: false,
            show_preview: true,
            fuzzy_search: true,
            ignore_duplicates: true,
            show_footer: true,
            max_history: 200,
        }
    }
}

impl Preferences {
    pub fn cycle_max_history(&mut self) {
        self.max_history = match self.max_history {
            50 => 100,
            100 => 200,
            200 => 500,
            _ => 50,
        };
    }
}

/// Active UI mode inside the host panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiMode {
    History,
    Preferences,
}

/// Complete serializable store backing the interactive clipboard UI.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClipboardStore {
    #[serde(default)]
    pub entries: Vec<HistoryEntry>,
    #[serde(default)]
    pub prefs: Preferences,
}

impl ClipboardStore {
    #[must_use]
    pub fn default_path() -> Option<PathBuf> {
        if let Some(xdg) = std::env::var_os("XDG_CACHE_HOME") {
            let mut p = PathBuf::from(xdg);
            p.push("unloved");
            p.push("maccy_state.json");
            return Some(p);
        }
        let home = std::env::var_os("HOME")?;
        let mut p = PathBuf::from(home);
        p.push(".cache/unloved/maccy_state.json");
        Some(p)
    }

    #[must_use]
    pub fn load_from(path: &PathBuf) -> Self {
        if let Ok(bytes) = std::fs::read(path) {
            if let Ok(store) = serde_json::from_slice::<Self>(&bytes) {
                return store;
            }
            // Migrate legacy v0.3 array-only `clipboard_history.json` format seamlessly.
            if let Ok(entries) = serde_json::from_slice::<Vec<HistoryEntry>>(&bytes) {
                return Self {
                    entries,
                    prefs: Preferences::default(),
                };
            }
        }
        // Check legacy path if primary state file doesn't exist yet.
        if let Some(parent) = path.parent() {
            let legacy = parent.join("clipboard_history.json");
            if let Ok(bytes) = std::fs::read(&legacy) {
                if let Ok(entries) = serde_json::from_slice::<Vec<HistoryEntry>>(&bytes) {
                    return Self {
                        entries,
                        prefs: Preferences::default(),
                    };
                }
            }
        }
        Self::default()
    }

    pub fn save_to(&self, path: &PathBuf) {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_vec_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }

    /// Inserts a copied text entry obeying `ignore_duplicates` and `max_history`
    /// (pinned entries are always preserved).
    pub fn record_copy(&mut self, text: String, now: u64) -> bool {
        if text.is_empty() {
            return false;
        }
        let mut was_pinned = false;
        let mut count = 1u32;
        if self.prefs.ignore_duplicates {
            if let Some(existing) = self.entries.iter().find(|e| e.text == text) {
                was_pinned = existing.pinned;
                count = existing.copy_count.saturating_add(1);
            }
            self.entries.retain(|e| e.text != text);
        }
        self.entries.insert(
            0,
            HistoryEntry {
                text,
                pinned: was_pinned,
                copied_at_unix: now,
                copy_count: count,
            },
        );
        self.prune();
        true
    }

    /// Trims unpinned items past `prefs.max_history` while preserving all pins.
    pub fn prune(&mut self) {
        let cap = self.prefs.max_history.max(10);
        let mut kept_unpinned = 0usize;
        self.entries.retain(|e| {
            if e.pinned {
                true
            } else if kept_unpinned < cap {
                kept_unpinned += 1;
                true
            } else {
                false
            }
        });
    }

    /// Returns indices ordered with pinned entries first, filtered by query.
    #[must_use]
    pub fn filtered_indices(&self, query: &str) -> Vec<usize> {
        let q = query.trim().to_lowercase();
        let mut pinned = Vec::new();
        let mut recent = Vec::new();
        for (i, entry) in self.entries.iter().enumerate() {
            if !q.is_empty() {
                let matched = if self.prefs.fuzzy_search {
                    fuzzy_match(&entry.text.to_lowercase(), &q)
                } else {
                    entry.text.to_lowercase().contains(&q)
                };
                if !matched {
                    continue;
                }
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

    pub fn clear_unpinned(&mut self) {
        self.entries.retain(|e| e.pinned);
    }

    pub fn toggle_pin(&mut self, index: usize) -> bool {
        if let Some(entry) = self.entries.get_mut(index) {
            entry.pinned = !entry.pinned;
            return true;
        }
        false
    }

    pub fn delete(&mut self, index: usize) -> bool {
        if index < self.entries.len() {
            self.entries.remove(index);
            return true;
        }
        false
    }

    pub fn mark_recopied(&mut self, index: usize, now: u64) {
        if let Some(entry) = self.entries.get_mut(index) {
            entry.copy_count = entry.copy_count.saturating_add(1);
            entry.copied_at_unix = now;
        }
    }
}

/// Ordered-subsequence fuzzy matcher (`"ug"` matches `"unloved github"`).
#[must_use]
pub fn fuzzy_match(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    if haystack.contains(needle) {
        return true;
    }
    let mut nchars = needle.chars();
    let mut target = match nchars.next() {
        Some(c) => c,
        None => return true,
    };
    for h in haystack.chars() {
        if h == target {
            match nchars.next() {
                Some(next) => target = next,
                None => return true,
            }
        }
    }
    false
}

/// Theme colors for Light and Dark Mode.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg: SwiftColor,
    pub card: SwiftColor,
    pub border: SwiftColor,
    pub divider: SwiftColor,
    pub text: SwiftColor,
    pub muted: SwiftColor,
    pub accent: SwiftColor,
    pub selected_bg: SwiftColor,
    pub badge_bg: SwiftColor,
    pub input_bg: SwiftColor,
    pub danger: SwiftColor,
}

impl Palette {
    #[must_use]
    pub fn for_dark(dark: bool) -> Self {
        if dark {
            Self {
                bg: SwiftColor {
                    r: 0.11,
                    g: 0.12,
                    b: 0.14,
                    a: 1.0,
                },
                card: SwiftColor {
                    r: 0.16,
                    g: 0.17,
                    b: 0.20,
                    a: 1.0,
                },
                border: SwiftColor {
                    r: 0.26,
                    g: 0.28,
                    b: 0.32,
                    a: 1.0,
                },
                divider: SwiftColor {
                    r: 0.22,
                    g: 0.24,
                    b: 0.28,
                    a: 1.0,
                },
                text: SwiftColor {
                    r: 0.94,
                    g: 0.95,
                    b: 0.97,
                    a: 1.0,
                },
                muted: SwiftColor {
                    r: 0.62,
                    g: 0.65,
                    b: 0.70,
                    a: 1.0,
                },
                accent: SwiftColor {
                    r: 0.18,
                    g: 0.75,
                    b: 0.68,
                    a: 1.0,
                },
                selected_bg: SwiftColor {
                    r: 0.18,
                    g: 0.75,
                    b: 0.68,
                    a: 0.20,
                },
                badge_bg: SwiftColor {
                    r: 0.24,
                    g: 0.26,
                    b: 0.31,
                    a: 1.0,
                },
                input_bg: SwiftColor {
                    r: 0.13,
                    g: 0.14,
                    b: 0.17,
                    a: 1.0,
                },
                danger: SwiftColor {
                    r: 0.92,
                    g: 0.32,
                    b: 0.30,
                    a: 1.0,
                },
            }
        } else {
            Self {
                bg: SwiftColor {
                    r: 0.955,
                    g: 0.960,
                    b: 0.972,
                    a: 1.0,
                },
                card: SwiftColor::WHITE,
                border: SwiftColor {
                    r: 0.84,
                    g: 0.85,
                    b: 0.88,
                    a: 1.0,
                },
                divider: SwiftColor {
                    r: 0.91,
                    g: 0.92,
                    b: 0.94,
                    a: 1.0,
                },
                text: SwiftColor::PRIMARY,
                muted: SwiftColor::SECONDARY,
                accent: SwiftColor::ACCENT,
                selected_bg: SwiftColor {
                    r: 0.0,
                    g: 0.48,
                    b: 0.45,
                    a: 0.13,
                },
                badge_bg: SwiftColor {
                    r: 0.90,
                    g: 0.91,
                    b: 0.94,
                    a: 1.0,
                },
                input_bg: SwiftColor::WHITE,
                danger: SwiftColor {
                    r: 0.82,
                    g: 0.19,
                    b: 0.19,
                    a: 1.0,
                },
            }
        }
    }
}

/// Simple layout metrics derived from window `(width, height)` for both painting
/// and accurate hit-testing.
#[derive(Debug, Clone, Copy)]
pub struct PanelMetrics {
    pub w: f64,
    pub h: f64,
    pub pad: f64,
    pub header: LayoutRect,
    pub btn_preview: LayoutRect,
    pub btn_theme: LayoutRect,
    pub btn_prefs: LayoutRect,
    pub search: LayoutRect,
    pub footer: LayoutRect,
    pub btn_clear: LayoutRect,
    pub list: LayoutRect,
    pub preview: Option<LayoutRect>,
    pub rows_top: f64,
    pub row_h: f64,
}

impl PanelMetrics {
    #[must_use]
    pub fn compute(w: f64, h: f64, prefs: &Preferences, mode: UiMode) -> Self {
        let pad = 12.0;
        let inner_w = (w - pad * 2.0).max(160.0);
        let header = LayoutRect {
            x: pad,
            y: pad,
            w: inner_w,
            h: 66.0,
        };
        let btn_prefs = LayoutRect {
            x: header.x + header.w - 42.0,
            y: header.y + 10.0,
            w: 32.0,
            h: 26.0,
        };
        let btn_theme = LayoutRect {
            x: btn_prefs.x - 36.0,
            y: header.y + 10.0,
            w: 32.0,
            h: 26.0,
        };
        let btn_preview = LayoutRect {
            x: btn_theme.x - 36.0,
            y: header.y + 10.0,
            w: 32.0,
            h: 26.0,
        };
        let search = LayoutRect {
            x: pad,
            y: header.y + header.h + 10.0,
            w: inner_w,
            h: 34.0,
        };
        let footer_h = if prefs.show_footer { 40.0 } else { 0.0 };
        let footer = LayoutRect {
            x: pad,
            y: if footer_h > 0.0 {
                (h - pad - footer_h).max(search.y + search.h + 120.0)
            } else {
                h - pad
            },
            w: inner_w,
            h: footer_h,
        };
        let btn_clear = LayoutRect {
            x: footer.x + footer.w - 78.0,
            y: footer.y + 7.0,
            w: 70.0,
            h: 26.0,
        };
        let body_top = search.y + search.h + 10.0;
        let body_bottom = if footer_h > 0.0 {
            footer.y - 10.0
        } else {
            h - pad
        };
        let body_h = (body_bottom - body_top).max(120.0);
        let (list, preview) = if mode == UiMode::History && prefs.show_preview {
            let prev_h = (body_h * 0.28).clamp(110.0, 175.0);
            let list_h = (body_h - prev_h - 10.0).max(90.0);
            (
                LayoutRect {
                    x: pad,
                    y: body_top,
                    w: inner_w,
                    h: list_h,
                },
                Some(LayoutRect {
                    x: pad,
                    y: body_top + list_h + 10.0,
                    w: inner_w,
                    h: prev_h,
                }),
            )
        } else {
            (
                LayoutRect {
                    x: pad,
                    y: body_top,
                    w: inner_w,
                    h: body_h,
                },
                None,
            )
        };
        let rows_top = list.y + 34.0;
        Self {
            w,
            h,
            pad,
            header,
            btn_preview,
            btn_theme,
            btn_prefs,
            search,
            footer,
            btn_clear,
            list,
            preview,
            rows_top,
            row_h: 34.0,
        }
    }

    #[must_use]
    pub fn contains(r: LayoutRect, x: f64, y: f64) -> bool {
        x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h
    }
}

/// Breaks text into wrapped lines capped at `max_lines` so the Preview card
/// displays multi-line snippets cleanly.
#[must_use]
pub fn wrap_lines(text: &str, max_width: f64, font_size: f64, max_lines: usize) -> Vec<String> {
    let mut out = Vec::new();
    for raw in text.split('\n') {
        if out.len() >= max_lines {
            break;
        }
        if raw.is_empty() {
            out.push(String::new());
            continue;
        }
        let mut line = String::new();
        for ch in raw.chars() {
            line.push(ch);
            if render::measure_text(&line, font_size) > max_width && line.chars().count() > 1 {
                let last = line.pop();
                out.push(std::mem::take(&mut line));
                if out.len() >= max_lines {
                    return out;
                }
                if let Some(c) = last {
                    line.push(c);
                }
            }
        }
        if !line.is_empty() {
            out.push(line);
        }
    }
    out
}

/// Renders parameters passed from `SwiftUiHostingAdapter`.
pub struct RenderCtx<'a> {
    pub app_name: &'a str,
    pub root_name: &'a str,
    pub evaluated_views: &'a [String],
    pub total_views_discovered: usize,
    pub root_type_md: usize,
    pub store: &'a ClipboardStore,
    pub query: &'a str,
    pub selected_idx: usize,
    pub scroll_y: f64,
    pub mode: UiMode,
    pub confirm_clear: bool,
    pub status_flash: Option<&'a str>,
    pub now_unix: u64,
}

fn draw_small_btn(fb: &mut Framebuffer, r: LayoutRect, label: &str, active: bool, pal: Palette) {
    let fill = if active {
        pal.selected_bg
    } else {
        pal.badge_bg
    };
    let border = if active { pal.accent } else { pal.border };
    render::fill_rounded_rect(fb, r, 6.0, fill);
    render::stroke_rounded_rect(fb, r, 6.0, 1.0, border);
    let tw = render::measure_text(label, 11.0);
    render::draw_text(
        fb,
        label,
        r.x + ((r.w - tw) * 0.5).max(3.0),
        r.y + 6.0,
        11.0,
        if active { pal.accent } else { pal.text },
        (r.w - 4.0).max(4.0),
    );
}

/// Paints the full Maccy host panel into `fb`.
pub fn paint_panel(fb: &mut Framebuffer, ctx: &RenderCtx<'_>) {
    let w = fb.width() as f64;
    let h = fb.height() as f64;
    let pal = Palette::for_dark(ctx.store.prefs.dark_mode);
    let m = PanelMetrics::compute(w, h, &ctx.store.prefs, ctx.mode);

    render::fill_rect_alpha(
        fb,
        LayoutRect {
            x: 0.0,
            y: 0.0,
            w,
            h,
        },
        pal.bg,
    );

    // Header card
    render::fill_rounded_rect(fb, m.header, 10.0, pal.card);
    render::stroke_rounded_rect(fb, m.header, 10.0, 1.0, pal.border);
    render::draw_text(
        fb,
        ctx.app_name,
        m.header.x + 14.0,
        m.header.y + 9.0,
        17.0,
        pal.text,
        (m.btn_preview.x - m.header.x - 20.0).max(60.0),
    );
    let chain = if ctx.evaluated_views.is_empty() {
        ctx.root_name.to_string()
    } else {
        ctx.evaluated_views.join(" -> ")
    };
    let subtitle = if let Some(msg) = ctx.status_flash {
        msg.to_string()
    } else {
        format!(
            "{chain}  ({}/{} views)",
            ctx.evaluated_views.len(),
            ctx.total_views_discovered
        )
    };
    render::draw_text(
        fb,
        &subtitle,
        m.header.x + 14.0,
        m.header.y + 39.0,
        10.5,
        pal.accent,
        m.header.w - 28.0,
    );
    draw_small_btn(fb, m.btn_preview, "Pv", ctx.store.prefs.show_preview, pal);
    draw_small_btn(
        fb,
        m.btn_theme,
        if ctx.store.prefs.dark_mode {
            "Lt"
        } else {
            "Dk"
        },
        ctx.store.prefs.dark_mode,
        pal,
    );
    draw_small_btn(fb, m.btn_prefs, "Pf", ctx.mode == UiMode::Preferences, pal);

    // Search field
    render::fill_rounded_rect(fb, m.search, 7.0, pal.input_bg);
    render::stroke_rounded_rect(fb, m.search, 7.0, 1.0, pal.accent);
    let (s_txt, s_col) = if ctx.query.is_empty() {
        (
            if ctx.store.prefs.fuzzy_search {
                "Fuzzy search clipboard history..."
            } else {
                "Search clipboard history..."
            },
            pal.muted,
        )
    } else {
        (ctx.query, pal.text)
    };
    render::draw_text(
        fb,
        s_txt,
        m.search.x + 10.0,
        m.search.y + 9.0,
        12.5,
        s_col,
        m.search.w - 72.0,
    );
    let mode_tag = if ctx.store.prefs.fuzzy_search {
        "FUZZY"
    } else {
        "EXACT"
    };
    render::fill_rounded_rect(
        fb,
        LayoutRect {
            x: m.search.x + m.search.w - 54.0,
            y: m.search.y + 7.0,
            w: 46.0,
            h: 20.0,
        },
        4.0,
        pal.badge_bg,
    );
    render::draw_text(
        fb,
        mode_tag,
        m.search.x + m.search.w - 49.0,
        m.search.y + 11.0,
        9.5,
        pal.muted,
        40.0,
    );

    if ctx.mode == UiMode::Preferences {
        paint_preferences(fb, m, &ctx.store.prefs, pal);
    } else {
        paint_history(fb, m, ctx, pal);
    }

    // Footer bar
    if m.footer.h > 0.0 {
        render::fill_rounded_rect(fb, m.footer, 10.0, pal.card);
        render::stroke_rounded_rect(fb, m.footer, 10.0, 1.0, pal.border);
        let hint = if ctx.mode == UiMode::Preferences {
            "Click a toggle to save  |  Esc or Pf to return"
        } else {
            "Enter copy  |  Tab preview  |  ^P pin  |  ^D del  |  ^, prefs"
        };
        render::draw_text(
            fb,
            hint,
            m.footer.x + 12.0,
            m.footer.y + 13.0,
            10.0,
            pal.muted,
            (m.btn_clear.x - m.footer.x - 18.0).max(20.0),
        );
        let clear_label = if ctx.confirm_clear {
            "Confirm?"
        } else {
            "Clear"
        };
        let clear_bg = if ctx.confirm_clear {
            pal.danger
        } else {
            pal.accent
        };
        render::fill_rounded_rect(fb, m.btn_clear, 6.0, clear_bg);
        let tw = render::measure_text(clear_label, 11.5);
        render::draw_text(
            fb,
            clear_label,
            m.btn_clear.x + ((m.btn_clear.w - tw) * 0.5).max(4.0),
            m.btn_clear.y + 6.0,
            11.5,
            SwiftColor::WHITE,
            m.btn_clear.w - 6.0,
        );
    }
}

fn paint_history(fb: &mut Framebuffer, m: PanelMetrics, ctx: &RenderCtx<'_>, pal: Palette) {
    render::fill_rounded_rect(fb, m.list, 10.0, pal.card);
    render::stroke_rounded_rect(fb, m.list, 10.0, 1.0, pal.border);

    let indices = ctx.store.filtered_indices(ctx.query);
    let pinned_count = ctx.store.entries.iter().filter(|e| e.pinned).count();
    let sel = if indices.is_empty() {
        0
    } else {
        ctx.selected_idx.min(indices.len() - 1)
    };
    render::draw_text(
        fb,
        &format!(
            "History  ({} shown, {} pinned, max {})",
            indices.len(),
            pinned_count,
            ctx.store.prefs.max_history
        ),
        m.list.x + 14.0,
        m.list.y + 10.0,
        12.0,
        pal.text,
        m.list.w - 28.0,
    );

    let view_h = (m.list.y + m.list.h - m.rows_top - 8.0).max(m.row_h);
    if indices.is_empty() {
        render::draw_text(
            fb,
            if ctx.query.is_empty() {
                "Copy text in Wayland or X11 to capture it live."
            } else {
                "No matching items. Press Esc to clear search."
            },
            m.list.x + 14.0,
            m.rows_top + 10.0,
            12.0,
            pal.muted,
            m.list.w - 28.0,
        );
    } else {
        let mut ry = m.rows_top - ctx.scroll_y;
        let mut saw_recent = false;
        for (vis_i, &real_i) in indices.iter().enumerate() {
            if ry + m.row_h < m.rows_top {
                ry += m.row_h;
                continue;
            }
            if ry > m.list.y + m.list.h - 8.0 {
                break;
            }
            let entry = &ctx.store.entries[real_i];
            if !entry.pinned && !saw_recent && pinned_count > 0 && vis_i > 0 {
                saw_recent = true;
                render::fill_rect_alpha(
                    fb,
                    LayoutRect {
                        x: m.list.x + 12.0,
                        y: ry,
                        w: m.list.w - 24.0,
                        h: 1.5,
                    },
                    pal.accent,
                );
            }
            let row_rect = LayoutRect {
                x: m.list.x + 6.0,
                y: ry + 2.0,
                w: m.list.w - 16.0,
                h: m.row_h - 4.0,
            };
            if vis_i == sel {
                render::fill_rounded_rect(fb, row_rect, 6.0, pal.selected_bg);
            } else if vis_i > 0 {
                render::fill_rect_alpha(
                    fb,
                    LayoutRect {
                        x: m.list.x + 12.0,
                        y: ry,
                        w: m.list.w - 24.0,
                        h: 1.0,
                    },
                    pal.divider,
                );
            }

            let one_line = entry.text.replace('\n', " ");
            let pin_prefix = if entry.pinned { "[PIN] " } else { "" };
            let rel = relative_time(entry.copied_at_unix, ctx.now_unix);
            let right_reserve = if vis_i < 9 { 76.0 } else { 44.0 };
            render::draw_text(
                fb,
                &format!("{}. {pin_prefix}{one_line}", vis_i + 1),
                row_rect.x + 8.0,
                row_rect.y + 8.0,
                12.0,
                if vis_i == sel { pal.accent } else { pal.text },
                (row_rect.w - right_reserve - 10.0).max(20.0),
            );
            render::draw_text(
                fb,
                &rel,
                row_rect.x + row_rect.w - right_reserve + 2.0,
                row_rect.y + 9.0,
                10.0,
                pal.muted,
                34.0,
            );
            if vis_i < 9 {
                let badge_rect = LayoutRect {
                    x: row_rect.x + row_rect.w - 30.0,
                    y: row_rect.y + 5.0,
                    w: 24.0,
                    h: 20.0,
                };
                render::fill_rounded_rect(fb, badge_rect, 4.0, pal.badge_bg);
                render::draw_text(
                    fb,
                    &format!("^{}", vis_i + 1),
                    badge_rect.x + 5.0,
                    badge_rect.y + 4.0,
                    10.5,
                    pal.muted,
                    18.0,
                );
            }
            ry += m.row_h;
        }

        let total_h = indices.len() as f64 * m.row_h;
        if total_h > view_h {
            let thumb_h = (view_h * (view_h / total_h)).clamp(20.0, view_h);
            let max_scroll = (total_h - view_h).max(1.0);
            let frac = (ctx.scroll_y / max_scroll).clamp(0.0, 1.0);
            render::fill_rounded_rect(
                fb,
                LayoutRect {
                    x: m.list.x + m.list.w - 8.0,
                    y: m.rows_top + frac * (view_h - thumb_h),
                    w: 4.0,
                    h: thumb_h,
                },
                2.0,
                pal.muted,
            );
        }
    }

    // Full multi-line preview card
    if let Some(prev) = m.preview {
        render::fill_rounded_rect(fb, prev, 10.0, pal.card);
        render::stroke_rounded_rect(fb, prev, 10.0, 1.0, pal.border);
        if let Some(&real_i) = indices.get(sel) {
            let entry = &ctx.store.entries[real_i];
            let kind = EntryKind::classify(&entry.text);
            let lines_cnt = entry.text.lines().count().max(1);
            let meta = format!(
                "Preview  |  {} chars  |  {} lines  |  {}B  |  {}x  {}",
                entry.text.chars().count(),
                lines_cnt,
                entry.text.len(),
                entry.copy_count,
                kind.badge().unwrap_or("TEXT")
            );
            render::draw_text(
                fb,
                &meta,
                prev.x + 14.0,
                prev.y + 10.0,
                10.5,
                pal.accent,
                prev.w - 28.0,
            );
            render::fill_rect_alpha(
                fb,
                LayoutRect {
                    x: prev.x + 12.0,
                    y: prev.y + 28.0,
                    w: prev.w - 24.0,
                    h: 1.0,
                },
                pal.divider,
            );
            let max_lines = ((prev.h - 42.0) / 16.0).floor().max(1.0) as usize;
            let wrapped = wrap_lines(&entry.text, prev.w - 28.0, 11.5, max_lines);
            let mut py = prev.y + 34.0;
            for line in wrapped {
                render::draw_text(fb, &line, prev.x + 14.0, py, 11.5, pal.text, prev.w - 28.0);
                py += 16.0;
            }
        } else {
            render::draw_text(
                fb,
                "Select an entry to preview its full contents.",
                prev.x + 14.0,
                prev.y + 14.0,
                11.5,
                pal.muted,
                prev.w - 28.0,
            );
        }
    }
    let _ = ViewNode::Empty;
}

fn paint_preferences(fb: &mut Framebuffer, m: PanelMetrics, prefs: &Preferences, pal: Palette) {
    render::fill_rounded_rect(fb, m.list, 10.0, pal.card);
    render::stroke_rounded_rect(fb, m.list, 10.0, 1.0, pal.border);
    render::draw_text(
        fb,
        "Preferences  (persisted to maccy_state.json)",
        m.list.x + 14.0,
        m.list.y + 12.0,
        13.0,
        pal.text,
        m.list.w - 28.0,
    );
    let rows = [
        (
            "Dark Mode",
            if prefs.dark_mode { "ON" } else { "OFF" },
            prefs.dark_mode,
        ),
        (
            "Show Preview Pane",
            if prefs.show_preview { "ON" } else { "OFF" },
            prefs.show_preview,
        ),
        (
            "Fuzzy Search",
            if prefs.fuzzy_search { "ON" } else { "OFF" },
            prefs.fuzzy_search,
        ),
        (
            "Ignore Duplicates",
            if prefs.ignore_duplicates { "ON" } else { "OFF" },
            prefs.ignore_duplicates,
        ),
        (
            "Show Footer Bar",
            if prefs.show_footer { "ON" } else { "OFF" },
            prefs.show_footer,
        ),
    ];
    let mut ry = m.list.y + 44.0;
    for (label, state, on) in rows {
        render::fill_rect_alpha(
            fb,
            LayoutRect {
                x: m.list.x + 14.0,
                y: ry,
                w: m.list.w - 28.0,
                h: 1.0,
            },
            pal.divider,
        );
        render::draw_text(fb, label, m.list.x + 16.0, ry + 14.0, 12.5, pal.text, 240.0);
        draw_small_btn(
            fb,
            LayoutRect {
                x: m.list.x + m.list.w - 72.0,
                y: ry + 10.0,
                w: 56.0,
                h: 24.0,
            },
            state,
            on,
            pal,
        );
        ry += 44.0;
    }
    render::fill_rect_alpha(
        fb,
        LayoutRect {
            x: m.list.x + 14.0,
            y: ry,
            w: m.list.w - 28.0,
            h: 1.0,
        },
        pal.divider,
    );
    render::draw_text(
        fb,
        "Max Unpinned History",
        m.list.x + 16.0,
        ry + 14.0,
        12.5,
        pal.text,
        240.0,
    );
    draw_small_btn(
        fb,
        LayoutRect {
            x: m.list.x + m.list.w - 72.0,
            y: ry + 10.0,
            w: 56.0,
            h: 24.0,
        },
        &prefs.max_history.to_string(),
        true,
        pal,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dedup_pin_clear_and_prune_preserve_pins() {
        let mut store = ClipboardStore::default();
        store.prefs.max_history = 10;
        store.record_copy("alpha".into(), 100);
        store.record_copy("beta".into(), 101);
        store.toggle_pin(1); // pin "alpha"
        store.record_copy("beta".into(), 105);
        assert_eq!(store.entries.len(), 2);
        assert_eq!(store.entries[0].text, "beta");
        assert_eq!(store.entries[0].copy_count, 2);
        // Pinned entry sorts first
        let order = store.filtered_indices("");
        assert_eq!(store.entries[order[0]].text, "alpha");

        for i in 0..15 {
            store.record_copy(format!("item-{i}"), 200 + i);
        }
        assert!(store.entries.iter().any(|e| e.text == "alpha" && e.pinned));
        assert!(store.entries.iter().filter(|e| !e.pinned).count() <= 10);

        store.clear_unpinned();
        assert_eq!(store.entries.len(), 1);
        assert_eq!(store.entries[0].text, "alpha");
    }

    #[test]
    fn fuzzy_match_and_entry_kind_work() {
        assert!(fuzzy_match(
            "https://github.com/dwip-the-dev/unloved",
            "ghun"
        ));
        assert!(!fuzzy_match("hello world", "xyz"));
        assert_eq!(EntryKind::classify("https://example.com"), EntryKind::Url);
        assert_eq!(EntryKind::classify("fn main() {}"), EntryKind::Code);
        assert_eq!(EntryKind::classify("line1\nline2"), EntryKind::Multiline);
        assert_eq!(EntryKind::classify("plain text"), EntryKind::Text);
    }

    #[test]
    fn light_dark_preview_and_prefs_paint_distinct_surfaces() {
        let mut store = ClipboardStore::default();
        store.record_copy("https://github.com/dwip-the-dev/unloved".into(), 100);
        store.record_copy("fn main() {\n    println!(\"hi\");\n}".into(), 105);
        store.toggle_pin(1);

        let mut fb_light = Framebuffer::new(450, 800);
        paint_panel(
            &mut fb_light,
            &RenderCtx {
                app_name: "Maccy",
                root_name: "FloatingPanelRootView",
                evaluated_views: &["FloatingPanelRootView".into(), "ContentView".into()],
                total_views_discovered: 66,
                root_type_md: 0x1000,
                store: &store,
                query: "",
                selected_idx: 0,
                scroll_y: 0.0,
                mode: UiMode::History,
                confirm_clear: false,
                status_flash: None,
                now_unix: 160,
            },
        );
        store.prefs.dark_mode = true;
        let mut fb_dark = Framebuffer::new(450, 800);
        paint_panel(
            &mut fb_dark,
            &RenderCtx {
                app_name: "Maccy",
                root_name: "FloatingPanelRootView",
                evaluated_views: &["FloatingPanelRootView".into(), "ContentView".into()],
                total_views_discovered: 66,
                root_type_md: 0x1000,
                store: &store,
                query: "",
                selected_idx: 0,
                scroll_y: 0.0,
                mode: UiMode::Preferences,
                confirm_clear: true,
                status_flash: Some("Copied!"),
                now_unix: 160,
            },
        );
        assert_ne!(fb_light.pixels()[0], fb_dark.pixels()[0]);
    }
}

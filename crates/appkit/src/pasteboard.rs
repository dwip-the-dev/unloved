//! Real `NSPasteboard` backing store synchronized with the Linux Wayland
//! clipboard (`wl-paste` / `wl-copy`) when `WAYLAND_DISPLAY` is present.

use std::collections::HashMap;
use std::io::Write;
use std::process::{Command, Stdio};
use std::ptr;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use unloved_corefoundation::{
    cf_array_create, cf_data_create, cfstring_from_str, cfstring_to_rust,
};
use unloved_objc::{Id, Sel};

const POLL_INTERVAL: Duration = Duration::from_millis(350);
const TYPE_UTF8_PLAIN: &str = "public.utf8-plain-text";
const TYPE_NS_STRING: &str = "NSStringPboardType";

struct PasteboardState {
    change_count: isize,
    items: HashMap<String, Vec<u8>>,
    last_host_text: Option<String>,
    last_poll: Option<Instant>,
}

impl Default for PasteboardState {
    fn default() -> Self {
        Self {
            change_count: 1,
            items: HashMap::new(),
            last_host_text: None,
            last_poll: None,
        }
    }
}

fn pb_state() -> &'static Mutex<PasteboardState> {
    static STATE: OnceLock<Mutex<PasteboardState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(PasteboardState::default()))
}

fn normalize_type(raw: &str) -> &str {
    match raw {
        TYPE_NS_STRING => TYPE_UTF8_PLAIN,
        other => other,
    }
}

fn read_wayland_text() -> Option<String> {
    std::env::var_os("WAYLAND_DISPLAY")?;
    let out = Command::new("wl-paste")
        .args(["--no-newline", "--type", "text/plain;charset=utf-8"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn write_wayland_text(text: &str) {
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return;
    }
    if let Ok(mut child) = Command::new("wl-copy")
        .arg("--type")
        .arg("text/plain;charset=utf-8")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        // `wl-copy` forks into the background to serve paste requests; reap
        // quickly on a helper thread so the UI loop never blocks.
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

fn read_x11_text() -> Option<String> {
    std::env::var_os("DISPLAY")?;
    if let Ok(out) = Command::new("xclip")
        .args(["-o", "-selection", "clipboard"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    {
        if out.status.success() {
            if let Ok(text) = String::from_utf8(out.stdout) {
                if !text.is_empty() {
                    return Some(text);
                }
            }
        }
    }
    let out = Command::new("xsel")
        .args(["--clipboard", "--output"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn write_x11_text(text: &str) {
    if std::env::var_os("DISPLAY").is_none() {
        return;
    }
    let mut spawned = Command::new("xclip")
        .args(["-selection", "clipboard"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok();
    if spawned.is_none() {
        spawned = Command::new("xsel")
            .args(["--clipboard", "--input"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok();
    }
    if let Some(mut child) = spawned {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
}

fn read_host_text() -> Option<String> {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        read_wayland_text().or_else(read_x11_text)
    } else {
        read_x11_text()
    }
}

fn write_host_text(text: &str) {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        write_wayland_text(text);
    } else {
        write_x11_text(text);
    }
}

/// Polls the host Wayland/X11 clipboard if at least [`POLL_INTERVAL`] has elapsed.
pub fn poll_host_clipboard() {
    let should_poll = pb_state()
        .lock()
        .ok()
        .is_some_and(|st| st.last_poll.is_none_or(|t| t.elapsed() >= POLL_INTERVAL));
    if !should_poll {
        return;
    }
    if let Ok(mut st) = pb_state().lock() {
        st.last_poll = Some(Instant::now());
    }
    let Some(host_text) = read_host_text() else {
        return;
    };
    if let Ok(mut st) = pb_state().lock() {
        if st.last_host_text.as_deref() != Some(host_text.as_str()) {
            st.last_host_text = Some(host_text.clone());
            st.items
                .insert(TYPE_UTF8_PLAIN.to_string(), host_text.into_bytes());
            st.change_count += 1;
        }
    }
}

/// Stores UTF-8 text in the in-memory pasteboard (and optionally mirrors it to
/// the host Wayland/X11 clipboard when `mirror_host` is `true`).
pub fn set_text_internal(pb_type: &str, text: &str, mirror_host: bool) {
    let key = normalize_type(pb_type).to_string();
    if let Ok(mut st) = pb_state().lock() {
        st.items.insert(key.clone(), text.as_bytes().to_vec());
        if key == TYPE_UTF8_PLAIN {
            st.last_host_text = Some(text.to_string());
            if mirror_host {
                // Defer host polling briefly so async `wl-copy`/`xclip` settles
                // and cannot clobber the text we just wrote.
                st.last_poll = Some(Instant::now());
            }
        }
        st.change_count += 1;
    }
    if mirror_host && normalize_type(pb_type) == TYPE_UTF8_PLAIN {
        write_host_text(text);
    }
}

/// Returns the current UTF-8 clipboard text if present.
#[must_use]
pub fn get_text_internal(pb_type: &str) -> Option<String> {
    let key = normalize_type(pb_type);
    let bytes = pb_state()
        .lock()
        .ok()
        .and_then(|st| st.items.get(key).cloned())?;
    String::from_utf8(bytes).ok()
}

pub extern "C" fn nspasteboard_change_count(_this: Id, _cmd: Sel) -> isize {
    poll_host_clipboard();
    pb_state().lock().map(|st| st.change_count).unwrap_or(1)
}

pub extern "C" fn nspasteboard_clear(_this: Id, _cmd: Sel) -> isize {
    if let Ok(mut st) = pb_state().lock() {
        st.items.clear();
        st.change_count += 1;
        return st.change_count;
    }
    1
}

pub extern "C" fn nspasteboard_set_str(_this: Id, _cmd: Sel, s: Id, pb_type: Id) -> bool {
    let Some(text) = cfstring_to_rust(s.cast()) else {
        return false;
    };
    let ty = cfstring_to_rust(pb_type.cast()).unwrap_or_else(|| TYPE_UTF8_PLAIN.to_string());
    set_text_internal(&ty, &text, true);
    true
}

pub extern "C" fn nspasteboard_string_for_type(_this: Id, _cmd: Sel, pb_type: Id) -> Id {
    let ty = cfstring_to_rust(pb_type.cast()).unwrap_or_else(|| TYPE_UTF8_PLAIN.to_string());
    match get_text_internal(&ty) {
        Some(s) => cfstring_from_str(&s).cast_mut().cast(),
        None => ptr::null_mut(),
    }
}

pub extern "C" fn nspasteboard_data_for_type(_this: Id, _cmd: Sel, pb_type: Id) -> Id {
    let ty = cfstring_to_rust(pb_type.cast()).unwrap_or_else(|| TYPE_UTF8_PLAIN.to_string());
    let key = normalize_type(&ty);
    let bytes = pb_state()
        .lock()
        .ok()
        .and_then(|st| st.items.get(key).cloned());
    match bytes {
        Some(b) => unsafe { cf_data_create(ptr::null(), b.as_ptr(), b.len() as isize) }
            .cast_mut()
            .cast(),
        None => ptr::null_mut(),
    }
}

pub extern "C" fn nspasteboard_types(_this: Id, _cmd: Sel) -> Id {
    let keys: Vec<String> = pb_state()
        .lock()
        .map(|st| st.items.keys().cloned().collect())
        .unwrap_or_default();
    let ptrs: Vec<*const std::ffi::c_void> = keys.iter().map(|k| cfstring_from_str(k)).collect();
    unsafe { cf_array_create(ptr::null(), ptrs.as_ptr(), ptrs.len() as isize, ptr::null()) }
        .cast_mut()
        .cast()
}

pub extern "C" fn nspasteboard_write_objects(_this: Id, _cmd: Sel, _objs: Id) -> bool {
    if let Ok(mut st) = pb_state().lock() {
        st.change_count += 1;
    }
    true
}

#[cfg(test)]
pub(crate) fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasteboard_stores_and_reads_utf8_text() {
        let _guard = test_lock();
        let before = pb_state().lock().ok().map(|s| s.change_count).unwrap_or(0);
        set_text_internal(TYPE_NS_STRING, "hello maccy", false);
        let after = pb_state().lock().ok().map(|s| s.change_count).unwrap_or(0);
        assert!(after > before);
        assert_eq!(
            get_text_internal(TYPE_UTF8_PLAIN).as_deref(),
            Some("hello maccy")
        );
        let _ = nspasteboard_clear(ptr::null_mut(), ptr::null());
        assert_eq!(get_text_internal(TYPE_UTF8_PLAIN), None);
    }
}

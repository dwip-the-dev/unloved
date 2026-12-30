//! CoreServices `FSEvents` (`FSEventStream*`) backed by Linux `inotify`.

use std::ffi::{c_char, c_int, c_void};
use std::ptr;

pub struct FSEventStream {
    inotify_fd: c_int,
    started: bool,
}

pub extern "C" fn fs_event_stream_create(
    _allocator: *const c_void,
    _callback: *const c_void,
    _context: *mut c_void,
    _paths_to_watch: *const c_void,
    _since_when: u64,
    _latency: f64,
    _flags: u32,
) -> *mut FSEventStream {
    // SAFETY: Creates non-blocking Linux inotify fd cleanly.
    let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
    if fd < 0 {
        return ptr::null_mut();
    }
    Box::into_raw(Box::new(FSEventStream {
        inotify_fd: fd,
        started: false,
    }))
}

pub extern "C" fn fs_event_stream_set_dispatch_queue(_stream: *mut FSEventStream, _q: *mut c_void) {
}

/// # Safety
/// `stream` must be a valid pointer returned by `FSEventStreamCreate` or null.
pub unsafe extern "C" fn fs_event_stream_start(stream: *mut FSEventStream) -> u8 {
    if stream.is_null() {
        return 0;
    }
    unsafe { (*stream).started = true };
    1
}

/// # Safety
/// `stream` must be a valid pointer returned by `FSEventStreamCreate` or null.
pub unsafe extern "C" fn fs_event_stream_stop(stream: *mut FSEventStream) {
    if !stream.is_null() {
        unsafe { (*stream).started = false };
    }
}

pub extern "C" fn fs_event_stream_flush_sync(_stream: *mut FSEventStream) {}
pub extern "C" fn fs_event_stream_invalidate(_stream: *mut FSEventStream) {}

/// # Safety
/// `stream` must be a valid pointer returned by `FSEventStreamCreate` or null, and must not be used after release.
pub unsafe extern "C" fn fs_event_stream_release(stream: *mut FSEventStream) {
    if !stream.is_null() {
        // SAFETY: Closes inotify fd and frees `FSEventStream`.
        unsafe {
            if (*stream).inotify_fd >= 0 {
                libc::close((*stream).inotify_fd);
            }
            drop(Box::from_raw(stream));
        }
    }
}

/// # Safety
/// `actual_len` must be writable if non-null.
pub unsafe extern "C" fn uc_key_translate(
    _key_layout: *const c_void,
    _vk_code: u16,
    _key_action: u16,
    _modifier_key_state: u32,
    _keyboard_type: u32,
    _options: u32,
    _dead_key_state: *mut u32,
    _max_len: usize,
    actual_len: *mut usize,
    _unicode_str: *mut u16,
) -> c_int {
    if !actual_len.is_null() {
        unsafe { *actual_len = 0 };
    }
    let _ = ptr::null::<c_char>();
    0
}

#[must_use]
pub fn resolve_fsevents_symbol(normalized: &str) -> Option<usize> {
    let addr: usize = match normalized {
        "FSEventStreamCreate" => fs_event_stream_create as *const () as usize,
        "FSEventStreamSetDispatchQueue" => fs_event_stream_set_dispatch_queue as *const () as usize,
        "FSEventStreamStart" => fs_event_stream_start as *const () as usize,
        "FSEventStreamStop" => fs_event_stream_stop as *const () as usize,
        "FSEventStreamFlushSync" => fs_event_stream_flush_sync as *const () as usize,
        "FSEventStreamInvalidate" => fs_event_stream_invalidate as *const () as usize,
        "FSEventStreamRelease" => fs_event_stream_release as *const () as usize,
        "UCKeyTranslate" => uc_key_translate as *const () as usize,
        _ => return None,
    };
    Some(addr)
}

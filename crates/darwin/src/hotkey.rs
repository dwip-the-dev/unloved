//! Carbon global hotkey compatibility.
//!
//! KeyboardShortcuts (used by Maccy) registers global shortcuts through the
//! Carbon Event Manager. The runtime receives keyboard input from winit, so
//! this module keeps the registered hotkeys and their event handlers and
//! dispatches a matching Carbon `kEventHotKeyPressed` event when the host sees
//! the same key/modifier combination.

#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};

pub type EventHandlerProc = extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EventHotKeyID {
    pub signature: u32,
    pub id: u32,
}

#[repr(C)]
pub struct EventTypeSpec {
    pub event_class: u32,
    pub event_kind: u32,
}

struct HotKey {
    key_code: u32,
    modifiers: u32,
    hot_id: EventHotKeyID,
    enabled: bool,
}

struct Handler {
    proc: EventHandlerProc,
    user_data: usize,
}

struct Registry {
    next_id: usize,
    hotkeys: HashMap<usize, HotKey>,
    handlers: HashMap<usize, Handler>,
}

fn registry() -> &'static Mutex<Registry> {
    static REG: OnceLock<Mutex<Registry>> = OnceLock::new();
    REG.get_or_init(|| {
        Mutex::new(Registry {
            next_id: 1,
            hotkeys: HashMap::new(),
            handlers: HashMap::new(),
        })
    })
}

/// Cocoa NSEvent modifier flags -> Carbon modifier flags.
#[must_use]
pub fn carbon_modifiers(ns_flags: u64) -> u32 {
    let mut out = 0u32;
    if ns_flags & (1 << 17) != 0 {
        out |= 1 << 9; // shiftKey
    }
    if ns_flags & (1 << 18) != 0 {
        out |= 1 << 12; // controlKey
    }
    if ns_flags & (1 << 19) != 0 {
        out |= 1 << 11; // optionKey
    }
    if ns_flags & (1 << 20) != 0 {
        out |= 1 << 8; // cmdKey
    }
    out
}

#[unsafe(no_mangle)]
pub extern "C" fn RegisterEventHotKey(
    key_code: u32,
    modifiers: u32,
    hot_id: EventHotKeyID,
    _target: *mut c_void,
    _options: u32,
    out_ref: *mut *mut c_void,
) -> i32 {
    if out_ref.is_null() {
        return -1;
    }
    let handle = if let Ok(mut reg) = registry().lock() {
        let id = reg.next_id;
        reg.next_id += 1;
        reg.hotkeys.insert(
            id,
            HotKey {
                key_code,
                modifiers,
                hot_id,
                enabled: true,
            },
        );
        id
    } else {
        return -1;
    };
    if std::env::var_os("UNLOVED_TRACE_HOTKEY").is_some() {
        eprintln!(
            "[HOTKEY] registered key={key_code} mods={modifiers:#x} id={:#x}/{}",
            hot_id.signature, hot_id.id
        );
    }
    // SAFETY: Caller provides a valid non-null `out_ref`.
    unsafe { *out_ref = handle as *mut c_void };
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn UnregisterEventHotKey(hot_ref: *mut c_void) -> i32 {
    let handle = hot_ref as usize;
    if handle == 0 {
        return -1;
    }
    if let Ok(mut reg) = registry().lock() {
        if reg.hotkeys.remove(&handle).is_some() {
            return 0;
        }
    }
    -1
}

#[unsafe(no_mangle)]
pub extern "C" fn InstallEventHandler(
    _target: *mut c_void,
    handler: Option<EventHandlerProc>,
    _num_types: usize,
    _types: *const EventTypeSpec,
    user_data: *mut c_void,
    out_ref: *mut *mut c_void,
) -> i32 {
    let Some(proc) = handler else {
        return -1;
    };
    let handle = if let Ok(mut reg) = registry().lock() {
        let id = reg.next_id;
        reg.next_id += 1;
        reg.handlers.insert(
            id,
            Handler {
                proc,
                user_data: user_data as usize,
            },
        );
        id
    } else {
        return -1;
    };
    if !out_ref.is_null() {
        // SAFETY: Caller provides a valid non-null `out_ref`.
        unsafe { *out_ref = handle as *mut c_void };
    }
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn RemoveEventHandler(handler_ref: *mut c_void) -> i32 {
    let handle = handler_ref as usize;
    if handle == 0 {
        return -1;
    }
    if let Ok(mut reg) = registry().lock() {
        let _ = reg.handlers.remove(&handle);
    }
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn GetEventDispatcherTarget() -> *mut c_void {
    // Any stable non-null pointer is sufficient; registrations match by ID.
    1usize as *mut c_void
}

#[unsafe(no_mangle)]
pub extern "C" fn GetApplicationEventTarget() -> *mut c_void {
    GetEventDispatcherTarget()
}

#[unsafe(no_mangle)]
pub extern "C" fn GetEventParameter(
    event: *mut c_void,
    name: u32,
    _desired_type: u32,
    _actual_type: *mut u32,
    size: usize,
    out_size: *mut usize,
    out_buffer: *mut c_void,
) -> i32 {
    if event.is_null() || out_buffer.is_null() {
        return -1;
    }
    // kEventParamDirectObject ('----') carries the EventHotKeyID for hotkeys.
    if name == 0x2D2D_2D2D && size >= std::mem::size_of::<EventHotKeyID>() {
        // SAFETY: Caller provides readable `event` and writable `out_buffer`.
        let id = unsafe { *event.cast::<EventHotKeyID>() };
        unsafe {
            *out_buffer.cast::<EventHotKeyID>() = id;
            if !out_size.is_null() {
                *out_size = std::mem::size_of::<EventHotKeyID>();
            }
        }
        return 0;
    }
    -1
}

/// Dispatch a key press to registered Carbon hotkey handlers.
pub fn dispatch_key(key_code: i32, carbon_mods: u32) {
    if std::env::var_os("UNLOVED_TRACE_HOTKEY").is_some() {
        eprintln!("[HOTKEY] key={key_code} mods={carbon_mods:#x}");
    }
    let hot_id = {
        let Ok(reg) = registry().lock() else {
            return;
        };
        let Some(hk) = reg.hotkeys.values().find(|h| {
            h.enabled
                && h.key_code == key_code as u32
                && h.modifiers & !0x1000 == carbon_mods & !0x1000
        }) else {
            return;
        };
        hk.hot_id
    };
    let handlers: Vec<(EventHandlerProc, usize)> = {
        let Ok(reg) = registry().lock() else {
            return;
        };
        reg.handlers
            .values()
            .map(|h| (h.proc, h.user_data))
            .collect()
    };
    let mut event = hot_id;
    for (proc, user_data) in handlers {
        proc(
            std::ptr::null_mut(),
            (&raw mut event).cast::<c_void>(),
            user_data as *mut c_void,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static LAST_ID: AtomicU32 = AtomicU32::new(0);

    extern "C" fn on_hotkey(_next: *mut c_void, event: *mut c_void, _user: *mut c_void) -> i32 {
        let mut out = EventHotKeyID::default();
        let mut sz = 0usize;
        let rc = GetEventParameter(
            event,
            0x2D2D_2D2D,
            0,
            std::ptr::null_mut(),
            std::mem::size_of::<EventHotKeyID>(),
            &raw mut sz,
            (&raw mut out).cast(),
        );
        if rc == 0 {
            LAST_ID.store(out.id, Ordering::Relaxed);
        }
        rc
    }

    #[test]
    fn register_dispatch_and_unregister_hotkey() {
        let mut h_ref: *mut c_void = std::ptr::null_mut();
        let mut k_ref: *mut c_void = std::ptr::null_mut();
        assert_eq!(
            InstallEventHandler(
                GetEventDispatcherTarget(),
                Some(on_hotkey),
                0,
                std::ptr::null(),
                std::ptr::null_mut(),
                &raw mut h_ref,
            ),
            0
        );
        let id = EventHotKeyID {
            signature: 0x4D41_4359,
            id: 77,
        };
        assert_eq!(
            RegisterEventHotKey(
                8,
                carbon_modifiers((1 << 20) | (1 << 17)),
                id,
                GetEventDispatcherTarget(),
                0,
                &raw mut k_ref,
            ),
            0
        );
        dispatch_key(8, carbon_modifiers((1 << 20) | (1 << 17)));
        assert_eq!(LAST_ID.load(Ordering::Relaxed), 77);
        assert_eq!(UnregisterEventHotKey(k_ref), 0);
        assert_eq!(UnregisterEventHotKey(k_ref), -1);
        assert_eq!(RemoveEventHandler(h_ref), 0);
    }
}

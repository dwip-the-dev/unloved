//! Mach-O Thread-Local Variable (`__DATA,__thread_vars` / `_tlv_get_addr`) runtime.

use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

/// Mach-O `TLVDescriptor` layout in `__DATA,__thread_vars` (24 bytes on 64-bit).
#[repr(C)]
pub struct TlvDescriptor {
    pub thunk: usize,
    pub key: usize,
    pub offset: usize,
}

#[derive(Clone)]
struct TlvTemplate {
    init_data: Vec<u8>,
    total_size: usize,
}

static NEXT_TLV_KEY: AtomicUsize = AtomicUsize::new(1);

fn templates() -> &'static Mutex<HashMap<usize, TlvTemplate>> {
    static MAP: OnceLock<Mutex<HashMap<usize, TlvTemplate>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

thread_local! {
    static THREAD_BLOCKS: std::cell::RefCell<HashMap<usize, *mut u8>> =
        std::cell::RefCell::new(HashMap::new());
}

/// Registers an image's `__thread_data` + `__thread_bss` template, returning a unique TLV key.
pub fn register_tlv_template(init_data: Vec<u8>, total_size: usize) -> usize {
    let key = NEXT_TLV_KEY.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut guard) = templates().lock() {
        guard.insert(
            key,
            TlvTemplate {
                init_data,
                total_size: total_size.max(1),
            },
        );
    }
    key
}

/// Mach-O `_tlv_get_addr(TLVDescriptor *desc)` (`rdi = desc`).
///
/// # Safety
/// `desc` must be a valid pointer to an initialized [`TlvDescriptor`].
pub unsafe extern "C" fn darwin_tlv_get_addr(desc: *const TlvDescriptor) -> *mut c_void {
    if desc.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Caller passes valid pointer to `__DATA,__thread_vars` descriptor.
    let (key, offset) = unsafe { ((*desc).key, (*desc).offset) };

    let block_ptr = THREAD_BLOCKS.with(|cell| {
        let mut map = cell.borrow_mut();
        if let Some(&ptr) = map.get(&key) {
            return ptr;
        }
        let tmpl = templates()
            .lock()
            .ok()
            .and_then(|g| g.get(&key).cloned())
            .unwrap_or(TlvTemplate {
                init_data: Vec::new(),
                total_size: 4096,
            });
        // SAFETY: Allocates zero-initialized per-thread TLV storage via `calloc`.
        let mem = unsafe { libc::calloc(1, tmpl.total_size) }.cast::<u8>();
        if !mem.is_null() && !tmpl.init_data.is_empty() {
            let copy_len = tmpl.init_data.len().min(tmpl.total_size);
            // SAFETY: `mem` is valid for `tmpl.total_size` bytes.
            unsafe {
                ptr::copy_nonoverlapping(tmpl.init_data.as_ptr(), mem, copy_len);
            }
        }
        map.insert(key, mem);
        mem
    });

    if block_ptr.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: `offset` lies within the image's TLV block.
    unsafe { block_ptr.add(offset).cast() }
}

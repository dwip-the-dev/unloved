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
/// Preserves all caller-saved registers except `%rax` (`rcx`, `rdx`, `rsi`, `rdi`,
/// `r8..r11`, `xmm0..xmm7`, and `rflags`) per Apple's x86_64 TLV ABI.
///
/// # Safety
/// `desc` must be a valid pointer to an initialized [`TlvDescriptor`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn unloved_tlv_get_addr_inner(desc: *const TlvDescriptor) -> *mut c_void {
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

#[cfg(target_arch = "x86_64")]
core::arch::global_asm!(
    r#"
    .globl darwin_tlv_get_addr
    .type darwin_tlv_get_addr, @function
darwin_tlv_get_addr:
    pushfq
    # On entry, rsp % 16 == 8. pushfq makes rsp % 16 == 0.
    # Subtract 208 (multiple of 16) so rsp stays 16-byte aligned for the call.
    sub rsp, 208
    mov [rsp + 0], rdi
    mov [rsp + 8], rsi
    mov [rsp + 16], rdx
    mov [rsp + 24], rcx
    mov [rsp + 32], r8
    mov [rsp + 40], r9
    mov [rsp + 48], r10
    mov [rsp + 56], r11
    movaps [rsp + 64], xmm0
    movaps [rsp + 80], xmm1
    movaps [rsp + 96], xmm2
    movaps [rsp + 112], xmm3
    movaps [rsp + 128], xmm4
    movaps [rsp + 144], xmm5
    movaps [rsp + 160], xmm6
    movaps [rsp + 176], xmm7

    call unloved_tlv_get_addr_inner

    movaps xmm7, [rsp + 176]
    movaps xmm6, [rsp + 160]
    movaps xmm5, [rsp + 144]
    movaps xmm4, [rsp + 128]
    movaps xmm3, [rsp + 112]
    movaps xmm2, [rsp + 96]
    movaps xmm1, [rsp + 80]
    movaps xmm0, [rsp + 64]
    mov r11, [rsp + 56]
    mov r10, [rsp + 48]
    mov r9, [rsp + 40]
    mov r8, [rsp + 32]
    mov rcx, [rsp + 24]
    mov rdx, [rsp + 16]
    mov rsi, [rsp + 8]
    mov rdi, [rsp + 0]
    add rsp, 208
    popfq
    ret
"#
);

#[cfg(target_arch = "x86_64")]
unsafe extern "C" {
    pub fn darwin_tlv_get_addr(desc: *const TlvDescriptor) -> *mut c_void;
}

#[cfg(not(target_arch = "x86_64"))]
pub unsafe extern "C" fn darwin_tlv_get_addr(desc: *const TlvDescriptor) -> *mut c_void {
    unsafe { unloved_tlv_get_addr_inner(desc) }
}

//! On-demand diagnostic lazy-binding trap stubs (`dyld` lazy pointers).
//!
//! When an executable or dylib declares an unresolved symbol in `lazy_bind_off`
//! (e.g. a feature framework never invoked at launch), binding its GOT slot to
//! a per-symbol diagnostic trap lets the process start normally while ensuring
//! that any actual call to the unimplemented symbol reports the exact library
//! and symbol name and exits non-zero cleanly (never faking success).

use std::collections::HashMap;
use std::ffi::{c_void, CString};
use std::ptr;
use std::sync::{Mutex, OnceLock};

struct LazyTrapMeta {
    library: CString,
    symbol: CString,
}

struct TrapPool {
    cache: HashMap<(String, String), usize>,
    slabs: Vec<*mut u8>,
    cur_slab: *mut u8,
    cur_off: usize,
    slab_len: usize,
    // Boxed individually so pushing new trap entries preserves raw `meta_ptr` stability.
    #[allow(clippy::vec_box)]
    metas: Vec<Box<LazyTrapMeta>>,
}

// SAFETY: Access is serialized through the global `TRAP_POOL` mutex; emitted
// stubs and leaked `LazyTrapMeta` structs live for the duration of the process.
unsafe impl Send for TrapPool {}

static TRAP_POOL: OnceLock<Mutex<TrapPool>> = OnceLock::new();

fn trap_pool() -> &'static Mutex<TrapPool> {
    TRAP_POOL.get_or_init(|| {
        Mutex::new(TrapPool {
            cache: HashMap::new(),
            slabs: Vec::new(),
            cur_slab: ptr::null_mut(),
            cur_off: 0,
            slab_len: 0,
            metas: Vec::new(),
        })
    })
}

extern "C" fn unloved_lazy_symbol_trap(meta_ptr: *const LazyTrapMeta) -> ! {
    let (sym, lib) = if meta_ptr.is_null() {
        ("<unknown>", "<unknown>")
    } else {
        // SAFETY: `meta_ptr` points to an immutable `LazyTrapMeta` owned by `TRAP_POOL`.
        let m = unsafe { &*meta_ptr };
        (
            m.symbol.to_str().unwrap_or("<non-utf8>"),
            m.library.to_str().unwrap_or("<non-utf8>"),
        )
    };
    tracing::error!("[UNIMPLEMENTED] Guest invoked missing lazy symbol '{sym}' from '{lib}'");
    eprintln!("unloved: fatal call to unimplemented symbol '{sym}' (required from '{lib}')");
    std::process::exit(127);
}

/// Allocates (or returns cached) a callable `x86_64` diagnostic trap stub for an
/// unresolved `lazy_bind` GOT slot.
pub fn allocate_lazy_missing_stub(library: &str, symbol: &str) -> usize {
    let mut pool = trap_pool().lock().unwrap();
    let key = (library.to_string(), symbol.to_string());
    if let Some(&addr) = pool.cache.get(&key) {
        return addr;
    }

    let meta = Box::new(LazyTrapMeta {
        library: CString::new(library).unwrap_or_else(|_| CString::new("<lib>").unwrap()),
        symbol: CString::new(symbol).unwrap_or_else(|_| CString::new("<sym>").unwrap()),
    });
    let meta_addr = (&*meta as *const LazyTrapMeta) as usize;
    pool.metas.push(meta);

    #[cfg(target_arch = "x86_64")]
    let stub_addr = {
        const STUB_LEN: usize = 24;
        if pool.cur_slab.is_null() || pool.cur_off + STUB_LEN > pool.slab_len {
            let page_sz = 65536usize;
            // SAFETY: Allocates private anonymous page for diagnostic jump stubs.
            let mapped = unsafe {
                libc::mmap(
                    ptr::null_mut(),
                    page_sz,
                    libc::PROT_READ | libc::PROT_WRITE | libc::PROT_EXEC,
                    libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
                    -1,
                    0,
                )
            };
            assert_ne!(mapped, libc::MAP_FAILED, "failed to mmap lazy trap slab");
            let ptr_u8 = mapped.cast::<u8>();
            pool.slabs.push(ptr_u8);
            pool.cur_slab = ptr_u8;
            pool.cur_off = 0;
            pool.slab_len = page_sz;
        }
        // SAFETY: `cur_off + STUB_LEN <= slab_len` inside newly mapped RWX page.
        let dst = unsafe { pool.cur_slab.add(pool.cur_off) };
        let trap_fn = unloved_lazy_symbol_trap as *const () as usize;

        let mut code = [0xccu8; STUB_LEN];
        // movabs rdi, meta_addr
        code[0] = 0x48;
        code[1] = 0xbf;
        code[2..10].copy_from_slice(&(meta_addr as u64).to_le_bytes());
        // movabs rax, trap_fn
        code[10] = 0x48;
        code[11] = 0xb8;
        code[12..20].copy_from_slice(&(trap_fn as u64).to_le_bytes());
        // jmp rax
        code[20] = 0xff;
        code[21] = 0xe0;

        // SAFETY: Copies 24 instruction bytes into private slab before execution.
        unsafe { ptr::copy_nonoverlapping(code.as_ptr(), dst, STUB_LEN) };
        pool.cur_off += STUB_LEN;
        let _keep: *const c_void = dst.cast();
        dst as usize
    };

    #[cfg(not(target_arch = "x86_64"))]
    let stub_addr = {
        let _ = meta_addr;
        unloved_lazy_symbol_trap as *const () as usize
    };

    pool.cache.insert(key, stub_addr);
    stub_addr
}

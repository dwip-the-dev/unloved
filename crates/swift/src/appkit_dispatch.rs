//! `libswiftAppKit` (`NSEvent.SpecialKey`, `NSSound.beep`) and `libswiftDispatch`
//! (`DispatchTime`, `DispatchWorkItem`, `asyncAfter`, `DispatchSource` vnode) overlays.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::abi::swift_alloc_object;
use crate::overlays::{swift_string_builtin_literal, SwiftString};

// ---------------------------------------------------------------------------
// AppKit `NSEvent.SpecialKey` (`...vgZ` static getter functions returning Unicode scalar)
// ---------------------------------------------------------------------------

macro_rules! special_key_getter {
    ($name:ident, $val:expr) => {
        extern "C" fn $name() -> u32 {
            $val
        }
    };
}

special_key_getter!(sk_tab, 0x0009);
special_key_getter!(sk_backspace, 0x0008);
special_key_getter!(sk_delete, 0x007F);
special_key_getter!(sk_delete_forward, 0xF728);
special_key_getter!(sk_f1, 0xF704);
special_key_getter!(sk_f2, 0xF705);
special_key_getter!(sk_f3, 0xF706);
special_key_getter!(sk_f4, 0xF707);
special_key_getter!(sk_f5, 0xF708);
special_key_getter!(sk_f6, 0xF709);
special_key_getter!(sk_f7, 0xF70A);
special_key_getter!(sk_f8, 0xF70B);
special_key_getter!(sk_f9, 0xF70C);
special_key_getter!(sk_f10, 0xF70D);
special_key_getter!(sk_f11, 0xF70E);
special_key_getter!(sk_f12, 0xF70F);
special_key_getter!(sk_f13, 0xF710);
special_key_getter!(sk_f14, 0xF711);
special_key_getter!(sk_f15, 0xF712);
special_key_getter!(sk_f16, 0xF713);
special_key_getter!(sk_f17, 0xF714);
special_key_getter!(sk_f18, 0xF715);
special_key_getter!(sk_f19, 0xF716);
special_key_getter!(sk_f20, 0xF717);
special_key_getter!(sk_f21, 0xF718);
special_key_getter!(sk_f22, 0xF719);
special_key_getter!(sk_f23, 0xF71A);
special_key_getter!(sk_f24, 0xF71B);
special_key_getter!(sk_f25, 0xF71C);
special_key_getter!(sk_f26, 0xF71D);
special_key_getter!(sk_f27, 0xF71E);
special_key_getter!(sk_f28, 0xF71F);
special_key_getter!(sk_f29, 0xF720);
special_key_getter!(sk_f30, 0xF721);
special_key_getter!(sk_f31, 0xF722);
special_key_getter!(sk_f32, 0xF723);
special_key_getter!(sk_f33, 0xF724);
special_key_getter!(sk_f34, 0xF725);
special_key_getter!(sk_f35, 0xF726);

const F_KEY_GETTERS: [extern "C" fn() -> u32; 35] = [
    sk_f1, sk_f2, sk_f3, sk_f4, sk_f5, sk_f6, sk_f7, sk_f8, sk_f9, sk_f10, sk_f11, sk_f12, sk_f13,
    sk_f14, sk_f15, sk_f16, sk_f17, sk_f18, sk_f19, sk_f20, sk_f21, sk_f22, sk_f23, sk_f24, sk_f25,
    sk_f26, sk_f27, sk_f28, sk_f29, sk_f30, sk_f31, sk_f32, sk_f33, sk_f34, sk_f35,
];

fn lookup_special_key(sym: &str) -> Option<usize> {
    match sym {
        "$sSo7NSEventC6AppKitE10SpecialKeyV3tabAEvgZ" => Some(sk_tab as *const () as usize),
        "$sSo7NSEventC6AppKitE10SpecialKeyV9backspaceAEvgZ" => {
            Some(sk_backspace as *const () as usize)
        }
        "$sSo7NSEventC6AppKitE10SpecialKeyV6deleteAEvgZ" => Some(sk_delete as *const () as usize),
        "$sSo7NSEventC6AppKitE10SpecialKeyV13deleteForwardAEvgZ" => {
            Some(sk_delete_forward as *const () as usize)
        }
        _ => {
            let rest = sym
                .strip_prefix("$sSo7NSEventC6AppKitE10SpecialKeyV")?
                .strip_suffix("AEvgZ")?;
            let digits = rest
                .strip_prefix("2f")
                .or_else(|| rest.strip_prefix("3f"))?;
            let idx: usize = digits.parse().ok()?;
            if (1..=35).contains(&idx) {
                Some(F_KEY_GETTERS[idx - 1] as *const () as usize)
            } else {
                None
            }
        }
    }
}

extern "C" fn nsevent_special_key(_self_ev: *const c_void) -> SwiftString {
    swift_string_builtin_literal(std::ptr::null(), 0, true)
}

extern "C" fn nssound_beep() {
    let _ = std::io::Write::write_all(&mut std::io::stderr(), b"\x07");
}

// ---------------------------------------------------------------------------
// `libswiftDispatch` (`DispatchTime`, `DispatchWorkItem`, `DispatchSource`)
// ---------------------------------------------------------------------------

fn monotonic_nanos() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    let base = *START.get_or_init(Instant::now);
    base.elapsed().as_nanos().min(u64::MAX as u128) as u64
}

extern "C" fn dispatch_time_now() -> u64 {
    monotonic_nanos()
}

extern "C" fn dispatch_time_add_seconds(base_ns: u64, delta_secs: f64) -> u64 {
    if !delta_secs.is_finite() || delta_secs <= 0.0 {
        return base_ns;
    }
    let delta_ns = (delta_secs * 1_000_000_000.0).min(u64::MAX as f64) as u64;
    base_ns.saturating_add(delta_ns)
}

const DISPATCH_QUEUE_ATTR_CONCURRENT: u64 = 0x2;
const DISPATCH_VNODE_DELETE: u64 = 0x1;
const DISPATCH_VNODE_WRITE: u64 = 0x2;

extern "C" fn dispatch_attr_concurrent_getter() -> u64 {
    DISPATCH_QUEUE_ATTR_CONCURRENT
}
extern "C" fn dispatch_vnode_delete_getter() -> u64 {
    DISPATCH_VNODE_DELETE
}
extern "C" fn dispatch_vnode_write_getter() -> u64 {
    DISPATCH_VNODE_WRITE
}

static NEXT_WORK_ITEM_ID: AtomicU64 = AtomicU64::new(1);

#[repr(C)]
struct WorkItemBox {
    header_isa: usize,
    header_rc: usize,
    id: u64,
    cancelled: AtomicBool,
    block_fn: Option<extern "C" fn(*mut c_void)>,
    block_ctx: *mut c_void,
}

unsafe impl Send for WorkItemBox {}
unsafe impl Sync for WorkItemBox {}

fn work_item_registry(
) -> &'static std::sync::Mutex<std::collections::HashMap<usize, Arc<AtomicBool>>> {
    static REG: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<usize, Arc<AtomicBool>>>,
    > = std::sync::OnceLock::new();
    REG.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

extern "C" fn dispatch_work_item_init(
    _flags: usize,
    block_fn: usize,
    block_ctx: *mut c_void,
) -> *mut c_void {
    let md = crate::resolve_swift_symbol("_$sSiN").unwrap_or(0) as *const c_void;
    let obj = swift_alloc_object(md, std::mem::size_of::<WorkItemBox>(), 7);
    if !obj.is_null() {
        let id = NEXT_WORK_ITEM_ID.fetch_add(1, Ordering::Relaxed);
        let cancelled = Arc::new(AtomicBool::new(false));
        let ptr = obj.cast::<WorkItemBox>();
        // SAFETY: freshly allocated buffer large enough for `WorkItemBox`.
        unsafe {
            (*ptr).id = id;
            (*ptr).cancelled = AtomicBool::new(false);
            (*ptr).block_fn = if block_fn != 0 {
                Some(std::mem::transmute::<usize, extern "C" fn(*mut c_void)>(
                    block_fn,
                ))
            } else {
                None
            };
            (*ptr).block_ctx = block_ctx;
        }
        if let Ok(mut reg) = work_item_registry().lock() {
            reg.insert(obj as usize, cancelled);
        }
    }
    obj
}

extern "C" fn dispatch_work_item_cancel(item: *mut c_void) {
    if item.is_null() {
        return;
    }
    if let Ok(reg) = work_item_registry().lock() {
        if let Some(flag) = reg.get(&(item as usize)) {
            flag.store(true, Ordering::Release);
        }
    }
    // SAFETY: `item` points to a `WorkItemBox` allocated by `dispatch_work_item_init`.
    unsafe {
        (*item.cast::<WorkItemBox>())
            .cancelled
            .store(true, Ordering::Release);
    }
}

extern "C" fn dispatch_queue_async_after(deadline_ns: u64, item: *mut c_void) {
    if item.is_null() {
        return;
    }
    let now = monotonic_nanos();
    let wait_ns = deadline_ns.saturating_sub(now);
    let item_addr = item as usize;
    let cancelled = work_item_registry()
        .lock()
        .ok()
        .and_then(|reg| reg.get(&item_addr).cloned());
    // SAFETY: read block pointer before spawning timer thread.
    let (block_fn, block_ctx_addr) = unsafe {
        let b = &*item.cast::<WorkItemBox>();
        (b.block_fn, b.block_ctx as usize)
    };
    std::thread::spawn(move || {
        if wait_ns > 0 {
            std::thread::sleep(Duration::from_nanos(wait_ns));
        }
        if cancelled
            .as_ref()
            .is_some_and(|f| f.load(Ordering::Acquire))
        {
            return;
        }
        if let Some(f) = block_fn {
            f(block_ctx_addr as *mut c_void);
        }
    });
}

extern "C" fn dispatch_source_make_vnode(
    fd: i32,
    event_mask: u64,
    queue: *mut c_void,
) -> *mut c_void {
    let _ = (fd, event_mask, queue);
    let md = crate::resolve_swift_symbol("_$sSiN").unwrap_or(0) as *const c_void;
    swift_alloc_object(md, 48, 7)
}

extern "C" fn dispatch_source_noop() {}

extern "C" fn dispatch_source_vnode_data(_src: *const c_void) -> u64 {
    0
}

/// Resolves `libswiftAppKit` and `libswiftDispatch` symbols.
#[must_use]
pub fn resolve_appkit_dispatch_symbol(sym: &str) -> Option<usize> {
    if let Some(addr) = lookup_special_key(sym) {
        return Some(addr);
    }
    let addr = match sym {
        // AppKit overlay
        "$sSo7NSEventC6AppKitE10specialKeyAbCE07SpecialE0VSgvg" => {
            nsevent_special_key as *const () as usize
        }
        "$sSo7NSSoundC6AppKitE4beepyyFZ" => nssound_beep as *const () as usize,

        // Dispatch overlay
        "$s8Dispatch0A4TimeV3nowACyFZ" => dispatch_time_now as *const () as usize,
        "$s8Dispatch1poiyAA0A4TimeVAD_SdtF" => dispatch_time_add_seconds as *const () as usize,
        "$s8Dispatch0A8WorkItemC5flags5blockAcA0abC5FlagsV_yyXBtcfc" => {
            dispatch_work_item_init as *const () as usize
        }
        "$s8Dispatch0A8WorkItemC6cancelyyFTj" => dispatch_work_item_cancel as *const () as usize,
        "$sSo17OS_dispatch_queueC8DispatchE10AttributesV10concurrentAEvgZ" => {
            dispatch_attr_concurrent_getter as *const () as usize
        }
        "$sSo17OS_dispatch_queueC8DispatchE10asyncAfter8deadline7executeyAC0D4TimeV_AC0D8WorkItemCtF" => {
            dispatch_queue_async_after as *const () as usize
        }
        "$sSo18OS_dispatch_sourceC8DispatchE15FileSystemEventV5writeAEvgZ" => {
            dispatch_vnode_write_getter as *const () as usize
        }
        "$sSo18OS_dispatch_sourceC8DispatchE15FileSystemEventV6deleteAEvgZ" => {
            dispatch_vnode_delete_getter as *const () as usize
        }
        "$sSo18OS_dispatch_sourceC8DispatchE26makeFileSystemObjectSource14fileDescriptor9eventMask5queueSo0a1_b1_C6_vnode_ps5Int32V_AbCE0fG5EventVSo0a1_b1_N0CSgtFZ" => {
            dispatch_source_make_vnode as *const () as usize
        }
        "$sSo18OS_dispatch_sourceP8DispatchE15setEventHandler3qos5flags7handleryAC0D3QoSV_AC0D13WorkItemFlagsVyyXBSgtF"
        | "$sSo18OS_dispatch_sourceP8DispatchE16setCancelHandler3qos5flags7handleryAC0D3QoSV_AC0D13WorkItemFlagsVyyXBSgtF"
        | "$sSo18OS_dispatch_sourceP8DispatchE6cancelyyF"
        | "$sSo18OS_dispatch_sourceP8DispatchE6resumeyyF" => dispatch_source_noop as *const () as usize,
        "$sSo24OS_dispatch_source_vnodeP8DispatchE4dataSo0a1_b1_C0CACE15FileSystemEventVvg" => {
            dispatch_source_vnode_data as *const () as usize
        }
        _ => return None,
    };
    Some(addr)
}

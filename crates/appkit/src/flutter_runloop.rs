//! Bridge for Flutter's Swift `FlutterRunLoop`.
//!
//! The macOS embedder implements its platform task runner in Swift
//! (`InternalFlutterSwift.FlutterRunLoop`).  It stores pending tasks in a
//! Swift `Array` and drains them from a `CFRunLoopSource` callback.  Swift
//! runtime support for arrays is still being built out in `unloved-swift`, so
//! this module installs host-side implementations for that class' methods:
//! tasks are queued here and executed on the main thread from the AppKit
//! frame pump instead.
//!
//! Only used when the guest actually links `FlutterMacOS.framework`; the
//! override is installed after dynamic linking and is a no-op otherwise.

use std::collections::VecDeque;
use std::ffi::c_void;
use std::ptr;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use unloved_objc::{
    class_add_method, objc_alloc_instance, objc_get_class, register_native_class,
    sel_register_name, Id, ObjcObject, Sel,
};

const FLUTTER_RUN_LOOP_CLASS_CSTR: &std::ffi::CStr = c"_TtC20InternalFlutterSwift14FlutterRunLoop";

#[repr(C)]
struct VoidBlock {
    isa: *mut c_void,
    flags: i32,
    reserved: i32,
    invoke: Option<unsafe extern "C" fn(*mut c_void)>,
}

struct Task {
    block: usize,
    fire_at: Instant,
}

fn queue() -> &'static Mutex<VecDeque<Task>> {
    static QUEUE: OnceLock<Mutex<VecDeque<Task>>> = OnceLock::new();
    QUEUE.get_or_init(|| Mutex::new(VecDeque::new()))
}

fn enqueue(block: Id, delay_secs: f64) {
    if block.is_null() {
        return;
    }
    // SAFETY: `block` is a live Objective-C block handed to us by the guest.
    let copied =
        unsafe { unloved_darwin::dispatch::darwin_block_copy(block.cast::<c_void>()) } as usize;
    if copied == 0 {
        return;
    }
    let delay = if delay_secs.is_finite() && delay_secs > 0.0 {
        Duration::from_secs_f64(delay_secs.min(3600.0))
    } else {
        Duration::ZERO
    };
    let task = Task {
        block: copied,
        fire_at: Instant::now() + delay,
    };
    let mut q = queue().lock().unwrap();
    // Always order by deadline so delayed tasks at the front never starve immediate tasks.
    let pos = q
        .iter()
        .position(|t| t.fire_at > task.fire_at)
        .unwrap_or(q.len());
    q.insert(pos, task);
}

/// Runs due tasks on the calling thread (the main thread).
///
/// Caps work per call so self-rescheduling tasks yield back to the window
/// event loop, `pump_main_runloop()`, and frame presentation.
/// Returns how many task blocks were executed.
pub fn flush_pending_tasks() -> usize {
    let now = Instant::now();
    let mut ran = 0usize;
    const MAX_TASKS_PER_FLUSH: usize = 64;
    while ran < MAX_TASKS_PER_FLUSH {
        let next = {
            let mut q = queue().lock().unwrap();
            match q.front() {
                Some(t) if t.fire_at <= now => q.pop_front(),
                _ => None,
            }
        };
        let Some(task) = next else {
            break;
        };
        // SAFETY: `task.block` was produced by `darwin_block_copy`.
        let blk = unsafe { &*(task.block as *const VoidBlock) };
        if let Some(invoke) = blk.invoke {
            unsafe { invoke(task.block as *mut c_void) };
        }
        unsafe { unloved_darwin::dispatch::darwin_block_release(task.block as *mut c_void) };
        ran += 1;
    }
    ran
}

/// True when a delayed task exists (used to arm the frame loop timer).
#[must_use]
pub fn has_pending_tasks() -> bool {
    !queue().lock().unwrap().is_empty()
}

// ---- host implementations ----

extern "C" fn run_loop_token(_cls: Id, _cmd: Sel) -> Id {
    static TOKEN: Mutex<usize> = Mutex::new(0);
    let mut guard = TOKEN.lock().unwrap();
    if *guard == 0 {
        let cls = unsafe { objc_get_class(c"UnlovedFlutterRunLoop".as_ptr()) };
        *guard = objc_alloc_instance(cls) as usize;
    }
    *guard as Id
}

extern "C" fn run_loop_ensure_initialized(_cls: Id, _cmd: Sel) {}

extern "C" fn run_loop_perform_block(this: Id, _cmd: Sel, block: Id) {
    let _ = this;
    enqueue(block, 0.0);
}

extern "C" fn run_loop_perform_after_delay(this: Id, _cmd: Sel, delay: f64, block: Id) {
    let _ = this;
    enqueue(block, delay);
}

extern "C" fn run_loop_poll_once(this: Id, _cmd: Sel) {
    let _ = this;
    let _ = flush_pending_tasks();
}

/// Installs host implementations for Flutter's Swift run loop when present.
///
/// Called once after dynamic linking so the guest class is already realized.
pub fn install_flutter_runloop_overrides() {
    let cls = unsafe { objc_get_class(FLUTTER_RUN_LOOP_CLASS_CSTR.as_ptr()) };
    if cls.is_null() {
        return;
    }
    let add = |name: &str, imp: usize| {
        let cstr = std::ffi::CString::new(name).unwrap();
        let sel = sel_register_name(cstr.as_ptr());
        // SAFETY: `cls` is a live class, `imp` is a valid extern "C" function.
        class_add_method(cls, sel, imp, ptr::null());
    };
    add(
        "performBlock:",
        run_loop_perform_block as *const () as usize,
    );
    add(
        "performAfterDelay:block:",
        run_loop_perform_after_delay as *const () as usize,
    );
    add(
        "pollFlutterMessagesOnce",
        run_loop_poll_once as *const () as usize,
    );

    // Only override `mainRunLoop` if we want to redirect ObjC callers; leave
    // `ensureMainLoopInitialized` intact so Flutter's internal Swift global
    // `_mainRunLoop` is initialized for direct Swift callers on the raster thread.
    let _ = run_loop_ensure_initialized;
    let meta = unsafe { unloved_objc::objc_get_meta_class(FLUTTER_RUN_LOOP_CLASS_CSTR.as_ptr()) };
    if !meta.is_null() {
        let add_meta = |name: &str, imp: usize| {
            let cstr = std::ffi::CString::new(name).unwrap();
            let sel = sel_register_name(cstr.as_ptr());
            // SAFETY: `meta` is a live metaclass.
            class_add_method(meta, sel, imp, ptr::null());
        };
        add_meta("mainRunLoop", run_loop_token as *const () as usize);
    }

    let _ = register_native_class(
        "UnlovedFlutterRunLoop",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
            (
                "performBlock:",
                run_loop_perform_block as *const () as usize,
            ),
            (
                "performAfterDelay:block:",
                run_loop_perform_after_delay as *const () as usize,
            ),
            (
                "pollFlutterMessagesOnce",
                run_loop_poll_once as *const () as usize,
            ),
        ],
        &[],
    );
    tracing::info!("Installed host bridge for Flutter's Swift FlutterRunLoop");
}

/// Returns whether the main-thread task queue has nothing pending.
#[must_use]
pub fn queue_is_empty() -> bool {
    queue().lock().map(|q| q.is_empty()).unwrap_or(true)
}

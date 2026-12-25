//! Block-based `NSRunLoop` / `NSTimer` support required by Flutter's
//! `FlutterVSyncWaiter`, `FlutterSurfaceManager` and `FlutterDisplayLink`.
//!
//! Blocks queued with `-[NSRunLoop performBlock:]` and `NSTimer` instances
//! created with `timerWithTimeInterval:repeats:block:` are pumped from the
//! main thread each frame via [`pump_objc_runloop`].

use std::collections::VecDeque;
use std::ffi::c_void;
use std::ptr;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::{objc_alloc_instance, register_native_class, Id, ObjcObject, Sel};

#[repr(C)]
struct VoidBlock {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: Option<unsafe extern "C" fn(*mut c_void)>,
}

#[repr(C)]
struct TimerBlock {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: Option<unsafe extern "C" fn(*mut c_void, Id)>,
}

struct TimerState {
    interval: f64,
    repeats: bool,
    block: usize,
    fire_at: Instant,
    valid: bool,
}

struct RunLoopState {
    blocks: VecDeque<usize>,
    timers: Vec<usize>,
}

static RUNLOOPS: OnceLock<Mutex<std::collections::HashMap<usize, RunLoopState>>> = OnceLock::new();
static TIMERS: OnceLock<Mutex<std::collections::HashMap<usize, TimerState>>> = OnceLock::new();

fn runloops() -> &'static Mutex<std::collections::HashMap<usize, RunLoopState>> {
    RUNLOOPS.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}
fn timers() -> &'static Mutex<std::collections::HashMap<usize, TimerState>> {
    TIMERS.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

fn invoke_void_block(block: usize) {
    if block == 0 {
        return;
    }
    // SAFETY: `block` is a valid ObjC Block with a `void (^)(void)` signature.
    unsafe {
        if let Some(invoke) = (*(block as *const VoidBlock)).invoke {
            invoke(block as *mut c_void);
        }
    }
}

fn invoke_timer_block(block: usize, timer: Id) {
    if block == 0 {
        return;
    }
    // SAFETY: `block` is a valid ObjC Block with a `void (^)(NSTimer*)` signature.
    unsafe {
        if let Some(invoke) = (*(block as *const TimerBlock)).invoke {
            invoke(block as *mut c_void, timer);
        }
    }
}

extern "C" fn nsrunloop_current(_cls: Id, _cmd: Sel) -> Id {
    static CURRENT: OnceLock<usize> = OnceLock::new();
    *CURRENT.get_or_init(|| {
        let cls = unsafe { crate::objc_get_class(c"NSRunLoop".as_ptr()) };
        let obj = objc_alloc_instance(cls) as usize;
        runloops().lock().unwrap().insert(
            obj,
            RunLoopState {
                blocks: VecDeque::new(),
                timers: Vec::new(),
            },
        );
        obj
    }) as Id
}

extern "C" fn nsrunloop_main(_cls: Id, _cmd: Sel) -> Id {
    nsrunloop_current(ptr::null_mut(), ptr::null())
}

extern "C" fn nsrunloop_perform_block(this: Id, _cmd: Sel, block: *mut c_void) {
    if block.is_null() {
        return;
    }
    let copied = crate::runtime::copy_if_block(block.cast()).unwrap_or(block.cast());
    // Execute on the next run-loop pump with a heap-copied block so stack frames can return safely.
    runloops()
        .lock()
        .unwrap()
        .entry(this as usize)
        .or_insert_with(|| RunLoopState {
            blocks: VecDeque::new(),
            timers: Vec::new(),
        })
        .blocks
        .push_back(copied as usize);
}

extern "C" fn nsrunloop_add_timer(this: Id, _cmd: Sel, timer: Id, _mode: Id) {
    if timer.is_null() {
        return;
    }
    runloops()
        .lock()
        .unwrap()
        .entry(this as usize)
        .or_insert_with(|| RunLoopState {
            blocks: VecDeque::new(),
            timers: Vec::new(),
        })
        .timers
        .push(timer as usize);
}

extern "C" fn nstimer_timer_with_interval(
    cls: Id,
    _cmd: Sel,
    interval: f64,
    repeats: bool,
    block: *mut c_void,
) -> Id {
    let copied = if block.is_null() {
        ptr::null_mut()
    } else {
        crate::runtime::copy_if_block(block.cast()).unwrap_or(block.cast())
    };
    let timer = objc_alloc_instance(cls.cast());
    timers().lock().unwrap().insert(
        timer as usize,
        TimerState {
            interval: interval.max(0.0),
            repeats,
            block: copied as usize,
            fire_at: Instant::now() + Duration::from_secs_f64(interval.max(0.0)),
            valid: true,
        },
    );
    timer
}

extern "C" fn nstimer_scheduled_timer_with_interval(
    cls: Id,
    cmd: Sel,
    interval: f64,
    repeats: bool,
    block: *mut c_void,
) -> Id {
    let timer = nstimer_timer_with_interval(cls, cmd, interval, repeats, block);
    nsrunloop_add_timer(
        nsrunloop_current(ptr::null_mut(), ptr::null()),
        ptr::null(),
        timer,
        ptr::null_mut(),
    );
    timer
}

extern "C" fn nstimer_invalidate(this: Id, _cmd: Sel) {
    if let Some(t) = timers().lock().unwrap().get_mut(&(this as usize)) {
        t.valid = false;
    }
}

extern "C" fn nstimer_is_valid(this: Id, _cmd: Sel) -> bool {
    timers()
        .lock()
        .unwrap()
        .get(&(this as usize))
        .is_some_and(|t| t.valid)
}

extern "C" fn nstimer_fire(this: Id, _cmd: Sel) {
    let block = timers()
        .lock()
        .unwrap()
        .get(&(this as usize))
        .map(|t| t.block)
        .unwrap_or(0);
    invoke_timer_block(block, this);
}

/// Pumps queued `NSRunLoop` blocks and fires due `NSTimer` instances.
/// Called from the main CFRunLoop pump each frame.
pub fn pump_objc_runloop() {
    let blocks: Vec<usize> = {
        let mut map = runloops().lock().unwrap();
        let mut all = Vec::new();
        for rl in map.values_mut() {
            while let Some(b) = rl.blocks.pop_front() {
                all.push(b);
            }
        }
        all
    };
    for block in blocks {
        invoke_void_block(block);
    }

    let now = Instant::now();
    let due: Vec<usize> = {
        let mut map = timers().lock().unwrap();
        let mut due = Vec::new();
        for (&id, t) in map.iter_mut() {
            if t.valid && t.fire_at <= now {
                t.fire_at = now + Duration::from_secs_f64(t.interval.max(0.001));
                if !t.repeats {
                    t.valid = false;
                }
                due.push(id);
            }
        }
        due
    };
    for id in due {
        let block = timers()
            .lock()
            .unwrap()
            .get(&id)
            .map(|t| t.block)
            .unwrap_or(0);
        invoke_timer_block(block, id as Id);
    }
}

/// Registers `NSRunLoop` and `NSTimer` Objective-C classes.
pub fn register_runloop_classes() {
    let obj_sz = std::mem::size_of::<ObjcObject>();
    register_native_class(
        "NSRunLoop",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "performBlock:",
                nsrunloop_perform_block as *const () as usize,
            ),
            (
                "addTimer:forMode:",
                nsrunloop_add_timer as *const () as usize,
            ),
        ],
        &[
            ("currentRunLoop", nsrunloop_current as *const () as usize),
            ("mainRunLoop", nsrunloop_main as *const () as usize),
        ],
    );
    register_native_class(
        "NSTimer",
        Some("NSObject"),
        obj_sz,
        &[
            ("invalidate", nstimer_invalidate as *const () as usize),
            ("isValid", nstimer_is_valid as *const () as usize),
            ("fire", nstimer_fire as *const () as usize),
        ],
        &[
            (
                "timerWithTimeInterval:repeats:block:",
                nstimer_timer_with_interval as *const () as usize,
            ),
            (
                "scheduledTimerWithTimeInterval:repeats:block:",
                nstimer_scheduled_timer_with_interval as *const () as usize,
            ),
        ],
    );
}

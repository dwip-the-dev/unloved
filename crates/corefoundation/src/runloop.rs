//! Real per-thread `CFRunLoop`, `CFRunLoopSource` (v0), and `CFRunLoopTimer`
//! compatibility layer for `FlutterMacOS` (`MessageLoopDarwin`) and Cocoa apps.

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use unloved_darwin::dispatch::drain_main_dispatch_queue;

use crate::{cf_absolute_time_get_current, CFIndex, CFRunLoopRef, CFStringRef, CFTypeRef};

pub const K_CF_RUNLOOP_RUN_FINISHED: i32 = 1;
pub const K_CF_RUNLOOP_RUN_STOPPED: i32 = 2;
pub const K_CF_RUNLOOP_RUN_TIMED_OUT: i32 = 3;
pub const K_CF_RUNLOOP_RUN_HANDLED_SOURCE: i32 = 4;

/// Apple `CFRunLoopSourceContext` (version 0) ABI layout on 64-bit Darwin.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CFRunLoopSourceContext {
    pub version: isize,
    pub info: *mut c_void,
    pub retain: Option<extern "C" fn(*const c_void) -> *const c_void>,
    pub release: Option<extern "C" fn(*const c_void)>,
    pub copy_description: Option<extern "C" fn(*const c_void) -> CFStringRef>,
    pub equal: Option<extern "C" fn(*const c_void, *const c_void) -> u8>,
    pub hash: Option<extern "C" fn(*const c_void) -> usize>,
    pub schedule: Option<extern "C" fn(*mut c_void, CFRunLoopRef, CFStringRef)>,
    pub cancel: Option<extern "C" fn(*mut c_void, CFRunLoopRef, CFStringRef)>,
    pub perform: Option<extern "C" fn(*mut c_void)>,
}

/// Apple `CFRunLoopTimerContext` ABI layout on 64-bit Darwin.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CFRunLoopTimerContext {
    pub version: isize,
    pub info: *mut c_void,
    pub retain: Option<extern "C" fn(*const c_void) -> *const c_void>,
    pub release: Option<extern "C" fn(*const c_void)>,
    pub copy_description: Option<extern "C" fn(*const c_void) -> CFStringRef>,
}

pub type CFRunLoopTimerCallBack = Option<extern "C" fn(*mut c_void, *mut c_void)>;

struct SourceState {
    info: usize,
    perform: Option<extern "C" fn(*mut c_void)>,
    schedule: Option<extern "C" fn(*mut c_void, CFRunLoopRef, CFStringRef)>,
    cancel: Option<extern "C" fn(*mut c_void, CFRunLoopRef, CFStringRef)>,
    valid: bool,
    runloops: HashSet<usize>,
}

struct TimerState {
    fire_date: f64,
    interval: f64,
    callout: CFRunLoopTimerCallBack,
    info: usize,
    valid: bool,
    runloops: HashSet<usize>,
}

struct RunLoopInner {
    sources: Vec<usize>,
    timers: Vec<usize>,
    signaled: Vec<usize>,
    woken: bool,
    stopped: bool,
}

struct RunLoopObj {
    is_main: bool,
    inner: Mutex<RunLoopInner>,
    cv: Condvar,
}

struct GlobalRunLoopRegistry {
    next_id: usize,
    runloops: HashMap<usize, Arc<RunLoopObj>>,
    sources: HashMap<usize, Arc<Mutex<SourceState>>>,
    timers: HashMap<usize, Arc<Mutex<TimerState>>>,
}

fn registry() -> &'static Mutex<GlobalRunLoopRegistry> {
    static REG: OnceLock<Mutex<GlobalRunLoopRegistry>> = OnceLock::new();
    REG.get_or_init(|| {
        Mutex::new(GlobalRunLoopRegistry {
            next_id: 0x00cf_0001_0000_0000,
            runloops: HashMap::new(),
            sources: HashMap::new(),
            timers: HashMap::new(),
        })
    })
}

pub fn is_runloop_handle(ptr: *const c_void) -> bool {
    let v = ptr as usize;
    (0x00cf_0001_0000_0000..0x00cf_0002_0000_0000).contains(&v)
}

pub fn runloop_handle_type_id(ptr: *const c_void) -> usize {
    let v = ptr as usize;
    if let Ok(reg) = registry().lock() {
        if reg.runloops.contains_key(&v) {
            return crate::CF_TYPE_RUNLOOP_SOURCE;
        }
        if reg.sources.contains_key(&v) {
            return crate::CF_TYPE_RUNLOOP_SOURCE;
        }
        if reg.timers.contains_key(&v) {
            return crate::CF_TYPE_RUNLOOP_SOURCE;
        }
    }
    0
}

fn alloc_runloop(is_main: bool) -> usize {
    let rl = Arc::new(RunLoopObj {
        is_main,
        inner: Mutex::new(RunLoopInner {
            sources: Vec::new(),
            timers: Vec::new(),
            signaled: Vec::new(),
            woken: false,
            stopped: false,
        }),
        cv: Condvar::new(),
    });
    let mut reg = registry().lock().unwrap();
    let id = reg.next_id;
    reg.next_id += 16;
    reg.runloops.insert(id, rl);
    id
}

fn is_main_thread() -> bool {
    let pid = unsafe { libc::getpid() } as i64;
    let tid = unsafe { libc::syscall(libc::SYS_gettid) } as i64;
    pid == tid
}

fn main_runloop_id() -> usize {
    static MAIN: OnceLock<usize> = OnceLock::new();
    *MAIN.get_or_init(|| alloc_runloop(true))
}

thread_local! {
    static THREAD_RUNLOOP: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn current_runloop_id() -> usize {
    if is_main_thread() {
        return main_runloop_id();
    }
    THREAD_RUNLOOP.with(|cell| {
        let id = cell.get();
        if id != 0 {
            id
        } else {
            let new_id = alloc_runloop(false);
            cell.set(new_id);
            new_id
        }
    })
}

fn get_runloop(id: usize) -> Option<Arc<RunLoopObj>> {
    registry().lock().ok()?.runloops.get(&id).cloned()
}

pub extern "C" fn rl_get_main() -> CFRunLoopRef {
    main_runloop_id() as CFRunLoopRef
}

pub extern "C" fn rl_get_current() -> CFRunLoopRef {
    current_runloop_id() as CFRunLoopRef
}

pub extern "C" fn rl_source_create(
    _alloc: CFTypeRef,
    _order: CFIndex,
    context: *mut CFRunLoopSourceContext,
) -> *mut c_void {
    let (info, perform, schedule, cancel) = if context.is_null() {
        (0, None, None, None)
    } else {
        // SAFETY: Caller provides valid `CFRunLoopSourceContext`.
        let ctx = unsafe { *context };
        let info = if let (Some(ret), true) = (ctx.retain, !ctx.info.is_null()) {
            ret(ctx.info) as usize
        } else {
            ctx.info as usize
        };
        (info, ctx.perform, ctx.schedule, ctx.cancel)
    };
    let src = Arc::new(Mutex::new(SourceState {
        info,
        perform,
        schedule,
        cancel,
        valid: true,
        runloops: HashSet::new(),
    }));
    let mut reg = registry().lock().unwrap();
    let id = reg.next_id;
    reg.next_id += 16;
    reg.sources.insert(id, src);
    if std::env::var_os("UNLOVED_TRACE_CF").is_some() {
        tracing::info!(
            "CFRunLoopSourceCreate -> {id:#x} perform={:?}",
            perform.map(|f| f as *const () as usize)
        );
    }
    id as *mut c_void
}

pub extern "C" fn rl_source_signal(src_ptr: *mut c_void) {
    let src_id = src_ptr as usize;
    let target_rls: Vec<Arc<RunLoopObj>> = {
        let Ok(reg) = registry().lock() else {
            return;
        };
        let Some(src) = reg.sources.get(&src_id).cloned() else {
            return;
        };
        let rl_ids: Vec<usize> = {
            let Ok(st) = src.lock() else {
                return;
            };
            if !st.valid {
                return;
            }
            st.runloops.iter().copied().collect()
        };
        rl_ids
            .into_iter()
            .filter_map(|id| reg.runloops.get(&id).cloned())
            .collect()
    };
    if std::env::var_os("UNLOVED_TRACE_CF").is_some() {
        tracing::info!(
            "CFRunLoopSourceSignal {src_id:#x} target_rls={}",
            target_rls.len()
        );
    }
    for rl in target_rls {
        if let Ok(mut inner) = rl.inner.lock() {
            if !inner.signaled.contains(&src_id) {
                inner.signaled.push(src_id);
            }
            inner.woken = true;
            rl.cv.notify_all();
        }
    }
}

pub extern "C" fn rl_source_invalidate(src_ptr: *mut c_void) {
    let src_id = src_ptr as usize;
    let src = registry()
        .lock()
        .ok()
        .and_then(|r| r.sources.get(&src_id).cloned());
    let Some(src) = src else {
        return;
    };
    let (cancel, info, rls) = {
        let Ok(mut st) = src.lock() else {
            return;
        };
        st.valid = false;
        let rls: Vec<usize> = st.runloops.drain().collect();
        (st.cancel, st.info, rls)
    };
    for rl_id in rls {
        if let Some(cancel_fn) = cancel {
            cancel_fn(info as *mut c_void, rl_id as CFRunLoopRef, std::ptr::null());
        }
    }
}

pub extern "C" fn rl_timer_create(
    _alloc: CFTypeRef,
    fire_date: f64,
    interval: f64,
    _flags: usize,
    _order: CFIndex,
    callout: CFRunLoopTimerCallBack,
    context: *mut CFRunLoopTimerContext,
) -> *mut c_void {
    let info = if context.is_null() {
        0
    } else {
        // SAFETY: Caller provides valid `CFRunLoopTimerContext`.
        let ctx = unsafe { *context };
        if let (Some(ret), true) = (ctx.retain, !ctx.info.is_null()) {
            ret(ctx.info) as usize
        } else {
            ctx.info as usize
        }
    };
    let timer = Arc::new(Mutex::new(TimerState {
        fire_date,
        interval,
        callout,
        info,
        valid: true,
        runloops: HashSet::new(),
    }));
    let mut reg = registry().lock().unwrap();
    let id = reg.next_id;
    reg.next_id += 16;
    reg.timers.insert(id, timer);
    id as *mut c_void
}

pub extern "C" fn rl_timer_set_next_fire_date(timer_ptr: *mut c_void, fire_date: f64) {
    let timer_id = timer_ptr as usize;
    let (timer, rls) = {
        let Ok(reg) = registry().lock() else {
            return;
        };
        let Some(t) = reg.timers.get(&timer_id).cloned() else {
            return;
        };
        let rl_ids: Vec<usize> = t
            .lock()
            .map(|s| s.runloops.iter().copied().collect())
            .unwrap_or_default();
        let rls: Vec<Arc<RunLoopObj>> = rl_ids
            .into_iter()
            .filter_map(|id| reg.runloops.get(&id).cloned())
            .collect();
        (t, rls)
    };
    if let Ok(mut st) = timer.lock() {
        st.fire_date = fire_date;
    }
    for rl in rls {
        if let Ok(mut inner) = rl.inner.lock() {
            inner.woken = true;
            rl.cv.notify_all();
        }
    }
}

pub extern "C" fn rl_timer_invalidate(timer_ptr: *mut c_void) {
    let timer_id = timer_ptr as usize;
    if let Some(t) = registry()
        .lock()
        .ok()
        .and_then(|r| r.timers.get(&timer_id).cloned())
    {
        if let Ok(mut st) = t.lock() {
            st.valid = false;
            st.runloops.clear();
        }
    }
}

pub extern "C" fn rl_add_source(rl_ptr: CFRunLoopRef, src_ptr: *mut c_void, mode: CFStringRef) {
    let rl_id = rl_ptr as usize;
    let src_id = src_ptr as usize;
    let (rl, src) = {
        let Ok(reg) = registry().lock() else {
            return;
        };
        (
            reg.runloops.get(&rl_id).cloned(),
            reg.sources.get(&src_id).cloned(),
        )
    };
    if std::env::var_os("UNLOVED_TRACE_CF").is_some() {
        tracing::info!(
            "CFRunLoopAddSource rl={rl_id:#x} src={src_id:#x} ok={}",
            rl.is_some() && src.is_some()
        );
    }
    let (Some(rl), Some(src)) = (rl, src) else {
        return;
    };
    if let Ok(mut inner) = rl.inner.lock() {
        if !inner.sources.contains(&src_id) {
            inner.sources.push(src_id);
        }
    }
    let (sched, info) = {
        let Ok(mut st) = src.lock() else {
            return;
        };
        let inserted = st.runloops.insert(rl_id);
        if inserted {
            (st.schedule, st.info)
        } else {
            (None, 0)
        }
    };
    if let Some(sched_fn) = sched {
        sched_fn(info as *mut c_void, rl_ptr, mode);
    }
}

pub extern "C" fn rl_remove_source(rl_ptr: CFRunLoopRef, src_ptr: *mut c_void, mode: CFStringRef) {
    let rl_id = rl_ptr as usize;
    let src_id = src_ptr as usize;
    let (rl, src) = {
        let Ok(reg) = registry().lock() else {
            return;
        };
        (
            reg.runloops.get(&rl_id).cloned(),
            reg.sources.get(&src_id).cloned(),
        )
    };
    if let Some(rl) = rl {
        if let Ok(mut inner) = rl.inner.lock() {
            inner.sources.retain(|&s| s != src_id);
            inner.signaled.retain(|&s| s != src_id);
        }
    }
    if let Some(src) = src {
        let (cancel, info) = {
            let Ok(mut st) = src.lock() else {
                return;
            };
            if st.runloops.remove(&rl_id) {
                (st.cancel, st.info)
            } else {
                (None, 0)
            }
        };
        if let Some(cancel_fn) = cancel {
            cancel_fn(info as *mut c_void, rl_ptr, mode);
        }
    }
}

pub extern "C" fn rl_contains_source(
    rl_ptr: CFRunLoopRef,
    src_ptr: *mut c_void,
    _mode: CFStringRef,
) -> u8 {
    let Some(rl) = get_runloop(rl_ptr as usize) else {
        return 0;
    };
    rl.inner
        .lock()
        .map(|inner| u8::from(inner.sources.contains(&(src_ptr as usize))))
        .unwrap_or(0)
}

pub extern "C" fn rl_add_timer(rl_ptr: CFRunLoopRef, timer_ptr: *mut c_void, _mode: CFStringRef) {
    let rl_id = rl_ptr as usize;
    let timer_id = timer_ptr as usize;
    let (rl, timer) = {
        let Ok(reg) = registry().lock() else {
            return;
        };
        (
            reg.runloops.get(&rl_id).cloned(),
            reg.timers.get(&timer_id).cloned(),
        )
    };
    let (Some(rl), Some(timer)) = (rl, timer) else {
        return;
    };
    if let Ok(mut st) = timer.lock() {
        st.runloops.insert(rl_id);
    }
    if let Ok(mut inner) = rl.inner.lock() {
        if !inner.timers.contains(&timer_id) {
            inner.timers.push(timer_id);
        }
        inner.woken = true;
        rl.cv.notify_all();
    };
}

pub extern "C" fn rl_remove_timer(
    rl_ptr: CFRunLoopRef,
    timer_ptr: *mut c_void,
    _mode: CFStringRef,
) {
    let rl_id = rl_ptr as usize;
    let timer_id = timer_ptr as usize;
    let (rl, timer) = {
        let Ok(reg) = registry().lock() else {
            return;
        };
        (
            reg.runloops.get(&rl_id).cloned(),
            reg.timers.get(&timer_id).cloned(),
        )
    };
    if let Some(rl) = rl {
        if let Ok(mut inner) = rl.inner.lock() {
            inner.timers.retain(|&t| t != timer_id);
        }
    }
    if let Some(timer) = timer {
        if let Ok(mut st) = timer.lock() {
            st.runloops.remove(&rl_id);
        }
    }
}

pub extern "C" fn rl_contains_timer(
    rl_ptr: CFRunLoopRef,
    timer_ptr: *mut c_void,
    _mode: CFStringRef,
) -> u8 {
    let Some(rl) = get_runloop(rl_ptr as usize) else {
        return 0;
    };
    rl.inner
        .lock()
        .map(|inner| u8::from(inner.timers.contains(&(timer_ptr as usize))))
        .unwrap_or(0)
}

pub extern "C" fn rl_wake_up(rl_ptr: CFRunLoopRef) {
    if let Some(rl) = get_runloop(rl_ptr as usize) {
        if let Ok(mut inner) = rl.inner.lock() {
            inner.woken = true;
            rl.cv.notify_all();
        }
    }
}

pub extern "C" fn rl_stop(rl_ptr: CFRunLoopRef) {
    let id = if rl_ptr.is_null() {
        current_runloop_id()
    } else {
        rl_ptr as usize
    };
    if let Some(rl) = get_runloop(id) {
        if let Ok(mut inner) = rl.inner.lock() {
            inner.stopped = true;
            inner.woken = true;
            rl.cv.notify_all();
        }
    }
}

fn fire_signaled_sources(rl: &Arc<RunLoopObj>) -> bool {
    let signaled: Vec<usize> = {
        let Ok(mut inner) = rl.inner.lock() else {
            return false;
        };
        std::mem::take(&mut inner.signaled)
    };
    let mut fired = false;
    for src_id in signaled {
        let src = registry()
            .lock()
            .ok()
            .and_then(|r| r.sources.get(&src_id).cloned());
        if let Some(src) = src {
            let call = src.lock().ok().and_then(|st| {
                if st.valid {
                    st.perform.map(|f| (f, st.info))
                } else {
                    None
                }
            });
            if let Some((perform_fn, info)) = call {
                fired = true;
                perform_fn(info as *mut c_void);
            }
        }
    }
    fired
}

fn fire_expired_timers(rl: &Arc<RunLoopObj>) -> (bool, Option<Duration>) {
    let timer_ids: Vec<usize> = rl
        .inner
        .lock()
        .map(|inner| inner.timers.clone())
        .unwrap_or_default();
    let now = cf_absolute_time_get_current();
    let mut fired = false;
    let mut earliest: Option<f64> = None;
    for tid in timer_ids {
        let timer = registry()
            .lock()
            .ok()
            .and_then(|r| r.timers.get(&tid).cloned());
        let Some(timer) = timer else {
            continue;
        };
        let action = {
            let Ok(mut st) = timer.lock() else {
                continue;
            };
            if !st.valid || !st.fire_date.is_finite() {
                None
            } else if st.fire_date <= now {
                if st.interval > 0.0 {
                    st.fire_date = now + st.interval;
                } else {
                    st.fire_date = f64::INFINITY;
                }
                st.callout.map(|cb| (cb, st.info))
            } else {
                let delta = st.fire_date - now;
                earliest = Some(earliest.map_or(delta, |e| e.min(delta)));
                None
            }
        };
        if let Some((cb, info)) = action {
            fired = true;
            cb(tid as *mut c_void, info as *mut c_void);
        }
    }
    let next_wait = earliest.map(|d| Duration::from_secs_f64(d.clamp(0.001, 60.0)));
    (fired, next_wait)
}

/// Non-blocking single pump of the main `CFRunLoop` + main dispatch queue
/// (called from `NSApplication::run` each frame).
pub fn pump_main_runloop() {
    let dispatch_ran = drain_main_dispatch_queue();
    unloved_objc::foundation_runloop::pump_objc_runloop();
    if let Some(rl) = get_runloop(main_runloop_id()) {
        // The main thread is owned by the window event loop, so the guest's
        // main `CFRunLoop` is never blocked in `CFRunLoopRun`.  Pump the
        // signaled sources and expired timers so guest run loop clients
        // (Flutter's `FlutterRunLoop` posts platform-thread tasks through a
        // signaled `CFRunLoopSource`) make progress.
        let sources_fired = fire_signaled_sources(&rl);
        let (fired, _) = fire_expired_timers(&rl);
        if std::env::var_os("UNLOVED_TRACE_PUMP").is_some() {
            tracing::info!(
                "pump call: rl={:?} dispatch={dispatch_ran} sources={sources_fired} timers={fired}",
                main_runloop_id()
            );
        }
        if std::env::var_os("UNLOVED_TRACE_PUMP").is_some()
            && (dispatch_ran > 0 || fired || sources_fired)
        {
            tracing::info!(
                "pump: dispatch_blocks={dispatch_ran} sources_fired={sources_fired} timers_fired={fired}"
            );
        }
    }
}

pub extern "C" fn rl_run_in_mode(
    _mode: CFStringRef,
    seconds: f64,
    return_after_source_handled: u8,
) -> i32 {
    let rl_id = current_runloop_id();
    let Some(rl) = get_runloop(rl_id) else {
        return K_CF_RUNLOOP_RUN_FINISHED;
    };
    let max_wait = if seconds <= 0.0 {
        Duration::ZERO
    } else if !seconds.is_finite() || seconds > 60.0 {
        Duration::from_secs(60)
    } else {
        Duration::from_secs_f64(seconds)
    };
    let deadline = Instant::now() + max_wait;

    loop {
        if rl.is_main {
            drain_main_dispatch_queue();
        }
        {
            let Ok(mut inner) = rl.inner.lock() else {
                return K_CF_RUNLOOP_RUN_STOPPED;
            };
            if inner.stopped {
                inner.stopped = false;
                return K_CF_RUNLOOP_RUN_STOPPED;
            }
            inner.woken = false;
        }
        let s_fired = fire_signaled_sources(&rl);
        let (t_fired, next_timer) = fire_expired_timers(&rl);
        if (s_fired || t_fired) && return_after_source_handled != 0 {
            return K_CF_RUNLOOP_RUN_HANDLED_SOURCE;
        }
        let now = Instant::now();
        if now >= deadline {
            return K_CF_RUNLOOP_RUN_TIMED_OUT;
        }
        let remaining = deadline - now;
        let wait = next_timer.map_or(remaining, |nt| nt.min(remaining));
        let wait = wait.min(Duration::from_millis(50));
        if let Ok(inner) = rl.inner.lock() {
            if !inner.stopped && inner.signaled.is_empty() && !inner.woken {
                let _ = rl.cv.wait_timeout(inner, wait);
            }
        }
    }
}

pub extern "C" fn rl_run() {
    let rl_id = current_runloop_id();
    let Some(rl) = get_runloop(rl_id) else {
        return;
    };
    loop {
        let rc = rl_run_in_mode(std::ptr::null(), 1.0, 0);
        if rc == K_CF_RUNLOOP_RUN_STOPPED {
            break;
        }
        if rl.inner.lock().map(|i| i.stopped).unwrap_or(true) {
            break;
        }
    }
}

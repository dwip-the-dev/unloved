//! `libswift_Concurrency` runtime compatibility (`AsyncStream`, `CheckedContinuation`,
//! `TaskPriority`, `TaskLocal`, `ContinuousClock`, default actors, main executor).

use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use crate::abi::{intern_descriptor, swift_alloc_object};

const PRIORITY_USER_INITIATED: u8 = 0x19;
const PRIORITY_UTILITY: u8 = 0x11;
static BUFFERING_UNBOUNDED: u8 = 0;
static BUFFERING_NEWEST: u8 = 1;

extern "C" fn priority_user_initiated_getter() -> u8 {
    PRIORITY_USER_INITIATED
}
extern "C" fn priority_utility_getter() -> u8 {
    PRIORITY_UTILITY
}

static ASYNC_TASK_LOCALS: std::sync::OnceLock<Mutex<HashMap<usize, Vec<usize>>>> = OnceLock::new();

fn task_locals() -> &'static Mutex<HashMap<usize, Vec<usize>>> {
    ASYNC_TASK_LOCALS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Thread-safe FIFO backing an `AsyncStream`.
#[derive(Default)]
pub struct StreamQueue {
    items: VecDeque<u64>,
    finished: bool,
}

impl StreamQueue {
    pub fn yield_val(&mut self, v: u64) -> bool {
        if self.finished {
            return false;
        }
        self.items.push_back(v);
        true
    }

    pub fn pop_next(&mut self) -> Option<u64> {
        self.items.pop_front()
    }

    pub fn finish(&mut self) {
        self.finished = true;
    }
}

fn stream_registry() -> &'static Mutex<HashMap<usize, StreamQueue>> {
    static REG: OnceLock<Mutex<HashMap<usize, StreamQueue>>> = OnceLock::new();
    REG.get_or_init(|| Mutex::new(HashMap::new()))
}

extern "C" fn conc_make_stream() -> *mut c_void {
    let md = crate::resolve_swift_symbol("_$sSiN").unwrap_or(0) as *const c_void;
    let obj = swift_alloc_object(md, 48, 7);
    if !obj.is_null() {
        if let Ok(mut reg) = stream_registry().lock() {
            reg.insert(obj as usize, StreamQueue::default());
        }
    }
    obj
}

extern "C" fn conc_stream_finish(stream: *mut c_void) {
    if let Ok(mut reg) = stream_registry().lock() {
        if let Some(q) = reg.get_mut(&(stream as usize)) {
            q.finish();
        }
    }
}

extern "C" fn conc_clock_now_ns() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_nanos() as u64
}

extern "C" fn conc_local_value_push(key: usize, value: usize) {
    if let Ok(mut map) = task_locals().lock() {
        map.entry(key).or_default().push(value);
    }
}

extern "C" fn conc_local_value_get(key: usize) -> usize {
    task_locals()
        .lock()
        .ok()
        .and_then(|m| m.get(&key).and_then(|v| v.last().copied()))
        .unwrap_or(0)
}

extern "C" fn conc_local_value_pop(key: usize) {
    if let Ok(mut map) = task_locals().lock() {
        if let Some(stack) = map.get_mut(&key) {
            stack.pop();
        }
    }
}

extern "C" fn conc_main_executor() -> usize {
    // Stable non-null sentinel representing the host main-thread executor.
    0x4D41_494E_4558_4543
}

extern "C" fn conc_is_current_executor(_exec: usize) -> bool {
    true
}

extern "C" fn conc_is_cancelled() -> bool {
    false
}

extern "C" fn conc_noop() {}
extern "C" fn conc_zero() -> usize {
    0
}

/// Resolves `libswift_Concurrency.dylib` symbols.
#[must_use]
pub fn resolve_concurrency_symbol(sym: &str) -> Option<usize> {
    let addr = match sym {
        "$sScP13userInitiatedScPvgZ" => priority_user_initiated_getter as *const () as usize,
        "$sScP7utilityScPvgZ" => priority_utility_getter as *const () as usize,
        "$sScS12ContinuationV15BufferingPolicyO9unboundedyADyx__GAFmlFWC" => {
            (&raw const BUFFERING_UNBOUNDED) as usize
        }
        "$sScS12ContinuationV15BufferingPolicyO15bufferingNewestyADyx__GSicAFmlFWC" => {
            (&raw const BUFFERING_NEWEST) as usize
        }
        "$sScS10makeStream2of15bufferingPolicyScSyxG6stream_ScS12ContinuationVyx_G12continuationtxm_AG09BufferingE0Oyx__GtFZ"
        | "$sScS_15bufferingPolicy_ScSyxGxm_ScS12ContinuationV09BufferingB0Oyx__GyADyx_GXEtcfC" => {
            conc_make_stream as *const () as usize
        }
        "$sScS12ContinuationV6finishyyF" => conc_stream_finish as *const () as usize,
        "$sScTss5NeverORszABRs_rlE11isCancelledSbvgZ" => conc_is_cancelled as *const () as usize,
        "$sScTss5NeverORszABRs_rlE17checkCancellationyyKFZ" => conc_noop as *const () as usize,
        "$ss5ClockP3now7InstantQzvgTj" => conc_clock_now_ns as *const () as usize,
        "$ss9TaskLocalCMo" => intern_descriptor(sym),
        "swift_task_localValuePush" => conc_local_value_push as *const () as usize,
        "swift_task_localValueGet" => conc_local_value_get as *const () as usize,
        "swift_task_localValuePop" => conc_local_value_pop as *const () as usize,
        "swift_task_getMainExecutor" => conc_main_executor as *const () as usize,
        "swift_task_isCurrentExecutor" => conc_is_current_executor as *const () as usize,
        "swift_task_reportUnexpectedExecutor"
        | "swift_task_deinitOnExecutor"
        | "swift_task_removeCancellationHandler"
        | "swift_defaultActor_initialize"
        | "swift_defaultActor_destroy"
        | "swift_defaultActor_deallocate"
        | "swift_deletedAsyncMethodErrorTu"
        | "swift_continuation_resume"
        | "swift_continuation_throwingResume"
        | "swift_continuation_throwingResumeWithError" => conc_noop as *const () as usize,
        "swift_task_isCancelled" | "swift_task_isCancelledWithFlags" => {
            conc_is_cancelled as *const () as usize
        }
        "swift_continuation_init"
        | "swift_continuation_await"
        | "swift_taskGroup_addPending"
        | "swift_task_addCancellationHandler"
        | "swift_task_future_wait_throwing" => conc_zero as *const () as usize,
        s if s.starts_with("$sSc")
            || s.starts_with("$ss19AsyncFilterSequence")
            || s.starts_with("$ss5Clock")
            || s.starts_with("$ss9TaskLocal") =>
        {
            conc_zero as *const () as usize
        }
        _ => return None,
    };
    Some(addr)
}

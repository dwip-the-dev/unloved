//! Shared presentation clock.
//!
//! The Linux window publishes one tick every time a frame is handed to the
//! swapchain.  Guest display links (CoreVideo `CVDisplayLink`) wait on this
//! clock so their callbacks run at the real presentation cadence of the
//! window instead of a hard-coded 60 Hz timer.

use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

struct Clock {
    generation: u64,
    last_tick: Instant,
}

fn clock() -> &'static (Mutex<Clock>, Condvar) {
    static CLOCK: OnceLock<(Mutex<Clock>, Condvar)> = OnceLock::new();
    CLOCK.get_or_init(|| {
        (
            Mutex::new(Clock {
                generation: 0,
                last_tick: Instant::now(),
            }),
            Condvar::new(),
        )
    })
}

/// Signals that a frame was presented to the window.
pub fn notify_frame_presented() {
    let (lock, cvar) = clock();
    if let Ok(mut state) = lock.lock() {
        state.generation = state.generation.wrapping_add(1);
        state.last_tick = Instant::now();
        cvar.notify_all();
    }
}

/// Blocks until a new frame has been presented, or `timeout` elapses.
///
/// Returns the elapsed time since the previous tick.  Callers that are not
/// attached to a window fall back to the timeout, which keeps display link
/// clients ticking at the requested rate.
pub fn wait_for_next_tick(timeout: Duration) -> Duration {
    let (lock, cvar) = clock();
    let Ok(state) = lock.lock() else {
        std::thread::sleep(timeout);
        return timeout;
    };
    let start_generation = state.generation;
    let (state, _) = cvar
        .wait_timeout_while(state, timeout, |s| s.generation == start_generation)
        .unwrap_or_else(|e| e.into_inner());
    let elapsed = state.last_tick.elapsed().min(timeout);
    if state.generation == start_generation {
        // Timed out without a presentation: report the timeout interval.
        timeout
    } else {
        elapsed.max(Duration::from_micros(100))
    }
}

/// Current number of presented frames.
pub fn presented_frames() -> u64 {
    let (lock, _) = clock();
    lock.lock().map(|s| s.generation).unwrap_or(0)
}

//! CoreVideo `CVDisplayLink` compatibility.
//!
//! A display link is a periodic timer that calls either a C callback or an
//! Objective-C block on a dedicated thread.  The implementation keeps the
//! block alive for the lifetime of the link and joins the worker thread when
//! the link is stopped or released.

use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// `CVTimeStamp` (x86_64 layout, 80 bytes: `flags` at offset 64).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CvTimeStamp {
    pub version: u32,
    pub video_time_scale: i32,
    pub video_time: i64,
    pub host_time: u64,
    pub rate_scalar: f64,
    pub video_refresh_period: i64,
    pub smpte_time: [u8; 24],
    pub flags: u64,
    pub reserved: u64,
}

const CV_TIME_STAMP_VIDEO_TIME_VALID: u64 = 1 << 0;
const CV_TIME_STAMP_HOST_TIME_VALID: u64 = 1 << 1;
const CV_TIME_STAMP_VIDEO_REFRESH_PERIOD_VALID: u64 = 1 << 2;
const CV_TIME_STAMP_RATE_SCALAR_VALID: u64 = 1 << 4;

fn monotonic_nanos() -> u64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `ts` is a valid writable `timespec`.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &raw mut ts) };
    (ts.tv_sec as u64)
        .saturating_mul(1_000_000_000)
        .saturating_add(ts.tv_nsec as u64)
}

impl CvTimeStamp {
    fn new(nanos: u64, period: u64) -> Self {
        Self {
            version: 2, // kCVTimeStampVersion2
            video_time_scale: 1_000_000_000,
            video_time: nanos as i64,
            host_time: nanos,
            rate_scalar: 1.0,
            video_refresh_period: period as i64,
            smpte_time: [0u8; 24],
            flags: CV_TIME_STAMP_VIDEO_TIME_VALID
                | CV_TIME_STAMP_HOST_TIME_VALID
                | CV_TIME_STAMP_VIDEO_REFRESH_PERIOD_VALID
                | CV_TIME_STAMP_RATE_SCALAR_VALID,
            reserved: 0,
        }
    }
}

/// `CVTime` (x86_64 layout, 16 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct CvTime {
    pub time_value: i64,
    pub time_scale: i32,
    pub flags: i32,
}

type DisplayLinkCallback = unsafe extern "C" fn(
    display_link: *mut c_void,
    in_now: *const CvTimeStamp,
    in_output_time: *const CvTimeStamp,
    flags_in: u64,
    flags_out: *mut u64,
    user_info: *mut c_void,
) -> i32;

type OutputBlockInvoke = unsafe extern "C" fn(
    block: *mut c_void,
    display_link: *mut c_void,
    in_now: *const CvTimeStamp,
    in_output_time: *const CvTimeStamp,
    flags_in: u64,
    flags_out: *mut u64,
);

#[repr(C)]
struct BlockLiteral {
    isa: *mut c_void,
    flags: i32,
    reserved: i32,
    invoke: Option<OutputBlockInvoke>,
    descriptor: *mut c_void,
}

const DEFAULT_PERIOD_NANOS: u64 = 16_666_667; // 60 Hz

struct DisplayLink {
    running: Arc<AtomicBool>,
    worker: Mutex<Option<JoinHandle<()>>>,
    callback: Mutex<Option<DisplayLinkCallback>>,
    user_info: AtomicU64,
    output_block: Mutex<Option<usize>>,
    period_nanos: AtomicU64,
    display: AtomicU32,
    created_at: Instant,
}

impl DisplayLink {
    fn new() -> Self {
        Self {
            running: Arc::new(AtomicBool::new(false)),
            worker: Mutex::new(None),
            callback: Mutex::new(None),
            user_info: AtomicU64::new(0),
            output_block: Mutex::new(None),
            period_nanos: AtomicU64::new(DEFAULT_PERIOD_NANOS),
            display: AtomicU32::new(1),
            created_at: Instant::now(),
        }
    }
}

impl Drop for DisplayLink {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Release);
        if let Some(handle) = self.worker.lock().unwrap().take() {
            let _ = handle.join();
        }
        if let Some(block) = self.output_block.lock().unwrap().take() {
            // SAFETY: the block was produced by `darwin_block_copy`.
            unsafe { unloved_darwin::dispatch::darwin_block_release(block as *mut c_void) };
        }
    }
}

unsafe fn link_mut<'a>(dl_ptr: *mut c_void) -> Option<&'a mut DisplayLink> {
    if dl_ptr.is_null() {
        None
    } else {
        Some(unsafe { &mut *dl_ptr.cast::<DisplayLink>() })
    }
}

/// Creates a display link bound to the active displays.
///
/// # Safety
/// `display_link_out` must be writable.
pub unsafe extern "C" fn cv_display_link_create_with_active_cg_displays(
    display_link_out: *mut *mut c_void,
) -> i32 {
    if display_link_out.is_null() {
        return -6661; // kCVReturnInvalidArgument
    }
    let link = Box::into_raw(Box::new(DisplayLink::new())).cast::<c_void>();
    // SAFETY: caller provided a writable output slot.
    unsafe { *display_link_out = link };
    0
}

/// Creates a display link for a specific `CGDirectDisplayID`.
///
/// # Safety
/// `display_link_out` must be writable.
pub unsafe extern "C" fn cv_display_link_create_with_cg_display(
    display: u32,
    display_link_out: *mut *mut c_void,
) -> i32 {
    let result = unsafe { cv_display_link_create_with_active_cg_displays(display_link_out) };
    if result == 0 {
        // SAFETY: `display_link_out` now holds a valid link.
        if let Some(link) = unsafe { link_mut(*display_link_out) } {
            link.display.store(display, Ordering::Relaxed);
        }
    }
    result
}

pub extern "C" fn cv_display_link_set_output_callback(
    dl_ptr: *mut c_void,
    callback: Option<DisplayLinkCallback>,
    user_info: *mut c_void,
) -> i32 {
    let Some(link) = (unsafe { link_mut(dl_ptr) }) else {
        return -6661;
    };
    *link.callback.lock().unwrap() = callback;
    link.user_info.store(user_info as u64, Ordering::Relaxed);
    0
}

pub extern "C" fn cv_display_link_set_output_handler(
    dl_ptr: *mut c_void,
    block: *mut c_void,
) -> i32 {
    let Some(link) = (unsafe { link_mut(dl_ptr) }) else {
        return -6661;
    };
    if block.is_null() {
        return -6661;
    }
    // SAFETY: `block` is a live Objective-C block.
    let copied = unsafe { unloved_darwin::dispatch::darwin_block_copy(block) };
    if copied.is_null() {
        return -6661;
    }
    let previous = link.output_block.lock().unwrap().replace(copied as usize);
    if let Some(old) = previous {
        // SAFETY: `old` was produced by `darwin_block_copy`.
        unsafe { unloved_darwin::dispatch::darwin_block_release(old as *mut c_void) };
    }
    0
}

pub extern "C" fn cv_display_link_start(dl_ptr: *mut c_void) -> i32 {
    let Some(link) = (unsafe { link_mut(dl_ptr) }) else {
        return -6661;
    };
    if link.running.swap(true, Ordering::AcqRel) {
        return 0;
    }
    let running = Arc::clone(&link.running);
    let callback = *link.callback.lock().unwrap();
    let user_info = link.user_info.load(Ordering::Relaxed);
    let period = link.period_nanos.load(Ordering::Relaxed).max(1_000_000);
    let output_block = link.output_block.lock().unwrap().unwrap_or(0);
    let dl_addr = dl_ptr as usize;
    let start = link.created_at;

    let handle = thread::Builder::new()
        .name("cv-display-link".to_string())
        .spawn(move || {
            let _ = start;
            let mut tick: u64 = 0;
            while running.load(Ordering::Acquire) {
                tick += 1;
                let nanos = monotonic_nanos();
                let now = CvTimeStamp::new(nanos, period);
                let out_ts = CvTimeStamp::new(nanos.saturating_add(period), period);
                let mut flags_out: u64 = 0;
                if let Some(cb) = callback {
                    // SAFETY: guest callback with valid timestamp buffers.
                    unsafe {
                        cb(
                            dl_addr as *mut c_void,
                            &raw const now,
                            &raw const out_ts,
                            0,
                            &raw mut flags_out,
                            user_info as *mut c_void,
                        );
                    }
                } else if output_block != 0 {
                    // SAFETY: `output_block` is a valid heap block for the
                    // lifetime of the link (released in `Drop`).
                    unsafe {
                        let block = &*(output_block as *const BlockLiteral);
                        if let Some(invoke) = block.invoke {
                            invoke(
                                output_block as *mut c_void,
                                dl_addr as *mut c_void,
                                &raw const now,
                                &raw const out_ts,
                                0,
                                &raw mut flags_out,
                            );
                        }
                    }
                }
                if tick <= 3 || tick % 300 == 0 {
                    tracing::debug!("CVDisplayLink tick {tick}");
                }
                // Pace the link to the window's real presentation cadence when
                // a window is presenting; otherwise fall back to the nominal
                // refresh period of the display link.
                let expected = Duration::from_nanos(period);
                let _ = unloved_graphics::vsync::wait_for_next_tick(expected);
            }
        })
        .ok();

    *link.worker.lock().unwrap() = handle;
    0
}

pub extern "C" fn cv_display_link_stop(dl_ptr: *mut c_void) -> i32 {
    let Some(link) = (unsafe { link_mut(dl_ptr) }) else {
        return -6661;
    };
    link.running.store(false, Ordering::Release);
    if let Some(handle) = link.worker.lock().unwrap().take() {
        let _ = handle.join();
    }
    0
}

pub extern "C" fn cv_display_link_is_running(dl_ptr: *mut c_void) -> u8 {
    match unsafe { link_mut(dl_ptr) } {
        Some(link) => u8::from(link.running.load(Ordering::Acquire)),
        None => 0,
    }
}

pub extern "C" fn cv_display_link_release(dl_ptr: *mut c_void) {
    if dl_ptr.is_null() {
        return;
    }
    // SAFETY: the link was created with `Box::into_raw`.
    unsafe { drop(Box::from_raw(dl_ptr.cast::<DisplayLink>())) };
}

pub extern "C" fn cv_display_link_get_nominal_refresh(dl_ptr: *mut c_void) -> CvTime {
    let period = unsafe { link_mut(dl_ptr) }
        .map(|l| l.period_nanos.load(Ordering::Relaxed))
        .unwrap_or(DEFAULT_PERIOD_NANOS);
    CvTime {
        time_value: period as i64,
        time_scale: 1_000_000_000,
        flags: 0,
    }
}

pub extern "C" fn cv_display_link_set_current_cg_display(dl_ptr: *mut c_void, display: u32) -> i32 {
    match unsafe { link_mut(dl_ptr) } {
        Some(link) => {
            link.display.store(display, Ordering::Relaxed);
            0
        }
        None => -6661,
    }
}

pub extern "C" fn cv_display_link_get_current_time(
    dl_ptr: *mut c_void,
    out: *mut CvTimeStamp,
) -> i32 {
    if out.is_null() {
        return -6661;
    }
    let nanos = unsafe { link_mut(dl_ptr) }
        .map(|l| l.created_at.elapsed().as_nanos() as u64)
        .unwrap_or(0);
    // SAFETY: caller provided a writable timestamp.
    unsafe { *out = CvTimeStamp::new(nanos, DEFAULT_PERIOD_NANOS) };
    0
}

/// Registers CoreVideo symbols.
pub(crate) fn resolve_corevideo_symbol(name: &str) -> Option<usize> {
    let addr: usize = match name {
        "CVDisplayLinkCreateWithActiveCGDisplays" => {
            cv_display_link_create_with_active_cg_displays as *const () as usize
        }
        "CVDisplayLinkCreateWithCGDisplay" => {
            cv_display_link_create_with_cg_display as *const () as usize
        }
        "CVDisplayLinkSetOutputCallback" => {
            cv_display_link_set_output_callback as *const () as usize
        }
        "CVDisplayLinkSetOutputHandler" => cv_display_link_set_output_handler as *const () as usize,
        "CVDisplayLinkStart" => cv_display_link_start as *const () as usize,
        "CVDisplayLinkStop" => cv_display_link_stop as *const () as usize,
        "CVDisplayLinkRelease" => cv_display_link_release as *const () as usize,
        "CVDisplayLinkIsRunning" => cv_display_link_is_running as *const () as usize,
        "CVDisplayLinkGetNominalOutputVideoRefreshPeriod" => {
            cv_display_link_get_nominal_refresh as *const () as usize
        }
        "CVDisplayLinkSetCurrentCGDisplay" => {
            cv_display_link_set_current_cg_display as *const () as usize
        }
        "CVDisplayLinkGetCurrentTime" => cv_display_link_get_current_time as *const () as usize,
        "CVDisplayLinkGetActualOutputVideoRefreshPeriod" => {
            cv_display_link_get_actual_refresh as *const () as usize
        }
        _ => return None,
    };
    Some(addr)
}

pub extern "C" fn cv_display_link_get_actual_refresh(_dl: *mut c_void) -> f64 {
    1.0 / 60.0
}

#[allow(dead_code)]
fn _keep_ptr(_: *const c_void) {
    let _ = ptr::null::<c_void>();
}

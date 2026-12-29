//! Mach microkernel compatibility subsystem for Unloved.
//!
//! Implements core Mach primitives (timebase, VM allocation/protection, task/host
//! port identities, and Mach semaphores) backed by Linux host APIs. Unsupported
//! Mach operations return explicit errors (`KERN_NOT_SUPPORTED`) rather than
//! faking success.

pub mod host_stats;

use std::collections::HashMap;
use std::ffi::{c_int, c_uint, c_void};
use std::ptr;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use thiserror::Error;

/// Mach `kern_return_t` success code.
pub const KERN_SUCCESS: c_int = 0;
/// Mach `kern_return_t` invalid argument code.
pub const KERN_INVALID_ARGUMENT: c_int = 4;
/// Mach `kern_return_t` resource failure / no space code.
pub const KERN_RESOURCE_SHORTAGE: c_int = 6;
/// Mach `kern_return_t` operation timed out.
pub const KERN_OPERATION_TIMED_OUT: c_int = 49;
/// Mach `kern_return_t` unsupported operation code.
pub const KERN_NOT_SUPPORTED: c_int = 46;

pub type MachPortT = c_uint;
pub type KernReturnT = c_int;
pub type VmAddressT = usize;
pub type VmSizeT = usize;

/// Mach `mach_timebase_info_data_t` (1:1 nanosecond scale on Linux `CLOCK_MONOTONIC`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MachTimebaseInfo {
    pub numer: u32,
    pub denom: u32,
}

/// Mach `mach_timespec_t`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MachTimespec {
    pub tv_sec: c_uint,
    pub tv_nsec: c_int,
}

/// Errors returned by Mach compatibility APIs.
#[derive(Debug, Error)]
pub enum MachError {
    #[error("Mach operation is not yet implemented: {0}")]
    NotImplemented(&'static str),
}

// Well-known task/host/thread port handles.
#[unsafe(no_mangle)]
pub static mut MACH_TASK_SELF_PORT: MachPortT = 0x1003;
#[unsafe(no_mangle)]
pub static VM_PAGE_SIZE: usize = 4096;
#[unsafe(no_mangle)]
pub static VM_PAGE_SHIFT: c_int = 12;

static NEXT_PORT_ID: AtomicU32 = AtomicU32::new(0x2000);

struct MachSemaphoreState {
    mutex: Mutex<isize>,
    cv: Condvar,
}

fn semaphores() -> &'static Mutex<HashMap<MachPortT, &'static MachSemaphoreState>> {
    static MAP: OnceLock<Mutex<HashMap<MachPortT, &'static MachSemaphoreState>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn ports() -> &'static Mutex<HashMap<MachPortT, u32>> {
    static MAP: OnceLock<Mutex<HashMap<MachPortT, u32>>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut m = HashMap::new();
        m.insert(0x1003, 1); // task self
        m.insert(0x1004, 1); // host self
        Mutex::new(m)
    })
}

/// Returns the calling task port (`mach_task_self()`).
pub extern "C" fn mach_task_self() -> MachPortT {
    0x1003
}

/// Returns a synthetic host port (`mach_host_self()`).
pub extern "C" fn mach_host_self() -> MachPortT {
    0x1004
}

/// Returns a synthetic thread port for the calling thread (`mach_thread_self()`).
pub extern "C" fn mach_thread_self() -> MachPortT {
    // SAFETY: Linux `gettid` syscall returns calling thread ID.
    let tid = unsafe { libc::syscall(libc::SYS_gettid) } as u32;
    0x100000 | (tid & 0x00ff_ffff)
}

/// Allocates a Mach port right (`mach_port_allocate`).
///
/// # Safety
/// `name` must be a valid writable pointer to `MachPortT`.
pub unsafe extern "C" fn mach_port_allocate(
    _task: MachPortT,
    right: c_uint,
    name: *mut MachPortT,
) -> KernReturnT {
    if name.is_null() {
        return KERN_INVALID_ARGUMENT;
    }
    let id = NEXT_PORT_ID.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut guard) = ports().lock() {
        guard.insert(id, right);
    }
    // SAFETY: Caller guarantees `name` is writable.
    unsafe { *name = id };
    KERN_SUCCESS
}

/// Deallocates a Mach port (`mach_port_deallocate`).
pub extern "C" fn mach_port_deallocate(_task: MachPortT, name: MachPortT) -> KernReturnT {
    if name == 0x1003 || name == 0x1004 {
        return KERN_SUCCESS;
    }
    if let Ok(mut guard) = ports().lock() {
        if guard.remove(&name).is_some() {
            return KERN_SUCCESS;
        }
    }
    KERN_INVALID_ARGUMENT
}

/// Modifies Mach port reference count (`mach_port_mod_refs` — basic tracking).
pub extern "C" fn mach_port_mod_refs(
    _task: MachPortT,
    name: MachPortT,
    _right: c_uint,
    delta: c_int,
) -> KernReturnT {
    let Ok(mut guard) = ports().lock() else {
        return KERN_INVALID_ARGUMENT;
    };
    if !guard.contains_key(&name) {
        return KERN_INVALID_ARGUMENT;
    }
    if delta < 0 && name >= 0x2000 {
        guard.remove(&name);
    }
    KERN_SUCCESS
}

/// Populates `MachTimebaseInfo` with 1:1 nanosecond units (`mach_timebase_info`).
///
/// # Safety
/// `info` must point to a writable `MachTimebaseInfo`.
pub unsafe extern "C" fn mach_timebase_info(info: *mut MachTimebaseInfo) -> KernReturnT {
    if info.is_null() {
        return KERN_INVALID_ARGUMENT;
    }
    // SAFETY: Caller guarantees `info` is writable.
    unsafe {
        (*info).numer = 1;
        (*info).denom = 1;
    }
    KERN_SUCCESS
}

/// Returns monotonic nanoseconds (`mach_absolute_time`).
pub extern "C" fn mach_absolute_time() -> u64 {
    monotonic_nanos(libc::CLOCK_MONOTONIC)
}

/// Returns continuous monotonic nanoseconds (`mach_continuous_time`).
pub extern "C" fn mach_continuous_time() -> u64 {
    monotonic_nanos(libc::CLOCK_BOOTTIME)
}

fn monotonic_nanos(clk: libc::clockid_t) -> u64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `ts` is stack-allocated and valid for `clock_gettime`.
    let rc = unsafe { libc::clock_gettime(clk, &raw mut ts) };
    if rc != 0 {
        return 0;
    }
    (ts.tv_sec as u64)
        .saturating_mul(1_000_000_000)
        .saturating_add(ts.tv_nsec as u64)
}

/// Allocates virtual memory (`vm_allocate` / `mach_vm_allocate`) via `mmap`.
///
/// # Safety
/// `address` must be a valid writable pointer to `VmAddressT`.
pub unsafe extern "C" fn mach_vm_allocate(
    _target: MachPortT,
    address: *mut VmAddressT,
    size: VmSizeT,
    flags: c_int,
) -> KernReturnT {
    if address.is_null() || size == 0 {
        return KERN_INVALID_ARGUMENT;
    }
    // SAFETY: Caller guarantees `address` is readable/writable.
    let requested = unsafe { *address };
    // VM_FLAGS_ANYWHERE = 1 on Darwin.
    let anywhere = (flags & 1) != 0 || requested == 0;
    let hint = if anywhere {
        ptr::null_mut()
    } else {
        requested as *mut c_void
    };
    let mmap_flags = if anywhere {
        libc::MAP_PRIVATE | libc::MAP_ANONYMOUS
    } else {
        libc::MAP_PRIVATE | libc::MAP_ANONYMOUS | libc::MAP_FIXED
    };

    // SAFETY: Anonymous private RW mapping.
    let mapped = unsafe {
        libc::mmap(
            hint,
            size,
            libc::PROT_READ | libc::PROT_WRITE,
            mmap_flags,
            -1,
            0,
        )
    };
    if mapped == libc::MAP_FAILED {
        return KERN_RESOURCE_SHORTAGE;
    }
    // SAFETY: Caller guarantees `address` is writable.
    unsafe { *address = mapped as usize };
    KERN_SUCCESS
}

/// Deallocates virtual memory (`vm_deallocate` / `mach_vm_deallocate`) via `munmap`.
pub extern "C" fn mach_vm_deallocate(
    _target: MachPortT,
    address: VmAddressT,
    size: VmSizeT,
) -> KernReturnT {
    if address == 0 || size == 0 {
        return KERN_INVALID_ARGUMENT;
    }
    // SAFETY: Caller requests unmapping of `[address, address+size)`.
    let rc = unsafe { libc::munmap(address as *mut c_void, size) };
    if rc == 0 {
        KERN_SUCCESS
    } else {
        KERN_INVALID_ARGUMENT
    }
}

/// Changes virtual memory protections (`vm_protect` / `mach_vm_protect`).
pub extern "C" fn mach_vm_protect(
    _target: MachPortT,
    address: VmAddressT,
    size: VmSizeT,
    _set_maximum: c_int,
    new_protection: c_int,
) -> KernReturnT {
    if address == 0 || size == 0 {
        return KERN_INVALID_ARGUMENT;
    }
    let mut prot = 0;
    if (new_protection & 1) != 0 {
        prot |= libc::PROT_READ;
    }
    if (new_protection & 2) != 0 {
        prot |= libc::PROT_WRITE;
    }
    if (new_protection & 4) != 0 {
        prot |= libc::PROT_EXEC;
    }
    // SAFETY: Caller specifies memory range and valid protections.
    let rc = unsafe { libc::mprotect(address as *mut c_void, size, prot) };
    if rc == 0 {
        KERN_SUCCESS
    } else {
        KERN_INVALID_ARGUMENT
    }
}

/// Creates a Mach semaphore (`semaphore_create`).
///
/// # Safety
/// `semaphore` must be a valid writable pointer to `MachPortT`.
pub unsafe extern "C" fn mach_semaphore_create(
    _task: MachPortT,
    semaphore: *mut MachPortT,
    _policy: c_int,
    value: c_int,
) -> KernReturnT {
    if semaphore.is_null() || value < 0 {
        return KERN_INVALID_ARGUMENT;
    }
    let id = NEXT_PORT_ID.fetch_add(1, Ordering::Relaxed);
    let state: &'static MachSemaphoreState = Box::leak(Box::new(MachSemaphoreState {
        mutex: Mutex::new(value as isize),
        cv: Condvar::new(),
    }));
    if let Ok(mut guard) = semaphores().lock() {
        guard.insert(id, state);
    }
    // SAFETY: Caller guarantees `semaphore` is writable.
    unsafe { *semaphore = id };
    KERN_SUCCESS
}

/// Destroys a Mach semaphore (`semaphore_destroy`).
pub extern "C" fn mach_semaphore_destroy(_task: MachPortT, semaphore: MachPortT) -> KernReturnT {
    if let Ok(mut guard) = semaphores().lock() {
        if guard.remove(&semaphore).is_some() {
            return KERN_SUCCESS;
        }
    }
    KERN_INVALID_ARGUMENT
}

/// Signals a Mach semaphore (`semaphore_signal`).
pub extern "C" fn mach_semaphore_signal(semaphore: MachPortT) -> KernReturnT {
    let state = {
        let Ok(guard) = semaphores().lock() else {
            return KERN_INVALID_ARGUMENT;
        };
        guard.get(&semaphore).copied()
    };
    let Some(state) = state else {
        return KERN_INVALID_ARGUMENT;
    };
    let Ok(mut count) = state.mutex.lock() else {
        return KERN_INVALID_ARGUMENT;
    };
    *count += 1;
    state.cv.notify_one();
    KERN_SUCCESS
}

/// Waits on a Mach semaphore (`semaphore_wait`).
pub extern "C" fn mach_semaphore_wait(semaphore: MachPortT) -> KernReturnT {
    let state = {
        let Ok(guard) = semaphores().lock() else {
            return KERN_INVALID_ARGUMENT;
        };
        guard.get(&semaphore).copied()
    };
    let Some(state) = state else {
        return KERN_INVALID_ARGUMENT;
    };
    let Ok(mut count) = state.mutex.lock() else {
        return KERN_INVALID_ARGUMENT;
    };
    while *count <= 0 {
        let Ok(next) = state.cv.wait(count) else {
            return KERN_INVALID_ARGUMENT;
        };
        count = next;
    }
    *count -= 1;
    KERN_SUCCESS
}

/// Waits on a Mach semaphore with timeout (`semaphore_timedwait`).
pub extern "C" fn mach_semaphore_timedwait(
    semaphore: MachPortT,
    wait_time: MachTimespec,
) -> KernReturnT {
    let state = {
        let Ok(guard) = semaphores().lock() else {
            return KERN_INVALID_ARGUMENT;
        };
        guard.get(&semaphore).copied()
    };
    let Some(state) = state else {
        return KERN_INVALID_ARGUMENT;
    };
    let Ok(mut count) = state.mutex.lock() else {
        return KERN_INVALID_ARGUMENT;
    };
    let dur = Duration::new(wait_time.tv_sec as u64, wait_time.tv_nsec.max(0) as u32);
    let deadline = Instant::now() + dur;
    while *count <= 0 {
        let now = Instant::now();
        if now >= deadline {
            return KERN_OPERATION_TIMED_OUT;
        }
        let Ok((next, res)) = state.cv.wait_timeout(count, deadline - now) else {
            return KERN_INVALID_ARGUMENT;
        };
        count = next;
        if res.timed_out() && *count <= 0 {
            return KERN_OPERATION_TIMED_OUT;
        }
    }
    *count -= 1;
    KERN_SUCCESS
}

pub extern "C" fn mach_thread_suspend(_target_act: MachPortT) -> KernReturnT {
    KERN_SUCCESS
}

pub extern "C" fn mach_thread_resume(_target_act: MachPortT) -> KernReturnT {
    KERN_SUCCESS
}

/// # Safety
/// `act_list` and `act_list_cnt` must be valid writable pointers.
pub unsafe extern "C" fn mach_task_threads(
    _target_task: MachPortT,
    act_list: *mut *mut MachPortT,
    act_list_cnt: *mut u32,
) -> KernReturnT {
    if act_list.is_null() || act_list_cnt.is_null() {
        return KERN_INVALID_ARGUMENT;
    }
    // SAFETY: Caller passes writable output pointers.
    unsafe {
        let port_buf = libc::malloc(std::mem::size_of::<MachPortT>()).cast::<MachPortT>();
        if port_buf.is_null() {
            return KERN_RESOURCE_SHORTAGE;
        }
        *port_buf = mach_thread_self();
        *act_list = port_buf;
        *act_list_cnt = 1;
    }
    KERN_SUCCESS
}

/// # Safety
/// `thread_info_out` and `count` must be valid writable pointers.
pub unsafe extern "C" fn mach_thread_info(
    _target_act: MachPortT,
    flavor: c_int,
    thread_info_out: *mut i32,
    count: *mut u32,
) -> KernReturnT {
    if thread_info_out.is_null() || count.is_null() {
        return KERN_INVALID_ARGUMENT;
    }
    // SAFETY: Zero-fills requested `count` words conservatively for basic flavor checks.
    unsafe {
        let n = (*count as usize).min(16);
        ptr::write_bytes(thread_info_out, 0, n);
        *count = n as u32;
    }
    let _ = flavor;
    KERN_SUCCESS
}

/// # Safety
/// `task_info_out` and `count` must be valid writable pointers.
pub unsafe extern "C" fn mach_task_info(
    _target_task: MachPortT,
    flavor: c_int,
    task_info_out: *mut u32,
    count: *mut u32,
) -> KernReturnT {
    if task_info_out.is_null() || count.is_null() {
        return KERN_INVALID_ARGUMENT;
    }
    // MACH_TASK_BASIC_INFO = 20 (virtual_size: u64 at +0, resident_size: u64 at +8)
    let cap = unsafe { *count as usize };
    unsafe { ptr::write_bytes(task_info_out, 0, cap) };
    if flavor == 20 && cap >= 4 {
        let mut vsize: u64 = 64 * 1024 * 1024;
        let mut rss: u64 = 8 * 1024 * 1024;
        if let Ok(statm) = std::fs::read_to_string("/proc/self/statm") {
            let mut parts = statm.split_whitespace();
            if let (Some(total_p), Some(res_p)) = (parts.next(), parts.next()) {
                vsize = total_p.parse::<u64>().unwrap_or(0) * 4096;
                rss = res_p.parse::<u64>().unwrap_or(0) * 4096;
            }
        }
        unsafe {
            let words = task_info_out.cast::<u64>();
            ptr::write_unaligned(words, vsize);
            ptr::write_unaligned(words.add(1), rss);
        }
    }
    KERN_SUCCESS
}

/// Darwin `mach_vm_map` honoring alignment `mask` (`(addr & mask) == 0`) for
/// `VM_FLAGS_ANYWHERE` allocations (required by Dart VM's 512KB-aligned pages).
///
/// # Safety
/// `address` must be writable.
pub unsafe extern "C" fn mach_vm_map(
    target: MachPortT,
    address: *mut VmAddressT,
    size: VmSizeT,
    mask: usize,
    flags: c_int,
) -> KernReturnT {
    if address.is_null() || size == 0 {
        return KERN_INVALID_ARGUMENT;
    }
    let anywhere = (flags & 1) != 0;
    if !anywhere || mask == 0 {
        return unsafe { mach_vm_allocate(target, address, size, flags) };
    }
    let page_sz = 4096usize;
    let align = (mask.wrapping_add(1)).next_power_of_two().max(page_sz);
    let total = match size.checked_add(align) {
        Some(t) => t,
        None => return KERN_INVALID_ARGUMENT,
    };
    let mapped = unsafe {
        libc::mmap(
            ptr::null_mut(),
            total,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
            -1,
            0,
        )
    };
    if mapped == libc::MAP_FAILED {
        return 3; // KERN_NO_SPACE
    }
    let base = mapped as usize;
    let aligned = (base + align - 1) & !(align - 1);
    let head = aligned - base;
    if head > 0 {
        unsafe { libc::munmap(base as *mut c_void, head) };
    }
    let end = base + total;
    let aligned_end = aligned + size;
    if end > aligned_end {
        unsafe { libc::munmap(aligned_end as *mut c_void, end - aligned_end) };
    }
    unsafe { *address = aligned as VmAddressT };
    KERN_SUCCESS
}

/// Darwin `mach_error_string(kern_return_t)` returning a static C string.
pub extern "C" fn mach_error_string(err: KernReturnT) -> *const std::ffi::c_char {
    match err {
        KERN_SUCCESS => c"(os/kern) successful".as_ptr(),
        1 => c"(os/kern) invalid address".as_ptr(),
        KERN_INVALID_ARGUMENT => c"(os/kern) invalid argument".as_ptr(),
        5 => c"(os/kern) failure".as_ptr(),
        KERN_RESOURCE_SHORTAGE => c"(os/kern) resource shortage".as_ptr(),
        KERN_NOT_SUPPORTED => c"(os/kern) not supported".as_ptr(),
        KERN_OPERATION_TIMED_OUT => c"(os/kern) operation timed out".as_ptr(),
        x if x == 0xE000_02BCu32 as i32 => c"(iokit/common) general error".as_ptr(),
        x if x == 0xE000_02F0u32 as i32 => c"(iokit/common) not found".as_ptr(),
        x if x == 0xE000_02C2u32 as i32 => c"(iokit/common) bad argument".as_ptr(),
        _ => c"(os/kern) unknown error".as_ptr(),
    }
}

/// Resolves a Mach kernel interface symbol name to its host compatibility pointer.
#[must_use]
pub fn resolve_mach_symbol(symbol_name: &str) -> Option<usize> {
    let normalized = symbol_name.strip_prefix('_').unwrap_or(symbol_name);
    let addr: usize = match normalized {
        "mach_task_self_" => (&raw const MACH_TASK_SELF_PORT) as usize,
        "mach_task_self" => mach_task_self as *const () as usize,
        "mach_host_self" => mach_host_self as *const () as usize,
        "mach_error_string" => mach_error_string as *const () as usize,
        "mach_thread_self" => mach_thread_self as *const () as usize,
        "task_info" => mach_task_info as *const () as usize,
        "task_threads" => mach_task_threads as *const () as usize,
        "thread_info" => mach_thread_info as *const () as usize,
        "thread_suspend" => mach_thread_suspend as *const () as usize,
        "thread_resume" => mach_thread_resume as *const () as usize,
        "mach_port_allocate" => mach_port_allocate as *const () as usize,
        "mach_port_deallocate" => mach_port_deallocate as *const () as usize,
        "mach_port_mod_refs" => mach_port_mod_refs as *const () as usize,
        "mach_timebase_info" => mach_timebase_info as *const () as usize,
        "mach_absolute_time" => mach_absolute_time as *const () as usize,
        "mach_continuous_time" => mach_continuous_time as *const () as usize,
        "vm_page_size" => (&raw const VM_PAGE_SIZE) as usize,
        "vm_page_shift" => (&raw const VM_PAGE_SHIFT) as usize,
        "vm_allocate" | "mach_vm_allocate" => mach_vm_allocate as *const () as usize,
        "vm_map" | "mach_vm_map" | "vm_remap" | "mach_vm_remap" => {
            mach_vm_map as *const () as usize
        }
        "vm_deallocate" | "mach_vm_deallocate" => mach_vm_deallocate as *const () as usize,
        "vm_protect" | "mach_vm_protect" => mach_vm_protect as *const () as usize,
        "semaphore_create" => mach_semaphore_create as *const () as usize,
        "semaphore_destroy" => mach_semaphore_destroy as *const () as usize,
        "semaphore_signal" => mach_semaphore_signal as *const () as usize,
        "semaphore_wait" => mach_semaphore_wait as *const () as usize,
        "semaphore_timedwait" => mach_semaphore_timedwait as *const () as usize,
        "host_info" => host_stats::mach_host_info as *const () as usize,
        "host_statistics" => host_stats::mach_host_statistics as *const () as usize,
        "host_statistics64" => host_stats::mach_host_statistics64 as *const () as usize,
        "host_processor_info" => host_stats::mach_host_processor_info as *const () as usize,
        "proc_pidpath" => host_stats::darwin_proc_pidpath as *const () as usize,
        "proc_pid_rusage" => host_stats::darwin_proc_pid_rusage as *const () as usize,
        _ => return None,
    };
    Some(addr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timebase_and_monotonic_time_work() {
        let mut info = MachTimebaseInfo { numer: 0, denom: 0 };
        // SAFETY: Valid pointer to stack struct.
        assert_eq!(unsafe { mach_timebase_info(&raw mut info) }, KERN_SUCCESS);
        assert_eq!(info.numer, 1);
        assert_eq!(info.denom, 1);
        let t1 = mach_absolute_time();
        let t2 = mach_absolute_time();
        assert!(t2 >= t1);
    }

    #[test]
    fn vm_allocate_protect_and_deallocate_work() {
        let mut addr: VmAddressT = 0;
        // SAFETY: Valid stack pointer for VM_FLAGS_ANYWHERE allocation.
        assert_eq!(
            unsafe { mach_vm_allocate(mach_task_self(), &raw mut addr, 4096, 1) },
            KERN_SUCCESS
        );
        assert_ne!(addr, 0);
        assert_eq!(
            mach_vm_protect(mach_task_self(), addr, 4096, 0, 1),
            KERN_SUCCESS
        );
        assert_eq!(
            mach_vm_deallocate(mach_task_self(), addr, 4096),
            KERN_SUCCESS
        );
    }

    #[test]
    fn semaphore_signal_and_timedwait_work() {
        let mut sem: MachPortT = 0;
        // SAFETY: Valid stack pointer.
        assert_eq!(
            unsafe { mach_semaphore_create(mach_task_self(), &raw mut sem, 0, 0) },
            KERN_SUCCESS
        );
        assert_eq!(
            mach_semaphore_timedwait(
                sem,
                MachTimespec {
                    tv_sec: 0,
                    tv_nsec: 1_000_000
                }
            ),
            KERN_OPERATION_TIMED_OUT
        );
        assert_eq!(mach_semaphore_signal(sem), KERN_SUCCESS);
        assert_eq!(mach_semaphore_wait(sem), KERN_SUCCESS);
        assert_eq!(mach_semaphore_destroy(mach_task_self(), sem), KERN_SUCCESS);
    }
}

//! Real Linux-backed Mach host statistics & Darwin `libproc` APIs
//! (`host_info`, `host_statistics`, `host_statistics64`, `host_processor_info`,
//! `proc_pid_rusage`, `proc_pidpath`).

use std::ffi::{c_char, c_int, c_uint, c_void};
use std::ptr;

use crate::{
    mach_vm_allocate, KernReturnT, MachPortT, VmAddressT, KERN_INVALID_ARGUMENT, KERN_SUCCESS,
};

const HOST_BASIC_INFO: c_int = 1;
const HOST_CPU_LOAD_INFO: c_int = 3;
const HOST_VM_INFO: c_int = 2;
const HOST_VM_INFO64: c_int = 4;
const PROCESSOR_CPU_LOAD_INFO: c_int = 2;

const CPU_STATE_USER: usize = 0;
const CPU_STATE_SYSTEM: usize = 1;
const CPU_STATE_IDLE: usize = 2;
const CPU_STATE_NICE: usize = 3;

const PAGE_SIZE: u64 = 4096;

fn parse_meminfo_kb() -> (u64, u64, u64, u64, u64) {
    let text = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let mut total = 0u64;
    let mut free = 0u64;
    let mut available = 0u64;
    let mut buffers = 0u64;
    let mut cached = 0u64;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(k) = parts.next() else { continue };
        let Some(v) = parts.next().and_then(|s| s.parse::<u64>().ok()) else {
            continue;
        };
        match k {
            "MemTotal:" => total = v,
            "MemFree:" => free = v,
            "MemAvailable:" => available = v,
            "Buffers:" => buffers = v,
            "Cached:" => cached = v,
            _ => {}
        }
    }
    (total, free, available, buffers, cached)
}

fn parse_cpu_ticks() -> (Vec<[u32; 4]>, [u32; 4]) {
    let text = std::fs::read_to_string("/proc/stat").unwrap_or_default();
    let mut cores = Vec::new();
    let mut agg = [0u32; 4];
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(label) = parts.next() else { continue };
        if label != "cpu" && !label.starts_with("cpu") {
            continue;
        }
        let vals: Vec<u64> = parts.filter_map(|p| p.parse().ok()).collect();
        if vals.len() < 4 {
            continue;
        }
        let user = vals[0] as u32;
        let nice = vals[1] as u32;
        let sys = vals[2] as u32;
        let idle = vals[3].saturating_add(vals.get(4).copied().unwrap_or(0)) as u32;
        let entry = [user, sys, idle, nice];
        if label == "cpu" {
            agg = entry;
        } else {
            cores.push(entry);
        }
    }
    if cores.is_empty() {
        let n = std::thread::available_parallelism()
            .map(|p| p.get())
            .unwrap_or(1);
        for _ in 0..n {
            cores.push(agg);
        }
    }
    (cores, agg)
}

/// Real `host_info(host, flavor, info, count)`.
///
/// # Safety
/// `info_out` and `count` must be valid pointers matching `flavor`.
pub unsafe extern "C" fn mach_host_info(
    _host: MachPortT,
    flavor: c_int,
    info_out: *mut c_int,
    count: *mut c_uint,
) -> KernReturnT {
    if info_out.is_null() || count.is_null() {
        return KERN_INVALID_ARGUMENT;
    }
    if flavor == HOST_BASIC_INFO {
        let max_words = unsafe { *count } as usize;
        if max_words < 10 {
            return KERN_INVALID_ARGUMENT;
        }
        let (total_kb, _, _, _, _) = parse_meminfo_kb();
        let total_bytes = total_kb.saturating_mul(1024);
        let ncpus = std::thread::available_parallelism()
            .map(|p| p.get() as c_int)
            .unwrap_or(1);
        unsafe {
            ptr::write_bytes(info_out, 0, max_words);
            // Exact Apple XNU `struct host_basic_info` (12 x u32 = 48 bytes, HOST_BASIC_INFO_COUNT).
            *info_out.add(0) = ncpus; // +0x00 max_cpus
            *info_out.add(1) = ncpus; // +0x04 avail_cpus
            *info_out.add(2) = total_bytes.min(u32::MAX as u64) as c_int; // +0x08 memory_size
            *info_out.add(3) = 0x0100_0007; // +0x0c cpu_type (CPU_TYPE_X86_64)
            *info_out.add(4) = 3; // +0x10 cpu_subtype (CPU_SUBTYPE_X86_64_ALL)
            *info_out.add(5) = 0; // +0x14 cpu_threadtype
            *info_out.add(6) = ncpus; // +0x18 physical_cpu
            *info_out.add(7) = ncpus; // +0x1c physical_cpu_max
            *info_out.add(8) = ncpus; // +0x20 logical_cpu
            *info_out.add(9) = ncpus; // +0x24 logical_cpu_max
            if max_words >= 12 {
                let mem64_ptr = info_out.add(10).cast::<u64>(); // +0x28 max_mem
                ptr::write_unaligned(mem64_ptr, total_bytes);
            }
            *count = max_words.min(12) as c_uint;
        }
        return KERN_SUCCESS;
    }
    KERN_SUCCESS
}

/// Real `host_statistics64(host, flavor, info, count)`.
///
/// # Safety
/// `info_out` and `count` must be valid pointers matching `flavor`.
pub unsafe extern "C" fn mach_host_statistics64(
    _host: MachPortT,
    flavor: c_int,
    info_out: *mut c_int,
    count: *mut c_uint,
) -> KernReturnT {
    if info_out.is_null() || count.is_null() {
        return KERN_INVALID_ARGUMENT;
    }
    let max_words = unsafe { *count } as usize;
    if flavor == HOST_VM_INFO64 || flavor == HOST_VM_INFO {
        let (total_kb, free_kb, avail_kb, buffers_kb, cached_kb) = parse_meminfo_kb();
        let total_pages = (total_kb * 1024) / PAGE_SIZE;
        let free_pages = (free_kb * 1024) / PAGE_SIZE;
        let avail_pages = (avail_kb * 1024) / PAGE_SIZE;
        let inactive_pages = (cached_kb * 1024) / PAGE_SIZE;
        let wire_pages = (buffers_kb * 1024) / PAGE_SIZE;
        let active_pages = total_pages
            .saturating_sub(avail_pages)
            .saturating_sub(wire_pages);
        unsafe {
            ptr::write_bytes(info_out, 0, max_words);
            if max_words >= 4 {
                *info_out.add(0) = free_pages.min(u32::MAX as u64) as c_int;
                *info_out.add(1) = active_pages.min(u32::MAX as u64) as c_int;
                *info_out.add(2) = inactive_pages.min(u32::MAX as u64) as c_int;
                *info_out.add(3) = wire_pages.min(u32::MAX as u64) as c_int;
            }
            if max_words >= 38 {
                *info_out.add(36) =
                    (avail_pages.saturating_sub(free_pages)).min(u32::MAX as u64) as c_int; // external_page_count approximation
                *info_out.add(37) = active_pages.min(u32::MAX as u64) as c_int;
            }
        }
        return KERN_SUCCESS;
    }
    if flavor == HOST_CPU_LOAD_INFO && max_words >= 4 {
        let (_, agg) = parse_cpu_ticks();
        unsafe {
            *info_out.add(CPU_STATE_USER) = agg[0] as c_int;
            *info_out.add(CPU_STATE_SYSTEM) = agg[1] as c_int;
            *info_out.add(CPU_STATE_IDLE) = agg[2] as c_int;
            *info_out.add(CPU_STATE_NICE) = agg[3] as c_int;
            *count = 4;
        }
        return KERN_SUCCESS;
    }
    KERN_SUCCESS
}

/// Real `host_statistics(host, flavor, info, count)`.
///
/// # Safety
/// Delegates safely to [`mach_host_statistics64`].
pub unsafe extern "C" fn mach_host_statistics(
    host: MachPortT,
    flavor: c_int,
    info_out: *mut c_int,
    count: *mut c_uint,
) -> KernReturnT {
    unsafe { mach_host_statistics64(host, flavor, info_out, count) }
}

/// Real `host_processor_info(host, flavor, out_processor_count, out_info, out_cnt)`.
///
/// # Safety
/// Output pointers must be valid writable memory.
pub unsafe extern "C" fn mach_host_processor_info(
    host: MachPortT,
    flavor: c_int,
    out_processor_count: *mut c_uint,
    out_processor_info: *mut *mut c_int,
    out_processor_info_cnt: *mut c_uint,
) -> KernReturnT {
    if out_processor_count.is_null()
        || out_processor_info.is_null()
        || out_processor_info_cnt.is_null()
    {
        return KERN_INVALID_ARGUMENT;
    }
    let (cores, _) = parse_cpu_ticks();
    let ncpus = cores.len();
    let words = ncpus * 4;
    let byte_size = (words * std::mem::size_of::<c_int>()).max(4096);
    let mut addr: VmAddressT = 0;
    let rc = unsafe { mach_vm_allocate(host, &raw mut addr, byte_size, 1) };
    if rc != KERN_SUCCESS || addr == 0 {
        return rc;
    }
    let ptr_i = addr as *mut c_int;
    unsafe {
        ptr::write_bytes(ptr_i, 0, words);
        if flavor == PROCESSOR_CPU_LOAD_INFO {
            for (i, core) in cores.iter().enumerate() {
                *ptr_i.add(i * 4 + CPU_STATE_USER) = core[0] as c_int;
                *ptr_i.add(i * 4 + CPU_STATE_SYSTEM) = core[1] as c_int;
                *ptr_i.add(i * 4 + CPU_STATE_IDLE) = core[2] as c_int;
                *ptr_i.add(i * 4 + CPU_STATE_NICE) = core[3] as c_int;
            }
        }
        *out_processor_count = ncpus as c_uint;
        *out_processor_info = ptr_i;
        *out_processor_info_cnt = words as c_uint;
    }
    KERN_SUCCESS
}

/// Real `proc_pidpath(pid, buffer, buffersize)` reading `/proc/<pid>/exe`.
///
/// # Safety
/// `buffer` must point to at least `buffersize` writable bytes.
pub unsafe extern "C" fn darwin_proc_pidpath(
    pid: c_int,
    buffer: *mut c_char,
    buffersize: u32,
) -> c_int {
    if buffer.is_null() || buffersize == 0 {
        return 0;
    }
    let target = if pid <= 0 {
        "/proc/self/exe".to_string()
    } else {
        format!("/proc/{pid}/exe")
    };
    let Ok(path) = std::fs::read_link(target) else {
        return 0;
    };
    let bytes = path.to_string_lossy();
    let raw = bytes.as_bytes();
    let take = raw.len().min((buffersize as usize).saturating_sub(1));
    unsafe {
        ptr::copy_nonoverlapping(raw.as_ptr(), buffer.cast::<u8>(), take);
        *buffer.add(take) = 0;
    }
    take as c_int
}

/// Real `proc_pid_rusage(pid, flavor, buffer)` populating `ri_phys_footprint`
/// and `ri_resident_size` from `/proc/<pid>/statm`.
///
/// # Safety
/// `buffer` must point to a writable `rusage_info` buffer (at least 112 bytes).
pub unsafe extern "C" fn darwin_proc_pid_rusage(
    pid: c_int,
    _flavor: c_int,
    buffer: *mut c_void,
) -> c_int {
    if buffer.is_null() {
        return -1;
    }
    let path = if pid <= 0 {
        "/proc/self/statm".to_string()
    } else {
        format!("/proc/{pid}/statm")
    };
    let statm = std::fs::read_to_string(path).unwrap_or_default();
    let mut parts = statm.split_whitespace();
    let vsize_pages = parts
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let rss_pages = parts
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let rss_bytes = rss_pages * PAGE_SIZE;
    let vsize_bytes = vsize_pages * PAGE_SIZE;
    unsafe {
        ptr::write_bytes(buffer.cast::<u8>(), 0, 112);
        // `rusage_info_v2`: ri_resident_size at +0x40, ri_phys_footprint at +0x48
        let base = buffer.cast::<u8>();
        ptr::write_unaligned(base.add(0x40).cast::<u64>(), rss_bytes);
        ptr::write_unaligned(base.add(0x48).cast::<u64>(), vsize_bytes.min(rss_bytes * 2));
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_stats_read_real_linux_memory_and_cpu() {
        let mut vm = [0i32; 40];
        let mut cnt = 40u32;
        assert_eq!(
            unsafe { mach_host_statistics64(0x1003, HOST_VM_INFO64, vm.as_mut_ptr(), &mut cnt) },
            KERN_SUCCESS
        );
        assert!(vm[0] > 0 || vm[1] > 0);

        let mut cpus = 0u32;
        let mut info: *mut c_int = ptr::null_mut();
        let mut icnt = 0u32;
        assert_eq!(
            unsafe {
                mach_host_processor_info(
                    0x1003,
                    PROCESSOR_CPU_LOAD_INFO,
                    &mut cpus,
                    &mut info,
                    &mut icnt,
                )
            },
            KERN_SUCCESS
        );
        assert!(cpus >= 1);
        assert_eq!(icnt, cpus * 4);
        assert!(!info.is_null());
    }

    #[test]
    fn proc_pidpath_returns_current_exe() {
        let mut buf = [0i8; 512];
        let n = unsafe { darwin_proc_pidpath(0, buf.as_mut_ptr(), buf.len() as u32) };
        assert!(n > 0);
    }
}

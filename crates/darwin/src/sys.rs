//! Darwin system metadata (`sysctl`, `sysctlbyname`, `uname`, `_NSGetExecutablePath`).

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::ptr;
use std::sync::{Mutex, OnceLock};

use crate::errno::{set_darwin_errno, DARWIN_ENOSYS};

static EXEC_PATH: OnceLock<Mutex<String>> = OnceLock::new();

/// Records the guest executable path for `_NSGetExecutablePath`.
pub fn set_guest_executable_path(path: impl Into<String>) {
    let lock = EXEC_PATH.get_or_init(|| Mutex::new(String::new()));
    if let Ok(mut guard) = lock.lock() {
        *guard = path.into();
    }
}

/// Returns the recorded guest Mach-O executable path, if any.
#[must_use]
pub fn guest_executable_path() -> Option<String> {
    EXEC_PATH
        .get()
        .and_then(|m| m.lock().ok().map(|g| g.clone()))
        .filter(|s| !s.is_empty())
}

/// Darwin `_NSGetExecutablePath(char *buf, uint32_t *bufsize)`.
///
/// # Safety
/// `bufsize` must be non-null; if `*bufsize > 0`, `buf` must be writable for `*bufsize` bytes.
pub unsafe extern "C" fn darwin_ns_get_executable_path(
    buf: *mut c_char,
    bufsize: *mut u32,
) -> c_int {
    if bufsize.is_null() {
        return -1;
    }
    let path_str = EXEC_PATH
        .get()
        .and_then(|m| m.lock().ok().map(|g| g.clone()))
        .unwrap_or_else(|| {
            std::env::current_exe()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|_| "/unknown".to_string())
        });
    let Ok(cstr) = CString::new(path_str) else {
        return -1;
    };
    let needed = cstr.as_bytes_with_nul().len() as u32;
    // SAFETY: `bufsize` is non-null.
    let cap = unsafe { *bufsize };
    if buf.is_null() || cap < needed {
        // SAFETY: Write required size back per Apple `_NSGetExecutablePath` spec.
        unsafe { *bufsize = needed };
        return -1;
    }
    // SAFETY: `buf` has at least `needed` writable bytes.
    unsafe {
        ptr::copy_nonoverlapping(cstr.as_ptr(), buf, needed as usize);
        *bufsize = needed;
    }
    0
}

/// Darwin `sysctlbyname(3)` handling common hardware/kernel queries.
///
/// # Safety
/// `name` must be a valid C string; output pointers must follow POSIX `sysctlbyname` contract.
pub unsafe extern "C" fn darwin_sysctlbyname(
    name: *const c_char,
    oldp: *mut c_void,
    oldlenp: *mut usize,
    _newp: *const c_void,
    _newlen: usize,
) -> c_int {
    if name.is_null() {
        set_darwin_errno(libc::EINVAL);
        return -1;
    }
    // SAFETY: Caller passes valid NUL-terminated string.
    let key = unsafe { CStr::from_ptr(name) }.to_string_lossy();

    match key.as_ref() {
        "hw.ncpu" | "hw.activecpu" | "hw.physicalcpu" | "hw.logicalcpu" | "hw.physicalcpu_max"
        | "hw.logicalcpu_max" => {
            let ncpu = std::thread::available_parallelism()
                .map(|n| n.get() as u32)
                .unwrap_or(1);
            write_sysctl_u32(ncpu, oldp, oldlenp)
        }
        "hw.pagesize" => write_sysctl_u32(4096, oldp, oldlenp),
        "hw.memsize" => {
            // SAFETY: `sysconf(_SC_PHYS_PAGES)` and `_SC_PAGESIZE` are thread-safe.
            let pages = unsafe { libc::sysconf(libc::_SC_PHYS_PAGES) }.max(1) as u64;
            let page_sz = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(4096) as u64;
            write_sysctl_u64(pages.saturating_mul(page_sz), oldp, oldlenp)
        }
        "kern.ostype" => write_sysctl_bytes(b"Darwin\0", oldp, oldlenp),
        "kern.osrelease" => write_sysctl_bytes(b"23.0.0\0", oldp, oldlenp),
        "hw.machine" => write_sysctl_bytes(b"x86_64\0", oldp, oldlenp),
        "hw.model" => write_sysctl_bytes(b"MacPro7,1\0", oldp, oldlenp),
        "hw.cputype" => write_sysctl_u32(0x0100_0007, oldp, oldlenp), // CPU_TYPE_X86_64
        "hw.cpusubtype" => write_sysctl_u32(3, oldp, oldlenp),        // CPU_SUBTYPE_X86_64_ALL
        "hw.cachelinesize" => write_sysctl_u64(64, oldp, oldlenp),
        "hw.byteorder" => write_sysctl_u32(1234, oldp, oldlenp),
        "hw.tbfrequency" => write_sysctl_u64(1_000_000_000, oldp, oldlenp),
        "machdep.cpu.brand_string" => {
            let mut brand = std::fs::read_to_string("/proc/cpuinfo")
                .ok()
                .and_then(|txt| {
                    txt.lines()
                        .find(|l| l.starts_with("model name"))
                        .and_then(|l| l.split_once(':'))
                        .map(|(_, v)| v.trim().to_string())
                })
                .unwrap_or_else(|| "x86_64 Processor".to_string());
            brand.push('\0');
            write_sysctl_bytes(brand.as_bytes(), oldp, oldlenp)
        }
        "machdep.cpu.vendor" => write_sysctl_bytes(b"GenuineIntel\0", oldp, oldlenp),
        "machdep.cpu.features" => write_sysctl_bytes(
            b"FPU SSE SSE2 SSE3 SSSE3 SSE4.1 SSE4.2 AVX1.0\0",
            oldp,
            oldlenp,
        ),
        "hw.optional.x86_64" => write_sysctl_u32(1, oldp, oldlenp),
        "hw.optional.sse4_1" | "hw.optional.sse4_2" | "hw.optional.avx1_0"
        | "hw.optional.avx2_0" | "hw.optional.fma" | "hw.optional.f16c" | "hw.optional.bmi1"
        | "hw.optional.bmi2" | "hw.optional.aes" | "hw.optional.popcnt" | "hw.optional.lzcnt" => {
            let flag = match key.as_ref() {
                "hw.optional.sse4_1" => "sse4_1",
                "hw.optional.sse4_2" => "sse4_2",
                "hw.optional.avx1_0" => "avx",
                "hw.optional.avx2_0" => "avx2",
                "hw.optional.fma" => "fma",
                "hw.optional.f16c" => "f16c",
                "hw.optional.bmi1" => "bmi1",
                "hw.optional.bmi2" => "bmi2",
                "hw.optional.aes" => "aes",
                "hw.optional.popcnt" => "popcnt",
                "hw.optional.lzcnt" => "abm",
                _ => "",
            };
            let has = std::fs::read_to_string("/proc/cpuinfo")
                .ok()
                .and_then(|txt| {
                    txt.lines()
                        .find(|l| l.starts_with("flags"))
                        .map(|l| l.split_whitespace().any(|w| w == flag))
                })
                .unwrap_or(false);
            write_sysctl_u32(u32::from(has), oldp, oldlenp)
        }
        other => {
            tracing::debug!("Unsupported sysctlbyname key: {other}");
            set_darwin_errno(libc::ENOENT);
            -1
        }
    }
}

/// Darwin `sysctl(3)` handling `CTL_KERN` / `CTL_HW` MIB queries.
///
/// # Safety
/// `name` must have `namelen` readable `c_int`s.
pub unsafe extern "C" fn darwin_sysctl(
    name: *const c_int,
    namelen: u32,
    oldp: *mut c_void,
    oldlenp: *mut usize,
    _newp: *const c_void,
    _newlen: usize,
) -> c_int {
    if name.is_null() || namelen < 2 {
        set_darwin_errno(libc::EINVAL);
        return -1;
    }
    // SAFETY: `name` has at least 2 entries.
    let mib = unsafe { std::slice::from_raw_parts(name, namelen as usize) };
    // CTL_KERN = 1, CTL_HW = 6
    match (mib[0], mib[1]) {
        (1, 1) => write_sysctl_bytes(b"Darwin\0", oldp, oldlenp), // KERN_OSTYPE
        (1, 2) => write_sysctl_bytes(b"23.0.0\0", oldp, oldlenp), // KERN_OSRELEASE
        (1, 10) => {
            // KERN_HOSTNAME
            let mut host = std::fs::read_to_string("/etc/hostname")
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|_| "linux".to_string());
            if host.is_empty() {
                host = "linux".to_string();
            }
            host.push('\0');
            write_sysctl_bytes(host.as_bytes(), oldp, oldlenp)
        }
        (1, 21) => {
            // KERN_BOOTTIME (struct timeval { tv_sec: i64, tv_usec: i64 })
            let btime: i64 = std::fs::read_to_string("/proc/stat")
                .ok()
                .and_then(|s| {
                    s.lines()
                        .find_map(|l| l.strip_prefix("btime ").and_then(|v| v.trim().parse().ok()))
                })
                .unwrap_or(0);
            let mut tv = [0u8; 16];
            tv[..8].copy_from_slice(&btime.to_ne_bytes());
            write_sysctl_bytes(&tv, oldp, oldlenp)
        }
        (6, 1) => write_sysctl_bytes(b"x86_64\0", oldp, oldlenp), // HW_MACHINE
        (6, 2) => {
            // HW_MODEL (real Linux DMI product name when readable)
            let mut model = std::fs::read_to_string("/sys/class/dmi/id/product_name")
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            if model.is_empty() {
                model = std::fs::read_to_string("/sys/class/dmi/id/board_name")
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
            }
            if model.is_empty() {
                model = "Linux x86_64".to_string();
            }
            model.push('\0');
            write_sysctl_bytes(model.as_bytes(), oldp, oldlenp)
        }
        (6, 3) => {
            // HW_NCPU
            let ncpu = std::thread::available_parallelism()
                .map(|n| n.get() as u32)
                .unwrap_or(1);
            write_sysctl_u32(ncpu, oldp, oldlenp)
        }
        (6, 7) => write_sysctl_u32(4096, oldp, oldlenp), // HW_PAGESIZE
        (6, 24) => {
            // HW_MEMSIZE (u64 bytes from /proc/meminfo)
            let mem_bytes: u64 = std::fs::read_to_string("/proc/meminfo")
                .ok()
                .and_then(|s| {
                    s.lines().find_map(|l| {
                        l.strip_prefix("MemTotal:")
                            .and_then(|rest| rest.split_whitespace().next())
                            .and_then(|kb| kb.parse::<u64>().ok())
                            .map(|kb| kb.saturating_mul(1024))
                    })
                })
                .unwrap_or(0);
            write_sysctl_bytes(&mem_bytes.to_ne_bytes(), oldp, oldlenp)
        }
        _ => {
            set_darwin_errno(DARWIN_ENOSYS);
            -1
        }
    }
}

fn write_sysctl_u32(val: u32, oldp: *mut c_void, oldlenp: *mut usize) -> c_int {
    write_sysctl_bytes(&val.to_ne_bytes(), oldp, oldlenp)
}

fn write_sysctl_u64(val: u64, oldp: *mut c_void, oldlenp: *mut usize) -> c_int {
    write_sysctl_bytes(&val.to_ne_bytes(), oldp, oldlenp)
}

fn write_sysctl_bytes(data: &[u8], oldp: *mut c_void, oldlenp: *mut usize) -> c_int {
    if oldlenp.is_null() {
        set_darwin_errno(libc::EINVAL);
        return -1;
    }
    // SAFETY: `oldlenp` is non-null.
    let cap = unsafe { *oldlenp };
    if oldp.is_null() {
        // SAFETY: Querying required length.
        unsafe { *oldlenp = data.len() };
        return 0;
    }
    if cap < data.len() {
        // SAFETY: Report required size and `ENOMEM` per sysctl contract.
        unsafe { *oldlenp = data.len() };
        set_darwin_errno(libc::ENOMEM);
        return -1;
    }
    // SAFETY: `oldp` has at least `data.len()` writable bytes.
    unsafe {
        ptr::copy_nonoverlapping(data.as_ptr(), oldp.cast::<u8>(), data.len());
        *oldlenp = data.len();
    }
    0
}

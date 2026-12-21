//! Darwin BSD/POSIX compatibility subsystem for Unloved.
//!
//! Provides Darwin-facing `libSystem` / `libSystem.B.dylib` C-ABI symbols and
//! flag/errno/struct translations backed by native Linux host facilities.

use std::cell::Cell;
use std::ffi::{c_char, c_int, c_uint, c_void, CStr};
use std::ptr;

use thiserror::Error;

/// Errors produced by Darwin compatibility operations.
#[derive(Debug, Error)]
pub enum DarwinError {
    #[error("Darwin compatibility operation is not yet implemented (Phase 3): {0}")]
    NotImplemented(&'static str),
}

// Darwin `errno` constants that differ numerically from Linux `x86_64`.
const DARWIN_EAGAIN: c_int = 35;
const DARWIN_EINPROGRESS: c_int = 36;
const DARWIN_EALREADY: c_int = 37;
const DARWIN_ENOTSOCK: c_int = 38;
const DARWIN_EOPNOTSUPP: c_int = 45;
const DARWIN_EADDRINUSE: c_int = 48;
const DARWIN_ECONNREFUSED: c_int = 61;
const DARWIN_ENAMETOOLONG: c_int = 63;
const DARWIN_ENOTEMPTY: c_int = 66;
const DARWIN_ENOSYS: c_int = 78;
const DARWIN_ETIMEDOUT: c_int = 60;

// Darwin `open(2)` flags (`<sys/fcntl.h>`).
const DARWIN_O_ACCMODE: c_int = 0x0003;
const DARWIN_O_APPEND: c_int = 0x0008;
const DARWIN_O_NONBLOCK: c_int = 0x0004;
const DARWIN_O_CREAT: c_int = 0x0200;
const DARWIN_O_TRUNC: c_int = 0x0400;
const DARWIN_O_EXCL: c_int = 0x0800;
const DARWIN_O_CLOEXEC: c_int = 0x0100_0000;

thread_local! {
    static DARWIN_ERRNO: Cell<c_int> = const { Cell::new(0) };
}

/// Translates a Linux host `errno` value to its Darwin numerical equivalent.
#[must_use]
pub fn linux_errno_to_darwin(linux_err: c_int) -> c_int {
    match linux_err {
        libc::EAGAIN => DARWIN_EAGAIN,
        libc::EINPROGRESS => DARWIN_EINPROGRESS,
        libc::EALREADY => DARWIN_EALREADY,
        libc::ENOTSOCK => DARWIN_ENOTSOCK,
        libc::EOPNOTSUPP => DARWIN_EOPNOTSUPP,
        libc::EADDRINUSE => DARWIN_EADDRINUSE,
        libc::ECONNREFUSED => DARWIN_ECONNREFUSED,
        libc::ENAMETOOLONG => DARWIN_ENAMETOOLONG,
        libc::ENOTEMPTY => DARWIN_ENOTEMPTY,
        libc::ENOSYS => DARWIN_ENOSYS,
        libc::ETIMEDOUT => DARWIN_ETIMEDOUT,
        other => other,
    }
}

/// Updates the calling thread's Darwin `errno` from the host `errno`.
pub fn sync_darwin_errno_from_host() -> c_int {
    let host_err = std::io::Error::last_os_error()
        .raw_os_error()
        .unwrap_or(libc::EIO);
    let darwin_err = linux_errno_to_darwin(host_err);
    DARWIN_ERRNO.with(|cell| cell.set(darwin_err));
    darwin_err
}

/// Translates Darwin `open` flags to Linux `open` flags.
#[must_use]
pub fn darwin_open_flags_to_linux(darwin_flags: c_int) -> c_int {
    let mut linux_flags = darwin_flags & DARWIN_O_ACCMODE;
    if (darwin_flags & DARWIN_O_APPEND) != 0 {
        linux_flags |= libc::O_APPEND;
    }
    if (darwin_flags & DARWIN_O_NONBLOCK) != 0 {
        linux_flags |= libc::O_NONBLOCK;
    }
    if (darwin_flags & DARWIN_O_CREAT) != 0 {
        linux_flags |= libc::O_CREAT;
    }
    if (darwin_flags & DARWIN_O_TRUNC) != 0 {
        linux_flags |= libc::O_TRUNC;
    }
    if (darwin_flags & DARWIN_O_EXCL) != 0 {
        linux_flags |= libc::O_EXCL;
    }
    if (darwin_flags & DARWIN_O_CLOEXEC) != 0 {
        linux_flags |= libc::O_CLOEXEC;
    }
    linux_flags
}

// ---- Darwin `libSystem` C-ABI thunks ----

/// Darwin `__error()` returning a pointer to thread-local `errno`.
pub extern "C" fn darwin_error_ptr() -> *mut c_int {
    DARWIN_ERRNO.with(|cell| cell.as_ptr())
}

/// Darwin `write(2)` wrapper syncing Darwin `errno`.
///
/// # Safety
/// `buf` must be valid for `count` readable bytes.
pub unsafe extern "C" fn darwin_write(fd: c_int, buf: *const c_void, count: usize) -> isize {
    // SAFETY: Caller provides valid `buf` for `count` bytes.
    let rc = unsafe { libc::write(fd, buf, count) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// Darwin `read(2)` wrapper syncing Darwin `errno`.
///
/// # Safety
/// `buf` must be valid for `count` writable bytes.
pub unsafe extern "C" fn darwin_read(fd: c_int, buf: *mut c_void, count: usize) -> isize {
    // SAFETY: Caller provides valid `buf` for `count` bytes.
    let rc = unsafe { libc::read(fd, buf, count) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// Darwin `open(2)` wrapper translating Darwin `O_*` flags to Linux flags.
///
/// # Safety
/// `path` must be a valid NUL-terminated C string.
pub unsafe extern "C" fn darwin_open(path: *const c_char, flags: c_int, mode: c_uint) -> c_int {
    let linux_flags = darwin_open_flags_to_linux(flags);
    // SAFETY: Caller provides a valid NUL-terminated `path`.
    let fd = unsafe { libc::open(path, linux_flags, mode as libc::mode_t) };
    if fd < 0 {
        sync_darwin_errno_from_host();
    }
    fd
}

/// Darwin `close(2)` wrapper syncing Darwin `errno`.
pub extern "C" fn darwin_close(fd: c_int) -> c_int {
    // SAFETY: Forwarding standard file descriptor close to host libc.
    let rc = unsafe { libc::close(fd) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// Darwin `lseek(2)` wrapper syncing Darwin `errno`.
pub extern "C" fn darwin_lseek(fd: c_int, offset: i64, whence: c_int) -> i64 {
    // SAFETY: Forwarding standard `lseek` to host libc.
    let rc = unsafe { libc::lseek(fd, offset, whence) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// Darwin `isatty(3)` wrapper.
pub extern "C" fn darwin_isatty(fd: c_int) -> c_int {
    // SAFETY: Standard POSIX `isatty`.
    unsafe { libc::isatty(fd) }
}

/// Darwin `exit(3)` wrapper flushing stdio before exiting.
pub extern "C" fn darwin_exit(status: c_int) -> ! {
    // SAFETY: Flushing host stdio and terminating process with guest status.
    unsafe {
        libc::fflush(ptr::null_mut());
        libc::exit(status);
    }
}

/// Darwin `_exit(2)` wrapper.
pub extern "C" fn darwin_underscore_exit(status: c_int) -> ! {
    // SAFETY: Terminates process immediately with guest exit status.
    unsafe { libc::_exit(status) }
}

/// Darwin `atexit` registration stub (flushing stdout/stderr occurs in `darwin_exit`).
pub extern "C" fn darwin_atexit(_func: *const c_void) -> c_int {
    0
}

/// Darwin `__cxa_atexit` registration.
pub extern "C" fn darwin_cxa_atexit(
    _func: *const c_void,
    _arg: *const c_void,
    _dso_handle: *const c_void,
) -> c_int {
    0
}

/// Darwin `__stack_chk_guard` value.
#[unsafe(no_mangle)]
pub static DARWIN_STACK_CHK_GUARD: u64 = 0x000a_dead_beef_cafe;

/// Darwin `__stack_chk_fail` handler.
pub extern "C" fn darwin_stack_chk_fail() -> ! {
    tracing::error!("Guest stack smashing detected (__stack_chk_fail)");
    // SAFETY: Aborts the process on stack corruption.
    unsafe { libc::abort() }
}

/// Darwin `puts(3)` wrapper flushing stdout for immediate terminal visibility.
///
/// # Safety
/// `s` must be a valid NUL-terminated C string.
pub unsafe extern "C" fn darwin_puts(s: *const c_char) -> c_int {
    // SAFETY: Caller passes a valid NUL-terminated string.
    let rc = unsafe { libc::puts(s) };
    // SAFETY: Flushing all streams ensures guest output appears promptly.
    unsafe { libc::fflush(ptr::null_mut()) };
    rc
}

/// Darwin `getenv(3)` wrapper.
///
/// # Safety
/// `name` must be a valid NUL-terminated C string.
pub unsafe extern "C" fn darwin_getenv(name: *const c_char) -> *mut c_char {
    if name.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Caller passes a valid NUL-terminated C string.
    unsafe { libc::getenv(name) }
}

/// Darwin `getpid(2)` wrapper.
pub extern "C" fn darwin_getpid() -> c_int {
    // SAFETY: Standard POSIX `getpid`.
    unsafe { libc::getpid() }
}

/// Darwin `getuid(2)` wrapper.
pub extern "C" fn darwin_getuid() -> c_uint {
    // SAFETY: Standard POSIX `getuid`.
    unsafe { libc::getuid() }
}

/// Darwin `geteuid(2)` wrapper.
pub extern "C" fn darwin_geteuid() -> c_uint {
    // SAFETY: Standard POSIX `geteuid`.
    unsafe { libc::geteuid() }
}

/// Darwin `usleep(3)` wrapper.
pub extern "C" fn darwin_usleep(usec: c_uint) -> c_int {
    // SAFETY: Standard POSIX `usleep`.
    unsafe { libc::usleep(usec) }
}

/// Darwin `sleep(3)` wrapper.
pub extern "C" fn darwin_sleep(seconds: c_uint) -> c_uint {
    // SAFETY: Standard POSIX `sleep`.
    unsafe { libc::sleep(seconds) }
}

/// Darwin `clock_gettime` translating Darwin clock IDs to Linux clock IDs.
///
/// # Safety
/// `tp` must point to a writable `libc::timespec`.
pub unsafe extern "C" fn darwin_clock_gettime(clk_id: c_int, tp: *mut libc::timespec) -> c_int {
    // Darwin clock IDs (`<time.h>`):
    // CLOCK_REALTIME = 0, CLOCK_MONOTONIC_RAW = 4, CLOCK_MONOTONIC = 6, CLOCK_UPTIME_RAW = 8
    let linux_clk = match clk_id {
        0 => libc::CLOCK_REALTIME,
        4 => libc::CLOCK_MONOTONIC_RAW,
        6 | 8 => libc::CLOCK_MONOTONIC,
        12 => libc::CLOCK_PROCESS_CPUTIME_ID,
        16 => libc::CLOCK_THREAD_CPUTIME_ID,
        other => {
            DARWIN_ERRNO.with(|cell| cell.set(libc::EINVAL));
            tracing::warn!("Unsupported Darwin clock_gettime clk_id={other}");
            return -1;
        }
    };
    // SAFETY: Caller provides valid `tp` pointer.
    let rc = unsafe { libc::clock_gettime(linux_clk, tp) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// Darwin `dyld_stub_binder` placeholder diagnostic if a lazy pointer is left unbound.
pub extern "C" fn darwin_dyld_stub_binder() -> ! {
    tracing::error!("Reached unbound lazy pointer (dyld_stub_binder)");
    // SAFETY: Abort immediately rather than continuing with corrupt state.
    unsafe { libc::abort() }
}

/// Resolves a Darwin `libSystem` / Mach-O symbol name (with or without leading `_`)
/// to a host compatibility function or data address.
#[must_use]
pub fn resolve_libsystem_symbol(symbol_name: &str) -> Option<usize> {
    let normalized = symbol_name.strip_prefix('_').unwrap_or(symbol_name);

    let addr: usize = match normalized {
        // Process & runtime
        "exit" => darwin_exit as *const () as usize,
        "_exit" => darwin_underscore_exit as *const () as usize,
        "abort" => libc::abort as *const () as usize,
        "atexit" => darwin_atexit as *const () as usize,
        "__cxa_atexit" => darwin_cxa_atexit as *const () as usize,
        "__stack_chk_fail" => darwin_stack_chk_fail as *const () as usize,
        "__stack_chk_guard" => (&raw const DARWIN_STACK_CHK_GUARD) as usize,
        "dyld_stub_binder" => darwin_dyld_stub_binder as *const () as usize,
        "__error" => darwin_error_ptr as *const () as usize,

        // Stdio & formatted output (System V AMD64 variadic ABI matches Linux x86_64!)
        "printf" => libc::printf as *const () as usize,
        "puts" => darwin_puts as *const () as usize,
        "putchar" => libc::putchar as *const () as usize,
        "snprintf" => libc::snprintf as *const () as usize,
        "sprintf" => libc::sprintf as *const () as usize,
        "fflush" => libc::fflush as *const () as usize,
        "fwrite" => libc::fwrite as *const () as usize,
        "fread" => libc::fread as *const () as usize,
        "fputs" => libc::fputs as *const () as usize,
        "fputc" => libc::fputc as *const () as usize,
        "fprintf" => libc::fprintf as *const () as usize,

        // File descriptors
        "write" => darwin_write as *const () as usize,
        "read" => darwin_read as *const () as usize,
        "open" => darwin_open as *const () as usize,
        "close" => darwin_close as *const () as usize,
        "lseek" => darwin_lseek as *const () as usize,
        "isatty" => darwin_isatty as *const () as usize,

        // Memory allocation
        "malloc" => libc::malloc as *const () as usize,
        "calloc" => libc::calloc as *const () as usize,
        "realloc" => libc::realloc as *const () as usize,
        "free" => libc::free as *const () as usize,
        "posix_memalign" => libc::posix_memalign as *const () as usize,

        // String & memory primitives
        "memcpy" => libc::memcpy as *const () as usize,
        "memmove" => libc::memmove as *const () as usize,
        "memset" => libc::memset as *const () as usize,
        "memcmp" => libc::memcmp as *const () as usize,
        "strlen" => libc::strlen as *const () as usize,
        "strcmp" => libc::strcmp as *const () as usize,
        "strncmp" => libc::strncmp as *const () as usize,
        "strcpy" => libc::strcpy as *const () as usize,
        "strncpy" => libc::strncpy as *const () as usize,
        "strchr" => libc::strchr as *const () as usize,
        "strrchr" => libc::strrchr as *const () as usize,
        "strstr" => libc::strstr as *const () as usize,
        "strdup" => libc::strdup as *const () as usize,
        "strerror" => libc::strerror as *const () as usize,
        "atoi" => libc::atoi as *const () as usize,
        "strtol" => libc::strtol as *const () as usize,
        "strtoul" => libc::strtoul as *const () as usize,

        // Process, environment, time
        "getenv" => darwin_getenv as *const () as usize,
        "getpid" => darwin_getpid as *const () as usize,
        "getuid" => darwin_getuid as *const () as usize,
        "geteuid" => darwin_geteuid as *const () as usize,
        "usleep" => darwin_usleep as *const () as usize,
        "sleep" => darwin_sleep as *const () as usize,
        "clock_gettime" => darwin_clock_gettime as *const () as usize,
        "gettimeofday" => libc::gettimeofday as *const () as usize,

        // Host stdio FILE* pointers (`__stdinp`, `__stdoutp`, `__stderrp`)
        "__stdinp" => host_stdio_ptr(b"stdin\0")?,
        "__stdoutp" => host_stdio_ptr(b"stdout\0")?,
        "__stderrp" => host_stdio_ptr(b"stderr\0")?,

        _ => return None,
    };

    Some(addr)
}

fn host_stdio_ptr(sym: &'static [u8]) -> Option<usize> {
    let cstr = CStr::from_bytes_with_nul(sym).ok()?;
    // SAFETY: Looks up standard `stdin`/`stdout`/`stderr` symbol in host process via `RTLD_DEFAULT`.
    let ptr = unsafe { libc::dlsym(libc::RTLD_DEFAULT, cstr.as_ptr()) };
    if ptr.is_null() {
        None
    } else {
        Some(ptr as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_core_libsystem_symbols() {
        assert!(resolve_libsystem_symbol("_printf").is_some());
        assert!(resolve_libsystem_symbol("_puts").is_some());
        assert!(resolve_libsystem_symbol("_exit").is_some());
        assert!(resolve_libsystem_symbol("_malloc").is_some());
        assert!(resolve_libsystem_symbol("___stdoutp").is_some());
        assert!(resolve_libsystem_symbol("_definitely_missing_symbol").is_none());
    }

    #[test]
    fn translates_darwin_open_flags_and_errno() {
        let flags = darwin_open_flags_to_linux(DARWIN_O_CREAT | DARWIN_O_TRUNC | 1);
        assert_eq!(flags, libc::O_WRONLY | libc::O_CREAT | libc::O_TRUNC);
        assert_eq!(linux_errno_to_darwin(libc::EAGAIN), 35);
    }
}

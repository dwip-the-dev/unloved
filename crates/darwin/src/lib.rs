//! Darwin BSD/POSIX compatibility subsystem for Unloved.
//!
//! Provides Darwin-facing `libSystem` / `libSystem.B.dylib` C-ABI symbols and
//! flag/errno/struct translations backed by native Linux host facilities.

pub mod crypto;
pub mod ctype;
pub mod dispatch;
pub mod dyld;
pub mod errno;
pub mod fs;
pub mod fsevents;
pub mod hotkey;
pub mod math;
pub mod sync;
pub mod sys;
pub mod tlv;

use std::ffi::{c_char, c_int, c_uint, c_void, CStr};
use std::ptr;

use thiserror::Error;

pub use dyld::{clear_guest_dyld_images, register_guest_dyld_image, set_guest_process_args};
pub use errno::{
    darwin_error_ptr, linux_errno_to_darwin, set_darwin_errno, sync_darwin_errno_from_host,
};
pub use fs::darwin_open_flags_to_linux;
pub use sys::{guest_executable_path, set_guest_executable_path};
pub use tlv::{darwin_tlv_get_addr, register_tlv_template, TlvDescriptor};

/// Errors produced by Darwin compatibility operations.
#[derive(Debug, Error)]
pub enum DarwinError {
    #[error("Darwin compatibility operation is not yet implemented (Phase 3): {0}")]
    NotImplemented(&'static str),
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

pub extern "C" fn darwin_getpid() -> c_int {
    // SAFETY: Standard POSIX `getpid`.
    unsafe { libc::getpid() }
}

pub extern "C" fn darwin_getuid() -> c_uint {
    // SAFETY: Standard POSIX `getuid`.
    unsafe { libc::getuid() }
}

pub extern "C" fn darwin_geteuid() -> c_uint {
    // SAFETY: Standard POSIX `geteuid`.
    unsafe { libc::geteuid() }
}

pub extern "C" fn darwin_usleep(usec: c_uint) -> c_int {
    // SAFETY: Standard POSIX `usleep`.
    unsafe { libc::usleep(usec) }
}

pub extern "C" fn darwin_sleep(seconds: c_uint) -> c_uint {
    // SAFETY: Standard POSIX `sleep`.
    unsafe { libc::sleep(seconds) }
}

/// Darwin `clock_gettime` translating Darwin clock IDs to Linux clock IDs.
///
/// # Safety
/// `tp` must point to a writable `libc::timespec`.
pub unsafe extern "C" fn darwin_clock_gettime(clk_id: c_int, tp: *mut libc::timespec) -> c_int {
    let linux_clk = match clk_id {
        0 => libc::CLOCK_REALTIME,
        4 => libc::CLOCK_MONOTONIC_RAW,
        6 | 8 => libc::CLOCK_MONOTONIC,
        12 => libc::CLOCK_PROCESS_CPUTIME_ID,
        16 => libc::CLOCK_THREAD_CPUTIME_ID,
        other => {
            set_darwin_errno(libc::EINVAL);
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

/// Darwin `dyld_stub_binder` diagnostic if a lazy pointer is left unbound.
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

    if let Some(addr) = dispatch::resolve_dispatch_symbol(symbol_name) {
        return Some(addr);
    }

    if let Some(addr) = math::resolve_math_and_runtime_symbol(normalized) {
        return Some(addr);
    }
    if let Some(addr) = fsevents::resolve_fsevents_symbol(normalized) {
        return Some(addr);
    }

    let hotkey_addr: usize = match normalized {
        "RegisterEventHotKey" => hotkey::RegisterEventHotKey as *const () as usize,
        "UnregisterEventHotKey" => hotkey::UnregisterEventHotKey as *const () as usize,
        "InstallEventHandler" => hotkey::InstallEventHandler as *const () as usize,
        "RemoveEventHandler" => hotkey::RemoveEventHandler as *const () as usize,
        "GetEventDispatcherTarget" => hotkey::GetEventDispatcherTarget as *const () as usize,
        "GetApplicationEventTarget" => hotkey::GetApplicationEventTarget as *const () as usize,
        "GetEventParameter" => hotkey::GetEventParameter as *const () as usize,
        _ => 0,
    };
    if hotkey_addr != 0 {
        return Some(hotkey_addr);
    }

    let addr: usize = match normalized {
        // Process, runtime, TLS, dyld introspection
        "exit" => darwin_exit as *const () as usize,
        "_exit" | "_Exit" => darwin_underscore_exit as *const () as usize,
        "abort" => libc::abort as *const () as usize,
        "_setjmp" | "setjmp" => host_setjmp_addr()?,
        "_longjmp" | "longjmp" => host_longjmp_addr()?,
        "atexit" => darwin_atexit as *const () as usize,
        "__cxa_atexit" => darwin_cxa_atexit as *const () as usize,
        "__stack_chk_fail" => darwin_stack_chk_fail as *const () as usize,
        "__stack_chk_guard" => (&raw const DARWIN_STACK_CHK_GUARD) as usize,
        "dyld_stub_binder" => darwin_dyld_stub_binder as *const () as usize,
        "__error" => darwin_error_ptr as *const () as usize,
        "_tlv_bootstrap" | "tlv_get_addr" => darwin_tlv_get_addr as *const () as usize,
        "_NSGetExecutablePath" => sys::darwin_ns_get_executable_path as *const () as usize,
        "_NSGetMachExecuteHeader" => dyld::darwin_ns_get_mach_execute_header as *const () as usize,
        "_NSGetArgc" => dyld::darwin_ns_get_argc as *const () as usize,
        "_NSGetArgv" => dyld::darwin_ns_get_argv as *const () as usize,
        "_NSGetEnviron" => dyld::darwin_ns_get_environ as *const () as usize,
        "_dyld_image_count" => dyld::darwin_dyld_image_count as *const () as usize,
        "_dyld_get_image_header" => dyld::darwin_dyld_get_image_header as *const () as usize,
        "_dyld_get_image_vmaddr_slide" => {
            dyld::darwin_dyld_get_image_vmaddr_slide as *const () as usize
        }
        "_dyld_get_image_name" => dyld::darwin_dyld_get_image_name as *const () as usize,
        "_dyld_register_func_for_add_image" => {
            dyld::darwin_dyld_register_func_for_add_image as *const () as usize
        }
        "_dyld_register_func_for_remove_image" => {
            dyld::darwin_dyld_register_func_for_remove_image as *const () as usize
        }
        "dladdr" => dyld::darwin_dladdr as *const () as usize,
        "getsectiondata" => dyld::darwin_getsectiondata as *const () as usize,

        // CommonCrypto & random
        "CCRandomGenerateBytes" => crypto::cc_random_generate_bytes as *const () as usize,
        "CC_SHA1_Init" => crypto::cc_sha1_init as *const () as usize,
        "CC_SHA1_Update" => crypto::cc_sha1_update as *const () as usize,
        "CC_SHA1_Final" => crypto::cc_sha1_final as *const () as usize,
        "CC_SHA256" => crypto::cc_sha256 as *const () as usize,
        "CC_SHA256_Init" => crypto::cc_sha256_init as *const () as usize,
        "CC_SHA256_Update" => crypto::cc_sha256_update as *const () as usize,
        "CC_SHA256_Final" => crypto::cc_sha256_final as *const () as usize,
        "CCHmac" => crypto::cc_hmac as *const () as usize,
        "arc4random" => libc::rand as *const () as usize,
        "arc4random_uniform" => darwin_arc4random_uniform as *const () as usize,
        "localtime" => libc::localtime as *const () as usize,
        "strftime" => libc::strftime as *const () as usize,
        "__fpclassifyd" => darwin_fpclassifyd as *const () as usize,
        "getxattr" => darwin_getxattr as *const () as usize,
        "removexattr" => darwin_removexattr as *const () as usize,
        "mkstemp" => libc::mkstemp as *const () as usize,
        "mkstemps" => libc::mkstemps as *const () as usize,
        "strcoll" => libc::strcoll as *const () as usize,
        "futimes" => libc::futimes as *const () as usize,
        "lchmod" => darwin_lchmod as *const () as usize,
        "warn" | "warnx" | "asl_new" | "asl_open" | "asl_send" | "asl_set" | "fts_open$INODE64"
        | "fts_read$INODE64" | "fts_close$INODE64" => darwin_noop_zero as *const () as usize,
        "statfs" | "statfs$INODE64" => darwin_statfs as *const () as usize,
        "pthread_main_np" => darwin_pthread_main_np as *const () as usize,

        // Darwin CType / RuneLocale
        "_DefaultRuneLocale" => (&raw const ctype::DARWIN_DEFAULT_RUNE_LOCALE) as usize,
        "_CurrentRuneLocale" => (&raw const ctype::DARWIN_CURRENT_RUNE_LOCALE) as usize,
        "__maskrune" => ctype::darwin_maskrune as *const () as usize,
        "__maskrune_l" => ctype::darwin_maskrune_l as *const () as usize,
        "__tolower" => ctype::darwin_tolower as *const () as usize,
        "__toupper" => ctype::darwin_toupper as *const () as usize,
        "___mb_cur_max_l" => ctype::darwin_mb_cur_max_l as *const () as usize,

        // Stdio & formatted output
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

        // File descriptors, stat, FS, memory mapping
        "write" => fs::darwin_write as *const () as usize,
        "read" => fs::darwin_read as *const () as usize,
        "writev" | "writev$NOCANCEL" => fs::darwin_writev as *const () as usize,
        "readv" | "readv$NOCANCEL" => fs::darwin_readv as *const () as usize,
        "open" | "open$NOCANCEL" => fs::darwin_open as *const () as usize,
        "close" | "close$NOCANCEL" => fs::darwin_close as *const () as usize,
        "lseek" => fs::darwin_lseek as *const () as usize,
        "isatty" => fs::darwin_isatty as *const () as usize,
        "dup" => fs::darwin_dup as *const () as usize,
        "dup2" => fs::darwin_dup2 as *const () as usize,
        "pipe" => fs::darwin_pipe as *const () as usize,
        "fcntl" => fs::darwin_fcntl as *const () as usize,
        "stat" | "stat$INODE64" => fs::darwin_stat as *const () as usize,
        "lstat" | "lstat$INODE64" => fs::darwin_lstat as *const () as usize,
        "fstat" | "fstat$INODE64" => fs::darwin_fstat as *const () as usize,
        "mkdir" => fs::darwin_mkdir as *const () as usize,
        "rmdir" => fs::darwin_rmdir as *const () as usize,
        "unlink" => fs::darwin_unlink as *const () as usize,
        "rename" => fs::darwin_rename as *const () as usize,
        "access" => fs::darwin_access as *const () as usize,
        "faccessat" => libc::faccessat as *const () as usize,
        "openat" | "openat$NOCANCEL" => fs::darwin_openat as *const () as usize,
        "mkdirat" => libc::mkdirat as *const () as usize,
        "renameat" => libc::renameat as *const () as usize,
        "unlinkat" => libc::unlinkat as *const () as usize,
        "readlink" => libc::readlink as *const () as usize,
        "symlink" => libc::symlink as *const () as usize,
        "realpath" | "realpath$DARWIN_EXTSN" => libc::realpath as *const () as usize,
        "mkdtemp" => libc::mkdtemp as *const () as usize,
        "remove" => libc::remove as *const () as usize,
        "utime" => libc::utime as *const () as usize,
        "chmod" => libc::chmod as *const () as usize,
        "chown" => libc::chown as *const () as usize,
        "chroot" => libc::chroot as *const () as usize,
        "getcwd" => fs::darwin_getcwd as *const () as usize,
        "chdir" => fs::darwin_chdir as *const () as usize,
        "opendir" | "opendir$INODE64" => libc::opendir as *const () as usize,
        "readdir" | "readdir$INODE64" => fs::darwin_readdir as *const () as usize,
        "readdir_r" | "readdir_r$INODE64" => fs::darwin_readdir_r as *const () as usize,
        "rewinddir" | "rewinddir$INODE64" => libc::rewinddir as *const () as usize,
        "closedir" => fs::darwin_closedir as *const () as usize,
        "fdopendir" | "fdopendir$INODE64" => fs::darwin_fdopendir as *const () as usize,
        "feof" => libc::feof as *const () as usize,
        "ferror" => libc::ferror as *const () as usize,
        "fgets" => libc::fgets as *const () as usize,
        "fileno" => libc::fileno as *const () as usize,
        "fputwc" => host_stdio_ptr(b"fputwc\0")?,
        "fork" => libc::fork as *const () as usize,
        "fsync" => fs::darwin_fsync as *const () as usize,
        "ftruncate" => fs::darwin_ftruncate as *const () as usize,
        "getentropy" => darwin_getentropy as *const () as usize,
        "gethostname" => libc::gethostname as *const () as usize,
        "getpagesize" => darwin_getpagesize as *const () as usize,
        "os_release" | "voucher_adopt" => darwin_os_object_release as *const () as usize,
        "dirfd" => libc::dirfd as *const () as usize,
        "copyfile" => fs::darwin_copyfile as *const () as usize,
        "copyfile_state_alloc" => fs::darwin_copyfile_state_alloc as *const () as usize,
        "copyfile_state_free" => fs::darwin_copyfile_state_free as *const () as usize,
        "copyfile_state_get" => fs::darwin_copyfile_state_get as *const () as usize,
        "mmap" => fs::darwin_mmap as *const () as usize,
        "munmap" => fs::darwin_munmap as *const () as usize,
        "mprotect" => fs::darwin_mprotect as *const () as usize,
        "madvise" => fs::darwin_madvise as *const () as usize,

        // Memory allocation
        "malloc" => libc::malloc as *const () as usize,
        "calloc" => libc::calloc as *const () as usize,
        "realloc" => libc::realloc as *const () as usize,
        "free" => libc::free as *const () as usize,
        "posix_memalign" => libc::posix_memalign as *const () as usize,
        "aligned_alloc" => libc::aligned_alloc as *const () as usize,
        "bsearch" => libc::bsearch as *const () as usize,
        "qsort" => libc::qsort as *const () as usize,

        // String & memory primitives
        "memcpy" => libc::memcpy as *const () as usize,
        "memmove" => libc::memmove as *const () as usize,
        "memset" => libc::memset as *const () as usize,
        "memset_pattern16" => darwin_memset_pattern16 as *const () as usize,
        "memcmp" => libc::memcmp as *const () as usize,
        "strlen" => libc::strlen as *const () as usize,
        "strnlen" => libc::strnlen as *const () as usize,
        "strcmp" => libc::strcmp as *const () as usize,
        "strncmp" => libc::strncmp as *const () as usize,
        "strcpy" => libc::strcpy as *const () as usize,
        "strncpy" => libc::strncpy as *const () as usize,
        "strcat" => libc::strcat as *const () as usize,
        "strncat" => libc::strncat as *const () as usize,
        "strchr" => libc::strchr as *const () as usize,
        "strrchr" => libc::strrchr as *const () as usize,
        "strstr" => libc::strstr as *const () as usize,
        "strcasestr" => libc::strcasestr as *const () as usize,
        "strcspn" => libc::strcspn as *const () as usize,
        "strspn" => libc::strspn as *const () as usize,
        "strtok_r" => libc::strtok_r as *const () as usize,
        "strdup" => libc::strdup as *const () as usize,
        "strndup" => libc::strndup as *const () as usize,
        "strerror" => libc::strerror as *const () as usize,
        "perror" => libc::perror as *const () as usize,
        "setbuf" => libc::setbuf as *const () as usize,
        "atoi" => libc::atoi as *const () as usize,
        "strtol" => libc::strtol as *const () as usize,
        "strtoul" => libc::strtoul as *const () as usize,
        "rand" => libc::rand as *const () as usize,
        "time" => libc::time as *const () as usize,
        "localtime_r" => libc::localtime_r as *const () as usize,

        // Threading & synchronization
        "pthread_create" => sync::darwin_pthread_create as *const () as usize,
        "pthread_join" => libc::pthread_join as *const () as usize,
        "pthread_detach" => libc::pthread_detach as *const () as usize,
        "pthread_self" => libc::pthread_self as *const () as usize,
        "pthread_equal" => libc::pthread_equal as *const () as usize,
        "pthread_atfork" => libc::pthread_atfork as *const () as usize,
        "pthread_sigmask" => libc::pthread_sigmask as *const () as usize,
        "pthread_attr_init" => sync::darwin_pthread_attr_init as *const () as usize,
        "pthread_attr_destroy" => sync::darwin_pthread_attr_destroy as *const () as usize,
        "pthread_attr_setdetachstate" => {
            sync::darwin_pthread_attr_setdetachstate as *const () as usize
        }
        "pthread_attr_setstacksize" => sync::darwin_pthread_attr_setstacksize as *const () as usize,
        "pthread_condattr_init" => sync::darwin_pthread_condattr_init as *const () as usize,
        "pthread_condattr_destroy" => sync::darwin_pthread_condattr_destroy as *const () as usize,
        "pthread_cond_timedwait_relative_np" => {
            sync::darwin_pthread_cond_timedwait_relative_np as *const () as usize
        }
        "pthread_setname_np" => sync::darwin_pthread_setname_np as *const () as usize,
        "pthread_getname_np" => sync::darwin_pthread_getname_np as *const () as usize,
        "pthread_getschedparam" => libc::pthread_getschedparam as *const () as usize,
        "pthread_setschedparam" => libc::pthread_setschedparam as *const () as usize,
        "pthread_set_qos_class_self_np" => {
            sync::darwin_pthread_set_qos_class_self_np as *const () as usize
        }
        "pthread_mutexattr_init" => sync::darwin_pthread_mutexattr_init as *const () as usize,
        "pthread_mutexattr_destroy" => sync::darwin_pthread_mutexattr_destroy as *const () as usize,
        "pthread_mutexattr_settype" => sync::darwin_pthread_mutexattr_settype as *const () as usize,
        "pthread_mutex_init" => sync::darwin_pthread_mutex_init as *const () as usize,
        "pthread_mutex_destroy" => sync::darwin_pthread_mutex_destroy as *const () as usize,
        "pthread_mutex_lock" => sync::darwin_pthread_mutex_lock as *const () as usize,
        "pthread_mutex_trylock" => sync::darwin_pthread_mutex_trylock as *const () as usize,
        "pthread_mutex_unlock" => sync::darwin_pthread_mutex_unlock as *const () as usize,
        "pthread_cond_init" => sync::darwin_pthread_cond_init as *const () as usize,
        "pthread_cond_destroy" => sync::darwin_pthread_cond_destroy as *const () as usize,
        "pthread_cond_wait" => sync::darwin_pthread_cond_wait as *const () as usize,
        "pthread_cond_timedwait" => sync::darwin_pthread_cond_timedwait as *const () as usize,
        "pthread_cond_signal" => sync::darwin_pthread_cond_signal as *const () as usize,
        "pthread_cond_broadcast" => sync::darwin_pthread_cond_broadcast as *const () as usize,
        "pthread_rwlock_init" => sync::darwin_pthread_rwlock_init as *const () as usize,
        "pthread_rwlock_rdlock" => sync::darwin_pthread_rwlock_rdlock as *const () as usize,
        "pthread_rwlock_wrlock" => sync::darwin_pthread_rwlock_wrlock as *const () as usize,
        "pthread_rwlock_unlock" => sync::darwin_pthread_rwlock_unlock as *const () as usize,
        "pthread_rwlock_destroy" => sync::darwin_pthread_rwlock_destroy as *const () as usize,
        "pthread_once" => sync::darwin_pthread_once as *const () as usize,
        "pthread_key_create" => libc::pthread_key_create as *const () as usize,
        "pthread_key_delete" => libc::pthread_key_delete as *const () as usize,
        "pthread_getspecific" => libc::pthread_getspecific as *const () as usize,
        "pthread_setspecific" => libc::pthread_setspecific as *const () as usize,
        "sched_yield" => libc::sched_yield as *const () as usize,
        "os_unfair_lock_lock" => sync::darwin_os_unfair_lock_lock as *const () as usize,
        "os_unfair_lock_trylock" => sync::darwin_os_unfair_lock_trylock as *const () as usize,
        "os_unfair_lock_unlock" => sync::darwin_os_unfair_lock_unlock as *const () as usize,
        "os_unfair_lock_assert_owner" => {
            sync::darwin_os_unfair_lock_assert_owner as *const () as usize
        }

        // Process, sysctl, environment, time
        "getenv" => darwin_getenv as *const () as usize,
        "getpid" => darwin_getpid as *const () as usize,
        "getuid" => darwin_getuid as *const () as usize,
        "geteuid" => darwin_geteuid as *const () as usize,
        "usleep" => darwin_usleep as *const () as usize,
        "sleep" => darwin_sleep as *const () as usize,
        "clock_gettime" => darwin_clock_gettime as *const () as usize,
        "clock_getres" => libc::clock_getres as *const () as usize,
        "clock" => darwin_clock as *const () as usize,
        "dispatch_io_set_low_water" => darwin_dispatch_io_set_low_water as *const () as usize,
        "gethostuuid" => darwin_gethostuuid as *const () as usize,
        "getpwuid" => darwin_getpwuid as *const () as usize,
        "setxattr" => darwin_setxattr as *const () as usize,
        "gettimeofday" => libc::gettimeofday as *const () as usize,
        "confstr" => libc::confstr as *const () as usize,
        "alarm" => libc::alarm as *const () as usize,
        "acct" => libc::acct as *const () as usize,
        "kill" => libc::kill as *const () as usize,
        "execvp" => libc::execvp as *const () as usize,
        "wait" => libc::wait as *const () as usize,
        "setsid" => libc::setsid as *const () as usize,
        "getrusage" => libc::getrusage as *const () as usize,
        "tcgetattr" => libc::tcgetattr as *const () as usize,
        "tcsetattr" => libc::tcsetattr as *const () as usize,
        "ioctl" => libc::ioctl as *const () as usize,
        "uname" => darwin_uname as *const () as usize,
        "if_nametoindex" => libc::if_nametoindex as *const () as usize,
        "dlclose" => libc::dlclose as *const () as usize,
        "sysctl" => sys::darwin_sysctl as *const () as usize,
        "sysctlbyname" => sys::darwin_sysctlbyname as *const () as usize,

        // Host stdio FILE* pointers
        "__stdinp" => host_stdio_ptr(b"stdin\0")?,
        "__stdoutp" => host_stdio_ptr(b"stdout\0")?,
        "__stderrp" => host_stdio_ptr(b"stderr\0")?,

        _ => return None,
    };

    Some(addr)
}

extern "C" fn darwin_clock() -> libc::clock_t {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: Standard POSIX `clock_gettime`.
    if unsafe { libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &raw mut ts) } == 0 {
        (ts.tv_sec as libc::clock_t) * 1_000_000 + (ts.tv_nsec as libc::clock_t) / 1_000
    } else {
        -1
    }
}

extern "C" fn darwin_dispatch_io_set_low_water(_channel: *mut c_void, _low_water: usize) {}

extern "C" fn darwin_gethostuuid(uuid: *mut u8, _timeout: *const libc::timespec) -> libc::c_int {
    if uuid.is_null() {
        return -1;
    }
    let mut bytes = [0u8; 16];
    if let Ok(hex) = std::fs::read_to_string("/etc/machine-id") {
        let h = hex.trim().as_bytes();
        if h.len() >= 32 {
            for (i, b) in bytes.iter_mut().enumerate() {
                if let Ok(s) = std::str::from_utf8(&h[i * 2..i * 2 + 2]) {
                    if let Ok(v) = u8::from_str_radix(s, 16) {
                        *b = v;
                    }
                }
            }
        }
    }
    // SAFETY: Caller passed a 16-byte UUID buffer.
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), uuid, 16) };
    0
}

#[repr(C)]
struct DarwinPasswd {
    pw_name: *const libc::c_char,
    pw_passwd: *const libc::c_char,
    pw_uid: libc::uid_t,
    pw_gid: libc::gid_t,
    pw_change: libc::time_t,
    pw_class: *const libc::c_char,
    pw_gecos: *const libc::c_char,
    pw_dir: *const libc::c_char,
    pw_shell: *const libc::c_char,
    pw_expire: libc::time_t,
}

extern "C" fn darwin_getpwuid(uid: libc::uid_t) -> *mut DarwinPasswd {
    // SAFETY: Standard POSIX `getpwuid` lookup.
    let pw = unsafe { libc::getpwuid(uid) };
    if pw.is_null() {
        return std::ptr::null_mut();
    }
    let p = unsafe { &*pw };
    Box::into_raw(Box::new(DarwinPasswd {
        pw_name: p.pw_name,
        pw_passwd: p.pw_passwd,
        pw_uid: p.pw_uid,
        pw_gid: p.pw_gid,
        pw_change: 0,
        pw_class: c"".as_ptr(),
        pw_gecos: p.pw_gecos,
        pw_dir: p.pw_dir,
        pw_shell: p.pw_shell,
        pw_expire: 0,
    }))
}

extern "C" fn darwin_setxattr(
    path: *const libc::c_char,
    name: *const libc::c_char,
    value: *const c_void,
    size: usize,
    _position: u32,
    options: libc::c_int,
) -> libc::c_int {
    let mut linux_flags = 0;
    if (options & 0x0002) != 0 {
        linux_flags |= libc::XATTR_CREATE;
    }
    if (options & 0x0004) != 0 {
        linux_flags |= libc::XATTR_REPLACE;
    }
    // SAFETY: Forwards Darwin `setxattr` to Linux `lsetxattr`/`setxattr`.
    let rc = unsafe {
        if (options & 0x0001) != 0 {
            libc::lsetxattr(path, name, value, size, linux_flags)
        } else {
            libc::setxattr(path, name, value, size, linux_flags)
        }
    };
    if rc < 0 {
        errno::sync_darwin_errno_from_host();
    }
    rc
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

fn host_setjmp_addr() -> Option<usize> {
    host_stdio_ptr(b"setjmp\0")
}

fn host_longjmp_addr() -> Option<usize> {
    host_stdio_ptr(b"longjmp\0")
}

/// # Safety
/// `b` must be writable for `len` bytes and `pattern16` readable for 16 bytes.
pub unsafe extern "C" fn darwin_memset_pattern16(
    b: *mut c_void,
    pattern16: *const c_void,
    len: usize,
) {
    if b.is_null() || pattern16.is_null() || len == 0 {
        return;
    }
    let pat = unsafe { std::slice::from_raw_parts(pattern16.cast::<u8>(), 16) };
    let dst = unsafe { std::slice::from_raw_parts_mut(b.cast::<u8>(), len) };
    for (i, byte) in dst.iter_mut().enumerate() {
        *byte = pat[i & 15];
    }
}

/// Darwin `struct utsname` (5 x 256-byte fields = 1280 bytes).
#[repr(C)]
pub struct DarwinUtsname {
    pub sysname: [c_char; 256],
    pub nodename: [c_char; 256],
    pub release: [c_char; 256],
    pub version: [c_char; 256],
    pub machine: [c_char; 256],
}

fn copy_cstr_field(dst: &mut [c_char; 256], val: &[u8]) {
    dst.fill(0);
    let n = val.len().min(255);
    for (i, &b) in val[..n].iter().enumerate() {
        dst[i] = b as c_char;
    }
}

/// # Safety
/// `buf` must be writable for `len` bytes.
pub unsafe extern "C" fn darwin_getentropy(buf: *mut c_void, len: usize) -> c_int {
    if buf.is_null() {
        crate::errno::set_darwin_errno(libc::EFAULT);
        return -1;
    }
    if len > 256 {
        crate::errno::set_darwin_errno(libc::EIO);
        return -1;
    }
    let mut filled = 0usize;
    while filled < len {
        let rc = unsafe {
            libc::getrandom(
                buf.cast::<u8>().add(filled).cast::<c_void>(),
                len - filled,
                0,
            )
        };
        if rc < 0 {
            crate::errno::sync_darwin_errno_from_host();
            return -1;
        }
        filled += rc as usize;
    }
    0
}

pub extern "C" fn darwin_getpagesize() -> c_int {
    unsafe { libc::sysconf(libc::_SC_PAGESIZE) as c_int }
}

pub extern "C" fn darwin_arc4random_uniform(upper_bound: u32) -> u32 {
    if upper_bound < 2 {
        return 0;
    }
    let mut val = 0u32;
    // SAFETY: `val` is a valid stack `u32` of size `size_of::<u32>()`.
    unsafe { crypto::cc_random_generate_bytes((&raw mut val).cast(), std::mem::size_of::<u32>()) };
    val % upper_bound
}

pub extern "C" fn darwin_fpclassifyd(x: f64) -> c_int {
    // Darwin FP_* constants: NAN=1, INFINITE=2, ZERO=3, NORMAL=4, SUBNORMAL=5.
    match x.classify() {
        std::num::FpCategory::Nan => 1,
        std::num::FpCategory::Infinite => 2,
        std::num::FpCategory::Zero => 3,
        std::num::FpCategory::Normal => 4,
        std::num::FpCategory::Subnormal => 5,
    }
}

extern "C" fn darwin_noop_zero() -> usize {
    0
}

unsafe extern "C" fn darwin_lchmod(_path: *const libc::c_char, _mode: u16) -> libc::c_int {
    0
}

pub extern "C" fn darwin_pthread_main_np() -> c_int {
    // SAFETY: Linux getpid() == gettid() uniquely identifies the main thread.
    unsafe {
        if libc::syscall(libc::SYS_gettid) == i64::from(libc::getpid()) {
            1
        } else {
            0
        }
    }
}

/// # Safety
/// Forwards to Linux `getxattr` (ignoring macOS `position` and `options`).
pub unsafe extern "C" fn darwin_getxattr(
    path: *const libc::c_char,
    name: *const libc::c_char,
    value: *mut c_void,
    size: usize,
    _position: u32,
    _options: c_int,
) -> isize {
    let rc = unsafe { libc::getxattr(path, name, value, size) };
    if rc < 0 {
        crate::errno::sync_darwin_errno_from_host();
    }
    rc
}

/// # Safety
/// Forwards to Linux `removexattr` (ignoring macOS `options`).
pub unsafe extern "C" fn darwin_removexattr(
    path: *const libc::c_char,
    name: *const libc::c_char,
    _options: c_int,
) -> c_int {
    let rc = unsafe { libc::removexattr(path, name) };
    if rc < 0 {
        crate::errno::sync_darwin_errno_from_host();
    }
    rc
}

pub extern "C" fn darwin_statfs(_path: *const libc::c_char, buf: *mut c_void) -> c_int {
    if buf.is_null() {
        set_darwin_errno(libc::EFAULT);
        return -1;
    }
    // Zero-fill 2168-byte Darwin `struct statfs` (`$INODE64`); report unsupported if caller inspects fields.
    unsafe { std::ptr::write_bytes(buf.cast::<u8>(), 0, 2168) };
    set_darwin_errno(libc::ENOSYS);
    -1
}

pub extern "C" fn darwin_os_object_release(_obj: *mut c_void) -> *mut c_void {
    std::ptr::null_mut()
}

/// # Safety
/// `name` must point to a writable [`DarwinUtsname`].
pub unsafe extern "C" fn darwin_uname(name: *mut DarwinUtsname) -> c_int {
    if name.is_null() {
        set_darwin_errno(libc::EFAULT);
        return -1;
    }
    let u = unsafe { &mut *name };
    copy_cstr_field(&mut u.sysname, b"Darwin");
    copy_cstr_field(&mut u.nodename, b"unloved-linux");
    copy_cstr_field(&mut u.release, b"23.0.0");
    copy_cstr_field(&mut u.version, b"Darwin Kernel Version 23.0.0");
    copy_cstr_field(&mut u.machine, b"x86_64");
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_core_libsystem_symbols() {
        assert!(resolve_libsystem_symbol("_printf").is_some());
        assert!(resolve_libsystem_symbol("_pthread_mutex_lock").is_some());
        assert!(resolve_libsystem_symbol("_os_unfair_lock_lock").is_some());
        assert!(resolve_libsystem_symbol("_sysctlbyname").is_some());
        assert!(resolve_libsystem_symbol("___stdoutp").is_some());
        assert!(resolve_libsystem_symbol("_CC_SHA256").is_some());
        assert!(resolve_libsystem_symbol("_CCRandomGenerateBytes").is_some());
        assert!(resolve_libsystem_symbol("__dyld_image_count").is_some());
        assert!(resolve_libsystem_symbol("__DefaultRuneLocale").is_some());
        assert!(resolve_libsystem_symbol("____chkstk_darwin").is_some());
        assert!(resolve_libsystem_symbol("_definitely_missing_symbol").is_none());
    }

    #[test]
    fn common_crypto_sha256_and_ctype_match_spec() {
        let digest = crypto::sha256_bytes(b"abc");
        assert_eq!(
            digest,
            [
                0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae,
                0x22, 0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61,
                0xf2, 0x00, 0x15, 0xad
            ]
        );
        assert_ne!(
            ctype::darwin_maskrune(b'A' as i32, ctype::CT_UPPER as u64),
            0
        );
        assert_eq!(
            ctype::darwin_maskrune(b'A' as i32, ctype::CT_DIGIT as u64),
            0
        );
        assert_eq!(ctype::darwin_tolower(b'Z' as i32), b'z' as i32);
    }

    #[test]
    fn translates_darwin_open_flags_and_errno() {
        let flags = darwin_open_flags_to_linux(0x0200 | 0x0400 | 1);
        assert_eq!(flags, libc::O_WRONLY | libc::O_CREAT | libc::O_TRUNC);
        assert_eq!(linux_errno_to_darwin(libc::EAGAIN), 35);
    }

    #[test]
    fn darwin_static_mutex_and_unfair_lock_work() {
        let mut mutex = sync::DarwinPthreadMutex {
            sig: 0x32AA_ABA7,
            opaque: [0; 56],
        };
        // SAFETY: Valid stack DarwinPthreadMutex with Darwin static magic.
        unsafe {
            assert_eq!(sync::darwin_pthread_mutex_lock(&raw mut mutex), 0);
            assert_eq!(sync::darwin_pthread_mutex_unlock(&raw mut mutex), 0);
            assert_eq!(sync::darwin_pthread_mutex_destroy(&raw mut mutex), 0);
        }

        let lock = std::sync::atomic::AtomicU32::new(0);
        // SAFETY: Valid AtomicU32 pointer.
        unsafe {
            assert!(sync::darwin_os_unfair_lock_trylock(
                (&raw const lock).cast_mut()
            ));
            assert!(!sync::darwin_os_unfair_lock_trylock(
                (&raw const lock).cast_mut()
            ));
            sync::darwin_os_unfair_lock_unlock((&raw const lock).cast_mut());
            sync::darwin_os_unfair_lock_lock((&raw const lock).cast_mut());
            sync::darwin_os_unfair_lock_unlock((&raw const lock).cast_mut());
        }
    }
}

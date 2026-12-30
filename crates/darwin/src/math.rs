//! Darwin math (`libm`), compiler intrinsics (`____chkstk_darwin`, `___sincosf_stret`),
//! `os_log`, `libc++`, and host `libgcc_s` stack-unwinding thunks.

use std::ffi::{c_char, c_int, c_uint, c_void, CStr, CString};
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::sync::{
    darwin_pthread_mutex_destroy, darwin_pthread_mutex_lock, darwin_pthread_mutex_unlock,
    DarwinPthreadMutex,
};

#[repr(C)]
pub struct SincosStretF {
    pub sinval: f32,
    pub cosval: f32,
}

#[repr(C)]
pub struct SincosStretD {
    pub sinval: f64,
    pub cosval: f64,
}

pub extern "C" fn darwin_sincosf_stret(x: f32) -> SincosStretF {
    let (s, c) = x.sin_cos();
    SincosStretF {
        sinval: s,
        cosval: c,
    }
}

pub extern "C" fn darwin_sincos_stret(x: f64) -> SincosStretD {
    let (s, c) = x.sin_cos();
    SincosStretD {
        sinval: s,
        cosval: c,
    }
}

/// Darwin `x86_64` stack-probe helper (`____chkstk_darwin`).
///
/// Expects allocation byte count in `%rax` and preserves all registers.
///
/// # Safety
/// Caller must obey the `x86_64` Darwin stack-probe ABI with size in `%rax`.
#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
pub unsafe extern "C" fn darwin_chkstk() {
    std::arch::naked_asm!(
        "push rcx",
        "push rax",
        "cmp rax, 0x1000",
        "lea rcx, [rsp + 24]",
        "jb 3f",
        "2:",
        "sub rcx, 0x1000",
        "test dword ptr [rcx], eax",
        "sub rax, 0x1000",
        "cmp rax, 0x1000",
        "ja 2b",
        "3:",
        "sub rcx, rax",
        "test dword ptr [rcx], eax",
        "pop rax",
        "pop rcx",
        "ret",
    );
}

/// # Safety
/// Non-x86_64 fallback placeholder.
#[cfg(not(target_arch = "x86_64"))]
pub unsafe extern "C" fn darwin_chkstk() {}

/// # Safety
/// `s` must be writable for `n` bytes.
pub unsafe extern "C" fn darwin_bzero(s: *mut c_void, n: usize) {
    if !s.is_null() && n > 0 {
        // SAFETY: Caller provides `n` writable bytes at `s`.
        unsafe { ptr::write_bytes(s.cast::<u8>(), 0, n) };
    }
}

/// # Safety
/// `dst` and `src` must follow `memcpy` contract for `n` bytes.
pub unsafe extern "C" fn darwin_memcpy_chk(
    dst: *mut c_void,
    src: *const c_void,
    n: usize,
    dstlen: usize,
) -> *mut c_void {
    assert!(n <= dstlen, "__memcpy_chk buffer overflow ({n} > {dstlen})");
    // SAFETY: Bounds checked above.
    unsafe { libc::memcpy(dst, src, n) }
}

/// # Safety
/// `dst` and `src` must follow `memmove` contract for `n` bytes.
pub unsafe extern "C" fn darwin_memmove_chk(
    dst: *mut c_void,
    src: *const c_void,
    n: usize,
    dstlen: usize,
) -> *mut c_void {
    assert!(
        n <= dstlen,
        "__memmove_chk buffer overflow ({n} > {dstlen})"
    );
    // SAFETY: Bounds checked above.
    unsafe { libc::memmove(dst, src, n) }
}

/// # Safety
/// `dst` must be writable for `n` bytes.
pub unsafe extern "C" fn darwin_memset_chk(
    dst: *mut c_void,
    c: c_int,
    n: usize,
    dstlen: usize,
) -> *mut c_void {
    assert!(n <= dstlen, "__memset_chk buffer overflow ({n} > {dstlen})");
    // SAFETY: Bounds checked above.
    unsafe { libc::memset(dst, c, n) }
}

/// # Safety
/// `src` must be NUL-terminated and `dst` writable for `dstlen` bytes.
pub unsafe extern "C" fn darwin_strcpy_chk(
    dst: *mut c_char,
    src: *const c_char,
    dstlen: usize,
) -> *mut c_char {
    // SAFETY: Valid C string per `strcpy` contract.
    let len = unsafe { libc::strlen(src) };
    assert!(
        len < dstlen,
        "__strcpy_chk buffer overflow ({len} >= {dstlen})"
    );
    // SAFETY: Bounds checked above.
    unsafe { libc::strcpy(dst, src) }
}

/// # Safety
/// `src` must be valid for `n` bytes and `dst` writable for `dstlen` bytes.
pub unsafe extern "C" fn darwin_strncpy_chk(
    dst: *mut c_char,
    src: *const c_char,
    n: usize,
    dstlen: usize,
) -> *mut c_char {
    assert!(
        n <= dstlen,
        "__strncpy_chk buffer overflow ({n} > {dstlen})"
    );
    // SAFETY: Bounds checked above.
    unsafe { libc::strncpy(dst, src, n) }
}

pub extern "C" fn darwin_udivti3(a_lo: u64, a_hi: u64, b_lo: u64, b_hi: u64) -> u128 {
    let a = (u128::from(a_hi) << 64) | u128::from(a_lo);
    let b = (u128::from(b_hi) << 64) | u128::from(b_lo);
    a / b
}

pub extern "C" fn darwin_umodti3(a_lo: u64, a_hi: u64, b_lo: u64, b_hi: u64) -> u128 {
    let a = (u128::from(a_hi) << 64) | u128::from(a_lo);
    let b = (u128::from(b_hi) << 64) | u128::from(b_lo);
    a % b
}

/// # Safety
/// Diagnostic pointers must be null or valid C strings.
pub unsafe extern "C" fn darwin_assert_rtn(
    func: *const c_char,
    file: *const c_char,
    line: c_int,
    expr: *const c_char,
) -> ! {
    // SAFETY: Best-effort diagnostic string read before aborting.
    unsafe {
        let fn_s = if func.is_null() {
            "?"
        } else {
            CStr::from_ptr(func).to_str().unwrap_or("?")
        };
        let file_s = if file.is_null() {
            "?"
        } else {
            CStr::from_ptr(file).to_str().unwrap_or("?")
        };
        let expr_s = if expr.is_null() {
            "?"
        } else {
            CStr::from_ptr(expr).to_str().unwrap_or("?")
        };
        tracing::error!(
            "Assertion failed: ({expr_s}), function {fn_s}, file {file_s}, line {line}"
        );
        libc::abort();
    }
}

// ---- os_log ----

#[unsafe(no_mangle)]
pub static OS_LOG_DEFAULT_STRUCT: [u64; 4] = [0; 4];

/// # Safety
/// `format` must be null or a valid C string.
pub unsafe extern "C" fn darwin_os_log_impl(
    _dso: *const c_void,
    _log: *const c_void,
    log_type: u8,
    format: *const c_char,
) {
    if !format.is_null() {
        // SAFETY: Valid C format string passed by guest.
        let msg = unsafe { CStr::from_ptr(format) }.to_string_lossy();
        tracing::debug!(target: "os_log", level = log_type, "{msg}");
    }
}

/// # Safety
/// Signpost hook has no special preconditions.
pub unsafe extern "C" fn darwin_os_signpost_emit() {}

// ---- libc++ & __cxa_guard_* ----

/// # Safety
/// `guard` must point to an aligned 64-bit Itanium ABI guard variable.
pub unsafe extern "C" fn darwin_cxa_guard_acquire(guard: *mut AtomicU64) -> c_int {
    if guard.is_null() {
        return 0;
    }
    // SAFETY: Caller passes pointer to 64-bit Itanium ABI guard variable.
    let g = unsafe { &*guard };
    loop {
        let cur = g.load(Ordering::Acquire);
        if (cur & 1) != 0 {
            return 0;
        }
        if (cur & 0x100) == 0
            && g.compare_exchange_weak(0, 0x100, Ordering::Acquire, Ordering::Relaxed)
                .is_ok()
        {
            return 1;
        }
        std::hint::spin_loop();
    }
}

/// # Safety
/// `guard` must point to a 64-bit guard variable.
pub unsafe extern "C" fn darwin_cxa_guard_release(guard: *mut AtomicU64) {
    if let Some(g) = unsafe { guard.as_ref() } {
        g.store(1, Ordering::Release);
    }
}

/// # Safety
/// `guard` must point to a 64-bit guard variable.
pub unsafe extern "C" fn darwin_cxa_guard_abort(guard: *mut AtomicU64) {
    if let Some(g) = unsafe { guard.as_ref() } {
        g.store(0, Ordering::Release);
    }
}

/// # Safety
/// Returned pointer must be released via [`darwin_cxx_delete`].
pub unsafe extern "C" fn darwin_cxx_new(size: usize) -> *mut c_void {
    // SAFETY: Standard C++ `operator new`.
    let p = unsafe { libc::malloc(size.max(1)) };
    assert!(!p.is_null(), "out of memory in operator new({size})");
    p
}

/// # Safety
/// `ptr_val` must be null or allocated by [`darwin_cxx_new`].
pub unsafe extern "C" fn darwin_cxx_delete(ptr_val: *mut c_void) {
    // SAFETY: Frees pointer allocated by `darwin_cxx_new`.
    unsafe { libc::free(ptr_val) };
}

/// # Safety
/// `mu` must point to a valid Darwin `std::__1::mutex` layout (`DarwinPthreadMutex`).
pub unsafe extern "C" fn darwin_cxx_mutex_lock(mu: *mut DarwinPthreadMutex) {
    if mu.is_null() {
        return;
    }
    // SAFETY: Zero-initialized `std::__1::mutex` defaults to `sig == 0` in Darwin libc++.
    unsafe {
        if (*mu).sig == 0 {
            (*mu).sig = 0x32AA_ABA7;
        }
        darwin_pthread_mutex_lock(mu);
    }
}

/// # Safety
/// `mu` must point to a locked [`DarwinPthreadMutex`].
pub unsafe extern "C" fn darwin_cxx_mutex_unlock(mu: *mut DarwinPthreadMutex) {
    if !mu.is_null() {
        // SAFETY: Valid `DarwinPthreadMutex`.
        unsafe { darwin_pthread_mutex_unlock(mu) };
    }
}

/// # Safety
/// `mu` must point to an unlocked [`DarwinPthreadMutex`].
pub unsafe extern "C" fn darwin_cxx_mutex_destroy(mu: *mut DarwinPthreadMutex) {
    if !mu.is_null() {
        // SAFETY: Valid `DarwinPthreadMutex`.
        unsafe { darwin_pthread_mutex_destroy(mu) };
    }
}

pub extern "C" fn darwin_clock_gettime_nsec_np(clk_id: c_int) -> u64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: Valid stack `timespec`.
    if unsafe { crate::darwin_clock_gettime(clk_id, &raw mut ts) } == 0 {
        (ts.tv_sec as u64)
            .saturating_mul(1_000_000_000)
            .saturating_add(ts.tv_nsec as u64)
    } else {
        0
    }
}

pub extern "C" fn darwin_tlv_atexit(_dtor: *const c_void, _obj: *mut c_void) {}

pub extern "C" fn darwin_availability_version_check(_count: u32, _versions: *const c_void) -> bool {
    true
}

pub extern "C" fn darwin_sin(x: f64) -> f64 {
    x.sin()
}
pub extern "C" fn darwin_sinf(x: f32) -> f32 {
    x.sin()
}
pub extern "C" fn darwin_sinh(x: f64) -> f64 {
    x.sinh()
}
pub extern "C" fn darwin_cos(x: f64) -> f64 {
    x.cos()
}
pub extern "C" fn darwin_cosf(x: f32) -> f32 {
    x.cos()
}
pub extern "C" fn darwin_cosh(x: f64) -> f64 {
    x.cosh()
}
pub extern "C" fn darwin_tan(x: f64) -> f64 {
    x.tan()
}
pub extern "C" fn darwin_tanf(x: f32) -> f32 {
    x.tan()
}
pub extern "C" fn darwin_tanh(x: f64) -> f64 {
    x.tanh()
}
pub extern "C" fn darwin_asin(x: f64) -> f64 {
    x.asin()
}
pub extern "C" fn darwin_asinf(x: f32) -> f32 {
    x.asin()
}
pub extern "C" fn darwin_asinh(x: f64) -> f64 {
    x.asinh()
}
pub extern "C" fn darwin_acos(x: f64) -> f64 {
    x.acos()
}
pub extern "C" fn darwin_acosf(x: f32) -> f32 {
    x.acos()
}
pub extern "C" fn darwin_acosh(x: f64) -> f64 {
    x.acosh()
}
pub extern "C" fn darwin_atan(x: f64) -> f64 {
    x.atan()
}
pub extern "C" fn darwin_atanf(x: f32) -> f32 {
    x.atan()
}
pub extern "C" fn darwin_atanh(x: f64) -> f64 {
    x.atanh()
}
pub extern "C" fn darwin_atan2(y: f64, x: f64) -> f64 {
    y.atan2(x)
}
pub extern "C" fn darwin_atan2f(y: f32, x: f32) -> f32 {
    y.atan2(x)
}
pub extern "C" fn darwin_exp(x: f64) -> f64 {
    x.exp()
}
pub extern "C" fn darwin_expf(x: f32) -> f32 {
    x.exp()
}
pub extern "C" fn darwin_exp2(x: f64) -> f64 {
    x.exp2()
}
pub extern "C" fn darwin_exp2f(x: f32) -> f32 {
    x.exp2()
}
pub extern "C" fn darwin_log(x: f64) -> f64 {
    x.ln()
}
pub extern "C" fn darwin_logf(x: f32) -> f32 {
    x.ln()
}
pub extern "C" fn darwin_log2(x: f64) -> f64 {
    x.log2()
}
pub extern "C" fn darwin_log2f(x: f32) -> f32 {
    x.log2()
}
pub extern "C" fn darwin_log10(x: f64) -> f64 {
    x.log10()
}
pub extern "C" fn darwin_log10f(x: f32) -> f32 {
    x.log10()
}
pub extern "C" fn darwin_pow(x: f64, y: f64) -> f64 {
    x.powf(y)
}
pub extern "C" fn darwin_powf(x: f32, y: f32) -> f32 {
    x.powf(y)
}
pub extern "C" fn darwin_cbrt(x: f64) -> f64 {
    x.cbrt()
}
pub extern "C" fn darwin_cbrtf(x: f32) -> f32 {
    x.cbrt()
}
pub extern "C" fn darwin_sqrt(x: f64) -> f64 {
    x.sqrt()
}
pub extern "C" fn darwin_sqrtf(x: f32) -> f32 {
    x.sqrt()
}
pub extern "C" fn darwin_ceil(x: f64) -> f64 {
    x.ceil()
}
pub extern "C" fn darwin_ceilf(x: f32) -> f32 {
    x.ceil()
}
pub extern "C" fn darwin_floor(x: f64) -> f64 {
    x.floor()
}
pub extern "C" fn darwin_floorf(x: f32) -> f32 {
    x.floor()
}
pub extern "C" fn darwin_round(x: f64) -> f64 {
    x.round()
}
pub extern "C" fn darwin_roundf(x: f32) -> f32 {
    x.round()
}
pub extern "C" fn darwin_trunc(x: f64) -> f64 {
    x.trunc()
}
pub extern "C" fn darwin_truncf(x: f32) -> f32 {
    x.trunc()
}
pub extern "C" fn darwin_fmod(x: f64, y: f64) -> f64 {
    x % y
}
pub extern "C" fn darwin_fmodf(x: f32, y: f32) -> f32 {
    x % y
}
pub extern "C" fn darwin_hypot(x: f64, y: f64) -> f64 {
    x.hypot(y)
}
pub extern "C" fn darwin_hypotf(x: f32, y: f32) -> f32 {
    x.hypot(y)
}
pub extern "C" fn darwin_copysign(x: f64, y: f64) -> f64 {
    x.copysign(y)
}
pub extern "C" fn darwin_copysignf(x: f32, y: f32) -> f32 {
    x.copysign(y)
}
pub extern "C" fn darwin_fma(x: f64, y: f64, z: f64) -> f64 {
    x.mul_add(y, z)
}
pub extern "C" fn darwin_fmaf(x: f32, y: f32, z: f32) -> f32 {
    x.mul_add(y, z)
}

fn host_rtld_sym(name: &str) -> Option<usize> {
    let cstr = CString::new(name).ok()?;
    // SAFETY: Looks up symbol in host loaded DSOs (e.g., `libgcc_s` for `_Unwind_*`).
    let p = unsafe { libc::dlsym(libc::RTLD_DEFAULT, cstr.as_ptr()) };
    if p.is_null() {
        None
    } else {
        Some(p as usize)
    }
}

/// Resolves Darwin math, compiler intrinsics, `os_log`, `libc++`, and `_Unwind_*`.
#[must_use]
pub fn resolve_math_and_runtime_symbol(normalized: &str) -> Option<usize> {
    if normalized.starts_with("_Unwind_") {
        return host_rtld_sym(normalized);
    }

    let addr: usize = match normalized {
        "__sincosf_stret" => darwin_sincosf_stret as *const () as usize,
        "__sincos_stret" => darwin_sincos_stret as *const () as usize,
        "___chkstk_darwin" => darwin_chkstk as *const () as usize,
        "__bzero" | "bzero" => darwin_bzero as *const () as usize,
        "__memcpy_chk" => darwin_memcpy_chk as *const () as usize,
        "__memmove_chk" => darwin_memmove_chk as *const () as usize,
        "__memset_chk" => darwin_memset_chk as *const () as usize,
        "__strcpy_chk" => darwin_strcpy_chk as *const () as usize,
        "__strncpy_chk" => darwin_strncpy_chk as *const () as usize,
        "__udivti3" => darwin_udivti3 as *const () as usize,
        "__umodti3" => darwin_umodti3 as *const () as usize,
        "__divti3" => darwin_divti3 as *const () as usize,
        "__modti3" => darwin_modti3 as *const () as usize,
        "__truncsfhf2" => darwin_truncsfhf2 as *const () as usize,
        "__assert_rtn" => darwin_assert_rtn as *const () as usize,
        "_tlv_atexit" => darwin_tlv_atexit as *const () as usize,
        "_availability_version_check" => darwin_availability_version_check as *const () as usize,
        "_dyld_is_objc_constant" => darwin_dyld_is_objc_constant as *const () as usize,
        "_os_system_version_get_current_version" => {
            darwin_os_system_version_get_current_version as *const () as usize
        }
        "_os_signpost_id_generate" => darwin_os_signpost_id_generate as *const () as usize,
        "clock_gettime_nsec_np" => darwin_clock_gettime_nsec_np as *const () as usize,
        "csops" => darwin_csops as *const () as usize,
        "pthread_get_stackaddr_np" => darwin_pthread_get_stackaddr_np as *const () as usize,
        "pthread_get_stacksize_np" => darwin_pthread_get_stacksize_np as *const () as usize,
        "pthread_key_init_np" => libc::pthread_key_create as *const () as usize,
        "arc4random_buf" => darwin_arc4random_buf as *const () as usize,

        "_os_log_default" => (&raw const OS_LOG_DEFAULT_STRUCT) as usize,
        "_os_log_impl" | "_os_log_error_impl" | "_os_log_debug_impl" | "_os_log_fault_impl" => {
            darwin_os_log_impl as *const () as usize
        }
        "_os_signpost_emit_with_name_impl" => darwin_os_signpost_emit as *const () as usize,

        "__cxa_guard_acquire" => darwin_cxa_guard_acquire as *const () as usize,
        "__cxa_guard_release" => darwin_cxa_guard_release as *const () as usize,
        "__cxa_guard_abort" => darwin_cxa_guard_abort as *const () as usize,
        "_Znwm" | "_Znam" | "_ZnwmSt11align_val_t" => darwin_cxx_new as *const () as usize,
        "_ZdlPv" | "_ZdaPv" | "_ZdlPvm" | "_ZdlPvmSt11align_val_t" => {
            darwin_cxx_delete as *const () as usize
        }
        "_ZNSt3__15mutex4lockEv" => darwin_cxx_mutex_lock as *const () as usize,
        "_ZNSt3__15mutex6unlockEv" => darwin_cxx_mutex_unlock as *const () as usize,
        "_ZNSt3__15mutexD1Ev" => darwin_cxx_mutex_destroy as *const () as usize,
        "_ZNSt3__16thread20hardware_concurrencyEv" => {
            darwin_hardware_concurrency as *const () as usize
        }
        "_ZNSt3__112__next_primeEm" => darwin_next_prime as *const () as usize,
        "__gxx_personality_v0" => darwin_gxx_personality_v0 as *const () as usize,

        "sin" => darwin_sin as *const () as usize,
        "sinf" => darwin_sinf as *const () as usize,
        "sinh" => darwin_sinh as *const () as usize,
        "cos" => darwin_cos as *const () as usize,
        "cosf" => darwin_cosf as *const () as usize,
        "cosh" => darwin_cosh as *const () as usize,
        "tan" => darwin_tan as *const () as usize,
        "tanf" => darwin_tanf as *const () as usize,
        "tanh" => darwin_tanh as *const () as usize,
        "asin" => darwin_asin as *const () as usize,
        "asinf" => darwin_asinf as *const () as usize,
        "asinh" => darwin_asinh as *const () as usize,
        "acos" => darwin_acos as *const () as usize,
        "acosf" => darwin_acosf as *const () as usize,
        "acosh" => darwin_acosh as *const () as usize,
        "atan" => darwin_atan as *const () as usize,
        "atanf" => darwin_atanf as *const () as usize,
        "atanh" => darwin_atanh as *const () as usize,
        "atan2" => darwin_atan2 as *const () as usize,
        "atan2f" => darwin_atan2f as *const () as usize,
        "exp" => darwin_exp as *const () as usize,
        "expf" => darwin_expf as *const () as usize,
        "exp2" => darwin_exp2 as *const () as usize,
        "exp2f" => darwin_exp2f as *const () as usize,
        "log" => darwin_log as *const () as usize,
        "logf" => darwin_logf as *const () as usize,
        "log2" => darwin_log2 as *const () as usize,
        "log2f" => darwin_log2f as *const () as usize,
        "log10" => darwin_log10 as *const () as usize,
        "log10f" => darwin_log10f as *const () as usize,
        "pow" => darwin_pow as *const () as usize,
        "powf" => darwin_powf as *const () as usize,
        "cbrt" => darwin_cbrt as *const () as usize,
        "cbrtf" => darwin_cbrtf as *const () as usize,
        "sqrt" => darwin_sqrt as *const () as usize,
        "sqrtf" => darwin_sqrtf as *const () as usize,
        "ceil" => darwin_ceil as *const () as usize,
        "ceilf" => darwin_ceilf as *const () as usize,
        "floor" => darwin_floor as *const () as usize,
        "floorf" => darwin_floorf as *const () as usize,
        "round" => darwin_round as *const () as usize,
        "roundf" => darwin_roundf as *const () as usize,
        "trunc" => darwin_trunc as *const () as usize,
        "truncf" => darwin_truncf as *const () as usize,
        "fmod" => darwin_fmod as *const () as usize,
        "fmodf" => darwin_fmodf as *const () as usize,
        "hypot" => darwin_hypot as *const () as usize,
        "hypotf" => darwin_hypotf as *const () as usize,
        "copysign" => darwin_copysign as *const () as usize,
        "copysignf" => darwin_copysignf as *const () as usize,
        "fma" => darwin_fma as *const () as usize,
        "fmaf" => darwin_fmaf as *const () as usize,
        "_pthread_cond_wait$NOCANCEL" | "pthread_cond_wait$NOCANCEL" => {
            crate::sync::darwin_pthread_cond_wait as *const () as usize
        }
        "pthread_mach_thread_np" => crate::dyld::darwin_dyld_image_count as *const () as usize,
        "malloc_size" => host_rtld_sym("malloc_usable_size")
            .unwrap_or(darwin_malloc_good_size as *const () as usize),
        "malloc_good_size" => darwin_malloc_good_size as *const () as usize,
        "malloc_default_zone" | "malloc_zone_from_ptr" => {
            darwin_malloc_default_zone as *const () as usize
        }
        "issetugid" => darwin_issetugid as *const () as usize,
        "os_log_create" => darwin_os_log_create as *const () as usize,
        "os_signpost_enabled" => darwin_os_signpost_enabled as *const () as usize,
        "__tolower_l" | "___tolower_l" => crate::ctype::darwin_tolower as *const () as usize,
        "__toupper_l" | "___toupper_l" => crate::ctype::darwin_toupper as *const () as usize,
        "asprintf_l" => darwin_asprintf_l as *const () as usize,
        "snprintf_l" => darwin_snprintf_l as *const () as usize,
        "sscanf_l" => darwin_sscanf_l as *const () as usize,
        "btowc_l" => host_rtld_sym("btowc")?,
        "wctob_l" => host_rtld_sym("wctob")?,
        "mbrlen_l" => host_rtld_sym("mbrlen")?,
        "mbrtowc_l" => host_rtld_sym("mbrtowc")?,
        "mbsnrtowcs_l" => host_rtld_sym("mbsnrtowcs")?,
        "mbsrtowcs_l" => host_rtld_sym("mbsrtowcs")?,
        "mbtowc_l" => host_rtld_sym("mbtowc")?,
        "wcrtomb_l" => host_rtld_sym("wcrtomb")?,
        "wcsnrtombs_l" => host_rtld_sym("wcsnrtombs")?,
        "localeconv_l" => host_rtld_sym("localeconv")?,
        "fopen" | "fopen$DARWIN_EXTSN" => crate::fs::darwin_fopen as *const () as usize,
        "asl_log" => darwin_os_signpost_emit as *const () as usize,
        "strtod_l" => darwin_strtod_l as *const () as usize,
        "strtof_l" => darwin_strtof_l as *const () as usize,
        "strtold_l" => darwin_strtod_l as *const () as usize,
        "strtoll_l" => darwin_strtoll_l as *const () as usize,
        "strtoull_l" => darwin_strtoull_l as *const () as usize,
        "freelocale" => darwin_freelocale as *const () as usize,
        "ldexp" | "frexp" | "modf" | "modff" | "nextafter" | "nextafterf" | "scalbn"
        | "scalbnf" | "nan" | "nanf" | "remainder" | "remainderf" | "remainderl" | "sinl"
        | "cosl" | "tanhf" | "ceill" | "floorl" | "roundl" | "llround" | "llroundf" | "truncl"
        | "rintl" | "expl" | "exp2l" | "logl" | "log2l" | "log10l" | "nearbyintl" | "erff"
        | "ilogbf" | "fmal" | "fmodl" | "asprintf" | "vasprintf" | "vfprintf" | "vsnprintf"
        | "sscanf" | "fclose" | "fseek" | "fseeko" | "ftell" | "ftello" | "getc" | "getline"
        | "ungetc" | "getwc" | "ungetwc" | "flockfile" | "funlockfile" | "putc" | "rewind"
        | "memchr" | "nanosleep" | "sysconf" | "strtod" | "strtof" | "strtold" | "strtoll"
        | "strtoull" | "strcoll_l" | "strxfrm_l" | "strftime_l" | "newlocale" | "setlocale"
        | "uselocale" | "wcscoll_l" | "wcsxfrm_l" | "wcslen" | "wcstod" | "wcstof" | "wcstol"
        | "wcstold" | "wcstoll" | "wcstoul" | "wcstoull" | "wmemchr" | "wmemcmp" | "wmemcpy"
        | "wmemmove" | "wmemset" | "swprintf" | "catopen" | "catgets" | "catclose" | "dlerror"
        | "backtrace" | "sigaction" | "signal" | "sigaltstack" | "waitpid" | "posix_spawn"
        | "vsyslog" | "environ" | "__progname" => {
            return host_rtld_sym(normalized);
        }
        "strerror_r" => darwin_strerror_r as *const () as usize,
        "dlopen" => darwin_dlopen as *const () as usize,
        "dlsym" => darwin_dlsym as *const () as usize,

        _ => return None,
    };

    let _unused: (c_uint,) = (0,);
    Some(addr)
}

/// Darwin/XSI `strerror_r(3)`: writes the error message for a Darwin errno into
/// `strerrbuf` and returns `0` on success (unlike glibc's GNU `strerror_r`,
/// which returns `char*`).
///
/// # Safety
/// `strerrbuf` must be writable for `buflen` bytes.
pub unsafe extern "C" fn darwin_strerror_r(
    errnum: c_int,
    strerrbuf: *mut std::ffi::c_char,
    buflen: usize,
) -> c_int {
    if strerrbuf.is_null() || buflen == 0 {
        return libc::EINVAL;
    }
    let linux_err = crate::errno::darwin_errno_to_linux(errnum);
    let msg_ptr = unsafe { libc::strerror(linux_err) };
    if msg_ptr.is_null() {
        return libc::EINVAL;
    }
    let msg = unsafe { std::ffi::CStr::from_ptr(msg_ptr) }.to_bytes();
    let copy_len = msg.len().min(buflen - 1);
    unsafe {
        std::ptr::copy_nonoverlapping(msg.as_ptr(), strerrbuf.cast::<u8>(), copy_len);
        *strerrbuf.add(copy_len) = 0;
    }
    if msg.len() >= buflen {
        libc::ERANGE
    } else {
        0
    }
}

pub type GuestDlopenFn = extern "C" fn(*const std::ffi::c_char, c_int) -> *mut c_void;
pub type GuestDlsymFn = extern "C" fn(*mut c_void, *const std::ffi::c_char) -> *mut c_void;

static GUEST_DLOPEN_HOOK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static GUEST_DLSYM_HOOK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Registers guest Mach-O `dlopen`/`dlsym` handlers provided by `unloved-linker`.
pub fn set_guest_dl_hooks(dlopen: GuestDlopenFn, dlsym: GuestDlsymFn) {
    GUEST_DLOPEN_HOOK.store(
        dlopen as *const () as usize,
        std::sync::atomic::Ordering::Release,
    );
    GUEST_DLSYM_HOOK.store(
        dlsym as *const () as usize,
        std::sync::atomic::Ordering::Release,
    );
}

/// Darwin-compatible `dlopen` trying the guest Mach-O loader hook before host `libc::dlopen`.
///
/// # Safety
/// `path` must be null or a valid NUL-terminated C string.
pub unsafe extern "C" fn darwin_dlopen(path: *const std::ffi::c_char, mode: c_int) -> *mut c_void {
    if !path.is_null() {
        let hook = GUEST_DLOPEN_HOOK.load(std::sync::atomic::Ordering::Acquire);
        if hook != 0 {
            let f: GuestDlopenFn = unsafe { std::mem::transmute(hook) };
            let h = f(path, mode);
            if !h.is_null() {
                return h;
            }
        }
    }
    let linux_mode = if mode == 0 {
        libc::RTLD_LAZY
    } else {
        mode & (libc::RTLD_LAZY | libc::RTLD_NOW | libc::RTLD_GLOBAL | libc::RTLD_LOCAL)
    };
    let linux_mode = if (linux_mode & (libc::RTLD_LAZY | libc::RTLD_NOW)) == 0 {
        linux_mode | libc::RTLD_LAZY
    } else {
        linux_mode
    };
    unsafe { libc::dlopen(path, linux_mode) }
}

/// Darwin-compatible `dlsym` checking guest Mach-O exports first and translating macOS
/// sentinel handles (`RTLD_DEFAULT=-2`, `RTLD_SELF=-3`, `RTLD_MAIN_ONLY=-5`) to Linux `RTLD_DEFAULT`.
///
/// # Safety
/// `symbol` must be a valid NUL-terminated C string.
pub unsafe extern "C" fn darwin_dlsym(
    handle: *mut c_void,
    symbol: *const std::ffi::c_char,
) -> *mut c_void {
    if symbol.is_null() {
        return std::ptr::null_mut();
    }
    let hook = GUEST_DLSYM_HOOK.load(std::sync::atomic::Ordering::Acquire);
    if hook != 0 {
        let f: GuestDlsymFn = unsafe { std::mem::transmute(hook) };
        let res = f(handle, symbol);
        if !res.is_null() {
            return res;
        }
    }
    let linux_handle = match handle as isize {
        -2 | -3 | -5 => libc::RTLD_DEFAULT, // RTLD_DEFAULT / RTLD_SELF / RTLD_MAIN_ONLY on Darwin
        -1 => libc::RTLD_NEXT,
        _ => handle,
    };
    let name = unsafe { std::ffi::CStr::from_ptr(symbol) }.to_string_lossy();
    // Guest-linked images (e.g. App.framework/App's AOT Dart snapshot symbols)
    // are not visible to host `libc::dlsym`.
    if let Some(addr) = crate::dyld::lookup_guest_global_symbol(&name) {
        return addr as *mut c_void;
    }
    // Never pass synthetic guest dlopen handles (0x0000_d200_... / 0x0000_d300_...)
    // to glibc `dlsym`, which dereferences them as `struct link_map*`.
    let raw_h = handle as usize;
    if (0x0000_d000_0000_0000..0x0000_e000_0000_0000).contains(&raw_h) {
        tracing::debug!("darwin_dlsym(guest_handle={handle:?}, sym='{name}') -> null");
        return std::ptr::null_mut();
    }
    let res = unsafe { libc::dlsym(linux_handle, symbol) };
    if res.is_null() {
        tracing::debug!("darwin_dlsym(handle={handle:?}, sym='{name}') -> null");
    }
    res
}

pub extern "C" fn darwin_divti3(a_lo: u64, a_hi: u64, b_lo: u64, b_hi: u64) -> i128 {
    let a = ((i128::from(a_hi as i64)) << 64) | i128::from(a_lo);
    let b = ((i128::from(b_hi as i64)) << 64) | i128::from(b_lo);
    a / b
}

pub extern "C" fn darwin_modti3(a_lo: u64, a_hi: u64, b_lo: u64, b_hi: u64) -> i128 {
    let a = ((i128::from(a_hi as i64)) << 64) | i128::from(a_lo);
    let b = ((i128::from(b_hi as i64)) << 64) | i128::from(b_lo);
    a % b
}

pub extern "C" fn darwin_truncsfhf2(val: f32) -> u16 {
    let bits = val.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32;
    let mant = bits & 0x007f_ffff;
    if exp == 0xff {
        return sign | 0x7c00 | if mant != 0 { 0x0200 } else { 0 };
    }
    let half_exp = exp - 127 + 15;
    if half_exp >= 0x1f {
        return sign | 0x7c00;
    }
    if half_exp <= 0 {
        return sign;
    }
    sign | ((half_exp as u16) << 10) | ((mant >> 13) as u16)
}

pub extern "C" fn darwin_dyld_is_objc_constant(_addr: *const c_void) -> bool {
    false
}

pub extern "C" fn darwin_os_system_version_get_current_version(_ver: *mut c_void) -> u8 {
    0
}

pub extern "C" fn darwin_os_signpost_id_generate(_log: *const c_void) -> u64 {
    1
}

pub extern "C" fn darwin_csops(_pid: c_int, _ops: u32, _buf: *mut c_void, _sz: usize) -> c_int {
    0
}

/// # Safety
/// `buf` must be writable for `nbytes` bytes.
pub unsafe extern "C" fn darwin_arc4random_buf(buf: *mut c_void, nbytes: usize) {
    // SAFETY: Backed by `CCRandomGenerateBytes` (`getrandom`).
    unsafe { crate::crypto::cc_random_generate_bytes(buf, nbytes) };
}

pub extern "C" fn darwin_pthread_get_stackaddr_np(t: libc::pthread_t) -> *mut c_void {
    // SAFETY: Queries Linux pthread stack attributes and returns the top of stack (Darwin convention).
    unsafe {
        let mut attr: libc::pthread_attr_t = std::mem::zeroed();
        if libc::pthread_getattr_np(t, &raw mut attr) == 0 {
            let mut stackaddr: *mut c_void = ptr::null_mut();
            let mut stacksize: usize = 0;
            let rc = libc::pthread_attr_getstack(
                &raw const attr,
                &raw mut stackaddr,
                &raw mut stacksize,
            );
            libc::pthread_attr_destroy(&raw mut attr);
            if rc == 0 && !stackaddr.is_null() {
                return stackaddr.cast::<u8>().add(stacksize).cast();
            }
        }
    }
    ptr::null_mut()
}

pub extern "C" fn darwin_pthread_get_stacksize_np(t: libc::pthread_t) -> usize {
    // SAFETY: Queries Linux pthread stack size.
    unsafe {
        let mut attr: libc::pthread_attr_t = std::mem::zeroed();
        if libc::pthread_getattr_np(t, &raw mut attr) == 0 {
            let mut stackaddr: *mut c_void = ptr::null_mut();
            let mut stacksize: usize = 0;
            let rc = libc::pthread_attr_getstack(
                &raw const attr,
                &raw mut stackaddr,
                &raw mut stacksize,
            );
            libc::pthread_attr_destroy(&raw mut attr);
            if rc == 0 && stacksize > 0 {
                return stacksize;
            }
        }
    }
    8 * 1024 * 1024
}

pub extern "C" fn darwin_hardware_concurrency() -> c_uint {
    std::thread::available_parallelism()
        .map(|n| n.get() as c_uint)
        .unwrap_or(1)
}

pub extern "C" fn darwin_next_prime(n: usize) -> usize {
    let mut candidate = n.max(2);
    loop {
        if (2..)
            .take_while(|d| d * d <= candidate)
            .all(|d| candidate % d != 0)
        {
            return candidate;
        }
        candidate += 1;
    }
}

pub extern "C" fn darwin_gxx_personality_v0(
    _v: c_int,
    _a: c_int,
    _c: u64,
    _o: *mut c_void,
    _ctx: *mut c_void,
) -> c_int {
    8
}

pub extern "C" fn darwin_malloc_good_size(size: usize) -> usize {
    (size + 15) & !15
}

pub extern "C" fn darwin_malloc_default_zone() -> *const c_void {
    (&raw const OS_LOG_DEFAULT_STRUCT).cast()
}

pub extern "C" fn darwin_issetugid() -> c_int {
    0
}

pub extern "C" fn darwin_os_log_create(
    _subsys: *const c_char,
    _cat: *const c_char,
) -> *const c_void {
    (&raw const OS_LOG_DEFAULT_STRUCT).cast()
}

pub extern "C" fn darwin_os_signpost_enabled(_log: *const c_void) -> bool {
    false
}

/// Drops the trailing Darwin `locale_t` parameter (`rdx`) for `snprintf_l(s, n, loc, fmt, ...)`.
///
/// # Safety
/// Must obey `x86_64` SysV variadic C calling convention.
#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
pub unsafe extern "C" fn darwin_snprintf_l() {
    std::arch::naked_asm!(
        "mov rdx, rcx",
        "mov rcx, r8",
        "mov r8, r9",
        "jmp {target}",
        target = sym libc::snprintf,
    );
}

#[cfg(not(target_arch = "x86_64"))]
pub unsafe extern "C" fn darwin_snprintf_l() {}

/// Drops the Darwin `locale_t` parameter (`rsi`) for `sscanf_l(s, loc, fmt, ...)`.
///
/// # Safety
/// Must obey `x86_64` SysV variadic C calling convention.
#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
pub unsafe extern "C" fn darwin_sscanf_l() {
    std::arch::naked_asm!(
        "mov rsi, rdx",
        "mov rdx, rcx",
        "mov rcx, r8",
        "mov r8, r9",
        "jmp {target}",
        target = sym libc::sscanf,
    );
}

#[cfg(not(target_arch = "x86_64"))]
pub unsafe extern "C" fn darwin_sscanf_l() {}

fn c_locale() -> libc::locale_t {
    static LOC: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *LOC.get_or_init(|| unsafe {
        libc::newlocale(libc::LC_ALL_MASK, c"C".as_ptr(), ptr::null_mut()) as usize
    }) as libc::locale_t
}

#[inline]
fn resolve_locale(loc: libc::locale_t) -> libc::locale_t {
    if loc.is_null() {
        c_locale()
    } else {
        loc
    }
}

/// # Safety
/// Arguments must obey C `strtod_l(nptr, endptr, loc)`.
pub unsafe extern "C" fn darwin_strtod_l(
    nptr: *const c_char,
    endptr: *mut *mut c_char,
    loc: libc::locale_t,
) -> f64 {
    unsafe { strtod_l(nptr, endptr, resolve_locale(loc)) }
}

/// # Safety
/// Arguments must obey C `strtof_l(nptr, endptr, loc)`.
pub unsafe extern "C" fn darwin_strtof_l(
    nptr: *const c_char,
    endptr: *mut *mut c_char,
    loc: libc::locale_t,
) -> f32 {
    unsafe { strtof_l(nptr, endptr, resolve_locale(loc)) }
}

/// # Safety
/// Arguments must obey C `strtoll_l(nptr, endptr, base, loc)`.
pub unsafe extern "C" fn darwin_strtoll_l(
    nptr: *const c_char,
    endptr: *mut *mut c_char,
    base: c_int,
    loc: libc::locale_t,
) -> i64 {
    unsafe { strtoll_l(nptr, endptr, base, resolve_locale(loc)) }
}

/// # Safety
/// Arguments must obey C `strtoull_l(nptr, endptr, base, loc)`.
pub unsafe extern "C" fn darwin_strtoull_l(
    nptr: *const c_char,
    endptr: *mut *mut c_char,
    base: c_int,
    loc: libc::locale_t,
) -> u64 {
    unsafe { strtoull_l(nptr, endptr, base, resolve_locale(loc)) }
}

/// # Safety
/// `loc` must be null or a valid `locale_t` from `newlocale`.
pub unsafe extern "C" fn darwin_freelocale(loc: libc::locale_t) {
    if !loc.is_null() && loc != c_locale() {
        unsafe { libc::freelocale(loc) };
    }
}

unsafe extern "C" {
    fn asprintf(strp: *mut *mut c_char, fmt: *const c_char, ...) -> c_int;
    fn strtod_l(nptr: *const c_char, endptr: *mut *mut c_char, loc: libc::locale_t) -> f64;
    fn strtof_l(nptr: *const c_char, endptr: *mut *mut c_char, loc: libc::locale_t) -> f32;
    fn strtoll_l(
        nptr: *const c_char,
        endptr: *mut *mut c_char,
        base: c_int,
        loc: libc::locale_t,
    ) -> i64;
    fn strtoull_l(
        nptr: *const c_char,
        endptr: *mut *mut c_char,
        base: c_int,
        loc: libc::locale_t,
    ) -> u64;
}

/// Drops the Darwin `locale_t` parameter (`rsi`) for `asprintf_l(strp, loc, fmt, ...)`.
///
/// # Safety
/// Must obey `x86_64` SysV variadic C calling convention.
#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
pub unsafe extern "C" fn darwin_asprintf_l() {
    std::arch::naked_asm!(
        "mov rsi, rdx",
        "mov rdx, rcx",
        "mov rcx, r8",
        "mov r8, r9",
        "jmp {target}",
        target = sym asprintf,
    );
}

#[cfg(not(target_arch = "x86_64"))]
pub unsafe extern "C" fn darwin_asprintf_l() {}

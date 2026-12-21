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
    x.sin()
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
        "__assert_rtn" => darwin_assert_rtn as *const () as usize,
        "_tlv_atexit" => darwin_tlv_atexit as *const () as usize,
        "_availability_version_check" => darwin_availability_version_check as *const () as usize,
        "clock_gettime_nsec_np" => darwin_clock_gettime_nsec_np as *const () as usize,

        "_os_log_default" => (&raw const OS_LOG_DEFAULT_STRUCT) as usize,
        "_os_log_impl" | "_os_log_error_impl" | "_os_log_debug_impl" | "_os_log_fault_impl" => {
            darwin_os_log_impl as *const () as usize
        }
        "_os_signpost_emit_with_name_impl" => darwin_os_signpost_emit as *const () as usize,

        "__cxa_guard_acquire" => darwin_cxa_guard_acquire as *const () as usize,
        "__cxa_guard_release" => darwin_cxa_guard_release as *const () as usize,
        "__cxa_guard_abort" => darwin_cxa_guard_abort as *const () as usize,
        "_Znwm" | "_Znam" => darwin_cxx_new as *const () as usize,
        "_ZdlPv" | "_ZdaPv" => darwin_cxx_delete as *const () as usize,
        "_ZNSt3__15mutex4lockEv" => darwin_cxx_mutex_lock as *const () as usize,
        "_ZNSt3__15mutex6unlockEv" => darwin_cxx_mutex_unlock as *const () as usize,
        "_ZNSt3__15mutexD1Ev" => darwin_cxx_mutex_destroy as *const () as usize,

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
        "ldexp" | "frexp" | "modf" | "nextafter" | "scalbn" | "nan" | "nanf" => {
            return host_rtld_sym(normalized);
        }

        _ => return None,
    };

    let _unused: (c_uint,) = (0,);
    Some(addr)
}

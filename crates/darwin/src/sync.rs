//! Darwin pthread, mutex, condition variable, rwlock, once, and `os_unfair_lock` compatibility.
//!
//! Darwin `pthread_mutex_t` (64 bytes), `pthread_rwlock_t` (200 bytes), and
//! `pthread_once_t` (16 bytes) are at least as large as their Linux glibc
//! equivalents (`40`, `56`, `4` bytes), allowing inline storage; `pthread_cond_t`
//! (`48` bytes on both) uses a heap-allocated Linux condvar pointer in `opaque`.

use std::ffi::{c_int, c_long, c_void};
use std::ptr;
use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};

const _DARWIN_MUTEX_SIG_INIT: c_long = 0x32AA_ABA7;
const DARWIN_COND_SIG_INIT: c_long = 0x3CB0_B1BB;
const _DARWIN_RWLOCK_SIG_INIT: c_long = 0x2DA8_B3B4;
const DARWIN_ONCE_SIG_INIT: c_long = 0x30B1_BCBA;
const INITIALIZED_TAG: c_long = 0x554E_4C56; // "UNLV"

#[repr(C)]
pub struct DarwinPthreadMutex {
    pub sig: c_long,
    pub opaque: [u8; 56],
}

#[repr(C)]
pub struct DarwinPthreadCond {
    pub sig: c_long,
    pub opaque: [u8; 40],
}

#[repr(C)]
pub struct DarwinPthreadRwlock {
    pub sig: c_long,
    pub opaque: [u8; 192],
}

#[repr(C)]
pub struct DarwinPthreadOnce {
    pub sig: c_long,
    pub opaque: [u8; 8],
}

#[repr(C)]
pub struct DarwinPthreadMutexAttr {
    pub sig: c_long,
    pub opaque: [u8; 8],
}

const _: () = {
    assert!(std::mem::size_of::<libc::pthread_mutex_t>() <= 56);
    assert!(std::mem::size_of::<*mut libc::pthread_cond_t>() <= 40);
    assert!(std::mem::size_of::<libc::pthread_rwlock_t>() <= 192);
    assert!(std::mem::size_of::<libc::pthread_mutexattr_t>() <= 8);
};

// ---- os_unfair_lock ----

/// Locks an `os_unfair_lock` (`u32` atomic spin + Linux `futex` wait).
///
/// # Safety
/// `lock` must point to an aligned `AtomicU32` (4 bytes).
pub unsafe extern "C" fn darwin_os_unfair_lock_lock(lock: *mut AtomicU32) {
    if lock.is_null() {
        return;
    }
    // SAFETY: Caller provides valid `AtomicU32`.
    let atom = unsafe { &*lock };
    while atom
        .compare_exchange_weak(0, 1, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        // SAFETY: `FUTEX_WAIT` sleeps only while `*lock == 1`.
        unsafe {
            libc::syscall(
                libc::SYS_futex,
                lock,
                libc::FUTEX_WAIT | libc::FUTEX_PRIVATE_FLAG,
                1,
                ptr::null::<libc::timespec>(),
                ptr::null::<u32>(),
                0,
            );
        }
    }
}

/// Attempts to acquire an `os_unfair_lock`.
///
/// # Safety
/// `lock` must point to an aligned `AtomicU32`.
pub unsafe extern "C" fn darwin_os_unfair_lock_trylock(lock: *mut AtomicU32) -> bool {
    if lock.is_null() {
        return false;
    }
    // SAFETY: Caller provides valid `AtomicU32`.
    let atom = unsafe { &*lock };
    atom.compare_exchange(0, 1, Ordering::Acquire, Ordering::Relaxed)
        .is_ok()
}

/// Unlocks an `os_unfair_lock`.
///
/// # Safety
/// `lock` must point to an aligned `AtomicU32`.
pub unsafe extern "C" fn darwin_os_unfair_lock_unlock(lock: *mut AtomicU32) {
    if lock.is_null() {
        return;
    }
    // SAFETY: Caller provides valid `AtomicU32`.
    let atom = unsafe { &*lock };
    atom.store(0, Ordering::Release);
    // SAFETY: Wake one waiter on the lock word.
    unsafe {
        libc::syscall(
            libc::SYS_futex,
            lock,
            libc::FUTEX_WAKE | libc::FUTEX_PRIVATE_FLAG,
            1,
            ptr::null::<libc::timespec>(),
            ptr::null::<u32>(),
            0,
        );
    }
}

/// Asserts lock ownership (no-op unless unlocked).
///
/// # Safety
/// `lock` must point to an aligned `AtomicU32`.
pub unsafe extern "C" fn darwin_os_unfair_lock_assert_owner(lock: *const AtomicU32) {
    if !lock.is_null() {
        // SAFETY: Caller guarantees valid pointer.
        let atom = unsafe { &*lock };
        if atom.load(Ordering::Relaxed) == 0 {
            tracing::error!("os_unfair_lock_assert_owner failed: lock is not held");
            // SAFETY: Abort on assertion failure matching Apple libSystem behavior.
            unsafe { libc::abort() };
        }
    }
}

// ---- pthread mutex ----

unsafe fn ensure_linux_mutex(m: *mut DarwinPthreadMutex) -> *mut libc::pthread_mutex_t {
    // SAFETY: Caller guarantees `m` is valid.
    let m_ref = unsafe { &mut *m };
    let sig_atom = unsafe { &*(&raw mut (*m).sig).cast::<AtomicI64>() };
    loop {
        let cur = sig_atom.load(Ordering::Acquire);
        if cur == INITIALIZED_TAG {
            return m_ref.opaque.as_mut_ptr().cast::<libc::pthread_mutex_t>();
        }
        if sig_atom
            .compare_exchange(cur, 1, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            let mut zero_mutex: libc::pthread_mutex_t = unsafe { std::mem::zeroed() };
            // SAFETY: Initializes a default Linux pthread_mutex_t inside `opaque`.
            unsafe {
                libc::pthread_mutex_init(&raw mut zero_mutex, ptr::null());
                ptr::write_unaligned(
                    m_ref.opaque.as_mut_ptr().cast::<libc::pthread_mutex_t>(),
                    zero_mutex,
                );
            }
            sig_atom.store(INITIALIZED_TAG, Ordering::Release);
            return m_ref.opaque.as_mut_ptr().cast::<libc::pthread_mutex_t>();
        }
        // SAFETY: Yield while another thread finishes initialization.
        unsafe { libc::sched_yield() };
    }
}

/// # Safety
/// `attr` must be writable.
pub unsafe extern "C" fn darwin_pthread_mutexattr_init(attr: *mut DarwinPthreadMutexAttr) -> c_int {
    if attr.is_null() {
        return libc::EINVAL;
    }
    // SAFETY: Caller guarantees `attr` is writable; Linux `pthread_mutexattr_t` fits in 8 bytes.
    unsafe {
        (*attr).sig = INITIALIZED_TAG;
        libc::pthread_mutexattr_init((*attr).opaque.as_mut_ptr().cast())
    }
}

/// # Safety
/// `attr` must be valid.
pub unsafe extern "C" fn darwin_pthread_mutexattr_destroy(
    attr: *mut DarwinPthreadMutexAttr,
) -> c_int {
    if attr.is_null() {
        return libc::EINVAL;
    }
    // SAFETY: Valid `pthread_mutexattr_t` in `opaque`.
    unsafe { libc::pthread_mutexattr_destroy((*attr).opaque.as_mut_ptr().cast()) }
}

/// # Safety
/// `attr` must be valid.
pub unsafe extern "C" fn darwin_pthread_mutexattr_settype(
    attr: *mut DarwinPthreadMutexAttr,
    ty: c_int,
) -> c_int {
    if attr.is_null() {
        return libc::EINVAL;
    }
    // Darwin: PTHREAD_MUTEX_NORMAL=0, ERRORCHECK=1, RECURSIVE=2.
    let linux_ty = match ty {
        0 => libc::PTHREAD_MUTEX_NORMAL,
        1 => libc::PTHREAD_MUTEX_ERRORCHECK,
        2 => libc::PTHREAD_MUTEX_RECURSIVE,
        _ => return libc::EINVAL,
    };
    // SAFETY: Valid `pthread_mutexattr_t` in `opaque`.
    unsafe { libc::pthread_mutexattr_settype((*attr).opaque.as_mut_ptr().cast(), linux_ty) }
}

/// # Safety
/// `mutex` must be writable and `attr` valid or null.
pub unsafe extern "C" fn darwin_pthread_mutex_init(
    mutex: *mut DarwinPthreadMutex,
    attr: *const DarwinPthreadMutexAttr,
) -> c_int {
    if mutex.is_null() {
        return libc::EINVAL;
    }
    let attr_ptr = if attr.is_null() {
        ptr::null()
    } else {
        // SAFETY: Caller provides valid `attr`.
        unsafe { (*attr).opaque.as_ptr().cast() }
    };
    // SAFETY: Initializes `pthread_mutex_t` inside `opaque`.
    unsafe {
        (*mutex).sig = INITIALIZED_TAG;
        libc::pthread_mutex_init((*mutex).opaque.as_mut_ptr().cast(), attr_ptr)
    }
}

/// # Safety
/// `mutex` must be valid.
pub unsafe extern "C" fn darwin_pthread_mutex_destroy(mutex: *mut DarwinPthreadMutex) -> c_int {
    if mutex.is_null() {
        return libc::EINVAL;
    }
    // SAFETY: `mutex` is non-null.
    unsafe {
        if (*mutex).sig == INITIALIZED_TAG {
            libc::pthread_mutex_destroy((*mutex).opaque.as_mut_ptr().cast())
        } else {
            0
        }
    }
}

/// # Safety
/// `mutex` must be valid.
pub unsafe extern "C" fn darwin_pthread_mutex_lock(mutex: *mut DarwinPthreadMutex) -> c_int {
    if mutex.is_null() {
        return libc::EINVAL;
    }
    // SAFETY: Ensures static initializers are converted before locking.
    unsafe { libc::pthread_mutex_lock(ensure_linux_mutex(mutex)) }
}

/// # Safety
/// `mutex` must be valid.
pub unsafe extern "C" fn darwin_pthread_mutex_trylock(mutex: *mut DarwinPthreadMutex) -> c_int {
    if mutex.is_null() {
        return libc::EINVAL;
    }
    // SAFETY: Ensures static initializers are converted before trylocking.
    unsafe { libc::pthread_mutex_trylock(ensure_linux_mutex(mutex)) }
}

/// # Safety
/// `mutex` must be valid.
pub unsafe extern "C" fn darwin_pthread_mutex_unlock(mutex: *mut DarwinPthreadMutex) -> c_int {
    if mutex.is_null() {
        return libc::EINVAL;
    }
    // SAFETY: `mutex` was locked after initialization.
    unsafe { libc::pthread_mutex_unlock((*mutex).opaque.as_mut_ptr().cast()) }
}

// ---- pthread cond ----

unsafe fn ensure_linux_cond(c: *mut DarwinPthreadCond) -> *mut libc::pthread_cond_t {
    // SAFETY: Caller guarantees `c` is valid; atomically transition `sig` from
    // `DARWIN_COND_SIG_INIT`/0 -> 1 (initializing) -> `INITIALIZED_TAG`.
    let sig_atom = unsafe { &*(&raw mut (*c).sig).cast::<AtomicI64>() };
    loop {
        let cur = sig_atom.load(Ordering::Acquire);
        if cur == INITIALIZED_TAG {
            // SAFETY: `opaque[0..8]` holds the initialized `*mut libc::pthread_cond_t`.
            return unsafe {
                ptr::read_unaligned((*c).opaque.as_ptr().cast::<*mut libc::pthread_cond_t>())
            };
        }
        if (cur == DARWIN_COND_SIG_INIT || cur != 1)
            && sig_atom
                .compare_exchange(cur, 1, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            // SAFETY: Heap-allocate `pthread_cond_t` because Linux `pthread_cond_t` is 48 bytes
            // while Darwin's `opaque` is 40 bytes.
            let mut boxed = Box::new(unsafe { std::mem::zeroed::<libc::pthread_cond_t>() });
            unsafe { libc::pthread_cond_init(&raw mut *boxed, ptr::null()) };
            let raw = Box::into_raw(boxed);
            unsafe {
                ptr::write_unaligned(
                    (*c).opaque.as_mut_ptr().cast::<*mut libc::pthread_cond_t>(),
                    raw,
                );
            }
            sig_atom.store(INITIALIZED_TAG, Ordering::Release);
            return raw;
        }
        // SAFETY: Yield while another thread finishes initialization.
        unsafe { libc::sched_yield() };
    }
}

/// # Safety
/// `cond` must be writable.
pub unsafe extern "C" fn darwin_pthread_cond_init(
    cond: *mut DarwinPthreadCond,
    _attr: *const c_void,
) -> c_int {
    if cond.is_null() {
        return libc::EINVAL;
    }
    // SAFETY: Heap-allocates and initializes `pthread_cond_t`.
    let mut boxed = Box::new(unsafe { std::mem::zeroed::<libc::pthread_cond_t>() });
    let rc = unsafe { libc::pthread_cond_init(&raw mut *boxed, ptr::null()) };
    if rc != 0 {
        return rc;
    }
    let raw = Box::into_raw(boxed);
    // SAFETY: `cond` is non-null and writable.
    unsafe {
        ptr::write_unaligned(
            (*cond)
                .opaque
                .as_mut_ptr()
                .cast::<*mut libc::pthread_cond_t>(),
            raw,
        );
        (*cond).sig = INITIALIZED_TAG;
    }
    0
}

/// # Safety
/// `cond` must be valid.
pub unsafe extern "C" fn darwin_pthread_cond_destroy(cond: *mut DarwinPthreadCond) -> c_int {
    if cond.is_null() {
        return libc::EINVAL;
    }
    // SAFETY: Destroys and frees boxed `pthread_cond_t` if initialized.
    unsafe {
        if (*cond).sig == INITIALIZED_TAG {
            let raw =
                ptr::read_unaligned((*cond).opaque.as_ptr().cast::<*mut libc::pthread_cond_t>());
            let rc = libc::pthread_cond_destroy(raw);
            drop(Box::from_raw(raw));
            (*cond).sig = 0;
            rc
        } else {
            0
        }
    }
}

/// # Safety
/// `cond` and `mutex` must be valid.
pub unsafe extern "C" fn darwin_pthread_cond_wait(
    cond: *mut DarwinPthreadCond,
    mutex: *mut DarwinPthreadMutex,
) -> c_int {
    if cond.is_null() || mutex.is_null() {
        return libc::EINVAL;
    }
    // SAFETY: Ensures both are initialized before waiting.
    unsafe { libc::pthread_cond_wait(ensure_linux_cond(cond), ensure_linux_mutex(mutex)) }
}

/// # Safety
/// `cond`, `mutex`, and `abstime` must be valid.
pub unsafe extern "C" fn darwin_pthread_cond_timedwait(
    cond: *mut DarwinPthreadCond,
    mutex: *mut DarwinPthreadMutex,
    abstime: *const libc::timespec,
) -> c_int {
    if cond.is_null() || mutex.is_null() || abstime.is_null() {
        return libc::EINVAL;
    }
    // SAFETY: Ensures both are initialized before timedwait.
    unsafe {
        libc::pthread_cond_timedwait(ensure_linux_cond(cond), ensure_linux_mutex(mutex), abstime)
    }
}

/// # Safety
/// `cond` must be valid.
pub unsafe extern "C" fn darwin_pthread_cond_signal(cond: *mut DarwinPthreadCond) -> c_int {
    if cond.is_null() {
        return libc::EINVAL;
    }
    // SAFETY: Ensures cond is initialized.
    unsafe { libc::pthread_cond_signal(ensure_linux_cond(cond)) }
}

/// # Safety
/// `cond` must be valid.
pub unsafe extern "C" fn darwin_pthread_cond_broadcast(cond: *mut DarwinPthreadCond) -> c_int {
    if cond.is_null() {
        return libc::EINVAL;
    }
    // SAFETY: Ensures cond is initialized.
    unsafe { libc::pthread_cond_broadcast(ensure_linux_cond(cond)) }
}

// ---- pthread rwlock & once ----

unsafe fn ensure_linux_rwlock(rw: *mut DarwinPthreadRwlock) -> *mut libc::pthread_rwlock_t {
    // SAFETY: Caller guarantees `rw` is valid.
    let rw_ref = unsafe { &mut *rw };
    let sig_atom = unsafe { &*(&raw mut (*rw).sig).cast::<AtomicI64>() };
    loop {
        let cur = sig_atom.load(Ordering::Acquire);
        if cur == INITIALIZED_TAG {
            return rw_ref.opaque.as_mut_ptr().cast::<libc::pthread_rwlock_t>();
        }
        if sig_atom
            .compare_exchange(cur, 1, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            let mut lock: libc::pthread_rwlock_t = unsafe { std::mem::zeroed() };
            // SAFETY: Initializes `pthread_rwlock_t` inside `opaque`.
            unsafe {
                libc::pthread_rwlock_init(&raw mut lock, ptr::null());
                ptr::write_unaligned(
                    rw_ref.opaque.as_mut_ptr().cast::<libc::pthread_rwlock_t>(),
                    lock,
                );
            }
            sig_atom.store(INITIALIZED_TAG, Ordering::Release);
            return rw_ref.opaque.as_mut_ptr().cast::<libc::pthread_rwlock_t>();
        }
        // SAFETY: Yield while another thread finishes initialization.
        unsafe { libc::sched_yield() };
    }
}

/// # Safety
/// `rw` must be valid.
pub unsafe extern "C" fn darwin_pthread_rwlock_init(
    rw: *mut DarwinPthreadRwlock,
    _attr: *const c_void,
) -> c_int {
    if rw.is_null() {
        return libc::EINVAL;
    }
    // SAFETY: Initializes rwlock inside `opaque`.
    unsafe {
        (*rw).sig = INITIALIZED_TAG;
        libc::pthread_rwlock_init((*rw).opaque.as_mut_ptr().cast(), ptr::null())
    }
}

/// # Safety
/// `rw` must be valid.
pub unsafe extern "C" fn darwin_pthread_rwlock_rdlock(rw: *mut DarwinPthreadRwlock) -> c_int {
    if rw.is_null() {
        return libc::EINVAL;
    }
    // SAFETY: Ensures rwlock is initialized.
    unsafe { libc::pthread_rwlock_rdlock(ensure_linux_rwlock(rw)) }
}

/// # Safety
/// `rw` must be valid.
pub unsafe extern "C" fn darwin_pthread_rwlock_wrlock(rw: *mut DarwinPthreadRwlock) -> c_int {
    if rw.is_null() {
        return libc::EINVAL;
    }
    // SAFETY: Ensures rwlock is initialized.
    unsafe { libc::pthread_rwlock_wrlock(ensure_linux_rwlock(rw)) }
}

/// # Safety
/// `rw` must be valid.
pub unsafe extern "C" fn darwin_pthread_rwlock_unlock(rw: *mut DarwinPthreadRwlock) -> c_int {
    if rw.is_null() {
        return libc::EINVAL;
    }
    // SAFETY: Valid initialized rwlock.
    unsafe { libc::pthread_rwlock_unlock((*rw).opaque.as_mut_ptr().cast()) }
}

/// # Safety
/// `rw` must be valid.
pub unsafe extern "C" fn darwin_pthread_rwlock_destroy(rw: *mut DarwinPthreadRwlock) -> c_int {
    if rw.is_null() {
        return libc::EINVAL;
    }
    // SAFETY: Destroys initialized rwlock.
    unsafe {
        if (*rw).sig == INITIALIZED_TAG {
            libc::pthread_rwlock_destroy((*rw).opaque.as_mut_ptr().cast())
        } else {
            0
        }
    }
}

/// Darwin `pthread_once` handling `PTHREAD_ONCE_INIT` (`sig == 0x30B1BCBA`).
///
/// # Safety
/// `once_control` must be writable and `init_routine` a valid function pointer.
pub unsafe extern "C" fn darwin_pthread_once(
    once_control: *mut DarwinPthreadOnce,
    init_routine: extern "C" fn(),
) -> c_int {
    if once_control.is_null() {
        return libc::EINVAL;
    }
    // SAFETY: Atomically transitions `sig` from `DARWIN_ONCE_SIG_INIT` (or 0) -> `1` (in progress) -> `2` (done).
    let sig_atom = unsafe { &*(&raw mut (*once_control).sig).cast::<AtomicI64>() };
    loop {
        let cur = sig_atom.load(Ordering::Acquire);
        if cur == 2 {
            return 0;
        }
        if cur == DARWIN_ONCE_SIG_INIT || cur == 0 {
            if sig_atom
                .compare_exchange(cur, 1, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                init_routine();
                sig_atom.store(2, Ordering::Release);
                return 0;
            }
        } else {
            // SAFETY: Yield while another thread finishes `init_routine`.
            unsafe { libc::sched_yield() };
        }
    }
}

/// Darwin `pthread_attr_t` (`64` bytes on x86_64; stores inline host `libc::pthread_attr_t`).
#[repr(C)]
pub struct DarwinPthreadAttr {
    pub sig: c_long,
    pub opaque: [u8; 56],
}

#[repr(C)]
pub struct DarwinPthreadCondAttr {
    pub sig: c_long,
    pub opaque: [u8; 8],
}

const _: () = {
    assert!(std::mem::size_of::<libc::pthread_attr_t>() <= 56);
    assert!(std::mem::size_of::<libc::pthread_condattr_t>() <= 8);
};

/// # Safety
/// `attr` must be writable.
pub unsafe extern "C" fn darwin_pthread_attr_init(attr: *mut DarwinPthreadAttr) -> c_int {
    if attr.is_null() {
        return libc::EINVAL;
    }
    unsafe {
        (*attr).sig = INITIALIZED_TAG;
        libc::pthread_attr_init((*attr).opaque.as_mut_ptr().cast())
    }
}

/// # Safety
/// `attr` must have been initialized by [`darwin_pthread_attr_init`].
pub unsafe extern "C" fn darwin_pthread_attr_destroy(attr: *mut DarwinPthreadAttr) -> c_int {
    if attr.is_null() {
        return libc::EINVAL;
    }
    unsafe { libc::pthread_attr_destroy((*attr).opaque.as_mut_ptr().cast()) }
}

/// # Safety
/// `attr` must be valid.
pub unsafe extern "C" fn darwin_pthread_attr_setdetachstate(
    attr: *mut DarwinPthreadAttr,
    detachstate: c_int,
) -> c_int {
    if attr.is_null() {
        return libc::EINVAL;
    }
    // Darwin PTHREAD_CREATE_JOINABLE=1, PTHREAD_CREATE_DETACHED=2 -> Linux 0 / 1
    let linux_state = if detachstate == 2 {
        libc::PTHREAD_CREATE_DETACHED
    } else {
        libc::PTHREAD_CREATE_JOINABLE
    };
    unsafe { libc::pthread_attr_setdetachstate((*attr).opaque.as_mut_ptr().cast(), linux_state) }
}

/// # Safety
/// `attr` must be valid.
pub unsafe extern "C" fn darwin_pthread_attr_setstacksize(
    attr: *mut DarwinPthreadAttr,
    stacksize: usize,
) -> c_int {
    if attr.is_null() {
        return libc::EINVAL;
    }
    unsafe { libc::pthread_attr_setstacksize((*attr).opaque.as_mut_ptr().cast(), stacksize) }
}

/// Translates Darwin `pthread_attr_t` (`opaque` holds Linux `libc::pthread_attr_t`)
/// before calling host `pthread_create`.
///
/// # Safety
/// `thread`, `attr`, `start_routine`, and `arg` must satisfy POSIX `pthread_create`.
pub unsafe extern "C" fn darwin_pthread_create(
    thread: *mut libc::pthread_t,
    attr: *const DarwinPthreadAttr,
    start_routine: extern "C" fn(*mut c_void) -> *mut c_void,
    arg: *mut c_void,
) -> c_int {
    let linux_attr: *const libc::pthread_attr_t = if attr.is_null() {
        std::ptr::null()
    } else {
        // SAFETY: Initialized by `darwin_pthread_attr_init`.
        unsafe { (*attr).opaque.as_ptr().cast() }
    };
    // SAFETY: Forwards translated attributes to host `libc::pthread_create`.
    unsafe { libc::pthread_create(thread, linux_attr, start_routine, arg) }
}

/// # Safety
/// `attr` must be writable.
pub unsafe extern "C" fn darwin_pthread_condattr_init(attr: *mut DarwinPthreadCondAttr) -> c_int {
    if attr.is_null() {
        return libc::EINVAL;
    }
    unsafe {
        (*attr).sig = INITIALIZED_TAG;
        libc::pthread_condattr_init((*attr).opaque.as_mut_ptr().cast())
    }
}

/// # Safety
/// `attr` must be valid.
pub unsafe extern "C" fn darwin_pthread_condattr_destroy(
    attr: *mut DarwinPthreadCondAttr,
) -> c_int {
    if attr.is_null() {
        return libc::EINVAL;
    }
    unsafe { libc::pthread_condattr_destroy((*attr).opaque.as_mut_ptr().cast()) }
}

/// # Safety
/// `cond`, `mutex`, and `reltime` must be valid.
pub unsafe extern "C" fn darwin_pthread_cond_timedwait_relative_np(
    cond: *mut DarwinPthreadCond,
    mutex: *mut DarwinPthreadMutex,
    reltime: *const libc::timespec,
) -> c_int {
    if reltime.is_null() {
        return libc::EINVAL;
    }
    let mut abs = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    unsafe {
        libc::clock_gettime(libc::CLOCK_REALTIME, &raw mut abs);
        let rel = &*reltime;
        abs.tv_sec = abs.tv_sec.saturating_add(rel.tv_sec);
        abs.tv_nsec += rel.tv_nsec;
        if abs.tv_nsec >= 1_000_000_000 {
            abs.tv_sec += 1;
            abs.tv_nsec -= 1_000_000_000;
        }
        darwin_pthread_cond_timedwait(cond, mutex, &raw const abs)
    }
}

/// Darwin 1-argument `pthread_setname_np(const char *name)` sets the calling thread's name.
///
/// # Safety
/// `name` must be a valid C string.
pub unsafe extern "C" fn darwin_pthread_setname_np(name: *const std::ffi::c_char) -> c_int {
    if name.is_null() {
        return libc::EINVAL;
    }
    // Linux limits thread names to 15 chars + NUL.
    let mut buf = [0u8; 16];
    let cstr = unsafe { std::ffi::CStr::from_ptr(name) }.to_bytes();
    tracing::info!("pthread_setname_np({:?})", String::from_utf8_lossy(cstr));
    let take = cstr.len().min(15);
    buf[..take].copy_from_slice(&cstr[..take]);
    unsafe { libc::pthread_setname_np(libc::pthread_self(), buf.as_ptr().cast()) }
}

/// # Safety
/// `name` must be writable for `len` bytes.
pub unsafe extern "C" fn darwin_pthread_getname_np(
    thread: libc::pthread_t,
    name: *mut std::ffi::c_char,
    len: usize,
) -> c_int {
    unsafe { libc::pthread_getname_np(thread, name, len) }
}

pub extern "C" fn darwin_pthread_set_qos_class_self_np(_qos: c_int, _rel_prio: c_int) -> c_int {
    0
}

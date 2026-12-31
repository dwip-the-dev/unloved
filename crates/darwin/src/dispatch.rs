//! Apple Blocks runtime (`_NSConcrete*Block`, `_Block_copy`) and
//! Grand Central Dispatch (`libdispatch`) compatibility subset.

use std::collections::{HashMap, VecDeque};
use std::ffi::{c_char, c_int, c_long, c_void, CStr};
use std::mem::MaybeUninit;
use std::ptr;
use std::sync::atomic::{AtomicI64, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, Once, OnceLock};
use std::time::{Duration, Instant};

const BLOCK_IS_GLOBAL: c_int = 1 << 28;
const BLOCK_HAS_COPY_DISPOSE: c_int = 1 << 25;
const BLOCK_BYREF_HAS_COPY_DISPOSE: c_int = 1 << 25;

const BLOCK_FIELD_IS_OBJECT: c_int = 3;
const BLOCK_FIELD_IS_BLOCK: c_int = 7;
const BLOCK_FIELD_IS_BYREF: c_int = 8;
const BLOCK_BYREF_CALLER: c_int = 128;

static BLOCK_OBJC_RETAIN: AtomicUsize = AtomicUsize::new(0);
static BLOCK_OBJC_RELEASE: AtomicUsize = AtomicUsize::new(0);

fn block_refcounts() -> &'static Mutex<HashMap<usize, usize>> {
    static MAP: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn byref_refcounts() -> &'static Mutex<HashMap<usize, usize>> {
    static MAP: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Installs Objective-C `objc_retain` / `objc_release` callbacks used by
/// `_Block_object_assign` and `_Block_object_dispose` for captured objects.
pub fn set_objc_rc_hooks(
    retain: extern "C" fn(*mut c_void) -> *mut c_void,
    release: extern "C" fn(*mut c_void),
) {
    BLOCK_OBJC_RETAIN.store(retain as *const () as usize, Ordering::Release);
    BLOCK_OBJC_RELEASE.store(release as *const () as usize, Ordering::Release);
}

#[repr(C)]
struct BlockByref {
    isa: *mut c_void,
    forwarding: *mut BlockByref,
    flags: c_int,
    size: u32,
}

#[repr(C)]
struct BlockByrefCopyDispose {
    isa: *mut c_void,
    forwarding: *mut BlockByref,
    flags: c_int,
    size: u32,
    byref_keep: Option<unsafe extern "C" fn(*mut c_void, *const c_void)>,
    byref_destroy: Option<unsafe extern "C" fn(*mut c_void)>,
}

#[unsafe(no_mangle)]
pub static mut NS_CONCRETE_GLOBAL_BLOCK: [usize; 8] = [0; 8];
#[unsafe(no_mangle)]
pub static mut NS_CONCRETE_STACK_BLOCK: [usize; 8] = [0; 8];
#[unsafe(no_mangle)]
pub static mut NS_CONCRETE_MALLOC_BLOCK: [usize; 8] = [0; 8];
#[unsafe(no_mangle)]
pub static mut NS_CONCRETE_AUTO_BLOCK: [usize; 8] = [0; 8];
#[unsafe(no_mangle)]
pub static mut NS_CONCRETE_FINALIZING_BLOCK: [usize; 8] = [0; 8];
#[unsafe(no_mangle)]
pub static mut NS_CONCRETE_WEAK_BLOCK_VARIABLE: [usize; 8] = [0; 8];
#[unsafe(no_mangle)]
pub static mut DISPATCH_QUEUE_ATTR_CONCURRENT_OBJ: [usize; 4] = [0; 4];
#[unsafe(no_mangle)]
pub static mut DISPATCH_SOURCE_TYPE_DATA_ADD_OBJ: [usize; 4] = [1; 4];
#[unsafe(no_mangle)]
pub static mut DISPATCH_SOURCE_TYPE_TIMER_OBJ: [usize; 4] = [2; 4];
#[unsafe(no_mangle)]
pub static mut DISPATCH_SOURCE_TYPE_READ_OBJ: [usize; 4] = [3; 4];

#[repr(C)]
pub struct BlockDescriptor1 {
    pub reserved: usize,
    pub size: usize,
}

#[repr(C)]
pub struct BlockDescriptor2 {
    pub reserved: usize,
    pub size: usize,
    pub copy_helper: Option<unsafe extern "C" fn(*mut c_void, *const c_void)>,
    pub dispose_helper: Option<unsafe extern "C" fn(*mut c_void)>,
}

#[repr(C)]
pub struct BlockLiteral {
    pub isa: *mut c_void,
    pub flags: c_int,
    pub reserved: c_int,
    pub invoke: Option<unsafe extern "C" fn(*mut c_void)>,
    pub descriptor: *const BlockDescriptor1,
}

/// Copies a stack block onto the heap (`_Block_copy`) or retains an existing
/// heap block created by `darwin_block_copy`.
///
/// # Safety
/// `block_ptr` must be null or point to a valid Apple `Block_literal`.
pub unsafe extern "C" fn darwin_block_copy(block_ptr: *const c_void) -> *mut c_void {
    if block_ptr.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Caller passes valid `BlockLiteral`.
    let blk = unsafe { &*block_ptr.cast::<BlockLiteral>() };
    if (blk.flags & BLOCK_IS_GLOBAL) != 0 {
        return block_ptr.cast_mut();
    }
    {
        let mut counts = block_refcounts().lock().unwrap();
        if let Some(rc) = counts.get_mut(&(block_ptr as usize)) {
            *rc = rc.saturating_add(1);
            return block_ptr.cast_mut();
        }
    }
    let malloc_isa = (&raw mut NS_CONCRETE_MALLOC_BLOCK).cast::<c_void>();
    if blk.isa == malloc_isa {
        // Already a heap block whose lifecycle isn't tracked in our table.
        return block_ptr.cast_mut();
    }
    if blk.descriptor.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: `blk.descriptor` is non-null.
    let size = unsafe { (*blk.descriptor).size }.max(std::mem::size_of::<BlockLiteral>());
    // SAFETY: Allocates heap block freed in `darwin_block_release`.
    let copy = unsafe { libc::malloc(size) };
    if copy.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: `copy` has `size` bytes, `block_ptr` has `size` bytes.
    let copy_helper = unsafe {
        ptr::copy_nonoverlapping(block_ptr.cast::<u8>(), copy.cast::<u8>(), size);
        let copy_lit = &mut *copy.cast::<BlockLiteral>();
        copy_lit.isa = malloc_isa;
        if (blk.flags & BLOCK_HAS_COPY_DISPOSE) != 0 {
            let desc2 = &*blk.descriptor.cast::<BlockDescriptor2>();
            desc2.copy_helper
        } else {
            None
        }
    };
    block_refcounts().lock().unwrap().insert(copy as usize, 1);
    // Run `copy_helper` outside the lock so nested `_Block_copy` calls cannot deadlock.
    if let Some(helper) = copy_helper {
        // SAFETY: `copy` and `block_ptr` are valid `BlockLiteral` allocations of `size` bytes.
        unsafe { helper(copy, block_ptr) };
    }
    copy
}

/// Releases a heap block (`_Block_release`).
///
/// # Safety
/// `block_ptr` must be null or a valid block returned by `_Block_copy`.
pub unsafe extern "C" fn darwin_block_release(block_ptr: *mut c_void) {
    if block_ptr.is_null() {
        return;
    }
    // SAFETY: Caller passes valid `BlockLiteral`.
    let blk = unsafe { &*block_ptr.cast::<BlockLiteral>() };
    if (blk.flags & BLOCK_IS_GLOBAL) != 0 {
        return;
    }
    let should_free = {
        let mut counts = block_refcounts().lock().unwrap();
        match counts.get_mut(&(block_ptr as usize)) {
            Some(rc) if *rc > 1 => {
                *rc -= 1;
                false
            }
            Some(_) => {
                counts.remove(&(block_ptr as usize));
                true
            }
            None => false,
        }
    };
    if should_free {
        if (blk.flags & BLOCK_HAS_COPY_DISPOSE) != 0 && !blk.descriptor.is_null() {
            // SAFETY: Valid `BlockDescriptor2`.
            let desc2 = unsafe { &*blk.descriptor.cast::<BlockDescriptor2>() };
            if let Some(dispose_helper) = desc2.dispose_helper {
                // SAFETY: Calling dispose helper before freeing heap block.
                unsafe { dispose_helper(block_ptr) };
            }
        }
        // SAFETY: Allocated with `libc::malloc` in `darwin_block_copy`.
        unsafe { libc::free(block_ptr) };
    }
}

/// Assigns a captured object, block, or `__block` byref variable inside a
/// block's compiler-generated copy helper (`_Block_object_assign`).
///
/// # Safety
/// `dst` must point to a writable pointer slot inside the destination block
/// or byref struct; `src` must match the kind specified by `flags`.
pub unsafe extern "C" fn darwin_block_object_assign(
    dst: *mut c_void,
    src: *const c_void,
    flags: c_int,
) {
    if dst.is_null() {
        return;
    }
    let slot = dst.cast::<*mut c_void>();
    if src.is_null() {
        // SAFETY: `dst` is non-null writable pointer slot.
        unsafe { *slot = ptr::null_mut() };
        return;
    }
    let byref_caller = (flags & BLOCK_BYREF_CALLER) != 0;
    let kind = flags & (BLOCK_FIELD_IS_OBJECT | BLOCK_FIELD_IS_BLOCK | BLOCK_FIELD_IS_BYREF);
    match kind {
        BLOCK_FIELD_IS_OBJECT => {
            if !byref_caller {
                let retain_addr = BLOCK_OBJC_RETAIN.load(Ordering::Acquire);
                if retain_addr != 0 {
                    let retain: extern "C" fn(*mut c_void) -> *mut c_void =
                        unsafe { std::mem::transmute(retain_addr) };
                    retain(src.cast_mut());
                }
            }
            unsafe { *slot = src.cast_mut() };
        }
        BLOCK_FIELD_IS_BLOCK => {
            let val = if byref_caller {
                src.cast_mut()
            } else {
                unsafe { darwin_block_copy(src) }
            };
            unsafe { *slot = val };
        }
        BLOCK_FIELD_IS_BYREF => {
            let src_byref = src.cast_mut().cast::<BlockByref>();
            let fwd = unsafe { (*src_byref).forwarding };
            let target = if fwd.is_null() { src_byref } else { fwd };
            let existing = {
                let mut counts = byref_refcounts().lock().unwrap();
                if let Some(rc) = counts.get_mut(&(target as usize)) {
                    *rc = rc.saturating_add(1);
                    true
                } else {
                    false
                }
            };
            if existing {
                unsafe {
                    (*src_byref).forwarding = target;
                    *slot = target.cast();
                }
                return;
            }
            let size =
                (unsafe { (*src_byref).size } as usize).max(std::mem::size_of::<BlockByref>());
            let copy = unsafe { libc::malloc(size) }.cast::<BlockByref>();
            if copy.is_null() {
                unsafe { *slot = ptr::null_mut() };
                return;
            }
            let keep_fn = unsafe {
                ptr::copy_nonoverlapping(src_byref.cast::<u8>(), copy.cast::<u8>(), size);
                (*copy).forwarding = copy;
                (*src_byref).forwarding = copy;
                if ((*copy).flags & BLOCK_BYREF_HAS_COPY_DISPOSE) != 0
                    && size >= std::mem::size_of::<BlockByrefCopyDispose>()
                {
                    (*copy.cast::<BlockByrefCopyDispose>()).byref_keep
                } else {
                    None
                }
            };
            // Initial refcount is 2 per Apple libclosure ABI: one reference for
            // the enclosing scope's `_Block_object_dispose(&byref, BYREF)` and
            // one for the destination heap block slot.
            byref_refcounts().lock().unwrap().insert(copy as usize, 2);
            if let Some(keep) = keep_fn {
                unsafe { keep(copy.cast(), src_byref.cast()) };
            }
            unsafe { *slot = copy.cast() };
        }
        _ => {
            unsafe { *slot = src.cast_mut() };
        }
    }
}

/// Releases a captured object, block, or `__block` byref variable inside a
/// block's compiler-generated dispose helper (`_Block_object_dispose`).
///
/// # Safety
/// `obj` must be null or match the kind specified by `flags`.
pub unsafe extern "C" fn darwin_block_object_dispose(obj: *const c_void, flags: c_int) {
    if obj.is_null() || (flags & BLOCK_BYREF_CALLER) != 0 {
        return;
    }
    let kind = flags & (BLOCK_FIELD_IS_OBJECT | BLOCK_FIELD_IS_BLOCK | BLOCK_FIELD_IS_BYREF);
    match kind {
        BLOCK_FIELD_IS_OBJECT => {
            let release_addr = BLOCK_OBJC_RELEASE.load(Ordering::Acquire);
            if release_addr != 0 {
                let release: extern "C" fn(*mut c_void) =
                    unsafe { std::mem::transmute(release_addr) };
                release(obj.cast_mut());
            }
        }
        BLOCK_FIELD_IS_BLOCK => {
            unsafe { darwin_block_release(obj.cast_mut()) };
        }
        BLOCK_FIELD_IS_BYREF => {
            let src_byref = obj.cast_mut().cast::<BlockByref>();
            let fwd = unsafe { (*src_byref).forwarding };
            let target = if fwd.is_null() { src_byref } else { fwd };
            let should_free = {
                let mut counts = byref_refcounts().lock().unwrap();
                match counts.get_mut(&(target as usize)) {
                    Some(rc) if *rc > 1 => {
                        *rc -= 1;
                        false
                    }
                    Some(_) => {
                        counts.remove(&(target as usize));
                        true
                    }
                    None => false,
                }
            };
            if should_free {
                unsafe {
                    if ((*target).flags & BLOCK_BYREF_HAS_COPY_DISPOSE) != 0
                        && ((*target).size as usize) >= std::mem::size_of::<BlockByrefCopyDispose>()
                    {
                        if let Some(destroy) =
                            (*target.cast::<BlockByrefCopyDispose>()).byref_destroy
                        {
                            destroy(target.cast());
                        }
                    }
                    libc::free(target.cast());
                }
            }
        }
        _ => {}
    }
}

// ---- libdispatch ----

#[repr(C)]
pub struct DispatchQueue {
    label: String,
    is_main: bool,
    tasks: Mutex<VecDeque<usize>>,
}

#[unsafe(no_mangle)]
pub static mut DISPATCH_MAIN_Q: MaybeUninit<DispatchQueue> = MaybeUninit::uninit();

fn ensure_dispatch_main_queue() {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        // SAFETY: Initialize the global main queue object in place exactly once.
        unsafe {
            std::ptr::write(
                (&raw mut DISPATCH_MAIN_Q).cast(),
                DispatchQueue {
                    label: "com.apple.main.dispatch-queue".to_string(),
                    is_main: true,
                    tasks: Mutex::new(VecDeque::new()),
                },
            );
        }
    });
}

fn main_queue_backlog() -> &'static Mutex<VecDeque<usize>> {
    static Q: OnceLock<Mutex<VecDeque<usize>>> = OnceLock::new();
    Q.get_or_init(|| Mutex::new(VecDeque::new()))
}

fn global_queue_singleton() -> *mut DispatchQueue {
    static GLOBAL: OnceLock<usize> = OnceLock::new();
    let ptr = *GLOBAL.get_or_init(|| {
        Box::into_raw(Box::new(DispatchQueue {
            label: "com.apple.root.default-qos".to_string(),
            is_main: false,
            tasks: Mutex::new(VecDeque::new()),
        })) as usize
    });
    ptr as *mut DispatchQueue
}

/// Drains queued main-queue dispatch blocks (called by RunLoop / main thread).
pub fn drain_main_dispatch_queue() -> usize {
    let mut ran = 0;
    loop {
        let next = main_queue_backlog()
            .lock()
            .ok()
            .and_then(|mut q| q.pop_front());
        let Some(blk_addr) = next else {
            break;
        };
        invoke_and_release_block(blk_addr as *mut c_void);
        ran += 1;
    }
    ran
}

fn invoke_and_release_block(blk_ptr: *mut c_void) {
    if blk_ptr.is_null() {
        return;
    }
    // SAFETY: `blk_ptr` is a copied `BlockLiteral` created by `darwin_block_copy`.
    let blk = unsafe { &*blk_ptr.cast::<BlockLiteral>() };
    if let Some(invoke) = blk.invoke {
        // SAFETY: Invoking Apple block `void (*invoke)(void *block)`.
        unsafe { invoke(blk_ptr) };
    }
    // SAFETY: Releases the copied heap block.
    unsafe { darwin_block_release(blk_ptr) };
}

/// # Safety
/// `label` must be null or a valid NUL-terminated C string.
pub unsafe extern "C" fn darwin_dispatch_queue_create(
    label: *const c_char,
    _attr: *const c_void,
) -> *mut DispatchQueue {
    let name = if label.is_null() {
        "unloved.dispatch.queue".to_string()
    } else {
        // SAFETY: Caller passes valid C string.
        unsafe { CStr::from_ptr(label) }
            .to_string_lossy()
            .into_owned()
    };
    Box::into_raw(Box::new(DispatchQueue {
        label: name,
        is_main: false,
        tasks: Mutex::new(VecDeque::new()),
    }))
}

pub extern "C" fn darwin_dispatch_get_global_queue(
    _identifier: c_long,
    _flags: usize,
) -> *mut DispatchQueue {
    global_queue_singleton()
}

/// `dispatch_async(queue, block)`.
///
/// # Safety
/// `block` must be a valid Apple block pointer.
pub unsafe extern "C" fn darwin_dispatch_async(queue: *mut DispatchQueue, block: *const c_void) {
    if block.is_null() {
        return;
    }
    // SAFETY: Copies stack block to heap for async execution.
    let copied = unsafe { darwin_block_copy(block) };
    if copied.is_null() {
        return;
    }
    let main_q_addr = (&raw const DISPATCH_MAIN_Q) as usize;
    let is_main = queue.is_null() || (queue as usize) == main_q_addr || unsafe { (*queue).is_main };
    if is_main {
        if let Ok(mut q) = main_queue_backlog().lock() {
            q.push_back(copied as usize);
        }
        return;
    }

    let addr = copied as usize;
    std::thread::spawn(move || {
        invoke_and_release_block(addr as *mut c_void);
    });
}

/// `dispatch_sync(queue, block)`.
///
/// # Safety
/// `block` must be a valid Apple block pointer.
pub unsafe extern "C" fn darwin_dispatch_sync(_queue: *mut DispatchQueue, block: *const c_void) {
    if block.is_null() {
        return;
    }
    // SAFETY: `block` is alive for the synchronous call.
    let blk = unsafe { &*block.cast::<BlockLiteral>() };
    if let Some(invoke) = blk.invoke {
        // SAFETY: Invoking Apple block synchronously.
        unsafe { invoke(block.cast_mut()) };
    }
}

/// `dispatch_once_f(predicate, context, function)`.
///
/// # Safety
/// `predicate` must point to a zero-initialized `AtomicI64` and `function` must be valid.
pub unsafe extern "C" fn darwin_dispatch_once_f(
    predicate: *mut AtomicI64,
    context: *mut c_void,
    function: Option<unsafe extern "C" fn(*mut c_void)>,
) {
    if predicate.is_null() {
        return;
    }
    let atom = unsafe { &*predicate };
    loop {
        let cur = atom.load(Ordering::Acquire);
        if cur == -1 {
            return;
        }
        if cur == 0
            && atom
                .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            if let Some(f) = function {
                unsafe { f(context) };
            }
            atom.store(-1, Ordering::Release);
            return;
        }
        std::thread::yield_now();
    }
}

/// `dispatch_once(predicate, block)`.
///
/// # Safety
/// `predicate` must point to a zero-initialized `AtomicI64` and `block` must be valid.
pub unsafe extern "C" fn darwin_dispatch_once(predicate: *mut AtomicI64, block: *const c_void) {
    if predicate.is_null() || block.is_null() {
        return;
    }
    // SAFETY: Caller passes valid `dispatch_once_t*`.
    let atom = unsafe { &*predicate };
    loop {
        let cur = atom.load(Ordering::Acquire);
        if cur == -1 {
            return;
        }
        if cur == 0
            && atom
                .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            // SAFETY: Valid `BlockLiteral`.
            let blk = unsafe { &*block.cast::<BlockLiteral>() };
            if let Some(invoke) = blk.invoke {
                // SAFETY: Invoking once-block.
                unsafe { invoke(block.cast_mut()) };
            }
            atom.store(-1, Ordering::Release);
            return;
        }
        std::thread::yield_now();
    }
}

pub struct DispatchSemaphore {
    mu: Mutex<isize>,
    cv: Condvar,
}

pub extern "C" fn darwin_dispatch_semaphore_create(value: c_long) -> *mut DispatchSemaphore {
    if value < 0 {
        return ptr::null_mut();
    }
    Box::into_raw(Box::new(DispatchSemaphore {
        mu: Mutex::new(value as isize),
        cv: Condvar::new(),
    }))
}

/// # Safety
/// `sem` must have been returned by [`darwin_dispatch_semaphore_create`].
pub unsafe extern "C" fn darwin_dispatch_semaphore_signal(sem: *mut DispatchSemaphore) -> c_long {
    if sem.is_null() {
        return 0;
    }
    // SAFETY: Caller passes valid `DispatchSemaphore*`.
    let s = unsafe { &*sem };
    let Ok(mut count) = s.mu.lock() else {
        return 0;
    };
    *count += 1;
    let woken = if *count <= 0 { 1 } else { 0 };
    s.cv.notify_one();
    woken
}

/// # Safety
/// `sem` must have been returned by [`darwin_dispatch_semaphore_create`].
pub unsafe extern "C" fn darwin_dispatch_semaphore_wait(
    sem: *mut DispatchSemaphore,
    timeout: u64,
) -> c_long {
    if sem.is_null() {
        return -1;
    }
    // SAFETY: Caller passes valid `DispatchSemaphore*`.
    let s = unsafe { &*sem };
    let Ok(mut count) = s.mu.lock() else {
        return -1;
    };
    // DISPATCH_TIME_FOREVER = !0u64, DISPATCH_TIME_NOW = 0.
    if timeout == u64::MAX {
        while *count <= 0 {
            let Ok(next) = s.cv.wait(count) else {
                return -1;
            };
            count = next;
        }
        *count -= 1;
        return 0;
    }
    if timeout == 0 {
        if *count > 0 {
            *count -= 1;
            return 0;
        }
        return -1;
    }
    let now_ns = monotonic_nanos();
    let wait_ns = if timeout > now_ns {
        timeout - now_ns
    } else if timeout < now_ns / 2 || timeout < 10_000_000_000 {
        timeout
    } else {
        0
    };
    let deadline = Instant::now() + Duration::from_nanos(wait_ns);
    while *count <= 0 {
        let now = Instant::now();
        if now >= deadline {
            return -1;
        }
        let Ok((next, res)) = s.cv.wait_timeout(count, deadline - now) else {
            return -1;
        };
        count = next;
        if res.timed_out() && *count <= 0 {
            return -1;
        }
    }
    *count -= 1;
    0
}

pub struct DispatchGroup {
    mu: Mutex<AtomicU32>,
    cv: Condvar,
}

pub extern "C" fn darwin_dispatch_group_create() -> *mut DispatchGroup {
    Box::into_raw(Box::new(DispatchGroup {
        mu: Mutex::new(AtomicU32::new(0)),
        cv: Condvar::new(),
    }))
}

/// # Safety
/// `group` must have been returned by [`darwin_dispatch_group_create`].
pub unsafe extern "C" fn darwin_dispatch_group_enter(group: *mut DispatchGroup) {
    if group.is_null() {
        return;
    }
    // SAFETY: Valid `DispatchGroup*`.
    let g = unsafe { &*group };
    if let Ok(guard) = g.mu.lock() {
        guard.fetch_add(1, Ordering::Relaxed);
    }
}

/// # Safety
/// `group` must have been returned by [`darwin_dispatch_group_create`].
pub unsafe extern "C" fn darwin_dispatch_group_leave(group: *mut DispatchGroup) {
    if group.is_null() {
        return;
    }
    // SAFETY: Valid `DispatchGroup*`.
    let g = unsafe { &*group };
    if let Ok(guard) = g.mu.lock() {
        let prev = guard.fetch_sub(1, Ordering::AcqRel);
        if prev <= 1 {
            g.cv.notify_all();
        }
    }
}

/// # Safety
/// `group` must have been returned by [`darwin_dispatch_group_create`].
pub unsafe extern "C" fn darwin_dispatch_group_wait(
    group: *mut DispatchGroup,
    timeout: u64,
) -> c_long {
    if group.is_null() {
        return 0;
    }
    // SAFETY: Valid `DispatchGroup*`.
    let g = unsafe { &*group };

    // DISPATCH_TIME_FOREVER = !0u64.
    if timeout == u64::MAX {
        let Ok(mut guard) = g.mu.lock() else {
            return -1;
        };
        while guard.load(Ordering::Acquire) > 0 {
            let Ok(next) = g.cv.wait(guard) else {
                return -1;
            };
            guard = next;
        }
        return 0;
    }

    if timeout == 0 {
        let Ok(guard) = g.mu.lock() else {
            return -1;
        };
        return if guard.load(Ordering::Acquire) == 0 {
            0
        } else {
            1
        };
    }

    let now_ns = monotonic_nanos();
    let wait_ns = if timeout > now_ns {
        timeout - now_ns
    } else if timeout < now_ns / 2 || timeout < 10_000_000_000 {
        timeout
    } else {
        0
    };
    let deadline = Instant::now() + Duration::from_nanos(wait_ns);

    let Ok(mut guard) = g.mu.lock() else {
        return -1;
    };
    while guard.load(Ordering::Acquire) > 0 {
        let now = Instant::now();
        if now >= deadline {
            return 1;
        }
        let Ok((next, res)) = g.cv.wait_timeout(guard, deadline - now) else {
            return -1;
        };
        guard = next;
        if res.timed_out() && guard.load(Ordering::Acquire) > 0 {
            return 1;
        }
    }
    0
}

pub extern "C" fn darwin_dispatch_retain(_obj: *mut c_void) {}
pub extern "C" fn darwin_dispatch_release(_obj: *mut c_void) {}
pub extern "C" fn darwin_dispatch_resume(_obj: *mut c_void) {}
pub extern "C" fn darwin_dispatch_assert_queue(_q: *mut c_void) {}
pub extern "C" fn darwin_dispatch_queue_set_width(_q: *mut c_void, _width: c_long) {}

fn monotonic_nanos() -> u64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &raw mut ts) };
    (ts.tv_sec as u64)
        .saturating_mul(1_000_000_000)
        .saturating_add(ts.tv_nsec as u64)
}

pub extern "C" fn darwin_dispatch_time(when: u64, delta: i64) -> u64 {
    if when == u64::MAX {
        return u64::MAX;
    }
    let base = if when == 0 { monotonic_nanos() } else { when };
    base.wrapping_add_signed(delta)
}

pub extern "C" fn darwin_dispatch_queue_attr_make_with_qos_class(
    attr: *mut c_void,
    _qos: c_int,
    _rel_prio: c_int,
) -> *mut c_void {
    attr
}

/// # Safety
/// `work` must be a valid C callback expecting `context`.
pub unsafe extern "C" fn darwin_dispatch_async_f(
    _queue: *mut c_void,
    context: *mut c_void,
    work: Option<unsafe extern "C" fn(*mut c_void)>,
) {
    if let Some(f) = work {
        let f_addr = f as usize;
        let ctx_addr = context as usize;
        std::thread::spawn(move || {
            // SAFETY: Caller passes valid function pointer and context.
            let cb: unsafe extern "C" fn(*mut c_void) = unsafe { std::mem::transmute(f_addr) };
            unsafe { cb(ctx_addr as *mut c_void) };
        });
    }
}

/// # Safety
/// `block` must point to a valid Apple block literal.
pub unsafe extern "C" fn darwin_dispatch_after(
    when: u64,
    queue: *mut c_void,
    block: *const c_void,
) {
    if block.is_null() {
        return;
    }
    // SAFETY: Copy the caller's block immediately so it survives the delay.
    let copied = unsafe { darwin_block_copy(block) };
    if copied.is_null() {
        return;
    }
    let addr = copied as usize;
    let queue_usize = queue as usize;
    let when_copy = when;
    std::thread::spawn(move || {
        let now_ns = monotonic_nanos();
        let delay_ns = if when_copy == u64::MAX {
            return;
        } else if when_copy > now_ns {
            when_copy - now_ns
        } else if when_copy < now_ns / 2 || when_copy < 10_000_000_000 {
            when_copy
        } else {
            0
        };
        if delay_ns > 0 {
            std::thread::sleep(Duration::from_nanos(delay_ns));
        }
        // SAFETY: Dispatch the copied block to the target queue.
        unsafe {
            let q = queue_usize as *mut DispatchQueue;
            let main_q_addr = (&raw const DISPATCH_MAIN_Q) as usize;
            let is_main =
                q.is_null() || queue_usize == main_q_addr || (!q.is_null() && (*q).is_main);
            if is_main {
                if let Ok(mut qq) = main_queue_backlog().lock() {
                    qq.push_back(addr);
                }
            } else {
                std::thread::spawn(move || invoke_and_release_block(addr as *mut c_void));
            }
        }
    });
}

/// # Safety
/// `work` must be a valid C callback expecting `context`.
pub unsafe extern "C" fn darwin_dispatch_after_f(
    when: u64,
    queue: *mut c_void,
    context: *mut c_void,
    work: Option<unsafe extern "C" fn(*mut c_void)>,
) {
    let Some(cb) = work else {
        return;
    };
    let ctx_addr = context as usize;
    let cb_addr = cb as usize;
    let queue_usize = queue as usize;
    let when_copy = when;
    std::thread::spawn(move || {
        let now_ns = monotonic_nanos();
        let delay_ns = if when_copy == u64::MAX {
            return;
        } else if when_copy > now_ns {
            when_copy - now_ns
        } else if when_copy < now_ns / 2 || when_copy < 10_000_000_000 {
            when_copy
        } else {
            0
        };
        if delay_ns > 0 {
            std::thread::sleep(Duration::from_nanos(delay_ns));
        }
        let f: unsafe extern "C" fn(*mut c_void) = unsafe { std::mem::transmute(cb_addr) };
        unsafe {
            darwin_dispatch_async_f(queue_usize as *mut c_void, ctx_addr as *mut c_void, Some(f))
        };
    });
}

/// # Safety
/// `block` must point to a valid Apple block literal.
pub unsafe extern "C" fn darwin_dispatch_group_notify(
    _group: *mut DispatchGroup,
    queue: *mut c_void,
    block: *const c_void,
) {
    // SAFETY: Executes notification block asynchronously.
    unsafe { darwin_dispatch_async(queue.cast(), block) };
}

/// # Safety
/// `buffer` must be readable for `size` bytes when non-null.
pub unsafe extern "C" fn darwin_dispatch_data_create(
    buffer: *const c_void,
    size: usize,
    _queue: *mut c_void,
    destructor: *const c_void,
) -> *mut c_void {
    let vec = if !buffer.is_null() && size > 0 {
        unsafe { std::slice::from_raw_parts(buffer.cast::<u8>(), size) }.to_vec()
    } else {
        Vec::new()
    };
    let _ = destructor;
    Box::into_raw(Box::new(vec)).cast()
}

pub extern "C" fn darwin_dispatch_data_get_size(data: *const c_void) -> usize {
    if data.is_null() {
        return 0;
    }
    unsafe { (&*data.cast::<Vec<u8>>()).len() }
}

/// Resolves Apple Blocks & `libdispatch` symbols.
#[must_use]
pub fn resolve_dispatch_symbol(symbol_name: &str) -> Option<usize> {
    let normalized = symbol_name.strip_prefix('_').unwrap_or(symbol_name);
    let addr: usize = match normalized {
        "_NSConcreteGlobalBlock" => (&raw const NS_CONCRETE_GLOBAL_BLOCK) as usize,
        "_NSConcreteStackBlock" => (&raw const NS_CONCRETE_STACK_BLOCK) as usize,
        "_NSConcreteMallocBlock" => (&raw const NS_CONCRETE_MALLOC_BLOCK) as usize,
        "_NSConcreteAutoBlock" => (&raw const NS_CONCRETE_AUTO_BLOCK) as usize,
        "_NSConcreteFinalizingBlock" => (&raw const NS_CONCRETE_FINALIZING_BLOCK) as usize,
        "_NSConcreteWeakBlockVariable" => (&raw const NS_CONCRETE_WEAK_BLOCK_VARIABLE) as usize,
        "_Block_copy" => darwin_block_copy as *const () as usize,
        "_Block_release" => darwin_block_release as *const () as usize,
        "_Block_object_assign" => darwin_block_object_assign as *const () as usize,
        "_Block_object_dispose" => darwin_block_object_dispose as *const () as usize,
        "_dispatch_main_q" => {
            ensure_dispatch_main_queue();
            (&raw const DISPATCH_MAIN_Q) as usize
        }
        "_dispatch_queue_attr_concurrent" => {
            (&raw const DISPATCH_QUEUE_ATTR_CONCURRENT_OBJ) as usize
        }
        "_dispatch_source_type_data_add" => (&raw const DISPATCH_SOURCE_TYPE_DATA_ADD_OBJ) as usize,
        "_dispatch_source_type_timer" => (&raw const DISPATCH_SOURCE_TYPE_TIMER_OBJ) as usize,
        "_dispatch_source_type_read" => (&raw const DISPATCH_SOURCE_TYPE_READ_OBJ) as usize,
        "dispatch_queue_create" => darwin_dispatch_queue_create as *const () as usize,
        "dispatch_queue_attr_make_with_qos_class" => {
            darwin_dispatch_queue_attr_make_with_qos_class as *const () as usize
        }
        "dispatch_queue_set_width" => darwin_dispatch_queue_set_width as *const () as usize,
        "dispatch_get_global_queue" => darwin_dispatch_get_global_queue as *const () as usize,
        "dispatch_async" => darwin_dispatch_async as *const () as usize,
        "dispatch_async_f" => darwin_dispatch_async_f as *const () as usize,
        "dispatch_sync" => darwin_dispatch_sync as *const () as usize,
        "dispatch_after" => darwin_dispatch_after as *const () as usize,
        "dispatch_after_f" => darwin_dispatch_after_f as *const () as usize,
        "dispatch_once" => darwin_dispatch_once as *const () as usize,
        "dispatch_once_f" => darwin_dispatch_once_f as *const () as usize,
        "dispatch_time" => darwin_dispatch_time as *const () as usize,
        "dispatch_walltime" => darwin_dispatch_walltime as *const () as usize,
        "dispatch_queue_get_label" => darwin_dispatch_queue_get_label as *const () as usize,
        "dispatch_source_set_timer" => darwin_dispatch_source_set_timer as *const () as usize,
        "dispatch_semaphore_create" => darwin_dispatch_semaphore_create as *const () as usize,
        "dispatch_semaphore_signal" => darwin_dispatch_semaphore_signal as *const () as usize,
        "dispatch_semaphore_wait" => darwin_dispatch_semaphore_wait as *const () as usize,
        "dispatch_group_create" => darwin_dispatch_group_create as *const () as usize,
        "dispatch_group_enter" => darwin_dispatch_group_enter as *const () as usize,
        "dispatch_group_leave" => darwin_dispatch_group_leave as *const () as usize,
        "dispatch_group_wait" => darwin_dispatch_group_wait as *const () as usize,
        "dispatch_group_notify" => darwin_dispatch_group_notify as *const () as usize,
        "dispatch_retain" => darwin_dispatch_retain as *const () as usize,
        "dispatch_release" => darwin_dispatch_release as *const () as usize,
        "dispatch_resume" => darwin_dispatch_resume as *const () as usize,
        "dispatch_data_create" => darwin_dispatch_data_create as *const () as usize,
        "dispatch_data_get_size" => darwin_dispatch_data_get_size as *const () as usize,
        "dispatch_assert_queue$V2" => darwin_dispatch_assert_queue as *const () as usize,
        _ => return None,
    };
    Some(addr)
}

extern "C" fn darwin_dispatch_walltime(when: *const libc::timespec, delta: i64) -> u64 {
    let base_ns = if when.is_null() {
        let mut ts = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: Valid stack `timespec`.
        unsafe { libc::clock_gettime(libc::CLOCK_REALTIME, &raw mut ts) };
        (ts.tv_sec as i128) * 1_000_000_000 + ts.tv_nsec as i128
    } else {
        // SAFETY: Caller provided non-null `timespec`.
        let ts = unsafe { &*when };
        (ts.tv_sec as i128) * 1_000_000_000 + ts.tv_nsec as i128
    };
    base_ns.saturating_add(i128::from(delta)).max(0) as u64
}

extern "C" fn darwin_dispatch_queue_get_label(_queue: *const c_void) -> *const libc::c_char {
    c"com.apple.main-thread".as_ptr()
}

extern "C" fn darwin_dispatch_source_set_timer(
    _source: *mut c_void,
    _start: u64,
    _interval: u64,
    _leeway: u64,
) {
}

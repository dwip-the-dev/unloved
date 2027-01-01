//! Objective-C runtime registry, selector interning, class realization,
//! reference counting, and autorelease pools.

#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::collections::{HashMap, HashSet};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{OnceLock, RwLock};

use crate::abi::{
    CategoryEntry, ClassRo, IvarEntry, IvarList, MethodEntry, MethodList, ObjcClass, ObjcObject,
    ObjcSuper, RelativeMethodEntry, FAST_DATA_MASK, METHOD_LIST_RELATIVE_FLAG, OBJC_TAG_MASK,
};
use crate::msg_send::{unloved_objc_msgSend, unloved_objc_msgSendSuper2};

pub type Sel = *const c_char;
pub type Id = *mut ObjcObject;
pub type Imp = usize;

#[unsafe(no_mangle)]
pub static mut OBJC_EMPTY_CACHE: [usize; 2] = [0, 0];

#[unsafe(no_mangle)]
pub static mut OBJC_EMPTY_VTABLE: usize = 0;

/// Swift ABI places `ValueWitnessTable*` at offset `-8` of every Objective-C `Class` pointer.
#[repr(C)]
struct ObjcClassAlloc {
    vwt: usize,
    class: ObjcClass,
}

static DEFAULT_OBJC_VWT: AtomicUsize = AtomicUsize::new(0);
static BLOCK_GLOBAL_ISA: AtomicUsize = AtomicUsize::new(0);
static BLOCK_STACK_ISA: AtomicUsize = AtomicUsize::new(0);
static BLOCK_MALLOC_ISA: AtomicUsize = AtomicUsize::new(0);
static BLOCK_COPY_FN: AtomicUsize = AtomicUsize::new(0);
static BLOCK_RELEASE_FN: AtomicUsize = AtomicUsize::new(0);

/// Registers the Blocks runtime isa pointers and copy/release entry points so
/// Objective-C `copy`, `retain`, `release`, `objc_retainBlock`, and
/// `objc_setProperty_nonatomic_copy` handle stack/heap/global blocks accurately.
pub fn register_block_runtime(
    global_isa: usize,
    stack_isa: usize,
    malloc_isa: usize,
    copy_fn: unsafe extern "C" fn(*const c_void) -> *mut c_void,
    release_fn: unsafe extern "C" fn(*mut c_void),
) {
    BLOCK_GLOBAL_ISA.store(global_isa, Ordering::Release);
    BLOCK_STACK_ISA.store(stack_isa, Ordering::Release);
    BLOCK_MALLOC_ISA.store(malloc_isa, Ordering::Release);
    BLOCK_COPY_FN.store(copy_fn as *const () as usize, Ordering::Release);
    BLOCK_RELEASE_FN.store(release_fn as *const () as usize, Ordering::Release);
}

/// Returns 1 for global block, 2 for stack block, 3 for malloc block, 0 otherwise.
pub(crate) fn block_kind(obj: Id) -> u8 {
    let addr = obj as usize;
    if !(0x0000_4000_0000_0000..0x0000_8000_0000_0000).contains(&addr) || (addr & 7) != 0 {
        return 0;
    }
    if is_tagged_pointer(addr) {
        return 0;
    }
    // Check known-good ObjC instances won't match block ISAs, and don't probe
    // arbitrary low/unmapped integers passed through Swift bridge stubs.
    // SAFETY: `addr` is 8-byte aligned and in canonical high userspace range.
    let isa = unsafe { (*obj).isa } as usize;
    if isa == 0 {
        return 0;
    }
    if isa == BLOCK_GLOBAL_ISA.load(Ordering::Acquire) {
        1
    } else if isa == BLOCK_STACK_ISA.load(Ordering::Acquire) {
        2
    } else if isa == BLOCK_MALLOC_ISA.load(Ordering::Acquire) {
        3
    } else {
        0
    }
}

/// If `obj` is a Block literal, copies/retains it via `_Block_copy` and returns `Some(copied)`.
pub(crate) fn copy_if_block(obj: Id) -> Option<Id> {
    if block_kind(obj) == 0 {
        return None;
    }
    let copy_addr = BLOCK_COPY_FN.load(Ordering::Acquire);
    if copy_addr == 0 {
        return None;
    }
    // SAFETY: Registered in `register_block_runtime`.
    let copy_fn: unsafe extern "C" fn(*const c_void) -> *mut c_void =
        unsafe { std::mem::transmute(copy_addr) };
    // SAFETY: `obj` is a valid Block literal matching one of the registered ISAs.
    Some(unsafe { copy_fn(obj.cast()) }.cast())
}

extern "C" fn block_copy_imp(this: Id, _cmd: Sel) -> Id {
    copy_if_block(this).unwrap_or(this)
}

extern "C" fn block_retain_imp(this: Id, _cmd: Sel) -> Id {
    objc_retain(this)
}

extern "C" fn block_release_imp(this: Id, _cmd: Sel) {
    objc_release(this);
}

extern "C" fn block_autorelease_imp(this: Id, _cmd: Sel) -> Id {
    objc_autorelease(this)
}

fn class_alloc_headers() -> &'static std::sync::Mutex<Vec<usize>> {
    static HEADERS: OnceLock<std::sync::Mutex<Vec<usize>>> = OnceLock::new();
    HEADERS.get_or_init(|| std::sync::Mutex::new(Vec::new()))
}

/// Allocates an [`ObjcClass`] preceded by an 8-byte Swift `ValueWitnessTable*` slot at `cls - 8`.
fn alloc_objc_class(class: ObjcClass) -> *mut ObjcClass {
    let boxed = Box::into_raw(Box::new(ObjcClassAlloc {
        vwt: DEFAULT_OBJC_VWT.load(Ordering::Acquire),
        class,
    }));
    if let Ok(mut list) = class_alloc_headers().lock() {
        list.push(boxed as usize);
    }
    // SAFETY: Field `class` lives at offset +8 of `boxed`.
    unsafe { &raw mut (*boxed).class }
}

/// Sets the Swift `ValueWitnessTable*` installed at `cls - 8` for all Objective-C classes
/// (both already registered and registered in the future).
pub fn set_default_objc_vwt(vwt: usize) {
    DEFAULT_OBJC_VWT.store(vwt, Ordering::Release);
    if let Ok(list) = class_alloc_headers().lock() {
        for &hdr in list.iter() {
            // SAFETY: Every pointer in `class_alloc_headers()` is a leaked `ObjcClassAlloc`.
            unsafe { (*(hdr as *mut ObjcClassAlloc)).vwt = vwt };
        }
    }
}

pub(crate) struct ClassMeta {
    pub(crate) name: String,
    pub(crate) instance_size: usize,
    pub(crate) methods: HashMap<usize, Imp>,
    pub(crate) superclass: usize,
    pub(crate) metaclass: usize,
    pub(crate) image_path: Option<String>,
}

pub(crate) struct ObjcRegistry {
    pub(crate) selectors: HashMap<String, usize>,
    pub(crate) classes_by_name: HashMap<String, usize>,
    pub(crate) classes: HashMap<usize, ClassMeta>,
    pub(crate) slid_classes: HashSet<usize>,
    pub(crate) refcounts: HashMap<usize, usize>,
    pub(crate) ns_object_class: usize,
    pub(crate) ns_object_meta: usize,
}

impl ObjcRegistry {
    fn new() -> Self {
        let mut reg = Self {
            selectors: HashMap::new(),
            classes_by_name: HashMap::new(),
            classes: HashMap::new(),
            slid_classes: HashSet::new(),
            refcounts: HashMap::new(),
            ns_object_class: 0,
            ns_object_meta: 0,
        };
        reg.init_root_nsobject();
        reg
    }

    fn intern_selector(&mut self, name: &str) -> usize {
        if let Some(&ptr) = self.selectors.get(name) {
            return ptr;
        }
        let cstr = CString::new(name).unwrap_or_else(|_| CString::new("").unwrap());
        let ptr = cstr.into_raw() as usize;
        self.selectors.insert(name.to_string(), ptr);
        ptr
    }

    fn init_root_nsobject(&mut self) {
        let meta = alloc_objc_class(ObjcClass {
            isa: ptr::null_mut(),
            superclass: ptr::null_mut(),
            cache_buckets: (&raw mut OBJC_EMPTY_CACHE).cast(),
            cache_mask: 0,
            cache_occupied: 0,
            bits: 0,
        });
        let cls = alloc_objc_class(ObjcClass {
            isa: meta,
            superclass: ptr::null_mut(),
            cache_buckets: (&raw mut OBJC_EMPTY_CACHE).cast(),
            cache_mask: 0,
            cache_occupied: 0,
            bits: 0,
        });
        // SAFETY: Setting self-isa on root metaclass and superclass on metaclass -> NSObject.
        unsafe {
            (*meta).isa = meta;
            (*meta).superclass = cls;
        }
        let meta_addr = meta as usize;
        let cls_addr = cls as usize;

        let mut cls_methods = HashMap::new();
        cls_methods.insert(
            self.intern_selector("init"),
            nsobject_init as *const () as usize,
        );
        cls_methods.insert(
            self.intern_selector("retain"),
            objc_retain_imp as *const () as usize,
        );
        cls_methods.insert(
            self.intern_selector("release"),
            objc_release_imp as *const () as usize,
        );
        cls_methods.insert(
            self.intern_selector("autorelease"),
            objc_autorelease_imp as *const () as usize,
        );
        cls_methods.insert(
            self.intern_selector("dealloc"),
            nsobject_dealloc as *const () as usize,
        );
        cls_methods.insert(
            self.intern_selector("class"),
            nsobject_class as *const () as usize,
        );
        cls_methods.insert(
            self.intern_selector("copy"),
            nsobject_copy as *const () as usize,
        );
        cls_methods.insert(
            self.intern_selector("conformsToProtocol:"),
            nsobject_conforms_to_protocol as *const () as usize,
        );
        cls_methods.insert(
            self.intern_selector("superclass"),
            nsobject_superclass as *const () as usize,
        );
        cls_methods.insert(
            self.intern_selector("isKindOfClass:"),
            nsobject_is_kind_of_class as *const () as usize,
        );
        cls_methods.insert(
            self.intern_selector("respondsToSelector:"),
            nsobject_responds_to_selector as *const () as usize,
        );
        cls_methods.insert(
            self.intern_selector("self"),
            nsobject_self as *const () as usize,
        );
        cls_methods.insert(
            self.intern_selector("hash"),
            nsobject_hash as *const () as usize,
        );
        cls_methods.insert(
            self.intern_selector("isEqual:"),
            nsobject_is_equal as *const () as usize,
        );

        let mut meta_methods = HashMap::new();
        meta_methods.insert(
            self.intern_selector("alloc"),
            nsobject_alloc as *const () as usize,
        );
        meta_methods.insert(
            self.intern_selector("allocWithZone:"),
            nsobject_alloc_with_zone as *const () as usize,
        );
        meta_methods.insert(
            self.intern_selector("new"),
            nsobject_new as *const () as usize,
        );
        meta_methods.insert(
            self.intern_selector("initialize"),
            nsobject_noop as *const () as usize,
        );
        meta_methods.insert(
            self.intern_selector("load"),
            nsobject_noop as *const () as usize,
        );
        meta_methods.insert(
            self.intern_selector("class"),
            nsobject_self as *const () as usize,
        );
        meta_methods.insert(
            self.intern_selector("superclass"),
            nsobject_class_superclass as *const () as usize,
        );
        meta_methods.insert(
            self.intern_selector("instancesRespondToSelector:"),
            nsobject_instances_respond_to_selector as *const () as usize,
        );

        self.classes.insert(
            cls_addr,
            ClassMeta {
                name: "NSObject".to_string(),
                instance_size: std::mem::size_of::<ObjcObject>(),
                methods: cls_methods,
                superclass: 0,
                metaclass: meta_addr,
                image_path: None,
            },
        );
        self.classes.insert(
            meta_addr,
            ClassMeta {
                name: "NSObject".to_string(),
                instance_size: std::mem::size_of::<ObjcClass>(),
                methods: meta_methods,
                superclass: cls_addr,
                metaclass: meta_addr,
                image_path: None,
            },
        );
        self.classes_by_name
            .insert("NSObject".to_string(), cls_addr);
        self.ns_object_class = cls_addr;
        self.ns_object_meta = meta_addr;
    }

    pub(crate) fn lookup_imp(&self, cls_addr: usize, sel_ptr: usize) -> Option<Imp> {
        let mut cur = cls_addr;
        let mut depth = 0;
        while cur != 0 && depth < 64 {
            if let Some(meta) = self.classes.get(&cur) {
                if let Some(&imp) = meta.methods.get(&sel_ptr) {
                    return Some(imp);
                }
                cur = meta.superclass;
            } else {
                if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&cur) || (cur & 7) != 0
                {
                    break;
                }
                // SAFETY: Fallback to raw `ObjcClass.superclass` pointer for guest classes.
                let raw = unsafe { &*(cur as *const ObjcClass) };
                cur = raw.superclass as usize;
            }
            depth += 1;
        }
        None
    }
}

pub(crate) fn registry() -> &'static RwLock<ObjcRegistry> {
    static REG: OnceLock<RwLock<ObjcRegistry>> = OnceLock::new();
    REG.get_or_init(|| RwLock::new(ObjcRegistry::new()))
}

// ---- Autorelease Pool (per-thread stack of released objects) ----

thread_local! {
    static AUTORELEASE_POOLS: std::cell::RefCell<Vec<Vec<Id>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

pub extern "C" fn objc_autorelease_pool_push() -> *mut c_void {
    AUTORELEASE_POOLS.with(|cell| {
        let mut stack = cell.borrow_mut();
        stack.push(Vec::new());
        stack.len() as *mut c_void
    })
}

pub extern "C" fn objc_autorelease_pool_pop(token: *mut c_void) {
    let target_len = token as usize;
    let to_release = AUTORELEASE_POOLS.with(|cell| {
        let mut stack = cell.borrow_mut();
        let mut items = Vec::new();
        while stack.len() >= target_len && !stack.is_empty() {
            if let Some(frame) = stack.pop() {
                items.extend(frame);
            }
        }
        items
    });
    for obj in to_release {
        objc_release(obj);
    }
}

// ---- Core NSObject & ARC IMPs ----

extern "C" fn nsobject_noop(_self: Id, _cmd: Sel) {}
extern "C" fn nsobject_init(this: Id, _cmd: Sel) -> Id {
    this
}
extern "C" fn nsobject_self(this: Id, _cmd: Sel) -> Id {
    this
}

extern "C" fn nsobject_alloc(cls: *mut ObjcClass, _cmd: Sel) -> Id {
    objc_alloc_instance(cls)
}

extern "C" fn nsobject_alloc_with_zone(cls: *mut ObjcClass, _cmd: Sel, _zone: *mut c_void) -> Id {
    objc_alloc_instance(cls)
}

extern "C" fn nsobject_new(cls: *mut ObjcClass, _cmd: Sel) -> Id {
    let obj = objc_alloc_instance(cls);
    if obj.is_null() {
        return ptr::null_mut();
    }
    let init_sel = sel_register_name(c"init".as_ptr());
    let imp = unloved_objc_resolve_imp(obj, init_sel);
    if imp != 0 {
        // SAFETY: `imp` is resolved `init(id, SEL) -> id`.
        let init_fn: extern "C" fn(Id, Sel) -> Id = unsafe { std::mem::transmute(imp) };
        return init_fn(obj, init_sel);
    }
    obj
}

extern "C" fn nsobject_dealloc(obj: Id, _cmd: Sel) {
    if obj.is_null() || is_tagged_pointer(obj as usize) {
        return;
    }
    if std::env::var_os("UNLOVED_TRACE_OBJC").is_some() {
        let cls = unsafe { (*obj).isa } as usize;
        let cls_name = registry()
            .read()
            .ok()
            .and_then(|r| r.classes.get(&cls).map(|c| c.name.clone()))
            .unwrap_or_else(|| "<unknown>".to_string());
        eprintln!("[OBJC] FREE obj={obj:?} cls={cls:#x} ({cls_name})");
    }
    let was_tracked = registry()
        .write()
        .is_ok_and(|mut reg| reg.refcounts.remove(&(obj as usize)).is_some());
    let _ = was_tracked;
    // Host-side ObjC instances use Rust/jemalloc allocations; keep them alive
    // rather than calling glibc free on the wrong allocator.
}

extern "C" fn nsobject_conforms_to_protocol(_obj: Id, _cmd: Sel, _proto: *mut c_void) -> bool {
    false
}

extern "C" fn nsobject_copy(obj: Id, _cmd: Sel) -> Id {
    objc_retain(obj)
}

extern "C" fn nsobject_class(obj: Id, _cmd: Sel) -> *mut ObjcClass {
    object_get_class(obj)
}

extern "C" fn nsobject_superclass(obj: Id, _cmd: Sel) -> *mut ObjcClass {
    let cls = object_get_class(obj);
    class_get_superclass(cls)
}

extern "C" fn nsobject_class_superclass(cls: *mut ObjcClass, _cmd: Sel) -> *mut ObjcClass {
    class_get_superclass(cls)
}

extern "C" fn nsobject_is_kind_of_class(obj: Id, _cmd: Sel, target: *mut ObjcClass) -> bool {
    if obj.is_null() || target.is_null() {
        return false;
    }
    let mut cur = object_get_class(obj);
    let mut depth = 0;
    while !cur.is_null() && depth < 64 {
        if cur == target {
            return true;
        }
        cur = class_get_superclass(cur);
        depth += 1;
    }
    false
}

extern "C" fn nsobject_responds_to_selector(obj: Id, _cmd: Sel, sel: Sel) -> bool {
    let cls = object_get_class(obj);
    if cls.is_null() || sel.is_null() {
        return false;
    }
    registry()
        .read()
        .ok()
        .and_then(|reg| reg.lookup_imp(cls as usize, sel as usize))
        .is_some()
}

extern "C" fn nsobject_instances_respond_to_selector(
    cls: *mut ObjcClass,
    _cmd: Sel,
    sel: Sel,
) -> bool {
    if cls.is_null() || sel.is_null() {
        return false;
    }
    registry()
        .read()
        .ok()
        .and_then(|reg| reg.lookup_imp(cls as usize, sel as usize))
        .is_some()
}

extern "C" fn nsobject_hash(obj: Id, _cmd: Sel) -> usize {
    obj as usize
}

extern "C" fn nsobject_is_equal(obj: Id, _cmd: Sel, other: Id) -> bool {
    obj == other
}

extern "C" fn objc_retain_imp(obj: Id, _cmd: Sel) -> Id {
    objc_retain(obj)
}

extern "C" fn objc_release_imp(obj: Id, _cmd: Sel) {
    objc_release(obj);
}

extern "C" fn objc_autorelease_imp(obj: Id, _cmd: Sel) -> Id {
    objc_autorelease(obj)
}

// ---- Public Objective-C Runtime API ----

#[inline]
fn is_tagged_pointer(ptr_val: usize) -> bool {
    (ptr_val & OBJC_TAG_MASK) != 0 || (ptr_val >> 63) != 0
}

/// Allocates a zero-initialized instance of `cls`.
static SWIFT_CLASS_INIT_HOOK: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// Registers a callback invoked before allocating a guest (non-host) ObjC/Swift
/// class so lazy Swift `SingletonMetadataInitialization` completes before
/// `instanceSize` is read or `-init` touches any ivar offset global.
pub fn set_swift_class_init_hook(hook: extern "C" fn(*mut ObjcClass)) {
    SWIFT_CLASS_INIT_HOOK.store(
        hook as *const () as usize,
        std::sync::atomic::Ordering::Release,
    );
}

pub extern "C" fn objc_alloc_instance(cls: *mut ObjcClass) -> Id {
    if cls.is_null() {
        return ptr::null_mut();
    }
    let (mut size, is_host_class) = registry()
        .read()
        .ok()
        .and_then(|reg| {
            reg.classes
                .get(&(cls as usize))
                .map(|c| (c.instance_size, c.image_path.is_none()))
        })
        .unwrap_or((0, false));
    if !is_host_class {
        let hook = SWIFT_CLASS_INIT_HOOK.load(std::sync::atomic::Ordering::Acquire);
        if hook != 0 {
            let f: extern "C" fn(*mut ObjcClass) = unsafe { std::mem::transmute(hook) };
            f(cls);
        }
    }
    size = size.max(std::mem::size_of::<ObjcObject>());
    // Swift classes allocated through `objc_allocWithZone` pass their Swift
    // class metadata as `cls`, which may have an underestimated +0x30
    // `instanceSize` when a generic superclass was not yet sized. Walk
    // `class_ro_t->ivars` (and reserve modest slack) so stored Swift properties
    // never overwrite adjacent allocator slots.
    if !is_host_class && (cls as usize) >= 0x10000 && (cls as usize & 7) == 0 {
        let bits = unsafe { (*cls).bits };
        // SAFETY: `cls` is a mapped Swift class metadata pointer when coming
        // from guest Swift code; +0x30 is the 32-bit instanceSize field.
        let swift_size = unsafe { ptr::read_unaligned((cls as *const u8).add(0x30).cast::<u32>()) };
        if (swift_size as usize) <= 65_536 {
            size = size.max(swift_size as usize);
        }
        if (bits & 2) != 0 {
            let ro_ptr = (bits & FAST_DATA_MASK) as *const ClassRo;
            if (ro_ptr as usize) >= 0x10000 && ((ro_ptr as usize) & 7) == 0 {
                let ro = unsafe { &*ro_ptr };
                if (ro.instance_size as usize) <= 65_536 {
                    size = size.max(ro.instance_size as usize);
                }
                if !ro.ivars.is_null() && (ro.ivars as usize) >= 0x10000 {
                    let ivars = unsafe { &*ro.ivars };
                    let count = (ivars.count as usize).min(256);
                    let entsize = ivars.entsize as usize;
                    if entsize >= std::mem::size_of::<IvarEntry>() && entsize <= 128 {
                        let base_ivars =
                            unsafe { ro.ivars.cast::<u8>().add(std::mem::size_of::<IvarList>()) };
                        for i in 0..count {
                            let entry =
                                unsafe { &*base_ivars.add(i * entsize).cast::<IvarEntry>() };
                            if !entry.offset.is_null() && (entry.offset as usize) >= 0x10000 {
                                let off = unsafe { ptr::read_unaligned(entry.offset) } as usize;
                                let isz = (entry.size as usize).clamp(8, 256);
                                if off <= 65_536 {
                                    size = size.max(off.saturating_add(isz));
                                }
                            }
                        }
                    }
                }
            }
            size = size.saturating_add(256);
        }
    }
    let size = (size + 15) & !15;
    let layout = match std::alloc::Layout::from_size_align(size, 16) {
        Ok(l) => l,
        Err(_) => return ptr::null_mut(),
    };
    let raw = unsafe { std::alloc::alloc_zeroed(layout) }.cast::<ObjcObject>();
    if raw.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: `raw` is non-null and at least `size_of::<ObjcObject>()`.
    unsafe { (*raw).isa = cls };
    if let Ok(mut reg) = registry().write() {
        reg.refcounts.insert(raw as usize, 1);
    }
    raw
}

/// Returns `true` if `obj` is an Objective-C instance or class tracked in the registry.
pub fn is_tracked_objc_object(obj: Id) -> bool {
    let addr = obj as usize;
    if addr == 0 {
        return false;
    }
    registry()
        .read()
        .is_ok_and(|reg| reg.refcounts.contains_key(&addr) || reg.classes.contains_key(&addr))
}

/// Returns the instance size of a host-allocated Objective-C object, if tracked.
#[must_use]
pub fn objc_allocation_size(obj: Id) -> Option<usize> {
    if obj.is_null() || is_tagged_pointer(obj as usize) {
        return None;
    }
    let reg = registry().read().ok()?;
    if !reg.refcounts.contains_key(&(obj as usize)) {
        return None;
    }
    let cls = unsafe { (*obj).isa } as usize;
    Some(
        reg.classes
            .get(&cls)
            .map_or(std::mem::size_of::<ObjcObject>(), |c| c.instance_size)
            .max(std::mem::size_of::<ObjcObject>()),
    )
}

/// # Safety
/// `obj` must be a valid pointer or null.
pub extern "C" fn objc_retain(obj: Id) -> Id {
    if obj.is_null() || is_tagged_pointer(obj as usize) {
        return obj;
    }
    match block_kind(obj) {
        1 | 2 => return obj,
        3 => return copy_if_block(obj).unwrap_or(obj),
        _ => {}
    }
    let trace_rc = std::env::var_os("UNLOVED_TRACE_RC").is_some();
    if let Ok(mut reg) = registry().write() {
        let new_rc = reg.refcounts.get_mut(&(obj as usize)).map(|rc| {
            *rc = rc.saturating_add(1);
            *rc
        });
        if trace_rc {
            if let Some(new_rc) = new_rc {
                let cls = unsafe { (*obj).isa } as usize;
                let name = reg
                    .classes
                    .get(&cls)
                    .map(|c| c.name.as_str())
                    .unwrap_or("?");
                if name.contains("FlutterRenderer") || name.contains("FlutterEngineHandlerInfo") {
                    eprintln!("[RC] retain {obj:?} ({name}) -> {new_rc}");
                }
            }
        }
    }
    obj
}

pub extern "C" fn objc_release(obj: Id) {
    if obj.is_null() || is_tagged_pointer(obj as usize) {
        return;
    }
    match block_kind(obj) {
        1 | 2 => return,
        3 => {
            let release_addr = BLOCK_RELEASE_FN.load(Ordering::Acquire);
            if release_addr != 0 {
                // SAFETY: Registered in `register_block_runtime`.
                let release_fn: unsafe extern "C" fn(*mut c_void) =
                    unsafe { std::mem::transmute(release_addr) };
                // SAFETY: `obj` is a malloc block.
                unsafe { release_fn(obj.cast()) };
            }
            return;
        }
        _ => {}
    }
    let trace_rc = std::env::var_os("UNLOVED_TRACE_RC").is_some();
    let should_dealloc = {
        let Ok(mut reg) = registry().write() else {
            return;
        };
        let cur_rc = reg.refcounts.get(&(obj as usize)).copied();
        if trace_rc {
            if let Some(cur_rc) = cur_rc {
                let cls = unsafe { (*obj).isa } as usize;
                let name = reg
                    .classes
                    .get(&cls)
                    .map(|c| c.name.as_str())
                    .unwrap_or("?");
                if name.contains("FlutterRenderer") || name.contains("FlutterEngineHandlerInfo") {
                    eprintln!(
                        "[RC] release {obj:?} ({name}) {cur_rc} -> {}",
                        cur_rc.saturating_sub(1)
                    );
                }
            }
        }
        if let Some(rc) = reg.refcounts.get_mut(&(obj as usize)) {
            if *rc <= 1 {
                reg.refcounts.remove(&(obj as usize));
                true
            } else {
                *rc -= 1;
                false
            }
        } else {
            false
        }
    };
    if should_dealloc {
        let dealloc_sel = sel_register_name(c"dealloc".as_ptr());
        let imp = unloved_objc_resolve_imp(obj, dealloc_sel);
        if imp != 0 {
            // SAFETY: Resolved `dealloc` IMP.
            let dealloc_fn: extern "C" fn(Id, Sel) = unsafe { std::mem::transmute(imp) };
            dealloc_fn(obj, dealloc_sel);
        }
    }
}

pub extern "C" fn objc_autorelease(obj: Id) -> Id {
    if obj.is_null() || is_tagged_pointer(obj as usize) {
        return obj;
    }
    AUTORELEASE_POOLS.with(|cell| {
        if let Some(top) = cell.borrow_mut().last_mut() {
            top.push(obj);
        }
    });
    obj
}

pub extern "C" fn objc_autorelease_return_value(obj: Id) -> Id {
    objc_autorelease(obj)
}

pub extern "C" fn objc_retain_autoreleased_return_value(obj: Id) -> Id {
    objc_retain(obj)
}

pub extern "C" fn objc_retain_autorelease_return_value(obj: Id) -> Id {
    objc_autorelease(objc_retain(obj))
}

/// # Safety
/// `location` must be a valid writable pointer to an `Id`.
pub unsafe extern "C" fn objc_store_strong(location: *mut Id, obj: Id) {
    if location.is_null() {
        return;
    }
    // SAFETY: Caller guarantees `location` is valid.
    let prev = unsafe { *location };
    if prev == obj {
        return;
    }
    objc_retain(obj);
    // SAFETY: Store retained object before releasing old value.
    unsafe { *location = obj };
    objc_release(prev);
}

/// # Safety
/// `name` must be a valid NUL-terminated C string.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn sel_register_name(name: *const c_char) -> Sel {
    if name.is_null() {
        return ptr::null();
    }
    // SAFETY: Caller provides valid NUL-terminated selector name.
    let s = unsafe { CStr::from_ptr(name) }.to_string_lossy();
    let Ok(mut reg) = registry().write() else {
        return ptr::null();
    };
    reg.intern_selector(&s) as Sel
}

/// # Safety
/// `sel` must be a valid registered selector.
pub unsafe extern "C" fn sel_get_name(sel: Sel) -> *const c_char {
    if sel.is_null() {
        return c"<null selector>".as_ptr();
    }
    sel
}

/// # Safety
/// `name` must be a valid C string.
pub unsafe extern "C" fn objc_get_class(name: *const c_char) -> *mut ObjcClass {
    if name.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Caller provides valid NUL-terminated class name.
    let s = unsafe { CStr::from_ptr(name) }.to_string_lossy();
    registry()
        .read()
        .ok()
        .and_then(|reg| reg.classes_by_name.get(s.as_ref()).copied())
        .unwrap_or(0) as *mut ObjcClass
}

/// # Safety
/// `name` must be a valid C string.
pub unsafe extern "C" fn objc_get_meta_class(name: *const c_char) -> *mut ObjcClass {
    // SAFETY: Same contract as `objc_get_class`.
    let cls = unsafe { objc_get_class(name) };
    if cls.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: `cls` is a valid class pointer.
    unsafe { (*cls).isa }
}

#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn object_get_class(obj: Id) -> *mut ObjcClass {
    let addr = obj as usize;
    if obj.is_null() {
        return ptr::null_mut();
    }
    if is_tagged_pointer(addr) {
        return registry()
            .read()
            .map(|r| r.ns_object_class as *mut ObjcClass)
            .unwrap_or(ptr::null_mut());
    }
    if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&addr) || (addr & 7) != 0 {
        return ptr::null_mut();
    }
    // SAFETY: `obj` is canonical, aligned, and non-null.
    unsafe { (*obj).isa }
}

#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn class_get_superclass(cls: *mut ObjcClass) -> *mut ObjcClass {
    let addr = cls as usize;
    if !(0x10000..0x0000_8000_0000_0000).contains(&addr) || (addr & 7) != 0 {
        return ptr::null_mut();
    }
    if let Ok(reg) = registry().read() {
        if let Some(meta) = reg.classes.get(&addr) {
            return meta.superclass as *mut ObjcClass;
        }
    }
    // Fallback for guest Objective-C classes: read the raw superclass pointer.
    if (0x0000_7fff_0000_0000..0x0000_8000_0000_0000).contains(&addr) {
        unsafe { (cls as *const ObjcClass).read().superclass }
    } else {
        ptr::null_mut()
    }
}

pub extern "C" fn class_get_name(cls: *mut ObjcClass) -> *const c_char {
    if cls.is_null() {
        return c"nil".as_ptr();
    }
    if let Ok(mut reg) = registry().write() {
        if let Some(name) = reg.classes.get(&(cls as usize)).map(|m| m.name.clone()) {
            return reg.intern_selector(&name) as *const c_char;
        }
    }
    // Fallback for guest Objective-C classes: read class_ro->name.
    let addr = cls as usize;
    if (0x0000_7fff_0000_0000..0x0000_8000_0000_0000).contains(&addr) && (addr & 7) == 0 {
        unsafe {
            let class = &*(cls as *const ObjcClass);
            let ro = (class.bits & crate::abi::FAST_DATA_MASK) as *const crate::abi::ClassRo;
            if !ro.is_null() {
                let name = (*ro).name;
                if !name.is_null() {
                    return name;
                }
            }
        }
    }
    c"UnknownClass".as_ptr()
}

/// Registers a new class pair dynamically (or from Rust framework crates like `Foundation`).
pub fn register_native_class(
    name: &str,
    superclass_name: Option<&str>,
    instance_size: usize,
    instance_methods: &[(&str, Imp)],
    class_methods: &[(&str, Imp)],
) -> *mut ObjcClass {
    let mut reg = registry().write().expect("objc registry lock poisoned");
    if let Some(&existing) = reg.classes_by_name.get(name) {
        if let Some(super_name) = superclass_name {
            if super_name != "NSObject" {
                if let Some(&new_super) = reg.classes_by_name.get(super_name) {
                    let cur_super = reg
                        .classes
                        .get(&existing)
                        .map(|c| c.superclass)
                        .unwrap_or(0);
                    if cur_super == reg.ns_object_class && new_super != existing {
                        let new_super_meta = reg
                            .classes
                            .get(&new_super)
                            .map(|c| c.metaclass)
                            .unwrap_or(reg.ns_object_meta);
                        if let Some(c) = reg.classes.get_mut(&existing) {
                            c.superclass = new_super;
                            unsafe {
                                (*(existing as *mut ObjcClass)).superclass =
                                    new_super as *mut ObjcClass
                            };
                        }
                        let meta_addr =
                            reg.classes.get(&existing).map(|c| c.metaclass).unwrap_or(0);
                        if meta_addr != 0 {
                            if let Some(m) = reg.classes.get_mut(&meta_addr) {
                                m.superclass = new_super_meta;
                                unsafe {
                                    (*(meta_addr as *mut ObjcClass)).superclass =
                                        new_super_meta as *mut ObjcClass
                                };
                            }
                        }
                    }
                }
            }
        }
        for &(m_name, imp) in instance_methods {
            let sel = reg.intern_selector(m_name);
            if let Some(c) = reg.classes.get_mut(&existing) {
                c.methods.insert(sel, imp);
            }
        }
        let meta_addr = reg.classes.get(&existing).map(|c| c.metaclass).unwrap_or(0);
        if meta_addr != 0 {
            for &(m_name, imp) in class_methods {
                let sel = reg.intern_selector(m_name);
                if let Some(m) = reg.classes.get_mut(&meta_addr) {
                    m.methods.insert(sel, imp);
                }
            }
        }
        return existing as *mut ObjcClass;
    }

    let super_addr = superclass_name
        .and_then(|s| reg.classes_by_name.get(s).copied())
        .unwrap_or(reg.ns_object_class);
    let super_meta_addr = reg
        .classes
        .get(&super_addr)
        .map(|c| c.metaclass)
        .unwrap_or(reg.ns_object_meta);

    let meta = alloc_objc_class(ObjcClass {
        isa: reg.ns_object_meta as *mut ObjcClass,
        superclass: super_meta_addr as *mut ObjcClass,
        cache_buckets: (&raw mut OBJC_EMPTY_CACHE).cast(),
        cache_mask: 0,
        cache_occupied: 0,
        bits: 0,
    });
    let cls = alloc_objc_class(ObjcClass {
        isa: meta,
        superclass: super_addr as *mut ObjcClass,
        cache_buckets: (&raw mut OBJC_EMPTY_CACHE).cast(),
        cache_mask: 0,
        cache_occupied: 0,
        bits: 0,
    });

    let mut inst_map = HashMap::new();
    for &(m_name, imp) in instance_methods {
        let sel = reg.intern_selector(m_name);
        inst_map.insert(sel, imp);
    }
    let mut cls_map = HashMap::new();
    for &(m_name, imp) in class_methods {
        let sel = reg.intern_selector(m_name);
        cls_map.insert(sel, imp);
    }

    let cls_addr = cls as usize;
    let meta_addr = meta as usize;

    reg.classes.insert(
        cls_addr,
        ClassMeta {
            name: name.to_string(),
            instance_size: instance_size.max(std::mem::size_of::<ObjcObject>()),
            methods: inst_map,
            superclass: super_addr,
            metaclass: meta_addr,
            image_path: None,
        },
    );
    let ns_meta = reg.ns_object_meta;
    reg.classes.insert(
        meta_addr,
        ClassMeta {
            name: name.to_string(),
            instance_size: std::mem::size_of::<ObjcClass>(),
            methods: cls_map,
            superclass: super_meta_addr,
            metaclass: ns_meta,
            image_path: None,
        },
    );
    reg.classes_by_name.insert(name.to_string(), cls_addr);
    cls
}

/// Dynamic `objc_allocateClassPair(superclass, name, extraBytes)`.
///
/// # Safety
/// `name` must be a valid NUL-terminated C string.
pub unsafe extern "C" fn objc_allocate_class_pair(
    superclass: *mut ObjcClass,
    name: *const c_char,
    extra_bytes: usize,
) -> *mut ObjcClass {
    if name.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Caller passes valid C string.
    let name_str = unsafe { CStr::from_ptr(name) }.to_string_lossy();
    let super_name = if superclass.is_null() {
        None
    } else {
        registry().read().ok().and_then(|r| {
            r.classes
                .get(&(superclass as usize))
                .map(|c| c.name.clone())
        })
    };
    let base_size = if superclass.is_null() {
        std::mem::size_of::<ObjcObject>()
    } else {
        registry()
            .read()
            .ok()
            .and_then(|r| {
                r.classes
                    .get(&(superclass as usize))
                    .map(|c| c.instance_size)
            })
            .unwrap_or(std::mem::size_of::<ObjcObject>())
    };
    register_native_class(
        &name_str,
        super_name.as_deref(),
        base_size + extra_bytes,
        &[],
        &[],
    )
}

pub extern "C" fn objc_register_class_pair(_cls: *mut ObjcClass) {}

/// Adds or replaces a method implementation on `cls`.
pub extern "C" fn class_add_method(
    cls: *mut ObjcClass,
    sel: Sel,
    imp: Imp,
    _types: *const c_char,
) -> bool {
    if cls.is_null() || sel.is_null() {
        return false;
    }
    let Ok(mut reg) = registry().write() else {
        return false;
    };
    if let Some(meta) = reg.classes.get_mut(&(cls as usize)) {
        meta.methods.insert(sel as usize, imp);
        return true;
    }
    false
}

/// Registers an externally allocated Swift/generic class metadata pointer so
/// `class_get_superclass` and `objc_msgSendSuper2` walk its real superclass chain
/// without dereferencing arbitrary unregistered memory.
pub fn register_external_class_superclass(
    cls: usize,
    name: &str,
    superclass: usize,
    instance_size: usize,
) {
    if !(0x10000..0x0000_8000_0000_0000).contains(&cls) || (cls & 7) != 0 {
        return;
    }
    if let Ok(mut reg) = registry().write() {
        reg.classes.entry(cls).or_insert_with(|| ClassMeta {
            name: name.to_string(),
            instance_size,
            methods: HashMap::new(),
            superclass,
            metaclass: 0,
            image_path: None,
        });
    }
}

/// Returns `true` if `cls` is a registered Objective-C class or metaclass.
#[must_use]
pub fn is_registered_class(cls: *const ObjcClass) -> bool {
    if cls.is_null() {
        return false;
    }
    registry()
        .read()
        .ok()
        .is_some_and(|reg| reg.classes.contains_key(&(cls as usize)))
}

/// Returns the guest image path recorded when `cls` was realized, if any.
#[must_use]
pub fn class_image_path(cls: *mut ObjcClass) -> Option<String> {
    if cls.is_null() {
        return None;
    }
    registry().read().ok().and_then(|reg| {
        reg.classes
            .get(&(cls as usize))
            .and_then(|c| c.image_path.clone())
    })
}

/// Realizes Objective-C metadata sections (`__objc_selrefs`, `__objc_classlist`,
/// `__objc_catlist`) inside a newly mapped & bound guest Mach-O image.
///
/// # Safety
/// Section virtual addresses must belong to a valid mapped image.
pub unsafe fn realize_guest_objc_sections(sections: &[(&str, usize, usize)]) {
    unsafe { realize_guest_objc_sections_with_path(sections, None) };
}

/// Realizes Objective-C metadata sections and records `image_path` on realized classes
/// so `NSBundle bundleForClass:` can locate the owning framework or app bundle.
///
/// # Safety
/// Section virtual addresses must belong to a valid mapped image.
pub unsafe fn realize_guest_objc_sections_with_path(
    sections: &[(&str, usize, usize)],
    image_path: Option<&str>,
) {
    for &(sectname, addr, size) in sections {
        match sectname {
            "__objc_selrefs" => unsafe { realize_selrefs(addr, size) },
            "__objc_classlist" => unsafe { realize_classlist(addr, size, image_path) },
            "__objc_catlist" => unsafe { realize_catlist(addr, size) },
            _ => {}
        }
    }
}

unsafe fn realize_selrefs(addr: usize, size: usize) {
    let count = size / 8;
    let ptr = addr as *mut *const c_char;
    for i in 0..count {
        // SAFETY: `addr..addr+size` is mapped `__objc_selrefs` pointer array.
        let cur = unsafe { *ptr.add(i) };
        if !cur.is_null() {
            let canonical = sel_register_name(cur);
            // SAFETY: Updates slot in place with canonical interned `SEL`.
            unsafe { *ptr.add(i) = canonical };
        }
    }
}

unsafe fn realize_classlist(addr: usize, size: usize, image_path: Option<&str>) {
    let count = size / 8;
    let ptr = addr as *const *mut ObjcClass;
    for i in 0..count {
        // SAFETY: `addr..addr+size` is mapped `__objc_classlist` pointer array.
        let cls = unsafe { *ptr.add(i) };
        if !cls.is_null() {
            unsafe { realize_single_guest_class(cls, image_path) };
        }
    }
}

pub(crate) unsafe fn realize_single_guest_class(cls: *mut ObjcClass, image_path: Option<&str>) {
    unsafe { realize_single_guest_class_depth(cls, image_path, 0) };
}

unsafe fn realize_single_guest_class_depth(
    cls: *mut ObjcClass,
    image_path: Option<&str>,
    depth: usize,
) {
    if cls.is_null() || depth > 16 {
        return;
    }
    // SAFETY: Caller passes valid guest `objc_class` pointer from `__objc_classlist`.
    let cls_ref = unsafe { &mut *cls };
    let ro_ptr = (cls_ref.bits & FAST_DATA_MASK) as *const ClassRo;
    if ro_ptr.is_null() {
        return;
    }
    let cls_addr = cls as usize;
    let super_addr = if cls_ref.superclass.is_null() {
        0
    } else {
        cls_ref.superclass as usize
    };

    // Ensure guest superclass is realized first so non-fragile ivar sliding gets its true size.
    if super_addr != 0 {
        let super_known = registry()
            .read()
            .ok()
            .is_some_and(|reg| reg.classes.contains_key(&super_addr));
        if !super_known
            && (0x10000..0x0000_8000_0000_0000).contains(&super_addr)
            && (super_addr & 7) == 0
        {
            // SAFETY: `super_addr` passed the same validity gate used for class
            // pointers elsewhere; only then is it safe to inspect its header.
            let super_ro = unsafe { (*(super_addr as *const ObjcClass)).bits & FAST_DATA_MASK };
            if super_ro != 0 {
                unsafe {
                    realize_single_guest_class_depth(
                        super_addr as *mut ObjcClass,
                        image_path,
                        depth + 1,
                    )
                };
            }
        }
    }

    // SAFETY: `ro_ptr` points to guest `class_ro_t`.
    let ro = unsafe { &*ro_ptr };
    let name = if ro.name.is_null() {
        "UnnamedGuestClass".to_string()
    } else {
        // SAFETY: Guest class name C string.
        unsafe { CStr::from_ptr(ro.name) }
            .to_string_lossy()
            .into_owned()
    };

    if std::env::var_os("UNLOVED_TRACE_CLASSES").is_some() && name.contains("FlutterRunLoop") {
        eprintln!(
            "[realize] class {:?} addr={:#x} len={} bytes={:02x?}",
            name,
            cls_addr,
            name.len(),
            name.as_bytes()
        );
    }
    let inst_methods = unsafe { extract_guest_methods(ro.base_methods) };
    let mut cls_methods = Vec::new();
    let meta = cls_ref.isa;
    if !meta.is_null() {
        // SAFETY: Guest metaclass `bits` points to metaclass `class_ro_t`.
        let meta_ro_ptr = unsafe { ((*meta).bits & FAST_DATA_MASK) as *const ClassRo };
        if !meta_ro_ptr.is_null() {
            let meta_ro = unsafe { &*meta_ro_ptr };
            cls_methods = unsafe { extract_guest_methods(meta_ro.base_methods) };
        }
    }

    let Ok(mut reg) = registry().write() else {
        return;
    };
    let meta_addr = meta as usize;

    // Non-fragile ivar sliding (matching Apple objc4 `reconcileInstanceVariables`).
    let super_inst_size = if super_addr != 0 {
        reg.classes
            .get(&super_addr)
            .map(|c| c.instance_size)
            .unwrap_or(std::mem::size_of::<ObjcObject>())
    } else {
        0
    };
    let ro_start = ro.instance_start as usize;
    let mut final_inst_size = (ro.instance_size as usize).max(super_inst_size);
    if !reg.slid_classes.contains(&cls_addr) {
        if super_inst_size > ro_start {
            let mut slide = super_inst_size - ro_start;
            if !ro.ivars.is_null() {
                // SAFETY: `ro.ivars` is valid guest `ivar_list_t`.
                let ivars = unsafe { &*ro.ivars };
                let base_ivars =
                    unsafe { ro.ivars.cast::<u8>().add(std::mem::size_of::<IvarList>()) };
                let mut max_align = 1usize;
                for i in 0..(ivars.count as usize) {
                    let entry = unsafe {
                        &*base_ivars
                            .add(i * ivars.entsize as usize)
                            .cast::<IvarEntry>()
                    };
                    let align_pow = (entry.alignment_raw & 0xff).min(6);
                    max_align = max_align.max(1usize << align_pow);
                }
                let misaligned = (ro_start + slide) & (max_align - 1);
                if misaligned != 0 {
                    slide += max_align - misaligned;
                }
                for i in 0..(ivars.count as usize) {
                    let entry = unsafe {
                        &*base_ivars
                            .add(i * ivars.entsize as usize)
                            .cast::<IvarEntry>()
                    };
                    if !entry.offset.is_null() {
                        unsafe {
                            *entry.offset = (*entry.offset).wrapping_add(slide as u32);
                        }
                    }
                }
            }
            final_inst_size =
                final_inst_size.max((ro.instance_size as usize).saturating_add(slide));
        }
        reg.slid_classes.insert(cls_addr);
    } else if let Some(prev) = reg.classes.get(&cls_addr) {
        final_inst_size = final_inst_size.max(prev.instance_size);
    }

    let mut inst_map = HashMap::new();
    for (m_name, imp) in inst_methods {
        let sel = reg.intern_selector(&m_name);
        inst_map.insert(sel, imp);
    }
    let mut meta_map = HashMap::new();
    for (m_name, imp) in cls_methods {
        let sel = reg.intern_selector(&m_name);
        meta_map.insert(sel, imp);
    }

    let img_owned = image_path.map(str::to_string);
    reg.classes.insert(
        cls_addr,
        ClassMeta {
            name: name.clone(),
            instance_size: final_inst_size,
            methods: inst_map,
            superclass: super_addr,
            metaclass: meta_addr,
            image_path: img_owned.clone(),
        },
    );
    if meta_addr != 0 {
        let super_meta = if super_addr != 0 {
            reg.classes
                .get(&super_addr)
                .map(|c| c.metaclass)
                .unwrap_or(0)
        } else {
            reg.ns_object_meta
        };
        let ns_meta = reg.ns_object_meta;
        reg.classes.insert(
            meta_addr,
            ClassMeta {
                name: name.clone(),
                instance_size: std::mem::size_of::<ObjcClass>(),
                methods: meta_map,
                superclass: super_meta,
                metaclass: ns_meta,
                image_path: img_owned,
            },
        );
    }
    let debug_name = name.clone();
    reg.classes_by_name.insert(name, cls_addr);
    if std::env::var_os("UNLOVED_TRACE_CLASSES").is_some() && debug_name.contains("FlutterRunLoop")
    {
        eprintln!(
            "[realize] inserted {} -> {:#x}, by_name.len={}",
            debug_name,
            cls_addr,
            reg.classes_by_name.len()
        );
    }
}

unsafe fn realize_catlist(addr: usize, size: usize) {
    let count = size / 8;
    let ptr = addr as *const *const CategoryEntry;
    for i in 0..count {
        // SAFETY: `addr..addr+size` is mapped `__objc_catlist`.
        let cat_ptr = unsafe { *ptr.add(i) };
        if cat_ptr.is_null() {
            continue;
        }
        let cat = unsafe { &*cat_ptr };
        if cat.cls.is_null() {
            continue;
        }
        let inst_methods = unsafe { extract_guest_methods(cat.instance_methods) };
        let cls_methods = unsafe { extract_guest_methods(cat.class_methods) };
        let Ok(mut reg) = registry().write() else {
            continue;
        };
        let cls_addr = cat.cls as usize;
        for (m_name, imp) in inst_methods {
            let sel = reg.intern_selector(&m_name);
            if let Some(meta) = reg.classes.get_mut(&cls_addr) {
                meta.methods.insert(sel, imp);
            }
        }
        let meta_addr = reg.classes.get(&cls_addr).map(|c| c.metaclass).unwrap_or(0);
        if meta_addr != 0 {
            for (m_name, imp) in cls_methods {
                let sel = reg.intern_selector(&m_name);
                if let Some(meta) = reg.classes.get_mut(&meta_addr) {
                    meta.methods.insert(sel, imp);
                }
            }
        }
    }
}

unsafe fn extract_guest_methods(list_ptr: *const MethodList) -> Vec<(String, Imp)> {
    if list_ptr.is_null() {
        return Vec::new();
    }
    // SAFETY: Caller passes valid guest `method_list_t`.
    let list = unsafe { &*list_ptr };
    let is_relative = (list.entsize_and_flags & METHOD_LIST_RELATIVE_FLAG) != 0;
    let entsize = (list.entsize_and_flags & 0x0000_fffc) as usize;
    let base = unsafe { list_ptr.cast::<u8>().add(std::mem::size_of::<MethodList>()) };
    let mut out = Vec::with_capacity(list.count as usize);

    if is_relative {
        if entsize < std::mem::size_of::<RelativeMethodEntry>() {
            return out;
        }
        for i in 0..(list.count as usize) {
            let entry_ptr = unsafe { base.add(i * entsize).cast::<RelativeMethodEntry>() };
            let entry = unsafe { &*entry_ptr };
            let name_slot = unsafe {
                (&raw const entry.name_off)
                    .cast::<u8>()
                    .offset(entry.name_off as isize)
                    .cast::<*const c_char>()
            };
            let sel_str_ptr = unsafe { *name_slot };
            let imp_addr = unsafe {
                (&raw const entry.imp_off)
                    .cast::<u8>()
                    .offset(entry.imp_off as isize) as usize
            };
            if !sel_str_ptr.is_null() {
                let name = unsafe { CStr::from_ptr(sel_str_ptr) }
                    .to_string_lossy()
                    .into_owned();
                out.push((name, imp_addr));
            }
        }
        return out;
    }

    if entsize < std::mem::size_of::<MethodEntry>() {
        return out;
    }
    for i in 0..(list.count as usize) {
        let entry = unsafe { &*base.add(i * entsize).cast::<MethodEntry>() };
        if !entry.name.is_null() {
            let name = unsafe { CStr::from_ptr(entry.name) }
                .to_string_lossy()
                .into_owned();
            out.push((name, entry.imp));
        }
    }
    out
}

/// Looks up an Objective-C method implementation without logging a warning
/// when the selector is absent (suitable for probing responder chains).
#[must_use]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub fn objc_lookup_imp_quiet(receiver: Id, sel: Sel) -> usize {
    if receiver.is_null() || sel.is_null() {
        return 0;
    }
    let cls = object_get_class(receiver) as usize;
    let Ok(reg) = registry().read() else {
        return 0;
    };
    reg.lookup_imp(cls, sel as usize).unwrap_or(0)
}

thread_local! {
    static TRACE_OBJC_THREAD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Enables or disables per-thread Objective-C dispatch tracing.
pub fn set_trace_objc_thread(enabled: bool) {
    TRACE_OBJC_THREAD.with(|c| c.set(enabled));
}

/// Called from `unloved_objc_msgSend` (`global_asm!`) to resolve `(self, _cmd) -> IMP`.
#[unsafe(no_mangle)]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn unloved_objc_resolve_imp(receiver: Id, sel: Sel) -> usize {
    if receiver.is_null() || sel.is_null() {
        return 0;
    }
    static TRACE_OBJC: OnceLock<bool> = OnceLock::new();
    let trace = *TRACE_OBJC.get_or_init(|| std::env::var_os("UNLOVED_TRACE_OBJC").is_some())
        || TRACE_OBJC_THREAD.with(std::cell::Cell::get);
    let cls = object_get_class(receiver) as usize;
    let Ok(reg) = registry().read() else {
        return 0;
    };
    if let Some(imp) = reg.lookup_imp(cls, sel as usize) {
        if trace {
            let sel_name = unsafe { CStr::from_ptr(sel) }.to_string_lossy();
            let cls_name = reg
                .classes
                .get(&cls)
                .map(|c| c.name.as_str())
                .unwrap_or("<unknown>");
            eprintln!("[OBJC] [{cls_name} {sel_name}] self={receiver:?} cls={cls:#x} -> {imp:#x}");
        }
        return imp;
    }
    // SAFETY: `sel` is a valid C string if registered, or falls back safely.
    let sel_name = unsafe { CStr::from_ptr(sel) }.to_string_lossy();
    // Handle selectors whose pointer came from an un-interned guest literal
    // rather than `sel_registerName`.
    if let Some(&interned) = reg.selectors.get(sel_name.as_ref()) {
        if interned != sel as usize {
            if let Some(imp) = reg.lookup_imp(cls, interned) {
                return imp;
            }
        }
    }
    let cls_name = reg
        .classes
        .get(&cls)
        .map(|c| c.name.as_str())
        .unwrap_or("<unknown>");
    if block_kind(receiver) != 0 {
        return match sel_name.as_ref() {
            "copy" | "copyWithZone:" => block_copy_imp as *const () as usize,
            "retain" => block_retain_imp as *const () as usize,
            "release" => block_release_imp as *const () as usize,
            "autorelease" => block_autorelease_imp as *const () as usize,
            _ => {
                tracing::warn!("Unrecognized Objective-C selector [Block {sel_name}]");
                0
            }
        };
    }
    if cls_name == "<unknown>" && sel_name == "copy" {
        return nsobject_copy as *const () as usize;
    }
    if cls == 0 && sel_name == "isVisible" {
        return 0;
    }
    if cls_name == "<unknown>" {
        tracing::warn!(
            "Unrecognized Objective-C selector [{cls_name} {sel_name}] (self={receiver:?}, cls={cls:#x})"
        );
    } else {
        tracing::warn!("Unrecognized Objective-C selector [{cls_name} {sel_name}]");
    }
    0
}

/// Called from `unloved_objc_msgSendSuper2` (`global_asm!`) to resolve `super` IMP.
#[unsafe(no_mangle)]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "C" fn unloved_objc_resolve_super2_imp(sup: *const ObjcSuper, sel: Sel) -> usize {
    if sup.is_null() || sel.is_null() {
        return 0;
    }
    // SAFETY: Caller passes valid `ObjcSuper`.
    let sup_ref = unsafe { &*sup };
    let super_cls = class_get_superclass(sup_ref.super_class) as usize;
    let Ok(reg) = registry().read() else {
        return 0;
    };
    let imp = reg.lookup_imp(super_cls, sel as usize).unwrap_or(0);
    if imp == 0 {
        let sel_name = unsafe { CStr::from_ptr(sel) }.to_string_lossy();
        let cls_name = reg
            .classes
            .get(&(sup_ref.super_class as usize))
            .map(|c| c.name.as_str())
            .unwrap_or("<unknown>");
        let sup_name = reg
            .classes
            .get(&super_cls)
            .map(|c| c.name.as_str())
            .unwrap_or("<unknown>");
        tracing::warn!(
            "Unrecognized super selector [{cls_name} -> super:{sup_name} ({super_cls:#x}) {sel_name}]"
        );
    }
    imp
}

static SYNC_COUNTER: AtomicUsize = AtomicUsize::new(0);
pub extern "C" fn objc_sync_enter(_obj: Id) -> c_int {
    SYNC_COUNTER.fetch_add(1, Ordering::Relaxed);
    0
}
pub extern "C" fn objc_sync_exit(_obj: Id) -> c_int {
    0
}

pub extern "C" fn objc_personality_v0(
    _version: c_int,
    _actions: c_int,
    _exception_class: u64,
    _exception_object: *mut c_void,
    _context: *mut c_void,
) -> c_int {
    // _URC_CONTINUE_UNWIND = 8
    8
}

/// # Safety
/// Aborts on uncaught Objective-C exception in current phase.
pub extern "C" fn objc_exception_throw(exception: Id) -> ! {
    tracing::error!("Uncaught Objective-C exception: {:?}", exception);
    // SAFETY: Terminates process cleanly on uncaught ObjC exception.
    unsafe { libc::abort() }
}

/// Resolves Objective-C runtime (`libobjc.A.dylib`) symbols and `OBJC_CLASS_$_*` references.
#[must_use]
pub fn resolve_objc_symbol(symbol_name: &str) -> Option<usize> {
    // ObjC exception-type descriptors are data symbols; a stable shared slot is
    // sufficient for dyld binding (the runtime does not inspect its contents).
    if symbol_name.starts_with("_OBJC_EHTYPE_$_") {
        static OBJC_EHTYPE_SLOT: u8 = 0;
        return Some((&raw const OBJC_EHTYPE_SLOT) as usize);
    }
    if let Some(class_name) = symbol_name.strip_prefix("_OBJC_CLASS_$_") {
        let existing = {
            let reg = registry().read().ok()?;
            reg.classes_by_name.get(class_name).copied()
        };
        if let Some(addr) = existing {
            return Some(addr);
        }
        // Framework classes that the guest only *references* (e.g. AVAsset,
        // WKWebView) need not be fully realized for the image to bind.  Synthesize
        // them as NSObject subclasses so dyld can resolve the class reference;
        // real implementations can register over them later via `register_native_class`.
        let super_name = if class_name == "NSObject" {
            None
        } else {
            Some("NSObject")
        };
        return Some(register_native_class(class_name, super_name, 0, &[], &[]) as usize);
    }
    if let Some(meta_name) = symbol_name.strip_prefix("_OBJC_METACLASS_$_") {
        let existing = {
            let reg = registry().read().ok()?;
            reg.classes_by_name
                .get(meta_name)
                .copied()
                .and_then(|cls_addr| reg.classes.get(&cls_addr).map(|c| c.metaclass))
        };
        if let Some(meta) = existing {
            return Some(meta);
        }
        let super_name = if meta_name == "NSObject" {
            None
        } else {
            Some("NSObject")
        };
        let cls = register_native_class(meta_name, super_name, 0, &[], &[]) as usize;
        let reg = registry().read().ok()?;
        return reg.classes.get(&cls).map(|c| c.metaclass);
    }

    let normalized = symbol_name.strip_prefix('_').unwrap_or(symbol_name);
    if let Some(addr) = crate::swift_hooks::resolve_swift_objc_hook_symbol(normalized) {
        return Some(addr);
    }

    let addr: usize = match normalized {
        "objc_msgSend" => unloved_objc_msgSend as *const () as usize,
        "objc_msgSendSuper2" => unloved_objc_msgSendSuper2 as *const () as usize,
        "objc_alloc" => nsobject_alloc as *const () as usize,
        "objc_alloc_init" => nsobject_new as *const () as usize,
        "objc_opt_new" => nsobject_new as *const () as usize,
        "objc_opt_self" => nsobject_self as *const () as usize,
        "objc_opt_class" => object_get_class as *const () as usize,
        "objc_opt_isKindOfClass" => nsobject_is_kind_of_class as *const () as usize,
        "objc_opt_respondsToSelector" => nsobject_responds_to_selector as *const () as usize,
        "objc_retain" => objc_retain as *const () as usize,
        "objc_release" => objc_release as *const () as usize,
        "objc_autorelease" => objc_autorelease as *const () as usize,
        "objc_autoreleaseReturnValue" => objc_autorelease_return_value as *const () as usize,
        "objc_retainAutoreleasedReturnValue" => {
            objc_retain_autoreleased_return_value as *const () as usize
        }
        "objc_retainAutoreleaseReturnValue" => {
            objc_retain_autorelease_return_value as *const () as usize
        }
        "objc_storeStrong" => objc_store_strong as *const () as usize,
        "objc_autoreleasePoolPush" => objc_autorelease_pool_push as *const () as usize,
        "objc_autoreleasePoolPop" => objc_autorelease_pool_pop as *const () as usize,
        "objc_getClass" | "objc_lookUpClass" => objc_get_class as *const () as usize,
        "objc_getMetaClass" => objc_get_meta_class as *const () as usize,
        "objc_allocateClassPair" => objc_allocate_class_pair as *const () as usize,
        "objc_registerClassPair" => objc_register_class_pair as *const () as usize,
        "class_addMethod" => class_add_method as *const () as usize,
        "class_getSuperclass" => class_get_superclass as *const () as usize,
        "class_getName" => class_get_name as *const () as usize,
        "object_getClass" => object_get_class as *const () as usize,
        "sel_registerName" => sel_register_name as *const () as usize,
        "sel_getName" => sel_get_name as *const () as usize,
        "objc_sync_enter" => objc_sync_enter as *const () as usize,
        "objc_sync_exit" => objc_sync_exit as *const () as usize,
        "__objc_personality_v0" => objc_personality_v0 as *const () as usize,
        "objc_exception_throw" => objc_exception_throw as *const () as usize,
        "_objc_empty_cache" => (&raw const OBJC_EMPTY_CACHE) as usize,
        "_objc_empty_vtable" => (&raw const OBJC_EMPTY_VTABLE) as usize,
        _ => return None,
    };
    Some(addr)
}

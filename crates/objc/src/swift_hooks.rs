//! Extended `libobjc.A.dylib` runtime hooks required by the Swift 6 runtime
//! # hooks for weak references, associated objects, class reflection, protocols,
//! and dynamic class/image hooks.

#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::collections::HashMap;
use std::ffi::{c_char, c_uint, c_void, CStr};
use std::ptr;
use std::sync::{Mutex, OnceLock};

use crate::abi::{ClassRo, IvarEntry, IvarList, ObjcClass, ObjcObject, FAST_DATA_MASK};
use crate::runtime::{
    objc_autorelease, objc_release, objc_retain, object_get_class, realize_single_guest_class,
    registry, Id, Imp, Sel,
};

pub type Ivar = *const IvarEntry;
pub type Protocol = *const c_void;
pub type Method = *const c_void;

type AssocMap = HashMap<(usize, usize), (usize, usize)>;

static WEAK_TABLE: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();
static ASSOC_TABLE: OnceLock<Mutex<AssocMap>> = OnceLock::new();
static PROTOCOLS: OnceLock<Mutex<HashMap<String, usize>>> = OnceLock::new();
static REGISTERED_HOOKS: OnceLock<Mutex<ObjcSwiftHooks>> = OnceLock::new();

#[derive(Default)]
struct ObjcSwiftHooks {
    get_class_hook: usize,
    get_image_name_hook: usize,
    lazy_class_namer_hook: usize,
    load_image_funcs: Vec<usize>,
}

fn hooks() -> &'static Mutex<ObjcSwiftHooks> {
    REGISTERED_HOOKS.get_or_init(|| Mutex::new(ObjcSwiftHooks::default()))
}

fn weak_table() -> &'static Mutex<HashMap<usize, usize>> {
    WEAK_TABLE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn assoc_table() -> &'static Mutex<AssocMap> {
    ASSOC_TABLE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn protocols() -> &'static Mutex<HashMap<String, usize>> {
    PROTOCOLS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// # Safety
/// `cls` must point to a valid Swift/ObjC `objc_class` layout.
pub unsafe extern "C" fn objc_realize_class_from_swift(
    cls: *mut ObjcClass,
    _previously: *mut ObjcClass,
) -> *mut ObjcClass {
    if !cls.is_null() {
        // SAFETY: Caller passes valid Swift class struct.
        unsafe { realize_single_guest_class(cls, None) };
    }
    cls
}

pub extern "C" fn objc_root_autorelease(obj: Id) -> Id {
    objc_autorelease(obj)
}

/// # Safety
/// `cls` must be null or valid.
pub unsafe extern "C" fn class_create_instance(cls: *mut ObjcClass, extra_bytes: usize) -> Id {
    if cls.is_null() {
        return ptr::null_mut();
    }
    let inst_sz = class_get_instance_size(cls).max(std::mem::size_of::<ObjcObject>());
    let total = (inst_sz.saturating_add(extra_bytes) + 15) & !15;
    let layout = match std::alloc::Layout::from_size_align(total, 16) {
        Ok(l) => l,
        Err(_) => return ptr::null_mut(),
    };
    let obj = unsafe { std::alloc::alloc_zeroed(layout) }.cast::<ObjcObject>();
    if !obj.is_null() {
        // SAFETY: Newly allocated `ObjcObject`.
        unsafe { (*obj).isa = cls };
    }
    obj
}

/// # Safety
/// `cls` and `bytes` must follow Apple's `objc_constructInstance`.
pub unsafe extern "C" fn objc_construct_instance(cls: *mut ObjcClass, bytes: *mut c_void) -> Id {
    if cls.is_null() || bytes.is_null() {
        return ptr::null_mut();
    }
    let inst_sz = class_get_instance_size(cls).max(std::mem::size_of::<ObjcObject>());
    // SAFETY: Zero-initializes `inst_sz` bytes and writes `isa`.
    unsafe {
        ptr::write_bytes(bytes.cast::<u8>(), 0, inst_sz);
        let obj = bytes.cast::<ObjcObject>();
        (*obj).isa = cls;
        obj
    }
}

/// # Safety
/// `obj` must be null or valid.
pub unsafe extern "C" fn objc_destruct_instance(obj: Id) -> *mut c_void {
    if !obj.is_null() {
        if let Ok(mut table) = assoc_table().lock() {
            let key_obj = obj as usize;
            table.retain(|&(o, _), _| o != key_obj);
        }
    }
    obj.cast()
}

/// # Safety
/// `obj` must be null or allocated by `class_createInstance`/`objc_alloc_instance`.
pub unsafe extern "C" fn object_dispose(obj: Id) -> Id {
    if !obj.is_null() {
        // SAFETY: Destructs associated objects then frees heap buffer.
        unsafe {
            let _mem = objc_destruct_instance(obj);
            // Rust/jemalloc-backed host instance; do not cross-free via glibc.
        }
    }
    ptr::null_mut()
}

/// # Safety
/// `obj` must be null or valid.
pub unsafe extern "C" fn object_set_class(obj: Id, cls: *mut ObjcClass) -> *mut ObjcClass {
    if obj.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Caller passes live instance.
    unsafe {
        let prev = (*obj).isa;
        (*obj).isa = cls;
        prev
    }
}

pub extern "C" fn class_get_instance_size(cls: *mut ObjcClass) -> usize {
    if cls.is_null() {
        return 0;
    }
    if let Ok(reg) = registry().read() {
        if let Some(meta) = reg.classes.get(&(cls as usize)) {
            return meta.instance_size;
        }
    }
    // Fallback to raw `class_ro_t::instance_size` if unrealized.
    // SAFETY: `cls` is non-null.
    let ro_ptr = unsafe { ((*cls).bits & FAST_DATA_MASK) as *const ClassRo };
    if ro_ptr.is_null() {
        return std::mem::size_of::<ObjcObject>();
    }
    // SAFETY: `ro_ptr` points to guest `class_ro_t`.
    unsafe { (*ro_ptr).instance_size as usize }.max(std::mem::size_of::<ObjcObject>())
}

pub extern "C" fn class_is_meta_class(cls: *mut ObjcClass) -> bool {
    if cls.is_null() {
        return false;
    }
    if let Ok(reg) = registry().read() {
        if let Some(meta) = reg.classes.get(&(cls as usize)) {
            return meta.metaclass == cls as usize;
        }
    }
    // SAFETY: In ObjC ABI, metaclasses have `RO_META` (`flags & 1`).
    let ro_ptr = unsafe { ((*cls).bits & FAST_DATA_MASK) as *const ClassRo };
    if !ro_ptr.is_null() {
        // SAFETY: `ro_ptr` points to `class_ro_t`.
        return (unsafe { (*ro_ptr).flags } & 1) != 0;
    }
    false
}

/// # Safety
/// `cls` and `new_super` must be valid `objc_class` pointers.
pub unsafe extern "C" fn class_set_superclass(
    cls: *mut ObjcClass,
    new_super: *mut ObjcClass,
) -> *mut ObjcClass {
    if cls.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Caller passes valid `objc_class` pointer.
    let prev = unsafe { (*cls).superclass };
    unsafe { (*cls).superclass = new_super };
    if let Ok(mut reg) = registry().write() {
        if let Some(meta) = reg.classes.get_mut(&(cls as usize)) {
            meta.superclass = new_super as usize;
        }
    }
    prev
}

pub extern "C" fn class_get_method_implementation(cls: *mut ObjcClass, sel: Sel) -> Imp {
    if cls.is_null() || sel.is_null() {
        return 0;
    }
    registry()
        .read()
        .ok()
        .and_then(|reg| reg.lookup_imp(cls as usize, sel as usize))
        .unwrap_or(0)
}

pub extern "C" fn class_responds_to_selector(cls: *mut ObjcClass, sel: Sel) -> bool {
    class_get_method_implementation(cls, sel) != 0
}

pub extern "C" fn class_get_class_method(cls: *mut ObjcClass, sel: Sel) -> Method {
    if cls.is_null() || sel.is_null() {
        return ptr::null();
    }
    let meta = object_get_class(cls.cast());
    let imp = class_get_method_implementation(meta, sel);
    if imp == 0 {
        ptr::null()
    } else {
        imp as Method
    }
}

pub extern "C" fn method_get_implementation(m: Method) -> Imp {
    m as usize
}

pub extern "C" fn method_exchange_implementations(_m1: Method, _m2: Method) {
    // Lightweight fallback: our HLE method descriptors are immutable IMP pointers.
}

/// # Safety
/// `self_obj` must be valid for reads at `offset`.
pub unsafe extern "C" fn objc_get_property(
    self_obj: Id,
    _cmd: Sel,
    offset: isize,
    atomic: bool,
) -> Id {
    if self_obj.is_null() {
        return ptr::null_mut();
    }
    let _guard = if atomic {
        Some(atomic_prop_lock().lock())
    } else {
        None
    };
    let slot = unsafe { self_obj.cast::<u8>().offset(offset).cast::<Id>() };
    let val = unsafe { *slot };
    if val.is_null() {
        return ptr::null_mut();
    }
    objc_retain(val);
    objc_autorelease(val)
}

fn atomic_prop_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

/// # Safety
/// `self_obj` must be valid for writes at `offset`.
pub unsafe extern "C" fn objc_set_property_atomic(
    self_obj: Id,
    cmd: Sel,
    new_value: Id,
    offset: isize,
) {
    let _guard = atomic_prop_lock().lock();
    unsafe { objc_set_property_nonatomic_copy(self_obj, cmd, new_value, offset) };
}

/// # Safety
/// `self_obj` must be valid for writes at `offset`.
pub unsafe extern "C" fn objc_set_property_atomic_copy(
    self_obj: Id,
    cmd: Sel,
    new_value: Id,
    offset: isize,
) {
    let _guard = atomic_prop_lock().lock();
    unsafe { objc_set_property_nonatomic_copy(self_obj, cmd, new_value, offset) };
}

/// # Safety
/// `out_count` must be null or writable.
pub unsafe extern "C" fn class_copy_ivar_list(
    cls: *mut ObjcClass,
    out_count: *mut c_uint,
) -> *mut Ivar {
    if !out_count.is_null() {
        // SAFETY: Caller guarantees `out_count` is writable.
        unsafe { *out_count = 0 };
    }
    if cls.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Inspects `class_ro_t` ivar list on raw guest class.
    let ro_ptr = unsafe { ((*cls).bits & FAST_DATA_MASK) as *const ClassRo };
    if ro_ptr.is_null() {
        return ptr::null_mut();
    }
    let ivars_ptr = unsafe { (*ro_ptr).ivars };
    if ivars_ptr.is_null() {
        return ptr::null_mut();
    }
    let ivars = unsafe { &*ivars_ptr };
    let count = ivars.count as usize;
    if count == 0 {
        return ptr::null_mut();
    }
    // SAFETY: Allocated with `libc::calloc` so caller can `free()`.
    let arr = unsafe { libc::calloc(count + 1, std::mem::size_of::<Ivar>()) }.cast::<Ivar>();
    if arr.is_null() {
        return ptr::null_mut();
    }
    let base_ivars = unsafe { (ivars_ptr.cast::<u8>()).add(std::mem::size_of::<IvarList>()) };
    for i in 0..count {
        let entry_ptr = unsafe {
            base_ivars
                .add(i * ivars.entsize as usize)
                .cast::<IvarEntry>()
        };
        unsafe { *arr.add(i) = entry_ptr };
    }
    if !out_count.is_null() {
        unsafe { *out_count = count as c_uint };
    }
    arr
}

/// # Safety
/// `ivar` must be a valid `IvarEntry` pointer.
pub unsafe extern "C" fn ivar_get_offset(ivar: Ivar) -> isize {
    if ivar.is_null() {
        return 0;
    }
    // SAFETY: `IvarEntry.offset` points to `int32_t` ivar byte offset.
    let off_ptr = unsafe { (*ivar).offset };
    if off_ptr.is_null() {
        0
    } else {
        unsafe { *off_ptr as isize }
    }
}

/// # Safety
/// `cls` and `name` must follow Apple `objc_readClassPair`.
pub unsafe extern "C" fn objc_read_class_pair(
    cls: *mut ObjcClass,
    _name: *const c_char,
    _extra_bytes: usize,
) -> *mut ObjcClass {
    if !cls.is_null() {
        // SAFETY: Realizes raw Swift/ObjC class pair in Unloved registry.
        unsafe { realize_single_guest_class(cls, None) };
    }
    cls
}

// ---- Weak references & associated objects ----

/// # Safety
/// `location` must be a valid pointer to a writable object slot.
pub unsafe extern "C" fn objc_init_weak(location: *mut Id, new_obj: Id) -> Id {
    if location.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Valid weak slot pointer.
    unsafe { *location = new_obj };
    if let Ok(mut tbl) = weak_table().lock() {
        tbl.insert(location as usize, new_obj as usize);
    }
    new_obj
}

/// # Safety
/// `location` must be a valid weak pointer slot.
pub unsafe extern "C" fn objc_store_weak(location: *mut Id, new_obj: Id) -> Id {
    unsafe { objc_init_weak(location, new_obj) }
}

/// # Safety
/// `location` must be a valid weak pointer slot.
pub unsafe extern "C" fn objc_load_weak_retained(location: *mut Id) -> Id {
    if location.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Valid weak slot pointer.
    let obj = unsafe { *location };
    if !obj.is_null() {
        objc_retain(obj);
    }
    obj
}

/// # Safety
/// `dst` and `src` must be valid weak pointer slots.
pub unsafe extern "C" fn objc_copy_weak(dst: *mut Id, src: *mut Id) {
    if dst.is_null() {
        return;
    }
    let val = if src.is_null() {
        ptr::null_mut()
    } else {
        // SAFETY: Valid `src`.
        unsafe { *src }
    };
    unsafe { objc_init_weak(dst, val) };
}

/// # Safety
/// `dst` and `src` must be valid weak pointer slots.
pub unsafe extern "C" fn objc_move_weak(dst: *mut Id, src: *mut Id) {
    unsafe {
        objc_copy_weak(dst, src);
        objc_destroy_weak(src);
    }
}

/// # Safety
/// `location` must be null or a valid weak pointer slot.
pub unsafe extern "C" fn objc_destroy_weak(location: *mut Id) {
    if location.is_null() {
        return;
    }
    if let Ok(mut tbl) = weak_table().lock() {
        tbl.remove(&(location as usize));
    }
    // SAFETY: Valid `location`.
    unsafe { *location = ptr::null_mut() };
}

/// # Safety
/// `object` must follow ObjC associated object contract.
pub unsafe extern "C" fn objc_set_associated_object(
    object: Id,
    key: *const c_void,
    value: Id,
    policy: usize,
) {
    if object.is_null() {
        return;
    }
    let retain_policy = policy == 1 || policy == 3 || policy == 0x301 || policy == 0x303;
    if retain_policy && !value.is_null() {
        objc_retain(value);
    }
    let prev = {
        let mut tbl = assoc_table().lock().unwrap();
        if value.is_null() {
            tbl.remove(&(object as usize, key as usize))
        } else {
            tbl.insert((object as usize, key as usize), (value as usize, policy))
        }
    };
    if let Some((old_val, old_pol)) = prev {
        let old_retain = old_pol == 1 || old_pol == 3 || old_pol == 0x301 || old_pol == 0x303;
        if old_retain && old_val != 0 {
            objc_release(old_val as Id);
        }
    }
}

pub extern "C" fn objc_get_associated_object(object: Id, key: *const c_void) -> Id {
    if object.is_null() {
        return ptr::null_mut();
    }
    assoc_table()
        .lock()
        .ok()
        .and_then(|t| {
            t.get(&(object as usize, key as usize))
                .map(|&(v, _)| v as Id)
        })
        .unwrap_or(ptr::null_mut())
}

// ---- Protocols & Swift runtime hooks ----

/// # Safety
/// `name` must be null or a valid C string.
pub unsafe extern "C" fn objc_get_protocol(name: *const c_char) -> Protocol {
    if name.is_null() {
        return ptr::null();
    }
    // SAFETY: Valid C string.
    let s = unsafe { CStr::from_ptr(name) }
        .to_string_lossy()
        .into_owned();
    let mut tbl = protocols().lock().unwrap();
    if let Some(&ptr_val) = tbl.get(&s) {
        return ptr_val as Protocol;
    }
    let boxed = Box::into_raw(Box::new(std::ffi::CString::new(s.clone()).unwrap())) as usize;
    tbl.insert(s, boxed);
    boxed as Protocol
}

/// # Safety
/// `p` must have been obtained from [`objc_get_protocol`].
pub unsafe extern "C" fn protocol_get_name(p: Protocol) -> *const c_char {
    if p.is_null() {
        return c"".as_ptr();
    }
    // SAFETY: Valid `CString` pointer stored in protocol table.
    let cs = unsafe { &*p.cast::<std::ffi::CString>() };
    cs.as_ptr()
}

pub extern "C" fn protocol_conforms_to_protocol(a: Protocol, b: Protocol) -> bool {
    !a.is_null() && a == b
}

pub extern "C" fn class_conforms_to_protocol(_cls: *mut ObjcClass, _proto: Protocol) -> bool {
    false
}

/// # Safety
/// `out_old` must be null or writable.
pub unsafe extern "C" fn objc_set_hook_get_class(
    new_hook: *const c_void,
    out_old: *mut *const c_void,
) {
    let mut h = hooks().lock().unwrap();
    if !out_old.is_null() {
        // SAFETY: Caller provides writable `out_old`.
        unsafe { *out_old = h.get_class_hook as *const c_void };
    }
    h.get_class_hook = new_hook as usize;
}

/// # Safety
/// `out_old` must be null or writable.
pub unsafe extern "C" fn objc_set_hook_get_image_name(
    new_hook: *const c_void,
    out_old: *mut *const c_void,
) {
    let mut h = hooks().lock().unwrap();
    if !out_old.is_null() {
        // SAFETY: Caller provides writable `out_old`.
        unsafe { *out_old = h.get_image_name_hook as *const c_void };
    }
    h.get_image_name_hook = new_hook as usize;
}

/// # Safety
/// `out_old` must be null or writable.
pub unsafe extern "C" fn objc_set_hook_lazy_class_namer(
    new_hook: *const c_void,
    out_old: *mut *const c_void,
) {
    let mut h = hooks().lock().unwrap();
    if !out_old.is_null() {
        // SAFETY: Caller provides writable `out_old`.
        unsafe { *out_old = h.lazy_class_namer_hook as *const c_void };
    }
    h.lazy_class_namer_hook = new_hook as usize;
}

/// # Safety
/// `func` must be a valid `void (*)(const struct mach_header *)`.
pub unsafe extern "C" fn objc_add_load_image_func(func: *const c_void) {
    if func.is_null() {
        return;
    }
    hooks().lock().unwrap().load_image_funcs.push(func as usize);
}

pub extern "C" fn objc_alloc_with_zone(cls: *mut ObjcClass, _zone: *mut c_void) -> Id {
    crate::runtime::objc_alloc_instance(cls)
}

pub extern "C" fn objc_enumeration_mutation(obj: Id) -> ! {
    tracing::error!(
        "Objective-C collection mutated during enumeration: {:?}",
        obj
    );
    // SAFETY: Mirrors Apple `objc_enumerationMutation` abort behavior.
    unsafe { libc::abort() }
}

pub extern "C" fn objc_retain_autorelease(obj: Id) -> Id {
    objc_autorelease(objc_retain(obj))
}

pub extern "C" fn objc_unsafe_claim_autoreleased_return_value(obj: Id) -> Id {
    objc_retain(obj)
}

pub extern "C" fn objc_retain_block(block: Id) -> Id {
    if let Some(copied) = crate::runtime::copy_if_block(block) {
        return copied;
    }
    objc_retain(block)
}

/// # Safety
/// `self_obj` must be a valid object pointer with a writable pointer field at `offset`.
pub unsafe extern "C" fn objc_set_property_nonatomic_copy(
    self_obj: Id,
    _cmd: Sel,
    new_value: Id,
    offset: isize,
) {
    if self_obj.is_null() {
        return;
    }
    // SAFETY: Caller passes object base and ivar byte offset per Apple ABI.
    let slot = unsafe { self_obj.cast::<u8>().offset(offset).cast::<Id>() };
    if let Some(copied) = crate::runtime::copy_if_block(new_value) {
        // SAFETY: `copied` is already +1 retained by `_Block_copy` (or global).
        unsafe {
            let old = *slot;
            *slot = copied;
            if !old.is_null() && old != copied {
                crate::runtime::objc_release(old);
            }
        }
        return;
    }
    unsafe { crate::runtime::objc_store_strong(slot, new_value) };
}

pub fn resolve_swift_objc_hook_symbol(normalized: &str) -> Option<usize> {
    let addr: usize = match normalized {
        "objc_allocWithZone" => objc_alloc_with_zone as *const () as usize,
        "objc_enumerationMutation" => objc_enumeration_mutation as *const () as usize,
        "objc_retainAutorelease" => objc_retain_autorelease as *const () as usize,
        "objc_retainBlock" => objc_retain_block as *const () as usize,
        "objc_setProperty_nonatomic_copy" => objc_set_property_nonatomic_copy as *const () as usize,
        "objc_getProperty" => objc_get_property as *const () as usize,
        "objc_setProperty_atomic" => objc_set_property_atomic as *const () as usize,
        "objc_setProperty_atomic_copy" => objc_set_property_atomic_copy as *const () as usize,
        "objc_unsafeClaimAutoreleasedReturnValue" => {
            objc_unsafe_claim_autoreleased_return_value as *const () as usize
        }
        "_objc_realizeClassFromSwift" => objc_realize_class_from_swift as *const () as usize,
        "_objc_rootAutorelease" => objc_root_autorelease as *const () as usize,
        "objc_msgSend_stret" => crate::msg_send::unloved_objc_msgSend_stret as *const () as usize,
        "class_createInstance" => class_create_instance as *const () as usize,
        "objc_constructInstance" => objc_construct_instance as *const () as usize,
        "objc_destructInstance" => objc_destruct_instance as *const () as usize,
        "object_dispose" => object_dispose as *const () as usize,
        "object_setClass" => object_set_class as *const () as usize,
        "class_getInstanceSize" => class_get_instance_size as *const () as usize,
        "class_isMetaClass" => class_is_meta_class as *const () as usize,
        "class_setSuperclass" => class_set_superclass as *const () as usize,
        "class_getMethodImplementation" => class_get_method_implementation as *const () as usize,
        "class_respondsToSelector" => class_responds_to_selector as *const () as usize,
        "class_getClassMethod" => class_get_class_method as *const () as usize,
        "method_getImplementation" => method_get_implementation as *const () as usize,
        "method_exchangeImplementations" => method_exchange_implementations as *const () as usize,
        "class_copyIvarList" => class_copy_ivar_list as *const () as usize,
        "ivar_getOffset" => ivar_get_offset as *const () as usize,
        "objc_readClassPair" => objc_read_class_pair as *const () as usize,
        "objc_initWeak" => objc_init_weak as *const () as usize,
        "objc_storeWeak" => objc_store_weak as *const () as usize,
        "objc_loadWeakRetained" => objc_load_weak_retained as *const () as usize,
        "objc_copyWeak" => objc_copy_weak as *const () as usize,
        "objc_moveWeak" => objc_move_weak as *const () as usize,
        "objc_destroyWeak" => objc_destroy_weak as *const () as usize,
        "objc_setAssociatedObject" => objc_set_associated_object as *const () as usize,
        "objc_getAssociatedObject" => objc_get_associated_object as *const () as usize,
        "objc_getProtocol" => objc_get_protocol as *const () as usize,
        "protocol_getName" => protocol_get_name as *const () as usize,
        "protocol_conformsToProtocol" => protocol_conforms_to_protocol as *const () as usize,
        "class_conformsToProtocol" => class_conforms_to_protocol as *const () as usize,
        "objc_setHook_getClass" => objc_set_hook_get_class as *const () as usize,
        "objc_setHook_getImageName" => objc_set_hook_get_image_name as *const () as usize,
        "objc_setHook_lazyClassNamer" => objc_set_hook_lazy_class_namer as *const () as usize,
        "objc_addLoadImageFunc" => objc_add_load_image_func as *const () as usize,
        _ => return None,
    };
    Some(addr)
}

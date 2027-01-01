//! CoreFoundation framework compatibility subsystem for Unloved.
//!
//! Provides toll-free-bridged `CFType`, `CFString` (including Apple's
//! `__CFConstantStringClassReference` `@"..."` literal layout), `CFArray`,
//! `CFDictionary`, `CFData`, `CFNumber`, `CFBoolean`, `CFURL`, `CFBundle`,
//! and `CFRunLoop`.

#![allow(clippy::not_unsafe_ptr_arg_deref)]

pub mod runloop;

use std::collections::{HashMap, HashSet};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::PathBuf;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock, RwLock};

use thiserror::Error;
use unloved_darwin::dispatch::drain_main_dispatch_queue;
use unloved_objc::{register_native_class, ObjcClass};

/// Errors produced by CoreFoundation compatibility APIs.
#[derive(Debug, Error)]
pub enum CoreFoundationError {
    #[error("CoreFoundation API is not yet implemented: {0}")]
    NotImplemented(&'static str),
}

pub type CFTypeRef = *const c_void;
pub type CFAllocatorRef = *const c_void;
pub type CFStringRef = *const c_void;
pub type CFMutableStringRef = *mut c_void;
pub type CFArrayRef = *const c_void;
pub type CFMutableArrayRef = *mut c_void;
pub type CFDictionaryRef = *const c_void;
pub type CFMutableDictionaryRef = *mut c_void;
pub type CFDataRef = *const c_void;
pub type CFNumberRef = *const c_void;
pub type CFBooleanRef = *const c_void;
pub type CFURLRef = *const c_void;
pub type CFBundleRef = *const c_void;
pub type CFRunLoopRef = *mut c_void;
pub type CFIndex = isize;
pub type CFTypeID = usize;
pub type CFStringEncoding = u32;

pub const K_CF_STRING_ENCODING_UTF8: CFStringEncoding = 0x0800_0100;
pub const K_CF_STRING_ENCODING_ASCII: CFStringEncoding = 0x0600;

pub const CF_TYPE_STRING: CFTypeID = 7;
pub const CF_TYPE_ARRAY: CFTypeID = 19;
pub const CF_TYPE_DICTIONARY: CFTypeID = 18;
pub const CF_TYPE_DATA: CFTypeID = 20;
pub const CF_TYPE_NUMBER: CFTypeID = 22;
pub const CF_TYPE_BOOLEAN: CFTypeID = 21;
pub const CF_TYPE_URL: CFTypeID = 29;
pub const CF_TYPE_DATE: CFTypeID = 30;
pub const CF_TYPE_SET: CFTypeID = 31;
pub const CF_TYPE_ERROR: CFTypeID = 32;
pub const CF_TYPE_ATTRIBUTED_STRING: CFTypeID = 33;
pub const CF_TYPE_BUNDLE: CFTypeID = 35;
pub const CF_TYPE_NULL: CFTypeID = 16;
pub const CF_TYPE_RUNLOOP: CFTypeID = 42;
pub const CF_TYPE_RUNLOOP_SOURCE: CFTypeID = 43;
pub const CF_TYPE_RUNLOOP_TIMER: CFTypeID = 44;

/// Layout of Apple's `__DATA,__cfstring` constant string literal (`@"..."`).
#[repr(C)]
pub struct CFConstantString {
    pub isa: *mut ObjcClass,
    pub flags: usize,
    pub data: *const c_char,
    pub length: usize,
}

/// Global `___CFConstantStringClassReference` symbol referenced by Apple `__DATA,__cfstring`.
#[unsafe(no_mangle)]
pub static mut CF_CONSTANT_STRING_CLASS_REF: ObjcClass = ObjcClass {
    isa: ptr::null_mut(),
    superclass: ptr::null_mut(),
    cache_buckets: ptr::null_mut(),
    cache_mask: 0,
    cache_occupied: 0,
    bits: 0,
};

pub static K_CF_ALLOCATOR_DEFAULT: usize = 0;
#[unsafe(no_mangle)]
pub static K_CF_ALLOCATOR_NULL: usize = 1;
#[unsafe(no_mangle)]
pub static K_CF_ABSOLUTE_TIME_INTERVAL_SINCE_1970: f64 = 978_307_200.0;
#[unsafe(no_mangle)]
pub static K_CF_TYPE_ARRAY_CALLBACKS: [usize; 5] = [0; 5];
#[unsafe(no_mangle)]
pub static K_CF_TYPE_DICTIONARY_KEY_CALLBACKS: [usize; 6] = [0; 6];
#[unsafe(no_mangle)]
pub static K_CF_TYPE_DICTIONARY_VALUE_CALLBACKS: [usize; 5] = [0; 5];
#[unsafe(no_mangle)]
pub static K_CF_TYPE_SET_CALLBACKS: [usize; 5] = [0; 5];
static K_CF_NULL_OBJ: OnceLock<usize> = OnceLock::new();

extern "C" fn nsnull_null(_cls: unloved_objc::Id, _cmd: unloved_objc::Sel) -> unloved_objc::Id {
    cf_null_singleton() as unloved_objc::Id
}

pub fn cf_null_singleton() -> usize {
    *K_CF_NULL_OBJ.get_or_init(|| {
        let null_cls = unloved_objc::register_native_class(
            "NSNull",
            Some("NSObject"),
            64,
            &[],
            &[("null", nsnull_null as *const () as usize)],
        ) as usize;
        alloc_cf(null_cls, CF_TYPE_NULL, CfPayload::Boolean(false)) as usize
    })
}

/// Internal representation of a heap-allocated CoreFoundation / Foundation object.
#[repr(C)]
pub struct CfBox {
    pub isa: *mut ObjcClass,
    pub type_id: CFTypeID,
    pub refcount: AtomicUsize,
    pub payload: CfPayload,
}

#[derive(Debug, Clone)]
pub enum CfPayload {
    String(String),
    Array(Vec<usize>),
    Dictionary(HashMap<String, usize>),
    Data(Vec<u8>),
    NumberI64(i64),
    NumberF64(f64),
    Boolean(bool),
    Url(String),
    Bundle(PathBuf),
    Date(f64),
    Set(Vec<usize>),
    Error { domain: String, code: isize },
    AttributedString(String),
    RunLoop,
    RunLoopItem { valid: bool },
}

fn cf_classes() -> &'static CfClassTable {
    static TABLE: OnceLock<CfClassTable> = OnceLock::new();
    TABLE.get_or_init(|| CfClassTable {
        string_cls: register_native_class("__NSCFString", Some("NSObject"), 64, &[], &[]) as usize,
        array_cls: register_native_class("__NSCFArray", Some("NSObject"), 64, &[], &[]) as usize,
        dict_cls: register_native_class("__NSCFDictionary", Some("NSObject"), 64, &[], &[])
            as usize,
        data_cls: register_native_class("__NSCFData", Some("NSObject"), 64, &[], &[]) as usize,
        number_cls: register_native_class("__NSCFNumber", Some("NSObject"), 64, &[], &[]) as usize,
        bool_cls: register_native_class("__NSCFBoolean", Some("NSObject"), 64, &[], &[]) as usize,
        url_cls: register_native_class("NSURL", Some("NSObject"), 64, &[], &[]) as usize,
        date_cls: register_native_class("NSDate", Some("NSObject"), 64, &[], &[]) as usize,
        set_cls: register_native_class("__NSCFSet", Some("NSObject"), 64, &[], &[]) as usize,
        error_cls: register_native_class("NSError", Some("NSObject"), 64, &[], &[]) as usize,
        bundle_cls: register_native_class("NSBundle", Some("NSObject"), 64, &[], &[]) as usize,
    })
}

struct CfClassTable {
    string_cls: usize,
    array_cls: usize,
    dict_cls: usize,
    data_cls: usize,
    number_cls: usize,
    bool_cls: usize,
    url_cls: usize,
    date_cls: usize,
    set_cls: usize,
    error_cls: usize,
    bundle_cls: usize,
}

fn cf_box_registry() -> &'static RwLock<HashSet<usize>> {
    static REG: OnceLock<RwLock<HashSet<usize>>> = OnceLock::new();
    REG.get_or_init(|| RwLock::new(HashSet::new()))
}

#[inline]
pub fn is_cf_object(cf: CFTypeRef) -> bool {
    is_constant_cfstring(cf) || is_cf_box(cf)
}

#[inline]
fn is_cf_box(cf: CFTypeRef) -> bool {
    if cf.is_null() {
        return false;
    }
    cf_box_registry()
        .read()
        .map(|s| s.contains(&(cf as usize)))
        .unwrap_or(false)
}

fn alloc_cf(isa: usize, type_id: CFTypeID, payload: CfPayload) -> CFTypeRef {
    let ptr = Box::into_raw(Box::new(CfBox {
        isa: isa as *mut ObjcClass,
        type_id,
        refcount: AtomicUsize::new(1),
        payload,
    }))
    .cast();
    if let Ok(mut reg) = cf_box_registry().write() {
        reg.insert(ptr as usize);
    }
    ptr
}

/// Checks if `obj` is an Apple `__DATA,__cfstring` literal (`isa == &CF_CONSTANT_STRING_CLASS_REF`).
#[inline]
fn is_constant_cfstring(obj: CFTypeRef) -> bool {
    let addr = obj as usize;
    if !(0x0000_4000_0000_0000..0x0000_8000_0000_0000).contains(&addr) || (addr & 7) != 0 {
        return false;
    }
    if runloop::is_runloop_handle(obj) {
        return false;
    }
    // SAFETY: Caller passes valid CF object pointer; first word is `isa`.
    let isa = unsafe { *(obj.cast::<usize>()) };
    let const_ref = (&raw const CF_CONSTANT_STRING_CLASS_REF) as usize;
    isa == const_ref
}

/// Extracts a Rust `String` from any `CFStringRef` (`__NSCFString` or `__CFConstantString`).
#[must_use]
pub fn cfstring_to_rust(cf: CFStringRef) -> Option<String> {
    if cf.is_null() {
        return None;
    }
    if is_constant_cfstring(cf) {
        // SAFETY: Valid `CFConstantString` emitted by clang in `__DATA,__cfstring`.
        let cs = unsafe { &*cf.cast::<CFConstantString>() };
        if cs.data.is_null() {
            return Some(String::new());
        }
        let is_utf16 = (cs.flags & 0x10) != 0;
        if is_utf16 {
            // SAFETY: `cs.data` points to `cs.length` UTF-16 code units.
            let units = unsafe { std::slice::from_raw_parts(cs.data.cast::<u16>(), cs.length) };
            return Some(String::from_utf16_lossy(units));
        }
        // SAFETY: `cs.data` points to `cs.length` UTF-8/ASCII bytes.
        let bytes = unsafe { std::slice::from_raw_parts(cs.data.cast::<u8>(), cs.length) };
        return Some(String::from_utf8_lossy(bytes).into_owned());
    }
    if !is_cf_box(cf) {
        return None;
    }
    // SAFETY: Non-constant CF object registered in `cf_box_registry`.
    let boxed = unsafe { &*cf.cast::<CfBox>() };
    match &boxed.payload {
        CfPayload::String(s) => Some(s.clone()),
        _ => None,
    }
}

/// Allocates a new `CFStringRef` (`__NSCFString`) from a Rust `&str`.
#[must_use]
pub fn cfstring_from_str(s: &str) -> CFStringRef {
    alloc_cf(
        cf_classes().string_cls,
        CF_TYPE_STRING,
        CfPayload::String(s.to_string()),
    )
}

/// Exposes a mutable reference to `CfBox` payload if `cf` is heap-allocated.
///
/// # Safety
/// `cf` must be a valid heap-allocated `CfBox`.
pub unsafe fn cf_payload_ref<'a>(cf: CFTypeRef) -> Option<&'a CfPayload> {
    if cf.is_null() || is_constant_cfstring(cf) || !is_cf_box(cf) {
        return None;
    }
    // SAFETY: Caller guarantees `cf` is a live `CfBox`.
    Some(unsafe { &(*cf.cast::<CfBox>()).payload })
}

/// Exposes an exclusive mutable reference to `CfBox` payload if `cf` is heap-allocated.
///
/// # Safety
/// `cf` must be a valid heap-allocated mutable `CfBox` with no aliasing references.
pub unsafe fn cf_payload_mut<'a>(cf: *mut c_void) -> Option<&'a mut CfPayload> {
    if cf.is_null() || is_constant_cfstring(cf.cast_const()) || !is_cf_box(cf.cast_const()) {
        return None;
    }
    // SAFETY: Caller guarantees `cf` is a valid exclusive `CfBox` pointer.
    Some(unsafe { &mut (*cf.cast::<CfBox>()).payload })
}

// ---- CFType ----

pub extern "C" fn cf_retain(cf: CFTypeRef) -> CFTypeRef {
    if cf.is_null() || is_constant_cfstring(cf) || runloop::is_runloop_handle(cf) {
        return cf;
    }
    if !is_cf_box(cf) {
        unloved_objc::objc_retain(cf.cast_mut().cast());
        return cf;
    }
    // SAFETY: Valid `CfBox`.
    unsafe {
        (*cf.cast::<CfBox>())
            .refcount
            .fetch_add(1, Ordering::Relaxed)
    };
    cf
}

pub extern "C" fn cf_release(cf: CFTypeRef) {
    if cf.is_null() || is_constant_cfstring(cf) || runloop::is_runloop_handle(cf) {
        return;
    }
    if !is_cf_box(cf) {
        unloved_objc::objc_release(cf.cast_mut().cast());
        return;
    }
    // SAFETY: Valid `CfBox`.
    let prev = unsafe {
        (*cf.cast::<CfBox>())
            .refcount
            .fetch_sub(1, Ordering::AcqRel)
    };
    if prev <= 1 {
        if let Ok(mut reg) = cf_box_registry().write() {
            reg.remove(&(cf as usize));
        }
        // SAFETY: Last reference dropped; free `CfBox`.
        unsafe { drop(Box::from_raw(cf.cast::<CfBox>().cast_mut())) };
    }
}

pub extern "C" fn cf_get_type_id(cf: CFTypeRef) -> CFTypeID {
    if cf.is_null() {
        return 0;
    }
    if is_constant_cfstring(cf) {
        return CF_TYPE_STRING;
    }
    if runloop::is_runloop_handle(cf) {
        return runloop::runloop_handle_type_id(cf);
    }
    if !is_cf_box(cf) {
        return 0;
    }
    // SAFETY: Valid `CfBox`.
    unsafe { (*cf.cast::<CfBox>()).type_id }
}

pub extern "C" fn cf_equal(cf1: CFTypeRef, cf2: CFTypeRef) -> u8 {
    if cf1 == cf2 {
        return 1;
    }
    if let (Some(s1), Some(s2)) = (cfstring_to_rust(cf1), cfstring_to_rust(cf2)) {
        return u8::from(s1 == s2);
    }
    0
}

pub extern "C" fn cf_hash(cf: CFTypeRef) -> usize {
    if let Some(s) = cfstring_to_rust(cf) {
        let mut h: usize = 5381;
        for b in s.bytes() {
            h = h.wrapping_mul(33).wrapping_add(usize::from(b));
        }
        return h;
    }
    cf as usize
}

// ---- CFString ----

/// # Safety
/// `c_str` must be a valid NUL-terminated string.
pub unsafe extern "C" fn cf_string_create_with_c_string(
    _alloc: CFAllocatorRef,
    c_str: *const c_char,
    _encoding: CFStringEncoding,
) -> CFStringRef {
    if c_str.is_null() {
        return ptr::null();
    }
    // SAFETY: Caller passes valid C string.
    let s = unsafe { CStr::from_ptr(c_str) }.to_string_lossy();
    cfstring_from_str(&s)
}

pub extern "C" fn cf_string_get_length(the_string: CFStringRef) -> CFIndex {
    cfstring_to_rust(the_string)
        .map(|s| s.encode_utf16().count() as CFIndex)
        .unwrap_or(0)
}

/// # Safety
/// `buffer` must be writable for `buffer_size` bytes.
pub unsafe extern "C" fn cf_string_get_c_string(
    the_string: CFStringRef,
    buffer: *mut c_char,
    buffer_size: CFIndex,
    _encoding: CFStringEncoding,
) -> u8 {
    if buffer.is_null() || buffer_size <= 0 {
        return 0;
    }
    let Some(s) = cfstring_to_rust(the_string) else {
        return 0;
    };
    let Ok(cstr) = CString::new(s) else {
        return 0;
    };
    let bytes = cstr.as_bytes_with_nul();
    if bytes.len() > buffer_size as usize {
        return 0;
    }
    // SAFETY: `buffer` has at least `bytes.len()` writable bytes.
    unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), buffer.cast(), bytes.len()) };
    1
}

pub extern "C" fn cf_string_get_c_string_ptr(
    the_string: CFStringRef,
    _encoding: CFStringEncoding,
) -> *const c_char {
    if is_constant_cfstring(the_string) {
        // SAFETY: Valid `CFConstantString`.
        let cs = unsafe { &*the_string.cast::<CFConstantString>() };
        if (cs.flags & 0x10) == 0 {
            return cs.data;
        }
    }
    ptr::null()
}

// ---- CFBoolean & CFNumber ----

pub fn bool_singleton(val: bool) -> CFBooleanRef {
    static TRUE_OBJ: OnceLock<usize> = OnceLock::new();
    static FALSE_OBJ: OnceLock<usize> = OnceLock::new();
    let cell = if val { &TRUE_OBJ } else { &FALSE_OBJ };
    *cell.get_or_init(|| {
        alloc_cf(
            cf_classes().bool_cls,
            CF_TYPE_BOOLEAN,
            CfPayload::Boolean(val),
        ) as usize
    }) as CFBooleanRef
}

pub extern "C" fn cf_boolean_get_value(boolean: CFBooleanRef) -> u8 {
    if boolean.is_null() || is_constant_cfstring(boolean) {
        return 0;
    }
    match unsafe { cf_payload_ref(boolean) } {
        Some(CfPayload::Boolean(b)) => u8::from(*b),
        _ => 0,
    }
}

/// # Safety
/// `value_ptr` must point to a numeric value matching `the_type`.
pub unsafe extern "C" fn cf_number_create(
    _alloc: CFAllocatorRef,
    the_type: c_int,
    value_ptr: *const c_void,
) -> CFNumberRef {
    if value_ptr.is_null() {
        return ptr::null();
    }
    // Darwin CFNumberType: SInt8=1, SInt16=2, SInt32=3, SInt64=4, Float32=5, Float64=6,
    // Char=7, Short=8, Int=9 (32-bit!), Long=10, LongLong=11, Float=12, Double=13,
    // CFIndex=14, NSInteger=15, CGFloat=16.
    let payload = unsafe {
        match the_type {
            1 | 7 => CfPayload::NumberI64(i64::from(value_ptr.cast::<i8>().read_unaligned())),
            2 | 8 => CfPayload::NumberI64(i64::from(value_ptr.cast::<i16>().read_unaligned())),
            3 | 9 => CfPayload::NumberI64(i64::from(value_ptr.cast::<i32>().read_unaligned())),
            4 | 10 | 11 | 14 | 15 => CfPayload::NumberI64(value_ptr.cast::<i64>().read_unaligned()),
            5 | 12 => CfPayload::NumberF64(f64::from(value_ptr.cast::<f32>().read_unaligned())),
            6 | 13 | 16 => CfPayload::NumberF64(value_ptr.cast::<f64>().read_unaligned()),
            _ => CfPayload::NumberI64(value_ptr.cast::<i64>().read_unaligned()),
        }
    };
    alloc_cf(cf_classes().number_cls, CF_TYPE_NUMBER, payload)
}

/// # Safety
/// `value_ptr` must be writable for the requested numeric type.
pub unsafe extern "C" fn cf_number_get_value(
    number: CFNumberRef,
    the_type: c_int,
    value_ptr: *mut c_void,
) -> u8 {
    if number.is_null() || value_ptr.is_null() {
        return 0;
    }
    let Some(payload) = (unsafe { cf_payload_ref(number) }) else {
        return 0;
    };
    let (ival, fval) = match *payload {
        CfPayload::NumberI64(v) => (v, v as f64),
        CfPayload::NumberF64(v) => (v as i64, v),
        CfPayload::Boolean(b) => (i64::from(b), f64::from(u8::from(b))),
        _ => return 0,
    };
    unsafe {
        match the_type {
            1 | 7 => value_ptr.cast::<i8>().write_unaligned(ival as i8),
            2 | 8 => value_ptr.cast::<i16>().write_unaligned(ival as i16),
            3 | 9 => value_ptr.cast::<i32>().write_unaligned(ival as i32),
            5 | 12 => value_ptr.cast::<f32>().write_unaligned(fval as f32),
            6 | 13 | 16 => value_ptr.cast::<f64>().write_unaligned(fval),
            _ => value_ptr.cast::<i64>().write_unaligned(ival),
        }
    }
    1
}

// ---- CFArray ----

/// # Safety
/// `values` must be readable for `num_values` pointers if `num_values > 0`.
pub unsafe extern "C" fn cf_array_create(
    _alloc: CFAllocatorRef,
    values: *const *const c_void,
    num_values: CFIndex,
    _callbacks: *const c_void,
) -> CFArrayRef {
    let mut vec = Vec::new();
    if num_values > 0 && !values.is_null() {
        // SAFETY: Caller passes `num_values` pointers.
        let slice = unsafe { std::slice::from_raw_parts(values, num_values as usize) };
        for &ptr in slice {
            cf_retain(ptr);
            vec.push(ptr as usize);
        }
    }
    alloc_cf(cf_classes().array_cls, CF_TYPE_ARRAY, CfPayload::Array(vec))
}

pub extern "C" fn cf_array_create_mutable(
    _alloc: CFAllocatorRef,
    capacity: CFIndex,
    _callbacks: *const c_void,
) -> CFMutableArrayRef {
    alloc_cf(
        cf_classes().array_cls,
        CF_TYPE_ARRAY,
        CfPayload::Array(Vec::with_capacity(capacity.max(0) as usize)),
    )
    .cast_mut()
}

pub extern "C" fn cf_array_get_count(array: CFArrayRef) -> CFIndex {
    if array.is_null() {
        return 0;
    }
    // SAFETY: Valid `CfBox`.
    match unsafe { cf_payload_ref(array) } {
        Some(CfPayload::Array(v)) => v.len() as CFIndex,
        _ => 0,
    }
}

pub extern "C" fn cf_array_get_value_at_index(array: CFArrayRef, idx: CFIndex) -> *const c_void {
    if array.is_null() || idx < 0 {
        return ptr::null();
    }
    // SAFETY: Valid `CfBox`.
    match unsafe { cf_payload_ref(array) } {
        Some(CfPayload::Array(v)) => v.get(idx as usize).copied().unwrap_or(0) as *const c_void,
        _ => ptr::null(),
    }
}

pub extern "C" fn cf_array_append_value(array: CFMutableArrayRef, value: *const c_void) {
    if array.is_null() {
        return;
    }
    // SAFETY: Guarded by `is_cf_box` via `cf_payload_mut`.
    if let Some(CfPayload::Array(v)) = unsafe { cf_payload_mut(array) } {
        cf_retain(value);
        v.push(value as usize);
    }
}

// ---- CFDictionary ----

pub extern "C" fn cf_dictionary_create_mutable(
    _alloc: CFAllocatorRef,
    capacity: CFIndex,
    _key_callbacks: *const c_void,
    _value_callbacks: *const c_void,
) -> CFMutableDictionaryRef {
    alloc_cf(
        cf_classes().dict_cls,
        CF_TYPE_DICTIONARY,
        CfPayload::Dictionary(HashMap::with_capacity(capacity.max(0) as usize)),
    )
    .cast_mut()
}

/// Produces a stable lookup key for `CFDictionary` supporting strings, numbers,
/// booleans, URLs, and arbitrary pointer-identity keys (`NSObject`, `NSValue`, `Class`).
fn cf_dict_key_string(key: CFTypeRef) -> Option<String> {
    if key.is_null() {
        return None;
    }
    if let Some(s) = cfstring_to_rust(key) {
        return Some(s);
    }
    if let Some(payload) = unsafe { cf_payload_ref(key) } {
        return match payload {
            CfPayload::NumberI64(v) => Some(format!("__num_i:{v}")),
            CfPayload::NumberF64(v) => Some(format!("__num_f:{}", v.to_bits())),
            CfPayload::Boolean(b) => Some(format!("__bool:{b}")),
            CfPayload::Url(u) => Some(format!("__url:{u}")),
            _ => Some(format!("__ptr:{:#x}", key as usize)),
        };
    }
    Some(format!("__ptr:{:#x}", key as usize))
}

/// # Safety
/// `keys` and `values` must be readable for `num_values` pointers if `num_values > 0`.
pub unsafe extern "C" fn cf_dictionary_create(
    _alloc: CFAllocatorRef,
    keys: *const *const c_void,
    values: *const *const c_void,
    num_values: CFIndex,
    _key_callbacks: *const c_void,
    _value_callbacks: *const c_void,
) -> CFDictionaryRef {
    let mut map = HashMap::new();
    if num_values > 0 && !keys.is_null() && !values.is_null() {
        let ks = unsafe { std::slice::from_raw_parts(keys, num_values as usize) };
        let vs = unsafe { std::slice::from_raw_parts(values, num_values as usize) };
        for i in 0..(num_values as usize) {
            if let Some(kstr) = cf_dict_key_string(ks[i]) {
                cf_retain(vs[i]);
                map.insert(kstr, vs[i] as usize);
            }
        }
    }
    alloc_cf(
        cf_classes().dict_cls,
        CF_TYPE_DICTIONARY,
        CfPayload::Dictionary(map),
    )
}

/// Returns a snapshot of `(key, value_ptr)` pairs stored in a `CFDictionary`.
#[must_use]
pub fn cf_dictionary_entries(dict: CFDictionaryRef) -> Vec<(String, usize)> {
    if dict.is_null() {
        return Vec::new();
    }
    // SAFETY: Guarded by `is_cf_box` inside `cf_payload_ref`.
    match unsafe { cf_payload_ref(dict) } {
        Some(CfPayload::Dictionary(m)) => m.iter().map(|(k, &v)| (k.clone(), v)).collect(),
        _ => Vec::new(),
    }
}

pub extern "C" fn cf_dictionary_get_count(dict: CFDictionaryRef) -> CFIndex {
    if dict.is_null() {
        return 0;
    }
    // SAFETY: Valid `CfBox`.
    match unsafe { cf_payload_ref(dict) } {
        Some(CfPayload::Dictionary(m)) => m.len() as CFIndex,
        _ => 0,
    }
}

pub extern "C" fn cf_dictionary_get_value(dict: CFDictionaryRef, key: CFTypeRef) -> *const c_void {
    if dict.is_null() || key.is_null() {
        return ptr::null();
    }
    let Some(kstr) = cf_dict_key_string(key) else {
        return ptr::null();
    };
    // SAFETY: Valid `CfBox`.
    match unsafe { cf_payload_ref(dict) } {
        Some(CfPayload::Dictionary(m)) => m.get(&kstr).copied().unwrap_or(0) as *const c_void,
        _ => ptr::null(),
    }
}

pub extern "C" fn cf_dictionary_set_value(
    dict: CFMutableDictionaryRef,
    key: CFTypeRef,
    value: CFTypeRef,
) {
    if dict.is_null() || key.is_null() {
        return;
    }
    let Some(kstr) = cf_dict_key_string(key) else {
        return;
    };
    // SAFETY: Guarded by `is_cf_box` via `cf_payload_mut`.
    if let Some(CfPayload::Dictionary(m)) = unsafe { cf_payload_mut(dict) } {
        cf_retain(value);
        let prev = m.insert(kstr, value as usize);
        if let Some(old_val) = prev {
            if old_val != 0 && old_val != value as usize {
                cf_release(old_val as CFTypeRef);
            }
        }
    }
}

pub extern "C" fn cf_dictionary_remove_value(dict: CFMutableDictionaryRef, key: CFTypeRef) {
    if dict.is_null() || key.is_null() {
        return;
    }
    let Some(kstr) = cf_dict_key_string(key) else {
        return;
    };
    // SAFETY: Guarded by `is_cf_box` via `cf_payload_mut`.
    if let Some(CfPayload::Dictionary(m)) = unsafe { cf_payload_mut(dict) } {
        if let Some(old_val) = m.remove(&kstr) {
            if old_val != 0 {
                cf_release(old_val as CFTypeRef);
            }
        }
    }
}

pub extern "C" fn cf_dictionary_remove_all_values(dict: CFMutableDictionaryRef) {
    if dict.is_null() {
        return;
    }
    let old_vals: Vec<usize> = match unsafe { cf_payload_mut(dict) } {
        Some(CfPayload::Dictionary(m)) => m.drain().map(|(_, v)| v).collect(),
        _ => return,
    };
    for v in old_vals {
        if v != 0 {
            cf_release(v as CFTypeRef);
        }
    }
}

// ---- CFData, CFURL, CFBundle, CFRunLoop ----

/// # Safety
/// `bytes` must be readable for `length` bytes if `length > 0`.
pub unsafe extern "C" fn cf_data_create(
    _alloc: CFAllocatorRef,
    bytes: *const u8,
    length: CFIndex,
) -> CFDataRef {
    let vec = if length > 0 && !bytes.is_null() {
        unsafe { std::slice::from_raw_parts(bytes, length as usize) }.to_vec()
    } else {
        Vec::new()
    };
    alloc_cf(cf_classes().data_cls, CF_TYPE_DATA, CfPayload::Data(vec))
}

pub extern "C" fn cf_data_get_length(data: CFDataRef) -> CFIndex {
    match unsafe { cf_payload_ref(data) } {
        Some(CfPayload::Data(v)) => v.len() as CFIndex,
        _ => 0,
    }
}

pub extern "C" fn cf_data_get_byte_ptr(data: CFDataRef) -> *const u8 {
    match unsafe { cf_payload_ref(data) } {
        Some(CfPayload::Data(v)) => v.as_ptr(),
        _ => ptr::null(),
    }
}

pub extern "C" fn cf_url_create_with_file_system_path(
    _alloc: CFAllocatorRef,
    file_path: CFStringRef,
    _path_style: c_int,
    _is_directory: u8,
) -> CFURLRef {
    let path = cfstring_to_rust(file_path).unwrap_or_default();
    alloc_cf(cf_classes().url_cls, CF_TYPE_URL, CfPayload::Url(path))
}

pub extern "C" fn cf_url_copy_file_system_path(url: CFURLRef, _path_style: c_int) -> CFStringRef {
    match unsafe { cf_payload_ref(url) } {
        Some(CfPayload::Url(p)) => cfstring_from_str(p),
        _ => ptr::null(),
    }
}

static MAIN_BUNDLE_PATH: OnceLock<Mutex<PathBuf>> = OnceLock::new();

pub fn set_main_bundle_path(path: impl Into<PathBuf>) {
    let lock = MAIN_BUNDLE_PATH.get_or_init(|| Mutex::new(PathBuf::from(".")));
    if let Ok(mut guard) = lock.lock() {
        *guard = path.into();
    }
}

pub fn main_bundle_path() -> PathBuf {
    MAIN_BUNDLE_PATH
        .get()
        .and_then(|m| m.lock().ok().map(|g| g.clone()))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

pub extern "C" fn cf_bundle_get_main_bundle() -> CFBundleRef {
    static BUNDLE: OnceLock<usize> = OnceLock::new();
    *BUNDLE.get_or_init(|| {
        let p = MAIN_BUNDLE_PATH
            .get()
            .and_then(|m| m.lock().ok().map(|g| g.clone()))
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        alloc_cf(
            cf_classes().bundle_cls,
            CF_TYPE_BUNDLE,
            CfPayload::Bundle(p),
        ) as usize
    }) as CFBundleRef
}

pub extern "C" fn cf_bundle_copy_bundle_url(bundle: CFBundleRef) -> CFURLRef {
    match unsafe { cf_payload_ref(bundle) } {
        Some(CfPayload::Bundle(p)) => alloc_cf(
            cf_classes().url_cls,
            CF_TYPE_URL,
            CfPayload::Url(p.to_string_lossy().into_owned()),
        ),
        _ => ptr::null(),
    }
}

static RUNLOOP_RUNNING: AtomicBool = AtomicBool::new(false);

pub extern "C" fn cf_run_loop_get_main() -> CFRunLoopRef {
    static MAIN_RL: OnceLock<usize> = OnceLock::new();
    *MAIN_RL.get_or_init(|| alloc_cf(0, CF_TYPE_RUNLOOP, CfPayload::RunLoop) as usize)
        as CFRunLoopRef
}

pub extern "C" fn cf_run_loop_run() {
    RUNLOOP_RUNNING.store(true, Ordering::Release);
    while RUNLOOP_RUNNING.load(Ordering::Acquire) {
        let ran = drain_main_dispatch_queue();
        if ran == 0 {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}

pub extern "C" fn cf_run_loop_stop(_rl: CFRunLoopRef) {
    RUNLOOP_RUNNING.store(false, Ordering::Release);
}

#[repr(C)]
pub struct CFRange {
    pub location: CFIndex,
    pub length: CFIndex,
}

pub extern "C" fn cf_string_get_type_id() -> CFTypeID {
    CF_TYPE_STRING
}
pub extern "C" fn cf_array_get_type_id() -> CFTypeID {
    CF_TYPE_ARRAY
}
pub extern "C" fn cf_dictionary_get_type_id() -> CFTypeID {
    CF_TYPE_DICTIONARY
}
pub extern "C" fn cf_data_get_type_id() -> CFTypeID {
    CF_TYPE_DATA
}
pub extern "C" fn cf_number_get_type_id() -> CFTypeID {
    CF_TYPE_NUMBER
}
pub extern "C" fn cf_boolean_get_type_id() -> CFTypeID {
    CF_TYPE_BOOLEAN
}
pub extern "C" fn cf_date_get_type_id() -> CFTypeID {
    CF_TYPE_DATE
}

pub extern "C" fn cf_allocator_create(_alloc: CFAllocatorRef, _ctx: *mut c_void) -> CFAllocatorRef {
    (&raw const K_CF_ALLOCATOR_DEFAULT).cast()
}

pub extern "C" fn cf_autorelease(obj: CFTypeRef) -> CFTypeRef {
    obj
}

pub extern "C" fn cf_copy_description(obj: CFTypeRef) -> CFStringRef {
    if let Some(s) = cfstring_to_rust(obj) {
        return cfstring_from_str(&s);
    }
    cfstring_from_str(&format!("<CFType@{:p}>", obj))
}

pub extern "C" fn cf_show(obj: CFTypeRef) {
    let desc = cf_copy_description(obj);
    let text = cfstring_to_rust(desc).unwrap_or_default();
    eprintln!("[CFShow] {text}");
    cf_release(desc);
}

const APPLE_EPOCH_OFFSET_SECS: f64 = 978_307_200.0;

pub extern "C" fn cf_absolute_time_get_current() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64() - APPLE_EPOCH_OFFSET_SECS)
        .unwrap_or(0.0)
}

pub extern "C" fn cf_date_create(_alloc: CFAllocatorRef, at: f64) -> CFTypeRef {
    alloc_cf(cf_classes().date_cls, CF_TYPE_DATE, CfPayload::Date(at))
}

pub extern "C" fn cf_date_get_absolute_time(date: CFTypeRef) -> f64 {
    match unsafe { cf_payload_ref(date) } {
        Some(CfPayload::Date(at)) => *at,
        _ => 0.0,
    }
}

pub extern "C" fn cf_number_is_float_type(num: CFNumberRef) -> u8 {
    u8::from(matches!(
        unsafe { cf_payload_ref(num) },
        Some(CfPayload::NumberF64(_))
    ))
}

/// # Safety
/// `bytes` must be readable for `num_bytes` bytes.
pub unsafe extern "C" fn cf_string_create_with_bytes(
    _alloc: CFAllocatorRef,
    bytes: *const u8,
    num_bytes: CFIndex,
    _encoding: CFStringEncoding,
    _is_external_rep: u8,
) -> CFStringRef {
    if bytes.is_null() || num_bytes <= 0 {
        return cfstring_from_str("");
    }
    // SAFETY: Caller provides `num_bytes` bytes at `bytes`.
    let slice = unsafe { std::slice::from_raw_parts(bytes, num_bytes as usize) };
    cfstring_from_str(&String::from_utf8_lossy(slice))
}

/// `CFStringCreateFromExternalRepresentation(alloc, data, encoding)`.
pub extern "C" fn cf_string_create_from_external_representation(
    _alloc: CFAllocatorRef,
    data: CFDataRef,
    encoding: CFStringEncoding,
) -> CFStringRef {
    if data.is_null() {
        return cfstring_from_str("");
    }
    let ptr = cf_data_get_byte_ptr(data);
    let len = cf_data_get_length(data);
    if ptr.is_null() || len <= 0 {
        return cfstring_from_str("");
    }
    // SAFETY: `ptr` and `len` come from a live `CFData` buffer.
    let slice = unsafe { std::slice::from_raw_parts(ptr, len as usize) };
    // UTF-16LE (0x14000100) / UTF-16BE (0x10000100) vs UTF-8/ASCII.
    if encoding == 0x1400_0100 && slice.len() % 2 == 0 {
        let units: Vec<u16> = slice
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return cfstring_from_str(&String::from_utf16_lossy(&units));
    }
    if encoding == 0x1000_0100 && slice.len() % 2 == 0 {
        let units: Vec<u16> = slice
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return cfstring_from_str(&String::from_utf16_lossy(&units));
    }
    cfstring_from_str(&String::from_utf8_lossy(slice))
}

/// # Safety
/// `bytes` must be readable for `num_bytes` bytes.
pub unsafe extern "C" fn cf_string_create_with_bytes_no_copy(
    alloc: CFAllocatorRef,
    bytes: *const u8,
    num_bytes: CFIndex,
    encoding: CFStringEncoding,
    is_external_rep: u8,
    _contents_deallocator: CFAllocatorRef,
) -> CFStringRef {
    // SAFETY: Delegates directly to `cf_string_create_with_bytes`.
    unsafe { cf_string_create_with_bytes(alloc, bytes, num_bytes, encoding, is_external_rep) }
}

/// # Safety
/// `c_str` must be null or point to a NUL-terminated string.
pub unsafe extern "C" fn cf_string_create_with_c_string_no_copy(
    _alloc: CFAllocatorRef,
    c_str: *const c_char,
    _encoding: CFStringEncoding,
    _contents_deallocator: CFAllocatorRef,
) -> CFStringRef {
    if c_str.is_null() {
        return cfstring_from_str("");
    }
    // SAFETY: Caller passes NUL-terminated C string.
    let s = unsafe { CStr::from_ptr(c_str) }.to_string_lossy();
    cfstring_from_str(&s)
}

pub extern "C" fn cf_string_compare(a: CFStringRef, b: CFStringRef, _options: usize) -> CFIndex {
    let sa = cfstring_to_rust(a).unwrap_or_default();
    let sb = cfstring_to_rust(b).unwrap_or_default();
    match sa.cmp(&sb) {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }
}

pub extern "C" fn cf_string_get_character_at_index(the_string: CFStringRef, idx: CFIndex) -> u16 {
    if idx < 0 {
        return 0;
    }
    cfstring_to_rust(the_string)
        .and_then(|s| s.encode_utf16().nth(idx as usize))
        .unwrap_or(0)
}

pub extern "C" fn cf_string_get_maximum_size_for_encoding(
    length: CFIndex,
    _encoding: CFStringEncoding,
) -> CFIndex {
    length.saturating_mul(4).saturating_add(1)
}

/// # Safety
/// `buffer` and `used_buf_len` must be valid when non-null.
pub unsafe extern "C" fn cf_string_get_bytes(
    the_string: CFStringRef,
    range: CFRange,
    _encoding: CFStringEncoding,
    _loss_byte: u8,
    _is_external_rep: u8,
    buffer: *mut u8,
    max_buf_len: CFIndex,
    used_buf_len: *mut CFIndex,
) -> CFIndex {
    let s = cfstring_to_rust(the_string).unwrap_or_default();
    let chars: Vec<char> = s.chars().collect();
    let start = (range.location.max(0) as usize).min(chars.len());
    let end = (start + range.length.max(0) as usize).min(chars.len());
    let sub: String = chars[start..end].iter().collect();
    let bytes = sub.as_bytes();
    if !buffer.is_null() && max_buf_len > 0 {
        let take = bytes.len().min(max_buf_len as usize);
        // SAFETY: `buffer` has at least `max_buf_len` bytes.
        unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), buffer, take) };
    }
    if !used_buf_len.is_null() {
        // SAFETY: Caller provides writable `used_buf_len`.
        unsafe { *used_buf_len = bytes.len() as CFIndex };
    }
    (end - start) as CFIndex
}

/// # Safety
/// `bytes` must be readable for `length` bytes.
pub unsafe extern "C" fn cf_data_create_with_bytes_no_copy(
    alloc: CFAllocatorRef,
    bytes: *const u8,
    length: CFIndex,
    _deallocator: CFAllocatorRef,
) -> CFDataRef {
    // SAFETY: Copies bytes for safe ownership.
    unsafe { cf_data_create(alloc, bytes, length) }
}

pub extern "C" fn cf_data_create_mutable(_alloc: CFAllocatorRef, capacity: CFIndex) -> *mut c_void {
    let v = Vec::with_capacity(capacity.max(0) as usize);
    alloc_cf(cf_classes().data_cls, CF_TYPE_DATA, CfPayload::Data(v)) as *mut c_void
}

/// # Safety
/// `the_data` must be a mutable `CFMutableDataRef` and `bytes` readable for `length` bytes.
pub unsafe extern "C" fn cf_data_append_bytes(
    the_data: *mut c_void,
    bytes: *const u8,
    length: CFIndex,
) {
    if !bytes.is_null() && length > 0 {
        if let Some(CfPayload::Data(vec)) = unsafe { cf_payload_mut(the_data) } {
            let slice = unsafe { std::slice::from_raw_parts(bytes, length as usize) };
            vec.extend_from_slice(slice);
        }
    }
}

/// # Safety
/// `buffer` must be writable for `range.length` bytes.
pub unsafe extern "C" fn cf_data_get_bytes(data: CFDataRef, range: CFRange, buffer: *mut u8) {
    if buffer.is_null() || range.length <= 0 {
        return;
    }
    if let Some(CfPayload::Data(vec)) = unsafe { cf_payload_ref(data) } {
        let start = (range.location.max(0) as usize).min(vec.len());
        let end = (start + range.length as usize).min(vec.len());
        let n = end - start;
        if n > 0 {
            // SAFETY: Caller provides writable buffer for `range.length`.
            unsafe { ptr::copy_nonoverlapping(vec[start..end].as_ptr(), buffer, n) };
        }
    }
}

pub extern "C" fn cf_array_apply_function(
    array: CFArrayRef,
    range: CFRange,
    applier: Option<unsafe extern "C" fn(*const c_void, *mut c_void)>,
    context: *mut c_void,
) {
    let Some(f) = applier else { return };
    if let Some(CfPayload::Array(items)) = unsafe { cf_payload_ref(array) } {
        let start = (range.location.max(0) as usize).min(items.len());
        let end = (start + range.length.max(0) as usize).min(items.len());
        for &val in &items[start..end] {
            unsafe { f(val as *const c_void, context) };
        }
    }
}

pub extern "C" fn cf_dictionary_add_value(
    dict: CFMutableDictionaryRef,
    key: CFTypeRef,
    value: CFTypeRef,
) {
    let key_str = cfstring_to_rust(key).unwrap_or_else(|| format!("0x{:x}", key as usize));
    if let Some(CfPayload::Dictionary(map)) = unsafe { cf_payload_mut(dict) } {
        map.entry(key_str).or_insert(value as usize);
    }
}

/// # Safety
/// `value` must be null or writable.
pub unsafe extern "C" fn cf_dictionary_get_value_if_present(
    dict: CFDictionaryRef,
    key: CFTypeRef,
    value: *mut *const c_void,
) -> u8 {
    let Some(key_str) = cf_dict_key_string(key) else {
        return 0;
    };
    if let Some(CfPayload::Dictionary(map)) = unsafe { cf_payload_ref(dict) } {
        if let Some(&v) = map.get(&key_str) {
            if !value.is_null() {
                unsafe { *value = v as *const c_void };
            }
            return 1;
        }
    }
    0
}

pub extern "C" fn cf_dictionary_apply_function(
    dict: CFDictionaryRef,
    applier: Option<unsafe extern "C" fn(*const c_void, *const c_void, *mut c_void)>,
    context: *mut c_void,
) {
    let Some(f) = applier else { return };
    if let Some(CfPayload::Dictionary(map)) = unsafe { cf_payload_ref(dict) } {
        for (k, &v) in map {
            let kf = cfstring_from_str(k);
            unsafe { f(kf, v as *const c_void, context) };
            cf_release(kf);
        }
    }
}

pub extern "C" fn cf_set_create_mutable(
    _alloc: CFAllocatorRef,
    _cap: CFIndex,
    _cb: *const c_void,
) -> *mut c_void {
    alloc_cf(
        cf_classes().set_cls,
        CF_TYPE_SET,
        CfPayload::Set(Vec::new()),
    ) as *mut c_void
}

/// # Safety
/// `values` must be null or readable for `num_values` pointers.
pub unsafe extern "C" fn cf_set_create(
    _alloc: CFAllocatorRef,
    values: *const CFTypeRef,
    num_values: CFIndex,
    _cb: *const c_void,
) -> CFTypeRef {
    let mut vec = Vec::new();
    if !values.is_null() && num_values > 0 {
        let slice = unsafe { std::slice::from_raw_parts(values, num_values as usize) };
        for &v in slice {
            let vu = v as usize;
            if !vec.contains(&vu) {
                vec.push(vu);
            }
        }
    }
    alloc_cf(cf_classes().set_cls, CF_TYPE_SET, CfPayload::Set(vec))
}

pub extern "C" fn cf_set_add_value(set: *mut c_void, value: CFTypeRef) {
    if let Some(CfPayload::Set(vec)) = unsafe { cf_payload_mut(set) } {
        let vu = value as usize;
        if !vec.contains(&vu) {
            vec.push(vu);
        }
    }
}

pub extern "C" fn cf_set_get_count(set: CFTypeRef) -> CFIndex {
    match unsafe { cf_payload_ref(set) } {
        Some(CfPayload::Set(v)) => v.len() as CFIndex,
        _ => 0,
    }
}

pub extern "C" fn cf_error_create(
    _alloc: CFAllocatorRef,
    domain: CFStringRef,
    code: CFIndex,
    _user_info: CFDictionaryRef,
) -> CFTypeRef {
    alloc_cf(
        cf_classes().error_cls,
        CF_TYPE_ERROR,
        CfPayload::Error {
            domain: cfstring_to_rust(domain).unwrap_or_default(),
            code,
        },
    )
}

pub extern "C" fn cf_error_get_code(err: CFTypeRef) -> CFIndex {
    match unsafe { cf_payload_ref(err) } {
        Some(CfPayload::Error { code, .. }) => *code,
        _ => 0,
    }
}

pub extern "C" fn cf_error_get_domain(err: CFTypeRef) -> CFStringRef {
    match unsafe { cf_payload_ref(err) } {
        Some(CfPayload::Error { domain, .. }) => cfstring_from_str(domain),
        _ => ptr::null(),
    }
}

pub extern "C" fn cf_error_copy_description(err: CFTypeRef) -> CFStringRef {
    match unsafe { cf_payload_ref(err) } {
        Some(CfPayload::Error { domain, code }) => {
            cfstring_from_str(&format!("Error Domain={domain} Code={code}"))
        }
        _ => cfstring_from_str("Error"),
    }
}

pub extern "C" fn cf_bundle_create(_alloc: CFAllocatorRef, url: CFURLRef) -> CFBundleRef {
    let path = match unsafe { cf_payload_ref(url) } {
        Some(CfPayload::Url(p)) => PathBuf::from(p),
        _ => PathBuf::from("."),
    };
    alloc_cf(
        cf_classes().bundle_cls,
        CF_TYPE_BUNDLE,
        CfPayload::Bundle(path),
    )
}

pub extern "C" fn cf_bundle_get_bundle_with_identifier(_id: CFStringRef) -> CFBundleRef {
    cf_bundle_get_main_bundle()
}

pub extern "C" fn cf_bundle_copy_resources_directory_url(bundle: CFBundleRef) -> CFURLRef {
    match unsafe { cf_payload_ref(bundle) } {
        Some(CfPayload::Bundle(p)) => alloc_cf(
            cf_classes().url_cls,
            CF_TYPE_URL,
            CfPayload::Url(p.join("Contents/Resources").to_string_lossy().into_owned()),
        ),
        _ => ptr::null(),
    }
}

pub extern "C" fn cf_bundle_copy_private_frameworks_url(bundle: CFBundleRef) -> CFURLRef {
    match unsafe { cf_payload_ref(bundle) } {
        Some(CfPayload::Bundle(p)) => alloc_cf(
            cf_classes().url_cls,
            CF_TYPE_URL,
            CfPayload::Url(p.join("Contents/Frameworks").to_string_lossy().into_owned()),
        ),
        _ => ptr::null(),
    }
}

pub extern "C" fn cf_bundle_copy_executable_url(bundle: CFBundleRef) -> CFURLRef {
    match unsafe { cf_payload_ref(bundle) } {
        Some(CfPayload::Bundle(p)) => alloc_cf(
            cf_classes().url_cls,
            CF_TYPE_URL,
            CfPayload::Url(p.join("Contents/MacOS").to_string_lossy().into_owned()),
        ),
        _ => ptr::null(),
    }
}

/// Returns the `CFBundleIdentifier` string from the bundle's `Info.plist`.
#[must_use]
pub extern "C" fn cf_bundle_get_identifier(bundle: CFBundleRef) -> CFStringRef {
    let Some(CfPayload::Bundle(p)) = (unsafe { cf_payload_ref(bundle) }) else {
        return cfstring_from_str("org.localsend.localsendApp");
    };
    let plist = p.join("Contents/Info.plist");
    let plist = if plist.exists() {
        plist
    } else {
        p.join("Info.plist")
    };
    if let Ok(xml) = std::fs::read_to_string(plist) {
        if let Some(pos) = xml.find("<key>CFBundleIdentifier</key>") {
            let rest = &xml[pos..];
            if let (Some(open), Some(close)) = (rest.find("<string>"), rest.find("</string>")) {
                let id = rest[open + "<string>".len()..close].trim();
                return cfstring_from_str(id);
            }
        }
    }
    cfstring_from_str(
        p.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("org.localsend.localsendApp"),
    )
}

pub extern "C" fn cf_bundle_get_info_dictionary(_bundle: CFBundleRef) -> CFDictionaryRef {
    static INFO_DICT: OnceLock<usize> = OnceLock::new();
    *INFO_DICT.get_or_init(|| {
        cf_dictionary_create_mutable(ptr::null(), 4, ptr::null(), ptr::null()) as usize
    }) as CFDictionaryRef
}

pub extern "C" fn cf_attributed_string_create_mutable(
    _alloc: CFAllocatorRef,
    _max_len: CFIndex,
) -> *mut c_void {
    alloc_cf(
        0,
        CF_TYPE_ATTRIBUTED_STRING,
        CfPayload::AttributedString(String::new()),
    ) as *mut c_void
}

pub extern "C" fn cf_run_loop_copy_current_mode(_rl: CFRunLoopRef) -> CFStringRef {
    cfstring_from_str("kCFRunLoopDefaultMode")
}

pub extern "C" fn cf_run_loop_source_create(
    _alloc: CFAllocatorRef,
    _order: CFIndex,
    _ctx: *mut c_void,
) -> *mut c_void {
    alloc_cf(
        0,
        CF_TYPE_RUNLOOP_SOURCE,
        CfPayload::RunLoopItem { valid: true },
    ) as *mut c_void
}

pub extern "C" fn cf_run_loop_item_invalidate(item: *mut c_void) {
    if let Some(CfPayload::RunLoopItem { valid }) = unsafe { cf_payload_mut(item) } {
        *valid = false;
    }
}

pub extern "C" fn cf_run_loop_noop() {}

pub extern "C" fn cf_run_loop_contains() -> u8 {
    0
}

pub extern "C" fn cf_run_loop_run_in_mode(
    _mode: CFStringRef,
    _seconds: f64,
    _return_after_source_handled: u8,
) -> i32 {
    drain_main_dispatch_queue();
    3 // kCFRunLoopRunTimedOut
}

/// # Safety
/// `block` must point to a valid Apple block literal.
pub unsafe extern "C" fn cf_run_loop_perform_block(
    _rl: CFRunLoopRef,
    _mode: CFTypeRef,
    block: *const c_void,
) {
    unsafe { unloved_darwin::dispatch::darwin_dispatch_async(ptr::null_mut(), block) };
}

static K_CF_RUNLOOP_DEFAULT_MODE_PTR: OnceLock<usize> = OnceLock::new();
static K_CF_RUNLOOP_COMMON_MODES_PTR: OnceLock<usize> = OnceLock::new();

fn cf_default_mode_sym() -> usize {
    *K_CF_RUNLOOP_DEFAULT_MODE_PTR.get_or_init(|| {
        let p = cfstring_from_str("kCFRunLoopDefaultMode") as usize;
        Box::into_raw(Box::new(p)) as usize
    })
}

fn cf_common_modes_sym() -> usize {
    *K_CF_RUNLOOP_COMMON_MODES_PTR.get_or_init(|| {
        let p = cfstring_from_str("kCFRunLoopCommonModes") as usize;
        Box::into_raw(Box::new(p)) as usize
    })
}

pub extern "C" fn cf_number_get_byte_size(_num: CFNumberRef) -> CFIndex {
    8
}

pub extern "C" fn cf_number_get_type(num: CFNumberRef) -> CFIndex {
    match unsafe { cf_payload_ref(num) } {
        Some(CfPayload::NumberF64(_)) => 13, // kCFNumberFloat64Type
        _ => 11,                             // kCFNumberSInt64Type
    }
}

/// # Safety
/// `values` must be writable for `CFSetGetCount(set)` pointers.
pub unsafe extern "C" fn cf_set_get_values(set: CFTypeRef, values: *mut CFTypeRef) {
    if values.is_null() {
        return;
    }
    if let Some(CfPayload::Set(vec)) = unsafe { cf_payload_ref(set) } {
        for (i, &val) in vec.iter().enumerate() {
            unsafe { *values.add(i) = val as CFTypeRef };
        }
    }
}

pub extern "C" fn cf_locale_copy_current() -> CFTypeRef {
    cfstring_from_str("en_US")
}

pub extern "C" fn cf_locale_get_identifier(locale: CFTypeRef) -> CFStringRef {
    if cfstring_to_rust(locale).is_some() {
        locale
    } else {
        cfstring_from_str("en_US")
    }
}

pub extern "C" fn cf_locale_copy_preferred_languages() -> CFArrayRef {
    let lang = cfstring_from_str("en-US");
    unsafe { cf_array_create(ptr::null(), &raw const lang, 1, ptr::null()) }
}

pub extern "C" fn cf_notification_center_get_local() -> *mut c_void {
    static LOCAL: OnceLock<usize> = OnceLock::new();
    *LOCAL.get_or_init(|| Box::into_raw(Box::new(1usize)) as usize) as *mut c_void
}

pub extern "C" fn cf_notification_center_noop() {}

pub extern "C" fn cf_character_set_bitmap_rep(
    _alloc: CFAllocatorRef,
    _cset: CFTypeRef,
) -> CFDataRef {
    let zeros = [0u8; 8192];
    unsafe { cf_data_create(ptr::null(), zeros.as_ptr(), zeros.len() as CFIndex) }
}

pub extern "C" fn cf_property_list_create_with_data(
    _alloc: CFAllocatorRef,
    _data: CFDataRef,
    _opts: usize,
    _fmt: *mut CFIndex,
    _err: *mut CFTypeRef,
) -> CFTypeRef {
    cf_dictionary_create_mutable(ptr::null(), 0, ptr::null(), ptr::null())
}

/// Resolves CoreFoundation framework symbols (`CoreFoundation.framework`).
#[must_use]
pub fn resolve_corefoundation_symbol(symbol_name: &str) -> Option<usize> {
    // Ensure CF classes and singletons exist on first CF lookup.
    let _ = cf_classes();

    let normalized = symbol_name.strip_prefix('_').unwrap_or(symbol_name);
    let addr: usize = match normalized {
        "__CFConstantStringClassReference" => (&raw const CF_CONSTANT_STRING_CLASS_REF) as usize,
        "kCFAllocatorDefault" | "kCFAllocatorSystemDefault" => {
            (&raw const K_CF_ALLOCATOR_DEFAULT) as usize
        }
        "kCFAllocatorNull" => (&raw const K_CF_ALLOCATOR_NULL) as usize,
        "kCFAbsoluteTimeIntervalSince1970" => {
            (&raw const K_CF_ABSOLUTE_TIME_INTERVAL_SINCE_1970) as usize
        }
        "kCFTypeArrayCallBacks" => (&raw const K_CF_TYPE_ARRAY_CALLBACKS) as usize,
        "kCFTypeDictionaryKeyCallBacks" => (&raw const K_CF_TYPE_DICTIONARY_KEY_CALLBACKS) as usize,
        "kCFTypeDictionaryValueCallBacks" => {
            (&raw const K_CF_TYPE_DICTIONARY_VALUE_CALLBACKS) as usize
        }
        "kCFTypeSetCallBacks" => (&raw const K_CF_TYPE_SET_CALLBACKS) as usize,
        "kCFNull" => {
            static K_CF_NULL_SLOT: OnceLock<usize> = OnceLock::new();
            *K_CF_NULL_SLOT.get_or_init(|| {
                let p = cf_null_singleton();
                Box::into_raw(Box::new(p)) as usize
            })
        }
        "kCFBooleanTrue" => {
            static K_CF_TRUE_SLOT: OnceLock<usize> = OnceLock::new();
            *K_CF_TRUE_SLOT.get_or_init(|| {
                let p = bool_singleton(true);
                Box::into_raw(Box::new(p)) as usize
            })
        }
        "kCFBooleanFalse" | "__kCFBooleanFalse" | "___kCFBooleanFalse" => {
            static K_CF_FALSE_SLOT: OnceLock<usize> = OnceLock::new();
            *K_CF_FALSE_SLOT.get_or_init(|| {
                let p = bool_singleton(false);
                Box::into_raw(Box::new(p)) as usize
            })
        }
        "kCFBundleIdentifierKey" => cf_const_str_slot("CFBundleIdentifier"),
        "kCFBundleNameKey" => cf_const_str_slot("CFBundleName"),
        "kCFBundleVersionKey" => cf_const_str_slot("CFBundleVersion"),
        "NSURLFileSizeKey" => cf_const_str_slot("NSURLFileSizeKey"),
        "CFBundleCopyInfoDictionaryInDirectory" => {
            cf_bundle_copy_info_dict_in_dir as *const () as usize
        }
        "CFRunLoopObserverCreateWithHandler" => {
            cf_run_loop_observer_create_with_handler as *const () as usize
        }
        "CFStringConvertEncodingToNSStringEncoding" => {
            cf_string_convert_encoding_to_ns as *const () as usize
        }
        "CFStringConvertNSStringEncodingToEncoding" => {
            cf_string_convert_ns_to_encoding as *const () as usize
        }
        "CFStringConvertIANACharSetNameToEncoding" => {
            cf_string_convert_iana_to_encoding as *const () as usize
        }
        "CFStringConvertEncodingToIANACharSetName" => {
            cf_string_convert_encoding_to_iana as *const () as usize
        }
        "CFStringGetFileSystemRepresentation" => cf_string_get_fs_rep as *const () as usize,
        "CFStringGetMaximumSizeOfFileSystemRepresentation" => {
            cf_string_get_max_fs_rep_size as *const () as usize
        }
        "kCFRunLoopDefaultMode" => cf_default_mode_sym(),
        "kCFRunLoopCommonModes" => cf_common_modes_sym(),
        "CFAllocatorCreate" => cf_allocator_create as *const () as usize,
        "CFRetain" => cf_retain as *const () as usize,
        "CFRelease" => cf_release as *const () as usize,
        "CFAutorelease" => cf_autorelease as *const () as usize,
        "CFGetTypeID" => cf_get_type_id as *const () as usize,
        "CFEqual" => cf_equal as *const () as usize,
        "CFHash" => cf_hash as *const () as usize,
        "CFCopyDescription" => cf_copy_description as *const () as usize,
        "CFShow" => cf_show as *const () as usize,
        "CFAbsoluteTimeGetCurrent" => cf_absolute_time_get_current as *const () as usize,
        "CFDateCreate" => cf_date_create as *const () as usize,
        "CFDateGetAbsoluteTime" => cf_date_get_absolute_time as *const () as usize,
        "CFDateGetTypeID" => cf_date_get_type_id as *const () as usize,
        "CFStringGetTypeID" => cf_string_get_type_id as *const () as usize,
        "CFStringCreateWithCString" => cf_string_create_with_c_string as *const () as usize,
        "CFStringCreateWithCStringNoCopy" => {
            cf_string_create_with_c_string_no_copy as *const () as usize
        }
        "CFStringCreateWithBytes" => cf_string_create_with_bytes as *const () as usize,
        "CFStringCreateFromExternalRepresentation" => {
            cf_string_create_from_external_representation as *const () as usize
        }
        "CFStringCreateWithBytesNoCopy" => {
            cf_string_create_with_bytes_no_copy as *const () as usize
        }
        "CFStringGetLength" => cf_string_get_length as *const () as usize,
        "CFStringGetCString" => cf_string_get_c_string as *const () as usize,
        "CFStringGetCStringPtr" => cf_string_get_c_string_ptr as *const () as usize,
        "CFStringGetBytes" => cf_string_get_bytes as *const () as usize,
        "CFStringGetCharacterAtIndex" => cf_string_get_character_at_index as *const () as usize,
        "CFStringGetMaximumSizeForEncoding" => {
            cf_string_get_maximum_size_for_encoding as *const () as usize
        }
        "CFStringCompare" => cf_string_compare as *const () as usize,
        "CFBooleanGetValue" => cf_boolean_get_value as *const () as usize,
        "CFBooleanGetTypeID" => cf_boolean_get_type_id as *const () as usize,
        "CFNumberGetTypeID" => cf_number_get_type_id as *const () as usize,
        "CFNumberCreate" => cf_number_create as *const () as usize,
        "CFNumberGetValue" => cf_number_get_value as *const () as usize,
        "CFNumberIsFloatType" => cf_number_is_float_type as *const () as usize,
        "CFNumberGetByteSize" => cf_number_get_byte_size as *const () as usize,
        "CFNumberGetType" => cf_number_get_type as *const () as usize,
        "CFArrayGetTypeID" => cf_array_get_type_id as *const () as usize,
        "CFArrayCreate" => cf_array_create as *const () as usize,
        "CFArrayCreateMutable" => cf_array_create_mutable as *const () as usize,
        "CFArrayGetCount" => cf_array_get_count as *const () as usize,
        "CFArrayGetValueAtIndex" => cf_array_get_value_at_index as *const () as usize,
        "CFArrayAppendValue" => cf_array_append_value as *const () as usize,
        "CFArrayApplyFunction" => cf_array_apply_function as *const () as usize,
        "CFDictionaryGetTypeID" => cf_dictionary_get_type_id as *const () as usize,
        "CFDictionaryCreate" => cf_dictionary_create as *const () as usize,
        "CFDictionaryCreateMutable" => cf_dictionary_create_mutable as *const () as usize,
        "CFDictionaryGetCount" => cf_dictionary_get_count as *const () as usize,
        "CFDictionaryGetValue" => cf_dictionary_get_value as *const () as usize,
        "CFDictionaryGetValueIfPresent" => cf_dictionary_get_value_if_present as *const () as usize,
        "CFDictionarySetValue" => cf_dictionary_set_value as *const () as usize,
        "CFDictionaryAddValue" => cf_dictionary_add_value as *const () as usize,
        "CFDictionaryRemoveValue" => cf_dictionary_remove_value as *const () as usize,
        "CFDictionaryApplyFunction" => cf_dictionary_apply_function as *const () as usize,
        "CFDataGetTypeID" => cf_data_get_type_id as *const () as usize,
        "CFDataCreate" => cf_data_create as *const () as usize,
        "CFDataCreateWithBytesNoCopy" => cf_data_create_with_bytes_no_copy as *const () as usize,
        "CFDataCreateMutable" => cf_data_create_mutable as *const () as usize,
        "CFDataAppendBytes" => cf_data_append_bytes as *const () as usize,
        "CFDataGetBytes" => cf_data_get_bytes as *const () as usize,
        "CFDataGetLength" => cf_data_get_length as *const () as usize,
        "CFDataGetBytePtr" => cf_data_get_byte_ptr as *const () as usize,
        "CFSetCreate" => cf_set_create as *const () as usize,
        "CFSetCreateMutable" => cf_set_create_mutable as *const () as usize,
        "CFSetAddValue" => cf_set_add_value as *const () as usize,
        "CFSetGetCount" => cf_set_get_count as *const () as usize,
        "CFSetGetValues" => cf_set_get_values as *const () as usize,
        "CFLocaleCopyCurrent" => cf_locale_copy_current as *const () as usize,
        "CFLocaleGetIdentifier" => cf_locale_get_identifier as *const () as usize,
        "CFLocaleCopyPreferredLanguages" => {
            cf_locale_copy_preferred_languages as *const () as usize
        }
        "CFNotificationCenterGetLocalCenter" | "CFNotificationCenterGetDistributedCenter" => {
            cf_notification_center_get_local as *const () as usize
        }
        "CFNotificationCenterAddObserver"
        | "CFNotificationCenterRemoveObserver"
        | "CFNotificationCenterRemoveEveryObserver"
        | "CFNotificationCenterPostNotification" => {
            cf_notification_center_noop as *const () as usize
        }
        "CFCharacterSetCreateBitmapRepresentation" => {
            cf_character_set_bitmap_rep as *const () as usize
        }
        "CFPropertyListCreateWithData" => cf_property_list_create_with_data as *const () as usize,
        "CFErrorCreate" => cf_error_create as *const () as usize,
        "CFErrorGetCode" => cf_error_get_code as *const () as usize,
        "CFErrorGetDomain" => cf_error_get_domain as *const () as usize,
        "CFErrorCopyDescription" => cf_error_copy_description as *const () as usize,
        "CFURLCreateWithFileSystemPath" => {
            cf_url_create_with_file_system_path as *const () as usize
        }
        "CFURLCopyFileSystemPath" => cf_url_copy_file_system_path as *const () as usize,
        "CFBundleCreate" => cf_bundle_create as *const () as usize,
        "CFBundleGetMainBundle" => cf_bundle_get_main_bundle as *const () as usize,
        "CFBundleGetBundleWithIdentifier" => {
            cf_bundle_get_bundle_with_identifier as *const () as usize
        }
        "CFBundleCopyBundleURL" => cf_bundle_copy_bundle_url as *const () as usize,
        "CFBundleCopyResourcesDirectoryURL" => {
            cf_bundle_copy_resources_directory_url as *const () as usize
        }
        "CFBundleCopyPrivateFrameworksURL" => {
            cf_bundle_copy_private_frameworks_url as *const () as usize
        }
        "CFBundleCopyExecutableURL" => cf_bundle_copy_executable_url as *const () as usize,
        "CFBundleGetInfoDictionary" => cf_bundle_get_info_dictionary as *const () as usize,
        "CFAttributedStringCreateMutable" => {
            cf_attributed_string_create_mutable as *const () as usize
        }
        "CFRunLoopGetMain" => runloop::rl_get_main as *const () as usize,
        "CFRunLoopGetCurrent" => runloop::rl_get_current as *const () as usize,
        "CFRunLoopCopyCurrentMode" => cf_run_loop_copy_current_mode as *const () as usize,
        "CFRunLoopRun" => runloop::rl_run as *const () as usize,
        "CFRunLoopRunInMode" => runloop::rl_run_in_mode as *const () as usize,
        "CFRunLoopStop" => runloop::rl_stop as *const () as usize,
        "CFRunLoopWakeUp" => runloop::rl_wake_up as *const () as usize,
        "CFRunLoopAddSource" => runloop::rl_add_source as *const () as usize,
        "CFRunLoopRemoveSource" => runloop::rl_remove_source as *const () as usize,
        "CFRunLoopAddTimer" => runloop::rl_add_timer as *const () as usize,
        "CFRunLoopRemoveTimer" => runloop::rl_remove_timer as *const () as usize,
        "CFRunLoopSourceSignal" => runloop::rl_source_signal as *const () as usize,
        "CFRunLoopTimerSetNextFireDate" => {
            runloop::rl_timer_set_next_fire_date as *const () as usize
        }
        "CFRunLoopAddObserver" | "CFRunLoopRemoveObserver" => {
            cf_run_loop_noop as *const () as usize
        }
        "CFRunLoopContainsSource" => runloop::rl_contains_source as *const () as usize,
        "CFRunLoopContainsTimer" => runloop::rl_contains_timer as *const () as usize,
        "CFRunLoopContainsObserver" => cf_run_loop_contains as *const () as usize,
        "CFRunLoopSourceCreate" => runloop::rl_source_create as *const () as usize,
        "CFRunLoopTimerCreate" => runloop::rl_timer_create as *const () as usize,
        "CFRunLoopSourceInvalidate" => runloop::rl_source_invalidate as *const () as usize,
        "CFRunLoopTimerInvalidate" => runloop::rl_timer_invalidate as *const () as usize,
        "CFRunLoopPerformBlock" => cf_run_loop_perform_block as *const () as usize,
        _ => return None,
    };
    Some(addr)
}

fn cf_const_str_slot(value: &'static str) -> usize {
    static SLOTS: OnceLock<Mutex<HashMap<&'static str, usize>>> = OnceLock::new();
    let map = SLOTS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map.lock().unwrap();
    *guard.entry(value).or_insert_with(|| {
        let p = cfstring_from_str(value);
        Box::into_raw(Box::new(p)) as usize
    })
}

extern "C" fn cf_bundle_copy_info_dict_in_dir(_url: CFTypeRef) -> CFDictionaryRef {
    cf_dictionary_create_mutable(ptr::null(), 0, ptr::null(), ptr::null())
}

extern "C" fn cf_run_loop_observer_create_with_handler(
    _allocator: CFTypeRef,
    _activities: usize,
    _repeats: u8,
    _order: isize,
    _block: *mut c_void,
) -> CFTypeRef {
    ptr::null()
}

extern "C" fn cf_string_convert_encoding_to_ns(encoding: u32) -> usize {
    match encoding {
        K_CF_STRING_ENCODING_UTF8 => 4, // NSUTF8StringEncoding
        0x0600 => 1,                    // NSASCIIStringEncoding
        0x0201 => 5,                    // NSISOLatin1StringEncoding
        0x0100 => 10,                   // NSUTF16StringEncoding
        _ => 4,
    }
}

extern "C" fn cf_string_convert_ns_to_encoding(ns_enc: usize) -> u32 {
    match ns_enc {
        1 => 0x0600,                    // NSASCIIStringEncoding
        4 => K_CF_STRING_ENCODING_UTF8, // NSUTF8StringEncoding
        5 => 0x0201,                    // NSISOLatin1StringEncoding
        10 => 0x0100,                   // NSUTF16StringEncoding
        _ => K_CF_STRING_ENCODING_UTF8,
    }
}

extern "C" fn cf_string_convert_encoding_to_iana(encoding: u32) -> CFTypeRef {
    let name = match encoding {
        K_CF_STRING_ENCODING_UTF8 => "utf-8",
        0x0600 => "us-ascii",
        0x0201 => "iso-8859-1",
        0x0100 => "utf-16",
        _ => return ptr::null(),
    };
    cfstring_from_str(name)
}

extern "C" fn cf_string_get_max_fs_rep_size(s: CFTypeRef) -> isize {
    let len = cfstring_to_rust(s).map_or(0, |st| st.len());
    (len * 4 + 1) as isize
}

extern "C" fn cf_string_get_fs_rep(s: CFTypeRef, buf: *mut c_char, max_len: isize) -> u8 {
    if buf.is_null() || max_len <= 0 {
        return 0;
    }
    let Some(st) = cfstring_to_rust(s) else {
        return 0;
    };
    let bytes = st.as_bytes();
    if bytes.len() + 1 > max_len as usize {
        return 0;
    }
    // SAFETY: Caller supplies writable `buf` of at least `max_len` bytes.
    unsafe {
        ptr::copy_nonoverlapping(bytes.as_ptr(), buf.cast::<u8>(), bytes.len());
        *buf.add(bytes.len()) = 0;
    }
    1
}

extern "C" fn cf_string_convert_iana_to_encoding(name: CFTypeRef) -> u32 {
    let Some(s) = cfstring_to_rust(name) else {
        return 0xffff_ffff; // kCFStringEncodingInvalidId
    };
    match s.to_ascii_lowercase().as_str() {
        "utf-8" | "utf8" => K_CF_STRING_ENCODING_UTF8,
        "us-ascii" | "ascii" => 0x0600,
        "iso-8859-1" | "latin1" => 0x0201,
        "utf-16" | "utf16" => 0x0100,
        _ => 0xffff_ffff,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cfstring_constant_and_heap_roundtrip() {
        let heap = unsafe {
            cf_string_create_with_c_string(
                ptr::null(),
                c"hello-cf".as_ptr(),
                K_CF_STRING_ENCODING_UTF8,
            )
        };
        assert_eq!(cf_string_get_length(heap), 8);
        assert_eq!(cfstring_to_rust(heap).as_deref(), Some("hello-cf"));
        cf_release(heap);

        let const_lit = CFConstantString {
            isa: (&raw mut CF_CONSTANT_STRING_CLASS_REF).cast(),
            flags: 0x07c8,
            data: c"const-cf".as_ptr(),
            length: 8,
        };
        let ptr = (&raw const const_lit).cast::<c_void>();
        assert_eq!(cfstring_to_rust(ptr).as_deref(), Some("const-cf"));
        assert_eq!(cf_get_type_id(ptr), CF_TYPE_STRING);
    }

    #[test]
    fn cfarray_and_cfdictionary_store_values() {
        let arr = cf_array_create_mutable(ptr::null(), 4, ptr::null());
        let s = cfstring_from_str("item");
        cf_array_append_value(arr, s);
        assert_eq!(cf_array_get_count(arr), 1);
        assert_eq!(cf_array_get_value_at_index(arr, 0), s);
        cf_release(s);
        cf_release(arr);

        let dict = cf_dictionary_create_mutable(ptr::null(), 4, ptr::null(), ptr::null());
        let k = cfstring_from_str("key");
        let v = cfstring_from_str("val");
        cf_dictionary_set_value(dict, k, v);
        assert_eq!(cf_dictionary_get_count(dict), 1);
        assert_eq!(cf_dictionary_get_value(dict, k), v);
        cf_release(k);
        cf_release(v);
        cf_release(dict);
    }
}

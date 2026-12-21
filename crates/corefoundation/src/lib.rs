//! CoreFoundation framework compatibility subsystem for Unloved.
//!
//! Provides toll-free-bridged `CFType`, `CFString` (including Apple's
//! `__CFConstantStringClassReference` `@"..."` literal layout), `CFArray`,
//! `CFDictionary`, `CFData`, `CFNumber`, `CFBoolean`, `CFURL`, `CFBundle`,
//! and `CFRunLoop`.

#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::PathBuf;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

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
pub const CF_TYPE_BUNDLE: CFTypeID = 35;
pub const CF_TYPE_RUNLOOP: CFTypeID = 42;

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

#[unsafe(no_mangle)]
pub static K_CF_ALLOCATOR_DEFAULT: usize = 0;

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
    RunLoop,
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
    bundle_cls: usize,
}

fn alloc_cf(isa: usize, type_id: CFTypeID, payload: CfPayload) -> CFTypeRef {
    Box::into_raw(Box::new(CfBox {
        isa: isa as *mut ObjcClass,
        type_id,
        refcount: AtomicUsize::new(1),
        payload,
    }))
    .cast()
}

/// Checks if `obj` is an Apple `__DATA,__cfstring` literal (`isa == &CF_CONSTANT_STRING_CLASS_REF`).
#[inline]
fn is_constant_cfstring(obj: CFTypeRef) -> bool {
    if obj.is_null() {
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
    // SAFETY: Non-constant CF object allocated by `alloc_cf`.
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
    if cf.is_null() || is_constant_cfstring(cf) {
        return None;
    }
    // SAFETY: Caller guarantees `cf` is a live `CfBox`.
    Some(unsafe { &(*cf.cast::<CfBox>()).payload })
}

// ---- CFType ----

pub extern "C" fn cf_retain(cf: CFTypeRef) -> CFTypeRef {
    if cf.is_null() || is_constant_cfstring(cf) {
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
    if cf.is_null() || is_constant_cfstring(cf) {
        return;
    }
    // SAFETY: Valid `CfBox`.
    let prev = unsafe {
        (*cf.cast::<CfBox>())
            .refcount
            .fetch_sub(1, Ordering::AcqRel)
    };
    if prev <= 1 {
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

fn bool_singleton(val: bool) -> CFBooleanRef {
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
    // SAFETY: Valid `CfBox`.
    match unsafe { &(*boolean.cast::<CfBox>()).payload } {
        CfPayload::Boolean(b) => u8::from(*b),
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
    // kCFNumberSInt32Type=3, SInt64Type=4, Float32Type=5, Float64Type=6, IntType=9
    let payload = unsafe {
        match the_type {
            1 | 7 => CfPayload::NumberI64(i64::from(*value_ptr.cast::<i8>())),
            2 | 8 => CfPayload::NumberI64(i64::from(*value_ptr.cast::<i16>())),
            3 => CfPayload::NumberI64(i64::from(*value_ptr.cast::<i32>())),
            4 | 9 | 10 | 11 | 14 | 15 => CfPayload::NumberI64(*value_ptr.cast::<i64>()),
            5 | 12 => CfPayload::NumberF64(f64::from(*value_ptr.cast::<f32>())),
            6 | 13 | 16 => CfPayload::NumberF64(*value_ptr.cast::<f64>()),
            _ => CfPayload::NumberI64(*value_ptr.cast::<i64>()),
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
        _ => return 0,
    };
    unsafe {
        match the_type {
            1 | 7 => *value_ptr.cast::<i8>() = ival as i8,
            2 | 8 => *value_ptr.cast::<i16>() = ival as i16,
            3 => *value_ptr.cast::<i32>() = ival as i32,
            5 | 12 => *value_ptr.cast::<f32>() = fval as f32,
            6 | 13 | 16 => *value_ptr.cast::<f64>() = fval,
            _ => *value_ptr.cast::<i64>() = ival,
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
    // SAFETY: Valid mutable `CfBox`.
    let boxed = unsafe { &mut *array.cast::<CfBox>() };
    if let CfPayload::Array(v) = &mut boxed.payload {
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
            if let Some(kstr) = cfstring_to_rust(ks[i]) {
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
    let Some(kstr) = cfstring_to_rust(key) else {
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
    let Some(kstr) = cfstring_to_rust(key) else {
        return;
    };
    // SAFETY: Valid mutable `CfBox`.
    let boxed = unsafe { &mut *dict.cast::<CfBox>() };
    if let CfPayload::Dictionary(m) = &mut boxed.payload {
        cf_retain(value);
        m.insert(kstr, value as usize);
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
        "kCFBooleanTrue" => bool_singleton(true) as usize,
        "kCFBooleanFalse" => bool_singleton(false) as usize,
        "CFRetain" => cf_retain as *const () as usize,
        "CFRelease" => cf_release as *const () as usize,
        "CFGetTypeID" => cf_get_type_id as *const () as usize,
        "CFEqual" => cf_equal as *const () as usize,
        "CFHash" => cf_hash as *const () as usize,
        "CFStringCreateWithCString" => cf_string_create_with_c_string as *const () as usize,
        "CFStringGetLength" => cf_string_get_length as *const () as usize,
        "CFStringGetCString" => cf_string_get_c_string as *const () as usize,
        "CFStringGetCStringPtr" => cf_string_get_c_string_ptr as *const () as usize,
        "CFBooleanGetValue" => cf_boolean_get_value as *const () as usize,
        "CFNumberCreate" => cf_number_create as *const () as usize,
        "CFNumberGetValue" => cf_number_get_value as *const () as usize,
        "CFArrayCreate" => cf_array_create as *const () as usize,
        "CFArrayCreateMutable" => cf_array_create_mutable as *const () as usize,
        "CFArrayGetCount" => cf_array_get_count as *const () as usize,
        "CFArrayGetValueAtIndex" => cf_array_get_value_at_index as *const () as usize,
        "CFArrayAppendValue" => cf_array_append_value as *const () as usize,
        "CFDictionaryCreate" => cf_dictionary_create as *const () as usize,
        "CFDictionaryCreateMutable" => cf_dictionary_create_mutable as *const () as usize,
        "CFDictionaryGetCount" => cf_dictionary_get_count as *const () as usize,
        "CFDictionaryGetValue" => cf_dictionary_get_value as *const () as usize,
        "CFDictionarySetValue" => cf_dictionary_set_value as *const () as usize,
        "CFDataCreate" => cf_data_create as *const () as usize,
        "CFDataGetLength" => cf_data_get_length as *const () as usize,
        "CFDataGetBytePtr" => cf_data_get_byte_ptr as *const () as usize,
        "CFURLCreateWithFileSystemPath" => {
            cf_url_create_with_file_system_path as *const () as usize
        }
        "CFURLCopyFileSystemPath" => cf_url_copy_file_system_path as *const () as usize,
        "CFBundleGetMainBundle" => cf_bundle_get_main_bundle as *const () as usize,
        "CFBundleCopyBundleURL" => cf_bundle_copy_bundle_url as *const () as usize,
        "CFRunLoopGetMain" | "CFRunLoopGetCurrent" => cf_run_loop_get_main as *const () as usize,
        "CFRunLoopRun" => cf_run_loop_run as *const () as usize,
        "CFRunLoopStop" => cf_run_loop_stop as *const () as usize,
        _ => return None,
    };
    Some(addr)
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

//! Foundation framework compatibility subsystem for Unloved.
//!
//! Registers core Foundation Objective-C classes (`NSString`, `NSMutableString`,
//! `NSArray`, `NSMutableArray`, `NSDictionary`, `NSMutableDictionary`,
//! `NSData`, `NSNumber`, `NSURL`, `NSBundle`, `NSProcessInfo`, `NSFileManager`,
//! `NSAutoreleasePool`, `NSRunLoop`) backed by toll-free CoreFoundation storage
//! and Linux host APIs, plus `NSLog`.

pub mod classes;
pub mod plist;

use std::ffi::{c_char, c_void, CStr, CString};
use std::ptr;
use std::sync::Once;

use thiserror::Error;
use unloved_corefoundation::{
    cf_array_append_value, cf_array_create, cf_array_create_mutable, cf_array_get_count,
    cf_array_get_value_at_index, cf_bundle_get_main_bundle, cf_data_create, cf_data_get_byte_ptr,
    cf_data_get_length, cf_dictionary_create_mutable, cf_dictionary_get_count,
    cf_dictionary_get_value, cf_dictionary_set_value, cf_payload_ref, cf_release, cf_retain,
    cf_string_get_length, cfstring_from_str, cfstring_to_rust, CfPayload,
    CF_CONSTANT_STRING_CLASS_REF,
};
use unloved_objc::{
    class_add_method, objc_autorelease_pool_pop, objc_autorelease_pool_push, register_native_class,
    sel_register_name, Id, ObjcObject, Sel,
};

/// Errors produced by Foundation compatibility APIs.
#[derive(Debug, Error)]
pub enum FoundationError {
    #[error("Foundation API is not yet implemented: {0}")]
    NotImplemented(&'static str),
}

static INIT_FOUNDATION: Once = Once::new();
static mut NS_KEY_VAL_INDEXES: usize = 0;
static mut NS_KEY_VAL_KIND: usize = 0;
static mut NS_KEY_VAL_NEW: usize = 0;
static mut NS_KEY_VAL_OLD: usize = 0;
static mut NS_KEY_VAL_PRIOR: usize = 0;
static mut NS_LOCALIZED_DESC: usize = 0;

/// Ensures all Foundation Objective-C classes are registered in `unloved-objc`.
pub fn ensure_foundation_initialized() {
    INIT_FOUNDATION.call_once(|| {
        unsafe {
            NS_KEY_VAL_INDEXES = cfstring_from_str("indexes") as usize;
            NS_KEY_VAL_KIND = cfstring_from_str("kind") as usize;
            NS_KEY_VAL_NEW = cfstring_from_str("new") as usize;
            NS_KEY_VAL_OLD = cfstring_from_str("old") as usize;
            NS_KEY_VAL_PRIOR = cfstring_from_str("notificationIsPrior") as usize;
            NS_LOCALIZED_DESC = cfstring_from_str("NSLocalizedDescription") as usize;
        }
        register_nsstring();
        register_nsarray();
        register_nsdictionary();
        register_nsdata();
        register_nsnumber();
        register_nsurl();
        register_nsbundle();
        register_nsprocessinfo();
        register_nsfilemanager();
        register_nsautoreleasepool();
        unloved_objc::foundation_runloop::register_runloop_classes();
        classes::register_extended_foundation_classes();
    });
}

// ---- NSString / __NSCFString / __NSCFConstantString ----

extern "C" fn nsstring_path_with_components(_cls: Id, _cmd: Sel, components: Id) -> Id {
    let count = nsarray_count(components, ptr::null());
    let mut parts = Vec::with_capacity(count);
    for i in 0..count {
        let item = nsarray_object_at_index(components, ptr::null(), i);
        if let Some(s) = cfstring_to_rust(item.cast()) {
            parts.push(s);
        }
    }
    let path = parts.join("/");
    cfstring_from_str(&path).cast_mut().cast()
}

extern "C" fn nsstring_string_with_utf8(_cls: Id, _cmd: Sel, cstr: *const c_char) -> Id {
    if cstr.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Caller passes NUL-terminated UTF-8 string.
    let s = unsafe { CStr::from_ptr(cstr) }.to_string_lossy();
    cfstring_from_str(&s).cast_mut().cast()
}

extern "C" fn nsstring_init_with_utf8(_this: Id, _cmd: Sel, cstr: *const c_char) -> Id {
    nsstring_string_with_utf8(ptr::null_mut(), ptr::null(), cstr)
}

extern "C" fn nsstring_utf8_string(this: Id, _cmd: Sel) -> *const c_char {
    if std::env::var_os("UNLOVED_TRACE_STRINGS").is_some() {
        if let Some(s) = cfstring_to_rust(this.cast()) {
            eprintln!("[CSTR] {s}");
        }
    }
    let Some(s) = cfstring_to_rust(this.cast()) else {
        return c"".as_ptr();
    };
    // Intern C string buffer (or return leaked CString for lifetime safety on `UTF8String`).
    CString::new(s)
        .map(|cs| cs.into_raw() as *const c_char)
        .unwrap_or_else(|_| c"".as_ptr())
}

extern "C" fn nsstring_length(this: Id, _cmd: Sel) -> usize {
    cf_string_get_length(this.cast()).max(0) as usize
}

extern "C" fn nsstring_is_equal_to_string(this: Id, _cmd: Sel, other: Id) -> bool {
    match (
        cfstring_to_rust(this.cast()),
        cfstring_to_rust(other.cast()),
    ) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

extern "C" fn nsstring_string_by_appending_string(this: Id, _cmd: Sel, other: Id) -> Id {
    let a = cfstring_to_rust(this.cast()).unwrap_or_default();
    let b = cfstring_to_rust(other.cast()).unwrap_or_default();
    cfstring_from_str(&(a + &b)).cast_mut().cast()
}

extern "C" fn nsstring_description(this: Id, _cmd: Sel) -> Id {
    this
}

extern "C" fn cf_retain_imp(this: Id, _cmd: Sel) -> Id {
    cf_retain(this.cast()).cast_mut().cast()
}

extern "C" fn cf_release_imp(this: Id, _cmd: Sel) {
    cf_release(this.cast());
}

extern "C" fn nsstring_init_with_bytes(
    _this: Id,
    _cmd: Sel,
    bytes: *const u8,
    len: usize,
    encoding: usize,
) -> Id {
    if bytes.is_null() || len == 0 {
        return cfstring_from_str("").cast_mut().cast();
    }
    let slice = unsafe { std::slice::from_raw_parts(bytes, len) };
    // NSUTF16LittleEndianStringEncoding = 0x94000100, NSUTF16StringEncoding = 10
    let text = if encoding == 0x9400_0100 || encoding == 10 {
        let u16s: Vec<u16> = slice
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&u16s)
    } else if encoding == 0x9000_0100 {
        let u16s: Vec<u16> = slice
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&u16s)
    } else {
        String::from_utf8_lossy(slice).into_owned()
    };
    cfstring_from_str(&text).cast_mut().cast()
}

extern "C" fn nsstring_init_with_bytes_no_copy(
    this: Id,
    cmd: Sel,
    bytes: *mut u8,
    len: usize,
    encoding: usize,
    free_when_done: bool,
) -> Id {
    let out = nsstring_init_with_bytes(this, cmd, bytes, len, encoding);
    if free_when_done && !bytes.is_null() {
        unsafe { libc::free(bytes.cast()) };
    }
    out
}

extern "C" fn nsstring_data_using_encoding(this: Id, _cmd: Sel, encoding: usize) -> Id {
    let Some(s) = cfstring_to_rust(this.cast()) else {
        return ptr::null_mut();
    };
    let bytes: Vec<u8> = match encoding {
        // NSASCIIStringEncoding (1), NSUTF8StringEncoding (4), NSISOLatin1StringEncoding (5)
        1 | 4 | 5 => s.into_bytes(),
        // NSUnicodeStringEncoding (10) / NSUTF16LittleEndianStringEncoding (0x94000100)
        10 | 0x9400_0100 => s.encode_utf16().flat_map(u16::to_le_bytes).collect(),
        // NSUTF16BigEndianStringEncoding (0x90000100)
        0x9000_0100 => s.encode_utf16().flat_map(u16::to_be_bytes).collect(),
        // NSUTF32LittleEndianStringEncoding (0x9c000100) / NSUTF32StringEncoding (0x8c000100)
        0x8c00_0100 | 0x9c00_0100 => s.chars().flat_map(|c| (c as u32).to_le_bytes()).collect(),
        // NSUTF32BigEndianStringEncoding (0x98000100)
        0x9800_0100 => s.chars().flat_map(|c| (c as u32).to_be_bytes()).collect(),
        _ => s.into_bytes(),
    };
    unsafe { cf_data_create(ptr::null(), bytes.as_ptr(), bytes.len() as isize) }
        .cast_mut()
        .cast()
}

extern "C" fn nsstring_data_using_encoding_lossy(
    this: Id,
    cmd: Sel,
    encoding: usize,
    _lossy: bool,
) -> Id {
    nsstring_data_using_encoding(this, cmd, encoding)
}

extern "C" fn nsstring_string_with_format(_cls: Id, _cmd: Sel, fmt: Id) -> Id {
    if fmt.is_null() {
        return cfstring_from_str("").cast_mut().cast();
    }
    cf_retain(fmt.cast()).cast_mut().cast()
}

extern "C" fn nsstring_trim_chars_in_set(this: Id, _cmd: Sel, _charset: Id) -> Id {
    let s = cfstring_to_rust(this.cast()).unwrap_or_default();
    cfstring_from_str(s.trim()).cast_mut().cast()
}

fn register_nsstring() {
    let inst: &[(&str, usize)] = &[
        (
            "initWithUTF8String:",
            nsstring_init_with_utf8 as *const () as usize,
        ),
        (
            "initWithBytes:length:encoding:",
            nsstring_init_with_bytes as *const () as usize,
        ),
        (
            "initWithBytesNoCopy:length:encoding:freeWhenDone:",
            nsstring_init_with_bytes_no_copy as *const () as usize,
        ),
        ("UTF8String", nsstring_utf8_string as *const () as usize),
        ("length", nsstring_length as *const () as usize),
        (
            "isEqualToString:",
            nsstring_is_equal_to_string as *const () as usize,
        ),
        (
            "isEqual:",
            nsstring_is_equal_to_string as *const () as usize,
        ),
        (
            "stringByAppendingString:",
            nsstring_string_by_appending_string as *const () as usize,
        ),
        (
            "stringByTrimmingCharactersInSet:",
            nsstring_trim_chars_in_set as *const () as usize,
        ),
        (
            "dataUsingEncoding:",
            nsstring_data_using_encoding as *const () as usize,
        ),
        (
            "dataUsingEncoding:allowLossyConversion:",
            nsstring_data_using_encoding_lossy as *const () as usize,
        ),
        ("description", nsstring_description as *const () as usize),
        ("copy", cf_retain_imp as *const () as usize),
        ("copyWithZone:", cf_retain_imp as *const () as usize),
        ("retain", cf_retain_imp as *const () as usize),
        ("release", cf_release_imp as *const () as usize),
    ];
    let cls: &[(&str, usize)] = &[
        (
            "pathWithComponents:",
            nsstring_path_with_components as *const () as usize,
        ),
        (
            "stringWithUTF8String:",
            nsstring_string_with_utf8 as *const () as usize,
        ),
        (
            "stringWithFormat:",
            nsstring_string_with_format as *const () as usize,
        ),
    ];

    register_native_class("NSString", Some("NSObject"), 64, inst, cls);
    register_native_class("NSMutableString", Some("NSString"), 64, inst, cls);
    register_native_class("__NSCFString", Some("NSString"), 64, inst, cls);
    register_native_class("__NSCFConstantString", Some("NSString"), 64, inst, cls);

    // Wire `CF_CONSTANT_STRING_CLASS_REF` ISA & methods so `@"literal"` responds to NSString methods!
    let const_cls_ptr = &raw mut CF_CONSTANT_STRING_CLASS_REF;
    let ns_str_cls = unsafe { unloved_objc::objc_get_class(c"NSString".as_ptr()) };
    // SAFETY: Setting superclass of `CF_CONSTANT_STRING_CLASS_REF` to `NSString`.
    unsafe {
        (*const_cls_ptr).superclass = ns_str_cls;
    }
    for &(name, imp) in inst {
        let sel = sel_register_name(CString::new(name).unwrap().as_ptr());
        class_add_method(const_cls_ptr, sel, imp, ptr::null());
    }
}

// ---- NSArray / NSMutableArray ----

extern "C" fn nsarray_empty(_cls: Id, _cmd: Sel) -> Id {
    unsafe { cf_array_create(ptr::null(), ptr::null(), 0, ptr::null()) }
        .cast_mut()
        .cast()
}

extern "C" fn nsarray_mutable(_cls: Id, _cmd: Sel) -> Id {
    cf_array_create_mutable(ptr::null(), 0, ptr::null()).cast()
}

extern "C" fn nsarray_count(this: Id, _cmd: Sel) -> usize {
    cf_array_get_count(this.cast()).max(0) as usize
}

extern "C" fn nsarray_object_at_index(this: Id, _cmd: Sel, idx: usize) -> Id {
    cf_array_get_value_at_index(this.cast(), idx as isize)
        .cast_mut()
        .cast()
}

extern "C" fn nsarray_add_object(this: Id, _cmd: Sel, obj: Id) {
    cf_array_append_value(this.cast(), obj.cast());
}

extern "C" fn nsarray_first_object(this: Id, _cmd: Sel) -> Id {
    if nsarray_count(this, ptr::null()) == 0 {
        return ptr::null_mut();
    }
    nsarray_object_at_index(this, ptr::null(), 0)
}

extern "C" fn nsarray_with_objects_count(
    _cls: Id,
    _cmd: Sel,
    objects: *const Id,
    count: usize,
) -> Id {
    if objects.is_null() || count == 0 {
        return unsafe { cf_array_create(ptr::null(), ptr::null(), 0, ptr::null()) }
            .cast_mut()
            .cast();
    }
    // SAFETY: caller passes `count` Id values.
    let slice =
        unsafe { std::slice::from_raw_parts(objects.cast::<*const std::ffi::c_void>(), count) };
    unsafe { cf_array_create(ptr::null(), slice.as_ptr(), count as isize, ptr::null()) }
        .cast_mut()
        .cast()
}

extern "C" fn nsarray_next_object(this: Id, _cmd: Sel) -> Id {
    static NEXT_STATE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<usize, usize>>,
    > = std::sync::OnceLock::new();
    let store = NEXT_STATE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let mut guard = store.lock().unwrap();
    let cur = guard.entry(this as usize).or_insert(0);
    let total = nsarray_count(this, ptr::null());
    if *cur >= total {
        return ptr::null_mut();
    }
    let item = nsarray_object_at_index(this, ptr::null(), *cur);
    *cur += 1;
    item
}

extern "C" fn nsarray_object_enumerator(this: Id, _cmd: Sel) -> Id {
    let count = nsarray_count(this, ptr::null());
    if count == 0 {
        return unsafe { cf_array_create(ptr::null(), ptr::null(), 0, ptr::null()) }
            .cast_mut()
            .cast();
    }
    let values: Vec<*const std::ffi::c_void> = (0..count)
        .map(|i| nsarray_object_at_index(this, ptr::null(), i) as *const std::ffi::c_void)
        .collect();
    unsafe { cf_array_create(ptr::null(), values.as_ptr(), count as isize, ptr::null()) }
        .cast_mut()
        .cast()
}

#[repr(C)]
struct NSFastEnumerationState {
    state: usize,
    items_ptr: *mut Id,
    mutations_ptr: *const usize,
    extra: [usize; 5],
}

static FAST_ENUM_MUTATION_SENTINEL: usize = 0;

extern "C" fn nsarray_count_by_enumerating(
    this: Id,
    _cmd: Sel,
    state: *mut NSFastEnumerationState,
    buffer: *mut Id,
    len: usize,
) -> usize {
    if state.is_null() || buffer.is_null() || len == 0 {
        return 0;
    }
    let total = nsarray_count(this, ptr::null());
    // SAFETY: Caller passes a valid state struct and buffer of `len` Id slots.
    let st = unsafe { &mut *state };
    if st.state >= total {
        return 0;
    }
    let n = (total - st.state).min(len);
    for i in 0..n {
        // SAFETY: buffer has at least `len` slots.
        unsafe {
            *buffer.add(i) = nsarray_object_at_index(this, ptr::null(), st.state + i);
        }
    }
    st.state += n;
    st.items_ptr = buffer;
    st.mutations_ptr = &raw const FAST_ENUM_MUTATION_SENTINEL;
    n
}

extern "C" fn nsarray_init(_this: Id, _cmd: Sel) -> Id {
    cf_array_create_mutable(ptr::null(), 0, ptr::null()).cast()
}

extern "C" fn nsarray_set_object_at_indexed_subscript(this: Id, _cmd: Sel, obj: Id, idx: usize) {
    if this.is_null() {
        return;
    }
    if let Some(unloved_corefoundation::CfPayload::Array(v)) =
        unsafe { unloved_corefoundation::cf_payload_mut(this.cast()) }
    {
        if idx < v.len() {
            v[idx] = obj as usize;
        } else if idx == v.len() {
            v.push(obj as usize);
        } else {
            v.resize(idx, 0);
            v.push(obj as usize);
        }
    }
}

extern "C" fn nsarray_remove_object_at_index(this: Id, _cmd: Sel, idx: usize) {
    if this.is_null() {
        return;
    }
    if let Some(unloved_corefoundation::CfPayload::Array(v)) =
        unsafe { unloved_corefoundation::cf_payload_mut(this.cast()) }
    {
        if idx < v.len() {
            v.remove(idx);
        }
    }
}

extern "C" fn nsarray_remove_all_objects(this: Id, _cmd: Sel) {
    if this.is_null() {
        return;
    }
    if let Some(unloved_corefoundation::CfPayload::Array(v)) =
        unsafe { unloved_corefoundation::cf_payload_mut(this.cast()) }
    {
        v.clear();
    }
}

extern "C" fn nsarray_remove_last_object(this: Id, _cmd: Sel) {
    if this.is_null() {
        return;
    }
    if let Some(unloved_corefoundation::CfPayload::Array(v)) =
        unsafe { unloved_corefoundation::cf_payload_mut(this.cast()) }
    {
        let _ = v.pop();
    }
}

extern "C" fn nsarray_last_object(this: Id, _cmd: Sel) -> Id {
    if this.is_null() {
        return ptr::null_mut();
    }
    if let Some(unloved_corefoundation::CfPayload::Array(v)) =
        unsafe { unloved_corefoundation::cf_payload_ref(this.cast()) }
    {
        return v.last().copied().unwrap_or(0) as Id;
    }
    ptr::null_mut()
}

extern "C" fn nsarray_insert_object_at_index(this: Id, _cmd: Sel, obj: Id, idx: usize) {
    if this.is_null() {
        return;
    }
    if let Some(unloved_corefoundation::CfPayload::Array(v)) =
        unsafe { unloved_corefoundation::cf_payload_mut(this.cast()) }
    {
        let pos = idx.min(v.len());
        v.insert(pos, obj as usize);
    }
}

extern "C" fn nsarray_init_with_capacity(_this: Id, _cmd: Sel, _cap: usize) -> Id {
    cf_array_create_mutable(ptr::null(), 0, ptr::null()).cast()
}

fn register_nsarray() {
    let inst: &[(&str, usize)] = &[
        ("init", nsarray_init as *const () as usize),
        (
            "initWithCapacity:",
            nsarray_init_with_capacity as *const () as usize,
        ),
        (
            "setObject:atIndexedSubscript:",
            nsarray_set_object_at_indexed_subscript as *const () as usize,
        ),
        (
            "countByEnumeratingWithState:objects:count:",
            nsarray_count_by_enumerating as *const () as usize,
        ),
        ("count", nsarray_count as *const () as usize),
        ("firstObject", nsarray_first_object as *const () as usize),
        ("nextObject", nsarray_next_object as *const () as usize),
        (
            "subarrayWithRange:",
            nsarray_subarray_with_range as *const () as usize,
        ),
        (
            "objectEnumerator",
            nsarray_object_enumerator as *const () as usize,
        ),
        (
            "objectAtIndex:",
            nsarray_object_at_index as *const () as usize,
        ),
        (
            "objectAtIndexedSubscript:",
            nsarray_object_at_index as *const () as usize,
        ),
        ("addObject:", nsarray_add_object as *const () as usize),
        (
            "insertObject:atIndex:",
            nsarray_insert_object_at_index as *const () as usize,
        ),
        (
            "removeObjectAtIndex:",
            nsarray_remove_object_at_index as *const () as usize,
        ),
        (
            "removeAllObjects",
            nsarray_remove_all_objects as *const () as usize,
        ),
        (
            "removeLastObject",
            nsarray_remove_last_object as *const () as usize,
        ),
        ("lastObject", nsarray_last_object as *const () as usize),
        ("retain", cf_retain_imp as *const () as usize),
        ("release", cf_release_imp as *const () as usize),
    ];
    let cls: &[(&str, usize)] = &[
        ("array", nsarray_empty as *const () as usize),
        (
            "arrayWithObjects:count:",
            nsarray_with_objects_count as *const () as usize,
        ),
    ];
    register_native_class("NSArray", Some("NSObject"), 64, inst, cls);
    register_native_class(
        "NSMutableArray",
        Some("NSArray"),
        64,
        inst,
        &[("array", nsarray_mutable as *const () as usize)],
    );
    register_native_class("__NSCFArray", Some("NSMutableArray"), 64, inst, cls);
}

// ---- NSDictionary / NSMutableDictionary ----

extern "C" fn nsdict_mutable(_cls: Id, _cmd: Sel) -> Id {
    cf_dictionary_create_mutable(ptr::null(), 0, ptr::null(), ptr::null()).cast()
}

extern "C" fn nsdict_init(_this: Id, _cmd: Sel) -> Id {
    cf_dictionary_create_mutable(ptr::null(), 0, ptr::null(), ptr::null()).cast()
}

extern "C" fn nsdict_init_with_capacity(_this: Id, _cmd: Sel, cap: usize) -> Id {
    cf_dictionary_create_mutable(ptr::null(), cap as isize, ptr::null(), ptr::null()).cast()
}

extern "C" fn nsdict_init_with_dictionary(_this: Id, _cmd: Sel, other: Id) -> Id {
    let dict = cf_dictionary_create_mutable(ptr::null(), 0, ptr::null(), ptr::null());
    if !other.is_null() {
        let entries: Vec<(String, usize)> =
            match unsafe { unloved_corefoundation::cf_payload_ref(other.cast()) } {
                Some(unloved_corefoundation::CfPayload::Dictionary(map)) => {
                    map.iter().map(|(k, &v)| (k.clone(), v)).collect()
                }
                _ => Vec::new(),
            };
        for (k, v) in entries {
            let kref = cfstring_from_str(&k);
            cf_dictionary_set_value(dict, kref.cast(), v as *const c_void);
        }
    }
    dict.cast()
}

extern "C" fn nsdict_with_dictionary(cls: Id, _cmd: Sel, other: Id) -> Id {
    nsdict_init_with_dictionary(cls, ptr::null(), other)
}

extern "C" fn nsdict_init_with_contents_of_file(_this: Id, _cmd: Sel, path: Id) -> Id {
    let p = cfstring_to_rust(path.cast()).unwrap_or_default();
    plist::parse_plist_file(std::path::Path::new(&p)).unwrap_or(ptr::null_mut())
}

extern "C" fn nsdict_with_contents_of_file(_cls: Id, _cmd: Sel, path: Id) -> Id {
    nsdict_init_with_contents_of_file(_cls, ptr::null(), path)
}

extern "C" fn nsdict_count(this: Id, _cmd: Sel) -> usize {
    cf_dictionary_get_count(this.cast()).max(0) as usize
}

extern "C" fn nsdict_object_for_key(this: Id, _cmd: Sel, key: Id) -> Id {
    cf_dictionary_get_value(this.cast(), key.cast())
        .cast_mut()
        .cast()
}

extern "C" fn nsdict_set_object_for_key(this: Id, _cmd: Sel, obj: Id, key: Id) {
    cf_dictionary_set_value(this.cast(), key.cast(), obj.cast());
}

extern "C" fn nsdict_set_value_for_key(this: Id, _cmd: Sel, val: Id, key: Id) {
    if val.is_null() {
        unloved_corefoundation::cf_dictionary_remove_value(this.cast(), key.cast());
    } else {
        cf_dictionary_set_value(this.cast(), key.cast(), val.cast());
    }
}

extern "C" fn nsdict_remove_object_for_key(this: Id, _cmd: Sel, key: Id) {
    unloved_corefoundation::cf_dictionary_remove_value(this.cast(), key.cast());
}

extern "C" fn nsdict_remove_all_objects(this: Id, _cmd: Sel) {
    unloved_corefoundation::cf_dictionary_remove_all_values(this.cast());
}

extern "C" fn nsdict_all_keys(this: Id, _cmd: Sel) -> Id {
    let mut keys: Vec<*const std::ffi::c_void> = Vec::new();
    if let Some(unloved_corefoundation::CfPayload::Dictionary(map)) =
        unsafe { unloved_corefoundation::cf_payload_ref(this.cast()) }
    {
        let strs: Vec<Id> = map
            .keys()
            .map(|k| cfstring_from_str(k).cast_mut().cast())
            .collect();
        for s in &strs {
            keys.push((*s).cast());
        }
        std::mem::forget(strs);
    }
    unsafe { cf_array_create(ptr::null(), keys.as_ptr(), keys.len() as isize, ptr::null()) }
        .cast_mut()
        .cast()
}

extern "C" fn nsdict_with_objects_for_keys_count(
    _cls: Id,
    _cmd: Sel,
    objects: *const Id,
    keys: *const Id,
    count: usize,
) -> Id {
    let dict = cf_dictionary_create_mutable(ptr::null(), count as isize, ptr::null(), ptr::null());
    if !objects.is_null() && !keys.is_null() {
        for i in 0..count {
            let k = unsafe { *keys.add(i) };
            let v = unsafe { *objects.add(i) };
            if !k.is_null() && !v.is_null() {
                cf_dictionary_set_value(dict, k.cast(), v.cast());
            }
        }
    }
    dict.cast()
}

#[repr(C)]
struct FoundationBlock {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: Option<unsafe extern "C" fn(*mut c_void, Id, Id, *mut u8)>,
}

extern "C" fn nsdict_enumerate_keys_and_objects_using_block(
    this: Id,
    _cmd: Sel,
    block: *mut c_void,
) {
    if block.is_null() {
        return;
    }
    let invoke = unsafe { (*(block as *const FoundationBlock)).invoke };
    let Some(invoke) = invoke else { return };
    let entries: Vec<(Id, Id)> = {
        let guard = unsafe { unloved_corefoundation::cf_payload_ref(this.cast()) };
        match guard {
            Some(unloved_corefoundation::CfPayload::Dictionary(map)) => map
                .iter()
                .map(|(k, &v)| (cfstring_from_str(k).cast_mut().cast(), v as Id))
                .collect(),
            _ => Vec::new(),
        }
    };
    let mut stop = 0u8;
    for (key, value) in entries {
        // SAFETY: Caller provides a valid ObjC Block taking (key, value, BOOL*).
        unsafe { invoke(block, key, value, &raw mut stop) };
        if stop != 0 {
            break;
        }
    }
}

extern "C" fn nsarray_subarray_with_range(this: Id, _cmd: Sel, loc: usize, len: usize) -> Id {
    let count = nsarray_count(this, ptr::null());
    let end = loc.saturating_add(len).min(count);
    if loc >= count || end <= loc {
        return unsafe { cf_array_create(ptr::null(), ptr::null(), 0, ptr::null()) }
            .cast_mut()
            .cast();
    }
    let items: Vec<*const c_void> = (loc..end)
        .map(|i| nsarray_object_at_index(this, ptr::null(), i) as *const c_void)
        .collect();
    unsafe {
        cf_array_create(
            ptr::null(),
            items.as_ptr(),
            items.len() as isize,
            ptr::null(),
        )
    }
    .cast_mut()
    .cast()
}

extern "C" fn nsdict_file_modification_date(this: Id, _cmd: Sel) -> Id {
    nsdict_object_for_key(
        this,
        ptr::null(),
        cfstring_from_str("NSFileModificationDate")
            .cast_mut()
            .cast(),
    )
}

extern "C" fn nsdict_file_creation_date(this: Id, _cmd: Sel) -> Id {
    nsdict_object_for_key(
        this,
        ptr::null(),
        cfstring_from_str("NSFileCreationDate").cast_mut().cast(),
    )
}

extern "C" fn nsdict_file_size(this: Id, _cmd: Sel) -> u64 {
    let n = nsdict_object_for_key(
        this,
        ptr::null(),
        cfstring_from_str("NSFileSize").cast_mut().cast(),
    );
    if n.is_null() {
        return 0;
    }
    let mut out: i64 = 0;
    unsafe { unloved_corefoundation::cf_number_get_value(n.cast(), 4, (&raw mut out).cast()) };
    out.max(0) as u64
}

fn register_nsdictionary() {
    let inst: &[(&str, usize)] = &[
        ("init", nsdict_init as *const () as usize),
        (
            "initWithCapacity:",
            nsdict_init_with_capacity as *const () as usize,
        ),
        (
            "initWithDictionary:",
            nsdict_init_with_dictionary as *const () as usize,
        ),
        (
            "initWithContentsOfFile:",
            nsdict_init_with_contents_of_file as *const () as usize,
        ),
        (
            "fileModificationDate",
            nsdict_file_modification_date as *const () as usize,
        ),
        (
            "fileCreationDate",
            nsdict_file_creation_date as *const () as usize,
        ),
        ("fileSize", nsdict_file_size as *const () as usize),
        ("count", nsdict_count as *const () as usize),
        ("objectForKey:", nsdict_object_for_key as *const () as usize),
        (
            "objectForKeyedSubscript:",
            nsdict_object_for_key as *const () as usize,
        ),
        (
            "__swift_objectForKeyedSubscript:",
            nsdict_object_for_key as *const () as usize,
        ),
        (
            "setObject:forKey:",
            nsdict_set_object_for_key as *const () as usize,
        ),
        (
            "setValue:forKey:",
            nsdict_set_value_for_key as *const () as usize,
        ),
        ("valueForKey:", nsdict_object_for_key as *const () as usize),
        (
            "setObject:forKeyedSubscript:",
            nsdict_set_object_for_key as *const () as usize,
        ),
        (
            "removeObjectForKey:",
            nsdict_remove_object_for_key as *const () as usize,
        ),
        (
            "removeAllObjects",
            nsdict_remove_all_objects as *const () as usize,
        ),
        (
            "enumerateKeysAndObjectsUsingBlock:",
            nsdict_enumerate_keys_and_objects_using_block as *const () as usize,
        ),
        ("allKeys", nsdict_all_keys as *const () as usize),
        ("retain", cf_retain_imp as *const () as usize),
        ("release", cf_release_imp as *const () as usize),
    ];
    let cls: &[(&str, usize)] = &[
        ("dictionary", nsdict_mutable as *const () as usize),
        (
            "dictionaryWithDictionary:",
            nsdict_with_dictionary as *const () as usize,
        ),
        (
            "dictionaryWithObjects:forKeys:count:",
            nsdict_with_objects_for_keys_count as *const () as usize,
        ),
        (
            "dictionaryWithContentsOfFile:",
            nsdict_with_contents_of_file as *const () as usize,
        ),
    ];
    register_native_class("NSDictionary", Some("NSObject"), 64, inst, cls);
    register_native_class("NSMutableDictionary", Some("NSDictionary"), 64, inst, cls);
    register_native_class(
        "__NSCFDictionary",
        Some("NSMutableDictionary"),
        64,
        inst,
        cls,
    );
}

// ---- NSData ----

extern "C" fn nsdata_with_bytes(_cls: Id, _cmd: Sel, bytes: *const u8, len: usize) -> Id {
    unsafe { cf_data_create(ptr::null(), bytes, len as isize) }
        .cast_mut()
        .cast()
}

extern "C" fn nsdata_with_bytes_no_copy_free(
    _cls: Id,
    _cmd: Sel,
    bytes: *mut u8,
    len: usize,
    free_when_done: bool,
) -> Id {
    let data = unsafe { cf_data_create(ptr::null(), bytes, len as isize) }
        .cast_mut()
        .cast();
    if free_when_done && !bytes.is_null() {
        // SAFETY: Data was copied into `CFData`; caller transferred ownership of `bytes`.
        unsafe { libc::free(bytes.cast()) };
    }
    data
}

extern "C" fn nsdata_with_bytes_no_copy(_cls: Id, _cmd: Sel, bytes: *mut u8, len: usize) -> Id {
    nsdata_with_bytes_no_copy_free(ptr::null_mut(), ptr::null(), bytes, len, true)
}

extern "C" fn nsdata_length(this: Id, _cmd: Sel) -> usize {
    cf_data_get_length(this.cast()).max(0) as usize
}

extern "C" fn nsdata_bytes(this: Id, _cmd: Sel) -> *const u8 {
    cf_data_get_byte_ptr(this.cast())
}

extern "C" fn nsdata_init(_this: Id, _cmd: Sel) -> Id {
    unloved_corefoundation::cf_data_create_mutable(ptr::null(), 0).cast()
}

extern "C" fn nsdata_with_capacity(_cls: Id, _cmd: Sel, capacity: usize) -> Id {
    unloved_corefoundation::cf_data_create_mutable(ptr::null(), capacity as isize).cast()
}

extern "C" fn nsdata_with_length(_cls: Id, _cmd: Sel, length: usize) -> Id {
    let buf = vec![0u8; length];
    unsafe { cf_data_create(ptr::null(), buf.as_ptr(), length as isize) }
        .cast_mut()
        .cast()
}

extern "C" fn nsdata_init_with_capacity(_this: Id, _cmd: Sel, capacity: usize) -> Id {
    unloved_corefoundation::cf_data_create_mutable(ptr::null(), capacity as isize).cast()
}

extern "C" fn nsdata_init_with_length(_this: Id, _cmd: Sel, length: usize) -> Id {
    nsdata_with_length(ptr::null_mut(), ptr::null(), length)
}

extern "C" fn nsdata_init_with_bytes(_this: Id, _cmd: Sel, bytes: *const u8, len: usize) -> Id {
    nsdata_with_bytes(ptr::null_mut(), ptr::null(), bytes, len)
}

extern "C" fn nsdata_get_bytes_length(this: Id, _cmd: Sel, buffer: *mut u8, length: usize) {
    if buffer.is_null() || length == 0 {
        return;
    }
    let src = cf_data_get_byte_ptr(this.cast());
    let avail = cf_data_get_length(this.cast()).max(0) as usize;
    let n = avail.min(length);
    if !src.is_null() && n > 0 {
        unsafe { ptr::copy_nonoverlapping(src, buffer, n) };
    }
}

extern "C" fn nsdata_get_bytes_range(
    this: Id,
    _cmd: Sel,
    buffer: *mut u8,
    location: usize,
    length: usize,
) {
    if buffer.is_null() || length == 0 {
        return;
    }
    let src = cf_data_get_byte_ptr(this.cast());
    let avail = cf_data_get_length(this.cast()).max(0) as usize;
    if src.is_null() || location >= avail {
        return;
    }
    let n = (avail - location).min(length);
    unsafe { ptr::copy_nonoverlapping(src.add(location), buffer, n) };
}

extern "C" fn nsdata_append_bytes(this: Id, _cmd: Sel, bytes: *const u8, length: usize) {
    unsafe { unloved_corefoundation::cf_data_append_bytes(this.cast(), bytes, length as isize) };
}

extern "C" fn nsdata_append_data(this: Id, _cmd: Sel, other: Id) {
    if other.is_null() {
        return;
    }
    let ptr = cf_data_get_byte_ptr(other.cast());
    let len = cf_data_get_length(other.cast());
    if !ptr.is_null() && len > 0 {
        unsafe { unloved_corefoundation::cf_data_append_bytes(this.cast(), ptr, len) };
    }
}

extern "C" fn nsdata_mutable_bytes(this: Id, _cmd: Sel) -> *mut u8 {
    if let Some(unloved_corefoundation::CfPayload::Data(vec)) =
        unsafe { unloved_corefoundation::cf_payload_mut(this.cast()) }
    {
        return vec.as_mut_ptr();
    }
    ptr::null_mut()
}

extern "C" fn nsdata_set_length(this: Id, _cmd: Sel, length: usize) {
    if let Some(unloved_corefoundation::CfPayload::Data(vec)) =
        unsafe { unloved_corefoundation::cf_payload_mut(this.cast()) }
    {
        vec.resize(length, 0);
    }
}

extern "C" fn nsdata_increase_length_by(this: Id, _cmd: Sel, extra: usize) {
    if let Some(unloved_corefoundation::CfPayload::Data(vec)) =
        unsafe { unloved_corefoundation::cf_payload_mut(this.cast()) }
    {
        vec.resize(vec.len().saturating_add(extra), 0);
    }
}

extern "C" fn nsdata_subdata_with_range(this: Id, _cmd: Sel, location: usize, length: usize) -> Id {
    let src = cf_data_get_byte_ptr(this.cast());
    let avail = cf_data_get_length(this.cast()).max(0) as usize;
    if src.is_null() || location >= avail || length == 0 {
        return unsafe { cf_data_create(ptr::null(), ptr::null(), 0) }
            .cast_mut()
            .cast();
    }
    let n = (avail - location).min(length);
    unsafe { cf_data_create(ptr::null(), src.add(location), n as isize) }
        .cast_mut()
        .cast()
}

fn register_nsdata() {
    let inst: &[(&str, usize)] = &[
        ("init", nsdata_init as *const () as usize),
        (
            "initWithCapacity:",
            nsdata_init_with_capacity as *const () as usize,
        ),
        (
            "initWithLength:",
            nsdata_init_with_length as *const () as usize,
        ),
        (
            "initWithBytes:length:",
            nsdata_init_with_bytes as *const () as usize,
        ),
        (
            "initWithBytesNoCopy:length:",
            nsdata_with_bytes_no_copy as *const () as usize,
        ),
        (
            "initWithBytesNoCopy:length:freeWhenDone:",
            nsdata_with_bytes_no_copy_free as *const () as usize,
        ),
        ("length", nsdata_length as *const () as usize),
        ("bytes", nsdata_bytes as *const () as usize),
        ("mutableBytes", nsdata_mutable_bytes as *const () as usize),
        (
            "getBytes:length:",
            nsdata_get_bytes_length as *const () as usize,
        ),
        (
            "getBytes:range:",
            nsdata_get_bytes_range as *const () as usize,
        ),
        (
            "appendBytes:length:",
            nsdata_append_bytes as *const () as usize,
        ),
        ("appendData:", nsdata_append_data as *const () as usize),
        ("setLength:", nsdata_set_length as *const () as usize),
        (
            "increaseLengthBy:",
            nsdata_increase_length_by as *const () as usize,
        ),
        (
            "subdataWithRange:",
            nsdata_subdata_with_range as *const () as usize,
        ),
        ("retain", cf_retain_imp as *const () as usize),
        ("release", cf_release_imp as *const () as usize),
    ];
    let cls: &[(&str, usize)] = &[
        ("data", nsdata_init as *const () as usize),
        (
            "dataWithCapacity:",
            nsdata_with_capacity as *const () as usize,
        ),
        ("dataWithLength:", nsdata_with_length as *const () as usize),
        (
            "dataWithBytes:length:",
            nsdata_with_bytes as *const () as usize,
        ),
        (
            "dataWithBytesNoCopy:length:",
            nsdata_with_bytes_no_copy as *const () as usize,
        ),
        (
            "dataWithBytesNoCopy:length:freeWhenDone:",
            nsdata_with_bytes_no_copy_free as *const () as usize,
        ),
    ];
    register_native_class("NSData", Some("NSObject"), 64, inst, cls);
    register_native_class("NSMutableData", Some("NSData"), 64, inst, cls);
    register_native_class("__NSCFData", Some("NSMutableData"), 64, inst, cls);
}

// ---- NSNumber ----

extern "C" fn nsnumber_with_int(_cls: Id, _cmd: Sel, v: i32) -> Id {
    let n = i64::from(v);
    unsafe { unloved_corefoundation::cf_number_create(ptr::null(), 3, (&raw const n).cast()) }
        .cast_mut()
        .cast()
}

extern "C" fn nsnumber_with_integer(_cls: Id, _cmd: Sel, v: isize) -> Id {
    let n = v as i64;
    unsafe { unloved_corefoundation::cf_number_create(ptr::null(), 4, (&raw const n).cast()) }
        .cast_mut()
        .cast()
}

extern "C" fn nsnumber_with_uint(_cls: Id, _cmd: Sel, v: u32) -> Id {
    let n = i64::from(v);
    unsafe { unloved_corefoundation::cf_number_create(ptr::null(), 4, (&raw const n).cast()) }
        .cast_mut()
        .cast()
}

extern "C" fn nsnumber_with_bool(_cls: Id, _cmd: Sel, v: bool) -> Id {
    // JSON consumers (Flutter's PlatformDispatcher locale settings) require a real
    // boolean, so route through the kCFBooleanTrue/False singletons.
    unloved_corefoundation::bool_singleton(v).cast_mut().cast()
}

extern "C" fn nsnumber_with_float(_cls: Id, _cmd: Sel, v: f32) -> Id {
    let d = f64::from(v);
    unsafe { unloved_corefoundation::cf_number_create(ptr::null(), 13, (&raw const d).cast()) }
        .cast_mut()
        .cast()
}

extern "C" fn nsnumber_with_double(_cls: Id, _cmd: Sel, v: f64) -> Id {
    unsafe { unloved_corefoundation::cf_number_create(ptr::null(), 13, (&raw const v).cast()) }
        .cast_mut()
        .cast()
}

extern "C" fn nsnumber_double_value(this: Id, _cmd: Sel) -> f64 {
    let mut out: f64 = 0.0;
    unsafe {
        unloved_corefoundation::cf_number_get_value(this.cast(), 13, (&raw mut out).cast());
    }
    out
}

extern "C" fn nsnumber_float_value(this: Id, _cmd: Sel) -> f32 {
    nsnumber_double_value(this, ptr::null()) as f32
}

extern "C" fn nsnumber_char_value(this: Id, _cmd: Sel) -> i8 {
    nsnumber_int_value(this, ptr::null()) as i8
}

extern "C" fn nsnumber_string_value(this: Id, _cmd: Sel) -> Id {
    let text = match unsafe { unloved_corefoundation::cf_payload_ref(this.cast()) } {
        Some(unloved_corefoundation::CfPayload::Boolean(b)) => {
            if *b {
                "1".to_string()
            } else {
                "0".to_string()
            }
        }
        Some(unloved_corefoundation::CfPayload::NumberI64(v)) => v.to_string(),
        Some(unloved_corefoundation::CfPayload::NumberF64(v)) => v.to_string(),
        _ => "0".to_string(),
    };
    cfstring_from_str(&text).cast_mut().cast()
}

extern "C" fn nsnumber_objc_type(this: Id, _cmd: Sel) -> *const std::ffi::c_char {
    match unsafe { unloved_corefoundation::cf_payload_ref(this.cast()) } {
        Some(unloved_corefoundation::CfPayload::Boolean(_)) => c"c".as_ptr(),
        Some(unloved_corefoundation::CfPayload::NumberF64(_)) => c"d".as_ptr(),
        _ => c"q".as_ptr(),
    }
}

extern "C" fn nsnumber_is_equal_to_number(this: Id, _cmd: Sel, other: Id) -> bool {
    if this == other {
        return true;
    }
    if other.is_null() {
        return false;
    }
    match unsafe {
        (
            unloved_corefoundation::cf_payload_ref(this.cast()),
            unloved_corefoundation::cf_payload_ref(other.cast()),
        )
    } {
        (
            Some(unloved_corefoundation::CfPayload::Boolean(a)),
            Some(unloved_corefoundation::CfPayload::Boolean(b)),
        ) => a == b,
        (
            Some(unloved_corefoundation::CfPayload::NumberI64(a)),
            Some(unloved_corefoundation::CfPayload::NumberI64(b)),
        ) => a == b,
        (
            Some(unloved_corefoundation::CfPayload::NumberF64(a)),
            Some(unloved_corefoundation::CfPayload::NumberF64(b)),
        ) => a == b,
        _ => nsnumber_double_value(this, ptr::null()) == nsnumber_double_value(other, ptr::null()),
    }
}

extern "C" fn nsnumber_bool_value(this: Id, _cmd: Sel) -> i32 {
    match unsafe { unloved_corefoundation::cf_payload_ref(this.cast()) } {
        Some(unloved_corefoundation::CfPayload::Boolean(b)) => i32::from(*b),
        _ => nsnumber_int_value(this, ptr::null()),
    }
}

extern "C" fn nsnumber_int_value(this: Id, _cmd: Sel) -> i32 {
    let mut out: i32 = 0;
    unsafe {
        unloved_corefoundation::cf_number_get_value(this.cast(), 3, (&raw mut out).cast());
    }
    out
}

extern "C" fn nsnumber_integer_value(this: Id, _cmd: Sel) -> isize {
    let mut out: i64 = 0;
    unsafe {
        unloved_corefoundation::cf_number_get_value(this.cast(), 4, (&raw mut out).cast());
    }
    out as isize
}

fn register_nsnumber() {
    let inst: &[(&str, usize)] = &[
        ("intValue", nsnumber_int_value as *const () as usize),
        ("unsignedIntValue", nsnumber_int_value as *const () as usize),
        (
            "unsignedLongValue",
            nsnumber_integer_value as *const () as usize,
        ),
        ("integerValue", nsnumber_integer_value as *const () as usize),
        (
            "unsignedIntegerValue",
            nsnumber_integer_value as *const () as usize,
        ),
        (
            "longLongValue",
            nsnumber_integer_value as *const () as usize,
        ),
        (
            "unsignedLongLongValue",
            nsnumber_integer_value as *const () as usize,
        ),
        ("longValue", nsnumber_integer_value as *const () as usize),
        ("boolValue", nsnumber_bool_value as *const () as usize),
        ("doubleValue", nsnumber_double_value as *const () as usize),
        ("floatValue", nsnumber_float_value as *const () as usize),
        ("charValue", nsnumber_char_value as *const () as usize),
        ("stringValue", nsnumber_string_value as *const () as usize),
        ("objCType", nsnumber_objc_type as *const () as usize),
        (
            "isEqualToNumber:",
            nsnumber_is_equal_to_number as *const () as usize,
        ),
        ("retain", cf_retain_imp as *const () as usize),
        ("release", cf_release_imp as *const () as usize),
    ];
    let cls: &[(&str, usize)] = &[
        ("numberWithInt:", nsnumber_with_int as *const () as usize),
        (
            "numberWithUnsignedInt:",
            nsnumber_with_uint as *const () as usize,
        ),
        (
            "numberWithUnsignedShort:",
            nsnumber_with_uint as *const () as usize,
        ),
        (
            "numberWithUnsignedLongLong:",
            nsnumber_with_integer as *const () as usize,
        ),
        (
            "numberWithUnsignedChar:",
            nsnumber_with_uint as *const () as usize,
        ),
        ("numberWithShort:", nsnumber_with_int as *const () as usize),
        ("numberWithChar:", nsnumber_with_int as *const () as usize),
        (
            "numberWithFloat:",
            nsnumber_with_float as *const () as usize,
        ),
        (
            "numberWithInteger:",
            nsnumber_with_integer as *const () as usize,
        ),
        (
            "numberWithUnsignedInteger:",
            nsnumber_with_integer as *const () as usize,
        ),
        (
            "numberWithLong:",
            nsnumber_with_integer as *const () as usize,
        ),
        (
            "numberWithLongLong:",
            nsnumber_with_integer as *const () as usize,
        ),
        (
            "numberWithUnsignedLong:",
            nsnumber_with_integer as *const () as usize,
        ),
        ("numberWithBool:", nsnumber_with_bool as *const () as usize),
        (
            "numberWithDouble:",
            nsnumber_with_double as *const () as usize,
        ),
    ];
    register_native_class("NSNumber", Some("NSObject"), 64, inst, cls);
    register_native_class("__NSCFNumber", Some("NSNumber"), 64, inst, cls);
    register_native_class("__NSCFBoolean", Some("NSNumber"), 64, inst, cls);
}

// ---- NSURL, NSBundle, NSProcessInfo, NSFileManager, NSAutoreleasePool, NSRunLoop ----

extern "C" fn nsurl_file_url_with_path(_cls: Id, _cmd: Sel, path: Id) -> Id {
    unloved_corefoundation::cf_url_create_with_file_system_path(ptr::null(), path.cast(), 0, 0)
        .cast_mut()
        .cast()
}

extern "C" fn nsurl_path(this: Id, _cmd: Sel) -> Id {
    unloved_corefoundation::cf_url_copy_file_system_path(this.cast(), 0)
        .cast_mut()
        .cast()
}

static NSURL_CSTR_CACHE: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<usize, std::ffi::CString>>,
> = std::sync::OnceLock::new();

extern "C" fn nsurl_file_system_representation(this: Id, _cmd: Sel) -> *const c_char {
    let path = nsurl_path(this, ptr::null());
    let Some(s) = cfstring_to_rust(path.cast()) else {
        return c"".as_ptr();
    };
    let cache =
        NSURL_CSTR_CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let mut map = cache.lock().unwrap();
    map.entry(this as usize)
        .or_insert_with(|| {
            std::ffi::CString::new(s).unwrap_or_else(|_| std::ffi::CString::new("").unwrap())
        })
        .as_ptr()
}

extern "C" fn nsurl_path_extension(this: Id, _cmd: Sel) -> Id {
    let path = nsurl_path(this, ptr::null());
    let Some(s) = cfstring_to_rust(path.cast()) else {
        return cfstring_from_str("").cast_mut().cast();
    };
    let last = s.rsplit('/').next().unwrap_or(&s);
    let ext = last.rsplit_once('.').map_or("", |(_, e)| e);
    cfstring_from_str(ext).cast_mut().cast()
}

extern "C" fn nsurl_appending_path_component(this: Id, _cmd: Sel, component: Id) -> Id {
    let base_obj = nsurl_path(this, ptr::null());
    let base = cfstring_to_rust(base_obj.cast()).unwrap_or_default();
    let comp = cfstring_to_rust(component.cast()).unwrap_or_default();
    let joined = std::path::Path::new(&base).join(comp.trim_start_matches('/'));
    let cf = cfstring_from_str(&joined.to_string_lossy());
    unloved_corefoundation::cf_url_create_with_file_system_path(ptr::null(), cf, 0, 0)
        .cast_mut()
        .cast()
}

extern "C" fn nsurl_appending_path_component_dir(
    this: Id,
    _cmd: Sel,
    component: Id,
    is_dir: bool,
) -> Id {
    let base_obj = nsurl_path(this, ptr::null());
    let base = cfstring_to_rust(base_obj.cast()).unwrap_or_default();
    let comp = cfstring_to_rust(component.cast()).unwrap_or_default();
    let joined = std::path::Path::new(&base).join(comp.trim_start_matches('/'));
    let cf = cfstring_from_str(&joined.to_string_lossy());
    unloved_corefoundation::cf_url_create_with_file_system_path(
        ptr::null(),
        cf,
        0,
        u8::from(is_dir),
    )
    .cast_mut()
    .cast()
}

fn register_nsurl() {
    register_native_class(
        "NSURL",
        Some("NSObject"),
        64,
        &[
            ("path", nsurl_path as *const () as usize),
            (
                "fileSystemRepresentation",
                nsurl_file_system_representation as *const () as usize,
            ),
            ("pathExtension", nsurl_path_extension as *const () as usize),
            (
                "URLByAppendingPathComponent:",
                nsurl_appending_path_component as *const () as usize,
            ),
            (
                "URLByAppendingPathComponent:isDirectory:",
                nsurl_appending_path_component_dir as *const () as usize,
            ),
            ("retain", cf_retain_imp as *const () as usize),
            ("release", cf_release_imp as *const () as usize),
        ],
        &[(
            "fileURLWithPath:",
            nsurl_file_url_with_path as *const () as usize,
        )],
    );
}

extern "C" fn nsbundle_main(_cls: Id, _cmd: Sel) -> Id {
    cf_bundle_get_main_bundle().cast_mut().cast()
}

extern "C" fn nsbundle_bundle_path(this: Id, _cmd: Sel) -> Id {
    match unsafe { cf_payload_ref(this.cast()) } {
        Some(CfPayload::Bundle(p)) => cfstring_from_str(&p.to_string_lossy()).cast_mut().cast(),
        _ => cfstring_from_str(".").cast_mut().cast(),
    }
}

extern "C" fn nsbundle_info_dictionary(this: Id, _cmd: Sel) -> Id {
    let dict = cf_dictionary_create_mutable(ptr::null(), 0, ptr::null(), ptr::null());
    let bundle_path = match unsafe { cf_payload_ref(this.cast()) } {
        Some(CfPayload::Bundle(p)) => p.clone(),
        _ => return dict.cast(),
    };
    let xml = match std::fs::read_to_string(bundle_path.join("Contents/Info.plist")) {
        Ok(s) => s,
        Err(_) => return dict.cast(),
    };
    let mut rest = xml.as_str();
    while let Some(k_start) = rest.find("<key>") {
        let after_k = &rest[k_start + "<key>".len()..];
        let Some(k_end) = after_k.find("</key>") else {
            break;
        };
        let key = after_k[..k_end].trim();
        let after_key = after_k[k_end + "</key>".len()..].trim_start();
        if let Some(s) = after_key.strip_prefix("<string>") {
            if let Some(end) = s.find("</string>") {
                let val = s[..end].trim();
                cf_dictionary_set_value(
                    dict,
                    cfstring_from_str(key).cast(),
                    cfstring_from_str(val).cast(),
                );
                rest = &s[end + "</string>".len()..];
                continue;
            }
        } else if let Some(s) = after_key.strip_prefix("<integer>") {
            if let Some(end) = s.find("</integer>") {
                if let Ok(n) = s[..end].trim().parse::<i64>() {
                    let num = unsafe {
                        unloved_corefoundation::cf_number_create(
                            ptr::null(),
                            4,
                            (&raw const n).cast(),
                        )
                    };
                    cf_dictionary_set_value(dict, cfstring_from_str(key).cast(), num);
                }
                rest = &s[end + "</integer>".len()..];
                continue;
            }
        } else if let Some(s) = after_key.strip_prefix("<true/>") {
            cf_dictionary_set_value(
                dict,
                cfstring_from_str(key).cast(),
                unloved_corefoundation::bool_singleton(true),
            );
            rest = s;
            continue;
        } else if let Some(s) = after_key.strip_prefix("<false/>") {
            cf_dictionary_set_value(
                dict,
                cfstring_from_str(key).cast(),
                unloved_corefoundation::bool_singleton(false),
            );
            rest = s;
            continue;
        }
        rest = after_key;
    }
    dict.cast()
}

extern "C" fn nsbundle_object_for_info_key(this: Id, _cmd: Sel, key: Id) -> Id {
    let key_str = cfstring_to_rust(key.cast()).unwrap_or_default();
    if key_str.is_empty() {
        return ptr::null_mut();
    }
    let bundle_path = match unsafe { cf_payload_ref(this.cast()) } {
        Some(CfPayload::Bundle(p)) => p.clone(),
        _ => return ptr::null_mut(),
    };
    let Ok(xml) = std::fs::read_to_string(bundle_path.join("Contents/Info.plist")) else {
        return ptr::null_mut();
    };
    let needle = format!("<key>{key_str}</key>");
    let Some(pos) = xml.find(&needle) else {
        return ptr::null_mut();
    };
    let rest = &xml[pos + needle.len()..];
    if let (Some(open), Some(close)) = (rest.find("<string>"), rest.find("</string>")) {
        let val = rest[open + "<string>".len()..close].trim();
        return cfstring_from_str(val).cast_mut().cast();
    }
    ptr::null_mut()
}

extern "C" fn nsbundle_path_for_resource_of_type(this: Id, _cmd: Sel, name: Id, ext: Id) -> Id {
    let Some(name) = cfstring_to_rust(name.cast()) else {
        return ptr::null_mut();
    };
    let ext = cfstring_to_rust(ext.cast()).unwrap_or_default();
    let bundle_path = match unsafe { cf_payload_ref(this.cast()) } {
        Some(CfPayload::Bundle(p)) => p.clone(),
        _ => std::path::PathBuf::from("."),
    };
    tracing::info!(
        "NSBundle pathForResource:ofType: name='{name}' ext='{ext}' bundle={}",
        bundle_path.display()
    );
    let filename = if ext.is_empty() {
        name.clone()
    } else {
        format!("{name}.{ext}")
    };
    let candidates = [
        bundle_path.join(&filename),
        bundle_path.join("Contents/Resources").join(&filename),
        bundle_path.join("Resources").join(&filename),
        bundle_path.join("Versions/A/Resources").join(&filename),
        bundle_path
            .join("Versions/Current/Resources")
            .join(&filename),
        bundle_path
            .join("Contents/Frameworks/App.framework/Resources")
            .join(&filename),
        bundle_path
            .join("Contents/Frameworks/App.framework/Versions/A/Resources")
            .join(&filename),
        bundle_path
            .join("Contents/Frameworks/FlutterMacOS.framework/Resources")
            .join(&filename),
        bundle_path
            .join("Contents/Frameworks/FlutterMacOS.framework/Versions/A/Resources")
            .join(&filename),
    ];
    for c in candidates {
        if c.exists() {
            return cfstring_from_str(&c.to_string_lossy()).cast_mut().cast();
        }
    }
    ptr::null_mut()
}

extern "C" fn nsbundle_image_for_resource(this: Id, _cmd: Sel, name: Id) -> Id {
    let Some(name) = cfstring_to_rust(name.cast()) else {
        return ptr::null_mut();
    };
    let bundle_path = match unsafe { cf_payload_ref(this.cast()) } {
        Some(CfPayload::Bundle(p)) => p.clone(),
        _ => std::path::PathBuf::from("."),
    };
    let exts = ["", ".png", "@2x.png", ".icns", ".tiff", ".pdf", ".jpg"];
    let dirs = [
        bundle_path.join("Contents/Resources"),
        bundle_path.join("Resources"),
        bundle_path.join("Versions/A/Resources"),
        bundle_path.join("Versions/Current/Resources"),
        bundle_path.clone(),
    ];
    let mut found = None;
    'search: for dir in &dirs {
        for ext in &exts {
            let p = dir.join(format!("{name}{ext}"));
            if p.exists() {
                found = Some(p);
                break 'search;
            }
        }
    }
    tracing::info!(
        "NSBundle imageForResource: name='{name}' found={:?}",
        found.as_ref().map(|p| p.display().to_string())
    );
    let img_cls = unsafe { unloved_objc::objc_get_class(c"NSImage".as_ptr()) };
    if img_cls.is_null() {
        return ptr::null_mut();
    }
    if let Some(path) = found {
        let img = unloved_objc::objc_alloc_instance(img_cls.cast());
        let sel = unloved_objc::sel_register_name(c"initWithContentsOfFile:".as_ptr());
        let path_str = cfstring_from_str(&path.to_string_lossy()).cast_mut().cast();
        let send: extern "C" fn(Id, Sel, Id) -> Id = unsafe {
            std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
        };
        let res = send(img, sel, path_str);
        if !res.is_null() {
            return res;
        }
        return img;
    }
    // Check compiled asset catalog (`Assets.car`) for named image assets.
    for dir in &dirs {
        let car = dir.join("Assets.car");
        if car.exists() {
            if let Ok(bytes) = std::fs::read(&car) {
                if bytes.windows(name.len()).any(|w| w == name.as_bytes()) {
                    tracing::info!(
                        "NSBundle imageForResource: name='{name}' found in {}",
                        car.display()
                    );
                    let img = unloved_objc::objc_alloc_instance(img_cls.cast());
                    let sel = unloved_objc::sel_register_name(c"init".as_ptr());
                    let send: extern "C" fn(Id, Sel) -> Id = unsafe {
                        std::mem::transmute(
                            unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize,
                        )
                    };
                    let res = send(img, sel);
                    return if res.is_null() { img } else { res };
                }
            }
        }
    }
    ptr::null_mut()
}

fn enclosing_bundle_dir(image_path: &str) -> Option<std::path::PathBuf> {
    let mut cur = std::path::Path::new(image_path);
    while let Some(parent) = cur.parent() {
        let ext = parent
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default();
        if matches!(ext, "framework" | "app" | "bundle" | "appex") {
            return Some(parent.to_path_buf());
        }
        cur = parent;
    }
    None
}

fn bundle_for_path(path: &std::path::Path) -> Id {
    let s = path.to_string_lossy();
    let url = unloved_corefoundation::cf_url_create_with_file_system_path(
        ptr::null(),
        cfstring_from_str(&s),
        0,
        1,
    );
    if url.is_null() {
        return nsbundle_main(ptr::null_mut(), ptr::null());
    }
    let b = unloved_corefoundation::cf_bundle_create(ptr::null(), url);
    if b.is_null() {
        nsbundle_main(ptr::null_mut(), ptr::null())
    } else {
        b.cast_mut().cast()
    }
}

extern "C" fn nsbundle_for_class(_cls: Id, _cmd: Sel, cls_obj: Id) -> Id {
    if !cls_obj.is_null() {
        if let Some(img) = unloved_objc::class_image_path(cls_obj.cast()) {
            if let Some(bundle_dir) = enclosing_bundle_dir(&img) {
                return bundle_for_path(&bundle_dir);
            }
        }
    }
    nsbundle_main(ptr::null_mut(), ptr::null())
}

extern "C" fn nsbundle_bundle_identifier(this: Id, _cmd: Sel) -> Id {
    unloved_corefoundation::cf_bundle_get_identifier(this.cast())
        .cast_mut()
        .cast()
}

extern "C" fn nsbundle_with_url(_cls: Id, _cmd: Sel, url: Id) -> Id {
    let path = nsurl_path(url, ptr::null());
    let p = match cfstring_to_rust(path.cast()) {
        Some(s) => std::path::PathBuf::from(s),
        None => return ptr::null_mut(),
    };
    if p.exists() {
        unloved_corefoundation::cf_bundle_create(ptr::null(), url.cast())
            .cast_mut()
            .cast()
    } else {
        ptr::null_mut()
    }
}

extern "C" fn nsbundle_bundle_url(this: Id, _cmd: Sel) -> Id {
    let path = nsbundle_bundle_path(this, ptr::null());
    let Some(s) = cfstring_to_rust(path.cast()) else {
        return ptr::null_mut();
    };
    unloved_corefoundation::cf_url_create_with_file_system_path(
        ptr::null(),
        cfstring_from_str(&s),
        0,
        0,
    )
    .cast_mut()
    .cast()
}

extern "C" fn nsbundle_private_frameworks_url(this: Id, _cmd: Sel) -> Id {
    let path = nsbundle_bundle_path(this, ptr::null());
    let Some(s) = cfstring_to_rust(path.cast()) else {
        return ptr::null_mut();
    };
    let fw = std::path::Path::new(&s).join("Contents/Frameworks");
    unloved_corefoundation::cf_url_create_with_file_system_path(
        ptr::null(),
        cfstring_from_str(&fw.to_string_lossy()),
        0,
        0,
    )
    .cast_mut()
    .cast()
}

extern "C" fn nsbundle_load(_this: Id, _cmd: Sel) -> bool {
    true
}

extern "C" fn nsbundle_is_loaded(_this: Id, _cmd: Sel) -> bool {
    true
}

extern "C" fn nsbundle_with_identifier(_cls: Id, _cmd: Sel, identifier: Id) -> Id {
    if let Some(want_id) = cfstring_to_rust(identifier.cast()) {
        let main = nsbundle_main(ptr::null_mut(), ptr::null());
        if let Some(CfPayload::Bundle(main_path)) = unsafe { cf_payload_ref(main.cast()) } {
            let fw_dir = main_path.join("Contents/Frameworks");
            if let Ok(entries) = std::fs::read_dir(&fw_dir) {
                for ent in entries.flatten() {
                    let p = ent.path();
                    if p.extension().and_then(|e| e.to_str()) != Some("framework") {
                        continue;
                    }
                    for plist in [
                        p.join("Versions/A/Resources/Info.plist"),
                        p.join("Resources/Info.plist"),
                    ] {
                        if let Ok(txt) = std::fs::read_to_string(&plist) {
                            if txt.contains(&format!("<string>{want_id}</string>")) {
                                return bundle_for_path(&p);
                            }
                        }
                    }
                }
            }
        }
    }
    nsbundle_main(ptr::null_mut(), ptr::null())
}

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

fn decode_strings_file(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    String::from_utf8_lossy(bytes).into_owned()
}

fn parse_quoted_string(chars: &[char], i: &mut usize) -> Option<String> {
    if chars.get(*i) != Some(&'"') {
        return None;
    }
    *i += 1;
    let mut out = String::new();
    while *i < chars.len() {
        let ch = chars[*i];
        *i += 1;
        if ch == '\\' {
            if let Some(&esc) = chars.get(*i) {
                *i += 1;
                match esc {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    other => out.push(other),
                }
            }
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

fn parse_dot_strings(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    let skip_ws_comments = |chars: &[char], i: &mut usize| {
        while *i < chars.len() {
            if chars[*i].is_whitespace() {
                *i += 1;
            } else if chars[*i] == '/' && chars.get(*i + 1) == Some(&'/') {
                *i += 2;
                while *i < chars.len() && chars[*i] != '\n' {
                    *i += 1;
                }
            } else if chars[*i] == '/' && chars.get(*i + 1) == Some(&'*') {
                *i += 2;
                while *i + 1 < chars.len() && !(chars[*i] == '*' && chars[*i + 1] == '/') {
                    *i += 1;
                }
                *i = (*i + 2).min(chars.len());
            } else {
                break;
            }
        }
    };
    while i < chars.len() {
        skip_ws_comments(&chars, &mut i);
        let Some(k) = parse_quoted_string(&chars, &mut i) else {
            i += 1;
            continue;
        };
        skip_ws_comments(&chars, &mut i);
        if chars.get(i) != Some(&'=') {
            continue;
        }
        i += 1;
        skip_ws_comments(&chars, &mut i);
        let Some(v) = parse_quoted_string(&chars, &mut i) else {
            continue;
        };
        map.insert(k, v);
        skip_ws_comments(&chars, &mut i);
        if chars.get(i) == Some(&';') {
            i += 1;
        }
    }
    map
}

/// Looks up a localized string inside `bundle`'s `.lproj/<table>.strings`
/// (supporting UTF-16 LE/BE and UTF-8 `.strings` files, cached per bundle).
#[must_use]
pub fn lookup_localized_string(
    bundle: unloved_corefoundation::CFTypeRef,
    key: &str,
    table: Option<&str>,
) -> Option<String> {
    type StringsCache = HashMap<(std::path::PathBuf, String), HashMap<String, String>>;
    static CACHE: OnceLock<Mutex<StringsCache>> = OnceLock::new();
    let table_name = table.filter(|t| !t.is_empty()).unwrap_or("Localizable");
    let bundle_ref = if !bundle.is_null() {
        bundle
    } else {
        cf_bundle_get_main_bundle()
    };
    let bundle_path = match unsafe { cf_payload_ref(bundle_ref) } {
        Some(CfPayload::Bundle(p)) => p.clone(),
        _ => std::path::PathBuf::from("."),
    };
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let cache_key = (bundle_path.clone(), table_name.to_string());
    if let Ok(guard) = cache.lock() {
        if let Some(table_map) = guard.get(&cache_key) {
            return table_map.get(key).cloned();
        }
    }
    let filename = format!("{table_name}.strings");
    let candidates = [
        bundle_path
            .join("Contents/Resources/en.lproj")
            .join(&filename),
        bundle_path
            .join("Contents/Resources/Base.lproj")
            .join(&filename),
        bundle_path.join("Resources/en.lproj").join(&filename),
        bundle_path
            .join("Versions/A/Resources/en.lproj")
            .join(&filename),
        bundle_path.join("en.lproj").join(&filename),
    ];
    let mut parsed = HashMap::new();
    for c in candidates {
        if let Ok(bytes) = std::fs::read(&c) {
            let text = decode_strings_file(&bytes);
            parsed = parse_dot_strings(&text);
            break;
        }
    }
    let result = parsed.get(key).cloned();
    if let Ok(mut guard) = cache.lock() {
        guard.insert(cache_key, parsed);
    }
    result
}

extern "C" fn nsbundle_localized_string(this: Id, _cmd: Sel, key: Id, value: Id, table: Id) -> Id {
    let Some(k) = cfstring_to_rust(key.cast()) else {
        return value;
    };
    let tbl = cfstring_to_rust(table.cast());
    if let Some(found) = lookup_localized_string(this.cast(), &k, tbl.as_deref()) {
        return cfstring_from_str(&found).cast_mut().cast();
    }
    if let Some(v) = cfstring_to_rust(value.cast()) {
        if !v.is_empty() {
            return value;
        }
    }
    key
}

fn register_nsbundle() {
    register_native_class(
        "NSBundle",
        Some("NSObject"),
        64,
        &[
            ("bundlePath", nsbundle_bundle_path as *const () as usize),
            (
                "bundleIdentifier",
                nsbundle_bundle_identifier as *const () as usize,
            ),
            (
                "pathForResource:ofType:",
                nsbundle_path_for_resource_of_type as *const () as usize,
            ),
            (
                "imageForResource:",
                nsbundle_image_for_resource as *const () as usize,
            ),
            (
                "localizedStringForKey:value:table:",
                nsbundle_localized_string as *const () as usize,
            ),
            ("bundleURL", nsbundle_bundle_url as *const () as usize),
            (
                "privateFrameworksURL",
                nsbundle_private_frameworks_url as *const () as usize,
            ),
            ("load", nsbundle_load as *const () as usize),
            ("isLoaded", nsbundle_is_loaded as *const () as usize),
            (
                "infoDictionary",
                nsbundle_info_dictionary as *const () as usize,
            ),
            (
                "objectForInfoDictionaryKey:",
                nsbundle_object_for_info_key as *const () as usize,
            ),
        ],
        &[
            ("mainBundle", nsbundle_main as *const () as usize),
            (
                "bundleWithIdentifier:",
                nsbundle_with_identifier as *const () as usize,
            ),
            ("bundleWithURL:", nsbundle_with_url as *const () as usize),
            ("bundleForClass:", nsbundle_for_class as *const () as usize),
        ],
    );
}

extern "C" fn nsprocessinfo_process_info(cls: Id, _cmd: Sel) -> Id {
    unloved_objc::objc_alloc_instance(cls.cast())
}

extern "C" fn nsprocessinfo_system_uptime(_this: Id, _cmd: Sel) -> f64 {
    std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok())
        .unwrap_or(0.0)
}

extern "C" fn nsprocessinfo_proc_count(_this: Id, _cmd: Sel) -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
}

extern "C" fn nsprocessinfo_os_ver(_this: Id, _cmd: Sel) -> Id {
    cfstring_from_str("macOS 14.0 (Unloved Linux)")
        .cast_mut()
        .cast()
}

extern "C" fn nsprocessinfo_arguments(_this: Id, _cmd: Sel) -> Id {
    static ARGS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *ARGS.get_or_init(|| {
        let args: Vec<*const std::ffi::c_void> =
            std::env::args().map(|a| cfstring_from_str(&a)).collect();
        (unsafe { cf_array_create(ptr::null(), args.as_ptr(), args.len() as isize, ptr::null()) })
            as usize
    }) as Id
}

#[repr(C)]
struct NSOperatingSystemVersion {
    major: isize,
    minor: isize,
    patch: isize,
}

extern "C" fn nsprocessinfo_operating_system_version(
    _this: Id,
    _cmd: Sel,
) -> NSOperatingSystemVersion {
    NSOperatingSystemVersion {
        major: 14,
        minor: 5,
        patch: 0,
    }
}

extern "C" fn nsprocessinfo_is_os_at_least(
    _this: Id,
    _cmd: Sel,
    ver: NSOperatingSystemVersion,
) -> bool {
    (14, 5, 0) >= (ver.major, ver.minor, ver.patch)
}

extern "C" fn nsprocessinfo_environment(_this: Id, _cmd: Sel) -> Id {
    let dict = cf_dictionary_create_mutable(ptr::null(), 0, ptr::null(), ptr::null());
    for (k, v) in std::env::vars() {
        let kr = cfstring_from_str(&k);
        let vr = cfstring_from_str(&v);
        cf_dictionary_set_value(dict, kr.cast(), vr.cast());
    }
    dict.cast()
}

fn register_nsprocessinfo() {
    register_native_class(
        "NSProcessInfo",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
            (
                "processorCount",
                nsprocessinfo_proc_count as *const () as usize,
            ),
            (
                "activeProcessorCount",
                nsprocessinfo_proc_count as *const () as usize,
            ),
            (
                "systemUptime",
                nsprocessinfo_system_uptime as *const () as usize,
            ),
            (
                "operatingSystemVersion",
                nsprocessinfo_operating_system_version as *const () as usize,
            ),
            (
                "operatingSystemVersionString",
                nsprocessinfo_os_ver as *const () as usize,
            ),
            (
                "isOperatingSystemAtLeastVersion:",
                nsprocessinfo_is_os_at_least as *const () as usize,
            ),
            (
                "environment",
                nsprocessinfo_environment as *const () as usize,
            ),
            ("arguments", nsprocessinfo_arguments as *const () as usize),
        ],
        &[(
            "processInfo",
            nsprocessinfo_process_info as *const () as usize,
        )],
    );
}

extern "C" fn nsfm_default(cls: Id, _cmd: Sel) -> Id {
    unloved_objc::objc_alloc_instance(cls.cast())
}

extern "C" fn nsfm_file_exists_at_path(_this: Id, _cmd: Sel, path: Id) -> bool {
    let Some(p) = cfstring_to_rust(path.cast()) else {
        return false;
    };
    std::path::Path::new(&p).exists()
}

extern "C" fn nsfm_file_exists_at_path_is_dir(
    _this: Id,
    _cmd: Sel,
    path: Id,
    is_dir: *mut bool,
) -> bool {
    let Some(p) = cfstring_to_rust(path.cast()) else {
        return false;
    };
    let pb = std::path::Path::new(&p);
    let exists = pb.exists();
    if exists && !is_dir.is_null() {
        // SAFETY: caller provides a writable BOOL*.
        unsafe { *is_dir = pb.is_dir() };
    }
    exists
}

fn resolve_search_path_directory(directory: usize) -> std::path::PathBuf {
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    match directory {
        9 => home.join("Documents"),
        12 => home.join("Desktop"),
        13 => std::env::var_os("XDG_CACHE_HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| home.join(".cache")),
        14 => std::env::var_os("XDG_DATA_HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| home.join(".local/share")),
        15 => std::env::var_os("XDG_DOWNLOAD_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| home.join("Downloads")),
        18 => home.join("Videos"),
        19 => home.join("Music"),
        20 => home.join("Pictures"),
        36 => std::env::temp_dir(),
        _ => std::env::temp_dir(),
    }
}

/// Implements Foundation's `NSSearchPathForDirectoriesInDomains`.
pub extern "C" fn foundation_search_path_for_directories_in_domains(
    directory: usize,
    _domain_mask: usize,
    expand_tilde: bool,
) -> Id {
    let path = resolve_search_path_directory(directory);
    let _ = std::fs::create_dir_all(&path);
    let text = if !expand_tilde {
        if let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) {
            if let Ok(rel) = path.strip_prefix(&home) {
                format!("~/{}", rel.to_string_lossy())
            } else {
                path.to_string_lossy().into_owned()
            }
        } else {
            path.to_string_lossy().into_owned()
        }
    } else {
        path.to_string_lossy().into_owned()
    };
    let item = cfstring_from_str(&text);
    unsafe { cf_array_create(ptr::null(), &raw const item, 1, ptr::null()) }
        .cast_mut()
        .cast()
}

/// Implements Foundation's `NSHomeDirectory`.
pub extern "C" fn foundation_home_directory() -> Id {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    cfstring_from_str(&home).cast_mut().cast()
}

extern "C" fn nsfm_urls_for_directory(
    _this: Id,
    _cmd: Sel,
    directory: usize,
    _domains: usize,
) -> Id {
    if std::env::var_os("UNLOVED_TRACE_STRINGS").is_some() {
        eprintln!("[URLS_FOR_DIR] directory={directory} domains={_domains}");
    }
    // Darwin NSSearchPathDirectory: NSApplicationSupportDirectory = 14,
    // NSCachesDirectory = 13, NSDocumentDirectory = 9, NSDownloadsDirectory = 15,
    // NSTemporaryDirectory = 36.
    if directory == 15 {
        let dir = resolve_search_path_directory(15);
        let _ = std::fs::create_dir_all(&dir);
        let url = unloved_corefoundation::cf_url_create_with_file_system_path(
            ptr::null(),
            cfstring_from_str(&dir.to_string_lossy()),
            0,
            0,
        );
        let items: [*const std::ffi::c_void; 1] = [url];
        return unsafe { cf_array_create(ptr::null(), items.as_ptr(), 1, ptr::null()) }
            .cast_mut()
            .cast();
    }
    let base = match directory {
        13 => std::env::var_os("XDG_CACHE_HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::env::var_os("HOME")
                    .map(|h| std::path::PathBuf::from(h).join(".cache"))
                    .unwrap_or_else(std::env::temp_dir)
            }),
        5 | 14 | 23 => std::env::var_os("XDG_DATA_HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::env::var_os("HOME")
                    .map(|h| std::path::PathBuf::from(h).join(".local/share"))
                    .unwrap_or_else(std::env::temp_dir)
            }),
        9 => std::env::var_os("HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir),
        12 => std::env::var_os("HOME")
            .map(|h| std::path::PathBuf::from(h).join("Desktop"))
            .unwrap_or_else(std::env::temp_dir),
        17 => std::env::var_os("HOME")
            .map(|h| std::path::PathBuf::from(h).join("Videos"))
            .unwrap_or_else(std::env::temp_dir),
        18 => std::env::var_os("HOME")
            .map(|h| std::path::PathBuf::from(h).join("Music"))
            .unwrap_or_else(std::env::temp_dir),
        19 => std::env::var_os("HOME")
            .map(|h| std::path::PathBuf::from(h).join("Pictures"))
            .unwrap_or_else(std::env::temp_dir),
        _ => std::env::temp_dir(),
    };
    let app_id = cfstring_to_rust(unloved_corefoundation::cf_bundle_get_identifier(
        unloved_corefoundation::cf_bundle_get_main_bundle(),
    ))
    .filter(|s| !s.is_empty())
    .unwrap_or_else(|| "Unloved".to_string());
    let dir = base.join(app_id);
    let _ = std::fs::create_dir_all(&dir);
    let url = unloved_corefoundation::cf_url_create_with_file_system_path(
        ptr::null(),
        cfstring_from_str(&dir.to_string_lossy()),
        0,
        0,
    );
    let items: [*const std::ffi::c_void; 1] = [url];
    unsafe { cf_array_create(ptr::null(), items.as_ptr(), 1, ptr::null()) }
        .cast_mut()
        .cast()
}

extern "C" fn nsfm_enumerator_at_url(
    _this: Id,
    _cmd: Sel,
    url: Id,
    _keys: Id,
    _options: usize,
    _handler: Id,
) -> Id {
    let path = nsurl_path(url, ptr::null());
    let Some(dir) = cfstring_to_rust(path.cast()) else {
        return nsarray_empty(ptr::null_mut(), ptr::null());
    };
    let mut urls: Vec<*const c_void> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            let s = p.to_string_lossy();
            let u = unloved_corefoundation::cf_url_create_with_file_system_path(
                ptr::null(),
                cfstring_from_str(&s),
                0,
                0,
            );
            urls.push(u);
        }
    }
    unsafe { cf_array_create(ptr::null(), urls.as_ptr(), urls.len() as isize, ptr::null()) }
        .cast_mut()
        .cast()
}

extern "C" fn nsfm_attributes_of_item(_this: Id, _cmd: Sel, path: Id, error: *mut Id) -> Id {
    if !error.is_null() {
        unsafe { *error = ptr::null_mut() };
    }
    let Some(p) = cfstring_to_rust(path.cast()) else {
        return ptr::null_mut();
    };
    let Ok(meta) = std::fs::metadata(&p) else {
        return ptr::null_mut();
    };
    let dict = cf_dictionary_create_mutable(ptr::null(), 4, ptr::null(), ptr::null());
    let size = meta.len() as i64;
    let size_num = unsafe {
        unloved_corefoundation::cf_number_create(ptr::null(), 4, (&raw const size).cast())
    };
    cf_dictionary_set_value(
        dict,
        cfstring_from_str("NSFileSize").cast(),
        size_num.cast(),
    );
    if let Ok(mtime) = meta.modified() {
        if let Ok(secs) = mtime.duration_since(std::time::UNIX_EPOCH) {
            let cf_t = secs.as_secs_f64() - 978_307_200.0;
            let d = unloved_corefoundation::cf_date_create(ptr::null(), cf_t);
            cf_dictionary_set_value(
                dict,
                cfstring_from_str("NSFileModificationDate").cast(),
                d.cast(),
            );
            cf_dictionary_set_value(
                dict,
                cfstring_from_str("NSFileCreationDate").cast(),
                d.cast(),
            );
        }
    }
    dict.cast()
}

fn register_nsfilemanager() {
    register_native_class(
        "NSFileManager",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
            (
                "fileExistsAtPath:",
                nsfm_file_exists_at_path as *const () as usize,
            ),
            (
                "fileExistsAtPath:isDirectory:",
                nsfm_file_exists_at_path_is_dir as *const () as usize,
            ),
            (
                "attributesOfItemAtPath:error:",
                nsfm_attributes_of_item as *const () as usize,
            ),
            (
                "URLsForDirectory:inDomains:",
                nsfm_urls_for_directory as *const () as usize,
            ),
            (
                "enumeratorAtURL:includingPropertiesForKeys:options:errorHandler:",
                nsfm_enumerator_at_url as *const () as usize,
            ),
            (
                "createDirectoryAtURL:withIntermediateDirectories:attributes:error:",
                nsfm_create_directory_at_url as *const () as usize,
            ),
            (
                "createDirectoryAtPath:withIntermediateDirectories:attributes:error:",
                nsfm_create_directory_at_path as *const () as usize,
            ),
        ],
        &[("defaultManager", nsfm_default as *const () as usize)],
    );
}

extern "C" fn nsfm_create_directory_at_path(
    _this: Id,
    _cmd: Sel,
    path: Id,
    _intermediate: bool,
    _attributes: Id,
    _error: *mut Id,
) -> bool {
    let Some(p) = cfstring_to_rust(path.cast()) else {
        return false;
    };
    if p.is_empty() {
        return false;
    }
    std::fs::create_dir_all(&p).is_ok()
}

extern "C" fn nsfm_create_directory_at_url(
    _this: Id,
    _cmd: Sel,
    url: Id,
    intermediate: bool,
    attributes: Id,
    error: *mut Id,
) -> bool {
    let path = nsurl_path(url, ptr::null());
    if std::env::var_os("UNLOVED_TRACE_STRINGS").is_some() {
        eprintln!(
            "[CREATE_DIR_URL] {}",
            cfstring_to_rust(path.cast()).unwrap_or_default()
        );
    }
    nsfm_create_directory_at_path(
        ptr::null_mut(),
        ptr::null(),
        path,
        intermediate,
        attributes,
        error,
    )
}

extern "C" fn nsautoreleasepool_init(this: Id, _cmd: Sel) -> Id {
    objc_autorelease_pool_push();
    this
}

extern "C" fn nsautoreleasepool_drain(_this: Id, _cmd: Sel) {
    objc_autorelease_pool_pop(1 as *mut _);
}

fn register_nsautoreleasepool() {
    register_native_class(
        "NSAutoreleasePool",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
            ("init", nsautoreleasepool_init as *const () as usize),
            ("drain", nsautoreleasepool_drain as *const () as usize),
            ("release", nsautoreleasepool_drain as *const () as usize),
        ],
        &[],
    );
}

/// Basic `NSLog(NSString *format, ...)` implementation printing the format string
/// (or formatted value) to stderr.
pub extern "C" fn foundation_nslog(format: Id) {
    let msg = cfstring_to_rust(format.cast()).unwrap_or_else(|| "<nil>".to_string());
    eprintln!("[NSLog] {msg}");
}

/// Resolves Foundation framework symbols (`Foundation.framework`) and ensures
/// Foundation Objective-C classes are registered.
#[must_use]
pub fn resolve_foundation_symbol(symbol_name: &str) -> Option<usize> {
    ensure_foundation_initialized();

    if let Some(addr) = unloved_objc::resolve_objc_symbol(symbol_name) {
        return Some(addr);
    }
    if let Some(addr) = unloved_corefoundation::resolve_corefoundation_symbol(symbol_name) {
        return Some(addr);
    }

    let normalized = symbol_name.strip_prefix('_').unwrap_or(symbol_name);
    let addr: usize = match normalized {
        "NSLog" => foundation_nslog as *const () as usize,
        "NSKeyValueChangeIndexesKey" => (&raw const NS_KEY_VAL_INDEXES) as usize,
        "NSKeyValueChangeKindKey" => (&raw const NS_KEY_VAL_KIND) as usize,
        "NSKeyValueChangeNewKey" => (&raw const NS_KEY_VAL_NEW) as usize,
        "NSKeyValueChangeOldKey" => (&raw const NS_KEY_VAL_OLD) as usize,
        "NSKeyValueChangeNotificationIsPriorKey" => (&raw const NS_KEY_VAL_PRIOR) as usize,
        "NSLocalizedDescriptionKey" => (&raw const NS_LOCALIZED_DESC) as usize,
        "NSCocoaErrorDomain" => (&raw const classes::NS_COCOA_ERROR_DOMAIN) as usize,
        "NSFilePathErrorKey" => (&raw const classes::NS_FILE_PATH_ERROR_KEY) as usize,
        "NSLocalizedFailureReasonErrorKey" => {
            (&raw const classes::NS_LOCALIZED_FAILURE_REASON_ERROR_KEY) as usize
        }
        "NSUnderlyingErrorKey" => (&raw const classes::NS_UNDERLYING_ERROR_KEY) as usize,
        "NSFileSize" => (&raw const classes::NS_FILE_SIZE_KEY) as usize,
        "NSFileCreationDate" => (&raw const classes::NS_FILE_CREATION_DATE_KEY) as usize,
        "NSFileGroupOwnerAccountID" => foundation_const_slot("NSFileGroupOwnerAccountID"),
        "NSFileModificationDate" => foundation_const_slot("NSFileModificationDate"),
        "NSFileOwnerAccountID" => foundation_const_slot("NSFileOwnerAccountID"),
        "NSFilePosixPermissions" => foundation_const_slot("NSFilePosixPermissions"),
        "NSFileType" => foundation_const_slot("NSFileType"),
        "NSFileTypeDirectory" => foundation_const_slot("NSFileTypeDirectory"),
        "NSIsNilTransformerName" => foundation_const_slot("NSIsNilTransformerName"),
        "NSLocalizedRecoveryOptionsErrorKey" => {
            foundation_const_slot("NSLocalizedRecoveryOptionsErrorKey")
        }
        "NSLocalizedRecoverySuggestionErrorKey" => {
            foundation_const_slot("NSLocalizedRecoverySuggestionErrorKey")
        }
        "NSMultipleUnderlyingErrorsKey" => foundation_const_slot("NSMultipleUnderlyingErrorsKey"),
        "NSPOSIXErrorDomain" => foundation_const_slot("NSPOSIXErrorDomain"),
        "NSPresentationIntentAttributeName" => {
            foundation_const_slot("NSPresentationIntentAttributeName")
        }
        "NSURLErrorFailingURLErrorKey" => foundation_const_slot("NSURLErrorFailingURLErrorKey"),
        "NSUbiquitousKeyValueStoreChangedKeysKey" => {
            foundation_const_slot("NSUbiquitousKeyValueStoreChangedKeysKey")
        }
        "NSUbiquitousKeyValueStoreDidChangeExternallyNotification" => {
            foundation_const_slot("NSUbiquitousKeyValueStoreDidChangeExternallyNotification")
        }
        "NSUndoManagerDidRedoChangeNotification" => {
            foundation_const_slot("NSUndoManagerDidRedoChangeNotification")
        }
        "NSUndoManagerDidUndoChangeNotification" => {
            foundation_const_slot("NSUndoManagerDidUndoChangeNotification")
        }
        "NSURLSessionTransferSizeUnknown" => {
            static UNKNOWN: i64 = -1;
            (&raw const UNKNOWN) as usize
        }
        "NSUserName" => foundation_user_name as *const () as usize,
        "NSHomeDirectoryForUser" => foundation_home_directory_for_user as *const () as usize,
        "NSMouseInRect" => foundation_mouse_in_rect as *const () as usize,
        "NSCurrentLocaleDidChangeNotification" => {
            (&raw const classes::NS_CURRENT_LOCALE_DID_CHANGE) as usize
        }
        "NSLocaleCountryCode" => (&raw const classes::NS_LOCALE_COUNTRY_CODE) as usize,
        "NSLocaleLanguageCode" => (&raw const classes::NS_LOCALE_LANGUAGE_CODE) as usize,
        "NSLocaleScriptCode" => (&raw const classes::NS_LOCALE_SCRIPT_CODE) as usize,
        "NSLocaleVariantCode" => (&raw const classes::NS_LOCALE_VARIANT_CODE) as usize,
        "__NSArray0__" => (&raw const classes::NS_ARRAY0_EMPTY) as usize,
        "NSZeroPoint" => (&raw const classes::NS_ZERO_POINT) as usize,
        "NSZeroRect" => (&raw const classes::NS_ZERO_RECT) as usize,
        "NSEqualSizes" => classes::foundation_equal_sizes as *const () as usize,
        "NSPointInRect" => classes::foundation_point_in_rect as *const () as usize,
        "NSSelectorFromString" => classes::foundation_selector_from_string as *const () as usize,
        "NSStringFromSelector" => classes::foundation_string_from_selector as *const () as usize,
        "NSStringFromClass" => classes::foundation_string_from_class as *const () as usize,
        "NSTemporaryDirectory" => classes::foundation_temporary_directory as *const () as usize,
        "NSHomeDirectory" => foundation_home_directory as *const () as usize,
        "NSSearchPathForDirectoriesInDomains" => {
            foundation_search_path_for_directories_in_domains as *const () as usize
        }
        _ => return None,
    };
    Some(addr)
}

fn foundation_const_slot(name: &'static str) -> usize {
    static SLOTS: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<&'static str, usize>>,
    > = std::sync::OnceLock::new();
    let map = SLOTS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let mut guard = map.lock().unwrap();
    *guard.entry(name).or_insert_with(|| {
        let p = cfstring_from_str(name);
        Box::into_raw(Box::new(p)) as usize
    })
}

extern "C" fn foundation_user_name() -> Id {
    let name = std::env::var("USER")
        .or_else(|_| std::env::var("LOGNAME"))
        .unwrap_or_else(|_| "user".to_string());
    cfstring_from_str(&name).cast_mut().cast()
}

extern "C" fn foundation_home_directory_for_user(_user: Id) -> Id {
    foundation_home_directory()
}

extern "C" fn foundation_mouse_in_rect(
    p: classes::NSPoint,
    r: classes::NSRect,
    _flipped: bool,
) -> bool {
    classes::foundation_point_in_rect(p, r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use unloved_objc::msg_send::unloved_objc_msgSend;

    #[test]
    fn foundation_nsstring_and_nsarray_msg_send_work() {
        ensure_foundation_initialized();
        let ns_str_cls = unsafe { unloved_objc::objc_get_class(c"NSString".as_ptr()) };
        let ns_arr_cls = unsafe { unloved_objc::objc_get_class(c"NSMutableArray".as_ptr()) };
        assert!(!ns_str_cls.is_null() && !ns_arr_cls.is_null());

        let msg1: extern "C" fn(Id, Sel, *const c_char) -> Id =
            unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
        let msg0_id: extern "C" fn(Id, Sel) -> Id =
            unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
        let msg0_usize: extern "C" fn(Id, Sel) -> usize =
            unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
        let msg_add: extern "C" fn(Id, Sel, Id) =
            unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };

        let s = msg1(
            ns_str_cls.cast(),
            sel_register_name(c"stringWithUTF8String:".as_ptr()),
            c"hello-foundation".as_ptr(),
        );
        assert_eq!(msg0_usize(s, sel_register_name(c"length".as_ptr())), 16);

        let arr = msg0_id(ns_arr_cls.cast(), sel_register_name(c"array".as_ptr()));
        msg_add(arr, sel_register_name(c"addObject:".as_ptr()), s);
        assert_eq!(msg0_usize(arr, sel_register_name(c"count".as_ptr())), 1);
    }

    #[test]
    fn search_path_returns_downloads_directory() {
        ensure_foundation_initialized();
        let arr = foundation_search_path_for_directories_in_domains(15, 1, true);
        assert!(!arr.is_null());
        let first = unloved_corefoundation::cf_array_get_value_at_index(arr.cast(), 0);
        let path = unloved_corefoundation::cfstring_to_rust(first).unwrap_or_default();
        assert!(
            path.ends_with("Downloads"),
            "unexpected downloads path: {path}"
        );
    }
}

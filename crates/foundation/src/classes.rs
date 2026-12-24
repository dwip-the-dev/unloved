//! Additional Foundation Objective-C classes and C helpers (`NSKeyedArchiver`,
//! `NSError`, `NSUUID`, `NSDate`, `NSNotificationCenter`, `NSOperationQueue`,
//! `NSUserDefaults`, `NSJSONSerialization`, `NSLock`, etc.).

#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr, CString};
use std::ptr;
use std::sync::{Mutex, OnceLock};

use unloved_corefoundation::{
    cf_absolute_time_get_current, cf_array_create, cf_data_create, cf_data_get_byte_ptr,
    cf_data_get_length, cf_date_create, cf_date_get_absolute_time, cf_dictionary_create_mutable,
    cf_payload_ref, cfstring_from_str, cfstring_to_rust, CfPayload,
};
use unloved_objc::{
    class_get_name, register_native_class, sel_get_name, sel_register_name, Id, ObjcObject, Sel,
};

pub static mut NS_COCOA_ERROR_DOMAIN: usize = 0;
pub static mut NS_FILE_PATH_ERROR_KEY: usize = 0;
pub static mut NS_LOCALIZED_FAILURE_REASON_ERROR_KEY: usize = 0;
pub static mut NS_UNDERLYING_ERROR_KEY: usize = 0;
pub static mut NS_FILE_SIZE_KEY: usize = 0;
pub static mut NS_FILE_CREATION_DATE_KEY: usize = 0;
pub static mut NS_CURRENT_LOCALE_DID_CHANGE: usize = 0;
pub static mut NS_LOCALE_COUNTRY_CODE: usize = 0;
pub static mut NS_LOCALE_LANGUAGE_CODE: usize = 0;
pub static mut NS_LOCALE_SCRIPT_CODE: usize = 0;
pub static mut NS_LOCALE_VARIANT_CODE: usize = 0;
pub static mut NS_ARRAY0_EMPTY: usize = 0;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NSPoint {
    pub x: f64,
    pub y: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NSSize {
    pub width: f64,
    pub height: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NSRect {
    pub origin: NSPoint,
    pub size: NSSize,
}

pub static NS_ZERO_POINT: NSPoint = NSPoint { x: 0.0, y: 0.0 };
pub static NS_ZERO_RECT: NSRect = NSRect {
    origin: NSPoint { x: 0.0, y: 0.0 },
    size: NSSize {
        width: 0.0,
        height: 0.0,
    },
};

pub extern "C" fn foundation_equal_sizes(a: NSSize, b: NSSize) -> bool {
    (a.width - b.width).abs() < f64::EPSILON && (a.height - b.height).abs() < f64::EPSILON
}

pub extern "C" fn foundation_point_in_rect(p: NSPoint, r: NSRect) -> bool {
    p.x >= r.origin.x
        && p.x < r.origin.x + r.size.width
        && p.y >= r.origin.y
        && p.y < r.origin.y + r.size.height
}

pub extern "C" fn foundation_selector_from_string(s: Id) -> Sel {
    let Some(name) = cfstring_to_rust(s.cast()) else {
        return ptr::null();
    };
    CString::new(name)
        .map(|cs| sel_register_name(cs.as_ptr()))
        .unwrap_or(ptr::null())
}

pub extern "C" fn foundation_string_from_selector(sel: Sel) -> Id {
    if sel.is_null() {
        return cfstring_from_str("").cast_mut().cast();
    }
    let name = unsafe { CStr::from_ptr(sel_get_name(sel)) }.to_string_lossy();
    cfstring_from_str(&name).cast_mut().cast()
}

pub extern "C" fn foundation_string_from_class(cls: Id) -> Id {
    if cls.is_null() {
        return cfstring_from_str("").cast_mut().cast();
    }
    let name = unsafe { CStr::from_ptr(class_get_name(cls.cast())) }.to_string_lossy();
    cfstring_from_str(&name).cast_mut().cast()
}

pub extern "C" fn foundation_temporary_directory() -> Id {
    let dir = std::env::temp_dir().to_string_lossy().into_owned();
    cfstring_from_str(&dir).cast_mut().cast()
}

// ---- Additional Foundation Classes ----

struct ErrorInfo {
    domain: String,
    code: isize,
    user_info: usize,
}

static ERROR_INFO: OnceLock<Mutex<HashMap<usize, ErrorInfo>>> = OnceLock::new();
static PTHREAD_LOCK_STORE: OnceLock<Mutex<HashMap<usize, Box<std::mem::MaybeUninit<libc::pthread_mutex_t>>>>> = OnceLock::new();
static USER_DEFAULTS_MAP: OnceLock<Mutex<HashMap<String, usize>>> = OnceLock::new();
static MAP_TABLES: OnceLock<Mutex<HashMap<usize, HashMap<usize, usize>>>> = OnceLock::new();

fn map_tables() -> &'static Mutex<HashMap<usize, HashMap<usize, usize>>> {
    MAP_TABLES.get_or_init(|| Mutex::new(HashMap::new()))
}

extern "C" fn nsmaptable_weak_to_weak(cls: Id, _cmd: Sel) -> Id {
    unloved_objc::objc_alloc_instance(cls.cast())
}
extern "C" fn nsmaptable_weak_to_strong(cls: Id, _cmd: Sel) -> Id {
    unloved_objc::objc_alloc_instance(cls.cast())
}
extern "C" fn nsmaptable_strong_to_strong(cls: Id, _cmd: Sel) -> Id {
    unloved_objc::objc_alloc_instance(cls.cast())
}
/// Canonicalizes `NSNumber` keys (`@0`, `@1`, ...) by value rather than object
/// identity so `NSMapTable` lookups with freshly boxed NSNumbers succeed.
fn map_table_key(key: Id) -> usize {
    if !key.is_null() {
        if let Some(unloved_corefoundation::CfPayload::NumberI64(v)) =
            unsafe { unloved_corefoundation::cf_payload_ref(key.cast()) }
        {
            return 0x4000_0000_0000_0000usize.wrapping_add(*v as usize);
        }
    }
    key as usize
}

extern "C" fn nsmaptable_set_object_for_key(this: Id, _cmd: Sel, obj: Id, key: Id) {
    if !key.is_null() {
        map_tables()
            .lock()
            .unwrap()
            .entry(this as usize)
            .or_default()
            .insert(map_table_key(key), obj as usize);
    }
}
extern "C" fn nsmaptable_object_for_key(this: Id, _cmd: Sel, key: Id) -> Id {
    map_tables()
        .lock()
        .unwrap()
        .get(&(this as usize))
        .and_then(|m| m.get(&map_table_key(key)).copied())
        .unwrap_or(0) as Id
}
extern "C" fn nsmaptable_remove_object_for_key(this: Id, _cmd: Sel, key: Id) {
    if let Some(m) = map_tables().lock().unwrap().get_mut(&(this as usize)) {
        m.remove(&(key as usize));
    }
}
extern "C" fn nsmaptable_remove_all_objects(this: Id, _cmd: Sel) {
    if let Some(m) = map_tables().lock().unwrap().get_mut(&(this as usize)) {
        m.clear();
    }
}
extern "C" fn nsmaptable_count(this: Id, _cmd: Sel) -> usize {
    map_tables()
        .lock()
        .unwrap()
        .get(&(this as usize))
        .map_or(0, HashMap::len)
}
extern "C" fn nsmaptable_object_enumerator(this: Id, _cmd: Sel) -> Id {
    let values: Vec<*const c_void> = map_tables()
        .lock()
        .unwrap()
        .get(&(this as usize))
        .map(|m| m.values().map(|&v| v as *const c_void).collect())
        .unwrap_or_default();
    unsafe { unloved_corefoundation::cf_array_create(ptr::null(), values.as_ptr(), values.len() as isize, ptr::null()) }
        .cast_mut()
        .cast()
}

fn errors() -> &'static Mutex<HashMap<usize, ErrorInfo>> {
    ERROR_INFO.get_or_init(|| Mutex::new(HashMap::new()))
}

fn user_defaults() -> &'static Mutex<HashMap<String, usize>> {
    USER_DEFAULTS_MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

extern "C" fn nsdate_now(_cls: Id, _cmd: Sel) -> Id {
    cf_date_create(ptr::null(), cf_absolute_time_get_current())
        .cast_mut()
        .cast()
}

extern "C" fn nsdate_time_interval_since_ref(this: Id, _cmd: Sel) -> f64 {
    cf_date_get_absolute_time(this.cast())
}

extern "C" fn nserror_with_domain(
    cls: Id,
    _cmd: Sel,
    domain: Id,
    code: isize,
    user_info: Id,
) -> Id {
    let obj = unloved_objc::objc_alloc_instance(cls.cast());
    if let Ok(mut map) = errors().lock() {
        map.insert(
            obj as usize,
            ErrorInfo {
                domain: cfstring_to_rust(domain.cast()).unwrap_or_default(),
                code,
                user_info: user_info as usize,
            },
        );
    }
    obj
}

extern "C" fn nserror_code(this: Id, _cmd: Sel) -> isize {
    errors()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|e| e.code))
        .unwrap_or(0)
}

extern "C" fn nserror_domain(this: Id, _cmd: Sel) -> Id {
    let d = errors()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|e| e.domain.clone()))
        .unwrap_or_default();
    cfstring_from_str(&d).cast_mut().cast()
}

extern "C" fn nserror_user_info(this: Id, _cmd: Sel) -> Id {
    errors()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|e| e.user_info as Id))
        .unwrap_or_else(|| {
            cf_dictionary_create_mutable(ptr::null(), 0, ptr::null(), ptr::null()) as Id
        })
}

extern "C" fn nsuuid_uuid_string(_this: Id, _cmd: Sel) -> Id {
    let mut rnd = [0u8; 16];
    // SAFETY: Read random UUID bytes from Linux `getrandom`.
    unsafe { libc::getrandom(rnd.as_mut_ptr().cast(), rnd.len(), 0) };
    rnd[6] = (rnd[6] & 0x0f) | 0x40;
    rnd[8] = (rnd[8] & 0x3f) | 0x80;
    let s = format!(
        "{:02X}{:02X}{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}",
        rnd[0], rnd[1], rnd[2], rnd[3], rnd[4], rnd[5], rnd[6], rnd[7],
        rnd[8], rnd[9], rnd[10], rnd[11], rnd[12], rnd[13], rnd[14], rnd[15]
    );
    cfstring_from_str(&s).cast_mut().cast()
}

extern "C" fn nsuuid_singleton(cls: Id, _cmd: Sel) -> Id {
    unloved_objc::objc_alloc_instance(cls.cast())
}

extern "C" fn ns_default_center(cls: Id, _cmd: Sel) -> Id {
    static CENTER: OnceLock<usize> = OnceLock::new();
    let cls_addr = cls as usize;
    *CENTER.get_or_init(|| unloved_objc::objc_alloc_instance(cls_addr as _) as usize) as Id
}

extern "C" fn ns_shared_user_defaults(cls: Id, _cmd: Sel) -> Id {
    static UD: OnceLock<usize> = OnceLock::new();
    let cls_addr = cls as usize;
    *UD.get_or_init(|| unloved_objc::objc_alloc_instance(cls_addr as _) as usize) as Id
}

extern "C" fn ns_user_defaults_object_for_key(_this: Id, _cmd: Sel, key: Id) -> Id {
    let k = cfstring_to_rust(key.cast()).unwrap_or_default();
    user_defaults()
        .lock()
        .ok()
        .and_then(|m| m.get(&k).copied())
        .unwrap_or(0) as Id
}

extern "C" fn ns_user_defaults_set_object(_this: Id, _cmd: Sel, val: Id, key: Id) {
    let k = cfstring_to_rust(key.cast()).unwrap_or_default();
    if let Ok(mut m) = user_defaults().lock() {
        if val.is_null() {
            m.remove(&k);
        } else {
            m.insert(k, val as usize);
        }
    }
}

extern "C" fn ns_noop_void(_this: Id, _cmd: Sel) {}
extern "C" fn ns_noop_id(_this: Id, _cmd: Sel) -> Id {
    ptr::null_mut()
}
extern "C" fn ns_main_queue(cls: Id, _cmd: Sel) -> Id {
    static MAIN_Q: OnceLock<usize> = OnceLock::new();
    let cls_addr = cls as usize;
    *MAIN_Q.get_or_init(|| unloved_objc::objc_alloc_instance(cls_addr as _) as usize) as Id
}

/// Returns the `pthread_mutex_t` backing an NSLock instance (with normal,
/// non-recursive POSIX semantics so `unlock` actually releases the lock).
fn ns_pthread_mutex(this: Id) -> *mut libc::pthread_mutex_t {
    let store = PTHREAD_LOCK_STORE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut g = store.lock().unwrap();
    g.entry(this as usize)
        .or_insert_with(|| {
            let mut mu = Box::new(std::mem::MaybeUninit::<libc::pthread_mutex_t>::uninit());
            // SAFETY: pthread_mutex_init initializes the allocation.
            unsafe {
                libc::pthread_mutex_init(mu.as_mut_ptr(), ptr::null());
            }
            mu
        })
        .as_mut_ptr()
}

extern "C" fn nslock_lock(this: Id, _cmd: Sel) {
    // SAFETY: `ns_pthread_mutex` returns a live, initialized pthread mutex.
    unsafe { libc::pthread_mutex_lock(ns_pthread_mutex(this)) };
}

extern "C" fn nslock_unlock(this: Id, _cmd: Sel) {
    // SAFETY: `ns_pthread_mutex` returns a live, initialized pthread mutex.
    unsafe { libc::pthread_mutex_unlock(ns_pthread_mutex(this)) };
}

// ---- NSJSONSerialization + NSLocale + NSThread (real implementations) ----

fn json_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Serializes a CF/Foundation object graph to JSON for `NSJSONSerialization`.
pub fn cf_object_to_json(cf: usize, depth: usize) -> String {
    if cf == 0 || depth > 32 {
        return "null".to_string();
    }
    let ptr = cf as *const c_void;
    if let Some(s) = cfstring_to_rust(ptr) {
        return json_quote(&s);
    }
    let Some(payload) = (unsafe { cf_payload_ref(ptr) }) else {
        return "null".to_string();
    };
    match payload {
        CfPayload::String(s) | CfPayload::Url(s) | CfPayload::AttributedString(s) => json_quote(s),
        CfPayload::NumberI64(v) => v.to_string(),
        CfPayload::NumberF64(v) => {
            if v.is_finite() {
                format!("{v}")
            } else {
                "null".to_string()
            }
        }
        CfPayload::Boolean(b) => {
            if *b {
                "true".to_string()
            } else {
                "false".to_string()
            }
        }
        CfPayload::Array(items) => {
            let parts: Vec<String> = items
                .iter()
                .map(|&item| cf_object_to_json(item, depth + 1))
                .collect();
            format!("[{}]", parts.join(","))
        }
        CfPayload::Dictionary(map) => {
            let mut parts = Vec::with_capacity(map.len());
            for (key, value) in map {
                parts.push(format!(
                    "{}:{}",
                    json_quote(key),
                    cf_object_to_json(*value, depth + 1)
                ));
            }
            format!("{{{}}}", parts.join(","))
        }
        _ => "null".to_string(),
    }
}

extern "C" fn ns_json_data_with_json_object(
    _cls: Id,
    _cmd: Sel,
    obj: Id,
    _options: usize,
    _error: *mut Id,
) -> Id {
    let json = cf_object_to_json(obj as usize, 0);
    unsafe { cf_data_create(ptr::null(), json.as_ptr(), json.len() as isize) }
        .cast_mut()
        .cast()
}

static NS_LOCALE_IDS: OnceLock<Mutex<HashMap<usize, String>>> = OnceLock::new();

fn ns_locale_ids() -> &'static Mutex<HashMap<usize, String>> {
    NS_LOCALE_IDS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn locale_id_for(obj: Id) -> String {
    let guard = ns_locale_ids().lock().unwrap();
    guard
        .get(&(obj as usize))
        .cloned()
        .unwrap_or_else(|| "en_US".to_string())
}

extern "C" fn nslocale_init_with_identifier(this: Id, _cmd: Sel, identifier: Id) -> Id {
    let ident = cfstring_to_rust(identifier.cast()).unwrap_or_else(|| "en_US".to_string());
    ns_locale_ids().lock().unwrap().insert(this as usize, ident);
    this
}

extern "C" fn nslocale_current_locale(_cls: Id, _cmd: Sel) -> Id {
    static CURRENT_LOCALE: OnceLock<usize> = OnceLock::new();
    let obj = *CURRENT_LOCALE.get_or_init(|| {
        let cls = unsafe { unloved_objc::objc_get_class(c"NSLocale".as_ptr()) };
        let obj = unloved_objc::objc_alloc_instance(cls) as usize;
        ns_locale_ids().lock().unwrap().insert(obj, "en_US".to_string());
        obj
    });
    obj as Id
}

extern "C" fn nslocale_preferred_languages(_cls: Id, _cmd: Sel) -> Id {
    unloved_corefoundation::cf_locale_copy_preferred_languages()
        .cast_mut()
        .cast()
}

extern "C" fn nslocale_locale_identifier(this: Id, _cmd: Sel) -> Id {
    let ident = locale_id_for(this);
    cfstring_from_str(&ident).cast_mut().cast()
}

extern "C" fn nslocale_language_code(this: Id, _cmd: Sel) -> Id {
    let ident = locale_id_for(this);
    let lang = ident
        .split(['_', '-'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("en");
    cfstring_from_str(lang).cast_mut().cast()
}

extern "C" fn nslocale_country_code(this: Id, _cmd: Sel) -> Id {
    let ident = locale_id_for(this);
    let country = ident
        .split(['_', '-'])
        .nth(1)
        .filter(|s| !s.is_empty())
        .unwrap_or("US");
    cfstring_from_str(country).cast_mut().cast()
}

extern "C" fn nslocale_object_for_key(this: Id, _cmd: Sel, key: Id) -> Id {
    let key = cfstring_to_rust(key.cast()).unwrap_or_default();
    let ident = locale_id_for(this);
    let value = match key.as_str() {
        "kCFLocaleLanguageCodeKey" | "NSLocaleLanguageCode" => {
            ident.split(['_', '-']).next().unwrap_or("en")
        }
        "kCFLocaleCountryCodeKey" | "NSLocaleCountryCode" => {
            ident.split(['_', '-']).nth(1).unwrap_or("US")
        }
        "kCFLocaleScriptCodeKey" | "NSLocaleScriptCode" => "Latn",
        "kCFLocaleIdentifierKey" | "NSLocaleIdentifier" => ident.as_str(),
        _ => "",
    };
    cfstring_from_str(value).cast_mut().cast()
}

/// `±[NSThread isMainThread]` returns `YES` on the host main thread.
/// ObjC `BOOL` is an integer, so return `bool` (rax = 1) rather than an object pointer.
extern "C" fn ns_thread_is_main_thread(_this: Id, _cmd: Sel) -> bool {
    true
}

/// `+[NSThread currentThread]` — singleton representing the host main thread.
extern "C" fn ns_thread_current(cls: Id, _cmd: Sel) -> Id {
    static MAIN_THREAD: OnceLock<usize> = OnceLock::new();
    *MAIN_THREAD.get_or_init(|| unloved_objc::objc_alloc_instance(cls.cast()) as usize) as Id
}

/// `+[NSNull null]` — shared singleton representing a null message-codec value.
extern "C" fn ns_null_singleton(cls: Id, _cmd: Sel) -> Id {
    static NULL_OBJ: OnceLock<usize> = OnceLock::new();
    *NULL_OBJ.get_or_init(|| unloved_objc::objc_alloc_instance(cls.cast()) as usize) as Id
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct NSRange {
    location: usize,
    length: usize,
}

extern "C" fn nscfstring_range_of_string(this: Id, _cmd: Sel, needle: Id) -> NSRange {
    const NOT_FOUND: usize = usize::MAX;
    let Some(haystack) = cfstring_to_rust(this.cast()) else {
        return NSRange {
            location: NOT_FOUND,
            length: 0,
        };
    };
    let Some(needle) = cfstring_to_rust(needle.cast()) else {
        return NSRange {
            location: NOT_FOUND,
            length: 0,
        };
    };
    match haystack.find(&needle) {
        Some(byte_idx) => NSRange {
            location: haystack[..byte_idx].chars().count(),
            length: needle.chars().count(),
        },
        None => NSRange {
            location: NOT_FOUND,
            length: 0,
        },
    }
}

extern "C" fn nscfdata_subdata_with_range(this: Id, _cmd: Sel, range: NSRange) -> Id {
    let len = cf_data_get_length(this.cast()).max(0) as usize;
    let start = range.location.min(len);
    let end = start.saturating_add(range.length).min(len);
    let bytes = cf_data_get_byte_ptr(this.cast());
    let slice = if !bytes.is_null() && end > start {
        unsafe { std::slice::from_raw_parts(bytes.add(start), end - start) }
    } else {
        &[]
    };
    unsafe { cf_data_create(ptr::null(), slice.as_ptr(), slice.len() as isize) }
        .cast_mut()
        .cast()
}

extern "C" fn nscfdictionary_object_enumerator(this: Id, _cmd: Sel) -> Id {
    let values: Vec<*const c_void> = match unsafe { cf_payload_ref(this.cast()) } {
        Some(CfPayload::Dictionary(map)) => map.values().map(|&v| v as *const c_void).collect(),
        _ => Vec::new(),
    };
    unsafe { cf_array_create(ptr::null(), values.as_ptr(), values.len() as isize, ptr::null()) }
        .cast_mut()
        .cast()
}

extern "C" fn ns_assertion_current_handler(cls: Id, _cmd: Sel) -> Id {
    static HANDLER: OnceLock<usize> = OnceLock::new();
    *HANDLER.get_or_init(|| unloved_objc::objc_alloc_instance(cls.cast()) as usize) as Id
}

extern "C" fn nsassertion_handle_failure(
    _this: Id,
    _cmd: Sel,
    _method: Id,
    _object: Id,
    file: Id,
    line: usize,
    description: Id,
) {
    let file = cfstring_to_rust(file.cast()).unwrap_or_default();
    let desc = cfstring_to_rust(description.cast()).unwrap_or_default();
    tracing::error!("NSAssertionHandler failure at {file}:{line}: {desc}");
    eprintln!("unloved: NSAssertionHandler failure at {file}:{line}: {desc}");
}

extern "C" fn nsdate_formatter_format_from_template(
    _cls: Id,
    _cmd: Sel,
    template: Id,
    _options: usize,
    _locale: Id,
) -> Id {
    let template = cfstring_to_rust(template.cast()).unwrap_or_default();
    let pattern = if template.contains('j') || template.contains('J') {
        "h:mm a"
    } else if template.contains('y') && template.contains('M') {
        "MM/dd/yyyy"
    } else if template.contains('M') && template.contains('d') {
        "MM/dd"
    } else if template.is_empty() {
        "MM/dd/yyyy"
    } else {
        template.as_str()
    };
    cfstring_from_str(pattern).cast_mut().cast()
}

pub fn register_extended_foundation_classes() {
    unsafe {
        NS_COCOA_ERROR_DOMAIN = cfstring_from_str("NSCocoaErrorDomain") as usize;
        NS_FILE_PATH_ERROR_KEY = cfstring_from_str("NSFilePath") as usize;
        NS_LOCALIZED_FAILURE_REASON_ERROR_KEY =
            cfstring_from_str("NSLocalizedFailureReason") as usize;
        NS_UNDERLYING_ERROR_KEY = cfstring_from_str("NSUnderlyingError") as usize;
        NS_FILE_SIZE_KEY = cfstring_from_str("NSFileSize") as usize;
        NS_FILE_CREATION_DATE_KEY = cfstring_from_str("NSFileCreationDate") as usize;
        NS_CURRENT_LOCALE_DID_CHANGE =
            cfstring_from_str("NSCurrentLocaleDidChangeNotification") as usize;
        NS_LOCALE_COUNTRY_CODE = cfstring_from_str("kCFLocaleCountryCodeKey") as usize;
        NS_LOCALE_LANGUAGE_CODE = cfstring_from_str("kCFLocaleLanguageCodeKey") as usize;
        NS_LOCALE_SCRIPT_CODE = cfstring_from_str("kCFLocaleScriptCodeKey") as usize;
        NS_LOCALE_VARIANT_CODE = cfstring_from_str("kCFLocaleVariantCodeKey") as usize;
        NS_ARRAY0_EMPTY =
            unloved_corefoundation::cf_array_create(ptr::null(), ptr::null(), 0, ptr::null())
                as usize;
    }

    let obj_sz = std::mem::size_of::<ObjcObject>();
    register_native_class(
        "NSDate",
        Some("NSObject"),
        obj_sz,
        &[(
            "timeIntervalSinceReferenceDate",
            nsdate_time_interval_since_ref as *const () as usize,
        )],
        &[("date", nsdate_now as *const () as usize)],
    );
    register_native_class(
        "NSError",
        Some("NSObject"),
        obj_sz,
        &[
            ("code", nserror_code as *const () as usize),
            ("domain", nserror_domain as *const () as usize),
            ("userInfo", nserror_user_info as *const () as usize),
        ],
        &[(
            "errorWithDomain:code:userInfo:",
            nserror_with_domain as *const () as usize,
        )],
    );
    register_native_class(
        "NSUUID",
        Some("NSObject"),
        obj_sz,
        &[("UUIDString", nsuuid_uuid_string as *const () as usize)],
        &[("UUID", nsuuid_singleton as *const () as usize)],
    );
    register_native_class(
        "NSNotificationCenter",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "addObserver:selector:name:object:",
                ns_noop_void as *const () as usize,
            ),
            (
                "postNotificationName:object:",
                ns_noop_void as *const () as usize,
            ),
            ("removeObserver:", ns_noop_void as *const () as usize),
        ],
        &[("defaultCenter", ns_default_center as *const () as usize)],
    );
    register_native_class(
        "NSDistributedNotificationCenter",
        Some("NSNotificationCenter"),
        obj_sz,
        &[],
        &[],
    );
    register_native_class(
        "NSUserDefaults",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "objectForKey:",
                ns_user_defaults_object_for_key as *const () as usize,
            ),
            (
                "stringForKey:",
                ns_user_defaults_object_for_key as *const () as usize,
            ),
            (
                "setObject:forKey:",
                ns_user_defaults_set_object as *const () as usize,
            ),
            ("synchronize", ns_noop_void as *const () as usize),
        ],
        &[(
            "standardUserDefaults",
            ns_shared_user_defaults as *const () as usize,
        )],
    );
    register_native_class(
        "NSOperationQueue",
        Some("NSObject"),
        obj_sz,
        &[("addOperationWithBlock:", ns_noop_void as *const () as usize)],
        &[("mainQueue", ns_main_queue as *const () as usize)],
    );
    register_native_class(
        "NSLock",
        Some("NSObject"),
        obj_sz,
        &[
            ("lock", nslock_lock as *const () as usize),
            ("unlock", nslock_unlock as *const () as usize),
        ],
        &[],
    );

    register_native_class(
        "NSPointerArray",
        Some("NSObject"),
        obj_sz,
        &[
            ("description", ns_noop_id as *const () as usize),
            ("addPointer:", ns_noop_void as *const () as usize),
        ],
        &[
            (
                "weakObjectsPointerArray",
                nsuuid_singleton as *const () as usize,
            ),
            (
                "strongObjectsPointerArray",
                nsuuid_singleton as *const () as usize,
            ),
        ],
    );

    // Real NSJSONSerialization / NSLocale / NSDateFormatter / NSAssertionHandler / NSThread
    register_native_class(
        "NSJSONSerialization",
        Some("NSObject"),
        obj_sz,
        &[],
        &[(
            "dataWithJSONObject:options:error:",
            ns_json_data_with_json_object as *const () as usize,
        )],
    );
    register_native_class(
        "NSLocale",
        Some("NSObject"),
        obj_sz,
        &[
            ("objectForKey:", nslocale_object_for_key as *const () as usize),
            ("localeIdentifier", nslocale_locale_identifier as *const () as usize),
            ("initWithLocaleIdentifier:", nslocale_init_with_identifier as *const () as usize),
            ("languageCode", nslocale_language_code as *const () as usize),
            ("countryCode", nslocale_country_code as *const () as usize),
        ],
        &[
            ("preferredLanguages", nslocale_preferred_languages as *const () as usize),
            ("currentLocale", nslocale_current_locale as *const () as usize),
            ("systemLocale", nslocale_current_locale as *const () as usize),
        ],
    );
    register_native_class(
        "NSDateFormatter",
        Some("NSObject"),
        obj_sz,
        &[],
        &[(
            "dateFormatFromTemplate:options:locale:",
            nsdate_formatter_format_from_template as *const () as usize,
        )],
    );
    register_native_class(
        "NSAssertionHandler",
        Some("NSObject"),
        obj_sz,
        &[(
            "handleFailureInMethod:object:file:lineNumber:description:",
            nsassertion_handle_failure as *const () as usize,
        )],
        &[(
            "currentHandler",
            ns_assertion_current_handler as *const () as usize,
        )],
    );
    register_native_class(
        "NSThread",
        Some("NSObject"),
        obj_sz,
        &[("isMainThread", ns_thread_is_main_thread as *const () as usize)],
        &[
            ("isMainThread", ns_thread_is_main_thread as *const () as usize),
            ("currentThread", ns_thread_current as *const () as usize),
        ],
    );

    // Augment CF-backed bridge classes with commonly used methods.
    register_native_class(
        "__NSCFString",
        Some("NSString"),
        64,
        &[("rangeOfString:", nscfstring_range_of_string as *const () as usize)],
        &[],
    );
    register_native_class(
        "__NSCFData",
        Some("NSMutableData"),
        64,
        &[("subdataWithRange:", nscfdata_subdata_with_range as *const () as usize)],
        &[],
    );
    register_native_class(
        "__NSCFDictionary",
        Some("NSMutableDictionary"),
        64,
        &[("objectEnumerator", nscfdictionary_object_enumerator as *const () as usize)],
        &[],
    );
    register_native_class(
        "NSNull",
        Some("NSObject"),
        obj_sz,
        &[("description", ns_noop_id as *const () as usize)],
        &[("null", ns_null_singleton as *const () as usize)],
    );
    register_native_class(
        "NSMapTable",
        Some("NSObject"),
        obj_sz,
        &[
            ("setObject:forKey:", nsmaptable_set_object_for_key as *const () as usize),
            ("objectForKey:", nsmaptable_object_for_key as *const () as usize),
            ("removeObjectForKey:", nsmaptable_remove_object_for_key as *const () as usize),
            ("removeAllObjects", nsmaptable_remove_all_objects as *const () as usize),
            ("count", nsmaptable_count as *const () as usize),
            ("objectEnumerator", nsmaptable_object_enumerator as *const () as usize),
        ],
        &[
            ("weakToWeakObjectsMapTable", nsmaptable_weak_to_weak as *const () as usize),
            ("weakToStrongObjectsMapTable", nsmaptable_weak_to_strong as *const () as usize),
            ("strongToStrongObjectsMapTable", nsmaptable_strong_to_strong as *const () as usize),
        ],
    );

    for name in [
        "NSKeyedArchiver",
        "NSKeyedUnarchiver",
        "NSAppleEventManager",
                "NSAttributedString",
        "NSCharacterSet",
        "NSConstantIntegerNumber",
                "NSDecimalNumber",
        "NSException",
        "NSHashTable",
        "NSHost",
                "NSLayoutConstraint",
        "NSMutableOrderedSet",
        "NSPredicate",
        "NSSet",
        "NSMutableSet",
        "NSSortDescriptor",
        "NSTask",
                "NSTimer",
        "NSValue",
        "OS_object",
        "OS_dispatch_object",
        "OS_dispatch_queue",
        "OS_dispatch_queue_serial",
        "OS_dispatch_queue_concurrent",
        "OS_dispatch_source",
        "OS_dispatch_group",
        "OS_dispatch_semaphore",
        "OS_dispatch_data",
    ] {
        register_native_class(
            name,
            Some("NSObject"),
            obj_sz,
            &[("description", ns_noop_id as *const () as usize)],
            &[],
        );
    }

    let _ = c_char::MIN;
}

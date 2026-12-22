//! Additional Foundation Objective-C classes and C helpers (`NSKeyedArchiver`,
//! `NSError`, `NSUUID`, `NSDate`, `NSNotificationCenter`, `NSOperationQueue`,
//! `NSUserDefaults`, `NSJSONSerialization`, `NSLock`, etc.).

#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::collections::HashMap;
use std::ffi::{c_char, CStr, CString};
use std::ptr;
use std::sync::{Mutex, OnceLock};

use unloved_corefoundation::{
    cf_absolute_time_get_current, cf_date_create, cf_date_get_absolute_time,
    cf_dictionary_create_mutable, cfstring_from_str, cfstring_to_rust,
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
static LOCK_STORE: OnceLock<Mutex<HashMap<usize, Box<Mutex<()>>>>> = OnceLock::new();
static USER_DEFAULTS_MAP: OnceLock<Mutex<HashMap<String, usize>>> = OnceLock::new();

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

extern "C" fn nslock_lock(this: Id, _cmd: Sel) {
    let store = LOCK_STORE.get_or_init(|| Mutex::new(HashMap::new()));
    let ptr_key = this as usize;
    let mu_ptr = {
        let mut g = store.lock().unwrap();
        let boxed = g.entry(ptr_key).or_insert_with(|| Box::new(Mutex::new(())));
        (&**boxed as *const Mutex<()>) as usize
    };
    let mu = unsafe { &*(mu_ptr as *const Mutex<()>) };
    std::mem::forget(mu.lock());
}

extern "C" fn nslock_unlock(_this: Id, _cmd: Sel) {}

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

    for name in [
        "NSKeyedArchiver",
        "NSKeyedUnarchiver",
        "NSAppleEventManager",
        "NSAssertionHandler",
        "NSAttributedString",
        "NSCharacterSet",
        "NSConstantIntegerNumber",
        "NSDateFormatter",
        "NSDecimalNumber",
        "NSException",
        "NSHashTable",
        "NSHost",
        "NSJSONSerialization",
        "NSLayoutConstraint",
        "NSLocale",
        "NSMapTable",
        "NSMutableOrderedSet",
        "NSNull",
        "NSPredicate",
        "NSSet",
        "NSMutableSet",
        "NSSortDescriptor",
        "NSTask",
        "NSThread",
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

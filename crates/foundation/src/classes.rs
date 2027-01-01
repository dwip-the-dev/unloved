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
    class_get_name, objc_alloc_instance, objc_get_class, register_native_class, sel_get_name,
    sel_register_name, Id, ObjcObject, Sel,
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
static PTHREAD_LOCK_STORE: OnceLock<
    Mutex<HashMap<usize, Box<std::mem::MaybeUninit<libc::pthread_mutex_t>>>>,
> = OnceLock::new();
static USER_DEFAULTS_MAP: OnceLock<Mutex<HashMap<String, usize>>> = OnceLock::new();
struct MapTableState {
    entries: HashMap<usize, (usize, usize)>,
    strong_keys: bool,
    strong_values: bool,
}

static MAP_TABLES: OnceLock<Mutex<HashMap<usize, MapTableState>>> = OnceLock::new();

fn map_tables() -> &'static Mutex<HashMap<usize, MapTableState>> {
    MAP_TABLES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn new_map_table(cls: Id, strong_keys: bool, strong_values: bool) -> Id {
    let obj = unloved_objc::objc_alloc_instance(cls.cast());
    if !obj.is_null() {
        map_tables().lock().unwrap().insert(
            obj as usize,
            MapTableState {
                entries: HashMap::new(),
                strong_keys,
                strong_values,
            },
        );
    }
    obj
}

extern "C" fn nsmaptable_weak_to_weak(cls: Id, _cmd: Sel) -> Id {
    new_map_table(cls, false, false)
}
extern "C" fn nsmaptable_weak_to_strong(cls: Id, _cmd: Sel) -> Id {
    new_map_table(cls, false, true)
}
extern "C" fn nsmaptable_strong_to_strong(cls: Id, _cmd: Sel) -> Id {
    new_map_table(cls, true, true)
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
    if key.is_null() {
        return;
    }
    if obj.is_null() {
        nsmaptable_remove_object_for_key(this, _cmd, key);
        return;
    }
    let mut to_release: Vec<Id> = Vec::new();
    let mut to_retain: Vec<Id> = Vec::new();
    {
        let mut tables = map_tables().lock().unwrap();
        let table = tables
            .entry(this as usize)
            .or_insert_with(|| MapTableState {
                entries: HashMap::new(),
                strong_keys: false,
                strong_values: true,
            });
        let canon = map_table_key(key);
        let old = table.entries.insert(canon, (key as usize, obj as usize));
        let (old_key, old_val) = match old {
            Some((ok, ov)) => (ok, ov),
            None => (0, 0),
        };
        if table.strong_values && old_val != obj as usize {
            to_retain.push(obj);
            if old_val != 0 {
                to_release.push(old_val as Id);
            }
        }
        if table.strong_keys && old_key != key as usize {
            to_retain.push(key);
            if old_key != 0 {
                to_release.push(old_key as Id);
            }
        }
    }
    for o in to_retain {
        unloved_objc::objc_retain(o);
    }
    for o in to_release {
        unloved_objc::objc_release(o);
    }
}
extern "C" fn nsmaptable_object_for_key(this: Id, _cmd: Sel, key: Id) -> Id {
    map_tables()
        .lock()
        .unwrap()
        .get(&(this as usize))
        .and_then(|t| t.entries.get(&map_table_key(key)).map(|&(_, v)| v))
        .unwrap_or(0) as Id
}
extern "C" fn nsmaptable_remove_object_for_key(this: Id, _cmd: Sel, key: Id) {
    let mut to_release: Vec<Id> = Vec::new();
    if let Some(t) = map_tables().lock().unwrap().get_mut(&(this as usize)) {
        if let Some((k, v)) = t.entries.remove(&map_table_key(key)) {
            if t.strong_values {
                to_release.push(v as Id);
            }
            if t.strong_keys {
                to_release.push(k as Id);
            }
        }
    }
    for o in to_release {
        unloved_objc::objc_release(o);
    }
}
struct EnumeratorState {
    items: Vec<usize>,
    cursor: usize,
}

fn enumerators() -> &'static Mutex<HashMap<usize, EnumeratorState>> {
    static MAP: OnceLock<Mutex<HashMap<usize, EnumeratorState>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

extern "C" fn nsenumerator_next_object(this: Id, _cmd: Sel) -> Id {
    let mut g = enumerators().lock().unwrap();
    let Some(st) = g.get_mut(&(this as usize)) else {
        return ptr::null_mut();
    };
    if st.cursor >= st.items.len() {
        return ptr::null_mut();
    }
    let val = st.items[st.cursor];
    st.cursor += 1;
    val as Id
}

fn make_enumerator(items: Vec<usize>) -> Id {
    let cls = unsafe { unloved_objc::objc_get_class(c"NSEnumerator".as_ptr()) };
    let obj = unloved_objc::objc_alloc_instance(cls);
    enumerators()
        .lock()
        .unwrap()
        .insert(obj as usize, EnumeratorState { items, cursor: 0 });
    obj
}

extern "C" fn nsmaptable_key_enumerator(this: Id, _cmd: Sel) -> Id {
    let keys = map_tables()
        .lock()
        .unwrap()
        .get(&(this as usize))
        .map(|t| t.entries.values().map(|&(k, _)| k).collect())
        .unwrap_or_default();
    make_enumerator(keys)
}

extern "C" fn nsmaptable_object_enumerator(this: Id, _cmd: Sel) -> Id {
    let vals = map_tables()
        .lock()
        .unwrap()
        .get(&(this as usize))
        .map(|t| t.entries.values().map(|&(_, v)| v).collect())
        .unwrap_or_default();
    make_enumerator(vals)
}

extern "C" fn nsmaptable_remove_all_objects(this: Id, _cmd: Sel) {
    let mut to_release: Vec<Id> = Vec::new();
    if let Some(t) = map_tables().lock().unwrap().get_mut(&(this as usize)) {
        for (_, (k, v)) in t.entries.drain() {
            if t.strong_values {
                to_release.push(v as Id);
            }
            if t.strong_keys {
                to_release.push(k as Id);
            }
        }
    }
    for o in to_release {
        unloved_objc::objc_release(o);
    }
}
extern "C" fn nsmaptable_count(this: Id, _cmd: Sel) -> usize {
    map_tables()
        .lock()
        .unwrap()
        .get(&(this as usize))
        .map_or(0, |t| t.entries.len())
}

fn errors() -> &'static Mutex<HashMap<usize, ErrorInfo>> {
    ERROR_INFO.get_or_init(|| Mutex::new(HashMap::new()))
}

fn user_defaults() -> &'static Mutex<HashMap<String, usize>> {
    USER_DEFAULTS_MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn registered_defaults() -> &'static Mutex<HashMap<String, usize>> {
    static MAP: OnceLock<Mutex<HashMap<String, usize>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

extern "C" fn nsdate_now(_cls: Id, _cmd: Sel) -> Id {
    cf_date_create(ptr::null(), cf_absolute_time_get_current())
        .cast_mut()
        .cast()
}

extern "C" fn nsdate_init(_this: Id, _cmd: Sel) -> Id {
    cf_date_create(ptr::null(), cf_absolute_time_get_current())
        .cast_mut()
        .cast()
}

extern "C" fn nsdate_time_interval_since_ref(this: Id, _cmd: Sel) -> f64 {
    cf_date_get_absolute_time(this.cast())
}

extern "C" fn nsdate_time_interval_since_1970(this: Id, _cmd: Sel) -> f64 {
    cf_date_get_absolute_time(this.cast()) + 978_307_200.0
}

extern "C" fn nsdate_with_interval_ref(_cls: Id, _cmd: Sel, secs: f64) -> Id {
    cf_date_create(ptr::null(), secs).cast_mut().cast()
}

extern "C" fn nsdate_with_interval_1970(_cls: Id, _cmd: Sel, secs: f64) -> Id {
    cf_date_create(ptr::null(), secs - 978_307_200.0)
        .cast_mut()
        .cast()
}

extern "C" fn nsdate_interval_since_date(this: Id, _cmd: Sel, other: Id) -> f64 {
    cf_date_get_absolute_time(this.cast()) - cf_date_get_absolute_time(other.cast())
}

extern "C" fn nsdate_compare(this: Id, _cmd: Sel, other: Id) -> isize {
    let a = cf_date_get_absolute_time(this.cast());
    let b = cf_date_get_absolute_time(other.cast());
    if a < b {
        -1
    } else if a > b {
        1
    } else {
        0
    }
}

extern "C" fn nsdate_earlier(this: Id, _cmd: Sel, other: Id) -> Id {
    if cf_date_get_absolute_time(this.cast()) <= cf_date_get_absolute_time(other.cast()) {
        this
    } else {
        other
    }
}

extern "C" fn nsdate_later(this: Id, _cmd: Sel, other: Id) -> Id {
    if cf_date_get_absolute_time(this.cast()) >= cf_date_get_absolute_time(other.cast()) {
        this
    } else {
        other
    }
}

#[derive(Clone, Debug, Default)]
struct DateComponentsState {
    era: isize,
    year: isize,
    month: isize,
    day: isize,
    hour: isize,
    minute: isize,
    second: isize,
    weekday: isize,
    week_of_year: isize,
}

const NS_UNDEFINED_DATE_COMP: isize = isize::MAX;

fn date_components_map() -> &'static Mutex<HashMap<usize, DateComponentsState>> {
    static MAP: OnceLock<Mutex<HashMap<usize, DateComponentsState>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn new_date_components_state() -> DateComponentsState {
    DateComponentsState {
        era: NS_UNDEFINED_DATE_COMP,
        year: NS_UNDEFINED_DATE_COMP,
        month: NS_UNDEFINED_DATE_COMP,
        day: NS_UNDEFINED_DATE_COMP,
        hour: NS_UNDEFINED_DATE_COMP,
        minute: NS_UNDEFINED_DATE_COMP,
        second: NS_UNDEFINED_DATE_COMP,
        weekday: NS_UNDEFINED_DATE_COMP,
        week_of_year: NS_UNDEFINED_DATE_COMP,
    }
}

fn tm_from_cf_date(date: Id) -> libc::tm {
    let abs_time = if date.is_null() {
        cf_absolute_time_get_current()
    } else {
        cf_date_get_absolute_time(date.cast())
    };
    let unix_ts = (abs_time + 978_307_200.0).floor() as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        libc::localtime_r(&raw const unix_ts, &raw mut tm);
    }
    tm
}

fn cf_date_from_tm(tm: &mut libc::tm) -> Id {
    tm.tm_isdst = -1;
    let unix_ts = unsafe { libc::mktime(tm as *mut libc::tm) };
    cf_date_create(ptr::null(), unix_ts as f64 - 978_307_200.0)
        .cast_mut()
        .cast()
}

fn days_in_month(year: i32, month: i32) -> i32 {
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 30,
    }
}

fn make_cf_str_array(items: &[&str]) -> Id {
    let ptrs: Vec<*const c_void> = items.iter().map(|s| cfstring_from_str(s)).collect();
    unsafe { cf_array_create(ptr::null(), ptrs.as_ptr(), ptrs.len() as isize, ptr::null()) }
        .cast_mut()
        .cast()
}

extern "C" fn dc_init(this: Id, _cmd: Sel) -> Id {
    if let Ok(mut m) = date_components_map().lock() {
        m.insert(this as usize, new_date_components_state());
    }
    this
}
extern "C" fn dc_year(this: Id, _cmd: Sel) -> isize {
    date_components_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|s| s.year))
        .unwrap_or(NS_UNDEFINED_DATE_COMP)
}
extern "C" fn dc_set_year(this: Id, _cmd: Sel, v: isize) {
    if let Ok(mut m) = date_components_map().lock() {
        m.entry(this as usize)
            .or_insert_with(new_date_components_state)
            .year = v;
    }
}
extern "C" fn dc_month(this: Id, _cmd: Sel) -> isize {
    date_components_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|s| s.month))
        .unwrap_or(NS_UNDEFINED_DATE_COMP)
}
extern "C" fn dc_set_month(this: Id, _cmd: Sel, v: isize) {
    if let Ok(mut m) = date_components_map().lock() {
        m.entry(this as usize)
            .or_insert_with(new_date_components_state)
            .month = v;
    }
}
extern "C" fn dc_day(this: Id, _cmd: Sel) -> isize {
    date_components_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|s| s.day))
        .unwrap_or(NS_UNDEFINED_DATE_COMP)
}
extern "C" fn dc_set_day(this: Id, _cmd: Sel, v: isize) {
    if let Ok(mut m) = date_components_map().lock() {
        m.entry(this as usize)
            .or_insert_with(new_date_components_state)
            .day = v;
    }
}
extern "C" fn dc_hour(this: Id, _cmd: Sel) -> isize {
    date_components_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|s| s.hour))
        .unwrap_or(NS_UNDEFINED_DATE_COMP)
}
extern "C" fn dc_set_hour(this: Id, _cmd: Sel, v: isize) {
    if let Ok(mut m) = date_components_map().lock() {
        m.entry(this as usize)
            .or_insert_with(new_date_components_state)
            .hour = v;
    }
}
extern "C" fn dc_minute(this: Id, _cmd: Sel) -> isize {
    date_components_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|s| s.minute))
        .unwrap_or(NS_UNDEFINED_DATE_COMP)
}
extern "C" fn dc_set_minute(this: Id, _cmd: Sel, v: isize) {
    if let Ok(mut m) = date_components_map().lock() {
        m.entry(this as usize)
            .or_insert_with(new_date_components_state)
            .minute = v;
    }
}
extern "C" fn dc_second(this: Id, _cmd: Sel) -> isize {
    date_components_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|s| s.second))
        .unwrap_or(NS_UNDEFINED_DATE_COMP)
}
extern "C" fn dc_set_second(this: Id, _cmd: Sel, v: isize) {
    if let Ok(mut m) = date_components_map().lock() {
        m.entry(this as usize)
            .or_insert_with(new_date_components_state)
            .second = v;
    }
}
extern "C" fn dc_weekday(this: Id, _cmd: Sel) -> isize {
    date_components_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|s| s.weekday))
        .unwrap_or(NS_UNDEFINED_DATE_COMP)
}
extern "C" fn dc_set_weekday(this: Id, _cmd: Sel, v: isize) {
    if let Ok(mut m) = date_components_map().lock() {
        m.entry(this as usize)
            .or_insert_with(new_date_components_state)
            .weekday = v;
    }
}
extern "C" fn dc_week_of_year(this: Id, _cmd: Sel) -> isize {
    date_components_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|s| s.week_of_year))
        .unwrap_or(NS_UNDEFINED_DATE_COMP)
}
extern "C" fn dc_set_week_of_year(this: Id, _cmd: Sel, v: isize) {
    if let Ok(mut m) = date_components_map().lock() {
        m.entry(this as usize)
            .or_insert_with(new_date_components_state)
            .week_of_year = v;
    }
}
extern "C" fn dc_era(this: Id, _cmd: Sel) -> isize {
    date_components_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|s| s.era))
        .unwrap_or(NS_UNDEFINED_DATE_COMP)
}
extern "C" fn dc_set_era(this: Id, _cmd: Sel, v: isize) {
    if let Ok(mut m) = date_components_map().lock() {
        m.entry(this as usize)
            .or_insert_with(new_date_components_state)
            .era = v;
    }
}

extern "C" fn nscal_current(cls: Id, _cmd: Sel) -> Id {
    static CAL: OnceLock<usize> = OnceLock::new();
    *CAL.get_or_init(|| unloved_objc::objc_alloc_instance(cls.cast()) as usize) as Id
}
extern "C" fn nscal_with_id(_cls: Id, _cmd: Sel, _ident: Id) -> Id {
    let cls = unsafe { objc_get_class(c"NSCalendar".as_ptr()) };
    unloved_objc::objc_alloc_instance(cls)
}
extern "C" fn nscal_identifier(_this: Id, _cmd: Sel) -> Id {
    cfstring_from_str("gregorian").cast_mut().cast()
}
extern "C" fn nscal_first_weekday(_this: Id, _cmd: Sel) -> usize {
    1 // Sunday
}
extern "C" fn nscal_components_from_date(_this: Id, _cmd: Sel, _units: usize, date: Id) -> Id {
    let tm = tm_from_cf_date(date);
    let cls = unsafe { objc_get_class(c"NSDateComponents".as_ptr()) };
    let obj = unloved_objc::objc_alloc_instance(cls);
    let st = DateComponentsState {
        era: 1,
        year: (tm.tm_year + 1900) as isize,
        month: (tm.tm_mon + 1) as isize,
        day: tm.tm_mday as isize,
        hour: tm.tm_hour as isize,
        minute: tm.tm_min as isize,
        second: tm.tm_sec as isize,
        weekday: (tm.tm_wday + 1) as isize, // Apple: 1=Sun .. 7=Sat
        week_of_year: ((tm.tm_yday + 7 - tm.tm_wday) / 7 + 1) as isize,
    };
    if let Ok(mut m) = date_components_map().lock() {
        m.insert(obj as usize, st);
    }
    obj
}
extern "C" fn nscal_date_from_components(_this: Id, _cmd: Sel, comps: Id) -> Id {
    let st = date_components_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(comps as usize)).cloned())
        .unwrap_or_else(new_date_components_state);
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    tm.tm_year = if st.year != NS_UNDEFINED_DATE_COMP {
        st.year as i32 - 1900
    } else {
        126
    };
    tm.tm_mon = if st.month != NS_UNDEFINED_DATE_COMP {
        st.month as i32 - 1
    } else {
        0
    };
    tm.tm_mday = if st.day != NS_UNDEFINED_DATE_COMP {
        st.day as i32
    } else {
        1
    };
    tm.tm_hour = if st.hour != NS_UNDEFINED_DATE_COMP {
        st.hour as i32
    } else {
        0
    };
    tm.tm_min = if st.minute != NS_UNDEFINED_DATE_COMP {
        st.minute as i32
    } else {
        0
    };
    tm.tm_sec = if st.second != NS_UNDEFINED_DATE_COMP {
        st.second as i32
    } else {
        0
    };
    cf_date_from_tm(&mut tm)
}
extern "C" fn nscal_date_by_adding_unit(
    _this: Id,
    _cmd: Sel,
    unit: usize,
    value: isize,
    date: Id,
    _opts: usize,
) -> Id {
    let mut tm = tm_from_cf_date(date);
    match unit {
        4 => tm.tm_year += value as i32,          // NSCalendarUnitYear
        8 => tm.tm_mon += value as i32,           // NSCalendarUnitMonth
        16 => tm.tm_mday += value as i32,         // NSCalendarUnitDay
        32 => tm.tm_hour += value as i32,         // NSCalendarUnitHour
        64 => tm.tm_min += value as i32,          // NSCalendarUnitMinute
        128 => tm.tm_sec += value as i32,         // NSCalendarUnitSecond
        8192 => tm.tm_mday += (value * 7) as i32, // NSCalendarUnitWeekOfYear
        _ => tm.tm_mday += value as i32,
    }
    cf_date_from_tm(&mut tm)
}
extern "C" fn nscal_date_by_adding_comps(
    _this: Id,
    _cmd: Sel,
    comps: Id,
    date: Id,
    _opts: usize,
) -> Id {
    let mut tm = tm_from_cf_date(date);
    if let Some(st) = date_components_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(comps as usize)).cloned())
    {
        if st.year != NS_UNDEFINED_DATE_COMP {
            tm.tm_year += st.year as i32;
        }
        if st.month != NS_UNDEFINED_DATE_COMP {
            tm.tm_mon += st.month as i32;
        }
        if st.day != NS_UNDEFINED_DATE_COMP {
            tm.tm_mday += st.day as i32;
        }
        if st.hour != NS_UNDEFINED_DATE_COMP {
            tm.tm_hour += st.hour as i32;
        }
        if st.minute != NS_UNDEFINED_DATE_COMP {
            tm.tm_min += st.minute as i32;
        }
        if st.second != NS_UNDEFINED_DATE_COMP {
            tm.tm_sec += st.second as i32;
        }
    }
    cf_date_from_tm(&mut tm)
}
extern "C" fn nscal_date_by_setting_hms(
    _this: Id,
    _cmd: Sel,
    h: isize,
    m: isize,
    s: isize,
    date: Id,
    _opts: usize,
) -> Id {
    let mut tm = tm_from_cf_date(date);
    tm.tm_hour = h as i32;
    tm.tm_min = m as i32;
    tm.tm_sec = s as i32;
    cf_date_from_tm(&mut tm)
}
extern "C" fn nscal_start_of_day(_this: Id, _cmd: Sel, date: Id) -> Id {
    let mut tm = tm_from_cf_date(date);
    tm.tm_hour = 0;
    tm.tm_min = 0;
    tm.tm_sec = 0;
    cf_date_from_tm(&mut tm)
}
extern "C" fn nscal_same_day(_this: Id, _cmd: Sel, d1: Id, d2: Id) -> bool {
    let a = tm_from_cf_date(d1);
    let b = tm_from_cf_date(d2);
    a.tm_year == b.tm_year && a.tm_mon == b.tm_mon && a.tm_mday == b.tm_mday
}
extern "C" fn nscal_is_today(_this: Id, _cmd: Sel, d: Id) -> bool {
    let a = tm_from_cf_date(d);
    let b = tm_from_cf_date(ptr::null_mut());
    a.tm_year == b.tm_year && a.tm_mon == b.tm_mon && a.tm_mday == b.tm_mday
}
extern "C" fn nscal_is_tomorrow(_this: Id, _cmd: Sel, d: Id) -> bool {
    let a = tm_from_cf_date(d);
    let mut b = tm_from_cf_date(ptr::null_mut());
    b.tm_mday += 1;
    let _ = unsafe { libc::mktime(&raw mut b) };
    a.tm_year == b.tm_year && a.tm_mon == b.tm_mon && a.tm_mday == b.tm_mday
}
extern "C" fn nscal_range_of_unit(
    _this: Id,
    _cmd: Sel,
    smaller: usize,
    larger: usize,
    date: Id,
) -> NSRange {
    let tm = tm_from_cf_date(date);
    if smaller == 16 && larger == 8 {
        // Day in Month
        NSRange {
            location: 1,
            length: days_in_month(tm.tm_year + 1900, tm.tm_mon + 1) as usize,
        }
    } else if smaller == 8 && larger == 4 {
        NSRange {
            location: 1,
            length: 12,
        }
    } else {
        NSRange {
            location: 1,
            length: 7,
        }
    }
}
extern "C" fn nscal_component_from_date(_this: Id, _cmd: Sel, unit: usize, date: Id) -> isize {
    let tm = tm_from_cf_date(date);
    match unit {
        4 => (tm.tm_year + 1900) as isize,
        8 => (tm.tm_mon + 1) as isize,
        16 => tm.tm_mday as isize,
        32 => tm.tm_hour as isize,
        64 => tm.tm_min as isize,
        128 => tm.tm_sec as isize,
        512 => (tm.tm_wday + 1) as isize,
        _ => 0,
    }
}
unsafe extern "C" fn nscal_get_era_ymd(
    _this: Id,
    _cmd: Sel,
    era: *mut isize,
    year: *mut isize,
    month: *mut isize,
    day: *mut isize,
    date: Id,
) {
    let tm = tm_from_cf_date(date);
    unsafe {
        if !era.is_null() {
            *era = 1;
        }
        if !year.is_null() {
            *year = (tm.tm_year + 1900) as isize;
        }
        if !month.is_null() {
            *month = (tm.tm_mon + 1) as isize;
        }
        if !day.is_null() {
            *day = tm.tm_mday as isize;
        }
    }
}

extern "C" fn nscal_date_with_era(
    _this: Id,
    _cmd: Sel,
    _era: isize,
    year: isize,
    month: isize,
    day: isize,
    hour: isize,
    minute: isize,
    second: isize,
    _nanos: isize,
) -> Id {
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    tm.tm_year = year as i32 - 1900;
    tm.tm_mon = month as i32 - 1;
    tm.tm_mday = day as i32;
    tm.tm_hour = hour as i32;
    tm.tm_min = minute as i32;
    tm.tm_sec = second as i32;
    cf_date_from_tm(&mut tm)
}

extern "C" fn nscal_next_date_after(
    _this: Id,
    _cmd: Sel,
    after: Id,
    comps: Id,
    _opts: usize,
) -> Id {
    let mut tm = tm_from_cf_date(after);
    if let Some(st) = date_components_map()
        .lock()
        .ok()
        .and_then(|m| m.get(&(comps as usize)).cloned())
    {
        if st.hour != NS_UNDEFINED_DATE_COMP {
            tm.tm_hour = st.hour as i32;
        }
        if st.minute != NS_UNDEFINED_DATE_COMP {
            tm.tm_min = st.minute as i32;
        }
        if st.second != NS_UNDEFINED_DATE_COMP {
            tm.tm_sec = st.second as i32;
        }
    }
    let after_ts = cf_date_get_absolute_time(after.cast());
    let mut candidate = cf_date_from_tm(&mut tm);
    if cf_date_get_absolute_time(candidate.cast()) <= after_ts {
        tm.tm_mday += 1;
        candidate = cf_date_from_tm(&mut tm);
    }
    candidate
}

extern "C" fn nscal_short_weekdays(_this: Id, _cmd: Sel) -> Id {
    make_cf_str_array(&["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"])
}
extern "C" fn nscal_very_short_weekdays(_this: Id, _cmd: Sel) -> Id {
    make_cf_str_array(&["S", "M", "T", "W", "T", "F", "S"])
}
extern "C" fn nscal_weekdays(_this: Id, _cmd: Sel) -> Id {
    make_cf_str_array(&[
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ])
}
extern "C" fn nscal_short_months(_this: Id, _cmd: Sel) -> Id {
    make_cf_str_array(&[
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ])
}
extern "C" fn nscal_months(_this: Id, _cmd: Sel) -> Id {
    make_cf_str_array(&[
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ])
}

extern "C" fn nscfstring_appending_format(this: Id, _cmd: Sel, fmt: Id) -> Id {
    let a = cfstring_to_rust(this.cast()).unwrap_or_default();
    let b = cfstring_to_rust(fmt.cast()).unwrap_or_default();
    cfstring_from_str(&format!("{a}{b}")).cast_mut().cast()
}

extern "C" fn nscfdictionary_all_values(this: Id, cmd: Sel) -> Id {
    nscfdictionary_object_enumerator(this, cmd)
}

pub(crate) extern "C" fn nserror_with_domain(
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

#[derive(Clone)]
struct NotificationObserver {
    _id: u64,
    observer: usize,
    selector: usize,
    name: Option<NotificationNameKey>,
    object: usize,
    block: usize,
}

type NotificationNameKey = (Option<String>, usize);

struct NotificationInfo {
    name: usize,
    object: usize,
    user_info: usize,
}

struct NotificationState {
    next_id: u64,
    observers: Vec<NotificationObserver>,
    notifications: HashMap<usize, NotificationInfo>,
}

fn notification_state() -> &'static Mutex<NotificationState> {
    static STATE: OnceLock<Mutex<NotificationState>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(NotificationState {
            next_id: 1,
            observers: Vec::new(),
            notifications: HashMap::new(),
        })
    })
}

fn notification_name_key(name: Id) -> Option<NotificationNameKey> {
    if name.is_null() {
        None
    } else {
        Some((cfstring_to_rust(name.cast()), name as usize))
    }
}

fn notification_names_equal(a: &NotificationNameKey, b: &NotificationNameKey) -> bool {
    match (&a.0, &b.0) {
        (Some(a), Some(b)) => a == b,
        _ => a.1 == b.1,
    }
}

fn new_notification_token() -> Id {
    let cls = unsafe { objc_get_class(c"NSObject".as_ptr()) };
    if cls.is_null() {
        return ptr::null_mut();
    }
    objc_alloc_instance(cls)
}

fn register_notification_observer(observer: NotificationObserver) {
    if let Ok(mut state) = notification_state().lock() {
        state.observers.push(observer);
    }
}

extern "C" fn ns_notif_add_observer_selector(
    _this: Id,
    _cmd: Sel,
    observer: Id,
    selector: Sel,
    name: Id,
    object: Id,
) {
    if observer.is_null() || selector.is_null() {
        return;
    }
    let id = {
        let mut state = match notification_state().lock() {
            Ok(s) => s,
            Err(_) => return,
        };
        let id = state.next_id;
        state.next_id = state.next_id.wrapping_add(1);
        id
    };
    register_notification_observer(NotificationObserver {
        _id: id,
        observer: observer as usize,
        selector: selector as usize,
        name: notification_name_key(name),
        object: object as usize,
        block: 0,
    });
}

extern "C" fn ns_notif_add_observer_block(
    _this: Id,
    _cmd: Sel,
    name: Id,
    object: Id,
    _queue: Id,
    block: Id,
) -> Id {
    // Return a real NSObject observer token so callers can safely retain/remove it.
    let token = new_notification_token();
    if token.is_null() {
        return ptr::null_mut();
    }
    if !block.is_null() {
        unloved_objc::objc_retain(block);
    }
    let id = {
        let mut state = match notification_state().lock() {
            Ok(s) => s,
            Err(_) => return token,
        };
        let id = state.next_id;
        state.next_id = state.next_id.wrapping_add(1);
        id
    };
    register_notification_observer(NotificationObserver {
        _id: id,
        observer: token as usize,
        selector: 0,
        name: notification_name_key(name),
        object: object as usize,
        block: block as usize,
    });
    token
}

fn remove_notification_observers(mut predicate: impl FnMut(&NotificationObserver) -> bool) {
    let removed: Vec<NotificationObserver> = {
        let mut state = match notification_state().lock() {
            Ok(s) => s,
            Err(_) => return,
        };
        let mut removed = Vec::new();
        let mut kept = Vec::with_capacity(state.observers.len());
        for obs in state.observers.drain(..) {
            if predicate(&obs) {
                removed.push(obs);
            } else {
                kept.push(obs);
            }
        }
        state.observers = kept;
        removed
    };
    for obs in removed {
        if obs.block != 0 {
            unloved_objc::objc_release(obs.block as Id);
        }
    }
}

extern "C" fn ns_notif_remove_observer(_this: Id, _cmd: Sel, observer: Id) {
    if observer.is_null() {
        return;
    }
    let observer = observer as usize;
    remove_notification_observers(|o| o.observer == observer);
}

extern "C" fn ns_notif_remove_observer_name_object(
    _this: Id,
    _cmd: Sel,
    observer: Id,
    name: Id,
    object: Id,
) {
    if observer.is_null() {
        return;
    }
    let observer = observer as usize;
    let name_key = notification_name_key(name);
    let name_is_nil = name.is_null();
    let object_is_nil = object.is_null();
    let object = object as usize;
    remove_notification_observers(|o| {
        if o.observer != observer {
            return false;
        }
        if !name_is_nil {
            let Some(obs_name) = o.name.as_ref() else {
                return false;
            };
            let Some(req_name) = name_key.as_ref() else {
                return false;
            };
            if !notification_names_equal(obs_name, req_name) {
                return false;
            }
        }
        object_is_nil || o.object == object
    });
}

fn create_notification_object(name: Id, object: Id, user_info: Id) -> Id {
    let cls = unsafe { objc_get_class(c"NSNotification".as_ptr()) };
    if cls.is_null() {
        return ptr::null_mut();
    }
    let notif = objc_alloc_instance(cls);
    if notif.is_null() {
        return ptr::null_mut();
    }
    if let Ok(mut state) = notification_state().lock() {
        state.notifications.insert(
            notif as usize,
            NotificationInfo {
                name: name as usize,
                object: object as usize,
                user_info: user_info as usize,
            },
        );
    }
    notif
}

fn invoke_notification_block(block: usize, notification: Id) {
    if block == 0 {
        return;
    }
    #[repr(C)]
    struct NotificationBlock {
        isa: *const c_void,
        flags: i32,
        reserved: i32,
        invoke: Option<unsafe extern "C" fn(*mut c_void, Id)>,
    }
    // SAFETY: `block` is an ObjC Block with a `void (^)(NSNotification*)` signature.
    unsafe {
        let invoke = (*(block as *const NotificationBlock)).invoke;
        if let Some(invoke) = invoke {
            invoke(block as *mut c_void, notification);
        }
    }
}

fn send_notification_to_observer(observer: Id, selector: Sel, notification: Id) {
    if observer.is_null() || selector.is_null() {
        return;
    }
    let msg_send = unloved_objc::resolve_objc_symbol("objc_msgSend").unwrap_or(0);
    if msg_send == 0 {
        return;
    }
    // SAFETY: `observer` implements the supplied selector taking one object argument.
    let send: extern "C" fn(Id, Sel, Id) = unsafe { std::mem::transmute(msg_send) };
    send(observer, selector, notification);
}

fn post_notification_impl(name: Id, object: Id, user_info: Id) {
    let name_key = notification_name_key(name);
    let observers: Vec<NotificationObserver> = {
        let state = match notification_state().lock() {
            Ok(s) => s,
            Err(_) => return,
        };
        state
            .observers
            .iter()
            .filter(|o| {
                match (&o.name, &name_key) {
                    (None, _) => {}
                    (Some(obs_name), Some(post_name)) => {
                        if !notification_names_equal(obs_name, post_name) {
                            return false;
                        }
                    }
                    (Some(_), None) => return false,
                }
                o.object == 0 || o.object == object as usize
            })
            .cloned()
            .collect()
    };
    let notification = create_notification_object(name, object, user_info);
    for obs in observers {
        if obs.block != 0 {
            invoke_notification_block(obs.block, notification);
        } else {
            send_notification_to_observer(obs.observer as Id, obs.selector as Sel, notification);
        }
    }
}

extern "C" fn ns_notif_post_name_object(_this: Id, _cmd: Sel, name: Id, object: Id) {
    post_notification_impl(name, object, ptr::null_mut());
}

extern "C" fn ns_notif_post_name_object_user_info(
    _this: Id,
    _cmd: Sel,
    name: Id,
    object: Id,
    user_info: Id,
) {
    post_notification_impl(name, object, user_info);
}

extern "C" fn ns_notification_name(this: Id, _cmd: Sel) -> Id {
    notification_state()
        .lock()
        .ok()
        .and_then(|s| s.notifications.get(&(this as usize)).map(|n| n.name as Id))
        .unwrap_or(ptr::null_mut())
}

extern "C" fn ns_notification_object(this: Id, _cmd: Sel) -> Id {
    notification_state()
        .lock()
        .ok()
        .and_then(|s| {
            s.notifications
                .get(&(this as usize))
                .map(|n| n.object as Id)
        })
        .unwrap_or(ptr::null_mut())
}

extern "C" fn ns_notification_user_info(this: Id, _cmd: Sel) -> Id {
    notification_state()
        .lock()
        .ok()
        .and_then(|s| {
            s.notifications
                .get(&(this as usize))
                .map(|n| n.user_info as Id)
        })
        .unwrap_or(ptr::null_mut())
}

extern "C" fn ns_shared_user_defaults(cls: Id, _cmd: Sel) -> Id {
    static UD: OnceLock<usize> = OnceLock::new();
    let cls_addr = cls as usize;
    *UD.get_or_init(|| unloved_objc::objc_alloc_instance(cls_addr as _) as usize) as Id
}

extern "C" fn ns_user_defaults_init_with_suite(this: Id, _cmd: Sel, _suite: Id) -> Id {
    this
}

extern "C" fn ns_user_defaults_object_for_key(_this: Id, _cmd: Sel, key: Id) -> Id {
    let k = cfstring_to_rust(key.cast()).unwrap_or_default();
    if k == "encodingList" {
        // Force a minimal UTF-8-only candidate list to avoid CotEditor's
        // crash-prone multi-encoding candidate path.
        let value: i64 = 0x0800_0100;
        let number = unsafe {
            unloved_corefoundation::cf_number_create(ptr::null(), 4, (&raw const value).cast())
        };
        let values = [number];
        let array = unsafe {
            unloved_corefoundation::cf_array_create(ptr::null(), values.as_ptr(), 1, ptr::null())
        };
        return array.cast_mut().cast();
    }
    if std::env::var_os("UNLOVED_TRACE_DEFAULTS").is_some() {
        eprintln!("[DEFAULTS] objectForKey: {k}");
    }
    let stored = user_defaults()
        .lock()
        .ok()
        .and_then(|m| m.get(&k).copied())
        .or_else(|| argument_domain_defaults().get(&k).copied())
        .or_else(|| {
            registered_defaults()
                .lock()
                .ok()
                .and_then(|m| m.get(&k).copied())
        })
        .unwrap_or(0);
    if stored != 0 {
        return stored as Id;
    }
    // KeyboardShortcuts.Shortcut is Codable with the two Carbon fields.
    // Maccy provides initial shortcuts through Name(initial:), which writes
    // them to UserDefaults on first access; seed them when no saved value
    // exists so global hotkeys are actually registered.
    let shortcut_json = match k.as_str() {
        "KeyboardShortcuts_popup" => Some(r#"{"carbonKeyCode":8,"carbonModifiers":768}"#),
        "KeyboardShortcuts_pin" => Some(r#"{"carbonKeyCode":35,"carbonModifiers":2048}"#),
        "KeyboardShortcuts_delete" => Some(r#"{"carbonKeyCode":51,"carbonModifiers":2048}"#),
        "KeyboardShortcuts_togglePreview" => Some(r#"{"carbonKeyCode":49,"carbonModifiers":4096}"#),
        _ => None,
    };
    if let Some(json) = shortcut_json {
        let cls = unsafe { objc_get_class(c"NSString".as_ptr()) };
        if !cls.is_null() {
            let raw = objc_alloc_instance(cls);
            if !raw.is_null() {
                let c_json = CString::new(json).unwrap_or_default();
                let init_sel = sel_register_name(c"initWithUTF8String:".as_ptr());
                let msg_send = unloved_objc::resolve_objc_symbol("objc_msgSend").unwrap_or(0);
                let init: extern "C" fn(Id, Sel, *const c_char) -> Id =
                    unsafe { std::mem::transmute(msg_send) };
                let obj = init(raw, init_sel, c_json.as_ptr());
                if !obj.is_null() {
                    if let Ok(mut m) = user_defaults().lock() {
                        m.insert(k, obj as usize);
                    }
                    return obj;
                }
            }
        }
    }
    0 as Id
}

extern "C" fn ns_user_defaults_set_object(_this: Id, _cmd: Sel, val: Id, key: Id) {
    let k = cfstring_to_rust(key.cast()).unwrap_or_default();
    if !val.is_null() {
        unloved_objc::objc_retain(val);
    }
    let old = user_defaults().lock().ok().and_then(|mut m| {
        if val.is_null() {
            m.remove(&k)
        } else {
            m.insert(k, val as usize)
        }
    });
    if let Some(old_val) = old {
        if old_val != 0 && old_val != val as usize {
            unloved_objc::objc_release(old_val as Id);
        }
    }
}

extern "C" fn ns_user_defaults_set_bool_for_key(this: Id, cmd: Sel, val: bool, key: Id) {
    let obj = unloved_corefoundation::bool_singleton(val);
    ns_user_defaults_set_object(this, cmd, obj.cast_mut().cast(), key);
}

extern "C" fn ns_user_defaults_set_integer_for_key(this: Id, cmd: Sel, val: isize, key: Id) {
    let v = val as i64;
    let obj =
        unsafe { unloved_corefoundation::cf_number_create(ptr::null(), 4, (&raw const v).cast()) };
    ns_user_defaults_set_object(this, cmd, obj.cast_mut().cast(), key);
    if !obj.is_null() {
        unloved_corefoundation::cf_release(obj.cast());
    }
}

extern "C" fn ns_user_defaults_set_double_for_key(this: Id, cmd: Sel, val: f64, key: Id) {
    let obj = unsafe {
        unloved_corefoundation::cf_number_create(ptr::null(), 13, (&raw const val).cast())
    };
    ns_user_defaults_set_object(this, cmd, obj.cast_mut().cast(), key);
    if !obj.is_null() {
        unloved_corefoundation::cf_release(obj.cast());
    }
}

extern "C" fn ns_user_defaults_remove_object_for_key(this: Id, cmd: Sel, key: Id) {
    ns_user_defaults_set_object(this, cmd, ptr::null_mut(), key);
}

extern "C" fn ns_user_defaults_register_defaults(_this: Id, _cmd: Sel, dict: Id) {
    if dict.is_null() {
        return;
    }
    let entries = unloved_corefoundation::cf_dictionary_entries(dict.cast());
    if let Ok(mut map) = registered_defaults().lock() {
        for (k, v_addr) in entries {
            if v_addr != 0 {
                unloved_objc::objc_retain(v_addr as Id);
                if let Some(old_val) = map.insert(k, v_addr) {
                    if old_val != 0 && old_val != v_addr {
                        unloved_objc::objc_release(old_val as Id);
                    }
                }
            }
        }
    }
}

extern "C" fn ns_user_defaults_dictionary_rep(_this: Id, _cmd: Sel) -> Id {
    let dict = cf_dictionary_create_mutable(ptr::null(), 0, ptr::null(), ptr::null());
    if let Ok(m) = registered_defaults().lock() {
        for (k, &v) in m.iter() {
            let kref = cfstring_from_str(k);
            unloved_corefoundation::cf_dictionary_set_value(dict, kref.cast(), v as *const c_void);
        }
    }
    if let Ok(m) = user_defaults().lock() {
        for (k, &v) in m.iter() {
            let kref = cfstring_from_str(k);
            unloved_corefoundation::cf_dictionary_set_value(dict, kref.cast(), v as *const c_void);
        }
    }
    dict.cast()
}

extern "C" fn ns_user_defaults_persistent_domain(this: Id, cmd: Sel, _name: Id) -> Id {
    ns_user_defaults_dictionary_rep(this, cmd)
}

fn argument_domain_defaults() -> &'static HashMap<String, usize> {
    static MAP: OnceLock<HashMap<String, usize>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut m = HashMap::new();
        let args: Vec<String> = std::env::args().collect();
        let mut i = 1;
        while i + 1 < args.len() {
            if let Some(key) = args[i].strip_prefix('-') {
                if !key.is_empty() && !key.starts_with('-') {
                    let val = &args[i + 1];
                    let cf: usize = match val.as_str() {
                        "YES" | "yes" | "TRUE" | "true" => {
                            unloved_corefoundation::bool_singleton(true) as usize
                        }
                        "NO" | "no" | "FALSE" | "false" => {
                            unloved_corefoundation::bool_singleton(false) as usize
                        }
                        _ => cfstring_from_str(val) as usize,
                    };
                    if cf != 0 {
                        m.insert(key.to_string(), cf);
                    }
                    i += 2;
                    continue;
                }
            }
            i += 1;
        }
        m
    })
}

extern "C" fn ns_user_defaults_bool_for_key(this: Id, cmd: Sel, key: Id) -> bool {
    let obj = ns_user_defaults_object_for_key(this, cmd, key);
    if obj.is_null() {
        return false;
    }
    match unsafe { cf_payload_ref(obj.cast()) } {
        Some(CfPayload::Boolean(b)) => *b,
        Some(CfPayload::NumberI64(n)) => *n != 0,
        Some(CfPayload::String(s)) => {
            matches!(s.trim().to_ascii_lowercase().as_str(), "yes" | "true" | "1")
        }
        _ => false,
    }
}

extern "C" fn ns_user_defaults_integer_for_key(this: Id, cmd: Sel, key: Id) -> isize {
    let obj = ns_user_defaults_object_for_key(this, cmd, key);
    if obj.is_null() {
        return 0;
    }
    match unsafe { cf_payload_ref(obj.cast()) } {
        Some(CfPayload::NumberI64(n)) => *n as isize,
        Some(CfPayload::NumberF64(f)) => *f as isize,
        Some(CfPayload::Boolean(b)) => isize::from(*b),
        _ => 0,
    }
}

extern "C" fn ns_user_defaults_double_for_key(this: Id, cmd: Sel, key: Id) -> f64 {
    let obj = ns_user_defaults_object_for_key(this, cmd, key);
    if obj.is_null() {
        return 0.0;
    }
    match unsafe { cf_payload_ref(obj.cast()) } {
        Some(CfPayload::NumberF64(f)) => *f,
        Some(CfPayload::NumberI64(n)) => *n as f64,
        Some(CfPayload::Boolean(b)) => f64::from(u8::from(*b)),
        _ => 0.0,
    }
}

extern "C" fn ns_user_defaults_synchronize(_this: Id, _cmd: Sel) -> bool {
    true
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

fn lock_locale_ids() -> std::sync::MutexGuard<'static, std::collections::HashMap<usize, String>> {
    ns_locale_ids()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn locale_id_for(obj: Id) -> String {
    let guard = lock_locale_ids();
    guard
        .get(&(obj as usize))
        .cloned()
        .unwrap_or_else(|| "en_US".to_string())
}

extern "C" fn nslocale_init_with_identifier(this: Id, _cmd: Sel, identifier: Id) -> Id {
    let ident = cfstring_to_rust(identifier.cast()).unwrap_or_else(|| "en_US".to_string());
    lock_locale_ids().insert(this as usize, ident);
    this
}

extern "C" fn nslocale_current_locale(_cls: Id, _cmd: Sel) -> Id {
    static CURRENT_LOCALE: OnceLock<usize> = OnceLock::new();
    let obj = *CURRENT_LOCALE.get_or_init(|| {
        let cls = unsafe { unloved_objc::objc_get_class(c"NSLocale".as_ptr()) };
        let obj = unloved_objc::objc_alloc_instance(cls) as usize;
        lock_locale_ids().insert(obj, "en_US".to_string());
        obj
    });
    // Keep one owning reference in the cache and hand callers an additional
    // retained reference so releasing the returned object cannot free it.
    unloved_objc::objc_retain(obj as Id);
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
    unsafe {
        cf_array_create(
            ptr::null(),
            values.as_ptr(),
            values.len() as isize,
            ptr::null(),
        )
    }
    .cast_mut()
    .cast()
}

extern "C" fn ns_assertion_current_handler(cls: Id, _cmd: Sel) -> Id {
    static HANDLER: OnceLock<usize> = OnceLock::new();
    *HANDLER.get_or_init(|| unloved_objc::objc_alloc_instance(cls.cast()) as usize) as Id
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\r' | b'\n')
        {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self, depth: usize) -> Option<Id> {
        if depth > 64 {
            return None;
        }
        self.skip_ws();
        match self.peek()? {
            b'"' => self
                .parse_string()
                .map(|s| cfstring_from_str(&s).cast_mut().cast()),
            b'{' => self.parse_object(depth + 1),
            b'[' => self.parse_array(depth + 1),
            b't' if self.bytes[self.pos..].starts_with(b"true") => {
                self.pos += 4;
                Some(
                    unloved_corefoundation::bool_singleton(true)
                        .cast_mut()
                        .cast(),
                )
            }
            b'f' if self.bytes[self.pos..].starts_with(b"false") => {
                self.pos += 5;
                Some(
                    unloved_corefoundation::bool_singleton(false)
                        .cast_mut()
                        .cast(),
                )
            }
            b'n' if self.bytes[self.pos..].starts_with(b"null") => {
                self.pos += 4;
                Some(unloved_corefoundation::cf_null_singleton() as Id)
            }
            b'-' | b'0'..=b'9' => self.parse_number(),
            _ => None,
        }
    }

    fn parse_string(&mut self) -> Option<String> {
        if self.peek()? != b'"' {
            return None;
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            match b {
                b'"' => return Some(out),
                b'\\' => {
                    let esc = *self.bytes.get(self.pos)?;
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hex = std::str::from_utf8(self.bytes.get(self.pos..self.pos + 4)?)
                                .ok()?;
                            let code = u32::from_str_radix(hex, 16).ok()?;
                            self.pos += 4;
                            if (0xD800..=0xDBFF).contains(&code)
                                && self.bytes.get(self.pos..self.pos + 2) == Some(b"\\u")
                            {
                                let low_hex = std::str::from_utf8(
                                    self.bytes.get(self.pos + 2..self.pos + 6)?,
                                )
                                .ok()?;
                                let low = u32::from_str_radix(low_hex, 16).ok()?;
                                self.pos += 6;
                                let combined = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                                out.push(char::from_u32(combined)?);
                            } else {
                                out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                            }
                        }
                        _ => return None,
                    }
                }
                _ => {
                    // Decode UTF-8 sequence starting at `self.pos - 1`.
                    let start = self.pos - 1;
                    let ch_len = match b {
                        0..=0x7F => 1,
                        0xC0..=0xDF => 2,
                        0xE0..=0xEF => 3,
                        0xF0..=0xF7 => 4,
                        _ => return None,
                    };
                    let end = start + ch_len;
                    let s = std::str::from_utf8(self.bytes.get(start..end)?).ok()?;
                    out.push_str(s);
                    self.pos = end;
                }
            }
        }
        None
    }

    fn parse_number(&mut self) -> Option<Id> {
        let start = self.pos;
        let mut is_float = false;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        if self.peek() == Some(b'.') {
            is_float = true;
            self.pos += 1;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            is_float = true;
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
        if is_float {
            let v: f64 = s.parse().ok()?;
            Some(
                unsafe {
                    unloved_corefoundation::cf_number_create(ptr::null(), 13, (&raw const v).cast())
                }
                .cast_mut()
                .cast(),
            )
        } else if let Ok(v) = s.parse::<i64>() {
            Some(
                unsafe {
                    unloved_corefoundation::cf_number_create(ptr::null(), 4, (&raw const v).cast())
                }
                .cast_mut()
                .cast(),
            )
        } else {
            let v: f64 = s.parse().ok()?;
            Some(
                unsafe {
                    unloved_corefoundation::cf_number_create(ptr::null(), 13, (&raw const v).cast())
                }
                .cast_mut()
                .cast(),
            )
        }
    }

    fn parse_array(&mut self, depth: usize) -> Option<Id> {
        self.pos += 1; // '['
        let mut items: Vec<*const c_void> = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Some(
                unsafe { cf_array_create(ptr::null(), ptr::null(), 0, ptr::null()) }
                    .cast_mut()
                    .cast(),
            );
        }
        loop {
            let val = self.parse_value(depth)?;
            items.push(val.cast());
            self.skip_ws();
            match self.peek()? {
                b',' => self.pos += 1,
                b']' => {
                    self.pos += 1;
                    return Some(
                        unsafe {
                            cf_array_create(
                                ptr::null(),
                                items.as_ptr(),
                                items.len() as isize,
                                ptr::null(),
                            )
                        }
                        .cast_mut()
                        .cast(),
                    );
                }
                _ => return None,
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Option<Id> {
        self.pos += 1; // '{'
        let dict = cf_dictionary_create_mutable(ptr::null(), 0, ptr::null(), ptr::null());
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Some(dict.cast());
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek()? != b':' {
                return None;
            }
            self.pos += 1;
            let val = self.parse_value(depth)?;
            let kref = cfstring_from_str(&key);
            unloved_corefoundation::cf_dictionary_set_value(dict, kref.cast(), val.cast());
            self.skip_ws();
            match self.peek()? {
                b',' => self.pos += 1,
                b'}' => {
                    self.pos += 1;
                    return Some(dict.cast());
                }
                _ => return None,
            }
        }
    }
}

extern "C" fn ns_json_object_with_data(
    _cls: Id,
    _cmd: Sel,
    data: Id,
    _options: usize,
    error: *mut Id,
) -> Id {
    if !error.is_null() {
        unsafe { *error = ptr::null_mut() };
    }
    if data.is_null() {
        return ptr::null_mut();
    }
    let ptr = cf_data_get_byte_ptr(data.cast());
    let len = cf_data_get_length(data.cast());
    if ptr.is_null() || len <= 0 {
        return ptr::null_mut();
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len as usize) };
    let mut parser = JsonParser { bytes, pos: 0 };
    if let Some(val) = parser.parse_value(0) {
        parser.skip_ws();
        if parser.pos == parser.bytes.len() {
            return val;
        }
    }
    ptr::null_mut()
}

extern "C" fn nsassertion_handle_failure_fn(
    _this: Id,
    _cmd: Sel,
    func: Id,
    file: Id,
    line: usize,
    description: Id,
) {
    let func = cfstring_to_rust(func.cast()).unwrap_or_default();
    let file = cfstring_to_rust(file.cast()).unwrap_or_default();
    let desc = cfstring_to_rust(description.cast()).unwrap_or_default();
    tracing::error!("NSAssertionHandler failure in {func} at {file}:{line}: {desc}");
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

#[derive(Default)]
struct DateFormatterState {
    date_style: usize,
    time_style: usize,
    format: Option<String>,
}

fn date_formatters() -> &'static Mutex<HashMap<usize, DateFormatterState>> {
    static MAP: OnceLock<Mutex<HashMap<usize, DateFormatterState>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

extern "C" fn nsdate_formatter_set_date_style(this: Id, _cmd: Sel, style: usize) {
    if let Ok(mut map) = date_formatters().lock() {
        map.entry(this as usize).or_default().date_style = style;
    }
}

extern "C" fn nsdate_formatter_date_style(this: Id, _cmd: Sel) -> usize {
    date_formatters()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|s| s.date_style))
        .unwrap_or(0)
}

extern "C" fn nsdate_formatter_set_time_style(this: Id, _cmd: Sel, style: usize) {
    if let Ok(mut map) = date_formatters().lock() {
        map.entry(this as usize).or_default().time_style = style;
    }
}

extern "C" fn nsdate_formatter_time_style(this: Id, _cmd: Sel) -> usize {
    date_formatters()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).map(|s| s.time_style))
        .unwrap_or(0)
}

extern "C" fn nsdate_formatter_set_format(this: Id, _cmd: Sel, fmt: Id) {
    let text = cfstring_to_rust(fmt.cast()).unwrap_or_default();
    if let Ok(mut map) = date_formatters().lock() {
        map.entry(this as usize).or_default().format = Some(text);
    }
}

extern "C" fn nsdate_formatter_string_from_date(this: Id, _cmd: Sel, date: Id) -> Id {
    let custom_fmt = date_formatters()
        .lock()
        .ok()
        .and_then(|m| m.get(&(this as usize)).and_then(|s| s.format.clone()));
    let pattern = custom_fmt.unwrap_or_else(|| "HH:mm:ss".to_string());
    let strftime_fmt = pattern
        .replace("yyyy", "%Y")
        .replace("yy", "%y")
        .replace("MMMM", "%B")
        .replace("MMM", "%b")
        .replace("MM", "%m")
        .replace("EEEE", "%A")
        .replace("EEE", "%a")
        .replace("dd", "%d")
        .replace("HH", "%H")
        .replace("hh", "%I")
        .replace("mm", "%M")
        .replace("ss", "%S")
        .replace("d", "%-d")
        .replace("a", "%p");
    let c_fmt = std::ffi::CString::new(strftime_fmt).unwrap_or_else(|_| c"%H:%M:%S".to_owned());
    let tm = tm_from_cf_date(date);
    let mut buf = [0u8; 128];
    unsafe {
        let n = libc::strftime(
            buf.as_mut_ptr().cast(),
            buf.len(),
            c_fmt.as_ptr(),
            &raw const tm,
        );
        if n > 0 {
            let s = String::from_utf8_lossy(&buf[..n]);
            return cfstring_from_str(&s).cast_mut().cast();
        }
    }
    cfstring_from_str("").cast_mut().cast()
}

extern "C" fn nsdate_formatter_date_format(this: Id, _cmd: Sel) -> Id {
    let st = date_formatters()
        .lock()
        .ok()
        .and_then(|m| {
            m.get(&(this as usize))
                .map(|s| (s.date_style, s.time_style, s.format.clone()))
        })
        .unwrap_or((0, 0, None));
    if let Some(custom) = st.2 {
        return cfstring_from_str(&custom).cast_mut().cast();
    }
    let pattern = match (st.0, st.1) {
        (0, 0) => "",
        (1, 0) => "M/d/yy",
        (2, 0) => "MMM d, y",
        (3, 0) => "MMMM d, y",
        (4, 0) => "EEEE, MMMM d, y",
        (0, 1) => "h:mm a",
        (0, 2) => "h:mm:ss a",
        (0, _) => "h:mm:ss a z",
        (_, _) => "M/d/yy, h:mm a",
    };
    cfstring_from_str(pattern).cast_mut().cast()
}

extern "C" fn nsdate_formatter_set_locale(_this: Id, _cmd: Sel, _locale: Id) {}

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
        &[
            ("init", nsdate_init as *const () as usize),
            (
                "timeIntervalSinceReferenceDate",
                nsdate_time_interval_since_ref as *const () as usize,
            ),
            (
                "timeIntervalSince1970",
                nsdate_time_interval_since_1970 as *const () as usize,
            ),
            (
                "timeIntervalSinceDate:",
                nsdate_interval_since_date as *const () as usize,
            ),
            ("compare:", nsdate_compare as *const () as usize),
            ("earlierDate:", nsdate_earlier as *const () as usize),
            ("laterDate:", nsdate_later as *const () as usize),
        ],
        &[
            ("date", nsdate_now as *const () as usize),
            (
                "dateWithTimeIntervalSinceReferenceDate:",
                nsdate_with_interval_ref as *const () as usize,
            ),
            (
                "dateWithTimeIntervalSince1970:",
                nsdate_with_interval_1970 as *const () as usize,
            ),
        ],
    );
    register_native_class(
        "NSDateComponents",
        Some("NSObject"),
        obj_sz,
        &[
            ("init", dc_init as *const () as usize),
            ("era", dc_era as *const () as usize),
            ("setEra:", dc_set_era as *const () as usize),
            ("year", dc_year as *const () as usize),
            ("setYear:", dc_set_year as *const () as usize),
            ("month", dc_month as *const () as usize),
            ("setMonth:", dc_set_month as *const () as usize),
            ("day", dc_day as *const () as usize),
            ("setDay:", dc_set_day as *const () as usize),
            ("hour", dc_hour as *const () as usize),
            ("setHour:", dc_set_hour as *const () as usize),
            ("minute", dc_minute as *const () as usize),
            ("setMinute:", dc_set_minute as *const () as usize),
            ("second", dc_second as *const () as usize),
            ("setSecond:", dc_set_second as *const () as usize),
            ("weekday", dc_weekday as *const () as usize),
            ("setWeekday:", dc_set_weekday as *const () as usize),
            ("weekOfYear", dc_week_of_year as *const () as usize),
            ("setWeekOfYear:", dc_set_week_of_year as *const () as usize),
            ("setTimeZone:", ns_noop_void as *const () as usize),
            ("setCalendar:", ns_noop_void as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "NSCalendar",
        Some("NSObject"),
        obj_sz,
        &[
            ("calendarIdentifier", nscal_identifier as *const () as usize),
            ("firstWeekday", nscal_first_weekday as *const () as usize),
            ("setFirstWeekday:", ns_noop_void as *const () as usize),
            ("setLocale:", ns_noop_void as *const () as usize),
            ("setTimeZone:", ns_noop_void as *const () as usize),
            (
                "components:fromDate:",
                nscal_components_from_date as *const () as usize,
            ),
            (
                "dateFromComponents:",
                nscal_date_from_components as *const () as usize,
            ),
            (
                "dateByAddingUnit:value:toDate:options:",
                nscal_date_by_adding_unit as *const () as usize,
            ),
            (
                "dateByAddingComponents:toDate:options:",
                nscal_date_by_adding_comps as *const () as usize,
            ),
            (
                "dateBySettingHour:minute:second:ofDate:options:",
                nscal_date_by_setting_hms as *const () as usize,
            ),
            (
                "getEra:year:month:day:fromDate:",
                nscal_get_era_ymd as *const () as usize,
            ),
            (
                "dateWithEra:year:month:day:hour:minute:second:nanosecond:",
                nscal_date_with_era as *const () as usize,
            ),
            (
                "nextDateAfterDate:matchingComponents:options:",
                nscal_next_date_after as *const () as usize,
            ),
            (
                "startOfDayForDate:",
                nscal_start_of_day as *const () as usize,
            ),
            (
                "isDate:inSameDayAsDate:",
                nscal_same_day as *const () as usize,
            ),
            ("isDateInToday:", nscal_is_today as *const () as usize),
            ("isDateInTomorrow:", nscal_is_tomorrow as *const () as usize),
            (
                "rangeOfUnit:inUnit:forDate:",
                nscal_range_of_unit as *const () as usize,
            ),
            (
                "component:fromDate:",
                nscal_component_from_date as *const () as usize,
            ),
            (
                "shortWeekdaySymbols",
                nscal_short_weekdays as *const () as usize,
            ),
            (
                "veryShortWeekdaySymbols",
                nscal_very_short_weekdays as *const () as usize,
            ),
            ("weekdaySymbols", nscal_weekdays as *const () as usize),
            (
                "shortMonthSymbols",
                nscal_short_months as *const () as usize,
            ),
            ("monthSymbols", nscal_months as *const () as usize),
        ],
        &[
            ("currentCalendar", nscal_current as *const () as usize),
            (
                "autoupdatingCurrentCalendar",
                nscal_current as *const () as usize,
            ),
            (
                "calendarWithIdentifier:",
                nscal_with_id as *const () as usize,
            ),
        ],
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
        "NSNotification",
        Some("NSObject"),
        obj_sz,
        &[
            ("name", ns_notification_name as *const () as usize),
            ("object", ns_notification_object as *const () as usize),
            ("userInfo", ns_notification_user_info as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "NSNotificationCenter",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "addObserver:selector:name:object:",
                ns_notif_add_observer_selector as *const () as usize,
            ),
            (
                "addObserverForName:object:queue:usingBlock:",
                ns_notif_add_observer_block as *const () as usize,
            ),
            (
                "postNotificationName:object:",
                ns_notif_post_name_object as *const () as usize,
            ),
            (
                "postNotificationName:object:userInfo:",
                ns_notif_post_name_object_user_info as *const () as usize,
            ),
            (
                "removeObserver:",
                ns_notif_remove_observer as *const () as usize,
            ),
            (
                "removeObserver:name:object:",
                ns_notif_remove_observer_name_object as *const () as usize,
            ),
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
    extern "C" fn ns_obs_noop(_this: Id, _cmd: Sel, _obs: Id, _kp: Id, _opts: usize, _ctx: usize) {}
    register_native_class(
        "NSUserDefaults",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "addObserver:forKeyPath:options:context:",
                ns_obs_noop as *const () as usize,
            ),
            (
                "removeObserver:forKeyPath:",
                ns_obs_noop as *const () as usize,
            ),
            (
                "removeObserver:forKeyPath:context:",
                ns_obs_noop as *const () as usize,
            ),
            (
                "initWithSuiteName:",
                ns_user_defaults_init_with_suite as *const () as usize,
            ),
            (
                "objectForKey:",
                ns_user_defaults_object_for_key as *const () as usize,
            ),
            (
                "objectForKeyedSubscript:",
                ns_user_defaults_object_for_key as *const () as usize,
            ),
            (
                "stringForKey:",
                ns_user_defaults_object_for_key as *const () as usize,
            ),
            (
                "arrayForKey:",
                ns_user_defaults_object_for_key as *const () as usize,
            ),
            (
                "dataForKey:",
                ns_user_defaults_object_for_key as *const () as usize,
            ),
            (
                "stringArrayForKey:",
                ns_user_defaults_object_for_key as *const () as usize,
            ),
            (
                "dictionaryForKey:",
                ns_user_defaults_object_for_key as *const () as usize,
            ),
            (
                "boolForKey:",
                ns_user_defaults_bool_for_key as *const () as usize,
            ),
            (
                "integerForKey:",
                ns_user_defaults_integer_for_key as *const () as usize,
            ),
            (
                "doubleForKey:",
                ns_user_defaults_double_for_key as *const () as usize,
            ),
            (
                "setObject:forKey:",
                ns_user_defaults_set_object as *const () as usize,
            ),
            (
                "setObject:forKeyedSubscript:",
                ns_user_defaults_set_object as *const () as usize,
            ),
            (
                "setBool:forKey:",
                ns_user_defaults_set_bool_for_key as *const () as usize,
            ),
            (
                "setInteger:forKey:",
                ns_user_defaults_set_integer_for_key as *const () as usize,
            ),
            (
                "setDouble:forKey:",
                ns_user_defaults_set_double_for_key as *const () as usize,
            ),
            (
                "removeObjectForKey:",
                ns_user_defaults_remove_object_for_key as *const () as usize,
            ),
            (
                "registerDefaults:",
                ns_user_defaults_register_defaults as *const () as usize,
            ),
            (
                "dictionaryRepresentation",
                ns_user_defaults_dictionary_rep as *const () as usize,
            ),
            (
                "persistentDomainForName:",
                ns_user_defaults_persistent_domain as *const () as usize,
            ),
            (
                "volatileDomainForName:",
                ns_user_defaults_persistent_domain as *const () as usize,
            ),
            (
                "synchronize",
                ns_user_defaults_synchronize as *const () as usize,
            ),
        ],
        &[(
            "standardUserDefaults",
            ns_shared_user_defaults as *const () as usize,
        )],
    );
    extern "C" fn ns_init_with_mach(this: Id, _cmd: Sel, _name: Id, _opts: usize) -> Id {
        this
    }
    extern "C" fn ns_ret_false(_this: Id, _cmd: Sel, _p: usize, _err: *mut Id) -> bool {
        false
    }
    register_native_class(
        "NSOperationQueue",
        Some("NSObject"),
        obj_sz,
        &[
            ("addOperationWithBlock:", ns_noop_void as *const () as usize),
            (
                "setMaxConcurrentOperationCount:",
                ns_noop_void as *const () as usize,
            ),
            ("setUnderlyingQueue:", ns_noop_void as *const () as usize),
            ("setQualityOfService:", ns_noop_void as *const () as usize),
        ],
        &[("mainQueue", ns_main_queue as *const () as usize)],
    );
    register_native_class(
        "NSFileCoordinator",
        Some("NSObject"),
        obj_sz,
        &[],
        &[
            ("addFilePresenter:", ns_noop_void as *const () as usize),
            ("removeFilePresenter:", ns_noop_void as *const () as usize),
        ],
    );
    register_native_class(
        "NSURLSessionConfiguration",
        Some("NSObject"),
        obj_sz,
        &[
            ("description", ns_noop_id as *const () as usize),
            (
                "setTimeoutIntervalForRequest:",
                ns_noop_void as *const () as usize,
            ),
        ],
        &[(
            "defaultSessionConfiguration",
            nsuuid_singleton as *const () as usize,
        )],
    );
    register_native_class(
        "NSURLSession",
        Some("NSObject"),
        obj_sz,
        &[("invalidateAndCancel", ns_noop_void as *const () as usize)],
        &[
            (
                "sessionWithConfiguration:",
                nsuuid_singleton as *const () as usize,
            ),
            (
                "sessionWithConfiguration:delegate:delegateQueue:",
                nsuuid_singleton as *const () as usize,
            ),
        ],
    );
    register_native_class(
        "NSXPCInterface",
        Some("NSObject"),
        obj_sz,
        &[("description", ns_noop_id as *const () as usize)],
        &[(
            "interfaceWithProtocol:",
            nsuuid_singleton as *const () as usize,
        )],
    );
    register_native_class(
        "NSXPCConnection",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "initWithMachServiceName:options:",
                ns_init_with_mach as *const () as usize,
            ),
            (
                "setRemoteObjectInterface:",
                ns_noop_void as *const () as usize,
            ),
            ("setExportedObject:", ns_noop_void as *const () as usize),
            (
                "setInvalidationHandler:",
                ns_noop_void as *const () as usize,
            ),
            (
                "remoteObjectProxyWithErrorHandler:",
                ns_noop_id as *const () as usize,
            ),
            ("resume", ns_noop_void as *const () as usize),
            ("invalidate", ns_noop_void as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "NSDateComponentsFormatter",
        Some("NSObject"),
        obj_sz,
        &[
            ("setMaximumUnitCount:", ns_noop_void as *const () as usize),
            ("setUnitsStyle:", ns_noop_void as *const () as usize),
            ("setAllowedUnits:", ns_noop_void as *const () as usize),
            ("stringFromDate:toDate:", ns_noop_id as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "NSUnitTemperature",
        Some("NSObject"),
        obj_sz,
        &[("description", ns_noop_id as *const () as usize)],
        &[
            ("celsius", nsuuid_singleton as *const () as usize),
            ("fahrenheit", nsuuid_singleton as *const () as usize),
        ],
    );
    register_native_class(
        "LAContext",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "setInteractionNotAllowed:",
                ns_noop_void as *const () as usize,
            ),
            (
                "canEvaluatePolicy:error:",
                ns_ret_false as *const () as usize,
            ),
        ],
        &[],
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
        &[
            (
                "dataWithJSONObject:options:error:",
                ns_json_data_with_json_object as *const () as usize,
            ),
            (
                "JSONObjectWithData:options:error:",
                ns_json_object_with_data as *const () as usize,
            ),
        ],
    );
    register_native_class(
        "NSLocale",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "objectForKey:",
                nslocale_object_for_key as *const () as usize,
            ),
            (
                "localeIdentifier",
                nslocale_locale_identifier as *const () as usize,
            ),
            (
                "initWithLocaleIdentifier:",
                nslocale_init_with_identifier as *const () as usize,
            ),
            ("languageCode", nslocale_language_code as *const () as usize),
            ("countryCode", nslocale_country_code as *const () as usize),
        ],
        &[
            (
                "preferredLanguages",
                nslocale_preferred_languages as *const () as usize,
            ),
            (
                "currentLocale",
                nslocale_current_locale as *const () as usize,
            ),
            (
                "systemLocale",
                nslocale_current_locale as *const () as usize,
            ),
        ],
    );
    register_native_class(
        "NSDateFormatter",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "setDateStyle:",
                nsdate_formatter_set_date_style as *const () as usize,
            ),
            (
                "dateStyle",
                nsdate_formatter_date_style as *const () as usize,
            ),
            (
                "setTimeStyle:",
                nsdate_formatter_set_time_style as *const () as usize,
            ),
            (
                "timeStyle",
                nsdate_formatter_time_style as *const () as usize,
            ),
            (
                "setDateFormat:",
                nsdate_formatter_set_format as *const () as usize,
            ),
            (
                "dateFormat",
                nsdate_formatter_date_format as *const () as usize,
            ),
            (
                "stringFromDate:",
                nsdate_formatter_string_from_date as *const () as usize,
            ),
            (
                "setLocale:",
                nsdate_formatter_set_locale as *const () as usize,
            ),
            (
                "setTimeZone:",
                nsdate_formatter_set_locale as *const () as usize,
            ),
            ("setFormattingContext:", ns_noop_void as *const () as usize),
            ("setCalendar:", ns_noop_void as *const () as usize),
            ("calendar", nscal_current as *const () as usize),
            (
                "shortWeekdaySymbols",
                nscal_short_weekdays as *const () as usize,
            ),
            (
                "veryShortWeekdaySymbols",
                nscal_very_short_weekdays as *const () as usize,
            ),
            (
                "shortMonthSymbols",
                nscal_short_months as *const () as usize,
            ),
            ("monthSymbols", nscal_months as *const () as usize),
            ("standaloneMonthSymbols", nscal_months as *const () as usize),
        ],
        &[(
            "dateFormatFromTemplate:options:locale:",
            nsdate_formatter_format_from_template as *const () as usize,
        )],
    );
    register_native_class(
        "NSAssertionHandler",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "handleFailureInMethod:object:file:lineNumber:description:",
                nsassertion_handle_failure as *const () as usize,
            ),
            (
                "handleFailureInFunction:file:lineNumber:description:",
                nsassertion_handle_failure_fn as *const () as usize,
            ),
        ],
        &[(
            "currentHandler",
            ns_assertion_current_handler as *const () as usize,
        )],
    );
    register_native_class(
        "NSThread",
        Some("NSObject"),
        obj_sz,
        &[(
            "isMainThread",
            ns_thread_is_main_thread as *const () as usize,
        )],
        &[
            (
                "isMainThread",
                ns_thread_is_main_thread as *const () as usize,
            ),
            ("currentThread", ns_thread_current as *const () as usize),
        ],
    );

    // Augment CF-backed bridge classes with commonly used methods.
    register_native_class(
        "__NSCFString",
        Some("NSString"),
        64,
        &[
            (
                "rangeOfString:",
                nscfstring_range_of_string as *const () as usize,
            ),
            (
                "stringByAppendingFormat:",
                nscfstring_appending_format as *const () as usize,
            ),
        ],
        &[],
    );
    register_native_class(
        "__NSCFData",
        Some("NSMutableData"),
        64,
        &[(
            "subdataWithRange:",
            nscfdata_subdata_with_range as *const () as usize,
        )],
        &[],
    );
    register_native_class(
        "__NSCFDictionary",
        Some("NSMutableDictionary"),
        64,
        &[
            (
                "objectEnumerator",
                nscfdictionary_object_enumerator as *const () as usize,
            ),
            ("allValues", nscfdictionary_all_values as *const () as usize),
        ],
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
        "NSEnumerator",
        Some("NSObject"),
        obj_sz,
        &[("nextObject", nsenumerator_next_object as *const () as usize)],
        &[],
    );
    register_native_class(
        "NSMapTable",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "setObject:forKey:",
                nsmaptable_set_object_for_key as *const () as usize,
            ),
            (
                "objectForKey:",
                nsmaptable_object_for_key as *const () as usize,
            ),
            (
                "removeObjectForKey:",
                nsmaptable_remove_object_for_key as *const () as usize,
            ),
            (
                "removeAllObjects",
                nsmaptable_remove_all_objects as *const () as usize,
            ),
            (
                "keyEnumerator",
                nsmaptable_key_enumerator as *const () as usize,
            ),
            (
                "objectEnumerator",
                nsmaptable_object_enumerator as *const () as usize,
            ),
            ("count", nsmaptable_count as *const () as usize),
            (
                "objectEnumerator",
                nsmaptable_object_enumerator as *const () as usize,
            ),
        ],
        &[
            (
                "weakToWeakObjectsMapTable",
                nsmaptable_weak_to_weak as *const () as usize,
            ),
            (
                "weakToStrongObjectsMapTable",
                nsmaptable_weak_to_strong as *const () as usize,
            ),
            (
                "strongToStrongObjectsMapTable",
                nsmaptable_strong_to_strong as *const () as usize,
            ),
        ],
    );

    extern "C" fn ns_attr_str_init_with_string_attrs(
        this: Id,
        _cmd: Sel,
        _s: Id,
        _attrs: Id,
    ) -> Id {
        this
    }
    register_native_class(
        "NSAttributedString",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "initWithString:attributes:",
                ns_attr_str_init_with_string_attrs as *const () as usize,
            ),
            ("description", ns_noop_id as *const () as usize),
        ],
        &[],
    );
    struct NsTimerEntry {
        timer_obj: usize,
        target: usize,
        sel: usize,
        user_info: usize,
        cf_timer: usize,
        valid: bool,
    }
    fn ns_timers() -> &'static Mutex<HashMap<usize, NsTimerEntry>> {
        static TIMERS: OnceLock<Mutex<HashMap<usize, NsTimerEntry>>> = OnceLock::new();
        TIMERS.get_or_init(|| Mutex::new(HashMap::new()))
    }
    extern "C" fn ns_timer_callout(_cf_timer: *mut c_void, info: *mut c_void) {
        let timer_id = info as usize;
        let call = ns_timers().lock().ok().and_then(|map| {
            let e = map.get(&timer_id)?;
            if !e.valid || e.target == 0 || e.sel == 0 {
                return None;
            }
            Some((e.timer_obj, e.target, e.sel))
        });
        let Some((timer_obj, target, sel)) = call else {
            return;
        };
        let imp = unloved_objc::objc_lookup_imp_quiet(target as Id, sel as Sel);
        if imp != 0 {
            let f: extern "C" fn(Id, Sel, Id) =
                unsafe { std::mem::transmute::<usize, extern "C" fn(Id, Sel, Id)>(imp) };
            f(target as Id, sel as Sel, timer_obj as Id);
        }
    }
    extern "C" fn ns_timer_invalidate(this: Id, _cmd: Sel) {
        let id = this as usize;
        let cf_timer = ns_timers().lock().ok().and_then(|mut map| {
            let entry = map.get_mut(&id)?;
            entry.valid = false;
            Some(entry.cf_timer)
        });
        if let Some(cf) = cf_timer {
            if cf != 0 {
                unloved_corefoundation::runloop::rl_timer_invalidate(cf as *mut c_void);
            }
        }
    }
    extern "C" fn ns_timer_is_valid(this: Id, _cmd: Sel) -> bool {
        ns_timers()
            .lock()
            .ok()
            .and_then(|map| map.get(&(this as usize)).map(|e| e.valid))
            .unwrap_or(false)
    }
    extern "C" fn ns_timer_user_info(this: Id, _cmd: Sel) -> Id {
        ns_timers()
            .lock()
            .ok()
            .and_then(|map| map.get(&(this as usize)).map(|e| e.user_info as Id))
            .unwrap_or(ptr::null_mut())
    }
    extern "C" fn ns_timer_fire(this: Id, _cmd: Sel) {
        ns_timer_callout(ptr::null_mut(), this.cast());
    }
    extern "C" fn ns_timer_scheduled(
        cls: Id,
        _cmd: Sel,
        interval: f64,
        target: Id,
        sel: Sel,
        user_info: Id,
        repeats: bool,
    ) -> Id {
        let timer_obj = unloved_objc::objc_alloc_instance(cls.cast());
        if timer_obj.is_null() {
            return ptr::null_mut();
        }
        let now = unloved_corefoundation::cf_absolute_time_get_current();
        let clamped_interval = interval.max(0.01);
        let repeat_interval = if repeats { clamped_interval } else { 0.0 };
        let mut ctx = unloved_corefoundation::runloop::CFRunLoopTimerContext {
            version: 0,
            info: timer_obj.cast(),
            retain: None,
            release: None,
            copy_description: None,
        };
        let cf_timer = unloved_corefoundation::runloop::rl_timer_create(
            ptr::null(),
            now + clamped_interval,
            repeat_interval,
            0,
            0,
            Some(ns_timer_callout),
            &raw mut ctx,
        );
        if let Ok(mut map) = ns_timers().lock() {
            map.insert(
                timer_obj as usize,
                NsTimerEntry {
                    timer_obj: timer_obj as usize,
                    target: target as usize,
                    sel: sel as usize,
                    user_info: user_info as usize,
                    cf_timer: cf_timer as usize,
                    valid: true,
                },
            );
        }
        let rl = unloved_corefoundation::runloop::rl_get_main();
        if !rl.is_null() && !cf_timer.is_null() {
            unloved_corefoundation::runloop::rl_add_timer(rl, cf_timer, ptr::null());
        }
        timer_obj
    }
    extern "C" fn ns_timer_init_with_fire(
        this: Id,
        _cmd: Sel,
        _fire_date: Id,
        _interval: f64,
        _target: Id,
        _sel: Sel,
        _user_info: Id,
        _repeats: bool,
    ) -> Id {
        this
    }
    register_native_class(
        "NSTimer",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "initWithFireDate:interval:target:selector:userInfo:repeats:",
                ns_timer_init_with_fire as *const () as usize,
            ),
            ("invalidate", ns_timer_invalidate as *const () as usize),
            ("isValid", ns_timer_is_valid as *const () as usize),
            ("userInfo", ns_timer_user_info as *const () as usize),
            ("fire", ns_timer_fire as *const () as usize),
            ("description", ns_noop_id as *const () as usize),
        ],
        &[(
            "scheduledTimerWithTimeInterval:target:selector:userInfo:repeats:",
            ns_timer_scheduled as *const () as usize,
        )],
    );
    for name in [
        "NSKeyedArchiver",
        "NSKeyedUnarchiver",
        "NSAppleEventManager",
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
            &[(
                "archivedDataWithRootObject:requiringSecureCoding:error:",
                keyed_archiver_archived_data as *const () as usize,
            )],
        );
    }

    extern "C" fn keyed_archiver_archived_data(
        _cls: Id,
        _cmd: Sel,
        _obj: Id,
        _secure: bool,
        _err: *mut Id,
    ) -> Id {
        // SAFETY: Valid 0-byte empty CFData allocation.
        unsafe { unloved_corefoundation::cf_data_create(ptr::null(), ptr::null(), 0) }
            .cast_mut()
            .cast()
    }

    register_native_class(
        "NSCharacterSet",
        Some("NSObject"),
        obj_sz,
        &[("description", ns_noop_id as *const () as usize)],
        &[
            (
                "whitespaceCharacterSet",
                nsuuid_singleton as *const () as usize,
            ),
            (
                "whitespaceAndNewlineCharacterSet",
                nsuuid_singleton as *const () as usize,
            ),
            (
                "newlineCharacterSet",
                nsuuid_singleton as *const () as usize,
            ),
            (
                "decimalDigitCharacterSet",
                nsuuid_singleton as *const () as usize,
            ),
            (
                "alphanumericCharacterSet",
                nsuuid_singleton as *const () as usize,
            ),
            ("letterCharacterSet", nsuuid_singleton as *const () as usize),
        ],
    );

    register_native_class(
        "NSTask",
        Some("NSObject"),
        obj_sz,
        &[
            ("setExecutableURL:", ns_noop_void as *const () as usize),
            ("setLaunchPath:", ns_noop_void as *const () as usize),
            ("setArguments:", ns_noop_void as *const () as usize),
            ("setStandardInput:", ns_noop_void as *const () as usize),
            ("setStandardOutput:", ns_noop_void as *const () as usize),
            ("setStandardError:", ns_noop_void as *const () as usize),
            ("launch", ns_noop_void as *const () as usize),
            (
                "launchAndReturnError:",
                nstask_launch_return_error as *const () as usize,
            ),
            ("waitUntilExit", ns_noop_void as *const () as usize),
            ("terminate", ns_noop_void as *const () as usize),
            (
                "terminationStatus",
                nstask_term_status as *const () as usize,
            ),
            ("isRunning", nstask_ret_false as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "NSFileHandle",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "readDataToEndOfFile",
                ns_filehandle_empty_data as *const () as usize,
            ),
            (
                "availableData",
                ns_filehandle_empty_data as *const () as usize,
            ),
            ("closeFile", ns_noop_void as *const () as usize),
        ],
        &[(
            "fileHandleWithNullDevice",
            ns_filehandle_null_device as *const () as usize,
        )],
    );

    let _ = c_char::MIN;
}

extern "C" fn nstask_ret_false(_this: Id, _cmd: Sel) -> bool {
    false
}
extern "C" fn nstask_term_status(_this: Id, _cmd: Sel) -> i32 {
    127
}
extern "C" fn nstask_launch_return_error(_this: Id, _cmd: Sel, out_err: *mut Id) -> bool {
    if !out_err.is_null() {
        let cls = unsafe { objc_get_class(c"NSError".as_ptr()) };
        if !cls.is_null() {
            unsafe { *out_err = objc_alloc_instance(cls) };
        }
    }
    false
}
extern "C" fn ns_filehandle_null_device(cls: Id, _cmd: Sel) -> Id {
    objc_alloc_instance(cls.cast())
}
extern "C" fn ns_filehandle_empty_data(_this: Id, _cmd: Sel) -> Id {
    unsafe { cf_data_create(ptr::null(), ptr::null(), 0) }
        .cast_mut()
        .cast()
}

//! HLE implementations for system-monitoring frameworks required by `Stats.app`
//! (`IOKit` power/battery/registry backed by `/sys/class/power_supply`,
//! `SystemConfiguration` network interfaces backed by `/sys/class/net`,
//! `DiskArbitration`, `libIOReport`, `CoreGraphics` display & stroke APIs,
//! `QuartzCore` 3D transforms, `AppKit`/`Foundation`/`CF` constants, `Security`,
//! `CoreBluetooth`/`CoreAudio`/`CoreLocation`/`LocalAuthentication`, `libc++`,
//! and Swift `Dispatch`/concurrency extras).

use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::ptr;
use std::sync::OnceLock;

use unloved_corefoundation::{
    cf_array_create, cf_dictionary_create_mutable, cf_dictionary_set_value, cf_number_create,
    cfstring_from_str,
};
use unloved_objc::objc_get_class;

extern "C" fn ret_zero() -> usize {
    0
}
fn hle_zero(_symbol: &str) -> usize {
    ret_zero as *const () as usize
}

extern "C" fn ret_one() -> usize {
    1
}
extern "C" fn ret_true() -> bool {
    true
}
extern "C" fn ret_neg1() -> c_int {
    -1
}
extern "C" fn ret_unit() {}

#[repr(C)]
#[derive(Clone, Copy)]
struct CgSize {
    w: f64,
    h: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CaTransform3D {
    m: [f64; 16],
}

static CA_IDENTITY: CaTransform3D = CaTransform3D {
    m: [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ],
};

extern "C" fn ca_transform_identity() -> CaTransform3D {
    CA_IDENTITY
}

extern "C" fn cg_display_screen_size(_display: u32) -> CgSize {
    CgSize { w: 344.0, h: 194.0 }
}

extern "C" fn cg_display_mode_width(_mode: *const c_void) -> usize {
    1920
}
extern "C" fn cg_display_mode_height(_mode: *const c_void) -> usize {
    1080
}
extern "C" fn cg_display_mode_refresh(_mode: *const c_void) -> f64 {
    60.0
}
extern "C" fn cg_window_level(_key: c_int) -> c_int {
    0
}
extern "C" fn cg_display_is_main(display: u32) -> bool {
    display == 0 || display == 1
}

extern "C" fn os_memory_barrier() {
    std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
}

extern "C" fn exp10_fn(x: f64) -> f64 {
    10.0_f64.powf(x)
}

unsafe extern "C" fn fdopen_fn(fd: c_int, mode: *const c_char) -> *mut c_void {
    unsafe { libc::fdopen(fd, mode).cast() }
}

extern "C" fn cf_dict_mutable_copy(
    _alloc: *const c_void,
    _cap: isize,
    _src: *const c_void,
) -> *const c_void {
    cf_dictionary_create_mutable(ptr::null(), 0, ptr::null(), ptr::null())
}

unsafe extern "C" fn ns_class_from_string(name: *const c_void) -> *const c_void {
    let Some(s) = unloved_corefoundation::cfstring_to_rust(name) else {
        return ptr::null();
    };
    let Ok(cstr) = std::ffi::CString::new(s) else {
        return ptr::null();
    };
    unsafe { objc_get_class(cstr.as_ptr()).cast() }
}

/// Reads real Linux thermal/hwmon temperature sensors (in °C).
/// Returns an empty vector gracefully when sysfs sensors are absent or unreadable.
pub fn read_linux_thermal_sensors() -> Vec<(String, f64)> {
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/sys/class/hwmon") {
        for ent in entries.flatten() {
            let dir = ent.path();
            let chip = std::fs::read_to_string(dir.join("name"))
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|_| ent.file_name().to_string_lossy().into_owned());
            if let Ok(files) = std::fs::read_dir(&dir) {
                for f in files.flatten() {
                    let fname = f.file_name().to_string_lossy().into_owned();
                    if !(fname.starts_with("temp") && fname.ends_with("_input")) {
                        continue;
                    }
                    let Ok(raw) = std::fs::read_to_string(f.path()) else {
                        continue;
                    };
                    let Ok(milli_c) = raw.trim().parse::<f64>() else {
                        continue;
                    };
                    let label_name = fname.replace("_input", "_label");
                    let label = std::fs::read_to_string(dir.join(label_name))
                        .map(|s| s.trim().to_string())
                        .unwrap_or_else(|_| format!("{chip} {}", fname.trim_end_matches("_input")));
                    out.push((label, milli_c / 1000.0));
                }
            }
        }
    }
    if out.is_empty() {
        if let Ok(entries) = std::fs::read_dir("/sys/class/thermal") {
            for ent in entries.flatten() {
                let dir = ent.path();
                let name = ent.file_name().to_string_lossy().into_owned();
                if !name.starts_with("thermal_zone") {
                    continue;
                }
                let Ok(raw) = std::fs::read_to_string(dir.join("temp")) else {
                    continue;
                };
                let Ok(milli_c) = raw.trim().parse::<f64>() else {
                    continue;
                };
                let label = std::fs::read_to_string(dir.join("type"))
                    .map(|s| s.trim().to_string())
                    .unwrap_or(name);
                out.push((label, milli_c / 1000.0));
            }
        }
    }
    out
}

fn bounded_cstr(ptr: *const c_char, max: usize) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    let mut len = 0usize;
    while len < max {
        let byte = unsafe { *ptr.add(len) as u8 };
        if byte == 0 {
            break;
        }
        len += 1;
    }
    if len == max {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), len) };
    Some(String::from_utf8_lossy(bytes).into_owned())
}

unsafe extern "C" fn io_service_matching(name: *const c_char) -> *const c_void {
    let Some(s) = bounded_cstr(name, 256) else {
        return ptr::null();
    };
    let dict = cf_dictionary_create_mutable(ptr::null(), 0, ptr::null(), ptr::null());
    cf_dictionary_set_value(
        dict,
        cfstring_from_str("IOProviderClass"),
        cfstring_from_str(&s),
    );
    dict
}

unsafe extern "C" fn io_service_name_matching(name: *const c_char) -> *const c_void {
    let Some(s) = bounded_cstr(name, 256) else {
        return ptr::null();
    };
    let dict = cf_dictionary_create_mutable(ptr::null(), 0, ptr::null(), ptr::null());
    cf_dictionary_set_value(
        dict,
        cfstring_from_str("IONameMatch"),
        cfstring_from_str(&s),
    );
    dict
}

unsafe extern "C" fn io_bsd_name_matching(
    _port: u32,
    _options: u32,
    bsd_name: *const c_char,
) -> *const c_void {
    let Some(s) = bounded_cstr(bsd_name, 256) else {
        return ptr::null();
    };
    let dict = cf_dictionary_create_mutable(ptr::null(), 0, ptr::null(), ptr::null());
    cf_dictionary_set_value(
        dict,
        cfstring_from_str("IOProviderClass"),
        cfstring_from_str("IOMedia"),
    );
    cf_dictionary_set_value(dict, cfstring_from_str("BSD Name"), cfstring_from_str(&s));
    dict
}

unsafe extern "C" fn io_service_get_matching_services(
    _port: u32,
    _matching: *const c_void,
    existing: *mut u32,
) -> i32 {
    static LOGGED_SENSORS: OnceLock<()> = OnceLock::new();
    LOGGED_SENSORS.get_or_init(|| {
        let sensors = read_linux_thermal_sensors();
        if !sensors.is_empty() {
            tracing::info!(
                "IOKit matching absent on Linux; detected {} Linux thermal sensor(s) via hwmon/thermal sysfs",
                sensors.len()
            );
        }
    });
    if !existing.is_null() {
        unsafe { *existing = 0 };
    }
    // On Darwin, IOServiceGetMatchingServices returns KERN_SUCCESS (0) with an
    // empty iterator (0) when no matching kernel services exist.
    0
}

unsafe extern "C" fn io_service_open(
    service: u32,
    _owning_task: u32,
    _kind: u32,
    connect: *mut u32,
) -> i32 {
    if !connect.is_null() {
        unsafe { *connect = 0 };
    }
    if service == 0 {
        0xE000_02BCu32 as i32 // kIOReturnError
    } else {
        0
    }
}

/// Real Linux `/sys/class/power_supply/*` reader backing `IOPSCopyPowerSourcesInfo`.
extern "C" fn iops_copy_power_sources_info() -> *const c_void {
    let mut list: Vec<*const c_void> = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/sys/class/power_supply") {
        for ent in entries.flatten() {
            let p = ent.path();
            let ptype = std::fs::read_to_string(p.join("type"))
                .unwrap_or_default()
                .trim()
                .to_string();
            if ptype != "Battery" {
                continue;
            }
            let cap = std::fs::read_to_string(p.join("capacity"))
                .ok()
                .and_then(|s| s.trim().parse::<i32>().ok())
                .unwrap_or(100);
            let status = std::fs::read_to_string(p.join("status"))
                .unwrap_or_default()
                .trim()
                .to_string();
            let name = ent.file_name().to_string_lossy().into_owned();
            let dict = cf_dictionary_create_mutable(ptr::null(), 0, ptr::null(), ptr::null());
            unsafe {
                cf_dictionary_set_value(dict, cfstring_from_str("Name"), cfstring_from_str(&name));
                cf_dictionary_set_value(
                    dict,
                    cfstring_from_str("Type"),
                    cfstring_from_str("InternalBattery"),
                );
                let num = cf_number_create(ptr::null(), 9, (&raw const cap).cast());
                cf_dictionary_set_value(dict, cfstring_from_str("Current Capacity"), num);
                let max = 100i32;
                let max_num = cf_number_create(ptr::null(), 9, (&raw const max).cast());
                cf_dictionary_set_value(dict, cfstring_from_str("Max Capacity"), max_num);
                let state = if status == "Discharging" {
                    "Battery Power"
                } else {
                    "AC Power"
                };
                cf_dictionary_set_value(
                    dict,
                    cfstring_from_str("Power Source State"),
                    cfstring_from_str(state),
                );
            }
            list.push(dict);
        }
    }
    unsafe { cf_array_create(ptr::null(), list.as_ptr(), list.len() as isize, ptr::null()) }
}

extern "C" fn iops_copy_power_sources_list(blob: *const c_void) -> *const c_void {
    if !blob.is_null() {
        blob
    } else {
        unsafe { cf_array_create(ptr::null(), ptr::null(), 0, ptr::null()) }
    }
}

extern "C" fn iops_get_power_source_description(
    _blob: *const c_void,
    ps: *const c_void,
) -> *const c_void {
    ps
}

/// Real Linux `/sys/class/net/*` enumeration for `SCNetworkInterfaceCopyAll`.
extern "C" fn sc_network_interface_copy_all() -> *const c_void {
    let mut list: Vec<*const c_void> = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/sys/class/net") {
        for ent in entries.flatten() {
            let name = ent.file_name().to_string_lossy().into_owned();
            if name == "lo" {
                continue;
            }
            list.push(cfstring_from_str(&name));
        }
    }
    unsafe { cf_array_create(ptr::null(), list.as_ptr(), list.len() as isize, ptr::null()) }
}

extern "C" fn sc_network_interface_bsd_name(iface: *const c_void) -> *const c_void {
    iface
}

fn safe_iface_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.contains("..")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

extern "C" fn sc_network_interface_mac(iface: *const c_void) -> *const c_void {
    let Some(name) = unloved_corefoundation::cfstring_to_rust(iface) else {
        return ptr::null();
    };
    if !safe_iface_name(&name) {
        return ptr::null();
    }
    let mac = std::fs::read_to_string(format!("/sys/class/net/{name}/address"))
        .unwrap_or_default()
        .trim()
        .to_string();
    if mac.is_empty() {
        ptr::null()
    } else {
        cfstring_from_str(&mac)
    }
}

extern "C" fn sc_network_interface_type(iface: *const c_void) -> *const c_void {
    let Some(name) = unloved_corefoundation::cfstring_to_rust(iface) else {
        return cfstring_from_str("Ethernet");
    };
    if !safe_iface_name(&name) {
        return cfstring_from_str("Ethernet");
    }
    let wireless = std::path::Path::new(&format!("/sys/class/net/{name}/wireless")).exists();
    if wireless {
        cfstring_from_str("IEEE80211")
    } else {
        cfstring_from_str("Ethernet")
    }
}

extern "C" fn sc_network_interface_localized(iface: *const c_void) -> *const c_void {
    iface
}

extern "C" fn da_disk_get_bsd_name(_disk: *const c_void) -> *const c_char {
    c"sda".as_ptr()
}

#[repr(C)]
#[derive(Clone, Copy)]
struct OptDouble {
    val: f64,
    is_nil: u8,
}

extern "C" fn swift_double_init_string(a: u64, b: u64) -> OptDouble {
    let s = unloved_swift::overlays::swift_string_to_rust(unloved_swift::overlays::SwiftString {
        count_and_flags: a,
        object: b,
    });
    match s.trim().parse::<f64>() {
        Ok(v) if !v.is_nan() => OptDouble { val: v, is_nil: 0 },
        _ => OptDouble {
            val: 0.0,
            is_nil: 1,
        },
    }
}

extern "C" fn swift_double_write_to() {}

/// Swift 5/6 `String.Index._rawBits` stores the UTF-8 byte offset in bits 16..63.
const SWIFT_STRING_INDEX_SHIFT: u64 = 1 << 16;

extern "C" fn swift_str_index_after(idx: u64) -> u64 {
    idx.saturating_add(SWIFT_STRING_INDEX_SHIFT)
}
extern "C" fn swift_str_index_before(idx: u64) -> u64 {
    idx.saturating_sub(SWIFT_STRING_INDEX_SHIFT)
}
extern "C" fn swift_str_index_offset(idx: u64, off: isize) -> u64 {
    let cur = (idx >> 16) as i64;
    let next = cur.saturating_add(off as i64).max(0) as u64;
    let flags = idx & (SWIFT_STRING_INDEX_SHIFT - 1);
    (next << 16) | flags
}
extern "C" fn swift_str_utf8_distance(from: u64, to: u64) -> isize {
    ((to >> 16) as i64 - (from >> 16) as i64) as isize
}
extern "C" fn swift_str_empty() -> unloved_swift::overlays::SwiftString {
    unloved_swift::overlays::swift_string_from_bytes(b"", true)
}
extern "C" fn swift_ioret_error() -> i32 {
    0xE000_02BCu32 as i32
}
extern "C" fn swift_ioret_not_found() -> i32 {
    0xE000_02F0u32 as i32
}
extern "C" fn swift_ioret_bad_arg() -> i32 {
    0xE000_02C2u32 as i32
}
extern "C" fn swift_ns_not_found() -> isize {
    isize::MAX
}
extern "C" fn swift_objc_selector_init(a: u64, b: u64) -> *const c_void {
    let s = unloved_swift::overlays::swift_string_to_rust(unloved_swift::overlays::SwiftString {
        count_and_flags: a,
        object: b,
    });
    let Ok(cs) = std::ffi::CString::new(s) else {
        return ptr::null();
    };
    unloved_objc::sel_register_name(cs.as_ptr()).cast()
}
extern "C" fn swift_date_add_interval(t: f64, dt: f64) -> f64 {
    t + dt
}
extern "C" fn swift_date_from_1970(secs: f64) -> f64 {
    secs - 978_307_200.0
}
extern "C" fn swift_cgfloat_to_nsnumber(val: f64) -> *const c_void {
    // kCFNumberFloat64Type = 13
    unsafe { cf_number_create(ptr::null(), 13, (&raw const val).cast()) }
}
extern "C" fn swift_date_lt(a: f64, b: f64) -> bool {
    a < b
}
extern "C" fn swift_hasher_hash_bytes(seed: isize, bytes: u64, count: isize) -> isize {
    let mut h = seed as u64 ^ 0x9E37_79B9_7F4A_7C15;
    let mut v = bytes;
    let n = count.clamp(0, 8) as usize;
    for _ in 0..n {
        h ^= v & 0xFF;
        h = h.wrapping_mul(0x0100_0000_01B3);
        v >>= 8;
    }
    h as isize
}

extern "C" fn swift_dict_remove_all() {}
extern "C" fn swift_find_string_switch_case() -> isize {
    -1
}
extern "C" fn swift_cmdline_arguments() -> usize {
    (&raw const unloved_swift::overlays::SWIFT_EMPTY_ARRAY_STORAGE) as usize
}

extern "C" fn swift_strtod_clocale(s: *const c_char, end: *mut *mut c_char) -> f64 {
    if s.is_null() {
        return 0.0;
    }
    unsafe { libc::strtod(s, end) }
}

unsafe extern "C" fn swift_dynamic_cast_class_uncond(
    object: *const c_void,
    _target_type: *const c_void,
    _file: *const c_char,
    _line: u32,
    _column: u32,
) -> *const c_void {
    object
}

extern "C" fn swift_project_box(obj: *mut c_void) -> *mut c_void {
    if obj.is_null() {
        return ptr::null_mut();
    }
    let addr = obj as usize;
    // Basic validation: aligned pointer and no overflow when advancing to the
    // project box field 16 bytes into the heap object.
    if addr % 8 != 0 || addr.checked_add(16).is_none() {
        return ptr::null_mut();
    }
    unsafe { obj.cast::<u8>().add(16).cast() }
}

extern "C" fn cstring_empty() -> *const c_char {
    c"".as_ptr()
}

extern "C" fn cf_uuid_create_string(_alloc: *const c_void, _uuid: *const c_void) -> *const c_void {
    cfstring_from_str("00000000-0000-0000-0000-000000000000")
}

// Placeholder CFString constant slots for AppKit/Foundation/DA/SC/Security/CG.
fn cf_const_slot(name: &'static str) -> usize {
    static SLOTS: OnceLock<std::sync::Mutex<HashMap<&'static str, Box<usize>>>> = OnceLock::new();
    let mut map = SLOTS
        .get_or_init(|| std::sync::Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(b) = map.get(name) {
        return b.as_ref() as *const usize as usize;
    }
    let val = cfstring_from_str(name) as usize;
    let boxed = Box::new(val);
    let addr = boxed.as_ref() as *const usize as usize;
    map.insert(name, boxed);
    addr
}

// Safe static vtable/typeinfo arrays for `libc++.1.dylib` data imports.
static CXX_VTABLE_SLOT: [usize; 16] = [0; 16];
static CXX_TYPEINFO_SLOT: [usize; 4] = [0; 4];
static CXX_CTYPE_ID_SLOT: [usize; 2] = [0; 2];

/// Resolves symbols required by `Stats.app` (`v3.1.5`) across `IOKit`,
/// `libIOReport`, `DiskArbitration`, `SystemConfiguration`, `CoreGraphics`,
/// `QuartzCore`, `AppKit`, `Foundation`, `CoreFoundation`, `CFNetwork`,
/// `Security`, `libobjc`, `libswift*`, `libc++.1.dylib`, and optional macOS
/// hardware frameworks.
#[must_use]
pub fn resolve_stats_hle_symbol(symbol: &str) -> Option<usize> {
    let _ = symbol;
    resolve_stats_hle_symbol_inner(symbol)
}
fn resolve_stats_hle_symbol_inner(symbol: &str) -> Option<usize> {
    let norm = symbol.strip_prefix('_').unwrap_or(symbol);

    // 1. Real Linux-backed `libSystem` / `Mach` / `libproc` host statistics
    if let Some(addr) = unloved_mach::resolve_mach_symbol(symbol) {
        return Some(addr);
    }

    // 2. `WidgetKit` & `Charts` Swift frameworks (descriptors, metadata, witnesses, funcs)
    if norm.starts_with("$s9WidgetKit") || norm.starts_with("$s6Charts") {
        use unloved_swift::abi::{intern_descriptor, intern_witness_table};
        if norm.ends_with("Mn")
            || norm.ends_with("Mp")
            || norm.ends_with("Tq")
            || norm.ends_with("Tn")
            || norm.ends_with("Tu")
            || norm.ends_with("QOMQ")
        {
            return Some(intern_descriptor(norm));
        }
        if norm.ends_with("Mc") || norm.ends_with("WP") {
            return Some(intern_witness_table(norm));
        }
        if norm.ends_with("FWC") {
            return Some((&raw const CXX_CTYPE_ID_SLOT) as usize);
        }
        if norm.ends_with("Ma") {
            return unloved_swift::resolve_swift_symbol("_$sSiMa").or(Some(hle_zero(symbol)));
        }
        if norm.ends_with('N') {
            return unloved_swift::resolve_swift_symbol("_$sSiN")
                .or(Some((&raw const CXX_TYPEINFO_SLOT) as usize));
        }
        return Some(hle_zero(symbol));
    }

    // 2b. Remaining Swift overlay symbols (`libswiftIOKit`, `libswiftObjectiveC`,
    // `libswiftFoundation`, `libswiftDispatch`, `libswiftCoreFoundation`,
    // `libswiftCoreData`, `libswiftCoreGraphics`, `libswift_Concurrency`)
    match norm {
        "$s5IOKit14kIOReturnErrors5Int32Vvg" => {
            return Some(swift_ioret_error as *const () as usize)
        }
        "$s5IOKit17kIOReturnNotFounds5Int32Vvg" => {
            return Some(swift_ioret_not_found as *const () as usize)
        }
        "$s5IOKit20kIOReturnBadArguments5Int32Vvg" => {
            return Some(swift_ioret_bad_arg as *const () as usize)
        }
        "$s10Foundation10NSNotFoundSivg" => return Some(swift_ns_not_found as *const () as usize),
        "$s10ObjectiveC8SelectorVyACSScfC" => {
            return Some(swift_objc_selector_init as *const () as usize)
        }
        "$s10Foundation4DateV18addingTimeIntervalyACSdF" => {
            return Some(swift_date_add_interval as *const () as usize)
        }
        "$s10Foundation4DateV21timeIntervalSince1970ACSd_tcfC" => {
            return Some(swift_date_from_1970 as *const () as usize)
        }
        "$s10Foundation4DateV1loiySbAC_ACtFZ" => return Some(swift_date_lt as *const () as usize),
        "$s12CoreGraphics7CGFloatV10FoundationE19_bridgeToObjectiveCSo8NSNumberCyF" => {
            return Some(swift_cgfloat_to_nsnumber as *const () as usize)
        }
        _ => {}
    }
    if norm.starts_with("$s10Foundation")
        || norm.starts_with("$s14CoreFoundation")
        || norm.starts_with("$sSo")
        || norm.starts_with("$sSy10Foundation")
        || norm.starts_with("$s8Dispatch")
        || norm == "$sS2cEycfC"
    {
        if norm.ends_with("FWC") {
            return Some((&raw const CXX_CTYPE_ID_SLOT) as usize);
        }
        if norm.ends_with("Ma") {
            return unloved_swift::resolve_swift_symbol("_$sSiMa").or(Some(hle_zero(symbol)));
        }
        if norm.ends_with("Mn") || norm.ends_with("Mp") || norm.ends_with("Tu") {
            return Some(unloved_swift::abi::intern_descriptor(norm));
        }
        if norm.ends_with("Mc") || norm.ends_with("WP") {
            return Some(unloved_swift::abi::intern_witness_table(norm));
        }
        return Some(hle_zero(symbol));
    }

    // 3. `libc++.1.dylib` (real `std::string`, `new`/`delete`, `ostream`, `__cxa_guard_*`, etc.)
    if norm.starts_with("_Z") || norm.starts_with("__cxa_") {
        if let Some(addr) = crate::libcxx::resolve_libcxx_symbol(norm) {
            return Some(addr);
        }
        return Some(match norm {
            "_ZTINSt3__113basic_ostreamIcNS_11char_traitsIcEEEE"
            | "_ZTINSt3__115basic_streambufIcNS_11char_traitsIcEEEE"
            | "_ZTISt12length_error" => (&raw const CXX_TYPEINFO_SLOT) as usize,
            "_ZTVN10__cxxabiv120__si_class_type_infoE"
            | "_ZTVNSt3__115basic_streambufIcNS_11char_traitsIcEEEE"
            | "_ZTVSt12length_error" => (&raw const CXX_VTABLE_SLOT) as usize,
            "_ZNSt3__15ctypeIcE2idE" => (&raw const CXX_CTYPE_ID_SLOT) as usize,
            _ => hle_zero(symbol),
        });
    }

    // 3. String/CFString global data constants
    macro_rules! cslot {
        ($k:expr) => {
            cf_const_slot($k)
        };
    }

    let addr = match norm {
        // libSystem misc
        "OSMemoryBarrier" => os_memory_barrier as *const () as usize,
        "__exp10" => exp10_fn as *const () as usize,
        "fdopen" => fdopen_fn as *const () as usize,

        // IOKit (real Linux `/sys/class/power_supply` battery + clean iterators)
        "IOPSCopyPowerSourcesInfo" => iops_copy_power_sources_info as *const () as usize,
        "IOPSCopyPowerSourcesList" => iops_copy_power_sources_list as *const () as usize,
        "IOPSGetPowerSourceDescription" => iops_get_power_source_description as *const () as usize,
        "IOPSCopyExternalPowerAdapterDetails"
        | "IOPMCopyAssertionsStatus"
        | "IOPSNotificationCreateRunLoopSource"
        | "IOHIDEventSystemClientCreate"
        | "IOHIDEventSystemClientCopyServices"
        | "IOHIDEventSystemClientSetMatching"
        | "IOHIDServiceClientCopyEvent"
        | "IOHIDServiceClientCopyProperty"
        | "IOHIDEventGetFloatValue"
        | "IORegistryEntryCreateCFProperties"
        | "IORegistryEntryGetChildIterator"
        | "IORegistryEntryGetParentEntry"
        | "IORegistryEntryGetParentIterator"
        | "IORegistryEntryGetRegistryEntryID"
        | "IOIteratorNext"
        | "IOIteratorIsValid"
        | "IOObjectConformsTo"
        | "IOObjectRetain"
        | "IOCreatePlugInInterfaceForService"
        | "IODestroyPlugInInterface"
        | "IOServiceClose"
        | "IOConnectCallStructMethod"
        | "IORegistryEntryGetName"
        | "SCDynamicStoreCopyValue"
        | "SCPreferencesCreate" => hle_zero(symbol),
        "IOBSDNameMatching" => io_bsd_name_matching as *const () as usize,
        "IOServiceMatching" => io_service_matching as *const () as usize,
        "IOServiceNameMatching" => io_service_name_matching as *const () as usize,
        "IOServiceGetMatchingServices" => io_service_get_matching_services as *const () as usize,
        "IOServiceOpen" => io_service_open as *const () as usize,

        // libIOReport
        "IOReportChannelGetChannelName"
        | "IOReportChannelGetGroup"
        | "IOReportChannelGetSubGroup"
        | "IOReportChannelGetUnitLabel"
        | "IOReportCopyChannelsInGroup"
        | "IOReportCreateSamples"
        | "IOReportCreateSamplesDelta"
        | "IOReportCreateSubscription"
        | "IOReportMergeChannels"
        | "IOReportStateGetCount"
        | "IOReportStateGetNameForIndex"
        | "IOReportStateGetResidency" => hle_zero(symbol),

        // SystemConfiguration (real Linux `/sys/class/net/*`)
        "SCNetworkInterfaceCopyAll" | "SCNetworkServiceCopyAll" => {
            sc_network_interface_copy_all as *const () as usize
        }
        "SCNetworkInterfaceGetBSDName" => sc_network_interface_bsd_name as *const () as usize,
        "SCNetworkInterfaceGetHardwareAddressString" => {
            sc_network_interface_mac as *const () as usize
        }
        "SCNetworkInterfaceGetInterfaceType" => sc_network_interface_type as *const () as usize,
        "SCNetworkInterfaceGetLocalizedDisplayName" => {
            sc_network_interface_localized as *const () as usize
        }
        "SCNetworkServiceGetInterface" => sc_network_interface_bsd_name as *const () as usize,
        "SCNetworkServiceGetServiceID" => sc_network_interface_bsd_name as *const () as usize,
        "SCNetworkInterfaceCopyMediaOptions" => hle_zero(symbol),
        "kSCNetworkInterfaceTypeBluetooth" => cslot!("Bluetooth"),
        "kSCNetworkInterfaceTypeEthernet" => cslot!("Ethernet"),
        "kSCNetworkInterfaceTypeIEEE80211" => cslot!("IEEE80211"),
        "kSCNetworkInterfaceTypeWWAN" => cslot!("WWAN"),
        "kSCPropNetEthernetMediaSubType" => cslot!("MediaSubType"),

        // DiskArbitration
        "DADiskGetBSDName" => da_disk_get_bsd_name as *const () as usize,
        "DADiskCopyDescription"
        | "DADiskCopyIOMedia"
        | "DADiskCreateFromVolumePath"
        | "DASessionCreate" => hle_zero(symbol),
        "kDADiskDescriptionDeviceModelKey" => cslot!("DAMediaModel"),
        "kDADiskDescriptionDeviceProtocolKey" => cslot!("DABusName"),
        "kDADiskDescriptionMediaEncryptedKey" => cslot!("DAMediaEncrypted"),
        "kDADiskDescriptionMediaNameKey" => cslot!("DAMediaName"),
        "kDADiskDescriptionMediaRemovableKey" => cslot!("DAMediaRemovable"),
        "kDADiskDescriptionMediaUUIDKey" => cslot!("DAMediaUUID"),
        "kDADiskDescriptionMediaWritableKey" => cslot!("DAMediaWritable"),
        "kDADiskDescriptionVolumeKindKey" => cslot!("DAVolumeKind"),
        "kDADiskDescriptionVolumeNameKey" => cslot!("DAVolumeName"),
        "kDADiskDescriptionVolumePathKey" => cslot!("DAVolumePath"),

        // CoreGraphics display & drawing
        "CGDisplayScreenSize" => cg_display_screen_size as *const () as usize,
        "CGDisplayModeGetPixelWidth" => cg_display_mode_width as *const () as usize,
        "CGDisplayModeGetPixelHeight" => cg_display_mode_height as *const () as usize,
        "CGDisplayModeGetRefreshRate" => cg_display_mode_refresh as *const () as usize,
        "CGDisplayIsMain" | "CGDisplayIsBuiltin" => cg_display_is_main as *const () as usize,
        "CGWindowLevelForKey" => cg_window_level as *const () as usize,
        "CGDisplayCopyDisplayMode"
        | "CGDisplayModelNumber"
        | "CGDisplaySerialNumber"
        | "CGDisplayVendorNumber"
        | "CGEventSourceFlagsState"
        | "CGPathCreateWithRoundedRect"
        | "CGPreflightPostEventAccess"
        | "CGRequestPostEventAccess"
        | "CGSessionCopyCurrentDictionary"
        | "CGColorCreateCopyByMatchingToColorSpace"
        | "CGColorCreateGenericGray"
        | "CGContextAddEllipseInRect"
        | "CGContextDrawPath"
        | "CGContextSetLineCap"
        | "CGContextSetStrokeColorWithColor"
        | "CGContextStrokePath" => hle_zero(symbol),
        "kCGColorSpaceExtendedGray" => cslot!("kCGColorSpaceExtendedGray"),

        // QuartzCore
        "CATransform3DMakeRotation"
        | "CATransform3DMakeScale"
        | "CATransform3DRotate"
        | "CATransform3DTranslate" => ca_transform_identity as *const () as usize,
        "kCAMediaTimingFunctionLinear" => cslot!("linear"),
        "kCATransition" => cslot!("transition"),
        "kCATransitionFade" => cslot!("fade"),

        // AppKit & Foundation constants/helpers
        "NSClassFromString" => ns_class_from_string as *const () as usize,
        "NSAppearanceNameAccessibilityHighContrastDarkAqua" => {
            cslot!("NSAppearanceNameAccessibilityHighContrastDarkAqua")
        }
        "NSAppearanceNameAccessibilityHighContrastVibrantDark" => {
            cslot!("NSAppearanceNameAccessibilityHighContrastVibrantDark")
        }
        "NSAppearanceNameDarkAqua" => cslot!("NSAppearanceNameDarkAqua"),
        "NSDeviceRGBColorSpace" => cslot!("NSDeviceRGBColorSpace"),
        "NSFontTextStyleBody" => cslot!("UICTFontTextStyleBody"),
        "NSFontWeightBold" => cslot!("NSFontWeightBold"),
        "NSFontWeightLight" => cslot!("NSFontWeightLight"),
        "NSFontWeightMedium" => cslot!("NSFontWeightMedium"),
        "NSFontWeightSemibold" => cslot!("NSFontWeightSemibold"),
        "NSWindowWillCloseNotification" => cslot!("NSWindowWillCloseNotification"),
        "NSWorkspaceDidWakeNotification" => cslot!("NSWorkspaceDidWakeNotification"),
        "NSWorkspaceWillSleepNotification" => cslot!("NSWorkspaceWillSleepNotification"),
        "NSFileSystemFreeSize" => cslot!("NSFileSystemFreeSize"),
        "NSFileSystemSize" => cslot!("NSFileSystemSize"),
        "NSOSStatusErrorDomain" => cslot!("NSOSStatusErrorDomain"),

        // CoreFoundation & CFNetwork
        "CFDictionaryCreateMutableCopy" => cf_dict_mutable_copy as *const () as usize,
        "CFUUIDCreateString" => cf_uuid_create_string as *const () as usize,
        "CFUUIDGetTypeID" => ret_one as *const () as usize,
        "CFBundleCopyInfoDictionaryForURL"
        | "CFPreferencesCopyAppValue"
        | "CFSocketCreate"
        | "CFSocketCreateRunLoopSource"
        | "CFSocketGetNative"
        | "CFSocketInvalidate"
        | "CFSocketSendData"
        | "CFUUIDGetConstantUUIDWithBytes"
        | "CFUUIDGetUUIDBytes"
        | "CFHostCreateWithName"
        | "CFHostGetAddressing"
        | "CFHostStartInfoResolution"
        | "CFNetworkCopySystemProxySettings" => hle_zero(symbol),
        "NSURLVolumeAvailableCapacityForImportantUsageKey" => {
            cslot!("NSURLVolumeAvailableCapacityForImportantUsageKey")
        }
        "NSURLVolumeNameKey" => cslot!("NSURLVolumeNameKey"),

        // Security
        "SecACLCopyContents"
        | "SecAccessCopyMatchingACLList"
        | "SecCodeCopySigningInformation"
        | "SecCodeCopyStaticCode"
        | "SecKeychainItemCopyAccess" => ret_neg1 as *const () as usize,
        "kSecACLAuthorizationAny" => cslot!("kSecACLAuthorizationAny"),
        "kSecACLAuthorizationDecrypt" => cslot!("kSecACLAuthorizationDecrypt"),
        "kSecCodeInfoTeamIdentifier" => cslot!("teamid"),
        "kSecMatchItemList" => cslot!("v_MatchItemList"),

        // libobjc extras
        "class_getInstanceMethod" | "imp_implementationWithBlock" | "objc_msgSendSuper2_stret" => {
            hle_zero(symbol)
        }
        "method_getTypeEncoding" => cstring_empty as *const () as usize,

        // Swift stdlib / Dispatch / Concurrency extras
        "_swift_stdlib_strtod_clocale" => swift_strtod_clocale as *const () as usize,
        "swift_dynamicCastUnknownClassUnconditional" => {
            swift_dynamic_cast_class_uncond as *const () as usize
        }
        "swift_projectBox" => swift_project_box as *const () as usize,
        "swift_asyncLet_begin"
        | "swift_asyncLet_finish"
        | "swift_asyncLet_get"
        | "swift_asyncLet_get_throwing" => ret_unit as *const () as usize,
        "$s8Dispatch0A3QoSV0B6SClassO13userInitiatedyA2EmFWC"
        | "$s8Dispatch0A3QoSV0B6SClassO7utilityyA2EmFWC" => (&raw const CXX_CTYPE_ID_SLOT) as usize,
        "$sSo17OS_dispatch_queueC8DispatchE10asyncAfter8deadline3qos5flags7executeyAC0D4TimeV_AC0D3QoSVAC0D13WorkItemFlagsVyyXBtF"
        | "$sSo17OS_dispatch_queueC8DispatchE6global3qosAbC0D3QoSV0G6SClassO_tFZ"
        | "$sSo10CGColorRefa12CoreGraphicsE5clearABvgZ" => hle_zero(symbol),
        "$sSdySdSgSscfC" => swift_double_init_string as *const () as usize,
        "$sSd5write2toyxz_ts16TextOutputStreamRzlF" => swift_double_write_to as *const () as usize,
        "$ss6HasherV5_hash4seed5bytes5countS2i_s6UInt64VSitFZ" => {
            swift_hasher_hash_bytes as *const () as usize
        }
        "$ss17_NativeDictionaryV9removeAll8isUniqueySb_tF" => {
            swift_dict_remove_all as *const () as usize
        }
        "$ss21_findStringSwitchCase5cases6stringSiSays06StaticB0VG_SStF" => {
            swift_find_string_switch_case as *const () as usize
        }
        "$ss11CommandLineO9argumentsSaySSGvgZ" => swift_cmdline_arguments as *const () as usize,
        "$ss15ContiguousArrayV28_allocateBufferUninitialized15minimumCapacitys01_abD0VyxGSi_tFZ" => {
            unloved_swift::network_and_ui::swift_array_allocate_buffer_uninitialized as *const ()
                as usize
        }
        "$sSS5index5afterSS5IndexVAD_tF" | "$sSS8UTF8ViewV13_foreignIndex5afterSS0D0VAF_tF" => {
            swift_str_index_after as *const () as usize
        }
        "$sSS5index6beforeSS5IndexVAD_tF" => swift_str_index_before as *const () as usize,
        "$sSS8UTF8ViewV13_foreignIndex_8offsetBySS0D0VAF_SitF"
        | "$sSS9UTF16ViewV5index_8offsetBySS5IndexVAF_SitF" => {
            swift_str_index_offset as *const () as usize
        }
        "$sSs8UTF8ViewV8distance4from2toSiSS5IndexV_AGtF" => {
            swift_str_utf8_distance as *const () as usize
        }
        "$sSKsSS7ElementRtzrlE6joined9separatorS2S_tF"
        | "$sSS18_uncheckedFromUTF8ySSSRys5UInt8VGFZ"
        | "$sSSySSxcs25LosslessStringConvertibleRzSTRzSJ7ElementSTRtzlufC"
        | "$sSs10lowercasedSSyF" => swift_str_empty as *const () as usize,
        "$sSS8UTF8ViewV17_foreignSubscript8positions5UInt8VSS5IndexV_tF"
        | "$sSSySJSS5IndexVcig" => hle_zero(symbol),

        // Optional macOS hardware frameworks (clean absent defaults)
        "AudioObjectGetPropertyData" | "AudioObjectSetPropertyData" => {
            ret_neg1 as *const () as usize
        }
        "CBCentralManagerScanOptionAllowDuplicatesKey" => {
            cslot!("kCBScanOptionAllowDuplicates")
        }
        "CSDiskSpaceGetRecoveryEstimate" => hle_zero(symbol),
        "SMJobBless" => ret_true as *const () as usize,
        _ => {
            // Objective-C classes from optional macOS hardware frameworks
            if let Some(cls_name) = norm.strip_prefix("OBJC_CLASS_$_") {
                if matches!(
                    cls_name,
                    "CBCentralManager"
                        | "CBCharacteristic"
                        | "CBPeripheral"
                        | "CBService"
                        | "CBUUID"
                        | "CLLocationManager"
                        | "IOBluetoothDevice"
                        | "LAContext"
                ) {
                    let c = std::ffi::CString::new("NSObject").unwrap();
                    let _ = CStr::from_bytes_with_nul;
                    return Some(unsafe { objc_get_class(c.as_ptr()) as usize });
                }
            }
            return None;
        }
    };
    Some(addr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sc_network_interface_lists_linux_interfaces() {
        let arr = sc_network_interface_copy_all();
        assert!(!arr.is_null());
    }

    #[test]
    fn iops_power_sources_returns_valid_cfarray() {
        let arr = iops_copy_power_sources_info();
        assert!(!arr.is_null());
    }

    #[test]
    fn linux_thermal_sensors_never_panics() {
        let sensors = read_linux_thermal_sensors();
        for (name, temp_c) in &sensors {
            assert!(!name.is_empty());
            assert!(temp_c.is_finite());
        }
    }

    #[test]
    fn resolves_stats_libcxx_and_iokit_symbols() {
        assert!(
            resolve_stats_hle_symbol("__ZTINSt3__113basic_ostreamIcNS_11char_traitsIcEEEE")
                .is_some()
        );
        assert!(resolve_stats_hle_symbol("_IOPSCopyPowerSourcesInfo").is_some());
        assert!(resolve_stats_hle_symbol("_host_statistics64").is_some());
    }
}

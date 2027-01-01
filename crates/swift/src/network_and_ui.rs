//! Remaining Swift stdlib, Foundation, Network (`NWPathMonitor`), Dispatch,
//! CoreGraphics, UTType, Combine, SwiftUI, os, and Concurrency overlays for
//! LocalSend and its Flutter macOS plugins.

#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::ffi::{c_char, c_void};
use std::ptr;

use unloved_corefoundation::{cfstring_from_str, cfstring_to_rust};
use unloved_objc::{objc_get_class, Id};

use crate::abi::{
    intern_witness_table, swift_alloc_object, swift_slow_alloc, FullTypeMetadata, MetadataResponse,
    METADATA_KIND_TUPLE, VWT_BI64, VWT_PAIR64,
};
use crate::overlays::{
    swift_string_from_bytes, swift_string_to_rust, SwiftString, MD_BOOL, MD_DOUBLE, MD_INT,
    MD_INT16, MD_INT32, MD_INT64, MD_INT8, MD_STRING, MD_UINT, MD_UINT16, MD_UINT32, MD_UINT64,
    MD_UINT8,
};

#[repr(C)]
pub struct PairUsize {
    pub a: usize,
    pub b: usize,
}

#[repr(C)]
pub struct PairPtr {
    pub a: *mut c_void,
    pub b: *mut c_void,
}

static ERROR_WITNESS_TABLE: [usize; 8] = [0; 8];
static NW_ENUM_TAG_0: u32 = 0;
static NW_ENUM_TAG_1: u32 = 1;
static NW_ENUM_TAG_2: u32 = 2;
static NW_ENUM_TAG_3: u32 = 3;

extern "C" fn stub_zero() -> usize {
    0
}

extern "C" fn stub_empty_array() -> usize {
    (&raw const crate::overlays::SWIFT_EMPTY_ARRAY_STORAGE) as usize
}

extern "C" fn stub_true() -> bool {
    true
}

extern "C" fn stub_void() {}

extern "C" fn swift_alloc_error(
    type_md: *const c_void,
    _conformance: *const c_void,
    initial_value: *mut c_void,
    is_take: bool,
) -> PairPtr {
    let _ = is_take;
    let obj = swift_alloc_object(type_md, 64, 15);
    let val = if obj.is_null() {
        ptr::null_mut()
    } else {
        unsafe { obj.cast::<u8>().add(32).cast::<c_void>() }
    };
    if !initial_value.is_null() && !val.is_null() {
        unsafe { ptr::copy_nonoverlapping(initial_value.cast::<u8>(), val.cast::<u8>(), 8) };
    }
    PairPtr { a: obj, b: val }
}

extern "C" fn swift_array_destroy(begin: *mut c_void, count: usize, element_md: *const c_void) {
    if begin.is_null() || count == 0 || element_md.is_null() {
        return;
    }
    let Some(vwt) = (unsafe { crate::abi::metadata_vwt(element_md) }) else {
        return;
    };
    let stride = vwt.stride.max(1);
    let destroy = vwt.destroy;
    for i in 0..count {
        unsafe { destroy(begin.cast::<u8>().add(i * stride).cast(), element_md) };
    }
}

extern "C" fn swift_array_init_take(
    dest: *mut c_void,
    src: *mut c_void,
    count: usize,
    element_md: *const c_void,
) {
    if dest.is_null() || src.is_null() || count == 0 {
        return;
    }
    let stride = unsafe { crate::abi::metadata_vwt(element_md) }.map_or(8, |vwt| vwt.stride.max(1));
    unsafe {
        ptr::copy(
            src.cast::<u8>(),
            dest.cast::<u8>(),
            count.saturating_mul(stride),
        )
    };
}

extern "C" fn swift_get_tuple_type_metadata2(
    _request: usize,
    elt0: *const c_void,
    elt1: *const c_void,
    _labels: *const c_char,
    _proposed_vwt: *const c_void,
) -> MetadataResponse {
    let md = Box::leak(Box::new(FullTypeMetadata {
        vwt: &raw const VWT_PAIR64,
        kind: METADATA_KIND_TUPLE,
        descriptor: elt0,
        extra0: elt1 as usize,
        extra1: 0,
        tail: crate::abi::SAFE_MD_TAIL,
    }));
    MetadataResponse {
        value: md.metadata_ptr(),
        state: 0,
    }
}

extern "C" fn swift_coro_frame_alloc(size: usize, _type_id: usize) -> *mut c_void {
    swift_slow_alloc(size.max(16), 15)
}

extern "C" fn swift_get_dynamic_type(
    value: *const c_void,
    self_md: *const c_void,
    _existential_metatype: bool,
) -> *const c_void {
    let _ = value;
    self_md
}

extern "C" fn swift_stdlib_is_stack_allocation_safe(size: usize, _align: usize) -> bool {
    size <= 4096
}

extern "C" fn swift_unexpected_error(
    error: *mut c_void,
    file: *const c_char,
    file_len: usize,
    _is_ascii: bool,
    line: usize,
) -> ! {
    let f = if !file.is_null() && file_len > 0 {
        String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(file.cast(), file_len) })
            .into_owned()
    } else {
        "<unknown>".into()
    };
    tracing::error!("Swift unexpected error {error:?} at {f}:{line}");
    std::process::abort();
}

extern "C" fn swift_make_box_unique(
    buffer: *mut *mut c_void,
    type_md: *const c_void,
    align_mask: usize,
) -> PairPtr {
    let existing = if buffer.is_null() {
        ptr::null_mut()
    } else {
        unsafe { *buffer }
    };
    let obj = if existing.is_null() {
        swift_alloc_object(type_md, 64, align_mask.max(7))
    } else {
        existing
    };
    if !buffer.is_null() {
        unsafe { *buffer = obj };
    }
    let val = if obj.is_null() {
        ptr::null_mut()
    } else {
        unsafe { obj.cast::<u8>().add(16).cast() }
    };
    PairPtr { a: obj, b: val }
}

extern "C" fn swift_command_line_argc() -> i32 {
    1
}

extern "C" fn swift_command_line_argv() -> *mut *mut c_char {
    static ARGV0: &[u8] = b"LocalSend\0";
    static mut ARGV_PTRS: [*mut c_char; 2] = [ptr::null_mut(), ptr::null_mut()];
    unsafe {
        ARGV_PTRS[0] = ARGV0.as_ptr().cast_mut().cast();
        (&raw mut ARGV_PTRS).cast()
    }
}

extern "C" fn swift_string_count(a: u64, b: u64) -> isize {
    swift_string_to_rust(SwiftString {
        count_and_flags: a,
        object: b,
    })
    .chars()
    .count() as isize
}

extern "C" fn swift_string_from_cstr(cstr: *const c_char) -> SwiftString {
    if cstr.is_null() {
        return swift_string_from_bytes(b"", true);
    }
    let bytes = unsafe { std::ffi::CStr::from_ptr(cstr) }.to_bytes();
    swift_string_from_bytes(bytes, bytes.is_ascii())
}

extern "C" fn swift_string_has_prefix(pa: u64, pb: u64, sa: u64, sb: u64) -> bool {
    let p = swift_string_to_rust(SwiftString {
        count_and_flags: pa,
        object: pb,
    });
    let s = swift_string_to_rust(SwiftString {
        count_and_flags: sa,
        object: sb,
    });
    s.starts_with(&p)
}

#[repr(C)]
pub struct RepairResult {
    pub s: SwiftString,
    pub repaired: bool,
}

extern "C" fn swift_string_from_utf8_repairing_inner(
    buf: *const u8,
    len: usize,
    out: *mut RepairResult,
) {
    let res = if buf.is_null() || len == 0 {
        RepairResult {
            s: swift_string_from_bytes(b"", true),
            repaired: false,
        }
    } else {
        let slice = unsafe { std::slice::from_raw_parts(buf, len) };
        let (cow, repaired) = match std::str::from_utf8(slice) {
            Ok(s) => (std::borrow::Cow::Borrowed(s), false),
            Err(_) => (String::from_utf8_lossy(slice), true),
        };
        RepairResult {
            s: swift_string_from_bytes(cow.as_bytes(), cow.is_ascii()),
            repaired,
        }
    };
    if !out.is_null() {
        unsafe { *out = res };
    }
}

/// SwiftCC thunk for `String._fromUTF8Repairing(_:) -> (result: String, repairsMade: Bool)`.
/// SwiftCC returns the 3-scalar tuple directly in `(rax, rdx, cl)` instead of using an `sret` pointer.
#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
extern "C" fn swift_string_from_utf8_repairing_abi() {
    std::arch::naked_asm!(
        "sub rsp, 40",
        "mov rdx, rsp",
        "call {inner}",
        "mov rax, [rsp]",
        "mov rdx, [rsp + 8]",
        "movzx ecx, byte ptr [rsp + 16]",
        "add rsp, 40",
        "ret",
        inner = sym swift_string_from_utf8_repairing_inner,
    );
}

#[cfg(not(target_arch = "x86_64"))]
extern "C" fn swift_string_from_utf8_repairing_abi(buf: *const u8, len: usize) -> RepairResult {
    let mut out = RepairResult {
        s: swift_string_from_bytes(b"", true),
        repaired: false,
    };
    swift_string_from_utf8_repairing_inner(buf, len, &raw mut out);
    out
}

extern "C" fn swift_string_object_shared_utf8(a: u64, b: u64) -> PairUsize {
    let s = swift_string_to_rust(SwiftString {
        count_and_flags: a,
        object: b,
    });
    if s.is_empty() {
        return PairUsize {
            a: c"".as_ptr() as usize,
            b: 0,
        };
    }
    let leaked = Box::leak(s.into_bytes().into_boxed_slice());
    PairUsize {
        a: leaked.as_ptr() as usize,
        b: leaked.len(),
    }
}

extern "C" fn swift_hasher_hash_seed(seed: isize, val: u64) -> isize {
    let mut h = 0u64;
    crate::stdlib_extra::swift_hasher_init_seed_impl(seed, &raw mut h);
    crate::stdlib_extra::swift_hasher_combine_usize(val as usize, &raw mut h);
    crate::stdlib_extra::swift_hasher_finalize_impl(&raw mut h)
}

extern "C" fn swift_is_os_version_at_least_3(major: isize, minor: isize, patch: isize) -> bool {
    crate::stdlib_extra::swift_is_os_version_at_least(major, minor, patch, 0, 0, 0)
}

extern "C" fn swift_locale_current() -> *mut c_void {
    cfstring_from_str("en_US").cast_mut().cast()
}

extern "C" fn swift_locale_identifier(a: u64, b: u64) -> *mut c_void {
    let id = swift_string_to_rust(SwiftString {
        count_and_flags: a,
        object: b,
    });
    cfstring_from_str(&id).cast_mut().cast()
}

extern "C" fn swift_locale_lang_code(_loc: *const c_void) -> SwiftString {
    swift_string_from_bytes(b"en", true)
}

extern "C" fn swift_locale_currency_code(_loc: *const c_void) -> SwiftString {
    swift_string_from_bytes(b"USD", true)
}

extern "C" fn swift_locale_currency_symbol(_loc: *const c_void) -> SwiftString {
    swift_string_from_bytes(b"$", true)
}

extern "C" fn swift_url_path(url: Id) -> SwiftString {
    if url.is_null() {
        return swift_string_from_bytes(b"", true);
    }
    let cf_path = unloved_corefoundation::cf_url_copy_file_system_path(url.cast_const().cast(), 0);
    let s = if !cf_path.is_null() {
        cfstring_to_rust(cf_path).unwrap_or_default()
    } else {
        cfstring_to_rust(url.cast()).unwrap_or_default()
    };
    swift_string_from_bytes(s.as_bytes(), s.is_ascii())
}

fn cfurl_to_path_string(url: Id) -> String {
    if url.is_null() {
        return String::new();
    }
    let cf_path = unloved_corefoundation::cf_url_copy_file_system_path(url.cast_const().cast(), 0);
    if !cf_path.is_null() {
        let s = cfstring_to_rust(cf_path).unwrap_or_default();
        unloved_corefoundation::cf_release(cf_path.cast());
        s
    } else {
        cfstring_to_rust(url.cast()).unwrap_or_default()
    }
}

extern "C" fn swift_url_last_path_component(url: Id) -> SwiftString {
    let s = cfurl_to_path_string(url);
    let name = std::path::Path::new(&s)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    swift_string_from_bytes(name.as_bytes(), name.is_ascii())
}

extern "C" fn swift_url_standardized_file_url(url: Id) -> Id {
    let s = cfurl_to_path_string(url);
    if s.is_empty() {
        return url;
    }
    let canon = std::fs::canonicalize(&s)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or(s);
    let cf_str = cfstring_from_str(&canon);
    let out =
        unloved_corefoundation::cf_url_create_with_file_system_path(ptr::null(), cf_str, 0, 0);
    unloved_corefoundation::cf_release(cf_str.cast());
    out.cast_mut().cast()
}

extern "C" fn swift_url_path_components(url: Id) -> *mut c_void {
    let s = cfurl_to_path_string(url);
    let parts: Vec<String> = std::path::Path::new(&s)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .filter(|p| !p.is_empty())
        .collect();
    if parts.is_empty() {
        return (&raw const crate::overlays::SWIFT_EMPTY_ARRAY_STORAGE) as *mut c_void;
    }
    let storage = swift_alloc_object(
        crate::overlays::MD_ARRAY.metadata_ptr(),
        32 + parts.len() * 16,
        7,
    );
    if storage.is_null() {
        return (&raw const crate::overlays::SWIFT_EMPTY_ARRAY_STORAGE) as *mut c_void;
    }
    unsafe {
        let words = storage.cast::<usize>();
        *words.add(2) = parts.len();
        *words.add(3) = parts.len() << 1;
        let elems = words.add(4).cast::<SwiftString>();
        for (i, part) in parts.iter().enumerate() {
            let ss = crate::overlays::swift_string_from_bytes(part.as_bytes(), part.is_ascii());
            ptr::write_unaligned(elems.add(i), ss);
        }
    }
    storage
}

extern "C" fn swift_url_deleting_path_ext(url: Id) -> Id {
    let s = cfurl_to_path_string(url);
    let stripped = std::path::Path::new(&s)
        .with_extension("")
        .to_string_lossy()
        .into_owned();
    let cf_str = cfstring_from_str(&stripped);
    let out =
        unloved_corefoundation::cf_url_create_with_file_system_path(ptr::null(), cf_str, 0, 0);
    unloved_corefoundation::cf_release(cf_str.cast());
    out.cast_mut().cast()
}

struct UtTypeInfo {
    ext_by_id: std::collections::HashMap<String, String>,
    id_by_ext: std::collections::HashMap<String, String>,
    conforms_by_id: std::collections::HashMap<String, Vec<String>>,
}

fn ut_type_info() -> &'static UtTypeInfo {
    static INFO: std::sync::OnceLock<UtTypeInfo> = std::sync::OnceLock::new();
    INFO.get_or_init(|| {
        let mut ext_by_id = std::collections::HashMap::new();
        let mut id_by_ext = std::collections::HashMap::new();
        let mut conforms_by_id: std::collections::HashMap<String, Vec<String>> =
            std::collections::HashMap::new();
        for (uti, ext, parents) in [
            ("public.json", "json", &["public.text", "public.data"][..]),
            ("public.plain-text", "txt", &["public.text", "public.data"]),
            ("public.text", "txt", &["public.data", "public.content"]),
            ("public.yaml", "yaml", &["public.text", "public.data"]),
            ("public.xml", "xml", &["public.text", "public.data"]),
            ("public.rtf", "rtf", &["public.text", "public.data"]),
            ("public.html", "html", &["public.text", "public.data"]),
            (
                "com.apple.property-list",
                "plist",
                &["public.data", "public.content"],
            ),
            (
                "public.shell-script",
                "sh",
                &["public.script", "public.source-code", "public.text"],
            ),
            (
                "public.swift-source",
                "swift",
                &["public.source-code", "public.text"],
            ),
            (
                "public.python-script",
                "py",
                &["public.script", "public.source-code", "public.text"],
            ),
            (
                "com.netscape.javascript-source",
                "js",
                &["public.script", "public.source-code", "public.text"],
            ),
            (
                "public.perl-script",
                "pl",
                &["public.script", "public.source-code", "public.text"],
            ),
            (
                "public.ruby-script",
                "rb",
                &["public.script", "public.source-code", "public.text"],
            ),
            (
                "public.php-script",
                "php",
                &["public.script", "public.source-code", "public.text"],
            ),
            (
                "com.apple.applescript.text",
                "applescript",
                &["public.script", "public.source-code", "public.text"],
            ),
            ("com.apple.applescript.script", "scpt", &["public.data"]),
            (
                "com.apple.applescript.script-bundle",
                "scptd",
                &["com.apple.package", "public.directory"],
            ),
            (
                "public.tab-separated-values-text",
                "tsv",
                &["public.delimited-values-text", "public.text"],
            ),
            (
                "public.source-code",
                "",
                &["public.plain-text", "public.text"],
            ),
            ("public.script", "", &["public.source-code", "public.text"]),
            ("com.apple.package", "", &["public.directory"]),
            ("public.directory", "", &["public.item"]),
            ("public.archive", "", &["public.data"]),
            ("public.image", "", &["public.data"]),
            (
                "public.movie",
                "",
                &["public.audiovisual-content", "public.data"],
            ),
            (
                "public.audio",
                "",
                &["public.audiovisual-content", "public.data"],
            ),
            ("public.audiovisual-content", "", &["public.data"]),
            ("public.data", "", &["public.item"]),
            ("public.item", "", &[]),
        ] {
            if !ext.is_empty() {
                ext_by_id.insert(uti.to_string(), ext.to_string());
                id_by_ext
                    .entry(ext.to_string())
                    .or_insert_with(|| uti.to_string());
            }
            conforms_by_id.insert(
                uti.to_string(),
                parents.iter().map(|s| (*s).to_string()).collect(),
            );
        }
        let plist_path = unloved_corefoundation::main_bundle_path().join("Contents/Info.plist");
        if let Ok(xml) = std::fs::read_to_string(&plist_path) {
            let mut cur_id: Option<String> = None;
            let mut expect_id = false;
            let mut expect_ext_val = false;
            let mut in_ext_array = false;
            let mut expect_conforms = false;
            let mut in_conforms_array = false;
            for line in xml.lines().map(str::trim) {
                if line == "<key>UTTypeIdentifier</key>" {
                    expect_id = true;
                    in_ext_array = false;
                    in_conforms_array = false;
                    continue;
                }
                if expect_id {
                    expect_id = false;
                    if let Some(rest) = line.strip_prefix("<string>") {
                        if let Some(val) = rest.strip_suffix("</string>") {
                            cur_id = Some(val.trim().to_string());
                        }
                    }
                    continue;
                }
                if line == "<key>public.filename-extension</key>" {
                    expect_ext_val = true;
                    continue;
                }
                if line == "<key>UTTypeConformsTo</key>" {
                    expect_conforms = true;
                    continue;
                }
                if expect_ext_val {
                    if line == "<array>" {
                        in_ext_array = true;
                        expect_ext_val = false;
                        continue;
                    }
                    expect_ext_val = false;
                    if let Some(rest) = line.strip_prefix("<string>") {
                        if let Some(val) = rest.strip_suffix("</string>") {
                            if let Some(id) = &cur_id {
                                let ext = val.trim().to_ascii_lowercase();
                                ext_by_id.entry(id.clone()).or_insert_with(|| ext.clone());
                                id_by_ext.entry(ext).or_insert_with(|| id.clone());
                            }
                        }
                    }
                    continue;
                }
                if in_ext_array {
                    if line == "</array>" {
                        in_ext_array = false;
                    } else if let Some(rest) = line.strip_prefix("<string>") {
                        if let Some(val) = rest.strip_suffix("</string>") {
                            if let Some(id) = &cur_id {
                                let ext = val.trim().to_ascii_lowercase();
                                ext_by_id.entry(id.clone()).or_insert_with(|| ext.clone());
                                id_by_ext.entry(ext).or_insert_with(|| id.clone());
                            }
                        }
                    }
                    continue;
                }
                if expect_conforms {
                    if line == "<array>" {
                        in_conforms_array = true;
                        expect_conforms = false;
                        continue;
                    }
                    expect_conforms = false;
                    if let Some(rest) = line.strip_prefix("<string>") {
                        if let Some(val) = rest.strip_suffix("</string>") {
                            if let Some(id) = &cur_id {
                                conforms_by_id
                                    .entry(id.clone())
                                    .or_default()
                                    .push(val.trim().to_string());
                            }
                        }
                    }
                    continue;
                }
                if in_conforms_array {
                    if line == "</array>" {
                        in_conforms_array = false;
                    } else if let Some(rest) = line.strip_prefix("<string>") {
                        if let Some(val) = rest.strip_suffix("</string>") {
                            if let Some(id) = &cur_id {
                                conforms_by_id
                                    .entry(id.clone())
                                    .or_default()
                                    .push(val.trim().to_string());
                            }
                        }
                    }
                }
            }
        }
        UtTypeInfo {
            ext_by_id,
            id_by_ext,
            conforms_by_id,
        }
    })
}

fn ut_type_extensions_map() -> &'static std::collections::HashMap<String, String> {
    &ut_type_info().ext_by_id
}

fn ut_type_conforms(sub_id: &str, target_id: &str) -> bool {
    if sub_id.is_empty() || target_id.is_empty() {
        return false;
    }
    if sub_id == target_id {
        return true;
    }
    let map = &ut_type_info().conforms_by_id;
    let mut stack = vec![sub_id];
    let mut visited = std::collections::HashSet::new();
    while let Some(cur) = stack.pop() {
        if !visited.insert(cur) {
            continue;
        }
        if let Some(parents) = map.get(cur) {
            for p in parents {
                if p == target_id {
                    return true;
                }
                stack.push(p.as_str());
            }
        }
    }
    false
}

fn url_rv_registry() -> &'static std::sync::Mutex<std::collections::HashMap<usize, String>> {
    static REG: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<usize, String>>> =
        std::sync::OnceLock::new();
    REG.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

extern "C" fn swift_url_resource_values_inner(url: Id) -> usize {
    let path = cfurl_to_path_string(url);
    let md = MD_INT.metadata_ptr();
    let obj = swift_alloc_object(md, 32, 7) as usize;
    if obj != 0 {
        if let Ok(mut reg) = url_rv_registry().lock() {
            reg.insert(obj, path);
        }
    }
    obj
}

extern "C" fn swift_url_rv_is_directory_inner(self_ptr: *const usize) -> u8 {
    if self_ptr.is_null() || !crate::abi::is_addr_readable(self_ptr as usize, 8) {
        return 2;
    }
    let handle = unsafe { *self_ptr };
    let path = url_rv_registry()
        .lock()
        .ok()
        .and_then(|r| r.get(&handle).cloned());
    let Some(path) = path else {
        return 2;
    };
    if path.is_empty() {
        return 2;
    }
    u8::from(std::path::Path::new(&path).is_dir())
}

extern "C" fn swift_url_rv_content_type_inner(self_ptr: *const usize) -> usize {
    if self_ptr.is_null() || !crate::abi::is_addr_readable(self_ptr as usize, 8) {
        return 0;
    }
    let handle = unsafe { *self_ptr };
    let Some(path) = url_rv_registry()
        .lock()
        .ok()
        .and_then(|r| r.get(&handle).cloned())
    else {
        return 0;
    };
    let ext = std::path::Path::new(&path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if let Some(uti) = ut_type_info().id_by_ext.get(&ext) {
        return alloc_ut_type(uti);
    }
    if std::path::Path::new(&path).is_dir() {
        return alloc_ut_type("public.directory");
    }
    alloc_ut_type("public.data")
}

extern "C" fn swift_ut_conforms_inner(self_ptr: *const usize, other_ptr: *const usize) -> bool {
    let sub = lookup_ut_identifier(self_ptr);
    let target = lookup_ut_identifier(other_ptr);
    ut_type_conforms(&sub, &target)
}

extern "C" fn swift_ut_eq_inner(lhs_ptr: *const usize, rhs_ptr: *const usize) -> bool {
    let l = lookup_ut_identifier(lhs_ptr);
    let r = lookup_ut_identifier(rhs_ptr);
    !l.is_empty() && l == r
}

extern "C" fn swift_ut_init_identifier_inner(a: u64, b: u64) -> usize {
    let id = swift_string_to_rust(SwiftString {
        count_and_flags: a,
        object: b,
    });
    if id.is_empty() {
        return 0;
    }
    alloc_ut_type(&id)
}

extern "C" fn swift_ut_init_ext_inner(a: u64, b: u64, _conforming: *const usize) -> usize {
    let ext = swift_string_to_rust(SwiftString {
        count_and_flags: a,
        object: b,
    })
    .to_ascii_lowercase();
    if let Some(uti) = ut_type_info().id_by_ext.get(&ext) {
        return alloc_ut_type(uti);
    }
    0
}

extern "C" fn swift_ut_const_plain_text() -> usize {
    alloc_ut_type("public.plain-text")
}

fn ut_type_registry() -> &'static std::sync::Mutex<std::collections::HashMap<usize, String>> {
    static REG: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<usize, String>>> =
        std::sync::OnceLock::new();
    REG.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn alloc_ut_type(identifier: &str) -> usize {
    let md = MD_INT.metadata_ptr();
    let obj = swift_alloc_object(md, 32, 7) as usize;
    if obj != 0 {
        if let Ok(mut reg) = ut_type_registry().lock() {
            reg.insert(obj, identifier.to_string());
        }
    }
    obj
}

fn lookup_ut_identifier(self_ptr: *const usize) -> String {
    if self_ptr.is_null() || !crate::abi::is_addr_readable(self_ptr as usize, 8) {
        return String::new();
    }
    let handle = unsafe { *self_ptr };
    ut_type_registry()
        .lock()
        .ok()
        .and_then(|r| r.get(&handle).cloned())
        .unwrap_or_default()
}

extern "C" fn swift_ut_init_exported_as_inner(a: u64, b: u64) -> usize {
    let id = swift_string_to_rust(SwiftString {
        count_and_flags: a,
        object: b,
    });
    alloc_ut_type(&id)
}

extern "C" fn swift_ut_identifier_inner(self_ptr: *const usize) -> SwiftString {
    let id = lookup_ut_identifier(self_ptr);
    swift_string_from_bytes(id.as_bytes(), id.is_ascii())
}

extern "C" fn swift_ut_preferred_ext_inner(self_ptr: *const usize) -> SwiftString {
    let id = lookup_ut_identifier(self_ptr);
    if let Some(ext) = ut_type_extensions_map().get(&id) {
        return swift_string_from_bytes(ext.as_bytes(), ext.is_ascii());
    }
    SwiftString {
        count_and_flags: 0,
        object: 0,
    }
}

extern "C" fn swift_ut_const_json() -> usize {
    alloc_ut_type("public.json")
}
extern "C" fn swift_ut_const_text() -> usize {
    alloc_ut_type("public.text")
}
extern "C" fn swift_ut_const_yaml() -> usize {
    alloc_ut_type("public.yaml")
}
extern "C" fn swift_ut_const_xml() -> usize {
    alloc_ut_type("public.xml")
}
extern "C" fn swift_ut_const_rtf() -> usize {
    alloc_ut_type("public.rtf")
}
extern "C" fn swift_ut_const_plist() -> usize {
    alloc_ut_type("com.apple.property-list")
}
extern "C" fn swift_ut_const_data() -> usize {
    alloc_ut_type("public.data")
}
extern "C" fn swift_ut_const_item() -> usize {
    alloc_ut_type("public.item")
}
extern "C" fn swift_ut_const_app() -> usize {
    alloc_ut_type("com.apple.application")
}

#[cfg(target_arch = "x86_64")]
core::arch::global_asm!(
    r#"
    .globl unloved_swift_url_last_comp_thunk
    .type unloved_swift_url_last_comp_thunk, @function
unloved_swift_url_last_comp_thunk:
    test r13, r13
    je 1f
    mov rdi, [r13]
    jmp {last_comp}
1:
    xor edi, edi
    jmp {last_comp}

    .globl unloved_swift_url_del_ext_thunk
    .type unloved_swift_url_del_ext_thunk, @function
unloved_swift_url_del_ext_thunk:
    push r12
    mov r12, rax
    test r13, r13
    je 1f
    mov rdi, [r13]
    jmp 2f
1:
    xor edi, edi
2:
    call {del_ext}
    test r12, r12
    je 3f
    mov [r12], rax
3:
    pop r12
    ret

    .globl unloved_ut_init_exported_as_thunk
    .type unloved_ut_init_exported_as_thunk, @function
unloved_ut_init_exported_as_thunk:
    push r12
    mov r12, rax
    call {ut_init}
    test r12, r12
    je 1f
    mov [r12], rax
1:
    pop r12
    ret

    .globl unloved_ut_identifier_thunk
    .type unloved_ut_identifier_thunk, @function
unloved_ut_identifier_thunk:
    sub rsp, 8
    mov rdi, r13
    call {ut_id}
    add rsp, 8
    ret

    .globl unloved_ut_preferred_ext_thunk
    .type unloved_ut_preferred_ext_thunk, @function
unloved_ut_preferred_ext_thunk:
    sub rsp, 8
    mov rdi, r13
    call {ut_ext}
    add rsp, 8
    ret

    .globl unloved_ut_const_json_thunk
    unloved_ut_const_json_thunk:
    push r12
    mov r12, rax
    call {c_json}
    test r12, r12
    je 1f
    mov [r12], rax
1:  pop r12
    ret

    .globl unloved_ut_const_text_thunk
    unloved_ut_const_text_thunk:
    push r12
    mov r12, rax
    call {c_text}
    test r12, r12
    je 1f
    mov [r12], rax
1:  pop r12
    ret

    .globl unloved_ut_const_yaml_thunk
    unloved_ut_const_yaml_thunk:
    push r12
    mov r12, rax
    call {c_yaml}
    test r12, r12
    je 1f
    mov [r12], rax
1:  pop r12
    ret

    .globl unloved_ut_const_xml_thunk
    unloved_ut_const_xml_thunk:
    push r12
    mov r12, rax
    call {c_xml}
    test r12, r12
    je 1f
    mov [r12], rax
1:  pop r12
    ret

    .globl unloved_ut_const_rtf_thunk
    unloved_ut_const_rtf_thunk:
    push r12
    mov r12, rax
    call {c_rtf}
    test r12, r12
    je 1f
    mov [r12], rax
1:  pop r12
    ret

    .globl unloved_ut_const_plist_thunk
    unloved_ut_const_plist_thunk:
    push r12
    mov r12, rax
    call {c_plist}
    test r12, r12
    je 1f
    mov [r12], rax
1:  pop r12
    ret

    .globl unloved_ut_const_data_thunk
    unloved_ut_const_data_thunk:
    push r12
    mov r12, rax
    call {c_data}
    test r12, r12
    je 1f
    mov [r12], rax
1:  pop r12
    ret

    .globl unloved_ut_const_item_thunk
    unloved_ut_const_item_thunk:
    push r12
    mov r12, rax
    call {c_item}
    test r12, r12
    je 1f
    mov [r12], rax
1:  pop r12
    ret

    .globl unloved_ut_const_app_thunk
    unloved_ut_const_app_thunk:
    push r12
    mov r12, rax
    call {c_app}
    test r12, r12
    je 1f
    mov [r12], rax
1:  pop r12
    ret

    .globl unloved_ut_const_plain_text_thunk
    unloved_ut_const_plain_text_thunk:
    push r12
    mov r12, rax
    call {c_plain}
    test r12, r12
    je 1f
    mov [r12], rax
1:  pop r12
    ret

    .globl unloved_ut_conforms_thunk
    unloved_ut_conforms_thunk:
    sub rsp, 8
    mov rsi, rdi
    mov rdi, r13
    call {ut_conforms}
    add rsp, 8
    ret

    .globl unloved_ut_eq_thunk
    unloved_ut_eq_thunk:
    sub rsp, 8
    call {ut_eq}
    add rsp, 8
    ret

    .globl unloved_ut_init_id_thunk
    unloved_ut_init_id_thunk:
    push r12
    mov r12, rax
    call {ut_init_id}
    test r12, r12
    je 1f
    mov [r12], rax
1:  pop r12
    ret

    .globl unloved_ut_init_ext_thunk
    unloved_ut_init_ext_thunk:
    push r12
    mov r12, rax
    call {ut_init_ext}
    test r12, r12
    je 1f
    mov [r12], rax
1:  pop r12
    ret

    .globl unloved_url_rv_thunk
    unloved_url_rv_thunk:
    push r12
    mov r12, rax
    test r13, r13
    je 1f
    mov rdi, [r13]
    jmp 2f
1:  xor edi, edi
2:  call {url_rv}
    test r12, r12
    je 3f
    mov [r12], rax
3:  pop r12
    xor r12d, r12d
    ret

    .globl unloved_url_rv_is_dir_thunk
    unloved_url_rv_is_dir_thunk:
    sub rsp, 8
    mov rdi, r13
    call {url_rv_dir}
    add rsp, 8
    ret

    .globl unloved_url_rv_content_type_thunk
    unloved_url_rv_content_type_thunk:
    push r12
    mov r12, rax
    mov rdi, r13
    call {url_rv_ct}
    test r12, r12
    je 1f
    mov [r12], rax
1:  pop r12
    ret

    .globl unloved_swift_url_std_file_thunk
    .type unloved_swift_url_std_file_thunk, @function
unloved_swift_url_std_file_thunk:
    push r12
    mov r12, rax
    test r13, r13
    je 1f
    mov rdi, [r13]
    jmp 2f
1:
    xor edi, edi
2:
    call {std_file}
    test r12, r12
    je 3f
    mov [r12], rax
3:
    pop r12
    ret

    .globl unloved_swift_url_path_comps_thunk
    .type unloved_swift_url_path_comps_thunk, @function
unloved_swift_url_path_comps_thunk:
    test r13, r13
    je 1f
    mov rdi, [r13]
    jmp {path_comps}
1:
    xor edi, edi
    jmp {path_comps}
    "#,
    last_comp = sym swift_url_last_path_component,
    del_ext = sym swift_url_deleting_path_ext,
    std_file = sym swift_url_standardized_file_url,
    path_comps = sym swift_url_path_components,
    ut_init = sym swift_ut_init_exported_as_inner,
    ut_id = sym swift_ut_identifier_inner,
    ut_ext = sym swift_ut_preferred_ext_inner,
    c_json = sym swift_ut_const_json,
    c_text = sym swift_ut_const_text,
    c_yaml = sym swift_ut_const_yaml,
    c_xml = sym swift_ut_const_xml,
    c_rtf = sym swift_ut_const_rtf,
    c_plist = sym swift_ut_const_plist,
    c_data = sym swift_ut_const_data,
    c_item = sym swift_ut_const_item,
    c_app = sym swift_ut_const_app,
    c_plain = sym swift_ut_const_plain_text,
    ut_conforms = sym swift_ut_conforms_inner,
    ut_eq = sym swift_ut_eq_inner,
    ut_init_id = sym swift_ut_init_identifier_inner,
    ut_init_ext = sym swift_ut_init_ext_inner,
    url_rv = sym swift_url_resource_values_inner,
    url_rv_dir = sym swift_url_rv_is_directory_inner,
    url_rv_ct = sym swift_url_rv_content_type_inner,
);

#[cfg(target_arch = "x86_64")]
extern "C" {
    fn unloved_swift_url_last_comp_thunk();
    fn unloved_swift_url_del_ext_thunk();
    fn unloved_ut_init_exported_as_thunk();
    fn unloved_ut_identifier_thunk();
    fn unloved_ut_preferred_ext_thunk();
    fn unloved_ut_const_json_thunk();
    fn unloved_ut_const_text_thunk();
    fn unloved_ut_const_yaml_thunk();
    fn unloved_ut_const_xml_thunk();
    fn unloved_ut_const_rtf_thunk();
    fn unloved_ut_const_plist_thunk();
    fn unloved_ut_const_data_thunk();
    fn unloved_ut_const_item_thunk();
    fn unloved_ut_const_app_thunk();
    fn unloved_ut_const_plain_text_thunk();
    fn unloved_ut_conforms_thunk();
    fn unloved_ut_eq_thunk();
    fn unloved_ut_init_id_thunk();
    fn unloved_ut_init_ext_thunk();
    fn unloved_url_rv_thunk();
    fn unloved_url_rv_is_dir_thunk();
    fn unloved_url_rv_content_type_thunk();
    fn unloved_swift_url_std_file_thunk();
    fn unloved_swift_url_path_comps_thunk();
}

#[cfg(target_arch = "x86_64")]
core::arch::global_asm!(
    r#"
    .globl unloved_swift_url_path_thunk
    .type unloved_swift_url_path_thunk, @function
unloved_swift_url_path_thunk:
    test r13, r13
    je 1f
    mov rdi, [r13]
    jmp {inner}
1:
    xor edi, edi
    jmp {inner}
    "#,
    inner = sym swift_url_path,
);

#[cfg(target_arch = "x86_64")]
extern "C" {
    fn unloved_swift_url_path_thunk();
}

extern "C" fn swift_url_is_file_url(_url: Id) -> bool {
    true
}

extern "C" fn swift_url_appending_component(comp_a: u64, comp_b: u64, url: Id) -> Id {
    let base = if !url.is_null() {
        let cf = unloved_corefoundation::cf_url_copy_file_system_path(url.cast_const().cast(), 0);
        let out = if !cf.is_null() {
            let s = cfstring_to_rust(cf).unwrap_or_default();
            unloved_corefoundation::cf_release(cf.cast());
            s
        } else {
            cfstring_to_rust(url.cast()).unwrap_or_default()
        };
        out
    } else {
        String::new()
    };
    let comp = swift_string_to_rust(SwiftString {
        count_and_flags: comp_a,
        object: comp_b,
    });
    let joined = if base.is_empty() {
        comp.clone()
    } else if comp.is_empty() {
        base.clone()
    } else if base.ends_with('/') {
        format!("{base}{comp}")
    } else {
        format!("{base}/{comp}")
    };
    if std::env::var_os("UNLOVED_TRACE_STRINGS").is_some() {
        eprintln!("[URL_APPEND_COMP] base='{base}' comp='{comp}' joined='{joined}'");
    }
    let out = swift_string_from_bytes(joined.as_bytes(), joined.is_ascii());
    let res = crate::overlays::swift_url_file_url_with_path(out.count_and_flags, out.object);
    if std::env::var_os("UNLOVED_TRACE_STRINGS").is_some() {
        eprintln!("[URL_APPEND_COMP] -> {res:p}");
    }
    res
}

#[cfg(target_arch = "x86_64")]
core::arch::global_asm!(
    r#"
    .globl unloved_swift_url_from_objc_thunk
    .type unloved_swift_url_from_objc_thunk, @function
unloved_swift_url_from_objc_thunk:
    test rax, rax
    je 1f
    mov [rax], rdi
1:
    mov rax, rdi
    ret

    .globl unloved_swift_url_append_component_thunk
    .type unloved_swift_url_append_component_thunk, @function
unloved_swift_url_append_component_thunk:
    push r12
    mov r12, rax
    test r13, r13
    je 1f
    mov rdx, [r13]
1:
    call {inner}
    test r12, r12
    je 2f
    mov [r12], rax
2:
    pop r12
    ret
    "#,
    inner = sym swift_url_appending_component,
);

#[cfg(target_arch = "x86_64")]
extern "C" {
    fn unloved_swift_url_from_objc_thunk();
    fn unloved_swift_url_append_component_thunk();
}

extern "C" fn swift_url_appending_path(comp_a: u64, comp_b: u64, _is_dir: bool, url: Id) -> Id {
    let base = if !url.is_null() {
        let cf = unloved_corefoundation::cf_url_copy_file_system_path(url.cast_const().cast(), 0);
        if !cf.is_null() {
            let s = cfstring_to_rust(cf).unwrap_or_default();
            unloved_corefoundation::cf_release(cf.cast());
            s
        } else {
            cfstring_to_rust(url.cast()).unwrap_or_default()
        }
    } else {
        String::new()
    };
    let comp = swift_string_to_rust(SwiftString {
        count_and_flags: comp_a,
        object: comp_b,
    });
    let joined = if base.is_empty() {
        comp
    } else if base.ends_with('/') {
        format!("{base}{comp}")
    } else {
        format!("{base}/{comp}")
    };
    let out = swift_string_from_bytes(joined.as_bytes(), joined.is_ascii());
    crate::overlays::swift_url_file_url_with_path(out.count_and_flags, out.object)
}

extern "C" fn swift_uuid_string(_uuid: *const c_void) -> SwiftString {
    swift_string_from_bytes(b"00000000-0000-0000-0000-000000000000", true)
}

#[cfg(target_arch = "x86_64")]
core::arch::global_asm!(
    r#"
    .globl unloved_swift_int_description_thunk
    .type unloved_swift_int_description_thunk, @function
unloved_swift_int_description_thunk:
    sub rsp, 8
    mov rdi, r13
    call {inner}
    add rsp, 8
    ret

    .globl unloved_swift_csc_description_thunk
    .type unloved_swift_csc_description_thunk, @function
unloved_swift_csc_description_thunk:
    sub rsp, 8
    mov rsi, rdi
    mov rdi, r13
    call {csc_inner}
    add rsp, 8
    ret
    "#,
    inner = sym swift_int_description_inner,
    csc_inner = sym swift_csc_description_inner,
);

#[cfg(target_arch = "x86_64")]
extern "C" {
    fn unloved_swift_int_description_thunk();
    fn unloved_swift_csc_description_thunk();
}

extern "C" fn swift_int_description_inner(val_ptr: *const isize) -> SwiftString {
    let v = if !val_ptr.is_null() && crate::abi::is_addr_readable(val_ptr as usize, 8) {
        unsafe { *val_ptr }
    } else {
        0
    };
    let s = v.to_string();
    swift_string_from_bytes(s.as_bytes(), true)
}

extern "C" fn swift_csc_description_inner(
    val_ptr: *const c_void,
    type_md: *const c_void,
) -> SwiftString {
    let readable_8 = !val_ptr.is_null() && crate::abi::is_addr_readable(val_ptr as usize, 8);
    let readable_1 = !val_ptr.is_null() && crate::abi::is_addr_readable(val_ptr as usize, 1);
    let s = if type_md == MD_INT.metadata_ptr() || type_md == MD_INT64.metadata_ptr() {
        let v = if readable_8 {
            unsafe { *val_ptr.cast::<i64>() }
        } else {
            0
        };
        v.to_string()
    } else if type_md == MD_UINT.metadata_ptr() || type_md == MD_UINT64.metadata_ptr() {
        let v = if readable_8 {
            unsafe { *val_ptr.cast::<u64>() }
        } else {
            0
        };
        v.to_string()
    } else if type_md == MD_INT32.metadata_ptr() {
        let v = if !val_ptr.is_null() && crate::abi::is_addr_readable(val_ptr as usize, 4) {
            unsafe { *val_ptr.cast::<i32>() }
        } else {
            0
        };
        v.to_string()
    } else if type_md == MD_UINT32.metadata_ptr() {
        let v = if !val_ptr.is_null() && crate::abi::is_addr_readable(val_ptr as usize, 4) {
            unsafe { *val_ptr.cast::<u32>() }
        } else {
            0
        };
        v.to_string()
    } else if type_md == MD_INT16.metadata_ptr() {
        let v = if !val_ptr.is_null() && crate::abi::is_addr_readable(val_ptr as usize, 2) {
            unsafe { *val_ptr.cast::<i16>() }
        } else {
            0
        };
        v.to_string()
    } else if type_md == MD_UINT16.metadata_ptr() {
        let v = if !val_ptr.is_null() && crate::abi::is_addr_readable(val_ptr as usize, 2) {
            unsafe { *val_ptr.cast::<u16>() }
        } else {
            0
        };
        v.to_string()
    } else if type_md == MD_INT8.metadata_ptr() {
        let v = if readable_1 {
            unsafe { *val_ptr.cast::<i8>() }
        } else {
            0
        };
        v.to_string()
    } else if type_md == MD_UINT8.metadata_ptr() {
        let v = if readable_1 {
            unsafe { *val_ptr.cast::<u8>() }
        } else {
            0
        };
        v.to_string()
    } else if type_md == MD_BOOL.metadata_ptr() {
        let v = if readable_1 {
            unsafe { *val_ptr.cast::<u8>() != 0 }
        } else {
            false
        };
        if v {
            "true".to_string()
        } else {
            "false".to_string()
        }
    } else if type_md == MD_DOUBLE.metadata_ptr() {
        let v = if readable_8 {
            unsafe { *val_ptr.cast::<f64>() }
        } else {
            0.0
        };
        format!("{v}")
    } else if type_md == MD_STRING.metadata_ptr() {
        if !val_ptr.is_null() && crate::abi::is_addr_readable(val_ptr as usize, 16) {
            swift_string_to_rust(unsafe { *val_ptr.cast::<SwiftString>() })
        } else {
            String::new()
        }
    } else {
        tracing::warn!(
            "CustomStringConvertible.description fallback for unknown type_md={type_md:p}"
        );
        "0".to_string()
    };
    swift_string_from_bytes(s.as_bytes(), true)
}

extern "C" fn swift_nw_path_status(_path: *const c_void) -> u8 {
    // NWPath.Status.satisfied = 1
    1
}

extern "C" fn swift_dispatch_queue_init() -> *mut c_void {
    swift_alloc_object(MD_INT.metadata_ptr(), 48, 7)
}

/// Swift `Array._allocateBufferUninitialized(minimumCapacity:)` and
/// `ContiguousArray._allocateBufferUninitialized(minimumCapacity:)`.
///
/// Exact x86_64 SwiftCC ABI: `rdi = minimumCapacity`, `rsi = element_metadata`.
/// Returns a `_ContiguousArrayStorage<Element>*` with header size
/// `(32 + align_mask) & !align_mask` and payload `cap * stride`.
pub extern "C" fn swift_array_allocate_buffer_uninitialized(
    min_cap: isize,
    elem_md: *const c_void,
) -> *mut c_void {
    let cap = min_cap.max(0) as usize;
    let (stride, align_mask) = unsafe { crate::abi::metadata_vwt(elem_md) }.map_or((8, 7), |vwt| {
        (vwt.stride.max(1), (vwt.flags & 0xff) as usize)
    });
    let header_size = (32 + align_mask) & !align_mask;
    let total_size = header_size.saturating_add(cap.saturating_mul(stride));
    let storage = swift_alloc_object(
        crate::overlays::MD_ARRAY.metadata_ptr(),
        total_size.max(32),
        align_mask.max(7),
    );
    if !storage.is_null() {
        unsafe {
            let words = storage.cast::<usize>();
            *words.add(2) = 0;
            *words.add(3) = cap << 1;
        }
    }
    storage
}

extern "C" fn swift_array_cond_bridge_from_objc(
    ns_array: Id,
    out: *mut *mut c_void,
    elem_md: *const c_void,
) -> bool {
    let bridged = swift_array_bridge_from_objc(ns_array, elem_md);
    if !out.is_null() {
        unsafe { *out = bridged };
    }
    !bridged.is_null()
}

extern "C" fn swift_nw_path_monitor_init() -> *mut c_void {
    swift_alloc_object(MD_INT.metadata_ptr(), 48, 7)
}

extern "C" fn swift_task_create(
    _flags: usize,
    _parent: *mut c_void,
    _future_result_type: *const c_void,
    _entry_point: *const c_void,
    _ctx: *mut c_void,
) -> *mut c_void {
    swift_alloc_object(MD_INT.metadata_ptr(), 64, 15)
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SwiftDataPair {
    word0: u64,
    word1: u64,
}

extern "C" fn swift_data_bridge_from_objc(ns_data: Id) -> SwiftDataPair {
    if !ns_data.is_null() {
        let _ = unloved_objc::objc_retain(ns_data);
    }
    SwiftDataPair {
        word0: ns_data as u64,
        word1: 0,
    }
}

pub(crate) fn swift_data_to_objc_raw(d0: u64, d1: u64) -> Id {
    swift_data_bridge_to_objc(SwiftDataPair {
        word0: d0,
        word1: d1,
    })
}

extern "C" fn swift_data_bridge_to_objc(data: SwiftDataPair) -> Id {
    if data.word0 == 0 {
        return ptr::null_mut();
    }
    let ptr_addr = data.word0 as usize;
    if (0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&ptr_addr) && (ptr_addr & 7) == 0 {
        return unloved_objc::objc_retain(data.word0 as Id);
    }
    ptr::null_mut()
}

extern "C" fn swift_data_storage_bytes(storage: Id) -> *const u8 {
    if storage.is_null() {
        return ptr::null();
    }
    unloved_corefoundation::cf_data_get_byte_ptr(storage.cast())
}

extern "C" fn swift_data_storage_length(storage: Id) -> isize {
    if storage.is_null() {
        return 0;
    }
    unloved_corefoundation::cf_data_get_length(storage.cast())
}

extern "C" fn swift_data_storage_offset(_storage: Id) -> isize {
    0
}

extern "C" fn swift_array_bridge_from_objc(ns_array: Id, elem_md: *const c_void) -> *mut c_void {
    if ns_array.is_null() {
        return (&raw const crate::overlays::SWIFT_EMPTY_ARRAY_STORAGE) as *mut c_void;
    }
    let items: Vec<usize> = match unsafe { unloved_corefoundation::cf_payload_ref(ns_array.cast()) }
    {
        Some(unloved_corefoundation::CfPayload::Array(v)) => v.clone(),
        _ => return (&raw const crate::overlays::SWIFT_EMPTY_ARRAY_STORAGE) as *mut c_void,
    };
    if items.is_empty() {
        return (&raw const crate::overlays::SWIFT_EMPTY_ARRAY_STORAGE) as *mut c_void;
    }
    if elem_md == crate::overlays::MD_STRING.metadata_ptr() {
        let storage = swift_alloc_object(
            crate::overlays::MD_ARRAY.metadata_ptr(),
            32 + items.len() * 16,
            7,
        );
        if storage.is_null() {
            return (&raw const crate::overlays::SWIFT_EMPTY_ARRAY_STORAGE) as *mut c_void;
        }
        unsafe {
            let words = storage.cast::<usize>();
            *words.add(2) = items.len();
            *words.add(3) = items.len() << 1;
            let elems = words.add(4).cast::<SwiftString>();
            for (i, elem) in items.into_iter().enumerate() {
                let s = unloved_corefoundation::cfstring_to_rust(elem as *const c_void)
                    .unwrap_or_default();
                let ss = crate::overlays::swift_string_from_bytes(s.as_bytes(), s.is_ascii());
                ptr::write_unaligned(elems.add(i), ss);
            }
        }
        return storage;
    }
    let elem_kind = if (elem_md as usize) >= 0x0000_0001_0000_0000
        && (elem_md as usize) < 0x0000_8000_0000_0000
        && (elem_md as usize & 7) == 0
    {
        unsafe { *elem_md.cast::<usize>() }
    } else {
        0
    };
    if elem_kind == crate::abi::METADATA_KIND_EXISTENTIAL {
        let storage = swift_alloc_object(
            crate::overlays::MD_ARRAY.metadata_ptr(),
            32 + items.len() * 32,
            7,
        );
        if storage.is_null() {
            return (&raw const crate::overlays::SWIFT_EMPTY_ARRAY_STORAGE) as *mut c_void;
        }
        unsafe {
            let words = storage.cast::<usize>();
            *words.add(2) = items.len();
            *words.add(3) = items.len() << 1;
            for (i, elem) in items.into_iter().enumerate() {
                let slot = words.add(4 + i * 4);
                let is_ptr = (0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&elem)
                    && (elem & 7) == 0;
                let md = if is_ptr {
                    let _ = unloved_objc::objc_retain(elem as Id);
                    crate::abi::ensure_safe_objc_any_metadata(
                        unloved_objc::object_get_class(elem as Id).cast(),
                    )
                } else {
                    0
                };
                *slot = elem;
                *slot.add(1) = 0;
                *slot.add(2) = 0;
                *slot.add(3) = md;
            }
        }
        return storage;
    }
    // Object / class array (`[NSScreen]`, `[NSWindow]`, etc.): 8-byte element slots.
    let storage = swift_alloc_object(
        crate::overlays::MD_ARRAY.metadata_ptr(),
        32 + items.len() * 8,
        7,
    );
    if storage.is_null() {
        return (&raw const crate::overlays::SWIFT_EMPTY_ARRAY_STORAGE) as *mut c_void;
    }
    unsafe {
        let words = storage.cast::<usize>();
        *words.add(2) = items.len();
        *words.add(3) = items.len() << 1;
        for (i, elem) in items.into_iter().enumerate() {
            if (0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&elem) && (elem & 7) == 0 {
                let _ = unloved_objc::objc_retain(elem as Id);
            }
            *words.add(4 + i) = elem;
        }
    }
    storage
}

pub extern "C" fn swift_array_bridge_to_objc(storage: *const c_void) -> Id {
    if storage.is_null()
        || storage == (&raw const crate::overlays::SWIFT_EMPTY_ARRAY_STORAGE).cast()
    {
        return unsafe {
            unloved_corefoundation::cf_array_create(ptr::null(), ptr::null(), 0, ptr::null())
        }
        .cast_mut()
        .cast();
    }
    if unsafe { unloved_corefoundation::cf_payload_ref(storage) }.is_some() {
        return unloved_objc::objc_retain(storage.cast_mut().cast());
    }
    let addr = storage as usize;
    if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&addr) || (addr & 7) != 0 {
        return unsafe {
            unloved_corefoundation::cf_array_create(ptr::null(), ptr::null(), 0, ptr::null())
        }
        .cast_mut()
        .cast();
    }
    let words = storage.cast::<usize>();
    let count = unsafe { *words.add(2) };
    if count == 0 || count > 100_000 {
        return unsafe {
            unloved_corefoundation::cf_array_create(ptr::null(), ptr::null(), 0, ptr::null())
        }
        .cast_mut()
        .cast();
    }
    // Heuristic for Swift `_ContiguousArrayStorage<Any?>` (32-byte existential slots),
    // `_ContiguousArrayStorage<String>` (16-byte `_StringObject` slots), or
    // `_ContiguousArrayStorage<AnyObject/Id>` (8-byte object slots).
    let w4 = unsafe { *words.add(4) };
    let w5 = unsafe { *words.add(5) };
    let slot0_md = unsafe { *words.add(7) };
    let looks_like_small_str = ((w5 >> 56) & 0x20) != 0;
    let looks_like_large_str = (w4 & 0x8000_0000_0000_0000) != 0
        && (w4 & 0x0000_FFFF_FFFF_FFFF) > 0
        && (w4 & 0x0000_FFFF_FFFF_FFFF) <= 16 * 1024 * 1024
        && {
            let p = w5 & 0x00FF_FFFF_FFFF_FFFF;
            (0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&p)
        };
    let is_string_array = looks_like_small_str || looks_like_large_str;
    let is_existential_array = !is_string_array
        && (0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&slot0_md)
        && (slot0_md & 7) == 0;
    let mut items: Vec<*const c_void> = Vec::with_capacity(count);
    for i in 0..count {
        if is_string_array {
            let ss = unsafe { ptr::read_unaligned(words.add(4 + i * 2).cast::<SwiftString>()) };
            let text = swift_string_to_rust(ss);
            items.push(cfstring_from_str(&text).cast());
        } else if is_existential_array {
            let elem_ptr = unsafe { words.add(4 + i * 4) };
            let md = unsafe { *elem_ptr.add(3) };
            let bridged = if md == 0 {
                unloved_corefoundation::cf_null_singleton() as *const c_void
            } else {
                crate::stdlib_extra::swift_bridge_anything_to_objc(
                    elem_ptr.cast(),
                    md as *const c_void,
                )
                .cast()
            };
            items.push(if bridged.is_null() {
                unloved_corefoundation::cf_null_singleton() as *const c_void
            } else {
                bridged
            });
        } else {
            let val = unsafe { *words.add(4 + i) };
            let is_ptr = unloved_corefoundation::is_cf_object(val as *const c_void)
                || ((0x0000_4000_0000_0000..0x0000_8000_0000_0000).contains(&val)
                    && (val & 7) == 0);
            if is_ptr {
                items.push(val as *const c_void);
            } else {
                let n = val as i64;
                let num = unsafe {
                    unloved_corefoundation::cf_number_create(ptr::null(), 4, (&raw const n).cast())
                };
                items.push(num.cast());
            }
        }
    }
    unsafe {
        unloved_corefoundation::cf_array_create(
            ptr::null(),
            items.as_ptr(),
            items.len() as isize,
            ptr::null(),
        )
    }
    .cast_mut()
    .cast()
}

extern "C" fn swift_nsdictionary_init_literal(storage: *const c_void) -> Id {
    let out = unloved_corefoundation::cf_dictionary_create_mutable(
        ptr::null(),
        0,
        ptr::null(),
        ptr::null(),
    );
    if storage.is_null() {
        return out.cast();
    }
    let addr = storage as usize;
    if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&addr) || (addr & 7) != 0 {
        return out.cast();
    }
    let words = storage.cast::<usize>();
    let count = unsafe { *words.add(2) };
    if count == 0 || count > 4096 {
        return out.cast();
    }
    // `_ContiguousArrayStorage<(Any, Any)>`: header 32B, each element is two
    // 32-byte ExistentialContainers (64B stride).
    for i in 0..count {
        let pair_ptr = unsafe { words.add(4 + i * 8) };
        let key_md = unsafe { *pair_ptr.add(3) };
        let val_md = unsafe { *pair_ptr.add(7) };
        let key_obj = if key_md == 0 {
            ptr::null_mut()
        } else {
            crate::stdlib_extra::swift_bridge_anything_to_objc(
                pair_ptr.cast(),
                key_md as *const c_void,
            )
        };
        let val_obj = if val_md == 0 {
            unloved_corefoundation::cf_null_singleton() as Id
        } else {
            let v = crate::stdlib_extra::swift_bridge_anything_to_objc(
                unsafe { pair_ptr.add(4) }.cast(),
                val_md as *const c_void,
            );
            if v.is_null() {
                unloved_corefoundation::cf_null_singleton() as Id
            } else {
                v
            }
        };
        if !key_obj.is_null() {
            unloved_corefoundation::cf_dictionary_set_value(out, key_obj.cast(), val_obj.cast());
        }
    }
    out.cast()
}

extern "C" fn swift_nsarray_init_literal(storage: *const c_void) -> Id {
    if storage.is_null() {
        return unsafe {
            unloved_corefoundation::cf_array_create(ptr::null(), ptr::null(), 0, ptr::null())
        }
        .cast_mut()
        .cast();
    }
    let addr = storage as usize;
    if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&addr) || (addr & 7) != 0 {
        return unsafe {
            unloved_corefoundation::cf_array_create(ptr::null(), ptr::null(), 0, ptr::null())
        }
        .cast_mut()
        .cast();
    }
    let words = storage.cast::<usize>();
    let count = unsafe { *words.add(2) };
    if count == 0 || count > 4096 {
        return unsafe {
            unloved_corefoundation::cf_array_create(ptr::null(), ptr::null(), 0, ptr::null())
        }
        .cast_mut()
        .cast();
    }
    let mut items: Vec<*const c_void> = Vec::with_capacity(count);
    for i in 0..count {
        let elem_ptr = unsafe { words.add(4 + i * 4) };
        let md = unsafe { *elem_ptr.add(3) };
        let obj = if md == 0 {
            unloved_corefoundation::cf_null_singleton() as *const c_void
        } else {
            let v = crate::stdlib_extra::swift_bridge_anything_to_objc(
                elem_ptr.cast(),
                md as *const c_void,
            );
            if v.is_null() {
                unloved_corefoundation::cf_null_singleton() as *const c_void
            } else {
                v.cast()
            }
        };
        items.push(obj);
    }
    unsafe {
        unloved_corefoundation::cf_array_create(
            ptr::null(),
            items.as_ptr(),
            items.len() as isize,
            ptr::null(),
        )
    }
    .cast_mut()
    .cast()
}

extern "C" fn swift_nsnumber_bool_literal(value: bool) -> Id {
    unloved_corefoundation::bool_singleton(value)
        .cast_mut()
        .cast()
}

extern "C" fn swift_cgfloat_init_truncating(num: Id) -> f64 {
    let addr = num as usize;
    if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&addr) || (addr & 7) != 0 {
        return 0.0;
    }
    match unsafe { unloved_corefoundation::cf_payload_ref(num.cast()) } {
        Some(unloved_corefoundation::CfPayload::NumberF64(v)) => *v,
        Some(unloved_corefoundation::CfPayload::NumberI64(v)) => *v as f64,
        Some(unloved_corefoundation::CfPayload::Boolean(b)) if *b => 1.0,
        _ => 0.0,
    }
}

extern "C" fn swift_store_new_obj() -> *mut c_void {
    swift_alloc_object(MD_INT.metadata_ptr(), 48, 7)
}

extern "C" fn swift_fatal_set_hashable(md: *const c_void) -> ! {
    tracing::error!("Swift collection key/element violates Hashable requirements: {md:?}");
    std::process::abort();
}

pub(crate) fn alloc_set_storage(min_cap: usize, element_md: *const c_void) -> *mut c_void {
    let min_cap = min_cap.min(1 << 20);
    let mut scale: u8 = 1;
    while scale < 24 && (1usize << scale) < min_cap.saturating_mul(2).max(4) {
        scale += 1;
    }
    let bucket_count = 1usize << scale;
    let elem_md_addr = element_md as usize;
    let elem_stride = if (0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&elem_md_addr)
        && (elem_md_addr & 7) == 0
    {
        let vwt_ptr = unsafe { *element_md.cast::<usize>().offset(-1) };
        if (0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&vwt_ptr)
            && (vwt_ptr & 7) == 0
            && crate::abi::is_addr_readable(vwt_ptr, 10 * std::mem::size_of::<usize>())
        {
            let stride = unsafe { *(vwt_ptr as *const usize).add(9) }; // ValueWitnessTable::stride
            stride.clamp(8, 64)
        } else {
            16
        }
    } else {
        16
    };
    let bitset_words = bucket_count.div_ceil(64);
    let header_bytes =
        match 0x38usize.checked_add(bitset_words.checked_mul(8).unwrap_or(usize::MAX)) {
            Some(v) => v,
            None => return (&raw const crate::overlays::SWIFT_EMPTY_SET_SINGLETON) as *mut c_void,
        };
    let elems_offset = (header_bytes + 15) & !15;
    let total_bytes = match elems_offset
        .checked_add(bucket_count.checked_mul(elem_stride).unwrap_or(usize::MAX))
    {
        Some(v) if v <= (1 << 30) => v,
        _ => return (&raw const crate::overlays::SWIFT_EMPTY_SET_SINGLETON) as *mut c_void,
    };
    let storage = swift_alloc_object(crate::overlays::MD_SET.metadata_ptr(), total_bytes, 7);
    if storage.is_null() {
        return (&raw const crate::overlays::SWIFT_EMPTY_SET_SINGLETON) as *mut c_void;
    }
    let base = storage.cast::<u8>();
    unsafe {
        ptr::write_bytes(base.add(0x10), 0, total_bytes - 0x10);
        let words = base.cast::<usize>();
        *words.add(2) = 0; // +0x10: count
        *words.add(3) = (bucket_count * 3) / 4; // +0x18: load capacity
        *base.add(0x20) = scale; // +0x20: scale
        *words.add(5) = 0; // +0x28: seed
        *words.add(6) = base.add(elems_offset) as usize; // +0x30: rawElements
    }
    storage
}

extern "C" fn swift_set_init_min_capacity(
    min_cap: usize,
    element_md: *const c_void,
    _hashable_wt: *const c_void,
) -> *mut c_void {
    alloc_set_storage(min_cap, element_md)
}

extern "C" fn swift_set_storage_resize_impl(
    original: *const c_void,
    capacity: usize,
    _move_elems: bool,
    element_md: *const c_void,
) -> *mut c_void {
    let orig_cap = if !original.is_null() {
        unsafe { *original.cast::<usize>().add(3) }
    } else {
        0
    };
    let target = capacity.max(orig_cap.saturating_mul(2)).max(4);
    alloc_set_storage(target, element_md)
}

/// Swift `swiftcc` passes static generic metatype (`Element` metadata) in `r13`.
#[unsafe(naked)]
extern "C" fn swift_set_storage_resize() {
    std::arch::naked_asm!(
        "mov rcx, r13",
        "jmp {impl_fn}",
        impl_fn = sym swift_set_storage_resize_impl,
    );
}

extern "C" fn swift_set_storage_copy_impl(
    original: *const c_void,
    element_md: *const c_void,
) -> *mut c_void {
    let orig_cap = if !original.is_null() {
        unsafe { *original.cast::<usize>().add(3) }
    } else {
        0
    };
    alloc_set_storage(orig_cap.max(4), element_md)
}

/// Swift `swiftcc` passes static generic metatype (`Element` metadata) in `r13`.
#[unsafe(naked)]
extern "C" fn swift_set_storage_copy() {
    std::arch::naked_asm!(
        "mov rsi, r13",
        "jmp {impl_fn}",
        impl_fn = sym swift_set_storage_copy_impl,
    );
}

pub(crate) fn alloc_dict_storage(min_cap: usize) -> *mut c_void {
    let min_cap = min_cap.min(1 << 20);
    let mut scale: u8 = 1;
    while scale < 24 && (1usize << scale) < min_cap.saturating_mul(2).max(4) {
        scale += 1;
    }
    let bucket_count = 1usize << scale;
    let bitset_words = bucket_count.div_ceil(64);
    let header_bytes = match 0x40usize
        .checked_add(bitset_words.checked_mul(8).unwrap_or(usize::MAX))
    {
        Some(v) => v,
        None => {
            return (&raw const crate::overlays::SWIFT_EMPTY_DICTIONARY_SINGLETON) as *mut c_void
        }
    };
    let keys_offset = (header_bytes + 15) & !15;
    // Reserve 40 bytes per key slot so `[AnyHashable: Any]` (40-byte keys)
    // never overlaps `rawValues` even when allocated without key metadata.
    let vals_offset = match keys_offset
        .checked_add(bucket_count.checked_mul(40).unwrap_or(usize::MAX))
    {
        Some(v) => v,
        None => {
            return (&raw const crate::overlays::SWIFT_EMPTY_DICTIONARY_SINGLETON) as *mut c_void
        }
    };
    let total_bytes = match vals_offset
        .checked_add(bucket_count.checked_mul(32).unwrap_or(usize::MAX))
    {
        Some(v) if v <= (1 << 30) => v,
        _ => return (&raw const crate::overlays::SWIFT_EMPTY_DICTIONARY_SINGLETON) as *mut c_void,
    };
    let storage = swift_alloc_object(
        crate::overlays::MD_DICTIONARY.metadata_ptr(),
        total_bytes,
        7,
    );
    if storage.is_null() {
        return (&raw const crate::overlays::SWIFT_EMPTY_DICTIONARY_SINGLETON) as *mut c_void;
    }
    let base = storage.cast::<u8>();
    unsafe {
        ptr::write_bytes(base.add(0x10), 0, total_bytes - 0x10);
        let words = base.cast::<usize>();
        *words.add(2) = 0; // +0x10: count
        *words.add(3) = (bucket_count * 3) / 4; // +0x18: load capacity
        *base.add(0x20) = scale; // +0x20: scale
        *words.add(5) = 0; // +0x28: seed
        *words.add(6) = base.add(keys_offset) as usize; // +0x30: rawKeys
        *words.add(7) = base.add(vals_offset) as usize; // +0x38: rawValues
    }
    storage
}

extern "C" fn swift_dict_storage_resize(
    original: *const c_void,
    capacity: usize,
    _move_elems: bool,
) -> *mut c_void {
    let orig_cap = if !original.is_null() {
        unsafe { *original.cast::<usize>().add(3) }
    } else {
        0
    };
    alloc_dict_storage(capacity.max(orig_cap.saturating_mul(2)).max(4))
}

extern "C" fn swift_dict_storage_copy(original: *const c_void) -> *mut c_void {
    let orig_cap = if !original.is_null() {
        unsafe { *original.cast::<usize>().add(3) }
    } else {
        0
    };
    alloc_dict_storage(orig_cap.max(4))
}

extern "C" fn swift_nslog(a: u64, b: u64, _args: *const c_void) {
    let msg = swift_string_to_rust(SwiftString {
        count_and_flags: a,
        object: b,
    });
    tracing::info!("[NSLog] {msg}");
}

core::arch::global_asm!(
    ".global unloved_swift_throw_unsupported",
    "unloved_swift_throw_unsupported:",
    "  sub rsp, 8",
    "  call unloved_swift_make_unsupported_error",
    "  mov r12, rax",
    "  xor eax, eax",
    "  xor edx, edx",
    "  add rsp, 8",
    "  ret",
);

extern "C" {
    fn unloved_swift_throw_unsupported();
}

#[no_mangle]
pub(crate) extern "C" fn unloved_swift_make_unsupported_error() -> *mut c_void {
    let md = crate::resolve_swift_symbol("_$sSiN").unwrap_or(0) as *const c_void;
    swift_alloc_object(md, 32, 7)
}

#[must_use]
pub fn resolve_network_and_ui_symbol(normalized: &str) -> Option<usize> {
    let _ = (objc_get_class, VWT_BI64.size);

    let addr: usize = match normalized {
        // Core Swift runtime & ABI helpers
        "$ss5ErrorWS" => (&raw const ERROR_WITNESS_TABLE) as usize,
        "swift_allocError" => swift_alloc_error as *const () as usize,
        "swift_arrayDestroy" => swift_array_destroy as *const () as usize,
        "swift_arrayInitWithTakeBackToFront" | "swift_arrayInitWithTakeFrontToBack" => {
            swift_array_init_take as *const () as usize
        }
        "swift_coroFrameAlloc" => swift_coro_frame_alloc as *const () as usize,
        "swift_dynamicCastClassUnconditional" => {
            crate::abi::swift_dynamic_cast_objc_class_unconditional as *const () as usize
        }
        "swift_getDynamicType" => swift_get_dynamic_type as *const () as usize,
        "swift_getEnumCaseMultiPayload" => stub_zero as *const () as usize,
        "swift_getFunctionReplacement" | "swift_getOrigOfReplaceable" => {
            stub_zero as *const () as usize
        }
        "swift_getOpaqueTypeConformance" => intern_witness_table(normalized),
        "swift_getTupleTypeMetadata2" => swift_get_tuple_type_metadata2 as *const () as usize,
        "swift_isUniquelyReferenced_nonNull_native" => {
            crate::stdlib_extra::swift_is_uniquely_referenced_non_objc_non_null_bridge as *const ()
                as usize
        }
        "swift_makeBoxUnique" => swift_make_box_unique as *const () as usize,
        "swift_stdlib_isStackAllocationSafe" => {
            swift_stdlib_is_stack_allocation_safe as *const () as usize
        }
        "swift_unexpectedError" => swift_unexpected_error as *const () as usize,
        "swift_willThrowTypedImpl" => stub_void as *const () as usize,
        "swift_task_create" => swift_task_create as *const () as usize,

        // Remaining libswiftCore.dylib stdlib symbols
        "$ss11CommandLineO4argcs5Int32VvgZ" => swift_command_line_argc as *const () as usize,
        "$ss11CommandLineO10unsafeArgvSpySpys4Int8VGSgGvgZ" => {
            swift_command_line_argv as *const () as usize
        }
        "$sSS5countSivg" | "$sSS8UTF8ViewV13_foreignCountSiyF" => {
            swift_string_count as *const () as usize
        }
        "$sSS7cStringSSSPys4Int8VG_tcfC" | "$sSS14validatingUTF8SSSgSPys4Int8VG_tcfC" => {
            swift_string_from_cstr as *const () as usize
        }
        "$sSS9hasPrefixySbSSF" => swift_string_has_prefix as *const () as usize,
        "$sSS18_fromUTF8RepairingySS6result_Sb11repairsMadetSRys5UInt8VGFZ" => {
            swift_string_from_utf8_repairing_abi as *const () as usize
        }
        "$ss13_StringObjectV10sharedUTF8SRys5UInt8VGvg" => {
            swift_string_object_shared_utf8 as *const () as usize
        }
        "$ss6HasherVABycfC" => crate::stdlib_extra::swift_hasher_init_empty as *const () as usize,
        "$ss6HasherV8_combineyys6UInt64VF" => {
            crate::stdlib_extra::swift_hasher_combine as *const () as usize
        }
        "$ss6HasherV8finalizeSiyF" => {
            crate::stdlib_extra::swift_hasher_finalize as *const () as usize
        }
        "$ss6HasherV5_hash4seed_S2i_s6UInt64VtFZ" => swift_hasher_hash_seed as *const () as usize,
        "$ss26_stdlib_isOSVersionAtLeastyBi1_Bw_BwBwtF" => {
            swift_is_os_version_at_least_3 as *const () as usize
        }
        "$ss50ELEMENT_TYPE_OF_SET_VIOLATES_HASHABLE_REQUIREMENTSys5NeverOypXpF"
        | "$ss53KEY_TYPE_OF_DICTIONARY_VIOLATES_HASHABLE_REQUIREMENTSys5NeverOypXpF" => {
            swift_fatal_set_hashable as *const () as usize
        }
        "$sSh15minimumCapacityShyxGSi_tcfC" => swift_set_init_min_capacity as *const () as usize,
        "$ss11_SetStorageC4copy8originalAByxGs05__RawaB0C_tFZ" => {
            swift_set_storage_copy as *const () as usize
        }
        "$ss11_SetStorageC6resize8original8capacity4moveAByxGs05__RawaB0C_SiSbtFZ" => {
            swift_set_storage_resize as *const () as usize
        }
        "$ss18_DictionaryStorageC4copy8originalAByxq_Gs05__RawaB0C_tFZ" => {
            swift_dict_storage_copy as *const () as usize
        }
        "$ss18_DictionaryStorageC6resize8original8capacity4moveAByxq_Gs05__RawaB0C_SiSbtFZ" => {
            swift_dict_storage_resize as *const () as usize
        }
        "$sSa28_allocateBufferUninitialized15minimumCapacitys06_ArrayB0VyxGSi_tFZ" => {
            swift_array_allocate_buffer_uninitialized as *const () as usize
        }
        "$ss17_bridgeCocoaArrayySayxGyXllF" => swift_array_bridge_from_objc as *const () as usize,
        "$sSzsE11descriptionSSvg" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_swift_int_description_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                stub_zero as *const () as usize
            }
        }
        "$ss23CustomStringConvertibleP11descriptionSSvgTj" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_swift_csc_description_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                swift_csc_description_inner as *const () as usize
            }
        }
        "$sSS10describingSSx_tclufC" => swift_csc_description_inner as *const () as usize,
        "$ss15ContiguousArrayVyAByxGqd__c7ElementQyd__RszSTRd__lufC" => {
            stub_empty_array as *const () as usize
        }
        "$sSH13_rawHashValue4seedS2i_tFTj"
        | "$sSR5start5countSRyxGSPyxGSg_SitcfC"
        | "$ss10_HashTableV12previousHole6beforeAB6BucketVAF_tF"
        | "$ss10debugPrint_9separator10terminatoryypd_S2StF"
        | "$ss11_StringGutsV16_foreignCopyUTF84intoSiSgSrys5UInt8VG_tF"
        | "$ss11_StringGutsV16_slowWithCStringyxxSPys4Int8VGKXEKlF"
        | "$ss12_ArrayBufferV19firstElementAddressSpyxGvg"
        | "$ss12_ArrayBufferV7_natives011_ContiguousaB0VyxGvg"
        | "$ss12_ArrayBufferV9_isNativeSbvg"
        | "$ss15_print_unlockedyyx_q_zts16TextOutputStreamR_r0_lF"
        | "$ss19_HasContiguousBytesP010withUnsafeC0yqd__qd__SWKXEKlFTj"
        | "$ss19_HasContiguousBytesP09_providesbC6NoCopySbvgTj"
        | "$ss22_ContiguousArrayBufferV19firstElementAddressSpyxGvg"
        | "$ss22_ContiguousArrayBufferV5countSivg"
        | "$ss22_ContiguousArrayBufferVyAByxGs02__aB11StorageBaseCcfC"
        | "$ss28__ContiguousArrayStorageBaseC17staticElementTypeypXpvgTj"
        | "$ss5ErrorPsE19_getEmbeddedNSErroryXlSgyF"
        | "$ss5ErrorPsE5_codeSivg"
        | "$ss5ErrorPsE7_domainSSvg"
        | "$ss5ErrorPsE9_userInfoyXlSgvg" => stub_zero as *const () as usize,

        // libswiftFoundation.dylib
        "$s10Foundation6LocaleV7currentACvgZ" => swift_locale_current as *const () as usize,
        "$s10Foundation6LocaleV10identifierACSS_tcfC" => {
            swift_locale_identifier as *const () as usize
        }
        "$s10Foundation6LocaleV12languageCodeSSSgvg" => {
            swift_locale_lang_code as *const () as usize
        }
        "$s10Foundation6LocaleV12currencyCodeSSSgvg" => {
            swift_locale_currency_code as *const () as usize
        }
        "$s10Foundation6LocaleV14currencySymbolSSSgvg" => {
            swift_locale_currency_symbol as *const () as usize
        }
        "$s10Foundation3URLV17lastPathComponentSSvg" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_swift_url_last_comp_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                swift_url_last_path_component as *const () as usize
            }
        }
        "$s10Foundation3URLV21deletingPathExtensionACyF" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_swift_url_del_ext_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                swift_url_deleting_path_ext as *const () as usize
            }
        }
        "$s10Foundation3URLV016standardizedFileB0ACvg" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_swift_url_std_file_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                swift_url_standardized_file_url as *const () as usize
            }
        }
        "$s10Foundation3URLV14pathComponentsSaySSGvg" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_swift_url_path_comps_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                swift_url_path_components as *const () as usize
            }
        }
        "$s10Foundation3URLV4pathSSvg"
        | "$s10Foundation3URLV4path14percentEncodedSSSb_tF"
        | "$s10Foundation3URLV14absoluteStringSSvg"
        | "$s10Foundation3URLV13pathExtensionSSvg" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_swift_url_path_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                swift_url_path as *const () as usize
            }
        }
        "$s10Foundation3URLV06isFileB0Sbvg"
        | "$s10Foundation3URLV36startAccessingSecurityScopedResourceSbyF" => {
            swift_url_is_file_url as *const () as usize
        }
        "$s10Foundation3URLV35stopAccessingSecurityScopedResourceyyF" => stub_void as *const () as usize,
        "$s10Foundation3URLV22appendingPathComponent_11isDirectoryACSS_SbtF" => {
            swift_url_appending_path as *const () as usize
        }
        "$s10Foundation3URLV22appendingPathComponentyACSSF" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_swift_url_append_component_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                swift_url_appending_component as *const () as usize
            }
        }
        "$s10Foundation4UUIDV10uuidStringSSvg" => swift_uuid_string as *const () as usize,
        "$s10Foundation5NSLogyySS_s7CVarArg_pdtF" => swift_nslog as *const () as usize,
        "$s10Foundation11JSONDecoderCACycfc"
        | "$s10Foundation11JSONEncoderCACycfc"
        | "$s10Foundation15AffineTransformVACycfC" => swift_store_new_obj as *const () as usize,
        "$s10Foundation4DataV36_unconditionallyBridgeFromObjectiveCyACSo6NSDataCSgFZ" => {
            swift_data_bridge_from_objc as *const () as usize
        }
        "$s10Foundation4DataV19_bridgeToObjectiveCSo6NSDataCyF" => {
            swift_data_bridge_to_objc as *const () as usize
        }
        "$s10Foundation13__DataStorageC6_bytesSvSgvg" => {
            swift_data_storage_bytes as *const () as usize
        }
        "$s10Foundation13__DataStorageC7_lengthSivg" => {
            swift_data_storage_length as *const () as usize
        }
        "$s10Foundation13__DataStorageC7_offsetSivg" => {
            swift_data_storage_offset as *const () as usize
        }
        "$sSa10FoundationE19_bridgeToObjectiveCSo7NSArrayCyF" => {
            swift_array_bridge_to_objc as *const () as usize
        }
        "$sSa10FoundationE36_unconditionallyBridgeFromObjectiveCySayxGSo7NSArrayCSgFZ" => {
            swift_array_bridge_from_objc as *const () as usize
        }
        "$s10Foundation3URLV36_unconditionallyBridgeFromObjectiveCyACSo5NSURLCSgFZ" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_swift_url_from_objc_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                crate::stdlib_extra::swift_bridge_to_objc_passthrough as *const () as usize
            }
        }
        "$s10Foundation4DateV19_bridgeToObjectiveCSo6NSDateCyF"
        | "$s10Foundation6LocaleV19_bridgeToObjectiveCSo8NSLocaleCyF"
        | "$sSh10FoundationE19_bridgeToObjectiveCSo5NSSetCyF"
        | "$sSi10FoundationE19_bridgeToObjectiveCSo8NSNumberCyF" => {
            crate::stdlib_extra::swift_bridge_to_objc_passthrough as *const () as usize
        }
        "$s10Foundation11JSONEncoderC6encodeyAA4DataVxKSERzlFTj" => {
            unloved_swift_throw_unsupported as *const () as usize
        }
        "$s10Foundation15AffineTransformV19_bridgeToObjectiveCSo08NSAffineC0CyF"
        | "$s10Foundation15AffineTransformV6rotate9byRadiansy12CoreGraphics7CGFloatV_tF"
        | "$s10Foundation15AffineTransformV9translate1x1yy12CoreGraphics7CGFloatV_AItF"
        | "$s10Foundation22_convertErrorToNSErrorySo0E0Cs0C0_pF"
        | "$s10Foundation22_convertNSErrorToErrorys0E0_pSo0C0CSgF"
        | "$s10Foundation27_KeyValueCodingAndObservingPAAE010willChangeC03forys0B4PathCyxqd__Gn_tlF"
        | "$s10Foundation27_KeyValueCodingAndObservingPAAE09didChangeC03forys0B4PathCyxqd__Gn_tlF"
        | "$s10Foundation27_KeyValueCodingAndObservingPAAE7observe_7options13changeHandlerAA05NSKeyC11ObservationCs0B4PathCyxqd__G_So0kcF7OptionsVyx_AA0kC14ObservedChangeVyqd__GtctlF"
        | "$s10Foundation3URLV12bookmarkData7options30includingResourceValuesForKeys10relativeToAA0D0VSo28NSURLBookmarkCreationOptionsV_ShySo16NSURLResourceKeyaGSgACSgtKF"
        | "$s10Foundation3URLV21resolvingBookmarkData7options10relativeTo08bookmarkE7IsStaleAcA0E0Vh_So30NSURLBookmarkResolutionOptionsVACSghSbztKcfC"
        | "$s10Foundation3URLV6string10relativeToACSgSSh_AFhtcfC"
        | "$s10Foundation3URLV6stringACSgSSh_tcfC"
        | "$s10Foundation4DataV13_copyContents12initializingAC8IteratorV_SitSrys5UInt8VG_tF"
        | "$s10Foundation4DataV13base64Encoded7optionsACSgSSh_So27NSDataBase64DecodingOptionsVtcfC"
        | "$s10Foundation4UUIDV10uuidStringACSgSSh_tcfC"
        | "$s12CoreGraphics7CGFloatV10FoundationE10truncatingACSo8NSNumberCh_tcfC" => {
            swift_cgfloat_init_truncating as *const () as usize
        }
        "$sSo12NSDictionaryC10FoundationE17dictionaryLiteralAByp_yptd_tcfC" => {
            swift_nsdictionary_init_literal as *const () as usize
        }
        "$sSo7NSArrayC10FoundationE12arrayLiteralABypd_tcfC" => {
            swift_nsarray_init_literal as *const () as usize
        }
        "$sSo8NSNumberC10FoundationE14booleanLiteralABSb_tcfC" => {
            swift_nsnumber_bool_literal as *const () as usize
        }
        "$sSa10FoundationE34_conditionallyBridgeFromObjectiveC_6resultSbSo7NSArrayC_SayxGSgztFZ" => {
            swift_array_cond_bridge_from_objc as *const () as usize
        }
        "$sSD10FoundationE26_forceBridgeFromObjectiveC_6resultySo12NSDictionaryC_SDyxq_GSgztFZ"
        | "$sSo11NSPredicateC10FoundationE6format_ABSSh_s7CVarArg_pdtcfC"
        | "$sSo9NSDecimala10FoundationE11FormatStyleV8CurrencyV4code6localeAGSS_AC6LocaleVtcfC"
        | "$sSo9NSDecimala10FoundationE11FormatStyleV8CurrencyV6localeAC6LocaleVvg"
        | "$ss5ErrorP10FoundationE20localizedDescriptionSSvg" => stub_zero as *const () as usize,

        // libswiftNetwork.dylib + Network.framework
        "$s7Network11NWInterfaceV13InterfaceTypeO4wifiyA2EmFWC" => {
            (&raw const NW_ENUM_TAG_1) as usize
        }
        "$s7Network11NWInterfaceV13InterfaceTypeO13wiredEthernetyA2EmFWC" => {
            (&raw const NW_ENUM_TAG_2) as usize
        }
        "$s7Network11NWInterfaceV13InterfaceTypeO8cellularyA2EmFWC" => {
            (&raw const NW_ENUM_TAG_3) as usize
        }
        "$s7Network11NWInterfaceV13InterfaceTypeO5otheryA2EmFWC" => {
            (&raw const NW_ENUM_TAG_0) as usize
        }
        "$s7Network6NWPathV6StatusO9satisfiedyA2EmFWC" => (&raw const NW_ENUM_TAG_1) as usize,
        "$s7Network6NWPathV6statusAC6StatusOvg" => swift_nw_path_status as *const () as usize,
        "$s7Network6NWPathV17usesInterfaceTypeySbAA11NWInterfaceV0dE0OF" => {
            stub_true as *const () as usize
        }
        "$s7Network6NWPathV18isUltraConstrainedSbvg" => stub_zero as *const () as usize,
        "$s7Network6NWPathV6StatusO2eeoiySbAE_AEtFZ" => {
            crate::overlays::swift_objc_nsobject_eq as *const () as usize
        }
        "$s7Network13NWPathMonitorCACycfc" => swift_nw_path_monitor_init as *const () as usize,
        "$s7Network13NWPathMonitorC11currentPathAA0B0Vvg"
        | "$s7Network13NWPathMonitorC17pathUpdateHandleryAA0B0VcSgvs"
        | "$s7Network13NWPathMonitorC5start5queueySo012OS_dispatch_E0C_tF"
        | "$s7Network13NWPathMonitorC6cancelyyF" => stub_void as *const () as usize,

        // Combine, SwiftUI, UTType, CoreGraphics, Concurrency, Dispatch, os
        "$s7Combine19CurrentValueSubjectCyACyxq_Gxcfc" => swift_store_new_obj as *const () as usize,
        "$s7Combine06CustomA21IdentifierConvertiblePAARlzCrlE07combineC0AA0aC0Vvg"
        | "$s7Combine10SubscriberP7receive12subscriptionyAA12Subscription_p_tFTj"
        | "$s7Combine10SubscriberP7receiveyAA11SubscribersO6DemandV5InputQzFTj"
        | "$s7Combine12AnyPublisherVyACyxq_Gqd__c6OutputQyd__Rsz7FailureQyd__Rs_AA0C0Rd__lufC"
        | "$s7Combine16ObservableObjectPA2A0bC9PublisherC0c10WillChangeD0RtzrlE06objecteF0AEvg"
        | "$s7Combine19CurrentValueSubjectC4sendyyxF"
        | "$s7SwiftUI15DynamicPropertyPAAE18_propertyBehaviorss6UInt32VvgZ"
        | "$s7SwiftUI4TextV_9tableName6bundle7commentAcA18LocalizedStringKeyV_SSSgSo8NSBundleCSgs06StaticI0VSgtcfC"
        | "$s7SwiftUI4TextVyACxcSyRzlufC"
        | "$s7SwiftUI4ViewPAAE05_makeC04view6inputsAA01_C7OutputsVAA11_GraphValueVyxG_AA01_C6InputsVtFZ"
        | "$s7SwiftUI4ViewPAAE05_makeC4List4view6inputsAA01_cE7OutputsVAA11_GraphValueVyxG_AA01_cE6InputsVtFZ"
        | "$s7SwiftUI4ViewPAAE14_viewListCount6inputsSiSgAA01_ceF6InputsV_tFZ"
        | "$s7SwiftUI6ToggleV4isOn5labelACyxGAA7BindingVySbG_xyXEtcfC" => {
            stub_zero as *const () as usize
        }
        "$s22UniformTypeIdentifiers6UTTypeV10exportedAs12conformingToACSS_ACSgtcfC" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_ut_init_exported_as_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                stub_zero as *const () as usize
            }
        }
        "$s22UniformTypeIdentifiers6UTTypeV10identifierSSvg" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_ut_identifier_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                stub_zero as *const () as usize
            }
        }
        "$s22UniformTypeIdentifiers6UTTypeV26preferredFilenameExtensionSSSgvg" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_ut_preferred_ext_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                stub_zero as *const () as usize
            }
        }
        "$s22UniformTypeIdentifiers6UTTypeV4jsonACvgZ" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_ut_const_json_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                stub_zero as *const () as usize
            }
        }
        "$s22UniformTypeIdentifiers6UTTypeV4textACvgZ" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_ut_const_text_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                stub_zero as *const () as usize
            }
        }
        "$s22UniformTypeIdentifiers6UTTypeV4yamlACvgZ" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_ut_const_yaml_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                stub_zero as *const () as usize
            }
        }
        "$s22UniformTypeIdentifiers6UTTypeV3xmlACvgZ" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_ut_const_xml_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                stub_zero as *const () as usize
            }
        }
        "$s22UniformTypeIdentifiers6UTTypeV3rtfACvgZ" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_ut_const_rtf_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                stub_zero as *const () as usize
            }
        }
        "$s22UniformTypeIdentifiers6UTTypeV12propertyListACvgZ" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_ut_const_plist_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                stub_zero as *const () as usize
            }
        }
        "$s22UniformTypeIdentifiers6UTTypeV4dataACvgZ" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_ut_const_data_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                stub_zero as *const () as usize
            }
        }
        "$s22UniformTypeIdentifiers6UTTypeV4itemACvgZ" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_ut_const_item_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                stub_zero as *const () as usize
            }
        }
        "$s22UniformTypeIdentifiers6UTTypeV11applicationACvgZ" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_ut_const_app_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                stub_zero as *const () as usize
            }
        }
        "$s22UniformTypeIdentifiers6UTTypeV9plainTextACvgZ" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_ut_const_plain_text_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                stub_zero as *const () as usize
            }
        }
        "$s22UniformTypeIdentifiers6UTTypeV8conforms2toSbAC_tF" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_ut_conforms_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                stub_zero as *const () as usize
            }
        }
        "$s22UniformTypeIdentifiers6UTTypeV2eeoiySbAC_ACtFZ" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_ut_eq_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                stub_zero as *const () as usize
            }
        }
        "$s22UniformTypeIdentifiers6UTTypeVyACSgSScfC" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_ut_init_id_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                stub_zero as *const () as usize
            }
        }
        "$s22UniformTypeIdentifiers6UTTypeV17filenameExtension12conformingToACSgSS_ACtcfC" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_ut_init_ext_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                stub_zero as *const () as usize
            }
        }
        "$s10Foundation3URLV14resourceValues7forKeysAA011URLResourceD0VShySo16NSURLResourceKeyaG_tKF" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_url_rv_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                stub_zero as *const () as usize
            }
        }
        "$s10Foundation17URLResourceValuesV11isDirectorySbSgvg" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_url_rv_is_dir_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                stub_zero as *const () as usize
            }
        }
        "$s10Foundation17URLResourceValuesV22UniformTypeIdentifiersE07contentE0AD6UTTypeVSgvg" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_url_rv_content_type_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                stub_zero as *const () as usize
            }
        }
        "$s22UniformTypeIdentifiers6UTTypeV04mimeB012conformingToACSgSS_ACtcfC"
        | "$sScA15unownedExecutorScevgTj"
        | "$sScP8rawValues5UInt8Vvg"
        | "$sScT6cancelyyF"
        | "$sSo10CGColorRefa12CoreGraphicsE5blackABvgZ"
        | "$sSo16CGMutablePathRefa12CoreGraphicsE4move2to9transformySo7CGPointV_So17CGAffineTransformVtF"
        | "$sSo16CGMutablePathRefa12CoreGraphicsE7addLine2to9transformySo7CGPointV_So17CGAffineTransformVtF"
        | "$sSo16CGMutablePathRefa12CoreGraphicsE8addCurve2to8control18control29transformySo7CGPointV_A2JSo17CGAffineTransformVtF"
        | "$s2os6LoggerV9logObjectSo03OS_a1_C0Cvg"
        | "$s2os6LoggerV9subsystem8categoryACSS_SStcfC"
        | "$sSo17OS_dispatch_groupC8DispatchE6notify3qos5flags5queue7executeyAC0D3QoSV_AC0D13WorkItemFlagsVSo0a1_b1_H0CyyXBtF"
        | "$s2os0A4_log_3dso0B0__ySo0a1_B7_type_ta_SVSo03OS_a1_B0Cs12StaticStringVs7CVarArg_pdtF"
        | "$s2os6LoggerVyACSo03OS_A4_logCcfC"
        | "$sSo13os_log_type_ta0A0E5debugABvgZ"
        | "$sSo13os_log_type_ta0A0E5faultABvgZ"
        | "$sSo9OS_os_logC0B0E7defaultABvgZ"
        | "$s7Combine12PublisherBoxCMo"
        | "$s7Combine14AnyCancellableC5store2inyShyACGz_tF"
        | "$s7Combine9PublisherPAAs5NeverO7FailureRtzrlE4sink12receiveValueAA14AnyCancellableCy6OutputQzc_tF"
        | "$sSo10CGColorRefa12CoreGraphicsE10componentsSayAC7CGFloatVGSgvg"
        | "$sSo8NSObjectC10ObjectiveCE13_rawHashValue4seedS2i_tF"
        | "$sSo8NSObjectC10ObjectiveCE4hash4intoys6HasherVz_tF" => {
            stub_zero as *const () as usize
        }
        "$sSo17OS_dispatch_queueC8DispatchE5label3qos10attributes20autoreleaseFrequency6targetABSS_AC0D3QoSVAbCE10AttributesVAbCE011AutoreleaseI0OABSgtcfC" => {
            swift_dispatch_queue_init as *const () as usize
        }
        "$s10ObjectiveC8SelectorV2eeoiySbAC_ACtFZ" => {
            crate::overlays::swift_objc_nsobject_eq as *const () as usize
        }
        "$s6Darwin4openys5Int32VSPys4Int8VG_ADtF" => unloved_darwin::fs::darwin_open as *const () as usize,

        _ => return None,
    };
    Some(addr)
}

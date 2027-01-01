//! `libswiftFoundation` overlay implementations (`CharacterSet`, `Notification`,
//! `URL`, `Date`, `UUID`, `Data`, `IndexSet`, `JSONEncoder.OutputFormatting`,
//! `NSLocalizedString`, `AttributedString`, `Predicate`, `StringProtocol` extensions).

use std::collections::BTreeSet;
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::overlays::{swift_string_builtin_literal, swift_string_to_rust, SwiftString};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

static JSON_SORTED_KEYS: u64 = 1 << 1;
static CHAR_SET_NEWLINES: u64 = 1;
static CHAR_SET_WHITESPACES_AND_NEWLINES: u64 = 2;
static URL_DIR_HINT_INFER: u8 = 0;

/// Unix epoch offset from Apple reference date (2001-01-01T00:00:00Z).
const APPLE_EPOCH_OFFSET_SECS: f64 = 978_307_200.0;
const DATE_DISTANT_PAST_SECS: f64 = -63_114_076_800.0;

extern "C" fn json_sorted_keys_getter() -> u64 {
    JSON_SORTED_KEYS
}
extern "C" fn charset_newlines_getter() -> u64 {
    CHAR_SET_NEWLINES
}
extern "C" fn charset_ws_newlines_getter() -> u64 {
    CHAR_SET_WHITESPACES_AND_NEWLINES
}
extern "C" fn date_distant_past_getter() -> f64 {
    DATE_DISTANT_PAST_SECS
}

fn now_apple_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64() - APPLE_EPOCH_OFFSET_SECS)
        .unwrap_or(0.0)
}

// ---------------------------------------------------------------------------
// Real `CharacterSet`, `Date`, `UUID`, `IndexSet`
// ---------------------------------------------------------------------------

extern "C" fn charset_contains(set_tag: u64, scalar: u32) -> bool {
    let Some(ch) = char::from_u32(scalar) else {
        return false;
    };
    match set_tag {
        1 => matches!(
            ch,
            '\n' | '\r' | '\u{000B}' | '\u{000C}' | '\u{0085}' | '\u{2028}' | '\u{2029}'
        ),
        2 => ch.is_whitespace() || matches!(ch, '\n' | '\r' | '\u{0085}' | '\u{2028}' | '\u{2029}'),
        _ => false,
    }
}

extern "C" fn date_now() -> f64 {
    now_apple_secs()
}

extern "C" fn date_time_interval_since_now(d: f64) -> f64 {
    d - now_apple_secs()
}

extern "C" fn date_time_interval_since(lhs: f64, rhs: f64) -> f64 {
    lhs - rhs
}

extern "C" fn date_gt(lhs: f64, rhs: f64) -> bool {
    lhs > rhs
}

extern "C" fn date_eq(lhs: f64, rhs: f64) -> bool {
    lhs == rhs
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwiftUUID {
    pub hi: u64,
    pub lo: u64,
}

static UUID_FALLBACK_CTR: AtomicU64 = AtomicU64::new(0x554E_4C56_0000_0001);

extern "C" fn uuid_init() -> SwiftUUID {
    let mut bytes = [0u8; 16];
    let ok =
        unsafe { unloved_darwin::crypto::cc_random_generate_bytes(bytes.as_mut_ptr().cast(), 16) }
            == 0;
    if !ok {
        let n = UUID_FALLBACK_CTR.fetch_add(1, Ordering::Relaxed);
        bytes[0..8].copy_from_slice(&n.to_le_bytes());
        bytes[8..16].copy_from_slice(&now_apple_secs().to_bits().to_le_bytes());
    }
    // RFC 4122 v4 version and variant bits.
    bytes[6] = (bytes[6] & 0x0F) | 0x40;
    bytes[8] = (bytes[8] & 0x3F) | 0x80;
    SwiftUUID {
        hi: u64::from_ne_bytes(bytes[0..8].try_into().unwrap()),
        lo: u64::from_ne_bytes(bytes[8..16].try_into().unwrap()),
    }
}

extern "C" fn uuid_eq(a: *const SwiftUUID, b: *const SwiftUUID) -> bool {
    if a.is_null() || b.is_null() {
        return false;
    }
    // SAFETY: Caller supplies valid `SwiftUUID` pointers.
    unsafe { *a == *b }
}

extern "C" fn index_set_init() -> *mut BTreeSet<usize> {
    Box::into_raw(Box::new(BTreeSet::new()))
}

#[repr(C)]
pub struct IndexSetInsertResult {
    pub inserted: bool,
    pub member_after_insert: usize,
}

extern "C" fn index_set_insert(value: usize, set: *mut BTreeSet<usize>) -> IndexSetInsertResult {
    if set.is_null() {
        return IndexSetInsertResult {
            inserted: false,
            member_after_insert: value,
        };
    }
    // SAFETY: `set` created by `index_set_init`.
    let inserted = unsafe { (*set).insert(value) };
    IndexSetInsertResult {
        inserted,
        member_after_insert: value,
    }
}

extern "C" fn index_set_is_empty(set: *const BTreeSet<usize>) -> bool {
    if set.is_null() {
        return true;
    }
    // SAFETY: `set` created by `index_set_init`.
    unsafe { (*set).is_empty() }
}

// ---------------------------------------------------------------------------
// Real `String` / `URL` / `NSLocalizedString` helpers
// ---------------------------------------------------------------------------

fn rust_to_swift_string(s: &str) -> SwiftString {
    swift_string_builtin_literal(s.as_ptr(), s.len(), s.is_ascii())
}

extern "C" fn ns_localized_string(
    key: SwiftString,
    table: SwiftString,
    bundle: *const c_void,
    value: SwiftString,
    _comment: SwiftString,
) -> SwiftString {
    let k = swift_string_to_rust(key);
    let t = swift_string_to_rust(table);
    let v = swift_string_to_rust(value);
    let target_bundle: unloved_objc::Id = if !bundle.is_null() {
        bundle.cast_mut().cast()
    } else {
        unloved_corefoundation::cf_bundle_get_main_bundle()
            .cast_mut()
            .cast()
    };
    if !target_bundle.is_null() {
        let sel = unloved_objc::sel_register_name(c"localizedStringForKey:value:table:".as_ptr());
        let cf_k = unloved_corefoundation::cfstring_from_str(&k)
            .cast_mut()
            .cast();
        let cf_v = unloved_corefoundation::cfstring_from_str(&v)
            .cast_mut()
            .cast();
        let cf_t = if t.is_empty() {
            std::ptr::null_mut()
        } else {
            unloved_corefoundation::cfstring_from_str(&t)
                .cast_mut()
                .cast()
        };
        let send: extern "C" fn(
            unloved_objc::Id,
            unloved_objc::Sel,
            unloved_objc::Id,
            unloved_objc::Id,
            unloved_objc::Id,
        ) -> unloved_objc::Id = unsafe {
            std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
        };
        let res = send(target_bundle, sel, cf_k, cf_v, cf_t);
        if !res.is_null() {
            if let Some(found) = unloved_corefoundation::cfstring_to_rust(res.cast()) {
                return rust_to_swift_string(&found);
            }
        }
    }
    if !v.is_empty() {
        return rust_to_swift_string(&v);
    }
    rust_to_swift_string(&k)
}

extern "C" fn string_localized_resource_init(s: SwiftString) -> SwiftString {
    s
}

extern "C" fn string_trim_chars(s: SwiftString, set_tag: u64) -> SwiftString {
    let rust = swift_string_to_rust(s);
    let trimmed = if set_tag == 1 {
        rust.trim_matches(|c| matches!(c, '\n' | '\r' | '\u{0085}' | '\u{2028}' | '\u{2029}'))
    } else {
        rust.trim()
    };
    rust_to_swift_string(trimmed)
}

extern "C" fn string_capitalized(s: SwiftString) -> SwiftString {
    let rust = swift_string_to_rust(s);
    let mut out = String::with_capacity(rust.len());
    let mut cap_next = true;
    for ch in rust.chars() {
        if ch.is_alphanumeric() {
            if cap_next {
                for up in ch.to_uppercase() {
                    out.push(up);
                }
                cap_next = false;
            } else {
                for lo in ch.to_lowercase() {
                    out.push(lo);
                }
            }
        } else {
            out.push(ch);
            cap_next = true;
        }
    }
    rust_to_swift_string(&out)
}

extern "C" fn string_components_by_charset_inner(
    self_str: *const SwiftString,
    _charset: *const c_void,
) -> *mut c_void {
    if self_str.is_null() {
        return (&raw const crate::overlays::SWIFT_EMPTY_ARRAY_STORAGE) as *mut c_void;
    }
    let s = swift_string_to_rust(unsafe { std::ptr::read_unaligned(self_str) });
    let parts: Vec<&str> = s.split(|c: char| c.is_whitespace()).collect();
    if parts.is_empty() {
        return (&raw const crate::overlays::SWIFT_EMPTY_ARRAY_STORAGE) as *mut c_void;
    }
    let storage = crate::abi::swift_alloc_object(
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
            std::ptr::write_unaligned(elems.add(i), rust_to_swift_string(part));
        }
    }
    storage
}

/// SwiftCC thunk for `StringProtocol.components(separatedBy: CharacterSet) -> [String]`.
/// Passes `self` pointer in `r13` and `CharacterSet` in `rdi`.
#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
extern "C" fn string_components_separated_by_charset() {
    std::arch::naked_asm!(
        "mov rsi, rdi",
        "mov rdi, r13",
        "jmp {inner}",
        inner = sym string_components_by_charset_inner,
    );
}

#[cfg(not(target_arch = "x86_64"))]
extern "C" fn string_components_separated_by_charset(_charset: *const c_void) -> *mut c_void {
    (&raw const crate::overlays::SWIFT_EMPTY_ARRAY_STORAGE) as *mut c_void
}

extern "C" fn ns_array_make_iterator_inner(sret: *mut usize, array: *const c_void) {
    if sret.is_null() {
        return;
    }
    // SAFETY: Caller provides a valid `NSFastEnumerationIterator` stack slot (>= 2 words).
    unsafe {
        *sret = array as usize;
        *sret.add(1) = 0;
    }
}

extern "C" fn ns_fast_enum_iterator_next_inner(sret: *mut usize, iter: *mut usize) {
    if sret.is_null() {
        return;
    }
    // Zero the 32-byte `Any?` existential container (nil).
    // SAFETY: SwiftCC caller supplies a 32-byte indirect return buffer.
    unsafe {
        std::ptr::write_bytes(sret, 0, 4);
    }
    if iter.is_null() {
        return;
    }
    // SAFETY: `iter` points to our `[array_ptr, index]` prefix initialized by `makeIterator`.
    let (arr_ptr, idx) = unsafe { (*iter as *const c_void, *iter.add(1)) };
    if arr_ptr.is_null() {
        return;
    }
    let Some(unloved_corefoundation::CfPayload::Array(v)) =
        (unsafe { unloved_corefoundation::cf_payload_ref(arr_ptr) })
    else {
        return;
    };
    if idx >= v.len() {
        return;
    }
    let elem = v[idx];
    unsafe {
        *iter.add(1) = idx + 1;
    }
    if elem == 0 {
        return;
    }
    // SAFETY: `elem` is a live CF/ObjC object inside the array.
    let isa = unsafe { *(elem as *const usize) };
    let mut md = isa;
    let has_vwt = md != 0 && unsafe { *((md as *const usize).sub(1)) } != 0;
    if !has_vwt {
        let fallback = unsafe { unloved_objc::objc_get_class(c"NSObject".as_ptr()) } as usize;
        if fallback != 0 && unsafe { *((fallback as *const usize).sub(1)) } != 0 {
            md = fallback;
        } else {
            return;
        }
    }
    unsafe {
        *sret = elem;
        *sret.add(1) = 0;
        *sret.add(2) = 0;
        *sret.add(3) = md;
    }
}

#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
extern "C" fn ns_array_make_iterator() {
    core::arch::naked_asm!(
        "mov rdi, rax",
        "mov rsi, r13",
        "jmp {inner}",
        inner = sym ns_array_make_iterator_inner,
    );
}

#[cfg(not(target_arch = "x86_64"))]
extern "C" fn ns_array_make_iterator() {}

#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
extern "C" fn ns_fast_enum_iterator_next() {
    core::arch::naked_asm!(
        "mov rdi, rax",
        "mov rsi, r13",
        "jmp {inner}",
        inner = sym ns_fast_enum_iterator_next_inner,
    );
}

#[cfg(not(target_arch = "x86_64"))]
extern "C" fn ns_fast_enum_iterator_next() {}

extern "C" fn string_removing_percent_encoding(s: SwiftString) -> SwiftString {
    let rust = swift_string_to_rust(s);
    let bytes = rust.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let h1 = (bytes[i + 1] as char).to_digit(16);
            let h2 = (bytes[i + 2] as char).to_digit(16);
            if let (Some(a), Some(b)) = (h1, h2) {
                out.push(((a << 4) | b) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    let decoded = String::from_utf8_lossy(&out);
    rust_to_swift_string(&decoded)
}

extern "C" fn string_contains(haystack: SwiftString, needle: SwiftString) -> bool {
    swift_string_to_rust(haystack).contains(&swift_string_to_rust(needle))
}

extern "C" fn string_from_utf16(ptr: *const u16, count: isize) -> SwiftString {
    if ptr.is_null() || count <= 0 {
        return rust_to_swift_string("");
    }
    let count = (count as usize).min(1 << 20);
    let byte_len = count.saturating_mul(2);
    if !crate::abi::is_addr_readable(ptr as usize, byte_len) {
        return rust_to_swift_string("");
    }
    // SAFETY: Guest supplies valid UTF-16 slice of `count` code units.
    let slice = unsafe { std::slice::from_raw_parts(ptr, count) };
    let decoded = String::from_utf16_lossy(slice);
    rust_to_swift_string(&decoded)
}

extern "C" fn url_application_support_dir() -> *mut c_void {
    let base = std::env::var("XDG_DATA_HOME")
        .or_else(|_| std::env::var("HOME").map(|h| format!("{h}/.local/share")))
        .unwrap_or_else(|_| "/tmp".to_string());
    let path = format!("{base}/unloved/ApplicationSupport");
    let _ = std::fs::create_dir_all(&path);
    let s = rust_to_swift_string(&path);
    crate::overlays::swift_url_file_url_with_path(s.count_and_flags, s.object).cast()
}

extern "C" fn url_documents_dir() -> *mut c_void {
    let base = std::env::var("HOME")
        .map(|h| format!("{h}/Documents"))
        .unwrap_or_else(|_| "/tmp".to_string());
    let _ = std::fs::create_dir_all(&base);
    let s = rust_to_swift_string(&base);
    crate::overlays::swift_url_file_url_with_path(s.count_and_flags, s.object).cast()
}

extern "C" fn url_deleting_last_path_component_inner(url_ptr: *const usize) -> *mut c_void {
    let url = if !url_ptr.is_null() && crate::abi::is_addr_readable(url_ptr as usize, 8) {
        unsafe { *url_ptr as *const c_void }
    } else {
        ptr::null()
    };
    if url.is_null() {
        return ptr::null_mut();
    }
    let cf = unloved_corefoundation::cf_url_copy_file_system_path(url, 0);
    let path = if !cf.is_null() {
        let s = unloved_corefoundation::cfstring_to_rust(cf).unwrap_or_default();
        unloved_corefoundation::cf_release(cf.cast());
        s
    } else {
        return ptr::null_mut();
    };
    let parent = std::path::Path::new(&path)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/".to_string());
    let s = rust_to_swift_string(&parent);
    crate::overlays::swift_url_file_url_with_path(s.count_and_flags, s.object).cast()
}

extern "C" fn url_appending_path_hint_inner(
    path_ptr: *const SwiftString,
    url_ptr: *const usize,
) -> *mut c_void {
    let url = if !url_ptr.is_null() && crate::abi::is_addr_readable(url_ptr as usize, 8) {
        unsafe { *url_ptr as *const c_void }
    } else {
        ptr::null()
    };
    let base = if !url.is_null() {
        let cf = unloved_corefoundation::cf_url_copy_file_system_path(url, 0);
        if !cf.is_null() {
            let s = unloved_corefoundation::cfstring_to_rust(cf).unwrap_or_default();
            unloved_corefoundation::cf_release(cf.cast());
            s
        } else {
            String::new()
        }
    } else {
        String::new()
    };
    let comp = if !path_ptr.is_null() && crate::abi::is_addr_readable(path_ptr as usize, 16) {
        let ss = unsafe { ptr::read_unaligned(path_ptr) };
        swift_string_to_rust(ss)
    } else {
        String::new()
    };
    let joined = if base.is_empty() {
        comp
    } else if comp.is_empty() {
        base
    } else if base.ends_with('/') {
        format!("{base}{}", comp.trim_start_matches('/'))
    } else {
        format!("{base}/{}", comp.trim_start_matches('/'))
    };
    let s = rust_to_swift_string(&joined);
    crate::overlays::swift_url_file_url_with_path(s.count_and_flags, s.object).cast()
}

#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
extern "C" fn swift_url_app_support_dir_thunk() {
    core::arch::naked_asm!(
        "push r12",
        "mov r12, rax",
        "call {inner}",
        "test r12, r12",
        "je 1f",
        "mov [r12], rax",
        "1: pop r12",
        "ret",
        inner = sym url_application_support_dir,
    );
}

#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
extern "C" fn swift_url_documents_dir_thunk() {
    core::arch::naked_asm!(
        "push r12",
        "mov r12, rax",
        "call {inner}",
        "test r12, r12",
        "je 1f",
        "mov [r12], rax",
        "1: pop r12",
        "ret",
        inner = sym url_documents_dir,
    );
}

#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
extern "C" fn swift_url_deleting_last_comp_thunk() {
    core::arch::naked_asm!(
        "push r12",
        "mov r12, rax",
        "mov rdi, r13",
        "call {inner}",
        "test r12, r12",
        "je 1f",
        "mov [r12], rax",
        "1: pop r12",
        "ret",
        inner = sym url_deleting_last_path_component_inner,
    );
}

#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
extern "C" fn swift_url_appending_path_hint_thunk() {
    core::arch::naked_asm!(
        "push r12",
        "mov r12, rax",
        "mov rsi, r13",
        "call {inner}",
        "test r12, r12",
        "je 1f",
        "mov [r12], rax",
        "1: pop r12",
        "ret",
        inner = sym url_appending_path_hint_inner,
    );
}

// ---------------------------------------------------------------------------
// `Notification` & `AnyHashable` real Swift ABI implementations
// ---------------------------------------------------------------------------

unsafe extern "C" fn notification_bridge_from_objc_inner(sret: *mut usize, ns_notif: *mut c_void) {
    if sret.is_null() {
        return;
    }
    if !ns_notif.is_null() {
        let _ = unloved_objc::objc_retain(ns_notif.cast());
    }
    unsafe { *sret = ns_notif as usize };
}

#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
extern "C" fn swift_notification_bridge_from_objc() {
    // Swift ABI: rax = sret (*mut Notification), rdi = NSNotification?
    core::arch::naked_asm!(
        "mov rsi, rdi",
        "mov rdi, rax",
        "jmp {inner}",
        inner = sym notification_bridge_from_objc_inner,
    );
}

#[cfg(not(target_arch = "x86_64"))]
extern "C" fn swift_notification_bridge_from_objc() {}

unsafe extern "C" fn notification_name_inner(self_ptr: *const usize) -> *mut c_void {
    if self_ptr.is_null() {
        return std::ptr::null_mut();
    }
    let ns_notif = unsafe { *self_ptr } as unloved_objc::Id;
    if ns_notif.is_null() {
        return std::ptr::null_mut();
    }
    let sel = unloved_objc::sel_register_name(c"name".as_ptr());
    let send: extern "C" fn(unloved_objc::Id, unloved_objc::Sel) -> *mut c_void = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    send(ns_notif, sel)
}

unsafe extern "C" fn notification_object_inner(sret: *mut [usize; 4], self_ptr: *const usize) {
    if sret.is_null() {
        return;
    }
    unsafe { *sret = [0; 4] };
    if self_ptr.is_null() {
        return;
    }
    let ns_notif = unsafe { *self_ptr } as unloved_objc::Id;
    if ns_notif.is_null() {
        return;
    }
    let sel = unloved_objc::sel_register_name(c"object".as_ptr());
    let send: extern "C" fn(unloved_objc::Id, unloved_objc::Sel) -> unloved_objc::Id = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    let obj = send(ns_notif, sel);
    if !obj.is_null() {
        let _ = unloved_objc::objc_retain(obj);
        let md =
            crate::abi::ensure_safe_objc_any_metadata(unloved_objc::object_get_class(obj).cast());
        unsafe { *sret = [obj as usize, 0, 0, md] };
    }
}

unsafe extern "C" fn notification_user_info_inner(self_ptr: *const usize) -> *mut c_void {
    if self_ptr.is_null() {
        return std::ptr::null_mut();
    }
    let ns_notif = unsafe { *self_ptr } as unloved_objc::Id;
    if ns_notif.is_null() {
        return std::ptr::null_mut();
    }
    let sel = unloved_objc::sel_register_name(c"userInfo".as_ptr());
    let send: extern "C" fn(unloved_objc::Id, unloved_objc::Sel) -> unloved_objc::Id = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    let dict = send(ns_notif, sel);
    if dict.is_null() {
        return std::ptr::null_mut();
    }
    crate::stdlib_extra::swift_dict_any_hashable_bridge_from_objc(dict)
}

#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
extern "C" fn swift_notification_name() {
    core::arch::naked_asm!(
        "mov rdi, r13",
        "jmp {inner}",
        inner = sym notification_name_inner,
    );
}

#[cfg(not(target_arch = "x86_64"))]
extern "C" fn swift_notification_name() {}

#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
extern "C" fn swift_notification_object() {
    core::arch::naked_asm!(
        "mov rdi, rax",
        "mov rsi, r13",
        "jmp {inner}",
        inner = sym notification_object_inner,
    );
}

#[cfg(not(target_arch = "x86_64"))]
extern "C" fn swift_notification_object() {}

#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
extern "C" fn swift_notification_user_info() {
    core::arch::naked_asm!(
        "mov rdi, r13",
        "jmp {inner}",
        inner = sym notification_user_info_inner,
    );
}

#[cfg(not(target_arch = "x86_64"))]
extern "C" fn swift_notification_user_info() {}

unsafe extern "C" fn any_hashable_init_inner(
    sret: *mut [u64; 5],
    src: *const u8,
    type_md: *const c_void,
    hashable_wt: *const c_void,
) {
    if sret.is_null() {
        return;
    }
    let mut slot = [0u64; 5];
    if !src.is_null() {
        let size = if !type_md.is_null() {
            unsafe { crate::abi::metadata_vwt(type_md) }
                .map(|vwt| vwt.size.min(24))
                .unwrap_or(16)
        } else {
            16
        };
        unsafe {
            std::ptr::copy_nonoverlapping(src, slot.as_mut_ptr().cast::<u8>(), size);
        }
        // Normalize bridged String metadata to our canonical MD_STRING when size == 16 and name == "String".
        let md_u = type_md as u64;
        if type_md == crate::overlays::MD_STRING.metadata_ptr()
            || crate::abi::swift_type_descriptor_name(type_md) == Some("String")
        {
            slot[3] = crate::overlays::MD_STRING.metadata_ptr() as u64;
        } else {
            slot[3] = md_u;
        }
        slot[4] = hashable_wt as u64;
    }
    unsafe { *sret = slot };
}

#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
extern "C" fn swift_any_hashable_init() {
    // Swift ABI: rax = sret (*mut AnyHashable), rdi = src, rsi = T, rdx = Hashable WT
    core::arch::naked_asm!(
        "mov rcx, rdx",
        "mov rdx, rsi",
        "mov rsi, rdi",
        "mov rdi, rax",
        "jmp {inner}",
        inner = sym any_hashable_init_inner,
    );
}

#[cfg(not(target_arch = "x86_64"))]
extern "C" fn swift_any_hashable_init() {}

fn any_hashable_as_string(slot: &[u64; 5]) -> Option<String> {
    let md = slot[3] as *const c_void;
    if md == crate::overlays::MD_STRING.metadata_ptr()
        || crate::abi::swift_type_descriptor_name(md) == Some("String")
    {
        Some(swift_string_to_rust(SwiftString {
            count_and_flags: slot[0],
            object: slot[1],
        }))
    } else {
        None
    }
}

unsafe extern "C" fn any_hashable_raw_hash_value_inner(
    seed: isize,
    self_ptr: *const [u64; 5],
) -> isize {
    if self_ptr.is_null() {
        return 0;
    }
    let slot = unsafe { *self_ptr };
    let mut h = 0u64;
    crate::stdlib_extra::swift_hasher_init_seed_impl(seed, &raw mut h);
    if slot[3] == crate::overlays::MD_STRING.metadata_ptr() as u64
        || crate::abi::swift_type_descriptor_name(slot[3] as *const c_void) == Some("String")
    {
        crate::stdlib_extra::swift_string_hash_into(&raw mut h, slot[0], slot[1]);
    } else {
        crate::stdlib_extra::swift_hasher_combine_usize(slot[0] as usize, &raw mut h);
    }
    crate::stdlib_extra::swift_hasher_finalize_impl(&raw mut h)
}

#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
extern "C" fn swift_any_hashable_raw_hash_value() {
    // Swift ABI: rdi = seed, r13 = self (*const AnyHashable)
    core::arch::naked_asm!(
        "mov rsi, r13",
        "jmp {inner}",
        inner = sym any_hashable_raw_hash_value_inner,
    );
}

#[cfg(not(target_arch = "x86_64"))]
extern "C" fn swift_any_hashable_raw_hash_value() {}

unsafe extern "C" fn any_hashable_hash_value_inner(self_ptr: *const [u64; 5]) -> isize {
    unsafe { any_hashable_raw_hash_value_inner(0, self_ptr) }
}

#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
extern "C" fn swift_any_hashable_hash_value() {
    core::arch::naked_asm!(
        "mov rdi, r13",
        "jmp {inner}",
        inner = sym any_hashable_hash_value_inner,
    );
}

#[cfg(not(target_arch = "x86_64"))]
extern "C" fn swift_any_hashable_hash_value() {}

unsafe extern "C" fn any_hashable_hash_into_inner(hasher: *mut u64, self_ptr: *const [u64; 5]) {
    if hasher.is_null() || self_ptr.is_null() {
        return;
    }
    let slot = unsafe { *self_ptr };
    if slot[3] == crate::overlays::MD_STRING.metadata_ptr() as u64
        || crate::abi::swift_type_descriptor_name(slot[3] as *const c_void) == Some("String")
    {
        crate::stdlib_extra::swift_string_hash_into(hasher, slot[0], slot[1]);
    } else {
        crate::stdlib_extra::swift_hasher_combine_usize(slot[0] as usize, hasher);
    }
}

#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
extern "C" fn swift_any_hashable_hash_into() {
    core::arch::naked_asm!(
        "mov rsi, r13",
        "jmp {inner}",
        inner = sym any_hashable_hash_into_inner,
    );
}

#[cfg(not(target_arch = "x86_64"))]
extern "C" fn swift_any_hashable_hash_into() {}

extern "C" fn swift_any_hashable_eq(lhs: *const [u64; 5], rhs: *const [u64; 5]) -> bool {
    if lhs.is_null() || rhs.is_null() {
        return false;
    }
    let a = unsafe { *lhs };
    let b = unsafe { *rhs };
    if let (Some(sa), Some(sb)) = (any_hashable_as_string(&a), any_hashable_as_string(&b)) {
        return sa == sb;
    }
    a[3] == b[3] && a[0] == b[0] && a[1] == b[1]
}

extern "C" fn swift_number_bridge_to_objc_double(val: f64) -> *mut c_void {
    let cf = unsafe {
        unloved_corefoundation::cf_number_create(std::ptr::null(), 13, (&raw const val).cast())
    };
    cf.cast_mut().cast()
}

extern "C" fn swift_number_bridge_to_objc_float(val: f32) -> *mut c_void {
    let d = f64::from(val);
    swift_number_bridge_to_objc_double(d)
}

extern "C" fn swift_number_from_objc_i64(num: *mut c_void) -> isize {
    let mut out = 0i64;
    if !num.is_null() {
        unsafe {
            unloved_corefoundation::cf_number_get_value(num.cast(), 4, (&raw mut out).cast())
        };
    }
    out as isize
}

extern "C" fn swift_number_from_objc_f32(num: *mut c_void) -> f32 {
    let mut out = 0f64;
    if !num.is_null() {
        unsafe {
            unloved_corefoundation::cf_number_get_value(num.cast(), 13, (&raw mut out).cast())
        };
    }
    out as f32
}

extern "C" fn swift_int_hash_value(val: isize) -> isize {
    val
}

extern "C" fn swift_float_hash_value(val: f32) -> isize {
    val.to_bits() as isize
}

extern "C" fn swift_double_description(val: f64) -> SwiftString {
    rust_to_swift_string(&val.to_string())
}

extern "C" fn foundation_zero() -> usize {
    0
}

extern "C" fn foundation_noop() {}

#[cfg(target_arch = "x86_64")]
core::arch::global_asm!(
    r#"
    .globl unloved_swift_nc_add_observer_token
    .type unloved_swift_nc_add_observer_token, @function
unloved_swift_nc_add_observer_token:
    // SwiftCC: rax = sret (*mut ObservationToken)
    sub rsp, 8
    mov rdi, rax
    call {inner}
    add rsp, 8
    ret
    "#,
    inner = sym swift_nc_add_observer_token_inner,
);

#[cfg(target_arch = "x86_64")]
extern "C" {
    fn unloved_swift_nc_add_observer_token();
}

static MD_OBSERVATION_TOKEN: crate::abi::FullTypeMetadata = crate::abi::FullTypeMetadata {
    vwt: &raw const crate::abi::VWT_NATIVE_OBJECT,
    kind: crate::abi::METADATA_KIND_STRUCT,
    descriptor: std::ptr::null(),
    extra0: 0,
    extra1: 0,
    tail: crate::abi::SAFE_MD_TAIL,
};

extern "C" fn ma_observation_token(_req: usize) -> crate::abi::MetadataResponse {
    crate::abi::MetadataResponse {
        value: MD_OBSERVATION_TOKEN.metadata_ptr(),
        state: 0,
    }
}

extern "C" fn swift_nc_add_observer_token_inner(sret: *mut usize) {
    if !sret.is_null() {
        let obj = crate::abi::swift_alloc_object(MD_OBSERVATION_TOKEN.metadata_ptr(), 32, 7);
        unsafe { *sret = obj as usize };
    }
}

/// Resolves `libswiftFoundation` symbols.
#[must_use]
pub fn resolve_foundation_extra_symbol(sym: &str) -> Option<usize> {
    let addr = match sym {
        "$sSo20NSNotificationCenterC10FoundationE16ObservationTokenVMa" => {
            ma_observation_token as *const () as usize
        }
        "$sSo20NSNotificationCenterC10FoundationE11addObserver2of3for5usingAbCE16ObservationTokenV7SubjectQy__xyq_ScMYcctAbCE17MessageIdentifierRzAbCE09MainActorL0R_0L4TypeQzRs_AKRLCr0_lF"
        | "$sSo20NSNotificationCenterC10FoundationE11addObserver2of3for5usingAbCE16ObservationTokenV7SubjectQy__xyq_YaYbctAbCE17MessageIdentifierRzAbCE05AsyncL0R_0L4TypeQzRs_AKRLCr0_lF"
        | "$sSo20NSNotificationCenterC10FoundationE11addObserver2of3for5usingAbCE16ObservationTokenV7SubjectQy_m_xyq_ScMYcctAbCE17MessageIdentifierRzAbCE09MainActorL0R_0L4TypeQzRs_r0_lF"
        | "$sSo20NSNotificationCenterC10FoundationE11addObserver2of3for5usingAbCE16ObservationTokenV7SubjectQzSg_xmyxScMYcctAbCE16MainActorMessageRzAKRLClF" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_swift_nc_add_observer_token as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                foundation_zero as *const () as usize
            }
        }
        // JSONEncoder.OutputFormatting
        "$s10Foundation11JSONEncoderC16OutputFormattingV10sortedKeysAEvgZ" => {
            json_sorted_keys_getter as *const () as usize
        }
        "$s10Foundation11JSONEncoderC16outputFormattingAC06OutputD0VvsTj" => {
            foundation_noop as *const () as usize
        }

        // CharacterSet
        "$s10Foundation12CharacterSetV8newlinesACvgZ" => {
            charset_newlines_getter as *const () as usize
        }
        "$s10Foundation12CharacterSetV22whitespacesAndNewlinesACvgZ" => {
            charset_ws_newlines_getter as *const () as usize
        }
        "$s10Foundation12CharacterSetV8containsySbs7UnicodeO6ScalarVF" => {
            charset_contains as *const () as usize
        }

        // Date
        "$s10Foundation4DateV11distantPastACvgZ" => date_distant_past_getter as *const () as usize,
        "$s10Foundation4DateV3nowACvgZ" => date_now as *const () as usize,
        "$s10Foundation4DateV20timeIntervalSinceNowSdvg" => {
            date_time_interval_since_now as *const () as usize
        }
        "$s10Foundation4DateV17timeIntervalSinceySdACF" => {
            date_time_interval_since as *const () as usize
        }
        "$s10Foundation4DateV1goiySbAC_ACtFZ" => date_gt as *const () as usize,
        "$s10Foundation4DateV2eeoiySbAC_ACtFZ" => date_eq as *const () as usize,

        // UUID
        "$s10Foundation4UUIDVACycfC" => uuid_init as *const () as usize,
        "$s10Foundation4UUIDV2eeoiySbAC_ACtFZ" => uuid_eq as *const () as usize,

        // IndexSet
        "$s10Foundation8IndexSetVACycfC" => index_set_init as *const () as usize,
        "$s10Foundation8IndexSetV6insertySb8inserted_Si17memberAfterInserttSiF" => {
            index_set_insert as *const () as usize
        }
        "$s10Foundation8IndexSetV7isEmptySbvg" => index_set_is_empty as *const () as usize,

        // URL
        "$s10Foundation3URLV13DirectoryHintO13inferFromPathyA2EmFWC" => {
            (&raw const URL_DIR_HINT_INFER) as usize
        }
        "$s10Foundation3URLV27applicationSupportDirectoryACvgZ" => {
            #[cfg(target_arch = "x86_64")]
            {
                swift_url_app_support_dir_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                url_application_support_dir as *const () as usize
            }
        }
        "$s10Foundation3URLV18documentsDirectoryACvgZ" => {
            #[cfg(target_arch = "x86_64")]
            {
                swift_url_documents_dir_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                url_documents_dir as *const () as usize
            }
        }
        "$s10Foundation3URLV25deletingLastPathComponentACyF" => {
            #[cfg(target_arch = "x86_64")]
            {
                swift_url_deleting_last_comp_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                url_deleting_last_path_component_inner as *const () as usize
            }
        }
        "$s10Foundation3URLV9appending4path13directoryHintACx_AC09DirectoryF0OtSyRzlF" => {
            #[cfg(target_arch = "x86_64")]
            {
                swift_url_appending_path_hint_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                url_appending_path_hint_inner as *const () as usize
            }
        }

        // Localization & String helpers
        "$s10Foundation17NSLocalizedString_9tableName6bundle5value7commentS2S_SSSgSo8NSBundleCS2StF" => {
            ns_localized_string as *const () as usize
        }
        "$s10Foundation23LocalizedStringResourceV13stringLiteralACSS_tcfC"
        | "$sSS10FoundationE17LocalizationValueV13stringLiteralACSS_tcfC"
        | "$sSS10FoundationE9localizedSSAA23LocalizedStringResourceV_tcfC" => {
            string_localized_resource_init as *const () as usize
        }
        "$sSy10FoundationE18trimmingCharacters2inSSAA12CharacterSetV_tF" => {
            string_trim_chars as *const () as usize
        }
        "$sSy10FoundationE10components11separatedBySaySSGAA12CharacterSetV_tF" => {
            string_components_separated_by_charset as *const () as usize
        }
        "$sSo7NSArrayC10FoundationE12makeIteratorAC017NSFastEnumerationD0VyF" => {
            ns_array_make_iterator as *const () as usize
        }
        "$s10Foundation25NSFastEnumerationIteratorV4nextypSgyF" => {
            ns_fast_enum_iterator_next as *const () as usize
        }
        "$sSy10FoundationE11capitalizedSSvg" => string_capitalized as *const () as usize,
        "$sSy10FoundationE23removingPercentEncodingSSSgvg" => {
            string_removing_percent_encoding as *const () as usize
        }
        "$sSy10FoundationE8containsySbqd__SyRd__lF" => string_contains as *const () as usize,
        "$sSS10FoundationE14utf16CodeUnits5countSSSPys6UInt16VG_SitcfC" => {
            string_from_utf16 as *const () as usize
        }

        // Notification & AnyHashable
        "$s10Foundation12NotificationV36_unconditionallyBridgeFromObjectiveCyACSo14NSNotificationCSgFZ" => {
            swift_notification_bridge_from_objc as *const () as usize
        }
        "$s10Foundation12NotificationV4nameSo18NSNotificationNameavg" => {
            swift_notification_name as *const () as usize
        }
        "$s10Foundation12NotificationV6objectypSgvg" => {
            swift_notification_object as *const () as usize
        }
        "$s10Foundation12NotificationV8userInfoSDys11AnyHashableVypGSgvg" => {
            swift_notification_user_info as *const () as usize
        }
        "$ss11AnyHashableVyABxcSHRzlufC" => swift_any_hashable_init as *const () as usize,
        "$ss11AnyHashableV13_rawHashValue4seedS2i_tF" => {
            swift_any_hashable_raw_hash_value as *const () as usize
        }
        "$ss11AnyHashableV9hashValueSivg" => swift_any_hashable_hash_value as *const () as usize,
        "$ss11AnyHashableV4hash4intoys6HasherVz_tF" => {
            swift_any_hashable_hash_into as *const () as usize
        }
        "$ss11AnyHashableV2eeoiySbAB_ABtFZ" => swift_any_hashable_eq as *const () as usize,

        // Numeric <-> NSNumber bridging & basic numeric conformances
        "$sSd10FoundationE19_bridgeToObjectiveCSo8NSNumberCyF" => {
            swift_number_bridge_to_objc_double as *const () as usize
        }
        "$sSf10FoundationE19_bridgeToObjectiveCSo8NSNumberCyF" => {
            swift_number_bridge_to_objc_float as *const () as usize
        }
        "$sSi10FoundationE36_unconditionallyBridgeFromObjectiveCySiSo8NSNumberCSgFZ" => {
            swift_number_from_objc_i64 as *const () as usize
        }
        "$sSf10FoundationE36_unconditionallyBridgeFromObjectiveCySfSo8NSNumberCSgFZ" => {
            swift_number_from_objc_f32 as *const () as usize
        }
        "$sSi9hashValueSivg" => swift_int_hash_value as *const () as usize,
        "$sSf9hashValueSivg" => swift_float_hash_value as *const () as usize,
        "$sSd11descriptionSSvg" => swift_double_description as *const () as usize,
        "$s12CoreGraphics14CGPathFillRuleO7windingyA2CmFWC" => {
            (&raw const URL_DIR_HINT_INFER) as usize
        }

        // Remaining Foundation overlay entries (Data, URL, AttributedString, Predicate, KVO, Combine publisher)
        "$s10Foundation13__DataStorageC5bytes6length4copy11deallocator6offsetACSvSg_SiSbySv_SitcSgSitcfc"
        | "$s10Foundation13__DataStorageC5bytes6lengthACSVSg_Sitcfc"
        | "$s10Foundation13__DataStorageC6lengthACSi_tcfc"
        | "$s10Foundation15ContiguousBytesP010withUnsafeC0yqd__qd__SWKXEKlFTj"
        | "$s10Foundation16AttributedStringV5IndexV_6withinAESgSSADV_xtcAA0bC8ProtocolRzlufC"
        | "$s10Foundation16AttributedStringV_10attributesACSS_AA18AttributeContainerVtcfC"
        | "$s10Foundation16AttributedStringVyAA0B9SubstringVxcSXRzAC5IndexV5BoundRtzluiM"
        | "$s10Foundation17URLResourceValuesV03allC0SDySo16NSURLResourceKeyaypGvg"
        | "$s10Foundation18AttributeContainerVACycfC"
        | "$s10Foundation19AttributedSubstringVy5ValueQzSgxmcAA0B9StringKeyRzluis"
        | "$s10Foundation20PredicateExpressionsO11build_Equal3lhs3rhsAC0E0Vy_xq_Gx_q_tAA0B10ExpressionRzAaJR_SQ6OutputRpzAKQy_ALRSr0_lFZ"
        | "$s10Foundation20PredicateExpressionsO13build_KeyPath4root03keyF0AC0eF0Vy_xq_Gx_sAGCy6OutputQzq_GtAA0B10ExpressionRzr0_lFZ"
        | "$s10Foundation20PredicateExpressionsO13build_flatMapyAC012OptionalFlatF0Vy_xq0_q_q1_Gx_q_AC8VariableVy_q0_GXEtAA0B10ExpressionRzAaKR_q0_Sg6OutputRtzq1_SgAMRt_r2_lFZ"
        | "$s10Foundation20PredicateExpressionsO16build_NilLiteralAC0eF0Vy_xGylFZ"
        | "$s10Foundation20PredicateExpressionsO9build_ArgyxxAA0B10ExpressionRzlFZ"
        | "$s10Foundation24NSKeyValueObservedChangeV03newC0xSgvg"
        | "$s10Foundation24NSKeyValueObservedChangeV03oldC0xSgvg"
        | "$s10Foundation3URLV18dataRepresentation10relativeTo10isAbsoluteACSgAA4DataVh_AGhSbtcfC"
        | "$s10Foundation4DataV10LargeSliceV21ensureUniqueReferenceyyF"
        | "$s10Foundation4DataV15_RepresentationO15replaceSubrange_4with5countySnySiG_SVSgSitF"
        | "$s10Foundation4DataV15_RepresentationO6append10contentsOfySW_tF"
        | "$s10Foundation4DataV4hash4intoys6HasherVz_tF"
        | "$s10Foundation4DataV5write2to7optionsyAA3URLV_So20NSDataWritingOptionsVtKF"
        | "$s10Foundation9PredicateVyACyxxQp_QPGAA08StandardB10Expression_pSb6OutputAA0bD0PRts_XPAA0B11ExpressionsO8VariableVy_xGxQpXEcfC"
        | "$sSS10FoundationE25localizedStringWithFormatyS2S_s7CVarArg_pdtFZ"
        | "$sSS10FoundationE5bytes8encodingSSSgxh_SSAAE8EncodingVtcSTRzs5UInt8V7ElementRtzlufC"
        | "$sSS10FoundationE6format_S2Sh_s7CVarArg_pdtcfC"
        | "$sSS10FoundationE9localized5table6bundle6locale7commentS2SAAE17LocalizationValueV_SSSgSo8NSBundleCSgAA6LocaleVs12StaticStringVSgtcfC"
        | "$sSo17NSKeyedUnarchiverC10FoundationE16unarchivedObject7ofClass4fromxSgxm_AC4DataVtKSo8NSObjectCRbzSo8NSCodingRzlFZ"
        | "$sSo20NSNotificationCenterC10FoundationE9publisher3for6objectAbCE9PublisherVSo0A4Namea_yXlSgtF"
        | "$sSo8NSNumberC10FoundationE14integerLiteralABSi_tcfC"
        | "$sSo8_NSRangeV10FoundationE_2inABx_q_tcSXRzSyR_SS5IndexV5BoundRtzr0_lufC"
        | "$sSy10FoundationE20replacingOccurrences2of4with7options5rangeSSqd___qd_0_So22NSStringCompareOptionsVSnySS5IndexVGSgtSyRd__SyRd_0_r0_lF"
        | "$sSy10FoundationE5range2of7optionsAB6localeSnySS5IndexVGSgqd___So22NSStringCompareOptionsVAiA6LocaleVSgtSyRd__lF" => {
            foundation_zero as *const () as usize
        }

        _ => return None,
    };
    Some(addr)
}

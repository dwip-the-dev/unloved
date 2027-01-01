//! Swift standard library, Foundation, Darwin, CoreGraphics, Dispatch,
//! Combine, and SwiftUI overlay symbols + type metadata/witness tables.

#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::ffi::{c_char, c_void};
use std::ptr;

use unloved_corefoundation::cfstring_from_str;
use unloved_darwin::resolve_libsystem_symbol;
use unloved_objc::{objc_get_class, Id};

use crate::abi::{
    intern_descriptor, intern_witness_table, swift_alloc_object, swift_retain, FullTypeMetadata,
    MetadataResponse, METADATA_KIND_ENUM, METADATA_KIND_STRUCT, VWT_BI16, VWT_BI32, VWT_BI64,
    VWT_BI8, VWT_BOOL, VWT_BRIDGE_OBJECT, VWT_EXISTENTIAL_40, VWT_NATIVE_OBJECT, VWT_PAIR64,
    VWT_VOID,
};

/// Weak/strong anchor pointed to by `__swift_FORCE_LOAD_$_swift*` symbols.
pub static SWIFT_FORCE_LOAD_ANCHOR: usize = 0;

/// Immortal empty singleton storage matching Swift ABI (`HeapObject` + count/cap = 0).
#[repr(C)]
pub struct SwiftEmptySingleton {
    pub metadata: usize,
    pub ref_counts: u64,
    pub words: [usize; 6],
}

pub static SWIFT_EMPTY_ARRAY_STORAGE: SwiftEmptySingleton = SwiftEmptySingleton {
    metadata: 0,
    ref_counts: u64::MAX,
    words: [0; 6],
};

pub static SWIFT_EMPTY_DICTIONARY_SINGLETON: SwiftEmptySingleton = SwiftEmptySingleton {
    metadata: 0,
    ref_counts: u64::MAX,
    words: [0; 6],
};

pub static SWIFT_EMPTY_SET_SINGLETON: SwiftEmptySingleton = SwiftEmptySingleton {
    metadata: 0,
    ref_counts: u64::MAX,
    words: [0; 6],
};

pub static SWIFT_ASYNC_EXTENDED_FRAME_POINTER_FLAGS: usize = 0x1000_0000_0000_0000;

// ---------------------------------------------------------------------------
// Static Type Metadata (`_$s...N`)
// ---------------------------------------------------------------------------

macro_rules! def_struct_metadata {
    ($name:ident, $vwt:expr, $kind:expr) => {
        pub static $name: FullTypeMetadata = FullTypeMetadata {
            vwt: &$vwt,
            kind: $kind,
            descriptor: ptr::null(),
            extra0: 0,
            extra1: 0,
            tail: crate::abi::SAFE_MD_TAIL,
        };
    };
}

def_struct_metadata!(MD_INT, VWT_BI64, METADATA_KIND_STRUCT);
def_struct_metadata!(MD_UINT, VWT_BI64, METADATA_KIND_STRUCT);
def_struct_metadata!(MD_INT64, VWT_BI64, METADATA_KIND_STRUCT);
def_struct_metadata!(MD_UINT64, VWT_BI64, METADATA_KIND_STRUCT);
def_struct_metadata!(MD_INT32, VWT_BI32, METADATA_KIND_STRUCT);
def_struct_metadata!(MD_UINT32, VWT_BI32, METADATA_KIND_STRUCT);
def_struct_metadata!(MD_INT16, VWT_BI16, METADATA_KIND_STRUCT);
def_struct_metadata!(MD_UINT16, VWT_BI16, METADATA_KIND_STRUCT);
def_struct_metadata!(MD_INT8, VWT_BI8, METADATA_KIND_STRUCT);
def_struct_metadata!(MD_UINT8, VWT_BI8, METADATA_KIND_STRUCT);
def_struct_metadata!(MD_BOOL, VWT_BOOL, METADATA_KIND_STRUCT);
def_struct_metadata!(MD_DOUBLE, VWT_BI64, METADATA_KIND_STRUCT);
def_struct_metadata!(MD_FLOAT, VWT_BI32, METADATA_KIND_STRUCT);
def_struct_metadata!(MD_CGFLOAT, VWT_BI64, METADATA_KIND_STRUCT);
def_struct_metadata!(MD_STRING, VWT_PAIR64, METADATA_KIND_STRUCT);
def_struct_metadata!(MD_VOID, VWT_VOID, METADATA_KIND_ENUM);
def_struct_metadata!(MD_URL, VWT_BRIDGE_OBJECT, METADATA_KIND_STRUCT);
def_struct_metadata!(MD_DATA, VWT_PAIR64, METADATA_KIND_STRUCT);
def_struct_metadata!(MD_DATE, VWT_BI64, METADATA_KIND_STRUCT);
def_struct_metadata!(MD_UUID, VWT_PAIR64, METADATA_KIND_STRUCT);
def_struct_metadata!(MD_ARRAY, VWT_BRIDGE_OBJECT, METADATA_KIND_STRUCT);
def_struct_metadata!(MD_DICTIONARY, VWT_BRIDGE_OBJECT, METADATA_KIND_STRUCT);
def_struct_metadata!(MD_SET, VWT_BRIDGE_OBJECT, METADATA_KIND_STRUCT);
def_struct_metadata!(MD_ANY_HASHABLE, VWT_EXISTENTIAL_40, METADATA_KIND_STRUCT);
def_struct_metadata!(MD_NOTIFICATION, VWT_NATIVE_OBJECT, METADATA_KIND_STRUCT);

// Generic metadata accessors (`_$s...Ma`) returning `MetadataResponse { value, state: 0 }`.
macro_rules! def_ma {
    ($fn_name:ident, $md:expr) => {
        pub extern "C" fn $fn_name(_req: usize) -> MetadataResponse {
            MetadataResponse {
                value: $md.metadata_ptr(),
                state: 0,
            }
        }
    };
}

def_ma!(ma_array, MD_ARRAY);
def_ma!(ma_dictionary, MD_DICTIONARY);
def_ma!(ma_set, MD_SET);
def_ma!(ma_url, MD_URL);
def_ma!(ma_data, MD_DATA);
def_ma!(ma_date, MD_DATE);
def_ma!(ma_uuid, MD_UUID);
def_ma!(ma_any_hashable, MD_ANY_HASHABLE);
def_ma!(ma_notification, MD_NOTIFICATION);

// Fallback metadata accessor for framework types without a dedicated overlay.
// Returns a valid metadata record (complete with value witness table) so the
// Swift runtime can complete type-layout queries during guest startup.
def_ma!(swift_generic_metadata_accessor, MD_INT);
def_ma!(ma_pointer, MD_INT);

extern "C" fn ma_optional(_request: usize, inner_md: *const c_void) -> MetadataResponse {
    let inner = inner_md as usize;
    let opt = if inner >= 0x10000 {
        crate::symbolic::wrap_optional_metadata(inner)
    } else {
        MD_INT.metadata_ptr() as usize
    };
    MetadataResponse {
        value: opt as *const c_void,
        state: 0,
    }
}

// ---------------------------------------------------------------------------
// Swift `String` & `Array` ABI Implementations (x86_64 SysV two-register ABI)
// ---------------------------------------------------------------------------

/// Two-word Swift 5 `String` value returned in `(RAX, RDX)` (`_StringObject`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SwiftString {
    pub count_and_flags: u64,
    pub object: u64,
}

/// Constructs a genuine Swift 5 `_StringObject` (small inline <=15 bytes or heap UTF-8 storage).
pub extern "C" fn swift_string_builtin_literal(
    utf8_ptr: *const u8,
    byte_count: usize,
    is_ascii: bool,
) -> SwiftString {
    let mut bytes = vec![0u8; byte_count];
    if !utf8_ptr.is_null() && byte_count > 0 {
        unsafe { ptr::copy_nonoverlapping(utf8_ptr, bytes.as_mut_ptr(), byte_count) };
    }
    swift_string_from_bytes(&bytes, is_ascii)
}

#[must_use]
pub fn swift_string_from_bytes(bytes: &[u8], is_ascii: bool) -> SwiftString {
    if bytes.len() <= 15 {
        let mut raw = [0u8; 16];
        raw[..bytes.len()].copy_from_slice(bytes);
        let first = u64::from_le_bytes(raw[0..8].try_into().unwrap());
        let tail7 = u64::from_le_bytes(raw[8..16].try_into().unwrap());
        // Small string discriminator: bit 61 (0x20) + 0xC0 small flags + len (bits 56..60).
        let discriminator = (0xE0u64 | (bytes.len() as u64)) << 56;
        let second = (tail7 & 0x00FF_FFFF_FFFF_FFFF) | discriminator;
        return SwiftString {
            count_and_flags: first,
            object: second,
        };
    }
    // Large UTF-8 immortal C-string/heap buffer layout (`_StringStorage` + null terminator).
    let buf_size = 16 + 16 + bytes.len() + 1;
    let obj = swift_alloc_object(MD_STRING.metadata_ptr(), buf_size, 7);
    if !obj.is_null() {
        unsafe {
            // +16: count/flags (8), real_cap (8), utf8 payload at +32.
            let payload_hdr = obj.cast::<u8>().add(16).cast::<u64>();
            let ascii_flag = if is_ascii { 0x8000_0000_0000_0000 } else { 0 };
            *payload_hdr = (bytes.len() as u64) | ascii_flag;
            *payload_hdr.add(1) = bytes.len() as u64;
            let dst = obj.cast::<u8>().add(32);
            ptr::copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len());
            *dst.add(bytes.len()) = 0;
        }
    }
    let flags_mask = 0x8000_0000_0000_0000u64 | (if is_ascii { 0x4000_0000_0000_0000 } else { 0 });
    SwiftString {
        count_and_flags: (bytes.len() as u64) | flags_mask,
        object: obj as u64,
    }
}

/// Extracts UTF-8 bytes from a Swift 5 `String` (`count_and_flags`, `object`).
#[must_use]
pub fn swift_string_to_rust(s: SwiftString) -> String {
    let top_byte = (s.object >> 56) as u8;
    // Small inline string (bit 61 set => (top_byte & 0x20) != 0)
    if (top_byte & 0x20) != 0 {
        let len = (top_byte & 0x0F) as usize;
        let mut buf = [0u8; 16];
        buf[0..8].copy_from_slice(&s.count_and_flags.to_le_bytes());
        buf[8..16].copy_from_slice(&(s.object & 0x00FF_FFFF_FFFF_FFFF).to_le_bytes());
        return String::from_utf8_lossy(&buf[..len.min(15)]).into_owned();
    }
    let len = (s.count_and_flags & 0x0000_FFFF_FFFF_FFFF) as usize;
    if len == 0 || len > 16 * 1024 * 1024 || s.object == 0 {
        return String::new();
    }
    let ptr_addr = s.object & 0x00FF_FFFF_FFFF_FFFF;
    if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&ptr_addr) {
        return String::new();
    }
    let ptr_raw = ptr_addr as *const u8;
    let bytes = if (s.count_and_flags & 0x8000_0000_0000_0000) != 0 {
        unsafe { std::slice::from_raw_parts(ptr_raw.add(32), len) }
    } else {
        unsafe { std::slice::from_raw_parts(ptr_raw, len) }
    };
    String::from_utf8_lossy(bytes).into_owned()
}

pub extern "C" fn swift_string_bridge_to_objc(s: SwiftString) -> Id {
    let text = swift_string_to_rust(s);
    cfstring_from_str(&text).cast_mut().cast()
}

pub extern "C" fn swift_string_uncond_bridge_from_objc(ns: Id) -> SwiftString {
    if ns.is_null() {
        return swift_string_from_bytes(b"", true);
    }
    let s = unloved_corefoundation::cfstring_to_rust(ns.cast()).unwrap_or_default();
    let is_ascii = s.is_ascii();
    swift_string_from_bytes(s.as_bytes(), is_ascii)
}

/// Calls closure `body(cstr)` with a null-terminated temporary C-string (`_$sSS11withCString...`).
pub extern "C" fn swift_string_with_cstring(
    result_buf: *mut c_void,
    body_fn: unsafe extern "C" fn(*mut c_void, *const c_char, *mut c_void),
    body_ctx: *mut c_void,
    _ret_md: *const c_void,
    str_count_and_flags: u64,
    str_obj: u64,
) {
    let s = swift_string_to_rust(SwiftString {
        count_and_flags: str_count_and_flags,
        object: str_obj,
    });
    // Preserve interior NUL bytes: `CString` rejects them, which previously
    // collapsed the whole string to an empty C string. Build a raw,
    // null-terminated buffer instead so the callee sees the full contents.
    let mut bytes = s.into_bytes();
    bytes.push(0);
    unsafe { body_fn(result_buf, bytes.as_ptr().cast(), body_ctx) };
    drop(bytes);
}

/// Return pair `(ArrayStorage*, *mut Element)` in `(RAX, RDX)` for `_$ss27_allocateUninitializedArrayySayxG_BptBwlF`.
#[repr(C)]
pub struct ArrayAllocPair {
    pub storage: *mut c_void,
    pub elements: *mut c_void,
}

pub extern "C" fn swift_allocate_uninitialized_array(
    count: usize,
    element_md: *const c_void,
) -> ArrayAllocPair {
    let stride = if element_md.is_null() {
        8
    } else {
        let vwt = unsafe {
            *element_md
                .cast::<*const crate::abi::ValueWitnessTable>()
                .offset(-1)
        };
        if vwt.is_null() {
            8
        } else {
            unsafe { (*vwt).stride.max(1) }
        }
    };
    let header_size = 32usize;
    let total = header_size + count.saturating_mul(stride).max(16);
    let obj = swift_alloc_object(MD_ARRAY.metadata_ptr(), total, 15);
    if !obj.is_null() {
        unsafe {
            // +16: count (8), capacity_and_flags (8)
            let words = obj.cast::<u8>().add(16).cast::<usize>();
            *words = count;
            *words.add(1) = count << 1;
        }
    }
    let elements = if obj.is_null() {
        ptr::null_mut()
    } else {
        unsafe { obj.cast::<u8>().add(header_size).cast::<c_void>() }
    };
    ArrayAllocPair {
        storage: obj,
        elements,
    }
}

unsafe fn deref_stdio(sym: &str) -> *mut libc::FILE {
    // `resolve_libsystem_symbol` strips a single leading `_`, while Mach-O
    // exports Darwin stdio globals as `___stdoutp` / `___stderrp` / `___stdinp`
    // (the C name `__stdoutp` plus Mach-O's extra underscore).
    let with_macho_underscore = format!("_{sym}");
    let Some(pp) =
        resolve_libsystem_symbol(&with_macho_underscore).or_else(|| resolve_libsystem_symbol(sym))
    else {
        return ptr::null_mut();
    };
    unsafe { *(pp as *const *mut libc::FILE) }
}

pub extern "C" fn swift_darwin_stdout() -> *mut libc::FILE {
    unsafe { deref_stdio("__stdoutp") }
}

pub extern "C" fn swift_darwin_stderr() -> *mut libc::FILE {
    unsafe { deref_stdio("__stderrp") }
}

pub extern "C" fn swift_darwin_stdin() -> *mut libc::FILE {
    unsafe { deref_stdio("__stdinp") }
}

pub extern "C" fn swift_double_greatest_finite_magnitude() -> f64 {
    f64::MAX
}

pub extern "C" fn swift_assertion_failure_static(
    _prefix: usize,
    _prefix_len: usize,
    _prefix_flags: u8,
    message: *const c_char,
    message_len: usize,
    _msg_flags: u8,
    file: *const c_char,
    file_len: usize,
    _file_flags: u8,
    line: usize,
    _flags: u32,
) -> ! {
    let msg_str = if !message.is_null()
        && message_len > 0
        && message_len < 4096
        && (message as usize) >= 0x10000
        && (message as usize & 0xF000_0000_0000_0000) == 0
    {
        String::from_utf8_lossy(unsafe {
            std::slice::from_raw_parts(message.cast::<u8>(), message_len)
        })
        .into_owned()
    } else {
        String::from("<swift assertion failure>")
    };
    let file_str = if !file.is_null()
        && file_len > 0
        && file_len < 1024
        && (file as usize) >= 0x10000
        && (file as usize & 0xF000_0000_0000_0000) == 0
    {
        String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(file.cast::<u8>(), file_len) })
            .into_owned()
    } else {
        String::from("<unknown>")
    };
    tracing::error!("Swift assertion failure at {file_str}:{line}: {msg_str}");
    std::process::abort();
}

pub extern "C" fn swift_assertion_failure_string(
    _prefix: usize,
    _prefix_len: usize,
    _prefix_flags: u8,
    msg_a: u64,
    msg_b: u64,
    file: *const c_char,
    file_len: usize,
    _file_flags: u8,
    line: usize,
    _flags: u32,
) -> ! {
    let msg_str = swift_string_to_rust(SwiftString {
        count_and_flags: msg_a,
        object: msg_b,
    });
    let file_str = if !file.is_null()
        && file_len > 0
        && file_len < 1024
        && (file as usize) >= 0x10000
        && (file as usize & 0xF000_0000_0000_0000) == 0
    {
        String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(file.cast::<u8>(), file_len) })
            .into_owned()
    } else {
        String::from("<unknown>")
    };
    tracing::error!("Swift assertion failure at {file_str}:{line}: {msg_str}");
    std::process::abort();
}

pub extern "C" fn swift_url_file_url_with_path(count_and_flags: u64, obj: u64) -> Id {
    let path = swift_string_to_rust(SwiftString {
        count_and_flags,
        object: obj,
    });
    let ns_path = cfstring_from_str(&path);
    let url_cls = unsafe { objc_get_class(c"NSURL".as_ptr()) };
    if !url_cls.is_null() {
        let sel = unloved_objc::sel_register_name(c"fileURLWithPath:".as_ptr());
        let imp = unloved_objc::unloved_objc_resolve_imp(url_cls.cast(), sel);
        if imp != 0 {
            let f: unsafe extern "C" fn(Id, unloved_objc::Sel, Id) -> Id =
                unsafe { std::mem::transmute(imp) };
            return unsafe { f(url_cls.cast(), sel, ns_path.cast_mut().cast()) };
        }
    }
    ns_path.cast_mut().cast()
}

pub extern "C" fn swift_url_bridge_to_objc(url_obj: Id) -> Id {
    if std::env::var_os("UNLOVED_TRACE_STRINGS").is_some() {
        let p =
            unloved_corefoundation::cf_url_copy_file_system_path(url_obj.cast_const().cast(), 0);
        let ps = unloved_corefoundation::cfstring_to_rust(p);
        eprintln!("[URL_BRIDGE_OBJC] url_obj={url_obj:p} path={ps:?}");
    }
    swift_retain(url_obj.cast()).cast()
}

#[cfg(target_arch = "x86_64")]
core::arch::global_asm!(
    r#"
    .globl unloved_swift_url_file_url_with_path_thunk
    .type unloved_swift_url_file_url_with_path_thunk, @function
unloved_swift_url_file_url_with_path_thunk:
    push rbx
    mov rbx, rax
    call {inner_init}
    test rbx, rbx
    je 1f
    mov [rbx], rax
    mov qword ptr [rbx + 8], 0
1:
    xor edx, edx
    pop rbx
    ret

    .globl unloved_swift_url_bridge_to_objc_thunk
    .type unloved_swift_url_bridge_to_objc_thunk, @function
unloved_swift_url_bridge_to_objc_thunk:
    mov rdi, [r13]
    jmp {inner_bridge}
    "#,
    inner_init = sym swift_url_file_url_with_path,
    inner_bridge = sym swift_url_bridge_to_objc,
);

#[cfg(target_arch = "x86_64")]
extern "C" {
    fn unloved_swift_url_file_url_with_path_thunk();
    fn unloved_swift_url_bridge_to_objc_thunk();
}

pub extern "C" fn swift_date_now() -> f64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    unsafe { libc::clock_gettime(libc::CLOCK_REALTIME, &raw mut ts) };
    // Apple Cocoa epoch (`2001-01-01T00:00:00Z`) offset from Unix epoch.
    const APPLE_EPOCH_OFFSET: f64 = 978_307_200.0;
    (ts.tv_sec as f64) + (ts.tv_nsec as f64) * 1e-9 - APPLE_EPOCH_OFFSET
}

pub extern "C" fn swift_date_time_interval_since_1970(apple_secs: f64) -> f64 {
    apple_secs + 978_307_200.0
}

pub extern "C" fn swift_string_utf8_cstring(count_and_flags: u64, obj: u64) -> *mut c_void {
    let text = swift_string_to_rust(SwiftString {
        count_and_flags,
        object: obj,
    });
    let bytes = text.as_bytes();
    let header_size = 32usize;
    let total = header_size + bytes.len() + 1;
    let storage = swift_alloc_object(MD_ARRAY.metadata_ptr(), total, 7);
    if !storage.is_null() {
        unsafe {
            let words = storage.cast::<u8>().add(16).cast::<usize>();
            *words = bytes.len() + 1;
            *words.add(1) = (bytes.len() + 1) << 1;
            let dst = storage.cast::<u8>().add(header_size);
            ptr::copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len());
            *dst.add(bytes.len()) = 0;
        }
    }
    storage
}

pub extern "C" fn swift_array_append(
    _new_element: *const c_void,
    _self_array: *mut *mut c_void,
    _element_md: *const c_void,
) {
    // Minimal safe boundary: full copy-on-write growth requires element VWT layout + reallocation.
    // Do not corrupt guest memory.
    tracing::debug!("swift_array_append invoked");
}

#[unsafe(naked)]
pub extern "C" fn swift_indexing_iterator_make() {
    // Swift `swiftcc`: indirect return in `rax`, `self` in `r13`, `Self` metadata in `rdi`, witness in `rsi`.
    std::arch::naked_asm!(
        "mov rdx, rdi",
        "mov rcx, rsi",
        "mov rdi, rax",
        "mov rsi, r13",
        "jmp {impl_fn}",
        impl_fn = sym swift_indexing_iterator_make_impl,
    );
}

extern "C" fn swift_indexing_iterator_make_impl(
    out_iter: *mut c_void,
    _collection: *const c_void,
    _self_md: *const c_void,
    _witness: *const c_void,
) {
    if !out_iter.is_null() && (out_iter as usize) >= 0x10000 {
        unsafe {
            let words = out_iter.cast::<usize>();
            *words = 0;
            *words.add(1) = 0;
        }
    }
}

#[unsafe(naked)]
pub extern "C" fn swift_indexing_iterator_next() {
    // Swift `swiftcc`: indirect return `Optional<Element>*` in `rax`, `inout self` in `r13`, `Self` metadata in `rdi`.
    std::arch::naked_asm!(
        "mov rdx, rdi",
        "mov rdi, rax",
        "mov rsi, r13",
        "jmp {impl_fn}",
        impl_fn = sym swift_indexing_iterator_next_impl,
    );
}

extern "C" fn swift_indexing_iterator_next_impl(
    out_opt: *mut c_void,
    _iter: *mut c_void,
    element_md: *const c_void,
) {
    if out_opt.is_null() || (out_opt as usize) < 0x10000 {
        return;
    }
    // Zero the payload first so callers that treat `0` as empty stay safe.
    unsafe {
        *out_opt.cast::<usize>() = 0;
    }
    // Properly encode `.none` using the element's ValueWitnessTable when available.
    if !element_md.is_null() && (element_md as usize) >= 0x10000 {
        let vwt_ptr = unsafe { *(element_md.cast::<usize>().sub(1)) };
        if vwt_ptr >= 0x10000 {
            let vwt = vwt_ptr as *const usize;
            let store_tag_fn = unsafe { *vwt.add(7) }; // storeEnumTagSinglePayload at offset +0x38? Wait: index 7 is flags? No:
                                                       // Standard Swift 5 VWT layout (12 words = 96 bytes):
                                                       // 0: initializeBufferWithCopyOfBuffer, 1: destroy, 2: initializeWithCopy,
                                                       // 3: assignWithCopy, 4: initializeWithTake, 5: assignWithTake,
                                                       // 6: getEnumTagSinglePayload, 7: storeEnumTagSinglePayload,
                                                       // 8: size, 9: stride, 10: flags, 11: extraInhabitantCount.
            let _ = store_tag_fn;
            if store_tag_fn >= 0x10000 {
                let f: extern "C" fn(*mut c_void, u32, u32, *const c_void) =
                    unsafe { std::mem::transmute(store_tag_fn) };
                f(out_opt, 1, 1, element_md);
            }
        }
    }
}

pub extern "C" fn swift_raw_rep_hash_value(_self_ptr: *const c_void) -> isize {
    0
}

pub extern "C" fn swift_raw_rep_raw_hash_value(seed: isize, _self_ptr: *const c_void) -> isize {
    seed
}

pub extern "C" fn swift_raw_rep_hash_into(_hasher: *mut c_void, _self_ptr: *const c_void) {}

pub extern "C" fn swift_raw_rep_eq(lhs: *const c_void, rhs: *const c_void) -> bool {
    if lhs.is_null() || rhs.is_null() {
        return false;
    }
    unsafe { *lhs.cast::<usize>() == *rhs.cast::<usize>() }
}

pub extern "C" fn swift_comparable_min(
    out_ptr: *mut c_void,
    x: *const c_void,
    y: *const c_void,
    md: *const c_void,
    _wt: *const c_void,
) {
    if out_ptr.is_null() || x.is_null() {
        return;
    }
    let size = if md.is_null() {
        8
    } else {
        let vwt = unsafe { *md.cast::<*const crate::abi::ValueWitnessTable>().offset(-1) };
        if vwt.is_null() {
            8
        } else {
            unsafe { (*vwt).size.max(1) }
        }
    };
    let pick =
        if !y.is_null() && size == 8 && (unsafe { *y.cast::<i64>() } < unsafe { *x.cast::<i64>() })
        {
            y
        } else {
            x
        };
    unsafe { ptr::copy_nonoverlapping(pick.cast::<u8>(), out_ptr.cast::<u8>(), size) };
}

pub extern "C" fn swift_get_va_list(_args: *mut c_void) -> *mut c_void {
    swift_alloc_object(MD_INT.metadata_ptr(), 32, 7)
}

pub extern "C" fn swift_sequence_reduce(
    out_ptr: *mut c_void,
    initial_result: *const c_void,
    _update_fn: *const c_void,
    _update_ctx: *mut c_void,
    _self_seq: *const c_void,
    result_md: *const c_void,
) {
    if out_ptr.is_null() || initial_result.is_null() {
        return;
    }
    let md_addr = result_md as usize;
    let size = if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&md_addr)
        || (md_addr & 7) != 0
    {
        8
    } else {
        let vwt = unsafe {
            *result_md
                .cast::<*const crate::abi::ValueWitnessTable>()
                .offset(-1)
        };
        let vwt_addr = vwt as usize;
        if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&vwt_addr)
            || (vwt_addr & 7) != 0
        {
            8
        } else {
            unsafe { (*vwt).size.clamp(1, 4096) }
        }
    };
    unsafe { ptr::copy_nonoverlapping(initial_result.cast::<u8>(), out_ptr.cast::<u8>(), size) };
}

pub extern "C" fn swift_darwin_errno() -> i32 {
    unsafe { *libc::__errno_location() }
}

pub extern "C" fn swift_posix_error_init_raw(raw: i32) -> u16 {
    if (0..=255).contains(&raw) {
        raw as u16
    } else {
        0x0100
    }
}

pub extern "C" fn swift_objc_nsobject_eq(lhs: Id, rhs: Id) -> bool {
    lhs == rhs
}

pub extern "C" fn swift_task_alloc(size: usize) -> *mut c_void {
    crate::abi::swift_slow_alloc(size.max(16), 15)
}

/// # Safety
/// `ptr_in` must have been allocated by [`swift_task_alloc`].
pub unsafe extern "C" fn swift_task_dealloc(ptr_in: *mut c_void) {
    unsafe { crate::abi::swift_slow_dealloc(ptr_in, 0, 15) };
}

pub extern "C" fn swift_task_switch(_resume_fn: *const c_void, _new_executor: usize, _arg: usize) {}

pub extern "C" fn swift_main_actor_shared() -> *mut c_void {
    static MAIN_ACTOR: usize = 0;
    (&raw const MAIN_ACTOR).cast_mut().cast()
}

pub extern "C" fn swift_dispatch_qos_unspecified() -> u64 {
    0
}

pub extern "C" fn swift_os_log_type_error() -> u8 {
    0x10 // OS_LOG_TYPE_ERROR
}

#[must_use]
pub fn resolve_overlay_symbol(normalized: &str) -> Option<usize> {
    if normalized.starts_with("_swift_FORCE_LOAD_$_") {
        return Some((&raw const SWIFT_FORCE_LOAD_ANCHOR) as usize);
    }

    let addr: usize = match normalized {
        // Immortal empty collection singletons (`__swiftEmpty*` after single `_` strip)
        "_swiftEmptyArrayStorage" | "swiftEmptyArrayStorage" => {
            (&raw const SWIFT_EMPTY_ARRAY_STORAGE) as usize
        }
        "_swiftEmptyDictionarySingleton" | "swiftEmptyDictionarySingleton" => {
            (&raw const SWIFT_EMPTY_DICTIONARY_SINGLETON) as usize
        }
        "_swiftEmptySetSingleton" | "swiftEmptySetSingleton" => {
            (&raw const SWIFT_EMPTY_SET_SINGLETON) as usize
        }

        // Swift Concurrency runtime
        "swift_async_extendedFramePointerFlags" => {
            (&raw const SWIFT_ASYNC_EXTENDED_FRAME_POINTER_FLAGS) as usize
        }
        "swift_task_alloc" => swift_task_alloc as *const () as usize,
        "swift_task_dealloc" => swift_task_dealloc as *const () as usize,
        "swift_task_switch" => swift_task_switch as *const () as usize,
        "$sScM6sharedScMvgZ" => swift_main_actor_shared as *const () as usize,

        // Darwin module overlays
        "$s6Darwin6stdoutSpySo7__sFILEVGvg" => swift_darwin_stdout as *const () as usize,
        "$s6Darwin6stderrSpySo7__sFILEVGvg" => swift_darwin_stderr as *const () as usize,
        "$s6Darwin5stdinSpySo7__sFILEVGvg" => swift_darwin_stdin as *const () as usize,
        "$s6Darwin5errnos5Int32Vvg" => swift_darwin_errno as *const () as usize,
        "$s6Darwin14POSIXErrorCodeO8rawValueACSgs5Int32V_tcfC" => {
            swift_posix_error_init_raw as *const () as usize
        }

        // ObjectiveC / Dispatch / os overlays
        "$sSo8NSObjectC10ObjectiveCE2eeoiySbAB_ABtFZ" => {
            swift_objc_nsobject_eq as *const () as usize
        }
        "$s8Dispatch0A3QoSV11unspecifiedACvgZ" => {
            swift_dispatch_qos_unspecified as *const () as usize
        }
        "$sSo13os_log_type_ta0A0E5errorABvgZ" => swift_os_log_type_error as *const () as usize,

        // Remaining FlutterMacOS stdlib functions
        "$sSS11utf8CStrings15ContiguousArrayVys4Int8VGvg" => {
            swift_string_utf8_cstring as *const () as usize
        }
        "$sSa6appendyyxnF" => swift_array_append as *const () as usize,
        "$sSlss16IndexingIteratorVyxG0B0RtzrlE04makeB0ACyF" => {
            swift_indexing_iterator_make as *const () as usize
        }
        "$ss16IndexingIteratorV4next7ElementQzSgyF" => {
            swift_indexing_iterator_next as *const () as usize
        }
        "$sSYsSHRzSH8RawValueSYRpzrlE04hashB0Sivg" => {
            swift_raw_rep_hash_value as *const () as usize
        }
        "$sSYsSHRzSH8RawValueSYRpzrlE08_rawHashB04seedS2i_tF" => {
            swift_raw_rep_raw_hash_value as *const () as usize
        }
        "$sSYsSHRzSH8RawValueSYRpzrlE4hash4intoys6HasherVz_tF" => {
            swift_raw_rep_hash_into as *const () as usize
        }
        "$ss2eeoiySbx_xtSYRzSQ8RawValueRpzlF" => swift_raw_rep_eq as *const () as usize,
        "$ss3minyxx_xtSLRzlF" => swift_comparable_min as *const () as usize,
        "$ss9getVaListys03CVaC7PointerVSays7CVarArg_pGF" => swift_get_va_list as *const () as usize,
        "$sSTsE6reduceyqd__qd___qd__qd___7ElementQztKXEtKlF" => {
            swift_sequence_reduce as *const () as usize
        }

        // Type metadata (`N`)
        "$sSiN" => MD_INT.metadata_ptr() as usize,
        "$sSuN" => MD_UINT.metadata_ptr() as usize,
        "$ss5Int64VN" => MD_INT64.metadata_ptr() as usize,
        "$ss6UInt64VN" => MD_UINT64.metadata_ptr() as usize,
        "$ss5Int32VN" => MD_INT32.metadata_ptr() as usize,
        "$ss6UInt32VN" => MD_UINT32.metadata_ptr() as usize,
        "$ss5Int16VN" => MD_INT16.metadata_ptr() as usize,
        "$ss6UInt16VN" => MD_UINT16.metadata_ptr() as usize,
        "$ss4Int8VN" => MD_INT8.metadata_ptr() as usize,
        "$ss5UInt8VN" => MD_UINT8.metadata_ptr() as usize,
        "$sSbN" => MD_BOOL.metadata_ptr() as usize,
        "$sSdN" => MD_DOUBLE.metadata_ptr() as usize,
        "$sSfN" => MD_FLOAT.metadata_ptr() as usize,
        "$s12CoreGraphics7CGFloatVN" => MD_CGFLOAT.metadata_ptr() as usize,
        "$sSSN" => MD_STRING.metadata_ptr() as usize,
        "$sytN" => MD_VOID.metadata_ptr() as usize,
        "$s10Foundation3URLVN" => MD_URL.metadata_ptr() as usize,
        "$s10Foundation4DataVN" => MD_DATA.metadata_ptr() as usize,
        "$s10Foundation4DateVN" => MD_DATE.metadata_ptr() as usize,
        "$s10Foundation4UUIDVN" => MD_UUID.metadata_ptr() as usize,
        "$ss11AnyHashableVN" => MD_ANY_HASHABLE.metadata_ptr() as usize,
        "$s10Foundation12NotificationVN" => MD_NOTIFICATION.metadata_ptr() as usize,
        // `_$sypN` is referenced as full metadata (address-point - 8); callers add 8 to reach `kind`.
        "$sypN" => (&raw const crate::abi::MD_FALLBACK_ANY) as usize,

        // Generic / type metadata accessors (`Ma`)
        "$sSaMa" => ma_array as *const () as usize,
        "$sSqMa" => ma_optional as *const () as usize,
        "$sSDMa" => ma_dictionary as *const () as usize,
        "$sShMa" => ma_set as *const () as usize,
        "$sSPMa" | "$sSpMa" | "$sSVMa" | "$sSvMa" | "$sSRMa" | "$sSrMa" => {
            ma_pointer as *const () as usize
        }
        "$s10Foundation3URLVMa" => ma_url as *const () as usize,
        "$s10Foundation4DataVMa" | "$s10Foundation4DataV8IteratorVMa" => {
            ma_data as *const () as usize
        }
        "$s10Foundation4DateVMa" => ma_date as *const () as usize,
        "$s10Foundation4UUIDVMa" => ma_uuid as *const () as usize,
        "$ss11AnyHashableVMa" => ma_any_hashable as *const () as usize,
        "$s10Foundation12NotificationVMa" => ma_notification as *const () as usize,

        // Nominal type descriptors (`Mn`)
        "$s12CoreGraphics7CGFloatVMn"
        | "$s12CoreGraphics7CGPointVMn"
        | "$s12CoreGraphics6CGSizeVMn"
        | "$s12CoreGraphics6CGRectVMn"
        | "$sSSMn"
        | "$sSiMn"
        | "$sSuMn"
        | "$sSbMn"
        | "$sSdMn"
        | "$sSfMn"
        | "$ss4Int8VMn"
        | "$ss5UInt8VMn"
        | "$ss5Int16VMn"
        | "$ss5Int32VMn"
        | "$ss5Int64VMn"
        | "$ss6UInt32VMn"
        | "$ss6UInt64VMn"
        | "$sSaMn"
        | "$sSDMn"
        | "$sShMn"
        | "$ss16IndexingIteratorVMn"
        | "$s10Foundation3URLVMn"
        | "$s10Foundation4DataVMn"
        | "$s10Foundation4DateVMn"
        | "$s10Foundation4UUIDVMn" => intern_descriptor(normalized),

        // Protocol descriptors (`Mp`), requirement descriptors (`Tq`/`Tl`), and base conformances (`Tb`)
        "$sSHMp"
        | "$sSQMp"
        | "$sSLMp"
        | "$sSYMp"
        | "$sSEMp"
        | "$sSeMp"
        | "$sSTMp"
        | "$sSlMp"
        | "$ss7CVarArgMp"
        | "$ss5ErrorMp"
        | "$ss9CodingKeyMp"
        | "$s7Combine16ObservableObjectMp"
        | "$s7SwiftUI4ViewMp"
        | "$s8RawValueSYTl"
        | "$sSHSQTb"
        | "$sSH13_rawHashValue4seedS2i_tFTq"
        | "$sSH4hash4intoys6HasherVz_tFTq"
        | "$sSH9hashValueSivgTq"
        | "$sSQ2eeoiySbx_xtFZTq"
        | "$sSY8rawValue03RawB0QzvgTq"
        | "$sSY8rawValuexSg03RawB0Qz_tcfCTq" => intern_descriptor(normalized),

        // Witness tables (`WP`) and protocol conformance descriptors (`Mc`)
        "$sSdSLsWP"
        | "$sSiSHsWP"
        | "$sSiSQsWP"
        | "$sSSSHsWP"
        | "$sSSSQsWP"
        | "$sSPyxGs7CVarArgsMc"
        | "$sSayxGSTsMc"
        | "$sSayxGSlsMc"
        | "$sSayxGSQsMc"
        | "$s10Foundation3URLVSHAAMc"
        | "$s10Foundation3URLVSQAAMc"
        | "$s10Foundation3URLVs23CustomStringConvertibleAAMc" => intern_witness_table(normalized),

        // Implemented stdlib & Foundation overlay functions
        "$sSS21_builtinStringLiteral17utf8CodeUnitCount7isASCIISSBp_BwBi1_tcfC" => {
            swift_string_builtin_literal as *const () as usize
        }
        "$sSS10FoundationE19_bridgeToObjectiveCSo8NSStringCyF" => {
            swift_string_bridge_to_objc as *const () as usize
        }
        "$sSS10FoundationE36_unconditionallyBridgeFromObjectiveCySSSo8NSStringCSgFZ" => {
            swift_string_uncond_bridge_from_objc as *const () as usize
        }
        "$sSS11withCStringyxxSPys4Int8VGKXEKlF" => swift_string_with_cstring as *const () as usize,
        "$ss27_allocateUninitializedArrayySayxG_BptBwlF" => {
            swift_allocate_uninitialized_array as *const () as usize
        }
        "$sSd23greatestFiniteMagnitudeSdvgZ" => {
            swift_double_greatest_finite_magnitude as *const () as usize
        }
        "$ss17_assertionFailure__4file4line5flagss5NeverOs12StaticStringV_A2HSus6UInt32VtF" => {
            swift_assertion_failure_static as *const () as usize
        }
        "$ss17_assertionFailure__4file4line5flagss5NeverOs12StaticStringV_SSAHSus6UInt32VtF" => {
            swift_assertion_failure_string as *const () as usize
        }
        "$s10Foundation3URLV15fileURLWithPathACSSh_tcfC" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_swift_url_file_url_with_path_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                swift_url_file_url_with_path as *const () as usize
            }
        }
        "$s10Foundation3URLV19_bridgeToObjectiveCSo5NSURLCyF" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_swift_url_bridge_to_objc_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                swift_url_bridge_to_objc as *const () as usize
            }
        }
        "$s15Synchronization5MutexVMa" => {
            crate::symbolic::swift_mutex_metadata_accessor as *const () as usize
        }
        "$s15Synchronization5MutexVMn" => (&raw const crate::symbolic::DESC_MUTEX) as usize,
        "$s10Foundation4DateVACycfC" => swift_date_now as *const () as usize,
        "$s10Foundation4DateV21timeIntervalSince1970Sdvg" => {
            swift_date_time_interval_since_1970 as *const () as usize
        }

        _ => {
            // Swift ABI *data* symbols are identified by their mangling suffix,
            // independent of the module that defines them.  These records are
            // interned by the real Swift ABI machinery; function symbols are
            // deliberately left unresolved so genuinely unimplemented calls
            // still fail loudly instead of being mistaken for data.
            if !normalized.starts_with("$s") {
                return None;
            }
            if normalized.ends_with("Mn")
                || normalized.ends_with("Mp")
                || normalized.ends_with("Tq")
                || normalized.ends_with("Tb")
                || normalized.ends_with("Tn")
            {
                return Some(intern_descriptor(normalized));
            }
            if normalized.ends_with("Mc")
                || normalized.ends_with("WP")
                || normalized.ends_with("Tl")
            {
                return Some(intern_witness_table(normalized));
            }
            if normalized.ends_with("Ma") {
                return Some(swift_generic_metadata_accessor as *const () as usize);
            }
            if normalized.ends_with("N") {
                return Some(MD_INT.metadata_ptr() as usize);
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
    fn darwin_stdio_overlays_resolve_host_streams() {
        for (sym, stream) in [
            ("___stdoutp", swift_darwin_stdout()),
            ("___stderrp", swift_darwin_stderr()),
            ("___stdinp", swift_darwin_stdin()),
        ] {
            let pp = resolve_libsystem_symbol(sym).expect("Darwin stdio symbol");
            let expected = unsafe { *(pp as *const *mut libc::FILE) };
            assert!(!stream.is_null(), "{sym} resolved to NULL");
            assert_eq!(stream, expected, "{sym} did not resolve to host stream");
        }
    }
}

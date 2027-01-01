//! Extended Swift 5/6 runtime functions, Hasher, String/Collection stdlib,
//! Dispatch queue overlay, Combine publishers, and SwiftUI property wrappers.

#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::ffi::{c_char, c_void};
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};

use unloved_corefoundation::{
    cf_boolean_get_value, cf_data_create, cf_data_get_byte_ptr, cf_data_get_length,
    cf_number_create,
};
use unloved_darwin::resolve_libsystem_symbol;
use unloved_objc::{objc_get_class, object_get_class, Id, ObjcObject};

use crate::abi::{
    swift_alloc_object, swift_dynamic_cast_objc_class, MetadataResponse, SwiftHeapObject,
    ValueWitnessTable, METADATA_KIND_CLASS, METADATA_KIND_STRUCT, VWT_BI64,
};
use crate::overlays::{
    swift_string_from_bytes, swift_string_to_rust, SwiftString, MD_ARRAY, MD_INT,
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

// ---------------------------------------------------------------------------
// Extended Swift Runtime Entrypoints
// ---------------------------------------------------------------------------

#[repr(C)]
pub struct BoxPair {
    pub object: *mut c_void,
    pub value: *mut c_void,
}

#[inline]
unsafe fn vwt_of(md: *const c_void) -> Option<&'static ValueWitnessTable> {
    if md.is_null() {
        return None;
    }
    let p = unsafe { *md.cast::<*const ValueWitnessTable>().offset(-1) };
    if p.is_null() {
        None
    } else {
        Some(unsafe { &*p })
    }
}

pub extern "C" fn swift_alloc_box(md: *const c_void) -> BoxPair {
    let (size, align_mask) = unsafe { vwt_of(md) }.map_or((8, 7), |v| {
        (v.size.clamp(8, 1 << 20), (v.flags & 0xFF) as usize)
    });
    let total = match 16usize.checked_add(size) {
        Some(v) if v <= (1 << 24) => v,
        _ => {
            return BoxPair {
                object: ptr::null_mut(),
                value: ptr::null_mut(),
            }
        }
    };
    let obj = swift_alloc_object(md, total, align_mask.max(7));
    let val = if obj.is_null() {
        ptr::null_mut()
    } else {
        unsafe { obj.cast::<u8>().add(16).cast::<c_void>() }
    };
    BoxPair {
        object: obj,
        value: val,
    }
}

pub extern "C" fn swift_init_static_object(md: *const c_void, obj: *mut c_void) -> *mut c_void {
    if !obj.is_null() {
        let hdr = obj.cast::<SwiftHeapObject>();
        unsafe {
            (*hdr).metadata = md;
            (*hdr).ref_counts = AtomicU64::new(u64::MAX);
        }
    }
    obj
}

#[cfg(target_arch = "x86_64")]
core::arch::global_asm!(
    r#"
    .globl unloved_swift_raw_representable_init_thunk
    .type unloved_swift_raw_representable_init_thunk, @function
unloved_swift_raw_representable_init_thunk:
    test rdx, rdx
    je 1f
    mov r11, [rdx + 16]
    test r11, r11
    je 1f
    jmp r11
1:
    ret
    "#
);

#[cfg(target_arch = "x86_64")]
extern "C" {
    fn unloved_swift_raw_representable_init_thunk();
}

pub extern "C" fn swift_set_deallocating(_obj: *mut c_void) {}

pub extern "C" fn swift_is_uniquely_referenced_non_objc_non_null_bridge(obj: *mut c_void) -> bool {
    let raw = obj as usize;
    if raw == 0 || (raw & 0x8000_0000_0000_0000) != 0 {
        return false;
    }
    let cleaned = (raw & !0x4000_0000_0000_0007) as *const SwiftHeapObject;
    if (cleaned as usize) < 0x10000 || !crate::abi::is_addr_readable(cleaned as usize, 16) {
        return false;
    }
    let rc = unsafe { (*cleaned).ref_counts.load(Ordering::Acquire) };
    rc != u64::MAX && (rc >> 1) == 1
}

pub extern "C" fn swift_array_init_with_copy(
    dest: *mut c_void,
    src: *mut c_void,
    count: usize,
    md: *const c_void,
) {
    if dest.is_null() || src.is_null() || count == 0 {
        return;
    }
    if let Some(vwt) = unsafe { vwt_of(md) } {
        let stride = vwt.stride.max(1);
        for i in 0..count {
            let d = unsafe { dest.cast::<u8>().add(i * stride).cast::<c_void>() };
            let s = unsafe { src.cast::<u8>().add(i * stride).cast::<c_void>() };
            unsafe { (vwt.initialize_with_copy)(d, s, md) };
        }
    } else {
        unsafe { ptr::copy_nonoverlapping(src.cast::<u8>(), dest.cast::<u8>(), count * 8) };
    }
}

/// Real `swift_allocateGenericClassMetadata(description, args, pattern)`.
///
/// Allocates `(negativeSizeInWords + positiveSizeInWords) * 8` zeroed bytes
/// around the metadata address point so negative headers (`destructor`, `VWT`)
/// and positive slots (vtable, field offsets, generic arguments) never overlap
/// or smash neighboring heap chunks.
pub extern "C" fn swift_allocate_generic_class_metadata(
    description: *const c_void,
    args: *const *const c_void,
    _pattern: *const c_void,
) -> *mut c_void {
    let (mut neg_words, mut pos_words, mut generic_arg_word) = (4usize, 48usize, 10usize);
    let mut num_params = 2usize;
    let desc_addr = description as usize;
    if desc_addr >= 0x10000 && (desc_addr & 3) == 0 {
        let n = unsafe { ptr::read_unaligned((desc_addr + 0x18) as *const u32) } as usize;
        let p = unsafe { ptr::read_unaligned((desc_addr + 0x1c) as *const u32) } as usize;
        let fov = unsafe { ptr::read_unaligned((desc_addr + 0x28) as *const u32) } as usize;
        let np = unsafe { ptr::read_unaligned((desc_addr + 0x38) as *const u16) } as usize;
        if (1..=64).contains(&n) {
            neg_words = n.max(3);
        }
        if (8..=1024).contains(&p) {
            pos_words = p.max(32);
        }
        if (1..=4).contains(&np) {
            num_params = np;
        }
        if fov > num_params && fov < pos_words {
            generic_arg_word = fov - num_params;
        }
    }
    let total = neg_words + pos_words;
    let buf = Box::leak(vec![0usize; total].into_boxed_slice()).as_mut_ptr();
    unsafe {
        let md = buf.add(neg_words);
        *md.sub(1) = (&raw const crate::abi::VWT_NATIVE_OBJECT) as usize;
        *md = METADATA_KIND_CLASS;
        *md.add(6) = 0x0000_0007_0000_0040; // default InstanceSize=64, AlignMask=7
        *md.add(7) = 0x0000_0010_0000_00a0; // default ClassSize=0xa0, AddressPoint=0x10
        *md.add(8) = desc_addr;
        // Resolve and attach `SuperclassType` from `ClassDescriptor + 0x14` so
        // `objc_msgSendSuper2` on generic Swift subclasses (e.g. `FloatingPanel<Content>`)
        // walks the real Objective-C superclass chain (`NSPanel -> NSWindow`).
        if desc_addr >= 0x10000 && (desc_addr & 3) == 0 {
            let super_field = desc_addr + 0x14;
            let super_rel = ptr::read_unaligned(super_field as *const i32);
            if super_rel != 0 {
                let super_va = super_field.wrapping_add(super_rel as isize as usize);
                if super_va >= 0x10000 {
                    let super_bytes = std::slice::from_raw_parts(super_va as *const u8, 128);
                    let len = super_bytes
                        .iter()
                        .position(|&b| b == 0)
                        .unwrap_or(super_bytes.len());
                    let sbytes = &super_bytes[..len];
                    let mut outer_args = [0usize; 4];
                    let mut outer_len = 0usize;
                    if !args.is_null() {
                        for i in 0..num_params.min(4) {
                            let a = *args.add(i) as usize;
                            if (0x10000..0x0000_8000_0000_0000).contains(&a) {
                                outer_args[outer_len] = a;
                                outer_len += 1;
                            }
                        }
                    }
                    let super_cls = crate::symbolic::resolve_objc_mangled_class(sbytes)
                        .or_else(|| {
                            crate::symbolic::resolve_symbolic_type_name_with_args(
                                sbytes,
                                &outer_args[..outer_len],
                            )
                            .map(|p| p as usize)
                        })
                        .unwrap_or(0);
                    if super_cls >= 0x10000 {
                        *md.add(1) = super_cls;
                        let name_field = desc_addr + 0x08;
                        let name_rel = ptr::read_unaligned(name_field as *const i32);
                        let name_str = if name_rel != 0 {
                            let name_va = name_field.wrapping_add(name_rel as isize as usize);
                            // Bounded CStr read.
                            let mut len = 0usize;
                            while len < 4096 {
                                if !crate::abi::is_addr_readable(name_va + len, 1) {
                                    break;
                                }
                                if *(name_va as *const u8).add(len) == 0 {
                                    break;
                                }
                                len += 1;
                            }
                            if len >= 4096 {
                                "SwiftGenericClass".to_string()
                            } else {
                                let bytes = std::slice::from_raw_parts(name_va as *const u8, len);
                                String::from_utf8_lossy(bytes).into_owned()
                            }
                        } else {
                            "SwiftGenericClass".to_string()
                        };
                        unloved_objc::register_external_class_superclass(
                            md as usize,
                            &name_str,
                            super_cls,
                            64,
                        );
                    }
                }
            }
        }
        // Copy generic arguments to the exact ABI slot (`fieldOffsetVectorOffset - numParams`)
        // as well as `+0x50`/`+0x70` fallbacks when within allocation bounds.
        if !args.is_null() {
            for i in 0..num_params {
                let arg = *args.add(i) as usize;
                if (0x10000..0x0000_8000_0000_0000).contains(&arg)
                    && generic_arg_word + i < pos_words
                {
                    *md.add(generic_arg_word + i) = arg;
                }
            }
            let a0 = *args as usize;
            if (0x10000..0x0000_8000_0000_0000).contains(&a0) && *md.add(10) == 0 && pos_words > 10
            {
                *md.add(10) = a0; // +0x50
            }
        }
        md.cast::<c_void>()
    }
}

/// Real `swift_allocateGenericValueMetadata(description, args, pattern, extraDataSize)`.
pub extern "C" fn swift_allocate_generic_value_metadata(
    description: *const c_void,
    args: *const *const c_void,
    _pattern: *const c_void,
    extra_data_size: usize,
) -> *mut c_void {
    let neg_words = 2usize;
    let extra_words = extra_data_size.min(4096).div_ceil(8);
    let pos_words = (32 + extra_words).max(32);
    let total = neg_words + pos_words;
    let buf = Box::leak(vec![0usize; total].into_boxed_slice()).as_mut_ptr();
    let desc_addr = description as usize;
    let kind = if desc_addr >= 0x10000 && (desc_addr & 3) == 0 {
        let flags = unsafe { ptr::read_unaligned(desc_addr as *const u32) };
        if (flags & 0x1F) == 18 {
            crate::abi::METADATA_KIND_ENUM
        } else {
            METADATA_KIND_STRUCT
        }
    } else {
        METADATA_KIND_STRUCT
    };
    unsafe {
        let md = buf.add(neg_words);
        *md.sub(1) = (&raw const VWT_BI64) as usize;
        *md = kind;
        *md.add(1) = desc_addr;
        if !args.is_null() {
            let a0 = *args as usize;
            let a1 = *args.add(1) as usize;
            if a0 >= 0x10000 {
                *md.add(2) = a0; // +0x10
            }
            if a1 >= 0x10000 {
                *md.add(3) = a1; // +0x18
            }
        }
        md.cast::<c_void>()
    }
}

fn resolve_rel_ptr(field_addr: usize) -> usize {
    if field_addr < 0x10000 || (field_addr & 3) != 0 {
        return 0;
    }
    // SAFETY: Caller verified `field_addr` lies inside a loaded Swift descriptor.
    let rel = unsafe { ptr::read_unaligned(field_addr as *const i32) };
    if rel == 0 {
        return 0;
    }
    field_addr.wrapping_add(rel as isize as usize)
}

fn singleton_in_progress() -> &'static std::sync::Mutex<std::collections::HashSet<usize>> {
    static SET: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<usize>>> =
        std::sync::OnceLock::new();
    SET.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

/// Real `swift_getSingletonMetadata(MetadataRequest, const TypeContextDescriptor*)`.
///
/// Follows the descriptor's `SingletonMetadataInitialization` record
/// (`InitializationCache`, `IncompleteMetadata`, `CompletionFunction`), runs
/// the completion function once to compute real field offsets / `InstanceSize`,
/// and caches the completed metadata pointer in `*InitializationCache`.
pub extern "C" fn swift_get_singleton_metadata(
    _request: usize,
    description: *const c_void,
) -> MetadataResponse {
    let desc_addr = description as usize;
    if std::env::var_os("UNLOVED_TRACE_SINGLETON").is_some() {
        let flags = if desc_addr >= 0x10000 {
            unsafe { ptr::read_unaligned(desc_addr as *const u32) }
        } else {
            0
        };
        eprintln!("[SINGLETON] desc={desc_addr:#x} flags={flags:#x}");
    }
    if desc_addr >= 0x10000 && (desc_addr & 3) == 0 {
        let flags = unsafe { ptr::read_unaligned(desc_addr as *const u32) };
        let kind = flags & 0x1F;
        // MetadataInitializationMask (bits 16..18): 1 = SingletonMetadataInitialization
        let init_kind = (flags >> 16) & 0x3;
        if init_kind == 1 {
            // ClassDescriptor has extra class header fields -> SingletonInit at +0x2c
            // Struct/EnumDescriptor -> SingletonInit at +0x1c
            let init_off = match kind {
                16 => {
                    // Check HasResilientSuperclass? In Swift 5/6 flags, bit 16..18 is init_kind;
                    // standard non-resilient class singleton init is at +0x2c.
                    0x2c
                }
                17 | 18 => 0x1c,
                _ => 0,
            };
            if init_off != 0 {
                let cache_addr = resolve_rel_ptr(desc_addr + init_off);
                let incomplete_addr = resolve_rel_ptr(desc_addr + init_off + 4);
                let completion_addr = resolve_rel_ptr(desc_addr + init_off + 8);
                if std::env::var_os("UNLOVED_TRACE_SINGLETON").is_some() {
                    eprintln!("[SINGLETON] kind={kind} init_off={init_off:#x} cache={cache_addr:#x} incomplete={incomplete_addr:#x} completion={completion_addr:#x}");
                }
                if cache_addr >= 0x10000 && incomplete_addr >= 0x10000 {
                    let cached = unsafe { *(cache_addr as *const *const c_void) };
                    if std::env::var_os("UNLOVED_TRACE_SINGLETON").is_some() {
                        eprintln!("[SINGLETON] cached={cached:p}");
                    }
                    if !cached.is_null() {
                        return MetadataResponse {
                            value: cached,
                            state: 0,
                        };
                    }
                    let incomplete_ptr = incomplete_addr as *mut c_void;
                    let entered = singleton_in_progress()
                        .lock()
                        .map(|mut s| s.insert(desc_addr))
                        .unwrap_or(false);
                    if entered {
                        if completion_addr >= 0x10000 {
                            type CompletionFn = extern "C" fn(
                                *mut c_void,
                                *mut c_void,
                                *const c_void,
                            )
                                -> MetadataResponse;
                            let mut ctx = [0usize; 4];
                            let f: CompletionFn = unsafe {
                                std::mem::transmute::<usize, CompletionFn>(completion_addr)
                            };
                            let _dep = f(incomplete_ptr, ctx.as_mut_ptr().cast(), ptr::null());
                        }
                        // Some generic-class metadata leaves the +0x50 slot
                        // (generic argument / inline field offset) zeroed until
                        // completion; give it a valid pointer and keep any
                        // trailing inline field-offset slots sane.
                        if !incomplete_ptr.is_null() {
                            let base = incomplete_ptr as *mut usize;
                            if unsafe { *base.add(0x50 / 8) } == 0 {
                                unsafe {
                                    *base.add(0x50 / 8) =
                                        crate::abi::MD_FALLBACK_OBJ.metadata_ptr() as usize;
                                }
                            }
                            // Classes whose field-offset vector lives past
                            // +0x50 use the inline header area for generic
                            // metadata/witness slots; keep zero entries sane.
                            if let Some(vec) =
                                crate::abi::class_field_offsets_vector(incomplete_ptr as usize)
                            {
                                if vec != incomplete_ptr as usize + 0x50 {
                                    let mut off = 0x58usize;
                                    while off < 0x140 {
                                        let slot = unsafe { *base.add(off / 8) };
                                        if slot == 0 {
                                            unsafe {
                                                *base.add(off / 8) = 16 + (off - 0x50) / 8 * 8;
                                            }
                                        }
                                        off += 8;
                                    }
                                }
                            }
                        }
                        unsafe { *(cache_addr as *mut *const c_void) = incomplete_ptr };
                        if let Ok(mut s) = singleton_in_progress().lock() {
                            s.remove(&desc_addr);
                        }
                        return MetadataResponse {
                            value: incomplete_ptr,
                            state: 0,
                        };
                    }
                    return MetadataResponse {
                        value: incomplete_ptr,
                        state: 0,
                    };
                }
            }
        }
    }

    if std::env::var_os("UNLOVED_TRACE_SINGLETON").is_some() {
        eprintln!("[SINGLETON] fallback for {desc_addr:#x}");
    }
    let md = Box::leak(Box::new(crate::abi::FullTypeMetadata {
        vwt: &raw const VWT_BI64,
        kind: METADATA_KIND_STRUCT,
        descriptor: description,
        extra0: 0,
        extra1: 0,
        tail: crate::abi::SAFE_MD_TAIL,
    }));
    MetadataResponse {
        value: md.metadata_ptr(),
        state: 0,
    }
}

pub extern "C" fn swift_get_type_by_mangled_name_in_context_in_md_state(
    _state: usize,
    name: *const c_char,
    len: usize,
    ctx: *const c_void,
    args: *const *const c_void,
) -> *const c_void {
    crate::abi::swift_get_type_by_mangled_name_in_context(name, len, ctx, args)
}

pub extern "C" fn swift_dynamic_cast_class(
    object: *mut c_void,
    target_md: *const c_void,
) -> *mut c_void {
    swift_dynamic_cast_objc_class(object, target_md)
}

pub extern "C" fn swift_dynamic_cast_metatype(
    source_type: *const c_void,
    target_type: *const c_void,
) -> *const c_void {
    if source_type == target_type {
        source_type
    } else {
        ptr::null()
    }
}

pub extern "C" fn swift_is_class_type(md: *const c_void) -> bool {
    if md.is_null() {
        return false;
    }
    let kind = unsafe { *md.cast::<usize>() };
    kind == METADATA_KIND_CLASS || kind > 0x7FF
}

pub extern "C" fn swift_get_enum_tag_single_payload_generic(
    enum_ptr: *const c_void,
    empty_cases: u32,
    md: *const c_void,
    _get_extra: unsafe extern "C" fn(*const c_void, u32, *const c_void) -> u32,
) -> u32 {
    if let Some(vwt) = unsafe { vwt_of(md) } {
        return unsafe { (vwt.get_enum_tag_single_payload)(enum_ptr, empty_cases, md) };
    }
    0
}

pub extern "C" fn swift_store_enum_tag_single_payload_generic(
    enum_ptr: *mut c_void,
    which_case: u32,
    empty_cases: u32,
    md: *const c_void,
    _store_extra: unsafe extern "C" fn(*mut c_void, u32, u32, *const c_void),
) {
    if let Some(vwt) = unsafe { vwt_of(md) } {
        unsafe { (vwt.store_enum_tag_single_payload)(enum_ptr, which_case, empty_cases, md) };
    }
}

#[repr(C)]
pub struct SwiftErrorTriple {
    pub value: *const c_void,
    pub metadata: *const c_void,
    pub witness: *const c_void,
}

/// Real 3-arg Swift ABI: `swift_getErrorValue(err, out_scratch, out_triple)`.
pub extern "C" fn swift_get_error_value(
    error_obj: *const c_void,
    out_scratch: *mut *mut c_void,
    out_triple: *mut SwiftErrorTriple,
) {
    if !out_scratch.is_null() {
        unsafe { *out_scratch = error_obj.cast_mut() };
    }
    if !out_triple.is_null() {
        unsafe {
            (*out_triple).value = error_obj;
            (*out_triple).metadata = MD_INT.metadata_ptr();
            (*out_triple).witness =
                crate::core_extra::default_protocol_witness_table() as *const c_void;
        }
    }
}

pub extern "C" fn swift_will_throw(_error: *mut c_void) {}

pub extern "C" fn swift_get_key_path(pattern: *const c_void, args: *const c_void) -> *mut c_void {
    let obj = swift_alloc_object(MD_INT.metadata_ptr(), 32, 7);
    if !obj.is_null() {
        unsafe {
            let words = obj.cast::<usize>();
            *words.add(2) = pattern as usize;
            *words.add(3) = args as usize;
        }
    }
    obj
}

pub extern "C" fn swift_report_unimplemented_initializer(
    class_name: *const c_char,
    class_len: usize,
    init_name: *const c_char,
    init_len: usize,
    file: *const c_char,
    file_len: usize,
    line: usize,
    _col: usize,
) -> ! {
    let c = if !class_name.is_null() {
        String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(class_name.cast(), class_len) })
            .into_owned()
    } else {
        "<class>".into()
    };
    let i = if !init_name.is_null() {
        String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(init_name.cast(), init_len) })
            .into_owned()
    } else {
        "<init>".into()
    };
    let f = if !file.is_null() {
        String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(file.cast(), file_len) })
            .into_owned()
    } else {
        "<file>".into()
    };
    tracing::error!("Swift unimplemented initializer {c}.{i} at {f}:{line}");
    std::process::abort();
}

pub extern "C" fn swift_is_os_version_at_least(
    major: isize,
    minor: isize,
    patch: isize,
    _var_major: isize,
    _var_minor: isize,
    _var_patch: isize,
) -> bool {
    let host = (14isize, 5isize, 0isize);
    host >= (major, minor, patch)
}

// ---------------------------------------------------------------------------
// Hasher (FNV-1a 64-bit)
// ---------------------------------------------------------------------------

/// Swift's `swiftcc` passes `self` (a `Hasher` pointer) in `r13` for methods.
/// `Hasher(_seed:)` returns its result through `r13` (indirect result) with the
/// seed in `rdi`; `_combine` receives the value in `rdi`; `finalize` returns
/// the hash in `rax`.
#[inline]
fn is_valid_hasher_ptr(ptr: *mut u64) -> bool {
    let addr = ptr as usize;
    (0x10000..0x0000_8000_0000_0000).contains(&addr) && (addr & 7) == 0
}

pub extern "C" fn swift_hasher_init_seed_impl(seed: isize, out: *mut u64) {
    if is_valid_hasher_ptr(out) {
        unsafe { *out = 0xcbf2_9ce4_8422_2325u64 ^ (seed as u64) };
    }
}

#[unsafe(naked)]
pub extern "C" fn swift_hasher_init_seed() {
    std::arch::naked_asm!(
        "mov rsi, r13",
        "jmp {impl_fn}",
        impl_fn = sym swift_hasher_init_seed_impl,
    );
}

#[unsafe(naked)]
pub extern "C" fn swift_hasher_init_empty() {
    std::arch::naked_asm!(
        "xor edi, edi",
        "mov rsi, r13",
        "jmp {impl_fn}",
        impl_fn = sym swift_hasher_init_seed_impl,
    );
}

extern "C" fn swift_hasher_combine_impl(value: u64, hasher: *mut u64) {
    if is_valid_hasher_ptr(hasher) {
        let mut h = unsafe { *hasher };
        h ^= value;
        h = h.wrapping_mul(0x0100_0000_01b3);
        unsafe { *hasher = h };
    }
}

#[unsafe(naked)]
pub extern "C" fn swift_hasher_combine() {
    std::arch::naked_asm!(
        "mov rsi, r13",
        "jmp {impl_fn}",
        impl_fn = sym swift_hasher_combine_impl,
    );
}

pub extern "C" fn swift_hasher_combine_usize(value: usize, hasher: *mut u64) {
    swift_hasher_combine_impl(value as u64, hasher);
}

pub extern "C" fn swift_hasher_finalize_impl(hasher: *mut u64) -> isize {
    if !is_valid_hasher_ptr(hasher) {
        0
    } else {
        unsafe { *hasher as isize }
    }
}

#[unsafe(naked)]
pub extern "C" fn swift_hasher_finalize() {
    std::arch::naked_asm!(
        "mov rdi, r13",
        "jmp {impl_fn}",
        impl_fn = sym swift_hasher_finalize_impl,
    );
}

// ---------------------------------------------------------------------------
// String / Substring / Collections / Foundation Bridges
// ---------------------------------------------------------------------------

pub extern "C" fn swift_string_hash_into(hasher: *mut u64, a: u64, b: u64) {
    let s = swift_string_to_rust(SwiftString {
        count_and_flags: a,
        object: b,
    });
    for byte in s.bytes() {
        swift_hasher_combine_usize(usize::from(byte), hasher);
    }
}

pub extern "C" fn swift_string_hash_value(a: u64, b: u64) -> isize {
    let mut h = 0u64;
    swift_hasher_init_seed_impl(0, &raw mut h);
    swift_string_hash_into(&raw mut h, a, b);
    swift_hasher_finalize_impl(&raw mut h)
}

pub extern "C" fn swift_string_compare_smol_check(
    a1: u64,
    b1: u64,
    a2: u64,
    b2: u64,
    expecting: u8,
) -> bool {
    let s1 = swift_string_to_rust(SwiftString {
        count_and_flags: a1,
        object: b1,
    });
    let s2 = swift_string_to_rust(SwiftString {
        count_and_flags: a2,
        object: b2,
    });
    match expecting {
        0 => s1 == s2,
        1 => s1 < s2,
        _ => s1 == s2,
    }
}

#[unsafe(naked)]
pub extern "C" fn swift_string_append() {
    // Swift `swiftcc` passes `inout self: *mut String` in `r13`, and arg `(a, b)` in `(rdi, rsi)`.
    std::arch::naked_asm!(
        "mov rdx, r13",
        "jmp {impl_fn}",
        impl_fn = sym swift_string_append_impl,
    );
}

extern "C" fn swift_string_append_impl(a: u64, b: u64, self_str: *mut SwiftString) {
    if self_str.is_null() || (self_str as usize) < 0x10000 || (self_str as usize & 7) != 0 {
        return;
    }
    let mut cur = swift_string_to_rust(unsafe { *self_str });
    cur.push_str(&swift_string_to_rust(SwiftString {
        count_and_flags: a,
        object: b,
    }));
    let ascii = cur.is_ascii();
    unsafe { *self_str = swift_string_from_bytes(cur.as_bytes(), ascii) };
}

pub extern "C" fn swift_string_from_substring(
    a: u64,
    b: u64,
    _start: usize,
    _end: usize,
) -> SwiftString {
    SwiftString {
        count_and_flags: a,
        object: b,
    }
}

pub extern "C" fn swift_string_guts_grow(_min_cap: usize, _self_ptr: *mut c_void) {}

#[cfg(target_arch = "x86_64")]
core::arch::global_asm!(
    r#"
    .globl unloved_enc_init_raw
    .type unloved_enc_init_raw, @function
unloved_enc_init_raw:
    test rax, rax
    jz 1f
    mov [rax], rdi
1:
    ret

    .globl unloved_enc_utf8
    .type unloved_enc_utf8, @function
unloved_enc_utf8:
    test rax, rax
    jz 1f
    mov qword ptr [rax], 4
1:
    ret

    .globl unloved_enc_ascii
    .type unloved_enc_ascii, @function
unloved_enc_ascii:
    test rax, rax
    jz 1f
    mov qword ptr [rax], 1
1:
    ret

    .globl unloved_enc_latin1
    .type unloved_enc_latin1, @function
unloved_enc_latin1:
    test rax, rax
    jz 1f
    mov qword ptr [rax], 5
1:
    ret

    .globl unloved_enc_non_lossy_ascii
    .type unloved_enc_non_lossy_ascii, @function
unloved_enc_non_lossy_ascii:
    test rax, rax
    jz 1f
    mov qword ptr [rax], 7
1:
    ret

    .globl unloved_enc_utf16
    .type unloved_enc_utf16, @function
unloved_enc_utf16:
    test rax, rax
    jz 1f
    mov qword ptr [rax], 10
1:
    ret

    .globl unloved_enc_utf16be
    .type unloved_enc_utf16be, @function
unloved_enc_utf16be:
    test rax, rax
    jz 1f
    mov rcx, 0x90000100
    mov [rax], rcx
1:
    ret

    .globl unloved_enc_utf16le
    .type unloved_enc_utf16le, @function
unloved_enc_utf16le:
    test rax, rax
    jz 1f
    mov rcx, 0x94000100
    mov [rax], rcx
1:
    ret

    .globl unloved_enc_utf32
    .type unloved_enc_utf32, @function
unloved_enc_utf32:
    test rax, rax
    jz 1f
    mov rcx, 0x8c000100
    mov [rax], rcx
1:
    ret

    .globl unloved_enc_utf32be
    .type unloved_enc_utf32be, @function
unloved_enc_utf32be:
    test rax, rax
    jz 1f
    mov rcx, 0x98000100
    mov [rax], rcx
1:
    ret

    .globl unloved_enc_utf32le
    .type unloved_enc_utf32le, @function
unloved_enc_utf32le:
    test rax, rax
    jz 1f
    mov rcx, 0x9c000100
    mov [rax], rcx
1:
    ret

    .globl unloved_enc_raw_get
    .type unloved_enc_raw_get, @function
unloved_enc_raw_get:
    xor eax, eax
    test r13, r13
    jz 1f
    mov rax, [r13]
1:
    ret
    "#
);

#[cfg(target_arch = "x86_64")]
extern "C" {
    fn unloved_enc_init_raw();
    fn unloved_enc_utf8();
    fn unloved_enc_ascii();
    fn unloved_enc_latin1();
    fn unloved_enc_non_lossy_ascii();
    fn unloved_enc_utf16();
    fn unloved_enc_utf16be();
    fn unloved_enc_utf16le();
    fn unloved_enc_utf32();
    fn unloved_enc_utf32be();
    fn unloved_enc_utf32le();
    fn unloved_enc_raw_get();
}

extern "C" fn swift_string_encoding_eq(a: *const usize, b: *const usize) -> bool {
    let av = if !a.is_null() && crate::abi::is_addr_readable(a as usize, 8) {
        unsafe { *a }
    } else {
        0
    };
    let bv = if !b.is_null() && crate::abi::is_addr_readable(b as usize, 8) {
        unsafe { *b }
    } else {
        0
    };
    av == bv
}

extern "C" fn swift_available_string_encodings() -> *mut c_void {
    const ENCODINGS: [usize; 10] = [
        4,           // UTF-8
        1,           // ASCII
        5,           // ISO Latin 1
        7,           // Non-lossy ASCII
        10,          // UTF-16
        0x9000_0100, // UTF-16 BE
        0x9400_0100, // UTF-16 LE
        0x8c00_0100, // UTF-32
        0x9800_0100, // UTF-32 BE
        0x9c00_0100, // UTF-32 LE
    ];
    let storage = crate::network_and_ui::swift_array_allocate_buffer_uninitialized(
        ENCODINGS.len() as isize,
        crate::overlays::MD_UINT.metadata_ptr(),
    );
    if storage.is_null() {
        return (&raw const crate::overlays::SWIFT_EMPTY_ARRAY_STORAGE) as *mut c_void;
    }
    unsafe {
        *storage.cast::<usize>().add(2) = ENCODINGS.len(); // +0x10 count
        let elems = storage.cast::<u8>().add(0x20).cast::<usize>();
        for (i, &enc) in ENCODINGS.iter().enumerate() {
            *elems.add(i) = enc;
        }
    }
    storage
}

extern "C" fn swift_string_encoding_localized_name(enc_ptr: *const usize) -> SwiftString {
    let raw = if !enc_ptr.is_null() && crate::abi::is_addr_readable(enc_ptr as usize, 8) {
        unsafe { *enc_ptr }
    } else {
        4
    };
    let name = match raw {
        1 => "Western (ASCII)",
        4 => "Unicode (UTF-8)",
        5 => "Western (ISO Latin 1)",
        7 => "Non-lossy ASCII",
        10 => "Unicode (UTF-16)",
        0x9000_0100 => "Unicode (UTF-16BE)",
        0x9400_0100 => "Unicode (UTF-16LE)",
        0x8c00_0100 => "Unicode (UTF-32)",
        0x9800_0100 => "Unicode (UTF-32BE)",
        0x9c00_0100 => "Unicode (UTF-32LE)",
        _ => "Unknown",
    };
    swift_string_from_bytes(name.as_bytes(), true)
}

pub extern "C" fn swift_string_encoding_utf8() -> usize {
    4 // NSUTF8StringEncoding
}

pub extern "C" fn swift_string_data_using(
    _encoding: usize,
    _lossy: bool,
    a: u64,
    b: u64,
) -> PairUsize {
    let s = swift_string_to_rust(SwiftString {
        count_and_flags: a,
        object: b,
    });
    let bytes = s.as_bytes();
    let cf = unsafe { cf_data_create(ptr::null(), bytes.as_ptr(), bytes.len() as isize) };
    PairUsize {
        a: cf as usize,
        b: 0,
    }
}

pub extern "C" fn swift_string_init_data_encoding(
    data_a: usize,
    _data_b: usize,
    _enc: usize,
) -> SwiftString {
    eprintln!("[INITDATA] data_a={:x} enc={}", data_a, _enc);
    let ptr_in = data_a as *const c_void;
    if !ptr_in.is_null() {
        let len = cf_data_get_length(ptr_in).max(0) as usize;
        let bp = cf_data_get_byte_ptr(ptr_in);
        if !bp.is_null() && len > 0 {
            let bytes = unsafe { std::slice::from_raw_parts(bp, len) };
            let is_ascii = bytes.is_ascii();
            return swift_string_from_bytes(bytes, is_ascii);
        }
    }
    swift_string_from_bytes(b"", true)
}

pub extern "C" fn swift_string_bridge_opt_objc(ns: Id, out_opt: *mut SwiftString) {
    if out_opt.is_null() {
        return;
    }
    if ns.is_null() {
        unsafe {
            *out_opt = SwiftString {
                count_and_flags: 0,
                object: 0,
            }
        };
        return;
    }
    let s = unloved_corefoundation::cfstring_to_rust(ns.cast()).unwrap_or_default();
    let ascii = s.is_ascii();
    unsafe { *out_opt = swift_string_from_bytes(s.as_bytes(), ascii) };
}

pub extern "C" fn swift_string_cond_bridge_objc(ns: Id, out_opt: *mut SwiftString) -> bool {
    if ns.is_null() {
        return false;
    }
    swift_string_bridge_opt_objc(ns, out_opt);
    true
}

pub extern "C" fn swift_storage_alloc(cap: usize) -> *mut c_void {
    crate::network_and_ui::alloc_dict_storage(cap)
}

pub extern "C" fn swift_set_storage_alloc(cap: usize) -> *mut c_void {
    crate::network_and_ui::alloc_set_storage(cap, ptr::null())
}

pub extern "C" fn swift_array_adopt_storage(storage: *mut c_void, count: usize) -> PairPtr {
    if !storage.is_null() {
        unsafe {
            let words = storage.cast::<u8>().add(16).cast::<usize>();
            *words = count;
            *words.add(1) = count << 1;
        }
    }
    let elems = if storage.is_null() {
        ptr::null_mut()
    } else {
        unsafe { storage.cast::<u8>().add(32).cast::<c_void>() }
    };
    PairPtr {
        a: storage,
        b: elems,
    }
}

pub extern "C" fn swift_bool_bridge_to_objc(val: bool) -> Id {
    let v: i8 = i8::from(val);
    let cf = unsafe {
        cf_number_create(
            ptr::null(),
            1, /* kCFNumberSInt8Type */
            (&raw const v).cast(),
        )
    };
    cf.cast_mut().cast()
}

#[unsafe(naked)]
pub extern "C" fn swift_bridge_any_object_to_any() {
    // Swift `swiftcc`: indirect return `Any*` (32 bytes) in `rax`, `object: AnyObject?` in `rdi`.
    std::arch::naked_asm!(
        "mov rsi, rdi",
        "mov rdi, rax",
        "jmp {impl_fn}",
        impl_fn = sym swift_bridge_any_object_to_any_impl,
    );
}

extern "C" fn swift_bridge_any_object_to_any_impl(out_any: *mut usize, object: *mut c_void) {
    if out_any.is_null() || (out_any as usize) < 0x10000 {
        return;
    }
    if object.is_null() {
        unsafe {
            *out_any = 0;
            *out_any.add(1) = 0;
            *out_any.add(2) = 0;
            *out_any.add(3) = 0;
        }
        return;
    }
    let addr = object as usize;
    let md = if let Some(real_md) = crate::abi::lookup_swift_value_type(addr) {
        let _ = crate::abi::swift_retain(object);
        real_md
    } else if (0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&addr) && (addr & 7) == 0 {
        let _ = unloved_objc::objc_retain(object.cast());
        crate::abi::ensure_safe_objc_any_metadata(
            unloved_objc::object_get_class(object.cast()).cast(),
        )
    } else {
        0
    };
    unsafe {
        *out_any = addr;
        *out_any.add(1) = 0;
        *out_any.add(2) = 0;
        *out_any.add(3) = md;
    }
}

pub extern "C" fn swift_bridge_anything_to_objc(
    value_ptr: *const c_void,
    meta: *const c_void,
) -> Id {
    if value_ptr.is_null() {
        return ptr::null_mut();
    }
    let meta_addr = meta as usize;
    let kind = if (0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&meta_addr)
        && (meta_addr & 7) == 0
    {
        unsafe { *meta.cast::<usize>() }
    } else {
        0
    };
    let word0 = unsafe { ptr::read_unaligned(value_ptr.cast::<usize>()) };
    if word0 == (&raw const crate::overlays::SWIFT_EMPTY_DICTIONARY_SINGLETON) as usize {
        return unloved_corefoundation::cf_dictionary_create_mutable(
            ptr::null(),
            0,
            ptr::null(),
            ptr::null(),
        )
        .cast();
    }
    if word0 == (&raw const crate::overlays::SWIFT_EMPTY_ARRAY_STORAGE) as usize {
        return unsafe {
            unloved_corefoundation::cf_array_create(ptr::null(), ptr::null(), 0, ptr::null())
        }
        .cast_mut()
        .cast();
    }
    if word0 == (&raw const crate::overlays::SWIFT_EMPTY_SET_SINGLETON) as usize {
        return unsafe {
            unloved_corefoundation::cf_array_create(ptr::null(), ptr::null(), 0, ptr::null())
        }
        .cast_mut()
        .cast();
    }
    if kind == crate::abi::METADATA_KIND_EXISTENTIAL {
        let words = value_ptr.cast::<usize>();
        let inner_md = unsafe { *words.add(3) };
        if inner_md != 0 && inner_md != meta_addr {
            return swift_bridge_anything_to_objc(value_ptr, inner_md as *const c_void);
        }
        // Fall through to inspect `word0` directly when metadata is recursive/missing.
    }
    if kind == crate::abi::METADATA_KIND_STRUCT && meta_addr >= 0x0000_0001_0000_0000 {
        if let Some(vwt) = unsafe { crate::abi::metadata_vwt(meta) } {
            if (vwt.flags & crate::abi::VWF_IS_NON_INLINE) != 0 && vwt.size > 0 && vwt.size <= 4096
            {
                let align_mask = (vwt.flags & crate::abi::VWF_ALIGNMENT_MASK) as usize;
                let offset = (16 + align_mask) & !align_mask;
                let boxed = crate::abi::swift_alloc_object(meta, offset + vwt.size, align_mask);
                if !boxed.is_null() {
                    let dst = unsafe { boxed.cast::<u8>().add(offset).cast::<c_void>() };
                    unsafe { (vwt.initialize_with_copy)(dst, value_ptr.cast_mut(), meta) };
                    crate::abi::record_swift_value_type(boxed as usize, meta_addr);
                    return boxed.cast();
                }
            }
        }
    }
    if meta == crate::overlays::MD_STRING.metadata_ptr() {
        let ss = unsafe { ptr::read_unaligned(value_ptr.cast::<SwiftString>()) };
        let text = swift_string_to_rust(ss);
        return unloved_corefoundation::cfstring_from_str(&text)
            .cast_mut()
            .cast();
    }
    if (0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&word0) && (word0 & 7) == 0 {
        let hdr = unsafe { *(word0 as *const usize) };
        if hdr == crate::overlays::MD_DICTIONARY.metadata_ptr() as usize {
            return swift_dict_bridge_to_objc(
                word0 as *const c_void,
                ptr::null(),
                ptr::null(),
                ptr::null(),
            );
        }
        let count = unsafe { *(word0 as *const usize).add(2) };
        let cap = unsafe { *(word0 as *const usize).add(3) };
        let is_swift_obj = crate::abi::is_valid_heap_object(word0 as *mut c_void)
            && unsafe { unloved_corefoundation::cf_payload_ref(word0 as *const c_void) }.is_none()
            && !unloved_objc::is_registered_class(hdr as *const unloved_objc::ObjcClass);
        let looks_like_array_storage = hdr == crate::overlays::MD_ARRAY.metadata_ptr() as usize
            || (is_swift_obj
                && hdr != crate::overlays::MD_SET.metadata_ptr() as usize
                && count <= 4096
                && cap > 0
                && (cap >> 1) >= count);
        if looks_like_array_storage {
            return crate::network_and_ui::swift_array_bridge_to_objc(word0 as *const c_void);
        }
    }
    if meta == crate::overlays::MD_BOOL.metadata_ptr() {
        let b = unsafe { *value_ptr.cast::<u8>() } != 0;
        return unloved_corefoundation::bool_singleton(b).cast_mut().cast();
    }
    if meta == crate::overlays::MD_INT.metadata_ptr()
        || meta == crate::overlays::MD_INT64.metadata_ptr()
        || meta == crate::overlays::MD_UINT.metadata_ptr()
        || meta == crate::overlays::MD_UINT64.metadata_ptr()
    {
        let v = unsafe { ptr::read_unaligned(value_ptr.cast::<i64>()) };
        return unsafe { cf_number_create(ptr::null(), 4, (&raw const v).cast()) }
            .cast_mut()
            .cast();
    }
    if meta == crate::overlays::MD_INT32.metadata_ptr()
        || meta == crate::overlays::MD_UINT32.metadata_ptr()
    {
        let v = unsafe { ptr::read_unaligned(value_ptr.cast::<i32>()) };
        return unsafe { cf_number_create(ptr::null(), 3, (&raw const v).cast()) }
            .cast_mut()
            .cast();
    }
    if meta == crate::overlays::MD_DOUBLE.metadata_ptr()
        || meta == crate::overlays::MD_CGFLOAT.metadata_ptr()
    {
        let v = unsafe { ptr::read_unaligned(value_ptr.cast::<f64>()) };
        return unsafe { cf_number_create(ptr::null(), 13, (&raw const v).cast()) }
            .cast_mut()
            .cast();
    }
    if meta == crate::overlays::MD_FLOAT.metadata_ptr() {
        let v = f64::from(unsafe { ptr::read_unaligned(value_ptr.cast::<f32>()) });
        return unsafe { cf_number_create(ptr::null(), 13, (&raw const v).cast()) }
            .cast_mut()
            .cast();
    }
    if (0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&word0) && (word0 & 7) == 0 {
        let hdr = unsafe { *(word0 as *const usize) };
        if unsafe { unloved_corefoundation::cf_payload_ref(word0 as *const c_void) }.is_none()
            && !unloved_objc::is_registered_class(hdr as *const unloved_objc::ObjcClass)
        {
            static UNKNOWN_BRIDGE_LOG: std::sync::atomic::AtomicUsize =
                std::sync::atomic::AtomicUsize::new(0);
            if UNKNOWN_BRIDGE_LOG.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 8 {
                let count = unsafe { *(word0 as *const usize).add(2) };
                let cap = unsafe { *(word0 as *const usize).add(3) };
                tracing::info!(
                    "swift_bridge_anything_to_objc fallback non-ObjC word0={word0:#x} hdr={hdr:#x} meta={meta_addr:#x} kind={kind:#x} count={count:#x} cap={cap:#x}"
                );
            }
        }
        return unloved_objc::objc_retain(word0 as Id);
    }
    ptr::null_mut()
}

pub(crate) extern "C" fn swift_dict_bridge_from_objc(
    dict: Id,
    _key_md: *const c_void,
    val_md: *const c_void,
    _key_hashable_wt: *const c_void,
) -> *mut c_void {
    if dict.is_null() {
        return (&raw const crate::overlays::SWIFT_EMPTY_DICTIONARY_SINGLETON) as *mut c_void;
    }
    let entries: Vec<(String, usize)> = match unsafe {
        unloved_corefoundation::cf_payload_ref(dict.cast())
    } {
        Some(unloved_corefoundation::CfPayload::Dictionary(map)) if !map.is_empty() => {
            map.iter().map(|(k, &v)| (k.clone(), v)).collect()
        }
        _ => {
            return (&raw const crate::overlays::SWIFT_EMPTY_DICTIONARY_SINGLETON) as *mut c_void;
        }
    };
    let val_stride = {
        let md_addr = val_md as usize;
        if (0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&md_addr)
            && (md_addr & 7) == 0
            && crate::abi::is_addr_readable(md_addr - 8, 8)
        {
            let vwt_ptr = unsafe { *val_md.cast::<usize>().offset(-1) };
            if (0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&vwt_ptr)
                && (vwt_ptr & 7) == 0
                && crate::abi::is_addr_readable(vwt_ptr, 10 * std::mem::size_of::<usize>())
            {
                let s = unsafe { *(vwt_ptr as *const usize).add(9) };
                if s == 8 || s == 16 || s == 32 {
                    s
                } else {
                    32
                }
            } else {
                32
            }
        } else {
            32
        }
    };
    let count = entries.len();
    let mut scale: u8 = 1;
    while (1usize << scale) < count * 2 {
        scale += 1;
    }
    let bucket_count = 1usize << scale;
    let mask = bucket_count - 1;
    let bitset_words = bucket_count.div_ceil(64);
    let header_bytes = 0x40 + bitset_words * 8;
    let keys_offset = (header_bytes + 15) & !15;
    let vals_offset = keys_offset + bucket_count * 16;
    let total_bytes = vals_offset + bucket_count * val_stride;

    let storage = crate::abi::swift_alloc_object(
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
        let keys_ptr = base.add(keys_offset).cast::<SwiftString>();
        let vals_base = base.add(vals_offset);
        let bitset_ptr = base.add(0x40).cast::<u64>();
        *words.add(2) = count; // +0x10: count
        *words.add(3) = (bucket_count * 3) / 4; // +0x18: load capacity
        *base.add(0x20) = scale; // +0x20: scale
        *words.add(5) = 0; // +0x28: seed
        *words.add(6) = keys_ptr as usize; // +0x30: rawKeys
        *words.add(7) = vals_base as usize; // +0x38: rawValues

        for (k, v) in entries {
            let ss = crate::overlays::swift_string_from_bytes(k.as_bytes(), k.is_ascii());
            let hash = swift_string_hash_value(ss.count_and_flags, ss.object) as usize;
            let mut bucket = hash & mask;
            loop {
                let w_idx = bucket >> 6;
                let bit = 1u64 << (bucket & 63);
                if (*bitset_ptr.add(w_idx) & bit) == 0 {
                    *bitset_ptr.add(w_idx) |= bit;
                    ptr::write(keys_ptr.add(bucket), ss);
                    let is_ptr =
                        (0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&v) && (v & 7) == 0;
                    if val_stride == 8 {
                        if is_ptr {
                            let _ = unloved_objc::objc_retain(v as Id);
                        }
                        ptr::write(vals_base.add(bucket * 8).cast::<usize>(), v);
                    } else if val_stride == 16 {
                        if is_ptr {
                            if let Some(s) =
                                unloved_corefoundation::cfstring_to_rust(v as *const c_void)
                            {
                                let vs = crate::overlays::swift_string_from_bytes(
                                    s.as_bytes(),
                                    s.is_ascii(),
                                );
                                ptr::write(vals_base.add(bucket * 16).cast::<SwiftString>(), vs);
                            } else {
                                let _ = unloved_objc::objc_retain(v as Id);
                                ptr::write(vals_base.add(bucket * 16).cast::<[usize; 2]>(), [v, 0]);
                            }
                        } else {
                            ptr::write(vals_base.add(bucket * 16).cast::<[usize; 2]>(), [v, 0]);
                        }
                    } else {
                        let md = if is_ptr {
                            let _ = unloved_objc::objc_retain(v as Id);
                            crate::abi::ensure_safe_objc_any_metadata(
                                unloved_objc::object_get_class(v as Id).cast(),
                            )
                        } else {
                            0
                        };
                        ptr::write(
                            vals_base.add(bucket * 32).cast::<[usize; 4]>(),
                            [v, 0, 0, md],
                        );
                    }
                    break;
                }
                bucket = (bucket + 1) & mask;
            }
        }
    }
    storage
}

pub(crate) extern "C" fn swift_dict_any_hashable_bridge_from_objc(dict: Id) -> *mut c_void {
    if dict.is_null() {
        return ptr::null_mut();
    }
    let entries: Vec<(String, usize)> =
        match unsafe { unloved_corefoundation::cf_payload_ref(dict.cast()) } {
            Some(unloved_corefoundation::CfPayload::Dictionary(map)) if !map.is_empty() => {
                map.iter().map(|(k, &v)| (k.clone(), v)).collect()
            }
            _ => return ptr::null_mut(),
        };
    let count = entries.len();
    let mut scale: u8 = 1;
    while (1usize << scale) < count * 2 {
        scale += 1;
    }
    let bucket_count = 1usize << scale;
    let mask = bucket_count - 1;
    let bitset_words = bucket_count.div_ceil(64);
    let header_bytes = 0x40 + bitset_words * 8;
    let keys_offset = (header_bytes + 15) & !15;
    let vals_offset = keys_offset + bucket_count * 40;
    let total_bytes = vals_offset + bucket_count * 32;

    let storage = crate::abi::swift_alloc_object(
        crate::overlays::MD_DICTIONARY.metadata_ptr(),
        total_bytes,
        7,
    );
    if storage.is_null() {
        return ptr::null_mut();
    }
    let base = storage.cast::<u8>();
    unsafe {
        ptr::write_bytes(base.add(0x10), 0, total_bytes - 0x10);
        let words = base.cast::<usize>();
        let keys_ptr = base.add(keys_offset).cast::<[u64; 5]>();
        let vals_ptr = base.add(vals_offset).cast::<[usize; 4]>();
        let bitset_ptr = base.add(0x40).cast::<u64>();
        *words.add(2) = count; // +0x10: count
        *words.add(3) = (bucket_count * 3) / 4; // +0x18: load capacity
        *base.add(0x20) = scale; // +0x20: scale
        *words.add(5) = 0; // +0x28: seed
        *words.add(6) = keys_ptr as usize; // +0x30: rawKeys
        *words.add(7) = vals_ptr as usize; // +0x38: rawValues

        let string_md = crate::overlays::MD_STRING.metadata_ptr() as u64;
        for (k, v) in entries {
            let ss = crate::overlays::swift_string_from_bytes(k.as_bytes(), k.is_ascii());
            let hash = swift_string_hash_value(ss.count_and_flags, ss.object) as usize;
            let mut bucket = hash & mask;
            loop {
                let w_idx = bucket >> 6;
                let bit = 1u64 << (bucket & 63);
                if (*bitset_ptr.add(w_idx) & bit) == 0 {
                    *bitset_ptr.add(w_idx) |= bit;
                    ptr::write(
                        keys_ptr.add(bucket),
                        [ss.count_and_flags, ss.object, 0, string_md, 0],
                    );
                    let is_ptr =
                        (0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&v) && (v & 7) == 0;
                    let md = if is_ptr {
                        let _ = unloved_objc::objc_retain(v as Id);
                        crate::abi::ensure_safe_objc_any_metadata(
                            unloved_objc::object_get_class(v as Id).cast(),
                        )
                    } else {
                        0
                    };
                    ptr::write(vals_ptr.add(bucket), [v, 0, 0, md]);
                    break;
                }
                bucket = (bucket + 1) & mask;
            }
        }
    }
    storage
}

extern "C" fn swift_dict_bridge_to_objc(
    dict: *const c_void,
    key_md: *const c_void,
    _val_md: *const c_void,
    _key_wt: *const c_void,
) -> Id {
    let out = unloved_corefoundation::cf_dictionary_create_mutable(
        ptr::null(),
        0,
        ptr::null(),
        ptr::null(),
    );
    if dict.is_null()
        || dict == (&raw const crate::overlays::SWIFT_EMPTY_DICTIONARY_SINGLETON).cast()
    {
        return out.cast();
    }
    // Check if it's already a CF dictionary box.
    if unsafe { unloved_corefoundation::cf_payload_ref(dict) }.is_some() {
        return unloved_objc::objc_retain(dict.cast_mut().cast());
    }
    let addr = dict as usize;
    if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&addr) || (addr & 7) != 0 {
        return out.cast();
    }
    let base = dict.cast::<u8>();
    let words = dict.cast::<usize>();
    let count = unsafe { *words.add(2) };
    let load_cap = unsafe { *words.add(3) };
    let scale = unsafe { *base.add(0x20) };
    let raw_keys = unsafe { *words.add(6) };
    let raw_vals = unsafe { *words.add(7) };
    let bucket_count = if (1..=16).contains(&scale) {
        1usize << scale
    } else if load_cap > 0 && load_cap.is_power_of_two() && load_cap <= 65536 {
        load_cap
    } else {
        0
    };
    if count == 0
        || bucket_count == 0
        || bucket_count > 65536
        || count > bucket_count
        || raw_keys < 0x0000_0001_0000_0000
        || raw_vals < 0x0000_0001_0000_0000
        || (raw_keys & 7) != 0
        || (raw_vals & 7) != 0
    {
        return out.cast();
    }
    let key_is_any_hashable = if !key_md.is_null() {
        unsafe { crate::abi::metadata_vwt(key_md) }
            .map(|vwt| vwt.size == 40)
            .unwrap_or(false)
    } else {
        false
    };
    let keys_ptr_16 = raw_keys as *const SwiftString;
    let keys_ptr_40 = raw_keys as *const [u64; 5];
    let vals_ptr = raw_vals as *const [usize; 4];
    let bitset_ptr = unsafe { base.add(0x40).cast::<u64>() };
    let bitset_words = bucket_count.div_ceil(64);
    for w_idx in 0..bitset_words {
        let mut word = unsafe { *bitset_ptr.add(w_idx) };
        while word != 0 {
            let bit = word.trailing_zeros() as usize;
            word &= word - 1;
            let bucket = w_idx * 64 + bit;
            if bucket >= bucket_count {
                break;
            }
            let key_str = if key_is_any_hashable {
                let slot = unsafe { ptr::read_unaligned(keys_ptr_40.add(bucket)) };
                if slot[3] == crate::overlays::MD_STRING.metadata_ptr() as u64
                    || crate::abi::swift_type_descriptor_name(slot[3] as *const c_void)
                        == Some("String")
                {
                    swift_string_to_rust(SwiftString {
                        count_and_flags: slot[0],
                        object: slot[1],
                    })
                } else {
                    continue;
                }
            } else {
                let ss = unsafe { ptr::read_unaligned(keys_ptr_16.add(bucket)) };
                swift_string_to_rust(ss)
            };
            let cf_key = unloved_corefoundation::cfstring_from_str(&key_str);
            let val_slot = unsafe { vals_ptr.add(bucket) };
            let val_md = unsafe { (*val_slot)[3] };
            let val_objc = if val_md == 0 {
                let raw_v = unsafe { (*val_slot)[0] };
                if (0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&raw_v)
                    && (raw_v & 7) == 0
                {
                    unloved_objc::objc_retain(raw_v as Id)
                } else {
                    unloved_corefoundation::cf_null_singleton() as Id
                }
            } else {
                swift_bridge_anything_to_objc(val_slot.cast(), val_md as *const c_void)
            };
            if !cf_key.is_null() && !val_objc.is_null() {
                unloved_corefoundation::cf_dictionary_set_value(
                    out,
                    cf_key.cast(),
                    val_objc.cast(),
                );
            }
        }
    }
    out.cast()
}

pub extern "C" fn swift_bridge_to_objc_passthrough(obj: *const c_void) -> Id {
    obj.cast_mut().cast()
}

#[inline]
fn untag_bridge_ptr(arr: Id) -> Id {
    let raw = arr as usize;
    if raw == 0 {
        return ptr::null_mut();
    }
    if (raw & 1) != 0 {
        arr
    } else {
        (raw & 0x00ff_ffff_ffff_fff8) as Id
    }
}

fn cocoa_array_count(arr: Id) -> isize {
    let arr = untag_bridge_ptr(arr);
    if arr.is_null() {
        return 0;
    }
    if unloved_corefoundation::is_cf_object(arr.cast()) {
        return unloved_corefoundation::cf_array_get_count(arr.cast());
    }
    let count_sel = unloved_objc::sel_register_name(c"count".as_ptr());
    let send0: extern "C" fn(Id, unloved_objc::Sel) -> isize = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    send0(arr, count_sel).max(0)
}

fn cocoa_array_object_at(arr: Id, idx: isize) -> Id {
    let arr = untag_bridge_ptr(arr);
    if arr.is_null() || idx < 0 {
        return ptr::null_mut();
    }
    if unloved_corefoundation::is_cf_object(arr.cast()) {
        let count = unloved_corefoundation::cf_array_get_count(arr.cast());
        if idx >= count {
            return ptr::null_mut();
        }
        return unloved_corefoundation::cf_array_get_value_at_index(arr.cast(), idx)
            .cast_mut()
            .cast();
    }
    let obj_at_sel = unloved_objc::sel_register_name(c"objectAtIndex:".as_ptr());
    let send1: extern "C" fn(Id, unloved_objc::Sel, isize) -> Id = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    send1(arr, obj_at_sel, idx)
}

pub extern "C" fn swift_cocoa_array_end_index(arr: Id) -> isize {
    cocoa_array_count(arr)
}

pub extern "C" fn swift_cocoa_array_subscript(idx: isize, arr: Id) -> Id {
    let elem = cocoa_array_object_at(arr, idx);
    if !elem.is_null() {
        unloved_objc::objc_retain(elem);
    }
    elem
}

pub extern "C" fn swift_cocoa_array_copy_contents(
    lower: isize,
    upper: isize,
    dest: *mut Id,
    arr: Id,
) -> *mut Id {
    if dest.is_null() || arr.is_null() || upper <= lower {
        return dest;
    }
    let count = cocoa_array_count(arr);
    let start = lower.clamp(0, count);
    let end = upper.clamp(start, count);
    let mut out = dest;
    for i in start..end {
        let elem = cocoa_array_object_at(arr, i);
        if !elem.is_null() {
            unloved_objc::objc_retain(elem);
        }
        // SAFETY: Swift provides a valid uninitialized buffer covering [lower..upper).
        unsafe {
            out.write(elem);
            out = out.add(1);
        }
    }
    out
}

extern "C" fn swift_array_create_new_buffer_anyobject_inner(
    _buffer_is_unique: u8,
    min_cap: isize,
    grow_for_append: u8,
    self_ptr: *mut usize,
) {
    if self_ptr.is_null() {
        return;
    }
    let old_raw = unsafe { *self_ptr };
    let is_cocoa = (old_raw & 0x4000_0000_0000_0001) != 0;
    let old_count = if old_raw == 0 {
        0isize
    } else if is_cocoa {
        cocoa_array_count(old_raw as Id)
    } else {
        let p = untag_bridge_ptr(old_raw as Id) as *const isize;
        if p.is_null() {
            0
        } else {
            unsafe { *p.add(2) }.max(0)
        }
    };
    let new_cap = if grow_for_append != 0 {
        min_cap.max(old_count.saturating_mul(2)).max(1)
    } else {
        min_cap.max(old_count).max(1)
    } as usize;

    let total_size = 32usize.saturating_add(new_cap.saturating_mul(8));
    let new_storage =
        crate::swift_alloc_object(crate::overlays::MD_ARRAY.metadata_ptr(), total_size, 7);
    if new_storage.is_null() {
        return;
    }
    unsafe {
        let dst_words = new_storage.cast::<usize>();
        *dst_words.add(2) = old_count as usize;
        *dst_words.add(3) = new_cap << 1;
        let dst_elems = dst_words.add(4).cast::<Id>();
        if is_cocoa {
            for i in 0..old_count {
                let elem = cocoa_array_object_at(old_raw as Id, i);
                if !elem.is_null() {
                    unloved_objc::objc_retain(elem);
                }
                dst_elems.add(i as usize).write(elem);
            }
        } else if old_raw != 0 {
            let src_ptr = untag_bridge_ptr(old_raw as Id) as *const Id;
            if !src_ptr.is_null() {
                let src_elems = src_ptr.add(4);
                for i in 0..old_count as usize {
                    let elem = *src_elems.add(i);
                    if !elem.is_null() {
                        unloved_objc::objc_retain(elem);
                    }
                    dst_elems.add(i).write(elem);
                }
            }
        }
        *self_ptr = new_storage as usize;
    }
}

/// # Safety
/// Must be called using the Swift calling convention with `r13` set to the class metadata.
#[unsafe(naked)]
pub unsafe extern "C" fn swift_array_create_new_buffer_anyobject() {
    core::arch::naked_asm!(
        "mov rcx, r13",
        "jmp {inner}",
        inner = sym swift_array_create_new_buffer_anyobject_inner,
    );
}

pub extern "C" fn swift_dispatch_queue_main() -> Id {
    resolve_libsystem_symbol("_dispatch_main_q").unwrap_or(0) as Id
}

pub extern "C" fn swift_dispatch_queue_async(
    _group: Id,
    _qos: u64,
    _flags: u64,
    _block: *const c_void,
    _self_q: Id,
) {
}

// Swift `DispatchQueue.sync(execute:)` trampoline.
//
// Swift's x86_64 ABI passes the indirect generic result in `rax`, the closure
// invoke pointer in `rdi`, a pointer to the thick-function pair in `rsi`, the
// generic metadata in `rdx` and the error-out pointer in `r12`.  The closure
// itself expects its boxed context (the `rsi` pointer) in `r13`.
#[cfg(target_arch = "x86_64")]
core::arch::global_asm!(
    ".global unloved_swift_dispatch_sync",
    ".type unloved_swift_dispatch_sync, @function",
    "unloved_swift_dispatch_sync:",
    "  push rbp",
    "  mov rbp, rsp",
    "  push r12",
    "  push r13",
    "  mov r8, rsi",
    "  mov r9, rax",
    "  mov r10, r12",
    "  mov r13, r8",
    "  mov rax, r9",
    "  mov r12, r10",
    "  call rdi",
    "  pop r13",
    "  pop r12",
    "  pop rbp",
    "  ret",
);

pub extern "C" fn swift_print(
    _items: *const c_void,
    _sep: u64,
    _sep2: u64,
    _term: u64,
    _term2: u64,
) {
}

pub extern "C" fn swift_type_name(md: *const c_void, _qualified: bool) -> SwiftString {
    if !md.is_null() && swift_is_class_type(md) {
        let cls = object_get_class(md.cast_mut().cast::<ObjcObject>());
        let _ = cls;
    }
    let _ = (
        objc_get_class,
        cf_boolean_get_value,
        MD_ARRAY.metadata_ptr(),
    );
    swift_string_from_bytes(b"UnlovedType", true)
}

pub extern "C" fn swift_noop_ret_zero() -> usize {
    0
}

pub extern "C" fn swift_combine_new_object() -> *mut c_void {
    swift_alloc_object(MD_INT.metadata_ptr(), 32, 7)
}

pub extern "C" fn swift_stub_void() {}

pub extern "C" fn swift_assertion_failure_short(
    _p: usize,
    _plen: usize,
    _pf: u8,
    msg_a: u64,
    msg_b: u64,
    _flags: u32,
) -> ! {
    let m = swift_string_to_rust(SwiftString {
        count_and_flags: msg_a,
        object: msg_b,
    });
    tracing::error!("Swift assertion failure: {m}");
    std::process::abort();
}

#[must_use]
pub fn resolve_extra_symbol(normalized: &str) -> Option<usize> {
    let addr: usize = match normalized {
        // Extended runtime
        "swift_allocBox" => swift_alloc_box as *const () as usize,
        "swift_initStaticObject" => swift_init_static_object as *const () as usize,
        "$sSY8rawValuexSg03RawB0Qz_tcfCTj" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_swift_raw_representable_init_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                swift_noop_ret_zero as *const () as usize
            }
        }
        "swift_setDeallocating" => swift_set_deallocating as *const () as usize,
        "swift_isUniquelyReferencedNonObjC_nonNull_bridgeObject" => {
            swift_is_uniquely_referenced_non_objc_non_null_bridge as *const () as usize
        }
        "swift_arrayInitWithCopy" => swift_array_init_with_copy as *const () as usize,
        "swift_allocateGenericClassMetadata" => {
            swift_allocate_generic_class_metadata as *const () as usize
        }
        "swift_allocateGenericValueMetadata" => {
            swift_allocate_generic_value_metadata as *const () as usize
        }
        "swift_getSingletonMetadata" => swift_get_singleton_metadata as *const () as usize,
        "swift_getTypeByMangledNameInContextInMetadataState" => {
            swift_get_type_by_mangled_name_in_context_in_md_state as *const () as usize
        }
        "swift_dynamicCastClass" => swift_dynamic_cast_class as *const () as usize,
        "swift_dynamicCastMetatype" => swift_dynamic_cast_metatype as *const () as usize,
        "swift_isClassType" => swift_is_class_type as *const () as usize,
        "swift_getEnumTagSinglePayloadGeneric" => {
            swift_get_enum_tag_single_payload_generic as *const () as usize
        }
        "swift_storeEnumTagSinglePayloadGeneric" => {
            swift_store_enum_tag_single_payload_generic as *const () as usize
        }
        "swift_getErrorValue" => swift_get_error_value as *const () as usize,
        "swift_willThrow" => swift_will_throw as *const () as usize,
        "swift_getKeyPath" => swift_get_key_path as *const () as usize,
        "_swift_stdlib_reportUnimplementedInitializer" => {
            swift_report_unimplemented_initializer as *const () as usize
        }
        "$ss042_stdlib_isOSVersionAtLeastOrVariantVersiondE0yBi1_Bw_BwBwBwBwBwtF" => {
            swift_is_os_version_at_least as *const () as usize
        }

        // Hasher
        "$ss6HasherV5_seedABSi_tcfC" => swift_hasher_init_seed as *const () as usize,
        "$ss6HasherVABycfC" => swift_hasher_init_empty as *const () as usize,
        "$ss6HasherV8_combineyys6UInt64VF" => swift_hasher_combine as *const () as usize,
        "$ss6HasherV8finalizeSiyF" => swift_hasher_finalize as *const () as usize,
        "$ss6HasherV8_combineyySuF" => swift_hasher_combine_usize as *const () as usize,
        "$ss6HasherV9_finalizeSiyF" => swift_hasher_finalize as *const () as usize,

        // String & Collections
        "$sSS4hash4intoys6HasherVz_tF" => swift_string_hash_into as *const () as usize,
        "$sSS9hashValueSivg" => swift_string_hash_value as *const () as usize,
        "$ss27_stringCompareWithSmolCheck__9expectingSbs11_StringGutsV_ADs01_G16ComparisonResultOtF" => {
            swift_string_compare_smol_check as *const () as usize
        }
        "$sSS6appendyySSF" => swift_string_append as *const () as usize,
        "$sSS14_fromSubstringySSSshFZ" => swift_string_from_substring as *const () as usize,
        "$sSS5index_8offsetBy07limitedC0SS5IndexVSgAE_SiAEtF"
        | "$sSs5index_8offsetBy07limitedC0SS5IndexVSgAE_SiAEtF"
        | "$sSs8distance4from2toSiSS5IndexV_AEtF"
        | "$sSSySsSnySS5IndexVGcig"
        | "$sSsySsSnySS5IndexVGcig" => swift_noop_ret_zero as *const () as usize,
        "$ss11_StringGutsV4growyySiF" => swift_string_guts_grow as *const () as usize,
        "$sSS10FoundationE8EncodingV4utf8ACvgZ" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_enc_utf8 as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                swift_string_encoding_utf8 as *const () as usize
            }
        }
        "$sSS10FoundationE8EncodingV5asciiACvgZ" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_enc_ascii as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                swift_string_encoding_utf8 as *const () as usize
            }
        }
        "$sSS10FoundationE8EncodingV9isoLatin1ACvgZ" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_enc_latin1 as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                swift_string_encoding_utf8 as *const () as usize
            }
        }
        "$sSS10FoundationE8EncodingV13nonLossyASCIIACvgZ" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_enc_non_lossy_ascii as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                swift_string_encoding_utf8 as *const () as usize
            }
        }
        "$sSS10FoundationE8EncodingV5utf16ACvgZ" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_enc_utf16 as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                swift_string_encoding_utf8 as *const () as usize
            }
        }
        "$sSS10FoundationE8EncodingV14utf16BigEndianACvgZ" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_enc_utf16be as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                swift_string_encoding_utf8 as *const () as usize
            }
        }
        "$sSS10FoundationE8EncodingV17utf16LittleEndianACvgZ" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_enc_utf16le as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                swift_string_encoding_utf8 as *const () as usize
            }
        }
        "$sSS10FoundationE8EncodingV5utf32ACvgZ" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_enc_utf32 as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                swift_string_encoding_utf8 as *const () as usize
            }
        }
        "$sSS10FoundationE8EncodingV14utf32BigEndianACvgZ" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_enc_utf32be as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                swift_string_encoding_utf8 as *const () as usize
            }
        }
        "$sSS10FoundationE8EncodingV17utf32LittleEndianACvgZ" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_enc_utf32le as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                swift_string_encoding_utf8 as *const () as usize
            }
        }
        "$sSS10FoundationE8EncodingV8rawValueACSu_tcfC" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_enc_init_raw as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                swift_noop_ret_zero as *const () as usize
            }
        }
        "$sSS10FoundationE8EncodingV8rawValueSuvg" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_enc_raw_get as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                swift_noop_ret_zero as *const () as usize
            }
        }
        "$sSS10FoundationE8EncodingV2eeoiySbAC_ACtFZ" => {
            swift_string_encoding_eq as *const () as usize
        }
        "$sSS10FoundationE24availableStringEncodingsSaySSAAE8EncodingVGvgZ" => {
            swift_available_string_encodings as *const () as usize
        }
        "$sSS10FoundationE13localizedName2ofS2SAAE8EncodingV_tFZ" => {
            swift_string_encoding_localized_name as *const () as usize
        }
        "$sSy10FoundationE4data5using20allowLossyConversionAA4DataVSgSSAAE8EncodingV_SbtF" => {
            swift_string_data_using as *const () as usize
        }
        "$sSS10FoundationE4data8encodingSSSgAA4DataVh_SSAAE8EncodingVtcfC" => {
            swift_string_init_data_encoding as *const () as usize
        }
        "$sSS10FoundationE26_forceBridgeFromObjectiveC_6resultySo8NSStringC_SSSgztFZ" => {
            swift_string_bridge_opt_objc as *const () as usize
        }
        "$sSS10FoundationE34_conditionallyBridgeFromObjectiveC_6resultSbSo8NSStringC_SSSgztFZ" => {
            swift_string_cond_bridge_objc as *const () as usize
        }
        "$sSa13_adoptStorage_5countSayxG_SpyxGts016_ContiguousArrayB0CyxGn_SitFZ" => {
            swift_array_adopt_storage as *const () as usize
        }
        "$sSa11descriptionSSvg" | "$ss9_typeName_9qualifiedSSypXp_SbtF" => {
            swift_type_name as *const () as usize
        }
        "$ss18_DictionaryStorageC8allocate8capacityAByxq_GSi_tFZ" => {
            swift_storage_alloc as *const () as usize
        }
        "$ss11_SetStorageC8allocate8capacityAByxGSi_tFZ" => {
            swift_set_storage_alloc as *const () as usize
        }
        "$ss12_ArrayBufferV18_typeCheckSlowPathyySiF"
        | "$sSlsE5first7ElementQzSgvg"
        | "$sSQ2eeoiySbx_xtFZTj"
        | "$ss10SetAlgebraPyxqd__ncSTRd__7ElementQyd__ACRtzlufCTj"
        | "$ss20_SwiftNewtypeWrapperPsSHRzSH8RawValueSYRpzrlE20_toCustomAnyHashables0hI0VSgyF"
        | "$ss23ExpressibleByNilLiteralP03nilD0xyt_tcfCTj" => swift_noop_ret_zero as *const () as usize,
        "$ss18_CocoaArrayWrapperV8endIndexSivg" => swift_cocoa_array_end_index as *const () as usize,
        "$ss18_CocoaArrayWrapperVyyXlSicig"
        | "$ss12_ArrayBufferV19_getElementSlowPathyyXlSiFyXl_Ts5" => {
            swift_cocoa_array_subscript as *const () as usize
        }
        "$sSa16_createNewBuffer14bufferIsUnique15minimumCapacity13growForAppendySb_SiSbtFyXl_Ts5" => {
            swift_array_create_new_buffer_anyobject as *const () as usize
        }
        "$ss18_CocoaArrayWrapperV13_copyContents8subRange12initializingSpyyXlGSnySiG_AFtF" => {
            swift_cocoa_array_copy_contents as *const () as usize
        }
        "$ss17_assertionFailure__5flagss5NeverOs12StaticStringV_SSs6UInt32VtF" => {
            swift_assertion_failure_short as *const () as usize
        }
        "$ss5print_9separator10terminatoryypd_S2StF" => swift_print as *const () as usize,

        // Bridging helpers
        "$sSb10FoundationE19_bridgeToObjectiveCSo8NSNumberCyF" => {
            swift_bool_bridge_to_objc as *const () as usize
        }
        "$ss018_bridgeAnyObjectToB0yypyXlSgF" => {
            swift_bridge_any_object_to_any as *const () as usize
        }
        "$ss27_bridgeAnythingToObjectiveCyyXlxlF"
        | "$ss38_bridgeAnythingNonVerbatimToObjectiveCyyXlxnlF" => {
            swift_bridge_anything_to_objc as *const () as usize
        }
        "$sSD10FoundationE36_unconditionallyBridgeFromObjectiveCySDyxq_GSo12NSDictionaryCSgFZ" => {
            swift_dict_bridge_from_objc as *const () as usize
        }
        "$sSD10FoundationE19_bridgeToObjectiveCSo12NSDictionaryCyF" => {
            swift_dict_bridge_to_objc as *const () as usize
        }
        "$sSo17NSKeyedUnarchiverC10FoundationE31unarchiveTopLevelObjectWithDatayypSgAC0I0VKFZ" => {
            swift_bridge_to_objc_passthrough as *const () as usize
        }

        // Dispatch overlay
        "$sSo17OS_dispatch_queueC8DispatchE4mainABvgZ" => {
            swift_dispatch_queue_main as *const () as usize
        }
        "$sSo17OS_dispatch_queueC8DispatchE5async5group3qos5flags7executeySo0a1_b1_F0CSg_AC0D3QoSVAC0D13WorkItemFlagsVyyXBtF" => {
            swift_dispatch_queue_async as *const () as usize
        }
        "$sSo17OS_dispatch_queueC8DispatchE4sync7executexxyKXE_tKlF" => {
            swift_dispatch_queue_sync_shim() as usize
        }
        "$sSo17OS_dispatch_queueC8DispatchE20AutoreleaseFrequencyO7inherityA2EmFWC" => {
            static AUTORELEASE_INHERIT: u32 = 0;
            (&raw const AUTORELEASE_INHERIT) as usize
        }

        // Combine & SwiftUI runtime entries used by Defaults.framework
        "$s7Combine25ObservableObjectPublisherCACycfc" => {
            swift_combine_new_object as *const () as usize
        }
        "$s7Combine25ObservableObjectPublisherC4sendyyF"
        | "$s7SwiftUI15DynamicPropertyPAAE6updateyyF" => swift_stub_void as *const () as usize,
        "$s7Combine5EmptyV19completeImmediatelyACyxq_GSb_tcfC"
        | "$s7Combine9PublisherPAAE010eraseToAnyB0AA0eB0Vy6OutputQz7FailureQzGyF"
        | "$s7Combine9PublisherPAAE3mapyAA10PublishersO3MapVy_xqd__Gqd__6OutputQzclF"
        | "$s7Combine9PublisherPAAE5merge4withAA10PublishersO9MergeManyVy_xGx_tF"
        | "$s7SwiftUI14ObservedObjectV12wrappedValueACyxGx_tcfC"
        | "$s7SwiftUI14ObservedObjectV14projectedValueAC7WrapperVyx_Gvg"
        | "$s7SwiftUI14ObservedObjectV7WrapperV13dynamicMemberAA7BindingVyqd__Gs24ReferenceWritableKeyPathCyxqd__G_tcluig"
        | "$s7SwiftUI15DynamicPropertyPAAE05_makeD02in9container11fieldOffset6inputsyAA01_cD6BufferVz_AA11_GraphValueVyqd__GSiAA01_L6InputsVztlFZ" => {
            swift_noop_ret_zero as *const () as usize
        }

        _ => return None,
    };
    Some(addr)
}

#[cfg(target_arch = "x86_64")]
extern "C" {
    fn unloved_swift_dispatch_sync();
}

#[cfg(target_arch = "x86_64")]
fn swift_dispatch_queue_sync_shim() -> *const () {
    unloved_swift_dispatch_sync as *const ()
}

#[cfg(not(target_arch = "x86_64"))]
fn swift_dispatch_queue_sync_shim() -> *const () {
    swift_noop_ret_zero as *const ()
}

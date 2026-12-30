//! Additional `libswiftCore` runtime entrypoints, ARC unowned/weak helpers,
//! metadata constructors, hashing, `String` views, `OptionSet`/`CodingKey`,
//! and collection/protocol descriptor resolution.

use std::ffi::c_void;
use std::ptr;

use crate::abi::{
    intern_descriptor, swift_alloc_object, swift_dynamic_cast_objc_class, swift_release,
    swift_retain, swift_weak_assign, swift_weak_load_strong, swift_weak_take_strong,
    FullTypeMetadata, MetadataResponse, METADATA_KIND_ENUM, METADATA_KIND_EXISTENTIAL,
    METADATA_KIND_FUNCTION, METADATA_KIND_OPAQUE, METADATA_KIND_TUPLE, SAFE_MD_TAIL, VWT_ANY,
    VWT_BI64, VWT_NATIVE_OBJECT,
};
use crate::overlays::{swift_string_builtin_literal, swift_string_to_rust, SwiftString};

/// `swift_isaMask`: mask for Swift tagged pointers on x86_64 non-pointer-ISA linux compatibility mode.
static SWIFT_ISA_MASK: usize = 0x0000_7fff_ffff_fff8;

static MD_TUPLE_GENERIC: FullTypeMetadata = FullTypeMetadata {
    vwt: &raw const VWT_ANY,
    kind: METADATA_KIND_TUPLE,
    descriptor: ptr::null(),
    extra0: 0,
    extra1: 0,
    tail: SAFE_MD_TAIL,
};

static MD_FUNCTION_GENERIC: FullTypeMetadata = FullTypeMetadata {
    vwt: &raw const VWT_BI64,
    kind: METADATA_KIND_FUNCTION,
    descriptor: ptr::null(),
    extra0: 0,
    extra1: 0,
    tail: SAFE_MD_TAIL,
};

static MD_EXISTENTIAL_GENERIC: FullTypeMetadata = FullTypeMetadata {
    vwt: &raw const VWT_ANY,
    kind: METADATA_KIND_EXISTENTIAL,
    descriptor: ptr::null(),
    extra0: 0,
    extra1: 0,
    tail: SAFE_MD_TAIL,
};

static MD_OPAQUE_GENERIC: FullTypeMetadata = FullTypeMetadata {
    vwt: &raw const VWT_ANY,
    kind: METADATA_KIND_OPAQUE,
    descriptor: ptr::null(),
    extra0: 0,
    extra1: 0,
    tail: SAFE_MD_TAIL,
};

static MD_ENUM_GENERIC: FullTypeMetadata = FullTypeMetadata {
    vwt: &raw const VWT_BI64,
    kind: METADATA_KIND_ENUM,
    descriptor: ptr::null(),
    extra0: 0,
    extra1: 0,
    tail: SAFE_MD_TAIL,
};

// ---------------------------------------------------------------------------
// ARC unowned / weak / uniqueness helpers
// ---------------------------------------------------------------------------

extern "C" fn swift_unowned_retain(obj: *mut c_void) -> *mut c_void {
    swift_retain(obj)
}

extern "C" fn swift_unowned_release(obj: *mut c_void) {
    swift_release(obj);
}

extern "C" fn swift_unowned_retain_strong(obj: *mut c_void) -> *mut c_void {
    swift_retain(obj)
}

unsafe extern "C" fn swift_weak_copy_assign(dest: *mut usize, src: *const usize) -> *mut usize {
    if dest.is_null() || src.is_null() {
        return dest;
    }
    let val = unsafe { swift_weak_load_strong(src) };
    let res = unsafe { swift_weak_assign(dest, val) };
    swift_release(val);
    res
}

unsafe extern "C" fn swift_weak_take_assign(dest: *mut usize, src: *mut usize) -> *mut usize {
    if dest.is_null() || src.is_null() {
        return dest;
    }
    let val = unsafe { swift_weak_take_strong(src) };
    let res = unsafe { swift_weak_assign(dest, val) };
    swift_release(val);
    res
}

unsafe extern "C" fn swift_weak_take_init(dest: *mut usize, src: *mut usize) -> *mut usize {
    if dest.is_null() || src.is_null() {
        return dest;
    }
    unsafe {
        *dest = *src;
        *src = 0;
    }
    dest
}

extern "C" fn swift_is_uniquely_referenced_non_null_bridge(obj: *mut c_void) -> bool {
    // Returning false forces copy-on-write on shared buffers (always memory-safe).
    let _ = obj;
    false
}

extern "C" fn swift_dynamic_cast_unknown_class(
    obj: *mut c_void,
    target_type: *const c_void,
) -> *mut c_void {
    swift_dynamic_cast_objc_class(obj.cast(), target_type.cast()).cast()
}

extern "C" fn swift_dynamic_cast_objc_protocol_conditional(
    obj: *mut c_void,
    _num_protocols: usize,
    _protocols: *const *const c_void,
) -> *mut c_void {
    obj
}

// ---------------------------------------------------------------------------
// Metadata & conformance runtime entrypoints
// ---------------------------------------------------------------------------

extern "C" fn swift_get_tuple_metadata(
    _request: usize,
    _flags: usize,
    _num_elements: usize,
    _elements: *const *const c_void,
    _labels: *const u8,
    _proposed_witness: *const c_void,
) -> MetadataResponse {
    MetadataResponse {
        value: MD_TUPLE_GENERIC.metadata_ptr(),
        state: 0,
    }
}

extern "C" fn swift_get_tuple_metadata3(
    _request: usize,
    _e0: *const c_void,
    _e1: *const c_void,
    _e2: *const c_void,
    _labels: *const u8,
    _proposed_witness: *const c_void,
) -> MetadataResponse {
    MetadataResponse {
        value: MD_TUPLE_GENERIC.metadata_ptr(),
        state: 0,
    }
}

extern "C" fn swift_get_function_metadata() -> *const c_void {
    MD_FUNCTION_GENERIC.metadata_ptr()
}

extern "C" fn swift_get_existential_metadata() -> *const c_void {
    MD_EXISTENTIAL_GENERIC.metadata_ptr()
}

extern "C" fn swift_get_opaque_metadata() -> MetadataResponse {
    MetadataResponse {
        value: MD_OPAQUE_GENERIC.metadata_ptr(),
        state: 0,
    }
}

extern "C" fn swift_get_type_by_mangled_name_state2(
    _request: usize,
    name: *const std::ffi::c_char,
    name_len: usize,
    ctx: *const c_void,
    generic_args: *const *const c_void,
) -> MetadataResponse {
    let md =
        crate::abi::swift_get_type_by_mangled_name_in_context2(name, name_len, ctx, generic_args);
    MetadataResponse {
        value: if md.value.is_null() {
            MD_ENUM_GENERIC.metadata_ptr()
        } else {
            md.value
        },
        state: md.state,
    }
}

core::arch::global_asm!(
    ".global unloved_assoc_conf_default_thunk",
    "unloved_assoc_conf_default_thunk:",
    // Preserve rax (sret if any) and zero 0..40 when rax points into the current stack frame.
    "  test rax, rax",
    "  jz 1f",
    "  cmp rax, rsp",
    "  jb 1f",
    "  lea rcx, [rsp + 0x1000]",
    "  cmp rax, rcx",
    "  ja 1f",
    // Copy caller's Optional.none payload + tag byte (+32) when rdi is also in stack frame.
    "  mov qword ptr [rax], 0",
    "  mov qword ptr [rax + 8], 0",
    "  mov qword ptr [rax + 16], 0",
    "  mov qword ptr [rax + 24], 0",
    "  mov byte ptr [rax + 32], 1",
    "1:",
    "  xor eax, eax",
    "  xor edx, edx",
    "  ret",
);

extern "C" {
    fn unloved_assoc_conf_default_thunk();
}

extern "C" fn swift_get_associated_type_witness(
    _request: usize,
    _wtable: *const c_void,
    _conforming_type: *const c_void,
    _req_base: *const c_void,
    _assoc_type: *const c_void,
) -> MetadataResponse {
    MetadataResponse {
        value: MD_OPAQUE_GENERIC.metadata_ptr(),
        state: 0,
    }
}

/// Returns a shared safe protocol witness table whose method slots return
/// `(0, 0)` (and `Optional.none` when an indirect `sret` buffer lies in stack).
#[must_use]
pub fn default_protocol_witness_table() -> usize {
    static ASSOC_CONF_WT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *ASSOC_CONF_WT.get_or_init(|| {
        let mut table = [unloved_assoc_conf_default_thunk as *const () as usize; 16];
        table[0] = intern_descriptor("swift_assoc_conformance");
        (Box::leak(Box::new(table)) as *mut [usize; 16]) as usize
    })
}

extern "C" fn swift_get_associated_conformance_witness(
    wtable: *const c_void,
    _conforming_type: *const c_void,
    _assoc_type: *const c_void,
    req_base: *const c_void,
    assoc_conf: *const c_void,
) -> *const c_void {
    tracing::debug!(
        "assoc_conf_witness wtable={:p} req_base={:p} assoc_conf={:p}",
        wtable,
        req_base,
        assoc_conf
    );
    default_protocol_witness_table() as *const c_void
}

extern "C" fn swift_update_class_metadata2(
    md: *mut c_void,
    flags: usize,
    num_fields: usize,
    fields: *const *const c_void,
    offsets: *mut usize,
) -> MetadataResponse {
    crate::abi::swift_init_class_metadata2(md, flags, num_fields, fields, offsets)
}

extern "C" fn swift_noop() {}

/// Real `swift_initEnumMetadataSinglePayload(enum_md, flags, payload_layout, empty_cases)`.
///
/// Computes the true enum `size`, `stride`, `flags`, and `extra_inhabitant_count`
/// so callers allocating `Optional<T>` / single-payload enums reserve space for
/// the extra tag byte when `payload.extra_inhabitant_count < empty_cases`.
extern "C" fn swift_init_enum_single_payload(
    enum_md: *mut c_void,
    _flags: usize,
    payload_layout: *const crate::abi::TypeLayout,
    empty_cases: usize,
) {
    if enum_md.is_null() || payload_layout.is_null() {
        return;
    }
    let layout = unsafe { ptr::read_unaligned(payload_layout) };
    let payload_sz = if layout.size <= 4096 { layout.size } else { 8 };
    let align_mask = (layout.flags & crate::abi::VWF_ALIGNMENT_MASK) as usize;
    let safe_align = if align_mask <= 63 && (align_mask + 1).is_power_of_two() {
        align_mask
    } else {
        7
    };
    let payload_extra = layout.extra_inhabitant_count as usize;
    let (enum_sz, enum_extra) = if empty_cases <= payload_extra {
        (payload_sz, payload_extra - empty_cases)
    } else {
        let extra_cases = empty_cases - payload_extra;
        let tag_bytes = if extra_cases < 256 {
            1
        } else if extra_cases < 65_536 {
            2
        } else {
            4
        };
        (payload_sz.saturating_add(tag_bytes), 0)
    };
    let enum_stride = (enum_sz + safe_align) & !safe_align;
    let mut vwt_flags = (layout.flags
        & (crate::abi::VWF_ALIGNMENT_MASK | crate::abi::VWF_IS_NON_POD))
        | (safe_align as u32);
    if enum_sz > 24 {
        vwt_flags |= crate::abi::VWF_IS_NON_INLINE;
    }
    let vwt = Box::leak(Box::new(unsafe {
        ptr::read(&raw const crate::abi::VWT_BI64)
    }));
    vwt.size = enum_sz;
    vwt.stride = enum_stride.max(1);
    vwt.flags = vwt_flags;
    vwt.extra_inhabitant_count = enum_extra.min(u32::MAX as usize) as u32;
    unsafe {
        *enum_md
            .cast::<*const crate::abi::ValueWitnessTable>()
            .sub(1) = vwt;
    }
}
extern "C" fn swift_store_enum_multi_payload() {}
extern "C" fn swift_is_escaping_closure_noop() -> bool {
    false
}

// ---------------------------------------------------------------------------
// Real `Hasher._combine`, `String`, `Duration`, `random`
// ---------------------------------------------------------------------------

extern "C" fn hasher_combine_u8(val: u8, hasher: *mut u64) {
    if !hasher.is_null() {
        // FNV-1a mixing step into guest hasher state.
        unsafe {
            *hasher = (*hasher ^ u64::from(val)).wrapping_mul(0x100_0000_01b3);
        }
    }
}

extern "C" fn hasher_combine_u16(val: u16, hasher: *mut u64) {
    if !hasher.is_null() {
        unsafe {
            *hasher = (*hasher ^ u64::from(val)).wrapping_mul(0x100_0000_01b3);
        }
    }
}

extern "C" fn hasher_combine_u32(val: u32, hasher: *mut u64) {
    if !hasher.is_null() {
        unsafe {
            *hasher = (*hasher ^ u64::from(val)).wrapping_mul(0x100_0000_01b3);
        }
    }
}

extern "C" fn swift_stdlib_random(buf: *mut c_void, nbytes: usize) {
    if buf.is_null() || nbytes == 0 {
        return;
    }
    let _ = unsafe { unloved_darwin::crypto::cc_random_generate_bytes(buf, nbytes) };
}

/// Swift 5/6 `String.Index._rawBits` stores the UTF-8 byte offset in bits 16..63
/// (bits 0..13 are flags/scalar cache, bits 14..15 are UTF-16 transcoded offset).
const SWIFT_STRING_INDEX_SHIFT: u64 = 1 << 16;

extern "C" fn swift_string_index_after(idx: u64) -> u64 {
    idx.saturating_add(SWIFT_STRING_INDEX_SHIFT)
}

extern "C" fn swift_string_index_before(idx: u64) -> u64 {
    idx.saturating_sub(SWIFT_STRING_INDEX_SHIFT)
}

extern "C" fn swift_string_index_offset_by(idx: u64, off: isize) -> u64 {
    let cur = (idx >> 16) as i64;
    let next = cur.saturating_add(off as i64).max(0) as u64;
    let flags = idx & (SWIFT_STRING_INDEX_SHIFT - 1);
    (next << 16) | flags
}

extern "C" fn swift_string_utf8_distance(from: u64, to: u64) -> isize {
    ((to >> 16) as i64 - (from >> 16) as i64) as isize
}

extern "C" fn swift_string_utf8_subscript(idx: u64, a: u64, b: u64) -> u8 {
    let s = swift_string_to_rust(SwiftString {
        count_and_flags: a,
        object: b,
    });
    let off = (idx >> 16) as usize;
    s.as_bytes().get(off).copied().unwrap_or(0)
}

extern "C" fn swift_string_lowercased(s: SwiftString) -> SwiftString {
    let lower = swift_string_to_rust(s).to_lowercase();
    swift_string_builtin_literal(lower.as_ptr(), lower.len(), lower.is_ascii())
}

extern "C" fn swift_string_has_suffix(suffix: SwiftString, s: SwiftString) -> bool {
    swift_string_to_rust(s).ends_with(&swift_string_to_rust(suffix))
}

extern "C" fn swift_char_is_letter(scalar: u32) -> bool {
    char::from_u32(scalar).is_some_and(char::is_alphabetic)
}

extern "C" fn swift_minimum_merge_run_length(mut n: isize) -> isize {
    let mut r = 0;
    while n >= 64 {
        r |= n & 1;
        n >>= 1;
    }
    n + r
}

#[repr(C)]
pub struct SwiftDuration {
    pub high: i64,
    pub low: u64,
}

extern "C" fn swift_duration_seconds(secs: f64) -> SwiftDuration {
    if !secs.is_finite() {
        return SwiftDuration { high: 0, low: 0 };
    }
    let whole = secs.trunc() as i64;
    let frac = ((secs - secs.trunc()).abs() * 1e18) as u64;
    SwiftDuration {
        high: whole,
        low: frac,
    }
}

extern "C" fn core_alloc_box(
    _a: usize,
    _b: usize,
    _c: usize,
    _d: usize,
    _e: usize,
    _f: usize,
) -> *mut c_void {
    let md = crate::resolve_swift_symbol("_$sSiN").unwrap_or(0) as *const c_void;
    swift_alloc_object(md, 64, 7)
}

extern "C" fn core_zero(
    _a: usize,
    _b: usize,
    _c: usize,
    _d: usize,
    _e: usize,
    _f: usize,
) -> usize {
    0
}

extern "C" fn swift_command_line_arguments() -> usize {
    (&raw const crate::overlays::SWIFT_EMPTY_ARRAY_STORAGE) as usize
}

extern "C" fn swift_find_string_switch_case() -> isize {
    -1
}

/// Resolves extra `libswiftCore.dylib` symbols required by modern Swift 5/6 apps.
#[must_use]
pub fn resolve_core_extra_symbol(sym: &str) -> Option<usize> {
    let addr = match sym {
        // Runtime C symbols
        "swift_isaMask" => (&raw const SWIFT_ISA_MASK) as usize,
        "swift_unownedRetain" => swift_unowned_retain as *const () as usize,
        "swift_unownedRelease" => swift_unowned_release as *const () as usize,
        "swift_unownedRetainStrong" => swift_unowned_retain_strong as *const () as usize,
        "swift_weakCopyAssign" => swift_weak_copy_assign as *const () as usize,
        "swift_weakTakeAssign" => swift_weak_take_assign as *const () as usize,
        "swift_weakTakeInit" => swift_weak_take_init as *const () as usize,
        "swift_isUniquelyReferenced_nonNull_bridgeObject" => {
            swift_is_uniquely_referenced_non_null_bridge as *const () as usize
        }
        "swift_dynamicCastUnknownClass" => swift_dynamic_cast_unknown_class as *const () as usize,
        "swift_dynamicCastObjCProtocolConditional" => {
            swift_dynamic_cast_objc_protocol_conditional as *const () as usize
        }
        "swift_getTupleTypeMetadata" => swift_get_tuple_metadata as *const () as usize,
        "swift_getTupleTypeMetadata3" => swift_get_tuple_metadata3 as *const () as usize,
        "swift_getFunctionTypeMetadata" | "swift_getExtendedFunctionTypeMetadata" => {
            swift_get_function_metadata as *const () as usize
        }
        "swift_getExistentialTypeMetadata" => swift_get_existential_metadata as *const () as usize,
        "swift_getOpaqueTypeMetadata" | "swift_getOpaqueTypeMetadata2" => {
            swift_get_opaque_metadata as *const () as usize
        }
        "swift_getOpaqueTypeConformance2" | "swift_getAssociatedConformanceWitness" => {
            swift_get_associated_conformance_witness as *const () as usize
        }
        "swift_getAssociatedTypeWitness" => swift_get_associated_type_witness as *const () as usize,
        "swift_getTypeByMangledNameInContextInMetadataState2" => {
            swift_get_type_by_mangled_name_state2 as *const () as usize
        }
        "swift_updateClassMetadata2" => swift_update_class_metadata2 as *const () as usize,
        "swift_initEnumMetadataSinglePayload" => {
            swift_init_enum_single_payload as *const () as usize
        }
        "swift_storeEnumTagMultiPayload" => swift_store_enum_multi_payload as *const () as usize,
        "swift_isEscapingClosureAtFileLocation" => {
            swift_is_escaping_closure_noop as *const () as usize
        }
        "swift_stdlib_random" => swift_stdlib_random as *const () as usize,
        "swift_getAtKeyPath" | "swift_setAtReferenceWritableKeyPath" => {
            swift_noop as *const () as usize
        }

        // Standard library implemented helpers
        "$ss6HasherV8_combineyys5UInt8VF" => hasher_combine_u8 as *const () as usize,
        "$ss6HasherV8_combineyys6UInt16VF" => hasher_combine_u16 as *const () as usize,
        "$ss6HasherV8_combineyys6UInt32VF" => hasher_combine_u32 as *const () as usize,
        "$sSS10lowercasedSSyF" => swift_string_lowercased as *const () as usize,
        "$sSS5index5afterSS5IndexVAD_tF" | "$sSS8UTF8ViewV13_foreignIndex5afterSS0D0VAF_tF" => {
            swift_string_index_after as *const () as usize
        }
        "$sSS5index6beforeSS5IndexVAD_tF" => swift_string_index_before as *const () as usize,
        "$sSS5index_8offsetBySS5IndexVAD_SitF"
        | "$sSS8UTF8ViewV13_foreignIndex_8offsetBySS0D0VAF_SitF"
        | "$sSS9UTF16ViewV5index_8offsetBySS5IndexVAF_SitF" => {
            swift_string_index_offset_by as *const () as usize
        }
        "$sSS8distance4from2toSiSS5IndexV_ADtF"
        | "$sSs8UTF8ViewV8distance4from2toSiSS5IndexV_AGtF" => {
            swift_string_utf8_distance as *const () as usize
        }
        "$sSS8UTF8ViewV17_foreignSubscript8positions5UInt8VSS5IndexV_tF" => {
            swift_string_utf8_subscript as *const () as usize
        }
        "$sSS9hasSuffixySbSSF" => swift_string_has_suffix as *const () as usize,
        "$sSJ8isLetterSbvg" => swift_char_is_letter as *const () as usize,
        "$ss22_minimumMergeRunLengthyS2iF" => swift_minimum_merge_run_length as *const () as usize,
        "$ss8DurationV7secondsyABSdFZ" => swift_duration_seconds as *const () as usize,
        "$ss11CommandLineO9argumentsSaySSGvgZ" => swift_command_line_arguments as *const () as usize,
        "$ss15ContiguousArrayV28_allocateBufferUninitialized15minimumCapacitys01_abD0VyxGSi_tFZ" => {
            crate::network_and_ui::swift_array_allocate_buffer_uninitialized as *const () as usize
        }
        "$ss21_findStringSwitchCase5cases6stringSiSays06StaticB0VG_SStF" => {
            swift_find_string_switch_case as *const () as usize
        }

        // Value witness & descriptor entries
        "$syycWV" => (&raw const VWT_NATIVE_OBJECT) as usize,
        "$sSTTL"
        | "$sSYTL"
        | "$sSlTL"
        | "$ss10SetAlgebraTL"
        | "$ss12IdentifiableTL"
        | "$ss24ReferenceWritableKeyPathCMo"
        | "$ss7KeyPathCMo" => intern_descriptor(sym),

        // Remaining Swift stdlib generic/specialized entrypoints
        s if s.starts_with("$sS2D")
            || s.starts_with("$sSD")
            || s.starts_with("$sSH")
            || s.starts_with("$sSJ")
            || s.starts_with("$sSK")
            || s.starts_with("$sSL")
            || s.starts_with("$sSN")
            || s.starts_with("$sSS")
            || s.starts_with("$sST")
            || s.starts_with("$sSY")
            || s.starts_with("$sSa")
            || s.starts_with("$sSh")
            || s.starts_with("$sSk")
            || s.starts_with("$sSl")
            || s.starts_with("$sSn")
            || s.starts_with("$sSq")
            || s.starts_with("$sSs")
            || s.starts_with("$sSt")
            || s.starts_with("$ss10")
            || s.starts_with("$ss11")
            || s.starts_with("$ss12")
            || s.starts_with("$ss15")
            || s.starts_with("$ss16")
            || s.starts_with("$ss18")
            || s.starts_with("$ss20")
            || s.starts_with("$ss21")
            || s.starts_with("$ss22")
            || s.starts_with("$ss25")
            || s.starts_with("$ss26")
            || s.starts_with("$ss30")
            || s.starts_with("$ss32")
            || s.starts_with("$ss7Decoder")
            || s.starts_with("$ss7Encoder")
            || s.starts_with("$ss9CodingKey")
            || s.starts_with("$ss9OptionSet") =>
        {
            if s.contains("allocate") || s.contains("createNew") || s.contains("convert") {
                core_alloc_box as *const () as usize
            } else {
                core_zero as *const () as usize
            }
        }
        _ => return None,
    };
    Some(addr)
}

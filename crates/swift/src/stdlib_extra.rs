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
    swift_string_from_bytes, swift_string_to_rust, SwiftString, MD_ARRAY, MD_DICTIONARY, MD_INT,
    MD_SET,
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
    let (size, align_mask) =
        unsafe { vwt_of(md) }.map_or((8, 7), |v| (v.size.max(8), (v.flags & 0xFF) as usize));
    let total = 16usize + size;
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

pub extern "C" fn swift_set_deallocating(_obj: *mut c_void) {}

pub extern "C" fn swift_is_uniquely_referenced_non_objc_non_null_bridge(obj: *mut c_void) -> bool {
    let raw = obj as usize;
    if raw == 0 || (raw & 0x8000_0000_0000_0000) != 0 {
        return false;
    }
    let cleaned = (raw & !0x4000_0000_0000_0007) as *const SwiftHeapObject;
    if (cleaned as usize) < 0x10000 {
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

pub extern "C" fn swift_allocate_generic_class_metadata(
    _description: *const c_void,
    _args: *const *const c_void,
    _pattern: *const c_void,
) -> *mut c_void {
    let md = Box::leak(Box::new(crate::abi::FullTypeMetadata {
        vwt: &raw const VWT_BI64,
        kind: METADATA_KIND_CLASS,
        descriptor: _description,
        extra0: 0,
        extra1: 0,
        tail: crate::abi::SAFE_MD_TAIL,
    }));
    md.metadata_ptr().cast_mut()
}

pub extern "C" fn swift_allocate_generic_value_metadata(
    description: *const c_void,
    _args: *const *const c_void,
    _pattern: *const c_void,
    extra_data_size: usize,
) -> *mut c_void {
    let _ = extra_data_size;
    let md = Box::leak(Box::new(crate::abi::FullTypeMetadata {
        vwt: &raw const VWT_BI64,
        kind: METADATA_KIND_STRUCT,
        descriptor: description,
        extra0: 0,
        extra1: 0,
        tail: crate::abi::SAFE_MD_TAIL,
    }));
    md.metadata_ptr().cast_mut()
}

pub extern "C" fn swift_get_singleton_metadata(
    _request: usize,
    description: *const c_void,
) -> MetadataResponse {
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
    _name: *const c_char,
    _len: usize,
    _ctx: *const c_void,
    _args: *const *const c_void,
) -> *const c_void {
    MD_INT.metadata_ptr()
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

pub extern "C" fn swift_get_error_value(
    error_obj: *const c_void,
    out_scratch: *mut *mut c_void,
    out_src: *mut *const c_void,
    out_type: *mut *const c_void,
) {
    if !out_scratch.is_null() {
        unsafe { *out_scratch = error_obj.cast_mut() };
    }
    if !out_src.is_null() {
        unsafe { *out_src = error_obj };
    }
    if !out_type.is_null() {
        unsafe { *out_type = MD_INT.metadata_ptr() };
    }
}

pub extern "C" fn swift_will_throw(_error: *mut c_void) {}

pub extern "C" fn swift_get_key_path(_pattern: *const c_void, _args: *const c_void) -> *mut c_void {
    swift_alloc_object(MD_INT.metadata_ptr(), 32, 7)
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

pub extern "C" fn swift_hasher_init_seed(out_hasher: *mut u64, seed: isize) {
    if !out_hasher.is_null() {
        unsafe { *out_hasher = 0xcbf2_9ce4_8422_2325u64 ^ (seed as u64) };
    }
}

pub extern "C" fn swift_hasher_combine_usize(value: usize, hasher: *mut u64) {
    if !hasher.is_null() {
        let mut h = unsafe { *hasher };
        h ^= value as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
        unsafe { *hasher = h };
    }
}

pub extern "C" fn swift_hasher_finalize(hasher: *mut u64) -> isize {
    if hasher.is_null() {
        0
    } else {
        unsafe { *hasher as isize }
    }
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
    swift_hasher_init_seed(&raw mut h, 0);
    swift_string_hash_into(&raw mut h, a, b);
    swift_hasher_finalize(&raw mut h)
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
    swift_alloc_object(
        MD_DICTIONARY.metadata_ptr(),
        64 + cap.saturating_mul(16),
        15,
    )
}

pub extern "C" fn swift_set_storage_alloc(cap: usize) -> *mut c_void {
    swift_alloc_object(MD_SET.metadata_ptr(), 64 + cap.saturating_mul(8), 15)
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

pub extern "C" fn swift_bridge_to_objc_passthrough(obj: *const c_void) -> Id {
    obj.cast_mut().cast()
}

pub extern "C" fn swift_cocoa_array_end_index(_arr: Id) -> isize {
    0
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
            swift_string_encoding_utf8 as *const () as usize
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
        | "$ss18_CocoaArrayWrapperV13_copyContents8subRange12initializingSpyyXlGSnySiG_AFtF"
        | "$ss18_CocoaArrayWrapperVyyXlSicig"
        | "$sSlsE5first7ElementQzSgvg"
        | "$sSQ2eeoiySbx_xtFZTj"
        | "$ss10SetAlgebraPyxqd__ncSTRd__7ElementQyd__ACRtzlufCTj"
        | "$ss20_SwiftNewtypeWrapperPsSHRzSH8RawValueSYRpzrlE20_toCustomAnyHashables0hI0VSgyF"
        | "$ss23ExpressibleByNilLiteralP03nilD0xyt_tcfCTj" => swift_noop_ret_zero as *const () as usize,
        "$ss18_CocoaArrayWrapperV8endIndexSivg" => swift_cocoa_array_end_index as *const () as usize,
        "$ss17_assertionFailure__5flagss5NeverOs12StaticStringV_SSs6UInt32VtF" => {
            swift_assertion_failure_short as *const () as usize
        }
        "$ss5print_9separator10terminatoryypd_S2StF" => swift_print as *const () as usize,

        // Bridging helpers
        "$sSb10FoundationE19_bridgeToObjectiveCSo8NSNumberCyF" => {
            swift_bool_bridge_to_objc as *const () as usize
        }
        "$sSD10FoundationE19_bridgeToObjectiveCSo12NSDictionaryCyF"
        | "$sSD10FoundationE36_unconditionallyBridgeFromObjectiveCySDyxq_GSo12NSDictionaryCSgFZ"
        | "$ss018_bridgeAnyObjectToB0yypyXlSgF"
        | "$ss27_bridgeAnythingToObjectiveCyyXlxlF"
        | "$ss38_bridgeAnythingNonVerbatimToObjectiveCyyXlxnlF"
        | "$sSo17NSKeyedUnarchiverC10FoundationE31unarchiveTopLevelObjectWithDatayypSgAC0I0VKFZ" => {
            swift_bridge_to_objc_passthrough as *const () as usize
        }

        // Dispatch overlay
        "$sSo17OS_dispatch_queueC8DispatchE4mainABvgZ" => {
            swift_dispatch_queue_main as *const () as usize
        }
        "$sSo17OS_dispatch_queueC8DispatchE5async5group3qos5flags7executeySo0a1_b1_F0CSg_AC0D3QoSVAC0D13WorkItemFlagsVyyXBtF" => {
            swift_dispatch_queue_async as *const () as usize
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

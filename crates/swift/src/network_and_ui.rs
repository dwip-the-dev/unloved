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
    ValueWitnessTable, METADATA_KIND_TUPLE, VWT_BI64, VWT_PAIR64,
};
use crate::overlays::{swift_string_from_bytes, swift_string_to_rust, SwiftString, MD_INT};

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
    let vwt = unsafe { *element_md.cast::<*const ValueWitnessTable>().offset(-1) };
    if vwt.is_null() {
        return;
    }
    let stride = unsafe { (*vwt).stride.max(1) };
    let destroy = unsafe { (*vwt).destroy };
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
    let stride = if element_md.is_null() {
        8
    } else {
        let vwt = unsafe { *element_md.cast::<*const ValueWitnessTable>().offset(-1) };
        if vwt.is_null() {
            8
        } else {
            unsafe { (*vwt).stride.max(1) }
        }
    };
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

extern "C" fn swift_string_from_utf8_repairing_abi(buf: *const u8, len: usize) -> RepairResult {
    if buf.is_null() || len == 0 {
        return RepairResult {
            s: swift_string_from_bytes(b"", true),
            repaired: false,
        };
    }
    let slice = unsafe { std::slice::from_raw_parts(buf, len) };
    let (cow, repaired) = match std::str::from_utf8(slice) {
        Ok(s) => (std::borrow::Cow::Borrowed(s), false),
        Err(_) => (String::from_utf8_lossy(slice), true),
    };
    RepairResult {
        s: swift_string_from_bytes(cow.as_bytes(), cow.is_ascii()),
        repaired,
    }
}

extern "C" fn swift_string_object_shared_utf8(a: u64, b: u64) -> PairUsize {
    let s = swift_string_to_rust(SwiftString {
        count_and_flags: a,
        object: b,
    });
    let leaked = Box::leak(s.into_bytes().into_boxed_slice());
    PairUsize {
        a: leaked.as_ptr() as usize,
        b: leaked.len(),
    }
}

extern "C" fn swift_hasher_init_empty(out_hasher: *mut u64) {
    crate::stdlib_extra::swift_hasher_init_seed(out_hasher, 0);
}

extern "C" fn swift_hasher_hash_seed(seed: isize, val: u64) -> isize {
    let mut h = 0u64;
    crate::stdlib_extra::swift_hasher_init_seed(&raw mut h, seed);
    crate::stdlib_extra::swift_hasher_combine_usize(val as usize, &raw mut h);
    crate::stdlib_extra::swift_hasher_finalize(&raw mut h)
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
    let s = cfstring_to_rust(url.cast()).unwrap_or_default();
    swift_string_from_bytes(s.as_bytes(), s.is_ascii())
}

extern "C" fn swift_url_is_file_url(_url: Id) -> bool {
    true
}

extern "C" fn swift_url_appending_path(comp_a: u64, comp_b: u64, _is_dir: bool, url: Id) -> Id {
    let base = cfstring_to_rust(url.cast()).unwrap_or_default();
    let comp = swift_string_to_rust(SwiftString {
        count_and_flags: comp_a,
        object: comp_b,
    });
    let joined = if base.ends_with('/') {
        format!("{base}{comp}")
    } else {
        format!("{base}/{comp}")
    };
    cfstring_from_str(&joined).cast_mut().cast()
}

extern "C" fn swift_uuid_string(_uuid: *const c_void) -> SwiftString {
    swift_string_from_bytes(b"00000000-0000-0000-0000-000000000000", true)
}

extern "C" fn swift_nw_path_status(_path: *const c_void) -> u8 {
    // NWPath.Status.satisfied = 1
    1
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

extern "C" fn swift_store_new_obj() -> *mut c_void {
    swift_alloc_object(MD_INT.metadata_ptr(), 48, 7)
}

extern "C" fn swift_fatal_set_hashable(md: *const c_void) -> ! {
    tracing::error!("Swift collection key/element violates Hashable requirements: {md:?}");
    std::process::abort();
}

extern "C" fn swift_nslog(a: u64, b: u64, _args: *const c_void) {
    let msg = swift_string_to_rust(SwiftString {
        count_and_flags: a,
        object: b,
    });
    tracing::info!("[NSLog] {msg}");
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
        "$ss6HasherVABycfC" => swift_hasher_init_empty as *const () as usize,
        "$ss6HasherV8_combineyys6UInt64VF" => {
            crate::stdlib_extra::swift_hasher_combine_usize as *const () as usize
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
        "$sSH13_rawHashValue4seedS2i_tFTj"
        | "$sSR5start5countSRyxGSPyxGSg_SitcfC"
        | "$sSS10describingSSx_tclufC"
        | "$sSa28_allocateBufferUninitialized15minimumCapacitys06_ArrayB0VyxGSi_tFZ"
        | "$sSh15minimumCapacityShyxGSi_tcfC"
        | "$sSzsE11descriptionSSvg"
        | "$ss10_HashTableV12previousHole6beforeAB6BucketVAF_tF"
        | "$ss10debugPrint_9separator10terminatoryypd_S2StF"
        | "$ss11AnyHashableV13_rawHashValue4seedS2i_tF"
        | "$ss11AnyHashableV2eeoiySbAB_ABtFZ"
        | "$ss11AnyHashableV4hash4intoys6HasherVz_tF"
        | "$ss11AnyHashableV9hashValueSivg"
        | "$ss11_SetStorageC4copy8originalAByxGs05__RawaB0C_tFZ"
        | "$ss11_SetStorageC6resize8original8capacity4moveAByxGs05__RawaB0C_SiSbtFZ"
        | "$ss11_StringGutsV16_foreignCopyUTF84intoSiSgSrys5UInt8VG_tF"
        | "$ss11_StringGutsV16_slowWithCStringyxxSPys4Int8VGKXEKlF"
        | "$ss12_ArrayBufferV19firstElementAddressSpyxGvg"
        | "$ss12_ArrayBufferV7_natives011_ContiguousaB0VyxGvg"
        | "$ss12_ArrayBufferV9_isNativeSbvg"
        | "$ss15ContiguousArrayVyAByxGqd__c7ElementQyd__RszSTRd__lufC"
        | "$ss15_print_unlockedyyx_q_zts16TextOutputStreamR_r0_lF"
        | "$ss17_bridgeCocoaArrayySayxGyXllF"
        | "$ss18_DictionaryStorageC4copy8originalAByxq_Gs05__RawaB0C_tFZ"
        | "$ss18_DictionaryStorageC6resize8original8capacity4moveAByxq_Gs05__RawaB0C_SiSbtFZ"
        | "$ss19_HasContiguousBytesP010withUnsafeC0yqd__qd__SWKXEKlFTj"
        | "$ss19_HasContiguousBytesP09_providesbC6NoCopySbvgTj"
        | "$ss22_ContiguousArrayBufferV19firstElementAddressSpyxGvg"
        | "$ss22_ContiguousArrayBufferV5countSivg"
        | "$ss22_ContiguousArrayBufferVyAByxGs02__aB11StorageBaseCcfC"
        | "$ss23CustomStringConvertibleP11descriptionSSvgTj"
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
        "$s10Foundation3URLV4pathSSvg"
        | "$s10Foundation3URLV14absoluteStringSSvg"
        | "$s10Foundation3URLV13pathExtensionSSvg" => swift_url_path as *const () as usize,
        "$s10Foundation3URLV06isFileB0Sbvg"
        | "$s10Foundation3URLV36startAccessingSecurityScopedResourceSbyF" => {
            swift_url_is_file_url as *const () as usize
        }
        "$s10Foundation3URLV35stopAccessingSecurityScopedResourceyyF" => stub_void as *const () as usize,
        "$s10Foundation3URLV22appendingPathComponent_11isDirectoryACSS_SbtF" => {
            swift_url_appending_path as *const () as usize
        }
        "$s10Foundation4UUIDV10uuidStringSSvg" => swift_uuid_string as *const () as usize,
        "$s10Foundation5NSLogyySS_s7CVarArg_pdtF" => swift_nslog as *const () as usize,
        "$s10Foundation11JSONDecoderCACycfc"
        | "$s10Foundation11JSONEncoderCACycfc"
        | "$s10Foundation15AffineTransformVACycfC" => swift_store_new_obj as *const () as usize,
        "$s10Foundation3URLV36_unconditionallyBridgeFromObjectiveCyACSo5NSURLCSgFZ"
        | "$s10Foundation4DataV36_unconditionallyBridgeFromObjectiveCyACSo6NSDataCSgFZ"
        | "$s10Foundation4DateV19_bridgeToObjectiveCSo6NSDateCyF"
        | "$s10Foundation6LocaleV19_bridgeToObjectiveCSo8NSLocaleCyF"
        | "$sSa10FoundationE19_bridgeToObjectiveCSo7NSArrayCyF"
        | "$sSa10FoundationE36_unconditionallyBridgeFromObjectiveCySayxGSo7NSArrayCSgFZ"
        | "$sSh10FoundationE19_bridgeToObjectiveCSo5NSSetCyF"
        | "$sSi10FoundationE19_bridgeToObjectiveCSo8NSNumberCyF" => {
            crate::stdlib_extra::swift_bridge_to_objc_passthrough as *const () as usize
        }
        "$s10Foundation11JSONDecoderC6decode_4fromxxm_AA4DataVtKSeRzlFTj"
        | "$s10Foundation11JSONEncoderC6encodeyAA4DataVxKSERzlFTj"
        | "$s10Foundation12NotificationV36_unconditionallyBridgeFromObjectiveCyACSo14NSNotificationCSgFZ"
        | "$s10Foundation13__DataStorageC6_bytesSvSgvg"
        | "$s10Foundation13__DataStorageC7_lengthSivg"
        | "$s10Foundation13__DataStorageC7_offsetSivg"
        | "$s10Foundation15AffineTransformV19_bridgeToObjectiveCSo08NSAffineC0CyF"
        | "$s10Foundation15AffineTransformV6rotate9byRadiansy12CoreGraphics7CGFloatV_tF"
        | "$s10Foundation15AffineTransformV9translate1x1yy12CoreGraphics7CGFloatV_AItF"
        | "$s10Foundation17URLResourceValuesV11isDirectorySbSgvg"
        | "$s10Foundation22_convertErrorToNSErrorySo0E0Cs0C0_pF"
        | "$s10Foundation22_convertNSErrorToErrorys0E0_pSo0C0CSgF"
        | "$s10Foundation27_KeyValueCodingAndObservingPAAE010willChangeC03forys0B4PathCyxqd__Gn_tlF"
        | "$s10Foundation27_KeyValueCodingAndObservingPAAE09didChangeC03forys0B4PathCyxqd__Gn_tlF"
        | "$s10Foundation27_KeyValueCodingAndObservingPAAE7observe_7options13changeHandlerAA05NSKeyC11ObservationCs0B4PathCyxqd__G_So0kcF7OptionsVyx_AA0kC14ObservedChangeVyqd__GtctlF"
        | "$s10Foundation3URLV12bookmarkData7options30includingResourceValuesForKeys10relativeToAA0D0VSo28NSURLBookmarkCreationOptionsV_ShySo16NSURLResourceKeyaGSgACSgtKF"
        | "$s10Foundation3URLV14resourceValues7forKeysAA011URLResourceD0VShySo16NSURLResourceKeyaG_tKF"
        | "$s10Foundation3URLV21resolvingBookmarkData7options10relativeTo08bookmarkE7IsStaleAcA0E0Vh_So30NSURLBookmarkResolutionOptionsVACSghSbztKcfC"
        | "$s10Foundation3URLV6string10relativeToACSgSSh_AFhtcfC"
        | "$s10Foundation3URLV6stringACSgSSh_tcfC"
        | "$s10Foundation4DataV13_copyContents12initializingAC8IteratorV_SitSrys5UInt8VG_tF"
        | "$s10Foundation4DataV13base64Encoded7optionsACSgSSh_So27NSDataBase64DecodingOptionsVtcfC"
        | "$s10Foundation4DataV19_bridgeToObjectiveCSo6NSDataCyF"
        | "$s10Foundation4UUIDV10uuidStringACSgSSh_tcfC"
        | "$s12CoreGraphics7CGFloatV10FoundationE10truncatingACSo8NSNumberCh_tcfC"
        | "$sSD10FoundationE26_forceBridgeFromObjectiveC_6resultySo12NSDictionaryC_SDyxq_GSgztFZ"
        | "$sSa10FoundationE34_conditionallyBridgeFromObjectiveC_6resultSbSo7NSArrayC_SayxGSgztFZ"
        | "$sSo11NSPredicateC10FoundationE6format_ABSSh_s7CVarArg_pdtcfC"
        | "$sSo12NSDictionaryC10FoundationE17dictionaryLiteralAByp_yptd_tcfC"
        | "$sSo7NSArrayC10FoundationE12arrayLiteralABypd_tcfC"
        | "$sSo8NSNumberC10FoundationE14booleanLiteralABSb_tcfC"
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
        | "$s7SwiftUI6ToggleV4isOn5labelACyxGAA7BindingVySbG_xyXEtcfC"
        | "$s22UniformTypeIdentifiers6UTTypeV04mimeB012conformingToACSgSS_ACtcfC"
        | "$s22UniformTypeIdentifiers6UTTypeV17filenameExtension12conformingToACSgSS_ACtcfC"
        | "$s22UniformTypeIdentifiers6UTTypeV4dataACvgZ"
        | "$s22UniformTypeIdentifiers6UTTypeVyACSgSScfC"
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
        | "$sSo17OS_dispatch_queueC8DispatchE5label3qos10attributes20autoreleaseFrequency6targetABSS_AC0D3QoSVAbCE10AttributesVAbCE011AutoreleaseI0OABSgtcfC" => {
            stub_zero as *const () as usize
        }

        _ => return None,
    };
    Some(addr)
}

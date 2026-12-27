//! `libswiftFoundation` overlay implementations (`CharacterSet`, `Notification`,
//! `URL`, `Date`, `UUID`, `Data`, `IndexSet`, `JSONEncoder.OutputFormatting`,
//! `NSLocalizedString`, `AttributedString`, `Predicate`, `StringProtocol` extensions).

use std::collections::BTreeSet;
use std::ffi::c_void;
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
    _table: SwiftString,
    _bundle: *const c_void,
    value: SwiftString,
    _comment: SwiftString,
) -> SwiftString {
    let val = swift_string_to_rust(value);
    if !val.is_empty() {
        return rust_to_swift_string(&val);
    }
    rust_to_swift_string(&swift_string_to_rust(key))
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
extern "C" fn string_components_separated_by_charset(
    _charset: *const c_void,
) -> *mut c_void {
    (&raw const crate::overlays::SWIFT_EMPTY_ARRAY_STORAGE) as *mut c_void
}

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
    // SAFETY: Guest supplies valid UTF-16 slice of `count` code units.
    let slice = unsafe { std::slice::from_raw_parts(ptr, count as usize) };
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

extern "C" fn foundation_zero() -> usize {
    0
}

extern "C" fn foundation_noop() {}

/// Resolves `libswiftFoundation` symbols.
#[must_use]
pub fn resolve_foundation_extra_symbol(sym: &str) -> Option<usize> {
    let addr = match sym {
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
            url_application_support_dir as *const () as usize
        }
        "$s10Foundation3URLV18documentsDirectoryACvgZ" => url_documents_dir as *const () as usize,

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
        "$sSy10FoundationE11capitalizedSSvg" => string_capitalized as *const () as usize,
        "$sSy10FoundationE23removingPercentEncodingSSSgvg" => {
            string_removing_percent_encoding as *const () as usize
        }
        "$sSy10FoundationE8containsySbqd__SyRd__lF" => string_contains as *const () as usize,
        "$sSS10FoundationE14utf16CodeUnits5countSSSPys6UInt16VG_SitcfC" => {
            string_from_utf16 as *const () as usize
        }

        // Remaining Foundation overlay entries (Notification, Data, URL, AttributedString, Predicate, KVO, Combine publisher)
        "$s10Foundation12NotificationV4nameSo18NSNotificationNameavg"
        | "$s10Foundation12NotificationV6objectypSgvg"
        | "$s10Foundation12NotificationV8userInfoSDys11AnyHashableVypGSgvg"
        | "$s10Foundation13__DataStorageC5bytes6length4copy11deallocator6offsetACSvSg_SiSbySv_SitcSgSitcfc"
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
        | "$s10Foundation3URLV17lastPathComponentSSvg"
        | "$s10Foundation3URLV18dataRepresentation10relativeTo10isAbsoluteACSgAA4DataVh_AGhSbtcfC"
        | "$s10Foundation3URLV21deletingPathExtensionACyF"
        | "$s10Foundation3URLV22appendingPathComponentyACSSF"
        | "$s10Foundation3URLV25deletingLastPathComponentACyF"
        | "$s10Foundation3URLV9appending4path13directoryHintACx_AC09DirectoryF0OtSyRzlF"
        | "$s10Foundation4DataV10LargeSliceV21ensureUniqueReferenceyyF"
        | "$s10Foundation4DataV10contentsOf7optionsAcA3URLVh_So20NSDataReadingOptionsVtKcfC"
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

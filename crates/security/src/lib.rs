//! Apple `Security.framework` compatibility subsystem for Unloved.
//!
//! Provides `SecRandomCopyBytes` (backed by Linux `getrandom`), `SecItem*`
//! in-memory Keychain operations, basic X.509 certificate wrappers, and the
//! `kSec*` constant `CFStringRef` descriptors required by macOS frameworks
//! and Rust crates (`security-framework`, `rustls`, etc.).

use std::collections::HashMap;
use std::ffi::{c_int, c_void};
use std::ptr;
use std::sync::{Mutex, Once, OnceLock};

use thiserror::Error;
use unloved_corefoundation::{
    cf_array_create, cf_data_create, cf_dictionary_get_value, cf_retain, cfstring_from_str,
    cfstring_to_rust, CFArrayRef, CFDataRef, CFDictionaryRef, CFTypeRef,
};

#[derive(Debug, Error)]
pub enum SecurityError {
    #[error("Security API error status {0}")]
    Status(c_int),
}

pub const ERR_SEC_SUCCESS: c_int = 0;
pub const ERR_SEC_UNIMPLEMENTED: c_int = -4;
pub const ERR_SEC_PARAM: c_int = -50;
pub const ERR_SEC_DUPLICATE_ITEM: c_int = -25299;
pub const ERR_SEC_ITEM_NOT_FOUND: c_int = -25300;

#[unsafe(no_mangle)]
pub static K_SEC_RANDOM_DEFAULT: usize = 0;

static KEYCHAIN_STORE: OnceLock<Mutex<HashMap<String, Vec<u8>>>> = OnceLock::new();
static SEC_CONSTANTS: OnceLock<HashMap<&'static str, usize>> = OnceLock::new();
static INIT_SEC: Once = Once::new();

fn keychain() -> &'static Mutex<HashMap<String, Vec<u8>>> {
    KEYCHAIN_STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

const KSEC_CONSTANTS: &[&str] = &[
    "kSecClass",
    "kSecClassGenericPassword",
    "kSecClassInternetPassword",
    "kSecClassCertificate",
    "kSecClassKey",
    "kSecClassIdentity",
    "kSecAttrAccessControl",
    "kSecAttrAccessGroup",
    "kSecAttrAccessible",
    "kSecAttrAccessibleAfterFirstUnlock",
    "kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly",
    "kSecAttrAccessibleWhenPasscodeSetThisDeviceOnly",
    "kSecAttrAccessibleWhenUnlocked",
    "kSecAttrAccessibleWhenUnlockedThisDeviceOnly",
    "kSecAttrAccount",
    "kSecAttrApplicationLabel",
    "kSecAttrAuthenticationType",
    "kSecAttrComment",
    "kSecAttrDescription",
    "kSecAttrIsPermanent",
    "kSecAttrKeyClass",
    "kSecAttrKeySizeInBits",
    "kSecAttrKeyType",
    "kSecAttrKeyTypeAES",
    "kSecAttrKeyTypeEC",
    "kSecAttrKeyTypeECSECPrimeRandom",
    "kSecAttrKeyTypeRSA",
    "kSecAttrLabel",
    "kSecAttrPath",
    "kSecAttrPort",
    "kSecAttrProtocol",
    "kSecAttrPublicKeyHash",
    "kSecAttrSecurityDomain",
    "kSecAttrSerialNumber",
    "kSecAttrServer",
    "kSecAttrService",
    "kSecAttrSynchronizable",
    "kSecAttrSynchronizableAny",
    "kSecAttrTokenID",
    "kSecAttrTokenIDSecureEnclave",
    "kSecDigestHMACKeyAttribute",
    "kSecDigestSHA1",
    "kSecDigestSHA2",
    "kSecTransformOutputAttributeName",
    "kSecEncryptionMode",
    "kSecGuestAttributeAudit",
    "kSecGuestAttributePid",
    "kSecIVKey",
    "kSecImportExportAccess",
    "kSecImportExportKeychain",
    "kSecImportExportPassphrase",
    "kSecImportItemCertChain",
    "kSecImportItemIdentity",
    "kSecImportItemKeyID",
    "kSecImportItemLabel",
    "kSecImportItemTrust",
    "kSecKeyAlgorithmECDHKeyExchangeCofactor",
    "kSecKeyAlgorithmECDHKeyExchangeCofactorX963SHA1",
    "kSecKeyAlgorithmECDHKeyExchangeCofactorX963SHA224",
    "kSecKeyAlgorithmECDHKeyExchangeCofactorX963SHA256",
    "kSecKeyAlgorithmECDHKeyExchangeCofactorX963SHA384",
    "kSecKeyAlgorithmECDHKeyExchangeCofactorX963SHA512",
    "kSecKeyAlgorithmECDHKeyExchangeStandard",
    "kSecKeyAlgorithmECDHKeyExchangeStandardX963SHA1",
    "kSecKeyAlgorithmECDHKeyExchangeStandardX963SHA224",
    "kSecKeyAlgorithmECDHKeyExchangeStandardX963SHA256",
    "kSecKeyAlgorithmECDHKeyExchangeStandardX963SHA384",
    "kSecKeyAlgorithmECDHKeyExchangeStandardX963SHA512",
    "kSecKeyAlgorithmECDSASignatureDigestX962",
    "kSecKeyAlgorithmECDSASignatureDigestX962SHA1",
    "kSecKeyAlgorithmECDSASignatureDigestX962SHA224",
    "kSecKeyAlgorithmECDSASignatureDigestX962SHA256",
    "kSecKeyAlgorithmECDSASignatureDigestX962SHA384",
    "kSecKeyAlgorithmECDSASignatureDigestX962SHA512",
    "kSecKeyAlgorithmECDSASignatureMessageX962SHA1",
    "kSecKeyAlgorithmECDSASignatureMessageX962SHA224",
    "kSecKeyAlgorithmECDSASignatureMessageX962SHA256",
    "kSecKeyAlgorithmECDSASignatureMessageX962SHA384",
    "kSecKeyAlgorithmECDSASignatureMessageX962SHA512",
    "kSecKeyAlgorithmECDSASignatureRFC4754",
    "kSecKeyAlgorithmECIESEncryptionCofactorVariableIVX963SHA224AESGCM",
    "kSecKeyAlgorithmECIESEncryptionCofactorVariableIVX963SHA256AESGCM",
    "kSecKeyAlgorithmECIESEncryptionCofactorVariableIVX963SHA384AESGCM",
    "kSecKeyAlgorithmECIESEncryptionCofactorVariableIVX963SHA512AESGCM",
    "kSecKeyAlgorithmECIESEncryptionCofactorX963SHA1AESGCM",
    "kSecKeyAlgorithmECIESEncryptionCofactorX963SHA224AESGCM",
    "kSecKeyAlgorithmECIESEncryptionCofactorX963SHA256AESGCM",
    "kSecKeyAlgorithmECIESEncryptionCofactorX963SHA384AESGCM",
    "kSecKeyAlgorithmECIESEncryptionCofactorX963SHA512AESGCM",
    "kSecKeyAlgorithmECIESEncryptionStandardVariableIVX963SHA224AESGCM",
    "kSecKeyAlgorithmECIESEncryptionStandardVariableIVX963SHA256AESGCM",
    "kSecKeyAlgorithmECIESEncryptionStandardVariableIVX963SHA384AESGCM",
    "kSecKeyAlgorithmECIESEncryptionStandardVariableIVX963SHA512AESGCM",
    "kSecKeyAlgorithmECIESEncryptionStandardX963SHA1AESGCM",
    "kSecKeyAlgorithmECIESEncryptionStandardX963SHA224AESGCM",
    "kSecKeyAlgorithmECIESEncryptionStandardX963SHA256AESGCM",
    "kSecKeyAlgorithmECIESEncryptionStandardX963SHA384AESGCM",
    "kSecKeyAlgorithmECIESEncryptionStandardX963SHA512AESGCM",
    "kSecKeyAlgorithmRSAEncryptionOAEPSHA1",
    "kSecKeyAlgorithmRSAEncryptionOAEPSHA1AESGCM",
    "kSecKeyAlgorithmRSAEncryptionOAEPSHA224",
    "kSecKeyAlgorithmRSAEncryptionOAEPSHA224AESGCM",
    "kSecKeyAlgorithmRSAEncryptionOAEPSHA256",
    "kSecKeyAlgorithmRSAEncryptionOAEPSHA256AESGCM",
    "kSecKeyAlgorithmRSAEncryptionOAEPSHA384",
    "kSecKeyAlgorithmRSAEncryptionOAEPSHA384AESGCM",
    "kSecKeyAlgorithmRSAEncryptionOAEPSHA512",
    "kSecKeyAlgorithmRSAEncryptionOAEPSHA512AESGCM",
    "kSecKeyAlgorithmRSAEncryptionPKCS1",
    "kSecKeyAlgorithmRSAEncryptionRaw",
    "kSecKeyAlgorithmRSASignatureDigestPKCS1v15Raw",
    "kSecKeyAlgorithmRSASignatureDigestPKCS1v15SHA1",
    "kSecKeyAlgorithmRSASignatureDigestPKCS1v15SHA224",
    "kSecKeyAlgorithmRSASignatureDigestPKCS1v15SHA256",
    "kSecKeyAlgorithmRSASignatureDigestPKCS1v15SHA384",
    "kSecKeyAlgorithmRSASignatureDigestPKCS1v15SHA512",
    "kSecKeyAlgorithmRSASignatureMessagePKCS1v15SHA1",
    "kSecKeyAlgorithmRSASignatureMessagePKCS1v15SHA224",
    "kSecKeyAlgorithmRSASignatureMessagePKCS1v15SHA256",
    "kSecKeyAlgorithmRSASignatureMessagePKCS1v15SHA384",
    "kSecKeyAlgorithmRSASignatureMessagePKCS1v15SHA512",
    "kSecKeyAlgorithmRSASignatureMessagePSSSHA1",
    "kSecKeyAlgorithmRSASignatureMessagePSSSHA224",
    "kSecKeyAlgorithmRSASignatureMessagePSSSHA256",
    "kSecKeyAlgorithmRSASignatureMessagePSSSHA384",
    "kSecKeyAlgorithmRSASignatureMessagePSSSHA512",
    "kSecMatchLimit",
    "kSecMatchLimitAll",
    "kSecMatchLimitOne",
    "kSecMatchTrustedOnly",
    "kSecReturnAttributes",
    "kSecReturnData",
    "kSecReturnPersistentRef",
    "kSecReturnRef",
    "kSecValueData",
    "kSecValueRef",
];

fn sec_constants() -> &'static HashMap<&'static str, usize> {
    SEC_CONSTANTS.get_or_init(|| {
        let mut map = HashMap::with_capacity(KSEC_CONSTANTS.len());
        for &name in KSEC_CONSTANTS {
            // Note: Security exports *pointers* containing `CFStringRef` values (like `const CFStringRef kSecClass`).
            let cf_str = cfstring_from_str(name) as usize;
            let slot = Box::into_raw(Box::new(cf_str)) as usize;
            map.insert(name, slot);
        }
        map
    })
}

/// Ensures Security constant tables are initialized.
pub fn ensure_security_initialized() {
    INIT_SEC.call_once(|| {
        let _ = sec_constants();
    });
}

/// Apple `SecRandomCopyBytes(SecRandomRef rnd, size_t count, void *bytes)`.
///
/// # Safety
/// `bytes` must be writable for `count` bytes.
pub unsafe extern "C" fn sec_random_copy_bytes(
    _rnd: *const c_void,
    count: usize,
    bytes: *mut u8,
) -> c_int {
    if count == 0 {
        return ERR_SEC_SUCCESS;
    }
    if bytes.is_null() {
        return ERR_SEC_PARAM;
    }
    let mut off = 0usize;
    while off < count {
        // SAFETY: `getrandom` writes directly into caller buffer `bytes`.
        let rc = unsafe { libc::getrandom(bytes.add(off).cast(), count - off, 0) };
        if rc < 0 {
            if std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR) {
                continue;
            }
            return ERR_SEC_UNIMPLEMENTED;
        }
        off += rc as usize;
    }
    ERR_SEC_SUCCESS
}

fn query_key(query: CFDictionaryRef) -> String {
    let svc_k = cfstring_from_str("kSecAttrService");
    let acct_k = cfstring_from_str("kSecAttrAccount");
    let svc = cfstring_to_rust(cf_dictionary_get_value(query, svc_k)).unwrap_or_default();
    let acct = cfstring_to_rust(cf_dictionary_get_value(query, acct_k)).unwrap_or_default();
    format!("{svc}:{acct}")
}

/// Basic in-memory `SecItemAdd`.
///
/// # Safety
/// `attributes` must be a valid CoreFoundation dictionary.
pub unsafe extern "C" fn sec_item_add(
    attributes: CFDictionaryRef,
    _result: *mut CFTypeRef,
) -> c_int {
    if attributes.is_null() {
        return ERR_SEC_PARAM;
    }
    let key = query_key(attributes);
    let val_k = cfstring_from_str("kSecValueData");
    let data_ref = cf_dictionary_get_value(attributes, val_k);
    let len = unloved_corefoundation::cf_data_get_length(data_ref).max(0) as usize;
    let ptr = unloved_corefoundation::cf_data_get_byte_ptr(data_ref);
    let bytes = if !ptr.is_null() && len > 0 {
        unsafe { std::slice::from_raw_parts(ptr, len) }.to_vec()
    } else {
        Vec::new()
    };

    let mut store = keychain().lock().unwrap();
    if store.contains_key(&key) {
        return ERR_SEC_DUPLICATE_ITEM;
    }
    store.insert(key, bytes);
    ERR_SEC_SUCCESS
}

/// Basic in-memory `SecItemCopyMatching`.
///
/// # Safety
/// `query` must be a valid CoreFoundation dictionary and `result` null or writable.
pub unsafe extern "C" fn sec_item_copy_matching(
    query: CFDictionaryRef,
    result: *mut CFTypeRef,
) -> c_int {
    if query.is_null() {
        return ERR_SEC_PARAM;
    }
    let key = query_key(query);
    let store = keychain().lock().unwrap();
    let Some(bytes) = store.get(&key) else {
        return ERR_SEC_ITEM_NOT_FOUND;
    };
    if !result.is_null() {
        let data = unsafe { cf_data_create(ptr::null(), bytes.as_ptr(), bytes.len() as isize) };
        unsafe { *result = data };
    }
    ERR_SEC_SUCCESS
}

/// Basic in-memory `SecItemDelete`.
pub extern "C" fn sec_item_delete(query: CFDictionaryRef) -> c_int {
    if query.is_null() {
        return ERR_SEC_PARAM;
    }
    let key = query_key(query);
    let mut store = keychain().lock().unwrap();
    if store.remove(&key).is_some() {
        ERR_SEC_SUCCESS
    } else {
        ERR_SEC_ITEM_NOT_FOUND
    }
}

pub extern "C" fn sec_certificate_create_with_data(
    _alloc: *const c_void,
    data: CFDataRef,
) -> CFTypeRef {
    cf_retain(data)
}

pub extern "C" fn sec_certificate_copy_data(cert: CFTypeRef) -> CFDataRef {
    cf_retain(cert)
}

pub extern "C" fn sec_policy_create_basic_x509() -> CFTypeRef {
    cfstring_from_str("SecPolicyBasicX509")
}

pub extern "C" fn sec_policy_create_ssl(_server: u8, _hostname: CFTypeRef) -> CFTypeRef {
    cfstring_from_str("SecPolicySSL")
}

pub extern "C" fn sec_trust_copy_certificates(_trust: CFTypeRef) -> CFArrayRef {
    unsafe { cf_array_create(ptr::null(), ptr::null(), 0, ptr::null()) }
}

/// # Safety
/// `trust_out` must be writable.
pub unsafe extern "C" fn sec_trust_create_with_certificates(
    certs: CFTypeRef,
    _policies: CFTypeRef,
    trust_out: *mut CFTypeRef,
) -> c_int {
    if trust_out.is_null() {
        return ERR_SEC_PARAM;
    }
    // SAFETY: Caller passes writable output slot.
    unsafe { *trust_out = cf_retain(certs) };
    ERR_SEC_SUCCESS
}

/// # Safety
/// `result` must be writable.
pub unsafe extern "C" fn sec_trust_get_trust_result(_trust: CFTypeRef, result: *mut u32) -> c_int {
    if result.is_null() {
        return ERR_SEC_PARAM;
    }
    // kSecTrustResultUnspecified = 4 (trusted according to system/custom anchors)
    // SAFETY: Caller passes writable `SecTrustResultType*`.
    unsafe { *result = 4 };
    ERR_SEC_SUCCESS
}

pub extern "C" fn sec_trust_set_anchor_certificates(
    _trust: CFTypeRef,
    _anchors: CFArrayRef,
) -> c_int {
    ERR_SEC_SUCCESS
}

pub extern "C" fn sec_trust_set_anchor_certificates_only(_trust: CFTypeRef, _only: u8) -> c_int {
    ERR_SEC_SUCCESS
}

/// Resolves `Security.framework` symbols.
#[must_use]
pub fn resolve_security_symbol(symbol_name: &str) -> Option<usize> {
    ensure_security_initialized();
    let normalized = symbol_name.strip_prefix('_').unwrap_or(symbol_name);

    if let Some(&slot) = sec_constants().get(normalized) {
        return Some(slot);
    }

    let addr: usize = match normalized {
        "kSecRandomDefault" => (&raw const K_SEC_RANDOM_DEFAULT) as usize,
        "SecRandomCopyBytes" => sec_random_copy_bytes as *const () as usize,
        "SecItemAdd" => sec_item_add as *const () as usize,
        "SecItemCopyMatching" => sec_item_copy_matching as *const () as usize,
        "SecItemDelete" => sec_item_delete as *const () as usize,
        "SecCertificateCreateWithData" => sec_certificate_create_with_data as *const () as usize,
        "SecCertificateCopyData" => sec_certificate_copy_data as *const () as usize,
        "SecPolicyCreateBasicX509" => sec_policy_create_basic_x509 as *const () as usize,
        "SecPolicyCreateSSL" => sec_policy_create_ssl as *const () as usize,
        "SecTrustCopyCertificateChain" => sec_trust_copy_certificates as *const () as usize,
        "SecTrustCreateWithCertificates" => {
            sec_trust_create_with_certificates as *const () as usize
        }
        "SecTrustGetTrustResult" => sec_trust_get_trust_result as *const () as usize,
        "SecTrustSetAnchorCertificates" => sec_trust_set_anchor_certificates as *const () as usize,
        "SecTrustSetAnchorCertificatesOnly" => {
            sec_trust_set_anchor_certificates_only as *const () as usize
        }
        "AuthorizationCopyRights" | "AuthorizationRightGet" | "AuthorizationRightSet" => {
            sec_auth_denied as *const () as usize
        }
        "AuthorizationFree" => sec_noop_zero as *const () as usize,
        "SecCodeCopyDesignatedRequirement" => sec_err_unimplemented as *const () as usize,
        "SecTransformConnectTransforms"
        | "SecTransformCreateGroupTransform"
        | "SecTransformCreateReadTransformWithReadStream"
        | "SecVerifyTransformCreate" => sec_null as *const () as usize,
        _ => return None,
    };
    Some(addr)
}

extern "C" fn sec_auth_denied() -> c_int {
    -60005 // errAuthorizationDenied
}

extern "C" fn sec_err_unimplemented() -> c_int {
    ERR_SEC_UNIMPLEMENTED
}

extern "C" fn sec_noop_zero() -> c_int {
    0
}

extern "C" fn sec_null() -> *const c_void {
    ptr::null()
}

#[cfg(test)]
mod tests {
    use super::*;
    use unloved_corefoundation::{
        cf_dictionary_create_mutable, cf_dictionary_set_value, cf_release,
    };

    #[test]
    fn sec_random_and_keychain_store_work() {
        let mut buf = [0u8; 32];
        assert_eq!(
            unsafe { sec_random_copy_bytes(ptr::null(), buf.len(), buf.as_mut_ptr()) },
            ERR_SEC_SUCCESS
        );
        assert!(buf.iter().any(|&b| b != 0));

        let attrs = cf_dictionary_create_mutable(ptr::null(), 4, ptr::null(), ptr::null());
        let svc_k = cfstring_from_str("kSecAttrService");
        let svc_v = cfstring_from_str("unloved.test");
        let acct_k = cfstring_from_str("kSecAttrAccount");
        let acct_v = cfstring_from_str("user");
        let val_k = cfstring_from_str("kSecValueData");
        let payload = b"secret-token";
        let val_v =
            unsafe { cf_data_create(ptr::null(), payload.as_ptr(), payload.len() as isize) };

        cf_dictionary_set_value(attrs, svc_k, svc_v);
        cf_dictionary_set_value(attrs, acct_k, acct_v);
        cf_dictionary_set_value(attrs, val_k, val_v);

        assert_eq!(
            unsafe { sec_item_add(attrs, ptr::null_mut()) },
            ERR_SEC_SUCCESS
        );
        let mut out: CFTypeRef = ptr::null();
        assert_eq!(
            unsafe { sec_item_copy_matching(attrs, &raw mut out) },
            ERR_SEC_SUCCESS
        );
        assert!(!out.is_null());
        cf_release(out);
        assert_eq!(sec_item_delete(attrs), ERR_SEC_SUCCESS);
        assert_eq!(sec_item_delete(attrs), ERR_SEC_ITEM_NOT_FOUND);
        cf_release(attrs);
    }
}

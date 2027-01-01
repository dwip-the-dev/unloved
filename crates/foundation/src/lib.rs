//! Foundation framework compatibility subsystem for Unloved.
//!
//! Registers core Foundation Objective-C classes (`NSString`, `NSMutableString`,
//! `NSArray`, `NSMutableArray`, `NSDictionary`, `NSMutableDictionary`,
//! `NSData`, `NSNumber`, `NSURL`, `NSBundle`, `NSProcessInfo`, `NSFileManager`,
//! `NSAutoreleasePool`, `NSRunLoop`) backed by toll-free CoreFoundation storage
//! and Linux host APIs, plus `NSLog`.

pub mod array;
pub mod autoreleasepool;
pub mod bundle;
pub mod classes;
pub mod data;
pub mod dictionary;
pub mod file_wrapper;
pub mod filemanager;
pub mod number;
pub mod plist;
pub mod process;
pub mod string;
pub mod url;

use array::*;
use autoreleasepool::*;
use bundle::*;
use data::*;
use dictionary::*;
use filemanager::*;
use number::*;
use process::*;
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr, CString};
use std::ptr;
use std::sync::Once;
use std::sync::{Mutex, OnceLock};
use string::*;
use url::*;

use thiserror::Error;
use unloved_corefoundation::{
    cf_array_append_value, cf_array_create, cf_array_create_mutable, cf_array_get_count,
    cf_array_get_value_at_index, cf_bundle_get_main_bundle, cf_data_create, cf_data_get_byte_ptr,
    cf_data_get_length, cf_dictionary_create_mutable, cf_dictionary_get_count,
    cf_dictionary_get_value, cf_dictionary_set_value, cf_payload_ref, cf_release, cf_retain,
    cf_string_get_length, cfstring_from_str, cfstring_to_rust, CfPayload,
    CF_CONSTANT_STRING_CLASS_REF,
};
use unloved_objc::{
    class_add_method, objc_autorelease_pool_pop, objc_autorelease_pool_push, register_native_class,
    sel_register_name, Id, ObjcObject, Sel,
};

/// Errors produced by Foundation compatibility APIs.
#[derive(Debug, Error)]
pub enum FoundationError {
    #[error("Foundation API is not yet implemented: {0}")]
    NotImplemented(&'static str),
}

static INIT_FOUNDATION: Once = Once::new();
static mut NS_KEY_VAL_INDEXES: usize = 0;
static mut NS_KEY_VAL_KIND: usize = 0;
static mut NS_KEY_VAL_NEW: usize = 0;
static mut NS_KEY_VAL_OLD: usize = 0;
static mut NS_KEY_VAL_PRIOR: usize = 0;
static mut NS_LOCALIZED_DESC: usize = 0;

/// Ensures all Foundation Objective-C classes are registered in `unloved-objc`.
pub fn ensure_foundation_initialized() {
    INIT_FOUNDATION.call_once(|| {
        unsafe {
            NS_KEY_VAL_INDEXES = cfstring_from_str("indexes") as usize;
            NS_KEY_VAL_KIND = cfstring_from_str("kind") as usize;
            NS_KEY_VAL_NEW = cfstring_from_str("new") as usize;
            NS_KEY_VAL_OLD = cfstring_from_str("old") as usize;
            NS_KEY_VAL_PRIOR = cfstring_from_str("notificationIsPrior") as usize;
            NS_LOCALIZED_DESC = cfstring_from_str("NSLocalizedDescription") as usize;
        }
        string::register_nsstring();
        array::register_nsarray();
        dictionary::register_nsdictionary();
        data::register_nsdata();
        number::register_nsnumber();
        url::register_nsurl();
        bundle::register_nsbundle();
        process::register_nsprocessinfo();
        filemanager::register_nsfilemanager();
        file_wrapper::register_nsfilewrapper();
        autoreleasepool::register_nsautoreleasepool();
        unloved_objc::foundation_runloop::register_runloop_classes();
        classes::register_extended_foundation_classes();
    });
}

#[repr(C)]
#[derive(Clone, Copy)]
struct NSRange {
    location: usize,
    length: usize,
}

extern "C" fn foundation_string_from_range(range: NSRange) -> Id {
    cfstring_from_str(&format!("{{{}, {}}}", range.location, range.length))
        .cast_mut()
        .cast()
}

extern "C" fn foundation_range_from_string(s: Id) -> NSRange {
    let text = cfstring_to_rust(s.cast()).unwrap_or_default();
    let trimmed = text.trim().trim_start_matches('{').trim_end_matches('}');
    let mut parts = trimmed
        .split(',')
        .map(|p| p.trim().parse::<usize>().unwrap_or(0));
    let location = parts.next().unwrap_or(0);
    let length = parts.next().unwrap_or(0);
    NSRange { location, length }
}

pub fn resolve_foundation_symbol(symbol_name: &str) -> Option<usize> {
    ensure_foundation_initialized();

    if let Some(addr) = unloved_objc::resolve_objc_symbol(symbol_name) {
        return Some(addr);
    }
    if let Some(addr) = unloved_corefoundation::resolve_corefoundation_symbol(symbol_name) {
        return Some(addr);
    }

    let normalized = symbol_name.strip_prefix('_').unwrap_or(symbol_name);
    let addr: usize = match normalized {
        "NSLog" => autoreleasepool::foundation_nslog as *const () as usize,
        "NSKeyValueChangeIndexesKey" => (&raw const NS_KEY_VAL_INDEXES) as usize,
        "NSKeyValueChangeKindKey" => (&raw const NS_KEY_VAL_KIND) as usize,
        "NSKeyValueChangeNewKey" => (&raw const NS_KEY_VAL_NEW) as usize,
        "NSKeyValueChangeOldKey" => (&raw const NS_KEY_VAL_OLD) as usize,
        "NSKeyValueChangeNotificationIsPriorKey" => (&raw const NS_KEY_VAL_PRIOR) as usize,
        "NSLocalizedDescriptionKey" => (&raw const NS_LOCALIZED_DESC) as usize,
        "NSCocoaErrorDomain" => (&raw const classes::NS_COCOA_ERROR_DOMAIN) as usize,
        "NSFilePathErrorKey" => (&raw const classes::NS_FILE_PATH_ERROR_KEY) as usize,
        "NSLocalizedFailureReasonErrorKey" => {
            (&raw const classes::NS_LOCALIZED_FAILURE_REASON_ERROR_KEY) as usize
        }
        "NSUnderlyingErrorKey" => (&raw const classes::NS_UNDERLYING_ERROR_KEY) as usize,
        "NSFileSize" => (&raw const classes::NS_FILE_SIZE_KEY) as usize,
        "NSFileCreationDate" => (&raw const classes::NS_FILE_CREATION_DATE_KEY) as usize,
        "NSFileGroupOwnerAccountID" => foundation_const_slot("NSFileGroupOwnerAccountID"),
        "NSFileModificationDate" => foundation_const_slot("NSFileModificationDate"),
        "NSFileOwnerAccountID" => foundation_const_slot("NSFileOwnerAccountID"),
        "NSFilePosixPermissions" => foundation_const_slot("NSFilePosixPermissions"),
        "NSFileType" => foundation_const_slot("NSFileType"),
        "NSFileTypeDirectory" => foundation_const_slot("NSFileTypeDirectory"),
        "NSIsNilTransformerName" => foundation_const_slot("NSIsNilTransformerName"),
        "NSLocalizedRecoveryOptionsErrorKey" => {
            foundation_const_slot("NSLocalizedRecoveryOptionsErrorKey")
        }
        "NSLocalizedRecoverySuggestionErrorKey" => {
            foundation_const_slot("NSLocalizedRecoverySuggestionErrorKey")
        }
        "NSMultipleUnderlyingErrorsKey" => foundation_const_slot("NSMultipleUnderlyingErrorsKey"),
        "NSPOSIXErrorDomain" => foundation_const_slot("NSPOSIXErrorDomain"),
        "NSPresentationIntentAttributeName" => {
            foundation_const_slot("NSPresentationIntentAttributeName")
        }
        "NSURLErrorFailingURLErrorKey" => foundation_const_slot("NSURLErrorFailingURLErrorKey"),
        "NSUbiquitousKeyValueStoreChangedKeysKey" => {
            foundation_const_slot("NSUbiquitousKeyValueStoreChangedKeysKey")
        }
        "NSUbiquitousKeyValueStoreDidChangeExternallyNotification" => {
            foundation_const_slot("NSUbiquitousKeyValueStoreDidChangeExternallyNotification")
        }
        "NSUndoManagerDidRedoChangeNotification" => {
            foundation_const_slot("NSUndoManagerDidRedoChangeNotification")
        }
        "NSUndoManagerDidUndoChangeNotification" => {
            foundation_const_slot("NSUndoManagerDidUndoChangeNotification")
        }
        "NSURLSessionTransferSizeUnknown" => {
            static UNKNOWN: i64 = -1;
            (&raw const UNKNOWN) as usize
        }
        "NSUserName" => foundation_user_name as *const () as usize,
        "NSHomeDirectoryForUser" => foundation_home_directory_for_user as *const () as usize,
        "NSMouseInRect" => foundation_mouse_in_rect as *const () as usize,
        "NSCurrentLocaleDidChangeNotification" => {
            (&raw const classes::NS_CURRENT_LOCALE_DID_CHANGE) as usize
        }
        "NSLocaleCountryCode" => (&raw const classes::NS_LOCALE_COUNTRY_CODE) as usize,
        "NSLocaleLanguageCode" => (&raw const classes::NS_LOCALE_LANGUAGE_CODE) as usize,
        "NSLocaleScriptCode" => (&raw const classes::NS_LOCALE_SCRIPT_CODE) as usize,
        "NSLocaleVariantCode" => (&raw const classes::NS_LOCALE_VARIANT_CODE) as usize,
        "__NSArray0__" => (&raw const classes::NS_ARRAY0_EMPTY) as usize,
        "NSZeroPoint" => (&raw const classes::NS_ZERO_POINT) as usize,
        "NSZeroRect" => (&raw const classes::NS_ZERO_RECT) as usize,
        "NSEqualSizes" => classes::foundation_equal_sizes as *const () as usize,
        "NSPointInRect" => classes::foundation_point_in_rect as *const () as usize,
        "NSSelectorFromString" => classes::foundation_selector_from_string as *const () as usize,
        "NSStringFromSelector" => classes::foundation_string_from_selector as *const () as usize,
        "NSStringFromClass" => classes::foundation_string_from_class as *const () as usize,
        "NSStringFromRange" => foundation_string_from_range as *const () as usize,
        "NSRangeFromString" => foundation_range_from_string as *const () as usize,
        "NSTemporaryDirectory" => classes::foundation_temporary_directory as *const () as usize,
        "NSHomeDirectory" => foundation_home_directory as *const () as usize,
        "NSSearchPathForDirectoriesInDomains" => {
            foundation_search_path_for_directories_in_domains as *const () as usize
        }
        _ => return None,
    };
    Some(addr)
}

fn foundation_const_slot(name: &'static str) -> usize {
    static SLOTS: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<&'static str, usize>>,
    > = std::sync::OnceLock::new();
    let map = SLOTS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let mut guard = map.lock().unwrap();
    *guard.entry(name).or_insert_with(|| {
        let p = cfstring_from_str(name);
        Box::into_raw(Box::new(p)) as usize
    })
}

extern "C" fn foundation_user_name() -> Id {
    let name = std::env::var("USER")
        .or_else(|_| std::env::var("LOGNAME"))
        .unwrap_or_else(|_| "user".to_string());
    cfstring_from_str(&name).cast_mut().cast()
}

extern "C" fn foundation_home_directory_for_user(_user: Id) -> Id {
    foundation_home_directory()
}

extern "C" fn foundation_mouse_in_rect(
    p: classes::NSPoint,
    r: classes::NSRect,
    _flipped: bool,
) -> bool {
    classes::foundation_point_in_rect(p, r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use unloved_objc::msg_send::unloved_objc_msgSend;

    #[test]
    fn foundation_nsstring_and_nsarray_msg_send_work() {
        ensure_foundation_initialized();
        let ns_str_cls = unsafe { unloved_objc::objc_get_class(c"NSString".as_ptr()) };
        let ns_arr_cls = unsafe { unloved_objc::objc_get_class(c"NSMutableArray".as_ptr()) };
        assert!(!ns_str_cls.is_null() && !ns_arr_cls.is_null());

        let msg1: extern "C" fn(Id, Sel, *const c_char) -> Id =
            unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
        let msg0_id: extern "C" fn(Id, Sel) -> Id =
            unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
        let msg0_usize: extern "C" fn(Id, Sel) -> usize =
            unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
        let msg_add: extern "C" fn(Id, Sel, Id) =
            unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };

        let s = msg1(
            ns_str_cls.cast(),
            sel_register_name(c"stringWithUTF8String:".as_ptr()),
            c"hello-foundation".as_ptr(),
        );
        assert_eq!(msg0_usize(s, sel_register_name(c"length".as_ptr())), 16);

        let arr = msg0_id(ns_arr_cls.cast(), sel_register_name(c"array".as_ptr()));
        msg_add(arr, sel_register_name(c"addObject:".as_ptr()), s);
        assert_eq!(msg0_usize(arr, sel_register_name(c"count".as_ptr())), 1);
    }

    #[test]
    fn search_path_returns_downloads_directory() {
        ensure_foundation_initialized();
        let arr = foundation_search_path_for_directories_in_domains(15, 1, true);
        assert!(!arr.is_null());
        let first = unloved_corefoundation::cf_array_get_value_at_index(arr.cast(), 0);
        let path = unloved_corefoundation::cfstring_to_rust(first).unwrap_or_default();
        assert!(
            path.ends_with("Downloads"),
            "unexpected downloads path: {path}"
        );
    }
}

//! HLE implementations for desktop Objective-C/AppKit apps (starting with
//! `Itsycal 0.15.15`): real `Foundation`/`CoreGraphics` rect & range geometry,
//! empty dictionary singleton, AppKit/CF/EventKit/CoreServices constants,
//! lightweight `EventKit` / `ScriptingBridge` classes, and neutral Sparkle
//! (`libxar`, `libbz2`, `Security`, `LSSharedFileList`) defaults.

use std::collections::HashMap;
use std::ffi::{c_int, c_void};
use std::ptr;
use std::sync::OnceLock;

use unloved_corefoundation::{cf_dictionary_create_mutable, cfstring_from_str};
use unloved_objc::objc_get_class;

extern "C" fn ret_zero() -> usize {
    0
}

extern "C" fn ret_neg1() -> c_int {
    -1
}

extern "C" fn ret_true() -> bool {
    true
}

extern "C" fn ret_unit() {}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct CgPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct CgSize {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct CgRect {
    origin: CgPoint,
    size: CgSize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct NsRange {
    location: usize,
    length: usize,
}

impl CgRect {
    fn is_empty(self) -> bool {
        self.size.width <= 0.0 || self.size.height <= 0.0
    }
    fn min_x(self) -> f64 {
        self.origin.x.min(self.origin.x + self.size.width)
    }
    fn max_x(self) -> f64 {
        self.origin.x.max(self.origin.x + self.size.width)
    }
    fn min_y(self) -> f64 {
        self.origin.y.min(self.origin.y + self.size.height)
    }
    fn max_y(self) -> f64 {
        self.origin.y.max(self.origin.y + self.size.height)
    }
}

extern "C" fn ns_equal_rects(a: CgRect, b: CgRect) -> bool {
    if a.is_empty() && b.is_empty() {
        return true;
    }
    a.origin.x == b.origin.x
        && a.origin.y == b.origin.y
        && a.size.width == b.size.width
        && a.size.height == b.size.height
}

extern "C" fn ns_contains_rect(outer: CgRect, inner: CgRect) -> bool {
    if outer.is_empty() || inner.is_empty() {
        return false;
    }
    inner.min_x() >= outer.min_x()
        && inner.max_x() <= outer.max_x()
        && inner.min_y() >= outer.min_y()
        && inner.max_y() <= outer.max_y()
}

extern "C" fn ns_inset_rect(r: CgRect, dx: f64, dy: f64) -> CgRect {
    CgRect {
        origin: CgPoint {
            x: r.origin.x + dx,
            y: r.origin.y + dy,
        },
        size: CgSize {
            width: r.size.width - 2.0 * dx,
            height: r.size.height - 2.0 * dy,
        },
    }
}

extern "C" fn ns_offset_rect(r: CgRect, dx: f64, dy: f64) -> CgRect {
    CgRect {
        origin: CgPoint {
            x: r.origin.x + dx,
            y: r.origin.y + dy,
        },
        size: r.size,
    }
}

extern "C" fn ns_union_rect(a: CgRect, b: CgRect) -> CgRect {
    if a.is_empty() {
        return b;
    }
    if b.is_empty() {
        return a;
    }
    let min_x = a.min_x().min(b.min_x());
    let min_y = a.min_y().min(b.min_y());
    let max_x = a.max_x().max(b.max_x());
    let max_y = a.max_y().max(b.max_y());
    CgRect {
        origin: CgPoint { x: min_x, y: min_y },
        size: CgSize {
            width: max_x - min_x,
            height: max_y - min_y,
        },
    }
}

extern "C" fn ns_intersection_range(a: NsRange, b: NsRange) -> NsRange {
    let start = a.location.max(b.location);
    let end = a
        .location
        .saturating_add(a.length)
        .min(b.location.saturating_add(b.length));
    if end <= start {
        NsRange {
            location: 0,
            length: 0,
        }
    } else {
        NsRange {
            location: start,
            length: end - start,
        }
    }
}

/// CoreGraphics `CGRectDivide(rect, slice, remainder, amount, edge)`.
/// Edge: 0 = minX, 1 = minY, 2 = maxX, 3 = maxY.
unsafe extern "C" fn cg_rect_divide(
    rect: CgRect,
    slice: *mut CgRect,
    remainder: *mut CgRect,
    amount: f64,
    edge: u32,
) {
    let a = amount.max(0.0);
    let (s, r) = match edge {
        0 => {
            let cut = a.min(rect.size.width.max(0.0));
            (
                CgRect {
                    origin: rect.origin,
                    size: CgSize {
                        width: cut,
                        height: rect.size.height,
                    },
                },
                CgRect {
                    origin: CgPoint {
                        x: rect.origin.x + cut,
                        y: rect.origin.y,
                    },
                    size: CgSize {
                        width: rect.size.width - cut,
                        height: rect.size.height,
                    },
                },
            )
        }
        1 => {
            let cut = a.min(rect.size.height.max(0.0));
            (
                CgRect {
                    origin: rect.origin,
                    size: CgSize {
                        width: rect.size.width,
                        height: cut,
                    },
                },
                CgRect {
                    origin: CgPoint {
                        x: rect.origin.x,
                        y: rect.origin.y + cut,
                    },
                    size: CgSize {
                        width: rect.size.width,
                        height: rect.size.height - cut,
                    },
                },
            )
        }
        2 => {
            let cut = a.min(rect.size.width.max(0.0));
            (
                CgRect {
                    origin: CgPoint {
                        x: rect.origin.x + rect.size.width - cut,
                        y: rect.origin.y,
                    },
                    size: CgSize {
                        width: cut,
                        height: rect.size.height,
                    },
                },
                CgRect {
                    origin: rect.origin,
                    size: CgSize {
                        width: rect.size.width - cut,
                        height: rect.size.height,
                    },
                },
            )
        }
        _ => {
            let cut = a.min(rect.size.height.max(0.0));
            (
                CgRect {
                    origin: CgPoint {
                        x: rect.origin.x,
                        y: rect.origin.y + rect.size.height - cut,
                    },
                    size: CgSize {
                        width: rect.size.width,
                        height: cut,
                    },
                },
                CgRect {
                    origin: rect.origin,
                    size: CgSize {
                        width: rect.size.width,
                        height: rect.size.height - cut,
                    },
                },
            )
        }
    };
    if !slice.is_null() {
        unsafe { *slice = s };
    }
    if !remainder.is_null() {
        unsafe { *remainder = r };
    }
}

extern "C" fn empty_dict_instance() -> *const c_void {
    static DICT: OnceLock<usize> = OnceLock::new();
    *DICT.get_or_init(|| {
        cf_dictionary_create_mutable(ptr::null(), 0, ptr::null(), ptr::null()) as usize
    }) as *const c_void
}

const DESKTOP_CONSTANTS: &[(&str, &str)] = &[
    // AppKit
    ("NSBaselineOffsetAttributeName", "NSBaselineOffset"),
    (
        "NSContinuouslyUpdatesValueBindingOption",
        "NSContinuouslyUpdatesValue",
    ),
    (
        "NSMultipleValuesPlaceholderBindingOption",
        "NSMultipleValuesPlaceholder",
    ),
    (
        "NSNoSelectionPlaceholderBindingOption",
        "NSNoSelectionPlaceholder",
    ),
    (
        "NSNotApplicablePlaceholderBindingOption",
        "NSNotApplicablePlaceholder",
    ),
    ("NSNullPlaceholderBindingOption", "NSNullPlaceholder"),
    ("NSObservedKeyPathKey", "NSObservedKeyPath"),
    ("NSObservedObjectKey", "NSObservedObject"),
    ("NSOptionsKey", "NSOptions"),
    ("NSValueTransformerBindingOption", "NSValueTransformer"),
    ("NSWindowDidMoveNotification", "NSWindowDidMoveNotification"),
    (
        "NSWindowDidResizeNotification",
        "NSWindowDidResizeNotification",
    ),
    ("NSWorkspaceRecycleOperation", "recycle"),
    (
        "NSWorkspaceWillPowerOffNotification",
        "NSWorkspaceWillPowerOffNotification",
    ),
    // CoreFoundation / Foundation
    (
        "NSCalendarDayChangedNotification",
        "NSCalendarDayChangedNotification",
    ),
    ("NSCalendarIdentifierISO8601", "iso8601"),
    (
        "NSInternalInconsistencyException",
        "NSInternalInconsistencyException",
    ),
    ("NSLocaleGroupingSeparator", ","),
    (
        "NSSystemClockDidChangeNotification",
        "NSSystemClockDidChangeNotification",
    ),
    (
        "NSSystemTimeZoneDidChangeNotification",
        "NSSystemTimeZoneDidChangeNotification",
    ),
    ("NSURLTagNamesKey", "NSURLTagNamesKey"),
    (
        "NSKeyedUnarchiveFromDataTransformerName",
        "NSKeyedUnarchiveFromData",
    ),
    ("NSNegateBooleanTransformerName", "NSNegateBoolean"),
    ("kCFPreferencesAnyHost", "kCFPreferencesAnyHost"),
    ("kCFPreferencesCurrentUser", "kCFPreferencesCurrentUser"),
    // EventKit
    (
        "EKEventStoreChangedNotification",
        "EKEventStoreChangedNotification",
    ),
    // CoreServices / LaunchServices / UTType
    ("kLSSharedFileListItemLast", "kLSSharedFileListItemLast"),
    (
        "kLSSharedFileListSessionLoginItems",
        "kLSSharedFileListSessionLoginItems",
    ),
    ("kUTTagClassFilenameExtension", "public.filename-extension"),
    ("kUTTypeApplication", "com.apple.application"),
    ("kUTTypeBundle", "com.apple.bundle"),
    ("kUTTypeData", "public.data"),
];

fn constant_slot(name: &str) -> Option<usize> {
    static SLOTS: OnceLock<HashMap<&'static str, Box<usize>>> = OnceLock::new();
    let map = SLOTS.get_or_init(|| {
        let mut m = HashMap::new();
        for &(sym, val) in DESKTOP_CONSTANTS {
            let cf = cfstring_from_str(val) as usize;
            m.insert(sym, Box::new(cf));
        }
        m
    });
    map.get(name).map(|b| (&**b as *const usize) as usize)
}

fn empty_dict_slot() -> usize {
    static SLOT: OnceLock<Box<usize>> = OnceLock::new();
    let b = SLOT.get_or_init(|| Box::new(empty_dict_instance() as usize));
    (&**b as *const usize) as usize
}

/// Resolves HLE symbols needed by desktop Objective-C/AppKit apps (`Itsycal`, etc.).
pub(crate) fn resolve_desktop_hle_symbol(symbol: &str) -> Option<usize> {
    let norm = symbol.strip_prefix('_').unwrap_or(symbol);

    if let Some(addr) = constant_slot(norm) {
        return Some(addr);
    }

    let addr = match norm {
        // Foundation / CoreGraphics geometry
        "NSContainsRect" => ns_contains_rect as *const () as usize,
        "NSEqualRects" => ns_equal_rects as *const () as usize,
        "NSInsetRect" => ns_inset_rect as *const () as usize,
        "NSOffsetRect" => ns_offset_rect as *const () as usize,
        "NSUnionRect" => ns_union_rect as *const () as usize,
        "NSIntersectionRange" => ns_intersection_range as *const () as usize,
        "CGRectDivide" => cg_rect_divide as *const () as usize,
        "NSRectFillUsingOperation" => ret_unit as *const () as usize,

        // Foundation singleton / binding helper
        "__NSDictionary0__" => empty_dict_slot(),
        "_NSDictionaryOfVariableBindings" => empty_dict_instance as *const () as usize,

        // CoreFoundation preferences
        "CFPreferencesSetValue" => ret_unit as *const () as usize,
        "CFPreferencesSynchronize" => ret_true as *const () as usize,

        // Carbon / CoreAudio
        "GetEventClass" => ret_zero as *const () as usize,
        "AudioObjectHasProperty" => ret_zero as *const () as usize,

        // CoreServices (Sparkle / login items / UTType)
        "FSCopyObjectSync"
        | "FSGetCatalogInfo"
        | "FSPathMakeRefWithOptions"
        | "LSSharedFileListInsertItemURL"
        | "LSSharedFileListItemCopyResolvedURL"
        | "LSSharedFileListItemRemove" => ret_neg1 as *const () as usize,
        "LSCopyDefaultRoleHandlerForContentType"
        | "LSSharedFileListCopySnapshot"
        | "LSSharedFileListCreate"
        | "UTTypeCreatePreferredIdentifierForTag" => ret_zero as *const () as usize,

        // Security (Sparkle code-signature verification)
        "SecRequirementCopyString" | "SecStaticCodeCheckValidityWithErrors" => {
            ret_neg1 as *const () as usize
        }

        // libbz2 & libxar (Sparkle updater archives)
        "BZ2_bzRead"
        | "BZ2_bzReadClose"
        | "BZ2_bzReadOpen"
        | "xar_close"
        | "xar_extract_tofile"
        | "xar_file_first"
        | "xar_file_next"
        | "xar_get_path"
        | "xar_get_safe_path"
        | "xar_iter_new"
        | "xar_open"
        | "xar_prop_get"
        | "xar_subdoc_first"
        | "xar_subdoc_name"
        | "xar_subdoc_next"
        | "xar_subdoc_prop_get" => ret_zero as *const () as usize,

        _ => {
            // Optional macOS EventKit & ScriptingBridge classes
            if let Some(cls_name) = norm.strip_prefix("OBJC_CLASS_$_") {
                if matches!(
                    cls_name,
                    "EKAlarm"
                        | "EKEvent"
                        | "EKEventStore"
                        | "EKRecurrenceEnd"
                        | "EKRecurrenceRule"
                        | "SBApplication"
                ) {
                    return Some(unsafe { objc_get_class(c"NSObject".as_ptr()) as usize });
                }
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
    fn rect_geometry_matches_appkit() {
        let a = CgRect {
            origin: CgPoint { x: 10.0, y: 20.0 },
            size: CgSize {
                width: 100.0,
                height: 50.0,
            },
        };
        let b = ns_inset_rect(a, 5.0, 10.0);
        assert_eq!(b.origin, CgPoint { x: 15.0, y: 30.0 });
        assert_eq!(
            b.size,
            CgSize {
                width: 90.0,
                height: 30.0
            }
        );
        assert!(ns_contains_rect(a, b));
        assert!(!ns_contains_rect(b, a));
        assert!(ns_equal_rects(ns_union_rect(a, b), a));
        let mut s = CgRect {
            origin: CgPoint { x: 0.0, y: 0.0 },
            size: CgSize {
                width: 0.0,
                height: 0.0,
            },
        };
        let mut r = s;
        unsafe { cg_rect_divide(a, &raw mut s, &raw mut r, 30.0, 0) };
        assert_eq!(s.size.width, 30.0);
        assert_eq!(r.origin.x, 40.0);
        assert_eq!(r.size.width, 70.0);
    }

    #[test]
    fn resolves_itsycal_symbols() {
        assert!(resolve_desktop_hle_symbol("_NSKeyedUnarchiveFromDataTransformerName").is_some());
        assert!(resolve_desktop_hle_symbol("___NSDictionary0__").is_some());
        assert!(resolve_desktop_hle_symbol("_OBJC_CLASS_$_EKEventStore").is_some());
        assert!(resolve_desktop_hle_symbol("_OBJC_CLASS_$_SBApplication").is_some());
        assert!(resolve_desktop_hle_symbol("_CGRectDivide").is_some());
    }
}

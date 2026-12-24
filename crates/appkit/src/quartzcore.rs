//! QuartzCore (`CALayer`, `CATransaction`, `CATransform3D`, `CACurrentMediaTime`)
//! plus extended AppKit classes and notification constants.

use std::collections::HashMap;
use std::ptr;
use std::sync::{Mutex, OnceLock};

use unloved_corefoundation::cfstring_from_str;
use unloved_coregraphics::CGAffineTransform;
use unloved_objc::{register_native_class, Id, ObjcObject, Sel};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CATransform3D {
    pub m11: f64,
    pub m12: f64,
    pub m13: f64,
    pub m14: f64,
    pub m21: f64,
    pub m22: f64,
    pub m23: f64,
    pub m24: f64,
    pub m31: f64,
    pub m32: f64,
    pub m33: f64,
    pub m34: f64,
    pub m41: f64,
    pub m42: f64,
    pub m43: f64,
    pub m44: f64,
}

pub static CA_TRANSFORM3D_IDENTITY: CATransform3D = CATransform3D {
    m11: 1.0,
    m12: 0.0,
    m13: 0.0,
    m14: 0.0,
    m21: 0.0,
    m22: 1.0,
    m23: 0.0,
    m24: 0.0,
    m31: 0.0,
    m32: 0.0,
    m33: 1.0,
    m34: 0.0,
    m41: 0.0,
    m42: 0.0,
    m43: 0.0,
    m44: 1.0,
};

pub extern "C" fn ca_current_media_time() -> f64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: Valid stack `timespec`.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &raw mut ts) };
    ts.tv_sec as f64 + (ts.tv_nsec as f64 / 1_000_000_000.0)
}

pub extern "C" fn ca_transform3d_make_translation(tx: f64, ty: f64, tz: f64) -> CATransform3D {
    let mut t = CA_TRANSFORM3D_IDENTITY;
    t.m41 = tx;
    t.m42 = ty;
    t.m43 = tz;
    t
}

pub extern "C" fn ca_transform3d_get_affine(t: CATransform3D) -> CGAffineTransform {
    CGAffineTransform {
        a: t.m11,
        b: t.m12,
        c: t.m21,
        d: t.m22,
        tx: t.m41,
        ty: t.m42,
    }
}

pub extern "C" fn ca_transform3d_concat(a: CATransform3D, b: CATransform3D) -> CATransform3D {
    CATransform3D {
        m11: a.m11 * b.m11 + a.m12 * b.m21 + a.m13 * b.m31 + a.m14 * b.m41,
        m12: a.m11 * b.m12 + a.m12 * b.m22 + a.m13 * b.m32 + a.m14 * b.m42,
        m13: a.m11 * b.m13 + a.m12 * b.m23 + a.m13 * b.m33 + a.m14 * b.m43,
        m14: a.m11 * b.m14 + a.m12 * b.m24 + a.m13 * b.m34 + a.m14 * b.m44,
        m21: a.m21 * b.m11 + a.m22 * b.m21 + a.m23 * b.m31 + a.m24 * b.m41,
        m22: a.m21 * b.m12 + a.m22 * b.m22 + a.m23 * b.m32 + a.m24 * b.m42,
        m23: a.m21 * b.m13 + a.m22 * b.m23 + a.m23 * b.m33 + a.m24 * b.m43,
        m24: a.m21 * b.m14 + a.m22 * b.m24 + a.m23 * b.m34 + a.m24 * b.m44,
        m31: a.m31 * b.m11 + a.m32 * b.m21 + a.m33 * b.m31 + a.m34 * b.m41,
        m32: a.m31 * b.m12 + a.m32 * b.m22 + a.m33 * b.m32 + a.m34 * b.m42,
        m33: a.m31 * b.m13 + a.m32 * b.m23 + a.m33 * b.m33 + a.m34 * b.m43,
        m34: a.m31 * b.m14 + a.m32 * b.m24 + a.m33 * b.m34 + a.m34 * b.m44,
        m41: a.m41 * b.m11 + a.m42 * b.m21 + a.m43 * b.m31 + a.m44 * b.m41,
        m42: a.m41 * b.m12 + a.m42 * b.m22 + a.m43 * b.m32 + a.m44 * b.m42,
        m43: a.m41 * b.m13 + a.m42 * b.m23 + a.m43 * b.m33 + a.m44 * b.m43,
        m44: a.m41 * b.m14 + a.m42 * b.m24 + a.m43 * b.m34 + a.m44 * b.m44,
    }
}

static APPKIT_STRING_CONSTANTS: OnceLock<HashMap<&'static str, usize>> = OnceLock::new();

const STRING_SYMBOLS: &[&str] = &[
    "NSApplicationDidBecomeActiveNotification",
    "NSApplicationDidChangeOcclusionStateNotification",
    "NSApplicationDidChangeScreenParametersNotification",
    "NSApplicationDidFinishLaunchingNotification",
    "NSApplicationDidHideNotification",
    "NSApplicationDidResignActiveNotification",
    "NSApplicationDidUnhideNotification",
    "NSApplicationWillBecomeActiveNotification",
    "NSApplicationWillFinishLaunchingNotification",
    "NSApplicationWillHideNotification",
    "NSApplicationWillResignActiveNotification",
    "NSApplicationWillTerminateNotification",
    "NSApplicationWillUnhideNotification",
    "NSWindowDidChangeScreenNotification",
    "NSAppearanceNameVibrantDark",
    "NSAppearanceNameVibrantLight",
    "NSPasteboardTypeString",
    "NSPasteboardTypeFileURL",
    "NSPasteboardTypeURL",
    "NSPasteboardURLReadingFileURLsOnlyKey",
    "NSTextContentTypeOneTimeCode",
    "NSTextContentTypePassword",
    "NSTextContentTypeUsername",
    "kCAAlignmentCenter",
    "kCALineCapButt",
    "kCALineCapRound",
    "kCATruncationEnd",
    "NSAccessibilityAnnouncementKey",
    "NSAccessibilityAnnouncementRequestedNotification",
    "NSAccessibilityButtonRole",
    "NSAccessibilityCheckBoxRole",
    "NSAccessibilityColorWellRole",
    "NSAccessibilityColumnRole",
    "NSAccessibilityComboBoxRole",
    "NSAccessibilityCreatedNotification",
    "NSAccessibilityDecrementAction",
    "NSAccessibilityFocusedUIElementChangedNotification",
    "NSAccessibilityGroupRole",
    "NSAccessibilityImageRole",
    "NSAccessibilityIncrementAction",
    "NSAccessibilityIncrementorRole",
    "NSAccessibilityLayoutChangedNotification",
    "NSAccessibilityLevelIndicatorRole",
    "NSAccessibilityLinkRole",
    "NSAccessibilityListRole",
    "NSAccessibilityMenuBarRole",
    "NSAccessibilityMenuItemRole",
    "NSAccessibilityMenuRole",
    "NSAccessibilityModalRole",
    "NSAccessibilityOutlineRole",
    "NSAccessibilityOutlineRowSubrole",
    "NSAccessibilityPopUpButtonRole",
    "NSAccessibilityPressAction",
    "NSAccessibilityPriorityKey",
    "NSAccessibilityProgressIndicatorRole",
    "NSAccessibilityRadioButtonRole",
    "NSAccessibilityRadioGroupRole",
    "NSAccessibilityRowCollapsedNotification",
    "NSAccessibilityRowCountChangedNotification",
    "NSAccessibilityRowExpandedNotification",
    "NSAccessibilityRowRole",
    "NSAccessibilityScrollAreaRole",
    "NSAccessibilityScrollBarRole",
    "NSAccessibilitySecureTextFieldSubrole",
    "NSAccessibilitySelectedChildrenChangedNotification",
    "NSAccessibilitySelectedRowsChangedNotification",
    "NSAccessibilitySelectedTextChangedNotification",
    "NSAccessibilityShowMenuAction",
    "NSAccessibilitySliderRole",
    "NSAccessibilitySplitterRole",
    "NSAccessibilityStaticTextRole",
    "NSAccessibilityTabGroupRole",
    "NSAccessibilityTableRole",
    "NSAccessibilityTextAreaRole",
    "NSAccessibilityTextFieldRole",
    "NSAccessibilityTitleChangedNotification",
    "NSAccessibilityToolbarRole",
    "NSAccessibilityUIElementDestroyedNotification",
    "NSAccessibilityUnignoredChildren",
    "NSAccessibilityUnknownRole",
    "NSAccessibilityValueChangedNotification",
    "NSAccessibilityValueIndicatorRole",
];

fn appkit_constants() -> &'static HashMap<&'static str, usize> {
    APPKIT_STRING_CONSTANTS.get_or_init(|| {
        let mut map = HashMap::with_capacity(STRING_SYMBOLS.len());
        for &name in STRING_SYMBOLS {
            let cf = cfstring_from_str(name) as usize;
            let slot = Box::into_raw(Box::new(cf)) as usize;
            map.insert(name, slot);
        }
        map
    })
}

extern "C" fn objc_noop_void(_this: Id, _cmd: Sel) {}
extern "C" fn objc_noop_id(_this: Id, _cmd: Sel) -> Id {
    ptr::null_mut()
}

fn vc_views() -> &'static Mutex<HashMap<usize, usize>> {
    static MAP: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

extern "C" fn nsvc_init(this: Id, _cmd: Sel) -> Id {
    let sel = unloved_objc::sel_register_name(c"initWithNibName:bundle:".as_ptr());
    let send: extern "C" fn(Id, Sel, Id, Id) -> Id = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    let res = send(this, sel, ptr::null_mut(), ptr::null_mut());
    if res.is_null() {
        this
    } else {
        res
    }
}

extern "C" fn nsvc_init_with_nib(this: Id, _cmd: Sel, _nib: Id, _bundle: Id) -> Id {
    this
}

extern "C" fn nsvc_load_view(this: Id, _cmd: Sel) {
    let key = this as usize;
    if vc_views().lock().unwrap().contains_key(&key) {
        return;
    }
    let view_cls = unsafe { unloved_objc::objc_get_class(c"NSView".as_ptr()) };
    if view_cls.is_null() {
        return;
    }
    let v = unloved_objc::objc_alloc_instance(view_cls);
    vc_views().lock().unwrap().insert(key, v as usize);
}

extern "C" fn nsvc_view(this: Id, _cmd: Sel) -> Id {
    let key = this as usize;
    if let Some(&v) = vc_views().lock().unwrap().get(&key) {
        return v as Id;
    }
    let load_sel = unloved_objc::sel_register_name(c"loadView".as_ptr());
    let send0: extern "C" fn(Id, Sel) = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    send0(this, load_sel);
    if let Some(&v) = vc_views().lock().unwrap().get(&key) {
        return v as Id;
    }
    let view_cls = unsafe { unloved_objc::objc_get_class(c"NSView".as_ptr()) };
    if view_cls.is_null() {
        return ptr::null_mut();
    }
    let v = unloved_objc::objc_alloc_instance(view_cls);
    vc_views().lock().unwrap().insert(key, v as usize);
    v
}

extern "C" fn nsvc_set_view(this: Id, _cmd: Sel, view: Id) {
    if !view.is_null() {
        let _ = unloved_objc::objc_retain(view);
    }
    let prev = vc_views()
        .lock()
        .unwrap()
        .insert(this as usize, view as usize);
    if let Some(old) = prev {
        if old != 0 && old != view as usize {
            unloved_objc::objc_release(old as Id);
        }
    }
}

extern "C" fn nstracking_area_init(
    this: Id,
    _cmd: Sel,
    _rect: unloved_coregraphics::CGRect,
    _opts: usize,
    _owner: Id,
    _user_info: Id,
) -> Id {
    this
}

pub extern "C" fn appkit_nsbeep() {}

pub extern "C" fn appkit_accessibility_post_notification(_element: Id, _notification: Id) {}
pub extern "C" fn appkit_accessibility_post_notification_user_info(
    _element: Id,
    _notification: Id,
    _info: Id,
) {
}
pub extern "C" fn appkit_accessibility_role_description(role: Id, _subrole: Id) -> Id {
    role
}
pub extern "C" fn appkit_accessibility_unignored_ancestor(element: Id) -> Id {
    element
}

extern "C" fn nsvc_is_view_loaded(this: Id, _cmd: Sel) -> bool {
    vc_views().lock().unwrap().contains_key(&(this as usize))
}

extern "C" fn nsevent_add_local_monitor(_cls: Id, _cmd: Sel, _mask: u64, _handler: Id) -> Id {
    ptr::null_mut()
}

extern "C" fn objc_singleton(cls: Id, _cmd: Sel) -> Id {
    unloved_objc::objc_alloc_instance(cls.cast())
}

extern "C" fn objc_ret_false(_this: Id, _cmd: Sel) -> bool {
    false
}

extern "C" fn nsrunningapp_localized_name(_this: Id, _cmd: Sel) -> Id {
    let main_bundle = unloved_corefoundation::cf_bundle_get_main_bundle();
    let sel = unloved_objc::sel_register_name(c"objectForInfoDictionaryKey:".as_ptr());
    let key = cfstring_from_str("CFBundleName").cast_mut().cast();
    let send1: extern "C" fn(Id, Sel, Id) -> Id = unsafe {
        std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
    };
    let name = send1(main_bundle.cast_mut().cast(), sel, key);
    if !name.is_null() {
        return name;
    }
    cfstring_from_str("Application").cast_mut().cast()
}

extern "C" fn nsfilepromisereceiver_readable_dragged_types(_cls: Id, _cmd: Sel) -> Id {
    let types = [
        cfstring_from_str("NSFilenamesPboardType"),
        cfstring_from_str("public.file-url"),
        cfstring_from_str("com.apple.pasteboard.promised-file-url"),
    ];
    let ptrs: Vec<*const std::ffi::c_void> = types.iter().map(|&s| s as *const std::ffi::c_void).collect();
    unsafe {
        unloved_corefoundation::cf_array_create(
            ptr::null(),
            ptrs.as_ptr(),
            ptrs.len() as isize,
            ptr::null(),
        )
    }
    .cast_mut()
    .cast()
}

static CALAYER_CONTENTS: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<usize, usize>>,
> = std::sync::OnceLock::new();

extern "C" fn calayer_class_layer(cls: Id, _cmd: Sel) -> Id {
    unloved_objc::objc_alloc_instance(cls.cast())
}

extern "C" fn calayer_set_contents(this: Id, _cmd: Sel, contents: Id) {
    let addr = contents as usize;
    CALAYER_CONTENTS
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
        .lock()
        .unwrap()
        .insert(this as usize, addr);
    // Flutter assigns an IOSurfaceRef to `CALayer.contents`; publish its pixels.
    if addr != 0 {
        unloved_metal::publish_iosurface(addr);
    }
}

extern "C" fn calayer_get_contents(this: Id, _cmd: Sel) -> Id {
    CALAYER_CONTENTS
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
        .lock()
        .unwrap()
        .get(&(this as usize))
        .copied()
        .unwrap_or(0) as Id
}

pub fn register_quartzcore_and_extended_appkit() {
    let _ = appkit_constants();
    let obj_sz = std::mem::size_of::<ObjcObject>();

    register_native_class(
        "NSWorkspace",
        Some("NSObject"),
        obj_sz,
        &[
            ("openURL:", objc_ret_false as *const () as usize),
            ("openFile:", objc_ret_false as *const () as usize),
        ],
        &[("sharedWorkspace", objc_singleton as *const () as usize)],
    );
    register_native_class(
        "SKPaymentQueue",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "addTransactionObserver:",
                objc_noop_void as *const () as usize,
            ),
            (
                "removeTransactionObserver:",
                objc_noop_void as *const () as usize,
            ),
        ],
        &[
            ("defaultQueue", objc_singleton as *const () as usize),
            ("canMakePayments", objc_ret_false as *const () as usize),
        ],
    );
    register_native_class(
        "NSAppleEventManager",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "setEventHandler:andSelector:forEventClass:andEventID:",
                objc_noop_void as *const () as usize,
            ),
            (
                "removeEventHandlerForEventClass:andEventID:",
                objc_noop_void as *const () as usize,
            ),
            ("currentAppleEvent", objc_noop_id as *const () as usize),
        ],
        &[(
            "sharedAppleEventManager",
            objc_singleton as *const () as usize,
        )],
    );
    register_native_class(
        "CWWiFiClient",
        Some("NSObject"),
        obj_sz,
        &[("interface", objc_noop_id as *const () as usize)],
        &[("sharedWiFiClient", objc_singleton as *const () as usize)],
    );

    register_native_class(
        "NSViewController",
        Some("NSObject"),
        obj_sz,
        &[
            ("init", nsvc_init as *const () as usize),
            (
                "initWithNibName:bundle:",
                nsvc_init_with_nib as *const () as usize,
            ),
            ("loadView", nsvc_load_view as *const () as usize),
            ("viewDidLoad", objc_noop_void as *const () as usize),
            ("viewWillAppear", objc_noop_void as *const () as usize),
            ("viewDidAppear", objc_noop_void as *const () as usize),
            ("view", nsvc_view as *const () as usize),
            ("isViewLoaded", nsvc_is_view_loaded as *const () as usize),
            ("setView:", nsvc_set_view as *const () as usize),
            ("description", objc_noop_id as *const () as usize),
        ],
        &[],
    );

    register_native_class(
        "NSEvent",
        Some("NSObject"),
        obj_sz,
        &[("description", objc_noop_id as *const () as usize)],
        &[(
            "addLocalMonitorForEventsMatchingMask:handler:",
            nsevent_add_local_monitor as *const () as usize,
        )],
    );

    register_native_class(
        "NSRunningApplication",
        Some("NSObject"),
        obj_sz,
        &[
            ("description", objc_noop_id as *const () as usize),
            (
                "localizedName",
                nsrunningapp_localized_name as *const () as usize,
            ),
        ],
        &[("currentApplication", objc_singleton as *const () as usize)],
    );

    register_native_class(
        "NSFilePromiseReceiver",
        Some("NSObject"),
        obj_sz,
        &[("description", objc_noop_id as *const () as usize)],
        &[(
            "readableDraggedTypes",
            nsfilepromisereceiver_readable_dragged_types as *const () as usize,
        )],
    );

    register_native_class(
        "NSTrackingArea",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "initWithRect:options:owner:userInfo:",
                nstracking_area_init as *const () as usize,
            ),
            ("description", objc_noop_id as *const () as usize),
        ],
        &[],
    );

    register_native_class(
        "CALayer",
        Some("NSObject"),
        obj_sz,
        &[
            ("setContents:", calayer_set_contents as *const () as usize),
            ("contents", calayer_get_contents as *const () as usize),
            ("addSublayer:", objc_noop_void as *const () as usize),
            ("setSublayers:", objc_noop_void as *const () as usize),
            ("removeFromSuperlayer", objc_noop_void as *const () as usize),
            ("setFrame:", objc_noop_void as *const () as usize),
            ("setBounds:", objc_noop_void as *const () as usize),
            ("setContentsScale:", objc_noop_void as *const () as usize),
            ("setZPosition:", objc_noop_void as *const () as usize),
            ("setBackgroundColor:", objc_noop_void as *const () as usize),
            ("setNeedsDisplay:", objc_noop_void as *const () as usize),
            ("setOpacity:", objc_noop_void as *const () as usize),
            ("setHidden:", objc_noop_void as *const () as usize),
            ("setAnchorPoint:", objc_noop_void as *const () as usize),
            ("setPosition:", objc_noop_void as *const () as usize),
            ("setBorderWidth:", objc_noop_void as *const () as usize),
            ("setBorderColor:", objc_noop_void as *const () as usize),
            ("description", objc_noop_id as *const () as usize),
        ],
        &[("layer", calayer_class_layer as *const () as usize)],
    );

extern "C" fn nsfont_system_font(cls: Id, _cmd: Sel, _size: f64) -> Id {
    let cls_ptr = if cls.is_null() {
        unsafe { unloved_objc::objc_get_class(c"NSFont".as_ptr()) }
    } else {
        cls.cast()
    };
    unloved_objc::objc_alloc_instance(cls_ptr)
}

extern "C" fn nsfont_system_font_weight(cls: Id, cmd: Sel, size: f64, _weight: f64) -> Id {
    nsfont_system_font(cls, cmd, size)
}

extern "C" fn nsfont_with_name_size(cls: Id, cmd: Sel, _name: Id, size: f64) -> Id {
    nsfont_system_font(cls, cmd, size)
}

extern "C" fn nsfont_family_name(_this: Id, _cmd: Sel) -> Id {
    unloved_corefoundation::cfstring_from_str(".AppleSystemUIFont")
        .cast_mut()
        .cast()
}

extern "C" fn nsfont_font_name(_this: Id, _cmd: Sel) -> Id {
    unloved_corefoundation::cfstring_from_str(".SFNS-Regular")
        .cast_mut()
        .cast()
}

extern "C" fn nsfont_point_size(_this: Id, _cmd: Sel) -> f64 {
    13.0
}

extern "C" fn nsfont_ascender(_this: Id, _cmd: Sel) -> f64 {
    11.0
}

extern "C" fn nsfont_descender(_this: Id, _cmd: Sel) -> f64 {
    -3.0
}

extern "C" fn nsfont_leading(_this: Id, _cmd: Sel) -> f64 {
    2.0
}

extern "C" fn nstextview_init_with_frame(
    this: Id,
    _cmd: Sel,
    _frame: unloved_coregraphics::CGRect,
) -> Id {
    this
}

extern "C" fn nstextinput_init_with_client(this: Id, _cmd: Sel, _client: Id) -> Id {
    this
}

extern "C" fn ns_noop_bool_arg(_this: Id, _cmd: Sel, _val: bool) {}

    register_native_class(
        "NSFont",
        Some("NSObject"),
        obj_sz,
        &[
            ("familyName", nsfont_family_name as *const () as usize),
            ("fontName", nsfont_font_name as *const () as usize),
            ("displayName", nsfont_family_name as *const () as usize),
            ("pointSize", nsfont_point_size as *const () as usize),
            ("ascender", nsfont_ascender as *const () as usize),
            ("descender", nsfont_descender as *const () as usize),
            ("leading", nsfont_leading as *const () as usize),
            ("capHeight", nsfont_ascender as *const () as usize),
            ("xHeight", nsfont_ascender as *const () as usize),
            ("description", nsfont_font_name as *const () as usize),
        ],
        &[
            ("systemFontOfSize:", nsfont_system_font as *const () as usize),
            (
                "systemFontOfSize:weight:",
                nsfont_system_font_weight as *const () as usize,
            ),
            (
                "boldSystemFontOfSize:",
                nsfont_system_font as *const () as usize,
            ),
            (
                "userFontOfSize:",
                nsfont_system_font as *const () as usize,
            ),
            (
                "fontWithName:size:",
                nsfont_with_name_size as *const () as usize,
            ),
            (
                "fontWithDescriptor:size:",
                nsfont_with_name_size as *const () as usize,
            ),
        ],
    );

    for cls in [
        "CAShapeLayer",
        "CATextLayer",
        "CATransaction",
        "NSAccessibilityElement",
        "NSCursor",
        "NSGraphicsContext",
        "NSImage",
        "NSImageView",
        "NSMenu",
        "NSMenuItem",
        "NSOpenPanel",
        "NSPanel",
        "NSPasteboard",
        "NSProgressIndicator",
        "NSSavePanel",
        "NSStatusBar",
        "NSTextField",
        "NSTextFieldCell",
        "NSTextInputContext",
        "NSTextView",
    ] {
        register_native_class(
            cls,
            Some("NSObject"),
            obj_sz,
            &[
                ("initWithFrame:", nstextview_init_with_frame as *const () as usize),
                ("initWithClient:", nstextinput_init_with_client as *const () as usize),
                ("setClipsToBounds:", ns_noop_bool_arg as *const () as usize),
                ("setNeedsDisplay:", objc_noop_void as *const () as usize),
                ("setBackgroundColor:", objc_noop_void as *const () as usize),
                ("description", objc_noop_id as *const () as usize),
            ],
            &[],
        );
    }
}

pub fn resolve_quartzcore_or_extended_appkit(normalized: &str) -> Option<usize> {
    if let Some(&slot) = appkit_constants().get(normalized) {
        return Some(slot);
    }
    let addr: usize = match normalized {
        "NSBeep" => appkit_nsbeep as *const () as usize,
        "NSAccessibilityPostNotification" => {
            appkit_accessibility_post_notification as *const () as usize
        }
        "NSAccessibilityPostNotificationWithUserInfo" => {
            appkit_accessibility_post_notification_user_info as *const () as usize
        }
        "NSAccessibilityRoleDescription" => {
            appkit_accessibility_role_description as *const () as usize
        }
        "NSAccessibilityUnignoredAncestor" => {
            appkit_accessibility_unignored_ancestor as *const () as usize
        }
        "CACurrentMediaTime" => ca_current_media_time as *const () as usize,
        "CATransform3DIdentity" => (&raw const CA_TRANSFORM3D_IDENTITY) as usize,
        "CATransform3DMakeTranslation" => ca_transform3d_make_translation as *const () as usize,
        "CATransform3DGetAffineTransform" => ca_transform3d_get_affine as *const () as usize,
        "CATransform3DConcat" => ca_transform3d_concat as *const () as usize,
        _ => return None,
    };
    Some(addr)
}

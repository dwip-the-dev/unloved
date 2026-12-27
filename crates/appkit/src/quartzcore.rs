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

#[derive(Clone, Debug)]
pub struct EventState {
    pub event_type: usize,
    pub location_in_window: unloved_coregraphics::CGPoint,
    pub window: usize,
    pub window_number: isize,
    pub timestamp: f64,
    pub modifier_flags: u64,
    pub button_number: isize,
    pub click_count: isize,
    pub scrolling_delta_x: f64,
    pub scrolling_delta_y: f64,
    pub has_precise_scrolling_deltas: bool,
    pub key_code: u16,
    pub characters: String,
    pub characters_ignoring_modifiers: String,
    pub is_a_repeat: bool,
}

impl Default for EventState {
    fn default() -> Self {
        Self {
            event_type: 0,
            location_in_window: unloved_coregraphics::CGPoint { x: 0.0, y: 0.0 },
            window: 0,
            window_number: 1,
            timestamp: 0.0,
            modifier_flags: 0,
            button_number: 0,
            click_count: 1,
            scrolling_delta_x: 0.0,
            scrolling_delta_y: 0.0,
            has_precise_scrolling_deltas: false,
            key_code: 0,
            characters: String::new(),
            characters_ignoring_modifiers: String::new(),
            is_a_repeat: false,
        }
    }
}

fn event_store() -> &'static Mutex<HashMap<usize, EventState>> {
    static EVENTS: OnceLock<Mutex<HashMap<usize, EventState>>> = OnceLock::new();
    EVENTS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn mouse_loc_store() -> &'static Mutex<(f64, f64)> {
    static LOC: OnceLock<Mutex<(f64, f64)>> = OnceLock::new();
    LOC.get_or_init(|| Mutex::new((0.0, 0.0)))
}

/// Updates the screen-space cursor position reported by `[NSEvent mouseLocation]`.
pub fn set_mouse_location(x: f64, y: f64) {
    if let Ok(mut loc) = mouse_loc_store().lock() {
        *loc = (x, y);
    }
}

/// Allocates a real `NSEvent` instance populated with `state`.
pub fn create_nsevent(state: EventState) -> Id {
    let cls = unsafe { unloved_objc::objc_get_class(c"NSEvent".as_ptr()) };
    if cls.is_null() {
        return ptr::null_mut();
    }
    let obj = unloved_objc::objc_alloc_instance(cls);
    if !obj.is_null() {
        if let Ok(mut st) = event_store().lock() {
            st.insert(obj as usize, state);
        }
    }
    obj
}

extern "C" fn nsevent_mouse_location(_cls: Id, _cmd: Sel) -> unloved_coregraphics::CGPoint {
    let (x, y) = mouse_loc_store().lock().map(|l| *l).unwrap_or((0.0, 0.0));
    unloved_coregraphics::CGPoint { x, y }
}

extern "C" fn nsevent_type(this: Id, _cmd: Sel) -> usize {
    event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.event_type))
        .unwrap_or(0)
}

extern "C" fn nsevent_location_in_window(this: Id, _cmd: Sel) -> unloved_coregraphics::CGPoint {
    event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.location_in_window))
        .unwrap_or(unloved_coregraphics::CGPoint { x: 0.0, y: 0.0 })
}

extern "C" fn nsevent_window(this: Id, _cmd: Sel) -> Id {
    event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.window as Id))
        .unwrap_or(ptr::null_mut())
}

extern "C" fn nsevent_window_number(this: Id, _cmd: Sel) -> isize {
    event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.window_number))
        .unwrap_or(1)
}

extern "C" fn nsevent_timestamp(this: Id, _cmd: Sel) -> f64 {
    match event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.timestamp))
    {
        Some(ts) => ts,
        None => ca_current_media_time(),
    }
}

extern "C" fn nsevent_modifier_flags(this: Id, _cmd: Sel) -> u64 {
    event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.modifier_flags))
        .unwrap_or(0)
}

extern "C" fn nsevent_button_number(this: Id, _cmd: Sel) -> isize {
    event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.button_number))
        .unwrap_or(0)
}

extern "C" fn nsevent_click_count(this: Id, _cmd: Sel) -> isize {
    event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.click_count))
        .unwrap_or(1)
}

extern "C" fn nsevent_scrolling_delta_x(this: Id, _cmd: Sel) -> f64 {
    event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.scrolling_delta_x))
        .unwrap_or(0.0)
}

extern "C" fn nsevent_scrolling_delta_y(this: Id, _cmd: Sel) -> f64 {
    event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.scrolling_delta_y))
        .unwrap_or(0.0)
}

extern "C" fn nsevent_has_precise_scroll(this: Id, _cmd: Sel) -> bool {
    event_store()
        .lock()
        .ok()
        .and_then(|st| {
            st.get(&(this as usize))
                .map(|e| e.has_precise_scrolling_deltas)
        })
        .unwrap_or(false)
}

extern "C" fn nsevent_key_code(this: Id, _cmd: Sel) -> u16 {
    event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.key_code))
        .unwrap_or(0)
}

extern "C" fn nsevent_characters(this: Id, _cmd: Sel) -> Id {
    let s = event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.characters.clone()))
        .unwrap_or_default();
    cfstring_from_str(&s).cast_mut().cast()
}

extern "C" fn nsevent_characters_no_mods(this: Id, _cmd: Sel) -> Id {
    let s = event_store()
        .lock()
        .ok()
        .and_then(|st| {
            st.get(&(this as usize))
                .map(|e| e.characters_ignoring_modifiers.clone())
        })
        .unwrap_or_default();
    cfstring_from_str(&s).cast_mut().cast()
}

extern "C" fn nsevent_is_repeat(this: Id, _cmd: Sel) -> bool {
    event_store()
        .lock()
        .ok()
        .and_then(|st| st.get(&(this as usize)).map(|e| e.is_a_repeat))
        .unwrap_or(false)
}

extern "C" fn nsevent_zero_usize(_this: Id, _cmd: Sel) -> usize {
    0
}

extern "C" fn nsevent_zero_f64(_this: Id, _cmd: Sel) -> f64 {
    0.0
}

extern "C" fn nsevent_add_local_monitor(_cls: Id, _cmd: Sel, _mask: u64, _handler: Id) -> Id {
    ptr::null_mut()
}

extern "C" fn nsevent_enter_exit_event(
    _cls: Id,
    _cmd: Sel,
    event_type: usize,
    location: unloved_coregraphics::CGPoint,
    modifier_flags: u64,
    timestamp: f64,
    window_number: isize,
    _context: Id,
    _event_number: isize,
    _tracking_number: isize,
    _user_data: *mut std::ffi::c_void,
) -> Id {
    create_nsevent(EventState {
        event_type,
        location_in_window: location,
        modifier_flags,
        timestamp,
        window_number,
        ..EventState::default()
    })
}

extern "C" fn objc_singleton(cls: Id, _cmd: Sel) -> Id {
    unloved_objc::objc_alloc_instance(cls.cast())
}

extern "C" fn objc_ret_false(_this: Id, _cmd: Sel) -> bool {
    false
}

extern "C" fn objc_empty_array(_this: Id, _cmd: Sel) -> Id {
    unsafe {
        unloved_corefoundation::cf_array_create(ptr::null(), ptr::null(), 0, ptr::null())
            .cast_mut()
            .cast()
    }
}

extern "C" fn objc_alloc_init_self(cls: Id, _cmd: Sel) -> Id {
    unloved_objc::objc_alloc_instance(cls.cast())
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
    let ptrs: Vec<*const std::ffi::c_void> = types.to_vec();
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

static CALAYER_CONTENTS_SCALE: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<usize, f64>>,
> = std::sync::OnceLock::new();

extern "C" fn calayer_set_contents_scale(this: Id, _cmd: Sel, scale: f64) {
    let val = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    CALAYER_CONTENTS_SCALE
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
        .lock()
        .unwrap()
        .insert(this as usize, val);
}

extern "C" fn calayer_get_contents_scale(this: Id, _cmd: Sel) -> f64 {
    CALAYER_CONTENTS_SCALE
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
        .lock()
        .unwrap()
        .get(&(this as usize))
        .copied()
        .unwrap_or(1.0)
}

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
            (
                "accessibilityDisplayShouldReduceMotion",
                objc_ret_false as *const () as usize,
            ),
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
        &[
            ("description", objc_noop_id as *const () as usize),
            ("type", nsevent_type as *const () as usize),
            (
                "locationInWindow",
                nsevent_location_in_window as *const () as usize,
            ),
            ("window", nsevent_window as *const () as usize),
            ("windowNumber", nsevent_window_number as *const () as usize),
            ("timestamp", nsevent_timestamp as *const () as usize),
            (
                "modifierFlags",
                nsevent_modifier_flags as *const () as usize,
            ),
            ("buttonNumber", nsevent_button_number as *const () as usize),
            ("clickCount", nsevent_click_count as *const () as usize),
            (
                "scrollingDeltaX",
                nsevent_scrolling_delta_x as *const () as usize,
            ),
            (
                "scrollingDeltaY",
                nsevent_scrolling_delta_y as *const () as usize,
            ),
            ("deltaX", nsevent_scrolling_delta_x as *const () as usize),
            ("deltaY", nsevent_scrolling_delta_y as *const () as usize),
            (
                "hasPreciseScrollingDeltas",
                nsevent_has_precise_scroll as *const () as usize,
            ),
            ("keyCode", nsevent_key_code as *const () as usize),
            ("characters", nsevent_characters as *const () as usize),
            (
                "charactersIgnoringModifiers",
                nsevent_characters_no_mods as *const () as usize,
            ),
            ("isARepeat", nsevent_is_repeat as *const () as usize),
            ("phase", nsevent_zero_usize as *const () as usize),
            ("momentumPhase", nsevent_zero_usize as *const () as usize),
            ("magnification", nsevent_zero_f64 as *const () as usize),
            ("pressure", nsevent_zero_f64 as *const () as usize),
            ("eventNumber", nsevent_zero_usize as *const () as usize),
            ("subtype", nsevent_zero_usize as *const () as usize),
            (
                "isDirectionInvertedFromDevice",
                objc_ret_false as *const () as usize,
            ),
        ],
        &[
            (
                "addLocalMonitorForEventsMatchingMask:handler:",
                nsevent_add_local_monitor as *const () as usize,
            ),
            (
                "enterExitEventWithType:location:modifierFlags:timestamp:windowNumber:context:eventNumber:trackingNumber:userData:",
                nsevent_enter_exit_event as *const () as usize,
            ),
            (
                "mouseLocation",
                nsevent_mouse_location as *const () as usize,
            ),
        ],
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
            ("setCornerRadius:", objc_noop_void as *const () as usize),
            (
                "setContentsScale:",
                calayer_set_contents_scale as *const () as usize,
            ),
            (
                "contentsScale",
                calayer_get_contents_scale as *const () as usize,
            ),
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
            (
                "systemFontOfSize:",
                nsfont_system_font as *const () as usize,
            ),
            (
                "systemFontOfSize:weight:",
                nsfont_system_font_weight as *const () as usize,
            ),
            (
                "boldSystemFontOfSize:",
                nsfont_system_font as *const () as usize,
            ),
            ("userFontOfSize:", nsfont_system_font as *const () as usize),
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

    extern "C" fn nsstatusbar_system(cls: Id, _cmd: Sel) -> Id {
        static BAR: OnceLock<usize> = OnceLock::new();
        *BAR.get_or_init(|| unloved_objc::objc_alloc_instance(cls.cast()) as usize) as Id
    }
    extern "C" fn nsstatusbar_item(_this: Id, _cmd: Sel, _length: f64) -> Id {
        let cls = unsafe { unloved_objc::objc_get_class(c"NSStatusItem".as_ptr()) };
        unloved_objc::objc_alloc_instance(cls)
    }
    extern "C" fn nsstatusitem_button(_this: Id, _cmd: Sel) -> Id {
        let cls = unsafe { unloved_objc::objc_get_class(c"NSButton".as_ptr()) };
        unloved_objc::objc_alloc_instance(cls)
    }
    extern "C" fn nsstatusitem_set_menu(_this: Id, _cmd: Sel, _menu: Id) {}
    extern "C" fn nsimage_alloc_ret(cls: Id, _cmd: Sel, _arg: Id) -> Id {
        unloved_objc::objc_alloc_instance(cls.cast())
    }
    extern "C" fn nsimage_init_ret(this: Id, _cmd: Sel, _arg: Id) -> Id {
        this
    }
    extern "C" fn nsimage_size(_this: Id, _cmd: Sel) -> unloved_coregraphics::CGSize {
        unloved_coregraphics::CGSize {
            width: 22.0,
            height: 22.0,
        }
    }
    extern "C" fn nsimage_set_size(_this: Id, _cmd: Sel, _size: unloved_coregraphics::CGSize) {}
    register_native_class(
        "NSImage",
        Some("NSObject"),
        obj_sz,
        &[
            ("initWithData:", nsimage_init_ret as *const () as usize),
            (
                "initWithContentsOfFile:",
                nsimage_init_ret as *const () as usize,
            ),
            (
                "initWithContentsOfURL:",
                nsimage_init_ret as *const () as usize,
            ),
            ("size", nsimage_size as *const () as usize),
            ("setSize:", nsimage_set_size as *const () as usize),
            ("setTemplate:", ns_noop_bool_arg as *const () as usize),
            ("isTemplate", objc_noop_id as *const () as usize),
            (
                "imageWithSymbolConfiguration:",
                nsimage_init_ret as *const () as usize,
            ),
            ("description", objc_noop_id as *const () as usize),
        ],
        &[
            ("imageNamed:", nsimage_alloc_ret as *const () as usize),
            (
                "imageWithSystemSymbolName:accessibilityDescription:",
                nsimage_alloc_ret as *const () as usize,
            ),
        ],
    );
    register_native_class(
        "NSButton",
        Some("NSView"),
        obj_sz,
        &[
            ("setImage:", objc_noop_void as *const () as usize),
            ("setTitle:", objc_noop_void as *const () as usize),
            ("setToolTip:", objc_noop_void as *const () as usize),
            ("setTarget:", objc_noop_void as *const () as usize),
            ("setAction:", objc_noop_void as *const () as usize),
            ("setImagePosition:", objc_noop_void as *const () as usize),
            ("setImageScaling:", objc_noop_void as *const () as usize),
            ("setEnabled:", ns_noop_bool_arg as *const () as usize),
            ("setBezelStyle:", objc_noop_void as *const () as usize),
            ("setContentTintColor:", objc_noop_void as *const () as usize),
            ("setBordered:", ns_noop_bool_arg as *const () as usize),
            ("setFocusRingType:", objc_noop_void as *const () as usize),
            (
                "setAccessibilityLabel:",
                objc_noop_void as *const () as usize,
            ),
        ],
        &[],
    );
    extern "C" fn nsstatusitem_set_length(_this: Id, _cmd: Sel, _length: f64) {}
    register_native_class(
        "NSStatusItem",
        Some("NSObject"),
        obj_sz,
        &[
            ("button", nsstatusitem_button as *const () as usize),
            ("setMenu:", nsstatusitem_set_menu as *const () as usize),
            ("setVisible:", ns_noop_bool_arg as *const () as usize),
            ("setLength:", nsstatusitem_set_length as *const () as usize),
            ("setBehavior:", objc_noop_void as *const () as usize),
            ("popUpStatusItemMenu:", objc_noop_void as *const () as usize),
        ],
        &[],
    );
    register_native_class(
        "NSStatusBar",
        Some("NSObject"),
        obj_sz,
        &[
            (
                "statusItemWithLength:",
                nsstatusbar_item as *const () as usize,
            ),
            ("removeStatusItem:", objc_noop_void as *const () as usize),
        ],
        &[("systemStatusBar", nsstatusbar_system as *const () as usize)],
    );

    extern "C" fn nspanel_standard_button(_this: Id, _cmd: Sel, _btn: usize) -> Id {
        ptr::null_mut()
    }
    extern "C" fn nspanel_set_size(_this: Id, _cmd: Sel, _sz: unloved_coregraphics::CGSize) {}
    extern "C" fn nspanel_set_point(_this: Id, _cmd: Sel, _pt: unloved_coregraphics::CGPoint) {}
    register_native_class(
        "NSPanel",
        Some("NSWindow"),
        obj_sz,
        &[
            ("setFloatingPanel:", ns_noop_bool_arg as *const () as usize),
            (
                "setHidesOnDeactivate:",
                ns_noop_bool_arg as *const () as usize,
            ),
            (
                "setBecomesKeyOnlyIfNeeded:",
                ns_noop_bool_arg as *const () as usize,
            ),
            ("setWorksWhenModal:", ns_noop_bool_arg as *const () as usize),
            ("setIdentifier:", objc_noop_void as *const () as usize),
            (
                "setAnimationBehavior:",
                objc_noop_void as *const () as usize,
            ),
            (
                "setCollectionBehavior:",
                objc_noop_void as *const () as usize,
            ),
            ("setTitleVisibility:", objc_noop_void as *const () as usize),
            (
                "setTitlebarAppearsTransparent:",
                ns_noop_bool_arg as *const () as usize,
            ),
            (
                "setMovableByWindowBackground:",
                ns_noop_bool_arg as *const () as usize,
            ),
            ("setBackgroundColor:", objc_noop_void as *const () as usize),
            (
                "setTitlebarSeparatorStyle:",
                objc_noop_void as *const () as usize,
            ),
            (
                "standardWindowButton:",
                nspanel_standard_button as *const () as usize,
            ),
            ("setContentSize:", nspanel_set_size as *const () as usize),
            ("setFrameOrigin:", nspanel_set_point as *const () as usize),
            ("orderFrontRegardless", objc_noop_void as *const () as usize),
            ("makeKey", objc_noop_void as *const () as usize),
            ("close", objc_noop_void as *const () as usize),
        ],
        &[],
    );

    for cls in [
        "NSBox",
        "NSClipView",
        "NSColorWell",
        "NSControl",
        "NSGridView",
        "NSPopUpButton",
        "NSScrollView",
        "NSSegmentedControl",
        "NSSlider",
        "NSStackView",
        "NSStepper",
        "NSSwitch",
        "NSTabView",
        "NSTableCellView",
        "NSTableView",
        "NSVisualEffectView",
    ] {
        register_native_class(
            cls,
            Some("NSView"),
            obj_sz,
            &[
                ("addArrangedSubview:", objc_noop_void as *const () as usize),
                (
                    "removeArrangedSubview:",
                    objc_noop_void as *const () as usize,
                ),
                (
                    "insertArrangedSubview:atIndex:",
                    objc_noop_void as *const () as usize,
                ),
                ("arrangedSubviews", objc_empty_array as *const () as usize),
                ("setOrientation:", objc_noop_void as *const () as usize),
                ("setSpacing:", objc_noop_void as *const () as usize),
                ("setAlignment:", objc_noop_void as *const () as usize),
                ("setDistribution:", objc_noop_void as *const () as usize),
                ("setEdgeInsets:", objc_noop_void as *const () as usize),
                (
                    "setDetachesHiddenViews:",
                    objc_noop_void as *const () as usize,
                ),
                (
                    "setHuggingPriority:forOrientation:",
                    objc_noop_void as *const () as usize,
                ),
                (
                    "setTranslatesAutoresizingMaskIntoConstraints:",
                    ns_noop_bool_arg as *const () as usize,
                ),
                ("setClipsToBounds:", ns_noop_bool_arg as *const () as usize),
                ("setState:", objc_noop_void as *const () as usize),
                ("state", nsevent_zero_usize as *const () as usize),
                ("setTarget:", objc_noop_void as *const () as usize),
                ("setAction:", objc_noop_void as *const () as usize),
                ("setTitle:", objc_noop_void as *const () as usize),
                ("setEnabled:", objc_noop_void as *const () as usize),
                ("setHidden:", objc_noop_void as *const () as usize),
                ("setTag:", objc_noop_void as *const () as usize),
                ("tag", nsevent_zero_usize as *const () as usize),
                ("setFont:", objc_noop_void as *const () as usize),
                ("setDoubleValue:", objc_noop_void as *const () as usize),
                ("setMinValue:", objc_noop_void as *const () as usize),
                ("setMaxValue:", objc_noop_void as *const () as usize),
                ("setIncrement:", objc_noop_void as *const () as usize),
                ("setValueWraps:", ns_noop_bool_arg as *const () as usize),
                ("setControlSize:", objc_noop_void as *const () as usize),
                ("widthAnchor", objc_noop_id as *const () as usize),
                ("heightAnchor", objc_noop_id as *const () as usize),
                ("topAnchor", objc_noop_id as *const () as usize),
                ("bottomAnchor", objc_noop_id as *const () as usize),
                ("leadingAnchor", objc_noop_id as *const () as usize),
                ("trailingAnchor", objc_noop_id as *const () as usize),
                ("centerXAnchor", objc_noop_id as *const () as usize),
                ("centerYAnchor", objc_noop_id as *const () as usize),
                ("description", objc_noop_id as *const () as usize),
            ],
            &[(
                "stackViewWithViews:",
                objc_alloc_init_self as *const () as usize,
            )],
        );
    }

    for cls in [
        "NSAlert",
        "NSBackgroundActivityScheduler",
        "NSBitmapImageRep",
        "NSClickGestureRecognizer",
        "NSColorPanel",
        "NSGradient",
        "NSImageSymbolConfiguration",
        "NSLayoutConstraint",
        "NSMutableParagraphStyle",
        "NSShadow",
        "NSTabViewItem",
        "NSTableColumn",
        "NSWorkspaceOpenConfiguration",
    ] {
        register_native_class(
            cls,
            Some("NSObject"),
            obj_sz,
            &[
                ("description", objc_noop_id as *const () as usize),
                ("setActive:", objc_noop_void as *const () as usize),
            ],
            &[
                (
                    "activateConstraints:",
                    objc_noop_void as *const () as usize,
                ),
                (
                    "configurationWithTextStyle:scale:",
                    objc_alloc_init_self as *const () as usize,
                ),
            ],
        );
    }

    for cls in [
        "CAShapeLayer",
        "CATextLayer",
        "CATransaction",
        "NSAccessibilityElement",
        "NSGraphicsContext",
        "NSImageView",
        "NSMenu",
        "NSMenuItem",
        "NSPasteboard",
        "NSProgressIndicator",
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
                (
                    "initWithFrame:",
                    nstextview_init_with_frame as *const () as usize,
                ),
                (
                    "initWithClient:",
                    nstextinput_init_with_client as *const () as usize,
                ),
                ("setClipsToBounds:", ns_noop_bool_arg as *const () as usize),
                ("setNeedsDisplay:", objc_noop_void as *const () as usize),
                ("setBackgroundColor:", objc_noop_void as *const () as usize),
                ("setEditable:", ns_noop_bool_arg as *const () as usize),
                ("setSelectable:", ns_noop_bool_arg as *const () as usize),
                ("setBezeled:", ns_noop_bool_arg as *const () as usize),
                ("setDrawsBackground:", ns_noop_bool_arg as *const () as usize),
                ("setWantsLayer:", ns_noop_bool_arg as *const () as usize),
                (
                    "setCanDrawSubviewsIntoLayer:",
                    ns_noop_bool_arg as *const () as usize,
                ),
                ("setStringValue:", objc_noop_void as *const () as usize),
                ("setTextColor:", objc_noop_void as *const () as usize),
                ("setAlignment:", objc_noop_void as *const () as usize),
                ("setFont:", objc_noop_void as *const () as usize),
                ("setUsesSingleLineMode:", ns_noop_bool_arg as *const () as usize),
                (
                    "setMaximumNumberOfLines:",
                    objc_noop_void as *const () as usize,
                ),
                ("setFocusRingType:", objc_noop_void as *const () as usize),
                ("setDelegate:", objc_noop_void as *const () as usize),
                ("setEnabled:", ns_noop_bool_arg as *const () as usize),
                (
                    "setTranslatesAutoresizingMaskIntoConstraints:",
                    ns_noop_bool_arg as *const () as usize,
                ),
                ("widthAnchor", objc_noop_id as *const () as usize),
                ("heightAnchor", objc_noop_id as *const () as usize),
                ("cell", objc_noop_id as *const () as usize),
                ("description", objc_noop_id as *const () as usize),
            ],
            &[],
        );
    }
    for cls in [
        "UNMutableNotificationContent",
        "UNNotificationRequest",
        "UNUserNotificationCenter",
        "VNImageRequestHandler",
        "VNRecognizeTextRequest",
        "VNRecognizedText",
        "VNRecognizedTextObservation",
        "VNRequest",
        "WKContentRuleListStore",
        "WKUserContentController",
        "WKUserScript",
        "WKWebView",
        "WKWebViewConfiguration",
        "WebPreferences",
        "WebView",
    ] {
        register_native_class(
            cls,
            Some("NSObject"),
            obj_sz,
            &[
                ("description", objc_noop_id as *const () as usize),
                ("setDelegate:", objc_noop_void as *const () as usize),
                ("delegate", objc_noop_id as *const () as usize),
                (
                    "removeDeliveredNotificationsWithIdentifiers:",
                    objc_noop_void as *const () as usize,
                ),
            ],
            &[
                (
                    "currentNotificationCenter",
                    objc_singleton as *const () as usize,
                ),
                ("defaultStore", objc_singleton as *const () as usize),
            ],
        );
    }
    register_native_class(
        "SMAppService",
        Some("NSObject"),
        obj_sz,
        &[
            ("status", nsevent_zero_usize as *const () as usize),
            (
                "registerAndReturnError:",
                objc_ret_false as *const () as usize,
            ),
            (
                "unregisterAndReturnError:",
                objc_ret_false as *const () as usize,
            ),
        ],
        &[("mainAppService", objc_singleton as *const () as usize)],
    );
    register_native_class(
        "NSCursor",
        Some("NSObject"),
        obj_sz,
        &[
            ("set", objc_noop_void as *const () as usize),
            ("push", objc_noop_void as *const () as usize),
            ("description", objc_noop_id as *const () as usize),
        ],
        &[
            ("pop", objc_noop_void as *const () as usize),
            ("arrowCursor", objc_singleton as *const () as usize),
            ("pointingHandCursor", objc_singleton as *const () as usize),
            ("IBeamCursor", objc_singleton as *const () as usize),
            (
                "IBeamCursorForVerticalLayout",
                objc_singleton as *const () as usize,
            ),
            ("crosshairCursor", objc_singleton as *const () as usize),
            ("openHandCursor", objc_singleton as *const () as usize),
            ("closedHandCursor", objc_singleton as *const () as usize),
            (
                "operationNotAllowedCursor",
                objc_singleton as *const () as usize,
            ),
            ("contextualMenuCursor", objc_singleton as *const () as usize),
            ("dragCopyCursor", objc_singleton as *const () as usize),
            ("dragLinkCursor", objc_singleton as *const () as usize),
            (
                "disappearingItemCursor",
                objc_singleton as *const () as usize,
            ),
            ("resizeLeftCursor", objc_singleton as *const () as usize),
            ("resizeRightCursor", objc_singleton as *const () as usize),
            (
                "resizeLeftRightCursor",
                objc_singleton as *const () as usize,
            ),
            ("resizeUpCursor", objc_singleton as *const () as usize),
            ("resizeDownCursor", objc_singleton as *const () as usize),
            ("resizeUpDownCursor", objc_singleton as *const () as usize),
        ],
    );
}

pub fn resolve_quartzcore_or_extended_appkit(normalized: &str) -> Option<usize> {
    if let Some(&slot) = appkit_constants().get(normalized) {
        return Some(slot);
    }
    if matches!(
        normalized,
        "NSAboutPanelOptionCredits"
            | "NSEventTrackingRunLoopMode"
            | "NSFontAttributeName"
            | "NSForegroundColorAttributeName"
            | "NSHiddenBinding"
            | "NSLinkAttributeName"
            | "NSMaxValueBinding"
            | "NSMenuDidBeginTrackingNotification"
            | "NSMenuDidEndTrackingNotification"
            | "NSParagraphStyleAttributeName"
            | "NSPasteboardTypeHTML"
            | "NSPasteboardTypePDF"
            | "NSPasteboardTypePNG"
            | "NSPasteboardTypeRTF"
            | "NSPasteboardTypeTIFF"
            | "NSTitleBinding"
            | "NSToolbarFlexibleSpaceItemIdentifier"
            | "NSValueBinding"
            | "NSValueTransformerNameBindingOption"
            | "NSWindowDidBecomeKeyNotification"
            | "NSWindowDidResignKeyNotification"
            | "kCACornerCurveContinuous"
            | "kCAMediaTimingFunctionEaseInEaseOut"
    ) {
        static EXTRA: OnceLock<Mutex<HashMap<String, usize>>> = OnceLock::new();
        let map = EXTRA.get_or_init(|| Mutex::new(HashMap::new()));
        let mut guard = map.lock().unwrap();
        let slot = *guard.entry(normalized.to_string()).or_insert_with(|| {
            let p = cfstring_from_str(normalized);
            Box::into_raw(Box::new(p)) as usize
        });
        return Some(slot);
    }
    let addr: usize = match normalized {
        "NSFontWeightRegular" => {
            static WEIGHT_REGULAR: f64 = 0.0;
            (&raw const WEIGHT_REGULAR) as usize
        }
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

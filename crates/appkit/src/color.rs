use super::*;

// ---- NSColor & NSBezierPath & NSScreen ----

pub(crate) fn make_nscolor(cls: Id, r: f64, g: f64, b: f64, a: f64) -> Id {
    let obj = objc_alloc_instance(cls.cast());
    if let Ok(mut st) = state().lock() {
        st.color_data
            .insert(obj as usize, ColorState { r, g, b, a });
    }
    obj
}

pub(crate) extern "C" fn nscolor_rgba(cls: Id, _cmd: Sel, r: f64, g: f64, b: f64, a: f64) -> Id {
    make_nscolor(cls, r, g, b, a)
}
pub(crate) extern "C" fn nscolor_red(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 1.0, 0.0, 0.0, 1.0)
}
pub(crate) extern "C" fn nscolor_green(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 0.0, 1.0, 0.0, 1.0)
}
pub(crate) extern "C" fn nscolor_blue(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 0.0, 0.0, 1.0, 1.0)
}
pub(crate) extern "C" fn nscolor_white(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 1.0, 1.0, 1.0, 1.0)
}
pub(crate) extern "C" fn nscolor_black(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 0.0, 0.0, 0.0, 1.0)
}
pub(crate) extern "C" fn nscolor_orange(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 1.0, 0.58, 0.0, 1.0)
}
pub(crate) extern "C" fn nscolor_yellow(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 1.0, 0.80, 0.0, 1.0)
}
pub(crate) extern "C" fn nscolor_pink(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 1.0, 0.18, 0.33, 1.0)
}
pub(crate) extern "C" fn nscolor_purple(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 0.69, 0.32, 0.87, 1.0)
}
pub(crate) extern "C" fn nscolor_teal(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 0.19, 0.69, 0.78, 1.0)
}
pub(crate) extern "C" fn nscolor_indigo(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 0.35, 0.34, 0.84, 1.0)
}
pub(crate) extern "C" fn nscolor_brown(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 0.64, 0.52, 0.37, 1.0)
}
pub(crate) extern "C" fn nscolor_gray(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 0.56, 0.56, 0.58, 1.0)
}
pub(crate) extern "C" fn nscolor_light_gray(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 0.67, 0.67, 0.67, 1.0)
}
pub(crate) extern "C" fn nscolor_dark_gray(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 0.33, 0.33, 0.33, 1.0)
}
pub(crate) extern "C" fn nscolor_cyan(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 0.0, 1.0, 1.0, 1.0)
}
pub(crate) extern "C" fn nscolor_magenta(cls: Id, _cmd: Sel) -> Id {
    make_nscolor(cls, 1.0, 0.0, 1.0, 1.0)
}

pub(crate) extern "C" fn nscolor_set_fill(this: Id, _cmd: Sel) {
    let ctx = current_cg_context();
    if ctx.is_null() {
        return;
    }
    if let Ok(st) = state().lock() {
        if let Some(c) = st.color_data.get(&(this as usize)) {
            cg_context_set_rgb_fill_color(ctx, c.r, c.g, c.b, c.a);
        }
    }
}

pub(crate) extern "C" fn nscolor_cgcolor(this: Id, _cmd: Sel) -> *mut std::ffi::c_void {
    if this.is_null() {
        ptr::null_mut()
    } else {
        this.cast()
    }
}

pub(crate) extern "C" fn nscolor_control_accent(cls: Id, _cmd: Sel) -> Id {
    nscolor_rgba(cls, ptr::null(), 0.0, 0.478, 1.0, 1.0)
}

pub(crate) extern "C" fn nscolor_clear(cls: Id, _cmd: Sel) -> Id {
    nscolor_rgba(cls, ptr::null(), 0.0, 0.0, 0.0, 0.0)
}

pub(crate) extern "C" fn nscolor_window_bg(cls: Id, _cmd: Sel) -> Id {
    nscolor_rgba(cls, ptr::null(), 0.96, 0.96, 0.98, 1.0)
}

pub(crate) extern "C" fn nscolor_using_color_space(this: Id, _cmd: Sel, _space: Id) -> Id {
    this
}

fn nscolor_components(this: Id) -> (f64, f64, f64, f64) {
    state()
        .lock()
        .ok()
        .and_then(|st| {
            st.color_data
                .get(&(this as usize))
                .map(|c| (c.r, c.g, c.b, c.a))
        })
        .unwrap_or((0.0, 0.478, 1.0, 1.0))
}

pub(crate) extern "C" fn nscolor_red_component(this: Id, _cmd: Sel) -> f64 {
    nscolor_components(this).0
}
pub(crate) extern "C" fn nscolor_green_component(this: Id, _cmd: Sel) -> f64 {
    nscolor_components(this).1
}
pub(crate) extern "C" fn nscolor_blue_component(this: Id, _cmd: Sel) -> f64 {
    nscolor_components(this).2
}
pub(crate) extern "C" fn nscolor_alpha_component(this: Id, _cmd: Sel) -> f64 {
    nscolor_components(this).3
}
pub(crate) extern "C" fn nscolor_get_rgba(
    this: Id,
    _cmd: Sel,
    r: *mut f64,
    g: *mut f64,
    b: *mut f64,
    a: *mut f64,
) {
    let (cr, cg, cb, ca) = nscolor_components(this);
    unsafe {
        if !r.is_null() {
            *r = cr;
        }
        if !g.is_null() {
            *g = cg;
        }
        if !b.is_null() {
            *b = cb;
        }
        if !a.is_null() {
            *a = ca;
        }
    }
}

pub(crate) extern "C" fn nscolor_with_alpha(this: Id, _cmd: Sel, alpha: f64) -> Id {
    let (r, g, b, _) = nscolor_components(this);
    let cls = unsafe { unloved_objc::objc_get_class(c"NSColor".as_ptr()) };
    make_nscolor(cls.cast(), r, g, b, alpha)
}

pub(crate) extern "C" fn nscolorspace_srgb(cls: Id, _cmd: Sel) -> Id {
    static SRGB: OnceLock<usize> = OnceLock::new();
    *SRGB.get_or_init(|| objc_alloc_instance(cls.cast()) as usize) as Id
}

pub(crate) extern "C" fn nscolor_white_alpha(cls: Id, cmd: Sel, w: f64, a: f64) -> Id {
    nscolor_rgba(cls, cmd, w, w, w, a)
}

pub(crate) fn register_nscolor() {
    register_native_class(
        "NSColorSpace",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[],
        &[
            ("sRGBColorSpace", nscolorspace_srgb as *const () as usize),
            (
                "deviceRGBColorSpace",
                nscolorspace_srgb as *const () as usize,
            ),
            (
                "genericRGBColorSpace",
                nscolorspace_srgb as *const () as usize,
            ),
        ],
    );
    register_native_class(
        "NSColor",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
            ("setFill", nscolor_set_fill as *const () as usize),
            ("set", nscolor_set_fill as *const () as usize),
            ("CGColor", nscolor_cgcolor as *const () as usize),
            (
                "colorUsingColorSpace:",
                nscolor_using_color_space as *const () as usize,
            ),
            (
                "colorWithAlphaComponent:",
                nscolor_with_alpha as *const () as usize,
            ),
            (
                "colorUsingColorSpaceName:",
                nscolor_using_color_space as *const () as usize,
            ),
            (
                "getRed:green:blue:alpha:",
                nscolor_get_rgba as *const () as usize,
            ),
            ("redComponent", nscolor_red_component as *const () as usize),
            (
                "greenComponent",
                nscolor_green_component as *const () as usize,
            ),
            (
                "blueComponent",
                nscolor_blue_component as *const () as usize,
            ),
            (
                "alphaComponent",
                nscolor_alpha_component as *const () as usize,
            ),
        ],
        &[
            (
                "colorWithRed:green:blue:alpha:",
                nscolor_rgba as *const () as usize,
            ),
            (
                "colorWithSRGBRed:green:blue:alpha:",
                nscolor_rgba as *const () as usize,
            ),
            (
                "colorWithWhite:alpha:",
                nscolor_white_alpha as *const () as usize,
            ),
            (
                "colorWithCalibratedWhite:alpha:",
                nscolor_white_alpha as *const () as usize,
            ),
            (
                "colorWithDeviceWhite:alpha:",
                nscolor_white_alpha as *const () as usize,
            ),
            (
                "colorWithCalibratedRed:green:blue:alpha:",
                nscolor_rgba as *const () as usize,
            ),
            ("redColor", nscolor_red as *const () as usize),
            ("greenColor", nscolor_green as *const () as usize),
            ("blueColor", nscolor_blue as *const () as usize),
            ("whiteColor", nscolor_white as *const () as usize),
            ("blackColor", nscolor_black as *const () as usize),
            ("clearColor", nscolor_clear as *const () as usize),
            (
                "controlAccentColor",
                nscolor_control_accent as *const () as usize,
            ),
            (
                "selectedContentBackgroundColor",
                nscolor_control_accent as *const () as usize,
            ),
            (
                "systemBlueColor",
                nscolor_control_accent as *const () as usize,
            ),
            ("labelColor", nscolor_black as *const () as usize),
            ("secondaryLabelColor", nscolor_black as *const () as usize),
            (
                "disabledControlTextColor",
                nscolor_light_gray as *const () as usize,
            ),
            (
                "quaternaryLabelColor",
                nscolor_light_gray as *const () as usize,
            ),
            (
                "tertiaryLabelColor",
                nscolor_light_gray as *const () as usize,
            ),
            ("separatorColor", nscolor_light_gray as *const () as usize),
            ("gridColor", nscolor_light_gray as *const () as usize),
            (
                "placeholderTextColor",
                nscolor_light_gray as *const () as usize,
            ),
            ("textColor", nscolor_black as *const () as usize),
            (
                "windowBackgroundColor",
                nscolor_window_bg as *const () as usize,
            ),
            ("systemRedColor", nscolor_red as *const () as usize),
            ("systemGreenColor", nscolor_green as *const () as usize),
            ("systemOrangeColor", nscolor_orange as *const () as usize),
            ("systemYellowColor", nscolor_yellow as *const () as usize),
            ("systemPinkColor", nscolor_pink as *const () as usize),
            ("systemPurpleColor", nscolor_purple as *const () as usize),
            ("systemTealColor", nscolor_teal as *const () as usize),
            ("systemIndigoColor", nscolor_indigo as *const () as usize),
            ("systemBrownColor", nscolor_brown as *const () as usize),
            ("systemGrayColor", nscolor_gray as *const () as usize),
            ("orangeColor", nscolor_orange as *const () as usize),
            ("yellowColor", nscolor_yellow as *const () as usize),
            ("purpleColor", nscolor_purple as *const () as usize),
            ("grayColor", nscolor_gray as *const () as usize),
            ("lightGrayColor", nscolor_light_gray as *const () as usize),
            ("darkGrayColor", nscolor_dark_gray as *const () as usize),
            ("cyanColor", nscolor_cyan as *const () as usize),
            ("magentaColor", nscolor_magenta as *const () as usize),
            ("brownColor", nscolor_brown as *const () as usize),
        ],
    );
}

pub(crate) extern "C" fn nsbezier_fill_rect(_cls: Id, _cmd: Sel, rect: CGRect) {
    let ctx = current_cg_context();
    if !ctx.is_null() {
        cg_context_fill_rect(ctx, rect);
    }
}

pub(crate) extern "C" fn nsbezier_noop_point(_this: Id, _cmd: Sel, _pt: CGPoint) {}
pub(crate) extern "C" fn nsbezier_noop_f64(_this: Id, _cmd: Sel, _v: f64) {}
pub(crate) extern "C" fn nsbezier_noop(_this: Id, _cmd: Sel) {}

pub(crate) fn register_nsbezierpath() {
    register_native_class(
        "NSBezierPath",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
            ("moveToPoint:", nsbezier_noop_point as *const () as usize),
            ("lineToPoint:", nsbezier_noop_point as *const () as usize),
            ("setLineWidth:", nsbezier_noop_f64 as *const () as usize),
            ("stroke", nsbezier_noop as *const () as usize),
            ("fill", nsbezier_noop as *const () as usize),
        ],
        &[("fillRect:", nsbezier_fill_rect as *const () as usize)],
    );
}

/// `NSScreen` must have a stable identity: Flutter's `_FlutterDisplayLink`
/// compares the window's screen against the screen it attached its
/// `CVDisplayLink` to.  Allocating a fresh object per call makes every
/// comparison fail and tears the display link down, leaving the app with no
/// vsync source (a permanently blank window).
static NSS_CREEN_SINGLETON: OnceLock<usize> = OnceLock::new();

pub(crate) extern "C" fn nsscreen_main(cls: Id, _cmd: Sel) -> Id {
    let ptr = *NSS_CREEN_SINGLETON.get_or_init(|| objc_alloc_instance(cls.cast()) as usize);
    ptr as Id
}

pub(crate) extern "C" fn nsscreen_frame(_this: Id, _cmd: Sel) -> CGRect {
    let (w, h) = state()
        .lock()
        .ok()
        .and_then(|st| {
            st.host_size.or_else(|| {
                st.window_data
                    .values()
                    .next()
                    .map(|w| (w.frame.size.width, w.frame.size.height))
            })
        })
        .unwrap_or((1920.0, 1080.0));
    let w = if w > 1.0 { w } else { 1920.0 };
    let h = if h > 1.0 { h } else { 1080.0 };
    CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size: CGSize {
            width: w,
            height: h,
        },
    }
}

pub(crate) extern "C" fn nsscreen_scale(_this: Id, _cmd: Sel) -> f64 {
    1.0
}

pub(crate) extern "C" fn nsscreen_localized_name(_this: Id, _cmd: Sel) -> Id {
    unloved_corefoundation::cfstring_from_str("Unloved Display")
        .cast_mut()
        .cast()
}

pub(crate) extern "C" fn nsscreen_screens(cls: Id, _cmd: Sel) -> Id {
    let main = nsscreen_main(cls, ptr::null()) as *const std::ffi::c_void;
    unsafe { unloved_corefoundation::cf_array_create(ptr::null(), &raw const main, 1, ptr::null()) }
        .cast_mut()
        .cast()
}

pub(crate) extern "C" fn nsscreen_device_description(_this: Id, _cmd: Sel) -> Id {
    // AppKit exposes the CoreGraphics display id as `NSScreenNumber` in the
    // device description dictionary. Frameworks (Flutter's display link,
    // Metal layer sizing) read it to bind to a CGDirectDisplayID.
    let dict = unloved_corefoundation::cf_dictionary_create_mutable(
        ptr::null(),
        1,
        ptr::null(),
        ptr::null(),
    );
    let key = unloved_corefoundation::cfstring_from_str("NSScreenNumber");
    let mut display_id: i32 = 1; // kCGDirectMainDisplay
    let value = unsafe {
        unloved_corefoundation::cf_number_create(
            ptr::null(),
            3, // kCFNumberSInt32Type
            (&raw mut display_id).cast::<std::ffi::c_void>(),
        )
    };
    unloved_corefoundation::cf_dictionary_set_value(dict, key, value);
    dict.cast()
}

pub(crate) fn register_nsscreen() {
    register_native_class(
        "NSScreen",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
            ("frame", nsscreen_frame as *const () as usize),
            ("visibleFrame", nsscreen_frame as *const () as usize),
            ("backingScaleFactor", nsscreen_scale as *const () as usize),
            (
                "localizedName",
                nsscreen_localized_name as *const () as usize,
            ),
            (
                "deviceDescription",
                nsscreen_device_description as *const () as usize,
            ),
        ],
        &[
            ("mainScreen", nsscreen_main as *const () as usize),
            ("screens", nsscreen_screens as *const () as usize),
        ],
    );
}

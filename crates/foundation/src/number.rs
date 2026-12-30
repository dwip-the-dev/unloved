use super::*;

// ---- NSNumber ----

pub(crate) extern "C" fn nsnumber_with_int(_cls: Id, _cmd: Sel, v: i32) -> Id {
    let n = i64::from(v);
    unsafe { unloved_corefoundation::cf_number_create(ptr::null(), 3, (&raw const n).cast()) }
        .cast_mut()
        .cast()
}

pub(crate) extern "C" fn nsnumber_with_integer(_cls: Id, _cmd: Sel, v: isize) -> Id {
    let n = v as i64;
    unsafe { unloved_corefoundation::cf_number_create(ptr::null(), 4, (&raw const n).cast()) }
        .cast_mut()
        .cast()
}

pub(crate) extern "C" fn nsnumber_with_uint(_cls: Id, _cmd: Sel, v: u32) -> Id {
    let n = i64::from(v);
    unsafe { unloved_corefoundation::cf_number_create(ptr::null(), 4, (&raw const n).cast()) }
        .cast_mut()
        .cast()
}

pub(crate) extern "C" fn nsnumber_with_bool(_cls: Id, _cmd: Sel, v: bool) -> Id {
    // JSON consumers (Flutter's PlatformDispatcher locale settings) require a real
    // boolean, so route through the kCFBooleanTrue/False singletons.
    unloved_corefoundation::bool_singleton(v).cast_mut().cast()
}

pub(crate) extern "C" fn nsnumber_with_float(_cls: Id, _cmd: Sel, v: f32) -> Id {
    let d = f64::from(v);
    unsafe { unloved_corefoundation::cf_number_create(ptr::null(), 13, (&raw const d).cast()) }
        .cast_mut()
        .cast()
}

pub(crate) extern "C" fn nsnumber_with_double(_cls: Id, _cmd: Sel, v: f64) -> Id {
    unsafe { unloved_corefoundation::cf_number_create(ptr::null(), 13, (&raw const v).cast()) }
        .cast_mut()
        .cast()
}

pub(crate) extern "C" fn nsnumber_double_value(this: Id, _cmd: Sel) -> f64 {
    let mut out: f64 = 0.0;
    unsafe {
        unloved_corefoundation::cf_number_get_value(this.cast(), 13, (&raw mut out).cast());
    }
    out
}

pub(crate) extern "C" fn nsnumber_float_value(this: Id, _cmd: Sel) -> f32 {
    nsnumber_double_value(this, ptr::null()) as f32
}

pub(crate) extern "C" fn nsnumber_char_value(this: Id, _cmd: Sel) -> i8 {
    nsnumber_int_value(this, ptr::null()) as i8
}

pub(crate) extern "C" fn nsnumber_string_value(this: Id, _cmd: Sel) -> Id {
    let text = match unsafe { unloved_corefoundation::cf_payload_ref(this.cast()) } {
        Some(unloved_corefoundation::CfPayload::Boolean(b)) => {
            if *b {
                "1".to_string()
            } else {
                "0".to_string()
            }
        }
        Some(unloved_corefoundation::CfPayload::NumberI64(v)) => v.to_string(),
        Some(unloved_corefoundation::CfPayload::NumberF64(v)) => v.to_string(),
        _ => "0".to_string(),
    };
    cfstring_from_str(&text).cast_mut().cast()
}

pub(crate) extern "C" fn nsnumber_objc_type(this: Id, _cmd: Sel) -> *const std::ffi::c_char {
    match unsafe { unloved_corefoundation::cf_payload_ref(this.cast()) } {
        Some(unloved_corefoundation::CfPayload::Boolean(_)) => c"c".as_ptr(),
        Some(unloved_corefoundation::CfPayload::NumberF64(_)) => c"d".as_ptr(),
        _ => c"q".as_ptr(),
    }
}

pub(crate) extern "C" fn nsnumber_is_equal_to_number(this: Id, _cmd: Sel, other: Id) -> bool {
    if this == other {
        return true;
    }
    if other.is_null() {
        return false;
    }
    match unsafe {
        (
            unloved_corefoundation::cf_payload_ref(this.cast()),
            unloved_corefoundation::cf_payload_ref(other.cast()),
        )
    } {
        (
            Some(unloved_corefoundation::CfPayload::Boolean(a)),
            Some(unloved_corefoundation::CfPayload::Boolean(b)),
        ) => a == b,
        (
            Some(unloved_corefoundation::CfPayload::NumberI64(a)),
            Some(unloved_corefoundation::CfPayload::NumberI64(b)),
        ) => a == b,
        (
            Some(unloved_corefoundation::CfPayload::NumberF64(a)),
            Some(unloved_corefoundation::CfPayload::NumberF64(b)),
        ) => a == b,
        _ => nsnumber_double_value(this, ptr::null()) == nsnumber_double_value(other, ptr::null()),
    }
}

pub(crate) extern "C" fn nsnumber_bool_value(this: Id, _cmd: Sel) -> i32 {
    match unsafe { unloved_corefoundation::cf_payload_ref(this.cast()) } {
        Some(unloved_corefoundation::CfPayload::Boolean(b)) => i32::from(*b),
        _ => nsnumber_int_value(this, ptr::null()),
    }
}

pub(crate) extern "C" fn nsnumber_int_value(this: Id, _cmd: Sel) -> i32 {
    let mut out: i32 = 0;
    unsafe {
        unloved_corefoundation::cf_number_get_value(this.cast(), 3, (&raw mut out).cast());
    }
    out
}

pub(crate) extern "C" fn nsnumber_integer_value(this: Id, _cmd: Sel) -> isize {
    let mut out: i64 = 0;
    unsafe {
        unloved_corefoundation::cf_number_get_value(this.cast(), 4, (&raw mut out).cast());
    }
    out as isize
}

pub(crate) fn register_nsnumber() {
    let inst: &[(&str, usize)] = &[
        ("intValue", nsnumber_int_value as *const () as usize),
        ("unsignedIntValue", nsnumber_int_value as *const () as usize),
        (
            "unsignedLongValue",
            nsnumber_integer_value as *const () as usize,
        ),
        ("integerValue", nsnumber_integer_value as *const () as usize),
        (
            "unsignedIntegerValue",
            nsnumber_integer_value as *const () as usize,
        ),
        (
            "longLongValue",
            nsnumber_integer_value as *const () as usize,
        ),
        (
            "unsignedLongLongValue",
            nsnumber_integer_value as *const () as usize,
        ),
        ("longValue", nsnumber_integer_value as *const () as usize),
        ("boolValue", nsnumber_bool_value as *const () as usize),
        ("doubleValue", nsnumber_double_value as *const () as usize),
        ("floatValue", nsnumber_float_value as *const () as usize),
        ("charValue", nsnumber_char_value as *const () as usize),
        ("stringValue", nsnumber_string_value as *const () as usize),
        ("objCType", nsnumber_objc_type as *const () as usize),
        (
            "isEqualToNumber:",
            nsnumber_is_equal_to_number as *const () as usize,
        ),
        ("retain", cf_retain_imp as *const () as usize),
        ("release", cf_release_imp as *const () as usize),
    ];
    let cls: &[(&str, usize)] = &[
        ("numberWithInt:", nsnumber_with_int as *const () as usize),
        (
            "numberWithUnsignedInt:",
            nsnumber_with_uint as *const () as usize,
        ),
        (
            "numberWithUnsignedShort:",
            nsnumber_with_uint as *const () as usize,
        ),
        (
            "numberWithUnsignedLongLong:",
            nsnumber_with_integer as *const () as usize,
        ),
        (
            "numberWithUnsignedChar:",
            nsnumber_with_uint as *const () as usize,
        ),
        ("numberWithShort:", nsnumber_with_int as *const () as usize),
        ("numberWithChar:", nsnumber_with_int as *const () as usize),
        (
            "numberWithFloat:",
            nsnumber_with_float as *const () as usize,
        ),
        (
            "numberWithInteger:",
            nsnumber_with_integer as *const () as usize,
        ),
        (
            "numberWithUnsignedInteger:",
            nsnumber_with_integer as *const () as usize,
        ),
        (
            "numberWithLong:",
            nsnumber_with_integer as *const () as usize,
        ),
        (
            "numberWithLongLong:",
            nsnumber_with_integer as *const () as usize,
        ),
        (
            "numberWithUnsignedLong:",
            nsnumber_with_integer as *const () as usize,
        ),
        ("numberWithBool:", nsnumber_with_bool as *const () as usize),
        (
            "numberWithDouble:",
            nsnumber_with_double as *const () as usize,
        ),
    ];
    register_native_class("NSNumber", Some("NSObject"), 64, inst, cls);
    register_native_class("__NSCFNumber", Some("NSNumber"), 64, inst, cls);
    register_native_class("__NSCFBoolean", Some("NSNumber"), 64, inst, cls);
}

use super::*;

// ---- NSString / __NSCFString / __NSCFConstantString ----

pub(crate) extern "C" fn nsstring_path_with_components(_cls: Id, _cmd: Sel, components: Id) -> Id {
    let count = nsarray_count(components, ptr::null());
    let mut parts = Vec::with_capacity(count);
    for i in 0..count {
        let item = nsarray_object_at_index(components, ptr::null(), i);
        if let Some(s) = cfstring_to_rust(item.cast()) {
            parts.push(s);
        }
    }
    let path = parts.join("/");
    cfstring_from_str(&path).cast_mut().cast()
}

pub(crate) extern "C" fn nsstring_string_with_utf8(_cls: Id, _cmd: Sel, cstr: *const c_char) -> Id {
    if cstr.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Caller passes NUL-terminated UTF-8 string.
    let s = unsafe { CStr::from_ptr(cstr) }.to_string_lossy();
    cfstring_from_str(&s).cast_mut().cast()
}

pub(crate) extern "C" fn nsstring_init_with_utf8(_this: Id, _cmd: Sel, cstr: *const c_char) -> Id {
    nsstring_string_with_utf8(ptr::null_mut(), ptr::null(), cstr)
}

pub(crate) extern "C" fn nsstring_utf8_string(this: Id, _cmd: Sel) -> *const c_char {
    if std::env::var_os("UNLOVED_TRACE_STRINGS").is_some() {
        if let Some(s) = cfstring_to_rust(this.cast()) {
            eprintln!("[CSTR] {s}");
        }
    }
    let Some(s) = cfstring_to_rust(this.cast()) else {
        return c"".as_ptr();
    };
    // Intern C string buffer (or return leaked CString for lifetime safety on `UTF8String`).
    CString::new(s)
        .map(|cs| cs.into_raw() as *const c_char)
        .unwrap_or_else(|_| c"".as_ptr())
}

pub(crate) extern "C" fn nsstring_length(this: Id, _cmd: Sel) -> usize {
    cf_string_get_length(this.cast()).max(0) as usize
}

pub(crate) extern "C" fn nsstring_is_equal_to_string(this: Id, _cmd: Sel, other: Id) -> bool {
    match (
        cfstring_to_rust(this.cast()),
        cfstring_to_rust(other.cast()),
    ) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

pub(crate) extern "C" fn nsstring_string_by_appending_string(this: Id, _cmd: Sel, other: Id) -> Id {
    let a = cfstring_to_rust(this.cast()).unwrap_or_default();
    let b = cfstring_to_rust(other.cast()).unwrap_or_default();
    cfstring_from_str(&(a + &b)).cast_mut().cast()
}

pub(crate) extern "C" fn nsstring_description(this: Id, _cmd: Sel) -> Id {
    this
}

pub(crate) extern "C" fn cf_retain_imp(this: Id, _cmd: Sel) -> Id {
    cf_retain(this.cast()).cast_mut().cast()
}

pub(crate) extern "C" fn cf_release_imp(this: Id, _cmd: Sel) {
    cf_release(this.cast());
}

pub(crate) extern "C" fn nsstring_init_with_bytes(
    _this: Id,
    _cmd: Sel,
    bytes: *const u8,
    len: usize,
    encoding: usize,
) -> Id {
    if bytes.is_null() || len == 0 {
        return cfstring_from_str("").cast_mut().cast();
    }
    let slice = unsafe { std::slice::from_raw_parts(bytes, len) };
    // NSUTF16LittleEndianStringEncoding = 0x94000100, NSUTF16StringEncoding = 10
    let text = if encoding == 0x9400_0100 || encoding == 10 {
        let u16s: Vec<u16> = slice
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&u16s)
    } else if encoding == 0x9000_0100 {
        let u16s: Vec<u16> = slice
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&u16s)
    } else {
        String::from_utf8_lossy(slice).into_owned()
    };
    cfstring_from_str(&text).cast_mut().cast()
}

pub(crate) extern "C" fn nsstring_init_with_bytes_no_copy(
    this: Id,
    cmd: Sel,
    bytes: *mut u8,
    len: usize,
    encoding: usize,
    free_when_done: bool,
) -> Id {
    let out = nsstring_init_with_bytes(this, cmd, bytes, len, encoding);
    if free_when_done && !bytes.is_null() {
        unsafe { libc::free(bytes.cast()) };
    }
    out
}

pub(crate) extern "C" fn nsstring_data_using_encoding(this: Id, _cmd: Sel, encoding: usize) -> Id {
    let Some(s) = cfstring_to_rust(this.cast()) else {
        return ptr::null_mut();
    };
    let bytes: Vec<u8> = match encoding {
        // NSASCIIStringEncoding (1), NSUTF8StringEncoding (4), NSISOLatin1StringEncoding (5)
        1 | 4 | 5 => s.into_bytes(),
        // NSUnicodeStringEncoding (10) / NSUTF16LittleEndianStringEncoding (0x94000100)
        10 | 0x9400_0100 => s.encode_utf16().flat_map(u16::to_le_bytes).collect(),
        // NSUTF16BigEndianStringEncoding (0x90000100)
        0x9000_0100 => s.encode_utf16().flat_map(u16::to_be_bytes).collect(),
        // NSUTF32LittleEndianStringEncoding (0x9c000100) / NSUTF32StringEncoding (0x8c000100)
        0x8c00_0100 | 0x9c00_0100 => s.chars().flat_map(|c| (c as u32).to_le_bytes()).collect(),
        // NSUTF32BigEndianStringEncoding (0x98000100)
        0x9800_0100 => s.chars().flat_map(|c| (c as u32).to_be_bytes()).collect(),
        _ => s.into_bytes(),
    };
    unsafe { cf_data_create(ptr::null(), bytes.as_ptr(), bytes.len() as isize) }
        .cast_mut()
        .cast()
}

pub(crate) extern "C" fn nsstring_data_using_encoding_lossy(
    this: Id,
    cmd: Sel,
    encoding: usize,
    _lossy: bool,
) -> Id {
    nsstring_data_using_encoding(this, cmd, encoding)
}

pub(crate) extern "C" fn nsstring_string_with_format(_cls: Id, _cmd: Sel, fmt: Id) -> Id {
    if fmt.is_null() {
        return cfstring_from_str("").cast_mut().cast();
    }
    cf_retain(fmt.cast()).cast_mut().cast()
}

pub(crate) extern "C" fn nsstring_trim_chars_in_set(this: Id, _cmd: Sel, _charset: Id) -> Id {
    let s = cfstring_to_rust(this.cast()).unwrap_or_default();
    cfstring_from_str(s.trim()).cast_mut().cast()
}

pub(crate) fn register_nsstring() {
    let inst: &[(&str, usize)] = &[
        (
            "initWithUTF8String:",
            nsstring_init_with_utf8 as *const () as usize,
        ),
        (
            "initWithBytes:length:encoding:",
            nsstring_init_with_bytes as *const () as usize,
        ),
        (
            "initWithBytesNoCopy:length:encoding:freeWhenDone:",
            nsstring_init_with_bytes_no_copy as *const () as usize,
        ),
        ("UTF8String", nsstring_utf8_string as *const () as usize),
        ("length", nsstring_length as *const () as usize),
        (
            "isEqualToString:",
            nsstring_is_equal_to_string as *const () as usize,
        ),
        (
            "isEqual:",
            nsstring_is_equal_to_string as *const () as usize,
        ),
        (
            "stringByAppendingString:",
            nsstring_string_by_appending_string as *const () as usize,
        ),
        (
            "stringByTrimmingCharactersInSet:",
            nsstring_trim_chars_in_set as *const () as usize,
        ),
        (
            "dataUsingEncoding:",
            nsstring_data_using_encoding as *const () as usize,
        ),
        (
            "dataUsingEncoding:allowLossyConversion:",
            nsstring_data_using_encoding_lossy as *const () as usize,
        ),
        ("description", nsstring_description as *const () as usize),
        ("copy", cf_retain_imp as *const () as usize),
        ("copyWithZone:", cf_retain_imp as *const () as usize),
        ("retain", cf_retain_imp as *const () as usize),
        ("release", cf_release_imp as *const () as usize),
    ];
    let cls: &[(&str, usize)] = &[
        (
            "pathWithComponents:",
            nsstring_path_with_components as *const () as usize,
        ),
        (
            "stringWithUTF8String:",
            nsstring_string_with_utf8 as *const () as usize,
        ),
        (
            "stringWithFormat:",
            nsstring_string_with_format as *const () as usize,
        ),
    ];

    register_native_class("NSString", Some("NSObject"), 64, inst, cls);
    register_native_class("NSMutableString", Some("NSString"), 64, inst, cls);
    register_native_class("__NSCFString", Some("NSString"), 64, inst, cls);
    register_native_class("__NSCFConstantString", Some("NSString"), 64, inst, cls);

    // Wire `CF_CONSTANT_STRING_CLASS_REF` ISA & methods so `@"literal"` responds to NSString methods!
    let const_cls_ptr = &raw mut CF_CONSTANT_STRING_CLASS_REF;
    let ns_str_cls = unsafe { unloved_objc::objc_get_class(c"NSString".as_ptr()) };
    // SAFETY: Setting superclass of `CF_CONSTANT_STRING_CLASS_REF` to `NSString`.
    unsafe {
        (*const_cls_ptr).superclass = ns_str_cls;
    }
    for &(name, imp) in inst {
        let sel = sel_register_name(CString::new(name).unwrap().as_ptr());
        class_add_method(const_cls_ptr, sel, imp, ptr::null());
    }
}

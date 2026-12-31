use super::*;

// ---- NSData ----

pub(crate) extern "C" fn nsdata_with_bytes(
    _cls: Id,
    _cmd: Sel,
    bytes: *const u8,
    len: usize,
) -> Id {
    unsafe { cf_data_create(ptr::null(), bytes, len as isize) }
        .cast_mut()
        .cast()
}

pub(crate) extern "C" fn nsdata_with_bytes_no_copy_free(
    _cls: Id,
    _cmd: Sel,
    bytes: *mut u8,
    len: usize,
    free_when_done: bool,
) -> Id {
    let data = unsafe { cf_data_create(ptr::null(), bytes, len as isize) }
        .cast_mut()
        .cast();
    if free_when_done && !bytes.is_null() {
        // SAFETY: Data was copied into `CFData`; caller transferred ownership of `bytes`.
        unsafe { libc::free(bytes.cast()) };
    }
    data
}

pub(crate) extern "C" fn nsdata_with_bytes_no_copy(
    _cls: Id,
    _cmd: Sel,
    bytes: *mut u8,
    len: usize,
) -> Id {
    nsdata_with_bytes_no_copy_free(ptr::null_mut(), ptr::null(), bytes, len, true)
}

pub(crate) extern "C" fn nsdata_length(this: Id, _cmd: Sel) -> usize {
    cf_data_get_length(this.cast()).max(0) as usize
}

pub(crate) extern "C" fn nsdata_bytes(this: Id, _cmd: Sel) -> *const u8 {
    cf_data_get_byte_ptr(this.cast())
}

pub(crate) extern "C" fn nsdata_init(_this: Id, _cmd: Sel) -> Id {
    unloved_corefoundation::cf_data_create_mutable(ptr::null(), 0).cast()
}

pub(crate) extern "C" fn nsdata_with_capacity(_cls: Id, _cmd: Sel, capacity: usize) -> Id {
    unloved_corefoundation::cf_data_create_mutable(ptr::null(), capacity as isize).cast()
}

pub(crate) extern "C" fn nsdata_with_length(_cls: Id, _cmd: Sel, length: usize) -> Id {
    let buf = vec![0u8; length];
    unsafe { cf_data_create(ptr::null(), buf.as_ptr(), length as isize) }
        .cast_mut()
        .cast()
}

pub(crate) extern "C" fn nsdata_init_with_capacity(_this: Id, _cmd: Sel, capacity: usize) -> Id {
    unloved_corefoundation::cf_data_create_mutable(ptr::null(), capacity as isize).cast()
}

pub(crate) extern "C" fn nsdata_init_with_length(_this: Id, _cmd: Sel, length: usize) -> Id {
    nsdata_with_length(ptr::null_mut(), ptr::null(), length)
}

pub(crate) extern "C" fn nsdata_init_with_bytes(
    _this: Id,
    _cmd: Sel,
    bytes: *const u8,
    len: usize,
) -> Id {
    nsdata_with_bytes(ptr::null_mut(), ptr::null(), bytes, len)
}

pub(crate) extern "C" fn nsdata_get_bytes_length(
    this: Id,
    _cmd: Sel,
    buffer: *mut u8,
    length: usize,
) {
    if buffer.is_null() || length == 0 {
        return;
    }
    let src = cf_data_get_byte_ptr(this.cast());
    let avail = cf_data_get_length(this.cast()).max(0) as usize;
    let n = avail.min(length);
    if !src.is_null() && n > 0 {
        unsafe { ptr::copy_nonoverlapping(src, buffer, n) };
    }
}

pub(crate) extern "C" fn nsdata_get_bytes_range(
    this: Id,
    _cmd: Sel,
    buffer: *mut u8,
    location: usize,
    length: usize,
) {
    if buffer.is_null() || length == 0 {
        return;
    }
    let src = cf_data_get_byte_ptr(this.cast());
    let avail = cf_data_get_length(this.cast()).max(0) as usize;
    if src.is_null() || location >= avail {
        return;
    }
    let n = (avail - location).min(length);
    unsafe { ptr::copy_nonoverlapping(src.add(location), buffer, n) };
}

pub(crate) extern "C" fn nsdata_append_bytes(this: Id, _cmd: Sel, bytes: *const u8, length: usize) {
    unsafe { unloved_corefoundation::cf_data_append_bytes(this.cast(), bytes, length as isize) };
}

pub(crate) extern "C" fn nsdata_append_data(this: Id, _cmd: Sel, other: Id) {
    if other.is_null() {
        return;
    }
    let ptr = cf_data_get_byte_ptr(other.cast());
    let len = cf_data_get_length(other.cast());
    if !ptr.is_null() && len > 0 {
        unsafe { unloved_corefoundation::cf_data_append_bytes(this.cast(), ptr, len) };
    }
}

pub(crate) extern "C" fn nsdata_mutable_bytes(this: Id, _cmd: Sel) -> *mut u8 {
    if let Some(unloved_corefoundation::CfPayload::Data(vec)) =
        unsafe { unloved_corefoundation::cf_payload_mut(this.cast()) }
    {
        return vec.as_mut_ptr();
    }
    ptr::null_mut()
}

pub(crate) extern "C" fn nsdata_set_length(this: Id, _cmd: Sel, length: usize) {
    if let Some(unloved_corefoundation::CfPayload::Data(vec)) =
        unsafe { unloved_corefoundation::cf_payload_mut(this.cast()) }
    {
        vec.resize(length, 0);
    }
}

pub(crate) extern "C" fn nsdata_increase_length_by(this: Id, _cmd: Sel, extra: usize) {
    if let Some(unloved_corefoundation::CfPayload::Data(vec)) =
        unsafe { unloved_corefoundation::cf_payload_mut(this.cast()) }
    {
        vec.resize(vec.len().saturating_add(extra), 0);
    }
}

pub(crate) extern "C" fn nsdata_subdata_with_range(
    this: Id,
    _cmd: Sel,
    location: usize,
    length: usize,
) -> Id {
    let src = cf_data_get_byte_ptr(this.cast());
    let avail = cf_data_get_length(this.cast()).max(0) as usize;
    if src.is_null() || location >= avail || length == 0 {
        return unsafe { cf_data_create(ptr::null(), ptr::null(), 0) }
            .cast_mut()
            .cast();
    }
    let n = (avail - location).min(length);
    unsafe { cf_data_create(ptr::null(), src.add(location), n as isize) }
        .cast_mut()
        .cast()
}

pub(crate) fn register_nsdata() {
    let inst: &[(&str, usize)] = &[
        ("init", nsdata_init as *const () as usize),
        (
            "initWithCapacity:",
            nsdata_init_with_capacity as *const () as usize,
        ),
        (
            "initWithLength:",
            nsdata_init_with_length as *const () as usize,
        ),
        (
            "initWithBytes:length:",
            nsdata_init_with_bytes as *const () as usize,
        ),
        (
            "initWithBytesNoCopy:length:",
            nsdata_with_bytes_no_copy as *const () as usize,
        ),
        (
            "initWithBytesNoCopy:length:freeWhenDone:",
            nsdata_with_bytes_no_copy_free as *const () as usize,
        ),
        ("length", nsdata_length as *const () as usize),
        ("bytes", nsdata_bytes as *const () as usize),
        ("mutableBytes", nsdata_mutable_bytes as *const () as usize),
        (
            "getBytes:length:",
            nsdata_get_bytes_length as *const () as usize,
        ),
        (
            "getBytes:range:",
            nsdata_get_bytes_range as *const () as usize,
        ),
        (
            "appendBytes:length:",
            nsdata_append_bytes as *const () as usize,
        ),
        ("appendData:", nsdata_append_data as *const () as usize),
        ("setLength:", nsdata_set_length as *const () as usize),
        (
            "increaseLengthBy:",
            nsdata_increase_length_by as *const () as usize,
        ),
        (
            "subdataWithRange:",
            nsdata_subdata_with_range as *const () as usize,
        ),
        ("retain", cf_retain_imp as *const () as usize),
        ("release", cf_release_imp as *const () as usize),
    ];
    let cls: &[(&str, usize)] = &[
        ("data", nsdata_init as *const () as usize),
        (
            "dataWithCapacity:",
            nsdata_with_capacity as *const () as usize,
        ),
        ("dataWithLength:", nsdata_with_length as *const () as usize),
        (
            "dataWithBytes:length:",
            nsdata_with_bytes as *const () as usize,
        ),
        (
            "dataWithBytesNoCopy:length:",
            nsdata_with_bytes_no_copy as *const () as usize,
        ),
        (
            "dataWithBytesNoCopy:length:freeWhenDone:",
            nsdata_with_bytes_no_copy_free as *const () as usize,
        ),
    ];
    register_native_class("NSData", Some("NSObject"), 64, inst, cls);
    register_native_class("NSMutableData", Some("NSData"), 64, inst, cls);
    register_native_class("__NSCFData", Some("NSMutableData"), 64, inst, cls);
}

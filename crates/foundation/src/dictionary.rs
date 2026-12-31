use super::*;

// ---- NSDictionary / NSMutableDictionary ----

pub(crate) extern "C" fn nsdict_mutable(_cls: Id, _cmd: Sel) -> Id {
    cf_dictionary_create_mutable(ptr::null(), 0, ptr::null(), ptr::null()).cast()
}

pub(crate) extern "C" fn nsdict_init(_this: Id, _cmd: Sel) -> Id {
    cf_dictionary_create_mutable(ptr::null(), 0, ptr::null(), ptr::null()).cast()
}

pub(crate) extern "C" fn nsdict_init_with_capacity(_this: Id, _cmd: Sel, cap: usize) -> Id {
    cf_dictionary_create_mutable(ptr::null(), cap as isize, ptr::null(), ptr::null()).cast()
}

pub(crate) extern "C" fn nsdict_init_with_dictionary(_this: Id, _cmd: Sel, other: Id) -> Id {
    let dict = cf_dictionary_create_mutable(ptr::null(), 0, ptr::null(), ptr::null());
    if !other.is_null() {
        let entries: Vec<(String, usize)> =
            match unsafe { unloved_corefoundation::cf_payload_ref(other.cast()) } {
                Some(unloved_corefoundation::CfPayload::Dictionary(map)) => {
                    map.iter().map(|(k, &v)| (k.clone(), v)).collect()
                }
                _ => Vec::new(),
            };
        for (k, v) in entries {
            let kref = cfstring_from_str(&k);
            cf_dictionary_set_value(dict, kref.cast(), v as *const c_void);
        }
    }
    dict.cast()
}

pub(crate) extern "C" fn nsdict_with_dictionary(cls: Id, _cmd: Sel, other: Id) -> Id {
    nsdict_init_with_dictionary(cls, ptr::null(), other)
}

pub(crate) extern "C" fn nsdict_init_with_contents_of_file(_this: Id, _cmd: Sel, path: Id) -> Id {
    let p = cfstring_to_rust(path.cast()).unwrap_or_default();
    plist::parse_plist_file(std::path::Path::new(&p)).unwrap_or(ptr::null_mut())
}

pub(crate) extern "C" fn nsdict_with_contents_of_file(_cls: Id, _cmd: Sel, path: Id) -> Id {
    nsdict_init_with_contents_of_file(_cls, ptr::null(), path)
}

pub(crate) extern "C" fn nsdict_count(this: Id, _cmd: Sel) -> usize {
    cf_dictionary_get_count(this.cast()).max(0) as usize
}

pub(crate) extern "C" fn nsdict_object_for_key(this: Id, _cmd: Sel, key: Id) -> Id {
    cf_dictionary_get_value(this.cast(), key.cast())
        .cast_mut()
        .cast()
}

pub(crate) extern "C" fn nsdict_set_object_for_key(this: Id, _cmd: Sel, obj: Id, key: Id) {
    cf_dictionary_set_value(this.cast(), key.cast(), obj.cast());
}

pub(crate) extern "C" fn nsdict_set_value_for_key(this: Id, _cmd: Sel, val: Id, key: Id) {
    if val.is_null() {
        unloved_corefoundation::cf_dictionary_remove_value(this.cast(), key.cast());
    } else {
        cf_dictionary_set_value(this.cast(), key.cast(), val.cast());
    }
}

pub(crate) extern "C" fn nsdict_remove_object_for_key(this: Id, _cmd: Sel, key: Id) {
    unloved_corefoundation::cf_dictionary_remove_value(this.cast(), key.cast());
}

pub(crate) extern "C" fn nsdict_remove_all_objects(this: Id, _cmd: Sel) {
    unloved_corefoundation::cf_dictionary_remove_all_values(this.cast());
}

pub(crate) extern "C" fn nsdict_all_keys(this: Id, _cmd: Sel) -> Id {
    let mut keys: Vec<*const std::ffi::c_void> = Vec::new();
    if let Some(unloved_corefoundation::CfPayload::Dictionary(map)) =
        unsafe { unloved_corefoundation::cf_payload_ref(this.cast()) }
    {
        let strs: Vec<Id> = map
            .keys()
            .map(|k| cfstring_from_str(k).cast_mut().cast())
            .collect();
        for s in &strs {
            keys.push((*s).cast());
        }
        std::mem::forget(strs);
    }
    unsafe { cf_array_create(ptr::null(), keys.as_ptr(), keys.len() as isize, ptr::null()) }
        .cast_mut()
        .cast()
}

pub(crate) extern "C" fn nsdict_with_objects_for_keys_count(
    _cls: Id,
    _cmd: Sel,
    objects: *const Id,
    keys: *const Id,
    count: usize,
) -> Id {
    let dict = cf_dictionary_create_mutable(ptr::null(), count as isize, ptr::null(), ptr::null());
    if !objects.is_null() && !keys.is_null() {
        for i in 0..count {
            let k = unsafe { *keys.add(i) };
            let v = unsafe { *objects.add(i) };
            if !k.is_null() && !v.is_null() {
                cf_dictionary_set_value(dict, k.cast(), v.cast());
            }
        }
    }
    dict.cast()
}

#[repr(C)]
struct FoundationBlock {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: Option<unsafe extern "C" fn(*mut c_void, Id, Id, *mut u8)>,
}

pub(crate) extern "C" fn nsdict_enumerate_keys_and_objects_using_block(
    this: Id,
    _cmd: Sel,
    block: *mut c_void,
) {
    if block.is_null() {
        return;
    }
    let invoke = unsafe { (*(block as *const FoundationBlock)).invoke };
    let Some(invoke) = invoke else { return };
    let entries: Vec<(Id, Id)> = {
        let guard = unsafe { unloved_corefoundation::cf_payload_ref(this.cast()) };
        match guard {
            Some(unloved_corefoundation::CfPayload::Dictionary(map)) => map
                .iter()
                .map(|(k, &v)| (cfstring_from_str(k).cast_mut().cast(), v as Id))
                .collect(),
            _ => Vec::new(),
        }
    };
    let mut stop = 0u8;
    for (key, value) in entries {
        // SAFETY: Caller provides a valid ObjC Block taking (key, value, BOOL*).
        unsafe { invoke(block, key, value, &raw mut stop) };
        if stop != 0 {
            break;
        }
    }
}

pub(crate) extern "C" fn nsarray_subarray_with_range(
    this: Id,
    _cmd: Sel,
    loc: usize,
    len: usize,
) -> Id {
    let count = nsarray_count(this, ptr::null());
    let end = loc.saturating_add(len).min(count);
    if loc >= count || end <= loc {
        return unsafe { cf_array_create(ptr::null(), ptr::null(), 0, ptr::null()) }
            .cast_mut()
            .cast();
    }
    let items: Vec<*const c_void> = (loc..end)
        .map(|i| nsarray_object_at_index(this, ptr::null(), i) as *const c_void)
        .collect();
    unsafe {
        cf_array_create(
            ptr::null(),
            items.as_ptr(),
            items.len() as isize,
            ptr::null(),
        )
    }
    .cast_mut()
    .cast()
}

pub(crate) extern "C" fn nsdict_file_modification_date(this: Id, _cmd: Sel) -> Id {
    nsdict_object_for_key(
        this,
        ptr::null(),
        cfstring_from_str("NSFileModificationDate")
            .cast_mut()
            .cast(),
    )
}

pub(crate) extern "C" fn nsdict_file_creation_date(this: Id, _cmd: Sel) -> Id {
    nsdict_object_for_key(
        this,
        ptr::null(),
        cfstring_from_str("NSFileCreationDate").cast_mut().cast(),
    )
}

pub(crate) extern "C" fn nsdict_file_size(this: Id, _cmd: Sel) -> u64 {
    let n = nsdict_object_for_key(
        this,
        ptr::null(),
        cfstring_from_str("NSFileSize").cast_mut().cast(),
    );
    if n.is_null() {
        return 0;
    }
    let mut out: i64 = 0;
    unsafe { unloved_corefoundation::cf_number_get_value(n.cast(), 4, (&raw mut out).cast()) };
    out.max(0) as u64
}

pub(crate) fn register_nsdictionary() {
    let inst: &[(&str, usize)] = &[
        ("init", nsdict_init as *const () as usize),
        (
            "initWithCapacity:",
            nsdict_init_with_capacity as *const () as usize,
        ),
        (
            "initWithDictionary:",
            nsdict_init_with_dictionary as *const () as usize,
        ),
        (
            "initWithContentsOfFile:",
            nsdict_init_with_contents_of_file as *const () as usize,
        ),
        (
            "fileModificationDate",
            nsdict_file_modification_date as *const () as usize,
        ),
        (
            "fileCreationDate",
            nsdict_file_creation_date as *const () as usize,
        ),
        ("fileSize", nsdict_file_size as *const () as usize),
        ("count", nsdict_count as *const () as usize),
        ("objectForKey:", nsdict_object_for_key as *const () as usize),
        (
            "objectForKeyedSubscript:",
            nsdict_object_for_key as *const () as usize,
        ),
        (
            "__swift_objectForKeyedSubscript:",
            nsdict_object_for_key as *const () as usize,
        ),
        (
            "setObject:forKey:",
            nsdict_set_object_for_key as *const () as usize,
        ),
        (
            "setValue:forKey:",
            nsdict_set_value_for_key as *const () as usize,
        ),
        ("valueForKey:", nsdict_object_for_key as *const () as usize),
        (
            "setObject:forKeyedSubscript:",
            nsdict_set_object_for_key as *const () as usize,
        ),
        (
            "removeObjectForKey:",
            nsdict_remove_object_for_key as *const () as usize,
        ),
        (
            "removeAllObjects",
            nsdict_remove_all_objects as *const () as usize,
        ),
        (
            "enumerateKeysAndObjectsUsingBlock:",
            nsdict_enumerate_keys_and_objects_using_block as *const () as usize,
        ),
        ("allKeys", nsdict_all_keys as *const () as usize),
        ("retain", cf_retain_imp as *const () as usize),
        ("release", cf_release_imp as *const () as usize),
    ];
    let cls: &[(&str, usize)] = &[
        ("dictionary", nsdict_mutable as *const () as usize),
        (
            "dictionaryWithDictionary:",
            nsdict_with_dictionary as *const () as usize,
        ),
        (
            "dictionaryWithObjects:forKeys:count:",
            nsdict_with_objects_for_keys_count as *const () as usize,
        ),
        (
            "dictionaryWithContentsOfFile:",
            nsdict_with_contents_of_file as *const () as usize,
        ),
    ];
    register_native_class("NSDictionary", Some("NSObject"), 64, inst, cls);
    register_native_class("NSMutableDictionary", Some("NSDictionary"), 64, inst, cls);
    register_native_class(
        "__NSCFDictionary",
        Some("NSMutableDictionary"),
        64,
        inst,
        cls,
    );
}

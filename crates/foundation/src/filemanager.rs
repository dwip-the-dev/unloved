use super::*;

extern "C" fn nsfm_ubiquity_token(_this: Id, _cmd: Sel) -> Id {
    std::ptr::null_mut()
}

pub(crate) fn register_nsfilemanager() {
    register_native_class(
        "NSFileManager",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
            (
                "ubiquityIdentityToken",
                nsfm_ubiquity_token as *const () as usize,
            ),
            (
                "fileExistsAtPath:",
                nsfm_file_exists_at_path as *const () as usize,
            ),
            (
                "fileExistsAtPath:isDirectory:",
                nsfm_file_exists_at_path_is_dir as *const () as usize,
            ),
            (
                "attributesOfItemAtPath:error:",
                nsfm_attributes_of_item as *const () as usize,
            ),
            (
                "URLsForDirectory:inDomains:",
                nsfm_urls_for_directory as *const () as usize,
            ),
            (
                "enumeratorAtURL:includingPropertiesForKeys:options:errorHandler:",
                nsfm_enumerator_at_url as *const () as usize,
            ),
            (
                "contentsOfDirectoryAtURL:includingPropertiesForKeys:options:error:",
                nsfm_contents_of_dir_at_url as *const () as usize,
            ),
            (
                "contentsOfDirectoryAtPath:error:",
                nsfm_contents_of_dir_at_path as *const () as usize,
            ),
            (
                "createDirectoryAtURL:withIntermediateDirectories:attributes:error:",
                nsfm_create_directory_at_url as *const () as usize,
            ),
            (
                "createDirectoryAtPath:withIntermediateDirectories:attributes:error:",
                nsfm_create_directory_at_path as *const () as usize,
            ),
        ],
        &[("defaultManager", nsfm_default as *const () as usize)],
    );
}

pub(crate) extern "C" fn nsfm_create_directory_at_path(
    _this: Id,
    _cmd: Sel,
    path: Id,
    _intermediate: bool,
    _attributes: Id,
    _error: *mut Id,
) -> bool {
    let Some(p) = cfstring_to_rust(path.cast()) else {
        return false;
    };
    if p.is_empty() {
        return false;
    }
    std::fs::create_dir_all(&p).is_ok()
}

pub(crate) extern "C" fn nsfm_create_directory_at_url(
    _this: Id,
    _cmd: Sel,
    url: Id,
    intermediate: bool,
    attributes: Id,
    error: *mut Id,
) -> bool {
    let path = url::nsurl_path(url, ptr::null());
    if std::env::var_os("UNLOVED_TRACE_STRINGS").is_some() {
        eprintln!(
            "[CREATE_DIR_URL] {}",
            cfstring_to_rust(path.cast()).unwrap_or_default()
        );
    }
    nsfm_create_directory_at_path(
        ptr::null_mut(),
        ptr::null(),
        path,
        intermediate,
        attributes,
        error,
    )
}

pub(crate) extern "C" fn nsfm_contents_of_dir_at_url(
    _this: Id,
    _cmd: Sel,
    url: Id,
    _keys: Id,
    options: usize,
    _error: *mut Id,
) -> Id {
    let arr = cf_array_create_mutable(ptr::null(), 0, ptr::null());
    let path_cf = url::nsurl_path(url, ptr::null());
    let Some(dir) = cfstring_to_rust(path_cf.cast()) else {
        return arr.cast();
    };
    let skip_hidden = (options & 4) != 0;
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            if skip_hidden && name.to_string_lossy().starts_with('.') {
                continue;
            }
            let p = entry.path();
            let p_str = p.to_string_lossy();
            let p_cf = cfstring_from_str(&p_str);
            let is_dir = p.is_dir();
            let child_url = unloved_corefoundation::cf_url_create_with_file_system_path(
                ptr::null(),
                p_cf,
                0,
                u8::from(is_dir),
            );
            if !child_url.is_null() {
                cf_array_append_value(arr, child_url.cast());
                cf_release(child_url.cast());
            }
            cf_release(p_cf.cast());
        }
    }
    arr.cast()
}

pub(crate) extern "C" fn nsfm_contents_of_dir_at_path(
    _this: Id,
    _cmd: Sel,
    path: Id,
    _error: *mut Id,
) -> Id {
    let arr = cf_array_create_mutable(ptr::null(), 0, ptr::null());
    let Some(dir) = cfstring_to_rust(path.cast()) else {
        return arr.cast();
    };
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let s_cf = cfstring_from_str(&name);
            cf_array_append_value(arr, s_cf.cast());
            cf_release(s_cf.cast());
        }
    }
    arr.cast()
}

pub(crate) extern "C" fn nsautoreleasepool_init(this: Id, _cmd: Sel) -> Id {
    objc_autorelease_pool_push();
    this
}

pub(crate) extern "C" fn nsautoreleasepool_drain(_this: Id, _cmd: Sel) {
    objc_autorelease_pool_pop(1 as *mut _);
}

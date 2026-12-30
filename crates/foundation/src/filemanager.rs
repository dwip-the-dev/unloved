use super::*;

pub(crate) fn register_nsfilemanager() {
    register_native_class(
        "NSFileManager",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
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

pub(crate) extern "C" fn nsautoreleasepool_init(this: Id, _cmd: Sel) -> Id {
    objc_autorelease_pool_push();
    this
}

pub(crate) extern "C" fn nsautoreleasepool_drain(_this: Id, _cmd: Sel) {
    objc_autorelease_pool_pop(1 as *mut _);
}

use super::*;

pub(crate) extern "C" fn nsprocessinfo_process_info(cls: Id, _cmd: Sel) -> Id {
    unloved_objc::objc_alloc_instance(cls.cast())
}

pub(crate) extern "C" fn nsprocessinfo_system_uptime(_this: Id, _cmd: Sel) -> f64 {
    std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok())
        .unwrap_or(0.0)
}

pub(crate) extern "C" fn nsprocessinfo_proc_count(_this: Id, _cmd: Sel) -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
}

pub(crate) extern "C" fn nsprocessinfo_os_ver(_this: Id, _cmd: Sel) -> Id {
    cfstring_from_str("macOS 14.0 (Unloved Linux)")
        .cast_mut()
        .cast()
}

pub(crate) extern "C" fn nsprocessinfo_arguments(_this: Id, _cmd: Sel) -> Id {
    static ARGS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *ARGS.get_or_init(|| {
        let args: Vec<*const std::ffi::c_void> =
            std::env::args().map(|a| cfstring_from_str(&a)).collect();
        (unsafe { cf_array_create(ptr::null(), args.as_ptr(), args.len() as isize, ptr::null()) })
            as usize
    }) as Id
}

#[repr(C)]
pub(crate) struct NSOperatingSystemVersion {
    major: isize,
    minor: isize,
    patch: isize,
}

pub(crate) extern "C" fn nsprocessinfo_operating_system_version(
    _this: Id,
    _cmd: Sel,
) -> NSOperatingSystemVersion {
    NSOperatingSystemVersion {
        major: 14,
        minor: 5,
        patch: 0,
    }
}

pub(crate) extern "C" fn nsprocessinfo_is_os_at_least(
    _this: Id,
    _cmd: Sel,
    ver: NSOperatingSystemVersion,
) -> bool {
    (14, 5, 0) >= (ver.major, ver.minor, ver.patch)
}

pub(crate) extern "C" fn nsprocessinfo_environment(_this: Id, _cmd: Sel) -> Id {
    let dict = cf_dictionary_create_mutable(ptr::null(), 0, ptr::null(), ptr::null());
    for (k, v) in std::env::vars() {
        let kr = cfstring_from_str(&k);
        let vr = cfstring_from_str(&v);
        cf_dictionary_set_value(dict, kr.cast(), vr.cast());
    }
    dict.cast()
}

extern "C" fn nsprocessinfo_noop_void(_this: Id, _cmd: Sel) {}
extern "C" fn nsprocessinfo_noop_id(_this: Id, _cmd: Sel, _arg: Id) {}
extern "C" fn nsprocessinfo_begin_activity(_this: Id, _cmd: Sel, _opts: u64, _reason: Id) -> Id {
    let cls = unsafe { unloved_objc::objc_get_class(c"NSObject".as_ptr()) };
    unloved_objc::objc_alloc_instance(cls)
}
extern "C" fn nsprocessinfo_perform_activity(
    _this: Id,
    _cmd: Sel,
    _opts: u64,
    _reason: Id,
    block: Id,
) {
    if !block.is_null() {
        #[repr(C)]
        struct BlockLiteral {
            _isa: *const std::ffi::c_void,
            _flags: i32,
            _reserved: i32,
            invoke: *const std::ffi::c_void,
        }
        unsafe {
            let invoke = (*(block as *const BlockLiteral)).invoke;
            if !invoke.is_null() {
                let f: extern "C" fn(Id) = std::mem::transmute(invoke);
                f(block);
            }
        }
    }
}

pub(crate) fn register_nsprocessinfo() {
    register_native_class(
        "NSProcessInfo",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
            (
                "processorCount",
                nsprocessinfo_proc_count as *const () as usize,
            ),
            (
                "activeProcessorCount",
                nsprocessinfo_proc_count as *const () as usize,
            ),
            (
                "systemUptime",
                nsprocessinfo_system_uptime as *const () as usize,
            ),
            (
                "operatingSystemVersion",
                nsprocessinfo_operating_system_version as *const () as usize,
            ),
            (
                "operatingSystemVersionString",
                nsprocessinfo_os_ver as *const () as usize,
            ),
            (
                "isOperatingSystemAtLeastVersion:",
                nsprocessinfo_is_os_at_least as *const () as usize,
            ),
            (
                "environment",
                nsprocessinfo_environment as *const () as usize,
            ),
            ("arguments", nsprocessinfo_arguments as *const () as usize),
            (
                "enableSuddenTermination",
                nsprocessinfo_noop_void as *const () as usize,
            ),
            (
                "disableSuddenTermination",
                nsprocessinfo_noop_void as *const () as usize,
            ),
            (
                "enableAutomaticTermination:",
                nsprocessinfo_noop_id as *const () as usize,
            ),
            (
                "disableAutomaticTermination:",
                nsprocessinfo_noop_id as *const () as usize,
            ),
            (
                "beginActivityWithOptions:reason:",
                nsprocessinfo_begin_activity as *const () as usize,
            ),
            ("endActivity:", nsprocessinfo_noop_id as *const () as usize),
            (
                "performActivityWithOptions:reason:usingBlock:",
                nsprocessinfo_perform_activity as *const () as usize,
            ),
        ],
        &[(
            "processInfo",
            nsprocessinfo_process_info as *const () as usize,
        )],
    );
}

pub(crate) extern "C" fn nsfm_default(cls: Id, _cmd: Sel) -> Id {
    unloved_objc::objc_alloc_instance(cls.cast())
}

pub(crate) extern "C" fn nsfm_file_exists_at_path(_this: Id, _cmd: Sel, path: Id) -> bool {
    let Some(p) = cfstring_to_rust(path.cast()) else {
        return false;
    };
    std::path::Path::new(&p).exists()
}

pub(crate) extern "C" fn nsfm_file_exists_at_path_is_dir(
    _this: Id,
    _cmd: Sel,
    path: Id,
    is_dir: *mut bool,
) -> bool {
    let Some(p) = cfstring_to_rust(path.cast()) else {
        return false;
    };
    let pb = std::path::Path::new(&p);
    let exists = pb.exists();
    if exists && !is_dir.is_null() {
        // SAFETY: caller provides a writable BOOL*.
        unsafe { *is_dir = pb.is_dir() };
    }
    exists
}

fn resolve_search_path_directory(directory: usize) -> std::path::PathBuf {
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    match directory {
        9 => home.join("Documents"),
        12 => home.join("Desktop"),
        13 => std::env::var_os("XDG_CACHE_HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| home.join(".cache")),
        14 => std::env::var_os("XDG_DATA_HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| home.join(".local/share")),
        15 => std::env::var_os("XDG_DOWNLOAD_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| home.join("Downloads")),
        18 => home.join("Videos"),
        19 => home.join("Music"),
        20 => home.join("Pictures"),
        36 => std::env::temp_dir(),
        _ => std::env::temp_dir(),
    }
}

/// Implements Foundation's `NSSearchPathForDirectoriesInDomains`.
pub extern "C" fn foundation_search_path_for_directories_in_domains(
    directory: usize,
    _domain_mask: usize,
    expand_tilde: bool,
) -> Id {
    let path = resolve_search_path_directory(directory);
    let _ = std::fs::create_dir_all(&path);
    let text = if !expand_tilde {
        if let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) {
            if let Ok(rel) = path.strip_prefix(&home) {
                format!("~/{}", rel.to_string_lossy())
            } else {
                path.to_string_lossy().into_owned()
            }
        } else {
            path.to_string_lossy().into_owned()
        }
    } else {
        path.to_string_lossy().into_owned()
    };
    let item = cfstring_from_str(&text);
    unsafe { cf_array_create(ptr::null(), &raw const item, 1, ptr::null()) }
        .cast_mut()
        .cast()
}

/// Implements Foundation's `NSHomeDirectory`.
pub extern "C" fn foundation_home_directory() -> Id {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    cfstring_from_str(&home).cast_mut().cast()
}

pub(crate) extern "C" fn nsfm_urls_for_directory(
    _this: Id,
    _cmd: Sel,
    directory: usize,
    _domains: usize,
) -> Id {
    if std::env::var_os("UNLOVED_TRACE_STRINGS").is_some() {
        eprintln!("[URLS_FOR_DIR] directory={directory} domains={_domains}");
    }
    // Darwin NSSearchPathDirectory: NSApplicationSupportDirectory = 14,
    // NSCachesDirectory = 13, NSDocumentDirectory = 9, NSDownloadsDirectory = 15,
    // NSTemporaryDirectory = 36.
    if directory == 15 {
        let dir = resolve_search_path_directory(15);
        let _ = std::fs::create_dir_all(&dir);
        let url = unloved_corefoundation::cf_url_create_with_file_system_path(
            ptr::null(),
            cfstring_from_str(&dir.to_string_lossy()),
            0,
            0,
        );
        let items: [*const std::ffi::c_void; 1] = [url];
        return unsafe { cf_array_create(ptr::null(), items.as_ptr(), 1, ptr::null()) }
            .cast_mut()
            .cast();
    }
    let base = match directory {
        13 => std::env::var_os("XDG_CACHE_HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::env::var_os("HOME")
                    .map(|h| std::path::PathBuf::from(h).join(".cache"))
                    .unwrap_or_else(std::env::temp_dir)
            }),
        5 | 14 | 23 => std::env::var_os("XDG_DATA_HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::env::var_os("HOME")
                    .map(|h| std::path::PathBuf::from(h).join(".local/share"))
                    .unwrap_or_else(std::env::temp_dir)
            }),
        9 => std::env::var_os("HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir),
        12 => std::env::var_os("HOME")
            .map(|h| std::path::PathBuf::from(h).join("Desktop"))
            .unwrap_or_else(std::env::temp_dir),
        17 => std::env::var_os("HOME")
            .map(|h| std::path::PathBuf::from(h).join("Videos"))
            .unwrap_or_else(std::env::temp_dir),
        18 => std::env::var_os("HOME")
            .map(|h| std::path::PathBuf::from(h).join("Music"))
            .unwrap_or_else(std::env::temp_dir),
        19 => std::env::var_os("HOME")
            .map(|h| std::path::PathBuf::from(h).join("Pictures"))
            .unwrap_or_else(std::env::temp_dir),
        _ => std::env::temp_dir(),
    };
    let app_id = cfstring_to_rust(unloved_corefoundation::cf_bundle_get_identifier(
        unloved_corefoundation::cf_bundle_get_main_bundle(),
    ))
    .filter(|s| !s.is_empty())
    .unwrap_or_else(|| "Unloved".to_string());
    let dir = base.join(app_id);
    let _ = std::fs::create_dir_all(&dir);
    let url = unloved_corefoundation::cf_url_create_with_file_system_path(
        ptr::null(),
        cfstring_from_str(&dir.to_string_lossy()),
        0,
        0,
    );
    let items: [*const std::ffi::c_void; 1] = [url];
    unsafe { cf_array_create(ptr::null(), items.as_ptr(), 1, ptr::null()) }
        .cast_mut()
        .cast()
}

pub(crate) extern "C" fn nsfm_enumerator_at_url(
    _this: Id,
    _cmd: Sel,
    url: Id,
    _keys: Id,
    _options: usize,
    _handler: Id,
) -> Id {
    let path = url::nsurl_path(url, ptr::null());
    let Some(dir) = cfstring_to_rust(path.cast()) else {
        return nsarray_empty(ptr::null_mut(), ptr::null());
    };
    let mut urls: Vec<*const c_void> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            let s = p.to_string_lossy();
            let u = unloved_corefoundation::cf_url_create_with_file_system_path(
                ptr::null(),
                cfstring_from_str(&s),
                0,
                0,
            );
            urls.push(u);
        }
    }
    unsafe { cf_array_create(ptr::null(), urls.as_ptr(), urls.len() as isize, ptr::null()) }
        .cast_mut()
        .cast()
}

pub(crate) extern "C" fn nsfm_attributes_of_item(
    _this: Id,
    _cmd: Sel,
    path: Id,
    error: *mut Id,
) -> Id {
    if !error.is_null() {
        unsafe { *error = ptr::null_mut() };
    }
    let Some(p) = cfstring_to_rust(path.cast()) else {
        return ptr::null_mut();
    };
    let Ok(meta) = std::fs::metadata(&p) else {
        return ptr::null_mut();
    };
    let dict = cf_dictionary_create_mutable(ptr::null(), 4, ptr::null(), ptr::null());
    let size = meta.len() as i64;
    let size_num = unsafe {
        unloved_corefoundation::cf_number_create(ptr::null(), 4, (&raw const size).cast())
    };
    cf_dictionary_set_value(
        dict,
        cfstring_from_str("NSFileSize").cast(),
        size_num.cast(),
    );
    if let Ok(mtime) = meta.modified() {
        if let Ok(secs) = mtime.duration_since(std::time::UNIX_EPOCH) {
            let cf_t = secs.as_secs_f64() - 978_307_200.0;
            let d = unloved_corefoundation::cf_date_create(ptr::null(), cf_t);
            cf_dictionary_set_value(
                dict,
                cfstring_from_str("NSFileModificationDate").cast(),
                d.cast(),
            );
            cf_dictionary_set_value(
                dict,
                cfstring_from_str("NSFileCreationDate").cast(),
                d.cast(),
            );
        }
    }
    dict.cast()
}

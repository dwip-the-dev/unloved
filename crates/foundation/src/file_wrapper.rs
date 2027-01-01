//! `NSFileWrapper` Foundation compatibility implementation backed by the Linux filesystem.

use super::*;
use std::path::Path;
use unloved_objc::{objc_get_class, objc_retain};

enum FileWrapperKind {
    Directory(HashMap<String, usize>),
    RegularFile(Vec<u8>),
}

struct FileWrapperState {
    kind: FileWrapperKind,
    preferred_filename: Option<String>,
    filename: Option<String>,
}

fn fw_store() -> &'static Mutex<HashMap<usize, FileWrapperState>> {
    static STORE: OnceLock<Mutex<HashMap<usize, FileWrapperState>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn make_cocoa_error(code: isize, message: &str) -> Id {
    let domain = cfstring_from_str("NSCocoaErrorDomain")
        .cast::<c_void>()
        .cast_mut();
    let msg = cfstring_from_str(message).cast::<c_void>().cast_mut();
    let user_info = cf_dictionary_create_mutable(ptr::null(), 1, ptr::null(), ptr::null());
    unsafe {
        cf_dictionary_set_value(user_info, NS_LOCALIZED_DESC as *const c_void, msg);
    }
    let res = crate::classes::nserror_with_domain(
        ptr::null_mut(),
        ptr::null(),
        domain.cast(),
        code,
        user_info.cast(),
    );
    cf_release(domain);
    cf_release(msg);
    cf_release(user_info.cast());
    res
}

fn alloc_wrapper_obj() -> Id {
    let cls = unsafe { objc_get_class(c"NSFileWrapper".as_ptr()) };
    if cls.is_null() {
        return ptr::null_mut();
    }
    unloved_objc::objc_alloc_instance(cls)
}

fn build_wrapper_from_path(path: &Path) -> std::io::Result<Id> {
    let meta = std::fs::metadata(path)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    let state = if meta.is_dir() {
        let mut children = HashMap::new();
        for entry in std::fs::read_dir(path)? {
            let entry = entry?;
            let child_path = entry.path();
            let child_name = entry.file_name().to_string_lossy().into_owned();
            if let Ok(child_obj) = build_wrapper_from_path(&child_path) {
                children.insert(child_name, child_obj as usize);
            }
        }
        FileWrapperState {
            kind: FileWrapperKind::Directory(children),
            preferred_filename: name.clone(),
            filename: name,
        }
    } else {
        let bytes = std::fs::read(path)?;
        FileWrapperState {
            kind: FileWrapperKind::RegularFile(bytes),
            preferred_filename: name.clone(),
            filename: name,
        }
    };
    let obj = alloc_wrapper_obj();
    if obj.is_null() {
        return Err(std::io::Error::other("failed to allocate NSFileWrapper"));
    }
    if let Ok(mut map) = fw_store().lock() {
        map.insert(obj as usize, state);
    }
    Ok(obj)
}

extern "C" fn nsfw_init_with_url(
    this: Id,
    _cmd: Sel,
    url: Id,
    _options: usize,
    error: *mut Id,
) -> Id {
    let path_cf = url::nsurl_path(url, ptr::null());
    let Some(path_str) = cfstring_to_rust(path_cf.cast()) else {
        if !error.is_null() {
            unsafe {
                *error = make_cocoa_error(260, "Invalid URL for NSFileWrapper");
            }
        }
        return ptr::null_mut();
    };
    let path = Path::new(&path_str);
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(e) => {
            if !error.is_null() {
                unsafe {
                    *error = make_cocoa_error(260, &format!("Failed to read {path_str}: {e}"));
                }
            }
            return ptr::null_mut();
        }
    };
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    let state = if meta.is_dir() {
        let mut children = HashMap::new();
        match std::fs::read_dir(path) {
            Ok(rd) => {
                for entry in rd.flatten() {
                    let child_path = entry.path();
                    let child_name = entry.file_name().to_string_lossy().into_owned();
                    if let Ok(child_obj) = build_wrapper_from_path(&child_path) {
                        children.insert(child_name, child_obj as usize);
                    }
                }
            }
            Err(e) => {
                if !error.is_null() {
                    unsafe {
                        *error = make_cocoa_error(256, &format!("Failed to list {path_str}: {e}"));
                    }
                }
                return ptr::null_mut();
            }
        }
        FileWrapperState {
            kind: FileWrapperKind::Directory(children),
            preferred_filename: name.clone(),
            filename: name,
        }
    } else {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                if !error.is_null() {
                    unsafe {
                        *error = make_cocoa_error(256, &format!("Failed to read {path_str}: {e}"));
                    }
                }
                return ptr::null_mut();
            }
        };
        FileWrapperState {
            kind: FileWrapperKind::RegularFile(bytes),
            preferred_filename: name.clone(),
            filename: name,
        }
    };
    if let Ok(mut map) = fw_store().lock() {
        map.insert(this as usize, state);
    }
    this
}

extern "C" fn nsfw_init_dir_with_wrappers(this: Id, _cmd: Sel, dict: Id) -> Id {
    let mut children = HashMap::new();
    if !dict.is_null() {
        let keys = crate::dictionary::nsdict_all_keys(dict, ptr::null());
        if !keys.is_null() {
            let count = cf_array_get_count(keys.cast());
            for i in 0..count {
                let k = cf_array_get_value_at_index(keys.cast(), i);
                if let Some(name) = cfstring_to_rust(k.cast()) {
                    let val: Id = cf_dictionary_get_value(dict.cast(), k).cast_mut().cast();
                    if !val.is_null() {
                        objc_retain(val);
                        children.insert(name, val as usize);
                    }
                }
            }
            cf_release(keys.cast());
        }
    }
    if let Ok(mut map) = fw_store().lock() {
        map.insert(
            this as usize,
            FileWrapperState {
                kind: FileWrapperKind::Directory(children),
                preferred_filename: None,
                filename: None,
            },
        );
    }
    this
}

extern "C" fn nsfw_init_regular_with_contents(this: Id, _cmd: Sel, data: Id) -> Id {
    let mut bytes = Vec::new();
    if !data.is_null() {
        let len = cf_data_get_length(data.cast());
        let ptr = cf_data_get_byte_ptr(data.cast());
        if len > 0 && !ptr.is_null() {
            bytes = unsafe { std::slice::from_raw_parts(ptr, len as usize) }.to_vec();
        }
    }
    if let Ok(mut map) = fw_store().lock() {
        map.insert(
            this as usize,
            FileWrapperState {
                kind: FileWrapperKind::RegularFile(bytes),
                preferred_filename: None,
                filename: None,
            },
        );
    }
    this
}

extern "C" fn nsfw_is_directory(this: Id, _cmd: Sel) -> bool {
    fw_store()
        .lock()
        .ok()
        .and_then(|m| {
            m.get(&(this as usize))
                .map(|s| matches!(s.kind, FileWrapperKind::Directory(_)))
        })
        .unwrap_or(false)
}

extern "C" fn nsfw_is_regular_file(this: Id, _cmd: Sel) -> bool {
    fw_store()
        .lock()
        .ok()
        .and_then(|m| {
            m.get(&(this as usize))
                .map(|s| matches!(s.kind, FileWrapperKind::RegularFile(_)))
        })
        .unwrap_or(false)
}

extern "C" fn nsfw_is_symlink(_this: Id, _cmd: Sel) -> bool {
    false
}

extern "C" fn nsfw_file_wrappers(this: Id, _cmd: Sel) -> Id {
    let Ok(map) = fw_store().lock() else {
        return ptr::null_mut();
    };
    let Some(state) = map.get(&(this as usize)) else {
        return ptr::null_mut();
    };
    let FileWrapperKind::Directory(children) = &state.kind else {
        return ptr::null_mut();
    };
    let dict = cf_dictionary_create_mutable(
        ptr::null(),
        children.len() as isize,
        ptr::null(),
        ptr::null(),
    );
    for (k, &v) in children {
        let ks = cfstring_from_str(k);
        cf_dictionary_set_value(dict, ks.cast(), v as *const c_void);
        cf_release(ks.cast());
    }
    dict.cast()
}

extern "C" fn nsfw_regular_file_contents(this: Id, _cmd: Sel) -> Id {
    let Ok(map) = fw_store().lock() else {
        return ptr::null_mut();
    };
    let Some(state) = map.get(&(this as usize)) else {
        return ptr::null_mut();
    };
    let FileWrapperKind::RegularFile(bytes) = &state.kind else {
        return ptr::null_mut();
    };
    unsafe { cf_data_create(ptr::null(), bytes.as_ptr(), bytes.len() as isize) }
        .cast_mut()
        .cast()
}

extern "C" fn nsfw_preferred_filename(this: Id, _cmd: Sel) -> Id {
    let name = fw_store().lock().ok().and_then(|m| {
        m.get(&(this as usize))
            .and_then(|s| s.preferred_filename.clone())
    });
    match name {
        Some(n) => cfstring_from_str(&n).cast_mut().cast(),
        None => ptr::null_mut(),
    }
}

extern "C" fn nsfw_set_preferred_filename(this: Id, _cmd: Sel, name: Id) {
    let s = cfstring_to_rust(name.cast());
    if let Ok(mut map) = fw_store().lock() {
        if let Some(st) = map.get_mut(&(this as usize)) {
            st.preferred_filename = s;
        }
    }
}

extern "C" fn nsfw_filename(this: Id, _cmd: Sel) -> Id {
    let name = fw_store().lock().ok().and_then(|m| {
        m.get(&(this as usize))
            .and_then(|s| s.filename.clone().or_else(|| s.preferred_filename.clone()))
    });
    match name {
        Some(n) => cfstring_from_str(&n).cast_mut().cast(),
        None => ptr::null_mut(),
    }
}

extern "C" fn nsfw_set_filename(this: Id, _cmd: Sel, name: Id) {
    let s = cfstring_to_rust(name.cast());
    if let Ok(mut map) = fw_store().lock() {
        if let Some(st) = map.get_mut(&(this as usize)) {
            st.filename = s;
        }
    }
}

extern "C" fn nsfw_add_file_wrapper(this: Id, _cmd: Sel, child: Id) -> Id {
    if child.is_null() {
        return ptr::null_mut();
    }
    let key = {
        let Ok(mut map) = fw_store().lock() else {
            return ptr::null_mut();
        };
        let child_name = map
            .get(&(child as usize))
            .and_then(|s| s.preferred_filename.clone().or_else(|| s.filename.clone()))
            .unwrap_or_else(|| format!("item_{:x}", child as usize));
        if let Some(parent) = map.get_mut(&(this as usize)) {
            if let FileWrapperKind::Directory(children) = &mut parent.kind {
                objc_retain(child);
                children.insert(child_name.clone(), child as usize);
            }
        }
        child_name
    };
    cfstring_from_str(&key).cast_mut().cast()
}

extern "C" fn nsfw_add_regular_file(this: Id, _cmd: Sel, data: Id, preferred_name: Id) -> Id {
    let mut bytes = Vec::new();
    if !data.is_null() {
        let len = cf_data_get_length(data.cast());
        let ptr = cf_data_get_byte_ptr(data.cast());
        if len > 0 && !ptr.is_null() {
            bytes = unsafe { std::slice::from_raw_parts(ptr, len as usize) }.to_vec();
        }
    }
    let name = cfstring_to_rust(preferred_name.cast()).unwrap_or_default();
    let child = alloc_wrapper_obj();
    if child.is_null() {
        return ptr::null_mut();
    }
    if let Ok(mut map) = fw_store().lock() {
        map.insert(
            child as usize,
            FileWrapperState {
                kind: FileWrapperKind::RegularFile(bytes),
                preferred_filename: Some(name.clone()),
                filename: Some(name.clone()),
            },
        );
        if let Some(parent) = map.get_mut(&(this as usize)) {
            if let FileWrapperKind::Directory(children) = &mut parent.kind {
                children.insert(name.clone(), child as usize);
            }
        }
    }
    cfstring_from_str(&name).cast_mut().cast()
}

extern "C" fn nsfw_remove_file_wrapper(this: Id, _cmd: Sel, child: Id) {
    if let Ok(mut map) = fw_store().lock() {
        if let Some(parent) = map.get_mut(&(this as usize)) {
            if let FileWrapperKind::Directory(children) = &mut parent.kind {
                children.retain(|_, &mut v| v != child as usize);
            }
        }
    }
}

pub(crate) fn register_nsfilewrapper() {
    register_native_class(
        "NSFileWrapper",
        Some("NSObject"),
        std::mem::size_of::<ObjcObject>(),
        &[
            (
                "initWithURL:options:error:",
                nsfw_init_with_url as *const () as usize,
            ),
            (
                "initDirectoryWithFileWrappers:",
                nsfw_init_dir_with_wrappers as *const () as usize,
            ),
            (
                "initRegularFileWithContents:",
                nsfw_init_regular_with_contents as *const () as usize,
            ),
            ("isDirectory", nsfw_is_directory as *const () as usize),
            ("isRegularFile", nsfw_is_regular_file as *const () as usize),
            ("isSymbolicLink", nsfw_is_symlink as *const () as usize),
            ("fileWrappers", nsfw_file_wrappers as *const () as usize),
            (
                "regularFileContents",
                nsfw_regular_file_contents as *const () as usize,
            ),
            (
                "preferredFilename",
                nsfw_preferred_filename as *const () as usize,
            ),
            (
                "setPreferredFilename:",
                nsfw_set_preferred_filename as *const () as usize,
            ),
            ("filename", nsfw_filename as *const () as usize),
            ("setFilename:", nsfw_set_filename as *const () as usize),
            (
                "addFileWrapper:",
                nsfw_add_file_wrapper as *const () as usize,
            ),
            (
                "addRegularFileWithContents:preferredFilename:",
                nsfw_add_regular_file as *const () as usize,
            ),
            (
                "removeFileWrapper:",
                nsfw_remove_file_wrapper as *const () as usize,
            ),
        ],
        &[],
    );
}

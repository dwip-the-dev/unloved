//! AppKit `NSOpenPanel` and `NSSavePanel` backed by native Linux dialogs
//! (`kdialog` or `zenity`).

use std::collections::HashMap;
use std::ffi::c_void;
use std::process::Command;
use std::ptr;
use std::sync::{Mutex, OnceLock};

use tracing::{info, warn};
use unloved_corefoundation::cfstring_to_rust;
use unloved_objc::msg_send::unloved_objc_msgSend;
use unloved_objc::{
    objc_alloc_instance, register_native_class, sel_register_name, Id, ObjcObject, Sel,
};

const NS_MODAL_RESPONSE_CANCEL: isize = 0;
const NS_MODAL_RESPONSE_OK: isize = 1;

#[repr(C)]
struct PanelCompletionBlock {
    isa: *mut c_void,
    flags: i32,
    reserved: i32,
    invoke: Option<unsafe extern "C" fn(*mut c_void, isize)>,
}

#[derive(Clone, Debug)]
struct PanelState {
    is_save: bool,
    allows_multiple: bool,
    can_choose_dirs: bool,
    can_choose_files: bool,
    can_create_dirs: bool,
    directory: Option<String>,
    prompt: Option<String>,
    message: Option<String>,
    name_field: Option<String>,
    selected_paths: Vec<String>,
}

impl PanelState {
    fn new(is_save: bool) -> Self {
        Self {
            is_save,
            allows_multiple: false,
            can_choose_dirs: false,
            can_choose_files: !is_save,
            can_create_dirs: is_save,
            directory: None,
            prompt: None,
            message: None,
            name_field: None,
            selected_paths: Vec::new(),
        }
    }
}

fn panels() -> &'static Mutex<HashMap<usize, PanelState>> {
    static MAP: OnceLock<Mutex<HashMap<usize, PanelState>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn with_panel<R>(this: Id, f: impl FnOnce(&mut PanelState) -> R) -> Option<R> {
    let mut map = panels().lock().ok()?;
    let st = map
        .entry(this as usize)
        .or_insert_with(|| PanelState::new(false));
    Some(f(st))
}

fn nsurl_path_string(url: Id) -> Option<String> {
    if url.is_null() {
        return None;
    }
    let cf_path = unloved_corefoundation::cf_url_copy_file_system_path(url.cast_const().cast(), 0);
    if !cf_path.is_null() {
        if let Some(s) = cfstring_to_rust(cf_path) {
            return Some(s);
        }
    }
    if let Some(s) = cfstring_to_rust(url.cast_const().cast()) {
        return Some(s);
    }
    let sel = sel_register_name(c"path".as_ptr());
    let imp = unloved_objc::objc_lookup_imp_quiet(url, sel);
    if imp == 0 {
        return None;
    }
    let send0: extern "C" fn(Id, Sel) -> Id = unsafe { std::mem::transmute(imp) };
    let path_obj = send0(url, sel);
    cfstring_to_rust(path_obj.cast_const().cast())
}

fn path_to_nsurl(path: &str) -> Id {
    let cls = unsafe { unloved_objc::objc_get_class(c"NSURL".as_ptr()) };
    if cls.is_null() {
        return ptr::null_mut();
    }
    let sel = sel_register_name(c"fileURLWithPath:".as_ptr());
    let send1: extern "C" fn(Id, Sel, Id) -> Id =
        unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
    let cf = unloved_corefoundation::cfstring_from_str(path)
        .cast_mut()
        .cast();
    send1(cls.cast(), sel, cf)
}

fn build_kdialog_args(state: &PanelState) -> Vec<String> {
    let mut args = Vec::new();
    let start_dir = state
        .directory
        .clone()
        .or_else(|| std::env::var("HOME").ok())
        .unwrap_or_else(|| ".".to_string());
    if state.is_save {
        args.push("--getsavefilename".to_string());
        if let Some(ref name) = state.name_field {
            let trimmed = start_dir.trim_end_matches('/');
            args.push(format!("{trimmed}/{name}"));
        } else {
            args.push(start_dir);
        }
    } else if state.can_choose_dirs && !state.can_choose_files {
        args.push("--getexistingdirectory".to_string());
        args.push(start_dir);
    } else {
        args.push("--getopenfilename".to_string());
        if state.allows_multiple {
            args.push("--multiple".to_string());
            args.push("--separate-output".to_string());
        }
        args.push(start_dir);
    }
    if let Some(title) = state.message.as_ref().or(state.prompt.as_ref()) {
        if !title.is_empty() {
            args.push("--title".to_string());
            args.push(title.clone());
        }
    }
    args
}

fn build_zenity_args(state: &PanelState) -> Vec<String> {
    let mut args = vec!["--file-selection".to_string()];
    if state.is_save {
        args.push("--save".to_string());
        args.push("--confirm-overwrite".to_string());
        if let Some(ref name) = state.name_field {
            args.push(format!("--filename={name}"));
        }
    } else {
        if state.can_choose_dirs && !state.can_choose_files {
            args.push("--directory".to_string());
        }
        if state.allows_multiple {
            args.push("--multiple".to_string());
            args.push("--separator=\n".to_string());
        }
        if let Some(ref dir) = state.directory {
            let trimmed = dir.trim_end_matches('/');
            args.push(format!("--filename={trimmed}/"));
        }
    }
    if let Some(ref title) = state.message.as_ref().or(state.prompt.as_ref()) {
        if !title.is_empty() {
            args.push(format!("--title={title}"));
        }
    }
    args
}

fn run_linux_file_dialog(state: &PanelState) -> Option<Vec<String>> {
    let kdialog = Command::new("kdialog")
        .args(build_kdialog_args(state))
        .output();
    let out = match kdialog {
        Ok(output) => output,
        Err(_) => match Command::new("zenity")
            .args(build_zenity_args(state))
            .output()
        {
            Ok(output) => output,
            Err(err) => {
                warn!("Neither kdialog nor zenity is available for NSOpenPanel/NSSavePanel: {err}");
                return None;
            }
        },
    };
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let paths: Vec<String> = stdout
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    if paths.is_empty() {
        None
    } else {
        info!("File panel selected {} path(s)", paths.len());
        Some(paths)
    }
}

extern "C" fn open_panel_factory(cls: Id, _cmd: Sel) -> Id {
    let obj = objc_alloc_instance(cls.cast());
    if !obj.is_null() {
        if let Ok(mut map) = panels().lock() {
            map.insert(obj as usize, PanelState::new(false));
        }
    }
    obj
}

extern "C" fn save_panel_factory(cls: Id, _cmd: Sel) -> Id {
    let obj = objc_alloc_instance(cls.cast());
    if !obj.is_null() {
        if let Ok(mut map) = panels().lock() {
            map.insert(obj as usize, PanelState::new(true));
        }
    }
    obj
}

extern "C" fn panel_init(this: Id, _cmd: Sel) -> Id {
    let _ = with_panel(this, |_| ());
    this
}

extern "C" fn panel_set_allows_multiple(this: Id, _cmd: Sel, v: bool) {
    let _ = with_panel(this, |s| s.allows_multiple = v);
}
extern "C" fn panel_set_can_choose_dirs(this: Id, _cmd: Sel, v: bool) {
    let _ = with_panel(this, |s| s.can_choose_dirs = v);
}
extern "C" fn panel_set_can_choose_files(this: Id, _cmd: Sel, v: bool) {
    let _ = with_panel(this, |s| s.can_choose_files = v);
}
extern "C" fn panel_set_can_create_dirs(this: Id, _cmd: Sel, v: bool) {
    let _ = with_panel(this, |s| s.can_create_dirs = v);
}
extern "C" fn panel_set_directory_url(this: Id, _cmd: Sel, url: Id) {
    let dir = nsurl_path_string(url);
    let _ = with_panel(this, |s| s.directory = dir);
}
extern "C" fn panel_set_prompt(this: Id, _cmd: Sel, prompt: Id) {
    let text = cfstring_to_rust(prompt.cast_const().cast());
    let _ = with_panel(this, |s| s.prompt = text);
}
extern "C" fn panel_set_message(this: Id, _cmd: Sel, msg: Id) {
    let text = cfstring_to_rust(msg.cast_const().cast());
    let _ = with_panel(this, |s| s.message = text);
}
extern "C" fn panel_set_name_field(this: Id, _cmd: Sel, name: Id) {
    let text = cfstring_to_rust(name.cast_const().cast());
    let _ = with_panel(this, |s| s.name_field = text);
}
extern "C" fn panel_noop_id(_this: Id, _cmd: Sel, _arg: Id) {}
extern "C" fn panel_noop_bool(_this: Id, _cmd: Sel, _arg: bool) {}

extern "C" fn panel_run_modal(this: Id, _cmd: Sel) -> isize {
    let snapshot = with_panel(this, |s| s.clone()).unwrap_or_else(|| PanelState::new(false));
    if let Some(paths) = run_linux_file_dialog(&snapshot) {
        let _ = with_panel(this, |s| s.selected_paths = paths);
        NS_MODAL_RESPONSE_OK
    } else {
        let _ = with_panel(this, |s| s.selected_paths.clear());
        NS_MODAL_RESPONSE_CANCEL
    }
}

extern "C" fn panel_begin_sheet_modal(
    this: Id,
    _cmd: Sel,
    _window: Id,
    completion_handler: *mut c_void,
) {
    let resp = panel_run_modal(this, ptr::null_mut());
    if !completion_handler.is_null() {
        // SAFETY: `completion_handler` is a guest Objective-C block taking `(block, NSModalResponse)`.
        let blk = unsafe { &*(completion_handler as *const PanelCompletionBlock) };
        if let Some(invoke) = blk.invoke {
            unsafe { invoke(completion_handler, resp) };
        }
    }
}

extern "C" fn panel_begin_with_handler(this: Id, cmd: Sel, completion_handler: *mut c_void) {
    panel_begin_sheet_modal(this, cmd, ptr::null_mut(), completion_handler);
}

extern "C" fn panel_url(this: Id, _cmd: Sel) -> Id {
    let first = with_panel(this, |s| s.selected_paths.first().cloned()).flatten();
    match first {
        Some(ref p) => path_to_nsurl(p),
        None => ptr::null_mut(),
    }
}

extern "C" fn panel_urls(this: Id, _cmd: Sel) -> Id {
    let paths = with_panel(this, |s| s.selected_paths.clone()).unwrap_or_default();
    let urls: Vec<*const c_void> = paths
        .iter()
        .map(|p| path_to_nsurl(p) as *const c_void)
        .filter(|p| !p.is_null())
        .collect();
    unsafe {
        unloved_corefoundation::cf_array_create(
            ptr::null(),
            urls.as_ptr(),
            urls.len() as isize,
            ptr::null(),
        )
    }
    .cast_mut()
    .cast()
}

extern "C" fn panel_description(_this: Id, _cmd: Sel) -> Id {
    unloved_corefoundation::cfstring_from_str("<NSOpenPanel>")
        .cast_mut()
        .cast()
}

/// Registers `NSSavePanel` and `NSOpenPanel` backed by native Linux dialogs.
pub fn register_file_panel_classes() {
    let obj_sz = std::mem::size_of::<ObjcObject>();
    let instance_methods: &[(&str, usize)] = &[
        ("init", panel_init as *const () as usize),
        (
            "setAllowsMultipleSelection:",
            panel_set_allows_multiple as *const () as usize,
        ),
        (
            "setCanChooseDirectories:",
            panel_set_can_choose_dirs as *const () as usize,
        ),
        (
            "setCanChooseFiles:",
            panel_set_can_choose_files as *const () as usize,
        ),
        (
            "setCanCreateDirectories:",
            panel_set_can_create_dirs as *const () as usize,
        ),
        (
            "setDirectoryURL:",
            panel_set_directory_url as *const () as usize,
        ),
        ("setPrompt:", panel_set_prompt as *const () as usize),
        ("setMessage:", panel_set_message as *const () as usize),
        (
            "setNameFieldStringValue:",
            panel_set_name_field as *const () as usize,
        ),
        (
            "setAllowedContentTypes:",
            panel_noop_id as *const () as usize,
        ),
        ("setAllowedFileTypes:", panel_noop_id as *const () as usize),
        (
            "setShowsHiddenFiles:",
            panel_noop_bool as *const () as usize,
        ),
        ("setShowsTagField:", panel_noop_bool as *const () as usize),
        ("setTitle:", panel_set_message as *const () as usize),
        ("runModal", panel_run_modal as *const () as usize),
        (
            "beginSheetModalForWindow:completionHandler:",
            panel_begin_sheet_modal as *const () as usize,
        ),
        (
            "beginWithCompletionHandler:",
            panel_begin_with_handler as *const () as usize,
        ),
        ("URL", panel_url as *const () as usize),
        ("URLs", panel_urls as *const () as usize),
        ("description", panel_description as *const () as usize),
    ];

    register_native_class(
        "NSSavePanel",
        Some("NSObject"),
        obj_sz,
        instance_methods,
        &[("savePanel", save_panel_factory as *const () as usize)],
    );
    register_native_class(
        "NSOpenPanel",
        Some("NSSavePanel"),
        obj_sz,
        instance_methods,
        &[("openPanel", open_panel_factory as *const () as usize)],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_kdialog_and_zenity_args_for_files_and_dirs() {
        let mut st = PanelState::new(false);
        st.directory = Some("/tmp".to_string());
        st.allows_multiple = true;
        let kd = build_kdialog_args(&st);
        assert!(kd.contains(&"--getopenfilename".to_string()));
        assert!(kd.contains(&"--multiple".to_string()));
        assert!(kd.contains(&"/tmp".to_string()));

        let zn = build_zenity_args(&st);
        assert!(zn.contains(&"--file-selection".to_string()));
        assert!(zn.contains(&"--multiple".to_string()));

        st.can_choose_files = false;
        st.can_choose_dirs = true;
        let kd_dir = build_kdialog_args(&st);
        assert!(kd_dir.contains(&"--getexistingdirectory".to_string()));
    }
}

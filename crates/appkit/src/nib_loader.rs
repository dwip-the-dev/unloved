//! Minimal `NIBArchive` / `Info.plist` bootstrap loader for `NSApplicationMain`.
//!
//! When a macOS `.app` bundle launches via `NSApplicationMain`, AppKit loads
//! the bundle's main nib (`NSMainNibFile`, typically `Base.lproj/MainMenu.nib`),
//! instantiates the realized `AppDelegate` and custom `NSWindow` subclasses,
//! wires `[NSApp setDelegate:]`, and invokes `awakeFromNib`.

use std::ffi::CString;
use std::path::PathBuf;
use std::ptr;

use tracing::{info, warn};
use unloved_corefoundation::{
    cf_bundle_copy_bundle_url, cf_bundle_get_main_bundle, cf_url_copy_file_system_path,
    cfstring_to_rust,
};
use unloved_objc::msg_send::unloved_objc_msgSend;
use unloved_objc::{
    class_get_superclass, objc_alloc_instance, objc_get_class, sel_register_name, Id, ObjcClass,
    Sel,
};

fn main_bundle_dir() -> Option<PathBuf> {
    let bundle = cf_bundle_get_main_bundle();
    if bundle.is_null() {
        return None;
    }
    let url = cf_bundle_copy_bundle_url(bundle);
    if url.is_null() {
        return None;
    }
    let path_cf = cf_url_copy_file_system_path(url, 0);
    let path_str = cfstring_to_rust(path_cf)?;
    let p = PathBuf::from(path_str);
    if p.extension().and_then(|e| e.to_str()) == Some("app") {
        Some(p)
    } else {
        None
    }
}

fn extract_plist_string(xml: &str, key: &str) -> Option<String> {
    let needle = format!("<key>{key}</key>");
    let start = xml.find(&needle)? + needle.len();
    let rest = &xml[start..];
    let s_open = rest.find("<string>")? + "<string>".len();
    let s_close = rest[s_open..].find("</string>")?;
    Some(rest[s_open..s_open + s_close].trim().to_string())
}

fn is_ascii_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn extract_nib_class_candidates(bytes: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if is_ascii_ident_byte(bytes[i]) {
            let start = i;
            while i < bytes.len() && is_ascii_ident_byte(bytes[i]) {
                i += 1;
            }
            if i - start >= 4 && i - start <= 128 {
                if let Ok(s) = std::str::from_utf8(&bytes[start..i]) {
                    if !out.iter().any(|existing: &String| existing == s) {
                        out.push(s.to_string());
                    }
                }
            }
        } else {
            i += 1;
        }
    }
    out
}

fn class_inherits_from(mut cls: *mut ObjcClass, target_name: &str) -> bool {
    let target = unsafe { objc_get_class(CString::new(target_name).unwrap().as_ptr()) };
    if target.is_null() {
        return false;
    }
    for _ in 0..16 {
        if cls.is_null() {
            return false;
        }
        if cls == target {
            return true;
        }
        cls = class_get_superclass(cls);
    }
    false
}

/// Discovers bundle title, delegate, and main window from `Info.plist` / `MainMenu.nib`.
pub fn load_main_nib_if_present(app: Id) -> Option<String> {
    let bundle = main_bundle_dir()?;
    let info_plist = std::fs::read_to_string(bundle.join("Contents/Info.plist")).ok()?;
    let title = extract_plist_string(&info_plist, "CFBundleDisplayName")
        .or_else(|| extract_plist_string(&info_plist, "CFBundleName"));
    let nib_name =
        extract_plist_string(&info_plist, "NSMainNibFile").unwrap_or_else(|| "MainMenu".into());

    let nib_candidates = [
        bundle.join(format!("Contents/Resources/Base.lproj/{nib_name}.nib")),
        bundle.join(format!("Contents/Resources/{nib_name}.nib")),
    ];
    let Some(nib_path) = nib_candidates.into_iter().find(|p| p.is_file()) else {
        return title;
    };
    let Ok(nib_bytes) = std::fs::read(&nib_path) else {
        return title;
    };
    if !nib_bytes.starts_with(b"NIBArchive") {
        return title;
    }

    info!("Inspecting main NIBArchive: {}", nib_path.display());
    let send0: extern "C" fn(Id, Sel) -> Id =
        unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
    let send1: extern "C" fn(Id, Sel, Id) =
        unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
    let send_init_win: extern "C" fn(
        Id,
        Sel,
        unloved_coregraphics::CGRect,
        usize,
        usize,
        bool,
    ) -> Id = unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };

    let mut delegate_class: Option<(String, *mut ObjcClass)> = None;
    let mut window_class: Option<(String, *mut ObjcClass)> = None;

    for sym in extract_nib_class_candidates(&nib_bytes) {
        if sym == "NSObject"
            || sym == "NSApplication"
            || sym == "NSWindow"
            || sym == "NSMenu"
            || sym == "NSMenuItem"
            || sym == "NSView"
            || sym.starts_with("NS")
        {
            continue;
        }
        let Ok(cname) = CString::new(sym.as_str()) else {
            continue;
        };
        let cls = unsafe { objc_get_class(cname.as_ptr()) };
        if cls.is_null() {
            continue;
        }

        if delegate_class.is_none() && (sym.contains("AppDelegate") || sym.ends_with("Delegate")) {
            delegate_class = Some((sym, cls));
            continue;
        }

        if window_class.is_none()
            && (class_inherits_from(cls, "NSWindow") || sym.ends_with("Window"))
        {
            window_class = Some((sym, cls));
        }
    }

    let mut instantiated_delegate: Id = ptr::null_mut();
    if let Some((sym, cls)) = delegate_class {
        info!("Instantiating NIB delegate class: {sym}");
        let obj = objc_alloc_instance(cls);
        let init_sel = sel_register_name(c"init".as_ptr());
        let inited = send0(obj, init_sel);
        let delegate = if inited.is_null() { obj } else { inited };
        let set_del = sel_register_name(c"setDelegate:".as_ptr());
        send1(app, set_del, delegate);
        instantiated_delegate = delegate;
        info!("Delegate {sym} initialized and attached to NSApp");
    } else {
        warn!(
            "No realized AppDelegate class found in {}",
            nib_path.display()
        );
    }

    if let Some((sym, cls)) = window_class {
        info!("Instantiating NIB window class: {sym}");
        let win = objc_alloc_instance(cls);
        let init_win_sel =
            sel_register_name(c"initWithContentRect:styleMask:backing:defer:".as_ptr());
        let default_rect = unloved_coregraphics::CGRect {
            origin: unloved_coregraphics::CGPoint { x: 0.0, y: 0.0 },
            size: unloved_coregraphics::CGSize {
                width: 1000.0,
                height: 700.0,
            },
        };
        let inited = send_init_win(win, init_win_sel, default_rect, 15, 2, false);
        let win_obj = if inited.is_null() { win } else { inited };
        if !instantiated_delegate.is_null() {
            for outlet_setter in [c"setMainFlutterWindow:", c"setWindow:"] {
                let sel = sel_register_name(outlet_setter.as_ptr());
                let imp = unloved_objc::unloved_objc_resolve_imp(instantiated_delegate, sel);
                if imp != 0 {
                    send1(instantiated_delegate, sel, win_obj);
                    break;
                }
            }
        }
        info!("Calling awakeFromNib on {sym}");
        let awake_sel = sel_register_name(c"awakeFromNib".as_ptr());
        let _ = send0(win_obj, awake_sel);
        info!("Calling makeKeyAndOrderFront: on {sym}");
        let front_sel = sel_register_name(c"makeKeyAndOrderFront:".as_ptr());
        send1(win_obj, front_sel, ptr::null_mut());
    }
    title
}

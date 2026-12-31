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

fn read_nib_varint(bytes: &[u8], pos: &mut usize) -> Option<usize> {
    let mut res = 0usize;
    let mut shift = 0u32;
    loop {
        let &b = bytes.get(*pos)?;
        *pos += 1;
        res |= usize::from(b & 0x7F) << shift;
        if (b & 0x80) != 0 {
            return Some(res);
        }
        shift = shift.checked_add(7)?;
        if shift > 35 {
            return None;
        }
    }
}

fn wire_nib_outlets(bytes: &[u8], delegate: Id) {
    if bytes.len() < 50 || !bytes.starts_with(b"NIBArchive") || delegate.is_null() {
        return;
    }
    let u32_at = |off: usize| -> Option<usize> {
        Some(u32::from_le_bytes(bytes.get(off..off + 4)?.try_into().ok()?) as usize)
    };
    let (
        Some(obj_cnt),
        Some(obj_off),
        Some(key_cnt),
        Some(key_off),
        Some(val_cnt),
        Some(val_off),
        Some(cls_cnt),
        Some(cls_off),
    ) = (
        u32_at(18),
        u32_at(22),
        u32_at(26),
        u32_at(30),
        u32_at(34),
        u32_at(38),
        u32_at(42),
        u32_at(46),
    )
    else {
        return;
    };

    // Parse class table
    let mut p = cls_off;
    let mut classes = Vec::with_capacity(cls_cnt.min(4096));
    for _ in 0..cls_cnt {
        let (Some(name_len), Some(extras)) = (
            read_nib_varint(bytes, &mut p),
            read_nib_varint(bytes, &mut p),
        ) else {
            return;
        };
        p = p.saturating_add(extras * 4);
        let Some(slice) = bytes.get(p..p + name_len) else {
            return;
        };
        p += name_len;
        let name = String::from_utf8_lossy(slice)
            .trim_end_matches('\0')
            .to_string();
        classes.push(name);
    }

    // Parse key table
    p = key_off;
    let mut keys = Vec::with_capacity(key_cnt.min(4096));
    for _ in 0..key_cnt {
        let Some(klen) = read_nib_varint(bytes, &mut p) else {
            return;
        };
        let Some(slice) = bytes.get(p..p + klen) else {
            return;
        };
        p += klen;
        keys.push(String::from_utf8_lossy(slice).into_owned());
    }

    // Parse objects
    p = obj_off;
    let mut objs = Vec::with_capacity(obj_cnt.min(16384));
    for _ in 0..obj_cnt {
        let (Some(cidx), Some(vs), Some(vc)) = (
            read_nib_varint(bytes, &mut p),
            read_nib_varint(bytes, &mut p),
            read_nib_varint(bytes, &mut p),
        ) else {
            return;
        };
        objs.push((cidx, vs, vc));
    }

    // Parse values (store object refs `type 10` and inline UTF-8 bytes `type 8`)
    #[derive(Clone)]
    enum Val {
        ObjRef(usize),
        Bytes(String),
        Other,
    }
    p = val_off;
    let mut vals = Vec::with_capacity(val_cnt.min(65536));
    for _ in 0..val_cnt {
        let Some(kidx) = read_nib_varint(bytes, &mut p) else {
            return;
        };
        let Some(&vtype) = bytes.get(p) else { return };
        p += 1;
        let val = match vtype {
            0 => {
                p += 1;
                Val::Other
            }
            1 => {
                p += 2;
                Val::Other
            }
            2 | 6 => {
                p += 4;
                Val::Other
            }
            3 | 7 => {
                p += 8;
                Val::Other
            }
            4 | 5 | 9 => Val::Other,
            8 => {
                let Some(blen) = read_nib_varint(bytes, &mut p) else {
                    return;
                };
                let s = bytes
                    .get(p..p + blen)
                    .map(|b| {
                        String::from_utf8_lossy(b)
                            .trim_end_matches('\0')
                            .to_string()
                    })
                    .unwrap_or_default();
                p += blen;
                Val::Bytes(s)
            }
            10 => {
                let Some(idx) = u32_at(p) else { return };
                p += 4;
                Val::ObjRef(idx)
            }
            _ => return,
        };
        vals.push((keys.get(kidx).map(String::as_str).unwrap_or(""), val));
    }

    let send1: extern "C" fn(Id, Sel, Id) =
        unsafe { std::mem::transmute(unloved_objc_msgSend as *const () as usize) };
    let menu_cls = unsafe { objc_get_class(c"NSMenu".as_ptr()) };
    if menu_cls.is_null() {
        return;
    }

    // Wire `NSNibOutletConnector` outlets that match an existing ObjC setter on `delegate`.
    for &(cidx, vs, vc) in &objs {
        if classes.get(cidx).map(String::as_str) != Some("NSNibOutletConnector") {
            continue;
        }
        let mut label_obj = None;
        let mut dest_obj = None;
        for (k, v) in vals.get(vs..vs + vc).unwrap_or(&[]) {
            if *k == "NSLabel" {
                if let Val::ObjRef(idx) = v {
                    label_obj = Some(*idx);
                }
            } else if *k == "NSDestination" {
                if let Val::ObjRef(idx) = v {
                    dest_obj = Some(*idx);
                }
            }
        }
        let (Some(l_idx), Some(d_idx)) = (label_obj, dest_obj) else {
            continue;
        };
        let Some((_, lvs, lvc)) = objs.get(l_idx) else {
            continue;
        };
        let label = vals
            .get(*lvs..*lvs + *lvc)
            .unwrap_or(&[])
            .iter()
            .find_map(|(k, v)| match (*k, v) {
                ("NS.bytes", Val::Bytes(s)) => Some(s.clone()),
                _ => None,
            });
        let Some(label) = label else { continue };
        let mut chars = label.chars();
        let Some(first) = chars.next() else { continue };
        let setter_name = format!("set{}{}:", first.to_ascii_uppercase(), chars.as_str());
        let Ok(c_setter) = CString::new(setter_name.as_str()) else {
            continue;
        };
        let sel = sel_register_name(c_setter.as_ptr());
        if unloved_objc::objc_lookup_imp_quiet(delegate, sel) == 0 {
            continue;
        }
        let dest_class_name = objs
            .get(d_idx)
            .and_then(|(dc, _, _)| classes.get(*dc))
            .map(String::as_str)
            .unwrap_or("NSMenu");
        let target_cls = CString::new(dest_class_name)
            .ok()
            .map(|c| unsafe { objc_get_class(c.as_ptr()) })
            .filter(|c| !c.is_null())
            .unwrap_or(menu_cls);
        let obj = objc_alloc_instance(target_cls);
        send1(delegate, sel, obj);
    }
}

/// Discovers bundle title, delegate, and main window from `Info.plist` / `MainMenu.nib`.
pub fn load_main_nib_if_present(app: Id) -> Option<String> {
    let bundle = main_bundle_dir()?;
    let info_plist = std::fs::read_to_string(bundle.join("Contents/Info.plist")).ok()?;
    let title = extract_plist_string(&info_plist, "CFBundleDisplayName")
        .or_else(|| extract_plist_string(&info_plist, "CFBundleName"));
    let nib_name =
        extract_plist_string(&info_plist, "NSMainNibFile").unwrap_or_else(|| "MainMenu".into());
    let sb_name = extract_plist_string(&info_plist, "NSMainStoryboardFile");

    let mut nib_candidates = vec![
        bundle.join(format!("Contents/Resources/Base.lproj/{nib_name}.nib")),
        bundle.join(format!("Contents/Resources/{nib_name}.nib")),
    ];
    if let Some(sb) = sb_name {
        nib_candidates.push(bundle.join(format!(
            "Contents/Resources/Base.lproj/{sb}.storyboardc/MainMenu.nib"
        )));
        nib_candidates
            .push(bundle.join(format!("Contents/Resources/{sb}.storyboardc/MainMenu.nib")));
    }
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
        wire_nib_outlets(&nib_bytes, delegate);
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

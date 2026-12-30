use super::*;

// ---- NSURL, NSBundle, NSProcessInfo, NSFileManager, NSAutoreleasePool, NSRunLoop ----

pub(crate) extern "C" fn nsurl_file_url_with_path(_cls: Id, _cmd: Sel, path: Id) -> Id {
    unloved_corefoundation::cf_url_create_with_file_system_path(ptr::null(), path.cast(), 0, 0)
        .cast_mut()
        .cast()
}

pub(crate) extern "C" fn nsurl_path(this: Id, _cmd: Sel) -> Id {
    unloved_corefoundation::cf_url_copy_file_system_path(this.cast(), 0)
        .cast_mut()
        .cast()
}

static NSURL_CSTR_CACHE: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<usize, std::ffi::CString>>,
> = std::sync::OnceLock::new();

pub(crate) extern "C" fn nsurl_file_system_representation(this: Id, _cmd: Sel) -> *const c_char {
    let path = nsurl_path(this, ptr::null());
    let Some(s) = cfstring_to_rust(path.cast()) else {
        return c"".as_ptr();
    };
    let cache =
        NSURL_CSTR_CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let mut map = cache.lock().unwrap();
    map.entry(this as usize)
        .or_insert_with(|| {
            std::ffi::CString::new(s).unwrap_or_else(|_| std::ffi::CString::new("").unwrap())
        })
        .as_ptr()
}

pub(crate) extern "C" fn nsurl_path_extension(this: Id, _cmd: Sel) -> Id {
    let path = nsurl_path(this, ptr::null());
    let Some(s) = cfstring_to_rust(path.cast()) else {
        return cfstring_from_str("").cast_mut().cast();
    };
    let last = s.rsplit('/').next().unwrap_or(&s);
    let ext = last.rsplit_once('.').map_or("", |(_, e)| e);
    cfstring_from_str(ext).cast_mut().cast()
}

pub(crate) extern "C" fn nsurl_appending_path_component(this: Id, _cmd: Sel, component: Id) -> Id {
    let base_obj = nsurl_path(this, ptr::null());
    let base = cfstring_to_rust(base_obj.cast()).unwrap_or_default();
    let comp = cfstring_to_rust(component.cast()).unwrap_or_default();
    let joined = std::path::Path::new(&base).join(comp.trim_start_matches('/'));
    let cf = cfstring_from_str(&joined.to_string_lossy());
    unloved_corefoundation::cf_url_create_with_file_system_path(ptr::null(), cf, 0, 0)
        .cast_mut()
        .cast()
}

pub(crate) extern "C" fn nsurl_appending_path_component_dir(
    this: Id,
    _cmd: Sel,
    component: Id,
    is_dir: bool,
) -> Id {
    let base_obj = nsurl_path(this, ptr::null());
    let base = cfstring_to_rust(base_obj.cast()).unwrap_or_default();
    let comp = cfstring_to_rust(component.cast()).unwrap_or_default();
    let joined = std::path::Path::new(&base).join(comp.trim_start_matches('/'));
    let cf = cfstring_from_str(&joined.to_string_lossy());
    unloved_corefoundation::cf_url_create_with_file_system_path(
        ptr::null(),
        cf,
        0,
        u8::from(is_dir),
    )
    .cast_mut()
    .cast()
}

pub(crate) fn register_nsurl() {
    register_native_class(
        "NSURL",
        Some("NSObject"),
        64,
        &[
            ("path", nsurl_path as *const () as usize),
            (
                "fileSystemRepresentation",
                nsurl_file_system_representation as *const () as usize,
            ),
            ("pathExtension", nsurl_path_extension as *const () as usize),
            (
                "URLByAppendingPathComponent:",
                nsurl_appending_path_component as *const () as usize,
            ),
            (
                "URLByAppendingPathComponent:isDirectory:",
                nsurl_appending_path_component_dir as *const () as usize,
            ),
            ("retain", cf_retain_imp as *const () as usize),
            ("release", cf_release_imp as *const () as usize),
        ],
        &[(
            "fileURLWithPath:",
            nsurl_file_url_with_path as *const () as usize,
        )],
    );
}

pub(crate) extern "C" fn nsbundle_main(_cls: Id, _cmd: Sel) -> Id {
    cf_bundle_get_main_bundle().cast_mut().cast()
}

pub(crate) extern "C" fn nsbundle_bundle_path(this: Id, _cmd: Sel) -> Id {
    match unsafe { cf_payload_ref(this.cast()) } {
        Some(CfPayload::Bundle(p)) => cfstring_from_str(&p.to_string_lossy()).cast_mut().cast(),
        _ => cfstring_from_str(".").cast_mut().cast(),
    }
}

pub(crate) extern "C" fn nsbundle_info_dictionary(this: Id, _cmd: Sel) -> Id {
    let dict = cf_dictionary_create_mutable(ptr::null(), 0, ptr::null(), ptr::null());
    let bundle_path = match unsafe { cf_payload_ref(this.cast()) } {
        Some(CfPayload::Bundle(p)) => p.clone(),
        _ => return dict.cast(),
    };
    let xml = match std::fs::read_to_string(bundle_path.join("Contents/Info.plist")) {
        Ok(s) => s,
        Err(_) => return dict.cast(),
    };
    let mut rest = xml.as_str();
    while let Some(k_start) = rest.find("<key>") {
        let after_k = &rest[k_start + "<key>".len()..];
        let Some(k_end) = after_k.find("</key>") else {
            break;
        };
        let key = after_k[..k_end].trim();
        let after_key = after_k[k_end + "</key>".len()..].trim_start();
        if let Some(s) = after_key.strip_prefix("<string>") {
            if let Some(end) = s.find("</string>") {
                let val = s[..end].trim();
                cf_dictionary_set_value(
                    dict,
                    cfstring_from_str(key).cast(),
                    cfstring_from_str(val).cast(),
                );
                rest = &s[end + "</string>".len()..];
                continue;
            }
        } else if let Some(s) = after_key.strip_prefix("<integer>") {
            if let Some(end) = s.find("</integer>") {
                if let Ok(n) = s[..end].trim().parse::<i64>() {
                    let num = unsafe {
                        unloved_corefoundation::cf_number_create(
                            ptr::null(),
                            4,
                            (&raw const n).cast(),
                        )
                    };
                    cf_dictionary_set_value(dict, cfstring_from_str(key).cast(), num);
                }
                rest = &s[end + "</integer>".len()..];
                continue;
            }
        } else if let Some(s) = after_key.strip_prefix("<true/>") {
            cf_dictionary_set_value(
                dict,
                cfstring_from_str(key).cast(),
                unloved_corefoundation::bool_singleton(true),
            );
            rest = s;
            continue;
        } else if let Some(s) = after_key.strip_prefix("<false/>") {
            cf_dictionary_set_value(
                dict,
                cfstring_from_str(key).cast(),
                unloved_corefoundation::bool_singleton(false),
            );
            rest = s;
            continue;
        }
        rest = after_key;
    }
    dict.cast()
}

pub(crate) extern "C" fn nsbundle_object_for_info_key(this: Id, _cmd: Sel, key: Id) -> Id {
    let key_str = cfstring_to_rust(key.cast()).unwrap_or_default();
    if key_str.is_empty() {
        return ptr::null_mut();
    }
    let bundle_path = match unsafe { cf_payload_ref(this.cast()) } {
        Some(CfPayload::Bundle(p)) => p.clone(),
        _ => return ptr::null_mut(),
    };
    let Ok(xml) = std::fs::read_to_string(bundle_path.join("Contents/Info.plist")) else {
        return ptr::null_mut();
    };
    let needle = format!("<key>{key_str}</key>");
    let Some(pos) = xml.find(&needle) else {
        return ptr::null_mut();
    };
    let rest = &xml[pos + needle.len()..];
    if let (Some(open), Some(close)) = (rest.find("<string>"), rest.find("</string>")) {
        let val = rest[open + "<string>".len()..close].trim();
        return cfstring_from_str(val).cast_mut().cast();
    }
    ptr::null_mut()
}

pub(crate) extern "C" fn nsbundle_path_for_resource_of_type(this: Id, _cmd: Sel, name: Id, ext: Id) -> Id {
    let Some(name) = cfstring_to_rust(name.cast()) else {
        return ptr::null_mut();
    };
    let ext = cfstring_to_rust(ext.cast()).unwrap_or_default();
    let bundle_path = match unsafe { cf_payload_ref(this.cast()) } {
        Some(CfPayload::Bundle(p)) => p.clone(),
        _ => std::path::PathBuf::from("."),
    };
    tracing::info!(
        "NSBundle pathForResource:ofType: name='{name}' ext='{ext}' bundle={}",
        bundle_path.display()
    );
    let filename = if ext.is_empty() {
        name.clone()
    } else {
        format!("{name}.{ext}")
    };
    let candidates = [
        bundle_path.join(&filename),
        bundle_path.join("Contents/Resources").join(&filename),
        bundle_path.join("Resources").join(&filename),
        bundle_path.join("Versions/A/Resources").join(&filename),
        bundle_path
            .join("Versions/Current/Resources")
            .join(&filename),
        bundle_path
            .join("Contents/Frameworks/App.framework/Resources")
            .join(&filename),
        bundle_path
            .join("Contents/Frameworks/App.framework/Versions/A/Resources")
            .join(&filename),
        bundle_path
            .join("Contents/Frameworks/FlutterMacOS.framework/Resources")
            .join(&filename),
        bundle_path
            .join("Contents/Frameworks/FlutterMacOS.framework/Versions/A/Resources")
            .join(&filename),
    ];
    for c in candidates {
        if c.exists() {
            return cfstring_from_str(&c.to_string_lossy()).cast_mut().cast();
        }
    }
    ptr::null_mut()
}

pub(crate) extern "C" fn nsbundle_image_for_resource(this: Id, _cmd: Sel, name: Id) -> Id {
    let Some(name) = cfstring_to_rust(name.cast()) else {
        return ptr::null_mut();
    };
    let bundle_path = match unsafe { cf_payload_ref(this.cast()) } {
        Some(CfPayload::Bundle(p)) => p.clone(),
        _ => std::path::PathBuf::from("."),
    };
    let exts = ["", ".png", "@2x.png", ".icns", ".tiff", ".pdf", ".jpg"];
    let dirs = [
        bundle_path.join("Contents/Resources"),
        bundle_path.join("Resources"),
        bundle_path.join("Versions/A/Resources"),
        bundle_path.join("Versions/Current/Resources"),
        bundle_path.clone(),
    ];
    let mut found = None;
    'search: for dir in &dirs {
        for ext in &exts {
            let p = dir.join(format!("{name}{ext}"));
            if p.exists() {
                found = Some(p);
                break 'search;
            }
        }
    }
    tracing::info!(
        "NSBundle imageForResource: name='{name}' found={:?}",
        found.as_ref().map(|p| p.display().to_string())
    );
    let img_cls = unsafe { unloved_objc::objc_get_class(c"NSImage".as_ptr()) };
    if img_cls.is_null() {
        return ptr::null_mut();
    }
    if let Some(path) = found {
        let img = unloved_objc::objc_alloc_instance(img_cls.cast());
        let sel = unloved_objc::sel_register_name(c"initWithContentsOfFile:".as_ptr());
        let path_str = cfstring_from_str(&path.to_string_lossy()).cast_mut().cast();
        let send: extern "C" fn(Id, Sel, Id) -> Id = unsafe {
            std::mem::transmute(unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize)
        };
        let res = send(img, sel, path_str);
        if !res.is_null() {
            return res;
        }
        return img;
    }
    // Check compiled asset catalog (`Assets.car`) for named image assets.
    for dir in &dirs {
        let car = dir.join("Assets.car");
        if car.exists() {
            if let Ok(bytes) = std::fs::read(&car) {
                if bytes.windows(name.len()).any(|w| w == name.as_bytes()) {
                    tracing::info!(
                        "NSBundle imageForResource: name='{name}' found in {}",
                        car.display()
                    );
                    let img = unloved_objc::objc_alloc_instance(img_cls.cast());
                    let sel = unloved_objc::sel_register_name(c"init".as_ptr());
                    let send: extern "C" fn(Id, Sel) -> Id = unsafe {
                        std::mem::transmute(
                            unloved_objc::msg_send::unloved_objc_msgSend as *const () as usize,
                        )
                    };
                    let res = send(img, sel);
                    return if res.is_null() { img } else { res };
                }
            }
        }
    }
    ptr::null_mut()
}

fn enclosing_bundle_dir(image_path: &str) -> Option<std::path::PathBuf> {
    let mut cur = std::path::Path::new(image_path);
    while let Some(parent) = cur.parent() {
        let ext = parent
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default();
        if matches!(ext, "framework" | "app" | "bundle" | "appex") {
            return Some(parent.to_path_buf());
        }
        cur = parent;
    }
    None
}

fn bundle_for_path(path: &std::path::Path) -> Id {
    let s = path.to_string_lossy();
    let url = unloved_corefoundation::cf_url_create_with_file_system_path(
        ptr::null(),
        cfstring_from_str(&s),
        0,
        1,
    );
    if url.is_null() {
        return nsbundle_main(ptr::null_mut(), ptr::null());
    }
    let b = unloved_corefoundation::cf_bundle_create(ptr::null(), url);
    if b.is_null() {
        nsbundle_main(ptr::null_mut(), ptr::null())
    } else {
        b.cast_mut().cast()
    }
}

pub(crate) extern "C" fn nsbundle_for_class(_cls: Id, _cmd: Sel, cls_obj: Id) -> Id {
    if !cls_obj.is_null() {
        if let Some(img) = unloved_objc::class_image_path(cls_obj.cast()) {
            if let Some(bundle_dir) = enclosing_bundle_dir(&img) {
                return bundle_for_path(&bundle_dir);
            }
        }
    }
    nsbundle_main(ptr::null_mut(), ptr::null())
}

pub(crate) extern "C" fn nsbundle_bundle_identifier(this: Id, _cmd: Sel) -> Id {
    unloved_corefoundation::cf_bundle_get_identifier(this.cast())
        .cast_mut()
        .cast()
}

pub(crate) extern "C" fn nsbundle_with_url(_cls: Id, _cmd: Sel, url: Id) -> Id {
    let path = nsurl_path(url, ptr::null());
    let p = match cfstring_to_rust(path.cast()) {
        Some(s) => std::path::PathBuf::from(s),
        None => return ptr::null_mut(),
    };
    if p.exists() {
        unloved_corefoundation::cf_bundle_create(ptr::null(), url.cast())
            .cast_mut()
            .cast()
    } else {
        ptr::null_mut()
    }
}

pub(crate) extern "C" fn nsbundle_bundle_url(this: Id, _cmd: Sel) -> Id {
    let path = nsbundle_bundle_path(this, ptr::null());
    let Some(s) = cfstring_to_rust(path.cast()) else {
        return ptr::null_mut();
    };
    unloved_corefoundation::cf_url_create_with_file_system_path(
        ptr::null(),
        cfstring_from_str(&s),
        0,
        0,
    )
    .cast_mut()
    .cast()
}

pub(crate) extern "C" fn nsbundle_private_frameworks_url(this: Id, _cmd: Sel) -> Id {
    let path = nsbundle_bundle_path(this, ptr::null());
    let Some(s) = cfstring_to_rust(path.cast()) else {
        return ptr::null_mut();
    };
    let fw = std::path::Path::new(&s).join("Contents/Frameworks");
    unloved_corefoundation::cf_url_create_with_file_system_path(
        ptr::null(),
        cfstring_from_str(&fw.to_string_lossy()),
        0,
        0,
    )
    .cast_mut()
    .cast()
}

pub(crate) extern "C" fn nsbundle_load(_this: Id, _cmd: Sel) -> bool {
    true
}

pub(crate) extern "C" fn nsbundle_is_loaded(_this: Id, _cmd: Sel) -> bool {
    true
}

pub(crate) extern "C" fn nsbundle_with_identifier(_cls: Id, _cmd: Sel, identifier: Id) -> Id {
    if let Some(want_id) = cfstring_to_rust(identifier.cast()) {
        let main = nsbundle_main(ptr::null_mut(), ptr::null());
        if let Some(CfPayload::Bundle(main_path)) = unsafe { cf_payload_ref(main.cast()) } {
            let fw_dir = main_path.join("Contents/Frameworks");
            if let Ok(entries) = std::fs::read_dir(&fw_dir) {
                for ent in entries.flatten() {
                    let p = ent.path();
                    if p.extension().and_then(|e| e.to_str()) != Some("framework") {
                        continue;
                    }
                    for plist in [
                        p.join("Versions/A/Resources/Info.plist"),
                        p.join("Resources/Info.plist"),
                    ] {
                        if let Ok(txt) = std::fs::read_to_string(&plist) {
                            if txt.contains(&format!("<string>{want_id}</string>")) {
                                return bundle_for_path(&p);
                            }
                        }
                    }
                }
            }
        }
    }
    nsbundle_main(ptr::null_mut(), ptr::null())
}

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

pub(crate) fn decode_strings_file(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    String::from_utf8_lossy(bytes).into_owned()
}

fn parse_quoted_string(chars: &[char], i: &mut usize) -> Option<String> {
    if chars.get(*i) != Some(&'"') {
        return None;
    }
    *i += 1;
    let mut out = String::new();
    while *i < chars.len() {
        let ch = chars[*i];
        *i += 1;
        if ch == '\\' {
            if let Some(&esc) = chars.get(*i) {
                *i += 1;
                match esc {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    other => out.push(other),
                }
            }
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

pub(crate) fn parse_dot_strings(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    let skip_ws_comments = |chars: &[char], i: &mut usize| {
        while *i < chars.len() {
            if chars[*i].is_whitespace() {
                *i += 1;
            } else if chars[*i] == '/' && chars.get(*i + 1) == Some(&'/') {
                *i += 2;
                while *i < chars.len() && chars[*i] != '\n' {
                    *i += 1;
                }
            } else if chars[*i] == '/' && chars.get(*i + 1) == Some(&'*') {
                *i += 2;
                while *i + 1 < chars.len() && !(chars[*i] == '*' && chars[*i + 1] == '/') {
                    *i += 1;
                }
                *i = (*i + 2).min(chars.len());
            } else {
                break;
            }
        }
    };
    while i < chars.len() {
        skip_ws_comments(&chars, &mut i);
        let Some(k) = parse_quoted_string(&chars, &mut i) else {
            i += 1;
            continue;
        };
        skip_ws_comments(&chars, &mut i);
        if chars.get(i) != Some(&'=') {
            continue;
        }
        i += 1;
        skip_ws_comments(&chars, &mut i);
        let Some(v) = parse_quoted_string(&chars, &mut i) else {
            continue;
        };
        map.insert(k, v);
        skip_ws_comments(&chars, &mut i);
        if chars.get(i) == Some(&';') {
            i += 1;
        }
    }
    map
}


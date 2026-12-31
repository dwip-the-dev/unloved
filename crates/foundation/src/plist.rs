//! Minimal XML property-list loader for `NSDictionary`/`NSArray` constructors.

use std::path::Path;

use quick_xml::events::Event;
use unloved_corefoundation::{
    cf_array_append_value, cf_array_create_mutable, cf_dictionary_create_mutable,
    cf_dictionary_set_value, cf_number_create, cfstring_from_str,
};
use unloved_objc::Id;

enum Frame {
    Dict {
        entries: Vec<(String, usize)>,
        pending_key: Option<String>,
    },
    Array {
        items: Vec<usize>,
    },
}

fn build_scalar(tag: &str, text: &str) -> usize {
    match tag {
        "string" | "data" | "date" => cfstring_from_str(text).cast_mut() as usize,
        "integer" => {
            let v = text.trim().parse::<i64>().unwrap_or(0);
            (unsafe { cf_number_create(std::ptr::null(), 4, (&raw const v).cast()) }) as usize
        }
        "real" => {
            let v = text.trim().parse::<f64>().unwrap_or(0.0);
            (unsafe { cf_number_create(std::ptr::null(), 6, (&raw const v).cast()) }) as usize
        }
        "true" => unloved_corefoundation::bool_singleton(true) as usize,
        "false" => unloved_corefoundation::bool_singleton(false) as usize,
        _ => cfstring_from_str(text).cast_mut() as usize,
    }
}

fn push_value(stack: &mut [Frame], value: usize) {
    let Some(top) = stack.last_mut() else { return };
    match top {
        Frame::Array { items } => items.push(value),
        Frame::Dict {
            entries,
            pending_key,
        } => {
            if let Some(k) = pending_key.take() {
                entries.push((k, value));
            }
        }
    }
}

fn finish_container(frame: Frame) -> usize {
    match frame {
        Frame::Dict { entries, .. } => {
            let dict = cf_dictionary_create_mutable(
                std::ptr::null(),
                entries.len() as isize,
                std::ptr::null(),
                std::ptr::null(),
            );
            for (k, v) in entries {
                let kref = cfstring_from_str(&k);
                cf_dictionary_set_value(dict, kref.cast(), v as *const std::ffi::c_void);
            }
            dict as usize
        }
        Frame::Array { items } => {
            let arr =
                cf_array_create_mutable(std::ptr::null(), items.len() as isize, std::ptr::null());
            for v in items {
                cf_array_append_value(arr, v as *const std::ffi::c_void);
            }
            arr as usize
        }
    }
}

pub fn parse_plist_file(path: &Path) -> Option<Id> {
    if let Ok(value) = plist::Value::from_file(path) {
        return plist_value_to_id(&value);
    }
    let data = std::fs::read(path).ok()?;
    let text = std::str::from_utf8(&data).ok()?;
    parse_plist_xml(text)
}

fn plist_value_to_id(value: &plist::Value) -> Option<Id> {
    match value {
        plist::Value::Array(items) => {
            let arr = unloved_corefoundation::cf_array_create_mutable(
                std::ptr::null(),
                items.len() as isize,
                std::ptr::null(),
            );
            for item in items {
                let v = plist_value_to_id(item)?;
                unloved_corefoundation::cf_array_append_value(arr, v as *const std::ffi::c_void);
            }
            Some(arr as Id)
        }
        plist::Value::Dictionary(dict) => {
            let d = unloved_corefoundation::cf_dictionary_create_mutable(
                std::ptr::null(),
                dict.len() as isize,
                std::ptr::null(),
                std::ptr::null(),
            );
            for (k, v) in dict {
                let key = unloved_corefoundation::cfstring_from_str(k);
                let val = plist_value_to_id(v)?;
                unloved_corefoundation::cf_dictionary_set_value(
                    d,
                    key.cast(),
                    val as *const std::ffi::c_void,
                );
            }
            Some(d as Id)
        }
        plist::Value::Boolean(b) => Some(unloved_corefoundation::bool_singleton(*b) as Id),
        plist::Value::Data(bytes) => {
            let data = unsafe {
                unloved_corefoundation::cf_data_create(
                    std::ptr::null(),
                    bytes.as_ptr(),
                    bytes.len() as isize,
                )
            };
            Some(data.cast_mut().cast())
        }
        plist::Value::Date(d) => Some(
            unloved_corefoundation::cfstring_from_str(&d.to_xml_format())
                .cast_mut()
                .cast(),
        ),
        plist::Value::Real(r) => {
            let v = *r;
            Some(
                unsafe {
                    unloved_corefoundation::cf_number_create(
                        std::ptr::null(),
                        6,
                        (&raw const v).cast(),
                    )
                }
                .cast_mut()
                .cast(),
            )
        }
        plist::Value::Integer(i) => {
            if let Some(v) = i.as_signed() {
                Some(
                    unsafe {
                        unloved_corefoundation::cf_number_create(
                            std::ptr::null(),
                            4,
                            (&raw const v).cast(),
                        )
                    }
                    .cast_mut()
                    .cast(),
                )
            } else if let Some(v) = i.as_unsigned() {
                let iv = v as i64;
                Some(
                    unsafe {
                        unloved_corefoundation::cf_number_create(
                            std::ptr::null(),
                            4,
                            (&raw const iv).cast(),
                        )
                    }
                    .cast_mut()
                    .cast(),
                )
            } else {
                None
            }
        }
        plist::Value::String(s) => Some(
            unloved_corefoundation::cfstring_from_str(s)
                .cast_mut()
                .cast(),
        ),
        plist::Value::Uid(u) => {
            let v = u.get() as i64;
            Some(
                unsafe {
                    unloved_corefoundation::cf_number_create(
                        std::ptr::null(),
                        4,
                        (&raw const v).cast(),
                    )
                }
                .cast_mut()
                .cast(),
            )
        }
        &_ => None,
    }
}

pub fn parse_plist_xml(xml: &str) -> Option<Id> {
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut stack: Vec<Frame> = Vec::new();
    let mut scalar_tag: Option<String> = None;
    let mut text_buf = String::new();
    let mut result: usize = 0;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                match tag.as_str() {
                    "dict" => stack.push(Frame::Dict {
                        entries: Vec::new(),
                        pending_key: None,
                    }),
                    "array" => stack.push(Frame::Array { items: Vec::new() }),
                    "key" | "string" | "integer" | "real" | "true" | "false" | "data" | "date" => {
                        scalar_tag = Some(tag);
                        text_buf.clear();
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                if tag == "true" || tag == "false" {
                    let v = build_scalar(&tag, "");
                    push_value(&mut stack, v);
                }
            }
            Ok(Event::Text(e)) => {
                if scalar_tag.is_some() {
                    let decoded = e.decode().unwrap_or_default();
                    match quick_xml::escape::unescape(&decoded) {
                        Ok(unescaped) => text_buf.push_str(&unescaped),
                        Err(_) => text_buf.push_str(&decoded),
                    }
                }
            }
            Ok(Event::End(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                if tag == "dict" || tag == "array" {
                    if let Some(frame) = stack.pop() {
                        let v = finish_container(frame);
                        if stack.is_empty() {
                            result = v;
                        } else {
                            push_value(&mut stack, v);
                        }
                    }
                } else if scalar_tag.as_deref() == Some(tag.as_str()) {
                    scalar_tag = None;
                    if tag == "key" {
                        if let Some(Frame::Dict { pending_key, .. }) = stack.last_mut() {
                            *pending_key = Some(text_buf.trim().to_string());
                        }
                    } else if tag == "true" || tag == "false" {
                        let v = build_scalar(&tag, "");
                        push_value(&mut stack, v);
                    } else {
                        let v = build_scalar(&tag, &text_buf);
                        push_value(&mut stack, v);
                    }
                    text_buf.clear();
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => return None,
            _ => {}
        }
    }
    if result != 0 {
        Some(result as Id)
    } else {
        None
    }
}

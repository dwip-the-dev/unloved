//! AppKit framework compatibility subsystem for Unloved.
//!
//! Registers `NSApplication`, `NSWindow`, `NSView`, `NSColor`, `NSBezierPath`,
//! `NSScreen`, `NSEvent`, and `NSApplicationMain` in `unloved-objc`, bridging
//! Cocoa windows and `NSView::drawRect:` directly onto Linux Wayland/X11
//! windows via `unloved-window` + `unloved-graphics` + `unloved-coregraphics`.

#![allow(clippy::not_unsafe_ptr_arg_deref)]

pub mod application;
pub mod color;
pub mod event_loop;
pub mod file_panel;
pub mod flutter_runloop;
pub mod hosting;
pub mod nib_loader;
pub mod pasteboard;
pub mod quartzcore;
pub mod state;
pub mod view;
pub mod view_renderer;
pub mod window;

pub use application::appkit_nsapplication_main;
use color::*;
use state::*;
use view::*;
use window::*;

fn launch_files_store() -> &'static Mutex<Vec<String>> {
    static STORE: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(Vec::new()))
}

/// Registers file paths passed on the CLI so `NSApplication` delivers them via
/// `application:openURLs:` after `applicationDidFinishLaunching:`.
pub fn set_launch_files(files: Vec<String>) {
    if let Ok(mut s) = launch_files_store().lock() {
        *s = files;
    }
}

pub(crate) fn take_launch_files() -> Vec<String> {
    launch_files_store()
        .lock()
        .map(|mut s| std::mem::take(&mut *s))
        .unwrap_or_default()
}

use std::collections::HashMap;
use std::ffi::{c_char, c_int};
use std::ptr;
use std::sync::{Mutex, Once, OnceLock};

use thiserror::Error;
use tracing::{info, warn};
use unloved_corefoundation::cfstring_to_rust;
use unloved_coregraphics::{
    cg_context_fill_rect, cg_context_set_rgb_fill_color, current_cg_context,
    set_current_cg_context, CGContext, CGPoint, CGRect, CGSize,
};
use unloved_foundation::ensure_foundation_initialized;
use unloved_graphics::RgbaColor;
use unloved_objc::msg_send::unloved_objc_msgSend;
use unloved_objc::{
    objc_alloc_instance, register_native_class, sel_register_name, Id, ObjcObject, Sel,
};
use unloved_window::{
    detect_display_backend, run_window_interactive, InputEvent, MouseButtonKind, WindowSpec,
};

/// Errors produced by AppKit compatibility APIs.
#[derive(Debug, Error)]
pub enum AppKitError {
    #[error("AppKit API is not yet implemented: {0}")]
    NotImplemented(&'static str),
}

pub fn ensure_appkit_initialized() {
    state::ensure_appkit_initialized();
}
#[must_use]
pub fn resolve_appkit_symbol(symbol_name: &str) -> Option<usize> {
    ensure_appkit_initialized();

    if let Some(addr) = unloved_coregraphics::resolve_coregraphics_symbol(symbol_name) {
        return Some(addr);
    }
    if let Some(addr) = unloved_foundation::resolve_foundation_symbol(symbol_name) {
        return Some(addr);
    }

    let normalized = symbol_name.strip_prefix('_').unwrap_or(symbol_name);
    if let Some(addr) = quartzcore::resolve_quartzcore_or_extended_appkit(normalized) {
        return Some(addr);
    }

    let addr: usize = match normalized {
        "NSApplicationMain" => appkit_nsapplication_main as *const () as usize,
        "NSApp" => (&raw const NS_APP) as usize,
        "NSRectFill" => {
            extern "C" fn ns_rect_fill(rect: CGRect) {
                let ctx = current_cg_context();
                if !ctx.is_null() {
                    cg_context_fill_rect(ctx, rect);
                }
            }
            ns_rect_fill as *const () as usize
        }
        _ => return None,
    };
    Some(addr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_appkit_classes_and_window_state() {
        ensure_appkit_initialized();
        let win_cls = unsafe { unloved_objc::objc_get_class(c"NSWindow".as_ptr()) };
        assert!(!win_cls.is_null());
        let app_cls = unsafe { unloved_objc::objc_get_class(c"NSApplication".as_ptr()) };
        assert!(!app_cls.is_null());
    }
}

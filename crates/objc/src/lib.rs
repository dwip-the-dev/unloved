//! Objective-C runtime compatibility subsystem for Unloved.
//!
//! Implements Apple's `x86_64` Objective-C runtime ABI: classes, metaclasses,
//! selector interning, `objc_msgSend` / `objc_msgSendSuper2` assembly dispatch,
//! reference counting / autorelease pools, and Mach-O metadata section
//! realization (`__objc_classlist`, `__objc_selrefs`, `__objc_catlist`).

pub mod abi;
pub mod foundation_runloop;
pub mod msg_send;
pub mod runtime;
pub mod swift_hooks;

use thiserror::Error;

pub use abi::{ObjcClass, ObjcObject, ObjcSuper};
pub use runtime::{
    class_add_method, class_get_name, class_get_superclass, class_image_path, is_registered_class,
    is_tracked_objc_object, objc_alloc_instance, objc_allocate_class_pair, objc_allocation_size,
    objc_autorelease, objc_autorelease_pool_pop, objc_autorelease_pool_push, objc_get_class,
    objc_get_meta_class, objc_lookup_imp_quiet, objc_register_class_pair, objc_release,
    objc_retain, object_get_class, realize_guest_objc_sections,
    realize_guest_objc_sections_with_path, register_block_runtime,
    register_external_class_superclass, register_native_class, resolve_objc_symbol, sel_get_name,
    sel_register_name, set_default_objc_vwt, set_trace_objc_thread, unloved_objc_resolve_imp, Id,
    Imp, Sel,
};

/// Errors produced by the Objective-C runtime subsystem.
#[derive(Debug, Error)]
pub enum ObjcError {
    #[error("Objective-C runtime operation is not yet implemented: {0}")]
    NotImplemented(&'static str),
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::c_char;

    extern "C" fn custom_answer(_self: Id, _cmd: Sel, x: i64, y: i64) -> i64 {
        x + y + 10
    }

    #[test]
    fn class_registration_and_msg_send_dispatch_work() {
        let cls = register_native_class(
            "TestObj",
            Some("NSObject"),
            std::mem::size_of::<ObjcObject>(),
            &[("compute:with:", custom_answer as *const () as usize)],
            &[],
        );
        assert!(!cls.is_null());

        let alloc_sel = sel_register_name(c"alloc".as_ptr());
        let init_sel = sel_register_name(c"init".as_ptr());
        let compute_sel = sel_register_name(c"compute:with:".as_ptr());
        let release_sel = sel_register_name(c"release".as_ptr());

        let msg_send_alloc: extern "C" fn(*mut ObjcClass, Sel) -> Id =
            unsafe { std::mem::transmute(msg_send::unloved_objc_msgSend as *const () as usize) };
        let msg_send_init: extern "C" fn(Id, Sel) -> Id =
            unsafe { std::mem::transmute(msg_send::unloved_objc_msgSend as *const () as usize) };
        let msg_send_compute: extern "C" fn(Id, Sel, i64, i64) -> i64 =
            unsafe { std::mem::transmute(msg_send::unloved_objc_msgSend as *const () as usize) };
        let msg_send_release: extern "C" fn(Id, Sel) =
            unsafe { std::mem::transmute(msg_send::unloved_objc_msgSend as *const () as usize) };

        let obj = msg_send_alloc(cls, alloc_sel);
        assert!(!obj.is_null());
        let obj = msg_send_init(obj, init_sel);
        assert_eq!(msg_send_compute(obj, compute_sel, 12, 20), 42);
        // Nil receiver safely returns 0.
        assert_eq!(
            msg_send_compute(std::ptr::null_mut(), compute_sel, 12, 20),
            0
        );
        msg_send_release(obj, release_sel);

        let name_ptr = class_get_name(cls);
        let name = unsafe { std::ffi::CStr::from_ptr(name_ptr as *const c_char) }
            .to_string_lossy()
            .into_owned();
        assert_eq!(name, "TestObj");
    }

    #[test]
    fn swift_objc_weak_and_associated_hooks_work() {
        let cls = register_native_class(
            "SwiftWeakTest",
            Some("NSObject"),
            std::mem::size_of::<ObjcObject>(),
            &[],
            &[],
        );
        let obj = unsafe { swift_hooks::class_create_instance(cls, 0) };
        assert!(!obj.is_null());

        let mut weak_slot: Id = std::ptr::null_mut();
        unsafe { swift_hooks::objc_init_weak(&raw mut weak_slot, obj) };
        let retained = unsafe { swift_hooks::objc_load_weak_retained(&raw mut weak_slot) };
        assert_eq!(retained, obj);
        objc_release(retained);
        unsafe { swift_hooks::objc_destroy_weak(&raw mut weak_slot) };
        assert!(weak_slot.is_null());

        let key: usize = 0x1234;
        unsafe {
            swift_hooks::objc_set_associated_object(obj, key as *const _, obj, 0);
        }
        assert_eq!(
            swift_hooks::objc_get_associated_object(obj, key as *const _),
            obj
        );
        unsafe { swift_hooks::object_dispose(obj) };
    }
}

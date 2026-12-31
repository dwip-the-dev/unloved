//! Apple Swift 5/6 runtime, ARC, value witness table, and standard overlay
//! compatibility crate (`libswiftCore.dylib`, `libswiftFoundation.dylib`,
//! `libswiftDarwin.dylib`, `libswiftCoreGraphics.dylib`, `Combine`, `SwiftUI`).

pub mod abi;
pub mod appkit_dispatch;
pub mod codable;
pub mod concurrency;
pub mod core_extra;
pub mod foundation_extra;
pub mod network_and_ui;
pub mod overlays;
pub mod stdlib_extra;
pub mod symbolic;

use std::ffi::c_void;
use std::sync::Once;

use crate::abi::{
    register_swift_object_class, swift_alloc_object, swift_begin_access,
    swift_bridge_object_release, swift_bridge_object_release_n, swift_bridge_object_retain,
    swift_bridge_object_retain_n, swift_check_metadata_state, swift_conforms_to_protocol,
    swift_dealloc_class_instance, swift_dealloc_object, swift_dealloc_partial_class_instance,
    swift_deleted_method_error, swift_dynamic_cast, swift_dynamic_cast_objc_class,
    swift_dynamic_cast_objc_class_unconditional, swift_end_access, swift_error_release,
    swift_error_retain, swift_get_foreign_type_metadata, swift_get_generic_metadata,
    swift_get_initialized_objc_class, swift_get_objc_class_from_metadata,
    swift_get_objc_class_metadata, swift_get_object_type,
    swift_get_type_by_mangled_name_in_context, swift_get_type_by_mangled_name_in_context2,
    swift_get_witness_table, swift_init_class_metadata2, swift_init_stack_object,
    swift_init_struct_metadata, swift_object_class_addr, swift_object_metaclass_addr, swift_once,
    swift_release, swift_release_n, swift_retain, swift_retain_n, swift_slow_alloc,
    swift_slow_dealloc, swift_unknown_object_release, swift_unknown_object_release_n,
    swift_unknown_object_retain, swift_unknown_object_retain_n, swift_weak_assign,
    swift_weak_copy_init, swift_weak_destroy, swift_weak_init, swift_weak_load_strong,
    swift_weak_take_strong, SWIFT_STDLIB_OPERATING_SYSTEM_VERSION, VWT_ANY, VWT_BI16, VWT_BI32,
    VWT_BI64, VWT_BI8, VWT_BOOL, VWT_BRIDGE_OBJECT, VWT_NATIVE_OBJECT, VWT_VOID,
};
use crate::overlays::resolve_overlay_symbol;

static INIT_SWIFT: Once = Once::new();

/// Ensures `_TtCs12_SwiftObject` and Swift ABI descriptors are initialized.
pub fn ensure_swift_initialized() {
    INIT_SWIFT.call_once(|| {
        unloved_objc::runtime::set_default_objc_vwt((&raw const VWT_NATIVE_OBJECT) as usize);
        register_swift_object_class();
    });
}

extern "C" fn swift_runtime_true() -> bool {
    true
}

extern "C" fn swift_unowned_init(dest: *mut usize, value: usize) -> *mut usize {
    if !dest.is_null() {
        if value != 0 {
            let _ = crate::abi::swift_retain(value as *mut c_void);
        }
        unsafe { *dest = value };
    }
    dest
}

extern "C" fn swift_unowned_destroy(dest: *mut usize) {
    if !dest.is_null() {
        unsafe { *dest = 0 };
    }
}

extern "C" fn swift_unowned_load_strong(src: *const usize) -> usize {
    if src.is_null() {
        return 0;
    }
    let val = unsafe { *src };
    if val != 0 {
        let _ = crate::abi::swift_retain(val as *mut c_void);
    }
    val
}

extern "C" fn swift_weak_copy_or_take(dest: *mut usize, src: *mut usize) -> *mut usize {
    if !dest.is_null() && !src.is_null() {
        unsafe { *dest = *src };
    }
    dest
}

extern "C" fn swift_weak_take_init(dest: *mut usize, src: *mut usize) -> *mut usize {
    if !dest.is_null() && !src.is_null() {
        unsafe {
            *dest = *src;
            *src = 0;
        }
    }
    dest
}

extern "C" fn swift_stdlib_strtof_clocale(
    nptr: *const std::ffi::c_char,
    endptr: *mut *mut std::ffi::c_char,
) -> f32 {
    if nptr.is_null() {
        return 0.0;
    }
    // SAFETY: Standard libc `strtof`.
    unsafe { libc::strtof(nptr, endptr) }
}

extern "C" fn swift_noop_runtime() {}

#[repr(C)]
struct TupleLayout2 {
    size: usize,
    stride: usize,
    flags: usize,
}

extern "C" fn swift_get_tuple_type_layout2(
    _elt0: *const c_void,
    _elt1: *const c_void,
) -> TupleLayout2 {
    TupleLayout2 {
        size: 16,
        stride: 16,
        flags: 7,
    }
}

#[must_use]
pub fn resolve_swift_symbol(symbol: &str) -> Option<usize> {
    static HOOK_INIT: std::sync::Once = std::sync::Once::new();
    HOOK_INIT.call_once(|| {
        unloved_objc::runtime::set_swift_class_init_hook(abi::ensure_swift_class_initialized);
    });
    ensure_swift_initialized();
    let normalized = symbol.strip_prefix('_').unwrap_or(symbol);

    // Strip macOS-style weak/ObjC class lookup for Swift ObjC root class.
    let addr: usize = match normalized {
        "OBJC_CLASS_$__TtCs12_SwiftObject" | "OBJC_CLASS_$_SwiftObject" => {
            swift_object_class_addr()
        }
        "OBJC_METACLASS_$__TtCs12_SwiftObject" | "OBJC_METACLASS_$_SwiftObject" => {
            swift_object_metaclass_addr()
        }

        // Core Swift runtime ARC & memory entrypoints
        "swift_slowAlloc" => swift_slow_alloc as *const () as usize,
        "swift_slowDealloc" => swift_slow_dealloc as *const () as usize,
        "swift_allocObject" => swift_alloc_object as *const () as usize,
        "swift_initStackObject" => swift_init_stack_object as *const () as usize,
        "swift_retain" => swift_retain as *const () as usize,
        "swift_retain_n" => swift_retain_n as *const () as usize,
        "swift_release" => swift_release as *const () as usize,
        "swift_release_n" => swift_release_n as *const () as usize,
        "swift_deallocObject" => swift_dealloc_object as *const () as usize,
        "swift_deallocClassInstance" => swift_dealloc_class_instance as *const () as usize,
        "swift_deallocPartialClassInstance" => {
            swift_dealloc_partial_class_instance as *const () as usize
        }
        "swift_bridgeObjectRetain" => swift_bridge_object_retain as *const () as usize,
        "swift_bridgeObjectRetain_n" => swift_bridge_object_retain_n as *const () as usize,
        "swift_bridgeObjectRelease" => swift_bridge_object_release as *const () as usize,
        "swift_bridgeObjectRelease_n" => swift_bridge_object_release_n as *const () as usize,
        "swift_unknownObjectRetain" => swift_unknown_object_retain as *const () as usize,
        "swift_unknownObjectRetain_n" => swift_unknown_object_retain_n as *const () as usize,
        "swift_unknownObjectRelease" => swift_unknown_object_release as *const () as usize,
        "swift_unknownObjectRelease_n" => swift_unknown_object_release_n as *const () as usize,
        "swift_weakInit" | "swift_unknownObjectWeakInit" => swift_weak_init as *const () as usize,
        "swift_weakAssign" | "swift_unknownObjectWeakAssign" => {
            swift_weak_assign as *const () as usize
        }
        "swift_weakLoadStrong" | "swift_unknownObjectWeakLoadStrong" => {
            swift_weak_load_strong as *const () as usize
        }
        "swift_weakTakeStrong" | "swift_unknownObjectWeakTakeStrong" => {
            swift_weak_take_strong as *const () as usize
        }
        "swift_weakDestroy" | "swift_unknownObjectWeakDestroy" => {
            swift_weak_destroy as *const () as usize
        }
        "swift_weakCopyInit" | "swift_unknownObjectWeakCopyInit" => {
            swift_weak_copy_init as *const () as usize
        }
        "swift_unknownObjectWeakCopyAssign" | "swift_unknownObjectWeakTakeAssign" => {
            swift_weak_copy_or_take as *const () as usize
        }
        "swift_unknownObjectWeakTakeInit" => swift_weak_take_init as *const () as usize,
        "swift_unknownObjectUnownedInit" => swift_unowned_init as *const () as usize,
        "swift_unknownObjectUnownedDestroy" => swift_unowned_destroy as *const () as usize,
        "swift_unknownObjectUnownedLoadStrong" => swift_unowned_load_strong as *const () as usize,
        "swift_deallocBox" => swift_dealloc_object as *const () as usize,
        "swift_isUniquelyReferenced_nonNull" | "swift_runtimeSupportsNoncopyableTypes" => {
            swift_runtime_true as *const () as usize
        }
        "swift_getTupleTypeLayout2" => swift_get_tuple_type_layout2 as *const () as usize,
        "swift_initEnumMetadataMultiPayload"
        | "swift_initEnumMetadataSingleCase"
        | "swift_modifyAtWritableKeyPath"
        | "swift_setAtWritableKeyPath" => swift_noop_runtime as *const () as usize,
        "swift_errorRetain" => swift_error_retain as *const () as usize,
        "swift_errorRelease" => swift_error_release as *const () as usize,
        "swift_beginAccess" => swift_begin_access as *const () as usize,
        "swift_endAccess" => swift_end_access as *const () as usize,
        "swift_once" => swift_once as *const () as usize,

        // Metadata / casting / ObjC bridge entrypoints
        "swift_getObjCClassFromMetadata" => {
            swift_get_objc_class_from_metadata as *const () as usize
        }
        "swift_getObjCClassMetadata" => swift_get_objc_class_metadata as *const () as usize,
        "swift_getInitializedObjCClass" => swift_get_initialized_objc_class as *const () as usize,
        "swift_getObjectType" => swift_get_object_type as *const () as usize,
        "swift_getForeignTypeMetadata" => swift_get_foreign_type_metadata as *const () as usize,
        "swift_getWitnessTable" => swift_get_witness_table as *const () as usize,
        "swift_conformsToProtocol" | "swift_conformsToProtocol2" => {
            swift_conforms_to_protocol as *const () as usize
        }
        "swift_getTypeByMangledNameInContext" => {
            swift_get_type_by_mangled_name_in_context as *const () as usize
        }
        "swift_getTypeByMangledNameInContext2" => {
            swift_get_type_by_mangled_name_in_context2 as *const () as usize
        }
        "swift_getGenericMetadata" => swift_get_generic_metadata as *const () as usize,
        "swift_checkMetadataState" => swift_check_metadata_state as *const () as usize,
        "swift_initStructMetadata" => swift_init_struct_metadata as *const () as usize,
        "swift_initClassMetadata2" => swift_init_class_metadata2 as *const () as usize,
        "swift_dynamicCast" => swift_dynamic_cast as *const () as usize,
        "swift_dynamicCastObjCClass" => swift_dynamic_cast_objc_class as *const () as usize,
        "swift_dynamicCastObjCClassUnconditional" => {
            swift_dynamic_cast_objc_class_unconditional as *const () as usize
        }
        "swift_deletedMethodError" => swift_deleted_method_error as *const () as usize,
        "_swift_stdlib_bridgeErrorToNSError" => {
            stdlib_extra::swift_bridge_to_objc_passthrough as *const () as usize
        }
        "_swift_stdlib_strtof_clocale" => swift_stdlib_strtof_clocale as *const () as usize,
        "_swift_stdlib_operatingSystemVersion" => {
            (&raw const SWIFT_STDLIB_OPERATING_SYSTEM_VERSION) as usize
        }

        // Core Value Witness Tables (`_$s...WV`)
        "$sBOWV" => (&raw const VWT_NATIVE_OBJECT) as usize,
        "$sBomWV" => (&raw const VWT_NATIVE_OBJECT) as usize,
        "$sBoWV" => (&raw const VWT_BRIDGE_OBJECT) as usize,
        "$sBpWV" => (&raw const VWT_BI64) as usize,
        "$sBi64_WV" => (&raw const VWT_BI64) as usize,
        "_swiftImmortalRefCount" => {
            static SWIFT_IMMORTAL_REF_COUNT: usize = usize::MAX;
            (&raw const SWIFT_IMMORTAL_REF_COUNT) as usize
        }
        "$sBi32_WV" => (&raw const VWT_BI32) as usize,
        "$sBi16_WV" => (&raw const VWT_BI16) as usize,
        "$sBi8_WV" => (&raw const VWT_BI8) as usize,
        "$sBbWV" => (&raw const VWT_BOOL) as usize,
        "$sytWV" => (&raw const VWT_VOID) as usize,
        "$sypWV" => (&raw const VWT_ANY) as usize,

        _ => {
            return resolve_overlay_symbol(normalized)
                .or_else(|| codable::resolve_codable_symbol(normalized))
                .or_else(|| stdlib_extra::resolve_extra_symbol(normalized))
                .or_else(|| network_and_ui::resolve_network_and_ui_symbol(normalized))
                .or_else(|| appkit_dispatch::resolve_appkit_dispatch_symbol(normalized))
                .or_else(|| foundation_extra::resolve_foundation_extra_symbol(normalized))
                .or_else(|| core_extra::resolve_core_extra_symbol(normalized))
                .or_else(|| concurrency::resolve_concurrency_symbol(normalized));
        }
    };
    Some(addr)
}

#[cfg(test)]
mod tests {
    use std::ffi::c_void;
    use std::sync::atomic::AtomicUsize;

    use super::*;
    use crate::overlays::{
        swift_allocate_uninitialized_array, swift_string_builtin_literal, swift_string_to_rust,
    };

    #[test]
    fn resolves_core_abi_symbols_and_runs_arc_and_string() {
        assert!(resolve_swift_symbol("_swift_allocObject").is_some());
        assert!(resolve_swift_symbol("_$sBOWV").is_some());
        assert!(resolve_swift_symbol("_$s12CoreGraphics7CGFloatVMn").is_some());
        assert!(resolve_swift_symbol("_$sSdSLsWP").is_some());
        assert!(resolve_swift_symbol("_OBJC_CLASS_$__TtCs12_SwiftObject").is_some());
        assert!(resolve_swift_symbol("__swift_FORCE_LOAD_$_swiftFoundation").is_some());

        let md = resolve_swift_symbol("_$sSiN").unwrap() as *const c_void;
        let obj = swift_alloc_object(md, 32, 7);
        assert!(!obj.is_null());
        swift_retain(obj);
        swift_release(obj);
        swift_release(obj);

        let small = swift_string_builtin_literal(b"LocalSend".as_ptr(), 9, true);
        assert_eq!(swift_string_to_rust(small), "LocalSend");

        let large_bytes = b"LocalSend compatibility test payload over 15 bytes";
        let large = swift_string_builtin_literal(large_bytes.as_ptr(), large_bytes.len(), true);
        assert_eq!(
            swift_string_to_rust(large),
            "LocalSend compatibility test payload over 15 bytes"
        );
        swift_release(large.object as *mut c_void);

        let arr = swift_allocate_uninitialized_array(4, md);
        assert!(!arr.storage.is_null());
        assert!(!arr.elements.is_null());
        swift_release(arr.storage);

        static TEST_ONCE_COUNTER: AtomicUsize = AtomicUsize::new(0);
        unsafe extern "C" fn bump(ctx: *mut c_void) {
            let ctr = unsafe { &*ctx.cast::<AtomicUsize>() };
            ctr.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
        let mut pred = AtomicUsize::new(0);
        unsafe {
            swift_once(
                &raw mut pred,
                bump,
                (&raw const TEST_ONCE_COUNTER).cast_mut().cast(),
            );
            swift_once(
                &raw mut pred,
                bump,
                (&raw const TEST_ONCE_COUNTER).cast_mut().cast(),
            );
        }
        assert_eq!(
            TEST_ONCE_COUNTER.load(std::sync::atomic::Ordering::SeqCst),
            1
        );
    }
}

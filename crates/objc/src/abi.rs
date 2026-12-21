//! Apple `x86_64` Objective-C ABI data structures (`objc4` layout).

use std::ffi::{c_char, c_void};

pub const FAST_DATA_MASK: usize = 0x0000_7fff_ffff_fff8;
pub const OBJC_TAG_MASK: usize = 1;
pub const METHOD_LIST_RELATIVE_FLAG: u32 = 0x8000_0000;

/// Base Objective-C object header (`id`).
#[repr(C)]
pub struct ObjcObject {
    pub isa: *mut ObjcClass,
}

/// Objective-C `Class` (`struct objc_class` on `x86_64`).
#[repr(C)]
pub struct ObjcClass {
    pub isa: *mut ObjcClass,
    pub superclass: *mut ObjcClass,
    pub cache_buckets: *mut c_void,
    pub cache_mask: u32,
    pub cache_occupied: u32,
    pub bits: usize,
}

/// Objective-C `struct objc_super` passed to `objc_msgSendSuper2`.
#[repr(C)]
pub struct ObjcSuper {
    pub receiver: *mut ObjcObject,
    pub super_class: *mut ObjcClass,
}

/// Read-only class metadata (`struct class_ro_t` on 64-bit Darwin).
#[repr(C)]
pub struct ClassRo {
    pub flags: u32,
    pub instance_start: u32,
    pub instance_size: u32,
    pub reserved: u32,
    pub ivar_layout: *const u8,
    pub name: *const c_char,
    pub base_methods: *const MethodList,
    pub base_protocols: *const c_void,
    pub ivars: *const IvarList,
    pub weak_ivar_layout: *const u8,
    pub base_properties: *const c_void,
}

/// Read-write class metadata (`struct class_rw_t` header on 64-bit Darwin).
#[repr(C)]
pub struct ClassRw {
    pub flags: u32,
    pub witness: u16,
    pub index: u16,
    pub ro_or_rw_ext: usize,
}

#[repr(C)]
pub struct MethodList {
    pub entsize_and_flags: u32,
    pub count: u32,
}

#[repr(C)]
pub struct MethodEntry {
    pub name: *const c_char,
    pub types: *const c_char,
    pub imp: usize,
}

#[repr(C)]
pub struct RelativeMethodEntry {
    pub name_off: i32,
    pub types_off: i32,
    pub imp_off: i32,
}

#[repr(C)]
pub struct IvarList {
    pub entsize: u32,
    pub count: u32,
}

#[repr(C)]
pub struct IvarEntry {
    pub offset: *mut u32,
    pub name: *const c_char,
    pub ty: *const c_char,
    pub alignment_raw: u32,
    pub size: u32,
}

#[repr(C)]
pub struct CategoryEntry {
    pub name: *const c_char,
    pub cls: *mut ObjcClass,
    pub instance_methods: *const MethodList,
    pub class_methods: *const MethodList,
    pub protocols: *const c_void,
    pub instance_properties: *const c_void,
}

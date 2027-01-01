//! Apple Swift 5/6 x86_64 ABI structures, ARC reference counting, value
//! witness tables, and dynamic metadata/conformance primitives.

#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::collections::HashMap;
use std::ffi::{c_char, c_void};
use std::ptr;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use unloved_objc::{
    class_get_name, objc_get_class, objc_release, objc_retain, object_get_class,
    register_native_class, sel_get_name, Id, ObjcClass, ObjcObject, Sel,
};

/// Swift `ValueWitnessFlags` bit definitions (`swift/ABI/MetadataValues.h`).
pub const VWF_ALIGNMENT_MASK: u32 = 0x0000_00FF;
pub const VWF_IS_NON_POD: u32 = 0x0001_0000;
pub const VWF_IS_NON_INLINE: u32 = 0x0002_0000;
pub const VWF_IS_NON_BITWISE_TAKABLE: u32 = 0x0010_0000;

/// Swift `MetadataKind` enumerators (`swift/ABI/MetadataValues.h`).
pub const METADATA_KIND_CLASS: usize = 0;
pub const METADATA_KIND_STRUCT: usize = 0x200;
pub const METADATA_KIND_ENUM: usize = 0x201;
pub const METADATA_KIND_OPTIONAL: usize = 0x202;
pub const METADATA_KIND_FOREIGN_CLASS: usize = 0x203;
pub const METADATA_KIND_OPAQUE: usize = 0x300;
pub const METADATA_KIND_TUPLE: usize = 0x301;
pub const METADATA_KIND_FUNCTION: usize = 0x302;
pub const METADATA_KIND_EXISTENTIAL: usize = 0x303;
pub const METADATA_KIND_OBJC_CLASS_WRAPPER: usize = 0x305;

/// Swift 5 ABI `ValueWitnessTable` (64-bit x86_64 layout).
///
/// Matches LLVM/Swift runtime layout at `include/swift/Runtime/Metadata.h`.
#[repr(C)]
pub struct ValueWitnessTable {
    pub initialize_buffer_with_copy_of_buffer: unsafe extern "C" fn(
        dest: *mut c_void,
        src: *mut c_void,
        self_md: *const c_void,
    ) -> *mut c_void,
    pub destroy: unsafe extern "C" fn(object: *mut c_void, self_md: *const c_void),
    pub initialize_with_copy: unsafe extern "C" fn(
        dest: *mut c_void,
        src: *mut c_void,
        self_md: *const c_void,
    ) -> *mut c_void,
    pub assign_with_copy: unsafe extern "C" fn(
        dest: *mut c_void,
        src: *mut c_void,
        self_md: *const c_void,
    ) -> *mut c_void,
    pub initialize_with_take: unsafe extern "C" fn(
        dest: *mut c_void,
        src: *mut c_void,
        self_md: *const c_void,
    ) -> *mut c_void,
    pub assign_with_take: unsafe extern "C" fn(
        dest: *mut c_void,
        src: *mut c_void,
        self_md: *const c_void,
    ) -> *mut c_void,
    pub get_enum_tag_single_payload: unsafe extern "C" fn(
        enum_ptr: *const c_void,
        empty_cases: u32,
        self_md: *const c_void,
    ) -> u32,
    pub store_enum_tag_single_payload: unsafe extern "C" fn(
        enum_ptr: *mut c_void,
        which_case: u32,
        empty_cases: u32,
        self_md: *const c_void,
    ),
    pub size: usize,
    pub stride: usize,
    pub flags: u32,
    pub extra_inhabitant_count: u32,
    /// `EnumValueWitnessTable` extension (+0x58, +0x60, +0x68) so callers
    /// treating a fallback type metadata as an enum never jump out-of-bounds.
    pub get_enum_tag: unsafe extern "C" fn(enum_ptr: *const c_void, self_md: *const c_void) -> u32,
    pub destructive_project_enum_data:
        unsafe extern "C" fn(enum_ptr: *mut c_void, self_md: *const c_void),
    pub destructive_inject_enum_tag:
        unsafe extern "C" fn(enum_ptr: *mut c_void, tag: u32, self_md: *const c_void),
}

// SAFETY: Function pointers and immutable metadata are thread-safe to share.
unsafe impl Sync for ValueWitnessTable {}
unsafe impl Send for ValueWitnessTable {}

#[repr(C)]
struct LeafTypeMetadata {
    vwt: *const ValueWitnessTable,
    kind: usize,
    descriptor: *const c_void,
}

unsafe impl Sync for LeafTypeMetadata {}
unsafe impl Send for LeafTypeMetadata {}

static MD_SAFE_LEAF: LeafTypeMetadata = LeafTypeMetadata {
    vwt: &raw const VWT_BI64,
    kind: METADATA_KIND_STRUCT,
    descriptor: ptr::null(),
};

/// Safe default trailing metadata matching Swift 5/6 `ClassMetadata` layout:
/// - `+0x30` (`tail[2]`): `InstanceSize = 64`, `InstanceAlignMask = 7`
/// - `+0x38` (`tail[3]`): `ClassSize = 0xA0`, `ClassAddressPoint = 0x10`
/// - `+0x68..+0x78` (`tail[9..11]`): valid generic-arg `TypeMetadata*` pointers
/// - `+0x80..+0x98` (`tail[12..15]`): valid small byte field offsets (`0x18..0x30`)
pub const SAFE_MD_TAIL: [*const c_void; 16] = [
    ptr::null(),
    ptr::null(),
    0x0000_0007_0000_0040 as *const c_void,
    0x0000_0010_0000_00a0 as *const c_void,
    ptr::null(),
    ptr::null(),
    ptr::null(),
    ptr::null(),
    (&raw const MD_SAFE_LEAF.kind).cast(),
    (&raw const MD_SAFE_LEAF.kind).cast(),
    (&raw const MD_SAFE_LEAF.kind).cast(),
    (&raw const MD_SAFE_LEAF.kind).cast(),
    0x18 as *const c_void,
    0x20 as *const c_void,
    0x28 as *const c_void,
    0x30 as *const c_void,
];

/// Swift full metadata header: `vwt` lives at `(metadata as *const usize).offset(-1)`.
#[repr(C)]
pub struct FullTypeMetadata {
    pub vwt: *const ValueWitnessTable,
    pub kind: usize,
    pub descriptor: *const c_void,
    pub extra0: usize,
    pub extra1: usize,
    pub tail: [*const c_void; 16],
}

// SAFETY: Metadata records initialized at startup are immutable and shared across threads.
unsafe impl Sync for FullTypeMetadata {}
unsafe impl Send for FullTypeMetadata {}

impl FullTypeMetadata {
    #[inline]
    pub const fn metadata_ptr(&'static self) -> *const c_void {
        (&raw const self.kind).cast::<c_void>()
    }
}

/// Swift `MetadataResponse { const Metadata *Value; MetadataState State; }`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MetadataResponse {
    pub value: *const c_void,
    pub state: usize,
}

/// Minimal Swift ABI `TypeContextDescriptor` / `ProtocolDescriptor` header (`#[repr(C)]`).
#[repr(C)]
pub struct AbiDescriptor {
    pub flags: u32,
    pub parent: i32,
    pub name_rel: i32,
    pub extra0: u32,
    pub extra1: u32,
    pub extra2: u32,
}

// SAFETY: Read-only static descriptors are safe across threads.
unsafe impl Sync for AbiDescriptor {}
unsafe impl Send for AbiDescriptor {}

/// Two-word Swift runtime heap object prefix (`HeapObject`).
///
/// Notice `inline_refcounts` uses `(strong_count << 1) | 0` for clean 1-based refcount.
#[repr(C)]
pub struct SwiftHeapObject {
    pub metadata: *const c_void,
    pub ref_counts: AtomicU64,
}

const HEAP_OBJ_TAG_BIT: usize = 0x8000_0000_0000_0000;
const BRIDGE_OBJC_BIT: usize = 0x4000_0000_0000_0000;

fn state_allocated_heap_objects() -> &'static Mutex<HashMap<usize, usize>> {
    static HEAP_MAP: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();
    HEAP_MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn swift_state() -> &'static Mutex<SwiftRuntimeState> {
    static STATE: OnceLock<Mutex<SwiftRuntimeState>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(SwiftRuntimeState {
            descriptors: HashMap::new(),
            desc_names: HashMap::new(),
            witness_tables: HashMap::new(),
            generics: HashMap::new(),
            objc_wrappers: HashMap::new(),
            swift_object_class: 0,
            swift_object_metaclass: 0,
        })
    })
}

struct SwiftRuntimeState {
    descriptors: HashMap<String, usize>,
    desc_names: HashMap<usize, String>,
    witness_tables: HashMap<String, usize>,
    generics: HashMap<(usize, usize, usize), usize>,
    objc_wrappers: HashMap<usize, usize>,
    swift_object_class: usize,
    swift_object_metaclass: usize,
}

// ---------------------------------------------------------------------------
// Value Witness operations
// ---------------------------------------------------------------------------

#[inline]
pub(crate) unsafe fn metadata_vwt(md: *const c_void) -> Option<&'static ValueWitnessTable> {
    let md_addr = md as usize;
    if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&md_addr) || (md_addr & 7) != 0 {
        return None;
    }
    let vwt_ptr = unsafe { *md.cast::<*const ValueWitnessTable>().offset(-1) };
    let vwt_addr = vwt_ptr as usize;
    if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&vwt_addr) || (vwt_addr & 7) != 0 {
        return None;
    }
    let vwt = unsafe { &*vwt_ptr };
    let copy_fn = vwt.initialize_with_copy as usize;
    let destroy_fn = vwt.destroy as usize;
    if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&copy_fn)
        || !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&destroy_fn)
    {
        return None;
    }
    Some(vwt)
}

unsafe extern "C" fn pod_init_buf_with_copy_of_buf(
    dest: *mut c_void,
    src: *mut c_void,
    md: *const c_void,
) -> *mut c_void {
    let size = unsafe { metadata_vwt(md) }.map_or(8, |v| v.size);
    let d_addr = dest as usize;
    let s_addr = src as usize;
    if (0x10000..0x0000_8000_0000_0000).contains(&d_addr)
        && (0x10000..0x0000_8000_0000_0000).contains(&s_addr)
        && size > 0
    {
        unsafe { ptr::copy_nonoverlapping(src.cast::<u8>(), dest.cast::<u8>(), size) };
    }
    dest
}

unsafe extern "C" fn enum_get_tag(enum_ptr: *const c_void, md: *const c_void) -> u32 {
    let addr = enum_ptr as usize;
    if !(0x10000..0x0000_8000_0000_0000).contains(&addr) {
        return 0;
    }
    let size = unsafe { metadata_vwt(md) }.map_or(1, |v| v.size);
    if size == 0 {
        0
    } else if size >= 4 {
        unsafe { *enum_ptr.cast::<u32>() }
    } else {
        u32::from(unsafe { *enum_ptr.cast::<u8>() })
    }
}

unsafe extern "C" fn enum_destructive_project_data(_enum_ptr: *mut c_void, _md: *const c_void) {}

unsafe extern "C" fn enum_destructive_inject_tag(
    enum_ptr: *mut c_void,
    tag: u32,
    md: *const c_void,
) {
    let addr = enum_ptr as usize;
    if !(0x10000..0x0000_8000_0000_0000).contains(&addr) {
        return;
    }
    let size = unsafe { metadata_vwt(md) }.map_or(1, |v| v.size);
    if size >= 4 {
        unsafe { *enum_ptr.cast::<u32>() = tag };
    } else if size >= 1 {
        unsafe { *enum_ptr.cast::<u8>() = tag as u8 };
    }
}

unsafe extern "C" fn pod_destroy(_object: *mut c_void, _md: *const c_void) {}

unsafe extern "C" fn pod_assign_copy(
    dest: *mut c_void,
    src: *mut c_void,
    md: *const c_void,
) -> *mut c_void {
    if dest != src {
        unsafe { pod_init_buf_with_copy_of_buf(dest, src, md) };
    }
    dest
}

unsafe extern "C" fn pod_get_enum_tag_sp(
    enum_ptr: *const c_void,
    empty_cases: u32,
    md: *const c_void,
) -> u32 {
    if empty_cases == 0 || enum_ptr.is_null() {
        return 0;
    }
    let enum_addr = enum_ptr as usize;
    if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&enum_addr) {
        return 0;
    }
    let (size, extra) =
        unsafe { metadata_vwt(md) }.map_or((8, 0), |v| (v.size, v.extra_inhabitant_count));
    if size == 0 || size > 4096 {
        return 0;
    }
    let access_len = size.saturating_add(1).max(8);
    if !is_addr_readable(enum_addr, access_len) {
        return 0;
    }
    if empty_cases > extra {
        let extra_tag = unsafe { *enum_ptr.cast::<u8>().add(size) };
        if extra_tag != 0 {
            return extra.saturating_add(u32::from(extra_tag));
        }
    }
    if size >= 8 {
        let val = unsafe { *enum_ptr.cast::<u64>() };
        if extra > 0 && val < 4096 {
            return (val as u32) + 1;
        }
        return 0;
    }
    if size == 1 {
        let val = unsafe { *enum_ptr.cast::<u8>() };
        if extra > 0 && u32::from(val) >= 256u32.saturating_sub(extra) {
            return (u32::from(val) - (256 - extra)) + 1;
        }
    }
    0
}

unsafe extern "C" fn pod_store_enum_tag_sp(
    enum_ptr: *mut c_void,
    which_case: u32,
    empty_cases: u32,
    md: *const c_void,
) {
    if empty_cases == 0 || enum_ptr.is_null() {
        return;
    }
    let enum_addr = enum_ptr as usize;
    if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&enum_addr) {
        return;
    }
    let (size, extra) =
        unsafe { metadata_vwt(md) }.map_or((8, 0), |v| (v.size, v.extra_inhabitant_count));
    if size == 0 || size > 4096 {
        return;
    }
    let access_len = size.saturating_add(1).max(8);
    if !is_addr_readable(enum_addr, access_len) {
        return;
    }
    if which_case == 0 {
        if empty_cases > extra {
            unsafe { *enum_ptr.cast::<u8>().add(size) = 0 };
        }
        return;
    }
    if which_case <= extra {
        if size >= 8 {
            unsafe { *enum_ptr.cast::<u64>() = u64::from(which_case - 1) };
        } else if size == 1 {
            let tag = (256 - extra + which_case - 1) as u8;
            unsafe { *enum_ptr.cast::<u8>() = tag };
        }
        if empty_cases > extra {
            unsafe { *enum_ptr.cast::<u8>().add(size) = 0 };
        }
    } else {
        unsafe { *enum_ptr.cast::<u8>().add(size) = (which_case - extra) as u8 };
    }
}

unsafe extern "C" fn bo_destroy(object: *mut c_void, _md: *const c_void) {
    if !object.is_null() {
        let val = unsafe { *object.cast::<*mut c_void>() };
        swift_release(val);
    }
}

unsafe extern "C" fn bo_init_copy(
    dest: *mut c_void,
    src: *mut c_void,
    _md: *const c_void,
) -> *mut c_void {
    if !dest.is_null() && !src.is_null() {
        let val = unsafe { *src.cast::<*mut c_void>() };
        swift_retain(val);
        unsafe { *dest.cast::<*mut c_void>() = val };
    }
    dest
}

unsafe extern "C" fn bo_assign_copy(
    dest: *mut c_void,
    src: *mut c_void,
    _md: *const c_void,
) -> *mut c_void {
    if dest != src && !dest.is_null() && !src.is_null() {
        let new_val = unsafe { *src.cast::<*mut c_void>() };
        let old_val = unsafe { *dest.cast::<*mut c_void>() };
        swift_retain(new_val);
        unsafe { *dest.cast::<*mut c_void>() = new_val };
        swift_release(old_val);
    }
    dest
}

unsafe extern "C" fn bo_init_take(
    dest: *mut c_void,
    src: *mut c_void,
    _md: *const c_void,
) -> *mut c_void {
    if !dest.is_null() && !src.is_null() {
        unsafe { *dest.cast::<*mut c_void>() = *src.cast::<*mut c_void>() };
    }
    dest
}

unsafe extern "C" fn bo_assign_take(
    dest: *mut c_void,
    src: *mut c_void,
    _md: *const c_void,
) -> *mut c_void {
    if dest != src && !dest.is_null() && !src.is_null() {
        let old = unsafe { *dest.cast::<*mut c_void>() };
        unsafe { *dest.cast::<*mut c_void>() = *src.cast::<*mut c_void>() };
        swift_release(old);
    }
    dest
}

unsafe extern "C" fn bridge_destroy(object: *mut c_void, _md: *const c_void) {
    if !object.is_null() {
        swift_bridge_object_release(unsafe { *object.cast::<*mut c_void>() });
    }
}

unsafe extern "C" fn bridge_init_copy(
    dest: *mut c_void,
    src: *mut c_void,
    _md: *const c_void,
) -> *mut c_void {
    if !dest.is_null() && !src.is_null() {
        let val = unsafe { *src.cast::<*mut c_void>() };
        swift_bridge_object_retain(val);
        unsafe { *dest.cast::<*mut c_void>() = val };
    }
    dest
}

unsafe extern "C" fn bridge_assign_copy(
    dest: *mut c_void,
    src: *mut c_void,
    _md: *const c_void,
) -> *mut c_void {
    if dest != src && !dest.is_null() && !src.is_null() {
        let new_val = unsafe { *src.cast::<*mut c_void>() };
        let old_val = unsafe { *dest.cast::<*mut c_void>() };
        swift_bridge_object_retain(new_val);
        unsafe { *dest.cast::<*mut c_void>() = new_val };
        swift_bridge_object_release(old_val);
    }
    dest
}

unsafe extern "C" fn any_destroy(object: *mut c_void, md: *const c_void) {
    if object.is_null() {
        return;
    }
    let words = object.cast::<usize>();
    let payload_md = unsafe { *words.add(3) } as *const c_void;
    if (payload_md as usize) < 0x10000 || (payload_md as usize & 7) != 0 {
        return;
    }
    if let Some(vwt) = unsafe { metadata_vwt(payload_md) } {
        if vwt.flags & VWF_IS_NON_INLINE != 0 {
            let box_ptr = unsafe { *words } as *mut c_void;
            swift_release(box_ptr);
        } else if payload_md != md && vwt.destroy as usize != any_destroy as *const () as usize {
            unsafe { (vwt.destroy)(object, payload_md) };
        }
    }
}

unsafe extern "C" fn any_init_copy(
    dest: *mut c_void,
    src: *mut c_void,
    md: *const c_void,
) -> *mut c_void {
    if dest.is_null() || src.is_null() {
        return dest;
    }
    let src_words = src.cast::<usize>();
    let dst_words = dest.cast::<usize>();
    let payload_md = unsafe { *src_words.add(3) } as *const c_void;
    unsafe { *dst_words.add(3) = payload_md as usize };
    if payload_md != md && (payload_md as usize) >= 0x10000 && (payload_md as usize & 7) == 0 {
        if let Some(vwt) = unsafe { metadata_vwt(payload_md) } {
            if vwt.flags & VWF_IS_NON_INLINE != 0 {
                let box_ptr = unsafe { *src_words } as *mut c_void;
                swift_retain(box_ptr);
                unsafe { *dst_words = box_ptr as usize };
            } else if vwt.initialize_with_copy as usize != any_init_copy as *const () as usize {
                unsafe { (vwt.initialize_with_copy)(dest, src, payload_md) };
            } else {
                unsafe { ptr::copy_nonoverlapping(src_words, dst_words, 4) };
            }
            return dest;
        }
    }
    unsafe { ptr::copy_nonoverlapping(src_words, dst_words, 4) };
    dest
}

unsafe extern "C" fn exist40_init_copy(
    dest: *mut c_void,
    src: *mut c_void,
    md: *const c_void,
) -> *mut c_void {
    if dest.is_null() || src.is_null() {
        return dest;
    }
    unsafe {
        *dest.cast::<usize>().add(4) = *src.cast::<usize>().add(4);
        any_init_copy(dest, src, md)
    }
}

unsafe extern "C" fn exist40_init_take(
    dest: *mut c_void,
    src: *mut c_void,
    _md: *const c_void,
) -> *mut c_void {
    if !dest.is_null() && !src.is_null() {
        unsafe { ptr::copy_nonoverlapping(src.cast::<u8>(), dest.cast::<u8>(), 40) };
    }
    dest
}

unsafe extern "C" fn exist40_assign_take(
    dest: *mut c_void,
    src: *mut c_void,
    md: *const c_void,
) -> *mut c_void {
    if dest != src && !dest.is_null() && !src.is_null() {
        unsafe {
            any_destroy(dest, md);
            ptr::copy_nonoverlapping(src.cast::<u8>(), dest.cast::<u8>(), 40);
        }
    }
    dest
}

unsafe extern "C" fn any_assign_copy(
    dest: *mut c_void,
    src: *mut c_void,
    md: *const c_void,
) -> *mut c_void {
    if dest != src {
        unsafe {
            any_destroy(dest, md);
            any_init_copy(dest, src, md);
        }
    }
    dest
}

unsafe extern "C" fn any_init_take(
    dest: *mut c_void,
    src: *mut c_void,
    _md: *const c_void,
) -> *mut c_void {
    if !dest.is_null() && !src.is_null() {
        unsafe { ptr::copy_nonoverlapping(src.cast::<u8>(), dest.cast::<u8>(), 32) };
    }
    dest
}

unsafe extern "C" fn any_assign_take(
    dest: *mut c_void,
    src: *mut c_void,
    md: *const c_void,
) -> *mut c_void {
    if dest != src && !dest.is_null() && !src.is_null() {
        unsafe {
            any_destroy(dest, md);
            ptr::copy_nonoverlapping(src.cast::<u8>(), dest.cast::<u8>(), 32);
        }
    }
    dest
}

const fn make_pod_vwt(
    size: usize,
    stride: usize,
    align_mask: u32,
    extra_inhabitants: u32,
) -> ValueWitnessTable {
    ValueWitnessTable {
        initialize_buffer_with_copy_of_buffer: pod_init_buf_with_copy_of_buf,
        destroy: pod_destroy,
        initialize_with_copy: pod_init_buf_with_copy_of_buf,
        assign_with_copy: pod_assign_copy,
        initialize_with_take: pod_init_buf_with_copy_of_buf,
        assign_with_take: pod_assign_copy,
        get_enum_tag_single_payload: pod_get_enum_tag_sp,
        store_enum_tag_single_payload: pod_store_enum_tag_sp,
        size,
        stride,
        flags: align_mask,
        extra_inhabitant_count: extra_inhabitants,
        get_enum_tag: enum_get_tag,
        destructive_project_enum_data: enum_destructive_project_data,
        destructive_inject_enum_tag: enum_destructive_inject_tag,
    }
}

pub static VWT_NATIVE_OBJECT: ValueWitnessTable = ValueWitnessTable {
    initialize_buffer_with_copy_of_buffer: bo_init_copy,
    destroy: bo_destroy,
    initialize_with_copy: bo_init_copy,
    assign_with_copy: bo_assign_copy,
    initialize_with_take: bo_init_take,
    assign_with_take: bo_assign_take,
    get_enum_tag_single_payload: pod_get_enum_tag_sp,
    store_enum_tag_single_payload: pod_store_enum_tag_sp,
    size: 8,
    stride: 8,
    flags: 7 | VWF_IS_NON_POD,
    extra_inhabitant_count: 2048,
    get_enum_tag: enum_get_tag,
    destructive_project_enum_data: enum_destructive_project_data,
    destructive_inject_enum_tag: enum_destructive_inject_tag,
};

pub static VWT_BRIDGE_OBJECT: ValueWitnessTable = ValueWitnessTable {
    initialize_buffer_with_copy_of_buffer: bridge_init_copy,
    destroy: bridge_destroy,
    initialize_with_copy: bridge_init_copy,
    assign_with_copy: bridge_assign_copy,
    initialize_with_take: bo_init_take,
    assign_with_take: bo_assign_take,
    get_enum_tag_single_payload: pod_get_enum_tag_sp,
    store_enum_tag_single_payload: pod_store_enum_tag_sp,
    size: 8,
    stride: 8,
    flags: 7 | VWF_IS_NON_POD,
    extra_inhabitant_count: 2048,
    get_enum_tag: enum_get_tag,
    destructive_project_enum_data: enum_destructive_project_data,
    destructive_inject_enum_tag: enum_destructive_inject_tag,
};

pub static VWT_BI64: ValueWitnessTable = make_pod_vwt(8, 8, 7, 0);
pub static VWT_BI32: ValueWitnessTable = make_pod_vwt(4, 4, 3, 0);
pub static VWT_BI16: ValueWitnessTable = make_pod_vwt(2, 2, 1, 0);
pub static VWT_BI8: ValueWitnessTable = make_pod_vwt(1, 1, 0, 0);
pub static VWT_BOOL: ValueWitnessTable = make_pod_vwt(1, 1, 0, 254);
pub static VWT_VOID: ValueWitnessTable = make_pod_vwt(0, 1, 0, 0);
pub static VWT_PAIR64: ValueWitnessTable = make_pod_vwt(16, 16, 7, 0);

pub static VWT_ANY: ValueWitnessTable = ValueWitnessTable {
    initialize_buffer_with_copy_of_buffer: any_init_copy,
    destroy: any_destroy,
    initialize_with_copy: any_init_copy,
    assign_with_copy: any_assign_copy,
    initialize_with_take: any_init_take,
    assign_with_take: any_assign_take,
    get_enum_tag_single_payload: pod_get_enum_tag_sp,
    store_enum_tag_single_payload: pod_store_enum_tag_sp,
    size: 32,
    stride: 32,
    flags: 7 | VWF_IS_NON_POD | VWF_IS_NON_BITWISE_TAKABLE,
    extra_inhabitant_count: 2048,
    get_enum_tag: enum_get_tag,
    destructive_project_enum_data: enum_destructive_project_data,
    destructive_inject_enum_tag: enum_destructive_inject_tag,
};

pub static VWT_EXISTENTIAL_40: ValueWitnessTable = ValueWitnessTable {
    initialize_buffer_with_copy_of_buffer: exist40_init_copy,
    destroy: any_destroy,
    initialize_with_copy: exist40_init_copy,
    assign_with_copy: any_assign_copy,
    initialize_with_take: exist40_init_take,
    assign_with_take: exist40_assign_take,
    get_enum_tag_single_payload: pod_get_enum_tag_sp,
    store_enum_tag_single_payload: pod_store_enum_tag_sp,
    size: 40,
    stride: 40,
    flags: 7 | VWF_IS_NON_POD | VWF_IS_NON_BITWISE_TAKABLE,
    extra_inhabitant_count: 2048,
    get_enum_tag: enum_get_tag,
    destructive_project_enum_data: enum_destructive_project_data,
    destructive_inject_enum_tag: enum_destructive_inject_tag,
};

// ---------------------------------------------------------------------------
// Core Swift Runtime Entrypoints
// ---------------------------------------------------------------------------

fn state_allocated_slow_ptrs() -> &'static Mutex<HashMap<usize, (usize, usize)>> {
    static MAP: OnceLock<Mutex<HashMap<usize, (usize, usize)>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

pub extern "C" fn swift_slow_alloc(bytes: usize, align_mask: usize) -> *mut c_void {
    let raw_align = align_mask.saturating_add(1).min(4096);
    let align = raw_align.next_power_of_two().max(16);
    // Reserve extra slack so guest Swift data structures with provisional
    // witness/metadata offsets stay within their allocation.
    let size = (bytes.max(16) + 256) & !15;
    let Ok(layout) = std::alloc::Layout::from_size_align(size, align) else {
        return ptr::null_mut();
    };
    // Route Swift heap allocations through Rust's global allocator (jemalloc)
    // so guest layout writes cannot corrupt glibc's inline chunk metadata.
    let ptr_out = unsafe { std::alloc::alloc_zeroed(layout) };
    if ptr_out.is_null() {
        eprintln!(
            "[SWIFT_ALLOC] failed bytes={bytes} align={align} size={size} align_mask={align_mask:#x}"
        );
        return ptr::null_mut();
    }
    if std::env::var_os("UNLOVED_TRACE_SWIFT_ALLOC").is_some() && bytes > (1 << 20) {
        eprintln!("[SWIFT_ALLOC] large bytes={bytes} align={align}");
    }
    if let Ok(mut map) = state_allocated_slow_ptrs().lock() {
        map.insert(ptr_out as usize, (size, align));
    }
    ptr_out.cast()
}

/// # Safety
/// `ptr` must have been allocated by `swift_slow_alloc`.
pub unsafe extern "C" fn swift_slow_dealloc(
    ptr_in: *mut c_void,
    _bytes: usize,
    _align_mask: usize,
) {
    if ptr_in.is_null() {
        return;
    }
    let layout = state_allocated_slow_ptrs()
        .lock()
        .ok()
        .and_then(|mut m| m.remove(&(ptr_in as usize)));
    if let Some((size, align)) = layout {
        if let Ok(layout) = std::alloc::Layout::from_size_align(size, align) {
            unsafe { std::alloc::dealloc(ptr_in.cast(), layout) };
        }
    } else {
        tracing::warn!("Ignoring swift_slow_dealloc on untracked pointer {ptr_in:?}");
    }
}

pub extern "C" fn swift_alloc_object(
    metadata: *const c_void,
    required_size: usize,
    required_align_mask: usize,
) -> *mut c_void {
    let reported_size = required_size.max(std::mem::size_of::<SwiftHeapObject>());
    // Provisional Swift class metadata in HLE mode can underestimate instance
    // size, so reserve a little slack past the requested bytes to keep guest
    // field-offset stores in bounds while reporting the requested size back
    // through `swift_allocation_size`/`malloc_size`.
    let alloc_size = (reported_size + 256) & !15;
    let ptr_out = swift_slow_alloc(alloc_size, required_align_mask.max(7));
    if ptr_out.is_null() {
        return ptr::null_mut();
    }
    let md = if metadata.is_null() {
        MD_FALLBACK_OBJ.metadata_ptr()
    } else {
        metadata
    };
    let obj = ptr_out.cast::<SwiftHeapObject>();
    unsafe {
        (*obj).metadata = md;
        (*obj).ref_counts = AtomicU64::new(1 << 1);
    }
    if let Ok(mut map) = state_allocated_heap_objects().lock() {
        map.insert(ptr_out as usize, reported_size);
    }
    ptr_out
}

pub extern "C" fn swift_init_stack_object(
    metadata: *const c_void,
    object: *mut c_void,
) -> *mut c_void {
    if !object.is_null() {
        let obj = object.cast::<SwiftHeapObject>();
        unsafe {
            (*obj).metadata = metadata;
            (*obj).ref_counts = AtomicU64::new(1 << 1);
        }
    }
    object
}

/// Returns the size of a Swift heap allocation made by `swift_alloc_object`
/// or `swift_slow_alloc`, if `ptr` is tracked.
#[must_use]
pub fn swift_allocation_size(ptr: *const c_void) -> Option<usize> {
    if ptr.is_null() {
        return None;
    }
    let key = ptr as usize;
    if let Some(size) = state_allocated_heap_objects()
        .lock()
        .ok()
        .and_then(|m| m.get(&key).copied())
    {
        return Some(size);
    }
    state_allocated_slow_ptrs()
        .lock()
        .ok()
        .and_then(|m| m.get(&key).map(|&(size, _)| size))
}

pub(crate) fn is_valid_heap_object(ptr_in: *mut c_void) -> bool {
    if ptr_in.is_null() || (ptr_in as usize) < 0x10000 || (ptr_in as usize & HEAP_OBJ_TAG_BIT) != 0
    {
        return false;
    }
    state_allocated_heap_objects()
        .lock()
        .is_ok_and(|m| m.contains_key(&(ptr_in as usize)))
}

pub extern "C" fn swift_retain(object: *mut c_void) -> *mut c_void {
    swift_retain_n(object, 1)
}

pub extern "C" fn swift_retain_n(object: *mut c_void, n: u32) -> *mut c_void {
    if is_valid_heap_object(object) {
        let obj = object.cast::<SwiftHeapObject>();
        // SAFETY: Valid SwiftHeapObject registered in HEAP_MAP.
        unsafe {
            (*obj)
                .ref_counts
                .fetch_add(u64::from(n) << 1, Ordering::Relaxed)
        };
    } else if unloved_objc::is_tracked_objc_object(object.cast::<ObjcObject>()) {
        let _ = objc_retain(object.cast::<ObjcObject>());
    }
    object
}

pub extern "C" fn swift_release(object: *mut c_void) {
    swift_release_n(object, 1);
}

pub extern "C" fn swift_release_n(object: *mut c_void, n: u32) {
    if is_valid_heap_object(object) {
        let obj = object.cast::<SwiftHeapObject>();
        let delta = u64::from(n) << 1;
        // SAFETY: Valid SwiftHeapObject.
        let prev = unsafe { (*obj).ref_counts.fetch_sub(delta, Ordering::Release) };
        if prev <= delta {
            std::sync::atomic::fence(Ordering::Acquire);
            unsafe { swift_dealloc_object(object, 0, 7) };
        }
    } else if unloved_objc::is_tracked_objc_object(object.cast::<ObjcObject>()) {
        objc_release(object.cast::<ObjcObject>());
    }
}

/// # Safety
/// `object` must be a Swift heap allocation ready for deallocation.
pub unsafe extern "C" fn swift_dealloc_object(
    object: *mut c_void,
    _allocated_size: usize,
    _allocated_align_mask: usize,
) {
    if object.is_null() {
        return;
    }
    if let Ok(mut slow) = state_allocated_slow_ptrs().lock() {
        slow.remove(&(object as usize));
    }
    let was_tracked = state_allocated_heap_objects()
        .lock()
        .is_ok_and(|mut m| m.remove(&(object as usize)).is_some());
    let _ = was_tracked;
    // Ownership is kept by the host allocator: several guest objects are
    // backed by leaked Rust metadata (`Box::leak`) and cannot be released with
    // `libc::free`. Dropping the tracking entry is enough to invalidate later
    // retains/releases without risking a double free.
}

/// # Safety
/// `object` must be a class instance ready for deallocation.
pub unsafe extern "C" fn swift_dealloc_class_instance(
    object: *mut c_void,
    allocated_size: usize,
    allocated_align_mask: usize,
) {
    unsafe { swift_dealloc_object(object, allocated_size, allocated_align_mask) };
}

/// # Safety
/// `object` must be a partial class instance ready for deallocation.
pub unsafe extern "C" fn swift_dealloc_partial_class_instance(
    object: *mut c_void,
    _metadata: *const c_void,
    allocated_size: usize,
    allocated_align_mask: usize,
) {
    unsafe { swift_dealloc_object(object, allocated_size, allocated_align_mask) };
}

#[inline]
fn decode_bridge_object(object: *mut c_void) -> Option<*mut c_void> {
    let raw = object as usize;
    // Reject null, Swift small-string/immortal tag bits (bits 63 and 61).
    if raw == 0 || (raw & (HEAP_OBJ_TAG_BIT | 0x2000_0000_0000_0000)) != 0 {
        return None;
    }
    let cleaned = raw & !(BRIDGE_OBJC_BIT | 0x07);
    if !(0x0000_4000_0000_0000..0x0000_8000_0000_0000).contains(&cleaned) {
        return None;
    }
    let ptr = cleaned as *mut c_void;
    if is_valid_heap_object(ptr) || unloved_objc::is_tracked_objc_object(ptr.cast::<ObjcObject>()) {
        Some(ptr)
    } else {
        None
    }
}

pub extern "C" fn swift_bridge_object_retain(object: *mut c_void) -> *mut c_void {
    if let Some(ptr_val) = decode_bridge_object(object) {
        swift_retain(ptr_val);
    }
    object
}

pub extern "C" fn swift_bridge_object_retain_n(object: *mut c_void, n: u32) -> *mut c_void {
    if let Some(ptr_val) = decode_bridge_object(object) {
        swift_retain_n(ptr_val, n);
    }
    object
}

pub extern "C" fn swift_bridge_object_release(object: *mut c_void) {
    if let Some(ptr_val) = decode_bridge_object(object) {
        swift_release(ptr_val);
    }
}

pub extern "C" fn swift_bridge_object_release_n(object: *mut c_void, n: u32) {
    if let Some(ptr_val) = decode_bridge_object(object) {
        swift_release_n(ptr_val, n);
    }
}

pub extern "C" fn swift_unknown_object_retain(object: *mut c_void) -> *mut c_void {
    swift_retain(object)
}

pub extern "C" fn swift_unknown_object_retain_n(object: *mut c_void, n: u32) -> *mut c_void {
    swift_retain_n(object, n)
}

pub extern "C" fn swift_unknown_object_release(object: *mut c_void) {
    swift_release(object);
}

pub extern "C" fn swift_unknown_object_release_n(object: *mut c_void, n: u32) {
    swift_release_n(object, n);
}

pub extern "C" fn swift_error_retain(error: *mut c_void) -> *mut c_void {
    swift_retain(error)
}

pub extern "C" fn swift_error_release(error: *mut c_void) {
    swift_release(error);
}

/// # Safety
/// `ref_slot` must point to an 8-byte `WeakReference` storage cell.
pub unsafe extern "C" fn swift_weak_init(ref_slot: *mut usize, value: *mut c_void) -> *mut usize {
    if !ref_slot.is_null() {
        unsafe { *ref_slot = value as usize };
    }
    ref_slot
}

/// # Safety
/// `ref_slot` must point to an 8-byte `WeakReference` storage cell.
pub unsafe extern "C" fn swift_weak_assign(ref_slot: *mut usize, value: *mut c_void) -> *mut usize {
    unsafe { swift_weak_init(ref_slot, value) }
}

/// # Safety
/// `ref_slot` must point to an 8-byte `WeakReference` storage cell.
pub unsafe extern "C" fn swift_weak_load_strong(ref_slot: *const usize) -> *mut c_void {
    if ref_slot.is_null() {
        return ptr::null_mut();
    }
    let val = unsafe { *ref_slot } as *mut c_void;
    swift_retain(val)
}

/// # Safety
/// `ref_slot` must point to an 8-byte `WeakReference` storage cell.
pub unsafe extern "C" fn swift_weak_take_strong(ref_slot: *mut usize) -> *mut c_void {
    if ref_slot.is_null() {
        return ptr::null_mut();
    }
    let val = unsafe { *ref_slot } as *mut c_void;
    unsafe { *ref_slot = 0 };
    swift_retain(val)
}

/// # Safety
/// `ref_slot` must point to an 8-byte `WeakReference` storage cell.
pub unsafe extern "C" fn swift_weak_destroy(ref_slot: *mut usize) {
    if !ref_slot.is_null() {
        unsafe { *ref_slot = 0 };
    }
}

/// # Safety
/// `dest` and `src` must point to `WeakReference` storage cells.
pub unsafe extern "C" fn swift_weak_copy_init(dest: *mut usize, src: *const usize) -> *mut usize {
    if !dest.is_null() && !src.is_null() {
        unsafe { *dest = *src };
    }
    dest
}

pub extern "C" fn swift_begin_access(
    _pointer: *mut c_void,
    _buffer: *mut c_void,
    _flags: usize,
    _pc: *mut c_void,
) {
}

pub extern "C" fn swift_end_access(_buffer: *mut c_void) {}

/// # Safety
/// `predicate` must point to a 64-bit `swift_once` predicate and `fn_ptr` must accept `context`.
pub unsafe extern "C" fn swift_once(
    predicate: *mut AtomicUsize,
    fn_ptr: unsafe extern "C" fn(*mut c_void),
    context: *mut c_void,
) {
    if predicate.is_null() {
        return;
    }
    // 0 = uninitialized, 1 = in-progress, usize::MAX (-1) = completed (`dispatch_once` parity).
    let pred = unsafe { &*predicate };
    if pred.load(Ordering::Acquire) == usize::MAX {
        return;
    }
    match pred.compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => {
            unsafe { fn_ptr(context) };
            pred.store(usize::MAX, Ordering::Release);
        }
        Err(_) => {
            while pred.load(Ordering::Acquire) != usize::MAX {
                std::hint::spin_loop();
            }
        }
    }
}

// ---------------------------------------------------------------------------
// ObjC Interop & Metadata Accessors
// ---------------------------------------------------------------------------

fn objc_class_md_wrappers() -> &'static Mutex<HashMap<usize, usize>> {
    static MAP: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn objc_md_unwrap_map() -> &'static Mutex<HashMap<usize, usize>> {
    static MAP: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn unwrap_objc_class_metadata(metadata: *const c_void) -> *const c_void {
    if metadata.is_null() {
        return ptr::null();
    }
    if let Ok(map) = objc_md_unwrap_map().lock() {
        if let Some(&cls) = map.get(&(metadata as usize)) {
            return cls as *const c_void;
        }
    }
    metadata
}

pub extern "C" fn swift_get_objc_class_from_metadata(metadata: *const c_void) -> *const c_void {
    unwrap_objc_class_metadata(metadata)
}

pub(crate) fn ensure_safe_objc_any_metadata(cls: *const c_void) -> usize {
    let addr = cls as usize;
    if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&addr) || (addr & 7) != 0 {
        return MD_FALLBACK_OBJ.metadata_ptr() as usize;
    }
    let vwt_ptr = unsafe { *cls.cast::<usize>().offset(-1) };
    if vwt_ptr == (&raw const VWT_NATIVE_OBJECT) as usize {
        return addr;
    }
    if let Ok(mut map) = objc_class_md_wrappers().lock() {
        if let Some(&wrapped) = map.get(&addr) {
            return wrapped;
        }
        let md = Box::leak(Box::new(FullTypeMetadata {
            vwt: &raw const VWT_NATIVE_OBJECT,
            kind: METADATA_KIND_CLASS,
            descriptor: cls,
            extra0: 0,
            extra1: 0,
            tail: SAFE_MD_TAIL,
        }));
        let wrapped = md.metadata_ptr() as usize;
        map.insert(addr, wrapped);
        if let Ok(mut rev) = objc_md_unwrap_map().lock() {
            rev.insert(wrapped, addr);
        }
        return wrapped;
    }
    MD_FALLBACK_OBJ.metadata_ptr() as usize
}

pub extern "C" fn swift_get_objc_class_metadata(the_class: *const c_void) -> *const c_void {
    ensure_safe_objc_any_metadata(the_class) as *const c_void
}

pub(crate) extern "C" fn ensure_swift_class_initialized(
    the_class: *mut unloved_objc::abi::ObjcClass,
) {
    let _ = swift_get_initialized_objc_class(the_class.cast());
}

pub extern "C" fn swift_get_initialized_objc_class(the_class: *mut c_void) -> *mut c_void {
    let addr = the_class as usize;
    if addr >= 0x10000 && (addr & 7) == 0 && is_addr_readable(addr + 0x40, 8) {
        let desc = unsafe { *((addr + 0x40) as *const usize) };
        if desc >= 0x10000 && (desc & 3) == 0 && is_addr_readable(desc, 0x38) {
            let flags = unsafe { ptr::read_unaligned(desc as *const u32) };
            if (flags & 0x1F) == 16 && ((flags >> 16) & 0x3) == 1 {
                let _ = crate::stdlib_extra::swift_get_singleton_metadata(0, desc as *const c_void);
            }
        }
    }
    the_class
}

pub extern "C" fn swift_get_object_type(object: *mut c_void) -> *const c_void {
    if object.is_null() {
        return ptr::null();
    }
    if is_valid_heap_object(object) {
        let obj = object.cast::<SwiftHeapObject>();
        return unsafe { (*obj).metadata };
    }
    ensure_safe_objc_any_metadata(object_get_class(object.cast::<ObjcObject>()).cast())
        as *const c_void
}

pub extern "C" fn swift_get_foreign_type_metadata(
    _flags: usize,
    non_unique: *mut c_void,
) -> MetadataResponse {
    MetadataResponse {
        value: non_unique,
        state: 0,
    }
}

/// Real `swift_getWitnessTable(const ProtocolConformanceDescriptor*, const Metadata*, const void* const*)`.
///
/// Resolves `ProtocolConformanceDescriptor.WitnessTablePattern` (relative 32-bit
/// offset at `+0x08`) to the actual rebased `ProtocolWitnessTable` in the guest
/// image when present; falls back to an interned safe witness table otherwise.
pub extern "C" fn swift_get_witness_table(
    conformance: *const c_void,
    _type_metadata: *const c_void,
    _instantiation_args: *const *const c_void,
) -> *const c_void {
    let conf_addr = conformance as usize;
    if conf_addr >= 0x10000 && (conf_addr & 3) == 0 {
        if let Some(key) = lookup_interned_descriptor_name(conf_addr) {
            return intern_witness_table(&key) as *const c_void;
        }
        let pattern_field = conf_addr + 8;
        // SAFETY: Caller passes a valid `ProtocolConformanceDescriptor*`.
        let rel = unsafe { ptr::read_unaligned(pattern_field as *const i32) };
        if rel != 0 {
            let pattern = pattern_field.wrapping_add(rel as isize as usize);
            if (0x10000..0x0000_8000_0000_0000).contains(&pattern)
                && (pattern & 7) == 0
                && is_addr_readable(pattern, 8)
            {
                // Static/direct witness tables have `wt[0] == conformance`.
                let back_ptr = unsafe { ptr::read_unaligned(pattern as *const usize) };
                if back_ptr == conf_addr {
                    return pattern as *const c_void;
                }
            }
        }
        // Handle Swift 5 `HasResilientWitnesses` (`flags & 0x0002_0000 != 0`):
        // populate `wt[0] = conf_addr`, `wt[1 + i] = witness_impl` from the trailing
        // `ResilientWitnessesHeader` so protocol dispatch thunks (e.g. `RawRepresentable`)
        // invoke the real guest witness implementations.
        let flags = unsafe { ptr::read_unaligned((conf_addr + 0x0c) as *const u32) };
        if (flags & 0x0002_0000) != 0 {
            let has_retroactive = (flags & 0x40) != 0;
            let num_cond_reqs = ((flags >> 8) & 0xff) as usize;
            let hdr_off =
                0x10usize + if has_retroactive { 4 } else { 0 } + num_cond_reqs.saturating_mul(4);
            let hdr_addr = conf_addr + hdr_off;
            if is_addr_readable(hdr_addr, 4) {
                let num_witnesses = unsafe { ptr::read_unaligned(hdr_addr as *const u32) } as usize;
                if (1..=64).contains(&num_witnesses)
                    && is_addr_readable(hdr_addr + 4, num_witnesses * 8)
                {
                    let wt = Box::leak(vec![0usize; num_witnesses + 2].into_boxed_slice());
                    wt[0] = conf_addr;
                    for i in 0..num_witnesses {
                        let wit_field = hdr_addr + 4 + i * 8 + 4;
                        let wit_rel = unsafe { ptr::read_unaligned(wit_field as *const i32) };
                        if wit_rel != 0 {
                            wt[1 + i] = wit_field.wrapping_add(wit_rel as isize as usize);
                        }
                    }
                    return wt.as_ptr().cast::<c_void>();
                }
            }
        }
        return intern_witness_table(&format!("conf_{conf_addr:#x}")) as *const c_void;
    }
    conformance
}

fn find_macho_header_near(addr: usize) -> Option<usize> {
    let mut page = addr & !0xFFF;
    for _ in 0..16384 {
        if is_addr_readable(page, 32) {
            let magic = unsafe { ptr::read_unaligned(page as *const u32) };
            if magic == 0xfeed_facf {
                return Some(page);
            }
        }
        page = page.checked_sub(0x1000)?;
    }
    None
}

fn find_swift5_proto(header: usize) -> Option<(usize, usize)> {
    let ncmds = unsafe { ptr::read_unaligned((header + 16) as *const u32) } as usize;
    let mut cmd_ptr = header + 32;
    let mut slide: isize = 0;
    let mut first_seg = true;
    for _ in 0..ncmds.min(256) {
        if !is_addr_readable(cmd_ptr, 8) {
            break;
        }
        let cmd = unsafe { ptr::read_unaligned(cmd_ptr as *const u32) };
        let cmdsize = unsafe { ptr::read_unaligned((cmd_ptr + 4) as *const u32) } as usize;
        if cmdsize < 8 {
            break;
        }
        if cmd == 0x19 && cmdsize >= 72 && is_addr_readable(cmd_ptr, 72) {
            let segname = unsafe { std::slice::from_raw_parts((cmd_ptr + 8) as *const u8, 16) };
            let vmaddr = unsafe { ptr::read_unaligned((cmd_ptr + 24) as *const u64) } as usize;
            let nsects = unsafe { ptr::read_unaligned((cmd_ptr + 64) as *const u32) } as usize;
            if first_seg && segname.starts_with(b"__TEXT") {
                slide = header as isize - vmaddr as isize;
                first_seg = false;
            }
            let mut sect_ptr = cmd_ptr + 72;
            for _ in 0..nsects.min(256) {
                if !is_addr_readable(sect_ptr, 80) {
                    break;
                }
                let sname = unsafe { std::slice::from_raw_parts(sect_ptr as *const u8, 16) };
                if sname.starts_with(b"__swift5_proto\0") {
                    let va = unsafe { ptr::read_unaligned((sect_ptr + 32) as *const u64) } as usize;
                    let sz = unsafe { ptr::read_unaligned((sect_ptr + 40) as *const u64) } as usize;
                    let runtime_addr = (va as isize).checked_add(slide)? as usize;
                    if runtime_addr >= 0x10000 && sz >= 4 {
                        return Some((runtime_addr, sz));
                    }
                }
                sect_ptr += 80;
            }
        }
        cmd_ptr += cmdsize;
    }
    None
}

pub extern "C" fn swift_conforms_to_protocol(
    type_md: *const c_void,
    protocol: *const c_void,
) -> *const c_void {
    let md_addr = type_md as usize;
    let proto_addr = protocol as usize;
    if !(0x10000..0x0000_8000_0000_0000).contains(&md_addr)
        || (md_addr & 7) != 0
        || proto_addr < 0x10000
        || !is_addr_readable(md_addr, 16)
    {
        return ptr::null();
    }
    let kind = unsafe { *(type_md.cast::<usize>()) };
    let desc = match kind {
        0 => {
            if !is_addr_readable(md_addr + 0x40, 8) {
                return ptr::null();
            }
            unsafe { *(type_md.cast::<usize>().add(8)) }
        }
        0x200..=0x202 => unsafe { *(type_md.cast::<usize>().add(1)) },
        _ => return ptr::null(),
    };
    if !(0x10000..0x0000_8000_0000_0000).contains(&desc) || (desc & 3) != 0 {
        return ptr::null();
    }
    let Some(header) = find_macho_header_near(desc) else {
        return ptr::null();
    };
    let Some((proto_sect, proto_size)) = find_swift5_proto(header) else {
        return ptr::null();
    };
    let mut off = 0usize;
    while off + 4 <= proto_size {
        let field = proto_sect + off;
        off += 4;
        if !is_addr_readable(field, 4) {
            break;
        }
        let rel = unsafe { ptr::read_unaligned(field as *const i32) };
        if rel == 0 {
            continue;
        }
        let conf = field.wrapping_add(rel as isize as usize);
        if !(0x10000..0x0000_8000_0000_0000).contains(&conf)
            || (conf & 3) != 0
            || !is_addr_readable(conf, 16)
        {
            continue;
        }
        let p_rel = unsafe { ptr::read_unaligned(conf as *const i32) };
        let t_rel = unsafe { ptr::read_unaligned((conf + 4) as *const i32) };
        if p_rel == 0 || t_rel == 0 {
            continue;
        }
        let mut p_target = conf.wrapping_add(p_rel as isize as usize);
        if (p_target & 1) != 0 {
            let slot = p_target & !1;
            if is_addr_readable(slot, 8) {
                p_target = unsafe { ptr::read_unaligned(slot as *const usize) };
            }
        }
        if p_target != proto_addr {
            continue;
        }
        let mut t_target = (conf + 4).wrapping_add(t_rel as isize as usize);
        if (t_target & 1) != 0 {
            let slot = t_target & !1;
            if is_addr_readable(slot, 8) {
                t_target = unsafe { ptr::read_unaligned(slot as *const usize) };
            }
        }
        if t_target == desc {
            return swift_get_witness_table(conf as *const c_void, type_md, ptr::null());
        }
    }
    ptr::null()
}

/// Ensures generic Swift class metadata inside a guest image has a valid
/// first generic-argument slot.  Some Swift 6 generic classes emit static
/// metadata with a zeroed `+0x50` slot that guest code dereferences during
/// dynamic casts/config decoding; filling it with an opaque valid metadata
/// pointer prevents a NULL VWT/architecture lookup crash.
pub fn patch_null_class_generic_args(base: usize, len: usize) -> usize {
    if base < 0x10000 || len < 0x60 {
        return 0;
    }
    let fallback = MD_FALLBACK_OBJ.metadata_ptr() as usize;
    let mut patched = 0usize;
    let mut off = 0usize;
    // SAFETY: `base..base+len` is a mapped guest image kept writable until
    // protections are finalized; all reads/writes are bounds checked.
    unsafe {
        while off + 0x58 <= len {
            let md = base + off;
            let desc = *(md as *const usize).add(0x40 / 8);
            if desc >= base && desc < base + len && (desc - base) % 4 == 0 {
                let flags = *(desc as *const u32);
                // Swift `Class` (0x10) with generic flag (0x40).
                if (flags & 0x7f) == 0x50 {
                    let slot = (md as *mut usize).add(0x50 / 8);
                    if *slot == 0 {
                        *slot = fallback;
                        patched += 1;
                    }
                    // Field-offset vectors on Swift classes that rely on a
                    // metadata initializer can remain zeroed.  Sequential
                    // offsets past the 16-byte heap header keep stored-property
                    // writes from clobbering `isa`.
                    for i in 0..64usize {
                        let fo = (md as *mut usize).add(0x68 / 8 + i);
                        if *fo == 0 {
                            *fo = 16 + i * 8;
                        }
                    }
                }
            }
            off += 8;
        }
    }
    patched
}

pub(crate) static MD_FALLBACK_OBJ: FullTypeMetadata = FullTypeMetadata {
    vwt: &raw const VWT_NATIVE_OBJECT,
    kind: METADATA_KIND_CLASS,
    descriptor: ptr::null(),
    extra0: 0,
    extra1: 0,
    tail: SAFE_MD_TAIL,
};

pub(crate) static MD_FALLBACK_ANY: FullTypeMetadata = FullTypeMetadata {
    vwt: &raw const VWT_ANY,
    kind: METADATA_KIND_EXISTENTIAL,
    descriptor: ptr::null(),
    extra0: 0,
    extra1: 0,
    tail: SAFE_MD_TAIL,
};

fn swift_value_types() -> &'static Mutex<HashMap<usize, usize>> {
    static MAP: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Records the concrete Swift `TypeMetadata*` for a bridged heap-boxed value (`_SwiftValue`).
pub(crate) fn record_swift_value_type(obj: usize, md: usize) {
    if obj != 0 && md != 0 {
        if let Ok(mut map) = swift_value_types().lock() {
            map.insert(obj, md);
        }
    }
}

/// Looks up the concrete Swift `TypeMetadata*` recorded for a bridged heap-boxed value.
pub(crate) fn lookup_swift_value_type(obj: usize) -> Option<usize> {
    if obj == 0 {
        return None;
    }
    swift_value_types().lock().ok()?.get(&obj).copied()
}

static MD_FALLBACK_PROTO_EXISTENTIAL: FullTypeMetadata = FullTypeMetadata {
    vwt: &raw const VWT_EXISTENTIAL_40,
    kind: METADATA_KIND_EXISTENTIAL,
    descriptor: ptr::null(),
    extra0: 0,
    extra1: 0,
    tail: SAFE_MD_TAIL,
};

static MD_ARRAY_OF_STRING: FullTypeMetadata = FullTypeMetadata {
    vwt: &VWT_BRIDGE_OBJECT,
    kind: METADATA_KIND_STRUCT,
    descriptor: ptr::null(),
    extra0: 0,
    extra1: 0,
    tail: SAFE_MD_TAIL,
};

pub extern "C" fn swift_get_type_by_mangled_name_in_context(
    type_name_start: *const c_char,
    type_name_length: usize,
    _context: *const c_void,
    _generic_args: *const *const c_void,
) -> *const c_void {
    if !type_name_start.is_null()
        && type_name_length > 0
        && type_name_length <= (1 << 20)
        && is_addr_readable(type_name_start as usize, type_name_length)
    {
        let bytes =
            unsafe { std::slice::from_raw_parts(type_name_start.cast::<u8>(), type_name_length) };
        if let Some(md) = crate::symbolic::resolve_symbolic_type_name(bytes) {
            return md;
        }
        if bytes.starts_with(b"SaySS") {
            return MD_ARRAY_OF_STRING.metadata_ptr();
        }
        if bytes.starts_with(b"Say")
            || bytes.starts_with(b"\x01") && bytes.windows(4).any(|w| w == b"ySSG")
        {
            return crate::overlays::MD_ARRAY.metadata_ptr();
        }
        if bytes.starts_with(b"SDy") {
            return crate::overlays::MD_DICTIONARY.metadata_ptr();
        }
        if bytes.starts_with(b"Shy") {
            return crate::overlays::MD_SET.metadata_ptr();
        }
        if bytes.starts_with(b"yp") {
            return MD_FALLBACK_ANY.metadata_ptr();
        }
        if bytes.starts_with(b"SS") {
            return crate::overlays::MD_STRING.metadata_ptr();
        }
        if bytes.starts_with(b"Sb") {
            return crate::overlays::MD_BOOL.metadata_ptr();
        }
        if bytes.starts_with(b"So") || bytes.starts_with(b"yXl") {
            return MD_FALLBACK_OBJ.metadata_ptr();
        }
        if bytes.windows(2).any(|w| w == b"_p") {
            return MD_FALLBACK_PROTO_EXISTENTIAL.metadata_ptr();
        }
        if bytes.windows(2).any(|w| w == b"yp") {
            return MD_FALLBACK_ANY.metadata_ptr();
        }
    }
    crate::overlays::MD_INT.metadata_ptr()
}

pub extern "C" fn swift_get_type_by_mangled_name_in_context2(
    type_name_start: *const c_char,
    type_name_length: usize,
    context: *const c_void,
    generic_args: *const *const c_void,
) -> MetadataResponse {
    MetadataResponse {
        value: swift_get_type_by_mangled_name_in_context(
            type_name_start,
            type_name_length,
            context,
            generic_args,
        ),
        state: 0,
    }
}

/// Real `swift_getGenericMetadata(MetadataRequest, const void* const* args, const TypeContextDescriptor*)`.
///
/// Looks up cached `(desc, a0, a1)` instantiations; on miss, follows the
/// descriptor's `GenericMetadataPattern` (`InstantiationFunction` +
/// `CompletionFunction`) outside the mutex so nested generic types work
/// without deadlocking.
pub extern "C" fn swift_get_generic_metadata(
    _request: usize,
    args: *const *const c_void,
    description: *const c_void,
) -> MetadataResponse {
    let a0 = if args.is_null()
        || !is_addr_readable(args as usize, std::mem::size_of::<*const c_void>())
    {
        0
    } else {
        (unsafe { *args }) as usize
    };
    let a1 = if args.is_null()
        || !is_addr_readable(args as usize, 2 * std::mem::size_of::<*const c_void>())
    {
        0
    } else {
        (unsafe { *args.add(1) }) as usize
    };
    let key = (description as usize, a0, a1);
    if let Some(cached) = swift_state()
        .lock()
        .ok()
        .and_then(|g| g.generics.get(&key).copied())
    {
        return MetadataResponse {
            value: cached as *const c_void,
            state: 0,
        };
    }

    let desc_addr = description as usize;
    let mut instantiated: Option<usize> = None;
    if desc_addr >= 0x10000 && (desc_addr & 3) == 0 {
        let flags = unsafe { ptr::read_unaligned(desc_addr as *const u32) };
        let kind = flags & 0x1F;
        let is_generic = (flags & 0x80) != 0;
        if is_generic && kind == 16 {
            let pat_field = desc_addr + 0x30;
            let rel = unsafe { ptr::read_unaligned(pat_field as *const i32) };
            let pat_addr = if rel != 0 {
                pat_field.wrapping_add(rel as isize as usize)
            } else {
                0
            };
            if pat_addr >= 0x10000 && (pat_addr & 3) == 0 {
                let inst_rel = unsafe { ptr::read_unaligned(pat_addr as *const i32) };
                let comp_rel = unsafe { ptr::read_unaligned((pat_addr + 4) as *const i32) };
                let inst_fn = if inst_rel != 0 {
                    pat_addr.wrapping_add(inst_rel as isize as usize)
                } else {
                    0
                };
                let comp_fn = if comp_rel != 0 {
                    (pat_addr + 4).wrapping_add(comp_rel as isize as usize)
                } else {
                    0
                };
                if inst_fn >= 0x10000 {
                    type InstFn = extern "C" fn(
                        *const c_void,
                        *const *const c_void,
                        *const c_void,
                    ) -> *mut c_void;
                    let f: InstFn = unsafe { std::mem::transmute::<usize, InstFn>(inst_fn) };
                    let md = f(description, args, pat_addr as *const c_void);
                    if (md as usize) >= 0x10000 {
                        if comp_fn >= 0x10000 {
                            type CompFn = extern "C" fn(
                                *mut c_void,
                                *mut c_void,
                                *const c_void,
                            )
                                -> MetadataResponse;
                            let mut ctx = [0usize; 4];
                            let cf: CompFn =
                                unsafe { std::mem::transmute::<usize, CompFn>(comp_fn) };
                            let _dep = cf(md, ctx.as_mut_ptr().cast(), pat_addr as *const c_void);
                        }
                        instantiated = Some(md as usize);
                    }
                }
            }
        }
    }

    let ptr_val = instantiated.unwrap_or_else(|| {
        let mut tail = SAFE_MD_TAIL;
        if a0 >= 0x10000 {
            tail[6] = a0 as *const c_void; // +0x50
            tail[8] = a0 as *const c_void; // +0x60
            tail[10] = a0 as *const c_void; // +0x70
        }
        if a1 >= 0x10000 {
            tail[7] = a1 as *const c_void; // +0x58
            tail[9] = a1 as *const c_void; // +0x68
            tail[11] = a1 as *const c_void; // +0x78
        }
        let kind = if desc_addr >= 0x10000 && (desc_addr & 3) == 0 {
            let flags = unsafe { ptr::read_unaligned(desc_addr as *const u32) };
            if (flags & 0x1F) == 16 {
                METADATA_KIND_CLASS
            } else {
                METADATA_KIND_STRUCT
            }
        } else {
            METADATA_KIND_STRUCT
        };
        let md = Box::leak(Box::new(FullTypeMetadata {
            vwt: if kind == METADATA_KIND_CLASS {
                &raw const VWT_NATIVE_OBJECT
            } else {
                &raw const VWT_BI64
            },
            kind,
            descriptor: description,
            extra0: a0,
            extra1: a1,
            tail,
        }));
        md.metadata_ptr() as usize
    });
    if let Ok(mut guard) = swift_state().lock() {
        guard.generics.insert(key, ptr_val);
    }
    MetadataResponse {
        value: ptr_val as *const c_void,
        state: 0,
    }
}

pub extern "C" fn swift_check_metadata_state(
    _request: usize,
    type_md: *const c_void,
) -> MetadataResponse {
    MetadataResponse {
        value: type_md,
        state: 0,
    }
}

/// Swift `TypeLayout` struct (`swift/ABI/Metadata.h`).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct TypeLayout {
    pub size: usize,
    pub stride: usize,
    pub flags: u32,
    pub extra_inhabitant_count: u32,
}

fn read_safe_type_layout(ptr_in: *const c_void) -> (usize, usize) {
    let addr = ptr_in as usize;
    if addr < 0x10000 || (addr & 7) != 0 {
        return (8, 7);
    }
    // SAFETY: Caller supplies valid `const TypeLayout*` pointers from Swift metadata records.
    let layout = unsafe { ptr::read_unaligned(ptr_in.cast::<TypeLayout>()) };
    let size = if layout.size <= 4096 { layout.size } else { 8 };
    let align_mask = (layout.flags & VWF_ALIGNMENT_MASK) as usize;
    let safe_align = if align_mask <= 63 && (align_mask + 1).is_power_of_two() {
        align_mask
    } else {
        7
    };
    (size, safe_align)
}

pub extern "C" fn swift_init_struct_metadata(
    struct_md: *mut c_void,
    _flags: usize,
    num_fields: usize,
    field_types: *const *const c_void,
    field_offsets: *mut u32,
) {
    let struct_addr = struct_md as usize;
    if struct_md.is_null()
        || !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&struct_addr)
        || (struct_addr & 7) != 0
    {
        return;
    }
    let mut offset: usize = 0;
    let mut max_align: usize = 0;
    let mut is_non_pod = false;
    let field_count = num_fields.min(256);
    if !field_types.is_null() && !field_offsets.is_null() {
        let ft_bytes = field_count.saturating_mul(std::mem::size_of::<*const c_void>());
        let fo_bytes = field_count.saturating_mul(std::mem::size_of::<u32>());
        if ft_bytes == 0
            || fo_bytes == 0
            || !is_addr_readable(field_types as usize, ft_bytes)
            || !is_addr_readable(field_offsets as usize, fo_bytes)
        {
            // fall through with no fields
        } else {
            'fields: for i in 0..field_count {
                let ft = unsafe { *field_types.add(i) };
                let (sz, align_mask) = read_safe_type_layout(ft);
                if ft as usize >= 0x10000
                    && (ft as usize & 7) == 0
                    && is_addr_readable(ft as usize, std::mem::size_of::<TypeLayout>())
                {
                    let fl = unsafe { (*ft.cast::<TypeLayout>()).flags };
                    if (fl & VWF_IS_NON_POD) != 0 {
                        is_non_pod = true;
                    }
                }
                offset = (offset + align_mask) & !align_mask;
                if offset > u32::MAX as usize {
                    break 'fields;
                }
                unsafe { *field_offsets.add(i) = offset as u32 };
                offset = offset.saturating_add(sz);
                max_align = max_align.max(align_mask);
            }
        }
    }
    let stride = if max_align > 0 {
        (offset + max_align) & !max_align
    } else {
        offset.max(1)
    };
    let mut vwt_flags = max_align as u32;
    if is_non_pod {
        vwt_flags |= VWF_IS_NON_POD;
    }
    if offset > 24 {
        vwt_flags |= VWF_IS_NON_INLINE;
    }
    // SAFETY: Clone safe memcpy-based VWT entrypoints with computed size/stride/flags.
    let vwt = Box::leak(Box::new(unsafe { ptr::read(&raw const VWT_BI64) }));
    vwt.size = offset;
    vwt.stride = stride;
    vwt.flags = vwt_flags;
    unsafe {
        *struct_md.cast::<*const ValueWitnessTable>().sub(1) = vwt;
    }
}

fn proc_maps_cache() -> &'static std::sync::RwLock<Vec<(usize, usize, bool)>> {
    static CACHE: OnceLock<std::sync::RwLock<Vec<(usize, usize, bool)>>> = OnceLock::new();
    CACHE.get_or_init(|| std::sync::RwLock::new(read_proc_maps()))
}

fn read_proc_maps() -> Vec<(usize, usize, bool)> {
    let Ok(maps) = std::fs::read_to_string("/proc/self/maps") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in maps.lines() {
        let mut parts = line.split_whitespace();
        let (Some(range), Some(perms)) = (parts.next(), parts.next()) else {
            continue;
        };
        if !perms.starts_with('r') {
            continue;
        }
        let Some((lo_s, hi_s)) = range.split_once('-') else {
            continue;
        };
        if let (Ok(lo), Ok(hi)) = (
            usize::from_str_radix(lo_s, 16),
            usize::from_str_radix(hi_s, 16),
        ) {
            out.push((lo, hi, perms.starts_with("rw")));
        }
    }
    out.sort_unstable_by_key(|r| r.0);
    out
}

fn check_proc_maps_range(
    maps: &[(usize, usize, bool)],
    addr: usize,
    len: usize,
    need_write: bool,
) -> bool {
    let end = addr.saturating_add(len);
    let idx = maps.partition_point(|r| r.1 <= addr);
    if idx >= maps.len() {
        return false;
    }
    let (lo, hi, writable) = maps[idx];
    addr >= lo && end <= hi && (!need_write || writable)
}

pub(crate) fn is_addr_readable(addr: usize, len: usize) -> bool {
    if len == 0 || addr == 0 {
        return false;
    }
    let cache = proc_maps_cache();
    if let Ok(guard) = cache.read() {
        if check_proc_maps_range(&guard, addr, len, false) {
            return true;
        }
    }
    let fresh = read_proc_maps();
    let ok = check_proc_maps_range(&fresh, addr, len, false);
    if let Ok(mut guard) = cache.write() {
        *guard = fresh;
    }
    ok
}

pub(crate) fn is_addr_writable(addr: usize) -> bool {
    if addr == 0 {
        return false;
    }
    let cache = proc_maps_cache();
    if let Ok(guard) = cache.read() {
        if check_proc_maps_range(&guard, addr, 8, true) {
            return true;
        }
    }
    let fresh = read_proc_maps();
    let ok = check_proc_maps_range(&fresh, addr, 8, true);
    if let Ok(mut guard) = cache.write() {
        *guard = fresh;
    }
    ok
}

/// Returns the field-offset vector address recorded for a Swift class
/// metadata record by `swift_init_class_metadata2`.
#[must_use]
pub fn class_field_offsets_vector(md: usize) -> Option<usize> {
    class_field_vectors().lock().ok()?.get(&md).copied()
}

fn class_field_vectors() -> &'static Mutex<HashMap<usize, usize>> {
    static MAP: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

pub extern "C" fn swift_init_class_metadata2(
    self_md: *mut c_void,
    _flags: usize,
    num_fields: usize,
    field_types: *const *const c_void,
    field_offsets: *mut usize,
) -> MetadataResponse {
    if self_md.is_null() {
        return MetadataResponse {
            value: ptr::null(),
            state: 0,
        };
    }
    // Ensure Swift class metadata has a valid ValueWitnessTable* at `self_md - 8`
    // (macOS fills this for dynamic classes during class initialization).
    unsafe {
        let vwt_slot = self_md.cast::<*const ValueWitnessTable>().sub(1);
        if (*vwt_slot).is_null() {
            *vwt_slot = &raw const VWT_NATIVE_OBJECT;
        }
    }
    if !field_offsets.is_null() {
        class_field_vectors()
            .lock()
            .unwrap()
            .insert(self_md as usize, field_offsets as usize);
    }
    let super_md = unsafe { *self_md.cast::<*const c_void>().add(1) };
    let mut offset: usize = 16; // Swift heap header: isa (8) + refcounts (8)
    let mut max_align: usize = 7;
    if !super_md.is_null() && (super_md as usize) >= 0x10000 && ((super_md as usize) & 7) == 0 {
        // Ensure a Swift superclass with SingletonMetadataInitialization is
        // completed BEFORE reading its instanceSize (otherwise a subclass
        // initialized first sees stale 0/16 and overlaps superclass ivars!).
        if super_md != self_md && is_addr_readable(super_md as usize + 0x40, 8) {
            let super_desc = unsafe { *super_md.cast::<usize>().add(8) };
            if super_desc >= 0x10000 && (super_desc & 3) == 0 && is_addr_readable(super_desc, 0x38)
            {
                let sflags = unsafe { ptr::read_unaligned(super_desc as *const u32) };
                if (sflags & 0x1F) == 16 && ((sflags >> 16) & 0x3) == 1 {
                    let _ = crate::stdlib_extra::swift_get_singleton_metadata(
                        0,
                        super_desc as *const c_void,
                    );
                }
            }
        }
        let mut super_sz = 0usize;
        if is_addr_readable(super_md as usize + 0x30, 6) {
            super_sz = unsafe { ptr::read_unaligned(super_md.cast::<u8>().add(0x30).cast::<u32>()) }
                as usize;
        }
        // Also inspect the superclass's ObjC `class_ro_t->instanceSize` (`ro + 8`),
        // in case it is larger than `super_md + 0x30`.
        let super_ro_raw = if is_addr_readable(super_md as usize + 0x20, 8) {
            (unsafe { *super_md.cast::<usize>().add(4) }) & !7usize
        } else {
            0
        };
        if super_ro_raw >= 0x10000 && is_addr_readable(super_ro_raw + 8, 4) {
            let super_ro_sz =
                unsafe { ptr::read_unaligned((super_ro_raw + 8) as *const u32) } as usize;
            if (16..=4096).contains(&super_ro_sz) && super_ro_sz > super_sz {
                super_sz = super_ro_sz;
            }
        }
        if (16..=4096).contains(&super_sz) {
            offset = super_sz;
        }
        let super_align =
            unsafe { ptr::read_unaligned(super_md.cast::<u8>().add(0x34).cast::<u16>()) } as usize;
        if super_align <= 63 && (super_align + 1).is_power_of_two() {
            max_align = max_align.max(super_align);
        }
        // Inherit superclass Swift metadata slots (vtable entries and superclass generic
        // arguments such as `DefaultKey<T>`'s `T` at +0x68) into any empty slots of `self_md`.
        if is_addr_readable(super_md as usize, 0x50) && unsafe { *super_md.cast::<usize>() } == 0 {
            let super_class_sz =
                unsafe { ptr::read_unaligned(super_md.cast::<u8>().add(0x38).cast::<u32>()) }
                    as usize;
            let super_addr_pt =
                unsafe { ptr::read_unaligned(super_md.cast::<u8>().add(0x3c).cast::<u32>()) }
                    as usize;
            let self_class_sz =
                unsafe { ptr::read_unaligned(self_md.cast::<u8>().add(0x38).cast::<u32>()) }
                    as usize;
            let self_addr_pt =
                unsafe { ptr::read_unaligned(self_md.cast::<u8>().add(0x3c).cast::<u32>()) }
                    as usize;
            let super_tail = super_class_sz.saturating_sub(super_addr_pt).min(2048);
            let self_tail = self_class_sz.saturating_sub(self_addr_pt).min(2048);
            let copy_end_words = super_tail.min(self_tail) / std::mem::size_of::<usize>();
            let self_words = self_md.cast::<usize>();
            let super_words = super_md.cast::<usize>();
            for w in (0x50 / std::mem::size_of::<usize>())..copy_end_words {
                unsafe {
                    if *self_words.add(w) == 0 {
                        let v = *super_words.add(w);
                        if v != 0 {
                            *self_words.add(w) = v;
                        }
                    }
                }
            }
        }
    }
    // Inspect ObjC `class_ro_t->ivars` up front so we can take the max of
    // `TypeLayout` and compile-time `ivar_t` size/alignment (preventing any
    // stored-property overlap when a guest passes a smaller fallback VWT) and
    // propagate computed Swift offsets back into the `__DATA` offset globals.
    let ro_raw = unsafe { *self_md.cast::<usize>().add(4) } & !7usize;
    let ivar_table: Option<(*mut u8, *const u8, usize, usize)> = if ro_raw >= 0x10000 {
        let ro = ro_raw as *mut u8;
        let ivars_ptr = unsafe { *ro.add(0x30).cast::<*const u8>() };
        if (ivars_ptr as usize) >= 0x10000 && ((ivars_ptr as usize) & 7) == 0 {
            let entsize = unsafe { *ivars_ptr.cast::<u32>() } as usize;
            let count = unsafe { *ivars_ptr.add(4).cast::<u32>() } as usize;
            if entsize >= 32 && count > 0 && count <= 256 {
                Some((ro, ivars_ptr, entsize, count))
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };
    if !field_types.is_null() && !field_offsets.is_null() {
        for i in 0..num_fields.min(256) {
            let ft = unsafe { *field_types.add(i) };
            let (mut sz, mut align_mask) = read_safe_type_layout(ft);
            if let Some((_, ivars_ptr, entsize, count)) = ivar_table {
                if i < count {
                    let ivar_entry = unsafe { ivars_ptr.add(8 + i * entsize) };
                    let ivar_align_log2 =
                        unsafe { ptr::read_unaligned(ivar_entry.add(24).cast::<u32>()) } as usize;
                    let ivar_sz =
                        unsafe { ptr::read_unaligned(ivar_entry.add(28).cast::<u32>()) } as usize;
                    if ivar_sz > sz && ivar_sz <= 4096 {
                        sz = ivar_sz;
                    }
                    if ivar_align_log2 <= 6 {
                        let ivar_mask = (1usize << ivar_align_log2) - 1;
                        if ivar_mask > align_mask {
                            align_mask = ivar_mask;
                        }
                    }
                }
            }
            offset = (offset + align_mask) & !align_mask;
            unsafe { *field_offsets.add(i) = offset };
            offset += sz;
            max_align = max_align.max(align_mask);
        }
    }
    let final_size = (offset + max_align) & !max_align;
    unsafe {
        ptr::write_unaligned(
            self_md.cast::<u8>().add(0x30).cast::<u32>(),
            final_size as u32,
        );
        ptr::write_unaligned(
            self_md.cast::<u8>().add(0x34).cast::<u16>(),
            max_align as u16,
        );
    }
    if !field_offsets.is_null() {
        if let Some((ro, ivars_ptr, entsize, count)) = ivar_table {
            let n = count.min(num_fields);
            for i in 0..n {
                let ivar_entry = unsafe { ivars_ptr.add(8 + i * entsize) };
                let offset_var = unsafe { *ivar_entry.cast::<*mut usize>() };
                let ov_addr = offset_var as usize;
                if ov_addr >= 0x10000 && (ov_addr & 7) == 0 && is_addr_writable(ov_addr) {
                    let val = unsafe { *field_offsets.add(i) };
                    unsafe { *offset_var = val };
                }
            }
            if is_addr_writable(ro as usize + 0x08) {
                unsafe {
                    ptr::write_unaligned(ro.add(0x08).cast::<u32>(), final_size as u32);
                }
            }
        }
    }
    // MetadataDependency { nullptr, 0 } => layout complete with no pending dependency.
    MetadataResponse {
        value: ptr::null(),
        state: 0,
    }
}

fn build_swift_string_array_from_cf(items: &[usize]) -> *mut c_void {
    let size = 32 + items.len() * 16;
    let storage = swift_alloc_object(crate::overlays::MD_ARRAY.metadata_ptr(), size, 7);
    if storage.is_null() {
        return ptr::null_mut();
    }
    unsafe {
        let words = storage.cast::<usize>();
        *words.add(2) = items.len(); // +0x10: count
        *words.add(3) = items.len() << 1; // +0x18: capacityAndFlags
        let elems = words.add(4).cast::<crate::overlays::SwiftString>();
        for (i, &elem) in items.iter().enumerate() {
            let s =
                unloved_corefoundation::cfstring_to_rust(elem as *const c_void).unwrap_or_default();
            let ss = crate::overlays::swift_string_from_bytes(s.as_bytes(), s.is_ascii());
            ptr::write_unaligned(elems.add(i), ss);
        }
    }
    storage
}

fn build_swift_any_array_from_cf(items: &[usize]) -> *mut c_void {
    let size = 32 + items.len() * 32;
    let storage = swift_alloc_object(crate::overlays::MD_ARRAY.metadata_ptr(), size, 7);
    if storage.is_null() {
        return ptr::null_mut();
    }
    unsafe {
        let words = storage.cast::<usize>();
        *words.add(2) = items.len(); // +0x10: count
        *words.add(3) = items.len() << 1; // +0x18: capacityAndFlags
        for (i, &elem) in items.iter().enumerate() {
            let slot = words.add(4 + i * 4);
            let is_valid_ptr =
                (0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&elem) && (elem & 7) == 0;
            let md = if let Some(real_md) = lookup_swift_value_type(elem) {
                let _ = swift_retain(elem as *mut c_void);
                real_md
            } else if is_valid_ptr {
                let _ = objc_retain(elem as Id);
                ensure_safe_objc_any_metadata(object_get_class(elem as Id).cast())
            } else {
                0
            };
            *slot = elem;
            *slot.add(1) = 0;
            *slot.add(2) = 0;
            *slot.add(3) = md;
        }
    }
    storage
}

pub(crate) fn swift_type_descriptor_name(target_type: *const c_void) -> Option<&'static str> {
    let addr = target_type as usize;
    if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&addr) || (addr & 7) != 0 {
        return None;
    }
    let kind = unsafe { *target_type.cast::<usize>() };
    // Struct (0x200), Enum (0x201), Optional (0x202)
    if kind != METADATA_KIND_STRUCT && kind != METADATA_KIND_ENUM && kind != 0x202 {
        return None;
    }
    let desc = unsafe { *target_type.cast::<usize>().add(1) };
    if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&desc) || (desc & 3) != 0 {
        return None;
    }
    let flags = unsafe { *(desc as *const u32) };
    let desc_kind = flags & 0x1F;
    if desc_kind != 16 && desc_kind != 17 && desc_kind != 18 {
        return None;
    }
    let name_field = desc + 8;
    let rel = unsafe { *(name_field as *const i32) } as isize;
    let name_addr = (name_field as isize).checked_add(rel)? as usize;
    if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&name_addr) {
        return None;
    }
    // Bounded CStr read: never trust an unbounded NUL-terminated string.
    const MAX_NAME: usize = 4096;
    let mut len = 0usize;
    while len < MAX_NAME {
        if !is_addr_readable(name_addr + len, 1) {
            return None;
        }
        if unsafe { *(name_addr as *const u8).add(len) } == 0 {
            break;
        }
        len += 1;
    }
    if len >= MAX_NAME {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(name_addr as *const u8, len) };
    std::str::from_utf8(bytes).ok()
}

pub extern "C" fn swift_dynamic_cast(
    dest: *mut c_void,
    src: *mut c_void,
    src_type: *const c_void,
    target_type: *const c_void,
    _flags: usize,
) -> bool {
    if dest.is_null() || src.is_null() {
        return false;
    }
    let src_words = src.cast::<usize>();
    let src_kind = if !src_type.is_null() && (src_type as usize) >= 0x0000_0001_0000_0000 {
        unsafe { *src_type.cast::<usize>() }
    } else {
        0
    };
    let (val, val_md) = if src_kind == METADATA_KIND_EXISTENTIAL {
        let (v, m) = unsafe { (*src_words, *src_words.add(3)) };
        let resolved_md = lookup_swift_value_type(v).unwrap_or(m);
        (v, resolved_md)
    } else {
        let first = unsafe { ptr::read_unaligned(src_words) };
        let resolved_md = lookup_swift_value_type(first).unwrap_or(src_type as usize);
        (first, resolved_md)
    };
    let is_valid_obj =
        (0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&val) && (val & 7) == 0;
    let target_name = swift_type_descriptor_name(target_type);
    if target_type == crate::overlays::MD_STRING.metadata_ptr() || target_name == Some("String") {
        if is_valid_obj {
            if let Some(s) = unloved_corefoundation::cfstring_to_rust(val as *const c_void) {
                let ss = crate::overlays::swift_string_from_bytes(s.as_bytes(), s.is_ascii());
                unsafe {
                    ptr::write_unaligned(dest.cast::<crate::overlays::SwiftString>(), ss);
                }
                return true;
            }
        }
        return false;
    }
    if !target_type.is_null() && val_md != 0 && val_md == target_type as usize {
        if src_kind == METADATA_KIND_EXISTENTIAL || lookup_swift_value_type(val).is_some() {
            if let Some(vwt) = unsafe { metadata_vwt(target_type) } {
                let payload = if (vwt.flags & VWF_IS_NON_INLINE) != 0 {
                    if !is_valid_obj {
                        return false;
                    }
                    let align_mask = (vwt.flags & VWF_ALIGNMENT_MASK) as usize;
                    let offset = (16 + align_mask) & !align_mask;
                    unsafe { (val as *mut u8).add(offset).cast::<c_void>() }
                } else {
                    src
                };
                unsafe { (vwt.initialize_with_copy)(dest, payload, target_type) };
                return true;
            }
        }
        unsafe { *dest.cast::<usize>() = val };
        return true;
    }
    if is_valid_obj {
        if let Some(payload) =
            unsafe { unloved_corefoundation::cf_payload_ref(val as *const c_void) }
        {
            match payload {
                unloved_corefoundation::CfPayload::Array(items) => {
                    if target_type == crate::overlays::MD_ARRAY.metadata_ptr()
                        || target_type == MD_ARRAY_OF_STRING.metadata_ptr()
                        || target_type == MD_FALLBACK_ANY.metadata_ptr()
                        || target_name == Some("Array")
                        || target_name == Some("_ContiguousArrayStorage")
                    {
                        let elem_md = if (target_type as usize) >= 0x0000_0001_0000_0000 {
                            unsafe { *target_type.cast::<usize>().add(2) as *const c_void }
                        } else {
                            ptr::null()
                        };
                        let is_string_elem = target_type == MD_ARRAY_OF_STRING.metadata_ptr()
                            || elem_md == crate::overlays::MD_STRING.metadata_ptr()
                            || swift_type_descriptor_name(elem_md) == Some("String");
                        let arr = if is_string_elem {
                            build_swift_string_array_from_cf(items)
                        } else {
                            build_swift_any_array_from_cf(items)
                        };
                        if !arr.is_null() {
                            unsafe { *dest.cast::<*mut c_void>() = arr };
                            return true;
                        }
                    }
                    return false;
                }
                unloved_corefoundation::CfPayload::Dictionary(_) => {
                    if target_type == crate::overlays::MD_DICTIONARY.metadata_ptr()
                        || target_name == Some("Dictionary")
                        || target_name == Some("_NativeDictionary")
                    {
                        let d = crate::stdlib_extra::swift_dict_bridge_from_objc(
                            val as Id,
                            ptr::null(),
                            ptr::null(),
                            ptr::null(),
                        );
                        if !d.is_null() {
                            unsafe { *dest.cast::<*mut c_void>() = d };
                            return true;
                        }
                    }
                    return false;
                }
                unloved_corefoundation::CfPayload::String(s) => {
                    if target_type == crate::overlays::MD_STRING.metadata_ptr()
                        || target_name == Some("String")
                    {
                        let ss =
                            crate::overlays::swift_string_from_bytes(s.as_bytes(), s.is_ascii());
                        unsafe {
                            ptr::write_unaligned(dest.cast::<crate::overlays::SwiftString>(), ss);
                        }
                        return true;
                    }
                }
                unloved_corefoundation::CfPayload::NumberI64(n) => {
                    if target_type == crate::overlays::MD_INT.metadata_ptr()
                        || target_type == crate::overlays::MD_INT64.metadata_ptr()
                        || target_type == crate::overlays::MD_UINT.metadata_ptr()
                        || target_type == crate::overlays::MD_UINT64.metadata_ptr()
                        || matches!(target_name, Some("Int" | "Int64" | "UInt" | "UInt64"))
                    {
                        unsafe { *dest.cast::<i64>() = *n };
                        return true;
                    }
                    if target_type == crate::overlays::MD_INT32.metadata_ptr()
                        || target_type == crate::overlays::MD_UINT32.metadata_ptr()
                        || matches!(target_name, Some("Int32" | "UInt32"))
                    {
                        unsafe { *dest.cast::<i32>() = *n as i32 };
                        return true;
                    }
                }
                unloved_corefoundation::CfPayload::NumberF64(f) => {
                    if target_type == crate::overlays::MD_DOUBLE.metadata_ptr()
                        || target_type == crate::overlays::MD_CGFLOAT.metadata_ptr()
                        || matches!(target_name, Some("Double" | "CGFloat"))
                    {
                        unsafe { *dest.cast::<f64>() = *f };
                        return true;
                    }
                    if target_type == crate::overlays::MD_FLOAT.metadata_ptr()
                        || target_name == Some("Float")
                    {
                        unsafe { *dest.cast::<f32>() = *f as f32 };
                        return true;
                    }
                }
                unloved_corefoundation::CfPayload::Boolean(b)
                    if (target_type == crate::overlays::MD_BOOL.metadata_ptr()
                        || target_name == Some("Bool")) =>
                {
                    unsafe { *dest.cast::<u8>() = u8::from(*b) };
                    return true;
                }
                _ => {}
            }
        }
        let objc_res = swift_dynamic_cast_objc_class(val as *mut c_void, target_type);
        if !objc_res.is_null() {
            unsafe { *dest.cast::<*mut c_void>() = objc_res };
            return true;
        }
    }
    false
}

pub extern "C" fn swift_dynamic_cast_objc_class(
    object: *mut c_void,
    target_class: *const c_void,
) -> *mut c_void {
    if object.is_null() || target_class.is_null() {
        return ptr::null_mut();
    }
    let target_unwrapped = unwrap_objc_class_metadata(target_class);
    let mut cls = object_get_class(object.cast::<ObjcObject>());
    while !cls.is_null() {
        if cls.cast::<c_void>().cast_const() == target_class
            || cls.cast::<c_void>().cast_const() == target_unwrapped
        {
            return object;
        }
        cls = unloved_objc::class_get_superclass(cls);
    }
    ptr::null_mut()
}

pub extern "C" fn swift_dynamic_cast_objc_class_unconditional(
    object: *mut c_void,
    target_class: *const c_void,
    _file: *const c_char,
    _line: u32,
    _col: u32,
) -> *mut c_void {
    let res = swift_dynamic_cast_objc_class(object, target_class);
    if res.is_null() && !object.is_null() {
        let obj_cls = object_get_class(object.cast::<ObjcObject>());
        let got = unsafe { std::ffi::CStr::from_ptr(class_get_name(obj_cls)) }.to_string_lossy();
        let expected = unsafe {
            std::ffi::CStr::from_ptr(class_get_name(target_class.cast_mut().cast::<ObjcClass>()))
        }
        .to_string_lossy();
        tracing::error!(
            "swift_dynamicCastObjCClassUnconditional failed: got {got}, expected {expected}"
        );
    }
    res
}

pub extern "C" fn swift_deleted_method_error() -> ! {
    panic!("Swift runtime fatal: deleted method called");
}

#[repr(C)]
pub struct SwiftOperatingSystemVersion {
    pub major: isize,
    pub minor: isize,
    pub patch: isize,
}

pub static SWIFT_STDLIB_OPERATING_SYSTEM_VERSION: SwiftOperatingSystemVersion =
    SwiftOperatingSystemVersion {
        major: 14,
        minor: 5,
        patch: 0,
    };

// ---------------------------------------------------------------------------
// `_TtCs12_SwiftObject` Objective-C Root Class
// ---------------------------------------------------------------------------

extern "C" fn swift_obj_retain(self_id: Id, _sel: Sel) -> Id {
    swift_retain(self_id.cast::<c_void>()).cast::<ObjcObject>()
}

extern "C" fn swift_obj_release(self_id: Id, _sel: Sel) -> Id {
    swift_release(self_id.cast::<c_void>());
    ptr::null_mut()
}

extern "C" fn swift_obj_self(self_id: Id, _sel: Sel) -> Id {
    self_id
}

extern "C" fn swift_obj_responds_to(self_id: Id, _sel: Sel, a_sel: Sel) -> bool {
    let name = unsafe { sel_get_name(a_sel) };
    let _ = (self_id, name);
    false
}

/// Registers `_TtCs12_SwiftObject` (Swift root class) in `unloved-objc`.
pub fn register_swift_object_class() {
    let mut guard = swift_state().lock().unwrap();
    if guard.swift_object_class != 0 {
        return;
    }
    let cls = register_native_class(
        "_TtCs12_SwiftObject",
        None,
        std::mem::size_of::<SwiftHeapObject>(),
        &[
            ("retain", swift_obj_retain as *const () as usize),
            ("release", swift_obj_release as *const () as usize),
            ("autorelease", swift_obj_self as *const () as usize),
            ("self", swift_obj_self as *const () as usize),
            (
                "respondsToSelector:",
                swift_obj_responds_to as *const () as usize,
            ),
        ],
        &[("self", swift_obj_self as *const () as usize)],
    );
    let meta = object_get_class(cls.cast::<ObjcObject>());
    guard.swift_object_class = cls as usize;
    guard.swift_object_metaclass = meta as usize;
}

#[must_use]
pub fn swift_object_class_addr() -> usize {
    register_swift_object_class();
    let cls = unsafe { objc_get_class(c"_TtCs12_SwiftObject".as_ptr()) };
    cls as usize
}

#[must_use]
pub fn swift_object_metaclass_addr() -> usize {
    register_swift_object_class();
    swift_state().lock().unwrap().swift_object_metaclass
}

pub fn intern_descriptor(key: &str) -> usize {
    let mut guard = swift_state().lock().unwrap();
    if let Some(&addr) = guard.descriptors.get(key) {
        return addr;
    }
    let name_c =
        std::ffi::CString::new(key).unwrap_or_else(|_| std::ffi::CString::new("swift").unwrap());
    let name_ptr = Box::leak(name_c.into_boxed_c_str()).as_ptr();
    let desc = Box::leak(Box::new(AbiDescriptor {
        flags: 0x0001_0003,
        parent: 0,
        name_rel: 0,
        extra0: 0,
        extra1: 0,
        extra2: name_ptr as usize as u32,
    }));
    let addr = (desc as *mut AbiDescriptor) as usize;
    guard.descriptors.insert(key.to_string(), addr);
    guard.desc_names.insert(addr, key.to_string());
    addr
}

/// Returns the mangled symbol name for a descriptor allocated by `intern_descriptor`.
pub fn lookup_interned_descriptor_name(addr: usize) -> Option<String> {
    swift_state()
        .lock()
        .ok()
        .and_then(|g| g.desc_names.get(&addr).cloned())
}

extern "C" fn default_witness_zero() -> usize {
    0
}

pub fn intern_witness_table(key: &str) -> usize {
    let desc_addr = intern_descriptor(key);
    let mut guard = swift_state().lock().unwrap();
    *guard
        .witness_tables
        .entry(key.to_string())
        .or_insert_with(|| {
            let table = Box::leak(Box::new([default_witness_zero as *const () as usize; 16]));
            table[0] = desc_addr;
            (table as *mut [usize; 16]) as usize
        })
}

pub fn intern_objc_wrapper(cls_ptr: usize) -> usize {
    let mut guard = swift_state().lock().unwrap();
    *guard.objc_wrappers.entry(cls_ptr).or_insert_with(|| {
        let md = Box::leak(Box::new(FullTypeMetadata {
            vwt: &raw const VWT_NATIVE_OBJECT,
            kind: METADATA_KIND_OBJC_CLASS_WRAPPER,
            descriptor: cls_ptr as *const c_void,
            extra0: cls_ptr,
            extra1: 0,
            tail: SAFE_MD_TAIL,
        }));
        md.metadata_ptr() as usize
    })
}

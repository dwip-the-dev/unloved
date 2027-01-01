//! Minimal Swift 5/6 symbolic mangled type-name resolver
//! (`\x01` direct and `\x02` indirect relative `ContextDescriptor` references).

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::ptr;
use std::sync::{Mutex, OnceLock};

use crate::abi::{
    metadata_vwt, FullTypeMetadata, MetadataResponse, METADATA_KIND_OPTIONAL, SAFE_MD_TAIL,
    VWF_ALIGNMENT_MASK, VWF_IS_NON_INLINE, VWF_IS_NON_POD, VWT_BI64,
};

#[repr(C)]
pub(crate) struct StdlibGenericDesc {
    flags: u32,
    parent: i32,
    name_rel: i32,
    name_bytes: [u8; 16],
}

static DESC_ARRAY: StdlibGenericDesc = StdlibGenericDesc {
    flags: 17 | 0x80,
    parent: 0,
    name_rel: 4,
    name_bytes: *b"Array\0\0\0\0\0\0\0\0\0\0\0",
};

static DESC_DICTIONARY: StdlibGenericDesc = StdlibGenericDesc {
    flags: 17 | 0x80,
    parent: 0,
    name_rel: 4,
    name_bytes: *b"Dictionary\0\0\0\0\0\0",
};

static DESC_SET: StdlibGenericDesc = StdlibGenericDesc {
    flags: 17 | 0x80,
    parent: 0,
    name_rel: 4,
    name_bytes: *b"Set\0\0\0\0\0\0\0\0\0\0\0\0\0",
};

pub(crate) static DESC_MUTEX: StdlibGenericDesc = StdlibGenericDesc {
    flags: 17 | 0x80,
    parent: 0,
    name_rel: 4,
    name_bytes: *b"Mutex\0\0\0\0\0\0\0\0\0\0\0",
};

#[repr(C)]
struct MutexMetadata {
    vwt: *const crate::abi::ValueWitnessTable,
    kind: usize,
    descriptor: *const c_void,
    value_type: usize,
    field_offsets: [u32; 2],
    tail: [usize; 4],
}

fn mutex_cache() -> &'static Mutex<HashMap<usize, usize>> {
    static MAP: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Constructs a real Swift 6 `Synchronization.Mutex<T>` metadata record with
/// `_lock` (`os_unfair_lock`, 4 bytes) at offset `0` and `_value: T` aligned at
/// `field_offsets[1]` (metadata offset `+0x1c`), so `_value` never overlaps `_lock`.
pub(crate) fn wrap_mutex_metadata(inner_md: usize) -> usize {
    let key = if inner_md < 0x10000 {
        crate::overlays::MD_INT.metadata_ptr() as usize
    } else {
        inner_md
    };
    if let Some(cached) = mutex_cache().lock().ok().and_then(|m| m.get(&key).copied()) {
        return cached;
    }
    let (sz, align_mask) =
        unsafe { metadata_vwt(key as *const c_void) }.map_or((8usize, 7usize), |v| {
            let a = (v.flags & VWF_ALIGNMENT_MASK) as usize;
            let safe_a = if a <= 63 && (a + 1).is_power_of_two() {
                a
            } else {
                7
            };
            (v.size.clamp(1, 4096), safe_a)
        });
    let val_off = (4 + align_mask) & !align_mask;
    let total_sz = val_off + sz;
    let mutex_align = align_mask.max(3);
    let stride = (total_sz + mutex_align) & !mutex_align;
    let mut flags = mutex_align as u32;
    if total_sz > 24 {
        flags |= VWF_IS_NON_INLINE;
    }
    let vwt = Box::leak(Box::new(unsafe { ptr::read(&raw const VWT_BI64) }));
    vwt.size = total_sz;
    vwt.stride = stride.max(8);
    vwt.flags = flags;
    vwt.extra_inhabitant_count = 0;
    let md = Box::leak(Box::new(MutexMetadata {
        vwt,
        kind: crate::abi::METADATA_KIND_STRUCT,
        descriptor: (&raw const DESC_MUTEX).cast(),
        value_type: key,
        field_offsets: [0, val_off as u32],
        tail: [0; 4],
    }));
    let ptr_val = (&raw const md.kind) as usize;
    if let Ok(mut m) = mutex_cache().lock() {
        m.insert(key, ptr_val);
    }
    ptr_val
}

pub extern "C" fn swift_mutex_metadata_accessor(
    _request: usize,
    value_md: *const c_void,
) -> MetadataResponse {
    MetadataResponse {
        value: wrap_mutex_metadata(value_md as usize) as *const c_void,
        state: 0,
    }
}

type StdlibGenericKey = (u8, usize, usize);

fn stdlib_generic_cache() -> &'static Mutex<HashMap<StdlibGenericKey, usize>> {
    static MAP: OnceLock<Mutex<HashMap<StdlibGenericKey, usize>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn make_stdlib_generic_md(
    tag: u8,
    desc: *const StdlibGenericDesc,
    arg0: usize,
    arg1: usize,
) -> usize {
    if let Some(cached) = stdlib_generic_cache()
        .lock()
        .ok()
        .and_then(|m| m.get(&(tag, arg0, arg1)).copied())
    {
        return cached;
    }
    let md = Box::leak(Box::new(FullTypeMetadata {
        vwt: &raw const crate::abi::VWT_BRIDGE_OBJECT,
        kind: crate::abi::METADATA_KIND_STRUCT,
        descriptor: desc.cast(),
        extra0: arg0,
        extra1: arg1,
        tail: SAFE_MD_TAIL,
    }));
    let ptr_val = md.metadata_ptr() as usize;
    if let Ok(mut m) = stdlib_generic_cache().lock() {
        m.insert((tag, arg0, arg1), ptr_val);
    }
    ptr_val
}

fn optional_cache() -> &'static Mutex<HashMap<usize, usize>> {
    static MAP: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Wraps a payload `TypeMetadata*` in a cached Swift single-payload
/// `Optional<T>` metadata with exact `size`, `stride`, `flags`, and
/// `extra_inhabitant_count` so stack allocas always reserve the tag byte.
pub(crate) fn wrap_optional_metadata(inner_md: usize) -> usize {
    if inner_md < 0x10000 {
        return inner_md;
    }
    if let Some(cached) = optional_cache()
        .lock()
        .ok()
        .and_then(|m| m.get(&inner_md).copied())
    {
        return cached;
    }
    let (sz, align_mask, flags, extra) = unsafe { metadata_vwt(inner_md as *const c_void) }.map_or(
        (8usize, 7usize, 7u32, 0u32),
        |v| {
            let a = (v.flags & VWF_ALIGNMENT_MASK) as usize;
            let safe_a = if a <= 63 && (a + 1).is_power_of_two() {
                a
            } else {
                7
            };
            (v.size.min(4096), safe_a, v.flags, v.extra_inhabitant_count)
        },
    );
    let (opt_sz, opt_extra) = if extra >= 1 {
        (sz, extra - 1)
    } else {
        (sz.saturating_add(1), 0)
    };
    let opt_stride = (opt_sz + align_mask) & !align_mask;
    let mut opt_flags = (flags & (VWF_ALIGNMENT_MASK | VWF_IS_NON_POD)) | (align_mask as u32);
    if opt_sz > 24 {
        opt_flags |= VWF_IS_NON_INLINE;
    }
    let vwt = Box::leak(Box::new(unsafe { ptr::read(&raw const VWT_BI64) }));
    vwt.size = opt_sz;
    vwt.stride = opt_stride.max(1);
    vwt.flags = opt_flags;
    vwt.extra_inhabitant_count = opt_extra;
    let md = Box::leak(Box::new(FullTypeMetadata {
        vwt,
        kind: METADATA_KIND_OPTIONAL,
        descriptor: ptr::null(),
        extra0: inner_md,
        extra1: 0,
        tail: SAFE_MD_TAIL,
    }));
    let ptr_val = md.metadata_ptr() as usize;
    if let Ok(mut m) = optional_cache().lock() {
        m.insert(inner_md, ptr_val);
    }
    ptr_val
}

fn apply_optional_suffix(bytes: &[u8], mut md: usize, mut cur: usize) -> (usize, usize) {
    while cur + 2 <= bytes.len() && &bytes[cur..cur + 2] == b"Sg" {
        md = wrap_optional_metadata(md);
        cur += 2;
    }
    (md, cur)
}

fn in_progress() -> &'static Mutex<HashSet<(usize, usize)>> {
    static SET: OnceLock<Mutex<HashSet<(usize, usize)>>> = OnceLock::new();
    SET.get_or_init(|| Mutex::new(HashSet::new()))
}

fn read_rel_ptr(addr: usize) -> usize {
    if addr < 0x10000 {
        return 0;
    }
    // SAFETY: Caller verified `addr` lies inside a loaded Mach-O section.
    let rel = unsafe { ptr::read_unaligned(addr as *const i32) };
    if rel == 0 {
        return 0;
    }
    addr.wrapping_add(rel as isize as usize)
}

fn resolve_symbolic_desc(bytes: &[u8], pos: usize) -> Option<(usize, usize)> {
    let tag = *bytes.get(pos)?;
    if tag != 1 && tag != 2 {
        return None;
    }
    if pos + 5 > bytes.len() {
        return None;
    }
    let ptr_addr = bytes.as_ptr() as usize + pos + 1;
    let rel_target = read_rel_ptr(ptr_addr);
    if rel_target < 0x10000 {
        return None;
    }
    let desc = if tag == 1 {
        rel_target
    } else {
        // Indirect reference: dereference GOT slot pointer.
        if (rel_target & 7) != 0 {
            return None;
        }
        unsafe { ptr::read_unaligned(rel_target as *const usize) }
    };
    if desc < 0x10000 || (desc & 3) != 0 {
        return None;
    }
    Some((desc, pos + 5))
}

fn invoke_descriptor_accessor(desc: usize, args: &[usize]) -> Option<*const c_void> {
    if desc == (&raw const DESC_MUTEX) as usize {
        let inner = args
            .first()
            .copied()
            .unwrap_or_else(|| crate::overlays::MD_INT.metadata_ptr() as usize);
        return Some(wrap_mutex_metadata(inner) as *const c_void);
    }
    let flags = unsafe { ptr::read_unaligned(desc as *const u32) };
    let kind = flags & 0x1F;
    // Class (16), Struct (17), Enum (18)
    if !matches!(kind, 16..=18) {
        return None;
    }
    let access_fn = read_rel_ptr(desc + 0x0c);
    if access_fn < 0x10000 {
        return None;
    }
    let key = (desc, args.first().copied().unwrap_or(0));
    let entered = in_progress()
        .lock()
        .map(|mut s| s.insert(key))
        .unwrap_or(false);
    if !entered {
        return None;
    }

    if std::env::var_os("UNLOVED_EVAL_BODY").is_some() {
        tracing::debug!("invoke_desc desc={desc:#x} flags={flags:#x} kind={kind} access={access_fn:#x} args={args:x?}");
    }
    let is_generic = (flags & 0x80) != 0;
    let resp = if !is_generic || args.is_empty() {
        type AccessFn0 = extern "C" fn(usize) -> MetadataResponse;
        let f: AccessFn0 = unsafe { std::mem::transmute::<usize, AccessFn0>(access_fn) };
        f(0)
    } else {
        let num_params = if kind == 16 {
            unsafe { ptr::read_unaligned((desc + 0x38) as *const u16) as usize }
        } else {
            args.len()
        };
        let fallback_wt = if args.len() < num_params {
            crate::core_extra::default_protocol_witness_table()
        } else {
            0
        };
        type AccessFn3 = extern "C" fn(usize, usize, usize, usize) -> MetadataResponse;
        let f: AccessFn3 = unsafe { std::mem::transmute::<usize, AccessFn3>(access_fn) };
        let a0 = args.first().copied().unwrap_or(0);
        let a1 = args.get(1).copied().unwrap_or(fallback_wt);
        let a2 = args.get(2).copied().unwrap_or(0);
        f(0, a0, a1, a2)
    };

    if let Ok(mut s) = in_progress().lock() {
        s.remove(&key);
    }
    if (resp.value as usize) >= 0x10000 {
        Some(resp.value)
    } else {
        None
    }
}

fn parse_one_type(
    bytes: &[u8],
    mut pos: usize,
    depth: usize,
    outer_args: &[usize],
) -> Option<(usize, usize)> {
    if depth > 6 || pos >= bytes.len() {
        return None;
    }
    let b = bytes[pos];
    if b == b'x' && !outer_args.is_empty() {
        return Some((outer_args[0], pos + 1));
    }
    if b == b'q' {
        if pos + 1 < bytes.len() && bytes[pos + 1] == b'_' && !outer_args.is_empty() {
            return Some((outer_args[0], pos + 2));
        }
        if pos + 2 < bytes.len() && bytes[pos + 1].is_ascii_digit() && bytes[pos + 2] == b'_' {
            let idx = (bytes[pos + 1] - b'0') as usize + 1;
            if let Some(&arg) = outer_args.get(idx) {
                return Some((arg, pos + 3));
            }
        }
    }
    if b == 1 || b == 2 {
        let (desc, next) = resolve_symbolic_desc(bytes, pos)?;
        // External HLE types (e.g. `CGFloat`, `String`, `Int`) resolve via GOT directly
        // to a `TypeMetadata*` rather than a `ContextDescriptor*`.
        if desc >= 0x10000 && (desc & 7) == 0 && crate::abi::is_addr_readable(desc - 8, 8) {
            let maybe_vwt = unsafe { *(desc as *const usize).offset(-1) };
            if (0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&maybe_vwt)
                && (maybe_vwt & 7) == 0
                && crate::abi::is_addr_readable(maybe_vwt, 80)
                && unsafe { crate::abi::metadata_vwt(desc as *const c_void) }.is_some()
            {
                return Some((desc, next));
            }
        }
        // Interned HLE `...Mn` descriptors map directly to their `...N` full metadata
        // only when non-generic (not followed by `y...G`) and not the wildcard `MD_INT` fallback.
        let has_generic_args = next < bytes.len() && bytes[next] == b'y';
        if let Some(name) = crate::abi::lookup_interned_descriptor_name(desc) {
            if !has_generic_args {
                if let Some(prefix) = name.strip_suffix("Mn") {
                    if let Some(md) = crate::resolve_swift_symbol(&format!("{prefix}N")) {
                        if md != crate::overlays::MD_INT.metadata_ptr() as usize
                            && unsafe { crate::abi::metadata_vwt(md as *const c_void) }.is_some()
                        {
                            return Some((md, next));
                        }
                    }
                }
            }
            if name.contains("CGFloat") {
                return Some((crate::overlays::MD_DOUBLE.metadata_ptr() as usize, next));
            }
        }
        let mut cur = next;
        let mut args = Vec::new();
        if cur < bytes.len() && bytes[cur] == b'y' {
            cur += 1;
            while cur < bytes.len() && bytes[cur] != b'G' && args.len() < 3 {
                if bytes[cur] == b'_' {
                    cur += 1;
                    continue;
                }
                if let Some((arg_md, npos)) = parse_one_type(bytes, cur, depth + 1, outer_args) {
                    args.push(arg_md);
                    cur = npos;
                } else {
                    break;
                }
            }
            if cur < bytes.len() && bytes[cur] == b'G' {
                cur += 1;
            }
        }
        if crate::abi::lookup_interned_descriptor_name(desc).is_some() && !args.is_empty() {
            let mut arg_ptrs = [std::ptr::null::<c_void>(); 3];
            for (i, &a) in args.iter().take(3).enumerate() {
                arg_ptrs[i] = a as *const c_void;
            }
            let resp =
                crate::abi::swift_get_generic_metadata(0, arg_ptrs.as_ptr(), desc as *const c_void);
            if std::env::var_os("UNLOVED_EVAL_BODY").is_some() {
                tracing::info!(
                    "symbolic generic HLE desc={desc:#x} name={:?} args={args:x?} -> {:?}",
                    crate::abi::lookup_interned_descriptor_name(desc),
                    resp.value
                );
            }
            if !resp.value.is_null() {
                return Some((resp.value as usize, cur));
            }
        }
        // Skip nominal suffix if present when nested inside a generic argument list.
        let md = invoke_descriptor_accessor(desc, &args)?;
        if std::env::var_os("UNLOVED_EVAL_BODY").is_some() && !args.is_empty() {
            tracing::info!("symbolic guest desc={desc:#x} args={args:x?} -> {md:?}");
        }
        return Some((md as usize, cur));
    }
    if bytes[pos..].starts_with(b"Say") {
        let mut cur = pos + 3;
        if let Some((elem_md, npos)) = parse_one_type(bytes, cur, depth + 1, outer_args) {
            cur = npos;
            if cur < bytes.len() && bytes[cur] == b'G' {
                cur += 1;
            }
            return Some((
                make_stdlib_generic_md(b'A', &raw const DESC_ARRAY, elem_md, 0),
                cur,
            ));
        }
        return Some((
            crate::overlays::MD_ARRAY.metadata_ptr() as usize,
            bytes.len(),
        ));
    }
    if bytes[pos..].starts_with(b"SDy") {
        let mut cur = pos + 3;
        if let Some((key_md, npos1)) = parse_one_type(bytes, cur, depth + 1, outer_args) {
            if let Some((val_md, npos2)) = parse_one_type(bytes, npos1, depth + 1, outer_args) {
                cur = npos2;
                if cur < bytes.len() && bytes[cur] == b'G' {
                    cur += 1;
                }
                return Some((
                    make_stdlib_generic_md(b'D', &raw const DESC_DICTIONARY, key_md, val_md),
                    cur,
                ));
            }
        }
        return Some((
            crate::overlays::MD_DICTIONARY.metadata_ptr() as usize,
            bytes.len(),
        ));
    }
    if bytes[pos..].starts_with(b"Shy") {
        let mut cur = pos + 3;
        if let Some((elem_md, npos)) = parse_one_type(bytes, cur, depth + 1, outer_args) {
            cur = npos;
            if cur < bytes.len() && bytes[cur] == b'G' {
                cur += 1;
            }
            return Some((
                make_stdlib_generic_md(b'S', &raw const DESC_SET, elem_md, 0),
                cur,
            ));
        }
        return Some((crate::overlays::MD_SET.metadata_ptr() as usize, bytes.len()));
    }
    if bytes[pos..].starts_with(b"So") {
        if let Some(cls) = resolve_objc_mangled_class(&bytes[pos..]) {
            return Some((cls, bytes.len()));
        }
        return Some((
            crate::abi::MD_FALLBACK_OBJ.metadata_ptr() as usize,
            bytes.len(),
        ));
    }
    if pos + 2 <= bytes.len() {
        match &bytes[pos..pos + 2] {
            b"SS" => return Some((crate::overlays::MD_STRING.metadata_ptr() as usize, pos + 2)),
            b"Sb" => return Some((crate::overlays::MD_BOOL.metadata_ptr() as usize, pos + 2)),
            b"Si" | b"Su" => {
                return Some((crate::overlays::MD_INT.metadata_ptr() as usize, pos + 2))
            }
            b"Sd" | b"Sf" => {
                return Some((crate::overlays::MD_DOUBLE.metadata_ptr() as usize, pos + 2))
            }
            b"yp" => return Some((crate::abi::MD_FALLBACK_ANY.metadata_ptr() as usize, pos + 2)),
            b"yt" => return Some((crate::overlays::MD_INT.metadata_ptr() as usize, pos + 2)),
            _ => {}
        }
    }
    let _ = &mut pos;
    None
}

/// Resolves a Swift mangled ObjC class name (`So<len><name>C`) to its real
/// `objc_getClass` pointer when registered.
pub(crate) fn resolve_objc_mangled_class(bytes: &[u8]) -> Option<usize> {
    if !bytes.starts_with(b"So") {
        return None;
    }
    let mut i = 2usize;
    let mut name_len = 0usize;
    let mut saw_digit = false;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        saw_digit = true;
        name_len = name_len
            .saturating_mul(10)
            .saturating_add((bytes[i] - b'0') as usize);
        i += 1;
    }
    if !saw_digit || name_len == 0 || i + name_len > bytes.len() {
        return None;
    }
    let name_bytes = &bytes[i..i + name_len];
    let cname = std::ffi::CString::new(name_bytes).ok()?;
    let cls = unsafe { unloved_objc::objc_get_class(cname.as_ptr()) };
    if cls.is_null() {
        None
    } else {
        Some(cls as usize)
    }
}

/// Attempts to resolve a Swift symbolic mangled type name by invoking the
/// referenced `ContextDescriptor`'s own real metadata accessor.
pub fn resolve_symbolic_type_name(bytes: &[u8]) -> Option<*const c_void> {
    resolve_symbolic_type_name_with_args(bytes, &[])
}

pub fn resolve_symbolic_type_name_with_args(
    bytes: &[u8],
    outer_args: &[usize],
) -> Option<*const c_void> {
    if bytes.len() < 5 {
        return None;
    }
    let first = bytes[0];
    if first != 1
        && first != 2
        && !bytes.starts_with(b"Say")
        && !bytes.starts_with(b"SDy")
        && !bytes.starts_with(b"Shy")
    {
        return None;
    }
    // Leave Swift stdlib existential/opaque fast-paths to caller.
    if bytes
        .windows(2)
        .any(|w| w == b"_p" || w == b"QP" || w == b"Qo")
    {
        return None;
    }
    parse_one_type(bytes, 0, 0, outer_args).map(|(md, cur)| {
        let (wrapped, _) = apply_optional_suffix(bytes, md, cur);
        wrapped as *const c_void
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optional_wrapper_reserves_tag_byte_when_no_extra_inhabitants() {
        let opt_int = wrap_optional_metadata(crate::overlays::MD_INT.metadata_ptr() as usize);
        let vwt = unsafe { metadata_vwt(opt_int as *const c_void) }.expect("vwt");
        assert_eq!(vwt.size, 9);
        assert_eq!(vwt.stride, 16);
        assert_eq!(vwt.extra_inhabitant_count, 0);

        let opt_bool = wrap_optional_metadata(crate::overlays::MD_BOOL.metadata_ptr() as usize);
        let bvwt = unsafe { metadata_vwt(opt_bool as *const c_void) }.expect("vwt");
        assert_eq!(bvwt.size, 1);
        assert_eq!(bvwt.extra_inhabitant_count, 253);

        let opt_str = wrap_optional_metadata(crate::overlays::MD_STRING.metadata_ptr() as usize);
        let svwt = unsafe { metadata_vwt(opt_str as *const c_void) }.expect("vwt");
        assert_eq!(svwt.size, 17);
        assert_eq!(svwt.stride, 24);
    }
}

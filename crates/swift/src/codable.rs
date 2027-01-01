//! Real Swift `Codable` / `JSONDecoder` / `Decoder` runtime backed by `serde_json`.

use std::ffi::c_void;
use std::ptr;

use serde_json::Value as JsonValue;

use crate::abi::{is_addr_readable, metadata_vwt, swift_alloc_object, VWT_NATIVE_OBJECT};
use crate::overlays::{
    swift_string_from_bytes, swift_string_to_rust, SwiftString, MD_BOOL, MD_DICTIONARY, MD_DOUBLE,
    MD_INT, MD_STRING,
};
use crate::stdlib_extra::swift_string_hash_value;

#[repr(C)]
struct JsonNodeObj {
    _metadata: *const c_void,
    _ref_counts: u64,
    val_ptr: *mut JsonValue,
    key_md: usize,
    key_ck_wt: usize,
}

#[repr(C)]
struct SimpleTypeMetadata {
    vwt: *const crate::abi::ValueWitnessTable,
    kind: usize,
}

unsafe impl Sync for SimpleTypeMetadata {}

impl SimpleTypeMetadata {
    const fn metadata_ptr(&'static self) -> *const c_void {
        (&raw const self.kind).cast()
    }
}

static MD_JSON_NODE: SimpleTypeMetadata = SimpleTypeMetadata {
    vwt: &raw const VWT_NATIVE_OBJECT,
    kind: 0,
};

fn alloc_json_node(val: JsonValue) -> *mut JsonNodeObj {
    let boxed = Box::into_raw(Box::new(val));
    let obj = Box::new(JsonNodeObj {
        _metadata: MD_JSON_NODE.metadata_ptr(),
        _ref_counts: u64::MAX,
        val_ptr: boxed,
        key_md: 0,
        key_ck_wt: 0,
    });
    Box::into_raw(obj)
}

fn data_to_bytes(d0: u64, d1: u64) -> Option<Vec<u8>> {
    let ns_data = crate::network_and_ui::swift_data_to_objc_raw(d0, d1);
    if !ns_data.is_null() {
        let len = unloved_corefoundation::cf_data_get_length(ns_data.cast());
        let ptr = unloved_corefoundation::cf_data_get_byte_ptr(ns_data.cast());
        if !ptr.is_null() && len >= 0 {
            let slice = unsafe { std::slice::from_raw_parts(ptr, len as usize) };
            let out = slice.to_vec();
            unloved_objc::objc_release(ns_data);
            return Some(out);
        }
        unloved_objc::objc_release(ns_data);
    }
    // Inline Swift Data representation (up to 14 bytes in `d0, d1` with length in high byte of `d1`).
    let tag = (d1 >> 56) & 0xff;
    if tag <= 14 {
        let mut bytes = [0u8; 16];
        bytes[..8].copy_from_slice(&d0.to_le_bytes());
        bytes[8..16].copy_from_slice(&d1.to_le_bytes());
        return Some(bytes[..tag as usize].to_vec());
    }
    None
}

fn read_rel_i32(field_addr: usize) -> usize {
    if !is_addr_readable(field_addr, 4) {
        return 0;
    }
    let rel = unsafe { ptr::read_unaligned(field_addr as *const i32) };
    if rel == 0 {
        0
    } else {
        field_addr.wrapping_add(rel as isize as usize)
    }
}

fn descriptor_name(desc: usize) -> Option<String> {
    if !is_addr_readable(desc, 16) {
        return None;
    }
    let name_addr = read_rel_i32(desc + 8);
    if name_addr < 0x10000 || !is_addr_readable(name_addr, 1) {
        return None;
    }
    let mut len = 0usize;
    while len < 128 && is_addr_readable(name_addr + len, 1) {
        let b = unsafe { *(name_addr as *const u8).add(len) };
        if b == 0 {
            break;
        }
        len += 1;
    }
    let bytes = unsafe { std::slice::from_raw_parts(name_addr as *const u8, len) };
    Some(String::from_utf8_lossy(bytes).into_owned())
}

fn decodable_protocol_descriptor() -> usize {
    crate::resolve_swift_symbol("$sSeMp").unwrap_or(0)
}

#[cfg(target_arch = "x86_64")]
core::arch::global_asm!(
    r#"
    .globl unloved_call_decodable_init
    .type unloved_call_decodable_init, @function
unloved_call_decodable_init:
    // rdi = dst (sret), rsi = decoder_existential, rdx = md, rcx = decodable_wt, r8 = init_fn
    push r12
    push r13
    sub rsp, 8
    xor r12d, r12d
    mov rax, rdi
    mov rdi, rsi
    mov rsi, rdx
    mov rdx, rcx
    mov r13, rsi
    call r8
    mov rax, r12
    add rsp, 8
    pop r13
    pop r12
    ret

    .globl unloved_call_coding_key_string_value
    .type unloved_call_coding_key_string_value, @function
unloved_call_coding_key_string_value:
    // rdi = key_ptr, rsi = key_md, rdx = coding_key_wt, rcx = getter_fn
    push r13
    mov r13, rdi
    mov rdi, rsi
    mov rsi, rdx
    call rcx
    pop r13
    ret

    .globl unloved_swift_json_decoder_decode_thunk
    .type unloved_swift_json_decoder_decode_thunk, @function
unloved_swift_json_decoder_decode_thunk:
    // SwiftCC: rax = sret, rdi = type_md, rsi = d0, rdx = d1, rcx = T_md, r8 = decodable_wt, r13 = self
    sub rsp, 8
    mov rcx, r8
    mov r8, rax
    call {inner}
    mov r12, rax
    add rsp, 8
    ret
    "#,
    inner = sym json_decoder_decode_inner,
);

#[cfg(target_arch = "x86_64")]
extern "C" {
    fn unloved_call_decodable_init(
        dst: *mut u8,
        decoder_ex: *const [usize; 5],
        md: *const c_void,
        wt: *const c_void,
        init_fn: usize,
    ) -> usize;
    fn unloved_call_coding_key_string_value(
        key_ptr: *const c_void,
        key_md: *const c_void,
        wt: *const c_void,
        getter_fn: usize,
    ) -> SwiftString;
    pub fn unloved_swift_json_decoder_decode_thunk();
}

fn store_optional_tag(dst: *mut u8, payload_md: *const c_void, is_none: bool) {
    if let Some(vwt) = unsafe { metadata_vwt(payload_md) } {
        let f: extern "C" fn(*mut u8, u32, u32, *const c_void) =
            unsafe { std::mem::transmute(vwt.store_enum_tag_single_payload) };
        f(dst, if is_none { 1 } else { 0 }, 1, payload_md);
    } else {
        unsafe { *dst = u8::from(is_none) };
    }
}

fn decode_value_into(
    val: &JsonValue,
    md: *const c_void,
    decodable_wt: *const c_void,
    dst: *mut u8,
) -> Result<(), String> {
    if md.is_null() || dst.is_null() {
        return Err("null metadata or destination".to_string());
    }
    let _kind = if is_addr_readable(md as usize, 8) {
        unsafe { *(md.cast::<usize>()) }
    } else {
        0
    };
    let _desc = if _kind == 0x200 || _kind == 0x202 {
        unsafe { *(md.cast::<usize>().add(1)) }
    } else {
        0
    };
    let _dname = if _desc != 0 {
        descriptor_name(_desc).unwrap_or_default()
    } else {
        String::new()
    };
    let _name = if _kind == 0x200 || _kind == 0x202 {
        _dname.clone()
    } else if md == MD_STRING.metadata_ptr() {
        "String".into()
    } else if md == MD_INT.metadata_ptr() {
        "Int".into()
    } else if md == MD_BOOL.metadata_ptr() {
        "Bool".into()
    } else if md == MD_DOUBLE.metadata_ptr() {
        "Double".into()
    } else {
        format!("kind={_kind:#x}")
    };
    if md == MD_STRING.metadata_ptr() {
        let s = val.as_str().ok_or_else(|| "expected string".to_string())?;
        let ss = swift_string_from_bytes(s.as_bytes(), s.is_ascii());
        unsafe { ptr::write(dst.cast::<SwiftString>(), ss) };
        return Ok(());
    }
    if md == MD_BOOL.metadata_ptr() {
        let b = val.as_bool().ok_or_else(|| "expected bool".to_string())?;
        unsafe { *dst = u8::from(b) };
        return Ok(());
    }
    if md == MD_INT.metadata_ptr() {
        let i = val.as_i64().ok_or_else(|| "expected int".to_string())?;
        unsafe { ptr::write(dst.cast::<isize>(), i as isize) };
        return Ok(());
    }
    if md == MD_DOUBLE.metadata_ptr() {
        let d = val.as_f64().ok_or_else(|| "expected double".to_string())?;
        unsafe { ptr::write(dst.cast::<f64>(), d) };
        return Ok(());
    }

    let kind = unsafe { *(md.cast::<usize>()) };
    if kind == 0x200 || kind == 0x202 {
        let desc = unsafe { *(md.cast::<usize>().add(1)) };
        let name = descriptor_name(desc).unwrap_or_default();
        if name == "Optional" && kind == 0x202 {
            let wrapped = unsafe { *(md.cast::<*const c_void>().add(2)) };
            if val.is_null() {
                store_optional_tag(dst, wrapped, true);
                return Ok(());
            }
            let wt = crate::abi::swift_conforms_to_protocol(
                wrapped,
                decodable_protocol_descriptor() as *const c_void,
            );
            decode_value_into(val, wrapped, wt, dst)?;
            store_optional_tag(dst, wrapped, false);
            return Ok(());
        }
        if name == "Array" {
            let elem_md = unsafe { *(md.cast::<*const c_void>().add(2)) };
            let arr = val.as_array().ok_or_else(|| "expected array".to_string())?;
            let ekind = if is_addr_readable(elem_md as usize, 8) {
                unsafe { *(elem_md.cast::<usize>()) }
            } else {
                0
            };
            let edesc = if ekind == 0x200 || ekind == 0x202 {
                unsafe { *(elem_md.cast::<usize>().add(1)) }
            } else {
                0
            };
            let _ename = if edesc != 0 {
                descriptor_name(edesc).unwrap_or_default()
            } else {
                String::new()
            };
            let _vwt = unsafe { *(elem_md.cast::<usize>().sub(1)) };
            let _w0 = unsafe { *(elem_md.cast::<usize>()) };
            let _w1 = unsafe { *(elem_md.cast::<usize>().add(1)) };

            let elem_vwt = unsafe { metadata_vwt(elem_md) };

            let stride = elem_vwt.map(|v| v.stride.max(1)).unwrap_or(16);
            let align_mask = elem_vwt.map(|v| (v.flags & 0xff) as usize).unwrap_or(7);
            let header_size = (32 + align_mask) & !align_mask;
            let total = header_size + arr.len().saturating_mul(stride);
            let storage = swift_alloc_object(
                crate::overlays::MD_ARRAY.metadata_ptr(),
                total.max(32),
                align_mask.max(7),
            );

            if storage.is_null() {
                return Err("array alloc failed".to_string());
            }
            let elem_wt = crate::abi::swift_conforms_to_protocol(
                elem_md,
                decodable_protocol_descriptor() as *const c_void,
            );
            unsafe {
                let words = storage.cast::<usize>();
                *words.add(2) = arr.len();
                *words.add(3) = arr.len() << 1;
                let data_base = storage.cast::<u8>().add(header_size);
                for (i, elem) in arr.iter().enumerate() {
                    decode_value_into(elem, elem_md, elem_wt, data_base.add(i * stride))?;
                }
                ptr::write(dst.cast::<*mut c_void>(), storage);
            }
            return Ok(());
        }
        if name == "Dictionary" {
            let _key_md = unsafe { *(md.cast::<*const c_void>().add(2)) };
            let val_md = unsafe { *(md.cast::<*const c_void>().add(3)) };
            let map = val
                .as_object()
                .ok_or_else(|| "expected dictionary".to_string())?;
            if map.is_empty() {
                unsafe {
                    ptr::write(
                        dst.cast::<*const c_void>(),
                        (&raw const crate::overlays::SWIFT_EMPTY_DICTIONARY_SINGLETON).cast(),
                    );
                }
                return Ok(());
            }
            let val_vwt = unsafe { metadata_vwt(val_md) };
            let val_stride = val_vwt.map(|v| v.stride.max(1)).unwrap_or(8);
            let val_align = val_vwt.map(|v| (v.flags & 0xff) as usize).unwrap_or(7);
            let count = map.len();
            let mut scale: u8 = 1;
            while (1usize << scale) < count * 2 {
                scale += 1;
            }
            let bucket_count = 1usize << scale;
            let mask = bucket_count - 1;
            let bitset_words = bucket_count.div_ceil(64);
            let header_bytes = 0x40 + bitset_words * 8;
            let keys_offset = (header_bytes + 15) & !15;
            let vals_offset = (keys_offset + bucket_count * 16 + val_align) & !val_align;
            let total_bytes = vals_offset + bucket_count * val_stride;

            let storage = swift_alloc_object(MD_DICTIONARY.metadata_ptr(), total_bytes, 7);
            if storage.is_null() {
                return Err("dict alloc failed".to_string());
            }
            let val_wt = crate::abi::swift_conforms_to_protocol(
                val_md,
                decodable_protocol_descriptor() as *const c_void,
            );
            let base = storage.cast::<u8>();
            unsafe {
                ptr::write_bytes(base.add(0x10), 0, total_bytes - 0x10);
                let words = base.cast::<usize>();
                let keys_ptr = base.add(keys_offset).cast::<SwiftString>();
                let vals_ptr = base.add(vals_offset);
                let bitset_ptr = base.add(0x40).cast::<u64>();
                *words.add(2) = count;
                *words.add(3) = (bucket_count * 3) / 4;
                *base.add(0x20) = scale;
                *words.add(5) = 0;
                *words.add(6) = keys_ptr as usize;
                *words.add(7) = vals_ptr as usize;

                for (k, v) in map {
                    let ss = swift_string_from_bytes(k.as_bytes(), k.is_ascii());
                    let hash = swift_string_hash_value(ss.count_and_flags, ss.object) as usize;
                    let mut bucket = hash & mask;
                    loop {
                        let w_idx = bucket >> 6;
                        let bit = 1u64 << (bucket & 63);
                        if (*bitset_ptr.add(w_idx) & bit) == 0 {
                            *bitset_ptr.add(w_idx) |= bit;
                            ptr::write(keys_ptr.add(bucket), ss);
                            decode_value_into(
                                v,
                                val_md,
                                val_wt,
                                vals_ptr.add(bucket * val_stride),
                            )?;
                            break;
                        }
                        bucket = (bucket + 1) & mask;
                    }
                }
                ptr::write(dst.cast::<*mut c_void>(), storage);
            }
            return Ok(());
        }
    }

    // Fallback to `Decodable.init(from: Decoder)` witness on the target type.
    let wt = if !decodable_wt.is_null() {
        decodable_wt
    } else {
        crate::abi::swift_conforms_to_protocol(md, decodable_protocol_descriptor() as *const c_void)
    };
    if wt.is_null() || !is_addr_readable(wt as usize, 16) {
        let name = if is_addr_readable(md as usize, 16) {
            let k = unsafe { *(md.cast::<usize>()) };
            if k == 0x200 || k == 0x202 || k == 0x201 {
                descriptor_name(unsafe { *(md.cast::<usize>().add(1)) }).unwrap_or_default()
            } else {
                format!("kind={k:#x}")
            }
        } else {
            String::new()
        };
        return Err(format!(
            "missing Decodable witness table for md={md:p} ({name})"
        ));
    }
    let init_fn = unsafe { *(wt.cast::<usize>().add(1)) };
    if init_fn < 0x10000 {
        return Err("missing Decodable.init(from:)".to_string());
    }
    let node = alloc_json_node(val.clone());
    let ex: [usize; 5] = [
        node as usize,
        0,
        0,
        MD_JSON_NODE.metadata_ptr() as usize,
        (&raw const WT_JSON_DECODER) as usize,
    ];
    #[cfg(target_arch = "x86_64")]
    {
        let err = unsafe { unloved_call_decodable_init(dst, &raw const ex, md, wt, init_fn) };
        if err != 0 {
            return Err("Decodable.init(from:) threw".to_string());
        }
        Ok(())
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let _ = (node, ex, init_fn);
        Err("unsupported arch".to_string())
    }
}

extern "C" fn json_decoder_decode_inner(
    type_md: *const c_void,
    d0: u64,
    d1: u64,
    decodable_wt: *const c_void,
    sret: *mut u8,
) -> usize {
    let Some(bytes) = data_to_bytes(d0, d1) else {
        tracing::warn!("JSONDecoder.decode: data_to_bytes returned None (d0={d0:#x}, d1={d1:#x})");
        return crate::network_and_ui::unloved_swift_make_unsupported_error() as usize;
    };
    let Ok(val) = serde_json::from_slice::<JsonValue>(&bytes) else {
        tracing::warn!(
            "JSONDecoder.decode: serde_json parse failed (len={})",
            bytes.len()
        );
        return crate::network_and_ui::unloved_swift_make_unsupported_error() as usize;
    };
    match decode_value_into(&val, type_md, decodable_wt, sret) {
        Ok(()) => 0,
        Err(e) => {
            let kind = if is_addr_readable(type_md as usize, 16) {
                unsafe { *(type_md.cast::<usize>()) }
            } else {
                0
            };
            let name = if kind == 0x200 || kind == 0x202 {
                let desc = unsafe { *(type_md.cast::<usize>().add(1)) };
                descriptor_name(desc).unwrap_or_default()
            } else {
                String::new()
            };
            tracing::warn!(
                "JSONDecoder.decode failed: {e} (md={type_md:p}, kind={kind:#x}, name='{name}', wt={decodable_wt:p})"
            );
            crate::network_and_ui::unloved_swift_make_unsupported_error() as usize
        }
    }
}

#[cfg(target_arch = "x86_64")]
core::arch::global_asm!(
    r#"
    .globl unloved_swift_data_contents_of_url_thunk
    .type unloved_swift_data_contents_of_url_thunk, @function
unloved_swift_data_contents_of_url_thunk:
    // SwiftCC: rdi = *const URL (or CFURLRef), rsi = options
    // Returns: rax = data_word0 (CFDataRef), rdx = data_word1 (0), r12 = error (0 on success)
    push rbp
    mov rbp, rsp
    sub rsp, 32
    mov rdx, rsp
    call {inner}
    mov r12, [rsp]
    mov rax, [rsp + 8]
    mov rdx, [rsp + 16]
    leave
    ret
    "#,
    inner = sym swift_data_contents_of_url_inner,
);

#[cfg(target_arch = "x86_64")]
extern "C" {
    fn unloved_swift_data_contents_of_url_thunk();
}

extern "C" fn swift_data_contents_of_url_inner(
    url_arg: *const c_void,
    _opts: usize,
    out: *mut [usize; 3],
) {
    let url = if url_arg.is_null() {
        ptr::null()
    } else if unloved_corefoundation::is_cf_object(url_arg) {
        url_arg
    } else if is_addr_readable(url_arg as usize, 8) {
        unsafe { *(url_arg.cast::<*const c_void>()) }
    } else {
        ptr::null()
    };
    let path_str = if !url.is_null() {
        let cf = unloved_corefoundation::cf_url_copy_file_system_path(url, 0);
        if !cf.is_null() {
            let s = unloved_corefoundation::cfstring_to_rust(cf);
            unloved_corefoundation::cf_release(cf.cast());
            s
        } else {
            unloved_corefoundation::cfstring_to_rust(url)
        }
    } else {
        None
    };
    if let Some(p) = path_str {
        if let Ok(bytes) = std::fs::read(&p) {
            let cf_data = unsafe {
                unloved_corefoundation::cf_data_create(
                    ptr::null(),
                    bytes.as_ptr(),
                    bytes.len() as isize,
                )
            };
            unsafe { *out = [0, cf_data as usize, 0] };
            return;
        }
    }
    unsafe {
        *out = [
            crate::network_and_ui::unloved_swift_make_unsupported_error() as usize,
            0,
            0,
        ];
    }
}

// ---- Decoder & KeyedDecodingContainer witnesses ----

extern "C" fn decoder_coding_path(_self_ptr: *const c_void) -> *const c_void {
    (&raw const crate::overlays::SWIFT_EMPTY_ARRAY_STORAGE).cast()
}

extern "C" fn decoder_user_info(_self_ptr: *const c_void) -> *const c_void {
    (&raw const crate::overlays::SWIFT_EMPTY_DICTIONARY_SINGLETON).cast()
}

#[cfg(target_arch = "x86_64")]
core::arch::global_asm!(
    r#"
    .globl unloved_decoder_container_keyed_by_dispatch
    .type unloved_decoder_container_keyed_by_dispatch, @function
unloved_decoder_container_keyed_by_dispatch:
    // SwiftCC protocol dispatch thunk:
    //   rax = sret, rdi = key_md, rsi = key_md, rdx = key_ck_wt
    //   rcx = self_md, r8 = self_wt, r13 = self_ptr
    test r8, r8
    je 1f
    mov r9, [r8 + 24]
    test r9, r9
    je 1f
    jmp r9
1:
    xor r12d, r12d
    ret

    .globl unloved_decoder_single_value_dispatch
    .type unloved_decoder_single_value_dispatch, @function
unloved_decoder_single_value_dispatch:
    // self_wt is in rsi (single argless throwing method on existential)
    test rsi, rsi
    je 1f
    mov r9, [rsi + 40]
    test r9, r9
    je 1f
    jmp r9
1:
    xor r12d, r12d
    ret

    .globl unloved_decoder_container_keyed_by_thunk
    .type unloved_decoder_container_keyed_by_thunk, @function
unloved_decoder_container_keyed_by_thunk:
    // SwiftCC protocol witness:
    //   rax = sret (*mut *mut JsonNodeObj)
    //   rdi = key_md, rsi = key_md, rdx = key_ck_wt
    //   r13 = pointer to existential inline buffer ([0] = JsonNodeObj*)
    xor r12d, r12d
    test rax, rax
    je 1f
    test r13, r13
    je 1f
    mov rcx, [r13]
    test rcx, rcx
    je 1f
    mov [rcx + 24], rsi
    mov [rcx + 32], rdx
    mov [rax], rcx
1:
    ret
    "#,
);

#[cfg(target_arch = "x86_64")]
extern "C" {
    fn unloved_decoder_container_keyed_by_dispatch();
    fn unloved_decoder_single_value_dispatch();
    fn unloved_decoder_container_keyed_by_thunk();
}

#[cfg(not(target_arch = "x86_64"))]
extern "C" fn decoder_container_keyed_by(
    _key_type: *const c_void,
    _key_ck_wt: *const c_void,
    _self_ptr: *const c_void,
) -> *const JsonNodeObj {
    ptr::null()
}

#[repr(C)]
struct WitnessTable6([*const c_void; 6]);
unsafe impl Sync for WitnessTable6 {}

static WT_JSON_DECODER: WitnessTable6 = WitnessTable6([
    ptr::null(),
    decoder_coding_path as *const c_void,
    decoder_user_info as *const c_void,
    {
        #[cfg(target_arch = "x86_64")]
        {
            unloved_decoder_container_keyed_by_thunk as *const c_void
        }
        #[cfg(not(target_arch = "x86_64"))]
        {
            decoder_container_keyed_by as *const c_void
        }
    },
    decoder_coding_path as *const c_void,
    decoder_coding_path as *const c_void,
]);

fn extract_coding_key_name(
    key_ptr: *const c_void,
    key_md: *const c_void,
    ck_wt: *const c_void,
) -> Option<String> {
    if key_ptr.is_null() {
        return None;
    }
    // `CodingKey` inherits `CustomDebugStringConvertible` (wt[1]) and
    // `CustomStringConvertible` (wt[2]), so `stringValue.getter` is at `wt[3]`.
    if !ck_wt.is_null() && is_addr_readable(ck_wt as usize, 32) {
        let getter = unsafe { *(ck_wt.cast::<usize>().add(3)) };
        if getter >= 0x10000 && (getter & 1) == 0 {
            #[cfg(target_arch = "x86_64")]
            {
                let ss =
                    unsafe { unloved_call_coding_key_string_value(key_ptr, key_md, ck_wt, getter) };
                return Some(swift_string_to_rust(ss));
            }
        }
    }
    None
}

unsafe fn node_json(container: *const JsonNodeObj) -> Option<&'static JsonValue> {
    if container.is_null() {
        return None;
    }
    let vp = unsafe { (*container).val_ptr };
    if vp.is_null() {
        None
    } else {
        Some(unsafe { &*vp })
    }
}

#[cfg(target_arch = "x86_64")]
core::arch::global_asm!(
    r#"
    .globl unloved_kdc_decode_generic_thunk
    .type unloved_kdc_decode_generic_thunk, @function
unloved_kdc_decode_generic_thunk:
    // SwiftCC: rax = sret, rdi = target_md, rsi = key_ptr, rdx = key_md, rcx = T_md, r8 = decodable_wt, r9 = ck_wt?, r13 = *container
    push rbp
    mov rbp, rsp
    sub rsp, 16
    mov [rsp], rax
    mov rax, r13
    test rax, rax
    je 1f
    mov rax, [rax]
1:
    sub rsp, 8
    push rax
    mov rax, r8
    mov r8, rdx
    mov rcx, rax
    mov rdx, rsi
    mov rsi, rdi
    mov rdi, [rsp + 16]
    call {inner}
    add rsp, 16
    mov r12, rax
    leave
    ret
    "#,
    inner = sym kdc_decode_generic_inner,
);

#[cfg(target_arch = "x86_64")]
extern "C" {
    fn unloved_kdc_decode_generic_thunk();
}

extern "C" fn kdc_decode_generic_inner(
    sret: *mut u8,
    target_md: *const c_void,
    key_ptr: *const c_void,
    decodable_wt: *const c_void,
    key_md: *const c_void,
    ck_wt: *const c_void,
    container: *const JsonNodeObj,
) -> usize {
    let Some(val) = (unsafe { node_json(container) }) else {
        tracing::warn!("kdc_decode_generic: missing json node");
        return crate::network_and_ui::unloved_swift_make_unsupported_error() as usize;
    };
    let (eff_key_md, eff_ck_wt) = unsafe {
        let kmd = if (*container).key_md != 0 {
            (*container).key_md as *const c_void
        } else {
            key_md
        };
        let cwt = if (*container).key_ck_wt != 0 {
            (*container).key_ck_wt as *const c_void
        } else {
            ck_wt
        };
        (kmd, cwt)
    };
    let Some(key) = extract_coding_key_name(key_ptr, eff_key_md, eff_ck_wt) else {
        tracing::warn!("kdc_decode_generic: failed to extract coding key name");
        return crate::network_and_ui::unloved_swift_make_unsupported_error() as usize;
    };
    let Some(field) = val.get(&key) else {
        tracing::warn!("kdc_decode_generic: missing key '{key}'");
        return crate::network_and_ui::unloved_swift_make_unsupported_error() as usize;
    };
    match decode_value_into(field, target_md, decodable_wt, sret) {
        Ok(()) => 0,
        Err(e) => {
            tracing::warn!("kdc_decode_generic failed for key '{key}': {e}");
            crate::network_and_ui::unloved_swift_make_unsupported_error() as usize
        }
    }
}

#[cfg(target_arch = "x86_64")]
core::arch::global_asm!(
    r#"
    .globl unloved_kdc_decode_if_present_generic_thunk
    .type unloved_kdc_decode_if_present_generic_thunk, @function
unloved_kdc_decode_if_present_generic_thunk:
    // SwiftCC: rax = sret, rdi = target_md, rsi = key_ptr, rdx = key_md, rcx = T_md, r8 = decodable_wt, r9 = ck_wt?, r13 = *container
    push rbp
    mov rbp, rsp
    sub rsp, 16
    mov [rsp], rax
    mov rax, r13
    test rax, rax
    je 1f
    mov rax, [rax]
1:
    sub rsp, 8
    push rax
    mov rax, r8
    mov r8, rdx
    mov rcx, rax
    mov rdx, rsi
    mov rsi, rdi
    mov rdi, [rsp + 16]
    call {inner}
    add rsp, 16
    mov r12, rax
    leave
    ret
    "#,
    inner = sym kdc_decode_if_present_generic_inner,
);

#[cfg(target_arch = "x86_64")]
extern "C" {
    fn unloved_kdc_decode_if_present_generic_thunk();
}

extern "C" fn kdc_decode_if_present_generic_inner(
    sret: *mut u8,
    target_md: *const c_void,
    key_ptr: *const c_void,
    decodable_wt: *const c_void,
    key_md: *const c_void,
    ck_wt: *const c_void,
    container: *const JsonNodeObj,
) -> usize {
    let Some(val) = (unsafe { node_json(container) }) else {
        store_optional_tag(sret, target_md, true);
        return 0;
    };
    let (eff_key_md, eff_ck_wt) = unsafe {
        let kmd = if (*container).key_md != 0 {
            (*container).key_md as *const c_void
        } else {
            key_md
        };
        let cwt = if (*container).key_ck_wt != 0 {
            (*container).key_ck_wt as *const c_void
        } else {
            ck_wt
        };
        (kmd, cwt)
    };
    let Some(key) = extract_coding_key_name(key_ptr, eff_key_md, eff_ck_wt) else {
        store_optional_tag(sret, target_md, true);
        return 0;
    };
    let Some(field) = val.get(&key) else {
        store_optional_tag(sret, target_md, true);
        return 0;
    };
    if field.is_null() {
        store_optional_tag(sret, target_md, true);
        return 0;
    }
    match decode_value_into(field, target_md, decodable_wt, sret) {
        Ok(()) => {
            store_optional_tag(sret, target_md, false);
            0
        }
        Err(e) => {
            tracing::warn!("kdc_decode_if_present_generic failed for key '{key}': {e}");
            crate::network_and_ui::unloved_swift_make_unsupported_error() as usize
        }
    }
}

#[cfg(target_arch = "x86_64")]
core::arch::global_asm!(
    r#"
    .globl unloved_kdc_decode_string_thunk
    .type unloved_kdc_decode_string_thunk, @function
unloved_kdc_decode_string_thunk:
    // SwiftCC: rdi = key_ptr, rsi = key_md, rdx = ck_wt, r13 = *container
    // Returns: rax = ss.count_and_flags, rdx = ss.object, r12 = err
    push rbp
    mov rbp, rsp
    sub rsp, 32
    mov rcx, r13
    test rcx, rcx
    je 1f
    mov rcx, [rcx]
1:
    mov r8, rsp
    call {inner_str}
    mov r12, [rsp]
    mov rax, [rsp + 8]
    mov rdx, [rsp + 16]
    leave
    ret

    .globl unloved_kdc_decode_string_opt_thunk
    .type unloved_kdc_decode_string_opt_thunk, @function
unloved_kdc_decode_string_opt_thunk:
    push rbp
    mov rbp, rsp
    sub rsp, 32
    mov rcx, r13
    test rcx, rcx
    je 1f
    mov rcx, [rcx]
1:
    mov r8, rsp
    call {inner_str_opt}
    mov r12, [rsp]
    mov rax, [rsp + 8]
    mov rdx, [rsp + 16]
    leave
    ret

    .globl unloved_kdc_decode_bool_thunk
    .type unloved_kdc_decode_bool_thunk, @function
unloved_kdc_decode_bool_thunk:
    push rbp
    mov rbp, rsp
    sub rsp, 32
    mov rcx, r13
    test rcx, rcx
    je 1f
    mov rcx, [rcx]
1:
    mov r8, rsp
    call {inner_bool}
    mov r12, [rsp]
    mov rax, [rsp + 8]
    leave
    ret

    .globl unloved_kdc_decode_bool_opt_thunk
    .type unloved_kdc_decode_bool_opt_thunk, @function
unloved_kdc_decode_bool_opt_thunk:
    push rbp
    mov rbp, rsp
    sub rsp, 32
    mov rcx, r13
    test rcx, rcx
    je 1f
    mov rcx, [rcx]
1:
    mov r8, rsp
    call {inner_bool_opt}
    mov r12, [rsp]
    mov rax, [rsp + 8]
    leave
    ret

    .globl unloved_kdc_decode_int_thunk
    .type unloved_kdc_decode_int_thunk, @function
unloved_kdc_decode_int_thunk:
    push rbp
    mov rbp, rsp
    sub rsp, 32
    mov rcx, r13
    test rcx, rcx
    je 1f
    mov rcx, [rcx]
1:
    mov r8, rsp
    call {inner_int}
    mov r12, [rsp]
    mov rax, [rsp + 8]
    leave
    ret

    .globl unloved_kdc_decode_uint_thunk
    .type unloved_kdc_decode_uint_thunk, @function
unloved_kdc_decode_uint_thunk:
    push rbp
    mov rbp, rsp
    sub rsp, 32
    mov rcx, r13
    test rcx, rcx
    je 1f
    mov rcx, [rcx]
1:
    mov r8, rsp
    call {inner_uint}
    mov r12, [rsp]
    mov rax, [rsp + 8]
    leave
    ret
    "#,
    inner_str = sym kdc_decode_string_inner,
    inner_str_opt = sym kdc_decode_string_opt_inner,
    inner_bool = sym kdc_decode_bool_inner,
    inner_bool_opt = sym kdc_decode_bool_opt_inner,
    inner_int = sym kdc_decode_int_inner,
    inner_uint = sym kdc_decode_uint_inner,
);

#[cfg(target_arch = "x86_64")]
extern "C" {
    fn unloved_kdc_decode_string_thunk();
    fn unloved_kdc_decode_string_opt_thunk();
    fn unloved_kdc_decode_bool_thunk();
    fn unloved_kdc_decode_bool_opt_thunk();
    fn unloved_kdc_decode_int_thunk();
    fn unloved_kdc_decode_uint_thunk();
}

fn kdc_field(
    key_ptr: *const c_void,
    key_md: *const c_void,
    ck_wt: *const c_void,
    container: *const JsonNodeObj,
) -> Option<&'static JsonValue> {
    let val = unsafe { node_json(container) }?;
    let (eff_key_md, eff_ck_wt) = unsafe {
        let kmd = if (*container).key_md != 0 {
            (*container).key_md as *const c_void
        } else {
            key_md
        };
        let cwt = if (*container).key_ck_wt != 0 {
            (*container).key_ck_wt as *const c_void
        } else {
            ck_wt
        };
        (kmd, cwt)
    };
    let key = extract_coding_key_name(key_ptr, eff_key_md, eff_ck_wt)?;
    val.get(&key)
}

extern "C" fn kdc_decode_string_inner(
    key_ptr: *const c_void,
    key_md: *const c_void,
    ck_wt: *const c_void,
    container: *const JsonNodeObj,
    out: *mut [usize; 3],
) {
    if let Some(s) = kdc_field(key_ptr, key_md, ck_wt, container).and_then(JsonValue::as_str) {
        let ss = swift_string_from_bytes(s.as_bytes(), s.is_ascii());
        unsafe { *out = [0, ss.count_and_flags as usize, ss.object as usize] };
        return;
    }
    unsafe {
        *out = [
            crate::network_and_ui::unloved_swift_make_unsupported_error() as usize,
            0,
            0,
        ];
    }
}

extern "C" fn kdc_decode_string_opt_inner(
    key_ptr: *const c_void,
    key_md: *const c_void,
    ck_wt: *const c_void,
    container: *const JsonNodeObj,
    out: *mut [usize; 3],
) {
    match kdc_field(key_ptr, key_md, ck_wt, container) {
        None | Some(JsonValue::Null) => unsafe { *out = [0, 0, 0] },
        Some(v) => {
            if let Some(s) = v.as_str() {
                let ss = swift_string_from_bytes(s.as_bytes(), s.is_ascii());
                unsafe { *out = [0, ss.count_and_flags as usize, ss.object as usize] };
            } else {
                unsafe {
                    *out = [
                        crate::network_and_ui::unloved_swift_make_unsupported_error() as usize,
                        0,
                        0,
                    ];
                }
            }
        }
    }
}

extern "C" fn kdc_decode_bool_inner(
    key_ptr: *const c_void,
    key_md: *const c_void,
    ck_wt: *const c_void,
    container: *const JsonNodeObj,
    out: *mut [usize; 2],
) {
    if let Some(b) = kdc_field(key_ptr, key_md, ck_wt, container).and_then(JsonValue::as_bool) {
        unsafe { *out = [0, usize::from(b)] };
        return;
    }
    unsafe {
        *out = [
            crate::network_and_ui::unloved_swift_make_unsupported_error() as usize,
            0,
        ];
    }
}

extern "C" fn kdc_decode_bool_opt_inner(
    key_ptr: *const c_void,
    key_md: *const c_void,
    ck_wt: *const c_void,
    container: *const JsonNodeObj,
    out: *mut [usize; 2],
) {
    match kdc_field(key_ptr, key_md, ck_wt, container) {
        None | Some(JsonValue::Null) => unsafe { *out = [0, 2] },
        Some(v) => {
            if let Some(b) = v.as_bool() {
                unsafe { *out = [0, usize::from(b)] };
            } else {
                unsafe {
                    *out = [
                        crate::network_and_ui::unloved_swift_make_unsupported_error() as usize,
                        2,
                    ];
                }
            }
        }
    }
}

extern "C" fn kdc_decode_int_inner(
    key_ptr: *const c_void,
    key_md: *const c_void,
    ck_wt: *const c_void,
    container: *const JsonNodeObj,
    out: *mut [usize; 2],
) {
    if let Some(i) = kdc_field(key_ptr, key_md, ck_wt, container).and_then(JsonValue::as_i64) {
        unsafe { *out = [0, i as isize as usize] };
        return;
    }
    unsafe {
        *out = [
            crate::network_and_ui::unloved_swift_make_unsupported_error() as usize,
            0,
        ];
    }
}

extern "C" fn kdc_decode_uint_inner(
    key_ptr: *const c_void,
    key_md: *const c_void,
    ck_wt: *const c_void,
    container: *const JsonNodeObj,
    out: *mut [usize; 2],
) {
    if let Some(u) = kdc_field(key_ptr, key_md, ck_wt, container).and_then(JsonValue::as_u64) {
        unsafe { *out = [0, u as usize] };
        return;
    }
    unsafe {
        *out = [
            crate::network_and_ui::unloved_swift_make_unsupported_error() as usize,
            0,
        ];
    }
}

#[cfg(target_arch = "x86_64")]
core::arch::global_asm!(
    r#"
    .globl unloved_swift_sequence_sorted_using_thunk
    .type unloved_swift_sequence_sorted_using_thunk, @function
unloved_swift_sequence_sorted_using_thunk:
    sub rsp, 8
    mov rdi, r13
    call {inner}
    add rsp, 8
    ret
    "#,
    inner = sym swift_sequence_sorted_using_inner,
);

#[cfg(target_arch = "x86_64")]
extern "C" {
    fn unloved_swift_sequence_sorted_using_thunk();
}

extern "C" fn swift_sequence_sorted_using_inner(self_ptr: *const *const c_void) -> *mut c_void {
    let empty = (&raw const crate::overlays::SWIFT_EMPTY_ARRAY_STORAGE) as *mut c_void;
    if self_ptr.is_null() || !is_addr_readable(self_ptr as usize, 8) {
        return empty;
    }
    let storage = unsafe { *self_ptr };
    if storage.is_null()
        || storage == empty
        || storage == (&raw const crate::overlays::SWIFT_EMPTY_DICTIONARY_SINGLETON).cast()
        || !is_addr_readable(storage as usize, 0x40)
    {
        return empty;
    }
    let mut strings: Vec<String> = Vec::new();
    let md = unsafe { *(storage.cast::<*const c_void>()) };
    if md == MD_DICTIONARY.metadata_ptr() || md == crate::overlays::MD_SET.metadata_ptr() {
        let base = storage.cast::<u8>();
        let count = unsafe { *(base.add(0x10).cast::<usize>()) };
        let scale = unsafe { *base.add(0x20) };
        let raw_keys = unsafe { *(base.add(0x30).cast::<usize>()) };
        if count == 0 || scale == 0 || scale > 20 {
            return empty;
        }
        // Swift `_SetStorage` places its metadata bitmap at +0x38 (no rawValues slot),
        // while `_DictionaryStorage` places it at +0x40 (after rawValues at +0x38).
        let bitset_off = if md == crate::overlays::MD_SET.metadata_ptr() {
            0x38usize
        } else {
            0x40usize
        };
        let bucket_count = 1usize << scale;
        let bitset_words = bucket_count.div_ceil(64);
        let keys_addr = if raw_keys >= 0x10000 {
            raw_keys
        } else {
            let hdr = bitset_off + bitset_words * 8;
            (base as usize) + ((hdr + 15) & !15)
        };
        if !is_addr_readable(base as usize + bitset_off, bitset_words * 8)
            || !is_addr_readable(keys_addr, bucket_count * 16)
        {
            return empty;
        }
        let bitset = unsafe { base.add(bitset_off).cast::<u64>() };
        let keys = keys_addr as *const SwiftString;
        for b in 0..bucket_count {
            let w = unsafe { *bitset.add(b >> 6) };
            if (w & (1u64 << (b & 63))) != 0 {
                let ss = unsafe { ptr::read(keys.add(b)) };
                strings.push(swift_string_to_rust(ss));
                if strings.len() >= count {
                    break;
                }
            }
        }
    } else {
        // Handle both our HLE `MD_ARRAY` and real guest `_ContiguousArrayStorage<String>`.
        let base = storage.cast::<u8>();
        let count = unsafe { *(base.add(0x10).cast::<usize>()) };
        let cap = unsafe { *(base.add(0x18).cast::<usize>()) };
        let valid_cap = md == crate::overlays::MD_ARRAY.metadata_ptr() || (cap >> 1) >= count;
        if count > 0
            && count <= 1_000_000
            && valid_cap
            && is_addr_readable(base as usize + 0x20, count * 16)
        {
            let elems = unsafe { base.add(0x20).cast::<SwiftString>() };
            for i in 0..count {
                let ss = unsafe { ptr::read(elems.add(i)) };
                strings.push(swift_string_to_rust(ss));
            }
        } else {
            return empty;
        }
    }
    if strings.is_empty() {
        return empty;
    }
    strings.sort_by(|a, b| {
        a.to_lowercase()
            .cmp(&b.to_lowercase())
            .then_with(|| a.cmp(b))
    });
    let out = swift_alloc_object(
        crate::overlays::MD_ARRAY.metadata_ptr(),
        32 + strings.len() * 16,
        7,
    );
    if out.is_null() {
        return empty;
    }
    unsafe {
        let words = out.cast::<usize>();
        *words.add(2) = strings.len();
        *words.add(3) = strings.len() << 1;
        let dst = out.cast::<u8>().add(32).cast::<SwiftString>();
        for (i, s) in strings.iter().enumerate() {
            ptr::write(
                dst.add(i),
                swift_string_from_bytes(s.as_bytes(), s.is_ascii()),
            );
        }
    }
    out
}

pub fn resolve_codable_symbol(symbol: &str) -> Option<usize> {
    let addr = match symbol {
        "$sST10FoundationE6sorted5usingSay7ElementQzGqd___tAA14SortComparatorRd__8ComparedQyd__AERSlF"
        | "$sST10FoundationE6sorted5usingSay7ElementQzGqd___tSTRd__AA14SortComparatorRd_0_ADQyd__Rsd_0_8ComparedQyd_0_AERSr0_lF" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_swift_sequence_sorted_using_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                0
            }
        }
        "$s10Foundation11JSONDecoderC6decode_4fromxxm_AA4DataVtKSeRzlFTj" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_swift_json_decoder_decode_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                0
            }
        }
        "$ss7DecoderP9container7keyedBys22KeyedDecodingContainerVyqd__Gqd__m_tKs9CodingKeyRd__lFTj" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_decoder_container_keyed_by_dispatch as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                0
            }
        }
        "$ss7DecoderP20singleValueContainers06Singlec8DecodingD0_pyKFTj" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_decoder_single_value_dispatch as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                0
            }
        }
        "$s10Foundation4DataV10contentsOf7optionsAcA3URLVh_So20NSDataReadingOptionsVtKcfC" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_swift_data_contents_of_url_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                0
            }
        }
        "$ss22KeyedDecodingContainerV6decode_6forKeyqd__qd__m_xtKSeRd__lF" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_kdc_decode_generic_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                0
            }
        }
        "$ss22KeyedDecodingContainerV15decodeIfPresent_6forKeyqd__Sgqd__m_xtKSeRd__lF" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_kdc_decode_if_present_generic_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                0
            }
        }
        "$ss22KeyedDecodingContainerV6decode_6forKeyS2Sm_xtKF" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_kdc_decode_string_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                0
            }
        }
        "$ss22KeyedDecodingContainerV15decodeIfPresent_6forKeySSSgSSm_xtKF" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_kdc_decode_string_opt_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                0
            }
        }
        "$ss22KeyedDecodingContainerV6decode_6forKeyS2bm_xtKF" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_kdc_decode_bool_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                0
            }
        }
        "$ss22KeyedDecodingContainerV15decodeIfPresent_6forKeySbSgSbm_xtKF" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_kdc_decode_bool_opt_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                0
            }
        }
        "$ss22KeyedDecodingContainerV6decode_6forKeyS2im_xtKF" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_kdc_decode_int_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                0
            }
        }
        "$ss22KeyedDecodingContainerV6decode_6forKeyS2um_xtKF"
        | "$ss22KeyedDecodingContainerV6decode_6forKeys6UInt32VAFm_xtKF" => {
            #[cfg(target_arch = "x86_64")]
            {
                unloved_kdc_decode_uint_thunk as *const () as usize
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                0
            }
        }
        _ => return None,
    };
    (addr != 0).then_some(addr)
}

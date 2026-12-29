//! Real `libc++.1.dylib` ABI compatibility helpers for macOS C++ guests
//! (including LevelDB inside `Stats.app`'s `Kit.framework`).
//!
//! Implements Apple libc++'s 64-bit little-endian 24-byte `std::string` SSO
//! layout, `operator new`/`delete`, `__cxa_guard_*`, `std::__sort` for `u64`,
//! `std::ostream` chaining, and `std::this_thread::sleep_for`.

#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::ffi::{c_char, c_int, c_void, CStr};
use std::ptr;

const SSO_MAX: usize = 22;

#[repr(C)]
#[derive(Clone, Copy)]
struct LibcxxLongString {
    cap_and_flag: usize, // LSB == 1 marks long mode
    size: usize,
    data: *mut u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LibcxxString {
    bytes: [u8; 24],
}

impl LibcxxString {
    fn is_long(&self) -> bool {
        (self.bytes[0] & 1) != 0
    }

    fn as_long(&self) -> LibcxxLongString {
        unsafe { ptr::read_unaligned(self.bytes.as_ptr().cast::<LibcxxLongString>()) }
    }

    fn as_vec(&self) -> Vec<u8> {
        if self.is_long() {
            let l = self.as_long();
            if l.data.is_null() || l.size == 0 || l.size > 64 * 1024 * 1024 {
                return Vec::new();
            }
            unsafe { std::slice::from_raw_parts(l.data, l.size).to_vec() }
        } else {
            let len = (self.bytes[0] >> 1) as usize;
            let len = len.min(SSO_MAX);
            self.bytes[1..1 + len].to_vec()
        }
    }

    fn write_bytes(&mut self, data: &[u8]) {
        if self.is_long() {
            let prev = self.as_long();
            if !prev.data.is_null() && data.len() < (prev.cap_and_flag & !1) {
                unsafe {
                    if !data.is_empty() {
                        ptr::copy_nonoverlapping(data.as_ptr(), prev.data, data.len());
                    }
                    *prev.data.add(data.len()) = 0;
                    let updated = LibcxxLongString {
                        cap_and_flag: prev.cap_and_flag,
                        size: data.len(),
                        data: prev.data,
                    };
                    ptr::write_unaligned(
                        self.bytes.as_mut_ptr().cast::<LibcxxLongString>(),
                        updated,
                    );
                }
                return;
            }
            if !prev.data.is_null() {
                unsafe { libc::free(prev.data.cast()) };
            }
        }
        if data.len() <= SSO_MAX {
            self.bytes = [0u8; 24];
            self.bytes[0] = (data.len() as u8) << 1;
            self.bytes[1..1 + data.len()].copy_from_slice(data);
            return;
        }
        let alloc_cap = (data.len().saturating_add(16)) & !15;
        let buf = unsafe { libc::malloc(alloc_cap) }.cast::<u8>();
        if buf.is_null() {
            self.bytes = [0u8; 24];
            return;
        }
        unsafe {
            ptr::copy_nonoverlapping(data.as_ptr(), buf, data.len());
            *buf.add(data.len()) = 0;
            let long = LibcxxLongString {
                cap_and_flag: alloc_cap | 1,
                size: data.len(),
                data: buf,
            };
            ptr::write_unaligned(self.bytes.as_mut_ptr().cast::<LibcxxLongString>(), long);
        }
    }
}

extern "C" fn str_append_cstr(this: *mut LibcxxString, s: *const c_char) -> *mut LibcxxString {
    if this.is_null() {
        return this;
    }
    if !s.is_null() {
        let extra = unsafe { CStr::from_ptr(s) }.to_bytes();
        if !extra.is_empty() {
            let st = unsafe { &mut *this };
            let mut v = st.as_vec();
            v.extend_from_slice(extra);
            st.write_bytes(&v);
        }
    }
    this
}

extern "C" fn str_append_buf(this: *mut LibcxxString, s: *const u8, n: usize) -> *mut LibcxxString {
    if this.is_null() {
        return this;
    }
    if !s.is_null() && n > 0 && n <= 64 * 1024 * 1024 {
        let st = unsafe { &mut *this };
        let mut v = st.as_vec();
        v.extend_from_slice(unsafe { std::slice::from_raw_parts(s, n) });
        st.write_bytes(&v);
    }
    this
}

extern "C" fn str_assign_cstr(this: *mut LibcxxString, s: *const c_char) -> *mut LibcxxString {
    if this.is_null() {
        return this;
    }
    let data = if s.is_null() {
        &[]
    } else {
        unsafe { CStr::from_ptr(s) }.to_bytes()
    };
    unsafe { (*this).write_bytes(data) };
    this
}

extern "C" fn str_assign_buf(this: *mut LibcxxString, s: *const u8, n: usize) -> *mut LibcxxString {
    if this.is_null() {
        return this;
    }
    let data = if s.is_null() || n == 0 || n > 64 * 1024 * 1024 {
        &[]
    } else {
        unsafe { std::slice::from_raw_parts(s, n) }
    };
    unsafe { (*this).write_bytes(data) };
    this
}

extern "C" fn str_push_back(this: *mut LibcxxString, ch: c_char) {
    if this.is_null() {
        return;
    }
    let st = unsafe { &mut *this };
    let mut v = st.as_vec();
    v.push(ch as u8);
    st.write_bytes(&v);
}

extern "C" fn str_resize(this: *mut LibcxxString, n: usize, ch: c_char) {
    if this.is_null() || n > 64 * 1024 * 1024 {
        return;
    }
    let st = unsafe { &mut *this };
    let mut v = st.as_vec();
    v.resize(n, ch as u8);
    st.write_bytes(&v);
}

extern "C" fn str_erase(this: *mut LibcxxString, pos: usize, n: usize) -> *mut LibcxxString {
    if this.is_null() {
        return this;
    }
    let st = unsafe { &mut *this };
    let mut v = st.as_vec();
    if pos < v.len() {
        let end = pos.saturating_add(n).min(v.len());
        v.drain(pos..end);
        st.write_bytes(&v);
    }
    this
}

extern "C" fn str_copy_assign(
    this: *mut LibcxxString,
    rhs: *const LibcxxString,
) -> *mut LibcxxString {
    if this.is_null() || rhs.is_null() || ptr::eq(this, rhs) {
        return this;
    }
    let v = unsafe { (*rhs).as_vec() };
    unsafe { (*this).write_bytes(&v) };
    this
}

extern "C" fn str_substr_ctor(
    this: *mut LibcxxString,
    src: *const LibcxxString,
    pos: usize,
    n: usize,
    _alloc: *const c_void,
) {
    if this.is_null() {
        return;
    }
    unsafe { (*this).bytes = [0u8; 24] };
    if src.is_null() {
        return;
    }
    let v = unsafe { (*src).as_vec() };
    let start = pos.min(v.len());
    let end = start.saturating_add(n).min(v.len());
    unsafe { (*this).write_bytes(&v[start..end]) };
}

/// `operator+(const char*, const std::string&)` (SysV ABI: `sret` in `rdi`, `lhs` in `rsi`, `rhs` in `rdx`).
extern "C" fn str_concat_cstr_lhs(
    out: *mut LibcxxString,
    lhs: *const c_char,
    rhs: *const LibcxxString,
) -> *mut LibcxxString {
    if out.is_null() {
        return out;
    }
    let mut v = if lhs.is_null() {
        Vec::new()
    } else {
        unsafe { CStr::from_ptr(lhs) }.to_bytes().to_vec()
    };
    if !rhs.is_null() {
        v.extend_from_slice(&unsafe { (*rhs).as_vec() });
    }
    unsafe {
        (*out).bytes = [0u8; 24];
        (*out).write_bytes(&v);
    }
    out
}

extern "C" fn cxx_new(size: usize) -> *mut c_void {
    unsafe { libc::malloc(size.max(1)) }
}

extern "C" fn cxx_delete(p: *mut c_void) {
    if !p.is_null() {
        unsafe { libc::free(p) };
    }
}

extern "C" fn cxx_ostream_chain(this: *mut c_void) -> *mut c_void {
    this
}

extern "C" fn cxx_guard_acquire(guard: *mut u64) -> c_int {
    if guard.is_null() {
        return 0;
    }
    let byte = unsafe { *guard.cast::<u8>() };
    i32::from(byte == 0)
}

extern "C" fn cxx_guard_release(guard: *mut u64) {
    if !guard.is_null() {
        unsafe { *guard.cast::<u8>() = 1 };
    }
}

extern "C" fn cxx_sort_u64(begin: *mut u64, end: *mut u64, _comp: *const c_void) {
    if begin.is_null() || end.is_null() || end <= begin {
        return;
    }
    let len = unsafe { end.offset_from(begin) } as usize;
    if len <= 1 || len > 16 * 1024 * 1024 {
        return;
    }
    unsafe { std::slice::from_raw_parts_mut(begin, len) }.sort_unstable();
}

extern "C" fn cxx_this_thread_sleep_for(ns_ptr: *const i64) {
    if ns_ptr.is_null() {
        return;
    }
    let ns = unsafe { *ns_ptr };
    if ns <= 0 {
        return;
    }
    let clamped = ns.min(5_000_000_000);
    let ts = libc::timespec {
        tv_sec: clamped / 1_000_000_000,
        tv_nsec: clamped % 1_000_000_000,
    };
    unsafe { libc::nanosleep(&raw const ts, ptr::null_mut()) };
}

extern "C" fn cxx_terminate() -> ! {
    unsafe { libc::abort() }
}

extern "C" fn cxx_noop() {}

/// Resolves real `libc++.1.dylib` functions (`std::string`, `operator new`/`delete`,
/// `ostream`, `__cxa_guard_*`, `std::__sort<u64>`, `sleep_for`).
pub fn resolve_libcxx_symbol(norm: &str) -> Option<usize> {
    let addr = match norm {
        // std::string
        "_ZNSt3__112basic_stringIcNS_11char_traitsIcEENS_9allocatorIcEEE6appendEPKc" => {
            str_append_cstr as *const () as usize
        }
        "_ZNSt3__112basic_stringIcNS_11char_traitsIcEENS_9allocatorIcEEE6appendEPKcm" => {
            str_append_buf as *const () as usize
        }
        "_ZNSt3__112basic_stringIcNS_11char_traitsIcEENS_9allocatorIcEEE6assignEPKc" => {
            str_assign_cstr as *const () as usize
        }
        "_ZNSt3__112basic_stringIcNS_11char_traitsIcEENS_9allocatorIcEEE6assignEPKcm" => {
            str_assign_buf as *const () as usize
        }
        "_ZNSt3__112basic_stringIcNS_11char_traitsIcEENS_9allocatorIcEEE9push_backEc" => {
            str_push_back as *const () as usize
        }
        "_ZNSt3__112basic_stringIcNS_11char_traitsIcEENS_9allocatorIcEEE6resizeEmc" => {
            str_resize as *const () as usize
        }
        "_ZNSt3__112basic_stringIcNS_11char_traitsIcEENS_9allocatorIcEEE5eraseEmm" => {
            str_erase as *const () as usize
        }
        "_ZNSt3__112basic_stringIcNS_11char_traitsIcEENS_9allocatorIcEEEaSERKS5_" => {
            str_copy_assign as *const () as usize
        }
        "_ZNSt3__112basic_stringIcNS_11char_traitsIcEENS_9allocatorIcEEEC2ERKS5_mmRKS4_" => {
            str_substr_ctor as *const () as usize
        }
        "_ZNSt3__1plIcNS_11char_traitsIcEENS_9allocatorIcEEEENS_12basic_stringIT_T0_T1_EEPKS6_RKS9_" => {
            str_concat_cstr_lhs as *const () as usize
        }

        // operator new / delete
        "_Znwm" | "_Znam" => cxx_new as *const () as usize,
        "_ZdlPv" | "_ZdaPv" => cxx_delete as *const () as usize,

        // std::ostream chaining (return `this`)
        "_ZNSt3__113basic_ostreamIcNS_11char_traitsIcEEElsEPKv"
        | "_ZNSt3__113basic_ostreamIcNS_11char_traitsIcEEElsEi"
        | "_ZNSt3__113basic_ostreamIcNS_11char_traitsIcEEElsEy" => {
            cxx_ostream_chain as *const () as usize
        }
        "_ZNSt3__113basic_ostreamIcNS_11char_traitsIcEEE6sentryC1ERS3_"
        | "_ZNSt3__113basic_ostreamIcNS_11char_traitsIcEEE6sentryD1Ev"
        | "_ZNSt3__113basic_ostreamIcNS_11char_traitsIcEEED0Ev"
        | "_ZNSt3__113basic_ostreamIcNS_11char_traitsIcEEED1Ev"
        | "_ZNSt3__113basic_ostreamIcNS_11char_traitsIcEEED2Ev"
        | "_ZNSt3__18ios_base4initEPv"
        | "_ZNSt3__18ios_base5clearEj"
        | "_ZNSt3__19basic_iosIcNS_11char_traitsIcEEED2Ev" => cxx_noop as *const () as usize,

        // Guard / sort / sleep / terminate
        "__cxa_guard_acquire" => cxx_guard_acquire as *const () as usize,
        "__cxa_guard_release" => cxx_guard_release as *const () as usize,
        "_ZNSt3__16__sortIRNS_6__lessIyyEEPyEEvT0_S5_T_" => cxx_sort_u64 as *const () as usize,
        "_ZNSt3__111this_thread9sleep_forERKNS_6chrono8durationIxNS_5ratioILl1ELl1000000000EEEEE" => {
            cxx_this_thread_sleep_for as *const () as usize
        }
        "_ZSt9terminatev" => cxx_terminate as *const () as usize,

        _ => return None,
    };
    Some(addr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libcxx_string_sso_and_heap_append() {
        let mut s = LibcxxString { bytes: [0u8; 24] };
        let r = str_append_cstr(&raw mut s, c"/tmp/stats".as_ptr());
        assert_eq!(r, &raw mut s);
        assert_eq!(s.as_vec(), b"/tmp/stats");
        assert!(!s.is_long());

        str_append_cstr(&raw mut s, c"/lldb/MANIFEST-000001".as_ptr());
        assert!(s.is_long());
        assert_eq!(s.as_vec(), b"/tmp/stats/lldb/MANIFEST-000001");

        let mut out = LibcxxString { bytes: [0u8; 24] };
        str_concat_cstr_lhs(&raw mut out, c"prefix:".as_ptr(), &raw const s);
        assert_eq!(out.as_vec(), b"prefix:/tmp/stats/lldb/MANIFEST-000001");
    }

    #[test]
    fn libcxx_sort_u64_sorts_in_place() {
        let mut vals = [5u64, 2, 9, 1, 7];
        let begin = vals.as_mut_ptr();
        let end = unsafe { begin.add(vals.len()) };
        cxx_sort_u64(begin, end, ptr::null());
        assert_eq!(vals, [1, 2, 5, 7, 9]);
    }
}

//! General SwiftUI `View` conformance scanner and `swiftcc` `View.body`
//! evaluator.
//!
//! Discovers a guest Swift struct's `SwiftUI.View` resilient conformance table
//! directly from the containing Mach-O image's `__swift5_proto` section (zero
//! hardcoded addresses or app names), extracts the `body` getter witness, and
//! invokes it under `swiftcc` while capturing emitted [`ViewNode`]s.

use std::ffi::{c_void, CStr};
use std::ptr;

use crate::builders::capture_children;
use crate::ViewNode;

const MH_MAGIC_64: u32 = 0xFEED_FACF;
const LC_SEGMENT_64: u32 = 0x19;

/// Metadata discovered for a guest `SwiftUI.View` type.
#[derive(Debug, Clone)]
pub struct DiscoveredView {
    pub name: String,
    pub descriptor: usize,
    pub conformance: usize,
    pub body_fn: usize,
}

fn find_macho_header_near(addr: usize) -> Option<usize> {
    let mut page = addr & !0xFFF;
    // Scan backwards up to 8 MB for the containing Mach-O 64-bit header.
    for _ in 0..2048 {
        if page < 0x10000 {
            return None;
        }
        let magic = unsafe { ptr::read_unaligned(page as *const u32) };
        if magic == MH_MAGIC_64 {
            let ncmds = unsafe { ptr::read_unaligned((page + 16) as *const u32) };
            if (1..=256).contains(&ncmds) {
                return Some(page);
            }
        }
        page = page.saturating_sub(0x1000);
    }
    None
}

fn find_section_in_macho(header: usize, target_sect: &str) -> Option<(usize, usize)> {
    let ncmds = unsafe { ptr::read_unaligned((header + 16) as *const u32) } as usize;
    let mut cmd_ptr = header + 32;
    let mut slide: isize = 0;
    let mut first_seg = true;
    let mut found_va = None;
    let mut found_sz = 0usize;

    for _ in 0..ncmds {
        let cmd = unsafe { ptr::read_unaligned(cmd_ptr as *const u32) };
        let cmdsize = unsafe { ptr::read_unaligned((cmd_ptr + 4) as *const u32) } as usize;
        if cmdsize < 8 {
            break;
        }
        if cmd == LC_SEGMENT_64 && cmdsize >= 72 {
            let segname_bytes =
                unsafe { std::slice::from_raw_parts((cmd_ptr + 8) as *const u8, 16) };
            let vmaddr = unsafe { ptr::read_unaligned((cmd_ptr + 24) as *const u64) } as usize;
            let nsects = unsafe { ptr::read_unaligned((cmd_ptr + 64) as *const u32) } as usize;
            if first_seg && segname_bytes.starts_with(b"__TEXT") {
                slide = header as isize - vmaddr as isize;
                first_seg = false;
            }
            let mut sect_ptr = cmd_ptr + 72;
            for _ in 0..nsects.min(256) {
                let sname = unsafe { std::slice::from_raw_parts(sect_ptr as *const u8, 16) };
                let sname_len = sname.iter().position(|&b| b == 0).unwrap_or(16);
                if &sname[..sname_len] == target_sect.as_bytes() {
                    let va = unsafe { ptr::read_unaligned((sect_ptr + 32) as *const u64) } as usize;
                    let sz = unsafe { ptr::read_unaligned((sect_ptr + 40) as *const u64) } as usize;
                    found_va = Some(va);
                    found_sz = sz;
                }
                sect_ptr += 80;
            }
        }
        cmd_ptr += cmdsize;
    }

    let va = found_va?;
    let runtime_addr = (va as isize).checked_add(slide)? as usize;
    if runtime_addr >= 0x10000 && found_sz >= 4 {
        Some((runtime_addr, found_sz))
    } else {
        None
    }
}

fn read_rel_i32(field_addr: usize) -> usize {
    let rel = unsafe { ptr::read_unaligned(field_addr as *const i32) };
    if rel == 0 {
        0
    } else {
        field_addr.wrapping_add(rel as isize as usize)
    }
}

fn read_descriptor_name(desc: usize) -> String {
    let name_addr = read_rel_i32(desc + 8);
    if !(0x10000..0x0000_8000_0000_0000).contains(&name_addr) {
        return "<unknown>".to_string();
    }
    let s = unsafe { CStr::from_ptr(name_addr as *const std::ffi::c_char) };
    s.to_string_lossy().into_owned()
}

/// Discovers the `SwiftUI.View` resilient conformance and `body` witness for a
/// Swift type metadata pointer (`type_md`).
#[must_use]
pub fn discover_view_from_metadata(type_md: usize) -> Option<DiscoveredView> {
    if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&type_md) || (type_md & 7) != 0 {
        return None;
    }
    // Swift nominal struct/enum metadata holds `ContextDescriptor*` at `+0x08`.
    let desc = unsafe { ptr::read_unaligned((type_md + 8) as *const usize) };
    if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&desc) || (desc & 3) != 0 {
        return None;
    }
    let header = find_macho_header_near(desc)?;
    let (proto_addr, proto_size) = find_section_in_macho(header, "__swift5_proto")?;
    let name = read_descriptor_name(desc);

    let mut off = 0usize;
    while off + 4 <= proto_size {
        let entry_addr = proto_addr + off;
        let conf = read_rel_i32(entry_addr);
        off += 4;
        if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&conf) || (conf & 3) != 0 {
            continue;
        }
        let flags = unsafe { ptr::read_unaligned((conf + 12) as *const u32) };
        let ref_kind = (flags >> 3) & 0x7;
        let tdesc = match ref_kind {
            0 => read_rel_i32(conf + 4),
            1 => {
                let got = read_rel_i32(conf + 4);
                if (0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&got) {
                    unsafe { ptr::read_unaligned(got as *const usize) }
                } else {
                    0
                }
            }
            _ => 0,
        };
        if tdesc != desc {
            continue;
        }
        // Resilient witness tables set bit 16 (`0x10000`); `SwiftUI.View` has 6 entries.
        if (flags & (1 << 16)) == 0 {
            continue;
        }
        let num_witnesses = unsafe { ptr::read_unaligned((conf + 16) as *const u32) };
        if num_witnesses == 6 {
            let body_entry = conf + 20 + 5 * 8;
            let body_fn = read_rel_i32(body_entry + 4);
            if body_fn >= 0x10000 {
                return Some(DiscoveredView {
                    name,
                    descriptor: desc,
                    conformance: conf,
                    body_fn,
                });
            }
        }
    }
    None
}

/// Discovers all resilient `SwiftUI.View` conformances in the Mach-O image
/// containing `type_md`.
#[must_use]
pub fn discover_all_views_near(type_md: usize) -> Vec<DiscoveredView> {
    let mut out = Vec::new();
    if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&type_md) || (type_md & 7) != 0 {
        return out;
    }
    let desc = unsafe { ptr::read_unaligned((type_md + 8) as *const usize) };
    if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&desc) || (desc & 3) != 0 {
        return out;
    }
    let Some(header) = find_macho_header_near(desc) else {
        return out;
    };
    let Some((proto_addr, proto_size)) = find_section_in_macho(header, "__swift5_proto") else {
        return out;
    };
    let mut off = 0usize;
    while off + 4 <= proto_size {
        let conf = read_rel_i32(proto_addr + off);
        off += 4;
        if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&conf) || (conf & 3) != 0 {
            continue;
        }
        let flags = unsafe { ptr::read_unaligned((conf + 12) as *const u32) };
        if (flags & (1 << 16)) == 0 {
            continue;
        }
        let nw = unsafe { ptr::read_unaligned((conf + 16) as *const u32) };
        if nw != 6 {
            continue;
        }
        let ref_kind = (flags >> 3) & 0x7;
        let tdesc = match ref_kind {
            0 => read_rel_i32(conf + 4),
            1 => {
                let got = read_rel_i32(conf + 4);
                if (0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&got) {
                    unsafe { ptr::read_unaligned(got as *const usize) }
                } else {
                    0
                }
            }
            _ => 0,
        };
        if !(0x0000_0001_0000_0000..0x0000_8000_0000_0000).contains(&tdesc) {
            continue;
        }
        let body_fn = read_rel_i32(conf + 20 + 5 * 8 + 4);
        if body_fn < 0x10000 {
            continue;
        }
        out.push(DiscoveredView {
            name: read_descriptor_name(tdesc),
            descriptor: tdesc,
            conformance: conf,
            body_fn,
        });
    }
    out
}

/// Calls a Swift `View.body` witness thunk using `swiftcc`:
/// `rax = sret_buf`, `r13 = self_ptr`, `rdi = self_md`, `rsi = witness_table`.
#[unsafe(naked)]
unsafe extern "C" fn call_swift_body_thunk(
    _body_fn: usize,
    _self_ptr: *const c_void,
    _self_md: *const c_void,
    _wt: *const c_void,
    _sret_buf: *mut u8,
) {
    // SysV args: rdi=body_fn, rsi=self_ptr, rdx=self_md, rcx=wt, r8=sret_buf
    std::arch::naked_asm!(
        "push r13",
        "mov r10, rdi", // body_fn
        "mov r13, rsi", // self_ptr
        "mov rdi, rdx", // self_md
        "mov rsi, rcx", // wt
        "mov rax, r8",  // sret_buf
        "call r10",
        "pop r13",
        "ret",
    );
}

/// Evaluates a discovered guest `SwiftUI.View`'s `body` getter and returns any
/// emitted [`ViewNode`] children.
///
/// # Safety
/// `self_ptr` must point to a readable instance of `self_md`, and `view.body_fn`
/// must be a valid `swiftcc` `View.body` witness thunk matching that type.
pub unsafe fn evaluate_view_body(
    view: &DiscoveredView,
    self_ptr: *const c_void,
    self_md: *const c_void,
) -> Vec<ViewNode> {
    if self_ptr.is_null() || self_md.is_null() || view.body_fn < 0x10000 {
        return Vec::new();
    }
    let mut sret = vec![0u8; 4096];
    capture_children(|| unsafe {
        call_swift_body_thunk(
            view.body_fn,
            self_ptr,
            self_md,
            view.conformance as *const c_void,
            sret.as_mut_ptr(),
        );
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discover_rejects_null_and_unaligned_pointers() {
        assert!(discover_view_from_metadata(0).is_none());
        assert!(discover_view_from_metadata(0x10001).is_none());
    }
}

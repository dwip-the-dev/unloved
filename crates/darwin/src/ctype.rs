//! Darwin `<runetype.h>` / `<_ctype.h>` ABI compatibility (`_DefaultRuneLocale`, `___maskrune`).

use std::ffi::{c_int, c_ulong, c_void};

pub const CT_ALPHA: u32 = 0x0000_0100;
pub const CT_CNTRL: u32 = 0x0000_0200;
pub const CT_DIGIT: u32 = 0x0000_0400;
pub const CT_GRAPH: u32 = 0x0000_0800;
pub const CT_LOWER: u32 = 0x0000_1000;
pub const CT_PUNCT: u32 = 0x0000_2000;
pub const CT_SPACE: u32 = 0x0000_4000;
pub const CT_UPPER: u32 = 0x0000_8000;
pub const CT_XDIGIT: u32 = 0x0001_0000;
pub const CT_BLANK: u32 = 0x0002_0000;
pub const CT_PRINT: u32 = 0x0004_0000;
pub const CT_SW1: u32 = 0x4000_0000;

const CACHED_RUNES: usize = 256;

#[repr(C)]
pub struct DarwinRuneLocale {
    pub magic: [u8; 8],
    pub encoding: [u8; 32],
    pub sgetrune: usize,
    pub sputrune: usize,
    pub invalid_rune: i32,
    pub runetype: [u32; CACHED_RUNES],
    pub maplower: [i32; CACHED_RUNES],
    pub mapupper: [i32; CACHED_RUNES],
    pub runetype_ext_nranges: i32,
    pub runetype_ext_ranges: usize,
    pub maplower_ext_nranges: i32,
    pub maplower_ext_ranges: usize,
    pub mapupper_ext_nranges: i32,
    pub mapupper_ext_ranges: usize,
    pub variable: usize,
    pub variable_len: i32,
    pub ncharclasses: i32,
    pub charclasses: usize,
}

const fn ascii_runetype(c: usize) -> u32 {
    let mut flags = CT_SW1;
    let b = c as u8;
    if b < 0x20 || b == 0x7f {
        flags |= CT_CNTRL;
    }
    if b == b' ' || b == b'\t' {
        flags |= CT_BLANK;
    }
    if b == b' ' || (b >= 0x09 && b <= 0x0d) {
        flags |= CT_SPACE;
    }
    if b >= b'0' && b <= b'9' {
        flags |= CT_DIGIT | CT_GRAPH | CT_PRINT | CT_XDIGIT;
    }
    if b >= b'A' && b <= b'Z' {
        flags |= CT_ALPHA | CT_UPPER | CT_GRAPH | CT_PRINT;
        if b <= b'F' {
            flags |= CT_XDIGIT;
        }
    }
    if b >= b'a' && b <= b'z' {
        flags |= CT_ALPHA | CT_LOWER | CT_GRAPH | CT_PRINT;
        if b <= b'f' {
            flags |= CT_XDIGIT;
        }
    }
    if b == b' ' {
        flags |= CT_PRINT;
    }
    if (b >= 0x21 && b <= 0x2f)
        || (b >= 0x3a && b <= 0x40)
        || (b >= 0x5b && b <= 0x60)
        || (b >= 0x7b && b <= 0x7e)
    {
        flags |= CT_PUNCT | CT_GRAPH | CT_PRINT;
    }
    flags
}

const fn build_default_rune_locale() -> DarwinRuneLocale {
    let mut runetype = [0u32; CACHED_RUNES];
    let mut maplower = [0i32; CACHED_RUNES];
    let mut mapupper = [0i32; CACHED_RUNES];
    let mut i = 0;
    while i < CACHED_RUNES {
        if i < 128 {
            runetype[i] = ascii_runetype(i);
        }
        let b = i as u8;
        maplower[i] = if b >= b'A' && b <= b'Z' {
            (b + 32) as i32
        } else {
            i as i32
        };
        mapupper[i] = if b >= b'a' && b <= b'z' {
            (b - 32) as i32
        } else {
            i as i32
        };
        i += 1;
    }
    DarwinRuneLocale {
        magic: *b"RuneMagA",
        encoding: *b"NONE\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0",
        sgetrune: 0,
        sputrune: 0,
        invalid_rune: -1,
        runetype,
        maplower,
        mapupper,
        runetype_ext_nranges: 0,
        runetype_ext_ranges: 0,
        maplower_ext_nranges: 0,
        maplower_ext_ranges: 0,
        mapupper_ext_nranges: 0,
        mapupper_ext_ranges: 0,
        variable: 0,
        variable_len: 0,
        ncharclasses: 0,
        charclasses: 0,
    }
}

pub static DARWIN_DEFAULT_RUNE_LOCALE: DarwinRuneLocale = build_default_rune_locale();
pub static mut DARWIN_CURRENT_RUNE_LOCALE: *const DarwinRuneLocale =
    &raw const DARWIN_DEFAULT_RUNE_LOCALE;

pub extern "C" fn darwin_maskrune(c: i32, f: c_ulong) -> c_int {
    if (0..128).contains(&c) {
        ((ascii_runetype(c as usize) & (f as u32)) != 0) as c_int
    } else {
        0
    }
}

pub extern "C" fn darwin_maskrune_l(c: i32, f: c_ulong, _loc: *const c_void) -> c_int {
    darwin_maskrune(c, f)
}

pub extern "C" fn darwin_tolower(c: i32) -> i32 {
    if (0..128).contains(&c) {
        DARWIN_DEFAULT_RUNE_LOCALE.maplower[c as usize]
    } else {
        c
    }
}

pub extern "C" fn darwin_toupper(c: i32) -> i32 {
    if (0..128).contains(&c) {
        DARWIN_DEFAULT_RUNE_LOCALE.mapupper[c as usize]
    } else {
        c
    }
}

pub extern "C" fn darwin_mb_cur_max_l(_loc: *const c_void) -> c_int {
    4
}

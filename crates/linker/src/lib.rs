//! Dynamic-linking compatibility subsystem for Unloved.
//!
//! Resolves Darwin dylib imports (`LC_DYLD_CHAINED_FIXUPS`, `LC_DYLD_INFO`,
//! `LC_DYLD_INFO_ONLY`) and binds them against Unloved's host compatibility
//! implementations (`unloved-darwin`, etc.).

use std::collections::HashMap;

use thiserror::Error;
use tracing::{debug, error};
use unloved_darwin::resolve_libsystem_symbol;
use unloved_loader::{LoaderError, MappedImage};
use unloved_macho::MachOImage;

/// Errors returned by the dynamic linker subsystem.
#[derive(Debug, Error)]
pub enum LinkerError {
    #[error("missing symbol {symbol} (from library {library})")]
    MissingSymbol { library: String, symbol: String },

    #[error("unsupported library dependency: {0}")]
    UnsupportedDependency(String),

    #[error("malformed dyld fixup or binding metadata: {0}")]
    MalformedMetadata(String),

    #[error("unsupported dyld pointer or import format: {0}")]
    UnsupportedFormat(String),

    #[error("loader memory access failed during linking: {0}")]
    Loader(#[from] LoaderError),
}

/// Result summary after dynamically linking a mapped image.
#[derive(Debug, Clone, Default)]
pub struct LinkSummary {
    pub rebased_pointers: usize,
    pub bound_symbols: usize,
    pub resolved_names: Vec<String>,
}

/// Symbol resolver bridging Darwin dylib dependencies to Unloved host implementations.
#[derive(Default)]
pub struct SymbolResolver {
    overrides: HashMap<String, usize>,
}

impl SymbolResolver {
    /// Creates a new resolver with built-in Darwin compatibility symbols.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers an additional or custom symbol address.
    pub fn register(&mut self, name: impl Into<String>, addr: usize) {
        self.overrides.insert(name.into(), addr);
    }

    /// Resolves a Darwin symbol from the specified dependency path.
    pub fn resolve(&self, library: &str, symbol: &str) -> Option<usize> {
        if let Some(&addr) = self.overrides.get(symbol) {
            return Some(addr);
        }
        let normalized = symbol.strip_prefix('_').unwrap_or(symbol);
        if let Some(&addr) = self.overrides.get(normalized) {
            return Some(addr);
        }

        // Handle libSystem.B.dylib and umbrella libsystem_* sub-libraries.
        if is_libsystem(library) {
            return resolve_libsystem_symbol(symbol);
        }

        // Fallback: allow dyld_stub_binder or core C runtime symbols even when
        // bound against a generic ordinal.
        if normalized == "dyld_stub_binder" {
            return resolve_libsystem_symbol(symbol);
        }

        None
    }
}

fn is_libsystem(library: &str) -> bool {
    library == "self"
        || library.contains("libSystem")
        || library.contains("libsystem_")
        || library.contains("libc++")
        || library.contains("libobjc")
}

/// Applies all rebases, symbol bindings, and fixups to `mapped` using `bytes` and `image`.
pub fn link_image(
    image: &MachOImage,
    bytes: &[u8],
    mapped: &mut MappedImage,
    resolver: &SymbolResolver,
) -> Result<LinkSummary, LinkerError> {
    let mut summary = LinkSummary::default();

    if let Some(fixups) = image.dyld_chained_fixups {
        apply_chained_fixups(
            image,
            bytes,
            fixups.dataoff,
            fixups.datasize,
            mapped,
            resolver,
            &mut summary,
        )?;
    }

    if let Some(dyld_info) = image.dyld_info {
        apply_dyld_info_opcodes(image, bytes, &dyld_info, mapped, resolver, &mut summary)?;
    }

    Ok(summary)
}

// ---- LC_DYLD_CHAINED_FIXUPS ----

const DYLD_CHAINED_IMPORT: u32 = 1;
const DYLD_CHAINED_IMPORT_ADDEND: u32 = 2;
const DYLD_CHAINED_IMPORT_ADDEND64: u32 = 3;

const DYLD_CHAINED_PTR_64: u16 = 2;
const DYLD_CHAINED_PTR_64_OFFSET: u16 = 6;
const DYLD_CHAINED_PTR_START_NONE: u16 = 0xffff;
const DYLD_CHAINED_PTR_START_MULTI: u16 = 0x8000;

#[derive(Debug, Clone)]
struct ChainedImport {
    lib_ordinal: i32,
    weak: bool,
    name: String,
    addend: i64,
}

fn read_u16_le(buf: &[u8], off: usize) -> Option<u16> {
    let b = buf.get(off..off.checked_add(2)?)?;
    Some(u16::from_le_bytes([b[0], b[1]]))
}

fn read_u32_le(buf: &[u8], off: usize) -> Option<u32> {
    let b = buf.get(off..off.checked_add(4)?)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn read_u64_le(buf: &[u8], off: usize) -> Option<u64> {
    let b = buf.get(off..off.checked_add(8)?)?;
    Some(u64::from_le_bytes([
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
    ]))
}

fn read_cstr(buf: &[u8], off: usize) -> Option<String> {
    let rest = buf.get(off..)?;
    let nul = rest.iter().position(|&b| b == 0)?;
    Some(String::from_utf8_lossy(&rest[..nul]).into_owned())
}

fn apply_chained_fixups(
    image: &MachOImage,
    bytes: &[u8],
    dataoff: u32,
    datasize: u32,
    mapped: &mut MappedImage,
    resolver: &SymbolResolver,
    summary: &mut LinkSummary,
) -> Result<(), LinkerError> {
    let start = dataoff as usize;
    let end = start
        .checked_add(datasize as usize)
        .ok_or_else(|| LinkerError::MalformedMetadata("chained fixups span overflows".into()))?;
    let fixups = bytes
        .get(start..end)
        .ok_or_else(|| LinkerError::MalformedMetadata("chained fixups out of bounds".into()))?;

    if fixups.len() < 28 {
        return Err(LinkerError::MalformedMetadata(
            "chained fixups header smaller than 28 bytes".into(),
        ));
    }

    let version = read_u32_le(fixups, 0).unwrap();
    if version != 0 {
        return Err(LinkerError::UnsupportedFormat(format!(
            "chained fixups version {version}"
        )));
    }
    let starts_offset = read_u32_le(fixups, 4).unwrap() as usize;
    let imports_offset = read_u32_le(fixups, 8).unwrap() as usize;
    let symbols_offset = read_u32_le(fixups, 12).unwrap() as usize;
    let imports_count = read_u32_le(fixups, 16).unwrap() as usize;
    let imports_format = read_u32_le(fixups, 20).unwrap();
    let symbols_format = read_u32_le(fixups, 24).unwrap();

    if symbols_format != 0 {
        return Err(LinkerError::UnsupportedFormat(format!(
            "compressed chained fixups symbols_format={symbols_format}"
        )));
    }
    let symbols_pool = fixups.get(symbols_offset..).ok_or_else(|| {
        LinkerError::MalformedMetadata("chained fixups symbols_offset out of bounds".into())
    })?;

    let imports = parse_chained_imports(
        fixups,
        imports_offset,
        imports_count,
        imports_format,
        symbols_pool,
    )?;

    let starts = fixups.get(starts_offset..).ok_or_else(|| {
        LinkerError::MalformedMetadata("chained fixups starts_offset out of bounds".into())
    })?;
    let seg_count = read_u32_le(starts, 0)
        .ok_or_else(|| LinkerError::MalformedMetadata("missing chained starts seg_count".into()))?
        as usize;

    for seg_idx in 0..seg_count {
        let seg_off_entry = read_u32_le(starts, 4 + seg_idx * 4)
            .ok_or_else(|| LinkerError::MalformedMetadata("seg_info_offset out of bounds".into()))?
            as usize;
        if seg_off_entry == 0 {
            continue;
        }
        let seg_info = starts.get(seg_off_entry..).ok_or_else(|| {
            LinkerError::MalformedMetadata("chained segment info out of bounds".into())
        })?;
        if seg_info.len() < 22 {
            return Err(LinkerError::MalformedMetadata(
                "chained segment info truncated".into(),
            ));
        }

        let page_size = read_u16_le(seg_info, 4).unwrap() as usize;
        let pointer_format = read_u16_le(seg_info, 6).unwrap();
        let segment_offset = read_u64_le(seg_info, 8).unwrap() as usize;
        let page_count = read_u16_le(seg_info, 20).unwrap() as usize;

        if pointer_format != DYLD_CHAINED_PTR_64 && pointer_format != DYLD_CHAINED_PTR_64_OFFSET {
            return Err(LinkerError::UnsupportedFormat(format!(
                "chained pointer_format={pointer_format}"
            )));
        }

        for page_idx in 0..page_count {
            let page_start_val = read_u16_le(seg_info, 22 + page_idx * 2).ok_or_else(|| {
                LinkerError::MalformedMetadata("chained page_start out of bounds".into())
            })?;
            if page_start_val == DYLD_CHAINED_PTR_START_NONE {
                continue;
            }
            if (page_start_val & DYLD_CHAINED_PTR_START_MULTI) != 0 {
                return Err(LinkerError::UnsupportedFormat(
                    "DYLD_CHAINED_PTR_START_MULTI is not yet supported".into(),
                ));
            }

            let mut cur_off = segment_offset + page_idx * page_size + (page_start_val as usize);
            loop {
                let raw = mapped.read_u64_at_image_offset(cur_off)?;
                let is_bind = ((raw >> 63) & 1) != 0;
                let next_strides = ((raw >> 51) & 0xfff) as usize;

                if is_bind {
                    let ordinal = (raw & 0xff_ffff) as usize;
                    let inline_addend = ((raw >> 24) & 0xff) as i64;
                    let imp = imports.get(ordinal).ok_or_else(|| {
                        LinkerError::MalformedMetadata(format!(
                            "chained bind ordinal {ordinal} out of bounds"
                        ))
                    })?;
                    let lib_name = dependency_name(image, imp.lib_ordinal);
                    let resolved = resolve_import_address(lib_name, &imp.name, imp.weak, resolver)?;
                    let target_val =
                        (resolved as i128 + imp.addend as i128 + inline_addend as i128) as u64;
                    mapped.write_u64_at_image_offset(cur_off, target_val)?;
                    summary.bound_symbols += 1;
                    summary.resolved_names.push(imp.name.clone());
                    debug!(
                        "Chained bind {} ({}) -> 0x{:x}",
                        imp.name, lib_name, target_val
                    );
                } else {
                    let target = raw & 0x000f_ffff_ffff;
                    let high8 = (raw >> 36) & 0xff;
                    let unslid = (high8 << 56) | target;
                    let final_val = if pointer_format == DYLD_CHAINED_PTR_64_OFFSET {
                        (mapped.base_addr() as u64).wrapping_add(unslid)
                    } else {
                        (unslid as i64).wrapping_add(mapped.slide()) as u64
                    };
                    mapped.write_u64_at_image_offset(cur_off, final_val)?;
                    summary.rebased_pointers += 1;
                }

                if next_strides == 0 {
                    break;
                }
                cur_off = cur_off.checked_add(next_strides * 4).ok_or_else(|| {
                    LinkerError::MalformedMetadata("chain stride overflows".into())
                })?;
            }
        }
    }

    Ok(())
}

fn parse_chained_imports(
    fixups: &[u8],
    imports_offset: usize,
    imports_count: usize,
    imports_format: u32,
    symbols_pool: &[u8],
) -> Result<Vec<ChainedImport>, LinkerError> {
    let mut out = Vec::with_capacity(imports_count);
    for idx in 0..imports_count {
        match imports_format {
            DYLD_CHAINED_IMPORT => {
                let off = imports_offset + idx * 4;
                let raw = read_u32_le(fixups, off).ok_or_else(|| {
                    LinkerError::MalformedMetadata("chained import out of bounds".into())
                })?;
                let lib_ordinal = (raw & 0xff) as i8 as i32;
                let weak = ((raw >> 8) & 1) != 0;
                let name_off = (raw >> 9) as usize;
                let name = read_cstr(symbols_pool, name_off).ok_or_else(|| {
                    LinkerError::MalformedMetadata(
                        "chained import symbol name out of bounds".into(),
                    )
                })?;
                out.push(ChainedImport {
                    lib_ordinal,
                    weak,
                    name,
                    addend: 0,
                });
            }
            DYLD_CHAINED_IMPORT_ADDEND => {
                let off = imports_offset + idx * 8;
                let raw = read_u32_le(fixups, off).ok_or_else(|| {
                    LinkerError::MalformedMetadata("chained import addend out of bounds".into())
                })?;
                let addend = read_u32_le(fixups, off + 4).unwrap() as i32 as i64;
                let lib_ordinal = (raw & 0xff) as i8 as i32;
                let weak = ((raw >> 8) & 1) != 0;
                let name_off = (raw >> 9) as usize;
                let name = read_cstr(symbols_pool, name_off).ok_or_else(|| {
                    LinkerError::MalformedMetadata(
                        "chained import symbol name out of bounds".into(),
                    )
                })?;
                out.push(ChainedImport {
                    lib_ordinal,
                    weak,
                    name,
                    addend,
                });
            }
            DYLD_CHAINED_IMPORT_ADDEND64 => {
                let off = imports_offset + idx * 16;
                let raw = read_u64_le(fixups, off).ok_or_else(|| {
                    LinkerError::MalformedMetadata("chained import addend64 out of bounds".into())
                })?;
                let addend = read_u64_le(fixups, off + 8).unwrap() as i64;
                let lib_ordinal = (raw & 0xffff) as i16 as i32;
                let weak = ((raw >> 16) & 1) != 0;
                let name_off = (raw >> 32) as usize;
                let name = read_cstr(symbols_pool, name_off).ok_or_else(|| {
                    LinkerError::MalformedMetadata(
                        "chained import symbol name out of bounds".into(),
                    )
                })?;
                out.push(ChainedImport {
                    lib_ordinal,
                    weak,
                    name,
                    addend,
                });
            }
            other => {
                return Err(LinkerError::UnsupportedFormat(format!(
                    "chained imports_format={other}"
                )));
            }
        }
    }
    Ok(out)
}

// ---- LC_DYLD_INFO / LC_DYLD_INFO_ONLY opcodes ----

fn apply_dyld_info_opcodes(
    image: &MachOImage,
    bytes: &[u8],
    info: &unloved_macho::DyldInfoSpan,
    mapped: &mut MappedImage,
    resolver: &SymbolResolver,
    summary: &mut LinkSummary,
) -> Result<(), LinkerError> {
    if info.rebase_size > 0 {
        let start = info.rebase_off as usize;
        let end = start + info.rebase_size as usize;
        let stream = bytes.get(start..end).ok_or_else(|| {
            LinkerError::MalformedMetadata("dyld rebase opcodes out of bounds".into())
        })?;
        run_rebase_opcodes(image, stream, mapped, summary)?;
    }

    for &(off, sz, is_lazy) in &[
        (info.bind_off, info.bind_size, false),
        (info.weak_bind_off, info.weak_bind_size, false),
        (info.lazy_bind_off, info.lazy_bind_size, true),
    ] {
        if sz > 0 {
            let start = off as usize;
            let end = start + sz as usize;
            let stream = bytes.get(start..end).ok_or_else(|| {
                LinkerError::MalformedMetadata("dyld bind opcodes out of bounds".into())
            })?;
            run_bind_opcodes(image, stream, is_lazy, mapped, resolver, summary)?;
        }
    }

    Ok(())
}

fn read_uleb128(stream: &[u8], pos: &mut usize) -> Result<u64, LinkerError> {
    let mut result = 0u64;
    let mut shift = 0u32;
    loop {
        let byte = *stream
            .get(*pos)
            .ok_or_else(|| LinkerError::MalformedMetadata("truncated uleb128".into()))?;
        *pos += 1;
        result |= u64::from(byte & 0x7f) << shift;
        if (byte & 0x80) == 0 {
            return Ok(result);
        }
        shift += 7;
        if shift >= 64 {
            return Err(LinkerError::MalformedMetadata("uleb128 overflow".into()));
        }
    }
}

fn read_sleb128(stream: &[u8], pos: &mut usize) -> Result<i64, LinkerError> {
    let mut result = 0i64;
    let mut shift = 0u32;
    loop {
        let byte = *stream
            .get(*pos)
            .ok_or_else(|| LinkerError::MalformedMetadata("truncated sleb128".into()))?;
        *pos += 1;
        result |= i64::from(byte & 0x7f) << shift;
        shift += 7;
        if (byte & 0x80) == 0 {
            if shift < 64 && (byte & 0x40) != 0 {
                result |= !0i64 << shift;
            }
            return Ok(result);
        }
        if shift >= 64 {
            return Err(LinkerError::MalformedMetadata("sleb128 overflow".into()));
        }
    }
}

fn run_rebase_opcodes(
    image: &MachOImage,
    stream: &[u8],
    mapped: &mut MappedImage,
    summary: &mut LinkSummary,
) -> Result<(), LinkerError> {
    let mut pos = 0usize;
    let mut seg_index = 0usize;
    let mut seg_offset = 0u64;
    let mut rebase_type = 0u8;

    while pos < stream.len() {
        let op_byte = stream[pos];
        pos += 1;
        let opcode = op_byte & 0xf0;
        let imm = u64::from(op_byte & 0x0f);

        match opcode {
            0x00 => break, // REBASE_OPCODE_DONE
            0x10 => rebase_type = imm as u8,
            0x20 => {
                seg_index = imm as usize;
                seg_offset = read_uleb128(stream, &mut pos)?;
            }
            0x30 => seg_offset = seg_offset.wrapping_add(read_uleb128(stream, &mut pos)?),
            0x40 => {
                let addr = read_uleb128(stream, &mut pos)?;
                seg_offset = seg_offset.wrapping_add(addr);
            }
            0x50 => {
                let count = read_uleb128(stream, &mut pos)?;
                for _ in 0..count {
                    apply_rebase_at(image, seg_index, seg_offset, rebase_type, mapped, summary)?;
                    seg_offset = seg_offset.wrapping_add(8);
                }
            }
            0x60 => {
                for _ in 0..imm {
                    apply_rebase_at(image, seg_index, seg_offset, rebase_type, mapped, summary)?;
                    seg_offset = seg_offset.wrapping_add(8);
                }
            }
            0x70 => {
                apply_rebase_at(image, seg_index, seg_offset, rebase_type, mapped, summary)?;
                seg_offset = seg_offset.wrapping_add(8 + imm * 8);
            }
            0x80 => {
                let count = read_uleb128(stream, &mut pos)?;
                let skip = read_uleb128(stream, &mut pos)?;
                for _ in 0..count {
                    apply_rebase_at(image, seg_index, seg_offset, rebase_type, mapped, summary)?;
                    seg_offset = seg_offset.wrapping_add(8 + skip);
                }
            }
            other => {
                return Err(LinkerError::UnsupportedFormat(format!(
                    "unknown rebase opcode 0x{other:02x}"
                )));
            }
        }
    }
    Ok(())
}

fn apply_rebase_at(
    image: &MachOImage,
    seg_index: usize,
    seg_offset: u64,
    rebase_type: u8,
    mapped: &mut MappedImage,
    summary: &mut LinkSummary,
) -> Result<(), LinkerError> {
    if rebase_type != 1 {
        // REBASE_TYPE_POINTER = 1
        return Err(LinkerError::UnsupportedFormat(format!(
            "rebase type {rebase_type}"
        )));
    }
    let seg = image.segments.get(seg_index).ok_or_else(|| {
        LinkerError::MalformedMetadata(format!("rebase segment index {seg_index} out of bounds"))
    })?;
    let va = seg.vmaddr.wrapping_add(seg_offset);
    let cur = mapped.read_u64_at_guest_va(va)?;
    let slid = (cur as i64).wrapping_add(mapped.slide()) as u64;
    mapped.write_u64_at_guest_va(va, slid)?;
    summary.rebased_pointers += 1;
    Ok(())
}

fn run_bind_opcodes(
    image: &MachOImage,
    stream: &[u8],
    is_lazy: bool,
    mapped: &mut MappedImage,
    resolver: &SymbolResolver,
    summary: &mut LinkSummary,
) -> Result<(), LinkerError> {
    let mut pos = 0usize;
    let mut seg_index = 0usize;
    let mut seg_offset = 0u64;
    let mut lib_ordinal: i32 = 0;
    let mut symbol_name = String::new();
    let mut addend: i64 = 0;
    let mut weak = false;

    while pos < stream.len() {
        let op_byte = stream[pos];
        pos += 1;
        let opcode = op_byte & 0xf0;
        let imm = op_byte & 0x0f;

        match opcode {
            0x00 => {
                // BIND_OPCODE_DONE
                if !is_lazy {
                    break;
                }
            }
            0x10 => lib_ordinal = imm as i32,
            0x20 => lib_ordinal = read_uleb128(stream, &mut pos)? as i32,
            0x30 => lib_ordinal = -(imm as i32),
            0x40 => {
                weak = (imm & 0x1) != 0;
                let rest = stream.get(pos..).ok_or_else(|| {
                    LinkerError::MalformedMetadata("truncated bind symbol name".into())
                })?;
                let nul = rest.iter().position(|&b| b == 0).ok_or_else(|| {
                    LinkerError::MalformedMetadata("unterminated bind symbol name".into())
                })?;
                symbol_name = String::from_utf8_lossy(&rest[..nul]).into_owned();
                pos += nul + 1;
            }
            0x50 => {} // BIND_OPCODE_SET_TYPE_IMM
            0x60 => addend = read_sleb128(stream, &mut pos)?,
            0x70 => {
                seg_index = imm as usize;
                seg_offset = read_uleb128(stream, &mut pos)?;
            }
            0x80 => seg_offset = seg_offset.wrapping_add(read_uleb128(stream, &mut pos)?),
            0x90 => {
                apply_bind_at(
                    image,
                    seg_index,
                    seg_offset,
                    lib_ordinal,
                    &symbol_name,
                    weak,
                    addend,
                    mapped,
                    resolver,
                    summary,
                )?;
                seg_offset = seg_offset.wrapping_add(8);
            }
            0xa0 => {
                apply_bind_at(
                    image,
                    seg_index,
                    seg_offset,
                    lib_ordinal,
                    &symbol_name,
                    weak,
                    addend,
                    mapped,
                    resolver,
                    summary,
                )?;
                seg_offset = seg_offset.wrapping_add(8 + read_uleb128(stream, &mut pos)?);
            }
            0xb0 => {
                apply_bind_at(
                    image,
                    seg_index,
                    seg_offset,
                    lib_ordinal,
                    &symbol_name,
                    weak,
                    addend,
                    mapped,
                    resolver,
                    summary,
                )?;
                seg_offset = seg_offset.wrapping_add(8 + u64::from(imm) * 8);
            }
            0xc0 => {
                let count = read_uleb128(stream, &mut pos)?;
                let skip = read_uleb128(stream, &mut pos)?;
                for _ in 0..count {
                    apply_bind_at(
                        image,
                        seg_index,
                        seg_offset,
                        lib_ordinal,
                        &symbol_name,
                        weak,
                        addend,
                        mapped,
                        resolver,
                        summary,
                    )?;
                    seg_offset = seg_offset.wrapping_add(8 + skip);
                }
            }
            other => {
                return Err(LinkerError::UnsupportedFormat(format!(
                    "unknown bind opcode 0x{other:02x}"
                )));
            }
        }
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn apply_bind_at(
    image: &MachOImage,
    seg_index: usize,
    seg_offset: u64,
    lib_ordinal: i32,
    symbol_name: &str,
    weak: bool,
    addend: i64,
    mapped: &mut MappedImage,
    resolver: &SymbolResolver,
    summary: &mut LinkSummary,
) -> Result<(), LinkerError> {
    let seg = image.segments.get(seg_index).ok_or_else(|| {
        LinkerError::MalformedMetadata(format!("bind segment index {seg_index} out of bounds"))
    })?;
    let va = seg.vmaddr.wrapping_add(seg_offset);
    let lib_name = dependency_name(image, lib_ordinal);
    let resolved = resolve_import_address(lib_name, symbol_name, weak, resolver)?;
    let val = (resolved as i128 + addend as i128) as u64;
    mapped.write_u64_at_guest_va(va, val)?;
    summary.bound_symbols += 1;
    summary.resolved_names.push(symbol_name.to_string());
    debug!("Opcode bind {} ({}) -> 0x{:x}", symbol_name, lib_name, val);
    Ok(())
}

fn dependency_name(image: &MachOImage, lib_ordinal: i32) -> &str {
    if lib_ordinal <= 0 {
        return "self";
    }
    let idx = (lib_ordinal - 1) as usize;
    image
        .dependencies
        .get(idx)
        .map(|d| d.path.as_str())
        .unwrap_or("<unknown-dylib>")
}

fn resolve_import_address(
    library: &str,
    symbol: &str,
    weak: bool,
    resolver: &SymbolResolver,
) -> Result<usize, LinkerError> {
    if let Some(addr) = resolver.resolve(library, symbol) {
        return Ok(addr);
    }
    if weak {
        debug!("Weak symbol {symbol} ({library}) not found; binding to 0");
        return Ok(0);
    }
    error!("Missing symbol: {symbol} (required by {library})");
    Err(LinkerError::MissingSymbol {
        library: library.to_string(),
        symbol: symbol.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbol_resolver_binds_libsystem_and_rejects_unknown() {
        let resolver = SymbolResolver::new();
        assert!(resolver
            .resolve("/usr/lib/libSystem.B.dylib", "_printf")
            .is_some());
        assert!(resolver
            .resolve(
                "/System/Library/Frameworks/AppKit.framework/AppKit",
                "_NSApplicationMain"
            )
            .is_none());
    }
}

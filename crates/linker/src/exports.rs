//! Mach-O dyld export trie parser (`LC_DYLD_EXPORTS_TRIE` / `LC_DYLD_INFO`).

use std::collections::HashMap;

use crate::LinkerError;

const EXPORT_SYMBOL_FLAGS_KIND_MASK: u64 = 0x03;
const EXPORT_SYMBOL_FLAGS_KIND_ABSOLUTE: u64 = 0x02;
const EXPORT_SYMBOL_FLAGS_REEXPORT: u64 = 0x08;
const EXPORT_SYMBOL_FLAGS_STUB_AND_RESOLVER: u64 = 0x10;

/// An exported symbol parsed from a Mach-O export trie.
#[derive(Debug, Clone)]
pub enum ExportTarget {
    /// Address offset relative to image base (or absolute VA if `is_absolute` is true).
    Address { offset: u64, is_absolute: bool },
    /// Re-export of a symbol from another library ordinal.
    Reexport {
        lib_ordinal: i32,
        import_name: String,
    },
}

pub(crate) fn read_uleb128(stream: &[u8], pos: &mut usize) -> Result<u64, LinkerError> {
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

pub(crate) fn read_sleb128(stream: &[u8], pos: &mut usize) -> Result<i64, LinkerError> {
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

/// Parses a Mach-O export trie slice into a `symbol_name -> ExportTarget` map.
pub fn parse_export_trie(trie: &[u8]) -> Result<HashMap<String, ExportTarget>, LinkerError> {
    let mut out = HashMap::new();
    if trie.is_empty() {
        return Ok(out);
    }
    walk_node(trie, 0, String::new(), &mut out, 0)?;
    Ok(out)
}

fn walk_node(
    trie: &[u8],
    offset: usize,
    prefix: String,
    out: &mut HashMap<String, ExportTarget>,
    depth: usize,
) -> Result<(), LinkerError> {
    if depth > 512 {
        return Err(LinkerError::MalformedMetadata(
            "export trie depth limit exceeded".into(),
        ));
    }
    let mut pos = offset;
    let terminal_size = usize::try_from(read_uleb128(trie, &mut pos)?)
        .map_err(|_| LinkerError::MalformedMetadata("terminal size overflow".into()))?;

    if terminal_size > 0 {
        let mut tpos = pos;
        let flags = read_uleb128(trie, &mut tpos)?;
        if (flags & EXPORT_SYMBOL_FLAGS_REEXPORT) != 0 {
            let lib_ordinal = i32::try_from(read_uleb128(trie, &mut tpos)?)
                .map_err(|_| LinkerError::MalformedMetadata("library ordinal overflow".into()))?;
            let rest = trie.get(tpos..).ok_or_else(|| {
                LinkerError::MalformedMetadata("truncated reexport name in export trie".into())
            })?;
            let nul = rest.iter().position(|&b| b == 0).ok_or_else(|| {
                LinkerError::MalformedMetadata("unterminated reexport name in export trie".into())
            })?;
            let import_name = if nul == 0 {
                prefix.clone()
            } else {
                String::from_utf8_lossy(&rest[..nul]).into_owned()
            };
            out.insert(
                prefix.clone(),
                ExportTarget::Reexport {
                    lib_ordinal,
                    import_name,
                },
            );
        } else {
            let addr_offset = read_uleb128(trie, &mut tpos)?;
            if (flags & EXPORT_SYMBOL_FLAGS_STUB_AND_RESOLVER) != 0 {
                let _resolver = read_uleb128(trie, &mut tpos)?;
            }
            let is_absolute =
                (flags & EXPORT_SYMBOL_FLAGS_KIND_MASK) == EXPORT_SYMBOL_FLAGS_KIND_ABSOLUTE;
            out.insert(
                prefix.clone(),
                ExportTarget::Address {
                    offset: addr_offset,
                    is_absolute,
                },
            );
        }
    }

    pos = pos
        .checked_add(terminal_size)
        .ok_or_else(|| LinkerError::MalformedMetadata("export trie offset overflow".into()))?;
    let child_count = *trie
        .get(pos)
        .ok_or_else(|| LinkerError::MalformedMetadata("truncated export trie child count".into()))?
        as usize;
    pos += 1;

    for _ in 0..child_count {
        let rest = trie.get(pos..).ok_or_else(|| {
            LinkerError::MalformedMetadata("truncated export trie edge label".into())
        })?;
        let nul = rest.iter().position(|&b| b == 0).ok_or_else(|| {
            LinkerError::MalformedMetadata("unterminated export trie edge label".into())
        })?;
        let edge = String::from_utf8_lossy(&rest[..nul]);
        pos += nul + 1;
        let child_offset = usize::try_from(read_uleb128(trie, &mut pos)?)
            .map_err(|_| LinkerError::MalformedMetadata("child offset overflow".into()))?;
        if child_offset >= trie.len() {
            return Err(LinkerError::MalformedMetadata(
                "export trie child offset out of bounds".into(),
            ));
        }
        let mut child_prefix = prefix.clone();
        child_prefix.push_str(&edge);
        walk_node(trie, child_offset, child_prefix, out, depth + 1)?;
    }

    Ok(())
}

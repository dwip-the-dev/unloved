//! Safe, bounds-checked parser for Mach-O `LC_CODE_SIGNATURE` SuperBlob metadata.

use crate::types::CodeSignatureInfo;

const CSMAGIC_EMBEDDED_SIGNATURE: u32 = 0xfade_0cc0;
const CSMAGIC_CODEDIRECTORY: u32 = 0xfade_0c02;
const CSMAGIC_REQUIREMENTS: u32 = 0xfade_0c01;
const CSMAGIC_EMBEDDED_ENTITLEMENTS: u32 = 0xfade_7171;
const CSMAGIC_BLOBWRAPPER: u32 = 0xfade_0b01;

const CSSLOT_CODEDIRECTORY: u32 = 0;
const CSSLOT_REQUIREMENTS: u32 = 2;
const CSSLOT_ENTITLEMENTS: u32 = 5;
const CSSLOT_SIGNATURESLOT: u32 = 0x10000;

fn read_be_u32(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// Parses `LC_CODE_SIGNATURE` metadata using strict bounds checks.
///
/// Never panics on malformed or truncated blobs; populates `parse_warning` if the
/// blob layout is invalid or truncated.
pub(crate) fn parse_code_signature(
    file_bytes: &[u8],
    dataoff: u32,
    datasize: u32,
) -> CodeSignatureInfo {
    let mut info = CodeSignatureInfo {
        dataoff,
        datasize,
        superblob_magic: None,
        superblob_length: None,
        blob_count: None,
        code_directory_identifier: None,
        code_directory_flags: None,
        hash_type: None,
        has_entitlements: false,
        has_cms_signature: false,
        has_requirements: false,
        parse_warning: None,
    };

    let start = dataoff as usize;
    let size = datasize as usize;
    let Some(end) = start.checked_add(size) else {
        info.parse_warning = Some("code signature offset + size overflows usize".to_string());
        return info;
    };
    let Some(sig_slice) = file_bytes.get(start..end) else {
        info.parse_warning = Some(format!(
            "code signature range 0x{start:x}..0x{end:x} exceeds file size {}",
            file_bytes.len()
        ));
        return info;
    };

    if sig_slice.len() < 12 {
        info.parse_warning = Some("code signature blob smaller than SuperBlob header".to_string());
        return info;
    }

    let Some(magic) = read_be_u32(sig_slice, 0) else {
        return info;
    };
    let Some(length) = read_be_u32(sig_slice, 4) else {
        return info;
    };
    let Some(count) = read_be_u32(sig_slice, 8) else {
        return info;
    };

    info.superblob_magic = Some(magic);
    info.superblob_length = Some(length);
    info.blob_count = Some(count);

    if magic != CSMAGIC_EMBEDDED_SIGNATURE {
        info.parse_warning = Some(format!("unexpected SuperBlob magic 0x{magic:08x}"));
        return info;
    }

    // SuperBlob index starts at offset 12, with 8 bytes (type, offset) per entry.
    let count_usize = count as usize;
    let Some(index_bytes) = count_usize.checked_mul(8).and_then(|n| n.checked_add(12)) else {
        info.parse_warning = Some("code signature blob count overflows".to_string());
        return info;
    };
    if index_bytes > sig_slice.len() {
        info.parse_warning = Some(format!(
            "code signature index table ({index_bytes} bytes) exceeds blob size ({} bytes)",
            sig_slice.len()
        ));
        return info;
    }

    for i in 0..count_usize {
        let entry_off = 12 + i * 8;
        let Some(slot_type) = read_be_u32(sig_slice, entry_off) else {
            break;
        };
        let Some(blob_offset_u32) = read_be_u32(sig_slice, entry_off + 4) else {
            break;
        };
        let blob_offset = blob_offset_u32 as usize;

        if blob_offset
            .checked_add(8)
            .filter(|&e| e <= sig_slice.len())
            .is_none()
        {
            info.parse_warning = Some(format!(
                "code signature slot {slot_type} offset 0x{blob_offset:x} out of bounds"
            ));
            continue;
        }

        let Some(blob_magic) = read_be_u32(sig_slice, blob_offset) else {
            continue;
        };
        let Some(blob_len) = read_be_u32(sig_slice, blob_offset + 4) else {
            continue;
        };
        let blob_end = blob_offset.saturating_add(blob_len as usize);
        if blob_end > sig_slice.len() {
            info.parse_warning = Some(format!(
                "code signature blob at 0x{blob_offset:x} length {blob_len} exceeds signature data"
            ));
            continue;
        }

        let blob = &sig_slice[blob_offset..blob_end];
        match (slot_type, blob_magic) {
            (CSSLOT_CODEDIRECTORY, CSMAGIC_CODEDIRECTORY) | (_, CSMAGIC_CODEDIRECTORY) => {
                // CodeDirectory header:
                // 0: magic (4), 4: length (4), 8: version (4), 12: flags (4),
                // 16: hashOffset (4), 20: identOffset (4), ..., 36: hashSize (1), 37: hashType (1)
                if blob.len() >= 40 {
                    info.code_directory_flags = read_be_u32(blob, 12);
                    info.hash_type = blob.get(37).copied();
                    if let Some(ident_off) = read_be_u32(blob, 20) {
                        let ident_off = ident_off as usize;
                        if let Some(rest) = blob.get(ident_off..) {
                            if let Some(nul) = rest.iter().position(|&b| b == 0) {
                                if let Ok(ident) = std::str::from_utf8(&rest[..nul]) {
                                    if info.code_directory_identifier.is_none() {
                                        info.code_directory_identifier = Some(ident.to_string());
                                    }
                                }
                            }
                        }
                    }
                }
            }
            (CSSLOT_REQUIREMENTS, _) | (_, CSMAGIC_REQUIREMENTS) => {
                info.has_requirements = true;
            }
            (CSSLOT_ENTITLEMENTS, _) | (_, CSMAGIC_EMBEDDED_ENTITLEMENTS) => {
                info.has_entitlements = true;
            }
            (CSSLOT_SIGNATURESLOT, _) | (_, CSMAGIC_BLOBWRAPPER) => {
                info.has_cms_signature = true;
            }
            _ => {}
        }
    }

    info
}

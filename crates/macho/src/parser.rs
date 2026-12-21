//! Bounds-checked Mach-O and Universal/Fat binary parser.

use std::path::Path;

use goblin::mach::constants::cputype::CPU_SUBTYPE_MASK;
use goblin::mach::fat::{
    FatArch, FatHeader, FAT_CIGAM, FAT_MAGIC, SIZEOF_FAT_ARCH, SIZEOF_FAT_HEADER,
};
use goblin::mach::header::{flag_to_str, MH_CIGAM, MH_CIGAM_64, MH_MAGIC, MH_MAGIC_64};
use goblin::mach::load_command::{cmd_to_str, CommandVariant};
use goblin::mach::symbols::{N_EXT, N_STAB, N_TYPE, N_UNDF};
use goblin::mach::{peek, MachO};

use crate::code_sign::parse_code_signature;
use crate::error::MachOError;
use crate::types::{
    Architecture, BuildVersionInfo, DependencyKind, DylibDependency, DysymtabInfo, Endianness,
    FatBinary, FatSlice, FileType, LoadCommandInfo, MachFile, MachOHeader, MachOImage, SectionInfo,
    SegmentInfo, SymbolInfo, UnsupportedFeature,
};

/// Parses a Mach-O or Universal/Fat binary from a file on disk.
pub fn parse_file(path: impl AsRef<Path>) -> Result<MachFile, MachOError> {
    let path = path.as_ref();
    let bytes = std::fs::read(path).map_err(|source| MachOError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    parse_bytes(&bytes)
}

/// Parses a Mach-O or Universal/Fat binary from an in-memory byte slice.
///
/// This function never executes code and validates guest-controlled offsets and
/// lengths before slicing or indexing.
pub fn parse_bytes(bytes: &[u8]) -> Result<MachFile, MachOError> {
    if bytes.len() < 4 {
        return Err(MachOError::TooSmall { size: bytes.len() });
    }

    let magic = peek(bytes, 0)?;
    match magic {
        FAT_MAGIC | FAT_CIGAM => parse_fat(bytes, magic).map(MachFile::Fat),
        MH_MAGIC | MH_CIGAM | MH_MAGIC_64 | MH_CIGAM_64 => parse_single_macho(bytes)
            .map(Box::new)
            .map(MachFile::Single),
        other => Err(MachOError::InvalidMagic { magic: other }),
    }
}

fn parse_fat(bytes: &[u8], magic: u32) -> Result<FatBinary, MachOError> {
    if magic == FAT_CIGAM {
        return Err(MachOError::Malformed(
            "unexpected little-endian fat magic 0xbebafeca (fat headers must be big-endian)"
                .to_string(),
        ));
    }
    if bytes.len() < SIZEOF_FAT_HEADER {
        return Err(MachOError::TooSmall { size: bytes.len() });
    }

    let header = FatHeader::parse(bytes)?;
    let nfat = header.nfat_arch as usize;

    // Guard against Java .class files (which share 0xcafebabe) or absurd counts.
    let table_bytes = nfat
        .checked_mul(SIZEOF_FAT_ARCH)
        .and_then(|n| n.checked_add(SIZEOF_FAT_HEADER))
        .ok_or_else(|| {
            MachOError::Malformed("fat architecture count overflows usize".to_string())
        })?;

    if table_bytes > bytes.len() {
        return Err(MachOError::OutOfBounds {
            context: "fat arch table",
            offset: SIZEOF_FAT_HEADER as u64,
            len: (nfat as u64).saturating_mul(SIZEOF_FAT_ARCH as u64),
            total: bytes.len(),
        });
    }

    if nfat == 0 {
        return Err(MachOError::Malformed(
            "Universal/Fat binary declares 0 architecture slices".to_string(),
        ));
    }

    let mut slices = Vec::with_capacity(nfat);
    for index in 0..nfat {
        let entry_offset = SIZEOF_FAT_HEADER + index * SIZEOF_FAT_ARCH;
        let arch = FatArch::parse(bytes, entry_offset)?;

        let slice_start = arch.offset as usize;
        let slice_len = arch.size as usize;
        let slice_end =
            slice_start
                .checked_add(slice_len)
                .ok_or_else(|| MachOError::OutOfBounds {
                    context: "fat slice",
                    offset: u64::from(arch.offset),
                    len: u64::from(arch.size),
                    total: bytes.len(),
                })?;

        if slice_start < table_bytes {
            return Err(MachOError::Malformed(format!(
                "fat slice {index} offset 0x{slice_start:x} overlaps fat header table"
            )));
        }

        let Some(slice_bytes) = bytes.get(slice_start..slice_end) else {
            return Err(MachOError::OutOfBounds {
                context: "fat slice",
                offset: u64::from(arch.offset),
                len: u64::from(arch.size),
                total: bytes.len(),
            });
        };

        let architecture = Architecture::from_cputype(arch.cputype);
        let (image, slice_error) = match parse_single_macho(slice_bytes) {
            Ok(img) => (Some(img), None),
            Err(err) => (None, Some(err.to_string())),
        };

        slices.push(FatSlice {
            index,
            architecture,
            cputype: arch.cputype,
            cpusubtype: arch.cpusubtype & !CPU_SUBTYPE_MASK,
            offset: arch.offset,
            size: arch.size,
            align: arch.align,
            image,
            slice_error,
        });
    }

    Ok(FatBinary { magic, slices })
}

fn parse_single_macho(bytes: &[u8]) -> Result<MachOImage, MachOError> {
    // Use lossy parse in goblin only after checking header magic, or strict parse first
    // and surface clear diagnostics on malformed sections/symbols.
    let macho = MachO::parse(bytes, 0)?;
    let header = build_header(&macho);
    let mut unsupported_features = Vec::new();

    if !header.is_64 {
        unsupported_features.push(UnsupportedFeature {
            feature: "32-bit Mach-O".to_string(),
            reason: "Unloved targets 64-bit Mach-O binaries only".to_string(),
        });
    }

    if header.endianness == Endianness::Big {
        unsupported_features.push(UnsupportedFeature {
            feature: "Big-endian Mach-O".to_string(),
            reason: "Unloved targets little-endian x86_64/arm64 binaries".to_string(),
        });
    }

    if header.architecture != Architecture::X86_64 {
        unsupported_features.push(UnsupportedFeature {
            feature: format!("Architecture {}", header.architecture),
            reason: "Initial target architecture is x86_64 (arm64 planned for a future phase)"
                .to_string(),
        });
    }

    let segments = extract_segments(bytes, &macho)?;
    let (
        load_commands,
        dylinker,
        dylib_id,
        dependencies,
        rpaths,
        uuid,
        build_versions,
        dysymtab,
        code_signature,
        dyld_chained_fixups,
        dyld_exports_trie,
        dyld_info,
        is_encrypted,
        cmd_unsupported,
    ) = extract_load_commands(bytes, &macho)?;

    unsupported_features.extend(cmd_unsupported);

    if is_encrypted {
        unsupported_features.push(UnsupportedFeature {
            feature: "Encrypted Mach-O binary".to_string(),
            reason: "FairPlay/App Store encrypted binaries cannot be executed by Unloved"
                .to_string(),
        });
    }

    let (symbols, symbol_parse_warning) = extract_symbols(&macho);

    let entry_point = if macho.entry == 0 {
        None
    } else {
        Some(macho.entry)
    };

    Ok(MachOImage {
        header,
        load_commands,
        segments,
        dylinker,
        dylib_id,
        dependencies,
        rpaths,
        entry_point,
        uses_main_entry: !macho.old_style_entry && entry_point.is_some(),
        uuid,
        build_versions,
        symbols,
        symbol_parse_warning,
        dysymtab,
        code_signature,
        has_dyld_chained_fixups: dyld_chained_fixups.is_some(),
        dyld_chained_fixups,
        has_dyld_exports_trie: dyld_exports_trie.is_some(),
        dyld_exports_trie,
        has_dyld_info: dyld_info.is_some(),
        dyld_info,
        is_encrypted,
        unsupported_features,
    })
}

fn build_header(macho: &MachO<'_>) -> MachOHeader {
    let flags = macho.header.flags;
    let mut flag_names = Vec::new();
    for bit in 0..32 {
        let mask = 1u32 << bit;
        if (flags & mask) != 0 {
            let name = flag_to_str(mask).trim();
            if name != "UNKNOWN FLAG" {
                flag_names.push(name.to_string());
            } else {
                flag_names.push(format!("0x{mask:08x}"));
            }
        }
    }

    MachOHeader {
        magic: macho.header.magic,
        is_64: macho.is_64,
        endianness: if macho.little_endian {
            Endianness::Little
        } else {
            Endianness::Big
        },
        architecture: Architecture::from_cputype(macho.header.cputype),
        cputype: macho.header.cputype,
        cpusubtype: macho.header.cpusubtype & !CPU_SUBTYPE_MASK,
        filetype: FileType::from_raw(macho.header.filetype),
        ncmds: macho.header.ncmds,
        sizeofcmds: macho.header.sizeofcmds,
        flags,
        flag_names,
    }
}

fn extract_segments(bytes: &[u8], macho: &MachO<'_>) -> Result<Vec<SegmentInfo>, MachOError> {
    let mut segments = Vec::with_capacity(macho.segments.len());

    for seg in &macho.segments {
        let name = seg.name().unwrap_or("<invalid>").to_string();

        // Explicitly validate fileoff + filesize fits inside the image buffer.
        if seg.filesize > 0 {
            let end = seg
                .fileoff
                .checked_add(seg.filesize)
                .ok_or(MachOError::OutOfBounds {
                    context: "segment file range",
                    offset: seg.fileoff,
                    len: seg.filesize,
                    total: bytes.len(),
                })?;
            if end > bytes.len() as u64 {
                return Err(MachOError::OutOfBounds {
                    context: "segment file range",
                    offset: seg.fileoff,
                    len: seg.filesize,
                    total: bytes.len(),
                });
            }
        }

        let mut sections = Vec::new();
        for sec_res in seg {
            let (sec, _data) = sec_res?;
            sections.push(SectionInfo {
                sectname: sec.name().unwrap_or("<invalid>").to_string(),
                segname: sec.segname().unwrap_or("<invalid>").to_string(),
                addr: sec.addr,
                size: sec.size,
                offset: sec.offset,
                align: sec.align,
                reloff: sec.reloff,
                nreloc: sec.nreloc,
                flags: sec.flags,
            });
        }

        segments.push(SegmentInfo {
            name,
            vmaddr: seg.vmaddr,
            vmsize: seg.vmsize,
            fileoff: seg.fileoff,
            filesize: seg.filesize,
            maxprot: seg.maxprot,
            initprot: seg.initprot,
            flags: seg.flags,
            sections,
        });
    }

    Ok(segments)
}

#[allow(clippy::type_complexity)]
fn extract_load_commands(
    bytes: &[u8],
    macho: &MachO<'_>,
) -> Result<
    (
        Vec<LoadCommandInfo>,
        Option<String>,
        Option<String>,
        Vec<DylibDependency>,
        Vec<String>,
        Option<String>,
        Vec<BuildVersionInfo>,
        Option<DysymtabInfo>,
        Option<crate::types::CodeSignatureInfo>,
        Option<crate::types::LinkeditDataSpan>,
        Option<crate::types::LinkeditDataSpan>,
        Option<crate::types::DyldInfoSpan>,
        bool,
        Vec<UnsupportedFeature>,
    ),
    MachOError,
> {
    let mut load_commands = Vec::with_capacity(macho.load_commands.len());
    let mut dylinker = None;
    let mut dylib_id = None;
    let mut dependencies = Vec::new();
    let mut rpaths = Vec::new();
    let mut uuid = None;
    let mut build_versions = Vec::new();
    let mut dysymtab = None;
    let mut code_signature = None;
    let mut dyld_chained_fixups = None;
    let mut dyld_exports_trie = None;
    let mut dyld_info = None;
    let mut is_encrypted = false;
    let mut unsupported = Vec::new();

    for (index, lc) in macho.load_commands.iter().enumerate() {
        let cmd = lc.command.cmd();
        let cmdsize = lc.command.cmdsize();
        let name = cmd_to_str(cmd).to_string();
        let mut detail = None;

        match &lc.command {
            CommandVariant::Segment64(seg) => {
                detail = Some(format!(
                    "{} (vmaddr=0x{:x}, vmsize=0x{:x}, nsects={})",
                    seg.name().unwrap_or("<invalid>"),
                    seg.vmaddr,
                    seg.vmsize,
                    seg.nsects
                ));
            }
            CommandVariant::Segment32(seg) => {
                detail = Some(format!(
                    "{} (vmaddr=0x{:x}, vmsize=0x{:x}, nsects={})",
                    seg.name().unwrap_or("<invalid>"),
                    seg.vmaddr,
                    seg.vmsize,
                    seg.nsects
                ));
            }
            CommandVariant::LoadDylinker(dl) => {
                if let Some(path) = read_lc_str(bytes, lc.offset, cmdsize, dl.name) {
                    detail = Some(path.clone());
                    dylinker = Some(path);
                }
            }
            CommandVariant::IdDylib(d) => {
                if let Some(path) = read_lc_str(bytes, lc.offset, cmdsize, d.dylib.name) {
                    detail = Some(path.clone());
                    dylib_id = Some(path);
                }
            }
            CommandVariant::LoadDylib(d) => {
                push_dylib(
                    bytes,
                    lc.offset,
                    cmdsize,
                    d,
                    DependencyKind::Required,
                    &mut dependencies,
                    &mut detail,
                );
            }
            CommandVariant::LoadWeakDylib(d) => {
                push_dylib(
                    bytes,
                    lc.offset,
                    cmdsize,
                    d,
                    DependencyKind::Weak,
                    &mut dependencies,
                    &mut detail,
                );
            }
            CommandVariant::ReexportDylib(d) => {
                push_dylib(
                    bytes,
                    lc.offset,
                    cmdsize,
                    d,
                    DependencyKind::Reexport,
                    &mut dependencies,
                    &mut detail,
                );
            }
            CommandVariant::LazyLoadDylib(d) => {
                push_dylib(
                    bytes,
                    lc.offset,
                    cmdsize,
                    d,
                    DependencyKind::Lazy,
                    &mut dependencies,
                    &mut detail,
                );
            }
            CommandVariant::LoadUpwardDylib(d) => {
                push_dylib(
                    bytes,
                    lc.offset,
                    cmdsize,
                    d,
                    DependencyKind::Upward,
                    &mut dependencies,
                    &mut detail,
                );
            }
            CommandVariant::Rpath(r) => {
                if let Some(path) = read_lc_str(bytes, lc.offset, cmdsize, r.path) {
                    detail = Some(path.clone());
                    rpaths.push(path);
                }
            }
            CommandVariant::Main(ep) => {
                detail = Some(format!(
                    "entryoff=0x{:x}, stacksize=0x{:x}",
                    ep.entryoff, ep.stacksize
                ));
            }
            CommandVariant::Uuid(u) => {
                let formatted = format_uuid(&u.uuid);
                detail = Some(formatted.clone());
                uuid = Some(formatted);
            }
            CommandVariant::BuildVersion(bv) => {
                let info = BuildVersionInfo {
                    platform: platform_to_str(bv.platform),
                    minos: format_packed_version(bv.minos),
                    sdk: format_packed_version(bv.sdk),
                };
                detail = Some(format!(
                    "{} minos={} sdk={}",
                    info.platform, info.minos, info.sdk
                ));
                build_versions.push(info);
            }
            CommandVariant::VersionMinMacosx(v) => {
                let info = BuildVersionInfo {
                    platform: "macOS".to_string(),
                    minos: format_packed_version(v.version),
                    sdk: format_packed_version(v.sdk),
                };
                detail = Some(format!("macOS min={} sdk={}", info.minos, info.sdk));
                build_versions.push(info);
            }
            CommandVariant::Dysymtab(dy) => {
                let info = DysymtabInfo {
                    ilocalsym: dy.ilocalsym,
                    nlocalsym: dy.nlocalsym,
                    iextdefsym: dy.iextdefsym,
                    nextdefsym: dy.nextdefsym,
                    iundefsym: dy.iundefsym,
                    nundefsym: dy.nundefsym,
                    indirectsymoff: dy.indirectsymoff,
                    nindirectsyms: dy.nindirectsyms,
                };
                detail = Some(format!(
                    "local={}, extdef={}, undef={}",
                    info.nlocalsym, info.nextdefsym, info.nundefsym
                ));
                dysymtab = Some(info);
            }
            CommandVariant::CodeSignature(cs) => {
                let sig = parse_code_signature(bytes, cs.dataoff, cs.datasize);
                detail = Some(format!(
                    "offset=0x{:x}, size={} bytes",
                    cs.dataoff, cs.datasize
                ));
                code_signature = Some(sig);
            }
            CommandVariant::DyldChainedFixups(data) => {
                dyld_chained_fixups = Some(crate::types::LinkeditDataSpan {
                    dataoff: data.dataoff,
                    datasize: data.datasize,
                });
                detail = Some(format!(
                    "offset=0x{:x}, size={}",
                    data.dataoff, data.datasize
                ));
            }
            CommandVariant::DyldExportsTrie(data) => {
                dyld_exports_trie = Some(crate::types::LinkeditDataSpan {
                    dataoff: data.dataoff,
                    datasize: data.datasize,
                });
                detail = Some(format!(
                    "offset=0x{:x}, size={}",
                    data.dataoff, data.datasize
                ));
            }
            CommandVariant::DyldInfo(info) | CommandVariant::DyldInfoOnly(info) => {
                dyld_info = Some(crate::types::DyldInfoSpan {
                    rebase_off: info.rebase_off,
                    rebase_size: info.rebase_size,
                    bind_off: info.bind_off,
                    bind_size: info.bind_size,
                    weak_bind_off: info.weak_bind_off,
                    weak_bind_size: info.weak_bind_size,
                    lazy_bind_off: info.lazy_bind_off,
                    lazy_bind_size: info.lazy_bind_size,
                    export_off: info.export_off,
                    export_size: info.export_size,
                });
            }
            CommandVariant::EncryptionInfo64(enc) => {
                if enc.cryptid != 0 {
                    is_encrypted = true;
                }
                detail = Some(format!("cryptid={}", enc.cryptid));
            }
            CommandVariant::EncryptionInfo32(enc) => {
                if enc.cryptid != 0 {
                    is_encrypted = true;
                }
                detail = Some(format!("cryptid={}", enc.cryptid));
            }
            CommandVariant::Unimplemented(hdr) => {
                unsupported.push(UnsupportedFeature {
                    feature: format!("Load command 0x{:x}", hdr.cmd),
                    reason: "Unrecognized or unsupported Mach-O load command".to_string(),
                });
            }
            _ => {}
        }

        load_commands.push(LoadCommandInfo {
            index,
            cmd,
            name,
            cmdsize: u32::try_from(cmdsize).unwrap_or(u32::MAX),
            offset: lc.offset,
            detail,
        });
    }

    Ok((
        load_commands,
        dylinker,
        dylib_id,
        dependencies,
        rpaths,
        uuid,
        build_versions,
        dysymtab,
        code_signature,
        dyld_chained_fixups,
        dyld_exports_trie,
        dyld_info,
        is_encrypted,
        unsupported,
    ))
}

fn push_dylib(
    bytes: &[u8],
    cmd_offset: usize,
    cmdsize: usize,
    d: &goblin::mach::load_command::DylibCommand,
    kind: DependencyKind,
    out: &mut Vec<DylibDependency>,
    detail: &mut Option<String>,
) {
    let path = read_lc_str(bytes, cmd_offset, cmdsize, d.dylib.name)
        .unwrap_or_else(|| "<invalid path>".to_string());
    let current_version = format_packed_version(d.dylib.current_version);
    let compatibility_version = format_packed_version(d.dylib.compatibility_version);
    *detail = Some(format!("{path} ({kind}, compat {compatibility_version})"));
    out.push(DylibDependency {
        path,
        kind,
        current_version,
        compatibility_version,
        timestamp: d.dylib.timestamp,
    });
}

fn read_lc_str(bytes: &[u8], cmd_offset: usize, cmdsize: usize, str_offset: u32) -> Option<String> {
    let start = cmd_offset.checked_add(str_offset as usize)?;
    let cmd_end = cmd_offset.checked_add(cmdsize)?;
    let slice = bytes.get(start..cmd_end.min(bytes.len()))?;
    let nul_pos = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    Some(String::from_utf8_lossy(&slice[..nul_pos]).into_owned())
}

fn extract_symbols(macho: &MachO<'_>) -> (Vec<SymbolInfo>, Option<String>) {
    let mut symbols = Vec::new();
    let mut warning = None;

    for sym_res in macho.symbols() {
        match sym_res {
            Ok((name, nlist)) => {
                let is_debug = (nlist.n_type & N_STAB) != 0;
                let is_external = (nlist.n_type & N_EXT) != 0;
                let is_undefined = !is_debug && (nlist.n_type & N_TYPE) == N_UNDF;
                symbols.push(SymbolInfo {
                    name: name.to_string(),
                    n_type: nlist.n_type,
                    n_sect: u8::try_from(nlist.n_sect).unwrap_or(u8::MAX),
                    n_desc: nlist.n_desc,
                    n_value: nlist.n_value,
                    is_external,
                    is_undefined,
                    is_debug,
                });
            }
            Err(err) => {
                warning = Some(format!("truncated or malformed symbol entry: {err}"));
                break;
            }
        }
    }

    (symbols, warning)
}

fn format_uuid(uuid: &[u8; 16]) -> String {
    format!(
        "{:02X}{:02X}{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}",
        uuid[0], uuid[1], uuid[2], uuid[3],
        uuid[4], uuid[5],
        uuid[6], uuid[7],
        uuid[8], uuid[9],
        uuid[10], uuid[11], uuid[12], uuid[13], uuid[14], uuid[15]
    )
}

fn format_packed_version(ver: u32) -> String {
    let major = (ver >> 16) & 0xffff;
    let minor = (ver >> 8) & 0xff;
    let patch = ver & 0xff;
    format!("{major}.{minor}.{patch}")
}

fn platform_to_str(platform: u32) -> String {
    match platform {
        1 => "macOS".to_string(),
        2 => "iOS".to_string(),
        3 => "tvOS".to_string(),
        4 => "watchOS".to_string(),
        5 => "bridgeOS".to_string(),
        6 => "MacCatalyst".to_string(),
        7 => "iOSSimulator".to_string(),
        8 => "tvOSSimulator".to_string(),
        9 => "watchOSSimulator".to_string(),
        10 => "DriverKit".to_string(),
        11 => "visionOS".to_string(),
        12 => "visionOSSimulator".to_string(),
        other => format!("Platform({other})"),
    }
}

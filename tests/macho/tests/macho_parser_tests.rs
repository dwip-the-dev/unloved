//! Comprehensive Mach-O and Universal/Fat binary parser tests.

use unloved_macho::{parse_bytes, Architecture, DependencyKind, FileType, MachFile, MachOError};

fn push_u32_le(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_u64_le(buf: &mut Vec<u8>, v: u64) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_u32_be(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_be_bytes());
}

fn pad_16(s: &str) -> [u8; 16] {
    let mut out = [0u8; 16];
    let bytes = s.as_bytes();
    let len = bytes.len().min(16);
    out[..len].copy_from_slice(&bytes[..len]);
    out
}

/// Builds a realistic 64-bit little-endian Mach-O executable with:
/// - `LC_SEGMENT_64` (`__TEXT` with `__text` section)
/// - `LC_LOAD_DYLINKER` (`/usr/lib/dyld`)
/// - `LC_MAIN` (`entryoff = 0x100`)
/// - `LC_LOAD_DYLIB` (`/usr/lib/libSystem.B.dylib`)
/// - `LC_LOAD_WEAK_DYLIB` (`/System/Library/Frameworks/Metal.framework/Metal`)
/// - `LC_UUID`
/// - `LC_SYMTAB` (one defined `_main` and one undefined `_printf`)
/// - `LC_CODE_SIGNATURE` (valid SuperBlob + CodeDirectory + Entitlements)
fn build_valid_x86_64_macho() -> Vec<u8> {
    build_minimal_64_macho(0x0100_0007, 3, true)
}

fn build_minimal_64_macho(cputype: u32, cpusubtype: u32, with_full_tables: bool) -> Vec<u8> {
    let mut cmds = Vec::new();

    // 1. LC_SEGMENT_64 (__TEXT + 1 section __text) -> size = 72 + 80 = 152
    let seg_cmdsize = 72u32 + 80u32;
    push_u32_le(&mut cmds, 0x19); // LC_SEGMENT_64
    push_u32_le(&mut cmds, seg_cmdsize);
    cmds.extend_from_slice(&pad_16("__TEXT"));
    push_u64_le(&mut cmds, 0x1_0000_0000); // vmaddr
    push_u64_le(&mut cmds, 0x1000); // vmsize
    push_u64_le(&mut cmds, 0); // fileoff
    push_u64_le(&mut cmds, 0x400); // filesize (we will ensure total >= 0x400)
    push_u32_le(&mut cmds, 5); // maxprot (r-x)
    push_u32_le(&mut cmds, 5); // initprot (r-x)
    push_u32_le(&mut cmds, 1); // nsects
    push_u32_le(&mut cmds, 0); // flags

    // Section64 __text
    cmds.extend_from_slice(&pad_16("__text"));
    cmds.extend_from_slice(&pad_16("__TEXT"));
    push_u64_le(&mut cmds, 0x1_0000_0300); // addr
    push_u64_le(&mut cmds, 0x10); // size
    push_u32_le(&mut cmds, 0x300); // offset
    push_u32_le(&mut cmds, 4); // align
    push_u32_le(&mut cmds, 0); // reloff
    push_u32_le(&mut cmds, 0); // nreloc
    push_u32_le(&mut cmds, 0x8000_0400); // flags
    push_u32_le(&mut cmds, 0);
    push_u32_le(&mut cmds, 0);
    push_u32_le(&mut cmds, 0);

    let mut ncmds = 1u32;

    if with_full_tables {
        // 2. LC_LOAD_DYLINKER (0xe)
        let dl_path = b"/usr/lib/dyld\0";
        let dl_cmdsize = ((12 + dl_path.len() + 7) & !7) as u32;
        push_u32_le(&mut cmds, 0xe);
        push_u32_le(&mut cmds, dl_cmdsize);
        push_u32_le(&mut cmds, 12);
        cmds.extend_from_slice(dl_path);
        cmds.resize(cmds.len() + (dl_cmdsize as usize - 12 - dl_path.len()), 0);
        ncmds += 1;

        // 3. LC_MAIN (0x8000_0028)
        push_u32_le(&mut cmds, 0x8000_0028);
        push_u32_le(&mut cmds, 24);
        push_u64_le(&mut cmds, 0x300); // entryoff
        push_u64_le(&mut cmds, 0); // stacksize
        ncmds += 1;

        // 4. LC_LOAD_DYLIB (0xc) -> /usr/lib/libSystem.B.dylib
        let sys_path = b"/usr/lib/libSystem.B.dylib\0";
        let sys_cmdsize = ((24 + sys_path.len() + 7) & !7) as u32;
        push_u32_le(&mut cmds, 0xc);
        push_u32_le(&mut cmds, sys_cmdsize);
        push_u32_le(&mut cmds, 24); // name offset
        push_u32_le(&mut cmds, 2); // timestamp
        push_u32_le(&mut cmds, 0x0527_0000); // current_version 1319.0.0
        push_u32_le(&mut cmds, 0x0001_0000); // compat_version 1.0.0
        cmds.extend_from_slice(sys_path);
        cmds.resize(cmds.len() + (sys_cmdsize as usize - 24 - sys_path.len()), 0);
        ncmds += 1;

        // 5. LC_LOAD_WEAK_DYLIB (0x8000_0018)
        let weak_path = b"/System/Library/Frameworks/Metal.framework/Metal\0";
        let weak_cmdsize = ((24 + weak_path.len() + 7) & !7) as u32;
        push_u32_le(&mut cmds, 0x8000_0018);
        push_u32_le(&mut cmds, weak_cmdsize);
        push_u32_le(&mut cmds, 24);
        push_u32_le(&mut cmds, 2);
        push_u32_le(&mut cmds, 0x0001_0000);
        push_u32_le(&mut cmds, 0x0001_0000);
        cmds.extend_from_slice(weak_path);
        cmds.resize(
            cmds.len() + (weak_cmdsize as usize - 24 - weak_path.len()),
            0,
        );
        ncmds += 1;

        // 6. LC_UUID (0x1b)
        push_u32_le(&mut cmds, 0x1b);
        push_u32_le(&mut cmds, 24);
        cmds.extend_from_slice(&[
            0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee,
            0xff, 0x00,
        ]);
        ncmds += 1;

        // Reserve space for LC_SYMTAB (24 bytes) and LC_CODE_SIGNATURE (16 bytes)
        let symtab_cmd_pos = cmds.len();
        cmds.resize(symtab_cmd_pos + 24, 0);
        ncmds += 1;

        let codesig_cmd_pos = cmds.len();
        cmds.resize(codesig_cmd_pos + 16, 0);
        ncmds += 1;

        // Header (32 bytes) + cmds -> pad up to 0x400 for __TEXT, then append symtab + strtab + codesig.
        let mut bin = Vec::new();
        push_u32_le(&mut bin, 0xfeed_facf); // MH_MAGIC_64
        push_u32_le(&mut bin, cputype);
        push_u32_le(&mut bin, cpusubtype);
        push_u32_le(&mut bin, 2); // MH_EXECUTE
        push_u32_le(&mut bin, ncmds);
        push_u32_le(&mut bin, cmds.len() as u32);
        push_u32_le(&mut bin, 0x0020_0085); // MH_NOUNDEFS | MH_DYLDLINK | MH_TWOLEVEL | MH_PIE
        push_u32_le(&mut bin, 0); // reserved

        bin.extend_from_slice(&cmds);
        assert!(bin.len() <= 0x400);
        bin.resize(0x400, 0);

        // Build symtab (2 * 16 bytes) + strtab at offset 0x400
        let symoff = bin.len() as u32;
        let strtab = b"\0_main\0_printf\0";
        // Symbol 0: _main (N_SECT | N_EXT = 0x0f, sect 1, value 0x1_0000_0300)
        push_u32_le(&mut bin, 1); // n_strx
        bin.push(0x0f); // n_type
        bin.push(1); // n_sect
        bin.extend_from_slice(&0u16.to_le_bytes()); // n_desc
        push_u64_le(&mut bin, 0x1_0000_0300);
        // Symbol 1: _printf (N_UNDF | N_EXT = 0x01, sect 0, value 0)
        push_u32_le(&mut bin, 7); // n_strx
        bin.push(0x01); // n_type
        bin.push(0); // n_sect
        bin.extend_from_slice(&0u16.to_le_bytes()); // n_desc
        push_u64_le(&mut bin, 0);

        let stroff = bin.len() as u32;
        bin.extend_from_slice(strtab);

        // Patch LC_SYMTAB inside header+cmds (32 + symtab_cmd_pos)
        let patch_sym = 32 + symtab_cmd_pos;
        bin[patch_sym..patch_sym + 4].copy_from_slice(&0x2u32.to_le_bytes()); // LC_SYMTAB
        bin[patch_sym + 4..patch_sym + 8].copy_from_slice(&24u32.to_le_bytes());
        bin[patch_sym + 8..patch_sym + 12].copy_from_slice(&symoff.to_le_bytes());
        bin[patch_sym + 12..patch_sym + 16].copy_from_slice(&2u32.to_le_bytes());
        bin[patch_sym + 16..patch_sym + 20].copy_from_slice(&stroff.to_le_bytes());
        bin[patch_sym + 20..patch_sym + 24].copy_from_slice(&(strtab.len() as u32).to_le_bytes());

        // Build SuperBlob code signature (CodeDirectory + Entitlements)
        let sigoff = bin.len() as u32;
        let mut sig = Vec::new();
        // SuperBlob header (12) + 2 index entries (16) = 28 bytes
        let cd_offset = 28u32;
        let cd_ident = b"com.example.hello\0";
        let cd_len = 40u32 + cd_ident.len() as u32;
        let ent_offset = cd_offset + cd_len;
        let ent_payload = b"<plist><dict/></plist>";
        let ent_len = 8u32 + ent_payload.len() as u32;
        let total_sig_len = ent_offset + ent_len;

        push_u32_be(&mut sig, 0xfade_0cc0); // CSMAGIC_EMBEDDED_SIGNATURE
        push_u32_be(&mut sig, total_sig_len);
        push_u32_be(&mut sig, 2); // count
                                  // Slot 0: CodeDirectory
        push_u32_be(&mut sig, 0);
        push_u32_be(&mut sig, cd_offset);
        // Slot 5: Entitlements
        push_u32_be(&mut sig, 5);
        push_u32_be(&mut sig, ent_offset);

        // CodeDirectory (40 bytes header + identifier)
        push_u32_be(&mut sig, 0xfade_0c02); // CSMAGIC_CODEDIRECTORY
        push_u32_be(&mut sig, cd_len);
        push_u32_be(&mut sig, 0x0002_0400); // version
        push_u32_be(&mut sig, 0x0000_0002); // flags (adhoc)
        push_u32_be(&mut sig, 40); // hashOffset
        push_u32_be(&mut sig, 40); // identOffset
        push_u32_be(&mut sig, 0); // nSpecialSlots
        push_u32_be(&mut sig, 0); // nCodeSlots
        push_u32_be(&mut sig, sigoff); // codeLimit
        sig.extend_from_slice(&[32, 2, 12, 0]); // hashSize=32, hashType=2 (SHA256), platform, pageSize=12
        sig.extend_from_slice(cd_ident);

        // Entitlements blob
        push_u32_be(&mut sig, 0xfade_7171);
        push_u32_be(&mut sig, ent_len);
        sig.extend_from_slice(ent_payload);

        let sigsize = sig.len() as u32;
        bin.extend_from_slice(&sig);

        let patch_cs = 32 + codesig_cmd_pos;
        bin[patch_cs..patch_cs + 4].copy_from_slice(&0x1du32.to_le_bytes()); // LC_CODE_SIGNATURE
        bin[patch_cs + 4..patch_cs + 8].copy_from_slice(&16u32.to_le_bytes());
        bin[patch_cs + 8..patch_cs + 12].copy_from_slice(&sigoff.to_le_bytes());
        bin[patch_cs + 12..patch_cs + 16].copy_from_slice(&sigsize.to_le_bytes());

        return bin;
    }

    let mut bin = Vec::new();
    push_u32_le(&mut bin, 0xfeed_facf);
    push_u32_le(&mut bin, cputype);
    push_u32_le(&mut bin, cpusubtype);
    push_u32_le(&mut bin, 2);
    push_u32_le(&mut bin, ncmds);
    push_u32_le(&mut bin, cmds.len() as u32);
    push_u32_le(&mut bin, 0);
    push_u32_le(&mut bin, 0);
    bin.extend_from_slice(&cmds);
    bin.resize(0x400, 0);
    bin
}

#[test]
fn parses_valid_64bit_executable_completely() {
    let bin = build_valid_x86_64_macho();
    let MachFile::Single(img) = parse_bytes(&bin).expect("valid Mach-O must parse") else {
        panic!("expected single Mach-O");
    };

    assert!(img.header.is_64);
    assert_eq!(img.header.architecture, Architecture::X86_64);
    assert_eq!(img.header.filetype, FileType::Execute);
    assert_eq!(img.dylinker.as_deref(), Some("/usr/lib/dyld"));
    assert_eq!(img.entry_point, Some(0x1_0000_0300));
    assert!(img.uses_main_entry);
    assert_eq!(
        img.uuid.as_deref(),
        Some("11223344-5566-7788-99AA-BBCCDDEEFF00")
    );

    assert_eq!(img.dependencies.len(), 2);
    assert_eq!(img.dependencies[0].path, "/usr/lib/libSystem.B.dylib");
    assert_eq!(img.dependencies[0].kind, DependencyKind::Required);
    assert_eq!(img.dependencies[1].kind, DependencyKind::Weak);

    assert_eq!(img.symbols.len(), 2);
    assert_eq!(img.symbols[0].name, "_main");
    assert!(!img.symbols[0].is_undefined);
    assert_eq!(img.symbols[1].name, "_printf");
    assert!(img.symbols[1].is_undefined);

    let sig = img
        .code_signature
        .expect("code signature should be present");
    assert_eq!(
        sig.code_directory_identifier.as_deref(),
        Some("com.example.hello")
    );
    assert!(sig.has_entitlements);
    assert!(!sig.has_cms_signature);
    assert!(sig.parse_warning.is_none());
    assert!(img.unsupported_features.is_empty());
}

#[test]
fn parses_universal_fat_binary_with_multiple_slices() {
    let x86_slice = build_valid_x86_64_macho();
    let arm_slice = build_minimal_64_macho(0x0100_000c, 0, false);

    let header_and_table_size = 8 + 2 * 20;
    let x86_offset = 0x1000u32;
    let arm_offset = 0x3000u32;

    let mut fat = Vec::new();
    push_u32_be(&mut fat, 0xcafe_babe); // FAT_MAGIC
    push_u32_be(&mut fat, 2); // nfat_arch

    // Arch 0: x86_64
    push_u32_be(&mut fat, 0x0100_0007);
    push_u32_be(&mut fat, 3);
    push_u32_be(&mut fat, x86_offset);
    push_u32_be(&mut fat, x86_slice.len() as u32);
    push_u32_be(&mut fat, 12);

    // Arch 1: arm64
    push_u32_be(&mut fat, 0x0100_000c);
    push_u32_be(&mut fat, 0);
    push_u32_be(&mut fat, arm_offset);
    push_u32_be(&mut fat, arm_slice.len() as u32);
    push_u32_be(&mut fat, 12);

    assert_eq!(fat.len(), header_and_table_size);
    fat.resize(x86_offset as usize, 0);
    fat.extend_from_slice(&x86_slice);
    fat.resize(arm_offset as usize, 0);
    fat.extend_from_slice(&arm_slice);

    let MachFile::Fat(parsed_fat) = parse_bytes(&fat).expect("valid fat binary must parse") else {
        panic!("expected Fat binary");
    };

    assert_eq!(parsed_fat.slices.len(), 2);
    assert_eq!(parsed_fat.slices[0].architecture, Architecture::X86_64);
    assert!(parsed_fat.slices[0].image.is_some());
    assert_eq!(parsed_fat.slices[1].architecture, Architecture::Arm64);
    let arm_img = parsed_fat.slices[1]
        .image
        .as_ref()
        .expect("arm64 slice parsed");
    assert!(arm_img
        .unsupported_features
        .iter()
        .any(|f| f.feature.contains("arm64")));
}

#[test]
fn rejects_invalid_and_too_small_inputs() {
    assert!(matches!(
        parse_bytes(&[]),
        Err(MachOError::TooSmall { size: 0 })
    ));
    assert!(matches!(
        parse_bytes(&[0x7f, b'E', b'L']),
        Err(MachOError::TooSmall { size: 3 })
    ));
    // ELF magic
    assert!(matches!(
        parse_bytes(&[0x7f, b'E', b'L', b'F', 2, 1, 1, 0]),
        Err(MachOError::InvalidMagic { .. })
    ));
}

#[test]
fn rejects_java_class_cafebabe_without_oom() {
    // Java class header: 0xCAFEBABE, minor=0, major=52 (0x00000034 -> nfat_arch=52)
    let mut fake_class = Vec::new();
    push_u32_be(&mut fake_class, 0xcafe_babe);
    push_u32_be(&mut fake_class, 0x0000_0034);
    fake_class.resize(64, 0);

    let err = parse_bytes(&fake_class).expect_err("Java class file must not parse as fat Mach-O");
    assert!(matches!(err, MachOError::OutOfBounds { .. }));
}

#[test]
fn rejects_malformed_segment_exceeding_file_size() {
    let mut bin = build_minimal_64_macho(0x0100_0007, 3, false);
    // Truncate binary below the declared __TEXT filesize (0x400)
    bin.truncate(256);
    let err = parse_bytes(&bin).expect_err("truncated segment must fail");
    assert!(matches!(
        err,
        MachOError::OutOfBounds { .. } | MachOError::Goblin(_)
    ));
}

#[test]
fn handles_macho_with_no_load_commands() {
    let mut bin = Vec::new();
    push_u32_le(&mut bin, 0xfeed_facf);
    push_u32_le(&mut bin, 0x0100_0007); // x86_64
    push_u32_le(&mut bin, 3);
    push_u32_le(&mut bin, 2); // MH_EXECUTE
    push_u32_le(&mut bin, 0); // ncmds = 0
    push_u32_le(&mut bin, 0); // sizeofcmds = 0
    push_u32_le(&mut bin, 0);
    push_u32_le(&mut bin, 0);

    let MachFile::Single(img) = parse_bytes(&bin).expect("empty load commands header should parse")
    else {
        panic!("expected single Mach-O");
    };
    assert!(img.load_commands.is_empty());
    assert!(img.dependencies.is_empty());
}

#[test]
fn flags_32bit_macho_as_unsupported_feature() {
    let mut bin = Vec::new();
    push_u32_le(&mut bin, 0xfeed_face); // MH_MAGIC (32-bit)
    push_u32_le(&mut bin, 7); // CPU_TYPE_X86
    push_u32_le(&mut bin, 3);
    push_u32_le(&mut bin, 2);
    push_u32_le(&mut bin, 0);
    push_u32_le(&mut bin, 0);
    push_u32_le(&mut bin, 0);
    bin.resize(32, 0);

    let MachFile::Single(img) =
        parse_bytes(&bin).expect("32-bit Mach-O header parses for diagnostics")
    else {
        panic!("expected single Mach-O");
    };
    assert!(!img.header.is_64);
    assert!(img
        .unsupported_features
        .iter()
        .any(|f| f.feature.contains("32-bit")));
}

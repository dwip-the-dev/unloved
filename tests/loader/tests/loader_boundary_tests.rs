//! Loader validation and memory mapping tests for `unloved-loader`.

use unloved_loader::{LoaderError, MappedImage};
use unloved_macho::{parse_bytes, MachFile};

fn build_test_executable() -> Vec<u8> {
    let mut cmds = Vec::new();
    // LC_SEGMENT_64 (__TEXT + 1 section __text)
    cmds.extend_from_slice(&0x19u32.to_le_bytes());
    cmds.extend_from_slice(&(72u32 + 80u32).to_le_bytes());
    let mut segname = [0u8; 16];
    segname[..6].copy_from_slice(b"__TEXT");
    cmds.extend_from_slice(&segname);
    cmds.extend_from_slice(&0x1_0000_0000u64.to_le_bytes()); // vmaddr
    cmds.extend_from_slice(&0x1000u64.to_le_bytes()); // vmsize
    cmds.extend_from_slice(&0u64.to_le_bytes()); // fileoff
    cmds.extend_from_slice(&0x400u64.to_le_bytes()); // filesize
    cmds.extend_from_slice(&5u32.to_le_bytes()); // maxprot
    cmds.extend_from_slice(&5u32.to_le_bytes()); // initprot (R|X)
    cmds.extend_from_slice(&1u32.to_le_bytes()); // nsects
    cmds.extend_from_slice(&0u32.to_le_bytes()); // flags

    let mut sectname = [0u8; 16];
    sectname[..6].copy_from_slice(b"__text");
    cmds.extend_from_slice(&sectname);
    cmds.extend_from_slice(&segname);
    cmds.extend_from_slice(&0x1_0000_0300u64.to_le_bytes()); // addr
    cmds.extend_from_slice(&4u64.to_le_bytes()); // size
    cmds.extend_from_slice(&0x300u32.to_le_bytes()); // offset
    cmds.extend_from_slice(&2u32.to_le_bytes()); // align
    cmds.extend_from_slice(&0u32.to_le_bytes()); // reloff
    cmds.extend_from_slice(&0u32.to_le_bytes()); // nreloc
    cmds.extend_from_slice(&0x8000_0400u32.to_le_bytes());
    cmds.extend_from_slice(&0u32.to_le_bytes());
    cmds.extend_from_slice(&0u32.to_le_bytes());
    cmds.extend_from_slice(&0u32.to_le_bytes());

    // LC_MAIN
    cmds.extend_from_slice(&0x8000_0028u32.to_le_bytes());
    cmds.extend_from_slice(&24u32.to_le_bytes());
    cmds.extend_from_slice(&0x300u64.to_le_bytes());
    cmds.extend_from_slice(&0u64.to_le_bytes());

    let mut bin = Vec::new();
    bin.extend_from_slice(&0xfeed_facfu32.to_le_bytes());
    bin.extend_from_slice(&0x0100_0007u32.to_le_bytes()); // x86_64
    bin.extend_from_slice(&3u32.to_le_bytes());
    bin.extend_from_slice(&2u32.to_le_bytes()); // MH_EXECUTE
    bin.extend_from_slice(&2u32.to_le_bytes()); // ncmds
    bin.extend_from_slice(&(cmds.len() as u32).to_le_bytes());
    bin.extend_from_slice(&0x0020_0000u32.to_le_bytes()); // MH_PIE
    bin.extend_from_slice(&0u32.to_le_bytes());
    bin.extend_from_slice(&cmds);
    bin.resize(0x400, 0);
    // Write recognizable bytes at entry offset 0x300 (`ret` = 0xc3, nop = 0x90)
    bin[0x300..0x304].copy_from_slice(&[0xb8, 0x2a, 0x00, 0x00]);
    bin
}

#[test]
fn maps_valid_x86_64_executable_and_reads_entry_bytes() {
    let bin = build_test_executable();
    let MachFile::Single(img) = parse_bytes(&bin).expect("valid Mach-O") else {
        panic!("expected single");
    };

    let mut mapped = MappedImage::load(&img, &bin).expect("mapping should succeed");
    assert_eq!(mapped.segments().len(), 1);
    assert_eq!(mapped.entry_va(), mapped.base_addr() + 0x300);

    let word = mapped
        .read_u64_at_guest_va(0x1_0000_0300)
        .expect("entry VA readable");
    assert_eq!(word & 0xffff_ffff, 0x0000_2ab8);

    mapped
        .write_u64_at_guest_va(0x1_0000_0308, 0xdead_beef_cafe_babe)
        .expect("writable before finalize_protections");
    assert_eq!(
        mapped.read_u64_at_guest_va(0x1_0000_0308).unwrap(),
        0xdead_beef_cafe_babe
    );

    mapped
        .finalize_protections()
        .expect("mprotect should succeed");
}

#[test]
fn rejects_arm64_executable_with_unsupported_architecture() {
    let mut bin = Vec::new();
    bin.extend_from_slice(&0xfeed_facfu32.to_le_bytes());
    bin.extend_from_slice(&0x0100_000cu32.to_le_bytes()); // arm64
    bin.extend_from_slice(&0u32.to_le_bytes());
    bin.extend_from_slice(&2u32.to_le_bytes());
    bin.extend_from_slice(&0u32.to_le_bytes());
    bin.extend_from_slice(&0u32.to_le_bytes());
    bin.extend_from_slice(&0u32.to_le_bytes());
    bin.extend_from_slice(&0u32.to_le_bytes());

    let MachFile::Single(img) = parse_bytes(&bin).expect("valid arm64 header") else {
        panic!("expected single");
    };
    assert!(matches!(
        MappedImage::validate(&img),
        Err(LoaderError::UnsupportedArchitecture(_))
    ));
}

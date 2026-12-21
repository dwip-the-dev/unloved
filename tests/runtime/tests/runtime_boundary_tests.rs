use std::path::Path;
use unloved_runtime::{run_executable, RuntimeError};

#[test]
fn runtime_reports_missing_executable_cleanly() {
    let err = run_executable(Path::new("/nonexistent/hello_macos"), &[])
        .expect_err("missing path must fail");
    assert!(matches!(err, RuntimeError::Io { .. }));
}

/// Builds a minimal runnable `x86_64` Mach-O executable whose `_main` performs a
/// raw Darwin BSD `write(1, "Hi!\n", 4)` (`rax = 0x2000004`) and returns `42`.
#[cfg(target_arch = "x86_64")]
#[test]
fn executes_minimal_x86_64_macho_with_darwin_syscall() {
    let mut cmds = Vec::new();
    // LC_SEGMENT_64 (__TEXT + __text)
    cmds.extend_from_slice(&0x19u32.to_le_bytes());
    cmds.extend_from_slice(&(72u32 + 80u32).to_le_bytes());
    let mut segname = [0u8; 16];
    segname[..6].copy_from_slice(b"__TEXT");
    cmds.extend_from_slice(&segname);
    cmds.extend_from_slice(&0x1_0000_0000u64.to_le_bytes()); // vmaddr
    cmds.extend_from_slice(&0x1000u64.to_le_bytes()); // vmsize
    cmds.extend_from_slice(&0u64.to_le_bytes()); // fileoff
    cmds.extend_from_slice(&0x400u64.to_le_bytes()); // filesize
    cmds.extend_from_slice(&5u32.to_le_bytes()); // maxprot (r-x)
    cmds.extend_from_slice(&5u32.to_le_bytes()); // initprot (r-x)
    cmds.extend_from_slice(&1u32.to_le_bytes()); // nsects
    cmds.extend_from_slice(&0u32.to_le_bytes()); // flags

    let mut sectname = [0u8; 16];
    sectname[..6].copy_from_slice(b"__text");
    cmds.extend_from_slice(&sectname);
    cmds.extend_from_slice(&segname);
    cmds.extend_from_slice(&0x1_0000_0300u64.to_le_bytes());
    cmds.extend_from_slice(&64u64.to_le_bytes());
    cmds.extend_from_slice(&0x300u32.to_le_bytes());
    cmds.extend_from_slice(&4u32.to_le_bytes());
    cmds.extend_from_slice(&[0u8; 24]);

    // LC_MAIN (entryoff = 0x300)
    cmds.extend_from_slice(&0x8000_0028u32.to_le_bytes());
    cmds.extend_from_slice(&24u32.to_le_bytes());
    cmds.extend_from_slice(&0x300u64.to_le_bytes());
    cmds.extend_from_slice(&0u64.to_le_bytes());

    let mut bin = Vec::new();
    bin.extend_from_slice(&0xfeed_facfu32.to_le_bytes());
    bin.extend_from_slice(&0x0100_0007u32.to_le_bytes());
    bin.extend_from_slice(&3u32.to_le_bytes());
    bin.extend_from_slice(&2u32.to_le_bytes()); // MH_EXECUTE
    bin.extend_from_slice(&2u32.to_le_bytes()); // ncmds
    bin.extend_from_slice(&(cmds.len() as u32).to_le_bytes());
    bin.extend_from_slice(&0x0020_0000u32.to_le_bytes()); // MH_PIE
    bin.extend_from_slice(&0u32.to_le_bytes());
    bin.extend_from_slice(&cmds);
    bin.resize(0x400, 0);

    // x86_64 machine code at 0x300:
    //   mov eax, 0x02000004      ; b8 04 00 00 02
    //   mov edi, 1               ; bf 01 00 00 00
    //   lea rsi, [rip + 0x17]    ; 48 8d 35 17 00 00 00  (points to 0x300+5+5+7+0x17 = 0x328)
    //   mov edx, 4               ; ba 04 00 00 00
    //   syscall                  ; 0f 05
    //   mov eax, 42              ; b8 2a 00 00 00
    //   ret                      ; c3
    let code: [u8; 30] = [
        0xb8, 0x04, 0x00, 0x00, 0x02, 0xbf, 0x01, 0x00, 0x00, 0x00, 0x48, 0x8d, 0x35, 0x17, 0x00,
        0x00, 0x00, 0xba, 0x04, 0x00, 0x00, 0x00, 0x0f, 0x05, 0xb8, 0x2a, 0x00, 0x00, 0x00, 0xc3,
    ];
    bin[0x300..0x300 + code.len()].copy_from_slice(&code);
    // String "Hi!\n" at 0x328 (0x300 + 5 + 5 + 7 + 0x17 = 0x328)
    bin[0x328..0x32c].copy_from_slice(b"Hi!\n");

    let path = std::env::temp_dir().join(format!("unloved_exec_test_{}.macho", std::process::id()));
    std::fs::write(&path, &bin).unwrap();
    let status = run_executable(&path, &[]).expect("Mach-O guest execution should succeed");
    let _ = std::fs::remove_file(&path);
    assert_eq!(status, 42);
}

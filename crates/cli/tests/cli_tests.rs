//! CLI integration tests for `unloved`.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn unloved_bin() -> &'static str {
    env!("CARGO_BIN_EXE_unloved")
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("unloved_cli_test_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn minimal_x86_64_macho() -> Vec<u8> {
    let mut cmds = Vec::new();
    // LC_LOAD_DYLINKER
    let dl = b"/usr/lib/dyld\0";
    let dl_sz = ((12 + dl.len() + 7) & !7) as u32;
    cmds.extend_from_slice(&0xeu32.to_le_bytes());
    cmds.extend_from_slice(&dl_sz.to_le_bytes());
    cmds.extend_from_slice(&12u32.to_le_bytes());
    cmds.extend_from_slice(dl);
    cmds.resize(cmds.len() + (dl_sz as usize - 12 - dl.len()), 0);

    // LC_LOAD_DYLIB
    let sys = b"/usr/lib/libSystem.B.dylib\0";
    let sys_sz = ((24 + sys.len() + 7) & !7) as u32;
    cmds.extend_from_slice(&0xcu32.to_le_bytes());
    cmds.extend_from_slice(&sys_sz.to_le_bytes());
    cmds.extend_from_slice(&24u32.to_le_bytes());
    cmds.extend_from_slice(&2u32.to_le_bytes());
    cmds.extend_from_slice(&0x0527_0000u32.to_le_bytes());
    cmds.extend_from_slice(&0x0001_0000u32.to_le_bytes());
    cmds.extend_from_slice(sys);
    cmds.resize(cmds.len() + (sys_sz as usize - 24 - sys.len()), 0);

    let mut bin = Vec::new();
    bin.extend_from_slice(&0xfeed_facfu32.to_le_bytes());
    bin.extend_from_slice(&0x0100_0007u32.to_le_bytes());
    bin.extend_from_slice(&3u32.to_le_bytes());
    bin.extend_from_slice(&2u32.to_le_bytes()); // MH_EXECUTE
    bin.extend_from_slice(&2u32.to_le_bytes()); // ncmds
    bin.extend_from_slice(&(cmds.len() as u32).to_le_bytes());
    bin.extend_from_slice(&0u32.to_le_bytes());
    bin.extend_from_slice(&0u32.to_le_bytes());
    bin.extend_from_slice(&cmds);
    bin
}

#[test]
fn version_and_system_info_succeed() {
    let ver = Command::new(unloved_bin())
        .arg("--version")
        .output()
        .expect("run --version");
    assert!(ver.status.success());
    assert!(String::from_utf8_lossy(&ver.stdout).contains("unloved"));

    let sys = Command::new(unloved_bin())
        .arg("system-info")
        .output()
        .expect("run system-info");
    assert!(sys.status.success());
    let stdout = String::from_utf8_lossy(&sys.stdout);
    assert!(stdout.contains("Unloved Runtime"));
    assert!(stdout.contains("Host OS:"));
}

#[test]
fn help_lists_implemented_commands_only() {
    let help = Command::new(unloved_bin())
        .arg("--help")
        .output()
        .expect("run --help");
    assert!(help.status.success());
    let stdout = String::from_utf8_lossy(&help.stdout);
    assert!(stdout.contains("inspect"));
    assert!(stdout.contains("deps"));
    assert!(stdout.contains("compatibility"));
    assert!(stdout.contains("run"));
    assert!(stdout.contains("system-info"));
}

#[test]
fn inspect_and_deps_work_on_binary_and_app_bundle() {
    let root = temp_dir("bundle");
    let app_dir = root.join("Demo.app");
    let contents = app_dir.join("Contents");
    let macos = contents.join("MacOS");
    let frameworks = contents.join("Frameworks");
    fs::create_dir_all(&macos).unwrap();
    fs::create_dir_all(&frameworks).unwrap();
    fs::create_dir_all(frameworks.join("FlutterMacOS.framework")).unwrap();

    fs::write(
        contents.join("Info.plist"),
        r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>Demo</string>
<key>CFBundleIdentifier</key><string>org.example.demo</string>
<key>CFBundleShortVersionString</key><string>1.0.0</string>
</dict></plist>"#,
    )
    .unwrap();

    let bin_path = macos.join("Demo");
    fs::write(&bin_path, minimal_x86_64_macho()).unwrap();

    let inspect_bin = Command::new(unloved_bin())
        .args(["inspect"])
        .arg(&bin_path)
        .output()
        .unwrap();
    assert!(inspect_bin.status.success());
    let out = String::from_utf8_lossy(&inspect_bin.stdout);
    assert!(out.contains("Architecture: x86_64"));
    assert!(out.contains("/usr/lib/libSystem.B.dylib"));

    let inspect_app = Command::new(unloved_bin())
        .args(["inspect"])
        .arg(&app_dir)
        .output()
        .unwrap();
    assert!(inspect_app.status.success());
    let app_out = String::from_utf8_lossy(&inspect_app.stdout);
    assert!(app_out.contains("UNLOVED APPLICATION BUNDLE INSPECTOR"));
    assert!(app_out.contains("org.example.demo"));
    assert!(app_out.contains("FlutterMacOS.framework"));

    let deps = Command::new(unloved_bin())
        .args(["deps"])
        .arg(&app_dir)
        .output()
        .unwrap();
    assert!(deps.status.success());
    assert!(String::from_utf8_lossy(&deps.stdout).contains("/usr/lib/libSystem.B.dylib"));

    let compat = Command::new(unloved_bin())
        .args(["compatibility"])
        .arg(&app_dir)
        .output()
        .unwrap();
    assert!(compat.status.success());
    assert!(String::from_utf8_lossy(&compat.stdout).contains("UNLOVED COMPATIBILITY REPORT"));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn inspect_rejects_invalid_file_with_nonzero_exit() {
    let root = temp_dir("invalid");
    let bad = root.join("not_macho.bin");
    fs::write(&bad, b"\x7fELFnotamacho").unwrap();

    let out = Command::new(unloved_bin())
        .args(["inspect"])
        .arg(&bad)
        .output()
        .unwrap();
    assert!(!out.status.success());
    let _ = fs::remove_dir_all(&root);
}

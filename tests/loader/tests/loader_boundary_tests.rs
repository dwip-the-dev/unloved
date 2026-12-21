//! Boundary validation tests for `unloved-loader`.

use unloved_loader::{validate_for_loading, LoaderError};
use unloved_macho::{parse_bytes, MachFile};

#[test]
fn loader_rejects_execution_until_phase_2_without_faking_success() {
    let mut bin = Vec::new();
    bin.extend_from_slice(&0xfeed_facfu32.to_le_bytes());
    bin.extend_from_slice(&0x0100_0007u32.to_le_bytes()); // x86_64
    bin.extend_from_slice(&3u32.to_le_bytes());
    bin.extend_from_slice(&2u32.to_le_bytes());
    bin.extend_from_slice(&0u32.to_le_bytes());
    bin.extend_from_slice(&0u32.to_le_bytes());
    bin.extend_from_slice(&0u32.to_le_bytes());
    bin.extend_from_slice(&0u32.to_le_bytes());

    let MachFile::Single(img) = parse_bytes(&bin).expect("valid header") else {
        panic!("expected single");
    };
    assert!(matches!(
        validate_for_loading(&img),
        Err(LoaderError::NotImplemented)
    ));
}

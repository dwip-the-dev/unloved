//! Error types for the Mach-O parser crate.

use std::path::PathBuf;
use thiserror::Error;

/// Errors that can occur while reading or parsing Mach-O or Fat/Universal binaries.
#[derive(Debug, Error)]
pub enum MachOError {
    #[error("failed to read Mach-O file {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("input is too small ({size} bytes) to be a valid Mach-O binary")]
    TooSmall { size: usize },

    #[error("unrecognized binary magic: 0x{magic:08x} (not a Mach-O or Universal/Fat binary)")]
    InvalidMagic { magic: u32 },

    #[error("malformed Mach-O structure: {0}")]
    Malformed(String),

    #[error(
        "out-of-bounds offset or length in {context}: offset={offset}, len={len}, total={total}"
    )]
    OutOfBounds {
        context: &'static str,
        offset: u64,
        len: u64,
        total: usize,
    },

    #[error("goblin parse failure: {0}")]
    Goblin(#[from] goblin::error::Error),
}

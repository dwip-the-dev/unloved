//! Mach-O executable loader for Unloved.
//!
//! Consumes validated structures from `unloved-macho` to prepare virtual
//! memory mappings, process relocations, and initialize the execution image.
//!
//! Status: Phase 2 (not yet implemented).

use thiserror::Error;
use unloved_macho::{Architecture, MachOImage};

/// Errors produced by the executable loader.
#[derive(Debug, Error)]
pub enum LoaderError {
    #[error("executable loading is not yet implemented (Phase 2)")]
    NotImplemented,

    #[error("unsupported target architecture: {0}")]
    UnsupportedArchitecture(Architecture),

    #[error("invalid or non-executable Mach-O image: {0}")]
    InvalidImage(String),
}

/// Planned loader entry point for preparing an executable image in memory.
pub fn validate_for_loading(image: &MachOImage) -> Result<(), LoaderError> {
    if !image.header.architecture.is_64_bit() {
        return Err(LoaderError::UnsupportedArchitecture(
            image.header.architecture,
        ));
    }
    Err(LoaderError::NotImplemented)
}

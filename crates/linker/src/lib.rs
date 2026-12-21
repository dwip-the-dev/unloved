//! Dynamic-linking compatibility subsystem for Unloved.
//!
//! Handles dylib dependency discovery, symbol lookup, two-level namespace
//! resolution, weak/re-exported symbols, and compatibility interposition.
//!
//! Status: Phase 4 (not yet implemented).

use thiserror::Error;

/// Errors returned by the dynamic linker subsystem.
#[derive(Debug, Error)]
pub enum LinkerError {
    #[error("dynamic linking is not yet implemented (Phase 4)")]
    NotImplemented,

    #[error("missing symbol: {0}")]
    MissingSymbol(String),

    #[error("unsupported library dependency: {0}")]
    UnsupportedDependency(String),
}

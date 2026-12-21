//! CoreFoundation framework compatibility subsystem for Unloved.
//!
//! Status: Phase 5 (not yet implemented).

use thiserror::Error;

/// Errors produced by CoreFoundation compatibility APIs.
#[derive(Debug, Error)]
pub enum CoreFoundationError {
    #[error("CoreFoundation API is not yet implemented (Phase 5): {0}")]
    NotImplemented(&'static str),
}

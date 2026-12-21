//! CoreGraphics framework compatibility subsystem for Unloved.
//!
//! Status: Phase 6+ (not yet implemented).

use thiserror::Error;

/// Errors produced by CoreGraphics compatibility APIs.
#[derive(Debug, Error)]
pub enum CoreGraphicsError {
    #[error("CoreGraphics API is not yet implemented (Phase 6+): {0}")]
    NotImplemented(&'static str),
}

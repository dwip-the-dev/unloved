//! AppKit framework compatibility subsystem for Unloved.
//!
//! Status: Phase 6+ (not yet implemented).

use thiserror::Error;

/// Errors produced by AppKit compatibility APIs.
#[derive(Debug, Error)]
pub enum AppKitError {
    #[error("AppKit API is not yet implemented (Phase 6+): {0}")]
    NotImplemented(&'static str),
}

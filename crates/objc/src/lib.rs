//! Objective-C runtime compatibility subsystem for Unloved.
//!
//! Status: Phase 5 (not yet implemented).

use thiserror::Error;

/// Errors produced by the Objective-C runtime subsystem.
#[derive(Debug, Error)]
pub enum ObjcError {
    #[error("Objective-C runtime operation is not yet implemented (Phase 5): {0}")]
    NotImplemented(&'static str),
}

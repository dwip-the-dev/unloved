//! Networking compatibility subsystem for Unloved.
//!
//! Status: Phase 3+ (not yet implemented).

use thiserror::Error;

/// Errors produced by networking compatibility operations.
#[derive(Debug, Error)]
pub enum NetworkingError {
    #[error("networking compatibility operation is not yet implemented (Phase 3+): {0}")]
    NotImplemented(&'static str),
}

//! Mach microkernel compatibility subsystem for Unloved.
//!
//! Status: Phase 3 (not yet implemented). Unsupported Mach operations return
//! explicit errors rather than faking success.

use thiserror::Error;

/// Errors returned by Mach compatibility APIs.
#[derive(Debug, Error)]
pub enum MachError {
    #[error("Mach operation is not yet implemented: {0}")]
    NotImplemented(&'static str),
}

//! Top-level runtime coordinator for Unloved.
//!
//! Coordinates loading, dynamic linking, execution engine setup, and
//! compatibility subsystems for a guest application.
//!
//! Status: Phase 2+ (not yet implemented).

use thiserror::Error;

/// Errors returned by the runtime coordinator.
#[derive(Debug, Error)]
pub enum RuntimeError {
    #[error("guest runtime execution is not yet implemented (Phase 2)")]
    NotImplemented,
}

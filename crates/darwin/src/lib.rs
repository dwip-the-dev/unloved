//! Darwin BSD/POSIX compatibility subsystem for Unloved.
//!
//! Maps Darwin-visible semantics (file descriptors, memory mapping, threading,
//! clocks, synchronization, networking, errno) onto Linux host facilities.
//!
//! Status: Phase 3 (not yet implemented).

use thiserror::Error;

/// Errors produced by Darwin compatibility operations.
#[derive(Debug, Error)]
pub enum DarwinError {
    #[error("Darwin compatibility operation is not yet implemented (Phase 3): {0}")]
    NotImplemented(&'static str),
}

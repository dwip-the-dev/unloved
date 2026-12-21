//! Guest execution strategy subsystem for Unloved.
//!
//! Encapsulates the hybrid execution model (native System V AMD64 execution
//! with High-Level ABI Thunking and Linux Syscall User Dispatch).
//!
//! Status: Phase 2 (not yet implemented).

use thiserror::Error;
use unloved_macho::Architecture;

/// Execution strategies supported or planned by Unloved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionStrategy {
    /// Native host execution with ABI thunking and Syscall User Dispatch (`x86_64` on `x86_64`).
    NativeHybridAbi,
    /// Future dynamic binary translation for cross-architecture execution (e.g., `arm64` on `x86_64`).
    DynamicBinaryTranslation,
}

/// Errors from the execution engine.
#[derive(Debug, Error)]
pub enum ExecutionError {
    #[error("execution backend is not yet implemented (Phase 2)")]
    NotImplemented,

    #[error("unsupported host/guest architecture combination: {0}")]
    UnsupportedArchitecture(Architecture),
}

//! Graphics backend abstraction for Unloved.
//!
//! Intended to host `wgpu` surface/device integration and Metal/CoreAnimation
//! compatibility adapters once Phase 6-7 graphics requirements are verified.
//!
//! Status: Phase 6 (not yet implemented).

use thiserror::Error;

/// Errors produced by the graphics subsystem.
#[derive(Debug, Error)]
pub enum GraphicsError {
    #[error("graphics subsystem is not yet implemented (Phase 6): {0}")]
    NotImplemented(&'static str),
}

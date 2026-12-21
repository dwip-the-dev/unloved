//! Linux windowing backend abstraction for Unloved.
//!
//! Intended to integrate `winit` across Wayland and X11 in Phase 6.
//!
//! Status: Phase 6 (not yet implemented).

use thiserror::Error;

/// Supported Linux display server targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayBackend {
    Wayland,
    X11,
}

/// Errors produced by the windowing subsystem.
#[derive(Debug, Error)]
pub enum WindowError {
    #[error("windowing subsystem is not yet implemented (Phase 6): {0}")]
    NotImplemented(&'static str),
}

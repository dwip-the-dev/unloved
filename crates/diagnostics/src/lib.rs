//! Structured logging, diagnostics, and compatibility reporting for Unloved.

use serde::{Deserialize, Serialize};
use tracing_subscriber::EnvFilter;

/// Initializes structured logging via `tracing_subscriber`.
///
/// Respects `RUST_LOG` when set; otherwise defaults to `debug` if `verbose` is
/// true and `info` otherwise. Safe to call multiple times (subsequent calls are
/// ignored).
pub fn init_logging(verbose: bool) {
    let default_directive = if verbose { "debug" } else { "info" };
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default_directive));

    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_target(false)
        .without_time()
        .try_init();
}

/// Application compatibility status values required by Unloved's testing policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApplicationCompatibilityStatus {
    NotTested,
    Unsupported,
    PartiallyWorking,
    Launches,
    Functional,
    FullyTested,
}

impl std::fmt::Display for ApplicationCompatibilityStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let label = match self {
            Self::NotTested => "Not tested",
            Self::Unsupported => "Unsupported",
            Self::PartiallyWorking => "Partially working",
            Self::Launches => "Launches",
            Self::Functional => "Functional",
            Self::FullyTested => "Fully tested",
        };
        f.write_str(label)
    }
}

/// Severity of a diagnostic finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiagnosticSeverity {
    Info,
    Warning,
    Error,
}

/// A single diagnostic item discovered while inspecting or validating an application.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticEntry {
    pub severity: DiagnosticSeverity,
    pub subsystem: String,
    pub message: String,
}

/// Structured compatibility / inspection report for a target binary or bundle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompatibilityReport {
    pub target: String,
    pub host_arch: String,
    pub guest_arch: Option<String>,
    pub entries: Vec<DiagnosticEntry>,
}

impl CompatibilityReport {
    /// Creates an empty report for the given target.
    #[must_use]
    pub fn new(target: impl Into<String>) -> Self {
        Self {
            target: target.into(),
            host_arch: format!("Linux {}", std::env::consts::ARCH),
            guest_arch: None,
            entries: Vec::new(),
        }
    }

    /// Appends a diagnostic entry.
    pub fn push(
        &mut self,
        severity: DiagnosticSeverity,
        subsystem: impl Into<String>,
        message: impl Into<String>,
    ) {
        self.entries.push(DiagnosticEntry {
            severity,
            subsystem: subsystem.into(),
            message: message.into(),
        });
    }

    /// Returns true if any entry has `DiagnosticSeverity::Error`.
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.entries
            .iter()
            .any(|e| e.severity == DiagnosticSeverity::Error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_tracks_errors() {
        let mut report = CompatibilityReport::new("hello_macos");
        assert!(!report.has_errors());
        report.push(DiagnosticSeverity::Warning, "linker", "Missing dylib");
        assert!(!report.has_errors());
        report.push(
            DiagnosticSeverity::Error,
            "macho",
            "Unsupported 32-bit binary",
        );
        assert!(report.has_errors());
    }
}

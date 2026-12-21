//! Top-level runtime coordinator for Unloved.
//!
//! Coordinates Mach-O parsing, segment mapping, dynamic linking, and guest execution.

use std::path::{Path, PathBuf};

use thiserror::Error;
use tracing::{error, info, warn};
use unloved_execution::{execute_mapped, ExecutionError};
use unloved_linker::{link_image, LinkerError, SymbolResolver};
use unloved_loader::{LoaderError, MappedImage};
use unloved_macho::{parse_bytes, Architecture, MachFile, MachOError, MachOImage};

/// Errors returned by the runtime coordinator.
#[derive(Debug, Error)]
pub enum RuntimeError {
    #[error("failed to read guest binary {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("Mach-O parsing failed: {0}")]
    MachO(#[from] MachOError),

    #[error("Universal/Fat binary does not contain a runnable x86_64 Mach-O slice")]
    NoRunnableSlice,

    #[error("loader error: {0}")]
    Loader(#[from] LoaderError),

    #[error("dynamic linker error: {0}")]
    Linker(#[from] LinkerError),

    #[error("execution error: {0}")]
    Execution(#[from] ExecutionError),
}

/// Loads, links, and executes a macOS Mach-O executable on Linux, returning its exit code.
pub fn run_executable(path: &Path, args: &[String]) -> Result<i32, RuntimeError> {
    info!("Unloved Runtime v{}", env!("CARGO_PKG_VERSION"));
    info!("Host: {} {}", std::env::consts::OS, std::env::consts::ARCH);

    let bytes = std::fs::read(path).map_err(|source| RuntimeError::Io {
        path: path.to_path_buf(),
        source,
    })?;

    info!("Loading Mach-O executable: {}", path.display());
    let mach_file = parse_bytes(&bytes)?;

    let (image, slice_bytes): (MachOImage, &[u8]) = match mach_file {
        MachFile::Single(img) => (*img, &bytes),
        MachFile::Fat(fat) => {
            let slice = fat
                .slices
                .into_iter()
                .find(|s| s.architecture == Architecture::X86_64 && s.image.is_some())
                .ok_or(RuntimeError::NoRunnableSlice)?;
            let start = slice.offset as usize;
            let end = start + slice.size as usize;
            let sub = bytes.get(start..end).ok_or(RuntimeError::NoRunnableSlice)?;
            (slice.image.unwrap(), sub)
        }
    };

    info!("Guest: macOS {}", image.header.architecture);
    for feat in &image.unsupported_features {
        warn!("Unsupported feature: {} ({})", feat.feature, feat.reason);
    }

    let mut mapped = MappedImage::load(&image, slice_bytes)?;
    info!("Architecture validated and segments mapped");

    info!(
        "Resolving dependencies ({} declared)",
        image.dependencies.len()
    );
    for dep in &image.dependencies {
        if !dep.path.contains("libSystem") {
            warn!("Unsupported or partial library dependency: {}", dep.path);
        }
    }

    let resolver = SymbolResolver::new();
    match link_image(&image, slice_bytes, &mut mapped, &resolver) {
        Ok(summary) => {
            info!(
                "Dynamic linking complete ({} rebased, {} bound)",
                summary.rebased_pointers, summary.bound_symbols
            );
        }
        Err(err) => {
            error!("Linking failed: {err}");
            return Err(err.into());
        }
    }

    mapped.finalize_protections()?;
    let exec_str = path.to_string_lossy();
    let status = execute_mapped(&mapped, &exec_str, args)?;
    Ok(status)
}

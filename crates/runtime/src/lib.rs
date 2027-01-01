//! Top-level runtime coordinator for Unloved.
//!
//! Coordinates Mach-O parsing, multi-dylib loading, dynamic linking, and guest execution.

use std::path::{Path, PathBuf};

use thiserror::Error;
use tracing::{error, info, warn};
use unloved_execution::{execute_linked_program, ExecutionError};
use unloved_linker::{DynamicLinker, LinkerError};
use unloved_loader::LoaderError;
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

/// Loads, dynamically links (including `@rpath`/`@loader_path` guest dylibs),
/// and executes a macOS Mach-O executable on Linux, returning its exit code.
pub fn run_executable(path: &Path, args: &[String]) -> Result<i32, RuntimeError> {
    info!("Unloved Runtime v{}", env!("CARGO_PKG_VERSION"));
    info!("Host: {} {}", std::env::consts::OS, std::env::consts::ARCH);

    // If running inside a macOS `<Name>.app/Contents/MacOS/<Bin>` bundle, register it
    // so `CFBundleGetMainBundle` / `NSBundle.mainBundle` / `NSApplicationMain` nib loading find it.
    if let Some(bundle_dir) = path.ancestors().find(|p| {
        p.extension().and_then(|e| e.to_str()) == Some("app") && p.join("Contents").is_dir()
    }) {
        unloved_corefoundation::set_main_bundle_path(bundle_dir);
    }

    let open_files: Vec<String> = args
        .iter()
        .filter(|a| !a.starts_with('-') && Path::new(a).exists())
        .map(|a| {
            std::fs::canonicalize(a)
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|_| a.clone())
        })
        .collect();
    if !open_files.is_empty() {
        unloved_appkit::set_launch_files(open_files);
    }

    let raw_bytes = std::fs::read(path).map_err(|source| RuntimeError::Io {
        path: path.to_path_buf(),
        source,
    })?;

    info!("Loading Mach-O executable: {}", path.display());
    let mach_file = parse_bytes(&raw_bytes)?;

    let (image, slice_bytes): (MachOImage, Vec<u8>) = match mach_file {
        MachFile::Single(img) => (*img, raw_bytes),
        MachFile::Fat(fat) => {
            let slice = fat
                .slices
                .into_iter()
                .find(|s| s.architecture == Architecture::X86_64 && s.image.is_some())
                .ok_or(RuntimeError::NoRunnableSlice)?;
            let start = slice.offset as usize;
            let end = start + slice.size as usize;
            let sub = raw_bytes
                .get(start..end)
                .ok_or(RuntimeError::NoRunnableSlice)?
                .to_vec();
            (slice.image.unwrap(), sub)
        }
    };

    info!("Guest: macOS {}", image.header.architecture);
    for feat in &image.unsupported_features {
        warn!("Unsupported feature: {} ({})", feat.feature, feat.reason);
    }

    let linker = DynamicLinker::new();
    let program = match linker.load_and_link(path, image, slice_bytes) {
        Ok(prog) => {
            info!(
                "Loaded {} image(s); dynamic linking complete ({} rebased, {} bound, {} initializer(s))",
                prog.loaded_image_count(),
                prog.summary.rebased_pointers,
                prog.summary.bound_symbols,
                prog.initializers().len()
            );
            prog
        }
        Err(err) => {
            error!("Linking failed: {err}");
            return Err(err.into());
        }
    };

    // Install host bridges for embedder code that depends on Swift runtime
    // features still under construction (Flutter's Swift platform run loop).
    unloved_appkit::flutter_runloop::install_flutter_runloop_overrides();

    let exec_str = path.to_string_lossy();
    let status = execute_linked_program(&program, &exec_str, args)?;
    Ok(status)
}

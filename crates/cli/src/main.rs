//! Command-line entrypoint for Unloved.

mod bundle;
mod printer;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use serde::Serialize;
use tracing::{info, warn};
use unloved_configuration::UnlovedConfig;
use unloved_diagnostics::init_logging;
use unloved_macho::{parse_file, MachFile};
use unloved_runtime::run_executable;

use crate::bundle::{inspect_app_bundle, AppBundleInfo};
use crate::printer::{print_bundle_header, print_dependencies, print_mach_file, InspectOptions};

#[derive(Debug, Parser)]
#[command(
    name = "unloved",
    version,
    about = "Unloved: A macOS application compatibility runtime for Linux",
    long_about = "Unloved inspects, links, and (in upcoming phases) executes macOS Mach-O binaries and .app bundles on Linux."
)]
struct Cli {
    /// Enable verbose diagnostic logging
    #[arg(short, long, global = true)]
    verbose: bool,

    /// Optional TOML configuration file
    #[arg(short, long, global = true, value_name = "FILE")]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Inspect a Mach-O binary, Universal/Fat binary, or macOS .app bundle
    Inspect {
        /// Path to a Mach-O executable, dylib, or .app bundle
        target: PathBuf,

        /// Inspect all slices inside a Universal/Fat binary
        #[arg(long)]
        all_slices: bool,

        /// Print segments and sections in detail
        #[arg(long)]
        segments: bool,

        /// Print symbol table entries
        #[arg(long)]
        symbols: bool,

        /// Output inspection result as JSON
        #[arg(long)]
        json: bool,
    },

    /// Display dynamic library dependencies for a Mach-O binary or .app bundle
    Deps {
        /// Path to a Mach-O executable, dylib, or .app bundle
        target: PathBuf,
    },

    /// Execute a supported macOS Mach-O executable or .app bundle
    Run {
        /// Path to a Mach-O executable or .app bundle
        target: PathBuf,

        /// Arguments passed to the guest application
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },

    /// Display host system and Unloved runtime subsystem status
    SystemInfo,
}

#[derive(Debug, Serialize)]
struct JsonInspection<'a> {
    bundle: Option<&'a AppBundleInfo>,
    macho: &'a MachFile,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let config = match &cli.config {
        Some(path) => UnlovedConfig::from_path(path)?,
        None => UnlovedConfig::default(),
    };
    init_logging(cli.verbose || config.runtime.verbose);

    match cli.command {
        Commands::Inspect {
            target,
            all_slices,
            segments,
            symbols,
            json,
        } => cmd_inspect(
            &target,
            InspectOptions {
                all_slices,
                show_segments: segments,
                show_symbols: symbols,
            },
            json,
        ),
        Commands::Deps { target } => cmd_deps(&target),
        Commands::Run { target, args } => {
            let code = cmd_run(&target, &args)?;
            if code != 0 {
                std::process::exit(code);
            }
            Ok(())
        }
        Commands::SystemInfo => {
            cmd_system_info();
            Ok(())
        }
    }
}

fn resolve_target(target: &Path) -> Result<(Option<AppBundleInfo>, PathBuf)> {
    if target.is_dir() {
        let bundle = inspect_app_bundle(target)?;
        let exec = bundle.main_executable.clone();
        Ok((Some(bundle), exec))
    } else {
        Ok((None, target.to_path_buf()))
    }
}

fn cmd_inspect(target: &Path, opts: InspectOptions, json: bool) -> Result<()> {
    info!("Unloved Mach-O Inspector v{}", env!("CARGO_PKG_VERSION"));
    let (bundle, binary_path) = resolve_target(target)?;
    let parsed = parse_file(&binary_path)
        .with_context(|| format!("failed to parse Mach-O binary at {}", binary_path.display()))?;

    if let MachFile::Single(ref img) = parsed {
        if !img.unsupported_features.is_empty() {
            for feat in &img.unsupported_features {
                warn!("{}: {}", feat.feature, feat.reason);
            }
        }
    }

    if json {
        let payload = JsonInspection {
            bundle: bundle.as_ref(),
            macho: &parsed,
        };
        println!("{}", serde_json::to_string_pretty(&payload)?);
        return Ok(());
    }

    if let Some(ref b) = bundle {
        print_bundle_header(b);
    }

    let label = binary_path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| binary_path.display().to_string());
    print_mach_file(&label, &parsed, &opts);
    Ok(())
}

fn cmd_deps(target: &Path) -> Result<()> {
    let (bundle, binary_path) = resolve_target(target)?;
    let parsed = parse_file(&binary_path)
        .with_context(|| format!("failed to parse Mach-O binary at {}", binary_path.display()))?;

    let label = bundle
        .as_ref()
        .map(|b| {
            format!(
                "{} ({})",
                b.bundle_path.display(),
                b.main_executable.display()
            )
        })
        .unwrap_or_else(|| binary_path.display().to_string());
    print_dependencies(&label, &parsed);
    Ok(())
}

fn cmd_run(target: &Path, args: &[String]) -> Result<i32> {
    let (_bundle, binary_path) = resolve_target(target)?;
    let code = run_executable(&binary_path, args)?;
    Ok(code)
}

fn cmd_system_info() {
    println!("Unloved Runtime v{}", env!("CARGO_PKG_VERSION"));
    println!("Host OS: {}", std::env::consts::OS);
    println!("Host Arch: {}", std::env::consts::ARCH);
    if let Ok(release) = std::fs::read_to_string("/proc/sys/kernel/osrelease") {
        println!("Kernel Release: {}", release.trim());
    }
    println!("Execution Strategy (x86_64): Native Hybrid ABI (HLE + Syscall User Dispatch)");
    println!("Implemented Subsystems:");
    println!("  - macho (Phase 1: Mach-O 64-bit & Universal/Fat static inspection)");
    println!("  - loader (Phase 2: Mach-O segment mapping & memory protection)");
    println!("  - linker (Phase 2: dyld chained fixups, opcode binding & libSystem resolution)");
    println!("  - syscall & darwin (Phase 2: Syscall User Dispatch & core libSystem thunks)");
    println!("  - execution & runtime (Phase 2: Native Hybrid ABI x86_64 runner)");
    println!("  - configuration (TOML runtime configuration)");
    println!("  - diagnostics (structured tracing & compatibility reports)");
    println!("  - cli (inspect, deps, run, system-info)");
    println!("Planned Subsystems (not yet implemented):");
    println!("  - mach (Phase 3)");
    println!("  - objc, foundation, corefoundation (Phase 5)");
    println!("  - window, graphics, coregraphics, appkit (Phase 6-7)");
}

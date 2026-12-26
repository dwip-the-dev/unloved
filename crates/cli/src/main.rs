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
use unloved_dmg::{extract_dmg_app, inspect_dmg, is_dmg_path, DmgInfo};
use unloved_linker::compatibility::analyze_compatibility;
use unloved_macho::{parse_file, MachFile};
use unloved_runtime::run_executable;

use crate::bundle::{inspect_app_bundle, AppBundleInfo};

// Guest Mach-O code writes heap fields using its own metadata layout. jemalloc
// keeps allocation metadata out-of-band, so those writes cannot corrupt glibc
// inline chunk headers and bring down the whole runtime.
#[global_allocator]
static ALLOC: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;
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
    /// Inspect a Mach-O binary, Universal/Fat binary, .app bundle, or .dmg image
    Inspect {
        /// Path to a Mach-O executable, dylib, .app bundle, or .dmg image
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

        /// Select a specific .app bundle when inspecting a .dmg
        #[arg(long, value_name = "NAME")]
        app: Option<String>,
    },

    /// Display dynamic library dependencies for a Mach-O binary, .app bundle, or .dmg image
    Deps {
        /// Path to a Mach-O executable, dylib, .app bundle, or .dmg image
        target: PathBuf,

        /// Select a specific .app bundle when inspecting a .dmg
        #[arg(long, value_name = "NAME")]
        app: Option<String>,
    },

    /// Analyze symbol & framework compatibility gaps for a Mach-O binary, .app bundle, or .dmg image
    Compatibility {
        /// Path to a Mach-O executable, dylib, .app bundle, or .dmg image
        target: PathBuf,

        /// Output compatibility report as JSON
        #[arg(long)]
        json: bool,

        /// Print all missing symbols instead of category summaries
        #[arg(long)]
        all_symbols: bool,

        /// Select a specific .app bundle when inspecting a .dmg
        #[arg(long, value_name = "NAME")]
        app: Option<String>,
    },

    /// Execute a supported macOS Mach-O executable, .app bundle, or .dmg image
    Run {
        /// Path to a Mach-O executable, .app bundle, or .dmg image
        target: PathBuf,

        /// Select a specific .app bundle when running a .dmg
        #[arg(long, value_name = "NAME")]
        app: Option<String>,

        /// Force re-extraction of a .dmg image instead of reusing the cache
        #[arg(long)]
        no_cache: bool,

        /// Arguments passed to the guest application
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },

    /// Display host system and Unloved runtime subsystem status
    SystemInfo,
}

#[derive(Debug, Serialize)]
struct JsonInspection<'a> {
    dmg: Option<&'a DmgInfo>,
    bundle: Option<&'a AppBundleInfo>,
    macho: Option<&'a MachFile>,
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
            app,
        } => cmd_inspect(
            &target,
            InspectOptions {
                all_slices,
                show_segments: segments,
                show_symbols: symbols,
            },
            json,
            app.as_deref(),
        ),
        Commands::Deps { target, app } => cmd_deps(&target, app.as_deref()),
        Commands::Compatibility {
            target,
            json,
            all_symbols,
            app,
        } => cmd_compatibility(&target, json, all_symbols, app.as_deref()),
        Commands::Run {
            target,
            app,
            no_cache,
            args,
        } => {
            let code = cmd_run(&target, app.as_deref(), no_cache, &args)?;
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

fn resolve_target(
    target: &Path,
    app_name: Option<&str>,
    no_cache: bool,
) -> Result<(Option<DmgInfo>, Option<AppBundleInfo>, PathBuf)> {
    if target.is_dir() {
        let bundle = inspect_app_bundle(target)?;
        let exec = bundle.main_executable.clone();
        Ok((None, Some(bundle), exec))
    } else if is_dmg_path(target) {
        let dmg_info = inspect_dmg(target)
            .with_context(|| format!("failed to inspect DMG image at {}", target.display()))?;
        let extracted = extract_dmg_app(target, app_name, no_cache)
            .with_context(|| format!("failed to extract app bundle from {}", target.display()))?;
        if extracted.cache_hit {
            info!(
                "Using cached DMG app '{}' at {}",
                extracted.app_name,
                extracted.app_path.display()
            );
        } else {
            info!(
                "Extracted DMG app '{}' to {}",
                extracted.app_name,
                extracted.app_path.display()
            );
        }
        let bundle = inspect_app_bundle(&extracted.app_path)?;
        let exec = bundle.main_executable.clone();
        Ok((Some(dmg_info), Some(bundle), exec))
    } else {
        Ok((None, None, target.to_path_buf()))
    }
}

fn print_dmg_header(info: &DmgInfo) {
    println!("UNLOVED DMG INSPECTOR");
    println!("Image: {}", info.path.display());
    println!("Container: {}", info.format);
    if let Some(ref t) = info.trailer {
        println!(
            "UDIF: version={}, sectors={}, data_fork={} bytes, xml_plist={} bytes",
            t.version, t.sector_count, t.data_fork_length, t.xml_length
        );
    }
    println!(
        "Volume: {} (v{}, block_size={}, files={}, folders={}{})",
        info.volume.format,
        info.volume.version,
        info.volume.block_size,
        info.volume.file_count,
        info.volume.folder_count,
        info.volume
            .label
            .as_deref()
            .map(|l| format!(", label='{l}'"))
            .unwrap_or_default()
    );
    if !info.partitions.is_empty() {
        println!("Partitions:");
        for p in &info.partitions {
            let codecs = if p.codecs.is_empty() {
                "none".to_string()
            } else {
                p.codecs.join(", ")
            };
            println!(
                "  [{:>2}] {} ({} bytes, codecs: {})",
                p.id, p.name, p.size_bytes, codecs
            );
        }
    }
    if !info.app_bundles.is_empty() {
        println!("App Bundles: {}", info.app_bundles.join(", "));
    }
    println!();
}

fn cmd_inspect(
    target: &Path,
    opts: InspectOptions,
    json: bool,
    app_name: Option<&str>,
) -> Result<()> {
    info!("Unloved Mach-O Inspector v{}", env!("CARGO_PKG_VERSION"));
    if is_dmg_path(target) {
        let dmg_info = inspect_dmg(target)
            .with_context(|| format!("failed to inspect DMG image at {}", target.display()))?;
        if dmg_info.app_bundles.is_empty() {
            if json {
                let payload = JsonInspection {
                    dmg: Some(&dmg_info),
                    bundle: None,
                    macho: None,
                };
                println!("{}", serde_json::to_string_pretty(&payload)?);
            } else {
                print_dmg_header(&dmg_info);
                println!("No .app bundles found inside DMG.");
            }
            return Ok(());
        }
        let extracted = extract_dmg_app(target, app_name, false)?;
        let bundle = inspect_app_bundle(&extracted.app_path)?;
        let parsed = parse_file(&bundle.main_executable).with_context(|| {
            format!(
                "failed to parse Mach-O binary at {}",
                bundle.main_executable.display()
            )
        })?;
        if json {
            let payload = JsonInspection {
                dmg: Some(&dmg_info),
                bundle: Some(&bundle),
                macho: Some(&parsed),
            };
            println!("{}", serde_json::to_string_pretty(&payload)?);
            return Ok(());
        }
        print_dmg_header(&dmg_info);
        print_bundle_header(&bundle);
        let label = bundle
            .main_executable
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| bundle.main_executable.display().to_string());
        print_mach_file(&label, &parsed, &opts);
        return Ok(());
    }

    let (dmg, bundle, binary_path) = resolve_target(target, app_name, false)?;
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
            dmg: dmg.as_ref(),
            bundle: bundle.as_ref(),
            macho: Some(&parsed),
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

fn cmd_deps(target: &Path, app_name: Option<&str>) -> Result<()> {
    let (_dmg, bundle, binary_path) = resolve_target(target, app_name, false)?;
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

fn cmd_compatibility(
    target: &Path,
    json: bool,
    all_symbols: bool,
    app_name: Option<&str>,
) -> Result<()> {
    let (_dmg, _bundle, binary_path) = resolve_target(target, app_name, false)?;
    let report = analyze_compatibility(&binary_path).with_context(|| {
        format!(
            "failed to analyze compatibility for {}",
            binary_path.display()
        )
    })?;

    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }

    println!("UNLOVED COMPATIBILITY REPORT");
    println!("Target: {}", report.target);
    println!("Verdict: {}", report.status);
    println!("Scanned x86_64 Images: {}", report.scanned_images.len());
    println!(
        "External Symbols: {} total ({} resolved by Unloved HLE, {} resolved inside bundle, {} missing unique)",
        report.total_external_symbols,
        report.resolved_by_unloved,
        report.resolved_by_guest_images,
        report.missing_symbol_count
    );

    if !report.missing_dependencies.is_empty() {
        println!("\nUnresolved Library/Framework Dependencies:");
        for dep in &report.missing_dependencies {
            println!(
                "  [{}] {} (required by {})",
                dep.kind, dep.library, dep.required_by
            );
        }
    }

    if !report.gaps_by_category.is_empty() {
        println!("\nMissing Symbols by Subsystem Category:");
        for cat in &report.gaps_by_category {
            println!(
                "  {:<36} {:>4}  (e.g. {})",
                cat.name,
                cat.count,
                cat.sample_symbols.join(", ")
            );
        }
    }

    if !report.missing_by_library.is_empty() {
        println!("\nMissing Symbols by Source Library/Framework:");
        for lib in report.missing_by_library.iter().take(15) {
            println!("  {:>4}  {}", lib.count, lib.name);
        }
    }

    if all_symbols && !report.missing_symbols.is_empty() {
        println!("\nAll Missing Symbols ({}):", report.missing_symbols.len());
        for sym in &report.missing_symbols {
            let weak_tag = if sym.weak { " [weak]" } else { "" };
            println!(
                "  [{}] {}{} ({})",
                sym.category, sym.symbol, weak_tag, sym.library
            );
        }
    }

    Ok(())
}

fn cmd_run(target: &Path, app_name: Option<&str>, no_cache: bool, args: &[String]) -> Result<i32> {
    let (_dmg, _bundle, binary_path) = resolve_target(target, app_name, no_cache)?;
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
    println!("  - loader (Phase 2: GuestArena, segment mapping & mprotect finalization)");
    println!(
        "  - linker (Phase 2/4: dyld chained fixups, opcode binding, export tries & TLV setup)"
    );
    println!(
        "  - syscall & darwin (Phase 2/3: Syscall User Dispatch, POSIX/BSD & libdispatch HLE)"
    );
    println!("  - mach & networking (Phase 3: Mach ports/VM/semaphores & Darwin sockets/kqueue)");
    println!("  - objc, corefoundation, foundation (Phase 5: ObjC runtime/ARC & Foundation HLE)");
    println!("  - security (SecRandomCopyBytes, Keychain SecItem*, SecCertificate/Policy, kSec*)");
    println!(
        "  - coretext & metal (CTFont/CTLine metrics, ImageIO, MTLDevice/IOSurface/CVDisplayLink)"
    );
    println!("  - graphics, window, coregraphics, appkit (Phase 6: winit/softbuffer Cocoa GUI & QuartzCore)");
    println!("  - execution & runtime (Phase 2: Native Hybrid ABI x86_64 runner)");
    println!("  - configuration (TOML runtime configuration)");
    println!("  - diagnostics (structured tracing & compatibility reports)");
    println!("  - cli (inspect, deps, compatibility, run, system-info)");
    println!("Unsupported / Partial Subsystems:");
    println!("  - swift ABI overlays (libswiftFoundation, Combine, SwiftUI)");
    println!("  - Metal AIR shader execution & FlutterMacOS Cocoa embedder");
}

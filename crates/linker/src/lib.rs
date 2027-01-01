//! Dynamic-linking compatibility subsystem for Unloved.
//!
//! Resolves Darwin dylib dependencies (`@rpath`, `@loader_path`,
//! `@executable_path`), parses Mach-O export tries, applies `LC_DYLD_CHAINED_FIXUPS`
//! and `LC_DYLD_INFO*` rebases/bindings, initializes Mach-O thread-local
//! variables (`__thread_vars`), and collects image initializers.

#![allow(clippy::items_after_test_module)]

mod compat_stubs;
pub mod compatibility;
mod desktop_hle;
pub mod exports;
pub mod lazy_trap;
pub mod libcxx;
mod stats_hle;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use thiserror::Error;
use tracing::{debug, error, info, warn};
use unloved_appintents::resolve_appintents_symbol;
use unloved_appkit::{ensure_appkit_initialized, resolve_appkit_symbol};
use unloved_corefoundation::resolve_corefoundation_symbol;
use unloved_coregraphics::resolve_coregraphics_symbol;
use unloved_coretext::{ensure_coretext_initialized, resolve_coretext_symbol};
use unloved_darwin::{
    clear_guest_dyld_images, darwin_tlv_get_addr, register_guest_dyld_image, register_tlv_template,
    resolve_libsystem_symbol,
};
use unloved_foundation::{ensure_foundation_initialized, resolve_foundation_symbol};
use unloved_loader::{GuestArena, LoaderError, MappedImage};
use unloved_mach::resolve_mach_symbol;
use unloved_macho::{parse_bytes, Architecture, DependencyKind, MachFile, MachOError, MachOImage};
use unloved_metal::{ensure_metal_initialized, resolve_metal_symbol};
use unloved_networking::resolve_network_symbol;
use unloved_objc::{realize_guest_objc_sections_with_path, resolve_objc_symbol};
use unloved_security::{ensure_security_initialized, resolve_security_symbol};
use unloved_swift::{ensure_swift_initialized, resolve_swift_symbol};
use unloved_swiftdata::resolve_swiftdata_symbol;
use unloved_swiftui::resolve_swiftui_symbol;

use crate::exports::{parse_export_trie, read_sleb128, read_uleb128, ExportTarget};

/// Errors returned by the dynamic linker subsystem.
#[derive(Debug, Error)]
pub enum LinkerError {
    #[error("failed to read dylib {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("failed to parse dylib Mach-O {path}: {source}")]
    MachO {
        path: PathBuf,
        #[source]
        source: MachOError,
    },

    #[error("dylib {0} does not contain an x86_64 slice")]
    NoX86_64Slice(PathBuf),

    #[error("missing symbol {symbol} (from library {library})")]
    MissingSymbol { library: String, symbol: String },

    #[error("unsupported or missing library dependency: {0}")]
    UnsupportedDependency(String),

    #[error("malformed dyld fixup or binding metadata: {0}")]
    MalformedMetadata(String),

    #[error("unsupported dyld pointer or import format: {0}")]
    UnsupportedFormat(String),

    #[error("loader memory access failed during linking: {0}")]
    Loader(#[from] LoaderError),
}

/// Result summary after dynamically linking a single mapped image.
#[derive(Debug, Clone, Default)]
pub struct LinkSummary {
    pub rebased_pointers: usize,
    pub bound_symbols: usize,
    pub resolved_names: Vec<String>,
}

/// A fully mapped, relocated, and bound Mach-O executable plus its loaded dylibs.
pub struct LinkedProgram {
    arena: Arc<GuestArena>,
    images: Vec<MappedImage>,
    main_index: usize,
    initializers: Vec<usize>,
    executable_ranges: Vec<(usize, usize)>,
    pub summary: LinkSummary,
}

impl LinkedProgram {
    #[must_use]
    pub fn arena_range(&self) -> (usize, usize) {
        (self.arena.base_addr(), self.arena.total_len())
    }

    #[must_use]
    pub fn main_image(&self) -> &MappedImage {
        &self.images[self.main_index]
    }

    #[must_use]
    pub fn initializers(&self) -> &[usize] {
        &self.initializers
    }

    #[must_use]
    pub fn executable_ranges(&self) -> &[(usize, usize)] {
        &self.executable_ranges
    }

    #[must_use]
    pub fn loaded_image_count(&self) -> usize {
        self.images.len()
    }
}

/// Symbol resolver bridging Darwin dylib dependencies to Unloved host implementations.
#[derive(Default)]
pub struct SymbolResolver {
    overrides: HashMap<String, usize>,
}

impl SymbolResolver {
    /// Creates a new resolver with built-in Darwin/Mach/Networking compatibility symbols.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers an additional or custom symbol address.
    pub fn register(&mut self, name: impl Into<String>, addr: usize) {
        self.overrides.insert(name.into(), addr);
    }

    /// Resolves a Darwin symbol from the specified HLE-backed system library path.
    pub fn resolve(&self, library: &str, symbol: &str) -> Option<usize> {
        if let Some(&addr) = self.overrides.get(symbol) {
            return Some(addr);
        }
        let normalized = symbol.strip_prefix('_').unwrap_or(symbol);
        if let Some(&addr) = self.overrides.get(normalized) {
            return Some(addr);
        }

        if matches!(normalized, "malloc_size" | "_malloc_size") {
            return Some(safe_malloc_size as *const () as usize);
        }

        if is_hle_system_library(library) {
            ensure_foundation_initialized();
            ensure_appkit_initialized();
            ensure_metal_initialized();
            ensure_coretext_initialized();
            ensure_swift_initialized();
            return resolve_libsystem_symbol(symbol)
                .or_else(|| resolve_mach_symbol(symbol))
                .or_else(|| resolve_network_symbol(symbol))
                .or_else(|| resolve_objc_symbol(symbol))
                .or_else(|| resolve_swift_symbol(symbol))
                .or_else(|| resolve_swiftdata_symbol(symbol))
                .or_else(|| resolve_appintents_symbol(symbol))
                .or_else(|| resolve_swiftui_symbol(symbol))
                .or_else(|| resolve_corefoundation_symbol(symbol))
                .or_else(|| resolve_foundation_symbol(symbol))
                .or_else(|| resolve_coregraphics_symbol(symbol))
                .or_else(|| resolve_coretext_symbol(symbol))
                .or_else(|| resolve_appkit_symbol(symbol))
                .or_else(|| resolve_metal_symbol(symbol))
                .or_else(|| stats_hle::resolve_stats_hle_symbol(symbol))
                .or_else(|| desktop_hle::resolve_desktop_hle_symbol(symbol))
                .or_else(|| compat_stubs::resolve_compat_stub(symbol));
        }

        if is_hle_framework(library) {
            ensure_foundation_initialized();
            ensure_appkit_initialized();
            ensure_security_initialized();
            ensure_metal_initialized();
            ensure_coretext_initialized();
            ensure_swift_initialized();
            if normalized == "$s6AppKit17NSApplicationMainys5Int32VAD_SpySpys4Int8VGSgGtF" {
                return resolve_appkit_symbol("_NSApplicationMain");
            }
            return resolve_corefoundation_symbol(symbol)
                .or_else(|| resolve_foundation_symbol(symbol))
                .or_else(|| resolve_coregraphics_symbol(symbol))
                .or_else(|| resolve_coretext_symbol(symbol))
                .or_else(|| resolve_appkit_symbol(symbol))
                .or_else(|| resolve_metal_symbol(symbol))
                .or_else(|| resolve_security_symbol(symbol))
                .or_else(|| resolve_network_symbol(symbol))
                .or_else(|| resolve_swift_symbol(symbol))
                .or_else(|| resolve_swiftdata_symbol(symbol))
                .or_else(|| resolve_appintents_symbol(symbol))
                .or_else(|| resolve_swiftui_symbol(symbol))
                .or_else(|| resolve_objc_symbol(symbol))
                .or_else(|| resolve_libsystem_symbol(symbol))
                .or_else(|| stats_hle::resolve_stats_hle_symbol(symbol))
                .or_else(|| desktop_hle::resolve_desktop_hle_symbol(symbol))
                .or_else(|| compat_stubs::resolve_compat_stub(symbol));
        }

        if normalized == "dyld_stub_binder" || normalized == "_tlv_bootstrap" {
            return resolve_libsystem_symbol(symbol);
        }

        stats_hle::resolve_stats_hle_symbol(symbol)
            .or_else(|| desktop_hle::resolve_desktop_hle_symbol(symbol))
            .or_else(|| compat_stubs::resolve_compat_stub(symbol))
    }
}

pub(crate) fn is_hle_system_library(library: &str) -> bool {
    library == "self"
        || library.contains("libSystem")
        || library.contains("libsystem_")
        || library.contains("libc++")
        || library.contains("libIOReport")
        || library.contains("libobjc")
        || library.contains("libcompression")
        || library.contains("libbz2")
        || library.contains("libxar")
        || library.contains("libz.")
}

pub(crate) fn is_hle_framework(library: &str) -> bool {
    library.contains("CoreFoundation.framework")
        || library.contains("Foundation.framework")
        || library.contains("CoreGraphics.framework")
        || library.contains("CoreText.framework")
        || library.contains("CoreServices.framework")
        || library.contains("ImageIO.framework")
        || library.contains("ApplicationServices.framework")
        || library.contains("Carbon.framework")
        || library.contains("AppKit.framework")
        || library.contains("Cocoa.framework")
        || library.contains("QuartzCore.framework")
        || library.contains("Metal.framework")
        || library.contains("MetalPerformanceShaders.framework")
        || library.contains("IOSurface.framework")
        || library.contains("CoreVideo.framework")
        || library.contains("Security.framework")
        || library.contains("SystemConfiguration.framework")
        || library.contains("Combine.framework")
        || library.contains("SwiftUI.framework")
        || library.contains("SwiftData.framework")
        || library.contains("AppIntents.framework")
        || library.contains("CoreData.framework")
        || library.contains("UserNotifications.framework")
        || library.contains("Vision.framework")
        || library.contains("WebKit.framework")
        || library.contains("AVFoundation.framework")
        || library.contains("Photos.framework")
        || library.contains("PhotosUI.framework")
        || library.contains("StoreKit.framework")
        || library.contains("ServiceManagement.framework")
        || library.contains("CoreAudio.framework")
        || library.contains("LocalAuthentication.framework")
        || library.contains("WidgetKit.framework")
        || library.contains("DiskArbitration.framework")
        || library.contains("CoreBluetooth.framework")
        || library.contains("IOBluetooth.framework")
        || library.contains("CoreLocation.framework")
        || library.contains("Charts.framework")
        || library.contains("IOKit.framework")
        || library.contains("CoreMedia.framework")
        || library.contains("Network.framework")
        || library.contains("EventKit.framework")
        || library.contains("ScriptingBridge.framework")
        || library.contains("CoreWLAN.framework")
        || library.contains("OpenGL.framework")
        || library.contains("Accessibility.framework")
        || library.contains("AudioToolbox.framework")
        || library.contains("CoreTransferable.framework")
        || library.contains("DeveloperToolsSupport.framework")
        || library.contains("OSAKit.framework")
        || library.contains("QuickLookUI.framework")
        || library.contains("Symbols.framework")
        || library.contains("VisionKit.framework")
        || library.contains("_StoreKit_SwiftUI.framework")
        || library.contains("libswift")
        || library.contains("/usr/lib/swift/")
}

struct LoadedUnit {
    path: String,
    image: MachOImage,
    bytes: Vec<u8>,
    mapped: MappedImage,
    exports: HashMap<String, ExportTarget>,
    dep_indices: Vec<Option<usize>>,
}

/// Multi-image dynamic linker implementing `dyld` dependency loading,
/// two-level namespace symbol resolution, TLV setup, and initializers.
pub struct DynamicLinker {
    resolver: SymbolResolver,
}

impl Default for DynamicLinker {
    fn default() -> Self {
        Self::new()
    }
}

impl DynamicLinker {
    #[must_use]
    pub fn new() -> Self {
        static INIT_BLOCKS: std::sync::OnceLock<()> = std::sync::OnceLock::new();
        INIT_BLOCKS.get_or_init(|| {
            extern "C" fn retain_void(p: *mut std::ffi::c_void) -> *mut std::ffi::c_void {
                unloved_objc::objc_retain(p.cast()).cast()
            }
            extern "C" fn release_void(p: *mut std::ffi::c_void) {
                unloved_objc::objc_release(p.cast());
            }
            unloved_darwin::dispatch::set_objc_rc_hooks(retain_void, release_void);
            unloved_objc::register_block_runtime(
                (&raw const unloved_darwin::dispatch::NS_CONCRETE_GLOBAL_BLOCK) as usize,
                (&raw const unloved_darwin::dispatch::NS_CONCRETE_STACK_BLOCK) as usize,
                (&raw const unloved_darwin::dispatch::NS_CONCRETE_MALLOC_BLOCK) as usize,
                unloved_darwin::dispatch::darwin_block_copy,
                unloved_darwin::dispatch::darwin_block_release,
            );
        });
        Self {
            resolver: SymbolResolver::new(),
        }
    }

    #[must_use]
    pub fn resolver_mut(&mut self) -> &mut SymbolResolver {
        &mut self.resolver
    }

    /// Loads `exec_path` and all required guest dylibs, binds symbols, sets up TLVs,
    /// finalizes segment protections, and collects bottom-up initializers.
    pub fn load_and_link(
        &self,
        exec_path: &Path,
        exec_image: MachOImage,
        exec_bytes: Vec<u8>,
    ) -> Result<LinkedProgram, LinkerError> {
        let executable_dir = exec_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();

        clear_guest_dyld_images();
        let arena = GuestArena::reserve(512 * 1024 * 1024)?;
        let mut units: Vec<LoadedUnit> = Vec::new();
        let mut by_path: HashMap<PathBuf, usize> = HashMap::new();
        let mut post_order: Vec<usize> = Vec::new();

        let main_idx = self.load_unit_recursive(
            exec_path,
            exec_image,
            exec_bytes,
            &executable_dir,
            &[],
            &arena,
            &mut units,
            &mut by_path,
            &mut post_order,
        )?;

        let mut total_summary = LinkSummary::default();

        // Bind and initialize in dependency post-order.
        for &idx in &post_order {
            let (image, bytes, mut mapped, dep_indices) = {
                let unit = &mut units[idx];
                // Temporarily swap out `mapped` isn't needed if we split borrow cleanly:
                (
                    unit.image.clone(),
                    std::mem::take(&mut unit.bytes),
                    // We'll mutate unit.mapped via index helper below.
                    (),
                    unit.dep_indices.clone(),
                )
            };
            let _ = &mut mapped;

            // Borrow `units` split via raw pointer? No, safe Rust:
            // Collect a lookup snapshot of exports for all units first!
            let lookup_table: Vec<UnitExportEntry> = units
                .iter()
                .map(|u| {
                    (
                        u.mapped.base_addr(),
                        u.exports
                            .iter()
                            .map(|(k, v)| (k.clone(), v.clone()))
                            .collect(),
                        u.dep_indices.clone(),
                        u.image
                            .dependencies
                            .iter()
                            .enumerate()
                            .filter(|(_, d)| d.kind == DependencyKind::Reexport)
                            .filter_map(|(di, _)| u.dep_indices.get(di).copied().flatten())
                            .collect(),
                    )
                })
                .collect();

            let unit_path = units[idx].path.clone();
            let target_mapped = &mut units[idx].mapped;

            let mut unit_summary = LinkSummary::default();
            let ctx = GuestExportLookup {
                tables: &lookup_table,
                dep_indices: &dep_indices,
                self_index: idx,
            };

            if let Some(fixups) = image.dyld_chained_fixups {
                apply_chained_fixups_with_guest(
                    &image,
                    &bytes,
                    fixups.dataoff,
                    fixups.datasize,
                    target_mapped,
                    &self.resolver,
                    Some(&ctx),
                    &mut unit_summary,
                )?;
            }
            if let Some(dyld_info) = image.dyld_info {
                apply_dyld_info_opcodes_with_guest(
                    &image,
                    &bytes,
                    &dyld_info,
                    target_mapped,
                    &self.resolver,
                    Some(&ctx),
                    &mut unit_summary,
                )?;
            }

            setup_tlv_for_unit(&image, &bytes, target_mapped)?;
            realize_objc_for_unit(&image, target_mapped, Some(unit_path.as_str()));
            total_summary.rebased_pointers += unit_summary.rebased_pointers;
            total_summary.bound_symbols += unit_summary.bound_symbols;
            total_summary
                .resolved_names
                .extend(unit_summary.resolved_names);

            units[idx].bytes = bytes;
        }

        let mut initializers = Vec::new();
        let mut executable_ranges = Vec::new();
        for &idx in &post_order {
            let unit = &units[idx];
            collect_initializers(&unit.image, &unit.mapped, &mut initializers)?;
            unit.mapped.finalize_protections()?;
            executable_ranges.extend_from_slice(unit.mapped.executable_ranges());
            let start_addr = unit.mapped.base_addr();
            let end_addr = start_addr
                .checked_add(unit.mapped.mapped_len())
                .ok_or_else(|| LinkerError::MalformedMetadata("mapped range overflow".into()))?;
            let header_addr = unit
                .image
                .segments
                .iter()
                .find(|s| s.name == "__TEXT")
                .and_then(|s| unit.mapped.resolve_guest_va(s.vmaddr))
                .map(|p| p as usize)
                .unwrap_or(start_addr);
            register_guest_dyld_image(
                header_addr,
                unit.mapped.slide() as isize,
                start_addr,
                end_addr,
                &unit.path,
                idx == main_idx,
            );
            {
                let p = Path::new(&unit.path);
                let canonical = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
                let handle = (canonical.to_string_lossy().len() | 0x0000_d200_0000_0000)
                    .wrapping_add(idx << 16);
                guest_dl_handle_registry()
                    .lock()
                    .unwrap()
                    .insert(canonical, handle);
            }
            // Publish this image's exports to `dlsym(RTLD_DEFAULT, ...)` so guest
            // plugins can resolve AOT symbols (e.g. kDartVmSnapshotData).
            for (name, target) in &unit.exports {
                if let ExportTarget::Address {
                    offset,
                    is_absolute,
                } = target
                {
                    let addr = if *is_absolute {
                        *offset as usize
                    } else {
                        start_addr.wrapping_add(*offset as usize)
                    };
                    unloved_darwin::dyld::register_guest_global_symbol(name, addr);
                }
            }
        }

        // LevelDB's PosixLogger::Logv formats thread ids through C++
        // stream/locale facets not yet emulated in `libcxx.rs`. Disable that
        // diagnostic logging entry point so LevelDB opens cleanly. Resolve the
        // function by symbol name (version-independent) and bounds-check the
        // patch site before writing.
        for unit in &units {
            if !unit.path.contains("Kit.framework") {
                continue;
            }
            for sym in &unit.image.symbols {
                if sym.is_undefined
                    || !(sym.name.contains("PosixLogger") && sym.name.contains("Logv"))
                {
                    continue;
                }
                let Some(patch_ptr) = unit.mapped.resolve_guest_va(sym.n_value) else {
                    continue;
                };
                let addr = patch_ptr as usize;
                let base = unit.mapped.base_addr();
                let mapped_len = unit.mapped.mapped_len();
                if addr < base || addr.saturating_add(1) > base.saturating_add(mapped_len) {
                    continue;
                }
                let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) as usize };
                let page_size = if page_size == 0 { 4096 } else { page_size };
                let page = addr & !(page_size - 1);
                if page.saturating_add(page_size) > base.saturating_add(mapped_len) {
                    continue;
                }
                unsafe {
                    libc::mprotect(
                        page as *mut libc::c_void,
                        page_size,
                        libc::PROT_READ | libc::PROT_WRITE | libc::PROT_EXEC,
                    );
                    *(addr as *mut u8) = 0xC3; // ret
                    libc::mprotect(
                        page as *mut libc::c_void,
                        page_size,
                        libc::PROT_READ | libc::PROT_EXEC,
                    );
                }
                tracing::info!("Patched PosixLogger::Logv at {:#x}", addr);
            }
        }

        install_guest_dl_hooks();

        let images = units.into_iter().map(|u| u.mapped).collect();
        Ok(LinkedProgram {
            arena,
            images,
            main_index: main_idx,
            initializers,
            executable_ranges,
            summary: total_summary,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn load_unit_recursive(
        &self,
        unit_path: &Path,
        image: MachOImage,
        bytes: Vec<u8>,
        executable_dir: &Path,
        parent_rpaths: &[PathBuf],
        arena: &Arc<GuestArena>,
        units: &mut Vec<LoadedUnit>,
        by_path: &mut HashMap<PathBuf, usize>,
        post_order: &mut Vec<usize>,
    ) -> Result<usize, LinkerError> {
        let canonical = unit_path
            .canonicalize()
            .unwrap_or_else(|_| unit_path.to_path_buf());
        if let Some(&existing) = by_path.get(&canonical) {
            return Ok(existing);
        }

        let loader_dir = unit_path.parent().unwrap_or(executable_dir);
        let mut current_rpaths: Vec<PathBuf> = image
            .rpaths
            .iter()
            .map(|r| expand_dyld_variables(r, executable_dir, loader_dir))
            .collect();
        current_rpaths.extend_from_slice(parent_rpaths);

        let mapped = MappedImage::load_in_arena(&image, &bytes, Arc::clone(arena))?;
        let exports = extract_exports(&image, &bytes, mapped.slide())?;
        let dep_count = image.dependencies.len();

        let idx = units.len();
        by_path.insert(canonical, idx);
        units.push(LoadedUnit {
            path: unit_path.to_string_lossy().into_owned(),
            image: image.clone(),
            bytes,
            mapped,
            exports,
            dep_indices: vec![None; dep_count],
        });

        for (dep_idx, dep) in image.dependencies.iter().enumerate() {
            if is_hle_system_library(&dep.path) || is_hle_framework(&dep.path) {
                if (dep.path.contains("libc++") || dep.path.contains("libswift"))
                    && std::env::var_os("UNLOVED_DYLD_ROOT").is_some()
                {
                    if let Some(resolved_path) =
                        resolve_dylib_path(&dep.path, executable_dir, loader_dir, &current_rpaths)
                    {
                        info!("Loading sysroot libc++ dylib: {}", resolved_path.display());
                        let (dep_img, dep_bytes) = read_x86_64_macho_file(&resolved_path)?;
                        let child_idx = self.load_unit_recursive(
                            &resolved_path,
                            dep_img,
                            dep_bytes,
                            executable_dir,
                            &current_rpaths,
                            arena,
                            units,
                            by_path,
                            post_order,
                        )?;
                        units[idx].dep_indices[dep_idx] = Some(child_idx);
                    }
                }
                continue;
            }
            if let Some(resolved_path) =
                resolve_dylib_path(&dep.path, executable_dir, loader_dir, &current_rpaths)
            {
                info!("Loading guest dylib: {}", resolved_path.display());
                let (dep_img, dep_bytes) = read_x86_64_macho_file(&resolved_path)?;
                let child_idx = self.load_unit_recursive(
                    &resolved_path,
                    dep_img,
                    dep_bytes,
                    executable_dir,
                    &current_rpaths,
                    arena,
                    units,
                    by_path,
                    post_order,
                )?;
                units[idx].dep_indices[dep_idx] = Some(child_idx);
            } else if dep.kind == DependencyKind::Weak {
                debug!("Weak guest dylib {} not found; skipping", dep.path);
            } else {
                warn!(
                    "Guest dependency {} not found on disk (requires HLE or framework support)",
                    dep.path
                );
            }
        }

        post_order.push(idx);
        Ok(idx)
    }
}

type UnitExportEntry = (
    usize,
    Vec<(String, ExportTarget)>,
    Vec<Option<usize>>,
    Vec<usize>,
);

struct GuestExportLookup<'a> {
    tables: &'a [UnitExportEntry],
    dep_indices: &'a [Option<usize>],
    self_index: usize,
}

impl<'a> GuestExportLookup<'a> {
    fn resolve(&self, lib_ordinal: i32, symbol: &str) -> Option<usize> {
        let target_unit = if lib_ordinal <= 0 {
            self.self_index
        } else {
            let dep_slot = (lib_ordinal - 1) as usize;
            (*self.dep_indices.get(dep_slot)?)?
        };
        if let Some(addr) = self.resolve_in_unit(target_unit, symbol, 0) {
            return Some(addr);
        }
        // Flat lookup (`lib_ordinal <= 0`, e.g. `-2`) or stripped self-reexports:
        // search all other loaded guest images before falling through to HLE.
        if lib_ordinal <= 0 {
            for idx in 0..self.tables.len() {
                if idx == target_unit {
                    continue;
                }
                if let Some(addr) = self.resolve_in_unit(idx, symbol, 0) {
                    return Some(addr);
                }
            }
        }
        None
    }

    fn resolve_in_unit(&self, unit_idx: usize, symbol: &str, depth: usize) -> Option<usize> {
        if depth > 16 {
            return None;
        }
        let (base_addr, exports, unit_deps, reexport_units) = self.tables.get(unit_idx)?;
        for (name, target) in exports {
            if name == symbol {
                return match target {
                    ExportTarget::Address {
                        offset,
                        is_absolute,
                    } => {
                        if *is_absolute {
                            Some(*offset as usize)
                        } else {
                            Some(base_addr.wrapping_add(*offset as usize))
                        }
                    }
                    ExportTarget::Reexport {
                        lib_ordinal,
                        import_name,
                    } => {
                        if *lib_ordinal > 0 {
                            if let Some(Some(next_unit)) =
                                unit_deps.get((*lib_ordinal - 1) as usize)
                            {
                                return self.resolve_in_unit(*next_unit, import_name, depth + 1);
                            }
                        }
                        None
                    }
                };
            }
        }
        for &reexp_unit in reexport_units {
            if let Some(addr) = self.resolve_in_unit(reexp_unit, symbol, depth + 1) {
                return Some(addr);
            }
        }
        None
    }
}

pub(crate) fn expand_dyld_variables(
    raw: &str,
    executable_dir: &Path,
    loader_dir: &Path,
) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("@executable_path/") {
        return executable_dir.join(rest);
    }
    if raw == "@executable_path" {
        return executable_dir.to_path_buf();
    }
    if let Some(rest) = raw.strip_prefix("@loader_path/") {
        return loader_dir.join(rest);
    }
    if raw == "@loader_path" {
        return loader_dir.to_path_buf();
    }
    PathBuf::from(raw)
}

fn is_macho_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let Ok(mut f) = std::fs::File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 4];
    use std::io::Read;
    if f.read_exact(&mut magic).is_err() {
        return false;
    }
    matches!(
        u32::from_le_bytes(magic),
        0xfeed_facf | 0xfeed_face | 0xcafe_babe | 0xbeba_feca | 0xcffa_edfe | 0xcefa_edfe
    )
}

fn resolve_candidate_file(candidate: &Path) -> Option<PathBuf> {
    if is_macho_file(candidate) {
        return Some(candidate.to_path_buf());
    }
    // Support frameworks without symlinks (e.g., extracted DMGs): Foo.framework/Foo -> Foo.framework/Versions/A/Foo
    if let (Some(file_name), Some(parent)) = (candidate.file_name(), candidate.parent()) {
        let versions_a = parent.join("Versions").join("A").join(file_name);
        if is_macho_file(&versions_a) {
            return Some(versions_a);
        }
        let versions_cur = parent.join("Versions").join("Current").join(file_name);
        if is_macho_file(&versions_cur) {
            return Some(versions_cur);
        }
    }
    None
}

pub(crate) fn resolve_dylib_path(
    dep_path: &str,
    executable_dir: &Path,
    loader_dir: &Path,
    rpaths: &[PathBuf],
) -> Option<PathBuf> {
    if let Some(rest) = dep_path.strip_prefix("@rpath/") {
        for rpath in rpaths {
            if let Some(found) = resolve_candidate_file(&rpath.join(rest)) {
                return Some(found);
            }
        }
        // Also check common `.app/Contents/Frameworks` relative to `executable_dir`
        if let Some(found) =
            resolve_candidate_file(&executable_dir.join("../Frameworks").join(rest))
        {
            return Some(found);
        }
        if let Some(root) = std::env::var_os("UNLOVED_DYLD_ROOT") {
            let root = PathBuf::from(root);
            for sub in ["usr/lib/swift", "usr/lib", "System/Library/Frameworks"] {
                if let Some(found) = resolve_candidate_file(&root.join(sub).join(rest)) {
                    return Some(found);
                }
            }
        }
        return None;
    }

    let expanded = expand_dyld_variables(dep_path, executable_dir, loader_dir);
    if let Some(found) = resolve_candidate_file(&expanded) {
        return Some(found);
    }
    if let Some(root) = std::env::var_os("UNLOVED_DYLD_ROOT") {
        let rel = dep_path.strip_prefix('/').unwrap_or(dep_path);
        if let Some(found) = resolve_candidate_file(&PathBuf::from(root).join(rel)) {
            return Some(found);
        }
    }
    None
}

pub(crate) fn read_x86_64_macho_file(path: &Path) -> Result<(MachOImage, Vec<u8>), LinkerError> {
    let bytes = std::fs::read(path).map_err(|source| LinkerError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let parsed = parse_bytes(&bytes).map_err(|source| LinkerError::MachO {
        path: path.to_path_buf(),
        source,
    })?;
    match parsed {
        MachFile::Single(img) => {
            if img.header.architecture != Architecture::X86_64 {
                return Err(LinkerError::NoX86_64Slice(path.to_path_buf()));
            }
            Ok((*img, bytes))
        }
        MachFile::Fat(fat) => {
            let slice = fat
                .slices
                .into_iter()
                .find(|s| s.architecture == Architecture::X86_64 && s.image.is_some())
                .ok_or_else(|| LinkerError::NoX86_64Slice(path.to_path_buf()))?;
            let start = slice.offset as usize;
            let end = start
                .checked_add(slice.size as usize)
                .ok_or_else(|| LinkerError::NoX86_64Slice(path.to_path_buf()))?;
            let sub = bytes
                .get(start..end)
                .ok_or_else(|| LinkerError::NoX86_64Slice(path.to_path_buf()))?
                .to_vec();
            Ok((slice.image.unwrap(), sub))
        }
    }
}

pub(crate) fn extract_exports(
    image: &MachOImage,
    bytes: &[u8],
    slide: i64,
) -> Result<HashMap<String, ExportTarget>, LinkerError> {
    if let Some(span) = image.dyld_exports_trie {
        let start = span.dataoff as usize;
        let end = start.saturating_add(span.datasize as usize);
        if let Some(slice) = bytes.get(start..end) {
            return parse_export_trie(slice);
        }
    }
    if let Some(info) = image.dyld_info {
        if info.export_size > 0 {
            let start = info.export_off as usize;
            let end = start.saturating_add(info.export_size as usize);
            if let Some(slice) = bytes.get(start..end) {
                return parse_export_trie(slice);
            }
        }
    }

    // Fallback to defined external symbols in LC_SYMTAB.
    let mut map = HashMap::new();
    let base = image
        .segments
        .iter()
        .find(|s| s.name != "__PAGEZERO" && s.vmsize > 0)
        .map(|s| s.vmaddr)
        .unwrap_or(0);
    let _ = slide;
    for sym in &image.symbols {
        if sym.is_external && !sym.is_undefined && !sym.is_debug && sym.n_value >= base {
            map.insert(
                sym.name.clone(),
                ExportTarget::Address {
                    offset: sym.n_value - base,
                    is_absolute: false,
                },
            );
        }
    }
    Ok(map)
}

fn setup_tlv_for_unit(
    image: &MachOImage,
    bytes: &[u8],
    mapped: &mut MappedImage,
) -> Result<(), LinkerError> {
    let mut thread_vars_sect = None;
    let mut thread_data_sect = None;
    let mut thread_bss_size = 0usize;

    for seg in &image.segments {
        for sec in &seg.sections {
            match sec.sectname.as_str() {
                "__thread_vars" => thread_vars_sect = Some(sec),
                "__thread_data" => thread_data_sect = Some(sec),
                "__thread_bss" => {
                    thread_bss_size = thread_bss_size.saturating_add(sec.size as usize)
                }
                _ => {}
            }
        }
    }

    let Some(tv_sec) = thread_vars_sect else {
        return Ok(());
    };

    let init_data = if let Some(td) = thread_data_sect {
        let start = td.offset as usize;
        let end = start.saturating_add(td.size as usize);
        bytes.get(start..end).unwrap_or(&[]).to_vec()
    } else {
        Vec::new()
    };
    let total_size = init_data.len().saturating_add(thread_bss_size);
    let tlv_key = register_tlv_template(init_data, total_size);
    let thunk_addr = darwin_tlv_get_addr as *const () as u64;

    // Each TLVDescriptor is 24 bytes: [thunk: u64, key: u64, offset: u64].
    let desc_count = (tv_sec.size as usize) / 24;
    for i in 0..desc_count {
        let desc_va = tv_sec
            .addr
            .checked_add((i as u64).saturating_mul(24))
            .ok_or_else(|| LinkerError::MalformedMetadata("TLV descriptor overflow".into()))?;
        mapped.write_u64_at_guest_va(desc_va, thunk_addr)?;
        let desc_va2 = desc_va
            .checked_add(8)
            .ok_or_else(|| LinkerError::MalformedMetadata("TLV descriptor overflow".into()))?;
        mapped.write_u64_at_guest_va(desc_va2, tlv_key as u64)?;
    }
    debug!("Initialized {desc_count} Mach-O TLV descriptors (key={tlv_key})");
    Ok(())
}

fn realize_objc_for_unit(image: &MachOImage, mapped: &MappedImage, image_path: Option<&str>) {
    ensure_foundation_initialized();
    ensure_appkit_initialized();
    let mut objc_sections = Vec::new();
    for seg in &image.segments {
        for sec in &seg.sections {
            if matches!(
                sec.sectname.as_str(),
                "__objc_selrefs" | "__objc_classlist" | "__objc_catlist"
            ) {
                if let Some(ptr) = mapped.resolve_guest_va(sec.addr) {
                    objc_sections.push((sec.sectname.as_str(), ptr as usize, sec.size as usize));
                }
            }
        }
    }
    if !objc_sections.is_empty() {
        // SAFETY: Section addresses come from validated mapped segments before `finalize_protections`.
        unsafe { realize_guest_objc_sections_with_path(&objc_sections, image_path) };
    }
}

fn collect_initializers(
    image: &MachOImage,
    mapped: &MappedImage,
    out: &mut Vec<usize>,
) -> Result<(), LinkerError> {
    for seg in &image.segments {
        for sec in &seg.sections {
            if sec.sectname == "__mod_init_func" {
                let count = (sec.size as usize) / 8;
                for i in 0..count {
                    let va = sec
                        .addr
                        .checked_add((i as u64).saturating_mul(8))
                        .ok_or_else(|| {
                            LinkerError::MalformedMetadata("section va overflow".into())
                        })?;
                    let fn_ptr = mapped.read_u64_at_guest_va(va)? as usize;
                    if fn_ptr != 0 {
                        out.push(fn_ptr);
                    }
                }
            } else if sec.sectname == "__init_offsets" {
                let count = (sec.size as usize) / 4;
                for i in 0..count {
                    let va = sec
                        .addr
                        .checked_add((i as u64).saturating_mul(4))
                        .ok_or_else(|| {
                            LinkerError::MalformedMetadata("section va overflow".into())
                        })?;
                    let raw = mapped.read_u64_at_guest_va(va)?;
                    let offset = (raw & 0xffff_ffff) as usize;
                    if offset != 0 {
                        out.push(mapped.base_addr().wrapping_add(offset));
                    }
                }
            }
        }
    }
    Ok(())
}

/// Applies all rebases, symbol bindings, and fixups to a single mapped image.
pub fn link_image(
    image: &MachOImage,
    bytes: &[u8],
    mapped: &mut MappedImage,
    resolver: &SymbolResolver,
) -> Result<LinkSummary, LinkerError> {
    let mut summary = LinkSummary::default();

    if let Some(fixups) = image.dyld_chained_fixups {
        apply_chained_fixups_with_guest(
            image,
            bytes,
            fixups.dataoff,
            fixups.datasize,
            mapped,
            resolver,
            None,
            &mut summary,
        )?;
    }

    if let Some(dyld_info) = image.dyld_info {
        apply_dyld_info_opcodes_with_guest(
            image,
            bytes,
            &dyld_info,
            mapped,
            resolver,
            None,
            &mut summary,
        )?;
    }

    setup_tlv_for_unit(image, bytes, mapped)?;

    Ok(summary)
}

// ---- LC_DYLD_CHAINED_FIXUPS ----

const DYLD_CHAINED_IMPORT: u32 = 1;
const DYLD_CHAINED_IMPORT_ADDEND: u32 = 2;
const DYLD_CHAINED_IMPORT_ADDEND64: u32 = 3;

const DYLD_CHAINED_PTR_64: u16 = 2;
const DYLD_CHAINED_PTR_64_OFFSET: u16 = 6;
const DYLD_CHAINED_PTR_START_NONE: u16 = 0xffff;
const DYLD_CHAINED_PTR_START_MULTI: u16 = 0x8000;

#[derive(Debug, Clone)]
struct ChainedImport {
    lib_ordinal: i32,
    weak: bool,
    name: String,
    addend: i64,
}

fn read_u16_le(buf: &[u8], off: usize) -> Option<u16> {
    let b = buf.get(off..off.checked_add(2)?)?;
    Some(u16::from_le_bytes([b[0], b[1]]))
}

fn read_u32_le(buf: &[u8], off: usize) -> Option<u32> {
    let b = buf.get(off..off.checked_add(4)?)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn read_u64_le(buf: &[u8], off: usize) -> Option<u64> {
    let b = buf.get(off..off.checked_add(8)?)?;
    Some(u64::from_le_bytes([
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
    ]))
}

fn read_cstr(buf: &[u8], off: usize) -> Option<String> {
    let rest = buf.get(off..)?;
    let nul = rest.iter().position(|&b| b == 0)?;
    Some(String::from_utf8_lossy(&rest[..nul]).into_owned())
}

#[allow(clippy::too_many_arguments)]
fn apply_chained_fixups_with_guest(
    image: &MachOImage,
    bytes: &[u8],
    dataoff: u32,
    datasize: u32,
    mapped: &mut MappedImage,
    resolver: &SymbolResolver,
    guest_exports: Option<&GuestExportLookup<'_>>,
    summary: &mut LinkSummary,
) -> Result<(), LinkerError> {
    let start = dataoff as usize;
    let end = start
        .checked_add(datasize as usize)
        .ok_or_else(|| LinkerError::MalformedMetadata("chained fixups span overflows".into()))?;
    let fixups = bytes
        .get(start..end)
        .ok_or_else(|| LinkerError::MalformedMetadata("chained fixups out of bounds".into()))?;

    if fixups.len() < 28 {
        return Err(LinkerError::MalformedMetadata(
            "chained fixups header smaller than 28 bytes".into(),
        ));
    }

    let version = read_u32_le(fixups, 0).unwrap();
    if version != 0 {
        return Err(LinkerError::UnsupportedFormat(format!(
            "chained fixups version {version}"
        )));
    }
    let starts_offset = read_u32_le(fixups, 4).unwrap() as usize;
    let imports_offset = read_u32_le(fixups, 8).unwrap() as usize;
    let symbols_offset = read_u32_le(fixups, 12).unwrap() as usize;
    let imports_count = read_u32_le(fixups, 16).unwrap() as usize;
    let imports_format = read_u32_le(fixups, 20).unwrap();
    let symbols_format = read_u32_le(fixups, 24).unwrap();

    if symbols_format != 0 {
        return Err(LinkerError::UnsupportedFormat(format!(
            "compressed chained fixups symbols_format={symbols_format}"
        )));
    }
    let symbols_pool = fixups.get(symbols_offset..).ok_or_else(|| {
        LinkerError::MalformedMetadata("chained fixups symbols_offset out of bounds".into())
    })?;

    let imports = parse_chained_imports(
        fixups,
        imports_offset,
        imports_count,
        imports_format,
        symbols_pool,
    )?;

    let starts = fixups.get(starts_offset..).ok_or_else(|| {
        LinkerError::MalformedMetadata("chained fixups starts_offset out of bounds".into())
    })?;
    let seg_count = read_u32_le(starts, 0)
        .ok_or_else(|| LinkerError::MalformedMetadata("missing chained starts seg_count".into()))?
        as usize;

    for seg_idx in 0..seg_count {
        let seg_off_entry_off = 4usize
            .checked_add(seg_idx.checked_mul(4).ok_or_else(|| {
                LinkerError::MalformedMetadata("chained seg index overflow".into())
            })?)
            .ok_or_else(|| LinkerError::MalformedMetadata("chained seg offset overflow".into()))?;
        let seg_off_entry = read_u32_le(starts, seg_off_entry_off)
            .ok_or_else(|| LinkerError::MalformedMetadata("seg_info_offset out of bounds".into()))?
            as usize;
        if seg_off_entry == 0 {
            continue;
        }
        let seg_info = starts.get(seg_off_entry..).ok_or_else(|| {
            LinkerError::MalformedMetadata("chained segment info out of bounds".into())
        })?;
        if seg_info.len() < 22 {
            return Err(LinkerError::MalformedMetadata(
                "chained segment info truncated".into(),
            ));
        }

        let page_size = read_u16_le(seg_info, 4).unwrap() as usize;
        let pointer_format = read_u16_le(seg_info, 6).unwrap();
        let segment_offset = read_u64_le(seg_info, 8).unwrap() as usize;
        let page_count = read_u16_le(seg_info, 20).unwrap() as usize;

        if pointer_format != DYLD_CHAINED_PTR_64 && pointer_format != DYLD_CHAINED_PTR_64_OFFSET {
            return Err(LinkerError::UnsupportedFormat(format!(
                "chained pointer_format={pointer_format}"
            )));
        }

        for page_idx in 0..page_count {
            let page_start_off = 22usize
                .checked_add(page_idx.checked_mul(2).ok_or_else(|| {
                    LinkerError::MalformedMetadata("chained page index overflow".into())
                })?)
                .ok_or_else(|| {
                    LinkerError::MalformedMetadata("chained page offset overflow".into())
                })?;
            let page_start_val = read_u16_le(seg_info, page_start_off).ok_or_else(|| {
                LinkerError::MalformedMetadata("chained page_start out of bounds".into())
            })?;
            if page_start_val == DYLD_CHAINED_PTR_START_NONE {
                continue;
            }
            if (page_start_val & DYLD_CHAINED_PTR_START_MULTI) != 0 {
                return Err(LinkerError::UnsupportedFormat(
                    "DYLD_CHAINED_PTR_START_MULTI is not yet supported".into(),
                ));
            }

            let mut cur_off = segment_offset
                .checked_add(page_idx.checked_mul(page_size).ok_or_else(|| {
                    LinkerError::MalformedMetadata("chained page offset overflow".into())
                })?)
                .and_then(|v| v.checked_add(page_start_val as usize))
                .ok_or_else(|| {
                    LinkerError::MalformedMetadata("chained cursor offset overflow".into())
                })?;
            loop {
                let raw = mapped.read_u64_at_image_offset(cur_off)?;
                let is_bind = ((raw >> 63) & 1) != 0;
                let next_strides = ((raw >> 51) & 0xfff) as usize;

                if is_bind {
                    let ordinal = (raw & 0xff_ffff) as usize;
                    let inline_addend = ((raw >> 24) & 0xff) as i64;
                    let imp = imports.get(ordinal).ok_or_else(|| {
                        LinkerError::MalformedMetadata(format!(
                            "chained bind ordinal {ordinal} out of bounds"
                        ))
                    })?;
                    let lib_name = dependency_name(image, imp.lib_ordinal);
                    let resolved = resolve_import_address(
                        lib_name,
                        imp.lib_ordinal,
                        &imp.name,
                        imp.weak,
                        resolver,
                        guest_exports,
                    )?;
                    let target_val =
                        (resolved as i128 + imp.addend as i128 + inline_addend as i128) as u64;
                    mapped.write_u64_at_image_offset(cur_off, target_val)?;
                    if std::env::var_os("UNLOVED_TRACE_ONE").is_some()
                        && (0x4c840..0x4c850).contains(&cur_off)
                    {
                        eprintln!(
                            "[BIND_ONE] 0x{:x} {} ({}) -> 0x{:x}",
                            cur_off, imp.name, lib_name, target_val
                        );
                    }
                    summary.bound_symbols += 1;
                    summary.resolved_names.push(imp.name.clone());
                    debug!(
                        "Chained bind {} ({}) -> 0x{:x}",
                        imp.name, lib_name, target_val
                    );
                } else {
                    let target = raw & 0x000f_ffff_ffff;
                    let high8 = (raw >> 36) & 0xff;
                    let unslid = (high8 << 56) | target;
                    let final_val = if pointer_format == DYLD_CHAINED_PTR_64_OFFSET {
                        (mapped.base_addr() as u64).wrapping_add(unslid)
                    } else {
                        (unslid as i64).wrapping_add(mapped.slide()) as u64
                    };
                    mapped.write_u64_at_image_offset(cur_off, final_val)?;
                    summary.rebased_pointers += 1;
                }

                if next_strides == 0 {
                    break;
                }
                cur_off = cur_off.checked_add(next_strides * 4).ok_or_else(|| {
                    LinkerError::MalformedMetadata("chain stride overflows".into())
                })?;
            }
        }
    }

    Ok(())
}

fn parse_chained_imports(
    fixups: &[u8],
    imports_offset: usize,
    imports_count: usize,
    imports_format: u32,
    symbols_pool: &[u8],
) -> Result<Vec<ChainedImport>, LinkerError> {
    let mut out = Vec::with_capacity(imports_count);
    for idx in 0..imports_count {
        match imports_format {
            DYLD_CHAINED_IMPORT => {
                let off = imports_offset
                    .checked_add(idx.checked_mul(4).ok_or_else(|| {
                        LinkerError::MalformedMetadata("chained import index overflow".into())
                    })?)
                    .ok_or_else(|| {
                        LinkerError::MalformedMetadata("chained import offset overflow".into())
                    })?;
                let raw = read_u32_le(fixups, off).ok_or_else(|| {
                    LinkerError::MalformedMetadata("chained import out of bounds".into())
                })?;
                let lib_ordinal = (raw & 0xff) as i8 as i32;
                let weak = ((raw >> 8) & 1) != 0;
                let name_off = (raw >> 9) as usize;
                let name = read_cstr(symbols_pool, name_off).ok_or_else(|| {
                    LinkerError::MalformedMetadata(
                        "chained import symbol name out of bounds".into(),
                    )
                })?;
                out.push(ChainedImport {
                    lib_ordinal,
                    weak,
                    name,
                    addend: 0,
                });
            }
            DYLD_CHAINED_IMPORT_ADDEND => {
                let off = imports_offset
                    .checked_add(idx.checked_mul(8).ok_or_else(|| {
                        LinkerError::MalformedMetadata("chained import index overflow".into())
                    })?)
                    .ok_or_else(|| {
                        LinkerError::MalformedMetadata("chained import offset overflow".into())
                    })?;
                let raw = read_u32_le(fixups, off).ok_or_else(|| {
                    LinkerError::MalformedMetadata("chained import addend out of bounds".into())
                })?;
                let addend = read_u32_le(fixups, off + 4).unwrap() as i32 as i64;
                let lib_ordinal = (raw & 0xff) as i8 as i32;
                let weak = ((raw >> 8) & 1) != 0;
                let name_off = (raw >> 9) as usize;
                let name = read_cstr(symbols_pool, name_off).ok_or_else(|| {
                    LinkerError::MalformedMetadata(
                        "chained import symbol name out of bounds".into(),
                    )
                })?;
                out.push(ChainedImport {
                    lib_ordinal,
                    weak,
                    name,
                    addend,
                });
            }
            DYLD_CHAINED_IMPORT_ADDEND64 => {
                let off = imports_offset
                    .checked_add(idx.checked_mul(16).ok_or_else(|| {
                        LinkerError::MalformedMetadata("chained import index overflow".into())
                    })?)
                    .ok_or_else(|| {
                        LinkerError::MalformedMetadata("chained import offset overflow".into())
                    })?;
                let raw = read_u64_le(fixups, off).ok_or_else(|| {
                    LinkerError::MalformedMetadata("chained import addend64 out of bounds".into())
                })?;
                let addend_off = off.checked_add(8).ok_or_else(|| {
                    LinkerError::MalformedMetadata("chained import addend offset overflow".into())
                })?;
                let addend = read_u64_le(fixups, addend_off).unwrap() as i64;
                let lib_ordinal = (raw & 0xffff) as i16 as i32;
                let weak = ((raw >> 16) & 1) != 0;
                let name_off = (raw >> 32) as usize;
                let name = read_cstr(symbols_pool, name_off).ok_or_else(|| {
                    LinkerError::MalformedMetadata(
                        "chained import symbol name out of bounds".into(),
                    )
                })?;
                out.push(ChainedImport {
                    lib_ordinal,
                    weak,
                    name,
                    addend,
                });
            }
            other => {
                return Err(LinkerError::UnsupportedFormat(format!(
                    "chained imports_format={other}"
                )));
            }
        }
    }
    Ok(out)
}

// ---- LC_DYLD_INFO / LC_DYLD_INFO_ONLY opcodes ----

#[allow(clippy::too_many_arguments)]
fn apply_dyld_info_opcodes_with_guest(
    image: &MachOImage,
    bytes: &[u8],
    info: &unloved_macho::DyldInfoSpan,
    mapped: &mut MappedImage,
    resolver: &SymbolResolver,
    guest_exports: Option<&GuestExportLookup<'_>>,
    summary: &mut LinkSummary,
) -> Result<(), LinkerError> {
    if info.rebase_size > 0 {
        let start = info.rebase_off as usize;
        let end = start
            .checked_add(info.rebase_size as usize)
            .ok_or_else(|| {
                LinkerError::MalformedMetadata("dyld rebase opcodes out of bounds".into())
            })?;
        let stream = bytes.get(start..end).ok_or_else(|| {
            LinkerError::MalformedMetadata("dyld rebase opcodes out of bounds".into())
        })?;
        run_rebase_opcodes(image, stream, mapped, summary)?;
    }

    for &(off, sz, is_lazy) in &[
        (info.bind_off, info.bind_size, false),
        (info.weak_bind_off, info.weak_bind_size, false),
        (info.lazy_bind_off, info.lazy_bind_size, true),
    ] {
        if sz > 0 {
            let start = off as usize;
            let end = start.checked_add(sz as usize).ok_or_else(|| {
                LinkerError::MalformedMetadata("dyld bind opcodes out of bounds".into())
            })?;
            let stream = bytes.get(start..end).ok_or_else(|| {
                LinkerError::MalformedMetadata("dyld bind opcodes out of bounds".into())
            })?;
            run_bind_opcodes(
                image,
                stream,
                is_lazy,
                mapped,
                resolver,
                guest_exports,
                summary,
            )?;
        }
    }

    Ok(())
}

fn run_rebase_opcodes(
    image: &MachOImage,
    stream: &[u8],
    mapped: &mut MappedImage,
    summary: &mut LinkSummary,
) -> Result<(), LinkerError> {
    let mut pos = 0usize;
    let mut seg_index = 0usize;
    let mut seg_offset = 0u64;
    let mut rebase_type = 0u8;

    while pos < stream.len() {
        let op_byte = stream[pos];
        pos += 1;
        let opcode = op_byte & 0xf0;
        let imm = u64::from(op_byte & 0x0f);

        match opcode {
            0x00 => break,                   // REBASE_OPCODE_DONE
            0x10 => rebase_type = imm as u8, // REBASE_OPCODE_SET_TYPE_IMM
            0x20 => {
                // REBASE_OPCODE_SET_SEGMENT_AND_OFFSET_ULEB
                seg_index = imm as usize;
                seg_offset = read_uleb128(stream, &mut pos)?;
            }
            0x30 => {
                // REBASE_OPCODE_ADD_ADDR_ULEB
                seg_offset = seg_offset.wrapping_add(read_uleb128(stream, &mut pos)?);
            }
            0x40 => {
                // REBASE_OPCODE_ADD_ADDR_IMM_SCALED
                seg_offset = seg_offset.wrapping_add(imm * 8);
            }
            0x50 => {
                // REBASE_OPCODE_DO_REBASE_IMM_TIMES
                for _ in 0..imm {
                    apply_rebase_at(image, seg_index, seg_offset, rebase_type, mapped, summary)?;
                    seg_offset = seg_offset.wrapping_add(8);
                }
            }
            0x60 => {
                // REBASE_OPCODE_DO_REBASE_ULEB_TIMES
                let count = read_uleb128(stream, &mut pos)?;
                for _ in 0..count {
                    apply_rebase_at(image, seg_index, seg_offset, rebase_type, mapped, summary)?;
                    seg_offset = seg_offset.wrapping_add(8);
                }
            }
            0x70 => {
                // REBASE_OPCODE_DO_REBASE_ADD_ADDR_ULEB
                apply_rebase_at(image, seg_index, seg_offset, rebase_type, mapped, summary)?;
                let skip = read_uleb128(stream, &mut pos)?;
                seg_offset = seg_offset.wrapping_add(8 + skip);
            }
            0x80 => {
                // REBASE_OPCODE_DO_REBASE_ULEB_TIMES_SKIPPING_ULEB
                let count = read_uleb128(stream, &mut pos)?;
                let skip = read_uleb128(stream, &mut pos)?;
                for _ in 0..count {
                    apply_rebase_at(image, seg_index, seg_offset, rebase_type, mapped, summary)?;
                    seg_offset = seg_offset.wrapping_add(8 + skip);
                }
            }
            other => {
                return Err(LinkerError::UnsupportedFormat(format!(
                    "unknown rebase opcode 0x{other:02x}"
                )));
            }
        }
    }
    Ok(())
}

fn apply_rebase_at(
    image: &MachOImage,
    seg_index: usize,
    seg_offset: u64,
    rebase_type: u8,
    mapped: &mut MappedImage,
    summary: &mut LinkSummary,
) -> Result<(), LinkerError> {
    if rebase_type != 1 {
        return Err(LinkerError::UnsupportedFormat(format!(
            "rebase type {rebase_type}"
        )));
    }
    let seg = image.segments.get(seg_index).ok_or_else(|| {
        LinkerError::MalformedMetadata(format!("rebase segment index {seg_index} out of bounds"))
    })?;
    let va = seg.vmaddr.wrapping_add(seg_offset);
    let cur = mapped.read_u64_at_guest_va(va)?;
    let slid = (cur as i64).wrapping_add(mapped.slide()) as u64;
    mapped.write_u64_at_guest_va(va, slid)?;
    summary.rebased_pointers += 1;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_bind_opcodes(
    image: &MachOImage,
    stream: &[u8],
    is_lazy: bool,
    mapped: &mut MappedImage,
    resolver: &SymbolResolver,
    guest_exports: Option<&GuestExportLookup<'_>>,
    summary: &mut LinkSummary,
) -> Result<(), LinkerError> {
    let mut pos = 0usize;
    let mut seg_index = 0usize;
    let mut seg_offset = 0u64;
    let mut lib_ordinal: i32 = 0;
    let mut symbol_name = String::new();
    let mut addend: i64 = 0;
    let mut weak = false;

    while pos < stream.len() {
        let op_byte = stream[pos];
        pos += 1;
        let opcode = op_byte & 0xf0;
        let imm = op_byte & 0x0f;

        match opcode {
            0x00 => {
                if !is_lazy {
                    break;
                }
            }
            0x10 => lib_ordinal = imm as i32,
            0x20 => lib_ordinal = read_uleb128(stream, &mut pos)? as i32,
            0x30 => {
                // BIND_OPCODE_SET_DYLIB_SPECIAL_IMM: 4-bit two's complement signed (-1 = 0xf, etc.)
                lib_ordinal = if imm == 0 {
                    0
                } else {
                    (imm as i8 | !0x0f) as i32
                };
            }
            0x40 => {
                weak = (imm & 0x1) != 0;
                let rest = stream.get(pos..).ok_or_else(|| {
                    LinkerError::MalformedMetadata("truncated bind symbol name".into())
                })?;
                let nul = rest.iter().position(|&b| b == 0).ok_or_else(|| {
                    LinkerError::MalformedMetadata("unterminated bind symbol name".into())
                })?;
                symbol_name = String::from_utf8_lossy(&rest[..nul]).into_owned();
                pos = pos
                    .checked_add(nul)
                    .and_then(|v| v.checked_add(1))
                    .ok_or_else(|| {
                        LinkerError::MalformedMetadata("bind symbol name offset overflow".into())
                    })?;
            }
            0x50 => {}
            0x60 => addend = read_sleb128(stream, &mut pos)?,
            0x70 => {
                seg_index = imm as usize;
                seg_offset = read_uleb128(stream, &mut pos)?;
            }
            0x80 => seg_offset = seg_offset.wrapping_add(read_uleb128(stream, &mut pos)?),
            0x90 => {
                apply_bind_at(
                    image,
                    seg_index,
                    seg_offset,
                    lib_ordinal,
                    &symbol_name,
                    weak,
                    is_lazy,
                    addend,
                    mapped,
                    resolver,
                    guest_exports,
                    summary,
                )?;
                seg_offset = seg_offset.wrapping_add(8);
            }
            0xa0 => {
                apply_bind_at(
                    image,
                    seg_index,
                    seg_offset,
                    lib_ordinal,
                    &symbol_name,
                    weak,
                    is_lazy,
                    addend,
                    mapped,
                    resolver,
                    guest_exports,
                    summary,
                )?;
                seg_offset = seg_offset.wrapping_add(8 + read_uleb128(stream, &mut pos)?);
            }
            0xb0 => {
                apply_bind_at(
                    image,
                    seg_index,
                    seg_offset,
                    lib_ordinal,
                    &symbol_name,
                    weak,
                    is_lazy,
                    addend,
                    mapped,
                    resolver,
                    guest_exports,
                    summary,
                )?;
                seg_offset = seg_offset.wrapping_add(8 + u64::from(imm) * 8);
            }
            0xc0 => {
                let count = read_uleb128(stream, &mut pos)?;
                let skip = read_uleb128(stream, &mut pos)?;
                for _ in 0..count {
                    apply_bind_at(
                        image,
                        seg_index,
                        seg_offset,
                        lib_ordinal,
                        &symbol_name,
                        weak,
                        is_lazy,
                        addend,
                        mapped,
                        resolver,
                        guest_exports,
                        summary,
                    )?;
                    seg_offset = seg_offset.wrapping_add(8 + skip);
                }
            }
            other => {
                return Err(LinkerError::UnsupportedFormat(format!(
                    "unknown bind opcode 0x{other:02x}"
                )));
            }
        }
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn apply_bind_at(
    image: &MachOImage,
    seg_index: usize,
    seg_offset: u64,
    lib_ordinal: i32,
    symbol_name: &str,
    weak: bool,
    is_lazy: bool,
    addend: i64,
    mapped: &mut MappedImage,
    resolver: &SymbolResolver,
    guest_exports: Option<&GuestExportLookup<'_>>,
    summary: &mut LinkSummary,
) -> Result<(), LinkerError> {
    let seg = image.segments.get(seg_index).ok_or_else(|| {
        LinkerError::MalformedMetadata(format!("bind segment index {seg_index} out of bounds"))
    })?;
    let va = seg.vmaddr.wrapping_add(seg_offset);
    let lib_name = dependency_name(image, lib_ordinal);
    let resolved = match resolve_import_address(
        lib_name,
        lib_ordinal,
        symbol_name,
        weak,
        resolver,
        guest_exports,
    ) {
        Ok(addr) => addr,
        Err(LinkerError::MissingSymbol { library, symbol }) if is_lazy => {
            let trap_addr = crate::lazy_trap::allocate_lazy_missing_stub(&library, &symbol);
            debug!("Lazy trap stub bound for {symbol} ({library}) -> 0x{trap_addr:x}");
            trap_addr
        }
        Err(err) => return Err(err),
    };
    let val = (resolved as i128 + addend as i128) as u64;
    mapped.write_u64_at_guest_va(va, val)?;
    summary.bound_symbols += 1;
    summary.resolved_names.push(symbol_name.to_string());
    debug!("Opcode bind {} ({}) -> 0x{:x}", symbol_name, lib_name, val);
    Ok(())
}

fn dependency_name(image: &MachOImage, lib_ordinal: i32) -> &str {
    if lib_ordinal <= 0 {
        return "self";
    }
    let idx = (lib_ordinal - 1) as usize;
    image
        .dependencies
        .get(idx)
        .map(|d| d.path.as_str())
        .unwrap_or("<unknown-dylib>")
}

fn resolve_import_address(
    library: &str,
    lib_ordinal: i32,
    symbol: &str,
    weak: bool,
    resolver: &SymbolResolver,
    guest_exports: Option<&GuestExportLookup<'_>>,
) -> Result<usize, LinkerError> {
    if let Some(guest) = guest_exports {
        if let Some(addr) = guest.resolve(lib_ordinal, symbol) {
            return Ok(addr);
        }
    }
    if let Some(addr) = resolver.resolve(library, symbol) {
        return Ok(addr);
    }
    if weak {
        debug!("Weak symbol {symbol} ({library}) not found; binding to 0");
        return Ok(0);
    }
    error!("Missing symbol: {symbol} (required by {library})");
    if std::env::var_os("UNLOVED_TRACE_MISSING").is_some() {
        return Ok(0);
    }
    Err(LinkerError::MissingSymbol {
        library: library.to_string(),
        symbol: symbol.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbol_resolver_binds_libsystem_mach_and_network() {
        let resolver = SymbolResolver::new();
        assert!(resolver
            .resolve("/usr/lib/libSystem.B.dylib", "_printf")
            .is_some());
        assert!(resolver
            .resolve("/usr/lib/libSystem.B.dylib", "_mach_absolute_time")
            .is_some());
        assert!(resolver
            .resolve("/usr/lib/libSystem.B.dylib", "_kqueue")
            .is_some());
        assert!(resolver
            .resolve("/usr/lib/libSystem.B.dylib", "_socket")
            .is_some());
        assert!(resolver
            .resolve(
                "/System/Library/Frameworks/AppKit.framework/AppKit",
                "_NSApplicationMain"
            )
            .is_some());
        assert!(resolver
            .resolve(
                "/System/Library/Frameworks/Metal.framework/Metal",
                "_MTLCreateSystemDefaultDevice"
            )
            .is_some());
        assert!(resolver
            .resolve(
                "/System/Library/Frameworks/CoreText.framework/CoreText",
                "_CTFontCreateWithName"
            )
            .is_some());
        assert!(resolver
            .resolve(
                "/System/Library/Frameworks/StoreKit.framework/StoreKit",
                "_SKStoreReviewController"
            )
            .is_none());
    }
}

// ---- Guest Mach-O dlopen/dlsym hooks ----

fn guest_dl_handle_registry() -> &'static std::sync::Mutex<std::collections::HashMap<PathBuf, usize>>
{
    static REG: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<PathBuf, usize>>> =
        std::sync::OnceLock::new();
    REG.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

extern "C" fn guest_macho_dlopen(
    path: *const std::ffi::c_char,
    _mode: std::ffi::c_int,
) -> *mut std::ffi::c_void {
    if path.is_null() {
        return std::ptr::null_mut();
    }
    let raw = unsafe { std::ffi::CStr::from_ptr(path) }.to_string_lossy();
    // Darwin system frameworks are provided by Unloved's HLE subsystems even
    // though their `/System/Library/...` paths do not exist on Linux.
    if raw.starts_with("/System/Library/Frameworks/")
        || raw.starts_with("/usr/lib/")
        || raw.starts_with("/System/Library/PrivateFrameworks/")
    {
        let handle = 0x0000_d300_0000_0000usize ^ (raw.len() & 0xffff);
        guest_dl_handle_registry()
            .lock()
            .unwrap()
            .insert(PathBuf::from(raw.as_ref()), handle);
        return handle as *mut std::ffi::c_void;
    }
    let mut p = PathBuf::from(raw.as_ref());
    if !p.exists() {
        if let Some(exe) = unloved_darwin::guest_executable_path() {
            if let Some(macos_dir) = Path::new(&exe).parent() {
                let fw_dir = macos_dir.join("../Frameworks");
                let direct = fw_dir.join(raw.as_ref());
                if direct.exists() {
                    p = direct;
                } else if let Some(file_name) = Path::new(raw.as_ref()).file_name() {
                    let fname = file_name.to_string_lossy();
                    let fw_ver = fw_dir
                        .join(format!("{fname}.framework"))
                        .join("Versions/A")
                        .join(file_name);
                    if fw_ver.exists() {
                        p = fw_ver;
                    }
                }
            }
        }
    }
    if !p.exists() {
        // Check if an already-loaded image matches by filename stem (e.g. `rust_lib_localsend_app`).
        if let Some(file_name) = Path::new(raw.as_ref()).file_name() {
            let guard = guest_dl_handle_registry().lock().unwrap();
            for (loaded_path, &h) in guard.iter() {
                if loaded_path.file_name() == Some(file_name) {
                    return h as *mut std::ffi::c_void;
                }
            }
        }
        return std::ptr::null_mut();
    }
    let canonical = p.canonicalize().unwrap_or_else(|_| p.clone());
    if let Some(&existing) = guest_dl_handle_registry().lock().unwrap().get(&canonical) {
        return existing as *mut std::ffi::c_void;
    }
    let Ok((image, bytes)) = read_x86_64_macho_file(&p) else {
        return std::ptr::null_mut();
    };
    let Ok(mut mapped) = MappedImage::load(&image, &bytes) else {
        return std::ptr::null_mut();
    };
    let resolver = SymbolResolver::new();
    let link_summary = match link_image(&image, &bytes, &mut mapped, &resolver) {
        Ok(s) => s,
        Err(err) => {
            warn!("guest dlopen failed to link '{}': {err}", raw);
            LinkSummary::default()
        }
    };
    let Ok(exports) = extract_exports(&image, &bytes, mapped.slide()) else {
        return std::ptr::null_mut();
    };
    let base = mapped.base_addr();
    let end = base.saturating_add(mapped.mapped_len());
    let header = image
        .segments
        .iter()
        .find(|s| s.name == "__TEXT")
        .and_then(|s| mapped.resolve_guest_va(s.vmaddr))
        .map(|ptr| ptr as usize)
        .unwrap_or(base);
    let _ = mapped.finalize_protections();
    register_guest_dyld_image(
        header,
        mapped.slide() as isize,
        base,
        end,
        raw.as_ref(),
        false,
    );
    for (name, target) in &exports {
        if let ExportTarget::Address {
            offset,
            is_absolute,
        } = target
        {
            let addr = if *is_absolute {
                *offset as usize
            } else {
                base.wrapping_add(*offset as usize)
            };
            unloved_darwin::dyld::register_guest_global_symbol(name, addr);
        }
    }
    info!(
        "guest dlopen mapped '{}' ({} exports, {} rebased, {} bound)",
        raw,
        exports.len(),
        link_summary.rebased_pointers,
        link_summary.bound_symbols
    );
    static NEXT_HANDLE_ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
    let handle =
        0x0000_d200_0000_0000 | NEXT_HANDLE_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    guest_dl_handle_registry()
        .lock()
        .unwrap()
        .insert(canonical, handle);
    std::mem::forget(mapped);
    handle as *mut std::ffi::c_void
}

extern "C" fn guest_macho_dlsym(
    _handle: *mut std::ffi::c_void,
    symbol: *const std::ffi::c_char,
) -> *mut std::ffi::c_void {
    if symbol.is_null() {
        return std::ptr::null_mut();
    }
    let name = unsafe { std::ffi::CStr::from_ptr(symbol) }.to_string_lossy();
    if let Some(addr) = unloved_darwin::dyld::lookup_guest_global_symbol(&name) {
        return addr as *mut std::ffi::c_void;
    }
    // Fall back to Unloved's HLE frameworks and runtime libraries so Dart FFI
    // and plugin `dlsym(RTLD_DEFAULT, ...)` lookups find Foundation/AppKit/Darwin APIs.
    let hle = resolve_foundation_symbol(&name)
        .or_else(|| resolve_corefoundation_symbol(&name))
        .or_else(|| resolve_appkit_symbol(&name))
        .or_else(|| resolve_coregraphics_symbol(&name))
        .or_else(|| resolve_coretext_symbol(&name))
        .or_else(|| resolve_metal_symbol(&name))
        .or_else(|| resolve_security_symbol(&name))
        .or_else(|| resolve_objc_symbol(&name))
        .or_else(|| resolve_swift_symbol(&name))
        .or_else(|| resolve_swiftdata_symbol(&name))
        .or_else(|| resolve_appintents_symbol(&name))
        .or_else(|| resolve_swiftui_symbol(&name))
        .or_else(|| resolve_network_symbol(&name))
        .or_else(|| resolve_mach_symbol(&name))
        .or_else(|| resolve_libsystem_symbol(&name));
    hle.map_or(std::ptr::null_mut(), |addr| addr as *mut std::ffi::c_void)
}

/// Installs the guest Mach-O `dlopen`/`dlsym` hooks for this process and
/// preloads the bundle's `App.framework` AOT executable so Flutter can resolve
/// `kDartVmSnapshotData` et al. via `dlsym(RTLD_DEFAULT, ...)`.
pub fn install_guest_dl_hooks() {
    if let Some(exe) = unloved_darwin::guest_executable_path() {
        let macos_dir = Path::new(&exe)
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let candidates = [
            macos_dir.join("../Frameworks/App.framework/Versions/A/App"),
            macos_dir.join("../Frameworks/App.framework/App"),
            macos_dir.join("../Frameworks/App.framework"),
        ];
        for c in candidates {
            if c.exists() {
                let cstr =
                    std::ffi::CString::new(c.to_string_lossy().as_bytes()).unwrap_or_default();
                guest_macho_dlopen(cstr.as_ptr(), 0);
                break;
            }
        }
    }
    unloved_darwin::math::set_guest_dl_hooks(guest_macho_dlopen, guest_macho_dlsym);
}

/// Darwin `malloc_size`: returns tracked Swift/ObjC allocation sizes without
/// passing foreign heap pointers to glibc's `malloc_usable_size`.
extern "C" fn safe_malloc_size(ptr: *const std::ffi::c_void) -> usize {
    if let Some(n) = unloved_swift::abi::swift_allocation_size(ptr) {
        return n;
    }
    if let Some(n) = unloved_objc::objc_allocation_size(ptr.cast_mut().cast()) {
        return n;
    }
    0
}

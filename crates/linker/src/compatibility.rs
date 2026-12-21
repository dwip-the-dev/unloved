//! Static compatibility analyzer for Mach-O executables and `.app` bundles.
//!
//! Discovers bundled Mach-O dependencies, parses export tries and undefined
//! symbol imports without mapping or executing guest code, and checks every
//! symbol against bundled exports and Unloved's HLE symbol resolvers.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Serialize;
use unloved_macho::{DependencyKind, MachOImage};

use crate::exports::ExportTarget;
use crate::{
    expand_dyld_variables, extract_exports, is_hle_framework, is_hle_system_library,
    read_x86_64_macho_file, resolve_dylib_path, LinkerError, SymbolResolver,
};

/// Overall compatibility verdict for an analyzed binary or bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CompatibilityStatus {
    Supported,
    PartiallyCompatible,
    Unsupported,
}

impl std::fmt::Display for CompatibilityStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Supported => f.write_str("Supported"),
            Self::PartiallyCompatible => f.write_str("Partially compatible"),
            Self::Unsupported => f.write_str("Unsupported"),
        }
    }
}

/// A dylib/framework dependency that could not be found on disk or via HLE.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MissingDependency {
    pub library: String,
    pub kind: String,
    pub required_by: String,
}

/// Aggregated gap count with sample missing symbol names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CategoryGap {
    pub name: String,
    pub count: usize,
    pub sample_symbols: Vec<String>,
}

/// Individual missing symbol report entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MissingSymbolEntry {
    pub symbol: String,
    pub library: String,
    pub category: String,
    pub weak: bool,
}

/// Complete compatibility analysis report for a Mach-O executable.
#[derive(Debug, Clone, Serialize)]
pub struct CompatibilityReport {
    pub target: String,
    pub status: CompatibilityStatus,
    pub scanned_images: Vec<String>,
    pub missing_dependencies: Vec<MissingDependency>,
    pub total_external_symbols: usize,
    pub resolved_by_unloved: usize,
    pub resolved_by_guest_images: usize,
    pub missing_symbol_count: usize,
    pub gaps_by_category: Vec<CategoryGap>,
    pub missing_by_library: Vec<CategoryGap>,
    pub missing_symbols: Vec<MissingSymbolEntry>,
}

struct ScannedUnit {
    label: String,
    image: MachOImage,
    exports: HashMap<String, ExportTarget>,
    dep_indices: Vec<Option<usize>>,
}

/// Analyzes `entry_path` and all reachable bundled `x86_64` Mach-O dependencies
/// without executing code.
pub fn analyze_compatibility(entry_path: &Path) -> Result<CompatibilityReport, LinkerError> {
    let resolver = SymbolResolver::new();
    let executable_dir = entry_path.parent().unwrap_or_else(|| Path::new("."));
    let (main_img, main_bytes) = read_x86_64_macho_file(entry_path)?;

    let mut units = Vec::new();
    let mut by_path = HashMap::new();
    let mut missing_dependencies = Vec::new();
    let mut seen_missing_deps = HashSet::new();

    scan_recursive(
        entry_path,
        main_img,
        main_bytes,
        executable_dir,
        &[],
        &mut units,
        &mut by_path,
        &mut missing_dependencies,
        &mut seen_missing_deps,
    )?;

    let mut total_external_symbols = 0usize;
    let mut resolved_by_unloved = 0usize;
    let mut resolved_by_guest_images = 0usize;
    let mut missing_symbols = Vec::new();
    let mut seen_missing_syms = HashSet::new();

    for (unit_idx, unit) in units.iter().enumerate() {
        for sym in &unit.image.symbols {
            if !sym.is_undefined || sym.name.is_empty() {
                continue;
            }
            total_external_symbols += 1;
            let ordinal = (sym.n_desc >> 8) & 0xff;
            let weak = (sym.n_desc & 0x0040) != 0;

            let (resolved_kind, lib_label) = if ordinal == 0 || ordinal >= 254 {
                if guest_export_exists(&units, unit_idx, &sym.name, 0) {
                    (Some(true), "self".to_string())
                } else if resolver.resolve("self", &sym.name).is_some() {
                    (Some(false), "self".to_string())
                } else {
                    (None, "flat-lookup".to_string())
                }
            } else {
                let dep_slot = (ordinal - 1) as usize;
                let lib_path = unit
                    .image
                    .dependencies
                    .get(dep_slot)
                    .map(|d| d.path.as_str())
                    .unwrap_or("<unknown>");
                if let Some(Some(child_idx)) = unit.dep_indices.get(dep_slot) {
                    if guest_export_exists(&units, *child_idx, &sym.name, 0) {
                        (Some(true), lib_path.to_string())
                    } else if resolver.resolve(lib_path, &sym.name).is_some() {
                        (Some(false), lib_path.to_string())
                    } else {
                        (None, lib_path.to_string())
                    }
                } else if resolver.resolve(lib_path, &sym.name).is_some() {
                    (Some(false), lib_path.to_string())
                } else {
                    (None, lib_path.to_string())
                }
            };

            match resolved_kind {
                Some(true) => resolved_by_guest_images += 1,
                Some(false) => resolved_by_unloved += 1,
                None => {
                    if seen_missing_syms.insert((sym.name.clone(), lib_label.clone())) {
                        let category = categorize_missing_symbol(&sym.name, &lib_label).to_string();
                        missing_symbols.push(MissingSymbolEntry {
                            symbol: sym.name.clone(),
                            library: lib_label,
                            category,
                            weak,
                        });
                    }
                }
            }
        }
    }

    missing_symbols.sort_by(|a, b| a.category.cmp(&b.category).then(a.symbol.cmp(&b.symbol)));

    let gaps_by_category = aggregate_gaps(missing_symbols.iter().map(|m| (&m.category, &m.symbol)));
    let missing_by_library =
        aggregate_gaps(missing_symbols.iter().map(|m| (&m.library, &m.symbol)));
    let missing_symbol_count = missing_symbols.len();

    let status =
        if missing_symbol_count == 0 && missing_dependencies.iter().all(|d| d.kind == "Weak") {
            CompatibilityStatus::Supported
        } else if resolved_by_unloved + resolved_by_guest_images > 0 {
            CompatibilityStatus::PartiallyCompatible
        } else {
            CompatibilityStatus::Unsupported
        };

    Ok(CompatibilityReport {
        target: entry_path.display().to_string(),
        status,
        scanned_images: units.into_iter().map(|u| u.label).collect(),
        missing_dependencies,
        total_external_symbols,
        resolved_by_unloved,
        resolved_by_guest_images,
        missing_symbol_count,
        gaps_by_category,
        missing_by_library,
        missing_symbols,
    })
}

#[allow(clippy::too_many_arguments)]
fn scan_recursive(
    unit_path: &Path,
    image: MachOImage,
    bytes: Vec<u8>,
    executable_dir: &Path,
    parent_rpaths: &[PathBuf],
    units: &mut Vec<ScannedUnit>,
    by_path: &mut HashMap<PathBuf, usize>,
    missing_dependencies: &mut Vec<MissingDependency>,
    seen_missing_deps: &mut HashSet<(String, String)>,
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

    let exports = extract_exports(&image, &bytes, 0)?;
    let dep_count = image.dependencies.len();
    let label = unit_path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| unit_path.display().to_string());

    let idx = units.len();
    by_path.insert(canonical, idx);
    units.push(ScannedUnit {
        label: label.clone(),
        image: image.clone(),
        exports,
        dep_indices: vec![None; dep_count],
    });

    for (dep_idx, dep) in image.dependencies.iter().enumerate() {
        if is_hle_system_library(&dep.path) || is_hle_framework(&dep.path) {
            if dep.path.contains("libc++") && std::env::var_os("UNLOVED_DYLD_ROOT").is_some() {
                if let Some(resolved) =
                    resolve_dylib_path(&dep.path, executable_dir, loader_dir, &current_rpaths)
                {
                    let (dep_img, dep_bytes) = read_x86_64_macho_file(&resolved)?;
                    let child_idx = scan_recursive(
                        &resolved,
                        dep_img,
                        dep_bytes,
                        executable_dir,
                        &current_rpaths,
                        units,
                        by_path,
                        missing_dependencies,
                        seen_missing_deps,
                    )?;
                    units[idx].dep_indices[dep_idx] = Some(child_idx);
                }
            }
            continue;
        }
        if let Some(resolved) =
            resolve_dylib_path(&dep.path, executable_dir, loader_dir, &current_rpaths)
        {
            let (dep_img, dep_bytes) = read_x86_64_macho_file(&resolved)?;
            let child_idx = scan_recursive(
                &resolved,
                dep_img,
                dep_bytes,
                executable_dir,
                &current_rpaths,
                units,
                by_path,
                missing_dependencies,
                seen_missing_deps,
            )?;
            units[idx].dep_indices[dep_idx] = Some(child_idx);
        } else if seen_missing_deps.insert((dep.path.clone(), label.clone())) {
            missing_dependencies.push(MissingDependency {
                library: dep.path.clone(),
                kind: format!("{:?}", dep.kind),
                required_by: label.clone(),
            });
        }
    }

    Ok(idx)
}

fn guest_export_exists(units: &[ScannedUnit], unit_idx: usize, symbol: &str, depth: usize) -> bool {
    if depth > 16 {
        return false;
    }
    let Some(unit) = units.get(unit_idx) else {
        return false;
    };
    if let Some(target) = unit.exports.get(symbol) {
        return match target {
            ExportTarget::Address { .. } => true,
            ExportTarget::Reexport {
                lib_ordinal,
                import_name,
            } => {
                if *lib_ordinal > 0 {
                    if let Some(Some(next_idx)) = unit.dep_indices.get((*lib_ordinal - 1) as usize)
                    {
                        return guest_export_exists(units, *next_idx, import_name, depth + 1);
                    }
                }
                false
            }
        };
    }
    for (dep_idx, dep) in unit.image.dependencies.iter().enumerate() {
        if dep.kind == DependencyKind::Reexport {
            if let Some(Some(next_idx)) = unit.dep_indices.get(dep_idx) {
                if guest_export_exists(units, *next_idx, symbol, depth + 1) {
                    return true;
                }
            }
        }
    }
    false
}

fn categorize_missing_symbol(symbol: &str, library: &str) -> &'static str {
    if symbol.starts_with("_$s")
        || symbol.starts_with("_$S")
        || symbol.starts_with("_swift_")
        || symbol.starts_with("__swift_")
        || library.contains("libswift")
        || library.contains("Swift")
    {
        return "Swift runtime & stdlib";
    }
    if symbol.starts_with("_OBJC_CLASS_$_")
        || symbol.starts_with("_OBJC_METACLASS_$_")
        || symbol.starts_with("_objc_")
        || library.contains("libobjc")
    {
        return "Objective-C classes & runtime";
    }
    if library.contains("Security.framework") || symbol.starts_with("_Sec") {
        return "Security / Keychain";
    }
    if library.contains("Metal")
        || library.contains("OpenGL")
        || library.contains("IOSurface")
        || library.contains("IOKit")
        || symbol.starts_with("_MTL")
        || symbol.starts_with("_IOSurface")
        || symbol.starts_with("_CGL")
        || symbol.starts_with("_gl")
    {
        return "Metal / OpenGL / IOSurface / IOKit";
    }
    if library.contains("CoreText")
        || library.contains("CoreVideo")
        || library.contains("CoreMedia")
        || library.contains("AVFoundation")
        || library.contains("ImageIO")
        || symbol.starts_with("_CT")
        || symbol.starts_with("_CV")
        || symbol.starts_with("_CM")
        || symbol.starts_with("_CGImage")
    {
        return "CoreText / Media / Imaging";
    }
    if library.contains("AppKit")
        || library.contains("CoreGraphics")
        || library.contains("QuartzCore")
        || library.contains("Cocoa")
        || symbol.starts_with("_CG")
        || symbol.starts_with("_CA")
        || symbol.starts_with("_NSWindow")
        || symbol.starts_with("_NSApplication")
    {
        return "AppKit / CoreGraphics / QuartzCore";
    }
    if library.contains("Foundation")
        || library.contains("CoreFoundation")
        || symbol.starts_with("_CF")
        || symbol.starts_with("___CF")
        || symbol.starts_with("_NS")
    {
        return "Foundation / CoreFoundation";
    }
    if library.contains("libSystem") || library.contains("libc++") {
        return "Darwin / POSIX / libc++";
    }
    "Other frameworks & libraries"
}

fn aggregate_gaps<'a>(items: impl Iterator<Item = (&'a String, &'a String)>) -> Vec<CategoryGap> {
    let mut grouped: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (bucket, sym) in items {
        grouped.entry(bucket.clone()).or_default().push(sym.clone());
    }
    let mut out: Vec<CategoryGap> = grouped
        .into_iter()
        .map(|(name, syms)| CategoryGap {
            name,
            count: syms.len(),
            sample_symbols: syms.into_iter().take(6).collect(),
        })
        .collect();
    out.sort_by(|a, b| b.count.cmp(&a.count).then(a.name.cmp(&b.name)));
    out
}

/// Ensures unused imports do not fire if dependency kind helper grows later.
const _: fn(DependencyKind) -> bool = |k| matches!(k, DependencyKind::Weak);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compatibility_categorizes_symbol_buckets() {
        assert_eq!(
            categorize_missing_symbol(
                "_$s10Foundation11JSONDecoderCMa",
                "libswiftFoundation.dylib"
            ),
            "Swift runtime & stdlib"
        );
        assert_eq!(
            categorize_missing_symbol(
                "_SecItemCopyMatching",
                "/System/Library/Frameworks/Security.framework/Versions/A/Security"
            ),
            "Security / Keychain"
        );
        assert_eq!(
            categorize_missing_symbol(
                "_MTLCreateSystemDefaultDevice",
                "/System/Library/Frameworks/Metal.framework/Versions/A/Metal"
            ),
            "Metal / OpenGL / IOSurface / IOKit"
        );
    }
}

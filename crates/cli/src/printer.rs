//! Human-readable formatting for Mach-O, Fat binary, and bundle inspection.

use unloved_macho::{FatBinary, MachFile, MachOImage};

use crate::bundle::AppBundleInfo;

pub struct InspectOptions {
    pub all_slices: bool,
    pub show_segments: bool,
    pub show_symbols: bool,
}

pub fn print_bundle_header(bundle: &AppBundleInfo) {
    println!("UNLOVED APPLICATION BUNDLE INSPECTOR");
    println!();
    println!("Bundle: {}", bundle.bundle_path.display());
    if let Some(name) = bundle.plist_properties.get("CFBundleName") {
        println!("Bundle Name: {name}");
    }
    if let Some(id) = bundle.plist_properties.get("CFBundleIdentifier") {
        println!("Bundle Identifier: {id}");
    }
    if let Some(ver) = bundle.plist_properties.get("CFBundleShortVersionString") {
        println!("Version: {ver}");
    }
    if let Some(min_os) = bundle.plist_properties.get("LSMinimumSystemVersion") {
        println!("Minimum macOS: {min_os}");
    }
    if let Some(warn) = &bundle.plist_warning {
        println!("Plist Notice: {warn}");
    }
    println!("Main Executable: {}", bundle.main_executable.display());
    if !bundle.frameworks.is_empty() {
        println!("Bundled Frameworks:");
        for fw in &bundle.frameworks {
            println!("  {fw}");
        }
    }
    println!();
}

pub fn print_mach_file(target_label: &str, file: &MachFile, opts: &InspectOptions) {
    match file {
        MachFile::Single(image) => {
            println!("UNLOVED MACH-O INSPECTOR");
            println!();
            println!("File: {target_label}");
            print_image(image, opts);
            println!();
            println!("Inspection completed.");
        }
        MachFile::Fat(fat) => {
            print_fat_binary(target_label, fat, opts);
        }
    }
}

fn print_fat_binary(target_label: &str, fat: &FatBinary, opts: &InspectOptions) {
    println!("UNLOVED MACH-O INSPECTOR");
    println!();
    println!("File: {target_label}");
    println!("Format: Universal/Fat Mach-O ({} slices)", fat.slices.len());
    println!();
    println!("Slices:");
    for slice in &fat.slices {
        println!(
            "  [{}] {} (offset=0x{:x}, size={} bytes, align=2^{})",
            slice.index, slice.architecture, slice.offset, slice.size, slice.align
        );
    }

    if opts.all_slices {
        for slice in &fat.slices {
            println!();
            println!("--- Slice [{}]: {} ---", slice.index, slice.architecture);
            if let Some(img) = &slice.image {
                print_image(img, opts);
            } else if let Some(err) = &slice.slice_error {
                println!("Slice Error: {err}");
            }
        }
    } else if let Some(preferred) = fat
        .slices
        .iter()
        .find(|s| s.architecture.as_str() == "x86_64" && s.image.is_some())
        .or_else(|| fat.slices.iter().find(|s| s.image.is_some()))
    {
        println!();
        println!(
            "Showing slice [{}] ({}) — pass --all-slices to inspect every slice:",
            preferred.index, preferred.architecture
        );
        if let Some(img) = &preferred.image {
            print_image(img, opts);
        }
    }

    println!();
    println!("Inspection completed.");
}

fn print_image(image: &MachOImage, opts: &InspectOptions) {
    let bits = if image.header.is_64 {
        "64-bit"
    } else {
        "32-bit"
    };
    println!("Format: Mach-O {bits} ({})", image.header.endianness);
    println!("Architecture: {}", image.header.architecture);
    println!("File Type: {}", image.header.filetype);

    if let Some(uuid) = &image.uuid {
        println!("UUID: {uuid}");
    }
    if let Some(entry) = image.entry_point {
        let kind = if image.uses_main_entry {
            "LC_MAIN virtual address"
        } else {
            "LC_UNIXTHREAD address"
        };
        println!("Entry Point: 0x{entry:x} ({kind})");
    }
    if let Some(dylinker) = &image.dylinker {
        println!("Dynamic Linker: {dylinker}");
    }
    if let Some(id) = &image.dylib_id {
        println!("Install Name: {id}");
    }
    for bv in &image.build_versions {
        println!(
            "Target Platform: {} min={} sdk={}",
            bv.platform, bv.minos, bv.sdk
        );
    }

    println!();
    println!("Load Commands ({}):", image.load_commands.len());
    for lc in &image.load_commands {
        if let Some(detail) = &lc.detail {
            println!("  {} ({})", lc.name, detail);
        } else {
            println!("  {}", lc.name);
        }
    }

    println!();
    if image.dependencies.is_empty() {
        println!("Dependencies: (none)");
    } else {
        println!("Dependencies ({}):", image.dependencies.len());
        for dep in &image.dependencies {
            println!(
                "  {} [{}] (current {}, compat {})",
                dep.path, dep.kind, dep.current_version, dep.compatibility_version
            );
        }
    }

    if !image.rpaths.is_empty() {
        println!();
        println!("Runtime Search Paths (LC_RPATH):");
        for rpath in &image.rpaths {
            println!("  {rpath}");
        }
    }

    if let Some(sig) = &image.code_signature {
        println!();
        println!("Code Signature:");
        println!(
            "  Offset: 0x{:x}, Size: {} bytes",
            sig.dataoff, sig.datasize
        );
        if let Some(ident) = &sig.code_directory_identifier {
            println!("  Identifier: {ident}");
        }
        println!(
            "  Embedded Entitlements: {}, CMS Signature: {}, Requirements: {}",
            sig.has_entitlements, sig.has_cms_signature, sig.has_requirements
        );
        if let Some(warn) = &sig.parse_warning {
            println!("  Warning: {warn}");
        }
    }

    if opts.show_segments {
        println!();
        println!("Segments ({}):", image.segments.len());
        for seg in &image.segments {
            println!(
                "  {} vm=0x{:x}..0x{:x} file=0x{:x}..0x{:x} prot={}/{}",
                seg.name,
                seg.vmaddr,
                seg.vmaddr.saturating_add(seg.vmsize),
                seg.fileoff,
                seg.fileoff.saturating_add(seg.filesize),
                seg.initprot,
                seg.maxprot
            );
            for sec in &seg.sections {
                println!(
                    "    {},{} addr=0x{:x} size=0x{:x} offset=0x{:x}",
                    sec.segname, sec.sectname, sec.addr, sec.size, sec.offset
                );
            }
        }
    }

    if opts.show_symbols {
        println!();
        println!("Symbols ({}):", image.symbols.len());
        for sym in &image.symbols {
            let scope = if sym.is_undefined {
                "U"
            } else if sym.is_external {
                "T"
            } else {
                "t"
            };
            println!("  {scope} 0x{:016x} {}", sym.n_value, sym.name);
        }
        if let Some(warn) = &image.symbol_parse_warning {
            println!("  Warning: {warn}");
        }
    }

    if !image.unsupported_features.is_empty() {
        println!();
        println!("Unsupported / Notable Features:");
        for feat in &image.unsupported_features {
            println!("  - {}: {}", feat.feature, feat.reason);
        }
    }
}

pub fn print_dependencies(target_label: &str, file: &MachFile) {
    println!("Target: {target_label}");
    match file {
        MachFile::Single(image) => {
            print_image_deps(image);
        }
        MachFile::Fat(fat) => {
            for slice in &fat.slices {
                println!();
                println!("Slice [{}] ({}):", slice.index, slice.architecture);
                if let Some(img) = &slice.image {
                    print_image_deps(img);
                } else if let Some(err) = &slice.slice_error {
                    println!("  Error: {err}");
                }
            }
        }
    }
}

fn print_image_deps(image: &MachOImage) {
    if let Some(dylinker) = &image.dylinker {
        println!("Dynamic Linker: {dylinker}");
    }
    if let Some(id) = &image.dylib_id {
        println!("Install Name: {id}");
    }
    if image.dependencies.is_empty() {
        println!("Dependencies: (none)");
    } else {
        println!("Dependencies:");
        for dep in &image.dependencies {
            println!(
                "  {} [{}] (current {}, compat {})",
                dep.path, dep.kind, dep.current_version, dep.compatibility_version
            );
        }
    }
    if !image.rpaths.is_empty() {
        println!("Rpaths:");
        for rpath in &image.rpaths {
            println!("  {rpath}");
        }
    }
}

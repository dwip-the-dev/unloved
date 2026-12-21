//! Minimal standalone example demonstrating `unloved-macho`.

use std::env;
use std::process;

use unloved_macho::{parse_file, MachFile};

fn main() {
    let Some(path) = env::args().nth(1) else {
        eprintln!("Usage: macho-inspector <path-to-macho-binary>");
        process::exit(2);
    };

    match parse_file(&path) {
        Ok(MachFile::Single(img)) => {
            println!(
                "{path}: Mach-O {} ({}, {} load commands, {} dependencies)",
                img.header.architecture,
                img.header.filetype,
                img.load_commands.len(),
                img.dependencies.len()
            );
        }
        Ok(MachFile::Fat(fat)) => {
            println!(
                "{path}: Universal/Fat binary with {} slices",
                fat.slices.len()
            );
            for slice in fat.slices {
                println!(
                    "  [{}] {} ({} bytes)",
                    slice.index, slice.architecture, slice.size
                );
            }
        }
        Err(err) => {
            eprintln!("Error parsing {path}: {err}");
            process::exit(1);
        }
    }
}

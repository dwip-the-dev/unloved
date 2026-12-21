//! Safe, non-executing Mach-O and Universal/Fat binary parser for Unloved.
//!
//! This crate is strictly a static parser and inspector. It never maps
//! segments as executable memory or runs guest code. All guest-controlled
//! offsets and lengths are bounds-checked before slicing.

pub mod code_sign;
pub mod error;
pub mod parser;
pub mod types;

pub use error::MachOError;
pub use parser::{parse_bytes, parse_file};
pub use types::{
    Architecture, BuildVersionInfo, CodeSignatureInfo, DependencyKind, DyldInfoSpan,
    DylibDependency, DysymtabInfo, Endianness, FatBinary, FatSlice, FileType, LinkeditDataSpan,
    LoadCommandInfo, MachFile, MachOHeader, MachOImage, SectionInfo, SegmentInfo, SymbolInfo,
    UnsupportedFeature,
};

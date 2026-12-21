//! Owned, validated data structures representing parsed Mach-O and Fat binaries.

use serde::{Deserialize, Serialize};

/// Top-level parsed representation of a Mach-O file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MachFile {
    /// A single-architecture Mach-O binary.
    Single(Box<MachOImage>),
    /// A Universal/Fat binary containing one or more architecture slices.
    Fat(FatBinary),
}

/// A Universal/Fat binary container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FatBinary {
    pub magic: u32,
    pub slices: Vec<FatSlice>,
}

/// One architecture slice inside a Universal/Fat binary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FatSlice {
    pub index: usize,
    pub architecture: Architecture,
    pub cputype: u32,
    pub cpusubtype: u32,
    pub offset: u32,
    pub size: u32,
    pub align: u32,
    /// Parsed Mach-O image if the slice is a valid Mach-O binary.
    pub image: Option<MachOImage>,
    /// Diagnostic reason if the slice is an archive, malformed, or unsupported.
    pub slice_error: Option<String>,
}

/// Normalized CPU architecture identified from Mach-O `cputype`/`cpusubtype`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Architecture {
    X86_64,
    Arm64,
    Arm64_32,
    X86,
    Arm,
    PowerPc,
    PowerPc64,
    Unknown(u32),
}

impl Architecture {
    /// Converts a Mach-O `cputype` constant into an [`Architecture`].
    #[must_use]
    pub const fn from_cputype(cputype: u32) -> Self {
        use goblin::mach::constants::cputype::*;
        match cputype {
            CPU_TYPE_X86_64 => Self::X86_64,
            CPU_TYPE_ARM64 => Self::Arm64,
            CPU_TYPE_ARM64_32 => Self::Arm64_32,
            CPU_TYPE_X86 => Self::X86,
            CPU_TYPE_ARM => Self::Arm,
            CPU_TYPE_POWERPC => Self::PowerPc,
            CPU_TYPE_POWERPC64 => Self::PowerPc64,
            other => Self::Unknown(other),
        }
    }

    /// Returns true if this is a 64-bit ABI architecture.
    #[must_use]
    pub const fn is_64_bit(self) -> bool {
        matches!(self, Self::X86_64 | Self::Arm64 | Self::PowerPc64)
    }

    /// Returns a human-readable architecture name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::X86_64 => "x86_64",
            Self::Arm64 => "arm64",
            Self::Arm64_32 => "arm64_32",
            Self::X86 => "i386",
            Self::Arm => "arm",
            Self::PowerPc => "ppc",
            Self::PowerPc64 => "ppc64",
            Self::Unknown(_) => "unknown",
        }
    }
}

impl std::fmt::Display for Architecture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unknown(raw) => write!(f, "unknown(0x{raw:x})"),
            _ => f.write_str(self.as_str()),
        }
    }
}

/// Binary endianness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Endianness {
    Little,
    Big,
}

impl std::fmt::Display for Endianness {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Little => f.write_str("little-endian"),
            Self::Big => f.write_str("big-endian"),
        }
    }
}

/// Mach-O file type (`mach_header.filetype`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileType {
    Object,
    Execute,
    Fvmlib,
    Core,
    Preload,
    Dylib,
    Dylinker,
    Bundle,
    DylibStub,
    Dsym,
    KextBundle,
    Fileset,
    Unknown(u32),
}

impl FileType {
    /// Converts a raw Mach-O `filetype` integer to [`FileType`].
    #[must_use]
    pub const fn from_raw(raw: u32) -> Self {
        use goblin::mach::header::*;
        match raw {
            MH_OBJECT => Self::Object,
            MH_EXECUTE => Self::Execute,
            MH_FVMLIB => Self::Fvmlib,
            MH_CORE => Self::Core,
            MH_PRELOAD => Self::Preload,
            MH_DYLIB => Self::Dylib,
            MH_DYLINKER => Self::Dylinker,
            MH_BUNDLE => Self::Bundle,
            MH_DYLIB_STUB => Self::DylibStub,
            MH_DSYM => Self::Dsym,
            MH_KEXT_BUNDLE => Self::KextBundle,
            MH_FILESET => Self::Fileset,
            other => Self::Unknown(other),
        }
    }
}

impl std::fmt::Display for FileType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let label = match self {
            Self::Object => "Object",
            Self::Execute => "Execute",
            Self::Fvmlib => "Fixed VM Library",
            Self::Core => "Core",
            Self::Preload => "Preload",
            Self::Dylib => "Dylib",
            Self::Dylinker => "Dylinker",
            Self::Bundle => "Bundle",
            Self::DylibStub => "Dylib Stub",
            Self::Dsym => "dSYM",
            Self::KextBundle => "Kext Bundle",
            Self::Fileset => "Fileset",
            Self::Unknown(raw) => return write!(f, "Unknown(0x{raw:x})"),
        };
        f.write_str(label)
    }
}

/// Parsed Mach-O header metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachOHeader {
    pub magic: u32,
    pub is_64: bool,
    pub endianness: Endianness,
    pub architecture: Architecture,
    pub cputype: u32,
    pub cpusubtype: u32,
    pub filetype: FileType,
    pub ncmds: usize,
    pub sizeofcmds: u32,
    pub flags: u32,
    pub flag_names: Vec<String>,
}

/// A parsed load command summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoadCommandInfo {
    pub index: usize,
    pub cmd: u32,
    pub name: String,
    pub cmdsize: u32,
    pub offset: usize,
    pub detail: Option<String>,
}

/// A Mach-O segment (`LC_SEGMENT` or `LC_SEGMENT_64`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegmentInfo {
    pub name: String,
    pub vmaddr: u64,
    pub vmsize: u64,
    pub fileoff: u64,
    pub filesize: u64,
    pub maxprot: u32,
    pub initprot: u32,
    pub flags: u32,
    pub sections: Vec<SectionInfo>,
}

/// A Mach-O section within a segment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionInfo {
    pub sectname: String,
    pub segname: String,
    pub addr: u64,
    pub size: u64,
    pub offset: u32,
    pub align: u32,
    pub reloff: u32,
    pub nreloc: u32,
    pub flags: u32,
}

/// Kind of dynamic library load command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DependencyKind {
    Required,
    Weak,
    Reexport,
    Lazy,
    Upward,
}

impl std::fmt::Display for DependencyKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let label = match self {
            Self::Required => "required",
            Self::Weak => "weak",
            Self::Reexport => "reexport",
            Self::Lazy => "lazy",
            Self::Upward => "upward",
        };
        f.write_str(label)
    }
}

/// A dynamic library dependency declared via `LC_LOAD_*DYLIB`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DylibDependency {
    pub path: String,
    pub kind: DependencyKind,
    pub current_version: String,
    pub compatibility_version: String,
    pub timestamp: u32,
}

/// An entry in the `LC_SYMTAB` symbol table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolInfo {
    pub name: String,
    pub n_type: u8,
    pub n_sect: u8,
    pub n_desc: u16,
    pub n_value: u64,
    pub is_external: bool,
    pub is_undefined: bool,
    pub is_debug: bool,
}

/// Summary of `LC_DYSYMTAB` dynamic symbol table counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DysymtabInfo {
    pub ilocalsym: u32,
    pub nlocalsym: u32,
    pub iextdefsym: u32,
    pub nextdefsym: u32,
    pub iundefsym: u32,
    pub nundefsym: u32,
    pub indirectsymoff: u32,
    pub nindirectsyms: u32,
}

/// Metadata extracted from `LC_CODE_SIGNATURE` without verifying signatures or executing code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeSignatureInfo {
    pub dataoff: u32,
    pub datasize: u32,
    pub superblob_magic: Option<u32>,
    pub superblob_length: Option<u32>,
    pub blob_count: Option<u32>,
    pub code_directory_identifier: Option<String>,
    pub code_directory_flags: Option<u32>,
    pub hash_type: Option<u8>,
    pub has_entitlements: bool,
    pub has_cms_signature: bool,
    pub has_requirements: bool,
    pub parse_warning: Option<String>,
}

/// Minimum/target OS version parsed from `LC_BUILD_VERSION` or `LC_VERSION_MIN_*`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildVersionInfo {
    pub platform: String,
    pub minos: String,
    pub sdk: String,
}

/// Unsupported or notable binary features detected during parsing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnsupportedFeature {
    pub feature: String,
    pub reason: String,
}

/// A byte span within `__LINKEDIT` referenced by a linkedit data load command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkeditDataSpan {
    pub dataoff: u32,
    pub datasize: u32,
}

/// File offset/size spans from `LC_DYLD_INFO` or `LC_DYLD_INFO_ONLY`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DyldInfoSpan {
    pub rebase_off: u32,
    pub rebase_size: u32,
    pub bind_off: u32,
    pub bind_size: u32,
    pub weak_bind_off: u32,
    pub weak_bind_size: u32,
    pub lazy_bind_off: u32,
    pub lazy_bind_size: u32,
    pub export_off: u32,
    pub export_size: u32,
}

/// Complete, validated representation of a single Mach-O binary image.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachOImage {
    pub header: MachOHeader,
    pub load_commands: Vec<LoadCommandInfo>,
    pub segments: Vec<SegmentInfo>,
    pub dylinker: Option<String>,
    pub dylib_id: Option<String>,
    pub dependencies: Vec<DylibDependency>,
    pub rpaths: Vec<String>,
    pub entry_point: Option<u64>,
    pub uses_main_entry: bool,
    pub uuid: Option<String>,
    pub build_versions: Vec<BuildVersionInfo>,
    pub symbols: Vec<SymbolInfo>,
    pub symbol_parse_warning: Option<String>,
    pub dysymtab: Option<DysymtabInfo>,
    pub code_signature: Option<CodeSignatureInfo>,
    pub has_dyld_chained_fixups: bool,
    pub dyld_chained_fixups: Option<LinkeditDataSpan>,
    pub has_dyld_exports_trie: bool,
    pub dyld_exports_trie: Option<LinkeditDataSpan>,
    pub has_dyld_info: bool,
    pub dyld_info: Option<DyldInfoSpan>,
    pub is_encrypted: bool,
    pub unsupported_features: Vec<UnsupportedFeature>,
}

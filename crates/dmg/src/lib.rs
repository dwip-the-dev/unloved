//! Pure-Rust macOS `.dmg` (UDIF + HFS+/HFSX) inspection and `.app` extraction.

pub mod apfs_vol;
pub mod cache;
pub mod hfsplus;
pub mod udif;

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use serde::Serialize;
use thiserror::Error;
use tracing::info;

use crate::hfsplus::{HfsPlusVolume, HfsVolumeInfo};
use crate::udif::{has_koly_trailer, parse_udif, DiskImage, KolyTrailer, UdifPartition};

/// Errors produced while inspecting or extracting a `.dmg` disk image.
#[derive(Debug, Error)]
pub enum DmgError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("file is not a UDIF (.dmg) image")]
    NotUdif,

    #[error("corrupt disk image: {0}")]
    Corrupt(String),

    #[error("read out of bounds (offset={offset}, len={len}, size={size})")]
    OutOfBounds { offset: u64, len: usize, size: u64 },

    #[error("unsupported DMG compression codec '{0}' (0x{1:08x})")]
    UnsupportedCompression(String, u32),

    #[error("no HFS+/HFSX partition found in DMG (APFS/other filesystems are not yet supported)")]
    NoSupportedPartition,

    #[error("unsupported filesystem inside disk image partition (expected HFS+ or HFSX)")]
    UnsupportedFilesystem,

    #[error("no .app bundle found inside DMG")]
    NoAppBundle,

    #[error("application bundle '{0}' not found inside DMG")]
    AppNotFound(String),

    #[error("unsafe path in disk image: {0}")]
    UnsafePath(String),
}

/// Summary of a single UDIF partition for inspection/JSON output.
#[derive(Debug, Clone, Serialize)]
pub struct PartitionSummary {
    pub id: i64,
    pub name: String,
    pub size_bytes: u64,
    pub codecs: Vec<String>,
}

/// Inspection metadata for a `.dmg` image without extracting payload files.
#[derive(Debug, Clone, Serialize)]
pub struct DmgInfo {
    pub path: PathBuf,
    pub format: String,
    pub trailer: Option<KolyTrailer>,
    pub partitions: Vec<PartitionSummary>,
    pub volume: HfsVolumeInfo,
    pub app_bundles: Vec<String>,
}

/// Result of extracting (or reusing from cache) an `.app` bundle from a `.dmg`.
#[derive(Debug, Clone, Serialize)]
pub struct ExtractedDmg {
    pub dmg_path: PathBuf,
    pub app_name: String,
    pub app_path: PathBuf,
    pub cache_hit: bool,
    pub volume: HfsVolumeInfo,
}

/// Returns `true` if `path` has a `.dmg` extension or ends with a UDIF `koly` trailer.
#[must_use]
pub fn is_dmg_path(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let has_ext = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("dmg"));
    has_ext || has_koly_trailer(path)
}

enum DmgVolume {
    HfsPlus(HfsPlusVolume),
    Apfs(apfs_vol::ApfsDmgVolume),
}

impl DmgVolume {
    fn info(&self) -> HfsVolumeInfo {
        match self {
            Self::HfsPlus(v) => v.info.clone(),
            Self::Apfs(v) => v.info.clone(),
        }
    }

    fn list_app_bundles(&mut self) -> Vec<String> {
        match self {
            Self::HfsPlus(v) => v.list_app_bundles(),
            Self::Apfs(v) => v.list_app_bundles(),
        }
    }

    fn extract_app_bundle(&mut self, app_name: &str, dest_dir: &Path) -> Result<PathBuf, DmgError> {
        match self {
            Self::HfsPlus(v) => v.extract_app_bundle(app_name, dest_dir),
            Self::Apfs(v) => v.extract_app_bundle(app_name, dest_dir),
        }
    }
}

fn open_dmg_volume(
    path: &Path,
) -> Result<
    (
        String,
        Option<KolyTrailer>,
        Vec<PartitionSummary>,
        DmgVolume,
    ),
    DmgError,
> {
    match parse_udif(path) {
        Ok((trailer, partitions)) => {
            let summaries: Vec<PartitionSummary> = partitions
                .iter()
                .map(|p| PartitionSummary {
                    id: p.id,
                    name: p.name.clone(),
                    size_bytes: p.byte_len(),
                    codecs: p.codecs(),
                })
                .collect();

            // Try HFS+ / HFSX / APFS candidate partitions first, then any non-free partition.
            let mut candidates: Vec<&UdifPartition> = partitions
                .iter()
                .filter(|p| p.is_hfs_candidate() || p.is_apfs_candidate())
                .collect();
            if candidates.is_empty() {
                candidates = partitions
                    .iter()
                    .filter(|p| p.sector_count > 16 && !p.name.contains("Apple_Free"))
                    .collect();
            }

            let mut last_err = DmgError::NoSupportedPartition;
            for part in candidates {
                let file = File::open(path)?;
                let img = DiskImage::from_partition(file, &trailer, part);
                if part.is_apfs_candidate() {
                    match apfs_vol::ApfsDmgVolume::open(img) {
                        Ok(vol) => {
                            return Ok((
                                "UDIF".to_string(),
                                Some(trailer),
                                summaries,
                                DmgVolume::Apfs(vol),
                            ));
                        }
                        Err(err) => last_err = err,
                    }
                    continue;
                }
                match HfsPlusVolume::open(img) {
                    Ok(vol) => {
                        return Ok((
                            "UDIF".to_string(),
                            Some(trailer),
                            summaries,
                            DmgVolume::HfsPlus(vol),
                        ));
                    }
                    Err(err) => {
                        last_err = err;
                        if let Ok(file2) = File::open(path) {
                            let img2 = DiskImage::from_partition(file2, &trailer, part);
                            if let Ok(vol) = apfs_vol::ApfsDmgVolume::open(img2) {
                                return Ok((
                                    "UDIF".to_string(),
                                    Some(trailer),
                                    summaries,
                                    DmgVolume::Apfs(vol),
                                ));
                            }
                        }
                    }
                }
            }
            Err(last_err)
        }
        Err(DmgError::NotUdif) => {
            let file = File::open(path)?;
            let len = file.metadata()?.len();
            let img = DiskImage::from_raw(file, len);
            match HfsPlusVolume::open(img) {
                Ok(vol) => Ok((
                    "Raw Disk Image".to_string(),
                    None,
                    Vec::new(),
                    DmgVolume::HfsPlus(vol),
                )),
                Err(hfs_err) => {
                    let file2 = File::open(path)?;
                    let img2 = DiskImage::from_raw(file2, len);
                    match apfs_vol::ApfsDmgVolume::open(img2) {
                        Ok(vol) => Ok((
                            "Raw Disk Image".to_string(),
                            None,
                            Vec::new(),
                            DmgVolume::Apfs(vol),
                        )),
                        Err(_) => Err(hfs_err),
                    }
                }
            }
        }
        Err(e) => Err(e),
    }
}

/// Inspects a `.dmg` file and lists its partitions, codecs, volume info, and `.app` bundles.
pub fn inspect_dmg(path: &Path) -> Result<DmgInfo, DmgError> {
    let (format, trailer, partitions, mut vol) = open_dmg_volume(path)?;
    let app_bundles = vol.list_app_bundles();
    Ok(DmgInfo {
        path: path.to_path_buf(),
        format,
        trailer,
        partitions,
        volume: vol.info(),
        app_bundles,
    })
}

/// Extracts an `.app` bundle from `path` into Unloved's cache directory (or reuses an existing hit).
pub fn extract_dmg_app(
    path: &Path,
    requested_app: Option<&str>,
    force: bool,
) -> Result<ExtractedDmg, DmgError> {
    let fp = cache::fingerprint_dmg(path)?;
    let entry_dir = cache::cache_root().join(fp);

    if !force {
        if let Some(app_name) = requested_app {
            if let Some(cached) = cache::lookup_cached_app(&entry_dir, app_name) {
                info!("Reusing cached DMG extraction: {}", cached.display());
                return Ok(ExtractedDmg {
                    dmg_path: path.to_path_buf(),
                    app_name: app_name.to_string(),
                    app_path: cached,
                    cache_hit: true,
                    volume: HfsVolumeInfo {
                        format: "HFS+ (cached)".to_string(),
                        version: 4,
                        block_size: 0,
                        total_blocks: 0,
                        file_count: 0,
                        folder_count: 0,
                        label: None,
                    },
                });
            }
        } else if let Some(marker_app) = cache::read_complete_marker(&entry_dir) {
            if let Some(cached) = cache::lookup_cached_app(&entry_dir, &marker_app) {
                info!("Reusing cached DMG extraction: {}", cached.display());
                return Ok(ExtractedDmg {
                    dmg_path: path.to_path_buf(),
                    app_name: marker_app,
                    app_path: cached,
                    cache_hit: true,
                    volume: HfsVolumeInfo {
                        format: "HFS+ (cached)".to_string(),
                        version: 4,
                        block_size: 0,
                        total_blocks: 0,
                        file_count: 0,
                        folder_count: 0,
                        label: None,
                    },
                });
            }
        }
    }

    let (_format, _trailer, _partitions, mut vol) = open_dmg_volume(path)?;
    let apps = vol.list_app_bundles();
    if apps.is_empty() {
        return Err(DmgError::NoAppBundle);
    }

    let chosen = match requested_app {
        Some(name) => {
            if apps.iter().any(|a| a == name) {
                name.to_string()
            } else {
                return Err(DmgError::AppNotFound(name.to_string()));
            }
        }
        None => apps[0].clone(),
    };

    if force && entry_dir.exists() {
        let _ = fs::remove_dir_all(&entry_dir);
    }
    fs::create_dir_all(&entry_dir)?;

    info!(
        "Extracting '{chosen}' from {} -> {}",
        path.display(),
        entry_dir.display()
    );
    let app_path = vol.extract_app_bundle(&chosen, &entry_dir)?;
    cache::write_complete_marker(&entry_dir, &chosen)?;

    Ok(ExtractedDmg {
        dmg_path: path.to_path_buf(),
        app_name: chosen,
        app_path,
        cache_hit: false,
        volume: vol.info(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_decoder_handles_whitespace_and_padding() {
        let decoded = udif::decode_base64("bWlz\n\t aA==").unwrap();
        assert_eq!(decoded, b"mish");
    }

    #[test]
    fn rejects_non_dmg_tiny_file() {
        let tmp = std::env::temp_dir().join("unloved_not_a_dmg.bin");
        fs::write(&tmp, b"hello").unwrap();
        let err = inspect_dmg(&tmp).unwrap_err();
        assert!(matches!(
            err,
            DmgError::OutOfBounds { .. } | DmgError::NotUdif
        ));
        let _ = fs::remove_file(&tmp);
    }
}

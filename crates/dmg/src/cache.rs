//! Extraction cache for `.dmg` bundles so repeat launches are instant.

use std::collections::hash_map::DefaultHasher;
use std::fs::{self, File};
use std::hash::{Hash, Hasher};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::DmgError;

const MARKER_FILE: &str = ".unloved-complete";

/// Base directory used to cache extracted `.dmg` application bundles.
#[must_use]
pub fn cache_root() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CACHE_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("unloved").join("dmg");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if !home.is_empty() {
            return PathBuf::from(home)
                .join(".cache")
                .join("unloved")
                .join("dmg");
        }
    }
    std::env::temp_dir().join("unloved-dmg-cache")
}

/// Computes a fast, deterministic fingerprint from file metadata plus head/tail samples.
pub fn fingerprint_dmg(path: &Path) -> Result<String, DmgError> {
    let mut f = File::open(path)?;
    let meta = f.metadata()?;
    let len = meta.len();
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());

    let mut hasher = DefaultHasher::new();
    len.hash(&mut hasher);
    mtime.hash(&mut hasher);

    // Sample head and tail (including the UDIF `koly` trailer + checksum bytes).
    let mut buf = [0u8; 4096];
    let head = f.read(&mut buf)?;
    buf[..head].hash(&mut hasher);

    if len > 4096 {
        f.seek(SeekFrom::End(-4096))?;
        let tail = f.read(&mut buf)?;
        buf[..tail].hash(&mut hasher);
    }

    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "image".to_string());
    let safe_stem: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    Ok(format!("{safe_stem}-{:016x}", hasher.finish()))
}

fn safe_app_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains('\0')
        && !name.contains(':')
}

/// Returns the cached bundle path if a completed extraction already exists.
#[must_use]
pub fn lookup_cached_app(entry_dir: &Path, app_name: &str) -> Option<PathBuf> {
    if !safe_app_name(app_name) {
        return None;
    }
    let marker = entry_dir.join(MARKER_FILE);
    let app_path = entry_dir.join(app_name);
    // Validate the marker content matches the requested app name so a tampered
    // marker cannot redirect cache reuse to an arbitrary directory.
    let marker_ok = std::fs::read_to_string(&marker)
        .ok()
        .map(|s| s.trim() == app_name)
        .unwrap_or(false);
    if marker_ok && app_path.is_dir() {
        // Contain the resolved path inside entry_dir.
        if let (Ok(base), Ok(resolved)) = (entry_dir.canonicalize(), app_path.canonicalize()) {
            if !resolved.starts_with(&base) {
                return None;
            }
        }
        Some(app_path)
    } else {
        None
    }
}

/// Marks a DMG cache entry as completely extracted.
pub fn write_complete_marker(entry_dir: &Path, app_name: &str) -> Result<(), DmgError> {
    if !safe_app_name(app_name) {
        return Err(DmgError::UnsafePath(app_name.to_string()));
    }
    fs::write(entry_dir.join(MARKER_FILE), app_name)?;
    Ok(())
}

/// Reads the primary app bundle name from a completed cache entry.
#[must_use]
pub fn read_complete_marker(entry_dir: &Path) -> Option<String> {
    let name = fs::read_to_string(entry_dir.join(MARKER_FILE)).ok()?;
    let trimmed = name.trim();
    if trimmed.is_empty() || !safe_app_name(trimmed) {
        None
    } else {
        Some(trimmed.to_string())
    }
}

//! Read-only APFS volume adapter for `.dmg` `.app` inspection and extraction.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use apfs::{ApfsVolume, EntryKind};

use crate::hfsplus::HfsVolumeInfo;
use crate::udif::DiskImage;
use crate::DmgError;

pub struct ApfsDmgVolume {
    vol: ApfsVolume<DiskImage>,
    pub info: HfsVolumeInfo,
}

impl ApfsDmgVolume {
    pub fn open(img: DiskImage) -> Result<Self, DmgError> {
        let vol =
            ApfsVolume::open(img).map_err(|e| DmgError::Corrupt(format!("APFS open: {e}")))?;
        let vi = vol.volume_info();
        let info = HfsVolumeInfo {
            format: "APFS".to_string(),
            version: 1,
            block_size: vi.block_size,
            total_blocks: 0,
            file_count: vi.num_files as u32,
            folder_count: vi.num_directories as u32,
            label: (!vi.name.is_empty()).then(|| vi.name.clone()),
        };
        Ok(Self { vol, info })
    }

    pub fn list_app_bundles(&mut self) -> Vec<String> {
        let Ok(entries) = self.vol.list_directory("/") else {
            return Vec::new();
        };
        let mut apps: Vec<String> = entries
            .into_iter()
            .filter(|e| e.kind == EntryKind::Directory)
            .filter_map(|e| e.name_str().ok().map(str::to_string))
            .filter(|name| name.ends_with(".app"))
            .collect();
        apps.sort();
        apps
    }

    pub fn extract_app_bundle(
        &mut self,
        app_name: &str,
        dest_dir: &Path,
    ) -> Result<PathBuf, DmgError> {
        validate_component(app_name)?;
        let entries = self
            .vol
            .list_directory("/")
            .map_err(|e| DmgError::Corrupt(format!("APFS list '/': {e}")))?;
        let root_entry = entries
            .into_iter()
            .find(|e| e.kind == EntryKind::Directory && e.name_str().ok() == Some(app_name))
            .ok_or_else(|| DmgError::AppNotFound(app_name.to_string()))?;

        let app_dest = dest_dir.join(app_name);
        if app_dest.exists() {
            fs::remove_dir_all(&app_dest)?;
        }
        self.extract_dir_by_oid(root_entry.oid, &app_dest)?;
        Ok(app_dest)
    }

    fn extract_dir_by_oid(&mut self, dir_oid: u64, dest: &Path) -> Result<(), DmgError> {
        fs::create_dir_all(dest)?;
        let entries = self
            .vol
            .list_directory_by_oid(dir_oid)
            .map_err(|e| DmgError::Corrupt(format!("APFS readdir oid {dir_oid}: {e}")))?;
        for entry in entries {
            let name = entry
                .name_str()
                .map_err(|e| DmgError::Corrupt(format!("APFS entry name: {e}")))?
                .to_string();
            validate_component(&name)?;
            let out_path = dest.join(&name);
            match entry.kind {
                EntryKind::Directory => {
                    self.extract_dir_by_oid(entry.oid, &out_path)?;
                }
                EntryKind::Symlink => {
                    let raw = self.vol.read_file_by_oid(entry.oid).map_err(|e| {
                        DmgError::Corrupt(format!("APFS symlink oid {}: {e}", entry.oid))
                    })?;
                    let trimmed = raw
                        .iter()
                        .position(|&b| b == 0)
                        .map_or(&raw[..], |idx| &raw[..idx]);
                    let target = String::from_utf8_lossy(trimmed).into_owned();
                    #[cfg(unix)]
                    {
                        if !target.is_empty() {
                            std::os::unix::fs::symlink(&target, &out_path)?;
                        }
                    }
                }
                EntryKind::File => {
                    let mut file = File::create(&out_path)?;
                    self.vol
                        .read_file_to_by_oid(entry.oid, &mut file)
                        .map_err(|e| DmgError::Corrupt(format!("APFS read file '{name}': {e}")))?;
                    file.flush()?;
                    #[cfg(unix)]
                    if let Ok(st) = self.vol.stat_by_oid(entry.oid) {
                        use std::os::unix::fs::PermissionsExt;
                        let mode = u32::from(st.mode & 0o777);
                        let mode = if mode == 0 { 0o644 } else { mode };
                        let _ = fs::set_permissions(&out_path, fs::Permissions::from_mode(mode));
                    }
                }
            }
        }
        Ok(())
    }
}

fn validate_component(name: &str) -> Result<(), DmgError> {
    if name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\0') {
        return Err(DmgError::UnsafePath(name.to_string()));
    }
    Ok(())
}

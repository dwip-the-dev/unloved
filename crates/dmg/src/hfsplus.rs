//! Pure-Rust read-only HFS+ (`H+`) and HFSX (`HX`) filesystem reader & extractor.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;

use crate::udif::{read_u32_be, read_u64_be, DiskImage};
use crate::DmgError;

const VOLUME_HEADER_OFFSET: u64 = 1024;
const VOLUME_HEADER_SIZE: usize = 512;

const BT_NODE_LEAF: u8 = 0xFF;
const BT_NODE_HEADER: u8 = 0x01;

const REC_FOLDER: u16 = 0x0001;
const REC_FILE: u16 = 0x0002;

const ROOT_FOLDER_ID: u32 = 2;
const EXTENTS_FILE_ID: u32 = 3;
const CATALOG_FILE_ID: u32 = 4;

const S_IFMT: u16 = 0o170000;
const S_IFLNK: u16 = 0o120000;

/// Metadata summary of an HFS+ / HFSX volume.
#[derive(Debug, Clone, Serialize)]
pub struct HfsVolumeInfo {
    pub format: String,
    pub version: u16,
    pub block_size: u32,
    pub total_blocks: u32,
    pub file_count: u32,
    pub folder_count: u32,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Copy)]
struct Extent {
    start_block: u32,
    block_count: u32,
}

#[derive(Debug, Clone)]
struct ForkData {
    logical_size: u64,
    extents: [Extent; 8],
}

#[derive(Debug, Clone)]
enum CatalogEntry {
    Folder {
        parent_id: u32,
        name: String,
        folder_id: u32,
    },
    File {
        name: String,
        file_id: u32,
        mode: u16,
        data_fork: ForkData,
    },
}

#[derive(Debug, Clone)]
struct BTreeHeader {
    first_leaf_node: u32,
    node_size: usize,
    total_nodes: u32,
}

/// Read-only handle to an HFS+ or HFSX volume inside a `DiskImage`.
pub struct HfsPlusVolume {
    image: DiskImage,
    pub info: HfsVolumeInfo,
    extents_fork: ForkData,
    catalog_fork: ForkData,
    overflow_extents: HashMap<(u32, u32), Vec<Extent>>,
    entries: Vec<CatalogEntry>,
    children_by_parent: HashMap<u32, Vec<usize>>,
}

impl HfsPlusVolume {
    /// Opens and indexes the HFS+ / HFSX catalog from `image`.
    pub fn open(mut image: DiskImage) -> Result<Self, DmgError> {
        let mut hdr = [0u8; VOLUME_HEADER_SIZE];
        image.read_exact_at(VOLUME_HEADER_OFFSET, &mut hdr)?;
        let sig = [hdr[0], hdr[1]];
        let format = match &sig {
            b"H+" => "HFS+",
            b"HX" => "HFSX",
            _ => return Err(DmgError::UnsupportedFilesystem),
        };
        let version = read_u16_be(&hdr, 2);
        let file_count = read_u32_be(&hdr, 32);
        let folder_count = read_u32_be(&hdr, 36);
        let block_size = read_u32_be(&hdr, 40);
        let total_blocks = read_u32_be(&hdr, 44);
        if block_size == 0 || !block_size.is_power_of_two() || block_size < 512 {
            return Err(DmgError::Corrupt(format!(
                "invalid HFS+ block size {block_size}"
            )));
        }

        let extents_fork = parse_fork_data(&hdr[192..272]);
        let catalog_fork = parse_fork_data(&hdr[272..352]);

        let mut vol = Self {
            image,
            info: HfsVolumeInfo {
                format: format.to_string(),
                version,
                block_size,
                total_blocks,
                file_count,
                folder_count,
                label: None,
            },
            extents_fork,
            catalog_fork,
            overflow_extents: HashMap::new(),
            entries: Vec::new(),
            children_by_parent: HashMap::new(),
        };

        vol.load_extents_overflow()?;
        vol.load_catalog()?;

        // The volume label is the folder name whose CNID is `ROOT_FOLDER_ID` (2).
        for entry in &vol.entries {
            if let CatalogEntry::Folder {
                parent_id: 1,
                folder_id: ROOT_FOLDER_ID,
                name,
            } = entry
            {
                if !name.is_empty() {
                    vol.info.label = Some(name.clone());
                }
                break;
            }
        }

        Ok(vol)
    }

    /// Lists all `*.app` bundle directory names at the volume root (sorted).
    #[must_use]
    pub fn list_app_bundles(&self) -> Vec<String> {
        let mut apps = Vec::new();
        if let Some(children) = self.children_by_parent.get(&ROOT_FOLDER_ID) {
            for &idx in children {
                if let CatalogEntry::Folder { name, .. } = &self.entries[idx] {
                    if name.ends_with(".app") && is_safe_entry_name(name) {
                        apps.push(name.clone());
                    }
                }
            }
        }
        apps.sort();
        apps
    }

    /// Extracts the named `.app` bundle (e.g. `"LocalSend.app"`) into `dest_dir/<app_name>`.
    pub fn extract_app_bundle(
        &mut self,
        app_name: &str,
        dest_dir: &Path,
    ) -> Result<PathBuf, DmgError> {
        if !is_safe_entry_name(app_name) {
            return Err(DmgError::UnsafePath(app_name.to_string()));
        }
        let app_folder_id = self
            .children_by_parent
            .get(&ROOT_FOLDER_ID)
            .and_then(|children| {
                children.iter().find_map(|&idx| match &self.entries[idx] {
                    CatalogEntry::Folder {
                        name, folder_id, ..
                    } if name == app_name => Some(*folder_id),
                    _ => None,
                })
            })
            .ok_or_else(|| DmgError::AppNotFound(app_name.to_string()))?;

        let bundle_root = dest_dir.join(app_name);
        fs::create_dir_all(&bundle_root)?;

        let mut stack: Vec<(u32, PathBuf)> = vec![(app_folder_id, bundle_root.clone())];
        let mut visited: HashSet<u32> = HashSet::new();

        while let Some((folder_id, out_dir)) = stack.pop() {
            if !visited.insert(folder_id) {
                return Err(DmgError::Corrupt(format!(
                    "cycle detected in HFS+ catalog at folder CNID {folder_id}"
                )));
            }
            let Some(child_indices) = self.children_by_parent.get(&folder_id).cloned() else {
                continue;
            };
            for idx in child_indices {
                let entry = self.entries[idx].clone();
                match entry {
                    CatalogEntry::Folder {
                        name,
                        folder_id: sub_id,
                        ..
                    } => {
                        if !is_safe_entry_name(&name) {
                            return Err(DmgError::UnsafePath(name));
                        }
                        let sub_dir = out_dir.join(&name);
                        fs::create_dir_all(&sub_dir)?;
                        stack.push((sub_id, sub_dir));
                    }
                    CatalogEntry::File {
                        name,
                        file_id,
                        mode,
                        data_fork,
                        ..
                    } => {
                        if !is_safe_entry_name(&name) {
                            return Err(DmgError::UnsafePath(name));
                        }
                        let out_path = out_dir.join(&name);
                        if (mode & S_IFMT) == S_IFLNK {
                            let target_bytes = self.read_fork_to_vec(file_id, &data_fork)?;
                            let target = String::from_utf8(target_bytes).map_err(|e| {
                                DmgError::Corrupt(format!("invalid UTF-8 symlink target: {e}"))
                            })?;
                            create_safe_symlink(&target, &out_path, &bundle_root)?;
                        } else {
                            self.extract_fork_to_file(file_id, &data_fork, &out_path)?;
                            apply_posix_mode(&out_path, mode);
                        }
                    }
                }
            }
        }

        Ok(bundle_root)
    }

    fn load_extents_overflow(&mut self) -> Result<(), DmgError> {
        let fork = self.extents_fork.clone();
        let Some(hdr) = self.read_btree_header(EXTENTS_FILE_ID, &fork)? else {
            return Ok(());
        };
        let mut node_idx = hdr.first_leaf_node;
        let mut seen = HashSet::new();
        while node_idx != 0 && node_idx < hdr.total_nodes {
            if !seen.insert(node_idx) {
                break;
            }
            let node = self.read_fork_range(
                EXTENTS_FILE_ID,
                &fork,
                u64::from(node_idx) * hdr.node_size as u64,
                hdr.node_size,
            )?;
            let next_leaf = read_u32_be(&node, 0);
            let kind = node[8];
            let num_records = read_u16_be(&node, 10) as usize;
            if kind == BT_NODE_LEAF {
                for i in 0..num_records {
                    let Some((start, end)) = record_slice(&node, hdr.node_size, i) else {
                        continue;
                    };
                    if end - start < 12 {
                        continue;
                    }
                    let key_len = read_u16_be(&node, start) as usize;
                    let fork_type = node[start + 2];
                    if fork_type != 0 {
                        // Ignore resource forks.
                        continue;
                    }
                    let file_id = read_u32_be(&node, start + 4);
                    let start_block = read_u32_be(&node, start + 8);
                    let data_off = start + align_even(2 + key_len);
                    if data_off + 64 > end {
                        continue;
                    }
                    let exts = parse_extents(&node[data_off..data_off + 64]);
                    let list: Vec<Extent> =
                        exts.into_iter().filter(|e| e.block_count > 0).collect();
                    if !list.is_empty() {
                        self.overflow_extents.insert((file_id, start_block), list);
                    }
                }
            }
            node_idx = next_leaf;
        }
        Ok(())
    }

    fn load_catalog(&mut self) -> Result<(), DmgError> {
        let fork = self.catalog_fork.clone();
        let hdr = self
            .read_btree_header(CATALOG_FILE_ID, &fork)?
            .ok_or_else(|| DmgError::Corrupt("HFS+ catalog B-tree header missing".into()))?;

        let mut node_idx = hdr.first_leaf_node;
        let mut seen = HashSet::new();
        while node_idx != 0 && node_idx < hdr.total_nodes {
            if !seen.insert(node_idx) {
                return Err(DmgError::Corrupt("cycle in HFS+ catalog leaf chain".into()));
            }
            let node = self.read_fork_range(
                CATALOG_FILE_ID,
                &fork,
                u64::from(node_idx) * hdr.node_size as u64,
                hdr.node_size,
            )?;
            let next_leaf = read_u32_be(&node, 0);
            let kind = node[8];
            let num_records = read_u16_be(&node, 10) as usize;
            if kind != BT_NODE_LEAF {
                return Err(DmgError::Corrupt(format!(
                    "expected HFS+ catalog leaf node, got kind 0x{kind:02x}"
                )));
            }
            for i in 0..num_records {
                let Some((start, end)) = record_slice(&node, hdr.node_size, i) else {
                    continue;
                };
                if end - start < 8 {
                    continue;
                }
                let key_len = read_u16_be(&node, start) as usize;
                let parent_id = read_u32_be(&node, start + 2);
                let name_units = read_u16_be(&node, start + 6) as usize;
                let name_start = start + 8;
                let name_end = name_start + name_units * 2;
                if name_end > end {
                    continue;
                }
                let name = decode_utf16be(&node[name_start..name_end]);
                let data_off = start + align_even(2 + key_len);
                if data_off + 2 > end {
                    continue;
                }
                let rec_type = read_u16_be(&node, data_off);
                match rec_type {
                    REC_FOLDER if data_off + 12 <= end => {
                        let folder_id = read_u32_be(&node, data_off + 8);
                        let entry_idx = self.entries.len();
                        self.entries.push(CatalogEntry::Folder {
                            parent_id,
                            name,
                            folder_id,
                        });
                        self.children_by_parent
                            .entry(parent_id)
                            .or_default()
                            .push(entry_idx);
                    }
                    REC_FILE if data_off + 168 <= end => {
                        let file_id = read_u32_be(&node, data_off + 8);
                        let mode = read_u16_be(&node, data_off + 42);
                        let data_fork = parse_fork_data(&node[data_off + 88..data_off + 168]);
                        let entry_idx = self.entries.len();
                        self.entries.push(CatalogEntry::File {
                            name,
                            file_id,
                            mode,
                            data_fork,
                        });
                        self.children_by_parent
                            .entry(parent_id)
                            .or_default()
                            .push(entry_idx);
                    }
                    _ => {
                        // Thread records or metadata records are not needed for extraction.
                    }
                }
            }
            node_idx = next_leaf;
        }
        Ok(())
    }

    fn read_btree_header(
        &mut self,
        file_id: u32,
        fork: &ForkData,
    ) -> Result<Option<BTreeHeader>, DmgError> {
        if fork.logical_size < 512 {
            return Ok(None);
        }
        let node0 = self.read_fork_range(file_id, fork, 0, 512)?;
        if node0[8] != BT_NODE_HEADER {
            return Ok(None);
        }
        let first_leaf_node = read_u32_be(&node0, 14 + 10);
        let node_size = read_u16_be(&node0, 14 + 18) as usize;
        let total_nodes = read_u32_be(&node0, 14 + 22);
        if node_size < 512 || !node_size.is_power_of_two() || node_size > 65536 {
            return Err(DmgError::Corrupt(format!(
                "invalid B-tree node size {node_size}"
            )));
        }
        Ok(Some(BTreeHeader {
            first_leaf_node,
            node_size,
            total_nodes,
        }))
    }

    fn collect_extents(&self, file_id: u32, fork: &ForkData) -> Vec<Extent> {
        let mut all = Vec::new();
        let mut next_logical_block = 0u32;
        for ext in fork.extents {
            if ext.block_count == 0 {
                break;
            }
            all.push(ext);
            next_logical_block = next_logical_block.saturating_add(ext.block_count);
        }
        let block_size = u64::from(self.info.block_size);
        let total_needed = fork.logical_size.div_ceil(block_size);
        while u64::from(next_logical_block) < total_needed {
            let Some(more) = self.overflow_extents.get(&(file_id, next_logical_block)) else {
                break;
            };
            let before = next_logical_block;
            for &ext in more {
                if ext.block_count == 0 {
                    break;
                }
                all.push(ext);
                next_logical_block = next_logical_block.saturating_add(ext.block_count);
            }
            if next_logical_block == before {
                break;
            }
        }
        all
    }

    fn read_fork_range(
        &mut self,
        file_id: u32,
        fork: &ForkData,
        offset: u64,
        len: usize,
    ) -> Result<Vec<u8>, DmgError> {
        let mut out = vec![0u8; len];
        let block_size = u64::from(self.info.block_size);
        let extents = self.collect_extents(file_id, fork);

        let mut written = 0usize;
        let mut target_off = offset;
        let mut remaining = len;

        let mut logical_pos = 0u64;
        for ext in extents {
            let ext_bytes = match u64::from(ext.block_count).checked_mul(block_size) {
                Some(v) if v > 0 => v,
                _ => return Err(DmgError::Corrupt("invalid HFS+ extent size".into())),
            };
            let ext_end = match logical_pos.checked_add(ext_bytes) {
                Some(v) => v,
                None => return Err(DmgError::Corrupt("HFS+ extent range overflow".into())),
            };
            if target_off >= ext_end {
                // Guard against overlapping/out-of-order extents.
                if ext_end < logical_pos {
                    return Err(DmgError::Corrupt("HFS+ extent overlap".into()));
                }
                logical_pos = ext_end;
                continue;
            }
            if target_off < logical_pos {
                return Err(DmgError::Corrupt("HFS+ extent overlap or underflow".into()));
            }
            let in_ext = target_off - logical_pos;
            if in_ext >= ext_bytes {
                return Err(DmgError::Corrupt("HFS+ extent underflow".into()));
            }
            let avail = (ext_bytes - in_ext) as usize;
            let take = remaining.min(avail);
            let phys = match u64::from(ext.start_block).checked_mul(block_size) {
                Some(v) => match v.checked_add(in_ext) {
                    Some(p) => p,
                    None => return Err(DmgError::Corrupt("HFS+ physical offset overflow".into())),
                },
                None => return Err(DmgError::Corrupt("HFS+ physical offset overflow".into())),
            };
            // Contain reads within the underlying image; read_exact_at validates bounds.
            self.image
                .read_exact_at(phys, &mut out[written..written + take])?;
            written += take;
            target_off += take as u64;
            remaining -= take;
            if remaining == 0 {
                return Ok(out);
            }
            logical_pos = ext_end;
        }
        Err(DmgError::Corrupt(format!(
            "HFS+ fork for CNID {file_id} ended early at offset {target_off}"
        )))
    }

    fn read_fork_to_vec(&mut self, file_id: u32, fork: &ForkData) -> Result<Vec<u8>, DmgError> {
        if fork.logical_size > 16 * 1024 * 1024 {
            return Err(DmgError::Corrupt("HFS+ symlink target too large".into()));
        }
        if fork.logical_size == 0 {
            return Ok(Vec::new());
        }
        self.read_fork_range(file_id, fork, 0, fork.logical_size as usize)
    }

    fn extract_fork_to_file(
        &mut self,
        file_id: u32,
        fork: &ForkData,
        out_path: &Path,
    ) -> Result<(), DmgError> {
        let mut file = File::create(out_path)?;
        if fork.logical_size == 0 {
            return Ok(());
        }
        let block_size = u64::from(self.info.block_size);
        let extents = self.collect_extents(file_id, fork);
        let mut remaining = fork.logical_size;
        let mut chunk = vec![0u8; 64 * 1024];

        for ext in extents {
            let mut ext_pos = u64::from(ext.start_block) * block_size;
            let mut ext_left = (u64::from(ext.block_count) * block_size).min(remaining);
            while ext_left > 0 {
                let take = (ext_left as usize).min(chunk.len());
                self.image.read_exact_at(ext_pos, &mut chunk[..take])?;
                file.write_all(&chunk[..take])?;
                ext_pos += take as u64;
                ext_left -= take as u64;
                remaining -= take as u64;
            }
            if remaining == 0 {
                return Ok(());
            }
        }
        Err(DmgError::Corrupt(format!(
            "HFS+ file CNID {file_id} truncated ({remaining} bytes missing)"
        )))
    }
}

fn parse_fork_data(raw: &[u8]) -> ForkData {
    ForkData {
        logical_size: read_u64_be(raw, 0),
        extents: parse_extents(&raw[16..80]),
    }
}

fn parse_extents(raw: &[u8]) -> [Extent; 8] {
    let mut out = [Extent {
        start_block: 0,
        block_count: 0,
    }; 8];
    for (i, slot) in out.iter_mut().enumerate() {
        slot.start_block = read_u32_be(raw, i * 8);
        slot.block_count = read_u32_be(raw, i * 8 + 4);
    }
    out
}

fn record_slice(node: &[u8], node_size: usize, index: usize) -> Option<(usize, usize)> {
    let start_off_pos = node_size.checked_sub((index + 1) * 2)?;
    let end_off_pos = node_size.checked_sub((index + 2) * 2)?;
    let start = read_u16_be(node, start_off_pos) as usize;
    let end = read_u16_be(node, end_off_pos) as usize;
    if start < end && end <= node_size {
        Some((start, end))
    } else {
        None
    }
}

fn decode_utf16be(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

fn is_safe_entry_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains('/')
        && !name.contains('\0')
        && !name.starts_with("\0\0\0\0")
}

fn create_safe_symlink(target: &str, link_path: &Path, bundle_root: &Path) -> Result<(), DmgError> {
    if target.is_empty() || target.contains('\0') {
        return Err(DmgError::UnsafePath(target.to_string()));
    }
    let target_path = Path::new(target);
    if target_path.is_absolute() {
        return Err(DmgError::UnsafePath(target.to_string()));
    }
    // Validate relative symlink does not escape `bundle_root`.
    let mut normalized = link_path.parent().unwrap_or(bundle_root).to_path_buf();
    for comp in target_path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() || !normalized.starts_with(bundle_root) {
                    return Err(DmgError::UnsafePath(target.to_string()));
                }
            }
            Component::Normal(c) => normalized.push(c),
            _ => return Err(DmgError::UnsafePath(target.to_string())),
        }
    }
    if link_path.symlink_metadata().is_ok() {
        let _ = fs::remove_file(link_path);
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link_path)?;
    #[cfg(not(unix))]
    {
        let _ = target;
        return Err(DmgError::Corrupt("symlinks require Unix host".into()));
    }
    Ok(())
}

fn apply_posix_mode(path: &Path, mode: u16) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = u32::from(mode & 0o777);
        if perms != 0 {
            let _ = fs::set_permissions(path, fs::Permissions::from_mode(perms));
        }
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
}

#[inline]
fn read_u16_be(b: &[u8], off: usize) -> u16 {
    u16::from_be_bytes([b[off], b[off + 1]])
}

#[inline]
fn align_even(n: usize) -> usize {
    (n + 1) & !1
}

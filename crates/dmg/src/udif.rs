//! UDIF (`koly` / `blkx` / `mish`) DMG container parser and chunk-cached reader.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use flate2::read::ZlibDecoder;
use quick_xml::events::Event;
use quick_xml::Reader;
use serde::Serialize;

use crate::DmgError;

const KOLY_SIZE: usize = 512;
const MISH_HEADER_SIZE: usize = 204;
const RUN_ENTRY_SIZE: usize = 40;
const SECTOR_SIZE: u64 = 512;
const MAX_CACHED_RUNS: usize = 16;

// UDIF `mish` chunk compression types.
pub const BLOCK_ZERO: u32 = 0x0000_0000;
pub const BLOCK_RAW: u32 = 0x0000_0001;
pub const BLOCK_IGNORE: u32 = 0x0000_0002;
pub const BLOCK_ADC: u32 = 0x8000_0004;
pub const BLOCK_ZLIB: u32 = 0x8000_0005;
pub const BLOCK_BZIP2: u32 = 0x8000_0006;
pub const BLOCK_LZFSE: u32 = 0x8000_0007;
pub const BLOCK_LZMA: u32 = 0x8000_0008;
pub const BLOCK_COMMENT: u32 = 0x7fff_fffe;
pub const BLOCK_END: u32 = 0xffff_ffff;

/// Human-readable codec label for a UDIF `mish` block type.
#[must_use]
pub fn block_type_name(block_type: u32) -> &'static str {
    match block_type {
        BLOCK_ZERO => "zero",
        BLOCK_RAW => "raw",
        BLOCK_IGNORE => "ignore",
        BLOCK_ADC => "adc",
        BLOCK_ZLIB => "zlib",
        BLOCK_BZIP2 => "bzip2",
        BLOCK_LZFSE => "lzfse",
        BLOCK_LZMA => "lzma",
        BLOCK_COMMENT => "comment",
        BLOCK_END => "end",
        _ => "unknown",
    }
}

/// Parsed 512-byte UDIF `koly` trailer located at the end of a `.dmg` file.
#[derive(Debug, Clone, Serialize)]
pub struct KolyTrailer {
    pub version: u32,
    pub header_size: u32,
    pub flags: u32,
    pub data_fork_offset: u64,
    pub data_fork_length: u64,
    pub xml_offset: u64,
    pub xml_length: u64,
    pub sector_count: u64,
}

/// Single extent run inside a `mish` table.
#[derive(Debug, Clone)]
pub struct BlockRun {
    pub block_type: u32,
    pub sector_number: u64,
    pub sector_count: u64,
    pub compressed_offset: u64,
    pub compressed_length: u64,
}

/// Decoded partition entry from the UDIF XML plist `resource-fork.blkx` array.
#[derive(Debug, Clone)]
pub struct UdifPartition {
    pub id: i64,
    pub name: String,
    pub first_sector: u64,
    pub sector_count: u64,
    pub data_offset: u64,
    pub runs: Vec<BlockRun>,
}

impl UdifPartition {
    /// Logical byte size of the uncompressed partition.
    #[must_use]
    pub fn byte_len(&self) -> u64 {
        self.sector_count.saturating_mul(SECTOR_SIZE)
    }

    /// Unique compression codecs referenced by this partition's data runs.
    #[must_use]
    pub fn codecs(&self) -> Vec<String> {
        let mut out = Vec::new();
        for run in &self.runs {
            if matches!(run.block_type, BLOCK_END | BLOCK_COMMENT) {
                continue;
            }
            let name = block_type_name(run.block_type).to_string();
            if !out.contains(&name) {
                out.push(name);
            }
        }
        out
    }

    /// Returns `true` if this partition's name indicates HFS+ or HFSX.
    #[must_use]
    pub fn is_hfs_candidate(&self) -> bool {
        let lower = self.name.to_ascii_lowercase();
        lower.contains("apple_hfs") || lower.contains("apple_hfsx") || lower.contains("hfs+")
    }

    /// Returns `true` if this partition's name indicates APFS.
    #[must_use]
    pub fn is_apfs_candidate(&self) -> bool {
        self.name.to_ascii_lowercase().contains("apple_apfs")
    }
}

/// Random-access reader over a single UDIF partition or raw image file.
pub struct DiskImage {
    file: File,
    base_offset: u64,
    length: u64,
    runs: Vec<BlockRun>,
    raw_mode: bool,
    pos: u64,
    cache: VecDeque<(usize, Vec<u8>)>,
}

impl DiskImage {
    /// Opens a UDIF partition backed by the underlying `.dmg` file handle.
    pub fn from_partition(file: File, trailer: &KolyTrailer, partition: &UdifPartition) -> Self {
        let base_offset = trailer
            .data_fork_offset
            .saturating_add(partition.data_offset);
        let length = partition.byte_len();
        let runs = partition
            .runs
            .iter()
            .filter(|r| !matches!(r.block_type, BLOCK_END | BLOCK_COMMENT) && r.sector_count > 0)
            .cloned()
            .collect();
        Self {
            file,
            base_offset,
            length,
            runs,
            raw_mode: false,
            pos: 0,
            cache: VecDeque::with_capacity(MAX_CACHED_RUNS),
        }
    }

    /// Opens a raw uncompressed disk image (no `koly` trailer).
    pub fn from_raw(file: File, length: u64) -> Self {
        Self {
            file,
            base_offset: 0,
            length,
            runs: Vec::new(),
            raw_mode: true,
            pos: 0,
            cache: VecDeque::new(),
        }
    }

    /// Logical size of the image in bytes.
    #[must_use]
    pub fn len(&self) -> u64 {
        self.length
    }

    /// Returns `true` if the image has zero logical bytes.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    /// Reads exact bytes starting at logical byte `offset`.
    pub fn read_exact_at(&mut self, mut offset: u64, mut dst: &mut [u8]) -> Result<(), DmgError> {
        let end = offset
            .checked_add(dst.len() as u64)
            .ok_or(DmgError::OutOfBounds {
                offset,
                len: dst.len(),
                size: self.length,
            })?;
        if end > self.length {
            return Err(DmgError::OutOfBounds {
                offset,
                len: dst.len(),
                size: self.length,
            });
        }
        if self.raw_mode {
            self.file.seek(SeekFrom::Start(self.base_offset + offset))?;
            self.file.read_exact(dst)?;
            return Ok(());
        }

        while !dst.is_empty() {
            let sector = offset / SECTOR_SIZE;
            let run_idx = self.find_run(sector).ok_or(DmgError::OutOfBounds {
                offset,
                len: dst.len(),
                size: self.length,
            })?;
            let run_start_byte = self.runs[run_idx].sector_number * SECTOR_SIZE;
            let run_len_byte = self.runs[run_idx].sector_count * SECTOR_SIZE;
            let in_run_off = (offset - run_start_byte) as usize;
            let avail = (run_len_byte as usize).saturating_sub(in_run_off);
            let take = dst.len().min(avail);
            if take == 0 {
                return Err(DmgError::OutOfBounds {
                    offset,
                    len: dst.len(),
                    size: self.length,
                });
            }

            let block_type = self.runs[run_idx].block_type;
            if matches!(block_type, BLOCK_ZERO | BLOCK_IGNORE) {
                dst[..take].fill(0);
            } else {
                let data = self.load_run(run_idx)?;
                if in_run_off + take > data.len() {
                    return Err(DmgError::Corrupt(format!(
                        "decompressed UDIF run {run_idx} too short ({} < {})",
                        data.len(),
                        in_run_off + take
                    )));
                }
                dst[..take].copy_from_slice(&data[in_run_off..in_run_off + take]);
            }

            offset += take as u64;
            dst = &mut dst[take..];
        }
        Ok(())
    }

    fn find_run(&self, sector: u64) -> Option<usize> {
        let mut lo = 0usize;
        let mut hi = self.runs.len();
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let run = &self.runs[mid];
            if sector < run.sector_number {
                hi = mid;
            } else if sector >= run.sector_number.saturating_add(run.sector_count) {
                lo = mid + 1;
            } else {
                return Some(mid);
            }
        }
        None
    }

    fn load_run(&mut self, run_idx: usize) -> Result<&[u8], DmgError> {
        if let Some(pos) = self.cache.iter().position(|(idx, _)| *idx == run_idx) {
            if pos + 1 != self.cache.len() {
                if let Some(entry) = self.cache.remove(pos) {
                    self.cache.push_back(entry);
                }
            }
            return Ok(&self.cache.back().expect("just pushed").1);
        }

        let run = self.runs[run_idx].clone();
        let expected_len = run
            .sector_count
            .checked_mul(SECTOR_SIZE)
            .ok_or_else(|| DmgError::Corrupt("UDIF run size overflow".into()))?
            as usize;
        // Safety cap against maliciously crafted runs claiming terabytes per chunk.
        if expected_len > 128 * 1024 * 1024 {
            return Err(DmgError::Corrupt(format!(
                "UDIF run exceeds 128 MiB limit ({expected_len} bytes)"
            )));
        }

        let comp_pos = self
            .base_offset
            .checked_add(run.compressed_offset)
            .ok_or_else(|| DmgError::Corrupt("UDIF compressed offset overflow".into()))?;
        let comp_len = run.compressed_length as usize;
        if comp_len > 128 * 1024 * 1024 {
            return Err(DmgError::Corrupt(format!(
                "UDIF compressed chunk exceeds 128 MiB limit ({comp_len} bytes)"
            )));
        }

        let decompressed = match run.block_type {
            BLOCK_RAW => {
                let mut buf = vec![0u8; expected_len];
                self.file.seek(SeekFrom::Start(comp_pos))?;
                let to_read = comp_len.min(expected_len);
                self.file.read_exact(&mut buf[..to_read])?;
                buf
            }
            BLOCK_ZLIB => {
                let mut comp = vec![0u8; comp_len];
                self.file.seek(SeekFrom::Start(comp_pos))?;
                self.file.read_exact(&mut comp)?;
                let dec = ZlibDecoder::new(&comp[..]);
                let mut out = Vec::with_capacity(expected_len);
                // Cap expansion to the expected run size (+1 to detect overflow).
                let mut limited = dec.take(expected_len as u64 + 1);
                limited.read_to_end(&mut out).map_err(|e| {
                    DmgError::Corrupt(format!("zlib decompression failed in run {run_idx}: {e}"))
                })?;
                if out.len() != expected_len {
                    return Err(DmgError::Corrupt(format!(
                        "zlib decompression size mismatch in run {run_idx}: got {} expected {}",
                        out.len(),
                        expected_len
                    )));
                }
                out
            }
            BLOCK_LZFSE => {
                let mut comp = vec![0u8; comp_len];
                self.file.seek(SeekFrom::Start(comp_pos))?;
                self.file.read_exact(&mut comp)?;
                let mut out = Vec::with_capacity(expected_len);
                lzfse_rust::decode_bytes(&comp, &mut out).map_err(|e| {
                    DmgError::Corrupt(format!("lzfse decompression failed in run {run_idx}: {e}"))
                })?;
                if out.len() != expected_len {
                    return Err(DmgError::Corrupt(format!(
                        "lzfse decompression size mismatch in run {run_idx}: got {} expected {}",
                        out.len(),
                        expected_len
                    )));
                }
                out
            }
            other => {
                return Err(DmgError::UnsupportedCompression(
                    block_type_name(other).to_string(),
                    other,
                ));
            }
        };

        if self.cache.len() >= MAX_CACHED_RUNS {
            self.cache.pop_front();
        }
        self.cache.push_back((run_idx, decompressed));
        Ok(&self.cache.back().expect("just pushed").1)
    }
}

impl Read for DiskImage {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.pos >= self.length || buf.is_empty() {
            return Ok(0);
        }
        let avail = (self.length - self.pos) as usize;
        let to_read = buf.len().min(avail);
        self.read_exact_at(self.pos, &mut buf[..to_read])
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        self.pos += to_read as u64;
        Ok(to_read)
    }
}

impl Seek for DiskImage {
    fn seek(&mut self, style: SeekFrom) -> std::io::Result<u64> {
        let next: i128 = match style {
            SeekFrom::Start(off) => i128::from(off),
            SeekFrom::Current(delta) => i128::from(self.pos) + i128::from(delta),
            SeekFrom::End(delta) => i128::from(self.length) + i128::from(delta),
        };
        if next < 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "seek before start of disk image",
            ));
        }
        self.pos = next as u64;
        Ok(self.pos)
    }
}

/// Checks whether a file ends with a valid UDIF `koly` trailer.
pub fn has_koly_trailer(path: &Path) -> bool {
    let Ok(mut f) = File::open(path) else {
        return false;
    };
    let Ok(len) = f.seek(SeekFrom::End(0)) else {
        return false;
    };
    if len < KOLY_SIZE as u64 {
        return false;
    }
    if f.seek(SeekFrom::End(-(KOLY_SIZE as i64))).is_err() {
        return false;
    }
    let mut sig = [0u8; 4];
    f.read_exact(&mut sig).is_ok() && sig == *b"koly"
}

/// Parses the UDIF `koly` trailer and XML plist `blkx` partition table.
pub fn parse_udif(path: &Path) -> Result<(KolyTrailer, Vec<UdifPartition>), DmgError> {
    let mut file = File::open(path)?;
    let file_len = file.seek(SeekFrom::End(0))?;
    if file_len < KOLY_SIZE as u64 {
        return Err(DmgError::NotUdif);
    }

    file.seek(SeekFrom::End(-(KOLY_SIZE as i64)))?;
    let mut koly = [0u8; KOLY_SIZE];
    file.read_exact(&mut koly)?;
    if &koly[0..4] != b"koly" {
        return Err(DmgError::NotUdif);
    }

    let trailer = KolyTrailer {
        version: read_u32_be(&koly, 4),
        header_size: read_u32_be(&koly, 8),
        flags: read_u32_be(&koly, 12),
        data_fork_offset: read_u64_be(&koly, 24),
        data_fork_length: read_u64_be(&koly, 32),
        xml_offset: read_u64_be(&koly, 216),
        xml_length: read_u64_be(&koly, 224),
        sector_count: read_u64_be(&koly, 492),
    };

    if trailer.xml_length == 0
        || trailer.xml_length > 64 * 1024 * 1024
        || trailer.xml_offset.saturating_add(trailer.xml_length) > file_len
    {
        return Err(DmgError::Corrupt(
            "invalid UDIF XML plist offset/length".into(),
        ));
    }

    file.seek(SeekFrom::Start(trailer.xml_offset))?;
    let mut xml = vec![0u8; trailer.xml_length as usize];
    file.read_exact(&mut xml)?;

    let partitions = parse_blkx_plist(&xml)?;
    Ok((trailer, partitions))
}

fn parse_blkx_plist(xml: &[u8]) -> Result<Vec<UdifPartition>, DmgError> {
    let mut reader = Reader::from_reader(xml);
    reader.config_mut().trim_text(true);

    let mut stack: Vec<String> = Vec::new();
    let mut current_key: Option<String> = None;
    let mut in_blkx_array = false;
    let mut blkx_depth = 0usize;

    let mut part_id: i64 = 0;
    let mut part_name = String::new();
    let mut part_data: Option<Vec<u8>> = None;
    let mut partitions = Vec::new();

    let mut buf = Vec::new();
    let mut text_buf = String::new();
    let mut collecting_tag: Option<String> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                if in_blkx_array && tag == "dict" && stack.len() == blkx_depth {
                    part_id = 0;
                    part_name.clear();
                    part_data = None;
                }
                if matches!(tag.as_str(), "key" | "string" | "data" | "integer") {
                    collecting_tag = Some(tag.clone());
                    text_buf.clear();
                }
                stack.push(tag);
            }
            Ok(Event::Text(e)) => {
                if collecting_tag.is_some() {
                    let decoded = e.decode().unwrap_or_default();
                    match quick_xml::escape::unescape(&decoded) {
                        Ok(unescaped) => text_buf.push_str(&unescaped),
                        Err(_) => text_buf.push_str(&decoded),
                    }
                }
            }
            Ok(Event::End(e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                if collecting_tag.as_deref() == Some(tag.as_str()) {
                    collecting_tag = None;
                    if tag == "key" {
                        let k = text_buf.trim().to_string();
                        if !in_blkx_array && k == "blkx" {
                            // Next <array> is the blkx partition list.
                            current_key = Some(k);
                        } else {
                            current_key = Some(k);
                        }
                    } else if in_blkx_array && stack.len() == blkx_depth + 2 {
                        match (current_key.as_deref(), tag.as_str()) {
                            (Some("ID"), "string") | (Some("ID"), "integer") => {
                                part_id = text_buf.trim().parse().unwrap_or(0);
                            }
                            (Some("Name"), "string") => {
                                part_name = text_buf.clone();
                            }
                            (Some("Data"), "data") => {
                                part_data = Some(decode_base64(&text_buf)?);
                            }
                            _ => {}
                        }
                        current_key = None;
                    }
                }

                if tag == "array" && in_blkx_array && stack.len() == blkx_depth {
                    in_blkx_array = false;
                } else if tag == "dict" && in_blkx_array && stack.len() == blkx_depth + 1 {
                    if let Some(raw_mish) = part_data.take() {
                        partitions.push(parse_mish(part_id, part_name.clone(), &raw_mish)?);
                    }
                }

                stack.pop();
                if !in_blkx_array && current_key.as_deref() == Some("blkx") {
                    // Handled when next <array> starts; keep current_key.
                    let _ = tag;
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(DmgError::Corrupt(format!("invalid UDIF XML plist: {e}"))),
            _ => {}
        }
        // Detect entering `<key>blkx</key><array>`.
        if !in_blkx_array
            && current_key.as_deref() == Some("blkx")
            && stack.last().map(String::as_str) == Some("array")
        {
            in_blkx_array = true;
            blkx_depth = stack.len();
            current_key = None;
        }
        buf.clear();
    }

    Ok(partitions)
}

fn parse_mish(id: i64, name: String, data: &[u8]) -> Result<UdifPartition, DmgError> {
    if data.len() < MISH_HEADER_SIZE || &data[0..4] != b"mish" {
        return Err(DmgError::Corrupt(format!(
            "partition '{name}' has invalid mish header"
        )));
    }
    let first_sector = read_u64_be(data, 8);
    let sector_count = read_u64_be(data, 16);
    let data_offset = read_u64_be(data, 24);
    let num_runs = read_u32_be(data, 200) as usize;

    let needed =
        MISH_HEADER_SIZE
            .checked_add(num_runs.checked_mul(RUN_ENTRY_SIZE).ok_or_else(|| {
                DmgError::Corrupt(format!("partition '{name}' run count overflow"))
            })?)
            .ok_or_else(|| DmgError::Corrupt(format!("partition '{name}' mish size overflow")))?;
    if needed > data.len() {
        return Err(DmgError::Corrupt(format!(
            "partition '{name}' mish truncated ({} < {needed})",
            data.len()
        )));
    }

    let mut runs = Vec::with_capacity(num_runs);
    for i in 0..num_runs {
        let base = MISH_HEADER_SIZE + i * RUN_ENTRY_SIZE;
        runs.push(BlockRun {
            block_type: read_u32_be(data, base),
            sector_number: read_u64_be(data, base + 8),
            sector_count: read_u64_be(data, base + 16),
            compressed_offset: read_u64_be(data, base + 24),
            compressed_length: read_u64_be(data, base + 32),
        });
    }

    Ok(UdifPartition {
        id,
        name,
        first_sector,
        sector_count,
        data_offset,
        runs,
    })
}

/// Minimal RFC 4648 base64 decoder that ignores ASCII whitespace.
pub(crate) fn decode_base64(input: &str) -> Result<Vec<u8>, DmgError> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u32;

    for b in input.bytes() {
        let val = match b {
            b'A'..=b'Z' => (b - b'A') as u32,
            b'a'..=b'z' => (b - b'a' + 26) as u32,
            b'0'..=b'9' => (b - b'0' + 52) as u32,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b' ' | b'\t' | b'\r' | b'\n' => continue,
            _ => {
                return Err(DmgError::Corrupt(format!(
                    "invalid base64 byte 0x{b:02x} in blkx Data"
                )));
            }
        };
        buf = (buf << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

#[inline]
pub(crate) fn read_u32_be(b: &[u8], off: usize) -> u32 {
    u32::from_be_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

#[inline]
pub(crate) fn read_u64_be(b: &[u8], off: usize) -> u64 {
    u64::from_be_bytes([
        b[off],
        b[off + 1],
        b[off + 2],
        b[off + 3],
        b[off + 4],
        b[off + 5],
        b[off + 6],
        b[off + 7],
    ])
}

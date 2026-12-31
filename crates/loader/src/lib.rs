//! Mach-O executable segment mapper for Unloved.
//!
//! Consumes validated `MachOImage` structures from `unloved-macho` and maps
//! loadable segments into a contiguous virtual memory region on Linux.

use std::ptr;
use std::sync::{Arc, Mutex};

use thiserror::Error;
use tracing::debug;
use unloved_macho::{Architecture, Endianness, FileType, MachOImage, SegmentInfo};

const VM_PROT_READ: u32 = 0x1;
const VM_PROT_WRITE: u32 = 0x2;
const VM_PROT_EXECUTE: u32 = 0x4;

/// Errors produced by the executable loader.
#[derive(Debug, Error)]
pub enum LoaderError {
    #[error("unsupported target architecture: {0} (x86_64 required)")]
    UnsupportedArchitecture(Architecture),

    #[error("unsupported Mach-O format: {0}")]
    UnsupportedFormat(&'static str),

    #[error("invalid or non-executable Mach-O image: {0}")]
    InvalidImage(String),

    #[error("out-of-bounds segment or address 0x{0:x}")]
    AddressOutOfBounds(u64),

    #[error("host memory mapping failed: {0}")]
    MmapFailed(std::io::Error),
}

/// A single mapped Mach-O segment within a [`MappedImage`].
#[derive(Debug, Clone)]
pub struct MappedSegment {
    pub name: String,
    pub preferred_vmaddr: u64,
    pub vmsize: u64,
    pub host_addr: usize,
    pub initprot: u32,
    pub maxprot: u32,
}

/// A contiguous virtual memory reservation (`PROT_NONE`) used to place the main
/// executable and all guest dylibs within one bounding range for Syscall User Dispatch.
pub struct GuestArena {
    base_ptr: *mut u8,
    total_len: usize,
    next_offset: Mutex<usize>,
}

// SAFETY: `base_ptr` is an owned `mmap` reservation synchronized via `next_offset` mutex.
unsafe impl Send for GuestArena {}
// SAFETY: `base_ptr` is an owned `mmap` reservation synchronized via `next_offset` mutex.
unsafe impl Sync for GuestArena {}

impl GuestArena {
    /// Reserves `total_len` bytes of contiguous virtual address space (`PROT_NONE`).
    pub fn reserve(total_len: usize) -> Result<Arc<Self>, LoaderError> {
        let page_size = host_page_size();
        let aligned = align_up(total_len.max(page_size), page_size);
        // SAFETY: Anonymous `PROT_NONE` reservation released in `Drop`.
        let raw = unsafe {
            libc::mmap(
                ptr::null_mut(),
                aligned,
                libc::PROT_NONE,
                libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
                -1,
                0,
            )
        };
        if raw == libc::MAP_FAILED {
            return Err(LoaderError::MmapFailed(std::io::Error::last_os_error()));
        }
        Ok(Arc::new(Self {
            base_ptr: raw.cast(),
            total_len: aligned,
            next_offset: Mutex::new(0),
        }))
    }

    /// Allocates a page-aligned RW sub-region inside the arena.
    fn alloc_slice(&self, len: usize) -> Result<*mut u8, LoaderError> {
        let page_size = host_page_size();
        let aligned = align_up(len.max(page_size), page_size);
        let mut cur = self
            .next_offset
            .lock()
            .map_err(|_| LoaderError::InvalidImage("arena mutex poisoned".into()))?;
        let end = cur
            .checked_add(aligned)
            .filter(|&e| e <= self.total_len)
            .ok_or_else(|| LoaderError::InvalidImage("guest arena exhausted".into()))?;
        // SAFETY: `(*cur)..end` lies inside the reserved `mmap` block.
        let target_ptr = unsafe { self.base_ptr.add(*cur) };
        let mapped = unsafe {
            libc::mmap(
                target_ptr.cast(),
                aligned,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_PRIVATE | libc::MAP_ANONYMOUS | libc::MAP_FIXED,
                -1,
                0,
            )
        };
        if mapped == libc::MAP_FAILED {
            return Err(LoaderError::MmapFailed(std::io::Error::last_os_error()));
        }
        *cur = end;
        Ok(mapped.cast())
    }

    #[must_use]
    pub fn base_addr(&self) -> usize {
        self.base_ptr as usize
    }

    #[must_use]
    pub fn total_len(&self) -> usize {
        self.total_len
    }
}

impl Drop for GuestArena {
    fn drop(&mut self) {
        if !self.base_ptr.is_null() && self.total_len > 0 {
            // SAFETY: Releases the entire reserved arena.
            unsafe {
                libc::munmap(self.base_ptr.cast(), self.total_len);
            }
        }
    }
}

/// A mapped Mach-O executable image in host virtual memory.
///
/// The underlying `mmap` allocation is automatically unmapped on [`Drop`] (or
/// when its owning [`GuestArena`] drops).
pub struct MappedImage {
    arena: Option<Arc<GuestArena>>,
    base_ptr: *mut u8,
    mapped_len: usize,
    preferred_base: u64,
    slide: i64,
    entry_va: usize,
    uses_main_entry: bool,
    segments: Vec<MappedSegment>,
    executable_ranges: Vec<(usize, usize)>,
}

impl MappedImage {
    /// Validates that `image` can be loaded on an `x86_64` Linux host.
    pub fn validate(image: &MachOImage) -> Result<(), LoaderError> {
        if !image.header.is_64 {
            return Err(LoaderError::UnsupportedFormat(
                "32-bit Mach-O is unsupported",
            ));
        }
        if image.header.endianness != Endianness::Little {
            return Err(LoaderError::UnsupportedFormat(
                "big-endian Mach-O is unsupported",
            ));
        }
        if image.header.architecture != Architecture::X86_64 {
            return Err(LoaderError::UnsupportedArchitecture(
                image.header.architecture,
            ));
        }
        if !matches!(image.header.filetype, FileType::Execute | FileType::Dylib) {
            return Err(LoaderError::InvalidImage(format!(
                "file type {} is not executable or dylib",
                image.header.filetype
            )));
        }
        if image.is_encrypted {
            return Err(LoaderError::UnsupportedFormat(
                "encrypted binaries are unsupported",
            ));
        }
        if image.header.filetype == FileType::Execute && image.entry_point.is_none() {
            return Err(LoaderError::InvalidImage(
                "executable has no LC_MAIN or LC_UNIXTHREAD entry point".to_string(),
            ));
        }
        Ok(())
    }

    /// Maps all loadable segments of `image` from `bytes` into standalone writable host memory.
    pub fn load(image: &MachOImage, bytes: &[u8]) -> Result<Self, LoaderError> {
        Self::load_internal(image, bytes, None)
    }

    /// Maps all loadable segments of `image` from `bytes` into a shared [`GuestArena`].
    pub fn load_in_arena(
        image: &MachOImage,
        bytes: &[u8],
        arena: Arc<GuestArena>,
    ) -> Result<Self, LoaderError> {
        Self::load_internal(image, bytes, Some(arena))
    }

    fn load_internal(
        image: &MachOImage,
        bytes: &[u8],
        arena: Option<Arc<GuestArena>>,
    ) -> Result<Self, LoaderError> {
        Self::validate(image)?;

        let loadable: Vec<&SegmentInfo> = image
            .segments
            .iter()
            .filter(|s| s.name != "__PAGEZERO" && s.vmsize > 0)
            .collect();

        if loadable.is_empty() {
            return Err(LoaderError::InvalidImage(
                "binary contains no loadable segments".to_string(),
            ));
        }

        let min_vmaddr = loadable.iter().map(|s| s.vmaddr).min().unwrap_or(0);
        let max_vmend = loadable
            .iter()
            .try_fold(0u64, |acc, s| {
                let end = s.vmaddr.checked_add(s.vmsize)?;
                Some(acc.max(end))
            })
            .ok_or_else(|| LoaderError::InvalidImage("segment virtual range overflows".into()))?;

        let raw_span = max_vmend
            .checked_sub(min_vmaddr)
            .ok_or_else(|| LoaderError::InvalidImage("invalid segment virtual range".into()))?;
        let page_size = host_page_size();
        let mapped_len = align_up(
            usize::try_from(raw_span)
                .map_err(|_| LoaderError::InvalidImage("virtual span exceeds usize".into()))?,
            page_size,
        );

        let base_ptr = if let Some(ref a) = arena {
            a.alloc_slice(mapped_len)?
        } else {
            // SAFETY: Anonymous private RW mapping of `mapped_len` bytes, owned exclusively
            // by `MappedImage` and released in `Drop`.
            let raw_ptr = unsafe {
                libc::mmap(
                    ptr::null_mut(),
                    mapped_len,
                    libc::PROT_READ | libc::PROT_WRITE,
                    libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
                    -1,
                    0,
                )
            };
            if raw_ptr == libc::MAP_FAILED {
                return Err(LoaderError::MmapFailed(std::io::Error::last_os_error()));
            }
            raw_ptr.cast::<u8>()
        };
        let base_addr = base_ptr as usize;
        let slide = (base_addr as i128) - (min_vmaddr as i128);
        let slide = i64::try_from(slide)
            .map_err(|_| LoaderError::InvalidImage("ASLR slide overflows i64".into()))?;

        let mut segments = Vec::with_capacity(loadable.len());
        let mut executable_ranges = Vec::new();

        for seg in loadable {
            let rel_offset = usize::try_from(seg.vmaddr - min_vmaddr)
                .map_err(|_| LoaderError::AddressOutOfBounds(seg.vmaddr))?;
            let seg_vmsize = usize::try_from(seg.vmsize)
                .map_err(|_| LoaderError::AddressOutOfBounds(seg.vmaddr))?;
            let seg_filesize = usize::try_from(seg.filesize)
                .map_err(|_| LoaderError::AddressOutOfBounds(seg.vmaddr))?;

            if rel_offset
                .checked_add(seg_vmsize)
                .filter(|&end| end <= mapped_len)
                .is_none()
            {
                // SAFETY: `base_ptr` was just mapped with `mapped_len` bytes.
                if arena.is_none() {
                    // SAFETY: standalone mapping owned by this load attempt.
                    unsafe { libc::munmap(base_ptr.cast(), mapped_len) };
                }
                return Err(LoaderError::AddressOutOfBounds(seg.vmaddr));
            }

            if seg_filesize > seg_vmsize {
                // SAFETY: `base_ptr` was just mapped with `mapped_len` bytes.
                if arena.is_none() {
                    // SAFETY: standalone mapping owned by this load attempt.
                    unsafe { libc::munmap(base_ptr.cast(), mapped_len) };
                }
                return Err(LoaderError::InvalidImage(format!(
                    "segment {} filesize ({seg_filesize}) exceeds vmsize ({seg_vmsize})",
                    seg.name
                )));
            }

            if seg_filesize > 0 {
                let file_start = usize::try_from(seg.fileoff)
                    .map_err(|_| LoaderError::AddressOutOfBounds(seg.fileoff))?;
                let file_end = file_start
                    .checked_add(seg_filesize)
                    .ok_or(LoaderError::AddressOutOfBounds(seg.fileoff))?;
                let Some(src) = bytes.get(file_start..file_end) else {
                    // SAFETY: `base_ptr` was just mapped with `mapped_len` bytes.
                    if arena.is_none() {
                        // SAFETY: standalone mapping owned by this load attempt.
                        unsafe { libc::munmap(base_ptr.cast(), mapped_len) };
                    }
                    return Err(LoaderError::InvalidImage(format!(
                        "segment {} file data out of bounds",
                        seg.name
                    )));
                };

                // SAFETY: Destination `base_ptr + rel_offset` is within `[0..mapped_len)`
                // and does not overlap `src`.
                unsafe {
                    ptr::copy_nonoverlapping(src.as_ptr(), base_ptr.add(rel_offset), seg_filesize);
                }
            }

            let host_addr = base_addr
                .checked_add(rel_offset)
                .ok_or(LoaderError::AddressOutOfBounds(seg.vmaddr))?;
            if (seg.initprot & VM_PROT_EXECUTE) != 0 {
                let host_end = host_addr
                    .checked_add(seg_vmsize)
                    .ok_or(LoaderError::AddressOutOfBounds(seg.vmaddr))?;
                executable_ranges.push((host_addr, host_end));
            }

            debug!(
                "Mapped segment {} vm=0x{:x}..0x{:x} -> host=0x{:x} (prot={})",
                seg.name,
                seg.vmaddr,
                seg.vmaddr.saturating_add(seg.vmsize),
                host_addr,
                seg.initprot
            );

            segments.push(MappedSegment {
                name: seg.name.clone(),
                preferred_vmaddr: seg.vmaddr,
                vmsize: seg.vmsize,
                host_addr,
                initprot: seg.initprot,
                maxprot: seg.maxprot,
            });
        }

        let preferred_entry = image.entry_point.unwrap_or(min_vmaddr);
        let entry_offset = preferred_entry
            .checked_sub(min_vmaddr)
            .ok_or(LoaderError::AddressOutOfBounds(preferred_entry))?;
        let entry_offset_usize = usize::try_from(entry_offset)
            .map_err(|_| LoaderError::AddressOutOfBounds(preferred_entry))?;
        if entry_offset_usize >= mapped_len {
            if arena.is_none() {
                // SAFETY: standalone mapping owned by this load attempt.
                unsafe { libc::munmap(base_ptr.cast(), mapped_len) };
            }
            return Err(LoaderError::AddressOutOfBounds(preferred_entry));
        }

        Ok(Self {
            arena,
            base_ptr,
            mapped_len,
            preferred_base: min_vmaddr,
            slide,
            entry_va: base_addr
                .checked_add(entry_offset_usize)
                .ok_or(LoaderError::AddressOutOfBounds(preferred_entry))?,
            uses_main_entry: image.uses_main_entry,
            segments,
            executable_ranges,
        })
    }

    /// Applies final `initprot` memory protections (`mprotect`) to each mapped segment.
    pub fn finalize_protections(&self) -> Result<(), LoaderError> {
        let page_size = host_page_size();
        for seg in &self.segments {
            let aligned_addr = seg.host_addr & !(page_size - 1);
            let delta = seg.host_addr - aligned_addr;
            let len = align_up(usize::try_from(seg.vmsize).unwrap_or(0) + delta, page_size);
            let prot = darwin_prot_to_linux(seg.initprot);
            // SAFETY: `aligned_addr..aligned_addr+len` lies within our page-aligned `mmap`.
            let rc = unsafe { libc::mprotect(aligned_addr as *mut libc::c_void, len, prot) };
            if rc != 0 {
                return Err(LoaderError::MmapFailed(std::io::Error::last_os_error()));
            }
        }
        Ok(())
    }

    /// Resolves a preferred guest virtual address (before slide) into a host pointer.
    #[must_use]
    pub fn resolve_guest_va(&self, preferred_vmaddr: u64) -> Option<*mut u8> {
        let offset = preferred_vmaddr.checked_sub(self.preferred_base)?;
        let offset_usize = usize::try_from(offset).ok()?;
        if offset_usize < self.mapped_len {
            // SAFETY: `offset_usize < self.mapped_len` stays inside the mapped region.
            Some(unsafe { self.base_ptr.add(offset_usize) })
        } else {
            None
        }
    }

    /// Reads a little-endian `u64` at a preferred guest virtual address.
    pub fn read_u64_at_guest_va(&self, preferred_vmaddr: u64) -> Result<u64, LoaderError> {
        let offset = preferred_vmaddr
            .checked_sub(self.preferred_base)
            .and_then(|o| usize::try_from(o).ok())
            .filter(|&o| o.checked_add(8).is_some_and(|e| e <= self.mapped_len))
            .ok_or(LoaderError::AddressOutOfBounds(preferred_vmaddr))?;

        // SAFETY: `offset..offset+8` is validated within `[0..mapped_len)`.
        let val = unsafe { ptr::read_unaligned(self.base_ptr.add(offset).cast::<u64>()) };
        Ok(u64::from_le(val))
    }

    /// Writes a little-endian `u64` at a preferred guest virtual address.
    pub fn write_u64_at_guest_va(
        &mut self,
        preferred_vmaddr: u64,
        value: u64,
    ) -> Result<(), LoaderError> {
        let offset = preferred_vmaddr
            .checked_sub(self.preferred_base)
            .and_then(|o| usize::try_from(o).ok())
            .filter(|&o| o.checked_add(8).is_some_and(|e| e <= self.mapped_len))
            .ok_or(LoaderError::AddressOutOfBounds(preferred_vmaddr))?;

        // SAFETY: `offset..offset+8` is validated within `[0..mapped_len)`.
        unsafe {
            ptr::write_unaligned(self.base_ptr.add(offset).cast::<u64>(), value.to_le());
        }
        Ok(())
    }

    /// Writes a `u64` at a byte offset relative to the mapped image base (`__TEXT` base).
    pub fn write_u64_at_image_offset(
        &mut self,
        image_offset: usize,
        value: u64,
    ) -> Result<(), LoaderError> {
        if image_offset
            .checked_add(8)
            .filter(|&e| e <= self.mapped_len)
            .is_none()
        {
            return Err(LoaderError::AddressOutOfBounds(
                self.preferred_base.saturating_add(image_offset as u64),
            ));
        }
        // SAFETY: `image_offset..image_offset+8` is validated within `[0..mapped_len)`.
        unsafe {
            ptr::write_unaligned(self.base_ptr.add(image_offset).cast::<u64>(), value.to_le());
        }
        Ok(())
    }

    /// Reads a `u64` at a byte offset relative to the mapped image base (`__TEXT` base).
    pub fn read_u64_at_image_offset(&self, image_offset: usize) -> Result<u64, LoaderError> {
        if image_offset
            .checked_add(8)
            .filter(|&e| e <= self.mapped_len)
            .is_none()
        {
            return Err(LoaderError::AddressOutOfBounds(
                self.preferred_base.saturating_add(image_offset as u64),
            ));
        }
        // SAFETY: `image_offset..image_offset+8` is validated within `[0..mapped_len)`.
        let val = unsafe { ptr::read_unaligned(self.base_ptr.add(image_offset).cast::<u64>()) };
        Ok(u64::from_le(val))
    }

    #[must_use]
    pub fn base_addr(&self) -> usize {
        self.base_ptr as usize
    }

    #[must_use]
    pub fn mapped_len(&self) -> usize {
        self.mapped_len
    }

    #[must_use]
    pub fn preferred_base(&self) -> u64 {
        self.preferred_base
    }

    #[must_use]
    pub fn slide(&self) -> i64 {
        self.slide
    }

    #[must_use]
    pub fn entry_va(&self) -> usize {
        self.entry_va
    }

    #[must_use]
    pub fn uses_main_entry(&self) -> bool {
        self.uses_main_entry
    }

    #[must_use]
    pub fn segments(&self) -> &[MappedSegment] {
        &self.segments
    }

    #[must_use]
    pub fn executable_ranges(&self) -> &[(usize, usize)] {
        &self.executable_ranges
    }
}

impl Drop for MappedImage {
    fn drop(&mut self) {
        if self.arena.is_none() && !self.base_ptr.is_null() && self.mapped_len > 0 {
            // SAFETY: `base_ptr` and `mapped_len` come from a standalone `mmap` in `load`.
            unsafe {
                libc::munmap(self.base_ptr.cast(), self.mapped_len);
            }
        }
    }
}

fn host_page_size() -> usize {
    // SAFETY: `sysconf(_SC_PAGESIZE)` is thread-safe and returns > 0 on Linux.
    let sz = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    if sz > 0 {
        sz as usize
    } else {
        4096
    }
}

fn align_up(val: usize, align: usize) -> usize {
    if align == 0 {
        return val;
    }
    let mask = align - 1;
    val.saturating_add(mask) & !mask
}

fn darwin_prot_to_linux(prot: u32) -> libc::c_int {
    let mut out = 0;
    if (prot & VM_PROT_READ) != 0 {
        out |= libc::PROT_READ;
    }
    if (prot & VM_PROT_WRITE) != 0 {
        out |= libc::PROT_WRITE;
    }
    if (prot & VM_PROT_EXECUTE) != 0 {
        out |= libc::PROT_EXEC;
    }
    if out == 0 {
        libc::PROT_NONE
    } else {
        out
    }
}

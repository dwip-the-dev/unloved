//! Darwin filesystem, file descriptor, `stat`, `fcntl`, and `mmap` compatibility.

use std::ffi::{c_char, c_int, c_uint, c_void};
use std::ptr;

use crate::errno::{
    linux_errno_to_darwin, set_darwin_errno, sync_darwin_errno_from_host, DARWIN_ENOSYS,
};

// Darwin `open(2)` flags (`<sys/fcntl.h>`).
const DARWIN_O_ACCMODE: c_int = 0x0003;
const DARWIN_O_NONBLOCK: c_int = 0x0004;
const DARWIN_O_APPEND: c_int = 0x0008;
const DARWIN_O_CREAT: c_int = 0x0200;
const DARWIN_O_TRUNC: c_int = 0x0400;
const DARWIN_O_EXCL: c_int = 0x0800;
const DARWIN_O_CLOEXEC: c_int = 0x0100_0000;

// Darwin `mmap(2)` flags.
const DARWIN_MAP_SHARED: c_int = 0x0001;
const DARWIN_MAP_PRIVATE: c_int = 0x0002;
const DARWIN_MAP_FIXED: c_int = 0x0010;
const DARWIN_MAP_NORESERVE: c_int = 0x0040;
const DARWIN_MAP_ANON: c_int = 0x1000;
const _DARWIN_MAP_JIT: c_int = 0x0800;

// Darwin `fcntl(2)` commands.
const DARWIN_F_DUPFD: c_int = 0;
const DARWIN_F_GETFD: c_int = 1;
const DARWIN_F_SETFD: c_int = 2;
const DARWIN_F_GETFL: c_int = 3;
const DARWIN_F_SETFL: c_int = 4;
const DARWIN_F_GETLK: c_int = 7;
const DARWIN_F_SETLK: c_int = 8;
const DARWIN_F_SETLKW: c_int = 9;
const DARWIN_F_DUPFD_CLOEXEC: c_int = 67;
const DARWIN_F_NOCACHE: c_int = 48;
const DARWIN_F_FULLFSYNC: c_int = 51;

#[repr(C)]
struct DarwinFlock {
    l_start: i64,
    l_len: i64,
    l_pid: i32,
    l_type: i16,
    l_whence: i16,
}

#[repr(C)]
struct LinuxFlock {
    l_type: i16,
    l_whence: i16,
    l_start: i64,
    l_len: i64,
    l_pid: i32,
}

/// Darwin 64-bit-inode `struct stat` (`x86_64` macOS, 144 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct DarwinStat {
    pub st_dev: i32,
    pub st_mode: u16,
    pub st_nlink: u16,
    pub st_ino: u64,
    pub st_uid: u32,
    pub st_gid: u32,
    pub st_rdev: i32,
    pub st_atimespec: libc::timespec,
    pub st_mtimespec: libc::timespec,
    pub st_ctimespec: libc::timespec,
    pub st_birthtimespec: libc::timespec,
    pub st_size: i64,
    pub st_blocks: i64,
    pub st_blksize: i32,
    pub st_flags: u32,
    pub st_gen: u32,
    pub st_lspare: i32,
    pub st_qspare: [i64; 2],
}

fn linux_stat_to_darwin(st: &libc::stat) -> DarwinStat {
    DarwinStat {
        st_dev: st.st_dev as i32,
        st_mode: st.st_mode as u16,
        st_nlink: st.st_nlink as u16,
        st_ino: st.st_ino,
        st_uid: st.st_uid,
        st_gid: st.st_gid,
        st_rdev: st.st_rdev as i32,
        st_atimespec: libc::timespec {
            tv_sec: st.st_atime,
            tv_nsec: st.st_atime_nsec,
        },
        st_mtimespec: libc::timespec {
            tv_sec: st.st_mtime,
            tv_nsec: st.st_mtime_nsec,
        },
        st_ctimespec: libc::timespec {
            tv_sec: st.st_ctime,
            tv_nsec: st.st_ctime_nsec,
        },
        st_birthtimespec: libc::timespec {
            tv_sec: st.st_ctime,
            tv_nsec: st.st_ctime_nsec,
        },
        st_size: st.st_size,
        st_blocks: st.st_blocks,
        st_blksize: st.st_blksize as i32,
        st_flags: 0,
        st_gen: 0,
        st_lspare: 0,
        st_qspare: [0, 0],
    }
}

/// Translates Darwin `open` flags to Linux `open` flags.
#[must_use]
pub fn darwin_open_flags_to_linux(darwin_flags: c_int) -> c_int {
    let mut linux_flags = darwin_flags & DARWIN_O_ACCMODE;
    if (darwin_flags & DARWIN_O_APPEND) != 0 {
        linux_flags |= libc::O_APPEND;
    }
    if (darwin_flags & DARWIN_O_NONBLOCK) != 0 {
        linux_flags |= libc::O_NONBLOCK;
    }
    if (darwin_flags & DARWIN_O_CREAT) != 0 {
        linux_flags |= libc::O_CREAT;
    }
    if (darwin_flags & DARWIN_O_TRUNC) != 0 {
        linux_flags |= libc::O_TRUNC;
    }
    if (darwin_flags & DARWIN_O_EXCL) != 0 {
        linux_flags |= libc::O_EXCL;
    }
    if (darwin_flags & DARWIN_O_CLOEXEC) != 0 {
        linux_flags |= libc::O_CLOEXEC;
    }
    linux_flags
}

/// Translates Linux `open`/`fcntl(F_GETFL)` flags back to Darwin flags.
#[must_use]
pub fn linux_open_flags_to_darwin(linux_flags: c_int) -> c_int {
    let mut darwin_flags = linux_flags & libc::O_ACCMODE;
    if (linux_flags & libc::O_APPEND) != 0 {
        darwin_flags |= DARWIN_O_APPEND;
    }
    if (linux_flags & libc::O_NONBLOCK) != 0 {
        darwin_flags |= DARWIN_O_NONBLOCK;
    }
    if (linux_flags & libc::O_CREAT) != 0 {
        darwin_flags |= DARWIN_O_CREAT;
    }
    if (linux_flags & libc::O_TRUNC) != 0 {
        darwin_flags |= DARWIN_O_TRUNC;
    }
    if (linux_flags & libc::O_EXCL) != 0 {
        darwin_flags |= DARWIN_O_EXCL;
    }
    if (linux_flags & libc::O_CLOEXEC) != 0 {
        darwin_flags |= DARWIN_O_CLOEXEC;
    }
    darwin_flags
}

/// # Safety
/// `buf` must be readable for `count` bytes.
pub unsafe extern "C" fn darwin_write(fd: c_int, buf: *const c_void, count: usize) -> isize {
    // SAFETY: Caller provides valid `buf`.
    let rc = unsafe { libc::write(fd, buf, count) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// # Safety
/// `buf` must be writable for `count` bytes.
pub unsafe extern "C" fn darwin_read(fd: c_int, buf: *mut c_void, count: usize) -> isize {
    // SAFETY: Caller provides valid `buf`.
    let rc = unsafe { libc::read(fd, buf, count) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// Darwin `readv(2)` backed by Linux `readv(2)` (matching `struct iovec` layout on x86_64).
///
/// # Safety
/// `iov` must be readable for `iovcnt` valid `iovec` descriptors.
pub unsafe extern "C" fn darwin_readv(fd: c_int, iov: *const libc::iovec, iovcnt: c_int) -> isize {
    let rc = unsafe { libc::readv(fd, iov, iovcnt) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// Darwin `writev(2)` backed by Linux `writev(2)` (matching `struct iovec` layout on x86_64).
///
/// # Safety
/// `iov` must be readable for `iovcnt` valid `iovec` descriptors.
pub unsafe extern "C" fn darwin_writev(fd: c_int, iov: *const libc::iovec, iovcnt: c_int) -> isize {
    let rc = unsafe { libc::writev(fd, iov, iovcnt) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

const SYSTEM_VERSION_PLIST: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>ProductBuildVersion</key>
	<string>23F79</string>
	<key>ProductCopyright</key>
	<string>1983-2024 Apple Inc.</string>
	<key>ProductName</key>
	<string>macOS</string>
	<key>ProductUserVisibleVersion</key>
	<string>14.5</string>
	<key>ProductVersion</key>
	<string>14.5</string>
	<key>iOSSupportVersion</key>
	<string>17.5</string>
</dict>
</plist>
"#;

fn virtual_file_bytes(path: *const c_char) -> Option<&'static [u8]> {
    if path.is_null() {
        return None;
    }
    // SAFETY: Caller passes a valid NUL-terminated C string.
    let s = unsafe { std::ffi::CStr::from_ptr(path) }.to_string_lossy();
    if s == "/System/Library/CoreServices/SystemVersion.plist"
        || s == "/System/Library/CoreServices/ServerVersion.plist"
    {
        return Some(SYSTEM_VERSION_PLIST);
    }
    None
}

fn open_virtual_memfd(bytes: &[u8]) -> c_int {
    // SAFETY: Linux memfd_create with static NUL-terminated name.
    let fd = unsafe { libc::memfd_create(c"unloved_virtual_plist".as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 {
        return -1;
    }
    let mut written = 0usize;
    while written < bytes.len() {
        let rc =
            unsafe { libc::write(fd, bytes[written..].as_ptr().cast(), bytes.len() - written) };
        if rc <= 0 {
            unsafe { libc::close(fd) };
            return -1;
        }
        written += rc as usize;
    }
    unsafe { libc::lseek(fd, 0, libc::SEEK_SET) };
    fd
}

/// Opens a virtual macOS system file (e.g. `SystemVersion.plist`) or delegates to host `fopen`.
///
/// # Safety
/// `path` and `mode` must be valid NUL-terminated C strings.
pub unsafe extern "C" fn darwin_fopen(path: *const c_char, mode: *const c_char) -> *mut libc::FILE {
    if let Some(bytes) = virtual_file_bytes(path) {
        let fd = open_virtual_memfd(bytes);
        if fd >= 0 {
            let file = unsafe { libc::fdopen(fd, mode) };
            if !file.is_null() {
                return file;
            }
            unsafe { libc::close(fd) };
        }
    }
    let file = unsafe { libc::fopen(path, mode) };
    if file.is_null() {
        sync_darwin_errno_from_host();
    }
    file
}

/// # Safety
/// `path` must be a valid NUL-terminated C string.
pub unsafe extern "C" fn darwin_open(path: *const c_char, flags: c_int, mode: c_uint) -> c_int {
    if let Some(bytes) = virtual_file_bytes(path) {
        if (flags & 0x3) == 0 {
            let fd = open_virtual_memfd(bytes);
            if fd >= 0 {
                return fd;
            }
        }
    }
    if !path.is_null() {
        let p = unsafe { std::ffi::CStr::from_ptr(path) }.to_string_lossy();

        if std::env::var_os("UNLOVED_TRACE_STRINGS").is_some()
            && (p.contains("Stats") || p.contains("sqlite") || p.contains("db"))
        {
            eprintln!("[OPEN] {p} flags={flags:#x} mode={mode:#o}");
        }
    }
    let linux_flags = darwin_open_flags_to_linux(flags);
    // SAFETY: Caller provides valid `path`.
    let fd = unsafe { libc::open(path, linux_flags, mode as libc::mode_t) };
    if fd < 0 {
        sync_darwin_errno_from_host();
    }
    fd
}

pub extern "C" fn darwin_close(fd: c_int) -> c_int {
    // SAFETY: Standard POSIX close.
    let rc = unsafe { libc::close(fd) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

pub extern "C" fn darwin_lseek(fd: c_int, offset: i64, whence: c_int) -> i64 {
    // SAFETY: Standard POSIX lseek.
    let rc = unsafe { libc::lseek(fd, offset, whence) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

pub extern "C" fn darwin_isatty(fd: c_int) -> c_int {
    // SAFETY: Standard POSIX isatty.
    unsafe { libc::isatty(fd) }
}

pub extern "C" fn darwin_dup(oldfd: c_int) -> c_int {
    // SAFETY: Standard POSIX dup.
    let rc = unsafe { libc::dup(oldfd) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

pub extern "C" fn darwin_dup2(oldfd: c_int, newfd: c_int) -> c_int {
    // SAFETY: Standard POSIX dup2.
    let rc = unsafe { libc::dup2(oldfd, newfd) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// # Safety
/// `fds` must point to a 2-element `c_int` array.
pub unsafe extern "C" fn darwin_pipe(fds: *mut c_int) -> c_int {
    // SAFETY: Caller provides valid 2-int array.
    let rc = unsafe { libc::pipe(fds) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

pub extern "C" fn darwin_fcntl(fd: c_int, cmd: c_int, arg: usize) -> c_int {
    let rc = match cmd {
        DARWIN_F_DUPFD => unsafe { libc::fcntl(fd, libc::F_DUPFD, arg as c_int) },
        DARWIN_F_GETFD => unsafe { libc::fcntl(fd, libc::F_GETFD) },
        DARWIN_F_SETFD => unsafe { libc::fcntl(fd, libc::F_SETFD, arg as c_int) },
        DARWIN_F_GETFL => {
            let linux_fl = unsafe { libc::fcntl(fd, libc::F_GETFL) };
            if linux_fl >= 0 {
                linux_open_flags_to_darwin(linux_fl)
            } else {
                linux_fl
            }
        }
        DARWIN_F_SETFL => {
            let linux_fl = darwin_open_flags_to_linux(arg as c_int);
            unsafe { libc::fcntl(fd, libc::F_SETFL, linux_fl) }
        }
        DARWIN_F_NOCACHE => 0,
        DARWIN_F_FULLFSYNC => {
            let rc = unsafe { libc::fsync(fd) };
            if rc < 0 {
                sync_darwin_errno_from_host();
            }
            rc
        }
        DARWIN_F_GETLK | DARWIN_F_SETLK | DARWIN_F_SETLKW => {
            let linux_cmd = match cmd {
                DARWIN_F_GETLK => libc::F_GETLK,
                DARWIN_F_SETLK => libc::F_SETLK,
                _ => libc::F_SETLKW,
            };
            if arg == 0 {
                unsafe { libc::fcntl(fd, linux_cmd, ptr::null_mut::<LinuxFlock>()) }
            } else {
                // SAFETY: Caller passes a Darwin `struct flock *`.
                let dflock = unsafe { &*(arg as *const DarwinFlock) };
                // Darwin lock type constants differ from Linux:
                //   Darwin: F_RDLCK=1, F_WRLCK=3, F_UNLCK=2
                //   Linux:  F_RDLCK=0, F_WRLCK=1, F_UNLCK=2
                let linux_type = match dflock.l_type {
                    1 => libc::F_RDLCK as i16,
                    3 => libc::F_WRLCK as i16,
                    2 => libc::F_UNLCK as i16,
                    other => other,
                };
                let mut lflock = LinuxFlock {
                    l_type: linux_type,
                    l_whence: dflock.l_whence,
                    l_start: dflock.l_start,
                    l_len: dflock.l_len,
                    l_pid: dflock.l_pid,
                };
                let rc = unsafe { libc::fcntl(fd, linux_cmd, &raw mut lflock) };
                if rc >= 0 && cmd == DARWIN_F_GETLK {
                    // SAFETY: Caller passes writable Darwin `struct flock *`.
                    let out = unsafe { &mut *(arg as *mut DarwinFlock) };
                    out.l_type = match lflock.l_type {
                        x if x == libc::F_RDLCK as i16 => 1,
                        x if x == libc::F_WRLCK as i16 => 3,
                        x if x == libc::F_UNLCK as i16 => 2,
                        other => other,
                    };
                    out.l_whence = lflock.l_whence;
                    out.l_start = lflock.l_start;
                    out.l_len = lflock.l_len;
                    out.l_pid = lflock.l_pid;
                }
                rc
            }
        }
        DARWIN_F_DUPFD_CLOEXEC => unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, arg as c_int) },
        other => {
            tracing::warn!("Unsupported Darwin fcntl cmd={other}");
            set_darwin_errno(DARWIN_ENOSYS);
            return -1;
        }
    };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// # Safety
/// `path` must be a valid C string and `buf` writable for `DarwinStat`.
pub unsafe extern "C" fn darwin_stat(path: *const c_char, buf: *mut DarwinStat) -> c_int {
    if buf.is_null() || path.is_null() {
        set_darwin_errno(linux_errno_to_darwin(libc::EFAULT));
        return -1;
    }
    if let Some(bytes) = virtual_file_bytes(path) {
        let mut st: DarwinStat = unsafe { std::mem::zeroed() };
        st.st_mode = 0o100444;
        st.st_nlink = 1;
        st.st_size = bytes.len() as i64;
        st.st_blksize = 4096;
        st.st_blocks = bytes.len().div_ceil(512) as i64;
        unsafe { *buf = st };
        return 0;
    }
    // SAFETY: Zeroed stack `libc::stat`.
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    // SAFETY: Caller guarantees `path` is valid.
    let rc = unsafe { libc::stat(path, &raw mut st) };
    if rc == 0 {
        // SAFETY: Caller guarantees `buf` is writable.
        unsafe { *buf = linux_stat_to_darwin(&st) };
    } else {
        sync_darwin_errno_from_host();
    }
    rc
}

/// # Safety
/// `path` must be a valid C string and `buf` writable for `DarwinStat`.
pub unsafe extern "C" fn darwin_lstat(path: *const c_char, buf: *mut DarwinStat) -> c_int {
    if buf.is_null() || path.is_null() {
        set_darwin_errno(linux_errno_to_darwin(libc::EFAULT));
        return -1;
    }
    // SAFETY: Zeroed stack `libc::stat`.
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    // SAFETY: Caller guarantees `path` is valid.
    let rc = unsafe { libc::lstat(path, &raw mut st) };
    if rc == 0 {
        // SAFETY: Caller guarantees `buf` is writable.
        unsafe { *buf = linux_stat_to_darwin(&st) };
    } else {
        sync_darwin_errno_from_host();
    }
    rc
}

/// # Safety
/// `buf` must be writable for `DarwinStat`.
pub unsafe extern "C" fn darwin_fstat(fd: c_int, buf: *mut DarwinStat) -> c_int {
    if buf.is_null() {
        set_darwin_errno(linux_errno_to_darwin(libc::EFAULT));
        return -1;
    }
    // SAFETY: Zeroed stack `libc::stat`.
    let mut st: libc::stat = unsafe { std::mem::zeroed() };
    // SAFETY: Valid `st` pointer.
    let rc = unsafe { libc::fstat(fd, &raw mut st) };
    if rc == 0 {
        // SAFETY: Caller guarantees `buf` is writable.
        unsafe { *buf = linux_stat_to_darwin(&st) };
    } else {
        sync_darwin_errno_from_host();
    }
    rc
}

/// # Safety
/// `path` must be a valid C string.
pub unsafe extern "C" fn darwin_mkdir(path: *const c_char, mode: u16) -> c_int {
    // SAFETY: Caller passes valid `path`.
    let rc = unsafe { libc::mkdir(path, libc::mode_t::from(mode)) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// # Safety
/// `path` must be a valid C string.
pub unsafe extern "C" fn darwin_rmdir(path: *const c_char) -> c_int {
    // SAFETY: Caller passes valid `path`.
    let rc = unsafe { libc::rmdir(path) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// # Safety
/// `path` must be a valid C string.
pub unsafe extern "C" fn darwin_unlink(path: *const c_char) -> c_int {
    // SAFETY: Caller passes valid `path`.
    let rc = unsafe { libc::unlink(path) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// # Safety
/// `old` and `new` must be valid C strings.
pub unsafe extern "C" fn darwin_rename(old: *const c_char, new: *const c_char) -> c_int {
    // SAFETY: Caller passes valid strings.
    let rc = unsafe { libc::rename(old, new) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// # Safety
/// `path` must be a valid C string.
pub unsafe extern "C" fn darwin_access(path: *const c_char, mode: c_int) -> c_int {
    if virtual_file_bytes(path).is_some() {
        if (mode & libc::W_OK) != 0 || (mode & libc::X_OK) != 0 {
            set_darwin_errno(linux_errno_to_darwin(libc::EACCES));
            return -1;
        }
        return 0;
    }
    // SAFETY: Caller passes valid string.
    let rc = unsafe { libc::access(path, mode) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// # Safety
/// `buf` must be writable for `size` bytes or null.
pub unsafe extern "C" fn darwin_getcwd(buf: *mut c_char, size: usize) -> *mut c_char {
    // SAFETY: Caller guarantees `buf` validity.
    let ptr = unsafe { libc::getcwd(buf, size) };
    if ptr.is_null() {
        sync_darwin_errno_from_host();
    }
    ptr
}

/// # Safety
/// `path` must be a valid C string.
pub unsafe extern "C" fn darwin_chdir(path: *const c_char) -> c_int {
    // SAFETY: Caller passes valid string.
    let rc = unsafe { libc::chdir(path) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// Darwin `mmap(2)` translating `MAP_ANON` (`0x1000`) to Linux `MAP_ANONYMOUS` (`0x20`).
///
/// # Safety
/// Follows POSIX `mmap` safety requirements.
pub unsafe extern "C" fn darwin_mmap(
    addr: *mut c_void,
    len: usize,
    prot: c_int,
    flags: c_int,
    fd: c_int,
    offset: i64,
) -> *mut c_void {
    // Translate only Darwin flags with a Linux equivalent; mask out Darwin-only bits
    // (MAP_JIT, MAP_NOCACHE, MAP_NOEXTEND, MAP_HASSEMAPHORE, MAP_RENAME, ...) so
    // they cannot be misinterpreted as unrelated Linux `mmap` flags.
    let mut linux_flags = 0;
    if (flags & DARWIN_MAP_SHARED) != 0 {
        linux_flags |= libc::MAP_SHARED;
    }
    if (flags & DARWIN_MAP_PRIVATE) != 0 {
        linux_flags |= libc::MAP_PRIVATE;
    }
    if (flags & DARWIN_MAP_FIXED) != 0 {
        linux_flags |= libc::MAP_FIXED;
    }
    if (flags & DARWIN_MAP_ANON) != 0 {
        linux_flags |= libc::MAP_ANONYMOUS;
    }
    if (flags & DARWIN_MAP_NORESERVE) != 0 {
        linux_flags |= libc::MAP_NORESERVE;
    }
    if linux_flags & (libc::MAP_SHARED | libc::MAP_PRIVATE) == 0 {
        linux_flags |= libc::MAP_PRIVATE;
    }
    // SAFETY: Translated flags passed directly to Linux `mmap`.
    let res = unsafe { libc::mmap(addr, len, prot, linux_flags, fd, offset) };
    if res == libc::MAP_FAILED {
        sync_darwin_errno_from_host();
    }
    res
}

/// # Safety
/// `addr` and `len` must match an existing `mmap` region.
pub unsafe extern "C" fn darwin_munmap(addr: *mut c_void, len: usize) -> c_int {
    // SAFETY: Caller guarantees valid mapped range.
    let rc = unsafe { libc::munmap(addr, len) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// # Safety
/// `addr` and `len` must be page-aligned valid memory.
pub unsafe extern "C" fn darwin_mprotect(addr: *mut c_void, len: usize, prot: c_int) -> c_int {
    // SAFETY: Caller guarantees valid memory range.
    let rc = unsafe { libc::mprotect(addr, len, prot) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// # Safety
/// `fd` must be a valid open file descriptor.
pub unsafe extern "C" fn darwin_fsync(fd: c_int) -> c_int {
    // SAFETY: Caller provides a valid descriptor.
    let rc = unsafe { libc::fsync(fd) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// # Safety
/// `fd` must be a valid open file descriptor.
pub unsafe extern "C" fn darwin_ftruncate(fd: c_int, length: i64) -> c_int {
    // SAFETY: Caller provides a valid descriptor and length.
    let rc = unsafe { libc::ftruncate(fd, length) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// # Safety
/// `addr` and `len` must follow `madvise` contract.
pub unsafe extern "C" fn darwin_madvise(addr: *mut c_void, len: usize, advice: c_int) -> c_int {
    let linux_advice = match advice {
        0 => libc::MADV_NORMAL,
        1 => libc::MADV_RANDOM,
        2 => libc::MADV_SEQUENTIAL,
        3 => libc::MADV_WILLNEED,
        4 => libc::MADV_DONTNEED,
        5 => libc::MADV_FREE,
        6..=8 => libc::MADV_DONTNEED,
        _ => {
            set_darwin_errno(linux_errno_to_darwin(libc::EINVAL));
            return -1;
        }
    };
    // SAFETY: Translated advice passed to host `madvise`.
    let rc = unsafe { libc::madvise(addr, len, linux_advice) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// Darwin 64-bit `struct dirent` layout (`$INODE64`).
#[repr(C)]
pub struct DarwinDirent {
    pub d_ino: u64,
    pub d_seekoff: u64,
    pub d_reclen: u16,
    pub d_namlen: u16,
    pub d_type: u8,
    pub d_name: [c_char; 1024],
}

fn dir_cache() -> &'static std::sync::Mutex<std::collections::HashMap<usize, Box<DarwinDirent>>> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<usize, Box<DarwinDirent>>>,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn translate_dirent(host: &libc::dirent, out: &mut DarwinDirent) {
    out.d_ino = host.d_ino;
    out.d_seekoff = host.d_off as u64;
    out.d_type = host.d_type;
    out.d_name = [0; 1024];
    // SAFETY: `host.d_name` is NUL-terminated.
    let cstr = unsafe { std::ffi::CStr::from_ptr(host.d_name.as_ptr()) };
    let bytes = cstr.to_bytes();
    let copy_len = bytes.len().min(1023);
    out.d_namlen = copy_len as u16;
    for (i, &b) in bytes[..copy_len].iter().enumerate() {
        out.d_name[i] = b as c_char;
    }
    out.d_reclen = std::mem::size_of::<DarwinDirent>() as u16;
}

/// # Safety
/// `dirp` must be a valid `DIR*` returned by `opendir`.
pub unsafe extern "C" fn darwin_readdir(dirp: *mut libc::DIR) -> *mut DarwinDirent {
    if dirp.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Valid `DIR*`.
    let host_ent = unsafe { libc::readdir(dirp) };
    if host_ent.is_null() {
        return ptr::null_mut();
    }
    let mut guard = dir_cache().lock().unwrap();
    let slot = guard.entry(dirp as usize).or_insert_with(|| {
        Box::new(DarwinDirent {
            d_ino: 0,
            d_seekoff: 0,
            d_reclen: 0,
            d_namlen: 0,
            d_type: 0,
            d_name: [0; 1024],
        })
    });
    // SAFETY: `host_ent` is non-null.
    translate_dirent(unsafe { &*host_ent }, slot);
    (&mut **slot) as *mut DarwinDirent
}

/// # Safety
/// `dirp`, `entry`, and `result` must be valid per `readdir_r`.
pub unsafe extern "C" fn darwin_readdir_r(
    dirp: *mut libc::DIR,
    entry: *mut DarwinDirent,
    result: *mut *mut DarwinDirent,
) -> c_int {
    if dirp.is_null() || entry.is_null() || result.is_null() {
        return libc::EINVAL;
    }
    let d_ptr = unsafe { darwin_readdir(dirp) };
    if d_ptr.is_null() {
        unsafe { *result = ptr::null_mut() };
        return 0;
    }
    unsafe {
        ptr::copy_nonoverlapping(d_ptr, entry, 1);
        *result = entry;
    }
    0
}

/// # Safety
/// `dirp` must be a valid `DIR*` opened by `opendir`.
pub unsafe extern "C" fn darwin_closedir(dirp: *mut libc::DIR) -> c_int {
    if let Ok(mut guard) = dir_cache().lock() {
        guard.remove(&(dirp as usize));
    }
    // SAFETY: Valid `DIR*`.
    unsafe { libc::closedir(dirp) }
}

/// # Safety
/// `fd` must be a valid open directory file descriptor.
pub unsafe extern "C" fn darwin_fdopendir(fd: c_int) -> *mut libc::DIR {
    let dirp = unsafe { libc::fdopendir(fd) };
    if dirp.is_null() {
        sync_darwin_errno_from_host();
    }
    dirp
}

/// # Safety
/// `path` and `buf` must follow POSIX `openat`.
pub unsafe extern "C" fn darwin_openat(
    dirfd: c_int,
    path: *const c_char,
    flags: c_int,
    mode: c_uint,
) -> c_int {
    if let Some(bytes) = virtual_file_bytes(path) {
        if (flags & 0x3) == 0 {
            let fd = open_virtual_memfd(bytes);
            if fd >= 0 {
                return fd;
            }
        }
    }
    // Darwin AT_FDCWD is -2; Linux AT_FDCWD is -100.
    let linux_dirfd = if dirfd == -2 { libc::AT_FDCWD } else { dirfd };
    let linux_flags = darwin_open_flags_to_linux(flags);
    let rc = unsafe { libc::openat(linux_dirfd, path, linux_flags, mode) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

pub extern "C" fn darwin_copyfile_state_alloc() -> *mut c_void {
    Box::into_raw(Box::new(0usize)).cast()
}

/// # Safety
/// `state` must be null or allocated by [`darwin_copyfile_state_alloc`].
pub unsafe extern "C" fn darwin_copyfile_state_free(state: *mut c_void) -> c_int {
    if !state.is_null() {
        unsafe { drop(Box::from_raw(state.cast::<usize>())) };
    }
    0
}

/// # Safety
/// `dst` must be null or writable (`u32`/`u64`).
pub unsafe extern "C" fn darwin_copyfile_state_get(
    _state: *mut c_void,
    _flag: u32,
    _dst: *mut c_void,
) -> c_int {
    0
}

/// # Safety
/// `from` and `to` must be valid C file paths.
pub unsafe extern "C" fn darwin_copyfile(
    from: *const c_char,
    to: *const c_char,
    _state: *mut c_void,
    _flags: u32,
) -> c_int {
    if from.is_null() || to.is_null() {
        set_darwin_errno(libc::EINVAL);
        return -1;
    }
    let src = unsafe { std::ffi::CStr::from_ptr(from) }.to_string_lossy();
    let dst = unsafe { std::ffi::CStr::from_ptr(to) }.to_string_lossy();
    match std::fs::copy(src.as_ref(), dst.as_ref()) {
        Ok(_) => 0,
        Err(e) => {
            set_darwin_errno(e.raw_os_error().unwrap_or(libc::EIO));
            -1
        }
    }
}

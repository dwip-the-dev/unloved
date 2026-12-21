//! Darwin filesystem, file descriptor, `stat`, `fcntl`, and `mmap` compatibility.

use std::ffi::{c_char, c_int, c_uint, c_void};

use crate::errno::{set_darwin_errno, sync_darwin_errno_from_host, DARWIN_ENOSYS};

// Darwin `open(2)` flags (`<sys/fcntl.h>`).
const DARWIN_O_ACCMODE: c_int = 0x0003;
const DARWIN_O_NONBLOCK: c_int = 0x0004;
const DARWIN_O_APPEND: c_int = 0x0008;
const DARWIN_O_CREAT: c_int = 0x0200;
const DARWIN_O_TRUNC: c_int = 0x0400;
const DARWIN_O_EXCL: c_int = 0x0800;
const DARWIN_O_CLOEXEC: c_int = 0x0100_0000;

// Darwin `mmap(2)` flags.
const DARWIN_MAP_ANON: c_int = 0x1000;
const DARWIN_MAP_JIT: c_int = 0x0800;

// Darwin `fcntl(2)` commands.
const DARWIN_F_DUPFD: c_int = 0;
const DARWIN_F_GETFD: c_int = 1;
const DARWIN_F_SETFD: c_int = 2;
const DARWIN_F_GETFL: c_int = 3;
const DARWIN_F_SETFL: c_int = 4;
const DARWIN_F_DUPFD_CLOEXEC: c_int = 67;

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

/// # Safety
/// `path` must be a valid NUL-terminated C string.
pub unsafe extern "C" fn darwin_open(path: *const c_char, flags: c_int, mode: c_uint) -> c_int {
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
        DARWIN_F_GETFL => unsafe { libc::fcntl(fd, libc::F_GETFL) },
        DARWIN_F_SETFL => {
            let linux_fl = darwin_open_flags_to_linux(arg as c_int);
            unsafe { libc::fcntl(fd, libc::F_SETFL, linux_fl) }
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
    if buf.is_null() {
        return -1;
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
    if buf.is_null() {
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
    let mut linux_flags = flags & !(DARWIN_MAP_ANON | DARWIN_MAP_JIT);
    if (flags & DARWIN_MAP_ANON) != 0 {
        linux_flags |= libc::MAP_ANONYMOUS;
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

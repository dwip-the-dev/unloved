//! Darwin errno values and translation from Linux host errno.

use std::cell::Cell;
use std::ffi::c_int;

pub const DARWIN_EAGAIN: c_int = 35;
pub const DARWIN_EINPROGRESS: c_int = 36;
pub const DARWIN_EALREADY: c_int = 37;
pub const DARWIN_ENOTSOCK: c_int = 38;
pub const DARWIN_EOPNOTSUPP: c_int = 45;
pub const DARWIN_EADDRINUSE: c_int = 48;
pub const DARWIN_ETIMEDOUT: c_int = 60;
pub const DARWIN_ECONNREFUSED: c_int = 61;
pub const DARWIN_ENAMETOOLONG: c_int = 63;
pub const DARWIN_ENOTEMPTY: c_int = 66;
pub const DARWIN_ENOSYS: c_int = 78;

thread_local! {
    static DARWIN_ERRNO: Cell<c_int> = const { Cell::new(0) };
}

/// Translates a Linux host `errno` value to its Darwin numerical equivalent.
#[must_use]
pub fn linux_errno_to_darwin(linux_err: c_int) -> c_int {
    match linux_err {
        libc::EAGAIN => DARWIN_EAGAIN,
        libc::EINPROGRESS => DARWIN_EINPROGRESS,
        libc::EALREADY => DARWIN_EALREADY,
        libc::ENOTSOCK => DARWIN_ENOTSOCK,
        libc::EOPNOTSUPP => DARWIN_EOPNOTSUPP,
        libc::EADDRINUSE => DARWIN_EADDRINUSE,
        libc::ETIMEDOUT => DARWIN_ETIMEDOUT,
        libc::ECONNREFUSED => DARWIN_ECONNREFUSED,
        libc::ENAMETOOLONG => DARWIN_ENAMETOOLONG,
        libc::ENOTEMPTY => DARWIN_ENOTEMPTY,
        libc::ENOSYS => DARWIN_ENOSYS,
        other => other,
    }
}

/// Updates the calling thread's Darwin `errno` from the host `errno`.
pub fn sync_darwin_errno_from_host() -> c_int {
    let host_err = std::io::Error::last_os_error()
        .raw_os_error()
        .unwrap_or(libc::EIO);
    let darwin_err = linux_errno_to_darwin(host_err);
    DARWIN_ERRNO.with(|cell| cell.set(darwin_err));
    darwin_err
}

/// Sets the calling thread's Darwin `errno` directly.
pub fn set_darwin_errno(darwin_err: c_int) {
    DARWIN_ERRNO.with(|cell| cell.set(darwin_err));
}

/// Darwin `__error()` returning a pointer to thread-local `errno`.
pub extern "C" fn darwin_error_ptr() -> *mut c_int {
    DARWIN_ERRNO.with(|cell| cell.as_ptr())
}

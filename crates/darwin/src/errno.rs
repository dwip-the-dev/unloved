//! Darwin errno values and translation from Linux host errno.

use std::cell::Cell;
use std::ffi::c_int;

pub const DARWIN_EAGAIN: c_int = 35;
pub const DARWIN_EINPROGRESS: c_int = 36;
pub const DARWIN_EALREADY: c_int = 37;
pub const DARWIN_ENOTSOCK: c_int = 38;
pub const DARWIN_EDESTADDRREQ: c_int = 39;
pub const DARWIN_EMSGSIZE: c_int = 40;
pub const DARWIN_EPROTOTYPE: c_int = 41;
pub const DARWIN_ENOPROTOOPT: c_int = 42;
pub const DARWIN_EPROTONOSUPPORT: c_int = 43;
pub const DARWIN_EOPNOTSUPP: c_int = 45;
pub const DARWIN_EAFNOSUPPORT: c_int = 47;
pub const DARWIN_EADDRINUSE: c_int = 48;
pub const DARWIN_EADDRNOTAVAIL: c_int = 49;
pub const DARWIN_ENETDOWN: c_int = 50;
pub const DARWIN_ENETUNREACH: c_int = 51;
pub const DARWIN_ECONNABORTED: c_int = 53;
pub const DARWIN_ECONNRESET: c_int = 54;
pub const DARWIN_ENOBUFS: c_int = 55;
pub const DARWIN_EISCONN: c_int = 56;
pub const DARWIN_ENOTCONN: c_int = 57;
pub const DARWIN_ESHUTDOWN: c_int = 58;
pub const DARWIN_ETIMEDOUT: c_int = 60;
pub const DARWIN_ECONNREFUSED: c_int = 61;
pub const DARWIN_ENAMETOOLONG: c_int = 63;
pub const DARWIN_EHOSTDOWN: c_int = 64;
pub const DARWIN_EHOSTUNREACH: c_int = 65;
pub const DARWIN_ENOTEMPTY: c_int = 66;
pub const DARWIN_ENOSYS: c_int = 78;
pub const DARWIN_ECANCELED: c_int = 89;
pub const DARWIN_EDEADLK: c_int = 11;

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
        libc::EDESTADDRREQ => DARWIN_EDESTADDRREQ,
        libc::EMSGSIZE => DARWIN_EMSGSIZE,
        libc::EPROTOTYPE => DARWIN_EPROTOTYPE,
        libc::ENOPROTOOPT => DARWIN_ENOPROTOOPT,
        libc::EPROTONOSUPPORT => DARWIN_EPROTONOSUPPORT,
        libc::EOPNOTSUPP => DARWIN_EOPNOTSUPP,
        libc::EAFNOSUPPORT => DARWIN_EAFNOSUPPORT,
        libc::EADDRINUSE => DARWIN_EADDRINUSE,
        libc::EADDRNOTAVAIL => DARWIN_EADDRNOTAVAIL,
        libc::ENETDOWN => DARWIN_ENETDOWN,
        libc::ENETUNREACH => DARWIN_ENETUNREACH,
        libc::ECONNABORTED => DARWIN_ECONNABORTED,
        libc::ECONNRESET => DARWIN_ECONNRESET,
        libc::ENOBUFS => DARWIN_ENOBUFS,
        libc::EISCONN => DARWIN_EISCONN,
        libc::ENOTCONN => DARWIN_ENOTCONN,
        libc::ESHUTDOWN => DARWIN_ESHUTDOWN,
        libc::ETIMEDOUT => DARWIN_ETIMEDOUT,
        libc::ECONNREFUSED => DARWIN_ECONNREFUSED,
        libc::ENAMETOOLONG => DARWIN_ENAMETOOLONG,
        libc::EHOSTDOWN => DARWIN_EHOSTDOWN,
        libc::EHOSTUNREACH => DARWIN_EHOSTUNREACH,
        libc::ENOTEMPTY => DARWIN_ENOTEMPTY,
        libc::ENOSYS => DARWIN_ENOSYS,
        libc::ECANCELED => DARWIN_ECANCELED,
        libc::EDEADLK => DARWIN_EDEADLK,
        other => other,
    }
}

/// Translates a Darwin `errno` value back to its Linux host equivalent.
#[must_use]
pub fn darwin_errno_to_linux(darwin_err: c_int) -> c_int {
    match darwin_err {
        DARWIN_EAGAIN => libc::EAGAIN,
        DARWIN_EINPROGRESS => libc::EINPROGRESS,
        DARWIN_EALREADY => libc::EALREADY,
        DARWIN_ENOTSOCK => libc::ENOTSOCK,
        DARWIN_EDESTADDRREQ => libc::EDESTADDRREQ,
        DARWIN_EMSGSIZE => libc::EMSGSIZE,
        DARWIN_EPROTOTYPE => libc::EPROTOTYPE,
        DARWIN_ENOPROTOOPT => libc::ENOPROTOOPT,
        DARWIN_EPROTONOSUPPORT => libc::EPROTONOSUPPORT,
        DARWIN_EOPNOTSUPP => libc::EOPNOTSUPP,
        DARWIN_EAFNOSUPPORT => libc::EAFNOSUPPORT,
        DARWIN_EADDRINUSE => libc::EADDRINUSE,
        DARWIN_EADDRNOTAVAIL => libc::EADDRNOTAVAIL,
        DARWIN_ENETDOWN => libc::ENETDOWN,
        DARWIN_ENETUNREACH => libc::ENETUNREACH,
        DARWIN_ECONNABORTED => libc::ECONNABORTED,
        DARWIN_ECONNRESET => libc::ECONNRESET,
        DARWIN_ENOBUFS => libc::ENOBUFS,
        DARWIN_EISCONN => libc::EISCONN,
        DARWIN_ENOTCONN => libc::ENOTCONN,
        DARWIN_ESHUTDOWN => libc::ESHUTDOWN,
        DARWIN_ETIMEDOUT => libc::ETIMEDOUT,
        DARWIN_ECONNREFUSED => libc::ECONNREFUSED,
        DARWIN_ENAMETOOLONG => libc::ENAMETOOLONG,
        DARWIN_EHOSTDOWN => libc::EHOSTDOWN,
        DARWIN_EHOSTUNREACH => libc::EHOSTUNREACH,
        DARWIN_ENOTEMPTY => libc::ENOTEMPTY,
        DARWIN_ENOSYS => libc::ENOSYS,
        DARWIN_ECANCELED => libc::ECANCELED,
        DARWIN_EDEADLK => libc::EDEADLK,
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

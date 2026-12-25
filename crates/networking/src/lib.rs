//! Networking compatibility subsystem for Unloved.
//!
//! Translates Darwin socket domains (`AF_INET6 = 30`), `sockaddr` (`sa_len` +
//! `sa_family`), `addrinfo` layout, socket options (`SOL_SOCKET = 0xffff`,
//! multicast options), and `kqueue`/`kevent` onto Linux sockets and `epoll`.

use std::ffi::{c_char, c_int, c_void, CStr};
use std::ptr;

use thiserror::Error;
use unloved_darwin::errno::DARWIN_ENOPROTOOPT;
use unloved_darwin::{linux_errno_to_darwin, set_darwin_errno, sync_darwin_errno_from_host};

/// Errors produced by networking compatibility operations.
#[derive(Debug, Error)]
pub enum NetworkingError {
    #[error("networking operation is not yet implemented: {0}")]
    NotImplemented(&'static str),
}

const DARWIN_AF_UNSPEC: c_int = 0;
const DARWIN_AF_UNIX: c_int = 1;
const DARWIN_AF_INET: c_int = 2;
const DARWIN_AF_INET6: c_int = 30;

const DARWIN_SOL_SOCKET: c_int = 0xffff;
const DARWIN_EVFILT_READ: i16 = -1;
const DARWIN_EVFILT_WRITE: i16 = -2;
const DARWIN_EVFILT_USER: i16 = -10;
const DARWIN_EV_ADD: u16 = 0x0001;
const DARWIN_EV_DELETE: u16 = 0x0002;
const DARWIN_EV_ONESHOT: u16 = 0x0010;
const DARWIN_EV_CLEAR: u16 = 0x0020;
const DARWIN_EV_RECEIPT: u16 = 0x0040;
const DARWIN_EV_EOF: u16 = 0x8000;
const DARWIN_EV_ERROR: u16 = 0x4000;
const DARWIN_NOTE_TRIGGER: u32 = 0x0100_0000;

struct UserEventEntry {
    efd: c_int,
    token: u64,
    udata: usize,
    clear_on_read: bool,
}

#[derive(Debug, Clone, Copy, Default)]
struct FdInterest {
    read: bool,
    write: bool,
    clear: bool,
    oneshot: bool,
    read_udata: usize,
    write_udata: usize,
}

#[derive(Debug, Clone)]
enum TokenTarget {
    User {
        ident: usize,
        udata: usize,
        drain_efd: Option<c_int>,
    },
    Fd {
        kq: c_int,
        fd: c_int,
    },
}

#[derive(Default)]
struct KqueueState {
    next_token: u64,
    /// `(kq, ident)` -> `UserEventEntry` for `EVFILT_USER`.
    user_events: std::collections::HashMap<(c_int, usize), UserEventEntry>,
    /// `(kq, fd)` -> merged READ/WRITE epoll interest (XNU tracks filters independently).
    fd_interests: std::collections::HashMap<(c_int, c_int), (u64, FdInterest)>,
    /// `epoll_event.u64` token -> target metadata.
    tokens: std::collections::HashMap<u64, TokenTarget>,
}

fn kqueue_state() -> &'static std::sync::Mutex<KqueueState> {
    static STATE: std::sync::OnceLock<std::sync::Mutex<KqueueState>> = std::sync::OnceLock::new();
    STATE.get_or_init(|| {
        std::sync::Mutex::new(KqueueState {
            next_token: 1,
            user_events: std::collections::HashMap::new(),
            fd_interests: std::collections::HashMap::new(),
            tokens: std::collections::HashMap::new(),
        })
    })
}

/// Darwin `struct addrinfo` layout on `x86_64` (`ai_canonname` precedes `ai_addr`).
#[repr(C)]
pub struct DarwinAddrInfo {
    pub ai_flags: c_int,
    pub ai_family: c_int,
    pub ai_socktype: c_int,
    pub ai_protocol: c_int,
    pub ai_addrlen: libc::socklen_t,
    pub ai_canonname: *mut c_char,
    pub ai_addr: *mut libc::sockaddr,
    pub ai_next: *mut DarwinAddrInfo,
}

/// Darwin `struct kevent` layout on 64-bit `x86_64`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct DarwinKevent {
    pub ident: usize,
    pub filter: i16,
    pub flags: u16,
    pub fflags: u32,
    pub data: isize,
    pub udata: *mut c_void,
}

#[must_use]
pub fn darwin_af_to_linux(family: c_int) -> c_int {
    match family {
        DARWIN_AF_UNSPEC => libc::AF_UNSPEC,
        DARWIN_AF_UNIX => libc::AF_UNIX,
        DARWIN_AF_INET => libc::AF_INET,
        DARWIN_AF_INET6 => libc::AF_INET6,
        other => other,
    }
}

#[must_use]
pub fn linux_af_to_darwin(family: c_int) -> c_int {
    match family {
        libc::AF_UNSPEC => DARWIN_AF_UNSPEC,
        libc::AF_UNIX => DARWIN_AF_UNIX,
        libc::AF_INET => DARWIN_AF_INET,
        libc::AF_INET6 => DARWIN_AF_INET6,
        other => other,
    }
}

/// Translates a Darwin `sockaddr` into a Linux `sockaddr_storage`.
///
/// # Safety
/// `src` must be readable for `len` bytes.
pub unsafe fn darwin_to_linux_sockaddr(
    src: *const c_void,
    len: libc::socklen_t,
) -> Option<(libc::sockaddr_storage, libc::socklen_t)> {
    if src.is_null() || (len as usize) < 2 {
        return None;
    }
    // SAFETY: Caller guarantees `src` has at least `len` bytes.
    let bytes = unsafe { std::slice::from_raw_parts(src.cast::<u8>(), len as usize) };
    let darwin_family = c_int::from(bytes[1]);
    let linux_family = darwin_af_to_linux(darwin_family);

    // SAFETY: Zero-initialized `sockaddr_storage`.
    let mut storage: libc::sockaddr_storage = unsafe { std::mem::zeroed() };
    let storage_bytes = unsafe {
        std::slice::from_raw_parts_mut(
            (&raw mut storage).cast::<u8>(),
            std::mem::size_of::<libc::sockaddr_storage>(),
        )
    };

    match linux_family {
        libc::AF_INET => {
            let copy_len = (len as usize).min(std::mem::size_of::<libc::sockaddr_in>());
            storage_bytes[..copy_len].copy_from_slice(&bytes[..copy_len]);
            let fam_bytes = (libc::AF_INET as u16).to_ne_bytes();
            storage_bytes[0] = fam_bytes[0];
            storage_bytes[1] = fam_bytes[1];
            Some((
                storage,
                std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t,
            ))
        }
        libc::AF_INET6 => {
            let copy_len = (len as usize).min(std::mem::size_of::<libc::sockaddr_in6>());
            storage_bytes[..copy_len].copy_from_slice(&bytes[..copy_len]);
            let fam_bytes = (libc::AF_INET6 as u16).to_ne_bytes();
            storage_bytes[0] = fam_bytes[0];
            storage_bytes[1] = fam_bytes[1];
            Some((
                storage,
                std::mem::size_of::<libc::sockaddr_in6>() as libc::socklen_t,
            ))
        }
        libc::AF_UNIX => {
            let path_len = (len as usize).saturating_sub(2).min(108);
            let fam_bytes = (libc::AF_UNIX as u16).to_ne_bytes();
            storage_bytes[0] = fam_bytes[0];
            storage_bytes[1] = fam_bytes[1];
            storage_bytes[2..2 + path_len].copy_from_slice(&bytes[2..2 + path_len]);
            Some((storage, (2 + path_len) as libc::socklen_t))
        }
        _ => None,
    }
}

/// Writes a Linux `sockaddr_storage` into a Darwin `sockaddr` buffer.
///
/// # Safety
/// `dst` must be writable for `*dst_len` bytes, and `dst_len` must be non-null.
pub unsafe fn linux_to_darwin_sockaddr(
    src: &libc::sockaddr_storage,
    src_len: libc::socklen_t,
    dst: *mut c_void,
    dst_len: *mut libc::socklen_t,
) {
    if dst.is_null() || dst_len.is_null() {
        return;
    }
    // SAFETY: Reading `src` bytes inside valid stack `sockaddr_storage`.
    let src_bytes = unsafe {
        std::slice::from_raw_parts(
            (src as *const libc::sockaddr_storage).cast::<u8>(),
            (src_len as usize).min(std::mem::size_of::<libc::sockaddr_storage>()),
        )
    };
    if src_bytes.len() < 2 {
        return;
    }
    let linux_fam = c_int::from(u16::from_ne_bytes([src_bytes[0], src_bytes[1]]));
    let darwin_fam = linux_af_to_darwin(linux_fam) as u8;
    // SAFETY: `dst_len` is valid and non-null.
    let capacity = unsafe { *dst_len } as usize;
    let darwin_total = match linux_fam {
        libc::AF_INET => std::mem::size_of::<libc::sockaddr_in>(),
        libc::AF_INET6 => std::mem::size_of::<libc::sockaddr_in6>(),
        _ => src_bytes.len(),
    };
    let to_copy = capacity.min(darwin_total).min(src_bytes.len());
    // SAFETY: Caller guarantees `dst` is writable for `capacity` bytes.
    let dst_bytes = unsafe { std::slice::from_raw_parts_mut(dst.cast::<u8>(), to_copy) };
    dst_bytes.copy_from_slice(&src_bytes[..to_copy]);
    if to_copy >= 2 {
        dst_bytes[0] = darwin_total as u8;
        dst_bytes[1] = darwin_fam;
    }
    // SAFETY: Writing actual Darwin sockaddr length back.
    unsafe { *dst_len = darwin_total as libc::socklen_t };
}

/// Darwin `socket(2)`.
pub extern "C" fn darwin_socket(domain: c_int, ty: c_int, protocol: c_int) -> c_int {
    let linux_domain = darwin_af_to_linux(domain);
    // SAFETY: Calling Linux `socket` with translated family.
    let rc = unsafe { libc::socket(linux_domain, ty, protocol) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// Darwin `socketpair(2)`.
///
/// `AF_UNIX` and `SOCK_STREAM`/`SOCK_DGRAM` share the same numeric values on
/// Darwin and Linux; Darwin's `SOCK_NONBLOCK`/`SOCK_CLOEXEC` flags differ and
/// are translated here.
///
/// # Safety
/// `sv` must be a writable array of two `c_int` descriptors.
pub unsafe extern "C" fn darwin_socketpair(
    domain: c_int,
    ty: c_int,
    protocol: c_int,
    sv: *mut c_int,
) -> c_int {
    if sv.is_null() {
        // SAFETY: Linux errno location is always valid for the current thread.
        unsafe { *libc::__errno_location() = libc::EINVAL };
        return -1;
    }
    let linux_domain = darwin_af_to_linux(domain);
    const DARWIN_SOCK_NONBLOCK: c_int = 0x0004;
    const DARWIN_SOCK_CLOEXEC: c_int = 0x1000_0000;
    let mut base_type = ty & !(DARWIN_SOCK_NONBLOCK | DARWIN_SOCK_CLOEXEC);
    if ty & DARWIN_SOCK_NONBLOCK != 0 {
        base_type |= libc::SOCK_NONBLOCK;
    }
    if ty & DARWIN_SOCK_CLOEXEC != 0 {
        base_type |= libc::SOCK_CLOEXEC;
    }
    // SAFETY: caller provides a writable `sv` of two ints.
    let rc = unsafe { libc::socketpair(linux_domain, base_type, protocol, sv) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// Darwin `bind(2)`.
///
/// # Safety
/// `addr` must point to a valid Darwin `sockaddr` of length `addrlen`.
pub unsafe extern "C" fn darwin_bind(
    sockfd: c_int,
    addr: *const c_void,
    addrlen: libc::socklen_t,
) -> c_int {
    // SAFETY: Caller provides readable `addr` of `addrlen` bytes.
    let Some((linux_addr, linux_len)) = (unsafe { darwin_to_linux_sockaddr(addr, addrlen) }) else {
        return -1;
    };
    // SAFETY: `linux_addr` is valid for `linux_len` bytes.
    let rc = unsafe { libc::bind(sockfd, (&raw const linux_addr).cast(), linux_len) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// Darwin `connect(2)`.
///
/// # Safety
/// `addr` must point to a valid Darwin `sockaddr` of length `addrlen`.
pub unsafe extern "C" fn darwin_connect(
    sockfd: c_int,
    addr: *const c_void,
    addrlen: libc::socklen_t,
) -> c_int {
    // SAFETY: Caller provides readable `addr` of `addrlen` bytes.
    let Some((linux_addr, linux_len)) = (unsafe { darwin_to_linux_sockaddr(addr, addrlen) }) else {
        return -1;
    };
    // SAFETY: `linux_addr` is valid for `linux_len` bytes.
    let rc = unsafe { libc::connect(sockfd, (&raw const linux_addr).cast(), linux_len) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// Darwin `listen(2)`.
pub extern "C" fn darwin_listen(sockfd: c_int, backlog: c_int) -> c_int {
    // SAFETY: Standard POSIX `listen`.
    let rc = unsafe { libc::listen(sockfd, backlog) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// Darwin `accept(2)`.
///
/// # Safety
/// If `addr` is non-null, `addrlen` must be non-null and `addr` writable for `*addrlen` bytes.
pub unsafe extern "C" fn darwin_accept(
    sockfd: c_int,
    addr: *mut c_void,
    addrlen: *mut libc::socklen_t,
) -> c_int {
    if addr.is_null() || addrlen.is_null() {
        // SAFETY: Null pointers are explicitly valid for `accept`.
        let fd = unsafe { libc::accept(sockfd, ptr::null_mut(), ptr::null_mut()) };
        if fd < 0 {
            sync_darwin_errno_from_host();
        }
        return fd;
    }
    // SAFETY: Zeroed storage for peer address.
    let mut storage: libc::sockaddr_storage = unsafe { std::mem::zeroed() };
    let mut slen = std::mem::size_of::<libc::sockaddr_storage>() as libc::socklen_t;
    // SAFETY: `storage` and `slen` are valid stack pointers.
    let fd = unsafe { libc::accept(sockfd, (&raw mut storage).cast(), &raw mut slen) };
    if fd >= 0 {
        // SAFETY: Caller provides writable `addr` and `addrlen`.
        unsafe { linux_to_darwin_sockaddr(&storage, slen, addr, addrlen) };
    } else {
        let err = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
        if err != libc::EAGAIN {
            tracing::warn!("darwin_accept listening_fd={sockfd} failed host_errno={err}");
        }
        sync_darwin_errno_from_host();
    }
    fd
}

/// Darwin `send(2)` avoiding SIGPIPE and syncing Darwin errno.
///
/// # Safety
/// `buf` must be readable for `len` bytes.
pub unsafe extern "C" fn darwin_send(
    sockfd: c_int,
    buf: *const c_void,
    len: usize,
    flags: c_int,
) -> isize {
    let rc = unsafe { libc::send(sockfd, buf, len, flags | libc::MSG_NOSIGNAL) };
    if rc < 0 {
        let err = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
        if err != libc::EAGAIN {
            tracing::warn!("darwin_send fd={sockfd} rc={rc} host_errno={err}");
        }
        sync_darwin_errno_from_host();
    }
    rc
}

/// Darwin `recv(2)` syncing Darwin errno.
///
/// # Safety
/// `buf` must be writable for `len` bytes.
pub unsafe extern "C" fn darwin_recv(
    sockfd: c_int,
    buf: *mut c_void,
    len: usize,
    flags: c_int,
) -> isize {
    // SAFETY: Caller provides valid `buf`.
    let rc = unsafe { libc::recv(sockfd, buf, len, flags) };
    if rc < 0 {
        let err = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
        if err != libc::EAGAIN {
            tracing::warn!("darwin_recv fd={sockfd} rc={rc} host_errno={err}");
        }
        sync_darwin_errno_from_host();
    }
    rc
}

/// Darwin `shutdown(2)` syncing Darwin errno.
pub extern "C" fn darwin_shutdown(sockfd: c_int, how: c_int) -> c_int {
    let rc = unsafe { libc::shutdown(sockfd, how) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// Darwin `sendto(2)`.
///
/// # Safety
/// `buf` must be readable for `len` bytes; `dest_addr` (if non-null) readable for `addrlen` bytes.
pub unsafe extern "C" fn darwin_sendto(
    sockfd: c_int,
    buf: *const c_void,
    len: usize,
    flags: c_int,
    dest_addr: *const c_void,
    addrlen: libc::socklen_t,
) -> isize {
    let send_flags = flags | libc::MSG_NOSIGNAL;
    if dest_addr.is_null() {
        // SAFETY: Caller provides valid `buf`.
        let rc = unsafe { libc::sendto(sockfd, buf, len, send_flags, ptr::null(), 0) };
        if rc < 0 {
            sync_darwin_errno_from_host();
        }
        return rc;
    }
    // SAFETY: Caller provides readable `dest_addr`.
    let Some((linux_addr, linux_len)) = (unsafe { darwin_to_linux_sockaddr(dest_addr, addrlen) })
    else {
        set_darwin_errno(libc::EINVAL);
        return -1;
    };
    // SAFETY: Caller provides valid `buf` and `linux_addr` is valid.
    let rc = unsafe {
        libc::sendto(
            sockfd,
            buf,
            len,
            send_flags,
            (&raw const linux_addr).cast(),
            linux_len,
        )
    };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// Darwin `recvfrom(2)`.
///
/// # Safety
/// `buf` must be writable for `len` bytes; `src_addr` / `addrlen` valid if non-null.
pub unsafe extern "C" fn darwin_recvfrom(
    sockfd: c_int,
    buf: *mut c_void,
    len: usize,
    flags: c_int,
    src_addr: *mut c_void,
    addrlen: *mut libc::socklen_t,
) -> isize {
    if src_addr.is_null() || addrlen.is_null() {
        // SAFETY: Caller provides valid `buf`.
        let rc =
            unsafe { libc::recvfrom(sockfd, buf, len, flags, ptr::null_mut(), ptr::null_mut()) };
        if rc < 0 {
            sync_darwin_errno_from_host();
        }
        return rc;
    }
    // SAFETY: Zeroed stack `sockaddr_storage`.
    let mut storage: libc::sockaddr_storage = unsafe { std::mem::zeroed() };
    let mut slen = std::mem::size_of::<libc::sockaddr_storage>() as libc::socklen_t;
    // SAFETY: Valid buffers.
    let rc = unsafe {
        libc::recvfrom(
            sockfd,
            buf,
            len,
            flags,
            (&raw mut storage).cast(),
            &raw mut slen,
        )
    };
    if rc >= 0 {
        // SAFETY: Caller provides writable `src_addr` and `addrlen`.
        unsafe { linux_to_darwin_sockaddr(&storage, slen, src_addr, addrlen) };
    } else {
        sync_darwin_errno_from_host();
    }
    rc
}

/// Darwin `getsockname(2)`.
///
/// # Safety
/// `addr` and `addrlen` must be valid writable pointers.
pub unsafe extern "C" fn darwin_getsockname(
    sockfd: c_int,
    addr: *mut c_void,
    addrlen: *mut libc::socklen_t,
) -> c_int {
    // SAFETY: Zeroed stack `sockaddr_storage`.
    let mut storage: libc::sockaddr_storage = unsafe { std::mem::zeroed() };
    let mut slen = std::mem::size_of::<libc::sockaddr_storage>() as libc::socklen_t;
    // SAFETY: Valid stack buffers.
    let rc = unsafe { libc::getsockname(sockfd, (&raw mut storage).cast(), &raw mut slen) };
    if rc == 0 {
        // SAFETY: Caller provides writable `addr` and `addrlen`.
        unsafe { linux_to_darwin_sockaddr(&storage, slen, addr, addrlen) };
    }
    rc
}

/// Darwin `getpeername(2)`.
///
/// # Safety
/// `addr` and `addrlen` must be valid writable pointers.
pub unsafe extern "C" fn darwin_getpeername(
    sockfd: c_int,
    addr: *mut c_void,
    addrlen: *mut libc::socklen_t,
) -> c_int {
    // SAFETY: Zeroed stack `sockaddr_storage`.
    let mut storage: libc::sockaddr_storage = unsafe { std::mem::zeroed() };
    let mut slen = std::mem::size_of::<libc::sockaddr_storage>() as libc::socklen_t;
    // SAFETY: Valid stack buffers.
    let rc = unsafe { libc::getpeername(sockfd, (&raw mut storage).cast(), &raw mut slen) };
    if rc == 0 {
        // SAFETY: Caller provides writable `addr` and `addrlen`.
        unsafe { linux_to_darwin_sockaddr(&storage, slen, addr, addrlen) };
    }
    rc
}

fn translate_sockopt(level: c_int, optname: c_int) -> Option<(c_int, c_int)> {
    match level {
        DARWIN_SOL_SOCKET => {
            let linux_opt = match optname {
                0x0001 => libc::SO_DEBUG,
                0x0004 => libc::SO_REUSEADDR,
                0x0008 => libc::SO_KEEPALIVE,
                0x0010 => libc::SO_DONTROUTE,
                0x0020 => libc::SO_BROADCAST,
                0x0080 => libc::SO_LINGER,
                0x0200 => libc::SO_REUSEPORT,
                0x1001 => libc::SO_SNDBUF,
                0x1002 => libc::SO_RCVBUF,
                0x1005 => libc::SO_SNDTIMEO,
                0x1006 => libc::SO_RCVTIMEO,
                0x1007 => libc::SO_ERROR,
                0x1008 => libc::SO_TYPE,
                _ => return None,
            };
            Some((libc::SOL_SOCKET, linux_opt))
        }
        libc::IPPROTO_IP => {
            let linux_opt = match optname {
                3 => libc::IP_TOS,
                4 => libc::IP_TTL,
                9 => libc::IP_MULTICAST_IF,
                10 => libc::IP_MULTICAST_TTL,
                11 => libc::IP_MULTICAST_LOOP,
                12 => libc::IP_ADD_MEMBERSHIP,
                13 => libc::IP_DROP_MEMBERSHIP,
                _ => return None,
            };
            Some((libc::IPPROTO_IP, linux_opt))
        }
        libc::IPPROTO_IPV6 => {
            let linux_opt = match optname {
                9 => libc::IPV6_MULTICAST_IF,
                10 => libc::IPV6_MULTICAST_HOPS,
                11 => libc::IPV6_MULTICAST_LOOP,
                12 => libc::IPV6_ADD_MEMBERSHIP,
                13 => libc::IPV6_DROP_MEMBERSHIP,
                27 => libc::IPV6_V6ONLY,
                _ => return None,
            };
            Some((libc::IPPROTO_IPV6, linux_opt))
        }
        libc::IPPROTO_TCP => {
            let linux_opt = match optname {
                1 => libc::TCP_NODELAY,
                0x10 => libc::TCP_KEEPIDLE,
                0x101 => libc::TCP_KEEPINTVL,
                0x102 => libc::TCP_KEEPCNT,
                _ => return None,
            };
            Some((libc::IPPROTO_TCP, linux_opt))
        }
        _ => None,
    }
}

/// Darwin `setsockopt(2)`.
///
/// # Safety
/// `optval` must be readable for `optlen` bytes.
pub unsafe extern "C" fn darwin_setsockopt(
    sockfd: c_int,
    level: c_int,
    optname: c_int,
    optval: *const c_void,
    optlen: libc::socklen_t,
) -> c_int {
    // Darwin `SO_NOSIGPIPE` (0x1022): Linux avoids SIGPIPE per-send (`MSG_NOSIGNAL`)
    // or via process signal disposition; accept as a benign no-op so sockets initialize.
    if level == DARWIN_SOL_SOCKET && optname == 0x1022 {
        return 0;
    }
    let Some((l_level, l_opt)) = translate_sockopt(level, optname) else {
        tracing::warn!("Unsupported Darwin setsockopt level=0x{level:x} optname=0x{optname:x}");
        set_darwin_errno(DARWIN_ENOPROTOOPT);
        return -1;
    };
    // SAFETY: Caller provides valid `optval` for `optlen` bytes.
    let rc = unsafe { libc::setsockopt(sockfd, l_level, l_opt, optval, optlen) };
    if rc < 0 {
        let err = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
        tracing::warn!(
            "darwin_setsockopt failed: fd={sockfd} level={level:#x} opt={optname:#x} (linux {l_level}/{l_opt}) optlen={optlen} host_errno={err}"
        );
        sync_darwin_errno_from_host();
    }
    rc
}

/// Darwin `getsockopt(2)`.
///
/// # Safety
/// `optval` and `optlen` must be valid writable pointers.
pub unsafe extern "C" fn darwin_getsockopt(
    sockfd: c_int,
    level: c_int,
    optname: c_int,
    optval: *mut c_void,
    optlen: *mut libc::socklen_t,
) -> c_int {
    let Some((l_level, l_opt)) = translate_sockopt(level, optname) else {
        tracing::warn!("Unsupported Darwin getsockopt level=0x{level:x} optname=0x{optname:x}");
        set_darwin_errno(DARWIN_ENOPROTOOPT);
        return -1;
    };
    // SAFETY: Caller provides writable `optval` and `optlen`.
    let rc = unsafe { libc::getsockopt(sockfd, l_level, l_opt, optval, optlen) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

extern "C" {
    fn inet_pton(af: c_int, src: *const c_char, dst: *mut c_void) -> c_int;
    fn inet_ntop(
        af: c_int,
        src: *const c_void,
        dst: *mut c_char,
        size: libc::socklen_t,
    ) -> *const c_char;
}

/// Darwin `inet_pton(3)`.
///
/// # Safety
/// `src` must be a valid C string and `dst` writable for the address family size.
pub unsafe extern "C" fn darwin_inet_pton(
    af: c_int,
    src: *const c_char,
    dst: *mut c_void,
) -> c_int {
    // SAFETY: Caller passes valid pointers; host glibc provides `inet_pton`.
    unsafe { inet_pton(darwin_af_to_linux(af), src, dst) }
}

/// Darwin `inet_ntop(3)`.
///
/// # Safety
/// `src` must point to a valid network address and `dst` must be writable for `size` bytes.
pub unsafe extern "C" fn darwin_inet_ntop(
    af: c_int,
    src: *const c_void,
    dst: *mut c_char,
    size: libc::socklen_t,
) -> *const c_char {
    // SAFETY: Caller passes valid pointers; host glibc provides `inet_ntop`.
    unsafe { inet_ntop(darwin_af_to_linux(af), src, dst, size) }
}

/// Darwin `getaddrinfo(3)` translating `addrinfo` field order and `sockaddr` headers.
///
/// # Safety
/// Pointers must follow POSIX `getaddrinfo` preconditions.
pub unsafe extern "C" fn darwin_getaddrinfo(
    node: *const c_char,
    service: *const c_char,
    hints: *const DarwinAddrInfo,
    res: *mut *mut DarwinAddrInfo,
) -> c_int {
    if res.is_null() {
        return libc::EAI_FAIL;
    }

    let linux_hints = if hints.is_null() {
        None
    } else {
        // SAFETY: Caller guarantees `hints` is readable.
        let h = unsafe { &*hints };
        Some(libc::addrinfo {
            ai_flags: h.ai_flags,
            ai_family: darwin_af_to_linux(h.ai_family),
            ai_socktype: h.ai_socktype,
            ai_protocol: h.ai_protocol,
            ai_addrlen: 0,
            ai_addr: ptr::null_mut(),
            ai_canonname: ptr::null_mut(),
            ai_next: ptr::null_mut(),
        })
    };

    let mut linux_res: *mut libc::addrinfo = ptr::null_mut();
    let hints_ptr = linux_hints
        .as_ref()
        .map_or(ptr::null(), |h| h as *const libc::addrinfo);

    // SAFETY: Standard POSIX `getaddrinfo`.
    let rc = unsafe { libc::getaddrinfo(node, service, hints_ptr, &raw mut linux_res) };
    if rc != 0 {
        return rc;
    }

    let mut head: *mut DarwinAddrInfo = ptr::null_mut();
    let mut tail: *mut *mut DarwinAddrInfo = &raw mut head;
    let mut cur = linux_res;

    while !cur.is_null() {
        // SAFETY: `cur` is a valid node from `libc::getaddrinfo`.
        let node_ref = unsafe { &*cur };
        let canon = if node_ref.ai_canonname.is_null() {
            ptr::null_mut()
        } else {
            // SAFETY: Valid C string from `getaddrinfo`.
            let cstr = unsafe { CStr::from_ptr(node_ref.ai_canonname) };
            let bytes = cstr.to_bytes_with_nul();
            // SAFETY: Allocates NUL-terminated buffer via `libc::malloc` freed in `darwin_freeaddrinfo`.
            let dup = unsafe { libc::malloc(bytes.len()) }.cast::<u8>();
            if !dup.is_null() {
                // SAFETY: `dup` is valid for `bytes.len()` bytes.
                unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), dup, bytes.len()) };
            }
            dup.cast::<c_char>()
        };

        let mut addr_len = node_ref.ai_addrlen;
        let addr_buf = if node_ref.ai_addr.is_null() || addr_len == 0 {
            ptr::null_mut()
        } else {
            // SAFETY: `ai_addr` points to `ai_addrlen` bytes.
            let mut storage: libc::sockaddr_storage = unsafe { std::mem::zeroed() };
            let copy_len = (addr_len as usize).min(std::mem::size_of::<libc::sockaddr_storage>());
            // SAFETY: Copies Linux sockaddr bytes into aligned `sockaddr_storage`.
            unsafe {
                ptr::copy_nonoverlapping(
                    node_ref.ai_addr.cast::<u8>(),
                    (&raw mut storage).cast::<u8>(),
                    copy_len,
                );
            }
            // SAFETY: Allocates buffer freed in `darwin_freeaddrinfo`.
            let out = unsafe { libc::malloc(copy_len.max(28)) };
            if !out.is_null() {
                let mut out_len = copy_len.max(28) as libc::socklen_t;
                // SAFETY: `out` has `out_len` writable bytes.
                unsafe { linux_to_darwin_sockaddr(&storage, addr_len, out, &raw mut out_len) };
                addr_len = out_len;
            }
            out.cast::<libc::sockaddr>()
        };

        let boxed = Box::into_raw(Box::new(DarwinAddrInfo {
            ai_flags: node_ref.ai_flags,
            ai_family: linux_af_to_darwin(node_ref.ai_family),
            ai_socktype: node_ref.ai_socktype,
            ai_protocol: node_ref.ai_protocol,
            ai_addrlen: addr_len,
            ai_canonname: canon,
            ai_addr: addr_buf,
            ai_next: ptr::null_mut(),
        }));
        // SAFETY: `tail` points to `head` or previous node's `ai_next`.
        unsafe { *tail = boxed };
        // SAFETY: `boxed` was just allocated.
        tail = unsafe { &raw mut (*boxed).ai_next };
        cur = node_ref.ai_next;
    }

    // SAFETY: `linux_res` came from `libc::getaddrinfo`.
    unsafe { libc::freeaddrinfo(linux_res) };
    // SAFETY: Caller guarantees `res` is writable.
    unsafe { *res = head };
    0
}

/// Darwin `freeaddrinfo(3)` freeing nodes allocated by [`darwin_getaddrinfo`].
///
/// # Safety
/// `ai` must be null or a list returned by [`darwin_getaddrinfo`].
pub unsafe extern "C" fn darwin_freeaddrinfo(mut ai: *mut DarwinAddrInfo) {
    while !ai.is_null() {
        // SAFETY: `ai` was allocated via `Box::into_raw` in `darwin_getaddrinfo`.
        let node = unsafe { Box::from_raw(ai) };
        if !node.ai_canonname.is_null() {
            // SAFETY: Allocated with `libc::malloc`.
            unsafe { libc::free(node.ai_canonname.cast()) };
        }
        if !node.ai_addr.is_null() {
            // SAFETY: Allocated with `libc::malloc`.
            unsafe { libc::free(node.ai_addr.cast()) };
        }
        ai = node.ai_next;
    }
}

/// Darwin `kqueue(2)` backed by Linux `epoll_create1`.
pub extern "C" fn darwin_kqueue() -> c_int {
    // SAFETY: Creates a new close-on-exec epoll instance.
    let fd = unsafe { libc::epoll_create1(libc::EPOLL_CLOEXEC) };
    if fd < 0 {
        sync_darwin_errno_from_host();
    }
    fd
}

/// Darwin `kevent(2)` supporting `EVFILT_READ`, `EVFILT_WRITE`, and `EVFILT_USER` on Linux `epoll`.
///
/// # Safety
/// `changelist` must be readable for `nchanges` entries and `eventlist` writable for `nevents` entries.
pub unsafe extern "C" fn darwin_kevent(
    kq: c_int,
    changelist: *const DarwinKevent,
    nchanges: c_int,
    eventlist: *mut DarwinKevent,
    nevents: c_int,
    timeout: *const libc::timespec,
) -> c_int {
    let mut receipts: Vec<DarwinKevent> = Vec::new();
    if nchanges > 0 && !changelist.is_null() {
        // SAFETY: Caller guarantees `changelist` has `nchanges` readable entries.
        let changes = unsafe { std::slice::from_raw_parts(changelist, nchanges as usize) }.to_vec();
        for ev in changes {
            let want_receipt = (ev.flags & DARWIN_EV_RECEIPT) != 0;
            if ev.filter == DARWIN_EVFILT_USER {
                let mut st = kqueue_state().lock().unwrap();
                if (ev.flags & DARWIN_EV_DELETE) != 0 {
                    if let Some(entry) = st.user_events.remove(&(kq, ev.ident)) {
                        st.tokens.remove(&entry.token);
                        unsafe {
                            libc::epoll_ctl(kq, libc::EPOLL_CTL_DEL, entry.efd, ptr::null_mut());
                            libc::close(entry.efd);
                        }
                    }
                    if want_receipt {
                        receipts.push(DarwinKevent {
                            flags: ev.flags | DARWIN_EV_ERROR,
                            data: 0,
                            ..ev
                        });
                    }
                    continue;
                }
                if (ev.flags & DARWIN_EV_ADD) != 0 {
                    let clear = (ev.flags & DARWIN_EV_CLEAR) != 0;
                    let (efd, token) = if let Some(entry) = st.user_events.get_mut(&(kq, ev.ident))
                    {
                        entry.udata = ev.udata as usize;
                        entry.clear_on_read = clear;
                        (entry.efd, entry.token)
                    } else {
                        let efd =
                            unsafe { libc::eventfd(0, libc::EFD_NONBLOCK | libc::EFD_CLOEXEC) };
                        if efd < 0 {
                            if want_receipt {
                                receipts.push(DarwinKevent {
                                    flags: ev.flags | DARWIN_EV_ERROR,
                                    data: (unsafe { *libc::__errno_location() }) as isize,
                                    ..ev
                                });
                            }
                            continue;
                        }
                        let token = st.next_token;
                        st.next_token += 1;
                        st.user_events.insert(
                            (kq, ev.ident),
                            UserEventEntry {
                                efd,
                                token,
                                udata: ev.udata as usize,
                                clear_on_read: clear,
                            },
                        );
                        (efd, token)
                    };
                    st.tokens.insert(
                        token,
                        TokenTarget::User {
                            ident: ev.ident,
                            udata: ev.udata as usize,
                            drain_efd: clear.then_some(efd),
                        },
                    );
                    let mut ep_events = libc::EPOLLIN as u32;
                    if clear {
                        ep_events |= libc::EPOLLET as u32;
                    }
                    if (ev.flags & DARWIN_EV_ONESHOT) != 0 {
                        ep_events |= libc::EPOLLONESHOT as u32;
                    }
                    let mut ep_ev = libc::epoll_event {
                        events: ep_events,
                        u64: token,
                    };
                    let rc =
                        unsafe { libc::epoll_ctl(kq, libc::EPOLL_CTL_ADD, efd, &raw mut ep_ev) };
                    if rc != 0 {
                        unsafe { libc::epoll_ctl(kq, libc::EPOLL_CTL_MOD, efd, &raw mut ep_ev) };
                    }
                }
                if (ev.fflags & DARWIN_NOTE_TRIGGER) != 0 {
                    if let Some(entry) = st.user_events.get(&(kq, ev.ident)) {
                        let one: u64 = 1;
                        unsafe { libc::write(entry.efd, (&raw const one).cast(), 8) };
                    }
                }
                if want_receipt {
                    receipts.push(DarwinKevent {
                        flags: ev.flags | DARWIN_EV_ERROR,
                        data: 0,
                        ..ev
                    });
                }
                continue;
            }

            let fd = ev.ident as c_int;
            if ev.filter != DARWIN_EVFILT_READ && ev.filter != DARWIN_EVFILT_WRITE {
                tracing::warn!("Unsupported kevent filter {}", ev.filter);
                if want_receipt {
                    receipts.push(DarwinKevent {
                        flags: ev.flags | DARWIN_EV_ERROR,
                        data: libc::EINVAL as isize,
                        ..ev
                    });
                }
                continue;
            }

            let is_add = (ev.flags & DARWIN_EV_ADD) != 0;
            let is_delete = (ev.flags & DARWIN_EV_DELETE) != 0;
            let is_clear = (ev.flags & DARWIN_EV_CLEAR) != 0;
            let is_oneshot = (ev.flags & DARWIN_EV_ONESHOT) != 0;

            let (token, interest, remove_entry) = {
                let mut st = kqueue_state().lock().unwrap();
                let next_tok = st.next_token;
                let inserted = !st.fd_interests.contains_key(&(kq, fd));
                if inserted {
                    st.next_token += 1;
                }
                let entry = st
                    .fd_interests
                    .entry((kq, fd))
                    .or_insert_with(|| (next_tok, FdInterest::default()));
                let tok = entry.0;
                if is_delete {
                    if ev.filter == DARWIN_EVFILT_READ {
                        entry.1.read = false;
                    } else {
                        entry.1.write = false;
                    }
                } else if is_add {
                    if ev.filter == DARWIN_EVFILT_READ {
                        entry.1.read = true;
                        entry.1.read_udata = ev.udata as usize;
                    } else {
                        entry.1.write = true;
                        entry.1.write_udata = ev.udata as usize;
                    }
                    if is_clear {
                        entry.1.clear = true;
                    }
                    if is_oneshot {
                        entry.1.oneshot = true;
                    }
                }
                let int = entry.1;
                let empty = !int.read && !int.write;
                if empty {
                    st.fd_interests.remove(&(kq, fd));
                    st.tokens.remove(&tok);
                } else {
                    st.tokens.insert(tok, TokenTarget::Fd { kq, fd });
                }
                (tok, int, empty)
            };

            let rc = if remove_entry {
                if is_delete || is_add {
                    // SAFETY: Valid `kq` and `fd`.
                    unsafe { libc::epoll_ctl(kq, libc::EPOLL_CTL_DEL, fd, ptr::null_mut()) }
                } else {
                    0
                }
            } else {
                let mut ep_events = 0u32;
                if interest.read {
                    ep_events |= libc::EPOLLIN as u32;
                }
                if interest.write {
                    ep_events |= libc::EPOLLOUT as u32;
                }
                if interest.clear {
                    ep_events |= libc::EPOLLET as u32;
                }
                if interest.oneshot {
                    ep_events |= libc::EPOLLONESHOT as u32;
                }
                let mut ep_ev = libc::epoll_event {
                    events: ep_events,
                    u64: token,
                };
                // SAFETY: `ep_ev` is valid on stack.
                let r = unsafe { libc::epoll_ctl(kq, libc::EPOLL_CTL_ADD, fd, &raw mut ep_ev) };
                if r != 0 {
                    // SAFETY: Update merged READ/WRITE mask on existing registration.
                    unsafe { libc::epoll_ctl(kq, libc::EPOLL_CTL_MOD, fd, &raw mut ep_ev) }
                } else {
                    0
                }
            };
            if want_receipt {
                let err = if rc != 0 {
                    linux_errno_to_darwin(unsafe { *libc::__errno_location() }) as isize
                } else {
                    0
                };
                receipts.push(DarwinKevent {
                    flags: ev.flags | DARWIN_EV_ERROR,
                    data: err,
                    ..ev
                });
            }
        }
    }

    if nevents <= 0 || eventlist.is_null() {
        return 0;
    }

    if !receipts.is_empty() {
        let count = receipts.len().min(nevents as usize);
        let out_slice = unsafe { std::slice::from_raw_parts_mut(eventlist, count) };
        out_slice.copy_from_slice(&receipts[..count]);
        return count as c_int;
    }

    let timeout_ms: c_int = if timeout.is_null() {
        -1
    } else {
        // SAFETY: Caller guarantees `timeout` is readable.
        let ts = unsafe { &*timeout };
        (ts.tv_sec.saturating_mul(1000) + ts.tv_nsec / 1_000_000).min(c_int::MAX as i64) as c_int
    };

    let max_events = (nevents as usize).min(256);
    let mut ep_out = vec![libc::epoll_event { events: 0, u64: 0 }; max_events];
    // SAFETY: `ep_out` has `max_events` capacity.
    let n = loop {
        let rc =
            unsafe { libc::epoll_wait(kq, ep_out.as_mut_ptr(), max_events as c_int, timeout_ms) };
        if rc < 0 && unsafe { *libc::__errno_location() } == libc::EINTR {
            continue;
        }
        break rc;
    };
    if n < 0 {
        let host_err = std::io::Error::last_os_error()
            .raw_os_error()
            .unwrap_or(libc::EIO);
        tracing::warn!(
            "darwin_kevent epoll_wait failed: kq={kq} nevents={nevents} timeout_ms={timeout_ms} host_errno={host_err}"
        );
        sync_darwin_errno_from_host();
        return -1;
    }

    // SAFETY: Caller guarantees `eventlist` has `nevents` writable entries.
    let out_slice = unsafe { std::slice::from_raw_parts_mut(eventlist, nevents as usize) };
    let st = kqueue_state().lock().unwrap();
    let mut emitted = 0usize;
    for ep in &ep_out[..n as usize] {
        if emitted >= out_slice.len() {
            break;
        }
        let mut flags = 0u16;
        let mut fflags = 0u32;
        let has_hup_or_err = (ep.events
            & (libc::EPOLLHUP as u32 | libc::EPOLLRDHUP as u32 | libc::EPOLLERR as u32))
            != 0;
        if has_hup_or_err {
            // Real XNU kqueue reports socket errors on wait via EV_EOF + fflags=SO_ERROR,
            // reserving EV_ERROR exclusively for registration errors / EV_RECEIPT.
            flags |= DARWIN_EV_EOF;
        }
        let ep_tok = ep.u64;
        match st.tokens.get(&ep_tok).cloned() {
            Some(TokenTarget::User {
                ident,
                udata,
                drain_efd,
            }) => {
                if let Some(efd) = drain_efd {
                    let mut buf = 0u64;
                    unsafe { libc::read(efd, (&raw mut buf).cast(), 8) };
                }
                out_slice[emitted] = DarwinKevent {
                    ident,
                    filter: DARWIN_EVFILT_USER,
                    flags,
                    fflags,
                    data: 0,
                    udata: udata as *mut c_void,
                };
                emitted += 1;
            }
            Some(TokenTarget::Fd { kq: tkq, fd }) => {
                if (ep.events & libc::EPOLLERR as u32) != 0 {
                    let mut so_err: c_int = 0;
                    let mut optlen = std::mem::size_of::<c_int>() as libc::socklen_t;
                    if unsafe {
                        libc::getsockopt(
                            fd,
                            libc::SOL_SOCKET,
                            libc::SO_ERROR,
                            (&raw mut so_err).cast(),
                            &raw mut optlen,
                        )
                    } == 0
                        && so_err != 0
                    {
                        fflags = linux_errno_to_darwin(so_err) as u32;
                    }
                }
                let interest =
                    st.fd_interests
                        .get(&(tkq, fd))
                        .map(|(_, i)| *i)
                        .unwrap_or(FdInterest {
                            read: true,
                            ..Default::default()
                        });
                let ready_read =
                    interest.read && ((ep.events & (libc::EPOLLIN as u32)) != 0 || has_hup_or_err);
                let ready_write = interest.write
                    && ((ep.events & (libc::EPOLLOUT as u32)) != 0 || has_hup_or_err);
                if ready_read && emitted < out_slice.len() {
                    out_slice[emitted] = DarwinKevent {
                        ident: fd as usize,
                        filter: DARWIN_EVFILT_READ,
                        flags,
                        fflags,
                        data: 0,
                        udata: interest.read_udata as *mut c_void,
                    };
                    emitted += 1;
                }
                if ready_write && emitted < out_slice.len() {
                    out_slice[emitted] = DarwinKevent {
                        ident: fd as usize,
                        filter: DARWIN_EVFILT_WRITE,
                        flags,
                        fflags,
                        data: 0,
                        udata: interest.write_udata as *mut c_void,
                    };
                    emitted += 1;
                }
            }
            None => {
                let filter = if (ep.events & libc::EPOLLOUT as u32) != 0
                    && (ep.events & libc::EPOLLIN as u32) == 0
                {
                    DARWIN_EVFILT_WRITE
                } else {
                    DARWIN_EVFILT_READ
                };
                out_slice[emitted] = DarwinKevent {
                    ident: 0,
                    filter,
                    flags,
                    fflags,
                    data: 0,
                    udata: ep.u64 as *mut c_void,
                };
                emitted += 1;
            }
        }
    }

    emitted as c_int
}

/// Resolves a Darwin networking / kqueue symbol name to its host compatibility pointer.
#[must_use]
pub extern "C" fn darwin_sc_network_reachability_create(
    _alloc: *const c_void,
    _addr_or_name: *const c_void,
) -> *mut c_void {
    Box::into_raw(Box::new(1usize)).cast()
}

/// # Safety
/// `flags` must be writable.
pub unsafe extern "C" fn darwin_sc_network_reachability_get_flags(
    _target: *const c_void,
    flags: *mut u32,
) -> u8 {
    if flags.is_null() {
        return 0;
    }
    // Check whether at least one non-loopback interface is UP on Linux host.
    let mut reachable = false;
    let mut ifap: *mut libc::ifaddrs = ptr::null_mut();
    // SAFETY: Standard POSIX/Linux `getifaddrs`.
    if unsafe { libc::getifaddrs(&raw mut ifap) } == 0 && !ifap.is_null() {
        let mut cur = ifap;
        while !cur.is_null() {
            // SAFETY: Node in linked list returned by `getifaddrs`.
            let ifa = unsafe { &*cur };
            let up = (ifa.ifa_flags & (libc::IFF_UP as u32)) != 0;
            let loopback = (ifa.ifa_flags & (libc::IFF_LOOPBACK as u32)) != 0;
            if up && !loopback {
                reachable = true;
                break;
            }
            cur = ifa.ifa_next;
        }
        // SAFETY: Releases `getifaddrs` list.
        unsafe { libc::freeifaddrs(ifap) };
    }
    // kSCNetworkReachabilityFlagsReachable = 1 << 1
    // SAFETY: Caller passes writable `flags`.
    unsafe { *flags = if reachable { 0x02 } else { 0 } };
    1
}

pub extern "C" fn darwin_sc_network_reachability_noop() -> u8 {
    1
}

/// Darwin `struct ifaddrs` matching x86_64 macOS ABI.
#[repr(C)]
pub struct DarwinIfaddrs {
    pub ifa_next: *mut DarwinIfaddrs,
    pub ifa_name: *mut c_char,
    pub ifa_flags: u32,
    pub ifa_addr: *mut libc::sockaddr,
    pub ifa_netmask: *mut libc::sockaddr,
    pub ifa_dstaddr: *mut libc::sockaddr,
    pub ifa_data: *mut c_void,
}

unsafe fn host_sockaddr_to_darwin_alloc(sa: *const libc::sockaddr) -> *mut libc::sockaddr {
    if sa.is_null() {
        return ptr::null_mut();
    }
    let fam = unsafe { (*sa).sa_family } as c_int;
    if fam == libc::AF_INET {
        let d = Box::into_raw(Box::new([0u8; 16]));
        unsafe {
            libc::memcpy(d.cast(), sa.cast(), 16);
            (*d)[0] = 16;
            (*d)[1] = DARWIN_AF_INET as u8;
        }
        return d.cast();
    }
    if fam == libc::AF_INET6 {
        let d = Box::into_raw(Box::new([0u8; 28]));
        unsafe {
            libc::memcpy(d.cast(), sa.cast(), 28);
            (*d)[0] = 28;
            (*d)[1] = DARWIN_AF_INET6 as u8;
        }
        return d.cast();
    }
    let d = Box::into_raw(Box::new([0u8; 16]));
    unsafe {
        (*d)[0] = 16;
        (*d)[1] = fam as u8;
    }
    d.cast()
}

/// # Safety
/// `ifap` must point to a writable `*mut *mut DarwinIfaddrs`.
pub unsafe extern "C" fn darwin_getifaddrs(ifap: *mut *mut DarwinIfaddrs) -> c_int {
    if ifap.is_null() {
        return -1;
    }
    let mut host_list: *mut libc::ifaddrs = ptr::null_mut();
    if unsafe { libc::getifaddrs(&raw mut host_list) } != 0 {
        return -1;
    }
    let mut head: *mut DarwinIfaddrs = ptr::null_mut();
    let mut tail: *mut *mut DarwinIfaddrs = &raw mut head;
    let mut cur = host_list;
    while !cur.is_null() {
        let node = unsafe { &*cur };
        let name_dup = if node.ifa_name.is_null() {
            ptr::null_mut()
        } else {
            unsafe { libc::strdup(node.ifa_name) }
        };
        let mut d_flags = 0u32;
        if (node.ifa_flags & (libc::IFF_UP as u32)) != 0 {
            d_flags |= 0x1; // IFF_UP
        }
        if (node.ifa_flags & (libc::IFF_BROADCAST as u32)) != 0 {
            d_flags |= 0x2; // IFF_BROADCAST
        }
        if (node.ifa_flags & (libc::IFF_DEBUG as u32)) != 0 {
            d_flags |= 0x4; // IFF_DEBUG
        }
        if (node.ifa_flags & (libc::IFF_LOOPBACK as u32)) != 0 {
            d_flags |= 0x8; // IFF_LOOPBACK
        }
        if (node.ifa_flags & (libc::IFF_POINTOPOINT as u32)) != 0 {
            d_flags |= 0x10; // IFF_POINTOPOINT
        }
        if (node.ifa_flags & (libc::IFF_RUNNING as u32)) != 0 {
            d_flags |= 0x40; // IFF_RUNNING
        }
        if (node.ifa_flags & (libc::IFF_NOARP as u32)) != 0 {
            d_flags |= 0x80; // IFF_NOARP
        }
        if (node.ifa_flags & (libc::IFF_PROMISC as u32)) != 0 {
            d_flags |= 0x100; // IFF_PROMISC
        }
        if (node.ifa_flags & (libc::IFF_ALLMULTI as u32)) != 0 {
            d_flags |= 0x200; // IFF_ALLMULTI
        }
        if (node.ifa_flags & (libc::IFF_MULTICAST as u32)) != 0 {
            d_flags |= 0x8000; // Darwin IFF_MULTICAST
        }
        let dnode = Box::into_raw(Box::new(DarwinIfaddrs {
            ifa_next: ptr::null_mut(),
            ifa_name: name_dup,
            ifa_flags: d_flags,
            ifa_addr: unsafe { host_sockaddr_to_darwin_alloc(node.ifa_addr) },
            ifa_netmask: unsafe { host_sockaddr_to_darwin_alloc(node.ifa_netmask) },
            ifa_dstaddr: ptr::null_mut(),
            ifa_data: ptr::null_mut(),
        }));
        unsafe {
            *tail = dnode;
            tail = &raw mut (*dnode).ifa_next;
        }
        cur = node.ifa_next;
    }
    unsafe {
        libc::freeifaddrs(host_list);
        *ifap = head;
    }
    0
}

unsafe fn free_darwin_sockaddr(sa: *mut libc::sockaddr) {
    if !sa.is_null() {
        let len = unsafe { *sa.cast::<u8>() };
        if len >= 28 {
            unsafe { drop(Box::from_raw(sa.cast::<[u8; 28]>())) };
        } else {
            unsafe { drop(Box::from_raw(sa.cast::<[u8; 16]>())) };
        }
    }
}

/// # Safety
/// `ifa` must have been returned by [`darwin_getifaddrs`].
pub unsafe extern "C" fn darwin_freeifaddrs(mut ifa: *mut DarwinIfaddrs) {
    while !ifa.is_null() {
        let boxed = unsafe { Box::from_raw(ifa) };
        ifa = boxed.ifa_next;
        if !boxed.ifa_name.is_null() {
            unsafe { libc::free(boxed.ifa_name.cast()) };
        }
        unsafe {
            free_darwin_sockaddr(boxed.ifa_addr);
            free_darwin_sockaddr(boxed.ifa_netmask);
            free_darwin_sockaddr(boxed.ifa_dstaddr);
        }
    }
}

/// # Safety
/// Standard POSIX `getnameinfo` buffers with Darwin `sockaddr`.
pub unsafe extern "C" fn darwin_getnameinfo(
    sa: *const libc::sockaddr,
    salen: libc::socklen_t,
    host: *mut c_char,
    hostlen: libc::socklen_t,
    serv: *mut c_char,
    servlen: libc::socklen_t,
    flags: c_int,
) -> c_int {
    let mut storage = [0u8; 128];
    let mut host_len = salen;
    let host_sa = if !sa.is_null() && salen >= 2 {
        let bytes = unsafe { std::slice::from_raw_parts(sa.cast::<u8>(), salen as usize) };
        let copy_len = bytes.len().min(128);
        storage[..copy_len].copy_from_slice(&bytes[..copy_len]);
        let fam = bytes[1] as c_int;
        let linux_fam = if fam == DARWIN_AF_INET6 {
            libc::AF_INET6
        } else {
            fam
        };
        let linux_sa = storage.as_mut_ptr().cast::<libc::sockaddr>();
        unsafe { (*linux_sa).sa_family = linux_fam as libc::sa_family_t };
        if linux_fam == libc::AF_INET {
            host_len = 16;
        } else if linux_fam == libc::AF_INET6 {
            host_len = 28;
        }
        linux_sa.cast_const()
    } else {
        sa
    };
    unsafe { libc::getnameinfo(host_sa, host_len, host, hostlen, serv, servlen, flags) }
}

/// # Safety
/// `socket` and `msg` must follow POSIX `recvmsg`/`sendmsg`.
pub unsafe extern "C" fn darwin_recvmsg(
    socket: c_int,
    msg: *mut libc::msghdr,
    flags: c_int,
) -> isize {
    let rc = unsafe { libc::recvmsg(socket, msg, flags) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// # Safety
/// `socket` and `msg` must follow POSIX `sendmsg`.
pub unsafe extern "C" fn darwin_sendmsg(
    socket: c_int,
    msg: *const libc::msghdr,
    flags: c_int,
) -> isize {
    let rc = unsafe { libc::sendmsg(socket, msg, flags | libc::MSG_NOSIGNAL) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// Darwin `poll(2)` syncing Darwin errno.
///
/// # Safety
/// `fds` must be valid for `nfds` entries.
pub unsafe extern "C" fn darwin_poll(
    fds: *mut libc::pollfd,
    nfds: libc::nfds_t,
    timeout: c_int,
) -> c_int {
    let rc = unsafe { libc::poll(fds, nfds, timeout) };
    if rc < 0 {
        sync_darwin_errno_from_host();
    }
    rc
}

/// Resolves a Darwin networking/socket/kqueue/SystemConfiguration symbol name.
#[must_use]
pub fn resolve_network_symbol(symbol_name: &str) -> Option<usize> {
    let normalized = symbol_name.strip_prefix('_').unwrap_or(symbol_name);
    let addr: usize = match normalized {
        "socket" => darwin_socket as *const () as usize,
        "socketpair" => darwin_socketpair as *const () as usize,
        "bind" => darwin_bind as *const () as usize,
        "connect" => darwin_connect as *const () as usize,
        "listen" => darwin_listen as *const () as usize,
        "accept" => darwin_accept as *const () as usize,
        "send" => darwin_send as *const () as usize,
        "sendto" => darwin_sendto as *const () as usize,
        "recv" => darwin_recv as *const () as usize,
        "recvfrom" => darwin_recvfrom as *const () as usize,
        "shutdown" => darwin_shutdown as *const () as usize,
        "setsockopt" => darwin_setsockopt as *const () as usize,
        "getsockopt" => darwin_getsockopt as *const () as usize,
        "getsockname" => darwin_getsockname as *const () as usize,
        "getpeername" => darwin_getpeername as *const () as usize,
        "inet_pton" => darwin_inet_pton as *const () as usize,
        "inet_ntop" => darwin_inet_ntop as *const () as usize,
        "getaddrinfo" => darwin_getaddrinfo as *const () as usize,
        "freeaddrinfo" => darwin_freeaddrinfo as *const () as usize,
        "getnameinfo" => darwin_getnameinfo as *const () as usize,
        "getifaddrs" => darwin_getifaddrs as *const () as usize,
        "freeifaddrs" => darwin_freeifaddrs as *const () as usize,
        "recvmsg" => darwin_recvmsg as *const () as usize,
        "sendmsg" => darwin_sendmsg as *const () as usize,
        "gai_strerror" => libc::gai_strerror as *const () as usize,
        "poll" => darwin_poll as *const () as usize,
        "select" => libc::select as *const () as usize,
        "kqueue" => darwin_kqueue as *const () as usize,
        "kevent" => darwin_kevent as *const () as usize,
        "SCNetworkReachabilityCreateWithAddress" | "SCNetworkReachabilityCreateWithName" => {
            darwin_sc_network_reachability_create as *const () as usize
        }
        "SCNetworkReachabilityGetFlags" => {
            darwin_sc_network_reachability_get_flags as *const () as usize
        }
        "SCNetworkReachabilitySetCallback"
        | "SCNetworkReachabilityScheduleWithRunLoop"
        | "SCNetworkReachabilityUnscheduleFromRunLoop"
        | "SCNetworkReachabilitySetDispatchQueue" => {
            darwin_sc_network_reachability_noop as *const () as usize
        }
        _ => return None,
    };
    Some(addr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn udp_loopback_roundtrip_and_sockaddr_translation() {
        let rx = darwin_socket(DARWIN_AF_INET, libc::SOCK_DGRAM, 0);
        let tx = darwin_socket(DARWIN_AF_INET, libc::SOCK_DGRAM, 0);
        assert!(rx >= 0 && tx >= 0);

        let one: c_int = 1;
        // SAFETY: Valid stack integer pointer.
        assert_eq!(
            unsafe {
                darwin_setsockopt(
                    rx,
                    DARWIN_SOL_SOCKET,
                    0x0004, // SO_REUSEADDR
                    (&raw const one).cast(),
                    std::mem::size_of::<c_int>() as u32,
                )
            },
            0
        );

        // Darwin sockaddr_in for 127.0.0.1:0
        let mut darwin_addr = [0u8; 16];
        darwin_addr[0] = 16; // sin_len
        darwin_addr[1] = DARWIN_AF_INET as u8;
        darwin_addr[4..8].copy_from_slice(&[127, 0, 0, 1]);

        // SAFETY: Valid Darwin sockaddr_in buffer.
        assert_eq!(
            unsafe { darwin_bind(rx, darwin_addr.as_ptr().cast(), 16) },
            0
        );

        let mut bound_addr = [0u8; 16];
        let mut bound_len: libc::socklen_t = 16;
        // SAFETY: Valid output buffer.
        assert_eq!(
            unsafe { darwin_getsockname(rx, bound_addr.as_mut_ptr().cast(), &raw mut bound_len) },
            0
        );
        assert_eq!(bound_addr[0], 16);
        assert_eq!(bound_addr[1], DARWIN_AF_INET as u8);

        let msg = b"localsend-udp-test";
        // SAFETY: Valid send buffer and bound loopback address.
        let sent = unsafe {
            darwin_sendto(
                tx,
                msg.as_ptr().cast(),
                msg.len(),
                0,
                bound_addr.as_ptr().cast(),
                bound_len,
            )
        };
        assert_eq!(sent as usize, msg.len());

        let mut recv_buf = [0u8; 64];
        // SAFETY: Valid receive buffer.
        let got = unsafe {
            darwin_recvfrom(
                rx,
                recv_buf.as_mut_ptr().cast(),
                recv_buf.len(),
                0,
                ptr::null_mut(),
                ptr::null_mut(),
            )
        };
        assert_eq!(&recv_buf[..got as usize], msg);

        // SAFETY: Closing valid test sockets.
        unsafe {
            libc::close(rx);
            libc::close(tx);
        }
    }

    #[test]
    fn kqueue_detects_pipe_readiness() {
        let mut fds = [0 as c_int; 2];
        // SAFETY: Valid 2-element fd array.
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);

        let kq = darwin_kqueue();
        assert!(kq >= 0);

        let change = DarwinKevent {
            ident: fds[0] as usize,
            filter: DARWIN_EVFILT_READ,
            flags: DARWIN_EV_ADD,
            fflags: 0,
            data: 0,
            udata: 0x1234 as *mut c_void,
        };
        let mut out = DarwinKevent {
            ident: 0,
            filter: 0,
            flags: 0,
            fflags: 0,
            data: 0,
            udata: ptr::null_mut(),
        };
        let zero_timeout = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };

        // Not ready yet
        // SAFETY: Valid pointers.
        assert_eq!(
            unsafe {
                darwin_kevent(
                    kq,
                    &raw const change,
                    1,
                    &raw mut out,
                    1,
                    &raw const zero_timeout,
                )
            },
            0
        );

        // Write 1 byte -> becomes readable
        // SAFETY: Valid pipe write fd.
        unsafe { libc::write(fds[1], b"x".as_ptr().cast(), 1) };
        // SAFETY: Valid output buffer.
        let n =
            unsafe { darwin_kevent(kq, ptr::null(), 0, &raw mut out, 1, &raw const zero_timeout) };
        assert_eq!(n, 1);
        assert_eq!(out.udata as usize, 0x1234);

        // SAFETY: Clean up fds.
        unsafe {
            libc::close(kq);
            libc::close(fds[0]);
            libc::close(fds[1]);
        }
    }
}

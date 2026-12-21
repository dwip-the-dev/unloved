//! Darwin syscall ABI decoder and Linux Syscall User Dispatch (`PR_SET_SYSCALL_USER_DISPATCH`).
//!
//! On x86_64 Darwin, syscall numbers encode their class in bits 24..31:
//! - `0x0100_0000`: Mach trap
//! - `0x0200_0000`: BSD / Unix syscall
//! - `0x0300_0000`: Machine-dependent (`machdep`) syscall
//!
//! Darwin syscall return ABI differs from Linux:
//! - Success: `RFLAGS.CF = 0`, return value in `rax`.
//! - Error: `RFLAGS.CF = 1`, positive Darwin `errno` in `rax`.

use std::ffi::c_void;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};

use thiserror::Error;
use unloved_darwin::linux_errno_to_darwin;

const PR_SET_SYSCALL_USER_DISPATCH: libc::c_int = 59;
const PR_SYS_DISPATCH_OFF: libc::c_ulong = 0;
const PR_SYS_DISPATCH_EXCLUSIVE_ON: libc::c_ulong = 1;
const PR_SYS_DISPATCH_INCLUSIVE_ON: libc::c_ulong = 2;
const SYSCALL_DISPATCH_FILTER_ALLOW: u8 = 0;
const SYSCALL_DISPATCH_FILTER_BLOCK: u8 = 1;

const ARCH_SET_GS: libc::c_int = 0x1001;
const DARWIN_MAP_ANON: u64 = 0x1000;
const LINUX_MAP_ANONYMOUS: u64 = 0x20;

/// Per-process SUD selector and registered guest code address ranges.
const MAX_GUEST_RANGES: usize = 64;
static SYSCALL_SELECTOR: AtomicU8 = AtomicU8::new(SYSCALL_DISPATCH_FILTER_ALLOW);
static GUEST_RANGE_COUNT: AtomicUsize = AtomicUsize::new(0);
#[allow(clippy::declare_interior_mutable_const)]
static GUEST_RANGES: [(AtomicUsize, AtomicUsize); MAX_GUEST_RANGES] = {
    const ZERO: (AtomicUsize, AtomicUsize) = (AtomicUsize::new(0), AtomicUsize::new(0));
    [ZERO; MAX_GUEST_RANGES]
};

/// Darwin syscall class decoded from the high bits of `rax`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyscallClass {
    Mach,
    Unix,
    MachDep,
    Unknown(u32),
}

impl SyscallClass {
    /// Decodes the Darwin syscall class and raw syscall number from `rax`.
    #[must_use]
    pub const fn decode(raw_rax: u64) -> (Self, u32) {
        let class_bits = ((raw_rax >> 24) & 0xff) as u32;
        let nr = (raw_rax & 0x00ff_ffff) as u32;
        let class = match class_bits {
            1 => Self::Mach,
            2 => Self::Unix,
            3 => Self::MachDep,
            other => Self::Unknown(other),
        };
        (class, nr)
    }
}

/// Errors returned by the syscall dispatcher setup.
#[derive(Debug, Error)]
pub enum SyscallError {
    #[error("unsupported or unimplemented Darwin syscall: class={class:?}, nr={nr}")]
    Unsupported { class: SyscallClass, nr: u32 },

    #[error("failed to configure Linux Syscall User Dispatch: {0}")]
    DispatchSetupFailed(std::io::Error),
}

/// RAII guard that enables Linux Syscall User Dispatch for `[guest_start, guest_start + guest_len)`
/// and cleanly disables it on drop.
pub struct SyscallDispatchGuard {
    _private: (),
}

impl SyscallDispatchGuard {
    /// Installs the `SIGSYS` handler and enables Linux Syscall User Dispatch for
    /// a single contiguous guest code range.
    pub fn install(guest_start: usize, guest_len: usize) -> Result<Self, SyscallError> {
        Self::install_ranges(&[(guest_start, guest_len)])
    }

    /// Installs the `SIGSYS` handler and enables Linux Syscall User Dispatch for
    /// one or more guest code address ranges `(start, len)`.
    #[cfg(target_arch = "x86_64")]
    pub fn install_ranges(ranges: &[(usize, usize)]) -> Result<Self, SyscallError> {
        let count = ranges.len().min(MAX_GUEST_RANGES);
        for (i, &(start, len)) in ranges.iter().take(count).enumerate() {
            GUEST_RANGES[i].0.store(start, Ordering::Release);
            GUEST_RANGES[i]
                .1
                .store(start.saturating_add(len), Ordering::Release);
        }
        GUEST_RANGE_COUNT.store(count, Ordering::Release);
        SYSCALL_SELECTOR.store(SYSCALL_DISPATCH_FILTER_ALLOW, Ordering::Release);

        // SAFETY: Installs `sigsys_handler` with `SA_SIGINFO` for `SIGSYS`.
        unsafe {
            let mut sa: libc::sigaction = std::mem::zeroed();
            sa.sa_sigaction = sigsys_handler as *const () as usize;
            sa.sa_flags = libc::SA_SIGINFO | libc::SA_NODEFER;
            libc::sigemptyset(&raw mut sa.sa_mask);
            if libc::sigaction(libc::SIGSYS, &raw const sa, std::ptr::null_mut()) != 0 {
                return Err(SyscallError::DispatchSetupFailed(
                    std::io::Error::last_os_error(),
                ));
            }
        }

        let selector_ptr = (&raw const SYSCALL_SELECTOR).cast::<u8>() as libc::c_ulong;

        // Try Linux >= 6.3 inclusive mode when exactly 1 contiguous range is registered.
        let inclusive_ok = if count == 1 {
            let (start, len) = ranges[0];
            // SAFETY: `selector_ptr` points to static `SYSCALL_SELECTOR` for guard lifetime.
            unsafe {
                libc::prctl(
                    PR_SET_SYSCALL_USER_DISPATCH,
                    PR_SYS_DISPATCH_INCLUSIVE_ON,
                    start as libc::c_ulong,
                    len as libc::c_ulong,
                    selector_ptr,
                ) == 0
            }
        } else {
            false
        };

        if !inclusive_ok {
            // Exclusive mode `(0, 0)` with `rip` check against `GUEST_RANGES`.
            // SAFETY: Valid `PR_SET_SYSCALL_USER_DISPATCH` exclusive mode.
            let rc_fallback = unsafe {
                libc::prctl(
                    PR_SET_SYSCALL_USER_DISPATCH,
                    PR_SYS_DISPATCH_EXCLUSIVE_ON,
                    0 as libc::c_ulong,
                    0 as libc::c_ulong,
                    selector_ptr,
                )
            };
            if rc_fallback != 0 {
                return Err(SyscallError::DispatchSetupFailed(
                    std::io::Error::last_os_error(),
                ));
            }
        }

        SYSCALL_SELECTOR.store(SYSCALL_DISPATCH_FILTER_BLOCK, Ordering::Release);
        Ok(Self { _private: () })
    }

    #[cfg(not(target_arch = "x86_64"))]
    pub fn install_ranges(_ranges: &[(usize, usize)]) -> Result<Self, SyscallError> {
        Err(SyscallError::DispatchSetupFailed(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "Syscall User Dispatch is only implemented on x86_64 Linux",
        )))
    }
}

impl Drop for SyscallDispatchGuard {
    fn drop(&mut self) {
        SYSCALL_SELECTOR.store(SYSCALL_DISPATCH_FILTER_ALLOW, Ordering::Release);
        // SAFETY: Disables Syscall User Dispatch on the calling thread.
        unsafe {
            libc::prctl(
                PR_SET_SYSCALL_USER_DISPATCH,
                PR_SYS_DISPATCH_OFF,
                0 as libc::c_ulong,
                0 as libc::c_ulong,
                0 as libc::c_ulong,
            );
        }
        GUEST_RANGE_COUNT.store(0, Ordering::Release);
    }
}

#[cfg(target_arch = "x86_64")]
fn is_rip_in_guest(rip: usize) -> bool {
    let count = GUEST_RANGE_COUNT
        .load(Ordering::Acquire)
        .min(MAX_GUEST_RANGES);
    for slot in &GUEST_RANGES[..count] {
        let start = slot.0.load(Ordering::Acquire);
        let end = slot.1.load(Ordering::Acquire);
        if rip >= start && rip < end {
            return true;
        }
    }
    false
}

#[cfg(target_arch = "x86_64")]
extern "C" fn sigsys_handler(
    _sig: libc::c_int,
    _info: *mut libc::siginfo_t,
    ucontext_ptr: *mut c_void,
) {
    // Allow host syscalls immediately while servicing the trap.
    SYSCALL_SELECTOR.store(SYSCALL_DISPATCH_FILTER_ALLOW, Ordering::Release);

    if ucontext_ptr.is_null() {
        return;
    }

    // SAFETY: Kernel delivers a valid `*mut libc::ucontext_t` to `SA_SIGINFO` handlers.
    let uctx = unsafe { &mut *ucontext_ptr.cast::<libc::ucontext_t>() };
    let gregs = &mut uctx.uc_mcontext.gregs;

    let rip = gregs[libc::REG_RIP as usize] as usize;
    let rax = gregs[libc::REG_RAX as usize] as u64;
    let rdi = gregs[libc::REG_RDI as usize] as u64;
    let rsi = gregs[libc::REG_RSI as usize] as u64;
    let rdx = gregs[libc::REG_RDX as usize] as u64;
    let r10 = gregs[libc::REG_R10 as usize] as u64;
    let r8 = gregs[libc::REG_R8 as usize] as u64;
    let r9 = gregs[libc::REG_R9 as usize] as u64;

    let in_guest = is_rip_in_guest(rip);

    if !in_guest {
        // Host syscall trapped under fallback exclusive mode: pass through natively.
        // SAFETY: Forwarding original host syscall registers with selector set to ALLOW.
        let ret = unsafe {
            libc::syscall(
                rax as libc::c_long,
                rdi as libc::c_long,
                rsi as libc::c_long,
                rdx as libc::c_long,
                r10 as libc::c_long,
                r8 as libc::c_long,
                r9 as libc::c_long,
            )
        };
        if ret == -1 {
            let err = std::io::Error::last_os_error()
                .raw_os_error()
                .unwrap_or(libc::EIO);
            gregs[libc::REG_RAX as usize] = (-err) as i64;
        } else {
            gregs[libc::REG_RAX as usize] = ret as i64;
        }
        SYSCALL_SELECTOR.store(SYSCALL_DISPATCH_FILTER_BLOCK, Ordering::Release);
        return;
    }

    let (class, nr) = SyscallClass::decode(rax);
    let (res, is_err) = dispatch_darwin_syscall(class, nr, [rdi, rsi, rdx, r10, r8, r9]);
    gregs[libc::REG_RAX as usize] = res as i64;
    if is_err {
        gregs[libc::REG_EFL as usize] |= 1; // Set CF
    } else {
        gregs[libc::REG_EFL as usize] &= !1; // Clear CF
    }

    SYSCALL_SELECTOR.store(SYSCALL_DISPATCH_FILTER_BLOCK, Ordering::Release);
}

#[cfg(target_arch = "x86_64")]
fn dispatch_darwin_syscall(class: SyscallClass, nr: u32, args: [u64; 6]) -> (u64, bool) {
    match class {
        SyscallClass::Unix => dispatch_unix_syscall(nr, args),
        SyscallClass::MachDep => dispatch_machdep_syscall(nr, args),
        SyscallClass::Mach => {
            write_stderr_diag(b"[unloved-syscall] unsupported Mach trap\n");
            (linux_errno_to_darwin(libc::ENOSYS) as u64, true)
        }
        SyscallClass::Unknown(_) => {
            write_stderr_diag(b"[unloved-syscall] unknown Darwin syscall class\n");
            (linux_errno_to_darwin(libc::ENOSYS) as u64, true)
        }
    }
}

#[cfg(target_arch = "x86_64")]
fn dispatch_unix_syscall(nr: u32, args: [u64; 6]) -> (u64, bool) {
    match nr {
        // exit(status)
        1 => {
            // SAFETY: Terminates process with guest exit code.
            unsafe { libc::_exit(args[0] as libc::c_int) }
        }
        // read(fd, buf, count)
        3 => forward_linux_syscall(libc::SYS_read, args[0], args[1], args[2], 0, 0, 0),
        // write(fd, buf, count)
        4 => forward_linux_syscall(libc::SYS_write, args[0], args[1], args[2], 0, 0, 0),
        // close(fd)
        6 => forward_linux_syscall(libc::SYS_close, args[0], 0, 0, 0, 0, 0),
        // getpid()
        20 => forward_linux_syscall(libc::SYS_getpid, 0, 0, 0, 0, 0, 0),
        // getuid()
        24 => forward_linux_syscall(libc::SYS_getuid, 0, 0, 0, 0, 0, 0),
        // geteuid()
        25 => forward_linux_syscall(libc::SYS_geteuid, 0, 0, 0, 0, 0, 0),
        // getegid()
        43 => forward_linux_syscall(libc::SYS_getegid, 0, 0, 0, 0, 0, 0),
        // getgid()
        47 => forward_linux_syscall(libc::SYS_getgid, 0, 0, 0, 0, 0, 0),
        // munmap(addr, len)
        73 => forward_linux_syscall(libc::SYS_munmap, args[0], args[1], 0, 0, 0, 0),
        // mprotect(addr, len, prot)
        74 => forward_linux_syscall(libc::SYS_mprotect, args[0], args[1], args[2], 0, 0, 0),
        // gettimeofday(tv, tz)
        116 => forward_linux_syscall(libc::SYS_gettimeofday, args[0], args[1], 0, 0, 0, 0),
        // mmap(addr, len, prot, flags, fd, pos)
        197 => {
            let mut linux_flags = args[3] & !DARWIN_MAP_ANON;
            if (args[3] & DARWIN_MAP_ANON) != 0 {
                linux_flags |= LINUX_MAP_ANONYMOUS;
            }
            forward_linux_syscall(
                libc::SYS_mmap,
                args[0],
                args[1],
                args[2],
                linux_flags,
                args[4],
                args[5],
            )
        }
        _ => {
            write_stderr_diag(b"[unloved-syscall] unsupported Darwin BSD syscall\n");
            (linux_errno_to_darwin(libc::ENOSYS) as u64, true)
        }
    }
}

#[cfg(target_arch = "x86_64")]
fn dispatch_machdep_syscall(nr: u32, args: [u64; 6]) -> (u64, bool) {
    match nr {
        // thread_fast_set_cthread_self(void *self)
        3 => forward_linux_syscall(
            libc::SYS_arch_prctl,
            ARCH_SET_GS as u64,
            args[0],
            0,
            0,
            0,
            0,
        ),
        _ => {
            write_stderr_diag(b"[unloved-syscall] unsupported Darwin machdep syscall\n");
            (linux_errno_to_darwin(libc::ENOSYS) as u64, true)
        }
    }
}

#[cfg(target_arch = "x86_64")]
fn forward_linux_syscall(
    sys_nr: libc::c_long,
    a0: u64,
    a1: u64,
    a2: u64,
    a3: u64,
    a4: u64,
    a5: u64,
) -> (u64, bool) {
    // SAFETY: Caller has validated syscall arguments or guest passed pointers directly.
    let ret = unsafe {
        libc::syscall(
            sys_nr,
            a0 as libc::c_long,
            a1 as libc::c_long,
            a2 as libc::c_long,
            a3 as libc::c_long,
            a4 as libc::c_long,
            a5 as libc::c_long,
        )
    };
    if ret == -1 {
        let host_err = std::io::Error::last_os_error()
            .raw_os_error()
            .unwrap_or(libc::EIO);
        (linux_errno_to_darwin(host_err) as u64, true)
    } else {
        (ret as u64, false)
    }
}

fn write_stderr_diag(msg: &[u8]) {
    // SAFETY: Async-signal-safe write to stderr fd 2.
    unsafe {
        libc::write(2, msg.as_ptr().cast(), msg.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_darwin_syscall_classes() {
        assert_eq!(SyscallClass::decode(0x0200_0004), (SyscallClass::Unix, 4));
        assert_eq!(SyscallClass::decode(0x0100_001c), (SyscallClass::Mach, 28));
        assert_eq!(
            SyscallClass::decode(0x0300_0003),
            (SyscallClass::MachDep, 3)
        );
    }
}

//! Guest execution strategy subsystem for Unloved.
//!
//! Executes mapped `x86_64` Mach-O executables via native System V AMD64 calling
//! conventions, HLE dynamic thunks, and Linux Syscall User Dispatch.

use std::ffi::{c_char, c_int, CString};
use std::ptr;

use thiserror::Error;
use tracing::debug;
use unloved_loader::MappedImage;
use unloved_macho::Architecture;
use unloved_syscall::{SyscallDispatchGuard, SyscallError};

/// Execution strategies supported or planned by Unloved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionStrategy {
    /// Native host execution with ABI thunking and Syscall User Dispatch (`x86_64` on `x86_64`).
    NativeHybridAbi,
    /// Future dynamic binary translation for cross-architecture execution (e.g., `arm64` on `x86_64`).
    DynamicBinaryTranslation,
}

/// Errors from the execution engine.
#[derive(Debug, Error)]
pub enum ExecutionError {
    #[error("unsupported host/guest architecture combination: {0}")]
    UnsupportedArchitecture(Architecture),

    #[error("legacy LC_UNIXTHREAD entry points are not yet implemented; binary must use LC_MAIN")]
    UnsupportedLegacyEntryPoint,

    #[error("invalid argument string contains interior NUL byte")]
    InvalidArgument,

    #[error("syscall dispatch setup failed: {0}")]
    Syscall(#[from] SyscallError),
}

type GuestMainFn = unsafe extern "C" fn(
    argc: c_int,
    argv: *const *const c_char,
    envp: *const *const c_char,
    apple: *const *const c_char,
) -> c_int;

/// Executes a mapped and linked `x86_64` Mach-O image at its `LC_MAIN` entry point.
#[cfg(target_arch = "x86_64")]
pub fn execute_mapped(
    mapped: &MappedImage,
    executable_path: &str,
    args: &[String],
) -> Result<i32, ExecutionError> {
    if !mapped.uses_main_entry() {
        return Err(ExecutionError::UnsupportedLegacyEntryPoint);
    }

    let mut c_args = Vec::with_capacity(1 + args.len());
    c_args.push(CString::new(executable_path).map_err(|_| ExecutionError::InvalidArgument)?);
    for arg in args {
        c_args.push(CString::new(arg.as_str()).map_err(|_| ExecutionError::InvalidArgument)?);
    }
    let mut argv_ptrs: Vec<*const c_char> = c_args.iter().map(|s| s.as_ptr()).collect();
    argv_ptrs.push(ptr::null());

    let mut c_env = Vec::new();
    for (k, v) in std::env::vars() {
        if let Ok(entry) = CString::new(format!("{k}={v}")) {
            c_env.push(entry);
        }
    }
    let mut envp_ptrs: Vec<*const c_char> = c_env.iter().map(|s| s.as_ptr()).collect();
    envp_ptrs.push(ptr::null());

    let apple_exec = CString::new(format!("executable_path={executable_path}"))
        .map_err(|_| ExecutionError::InvalidArgument)?;
    let apple_ptrs: [*const c_char; 2] = [apple_exec.as_ptr(), ptr::null()];

    let _sud_guard = SyscallDispatchGuard::install(mapped.base_addr(), mapped.mapped_len())?;

    let entry_addr = mapped.entry_va();
    debug!(
        "Transferring control to guest LC_MAIN at 0x{:x}",
        entry_addr
    );

    // SAFETY: `entry_addr` is within the mapped executable `__TEXT` segment,
    // protections have been finalized, and `argv`/`envp`/`apple` are valid
    // NUL-terminated arrays matching the macOS `LC_MAIN` System V AMD64 signature.
    let entry_fn: GuestMainFn = unsafe { std::mem::transmute(entry_addr) };
    let argc = c_int::try_from(c_args.len()).unwrap_or(c_int::MAX);
    let status = unsafe {
        entry_fn(
            argc,
            argv_ptrs.as_ptr(),
            envp_ptrs.as_ptr(),
            apple_ptrs.as_ptr(),
        )
    };

    Ok(status)
}

#[cfg(not(target_arch = "x86_64"))]
pub fn execute_mapped(
    _mapped: &MappedImage,
    _executable_path: &str,
    _args: &[String],
) -> Result<i32, ExecutionError> {
    Err(ExecutionError::UnsupportedArchitecture(
        Architecture::X86_64,
    ))
}

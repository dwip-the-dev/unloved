//! Darwin syscall ABI decoder and dispatcher for Unloved.
//!
//! On x86_64 Darwin, syscall numbers encode their class in bits 24..31:
//! - `0x0100_0000`: Mach trap
//! - `0x0200_0000`: BSD / Unix syscall
//! - `0x0300_0000`: Machine-dependent (`machdep`) syscall
//!
//! Status: Phase 2/3 (dispatch not yet implemented).

use thiserror::Error;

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

/// Errors returned by the syscall dispatcher.
#[derive(Debug, Error)]
pub enum SyscallError {
    #[error("unsupported or unimplemented Darwin syscall: class={class:?}, nr={nr}")]
    Unsupported { class: SyscallClass, nr: u32 },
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

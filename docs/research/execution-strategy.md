# Phase 0 Research: Execution Strategy & Darwin ABI Analysis

## 1. Feasibility Assessment

Running macOS applications on Linux without a full macOS installation or hypervisor is
feasible for user-space applications that rely on standard Darwin/BSD POSIX interfaces,
Mach primitives, Objective-C, and documented desktop frameworks—**provided** the project
clearly separates:

1. **Executable parsing** (`crates/macho`)
2. **Virtual memory & image mapping** (`crates/loader`)
3. **Dynamic linking & symbol interposition** (`crates/linker`)
4. **Execution & syscall interception** (`crates/execution`, `crates/syscall`)
5. **OS & Framework compatibility** (`crates/darwin`, `crates/mach`, `crates/objc`, `crates/foundation`, etc.)

### Why this works (and where the hard walls are)

- **Calling Convention Compatibility (`x86_64`)**: Both macOS `x86_64` and Linux `x86_64` use the
  **System V AMD64 ABI** (`rdi, rsi, rdx, rcx, r8, r9` argument registers, `rax`/`rdx` returns,
  16-byte stack alignment before `call`). C-ABI calls between host Rust compatibility thunks and
  guest Mach-O code do **not** require instruction-level translation on `x86_64`.
- **Dynamic Linking Dominance**: Nearly all macOS executables dynamically link `/usr/lib/libSystem.B.dylib`
  and Apple frameworks rather than issuing raw `syscall` instructions directly. By providing native
  Linux-backed implementations of `libSystem` and framework symbols in `crates/linker` + `crates/darwin`,
  most guest API calls become direct native function calls.
- **Hard Architectural Risks**:
  - **Raw `syscall` instructions**: Runtimes like the Dart VM (used by Flutter in LocalSend), Go, or
    handwritten assembly may issue `syscall` directly. Darwin encodes syscall classes in `rax`
    (`0x1000000` Mach, `0x2000000` BSD/Unix, `0x3000000` machdep) and signals errors via `RFLAGS.CF = 1`
    with positive `errno` in `rax`, whereas Linux uses negative `-errno` in `rax` without touching `CF`.
  - **TLS Segment Registers**: macOS `x86_64` reserves `%gs` for pthread/libSystem TLS (`thread_fast_set_cthread_self`),
    whereas Linux glibc/musl uses `%fs` for host TLS. On Linux `x86_64`, `%gs` can be configured per-thread
    via `arch_prctl(ARCH_SET_GS, ...)`.
  - **Darwin `commpage`**: macOS maps a read-only kernel-shared page around `0x7fffffe00000` (`_COMM_PAGE_*`).
    Guest binaries or Apple libraries reading commpage offsets directly will fault unless mapped or intercepted.
  - **Two-Level Namespaces & Dyld Chained Fixups**: Modern macOS binaries use `LC_DYLD_CHAINED_FIXUPS`
    and `LC_DYLD_EXPORTS_TRIE` instead of legacy `LC_DYLD_INFO_ONLY` opcodes, plus Mach-O thread-local
    variables (`__DATA,__thread_vars` / `_tlv_bootstrap`).
  - **FlutterMacOS & Metal/IOSurface**: LocalSend embeds `FlutterMacOS.framework`. Flutter's macOS
    embedder expects Cocoa/AppKit (`NSApplication`, `NSWindow`, `NSView`), `CAMetalLayer`/Metal/IOSurface
    or OpenGL contexts, and Cocoa plugin channels. A Linux OpenGL/wgpu context cannot simply be handed
    to an unmodified `FlutterMacOS.framework` expecting `MTLDevice`/`IOSurfaceRef`.

## 2. Execution Strategy Evaluation

We evaluated four primary execution models for `crates/execution`:

| Strategy | Description | Pros | Cons | Verdict |
|---|---|---|---|---|
| **A. Pure CPU Emulation** (e.g., Unicorn / QEMU TCG) | Emulate every guest instruction in software | Works across ISAs (`arm64` on `x86_64`); total control over syscalls and memory | 5–20× CPU overhead; complex FFI marshaling across emulator boundary for native Linux libraries (Wayland/wgpu/Vulkan) | Deferred for future cross-arch (`arm64` on `x86_64`) |
| **B. Static Binary Translation** | AOT-translate Mach-O machine code into native ELF/IR | High runtime speed; rewrites syscalls at translation time | Breaks on JITs (Dart VM in Flutter!), self-modifying/computed jumps, code pointers in data sections | Rejected as primary model |
| **C. Pure `seccomp-bpf` Syscall Trap** | Map Mach-O and install blanket `seccomp` filter | Simple concept | **Broken if naive**: Unloved host Rust/libc threads share the process and also execute `syscall`; blanket `seccomp` traps host syscalls or fails to distinguish guest vs host context without IP filtering or selector gating | Rejected in naive form |
| **D. Hybrid Native Execution (HLE + Syscall User Dispatch)** | Run `x86_64` guest code natively in-process; resolve dynamic symbols to Rust/Linux HLE thunks; intercept raw guest `syscall` via Linux `PR_SET_SYSCALL_USER_DISPATCH` (SUD) | Near-native speed; zero overhead for host syscalls; supports JITs (Dart VM); System V AMD64 ABI matches directly | Requires Linux >= 5.11 for SUD (fallback: `seccomp` IP-range BPF); requires careful guest/host memory & `%gs` TLS isolation | **Selected for `x86_64` on `x86_64`** |

## 3. Selected Architecture & Future Evolution

`crates/execution` defines an explicit `ExecutionStrategy` abstraction:
1. **Primary (`x86_64` Linux host, `x86_64` Mach-O guest)**: `NativeHybridAbi`
   - Dynamic imports bind to Unloved's compatibility thunks (`crates/linker` + `crates/darwin` + `crates/mach` + frameworks).
   - Guest code regions are protected with Linux **Syscall User Dispatch** (`prctl(PR_SET_SYSCALL_USER_DISPATCH, ...)`),
     leaving Unloved's own host code outside the intercepted selector/region so host syscalls never trap.
   - Guest `SIGSYS` traps enter `crates/syscall`, decode `SyscallClass` (`0x1000000` Mach / `0x2000000` Unix / `0x3000000` MachDep),
     dispatch to `crates/darwin` or `crates/mach`, and adjust `ucontext_t` (`rax` and `RFLAGS.CF`).
2. **Future (`arm64` Mach-O on `x86_64` Linux, or `arm64` on `arm64` Linux)**:
   - On `aarch64` Linux hosts, native `arm64` execution must additionally handle macOS's 16 KiB page size
     vs Linux's common 4 KiB page size (safe when guest expects 16 KiB aligned mappings if 16 KiB alignment
     is honored, though `vm_page_size` reporting matters).
   - Cross-ISA execution (`arm64` guest on `x86_64` host) will plug into `ExecutionStrategy::DynamicBinaryTranslation`.

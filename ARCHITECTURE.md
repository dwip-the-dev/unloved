# Unloved System Architecture

## 1. Overview

Unloved is structured as a modular Cargo workspace so parsing, executable loading, dynamic
linking, syscall translation, OS semantics, Objective-C dispatch, frameworks, and Linux desktop
integration evolve independently with clear crate boundaries.

```text
unloved/
├── crates/
│   ├── macho/           # Static, non-executing Mach-O & Fat binary parser (Phase 1: Implemented)
│   ├── loader/          # Segment mapping & image preparation (Phase 2)
│   ├── linker/          # dyld dependency resolution, two-level namespaces, interposition (Phase 4)
│   ├── execution/       # Execution backend & ABI dispatch strategy (Phase 2)
│   ├── syscall/         # Darwin syscall class decoder & trap dispatcher (Phase 2-3)
│   ├── darwin/          # BSD/POSIX compatibility mapped to Linux host APIs (Phase 3)
│   ├── mach/            # Mach ports, tasks, threads, VM abstractions (Phase 3)
│   ├── objc/            # Objective-C runtime ABI (classes, selectors, dispatch) (Phase 5)
│   ├── corefoundation/  # CoreFoundation subset (Phase 5)
│   ├── foundation/      # Foundation subset (Phase 5)
│   ├── graphics/        # wgpu / surface abstraction (Phase 6)
│   ├── window/          # winit Wayland/X11 windowing backend (Phase 6)
│   ├── coregraphics/    # CoreGraphics compatibility (Phase 6+)
│   ├── appkit/          # AppKit compatibility (Phase 6+)
│   ├── networking/      # Networking compatibility (Phase 3+)
│   ├── configuration/   # TOML config & explicit access policies (Phase 1: Implemented)
│   ├── diagnostics/     # tracing setup & compatibility report schema (Phase 1: Implemented)
│   ├── runtime/         # Top-level guest process coordinator (Phase 2+)
│   └── cli/             # `unloved` CLI binary (Phase 1: inspect, deps, system-info)
```

## 2. Execution Model (`crates/execution` & `crates/syscall`)

Unloved adopts **Native Hybrid ABI Execution (`NativeHybridAbi`)** for `x86_64` Mach-O guests on
`x86_64` Linux hosts:

1. **System V AMD64 ABI Alignment:** macOS `x86_64` and Linux `x86_64` share the System V AMD64
   user-space calling convention. Dynamic library calls resolved to Unloved's native Rust
   compatibility thunks execute directly without instruction translation.
2. **High-Level Emulation (HLE) at the Dynamic Linker Boundary:** Imports from
   `/usr/lib/libSystem.B.dylib` and Apple frameworks are resolved by `crates/linker` to native
   implementations inside Unloved rather than loading Apple proprietary binaries.
3. **Raw Syscall Interception via Syscall User Dispatch (SUD):**
   - Naive `seccomp-bpf` filtering cannot transparently distinguish host Rust/libc syscalls from
     guest `syscall` instructions inside the same process.
   - Linux >= 5.11 `prctl(PR_SET_SYSCALL_USER_DISPATCH)` allows trapping `syscall` instructions
     originating from guest memory segments (or controlled via a per-thread selector) with `SIGSYS`
     while keeping host Rust/Linux calls at zero overhead.
   - Inside the `SIGSYS` handler, `crates/syscall` decodes Darwin `rax` classes
     (`0x0100_0000` Mach, `0x0200_0000` Unix/BSD, `0x0300_0000` MachDep), dispatches to
     `crates/darwin` or `crates/mach`, and translates Darwin's carry-flag (`RFLAGS.CF = 1`) +
     positive `errno` return convention.
4. **Thread-Local Storage (`%gs`) & Commpage:**
   - macOS `x86_64` uses `%gs` for pthread TLS while Linux uses `%fs`. Linux `arch_prctl(ARCH_SET_GS)`
     allows per-thread `%gs` setup without conflicting with host glibc/musl TLS.
   - Darwin's `_COMM_PAGE_*` region (`0x7fffffe00000`) must be explicitly emulated/mapped for
     binaries that read commpage fields directly.
5. **Future Cross-ISA Strategy:** `ExecutionStrategy::DynamicBinaryTranslation` provides the trait
   seam for executing `arm64` Mach-O slices on `x86_64` hosts in a future phase.

Detailed trade-offs and alternatives are documented in
[docs/research/execution-strategy.md](docs/research/execution-strategy.md).

## 3. Loader & Linker Design (`crates/loader`, `crates/linker`)

- **Strict Separation:** `crates/macho` is strictly a safe, non-executing parser. `crates/loader`
  consumes validated `MachOImage` structures, validates architecture compatibility, maps
  `LC_SEGMENT_64` regions with explicit `mmap` permissions, handles `LC_DYLD_CHAINED_FIXUPS` /
  `LC_DYLD_INFO_ONLY` rebasing/binding, and prepares the guest stack (`argc`, `argv`, `envp`, `apple[]`).
- **No Implicit macOS System Libraries:** `crates/linker` never assumes `/usr/lib/libSystem.B.dylib`
  or `/System/Library/Frameworks/*` exist on the Linux host. Missing symbols or frameworks fail
  loudly with diagnostic reports rather than silent stubs.

## 4. ABI & Framework Strategy

- **Darwin Compatibility (`crates/darwin`):** Maps file descriptors, open flags (`O_*` constants
  differ between Darwin and Linux!), `errno` values (`EAGAIN`, `ENAMETOOLONG`, etc. differ numerically!),
  `stat` struct layouts, `mmap` flags (`MAP_ANON` = `0x1000` on Darwin vs `0x20` on Linux), and
  pthreads/kqueue onto Linux (`epoll`, `futex`, `clock_gettime`).
- **Mach (`crates/mach`):** Incremental port/task/thread/VM primitives. Unsupported calls always
  return explicit errors.
- **Objective-C (`crates/objc`) & Frameworks:** Research-driven implementation of class/metaclass
  tables, selectors, `objc_msgSend` ABI dispatch, and minimal subsets of `CoreFoundation`,
  `Foundation`, `CoreGraphics`, and `AppKit`.

## 5. Graphics & Windowing Strategy (`crates/window`, `crates/graphics`)

- Linux desktop integration uses `winit` (supporting both Wayland and X11) and `wgpu` for host
  rendering surfaces.
- For Flutter/LocalSend (`FlutterMacOS.framework`), Unloved will not assume `FlutterMacOS` can consume
  an arbitrary Linux OpenGL/wgpu context directly. Phase 7 will inspect `FlutterMacOS.framework`'s
  exact Cocoa/Metal/IOSurface embedder interfaces and implement targeted compatibility adapters.

## 6. Trust Model & Security Boundaries

- Guest Mach-O files and `.app` bundles are treated as **untrusted input**.
- `crates/macho` validates magic numbers, fat slice offsets, load command bounds, segment file
  ranges, and `LC_CODE_SIGNATURE` SuperBlob offsets with checked arithmetic before slicing.
- `crates/configuration` defines explicit filesystem boundaries (`sandbox_root`, `allow_host_home`,
  `allowed_paths`) and network policies (`enabled`, `allow_local_discovery`, `allowed_ports`) to
  be enforced by `crates/darwin` and `crates/networking`.
- **Important:** Unloved is **not** a security sandbox today. Native in-process execution shares
  the host address space with the guest; do not run untrusted adversarial binaries expecting OS-level
  isolation until dedicated sandboxing mechanisms are implemented and audited.

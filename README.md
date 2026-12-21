# Unloved

**A macOS Application Compatibility Runtime for Linux**

> *Built for Linux. Designed for compatibility. Made for the applications that were never meant to run here.*

Unloved is an open-source systems compatibility runtime written in Rust that aims to run macOS applications natively on Linux without requiring a macOS installation or a full virtual machine.

## Current Status

**Phase 0 & Phase 1 (Active):**
- Modular 19-crate Cargo workspace established.
- Architecture, Darwin ABI research, and hybrid execution strategy documented.
- **`unloved-macho`** and **`unloved inspect` / `unloved deps` / `unloved system-info`** implemented and tested for 64-bit Mach-O, Universal/Fat binaries, and `.app` application bundles.
- Runtime execution (`unloved run`), dynamic linking, Darwin syscall translation, Objective-C, and GUI/Flutter compatibility are **not yet implemented** and return explicit `NotImplemented` diagnostics.

## Goals

- Load and inspect 64-bit Mach-O and Universal/Fat binaries (`x86_64` initially, `arm64` planned).
- Provide a Darwin/BSD and Mach compatibility layer backed by native Linux APIs.
- Implement dynamic linking (`dyld` semantics) and Objective-C / Apple framework subsets incrementally.
- Integrate with native Linux desktop environments (Wayland and X11 via `winit` and `wgpu`).
- Use **LocalSend for macOS** (Flutter-based) as the first major graphical application benchmark.

## Installation & Building

Prerequisites: Linux (`x86_64`), Rust toolchain (`>= 1.80`).

```bash
cargo build --workspace
cargo test --workspace
```

## Usage (Currently Implemented Commands)

```bash
# Display version
cargo run -p unloved-cli -- --version

# Inspect a Mach-O executable or dylib
cargo run -p unloved-cli -- inspect path/to/binary

# Inspect all slices of a Universal/Fat binary
cargo run -p unloved-cli -- inspect path/to/universal_binary --all-slices

# Inspect a macOS .app bundle
cargo run -p unloved-cli -- inspect path/to/Application.app

# Inspect dynamic library dependencies
cargo run -p unloved-cli -- deps path/to/binary_or_app

# Display host and subsystem status
cargo run -p unloved-cli -- system-info
```

## Supported Architectures

- **Host:** Linux `x86_64`
- **Guest (Inspection):** 64-bit Mach-O (`x86_64`, `arm64`, Universal/Fat)
- **Guest (Execution):** Not yet implemented (`x86_64` targeted in Phase 2; `arm64` planned for a future phase)

## Limitations

- Unloved is currently at **Phase 1 (Mach-O inspection)**. Executing macOS binaries (`unloved run`) is not yet available.
- FairPlay / App Store encrypted binaries (`cryptid != 0`) are detected and reported as unsupported.
- Binary `Info.plist` (`bplist00`) parsing is not yet implemented; XML `Info.plist` files are supported.
- Unloved is **not** a security sandbox; see [ARCHITECTURE.md](ARCHITECTURE.md) for the trust model.

## Documentation

- [ARCHITECTURE.md](ARCHITECTURE.md) — System design, execution strategy, trust model, and crate boundaries
- [ROADMAP.md](ROADMAP.md) — Development phases and LocalSend milestones
- [COMPATIBILITY.md](COMPATIBILITY.md) — Tested targets, subsystem support, and known gaps
- [CONTRIBUTING.md](CONTRIBUTING.md) — Coding standards and test workflow
- [docs/research/execution-strategy.md](docs/research/execution-strategy.md) — Phase 0 Darwin ABI & execution model analysis

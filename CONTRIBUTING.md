# Contributing to Unloved

Unloved is a systems-level macOS compatibility runtime for Linux written in Rust.
Because compatibility layers fail unpredictably when built on guesses, all contributions
must follow our research-driven, modular, and test-first development rules.

## Development Environment

### Prerequisites

- **Host OS**: Linux (`x86_64` primary target)
- **Rust Toolchain**: `rustc` / `cargo` >= 1.80 (2021 edition)
- **Optional Cross-Toolchain**: `clang` and `ld64.lld` (LLVM Darwin linker) for building minimal test Mach-O binaries

### Building and Testing

```bash
# Build the entire workspace
cargo build --workspace

# Run all unit and integration tests
cargo test --workspace

# Run clippy and formatting checks
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
```

## Coding Conventions

1. **Never fake functionality.** Do not return `Ok(())` or dummy success values for unimplemented APIs. Return explicit `NotImplemented` / `Unsupported` errors.
2. **Keep subsystems modular.** Do not merge parsing, loading, linking, syscall translation, or framework logic into a single crate.
3. **Treat guest inputs as untrusted.** Validate every Mach-O offset, length, count, and alignment with checked arithmetic before slicing or indexing.
4. **Minimize and isolate `unsafe`.** Any `unsafe` block must be small, justified with a `// SAFETY:` comment, and covered by targeted tests.
5. **Preserve documentation accuracy.** Only document implemented behavior as working; mark planned features explicitly.
6. **Test every change.** Every bug fix or new feature must add unit and/or integration tests.

## Contribution Workflow

1. Check `ROADMAP.md` and `COMPATIBILITY.md` to confirm phase alignment.
2. Research the exact macOS / Darwin / Mach-O specification before implementing.
3. Implement changes in the relevant crate with tests under the crate and/or `tests/<subsystem>/`.
4. Verify `cargo fmt`, `cargo clippy`, and `cargo test --workspace` pass cleanly.
5. Update documentation if public interfaces or compatibility statuses change.

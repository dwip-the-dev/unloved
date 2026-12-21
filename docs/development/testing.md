# Developer Setup & Verification Guide

## Quick Verification Commands

```bash
# Inspect workspace formatting
cargo fmt --all -- --check

# Run strict clippy lints across all workspace members
cargo clippy --workspace --all-targets -- -D warnings

# Run all unit and integration tests
cargo test --workspace

# Inspect a Mach-O binary via CLI
cargo run -p unloved-cli -- inspect <path>
```

## Testing Against Real Mach-O Binaries on Linux

If LLVM (`clang` and `ld64.lld`) is installed, you can compile a minimal relocatable Mach-O object
for manual inspection tests:

```bash
clang --target=x86_64-apple-darwin -c examples/compatibility-tests/hello_macos.c -o /tmp/hello_macos.o
cargo run -p unloved-cli -- inspect /tmp/hello_macos.o --symbols --segments
```

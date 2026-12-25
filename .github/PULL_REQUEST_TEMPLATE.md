## Summary

<!-- Briefly describe what this PR changes and why. -->

## Related Issue(s)

<!-- e.g., Fixes #12 -->

## Subsystem(s) Affected

- [ ] `macho` / `dmg` (parsing & extraction)
- [ ] `loader` / `linker` (mapping, fixups, dynamic linking)
- [ ] `darwin` / `syscall` / `mach` / `networking` / `security`
- [ ] `objc` / `swift` / `corefoundation` / `foundation`
- [ ] `coregraphics` / `coretext` / `metal` / `appkit` / `graphics` / `window`
- [ ] `cli` / `runtime` / `execution` / `configuration` / `diagnostics`
- [ ] Docs / CI / templates

## Checklist

- [ ] No fake success stubs for unimplemented functionality
- [ ] Any `unsafe` code is minimal, isolated, and documented with `// SAFETY:`
- [ ] Guest-controlled offsets, lengths, and paths are validated
- [ ] Added/updated unit or integration tests
- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes
- [ ] `cargo test --workspace` passes
- [ ] Documentation (`README.md`, `ROADMAP.md`, `COMPATIBILITY.md`) updated if behavior/status changed

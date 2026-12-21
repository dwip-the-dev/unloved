# Unloved Compatibility Matrix

## Application Compatibility

| Application | Architecture | Status | Notes |
|---|---|---|---|
| `hello_macos` (minimal C) | `x86_64` | Not tested | Source staged in `examples/compatibility-tests/hello_macos.c` (Phase 2 target) |
| Objective-C test | `x86_64` | Not tested | Targeted in Phase 5 |
| Foundation test | `x86_64` | Not tested | Targeted in Phase 5 |
| Flutter test | `x86_64` | Not tested | Targeted in Phase 7 |
| LocalSend | `x86_64` | Not tested | Targeted in Phase 8 (inspection ready via `unloved inspect LocalSend.app`) |

Status definitions: `Not tested` | `Unsupported` | `Partially working` | `Launches` | `Functional` | `Fully tested`.

## Subsystem Compatibility

| Subsystem | Crate | Status | Details |
|---|---|---|---|
| Mach-O Parser | `unloved-macho` | **Implemented (Phase 1)** | 64-bit & Fat/Universal headers, load commands, segments/sections, symbols, dylibs, `LC_CODE_SIGNATURE` metadata |
| Configuration | `unloved-configuration` | **Implemented (Phase 1)** | TOML schema for runtime, filesystem, networking, graphics |
| Diagnostics | `unloved-diagnostics` | **Implemented (Phase 1)** | `tracing` initialization and structured compatibility report types |
| CLI | `unloved-cli` | **Implemented (Phase 1)** | `inspect` (`--all-slices`, `--segments`, `--symbols`, `--json`), `deps`, `system-info`, `.app` bundle inspection |
| Loader | `unloved-loader` | Not implemented | Phase 2 |
| Execution | `unloved-execution` | Not implemented | Phase 2 |
| Syscall / Darwin / Mach | `unloved-syscall`, `unloved-darwin`, `unloved-mach` | Not implemented | Phase 2–3 |
| Dynamic Linker | `unloved-linker` | Not implemented | Phase 4 |
| Objective-C & Frameworks | `unloved-objc`, `unloved-foundation`, `unloved-corefoundation`, `unloved-coregraphics`, `unloved-appkit` | Not implemented | Phase 5–7 |
| Window & Graphics | `unloved-window`, `unloved-graphics` | Not implemented | Phase 6–7 |

## Known Limitations

- Binary `Info.plist` (`bplist00`) files are detected and skipped with a warning during `.app` inspection.
- 32-bit Mach-O and big-endian Mach-O binaries are parsed for inspection but flagged as unsupported for execution.
- Encrypted binaries (`LC_ENCRYPTION_INFO*` with `cryptid != 0`) are flagged as unsupported.

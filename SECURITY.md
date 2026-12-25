# Security Policy

## Trust Model

Unloved executes third-party macOS binaries inside the host Linux user-space process.
**Unloved is not a security sandbox.** Only run macOS `.app` bundles, `.dmg` images,
and Mach-O binaries from sources you trust.

Hardening measures implemented today:
- Static parsers (`unloved-macho`, `unloved-dmg`) validate offsets, sizes, run counts, and B-tree cycles with checked arithmetic and do not execute guest code.
- `.dmg` extraction rejects path traversal (`..`, `/`, NUL bytes) and relative symlinks that escape the extracted bundle root.
- Guest `dlopen` handles are tagged so Mach-O pointers are never passed into glibc's `dlsym`.

## Reporting a Vulnerability

If you discover a security vulnerability (for example, a parser crash/DoS, arbitrary
file write during `.dmg` extraction, or memory-safety bug in `unloved-macho` / `unloved-dmg`),
please do **not** open a public issue with exploit details.

Instead, report it privately via **GitHub Security Advisories** on this repository
(`Security` tab → `Report a vulnerability`).

Include:
- Affected version or commit SHA
- Minimal reproduction steps (avoid sharing proprietary/copyrighted binaries)
- Impact assessment

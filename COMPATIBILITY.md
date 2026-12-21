# Unloved Compatibility Matrix

## Application Compatibility

| Application | Architecture | Status | Notes |
|---|---|---|---|
| `hello_macos` (minimal C) | `x86_64` | Functional | Compiled with `clang --target=x86_64-apple-darwin` + `ld64.lld`; runs via `unloved run` (`printf`, `puts`, raw Darwin `syscall`) |
| Objective-C test | `x86_64` | Functional | Compiled with `clang --target=x86_64-apple-macos13.0 -fobjc-arc -fblocks`; runs via `unloved run` |
| Foundation test | `x86_64` | Functional | Tested `NSString`, `@"..."` constant strings, `NSMutableArray`, `NSProcessInfo`, `NSLog`, `@autoreleasepool` |
| Flutter test | `x86_64` | Not tested | Targeted in Phase 7 |
| LocalSend | `x86_64` | Not tested | Targeted in Phase 8 (inspection ready via `unloved inspect LocalSend.app`) |

Status definitions: `Not tested` | `Unsupported` | `Partially working` | `Launches` | `Functional` | `Fully tested`.

## Subsystem Compatibility

| Subsystem | Crate | Status | Details |
|---|---|---|---|
| Mach-O Parser | `unloved-macho` | **Implemented (Phase 1)** | 64-bit & Fat/Universal headers, load commands, segments/sections, symbols, dylibs, `LC_CODE_SIGNATURE` metadata |
| Configuration | `unloved-configuration` | **Implemented (Phase 1)** | TOML schema for runtime, filesystem, networking, graphics |
| Diagnostics | `unloved-diagnostics` | **Implemented (Phase 1)** | `tracing` initialization and structured compatibility report types |
| CLI | `unloved-cli` | **Implemented (Phase 2)** | `inspect`, `deps`, `run`, `system-info`, `.app` bundle inspection |
| Loader | `unloved-loader` | **Implemented (Phase 2)** | Segment `mmap`, BSS zeroing, `mprotect` protections, VA translation |
| Execution | `unloved-execution` | **Implemented (Phase 2)** | Native Hybrid ABI (`LC_MAIN` invocation on `x86_64`) |
| Syscall / Darwin | `unloved-syscall`, `unloved-darwin` | **Implemented (Core)** | Linux SUD, `stat`/`mmap`/`fcntl`, pthreads, `os_unfair_lock`, `sysctl`, TLV, Blocks/GCD |
| Mach | `unloved-mach` | **Implemented (Core)** | Task/host/thread ports, `mach_timebase_info`/`mach_absolute_time`, `vm_allocate`/`vm_protect`, semaphores |
| Networking | `unloved-networking` | **Implemented (Core)** | `sockaddr`/`addrinfo`/`setsockopt` translation, UDP/TCP sockets, `kqueue`/`kevent` (`epoll`) |
| Dynamic Linker | `unloved-linker` | **Implemented (Core)** | Multi-dylib `@rpath`/`@loader_path` loader, export trie, chained fixups, opcode binding, initializers |
| Objective-C | `unloved-objc` | **Implemented (Core)** | `objc_msgSend`/`Super2` asm, class realization, relative method lists, ARC, autorelease pools |
| CoreFoundation & Foundation | `unloved-corefoundation`, `unloved-foundation` | **Implemented (Core)** | Toll-free `CFString`/`NSString`, `CFArray`/`NSArray`, `CFDictionary`/`NSDictionary`, `CFData`/`NSData`, `CFNumber`/`NSNumber`, `CFURL`/`NSURL`, `CFBundle`/`NSBundle`, `CFRunLoop`/`NSRunLoop` |
| Graphics / AppKit | `unloved-coregraphics`, `unloved-appkit`, `unloved-window`, `unloved-graphics` | Not implemented | Phase 6–7 |

## Known Limitations

- Binary `Info.plist` (`bplist00`) files are detected and skipped with a warning during `.app` inspection.
- 32-bit Mach-O and big-endian Mach-O binaries are parsed for inspection but flagged as unsupported for execution.
- Encrypted binaries (`LC_ENCRYPTION_INFO*` with `cryptid != 0`) are flagged as unsupported.

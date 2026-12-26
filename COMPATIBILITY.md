# Unloved Compatibility Matrix

## Application Compatibility

| Application | Architecture | Status | Notes |
|---|---|---|---|
| `hello_macos` (minimal C) | `x86_64` | Functional | Compiled with `clang --target=x86_64-apple-darwin` + `ld64.lld`; runs via `unloved run` |
| Objective-C test | `x86_64` | Functional | Compiled with `clang --target=x86_64-apple-macos13.0 -fobjc-arc -fblocks`; runs via `unloved run` |
| Foundation test | `x86_64` | Functional | `NSString`, `@"..."` constant strings, `NSMutableArray`, `NSProcessInfo`, `NSLog`, `@autoreleasepool` |
| **LocalSend.app** (Flutter) | `x86_64` | **Functional** | UI, Light/Dark mode, scrolling, LAN discovery, real `kdialog` file picker, bidirectional HTTPS mTLS transfers verified (PC → Phone 67 ms, Phone → PC multi-file 18 ms) |
| **LocalSend-1.19.1.dmg** | `x86_64` | **Functional** | Pure-Rust UDIF+zlib+HFS+ inspection & extraction verified; boots all 26 images, `MainMenu.nib`, Flutter VM, and opens window directly from `.dmg` (`v0.2`) |
| **Maccy 2.8.0** (SwiftUI + SwiftData) | `x86_64` | **Partially working** | 2,579/2,579 symbols resolved (0 missing; SwiftUI fallbacks reduced 188 → 131); discovers all 66 `SwiftUI.View` types from `__swift5_proto`; executes `FloatingPanelRootView.body -> ContentView.body` live under `swiftcc`; interactive `450x800` `'Maccy'` window with Wayland/X11 clipboard sync, JSON persistence, filtering, pin/delete, `Up`/`Down`/`Enter`, `Ctrl/Cmd+1..9` quick copy, and dynamic `Clear` button (`AttributeGraph` lowering WIP) |
| ARM64 / Apple Silicon apps | `arm64` | Inspection only | Mach-O inspection works; execution not yet implemented |

Status definitions: `Not tested` | `Unsupported` | `Partially working` | `Launches` | `Functional` | `Fully tested`.

## Subsystem Compatibility

| Subsystem | Crate | Status | Details |
|---|---|---|---|
| Mach-O Parser | `unloved-macho` | **Implemented** | 64-bit & Fat/Universal headers, load commands, segments/sections, symbols, dylibs, `LC_CODE_SIGNATURE` metadata |
| DMG Reader | `unloved-dmg` | **Implemented (v0.2)** | Pure-Rust UDIF (`koly`/`blkx`/`mish`), `raw`/`zero`/`ignore`/`zlib`, read-only HFS+/HFSX with extents overflow, safe symlink/exec extraction, XDG cache |
| Configuration | `unloved-configuration` | **Implemented** | TOML schema for runtime, filesystem, networking, graphics |
| Diagnostics | `unloved-diagnostics` | **Implemented** | `tracing` initialization and structured compatibility report types |
| CLI | `unloved-cli` | **Implemented** | `inspect`, `deps`, `compatibility`, `run`, `system-info` for Mach-O, `.app`, and `.dmg` (`--app`, `--no-cache`, `--json`) |
| Loader | `unloved-loader` | **Implemented** | Segment `mmap`, BSS zeroing, `mprotect` protections, VA translation |
| Execution | `unloved-execution` | **Implemented** | Native Hybrid ABI (`LC_MAIN` invocation on `x86_64`) |
| Syscall / Darwin | `unloved-syscall`, `unloved-darwin` | **Implemented** | `stat`/`mmap`/`fcntl`, pthreads, `os_unfair_lock`, `sysctl`, TLV, Blocks/GCD |
| Mach | `unloved-mach` | **Implemented** | Task/host/thread ports, `mach_timebase_info`/`mach_absolute_time`, `vm_allocate`/`vm_protect`, semaphores |
| Networking & Security | `unloved-networking`, `unloved-security` | **Implemented** | `sockaddr`/`addrinfo`/`setsockopt`, UDP/TCP sockets, `kqueue`/`kevent` (`epoll`), `CommonCrypto`, `Security.framework` |
| Dynamic Linker | `unloved-linker` | **Implemented** | Multi-dylib `@rpath`/`@loader_path` loader, export trie, chained fixups, opcode binding, initializers, tagged guest `dlopen`/`dlsym` |
| Objective-C | `unloved-objc` | **Implemented** | `objc_msgSend`/`Super2`/`stret` asm trampolines, class realization, relative method lists, ARC, weak refs, associated objects |
| Swift Runtime | `unloved-swift` | **Implemented** | Metadata/VWTs, ARC, `String`/`Array`/`Dictionary`/`URL` bridging, `_SwiftValue` boxing, `swift_dynamicCast`, symbolic generic resolution (`So<len><name>C`, `y...G`, HLE generics), `swiftcc` x86_64 thunks, concurrency/dispatch/Foundation extras |
| SwiftUI, SwiftData & AppIntents | `unloved-swiftui`, `unloved-swiftdata`, `unloved-appintents` | **Partially implemented (v0.3)** | `metadata.rs` field-offset tables, `styles.rs` (`LocalizedStringKey`/`Color`/`Font`/`FWC` enum tags), `trace.rs` (`UNLOVED_TRACE_SWIFTUI`), `ViewNode` IR (`Frame`/`Opacity`/`Border`/`Badge` + flex `Spacer`) & `ab_glyph` renderer, `State`/`Binding`/`Bindable`/`FocusState`/`EnvironmentValues`, `ObservationRegistrar`, `__swift5_proto` `View` discovery & `View.body` evaluator, `ModelContainer`/`ModelContext` CRUD + JSON persistence, `AppIntents` HLE; full `AttributeGraph` lowering WIP |
| CoreFoundation & Foundation | `unloved-corefoundation`, `unloved-foundation` | **Implemented** | Toll-free `CFString`/`NSString`, `CFArray`/`NSArray`, `CFDictionary`/`NSDictionary`, `CFData`/`NSData`, `CFNumber`/`NSNumber`, `CFURL`/`NSURL`, `CFBundle`/`NSBundle`, `CFRunLoop`/`NSRunLoop`, `NSTimer` (`CFRunLoopTimer`), `NSFileManager`, `NSProcessInfo` |
| CoreGraphics & CoreText | `unloved-coregraphics`, `unloved-coretext` | **Implemented** | Geometry, bitmap contexts, SFNT font tables (`ttf-parser`), glyph rasterization (`ab_glyph`), fallback lookup |
| Metal | `unloved-metal` | **Implemented** | CPU-backed object model, ordered render/blit encoders, MSL uniform/struct layouts, Skia shadow LUTs, glyph-atlas blits, `IOSurface` |
| AppKit & Windowing | `unloved-appkit`, `unloved-graphics`, `unloved-window` | **Implemented** | `NIBArchive` loader, `NSApplication`/`NSWindow`/`NSPanel`/`NSView`/`CALayer`/`NSEvent`, `HostingViewAdapter`, Wayland/X11 `NSPasteboard` (`wl-paste`/`wl-copy`, `xclip`/`xsel` fallback), Carbon hotkeys (`winit`), `CVDisplayLink`, `FlutterRunLoop` bridge, `kdialog`/`zenity` `NSOpenPanel`/`NSSavePanel`, `winit` + `wgpu` (`softbuffer` fallback) |

## Known Limitations

- **DMG formats:** `zlib`, `raw`, `zero`, and `ignore` runs inside UDIF containers with `HFS+`/`HFSX` partitions are supported. `LZFSE`, `bzip2`, `ADC`, `LZMA`, and `APFS` return explicit unsupported errors.
- **LocalSend minor warnings:** Unused Auto Layout/`NSMenu` selectors, `NSConstantArray` (`containsObject:`, `indexOfObject:`), 6 optional `_objc_*` symbols in `objective_c.framework`, and missing `xkbcommon` compose file on `en_IN.ISO8859-1`.
- **Binary `Info.plist` (`bplist00`)** files are detected and skipped with a warning during `.app` inspection.
- **32-bit / big-endian Mach-O** and **FairPlay-encrypted binaries** (`cryptid != 0`) are flagged as unsupported.
- **No kernel sandbox:** Guest macOS code runs in the host Linux user-space process.

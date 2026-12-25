# Unloved Development Roadmap

## Phase Overview

| Phase | Name | Status | Exit Condition |
|---|---|---|---|
| **Phase 0** | Research & Architecture | **Completed** | Documented architecture, Darwin ABI analysis, execution strategy, workspace, CI |
| **Phase 1** | Mach-O Inspection | **Completed** | `unloved inspect` & `unloved deps` safely parse 64-bit, Fat, and `.app` bundles with tests |
| **Phase 2** | Minimal Executable Compatibility | **Completed** | Real `x86_64` Mach-O `hello_macos` executes via `unloved run` (`printf`/`puts` + raw Darwin `syscall`) |
| **Phase 3** | Darwin Runtime | **Completed** | Filesystem, `stat`, `mmap`, pthreads, `os_unfair_lock`, `sysctl`, TLV, Blocks/GCD, Mach VM/time/semaphores, BSD sockets & `kqueue` |
| **Phase 4** | Dynamic Linking | **Completed** | `@rpath`/`@loader_path` multi-dylib loading, export trie, chained fixups & opcode binding, initializers, tagged guest `dlopen`/`dlsym` |
| **Phase 5** | Objective-C, Swift & Foundation | **Completed** | `objc_msgSend` asm dispatch, relative method lists, ARC/autorelease, Swift ABI/`_SwiftValue`/`swiftcc` thunks, `CoreFoundation` + `Foundation` |
| **Phase 6** | Linux GUI Integration | **Completed** | Wayland & X11 windowing via `winit` + `wgpu` (`softbuffer` fallback), `CVDisplayLink` cadence, `kdialog`/`zenity` file panels |
| **Phase 7** | Flutter & Metal Compatibility | **Completed** | `FlutterMacOS.framework` embedder, `unloved-metal` CPU object model, MSL uniform/shadow/blit support, `CoreText` metrics |
| **Phase 8** | LocalSend (v0.1) | **Completed** | Unmodified `LocalSend.app` renders Light/Dark UI, scrolls, picks files via `kdialog`, discovers LAN peers, and transfers files both ways over HTTPS mTLS |
| **Phase 9** | Native `.dmg` Support (v0.2) | **In Progress** | Pure-Rust UDIF + zlib + HFS+/HFSX reader (`unloved-dmg`), caching, and direct `unloved run App.dmg` / `inspect` / `deps` / `compatibility` |
| **Phase 10** | Broader App & Codec Support | Planned | APFS, LZFSE/bzip2/LZMA DMGs, binary plist (`bplist00`), broader AppKit/Auto Layout, `arm64` execution research |

## LocalSend Milestones (`v0.1` — Completed)

- [x] **LS-01**: Inspect and document the `LocalSend.app` application bundle (`LocalSend-1.19.1.dmg`, `org.localsend.localsendApp`, 28 bundled frameworks)
- [x] **LS-02**: Identify Mach-O architecture (`x86_64` + `arm64` Universal/Fat) and dylib/framework dependencies
- [x] **LS-03**: Identify required macOS framework, Swift, and Objective-C symbols
- [x] **LS-04**: Produce a dependency and API compatibility report (`unloved compatibility`)
- [x] **LS-05**: Establish executable loading for a minimal test application
- [x] **LS-06**: Establish the minimum required Darwin/Mach runtime environment
- [x] **LS-07**: Implement required Foundation / CoreFoundation / Swift / AppKit compatibility
- [x] **LS-08**: Establish graphical Linux window integration (Wayland/X11 via `winit` + `wgpu`)
- [x] **LS-09**: Initialize the Flutter engine (`FlutterMacOS.framework`)
- [x] **LS-10**: Render the LocalSend interface (Light & Dark Mode, shadows, text, scrolling)
- [x] **LS-11**: Implement filesystem, native `kdialog` picker, and networking compatibility (TCP/UDP discovery + HTTPS mTLS)
- [x] **LS-12**: Validate real bidirectional LocalSend transfers between Linux and an Android phone

## v0.2 Milestones — Native `.dmg` Running Support

- [x] **DMG-01**: Pure-Rust UDIF `koly` trailer, XML `blkx` plist, and `mish` block table parser (`unloved-dmg`)
- [x] **DMG-02**: Chunk-cached random-access reader supporting `zero`, `ignore`, `raw`, and `zlib` (`0x80000005`)
- [x] **DMG-03**: Read-only HFS+/HFSX volume header, extents overflow B-tree, catalog B-tree, and safe `.app` extraction (preserving symlinks & POSIX exec bits)
- [x] **DMG-04**: Persistent extraction cache under `$XDG_CACHE_HOME/unloved/dmg/` with completion marker
- [x] **DMG-05**: CLI integration for `inspect`, `deps`, `compatibility`, and `run` with `--app` and `--no-cache`
- [ ] **DMG-06**: Validate full interactive execution & release `v0.2`
- [ ] **DMG-07**: Future codecs & filesystems: `LZFSE`, `bzip2`, `ADC`, `LZMA`, and read-only `APFS`

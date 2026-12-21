# Unloved Development Roadmap

## Phase Overview

| Phase | Name | Status | Exit Condition |
|---|---|---|---|
| **Phase 0** | Research & Architecture | **Completed** | Documented architecture, Darwin ABI analysis, execution strategy, workspace, CI |
| **Phase 1** | Mach-O Inspection | **Completed (Initial)** | `unloved inspect` & `unloved deps` safely parse 64-bit, Fat, and `.app` bundles with tests |
| **Phase 2** | Minimal Executable Compatibility | **Completed** | Real `x86_64` Mach-O `hello_macos` executes via `unloved run` (`printf`/`puts` + raw Darwin `syscall`) |
| **Phase 3** | Darwin Runtime | **Completed (Core)** | Filesystem, `stat`, `mmap`, pthreads, `os_unfair_lock`, `sysctl`, TLV, Blocks/GCD, Mach VM/time/semaphores, BSD sockets & `kqueue` |
| **Phase 4** | Dynamic Linking | **Completed (Core)** | `@rpath`/`@loader_path` multi-dylib loading, export trie, chained fixups & opcode binding, initializers |
| **Phase 5** | Objective-C & Foundation | **Completed (Core)** | `objc_msgSend` asm dispatch, relative method lists, ARC/autorelease, `CoreFoundation` + `Foundation` classes |
| **Phase 6** | Linux GUI Integration | Planned | Wayland & X11 windowing via `winit` + `wgpu` for an internal GUI guest test |
| **Phase 7** | Flutter Compatibility | Planned | `FlutterMacOS.framework` embedder interfaces researched, implemented, and rendering |
| **Phase 8** | LocalSend | Planned | LocalSend launches, renders UI, discovers peers, and transfers files on LAN |

## LocalSend Milestones

- [x] **LS-01**: Inspect and document the `LocalSend.app` application bundle (`LocalSend-1.19.1.dmg`, `org.localsend.localsendApp`, 28 bundled frameworks)
- [x] **LS-02**: Identify Mach-O architecture (`x86_64` + `arm64` Universal/Fat) and dylib/framework dependencies (`FlutterMacOS.framework`, `App.framework`, `rust_lib_localsend_app.framework`, Swift/ObjC/Cocoa/Metal/IOSurface)
- [ ] **LS-03**: Identify required macOS framework and Objective-C symbols
- [ ] **LS-04**: Produce a dependency and API compatibility report
- [ ] **LS-05**: Establish executable loading for a minimal test application
- [ ] **LS-06**: Establish the minimum required Darwin/Mach runtime environment
- [ ] **LS-07**: Implement required Foundation / CoreFoundation / AppKit compatibility
- [ ] **LS-08**: Establish graphical Linux window integration (Wayland/X11)
- [ ] **LS-09**: Initialize the Flutter engine (`FlutterMacOS.framework`)
- [ ] **LS-10**: Render the LocalSend interface
- [ ] **LS-11**: Implement filesystem and networking compatibility (TCP/UDP multicast/mDNS)
- [ ] **LS-12**: Validate real LocalSend file transfers between devices

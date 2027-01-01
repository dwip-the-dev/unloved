# Unloved Compatibility Matrix

## Application Compatibility

| Application | Architecture | Status | Notes |
|---|---|---|---|
| `hello_macos` (minimal C) | `x86_64` | Functional | Compiled with `clang --target=x86_64-apple-darwin` + `ld64.lld`; runs via `unloved run` |
| Objective-C test | `x86_64` | Functional | Compiled with `clang --target=x86_64-apple-macos13.0 -fobjc-arc -fblocks`; runs via `unloved run` |
| Foundation test | `x86_64` | Functional | `NSString`, `@"..."` constant strings, `NSMutableArray`, `NSProcessInfo`, `NSLog`, `@autoreleasepool` |
| **LocalSend.app** (Flutter) | `x86_64` | **Functional** | UI, Light/Dark mode, scrolling, LAN discovery, real `kdialog` file picker, bidirectional HTTPS mTLS transfers verified (PC → Phone 67 ms, Phone → PC multi-file 18 ms) |
| **LocalSend-1.19.1.dmg** | `x86_64` | **Functional** | Pure-Rust UDIF+zlib+HFS+ inspection & extraction verified; boots all 26 images, `MainMenu.nib`, Flutter VM, and opens window directly from `.dmg` (`v0.2`) |
| **Maccy 2.8.0** (SwiftUI + SwiftData) | `x86_64` | **Functional (Gold)** | 2,579/2,579 symbols resolved (0 missing, **0** SwiftUI fallback stubs bound); discovers 66 `SwiftUI.View` types; executes `FloatingPanelRootView.body -> ContentView.body` live under `swiftcc`; interactive `450x800` `'Maccy'` window with Light/Dark Mode, fuzzy search, pinned separation, relative timestamps, URL/CODE/ML classification, multi-line Preview pane, Preferences view, Wayland/X11 persistence (`maccy_state.json`), 2-step `Clear`, `Home`/`End`/`PageUp`/`PageDown`/`Tab`/`Ctrl+,`/`Ctrl+P`/`Ctrl+D`/`Ctrl/Cmd+1..9` (`AttributeGraph` native lowering of remaining 64 views on roadmap) |
| **Stats 3.1.5** (`eu.exelban.Stats`) | `x86_64` | **Partially working (Silver)** | All 10 bundled frameworks (`CPU`, `GPU`, `RAM`, `Disk`, `Sensors`, `Net`, `Battery`, `Bluetooth`, `Clock`, `Remote`) + LevelDB initialize cleanly; real Linux-backed `sysctl` (`HW_MODEL`, `HW_MEMSIZE`, `KERN_HOSTNAME`, `KERN_BOOTTIME`), `HOST_BASIC_INFO`, `IOPSCopyPowerSourcesInfo` (`/sys/class/power_supply`), `SCNetworkInterfaceCopyAll` (`/sys/class/net`), and hwmon/thermal sensor detection (7 sensors on test host) with graceful `AppleSMC` absence; real `libc++` 24-byte SSO `std::string`/`ostream`, `NSFastEnumerationIterator`, `Assets.car` lookup, UTF-16/UTF-8 `.strings` localization (`en.lproj/Localizable.strings`); real Swift `Notification` + 40-byte `AnyHashable` + `Dictionary._bridgeToObjectiveC` ABI (`NSNotificationCenter` `userInfo["module"]` dispatch), `NSTabView`/`NSTabViewItem`, interactive `NSSegmentedControl`, and genuine unmodified `Stats.app` AppKit UI (`900x600`, wgpu) — full 5-page `'Stats Setup'` wizard, `NSStatusBar` host strip, `SettingsWindow` split-view sidebar, live `Dashboard`, and `CPU`/`RAM`/module settings views with real `Module`/`Widgets` tab switching (`PosixLogger::Logv` locale facet disabled; `config.plist` widget loading, `SystemKit` CPU/GPU/OS strings, `NSPopUpButton`/`StepperInput`, `.icns` PNG decode & AppleSMC sensors on roadmap) |
| **CotEditor 7.2.1** (`CotEditor_7.2.1.dmg`) | `x86_64` | **Partially working (Silver)** | Opens directly from pure-Rust APFS/DMG reader (`unloved-dmg`); launches unmodified `Untitled` window and opens text files (`unloved run CotEditor_7.2.1.dmg file.txt`) via `application:openFiles:` + `NSDocumentController` fallback; `NSSplitViewController` (`addChildViewController:`, `setSplitViewItems:`), `NSFileWrapper`, `ObservationRegistrar`, `Synchronization.Mutex<T>`, `UTType`, `URL.resourceValues`/`pathComponents`/`standardizedFileURL`/`path(percentEncoded:)`, `swift_dict_bridge_from_objc` stride fix; crisp `800x600` editor UI with line-number gutter, active-line highlight, selection, scrollbar, and native `NSTextView` keyboard/mouse/clipboard/scroll/save (`Cmd/Ctrl+A/C/X/V/S`) input |
| ARM64 / Apple Silicon apps | `arm64` | Inspection only | Mach-O inspection works; execution not yet implemented |

Status definitions: `Not tested` | `Unsupported` | `Partially working` | `Launches` | `Functional` | `Fully tested`.

## Subsystem Compatibility

| Subsystem | Crate | Status | Details |
|---|---|---|---|
| Mach-O Parser | `unloved-macho` | **Implemented** | 64-bit & Fat/Universal headers, load commands, segments/sections, symbols, dylibs, `LC_CODE_SIGNATURE` metadata |
| DMG Reader | `unloved-dmg` | **Implemented (v0.4)** | Pure-Rust UDIF (`koly`/`blkx`/`mish`), `raw`/`zero`/`ignore`/`zlib`, read-only HFS+/HFSX (extents overflow) & APFS (`apfs_vol.rs`), safe symlink/exec extraction, XDG cache |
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
| Swift Runtime | `unloved-swift` | **Implemented (v0.4)** | Metadata/VWTs, ARC, `String`/`Array`/`Dictionary`/`URL` bridging (`val_md` stride), `Synchronization.Mutex<T>` metadata layout, `UTType` (`Info.plist`), `URL` resource/path helpers, `_SwiftValue` boxing, `swift_dynamicCast`, symbolic generic resolution (`So<len><name>C`, `y...G`, HLE generics), `swiftcc` x86_64 thunks, concurrency/dispatch/Foundation extras |
| SwiftUI, SwiftData & AppIntents | `unloved-swiftui`, `unloved-swiftdata`, `unloved-appintents` | **Implemented (v0.4)** | `metadata.rs`, `styles.rs`, `compat_syms.rs` (0 SwiftUI fallbacks in Maccy 2.8.0), `trace.rs`, `clipboard_ui.rs` (persistent store, fuzzy search, Light/Dark, Preview, Preferences, 2-step Clear), `ViewNode` IR & `ab_glyph` renderer, `State`/`Binding`/`Bindable`/`FocusState`/`EnvironmentValues`, real `ObservationRegistrar` (`withMutation`/`withObservationTracking`), `__swift5_proto` `View` discovery & `View.body` evaluator, `ModelContainer`/`ModelContext` CRUD, `AppIntents` HLE; full `AttributeGraph` lowering on roadmap |
| CoreFoundation & Foundation | `unloved-corefoundation`, `unloved-foundation` | **Implemented** | Toll-free `CFString`/`NSString`, `CFArray`/`NSArray`, `CFDictionary`/`NSDictionary`, `CFData`/`NSData`, `CFNumber`/`NSNumber`, `CFURL`/`NSURL`, `CFBundle`/`NSBundle`, `CFRunLoop`/`NSRunLoop`, `NSTimer` (`CFRunLoopTimer`), `NSFileManager`, `NSProcessInfo` |
| CoreGraphics & CoreText | `unloved-coregraphics`, `unloved-coretext` | **Implemented** | Geometry, bitmap contexts, SFNT font tables (`ttf-parser`), glyph rasterization (`ab_glyph`), fallback lookup |
| Metal | `unloved-metal` | **Implemented** | CPU-backed object model, ordered render/blit encoders, MSL uniform/struct layouts, Skia shadow LUTs, glyph-atlas blits, `IOSurface` |
| AppKit & Windowing | `unloved-appkit`, `unloved-graphics`, `unloved-window` | **Implemented (v0.4)** | `NIBArchive` loader, `NSApplication`/`NSWindow`/`NSPanel`/`NSView`/`CALayer`/`NSEvent`, `NSSplitViewController` (`addChildViewController:`, `setSplitViewItems:`), `NSDocumentController` file-open support, native `NSTextView` editor input (caret, word/line selection, drag, scroll, Wayland/X11 clipboard, `Cmd/Ctrl+S`), `HostingViewAdapter`, Wayland/X11 `NSPasteboard` (`wl-paste`/`wl-copy`, `xclip`/`xsel` fallback), Carbon hotkeys (`winit`), `CVDisplayLink`, `FlutterRunLoop` bridge, `kdialog`/`zenity` `NSOpenPanel`/`NSSavePanel`, `winit` + `wgpu` (`softbuffer` fallback) |

## Known Limitations

- **DMG formats:** `zlib`, `raw`, `zero`, and `ignore` runs inside UDIF containers with `HFS+`/`HFSX` and read-only `APFS` partitions are supported. `LZFSE`, `bzip2`, `ADC`, and `LZMA` return explicit unsupported errors.
- **LocalSend minor warnings:** Unused Auto Layout/`NSMenu` selectors, `NSConstantArray` (`containsObject:`, `indexOfObject:`), 6 optional `_objc_*` symbols in `objective_c.framework`, and missing `xkbcommon` compose file on `en_IN.ISO8859-1`.
- **Binary `Info.plist` (`bplist00`)** files are detected and skipped with a warning during `.app` inspection.
- **32-bit / big-endian Mach-O** and **FairPlay-encrypted binaries** (`cryptid != 0`) are flagged as unsupported.
- **No kernel sandbox:** Guest macOS code runs in the host Linux user-space process.

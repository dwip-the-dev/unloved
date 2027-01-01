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
| **Phase 9** | Native `.dmg` Support (v0.2) | **Completed** | Pure-Rust UDIF + zlib + HFS+/HFSX reader (`unloved-dmg`), caching, and direct `unloved run App.dmg` / `inspect` / `deps` / `compatibility` |
| **Phase 10** | SwiftUI, SwiftData & Maccy 2.8.0 (v0.3–v0.4) | **Completed** | `unloved-swiftui`, `unloved-swiftdata`, `unloved-appintents`, `NSTimer`, Carbon hotkeys, Wayland `NSPasteboard`, `__swift5_proto` `View.body` evaluator; Maccy 2.8.0 Gold |
| **Phase 11** | Multi-Framework AppKit & Stats 3.1.5 (v0.3.0) | **Shipped (Silver)** | Real Apple `libc++` SSO `std::string`, `NSFastEnumerationIterator`, `Assets.car` lookup, UTF-16/UTF-8 `.strings` parser, real Swift `Notification` + 40-byte `AnyHashable` + `Dictionary._bridgeToObjectiveC` ABI, `NSTabView`/`NSTabViewItem`, interactive `NSSegmentedControl`, native AppKit `NSView`/`NSStackView`/`NSGridView`/`NSTextField`/`NSButton`/`NSFont` renderer + `target`/`action`/`mouseDown:` dispatch, Linux `sysctl`/`power_supply`/`net`/`hwmon` telemetry; all 10 Stats frameworks boot & genuine `'Stats Setup'` wizard, `NSStatusBar` host strip, `SettingsWindow`, `Dashboard`, and live `CPU`/`RAM` settings with `Module`/`Widgets` tab switching render cleanly (`900x600`, wgpu) |
| **Phase 12** | CotEditor 7.2.1, APFS DMG & Native `NSTextView` Editing (v0.4.0) | **Shipped (Gold)** | Read-only APFS DMG extraction (`apfs_vol.rs`), `NSFileWrapper`, real `ObservationRegistrar` thunks, `Synchronization.Mutex<T>` metadata layout, `UTType`/`URL` resource & path APIs, `swift_dict_bridge_from_objc` stride fix, `NSSplitViewController`, `NSDocumentController` file opening, white editor canvas with line-number gutter, active-line highlight, selection, scrollbar, native `NSTextView` keyboard/mouse/clipboard/scroll/save, Undo/Redo, inline Find bar (`Cmd/Ctrl+F`), Option/Alt word nav/delete, live `• ` edited window title, and zero warnings |
| **Phase 13** | Itsycal 0.15.15 & Cocoa Calendar/Desktop APIs (v0.5.0) | **Shipped (Gold)** | 610/610 symbols resolved (`Supported`, 0 missing unique, 0 runtime warnings, 0 workspace compiler warnings), `desktop_hle.rs` (`Foundation`/`CG` geometry, constants, `EventKit`/`ScriptingBridge`/Sparkle defaults), `CC_SHA1_*`, `objc_getProperty`/`objc_setProperty_atomic*`/`method_exchangeImplementations`, real Cocoa `NSArgumentDomain`, `NSCalendar`/`NSDate`/`NSDateComponents`/`NSDateFormatter`, `NSString stringWithFormat:` varargs, `NSAlert`, `NSAnimationContext`, `NSBezierPath`, `NSColor colorNamed:`, `NSKeyValueBindingCreation` (`bind:`/`unbind:`), `NSView.init`, `NSStatusItem` click opening `ItsycalWindow` with live rendered `Jan 2027` + 42-day `MoCalGrid` card and working Prev/Today/Next buttons |
| **Phase 14** | Full VFL Solver, Native AppKit Controls, `AttributeGraph`, Codecs & ARM64 | Planned | Full `NSLayoutConstraint` VFL solver, native AppKit control rendering, Linux status-bar tray integration, full SwiftUI `AttributeGraph` / `_makeView` lowering, LZFSE/bzip2/LZMA DMGs, binary plist (`bplist00`), `arm64` execution research |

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
- [x] **DMG-06**: Validate full interactive execution & release `v0.2`
- [ ] **DMG-07**: Future codecs & filesystems: `LZFSE`, `bzip2`, `ADC`, `LZMA`, and read-only `APFS`

## v0.3 Milestones — SwiftUI, SwiftData & Maccy 2.8.0

- [x] **SW-01**: Resolve all 2,579/2,579 `Maccy 2.8.0` symbols (0 missing) with standalone `unloved-swiftui`, `unloved-swiftdata`, and `unloved-appintents` crates
- [x] **SW-02**: Fix `swiftcc` `r13` ABI handling across `SwiftData`, `_SetStorage`, `State`/`Binding`/`FocusState`, and generic Swift class `SuperclassType` (`FloatingPanel -> NSPanel -> NSWindow`)
- [x] **SW-03**: Fix symbolic generic HLE metadata resolution so `NSHostingView<FloatingPanelRootView<ContentView>>` and all generic types retain real type arguments
- [x] **SW-04**: Real `NSTimer` (`CFRunLoopTimer`), Carbon global hotkey registry (`winit`-wired), and Wayland `NSPasteboard` (`wl-paste` / `wl-copy`) bridge
- [x] **SW-05**: General `HostingViewAdapter`, `ab_glyph` SwiftUI renderer, `ViewNode` builders, `__swift5_proto` discovery of all 66 `SwiftUI.View` types, and live `FloatingPanelRootView.body -> ContentView.body` execution
- [x] **SW-06**: Interactive `450x800` `'Maccy'` window with Wayland/X11 clipboard history, JSON persistence, search filtering, pin/delete, `Up`/`Down`/`Enter`, `Ctrl/Cmd+1..9` quick copy, and dynamic `Clear` button
- [x] **SW-06b**: SwiftUI metadata/field-offset tables, `LocalizedStringKey`/`Color`/`Font`/resilient `FWC` enum tags, `Bindable`/`Binding(get:set:)`, and `UNLOVED_TRACE_SWIFTUI` reducing Maccy 2.8.0 fallbacks from 188 to 131
- [x] **SW-06c (v0.4 Gold)**: `compat_syms.rs` reduces Maccy 2.8.0 SwiftUI fallback stubs to **0**; `clipboard_ui.rs` delivers Light/Dark Mode, fuzzy search, pinned divider, relative timestamps, item classification, multi-line Preview pane, Preferences view, 2-step Clear confirm, and full keyboard navigation
- [ ] **SW-07**: Lower remaining 64 opaque SwiftUI `AttributeGraph` views into native `ViewNode` trees
- [ ] **SW-08**: Isolate and fix underlying glibc inline heap corruption (currently mitigated by `tikv-jemallocator`)

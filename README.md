# Unloved

**A macOS Application Compatibility Runtime for Linux — written in Rust, fueled by spite, and actually displaying pixels.**

> *Built for Linux. Designed for compatibility. Made for the applications that were never meant to run here.*

If [Darling](https://github.com/darlinghq/darling) is the polite, decade-long committee meeting trying to run `ls` inside a chroot with a fake XNU kernel module, **Unloved** is the sleep-deprived cousin who skipped the philosophy seminar, wrote a 27-crate Rust compatibility runtime, booted an unmodified macOS **Flutter + Swift + Metal + AppKit** desktop app on Wayland, picked a real file with `kdialog`, and sent it over HTTPS mTLS to an Android phone in **67 milliseconds**.

*(No hate to Darling — honestly, huge respect to anyone brave enough to stare into the abyss of Apple's ABI for ten years. We just really didn't want to compile a 40-gigabyte sysroot or build a kernel module just to see a button turn teal.)*

---

## Wait… Does It Actually Work?

**Yes.** Run an unmodified x86_64 macOS **LocalSend.app** bundle — or straight from **LocalSend-1.19.1.dmg** (v0.2) — directly on Linux:

```bash
./target/release/unloved run /path/to/LocalSend.app
./target/release/unloved run /path/to/LocalSend-1.19.1.dmg
```

Verified on Linux `x86_64` (Wayland, Intel HD Graphics 510 / Vulkan via `wgpu`):

- Loads **26 Mach-O images** (92,373 rebases, 8,073 binds, 375 initializers) + `dlopen`s `App.framework` and `objective_c.framework`.
- Boots the **Flutter Dart VM**, **Swift** runtime, **Objective-C** runtime, **NIBArchive** (`MainMenu.nib`), and **AppKit** event loop.
- Renders smooth **Light & Dark Mode**, rounded cards, Skia shadow LUTs, glyph atlas uploads, dropdown menus, dialogs, and scrolling — zero blank screen, zero flicker.
- Native **Linux file picker** via `NSOpenPanel` / `NSSavePanel` backed by `kdialog` (with `zenity` fallback).
- Real **LAN discovery** (UDP/TCP `/register`), **PC → Phone** HTTPS mTLS transfers (`212593294.png` in **67 ms**), and **Phone → PC** multi-file transfers (two `.zip` files saved to `~/Downloads` in **18 ms**).

---

## How It Actually Works (The Serious Part)

Unloved is **not** a macOS virtual machine and **not** a complete copy of macOS. There is no Darwin kernel module, no stolen Apple SDK, and no QEMU hiding behind a curtain.

Instead, Unloved is a **modular user-space HLE (High-Level Emulation) compatibility runtime** organized as a 27-crate Cargo workspace:

1. **DMG, Mach-O Parsing & Loading (`dmg`, `macho`, `loader`, `linker`)**
   - Pure-Rust UDIF (`.dmg`) reader (`koly` trailer, XML `blkx` plist, `mish` block runs with `raw`/`zero`/`ignore`/`zlib`) and read-only HFS+/HFSX extractor (extents overflow B-tree, catalog B-tree, symlinks, POSIX exec bits, safe path checks, and XDG extraction cache — zero `7z`, zero `mount`, zero root).
   - Parses 64-bit Mach-O executables, dylibs, Universal/Fat binaries, and `.app` bundles (via `goblin`).
   - Maps segments into the host Linux process, performs dyld rebases/binds/chained fixups, runs `LC_INIT_OFFSETS` / `__mod_init_func`, resolves `LC_REEXPORT_DYLIB`, and handles guest `dlopen` / `dlsym` with tagged handles (so Mach-O pointers never accidentally wander into glibc's `dlsym`).
   - Redirects macOS system library dependencies (`/System/Library/Frameworks/*`, `/usr/lib/*`) to Unloved's own Rust HLE implementations.

2. **Darwin, Mach & System Compatibility (`darwin`, `syscall`, `mach`, `networking`, `security`)**
   - Implements the Darwin/BSD libc, POSIX, threading, `kqueue`/`kevent`, `socketpair`, filesystem, errno mapping, `CommonCrypto`, `Security.framework`, and Mach port/VM primitives applications actually call, backed by native Linux APIs.

3. **Objective-C & Swift ABI (`objc`, `swift`, `corefoundation`, `foundation`)**
   - Real Objective-C runtime with class/metaclass registration, selector interning, x86_64 assembly trampolines for `objc_msgSend` / `objc_msgSendSuper2` / `objc_msgSend_stret`, weak refs, and associated objects.
   - Swift 5/6 runtime ABI support: metadata/value witness tables, ARC (`swift_retain`/`swift_release`), `String`/`Array`/`Dictionary`/`URL` bridging, `_SwiftValue` heap-boxing for non-inline structs, `swift_dynamicCast`, and `swiftcc` x86_64 thunks (indirect `rax` returns and `r13` `self`).
   - CoreFoundation & Foundation subsets (`CFString`, `CFArray`, `CFDictionary`, `CFURL`, `CFRunLoop`, `NSTimer` backed by `CFRunLoopTimer`, `NSBundle`, `NSFileManager`, `NSProcessInfo`, `NSURL`, `NSSearchPathForDirectoriesInDomains`, etc.).
   - SwiftUI, SwiftData & AppIntents foundations (`swiftui`, `swiftdata`, `appintents`): `State`/`Binding`/`Bindable`/`FocusState`/`EnvironmentValues`, `Binding(get:set:)`, SwiftUI metadata & field-offset tables (`metadata.rs`), `LocalizedStringKey`/`Color`/`Font`/resilient `FWC` enum tags (`styles.rs`), `compat_syms.rs` (bringing Maccy 2.8.0 SwiftUI fallback stubs from `188` to **`0`**), `UNLOVED_TRACE_SWIFTUI` fallback tracer (`trace.rs`), `ViewNode` builders & `ab_glyph` renderer, general `__swift5_proto` `SwiftUI.View` discovery & `swiftcc` `View.body` evaluator, `ModelContainer`/`ModelContext` CRUD with JSON persistence, and the complete persistent Wayland/X11 `clipboard_ui.rs` host (`Light`/`Dark` Mode, fuzzy search, pinned separation, relative timestamps, item classification, multi-line Preview pane, Preferences view, 2-step `Clear` confirm, `Up`/`Down`/`Home`/`End`/`PageUp`/`PageDown`/`Enter`/`Tab`/`Ctrl+,`/`Ctrl+P`/`Ctrl+D`/`Ctrl/Cmd+1..9`).
   - Carbon global hotkey registry (`RegisterEventHotKey`, `InstallEventHandler`, etc.) wired into `winit` keyboard events.

4. **Graphics, Text, Metal & Desktop Integration (`coregraphics`, `coretext`, `metal`, `appkit`, `graphics`, `window`)**
   - **Metal (`unloved-metal`)**: CPU-backed object model implementing command buffers, render/blit encoders, MSL uniform/struct layout decoding, Skia shadow LUT evaluation, glyph-atlas buffer-to-texture blits, and `IOSurface` presentation.
   - **CoreText & CoreGraphics**: Font table parsing (`ttf-parser`), glyph rasterization (`ab_glyph`), fallback font lookup, and bitmap contexts.
   - **AppKit & Windowing**: Binary `NIBArchive` loader, `NSApplication`/`NSWindow`/`NSView`/`CALayer`/`NSEvent` hierarchy, `CVDisplayLink` driven by the window's presentation cadence, Flutter's Swift `FlutterRunLoop` host bridge, and native `NSOpenPanel`/`NSSavePanel` dialogs via `kdialog` / `zenity`.
   - **Linux Presentation**: Native Wayland/X11 windows via `winit`, GPU presentation via `wgpu` (with `softbuffer` fallback).

5. **Tooling (`runtime`, `execution`, `configuration`, `diagnostics`, `cli`)**
   - Structured `tracing` diagnostics, Mach-O inspection, dependency reports, and compatibility classification.

### Workspace Layout

```text
crates/
├── dmg/             Pure-Rust UDIF (.dmg) + HFS+/HFSX reader, extractor & cache
├── macho/           Mach-O / Fat binary / .app parser (safe, no code execution)
├── loader/          Segment mapping and executable preparation
├── linker/          Dynamic linking, fixups, guest dlopen/dlsym, HLE binding
├── execution/       Execution orchestration
├── runtime/         Top-level runtime coordinator
├── darwin/          BSD/POSIX/libSystem/dispatch/kevent compatibility
├── syscall/         Syscall interface layer
├── mach/            Mach ports, VM, and task abstractions
├── objc/            Objective-C runtime + x86_64 msgSend asm trampolines
├── swift/           Swift ABI, ARC, metadata, symbolic generic resolver, bridging & swiftcc thunks
├── swiftdata/       SwiftData ModelContainer/ModelContext CRUD & JSON persistence
├── swiftui/         SwiftUI ViewNode builders, ab_glyph renderer, State/Binding/Env & View.body evaluator
├── corefoundation/  CF types, CFRunLoop, CFURL, CFBundle
├── foundation/      NSString/NSArray/NSDictionary/NSURL/NSFileManager/NSProcessInfo
├── coregraphics/    Geometry, color spaces, bitmap contexts
├── coretext/        SFNT/font metrics & fallback lookup
├── appintents/      AppIntents.framework HLE layer
├── metal/           Metal object model, encoders, MSL decoder & rasterizer
├── appkit/          NIBArchive, NSApplication/NSWindow/NSPanel/NSView/NSEvent, HostingViewAdapter, Wayland NSPasteboard, kdialog panels
├── security/        Security.framework & TLS/crypto glue
├── networking/      Network.framework & host interface helpers
├── graphics/        Shared framebuffer & vsync clock
├── window/          winit + wgpu / softbuffer Linux window backend
├── configuration/   Runtime config
├── diagnostics/     Structured logging & reporting
└── cli/             `unloved` command-line tool (jemalloc global allocator)
```

---

## Building & Running

### Prerequisites

- **OS:** Linux (`x86_64`, Wayland or X11)
- **Toolchain:** Rust `>= 1.80` (`cargo`)
- **Runtime (optional but recommended):** `kdialog` (or `zenity`) for native file open/save dialogs, Vulkan/OpenGL drivers for `wgpu` presentation.

### Build

```bash
git clone https://github.com/dwip-the-dev/unloved.git
cd unloved
cargo build --release -p unloved-cli
```

### Usage

```bash
# Run a macOS .app bundle or .dmg image directly
./target/release/unloved run /path/to/LocalSend.app
./target/release/unloved run /path/to/LocalSend-1.19.1.dmg

# Select a specific bundle inside a multi-app .dmg or force re-extraction
./target/release/unloved run /path/to/App.dmg --app LocalSend.app --no-cache

# Inspect a Mach-O binary, Universal binary, .app bundle, or .dmg image
./target/release/unloved inspect /path/to/Application.app
./target/release/unloved inspect /path/to/LocalSend-1.19.1.dmg
./target/release/unloved inspect /path/to/universal_binary --all-slices

# List dynamic library dependencies
./target/release/unloved deps /path/to/Application.app
./target/release/unloved deps /path/to/LocalSend-1.19.1.dmg

# Show host & runtime info
./target/release/unloved system-info

# Version
./target/release/unloved --version
```

### Tests

```bash
cargo test --workspace
```

---

## Project Maps

- `PROJECT_MAP.md`: crate, module, class, and HLE resolver map.
- `FUNCTION_MAP.md`: every Rust function definition by file and line.
- `ARCHITECTURE_GRAPH.svg`: high-level crate/module dependency and call-flow graph.

## v0.5.0 Compatibility Matrix

| Target | Arch | Status | Notes |
| --- | --- | --- | --- |
| **LocalSend.app** (Flutter) | `x86_64` | **Functional (Gold)** | UI, Light/Dark mode, scrolling, discovery, `kdialog` picker, PC ↔ Phone HTTPS transfers verified |
| **LocalSend-1.19.1.dmg** | `x86_64` | **Functional (Gold)** | Runs directly from pure-Rust UDIF+zlib+HFS+ extractor (`v0.2`) |
| **Maccy 2.8.0** (SwiftUI + SwiftData) | `x86_64` | **Functional (Gold)** | 2,579/2,579 symbols resolved, **0** SwiftUI fallback stubs; discovers 66 `SwiftUI.View` types, runs `FloatingPanelRootView.body -> ContentView.body` live; full Light/Dark Mode, fuzzy search, pinned divider, multi-line Preview pane, Preferences view, Wayland/X11 persistence, 2-step Clear, full keyboard navigation & `Ctrl/Cmd+1..9` quick copy (`AttributeGraph` native lowering of remaining 64 views remains on roadmap) |
| **CotEditor 7.2.1** (`CotEditor_7.2.1.dmg`) | `x86_64` | **Functional (Gold)** | Opens directly from pure-Rust APFS/DMG reader (`unloved-dmg`); launches unmodified `Untitled` editor and opens text files (`unloved run CotEditor_7.2.1.dmg file.txt`) with zero warnings; `NSSplitViewController`, `NSFileWrapper`, `ObservationRegistrar`, `Synchronization.Mutex<T>`, `Codable`, `UTType`, line-number gutter, active-line highlight, scrollbar, native `NSTextView` keyboard/mouse/selection/clipboard/scroll/save (`Cmd/Ctrl+A/C/X/V/S`), Undo/Redo (`Cmd/Ctrl+Z`/`Shift+Z`), inline Find bar (`Cmd/Ctrl+F`, match highlighting & `1/N` cycling), Option/Alt word nav/delete, and live `• ` edited window title (`800x600`, wgpu) |
| **Itsycal 0.15.15** (`Itsycal.app`) | `x86_64` | **Functional (Gold)** | 610/610 symbols resolved (`Verdict: Supported`, 0 missing unique, 0 runtime warnings); real Cocoa `NSArgumentDomain` (`-- -AllowOutsideApplicationsFolder YES`), `NSCalendar`/`NSDate`/`NSDateComponents`/`NSDateFormatter`, `NSString stringWithFormat:` varargs, `NSAlert`, `NSAnimationContext`, `NSBezierPath`, `NSColor colorNamed:`, `NSKeyValueBindingCreation` (`bind:`/`unbind:`), `EKEventStore`, `NSView.init`, `NSStatusItem` host strip; clicking opens `ItsycalWindow` rendering live `Jan 2027` + `S..S` + 42-day `MoCalGrid` card with today highlight and real Prev/Today/Next buttons (`900x600`, wgpu) |
| **Stats 3.1.5** (`eu.exelban.Stats`) | `x86_64` | **Partially working (Silver)** | Boots all 10 bundled frameworks + LevelDB with real Linux `sysctl`/`power_supply`/`net`/`hwmon` telemetry, Apple `libc++` SSO `std::string`, `Assets.car` lookup, UTF-16 `.strings` localization, Swift `Notification` + 40-byte `AnyHashable` dispatch, `NSTabView`/`NSTabViewItem`, and interactive `NSSegmentedControl`; renders genuine unmodified `'Stats Setup'` 5-page wizard, `NSStatusBar` host strip, `SettingsWindow` sidebar, `Dashboard`, and live `CPU`/`RAM` settings with `Module`/`Widgets` tab switching (`900x600`, wgpu) |
| **Hello World Mach-O** | `x86_64` | **Functional (Silver)** | Executes and exits cleanly |
| **General macOS apps** | `x86_64` | Experimental | HLE surface grows with each real target app |
| **ARM64 / Apple Silicon slices** | `arm64` | Inspection only | Execution not yet implemented |

---

## Honest Limitations

- **Not a magic wand for every `.app` yet:** Unloved v0.1 proves the architecture with **LocalSend** (a real, complex Flutter + Swift + Metal + AppKit app). Random Photoshop or Xcode binaries will politely complain about missing symbols.
- **No kernel sandbox:** Guest macOS code runs inside the host Linux user-space process. Treat untrusted binaries as untrusted.
- **Minor non-fatal warnings in LocalSend:** A few unused Auto Layout / `NSMenu` selectors, `NSConstantArray` (`containsObject:` / `indexOfObject:`), and 2 optional `_objc_*` symbols in `objective_c.framework` still log warnings at startup/runtime without affecting core functionality.
- **FairPlay / App Store encrypted binaries** (`cryptid != 0`) are detected and rejected.
- **`x86_64` host/guest only** for execution right now (`arm64` inspection works; execution is future work).

---

## Documentation

- [ARCHITECTURE.md](ARCHITECTURE.md) — System design, execution strategy, trust model, and crate boundaries
- [ROADMAP.md](ROADMAP.md) — Development phases and LocalSend milestones
- [COMPATIBILITY.md](COMPATIBILITY.md) — Tested targets, subsystem support, and known gaps
- [CONTRIBUTING.md](CONTRIBUTING.md) — Coding standards and test workflow
- [docs/research/execution-strategy.md](docs/research/execution-strategy.md) — Darwin ABI & execution model analysis

## License

Dual-licensed under either of:

- [MIT License](LICENSE-MIT)
- [Apache License, Version 2.0](LICENSE-APACHE)

at your option. See [LICENSE](LICENSE) and [SECURITY.md](SECURITY.md) for details.

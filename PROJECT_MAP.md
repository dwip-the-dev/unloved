# Unloved Project Map

Generated from read-only exploration of `/home/dwip/Downloads/project/unloved`. This map is the starting point for the structural refactor: large files are identified first, then split into focused modules without changing behavior.

## Workspace

- Root: `/home/dwip/Downloads/project/unloved`
- Workspace version: `0.3.0`
- Edition: `2021`
- Rust MSRV: `1.82`
- Members: 26 crates plus tests/examples

## Crate Inventory

| Crate | Source lines | Largest file | Role |
|---|---:|---|---|
| `appintents` | 106 | `src/lib.rs` | AppIntents HLE and metadata interning |
| `appkit` | 8,140 | `src/lib.rs` (2,936), `src/quartzcore.rs` (2,623), `src/view_renderer.rs` (1,368) | AppKit/Cocoa compatibility, winit event loop, views, colors, panels, pasteboard |
| `cli` | 1,106 | `src/main.rs` (479), `src/printer.rs` (280), `src/bundle.rs` (181) | CLI commands, bundle inspection, printing |
| `configuration` | 147 | `src/lib.rs` | TOML configuration |
| `corefoundation` | 2,513 | `src/lib.rs` (1,797), `src/runloop.rs` (716) | CoreFoundation objects, runloop, bundles, locales, dates |
| `coregraphics` | 1,103 | `src/lib.rs` (749), `src/path_image.rs` (354) | CoreGraphics contexts, paths, images, transforms |
| `coretext` | 1,199 | `src/font_tables.rs` (707), `src/lib.rs` (492) | CoreText, image sources, input sources |
| `darwin` | 6,045 | `src/math.rs` (1,092), `src/lib.rs` (725), `src/dispatch.rs` (904), `src/fs.rs` (820), `src/sync.rs` (697) | Darwin HLE: fs, dispatch, sync, crypto, sysctl, dyld, hotkeys |
| `diagnostics` | 126 | `src/lib.rs` | Compatibility diagnostics |
| `dmg` | 1,597 | `src/hfsplus.rs` (637), `src/udif.rs` (581), `src/lib.rs` (1597 total) | UDIF extraction and HFS+ reader |
| `execution` | 193 | `src/lib.rs` | Guest execution strategy |
| `foundation` | 5,316 | `src/lib.rs` (2,644), `src/classes.rs` (2,508), `src/plist.rs` (164) | Foundation classes, HLE, plist loading |
| `graphics` | 654 | `src/lib.rs` (654) | Framebuffer, RGBA, GPU presenter |
| `linker` | 4,517 | `src/lib.rs` (1,948), `src/stats_hle.rs` (953), `src/compatibility.rs` (451), `src/compat_stubs.rs` (465), `src/libcxx.rs` (406) | Dyld-style linking, exports, compatibility, libc++ helpers, Stats HLE |
| `loader` | 553 | `src/lib.rs` | Mach-O loading and guest arena |
| `mach` | 1,020 | `src/lib.rs` (666), `src/host_stats.rs` (354) | Mach task/host statistics |
| `macho` | 1,294 | `src/parser.rs` (699), `src/lib.rs` (1294 total) | Mach-O parsing |
| `metal` | 8,126 | `src/encoder.rs` (2,045), `src/descriptors.rs` (1,228), `src/raster.rs` (952), `src/surface.rs` (651), `src/lib.rs` (619) | Metal compatibility, rasterization, surfaces, CoreVideo |
| `networking` | 1,705 | `src/lib.rs` | sockets, kqueue, reachability, ifaddrs |
| `objc` | 3,016 | `src/runtime.rs` (1,720), `src/swift_hooks.rs` (621), `src/msg_send.rs` (171), `src/foundation_runloop.rs` (285), `src/abi.rs` (101) | Objective-C runtime, ARC, msgSend trampolines, Swift hooks |
| `runtime` | 110 | `src/lib.rs` | Top-level runtime coordinator |
| `security` | 471 | `src/lib.rs` | Security framework HLE |
| `swift` | 8,712 | `src/abi.rs` (2,195), `src/stdlib_extra.rs` (1,557), `src/network_and_ui.rs` (1,405), `src/overlays.rs` (979), `src/foundation_extra.rs` (893), `src/core_extra.rs` (602) | Swift runtime, ARC, metadata, VWTs, stdlib overlays |
| `swiftdata` | 588 | `src/lib.rs` | SwiftData compatibility |
| `swiftui` | 5,671 | `src/clipboard_ui.rs` (1,247), `src/symbols.rs` (937), `src/lib.rs` (590), `src/builders.rs` (564), `src/styles.rs` (545), `src/dynamic.rs` (514), `src/metadata.rs` (423), `src/engine.rs` (296), `src/render.rs` (265), `src/compat_syms.rs` (259), `src/trace.rs` (31) | SwiftUI compatibility, view discovery, rendering, styles |
| `syscall` | 404 | `src/lib.rs` | Syscall dispatch guard |
| `window` | 755 | `src/lib.rs` | Windowing, input events, display backend detection |

Total Rust source: approximately 65,922 lines across 105 files.

## Largest Files (Refactor Priority)

| Lines | File | Why it is a priority |
|---:|---|---|
| 2,936 | `crates/appkit/src/lib.rs` | NSApplication, NSWindow, NSView, colors, event loop, registration |
| 2,644 | `crates/foundation/src/lib.rs` | Core Foundation-style Foundation HLE and class registration |
| 2,623 | `crates/appkit/src/quartzcore.rs` | QuartzCore plus many extended AppKit classes |
| 2,508 | `crates/foundation/src/classes.rs` | Extended Foundation classes and helpers |
| 2,195 | `crates/swift/src/abi.rs` | Swift ABI, ARC, metadata, casting, ObjC interop |
| 2,045 | `crates/metal/src/encoder.rs` | Metal encoder command generation |
| 1,948 | `crates/linker/src/lib.rs` | Dynamic linking, chained fixups, dyld info, hooks |
| 1,797 | `crates/corefoundation/src/lib.rs` | CoreFoundation object implementation |
| 1,720 | `crates/objc/src/runtime.rs` | Objective-C runtime |
| 1,705 | `crates/networking/src/lib.rs` | Networking HLE |
| 1,557 | `crates/swift/src/stdlib_extra.rs` | Extended Swift runtime helpers |
| 1,405 | `crates/swift/src/network_and_ui.rs` | Swift collection bridging and UI helpers |
| 1,368 | `crates/appkit/src/view_renderer.rs` | Native AppKit control renderer |
| 1,247 | `crates/swiftui/src/clipboard_ui.rs` | Maccy clipboard UI implementation |
| 1,228 | `crates/metal/src/descriptors.rs` | Metal descriptor handling |
| 1,092 | `crates/darwin/src/math.rs` | Math and runtime HLE |
| 979 | `crates/swift/src/overlays.rs` | Swift stdlib overlays |
| 953 | `crates/linker/src/stats_hle.rs` | Stats-specific HLE |
| 952 | `crates/metal/src/raster.rs` | Metal rasterization |
| 937 | `crates/swiftui/src/symbols.rs` | SwiftUI symbol resolution |
| 904 | `crates/darwin/src/dispatch.rs` | Dispatch HLE |

## Key Subsystem Maps

### AppKit

- `lib.rs`: NSApplication, NSWindow, NSView, NSColor, NSBezierPath, NSScreen, event loop, state
- `quartzcore.rs`: CALayer, CATransaction, CATransform3D, extended AppKit classes, NSEvent, constants
- `view_renderer.rs`: ViewProps, stack/grid layout, software control renderer, click dispatch
- `file_panel.rs`: NSOpenPanel/NSSavePanel via kdialog/zenity
- `pasteboard.rs`: Wayland/X11 clipboard bridge
- `nib_loader.rs`: NIBArchive/Info.plist bootstrap
- `flutter_runloop.rs`: Flutter task queue bridge
- `hosting.rs`: hosting view adapter trait

HLE entry point: `resolve_appkit_symbol`, plus `resolve_quartzcore_or_extended_appkit`.

### Swift

- `abi.rs`: VWTs, ARC, metadata, casting, ObjC interop
- `stdlib_extra.rs`: Hasher, String/Collection bridges, Combine/SwiftUI helpers
- `network_and_ui.rs`: Array/Dictionary/Set storage, URL/Data/NW, SwiftUI/Combine stubs
- `overlays.rs`: stdlib/Foundation/Darwin/CoreGraphics overlays and metadata
- `foundation_extra.rs`: CharacterSet, Date, UUID, IndexSet, localization, Notification, AnyHashable
- `core_extra.rs`: ARC unowned/weak, metadata constructors, hashing, String views, Duration
- `symbolic.rs`: symbolic type-name resolver
- `appkit_dispatch.rs`: AppKit special keys, NSSound, Dispatch overlays
- `concurrency.rs`: AsyncStream, TaskLocal, clocks, priority, actors

HLE entry points: `resolve_swift_symbol`, `resolve_overlay_symbol`, `resolve_extra_symbol`, `resolve_network_and_ui_symbol`, `resolve_core_extra_symbol`, `resolve_foundation_extra_symbol`, `resolve_appkit_dispatch_symbol`, `resolve_concurrency_symbol`, `resolve_symbolic_type_name`.

### Foundation

- `lib.rs`: core NSString/NSArray/NSDictionary/NSData/NSNumber/NSURL/NSBundle/NSProcessInfo/NSFileManager/NSAutoreleasePool registration and `resolve_foundation_symbol`
- `classes.rs`: NSDate, NSDateFormatter, NSError, NSUUID, NSNotification, NSNotificationCenter, NSUserDefaults, NSOperationQueue, NSURLSession, NSXPC, NSLock, NSPointerArray, NSMapTable, NSEnumerator, NSNull, NSAttributedString, NSCharacterSet, NSSet stubs, NSJSONSerialization, NSLocale, NSAssertionHandler, NSThread, NSTimer, archiving and misc stubs, dispatch stubs, NSUnitTemperature, LAContext, NSTask, NSFileHandle
- `plist.rs`: minimal XML plist loader

### Linker

- `lib.rs`: core dynamic linker, chained fixups, dyld info, hooks
- `stats_hle.rs`: Stats-specific HLE and Linux telemetry
- `compatibility.rs`: static compatibility analyzer
- `compat_stubs.rs`: constant/function stub tables
- `libcxx.rs`: Apple libc++ ABI helpers
- `exports.rs`: export trie parser
- `lazy_trap.rs`: diagnostic lazy-binding traps

HLE entry point: `SymbolResolver::resolve`, `DynamicLinker::load_and_link`.

### Objective-C and Darwin

- `objc/runtime.rs`: class registration, selectors, IMP resolution, retain/release/autorelease, sections
- `objc/swift_hooks.rs`: Swift/ObjC interop hooks
- `objc/msg_send.rs`: x86_64 assembly trampolines
- `objc/foundation_runloop.rs`: runloop class registration and pumping
- `objc/abi.rs`: ABI structs/constants

Darwin HLE:
- `lib.rs`: libSystem wrappers and `resolve_libsystem_symbol`
- `math.rs`: math and runtime HLE
- `dispatch.rs`: Grand Central Dispatch HLE
- `fs.rs`: filesystem, open flags, fcntl, mmap, stat
- `sync.rs`: locks, pthreads, conditions
- `sys.rs`: sysctl and executable path
- `dyld.rs`: dyld image registration and symbol lookup
- `crypto.rs`, `ctype.rs`, `errno.rs`, `fsevents.rs`, `hotkey.rs`, `tlv.rs`

### CoreFoundation

- `lib.rs`: CFString, CFArray, CFDictionary, CFData, CFNumber, CFBoolean, CFURL, CFBundle, CFDate, CFError, CFSet, CFRunLoop source/timer wrappers, locale
- `runloop.rs`: runloop handles, sources, timers, pump

### CoreGraphics / CoreText / Mach

- CoreGraphics: contexts, colors, paths, images, transforms, display helpers
- CoreText: fonts, font tables, line metrics, font collections, ImageIO helpers, input sources
- Mach: task/host statistics, ports, VM, semaphores, thread info

### SwiftUI

- `lib.rs`: ViewNode, layout, paint, observation
- `builders.rs`: view builder capture
- `dynamic.rs`: state slots and environment
- `engine.rs`: view discovery and body evaluation
- `metadata.rs`: generated metadata accessors
- `styles.rs`: localized keys, fonts, colors
- `render.rs`: text measurement and drawing
- `clipboard_ui.rs`: Maccy clipboard UI implementation
- `symbols.rs`: SwiftUI symbol resolution
- `compat_syms.rs`: compatibility symbol fallbacks
- `trace.rs`: fallback tracer

### Windowing and Graphics

- `window/lib.rs`: display backend detection, winit event loop, input events
- `graphics/lib.rs`, `gpu.rs`, `vsync.rs`: framebuffer, GPU presenter, vsync
- `metal/*`: Metal compatibility, rasterization, surfaces, CoreVideo

### DMG / Loader / Mach-O

- `dmg`: UDIF parsing, HFS+ reading, extraction, caching
- `loader`: guest arena, Mach-O loading, segment mapping
- `macho`: Mach-O parsing, fat binaries, code signatures

### Networking / Security / SwiftData / Configuration / Diagnostics

- `networking`: sockets, kqueue, reachability, ifaddrs, addrinfo
- `security`: keychain, trust, random, constants
- `swiftdata`: model container, context, fetch, persistence
- `configuration`: TOML config
- `diagnostics`: compatibility diagnostics

## HLE Symbol Resolution Chains

- `darwin`: `resolve_libsystem_symbol` (264), `resolve_math_and_runtime_symbol` (235), `resolve_dispatch_symbol` (44), `resolve_fsevents_symbol` (8)
- `objc`: `resolve_objc_symbol` (35), plus `resolve_swift_objc_hook_symbol` (40)
- `foundation`: `resolve_foundation_symbol`
- `corefoundation`: `resolve_corefoundation_symbol`
- `coregraphics`: `resolve_coregraphics_symbol`
- `coretext`: `resolve_coretext_symbol`
- `appkit`: `resolve_appkit_symbol`, `resolve_quartzcore_or_extended_appkit`
- `metal`: `resolve_metal_symbol`
- `swift`: multiple resolvers by subsystem
- `swiftui`: `resolve_swiftui_symbol`, `resolve_swiftui_framework_symbol`, `resolve_view_builder_symbol`, `resolve_dynamic_symbol`, `resolve_metadata_symbol`, `resolve_style_symbol`, `resolve_compat_symbol`
- `linker`: `SymbolResolver::resolve` chains all subsystem resolvers by library type

## Refactor Priority

1. `crates/appkit/src/lib.rs` (2,936 lines)
2. `crates/foundation/src/lib.rs` (2,644 lines)
3. `crates/appkit/src/quartzcore.rs` (2,623 lines)
4. `crates/foundation/src/classes.rs` (2,508 lines)
5. `crates/swift/src/abi.rs` (2,195 lines)
6. `crates/metal/src/encoder.rs` (2,045 lines)
7. `crates/linker/src/lib.rs` (1,948 lines)
8. `crates/corefoundation/src/lib.rs` (1,797 lines)
9. `crates/objc/src/runtime.rs` (1,720 lines)
10. `crates/networking/src/lib.rs` (1,705 lines)

## First Refactor Target

Recommended first split: `crates/appkit/src/lib.rs`, because it already has natural module boundaries already used by the crate:

- `application.rs`: NSApplication, delegate, activation policy, main menu, terminate
- `window.rs`: NSWindow state, frame, content view, first responder
- `view.rs`: NSView frame, bounds, subviews, identifiers, conversion
- `color.rs`: NSColor and color helpers
- `event_loop.rs`: `nsapp_run`, event dispatch, render callback
- `registration.rs`: class registration and `resolve_appkit_symbol`
- `state.rs`: `AppKitState`, `WindowState`, `ViewState`, `ColorState`

`lib.rs` should retain module declarations, shared state access, and public re-exports. Each new module should use `use super::*;` initially to minimize churn, then narrow imports in follow-up passes. No behavior changes should be made during the split.
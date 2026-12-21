# LocalSend Compatibility Plan (Target Benchmark)

LocalSend for macOS is a Flutter desktop application distributed as `LocalSend.app`.

Expected bundle layout (to be verified against an official release during LS-01):
- `Contents/Info.plist`
- `Contents/MacOS/LocalSend`
- `Contents/Frameworks/FlutterMacOS.framework/`
- `Contents/Resources/` (Flutter assets, `App.framework`, etc.)

Current milestone status:
- **LS-01 / LS-02**: Tooling ready (`unloved inspect LocalSend.app`, `unloved deps LocalSend.app`).
- **LS-03 .. LS-12**: Pending Phases 2–8.

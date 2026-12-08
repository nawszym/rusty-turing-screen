# AGENTS.md - Rusty Turing Screen 1.0

Single source of truth for agents working in this repository. `README.md` is the
user-facing description. Keep both current when the architecture changes.

## 1. Product

Windows 11, WinUI 3 (Windows App SDK 2.7.0), C#/XAML in
`native/RustyTuringScreen/`. A Rust workspace in `crates/` owns the business
logic and exposes it through a C ABI. C# has no business logic: it calls
`rts_*`, parses JSON and updates the UI. AMD only: GPU via ADLX, CPU temperature
via LibreHardwareMonitor, everything else via `sysinfo`. Licence
GPL-3.0-or-later. Clean-room - never copy code from
`mathoudebine/turing-smart-screen-python`.

## 2. Repository map

| Path | Role |
|---|---|
| `Cargo.toml` | workspace: rts-core, rts-cli, rts-ffi, version 1.2.0 |
| `crates/rts-core/src/device.rs` | detection by USB identity, never by COM |
| `crates/rts-core/src/protocol.rs` | Rev A commands, transport, dirty regions |
| `crates/rts-core/src/render.rs` | RGB565 framebuffer, primitives, project render, alpha |
| `crates/rts-core/src/project.rs` | project JSON, validation, widget catalogue |
| `crates/rts-core/src/dynamic.rs` | DYNAMIC model: 3 pages, full-canvas design space, rotation |
| `crates/rts-core/src/sensors.rs` | snapshot, history, ADLX, sysinfo, overrides |
| `crates/rts-core/src/presence.rs` | Twitch + Kick poller, live status, avatar cache |
| `crates/rts-core/src/runtime.rs` | single tick loop, COM, brightness, clean exit |
| `crates/rts-core/src/geometry.rs` | gestures, snapping, alignment guides |
| `crates/rts-core/src/fonts.rs`, `images.rs` | asset stores |
| `crates/rts-ffi/src/lib.rs` | C ABI, `rts_*` + `rts_free_string` |
| `native/RustyTuringScreen/` | the only frontend: MainWindow, TrayIcon, bridge |

## 3. Build and test

```powershell
cargo test --workspace
$env:PATH = 'C:\Program Files\dotnet;' + $env:PATH
dotnet build .\native\RustyTuringScreen\RustyTuringScreen.csproj
```

Expected: zero errors and zero warnings on both toolchains. `dotnet build` builds
`rts-ffi` and copies the DLL with `SkipUnchangedFiles=false`.

## 4. Architecture rules

1. Layering: core has no UI dependencies, cli is thin, ffi is the only bridge.
   New feature flow: core -> tests -> FFI -> WinUI.
2. FFI contract: every `rts_*` except `rts_free_string` returns a UTF-8 JSON
   string `{"ok":true,"data":...}` or `{"ok":false,"error":"..."}` allocated by
   Rust; C# frees it in `finally`. P/Invoke uses `CallingConvention.Cdecl` and
   `[MarshalAs(UnmanagedType.LPUTF8Str)]`. Add new exports to both `lib.rs` and
   `RustNative.cs`.
3. Device identity: VID `1A86` + PID `5722` and, when present, serial
   `USB35INCHIPSV2`. Never match a localised friendly name or persist a COM
   number.
4. Protocol: Rev A / `TURING_3_5`, silent panel (no HELLO), 320x480,
   little-endian RGB565, 6-byte commands with inclusive 10-bit endpoints,
   16-byte orientation packet, 2560-byte chunks, about 20 ms quiet time after a
   bitmap. One writer thread plus a mutex-held transaction.
5. Sensors: CPU temperature has exactly one source, LibreHardwareMonitor via
   `rts_sensors_override`; without elevation it is `N/A`. GPU comes from ADLX,
   the rest from `sysinfo`. `net.*_bytes` are totals since boot, `net.*_bps` are
   MB/s derived from one-second ticks. Charts use a fixed 0..100 scale for
   percentages, a 100 floor plus headroom for temperatures, and a padded
   dynamic max for other metrics; the chart sensor picker reuses the friendly
   titles from the Add widget catalogue.
6. Preview: `rts_render_bgra` is the exact framebuffer sent by Deploy. No WinUI
   `TextBlock` lives on the artboard. `rotate_to_native()` is applied only in
   Deploy.
7. Storage: app data in `%APPDATA%\RustyTuring`. `currently_deployed` is the
   only source for the panel. Deploy from the editor never saves the opened
   project. No autosave.
8. Runtime: lock order is always `screen -> state`. Pause uses an atomic ack.
   Exit sends `ToBlack` and `ScreenOff`, with a fast path for Windows shutdown.
9. DYNAMIC: exactly one per project, pages in the project's own `dynamic.json`,
   design space equal to the logical canvas (480x320 / 320x480), 30 s rotation
   owned by the runtime, empty pages skipped. Inner kinds are the editor
   catalogue minus `dynamic`/`placeholder` (`text`, `image`, `linegraph`, every
   `sensor-*`), with the legacy dot-style ids kept as render aliases. Both
   surfaces go through `render::draw_element`, so an inner widget draws exactly
   like the editor. `stretch` scales X/Y separately
   and keeps glyphs, `scale` uses one factor and centres. The DYNAMIC tab
   mirrors the editor 1:1. It draws the main canvas and the inactive pages as
   25% ghosts behind the active page; the eye toggles are session-only and
   ghosts never reach `dynamic.json` or the panel. The ghost stack is cached
   and edits coalesce to one repaint per frame, with list rows and hit targets
   updated in place - keep that path fast. Snapping and the red guides span
   every visible ghost (main canvas and all three pages); hidden layers are
   excluded from the candidates. The inner inspector keeps the editor's
   `CenterPanel` with the same three buttons.
10. STREAMERS: `notifications` and `is-live` draw through `render::draw_element`
    like every other widget; the editor preview is always the static offline
    placeholder. `presence.rs` owns the only network thread and talks to Twitch
    and Kick - the tick loop and the COM writer never wait for either. Any poll
    or credential error forces that platform's statuses offline; one platform's
    failure never touches the other. A page that contains `notifications` never
    rotates; it is shown by the runtime for the widget's `duration_s`, with a
    bounded FIFO queue and one entry per `(platform, login)` pair. Streamers are
    stored in `props.streamers` as `{ "login", "platform" }` objects; bare
    strings are ignored. Logins are validated in `project::validate` (Twitch:
    1-25 ASCII letters/digits/underscore, Kick: the same plus hyphen; 8 per
    notification, 4 per `is-live`). Both Client Secrets are DPAPI-encrypted in
    `settings.json` with separate entropy and passed to Rust only in memory. No
    Twitch or Kick Client ID or Secret is ever compiled in or shipped: each user
    registers their own apps and enters them in App Settings.

## 5. WinUI 3 gotchas

- Do not downgrade Windows App SDK below 2.7.0. `Window` has no `Width`,
  `Height`, `FontFamily` or `Resources` XAML members; resize via `AppWindow`.
- Never use `ApplicationBackgroundThemeBrush`; use `#1C1C20` / `#161619`.
- Guard handlers with `_initialized`; a `SelectionChanged` during
  `InitializeComponent()` raises `0x80004003`.
- A `ContentDialog` must be a direct child of the root `Grid`.
- `PreserveNewest` can leave a stale DLL; keep `SkipUnchangedFiles=false`.
- Flyouts do not inherit `DataContext`; set their labels in code.
- Swap ComboBox `ItemsSource` while `_loadingInspector` is set, or a native
  `SelectionChanged` can fault with `E_POINTER` / `0xc000027b`.

## 6. Documentation

- `README.md` - user guide in the Rusty Watch style.
- `docs/TECHNICAL.md` - module-by-module implementation notes.
- `docs/FORMAT.md` - `project.json` and deployment files.
- `PLAN.md` - goals and confirmed decisions (historical).
- `CHANGELOG.md` / `NOTICE.md` - release history and third-party licences.

## 7. Definition of done

1. `cargo test --workspace` green, 0 warnings.
2. `dotnet build` green, 0 errors / 0 warnings.
3. Device changes verified on the physical COM3 panel.
4. `README.md` and this file are current.

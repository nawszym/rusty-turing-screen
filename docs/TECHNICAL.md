# Technical deep-dive

This document explains how Rusty Turing Screen actually works. For the file
format, see [FORMAT.md](FORMAT.md).

## Layering

`rts-core` has no UI dependencies. It owns device detection, the Rev A protocol,
the framebuffer, project validation, sensors, geometry and the background
runtime. `rts-cli` is a thin shell over the same functions. `rts-ffi` is the only
bridge: every `rts_*` except `rts_free_string` returns a UTF-8 JSON string
allocated by Rust, which C# frees in `finally`.

The WinUI shell contains no business logic. It calls the bridge, parses JSON and
updates controls.

## Device and protocol

`device.rs` scans serial ports and matches `VID_1A86 / PID_5722` plus, when the
driver exposes it, `USB35INCHIPSV2`. Friendly names are localised by Windows and
are never matched; COM numbers are never persisted.

`protocol.rs` encodes classic Rev A (`TURING_3_5`) commands: six-byte packets with
inclusive 10-bit endpoints, a 16-byte orientation packet, and `DisplayBitmap`
rectangles. The screen is silent, so no HELLO is sent. Pixel data is streamed in
`width * 8 = 2560`-byte chunks with a ~20 ms quiet time after a bitmap before the
next command. A `Screen` owns one writer thread; a gate mutex keeps a command and
its pixel stream in a single transaction.

## Renderer

`render.rs` builds a 320x480 little-endian RGB565 framebuffer, draws elements
bottom-to-top by `z`, and exposes the same frame as BGRA for the editor preview.

The editor calls `rts_render_bgra` (or `rts_render_bgra_sensors` when the project
contains placeholders), so the preview, Deploy and the runtime all use identical
metrics and layer order. `OpenProjectFile()` freezes one snapshot for editor
renders via `rts_editor_freeze_snapshot()`: sensor values and chart history stay
static while a widget is held, moved or scaled. Deploy and the runtime keep
reading the live hub. Landscape is a logical 480x320 view; only Deploy calls
`rotate_to_native()` with logical `(u,v) -> native (v, 479-u)`.

Text is measured with `ab_glyph` and drawn by the same framebuffer. Fonts are
cached by file path and modification time so repeated editor renders do not
re-parse the TTF. Images are composited with PNG alpha multiplied by the
widget's own `props.alpha`. Charts take the last 20 samples from a 32-sample FIFO.

## Sensors

`sensor_hub()` starts one background poller. Numeric values feed a per-sensor
history deque.

- `cpu.temp` has exactly one source: LibreHardwareMonitor read by
  `LhmSensorBridge` in C# and pushed to Rust with `rts_sensors_override`. Without
  elevation the collector marks it unavailable and the widget shows `N/A`.
- GPU temperature, hotspot, clock, fan and VRAM come from ADLX.
- `gpu0.usage` is the maximum WDDM `GPU Engine` utilization, which is the value
  Task Manager shows. ADLX's own `GPUUsage` is a different AMD metric and is only
  a fallback.
- CPU usage, RAM, disk, network and uptime come from `sysinfo`. `net.*_bytes` are
  totals since boot; `net.*_bps` are MB/s computed between one-second ticks.

The runtime waits for the first snapshot before rendering, so placeholders never
appear literally.

## Runtime and tray

`runtime.rs` owns one tick loop, the `Screen` handle, brightness state and the
last pushed frame. It skips ticks while paused or without a deployed project,
compares the new frame with the previous one and sends only a dirty rectangle
(full frame as fallback). It never calls `Clear` between ticks, so there is no
flicker.

Pause is a request: `pause_requested` plus `port_release_ack` let the worker drop
the port at a safe point before Deploy reopens it. Lock order is always
`screen -> state`; reversing it deadlocks with the tick loop.

At startup the runtime sends a single `Clear`, holds black briefly, then pushes
the deployed frame. On exit it sends `ToBlack` and `ScreenOff`, with a fast path
for Windows shutdown that skips the full black frame. A saved brightness wakes
the panel from the previous session's `ScreenOff`.

`TrayIcon.cs` is a Win32 `Shell_NotifyIconW` helper with a message-only window,
brightness submenu and open/pause/refresh/quit actions. Closing the WinUI window
hides it; only Quit tears down the runtime.

## Editor gestures

`geometry.rs` receives the dragged element's box, delta, handle, grid and a list
of alignment candidates. Candidates are canvas edges/centres and every visible
widget's left/centre/right and top/centre/bottom. Alignment wins over grid
snapping within a 5 px threshold, and the result includes `guideX`/`guideY`.
C# draws those as red dashed lines during the drag.

Blue outline has eight handles for independent X/Y resize. Red outline has four
corner handles and proportional scaling. The image widget is move-only in blue
mode. Editor renders are coalesced to at most one per frame via a dispatcher
timer.

## Autostart

`AppSettingsStore` writes the Run key by default. A first launch can request
elevation once; the elevated helper creates a Task Scheduler task with highest
privileges and removes the Run key. `AutostartManager.TaskExists()` prevents a
duplicate start. The elevation exists only so LibreHardwareMonitor can read CPU
temperature; the rest of the app runs as a normal user.

## WinUI 3 gotchas

- Windows App SDK must stay at 2.7.0; `Window` has no `Width`, `Height`,
  `FontFamily` or `Resources` XAML members.
- Never use `ApplicationBackgroundThemeBrush`; use `#1C1C20` / `#161619`.
- Guard handlers with `_initialized` to avoid `0x80004003` during
  `InitializeComponent()`.
- A `ContentDialog` must be a direct child of the root `Grid`.
- ComboBox `ItemsSource` is swapped under `_loadingInspector` to avoid a native
  `SelectionChanged` fault (`E_POINTER` / `0xc000027b`).
- Flyouts do not inherit `DataContext`; set their labels in code.
- `SkipUnchangedFiles="false"` in the copy targets prevents a stale `rts_ffi.dll`.

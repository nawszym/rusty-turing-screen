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

## DYNAMIC widget

`dynamic.rs` owns the model: `DynamicConfig` with exactly three `DynamicPage`s,
each a list of `DynamicElement`s. The accepted kinds are derived from
`project::supported_widgets()` minus the nested `dynamic` widget: `text`,
`image`, `linegraph` and every `sensor-*` entry. Older files that stored the
sensor id as the kind (`gpu.usage`, `gpu.temp`, `cpu.usage`, `cpu.temp`,
`ram.used_pct`) are resolved through `LEGACY_INNER_KINDS`, so they keep loading
and rendering without a forced migration. `inner_default_props` and
`inner_default_box` are the single source for new elements and mirror the
editor's defaults, with 16 px white text and left/top alignment on the black
design space. `DynamicConfig::base_size(landscape)` is
the full logical canvas, 480x320 or 320x480, and `apply_orientation()` forces
that on load, so a `dynamic.json` written for an older 300x225 design space is
upgraded in memory without losing element positions.

The file lives next to `project.json`, so every project carries its own pages.
`rts_dynamic_save` writes a temp file and renames it, and Deploy plus Save as
copy `dynamic.json` with the project. A project without the file gets three
empty pages; the file is created as soon as the first inner element exists.

`render.rs::draw_dynamic` maps design coordinates into the widget frame. Both
surfaces share `draw_element`, the same primitive used by `draw_project_elements`
for rect, line, image, text, progress, radial, chart and sensor widgets, so an
inner widget renders exactly like its editor counterpart:

- `stretch` uses `sx = w / base_width`, `sy = h / base_height` for positions and
  the element box, while glyph sizes stay unchanged.
- `scale` uses `s = min(sx, sy)`, centres the design in the frame and scales
  glyphs too.

Both paths keep centred and right-aligned text inside the widget frame, which a
renderer test covers. `font_scale` is 1.0 for the editor and the stretched
DYNAMIC surface, and the uniform factor for a scaled DYNAMIC page. Defaults
differ per surface: black text at 20 px on the main canvas, white text at 16 px
inside DYNAMIC.

The runtime owns the page and the countdown: `set_dynamic_page` (manual change),
`set_dynamic_editing` (tab opened or closed) and the tick loop, which advances
to the next non-empty page every 30 seconds while not editing. A manual change
and leaving the tab both reset `next_change_ms` to `now + 30_000`. All pages
empty means no rotation and nothing drawn. The page and its timer live in Rust,
so the WinUI tab only mirrors `rts_dynamic_state`.

The DYNAMIC tab (`DynamicView`) mirrors `EditorView` one to one: same toolbar,
same Add widget flyout with search and groups, same `Viewbox` artboard, same
hit/outline/guide canvases and the same 320 px sidebar with a list plus
inspector. The artboard is the full logical canvas and the tab renders the page
as if the widget filled it, so inner coordinates are edited at 1:1 scale. The
widget frame on the main canvas only decides where that design appears. The
single-instance rule is enforced in `project.rs` and in the UI: once a DYNAMIC
element exists, the Add widget entry is disabled and the tab always targets
that element; removing it hides the tab and returns to the editor.

The DYNAMIC Add flyout is built from `rts_dynamic_kinds`, grouped by catalogue
category with the editor's localized `Widget*Title`/`Widget*Desc` strings. The
inspector has separate text/sensor, image, chart and common panels. The image
panel reuses the shared image store, the chart panel reuses the editor's numeric
sensor list and colour picker, and every edit still goes through
`rts_dynamic_set_element`. Legacy dot-style kinds map to the catalogue title and
placeholder for display, but the stored `kind` is left untouched.

`render.rs::render_dynamic_edit_preview` composes the editor-only ghost stack:
the main canvas without the DYNAMIC widget, then every inactive page, both at a
fixed 25% opacity, and finally the active page at full opacity. The UI sends the
toggles as `{"main":true,"pages":[true,true,true],"opacity":25}`; they live only
in `MainWindow`, are never written to `dynamic.json` and never reach Deploy.
The renderer caches the ghost stack keyed on the project, assets directory, page
flags, frozen snapshot and the configuration with the active page cleared, so
editing an inner element only redraws that page. `MainWindow` also coalesces
edits through a 16 ms timer instead of repainting on every slider tick or
keystroke, updates the affected list row and the existing outline/hit targets in
place instead of rebuilding them, and pushes the edited configuration to the
runtime when the tab is left instead of on every change.

The inner inspector reuses the editor's centre block unchanged: `Center on
canvas`, `Center H` and `Center V` write `x`/`y` through the same
`rts_dynamic_set_element` patch as the sliders, so the 16 ms coalescing, the list
row and the outline update in place. Dragging an inner element reuses
`geometry.rs::frame_geometry`; `DynamicAlignCandidates` collects the canvas
edges/centres, the visible main-canvas elements (skipping the DYNAMIC widget
itself) and the visible pages, once per pointer press. The design space is shared
by every layer, so ghost coordinates need no transform. The same red dashed
guide canvas then draws the result over the whole artboard, which is why a line
visibly crosses the main canvas and the other pages. Hidden layers are excluded
from the candidate list and never snap.

## Streamers

`presence.rs` owns a single poller thread behind `OnceLock<Inner>`. The thread
sleeps on a `Condvar` until a platform has credentials and at least one target,
so a project without the STREAMERS widgets performs no network work at all. All
network I/O happens on that thread: the tick loop and the COM writer never wait
for Twitch or Kick.

- Two `PlatformConfig` records (Twitch and Kick) hold the per-user app
  credentials, a cached app token and the lowercase target list.
  `configure(platform, id, secret)` stores or clears one platform without
  touching the other; `set_targets` replaces the watched pairs and the avatar
  cache directory; `set_interval_ms` clamps the shared interval to 15-300
  seconds (`30_000` ms by default) and wakes the thread. The HTTP agent installs
  a `native-tls` connector explicitly, because ureq does not fall back to it
  automatically and every HTTPS request would otherwise fail with "no TLS
  backend is configured".
- Both providers implement the same `Provider` trait. The poller exchanges a
  Client Credentials grant for an app token, caches it until shortly before
  expiry, then fetches presence. Twitch calls `/helix/users` for the display
  name and avatar and `/helix/streams` for the live flag. Kick calls
  `/public/v1/channels?slug=...` for `stream.is_live` and
  `broadcaster_user_id`, then `/public/v1/users?id=...` for `name` and
  `profile_picture`; the second call is what keeps offline Kick avatars visible.
  Missing channels and failed requests are reported as offline, never as an
  error on the panel.
- A 401 clears the cached token and retries once with a fresh one. Any other
  poll or credential error forces that platform's cached statuses offline
  (`mark_offline`), so a network outage can only dim the widgets, not leave a
  stale green ring, and one platform's failure never affects the other.
- Avatars are decoded once and shared as `Arc<RgbaImage>` through
  `PresenceSnapshot`; the renderer never blocks on a download. Files live in
  `%APPDATA%\RustyTuring\Streamers` as `twitch_<login>.png` and
  `kick_<login>.png`, with a bounded download size and a generated placeholder
  when a file is missing. The workspace `image` features enable `png`, `jpeg`,
  `webp` and `gif`, because Twitch serves PNG/JPEG while Kick serves WebP.
  A failed download or decode never changes the live flag: it is reported as
  `avatar_error` on that platform's status object and the widget keeps the
  silhouette.
- `refresh_now` wakes the poller immediately; `check_now(platform)` performs one
  synchronous check for the App Settings test button; `status_json` reports
  `interval_ms` plus a `twitch` and a `kick` object with `configured`, the
  target count, the last error and a non-fatal `avatar_error`.

The renderer has two streamer branches in `draw_element`:
`draw_notifications` (one circular avatar plus the templated message, laid out
beside or below) and `draw_is_live` (up to four avatars in a row, column or
2 x 2 grid, chosen from the frame ratio). Both look streamers up by
`(platform, login)` through `PresenceSnapshot`, so the same nickname on Twitch
and Kick is two different streamers. `disc_coverage` and `ring_coverage`
antialias the circles; offline uses a dimmed placeholder with a red ring, live
uses the cached avatar with a green ring. Both widgets draw through the same
`draw_element` used by the main canvas and the DYNAMIC pages, so the editor and
the panel share one implementation. The editor preview calls the renderer with
no snapshot, which is why it always shows the static offline state.

`runtime.rs` collects the watched pairs from the main canvas and `dynamic.json`
(`sync_streamer_targets`), maps an OFFLINE -> ONLINE event to the first
notification page that watches that platform and login, and pushes it onto a
bounded FIFO queue with duplicate pairs coalesced. A page that contains
`NOTIFICATIONS` is excluded from the 30-second rotation (`is_rotation_page`);
while an alert is active the runtime shows that page until the widget duration
expires, then returns to the previous page. A manual page change or entering the
DYNAMIC tab cancels the alert and clears the queue. The state is exposed through
`dynamic_state` as `alert`, `notificationActive` and `notificationQueue`, with
each entry carrying its platform.

The two Client Secrets enter Rust as plain strings from `AppSettingsStore`,
which keeps only the DPAPI-protected copies on disk and decrypts them in memory
when the app starts. Twitch uses the `RustyTuring.Twitch.v1` entropy, Kick uses
`RustyTuring.Kick.v1`, so neither secret can be swapped for the other. No Client
ID or Secret is compiled into the binary, bundled with the installer or written
to a project: each user registers their own free applications and the app talks
to each platform only with those per-user credentials. The editor's
`StreamerEditor` UserControl is shared by the main and DYNAMIC inspectors; it
edits a row list (`+` to add, a Kick checkbox per row, `x` to remove) and
patches `props.streamers` as `{ "login", "platform" }` objects, so the settings
travel with the project and the tray can render them without the window.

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
C# draws those as red dashed lines during the drag. The DYNAMIC tab calls the
same function, with candidates gathered once from the visible ghosts.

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

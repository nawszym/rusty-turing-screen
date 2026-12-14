# Changelog

## 1.3.0 - 2026-12-14

Performance, memory, USB throughput, and Windows 11 / WinUI 3 UI overhaul.

### Performance & low-RAM engine

- **Sensors & tray runtime**: replaced `sysinfo::refresh_all()` (which scanned the full OS process table every second) with targeted CPU and memory refreshes, reused `Disks`, `Networks` and `WMIConnection` across ticks, and tuned `LhmSensorBridge` to CPU-only with proper `Computer.Close()` cleanup and zero idle polling when unelevated.
- **Renderer**: added bounded decoded/resized image caches (`path + mtime`), fast opaque paths and fixed-point integer alpha blending in `Framebuffer`, bit-shift `to_bgra()`, single-pass `resolve_text()`, and a runtime-only `render_project_rgb565_parsed()` path that skips allocating the 614 KB BGRA preview buffer on ticks.
- **USB protocol & dirty regions**: `Screen::send_region` now streams a region as a single writer transaction with a stack chunk buffer; `runtime.rs` caches the parsed `Project`, splits updates into multi-rect dirty regions via a 16×16 tile grid, seeds `last_frame` after Deploy to avoid duplicate full-frame transfers, and backs off port scans when unplugged.
- **HTTP & release build**: `presence.rs` reuses one `ureq::Agent` (TLS session and connection pooling); added `[profile.release]` with thin LTO, single codegen unit, and symbol stripping.

### Windows 11 / WinUI 3 UI & editors

- **Home & Assets**: rebuilt the Projects gallery and Assets (Fonts & Images) with uniform responsive Fluent 2 cards, live rendered project thumbnails, low-RAM `DecodePixelWidth = 240` image thumbnails, count badges, orientation/status pills, and horizontal Home action cards.
- **Editor & DYNAMIC**: added single-click select-and-drag, live 60 FPS drag preview in DYNAMIC, live drag coordinates HUD (`X, Y · W×H`), canvas background color picker (`BG`), Undo/Redo (`Ctrl+Z`/`Ctrl+Y` + toolbar buttons), Duplicate (`Ctrl+D`), consistent `Delete`/`Escape` and arrow nudging (`±1 px` / `Shift+±10 px`), smart layer titles/icons, and an unsaved-changes confirmation dialog.
- **App Settings & shell**: upgraded checkboxes to native `ToggleSwitch`, added an `LHM · Admin` badge, wrapped Twitch/Kick settings in collapsible `Expander` cards with live header status dots, added a live hardware status pill and unsaved dot to the bottom bar, hid the unused back button, and auto-dismissed success `InfoBar` banners.
- **STREAMERS**: `NOTIFICATIONS` now renders the exact streamer that triggered the active alert in multi-streamer widgets; `StreamerEditor` refreshes labels on EN/PL language switch and reloads newly added fonts without restarting.

## 1.2.0 - 2026-12-08

The second feature release adds the STREAMERS widget category with Twitch and
Kick live detection. Live status is polled by the tray runtime with the official
APIs; the editor stays fully offline.

### STREAMERS widgets

- New **STREAMERS** category in the Add widget flyout with two entries:
  **NOTIFICATIONS** and **IS LIVE?**.
- **NOTIFICATIONS** turns any DYNAMIC page into an alert page. A page that
  contains the widget is excluded from the 30-second rotation and appears only
  when one of its streamers goes live, for a per-widget duration of 5 to 600
  seconds (default 30).
- The alert shows a circular avatar with the message beside or below it. The
  template supports `{nickname}`, and font, size, colour and opacity match the
  text widget.
- **IS LIVE?** draws one to four circular avatars in a row, a column or a 2 x 2
  grid chosen from the frame ratio. A red ring means offline, a green ring means
  live, and offline avatars are dimmed. Resizing the frame scales the avatars.
- The editor preview is a static offline placeholder; real statuses appear on
  the panel after Deploy.
- Several simultaneous live events queue in order, one entry per streamer, and
  the runtime returns to the previous page when an alert ends. A manual page
  change or opening the DYNAMIC tab cancels the alert and clears the queue.
- Widget settings are stored in `project.json` / `dynamic.json` `props`, so the
  tray renders them without the editor window.

### Streamer rows

- Each streamer is stored as `{ "login", "platform" }` in `props.streamers`. The
  inspector adds rows with **+**, switches a row to Kick with a checkbox and
  removes it with **x**. One widget can mix Twitch and Kick streamers, and the
  same nickname on both platforms is two separate entries.
- The comma-separated login field is gone. Projects that still store bare
  strings render as an empty list until their streamers are re-added.

### Twitch

- **App Settings > Twitch streamers** takes the Helix Client ID and Client
  Secret once.
- The poller runs on its own thread with a cached app token, resolves only the
  streamers used by the deployed project, and downloads avatars into
  `%APPDATA%\RustyTuring\Streamers` only when needed.

### Kick

- **App Settings > Kick streamers** takes the Kick Client ID and Client Secret
  once. Kick live presence uses the official Kick API: an app token from
  `id.kick.com/oauth/token`, channel status from
  `api.kick.com/public/v1/channels` and the profile picture from
  `api.kick.com/public/v1/users`. Offline Kick channels keep their avatar.
- Both Client Secrets are DPAPI-encrypted with separate entropy, and one shared
  poll interval (15-300 seconds, default 30) covers both platforms.
- Avatars decode PNG, JPEG, WebP and GIF. Kick serves WebP profile pictures, so
  the decoder set is required for Kick avatars to appear; a broken picture is
  reported as `avatar_error` and never hides the live status.
- A missing credential, expired token, rate limit or invalid login never blocks
  rendering or COM: statuses fall back to offline and the placeholder avatar is
  drawn. A failure on one platform never marks the other offline.
- The FFI exports are now `rts_streamers_configure`, `rts_streamers_set_interval`,
  `rts_streamers_refresh`, `rts_streamers_check` and `rts_streamers_status`; the
  old `rts_twitch_*` names are removed.

## 1.1.0 - 2026-12-05

The first feature release since 1.0.0. It adds the DYNAMIC widget: one rotating
three-page layout that sits on the main canvas and is edited on its own
full-canvas tab. Every page uses the editor widget catalogue, so it can hold
text, images, charts and any sensor.

### DYNAMIC widget

- One DYNAMIC widget per project with three editable pages and 30-second
  rotation on the panel. Empty pages are skipped, a manual page change restarts
  the countdown and the tab pauses rotation while it is open.
- Inner elements use the editor widget catalogue: text, image, line chart and
  every sensor widget, edited on a full-canvas artboard (480x320 / 320x480) that
  mirrors the editor 1:1, including toolbar, Add widget flyout, gestures, layers
  and inspector.
- The Add widget flyout is grouped like the editor and searchable. It offers
  every catalogue entry except the nested DYNAMIC and the placeholder widget.
- The inspector has the editor's text/sensor, image and chart panels plus a
  shared position/size block. Image edits file, scaling and opacity; chart edits
  sensor, axis and line colours, widths, axes and Y range.
- The inner inspector ends with the editor's Center on canvas, Center H and
  Center V buttons, so an element can be centred without dragging.
- `stretch` fills the widget frame with independent X and Y factors and keeps
  glyph sizes; `scale` keeps the aspect ratio, centres the design and scales
  glyphs. Both keep centred and right-aligned text inside the frame.
- The tab draws the main canvas and the other pages as 25% ghosts behind the
  active page. A Layers-style Preview layers list has an eye toggle per row.
  Ghosts are session-only: they are never saved and never reach the panel.
- Alignment guides span every visible ghost, so an inner element snaps to the
  edges and centres of the main canvas and the other pages. A layer whose eye
  is off is excluded and never attracts the element.
- Pages live in the project's own `dynamic.json`, copied by Deploy and Save as,
  so projects stay self-contained. A project without the file starts with three
  empty pages.
- The renderer caches the ghost stack and the tab coalesces edits to one repaint
  per frame, with list rows and hit targets updated in place, so sliders, colour
  picking and typing stay responsive.

### Renderer

- The main canvas and DYNAMIC share one `draw_element` primitive for every
  widget kind, so an inner widget renders exactly like its editor counterpart.
- Defaults come from the same catalogue on both surfaces. DYNAMIC starts new
  text and sensors at 16 px white, left/top aligned, on the black design space.

### Compatibility

- `dynamic.json` normalises `base_width`/`base_height` to 480x320 or 320x480 on
  load, so pages written for the earlier 300x225 design space keep their
  positions.
- Earlier DYNAMIC builds stored the sensor id as the kind (`gpu.usage`,
  `gpu.temp`, `cpu.usage`, `cpu.temp`, `ram.used_pct`). Those pages keep loading
  and rendering through aliases; the legacy `kind` stays in the file and editing
  the element updates its `props` only.

## 1.0.0 - initial release

First release. Repository history starts at this commit.

### Editor

- 1:1 canvas for portrait (320x480) and landscape (480x320), ordered layers and
  a right-side layers panel.
- Text widget with an editable content field, `{time:hh:mm:ss}` and
  `{date:yyyy-MM-dd}` formats, font, size, colour with alpha, alignment and
  position controls.
- Image widget with file selection, `stretch` and `keep proportions` modes, PNG
  transparency, per-widget opacity, and editable pixel W/H fields and sliders.
- Sensor chart with 20-point history, automatic Y range, axis and line colours
  and widths, axis toggles and pixel W/H controls.
- Blue outline resizes X and Y independently; red outline scales proportionally.
  Widget-to-widget snapping draws red dashed guides at the matched edge/centre.
- Preview grid, and Save / Save as for project JSON. Deploy writes a snapshot
  without overwriting the opened project.

### Assets and sensors

- Font and image stores under `%APPDATA%\RustyTuring` with refresh buttons and
  file watchers.
- CPU temperature comes only from LibreHardwareMonitor (elevation required,
  otherwise `N/A`); GPU from ADLX; CPU/RAM/disk/network from `sysinfo`.
- The chart can bind to any numeric sensor.

### Runtime and tray

- Background runtime reads `currently_deployed/project.json`, pushes dirty
  rectangles and skips identical frames.
- Tray menu: open home/editor, pause/resume, refresh, active project, brightness
  100/75/50/25/10/Off and quit with screen-off cleanup.
- Windows autostart enabled by default; a one-time UAC consent installs the
  elevated Task Scheduler task, later starts stay silent.

### Tooling

- `rts-cli detect | sensors | test-pattern | validate | preview | deploy`.
- Rust tests and .NET build pass with no errors or warnings.
- `dotnet publish -c Release` produces a self-contained ~235 MB folder with the
  .NET 8 and Windows App SDK runtimes included; no VC++ Redistributable needed.
- GPU usage now uses the busiest WDDM engine, matching Task Manager instead of
  AMD's separate ADLX metric.
- Editor renders are coalesced to one per frame and fonts are cached between
  renders, removing lag while adding, moving and scaling widgets.
- `text size` is directly editable; centring controls are available for images
  and charts; documentation follows the Rusty Watch layout.

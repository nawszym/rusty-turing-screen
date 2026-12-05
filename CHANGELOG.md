# Changelog

## Unreleased

### DYNAMIC widget

- One DYNAMIC widget per project with three editable pages and 30-second
  rotation on the panel. Empty pages are skipped, a manual page change restarts
  the countdown and the tab pauses rotation while it is open.
- Inner elements use the editor widget catalogue: text, image, line chart and
  every sensor widget, edited on a full-canvas artboard (480x320 / 320x480) that
  mirrors the editor 1:1, including toolbar, Add widget flyout, gestures, layers
  and inspector.
- The DYNAMIC inspector has the editor's text, image and chart panels plus a
  shared position/size/centre block. Image edits file, scaling and opacity;
  chart edits sensor, axis and line colours, widths, axes and Y range.
- Pages written by older releases keep loading: `gpu.usage`, `gpu.temp`,
  `cpu.usage`, `cpu.temp` and `ram.used_pct` are resolved as aliases for the
  matching catalogue sensor without rewriting `dynamic.json`.
- The renderer uses one `draw_element` primitive for the main canvas and DYNAMIC,
  so an inner widget renders exactly like its editor counterpart.
- `stretch` fills the widget frame with independent X and Y factors and keeps
  glyph sizes; `scale` keeps the aspect ratio, centres the design and scales
  glyphs. Both keep centred and right-aligned text inside the frame.
- Pages live in the project's own `dynamic.json`, copied by Deploy and Save as,
  so projects stay self-contained.
- The tab draws the main canvas and the other pages as 25% ghosts behind the
  active page. A Layers-style Preview layers list has an eye toggle per row.
  Ghosts are session-only: they are never saved and never reach the panel.
- Alignment guides span every visible ghost, so an inner element snaps to the
  edges and centres of the main canvas and the other pages. A layer whose eye
  is off is excluded and never attracts the element.
- The inner inspector ends with the editor's Center on canvas, Center H and
  Center V buttons, so an element can be centred without dragging.
- The renderer caches the ghost stack and the tab coalesces edits to one repaint
  per frame, so sliders, colour picking and typing stay responsive. Development
  builds optimise the renderer for the same reason.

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

# Project and deployment format

## Project file

Projects are self-contained folders under `%APPDATA%\RustyTuring\Projects\<name>\`.
The editor works in memory and writes the file only on **Save** / **Save as...**.

```json
{
  "schema_version": 1,
  "name": "Example theme",
  "author": "Rusty Turing Screen",
  "background": "#000000",
  "orientation": "landscape",
  "brightness": 80,
  "elements": []
}
```

`orientation` is `portrait` (logical 320x480) or `landscape` (logical 480x320).
Landscape is rotated to the native 320x480 layout only when deploying. Elements
are stored bottom-to-top by `z`.

## Elements

Every element has `id`, `type`, `x`, `y`, `w`, `h`, `z`, `visible`, `locked` and
`props`. The renderer clips elements that lie outside the canvas.

| Type | Important props |
|---|---|
| `text` | `text`, `font`, `size`, `color`, `alpha`, `align`, `valign`, `fit`, `auto_scale`, `sensor` |
| `image` | `path`, `fit` (`stretch` or `contain`), `alpha` |
| `linegraph` | `bind`, `values`, `min`, `max`, `showXAxis`, `showYAxis`, `axisWidth`, `lineWidth`, `axisColor`, `axisAlpha`, `lineColor`, `lineAlpha` |
| `rect`, `line`, `progress`, `radial` | geometry, colours, value bindings |

Text placeholders are resolved from the live snapshot:

- `{sensor.id}` - formatted sensor value.
- `{time:hh:mm:ss}`, `{date:yyyy-MM-dd}` - chrono format; `hh`/`mm`/`ss`/`yyyy`/`MM`/`dd` map to chrono directives, and explicit `%H:%M` also works.
- Numeric bindings use `props.bind` on progress/radial/chart elements.

## DYNAMIC widget

At most one element with `type: "dynamic"` is allowed per project. It stores
its geometry like any other element and points to a sibling file:

```json
{
  "id": "dynamic1",
  "type": "dynamic",
  "x": 40, "y": 60, "w": 160, "h": 120,
  "z": 5, "visible": true,
  "props": { "file": "dynamic.json" }
}
```

The geometry is only the window on the main canvas. `dynamic.json` is owned by
the project folder, so every project has its own pages, and it holds
`base_width`, `base_height`, `mode` (`stretch` or `scale`) and exactly three
`pages`. Each page has a name and a list of inner elements. `kind` is `text`,
`image`, `linegraph` or any `sensor-*` entry from the widget catalogue; the
nested `dynamic` widget is not allowed. An inner element uses the same `x`, `y`,
`w`, `h` and `props` as the editor, and the defaults come from the same
catalogue. Sensor elements also store `props.sensor` and a `{sensor}` placeholder
in `props.text`.

Old files that stored the sensor id as the kind (`gpu.usage`, `gpu.temp`,
`cpu.usage`, `cpu.temp`, `ram.used_pct`) keep loading through an alias table and
render exactly like the matching `sensor-*` entry. The legacy `kind` stays in the
file; editing the element updates its `props` only.

The design space is the full logical canvas, so the DYNAMIC tab is a 1:1 copy
of the main editor:

| Orientation | `base_width` x `base_height` |
|---|---|
| landscape, reverse_landscape | 480 x 320 |
| portrait | 320 x 480 |

`base_width`/`base_height` are normalised to those values on load, so a file
written for an older release keeps working. Inner `x`, `y`, `w` and `h` are
stored in that space, independent of the widget size on the main canvas.

`mode` decides how the design fills the widget frame:

- `stretch` scales `x` and `y` independently (`sx = w / base_width`,
  `sy = h / base_height`) and keeps glyph and element-box sizes. It fills the
  frame exactly, at the cost of non-uniform shapes.
- `scale` uses one factor `s = min(sx, sy)`, keeps the design aspect ratio and
  centres the result inside the frame, glyphs included.

An empty page (`"elements": []`) is skipped in playback and draws nothing on
the panel. The runtime rotates only through non-empty pages every 30 seconds;
a manual page change resets that countdown. Opening the DYNAMIC tab pauses the
rotation and leaving it resets the countdown, so editing never changes the
page underneath the pointer. A project whose pages are all empty renders
nothing and does not rotate. Missing or unreadable `dynamic.json` is treated as
three empty pages with a warning; the file is created once the first inner
element exists.

## Assets

Fonts and images live in the shared stores `%APPDATA%\RustyTuring\Fonts` and
`Images`. Projects reference them by file name (`props.font`, `props.path`), so
no absolute path is stored. The default font is `NotoSans-Regular.ttf` from
`Assets/Fonts`; it is seeded on first launch.

## Deployment

**Deploy** copies the project files into
`%APPDATA%\RustyTuring\currently_deployed` and writes `manifest.json`:

```json
{
  "schemaVersion": 1,
  "source": "editor",
  "projectName": "Example theme",
  "projectFolder": "Example",
  "projectFile": "C:\\...\\project.json",
  "deployedAt": "2026-11-29T03:00:00+01:00",
  "orientation": "landscape"
}
```

`source` is `editor` for an ad-hoc deployment and `gallery` for a theme deployed
from Home. The runtime reads `currently_deployed/project.json` on every tick; it
never renders the in-memory editor state. This is why unsaved edits never reach
the panel and why the tray can keep running while the editor is open.

When the project contains a DYNAMIC widget, its `dynamic.json` is copied next
to `project.json` in the same folder. **Save as** does the same, so a copied
project folder stays self-contained.

The tray shows the deployed theme name from the manifest, or `*temp^` for an
ad-hoc deployment.

## Runtime state

Brightness choice, update interval, last project and autostart flags are stored
in `%APPDATA%\RustyTuring\settings.json`. The recent projects list is in
`recent.json`, localisation catalogs in `Localization/*.json`.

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

The tray shows the deployed theme name from the manifest, or `*temp^` for an
ad-hoc deployment.

## Runtime state

Brightness choice, update interval, last project and autostart flags are stored
in `%APPDATA%\RustyTuring\settings.json`. The recent projects list is in
`recent.json`, localisation catalogs in `Localization/*.json`.

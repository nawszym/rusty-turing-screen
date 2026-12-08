<div align="center">

<img src="logo/wizualizacja-256.png" alt="Rusty Turing Screen logo" width="150" />

# Rusty Turing Screen

**A native layout editor and tray runtime for the 3.5" Turing Smart Screen · 320 × 480 portrait · Rev A**

Design projects on Windows 11 in a true **1:1 canvas**, arrange layers, attach fonts and images, bind live AMD sensors, and deploy the exact RGB565 frame to the panel - with the same frame continuing to update from `currently_deployed` in the background.

[![Rust](https://img.shields.io/badge/Rust-workspace-DEA584?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![C#](https://img.shields.io/badge/C%23-WinUI%203-9B4F96?logo=csharp&logoColor=white)](https://dotnet.microsoft.com/)
[![Windows App SDK](https://img.shields.io/badge/Windows%20App%20SDK-2.7.0-0F6CBD?logo=windows&logoColor=white)](https://learn.microsoft.com/windows/apps/)
[![Windows](https://img.shields.io/badge/Windows-11-0078D6?logo=windows&logoColor=white)](https://www.microsoft.com/windows)
[![License](https://img.shields.io/badge/license-GPL--3.0--or--later-4B8BBE)](LICENSE)

**[Technical deep-dive](docs/TECHNICAL.md)** · **[Project format](docs/FORMAT.md)** · **[Plan](PLAN.md)** · **[For AI agents](AGENTS.md)**

![Rusty Turing Screen editor with sensor charts](screenshots/editor.png)

![Rusty Turing Screen HOME screen](screenshots/home.png)

</div>

---

## What Rusty Turing Screen is

Rusty Turing Screen targets exactly one device: the official **3.5" Turing Smart Screen** - a 320 × 480 portrait display, USB `VID_1A86 / PID_5722`, serial `USB35INCHIPSV2`. The panel is detected by hardware identity, never by COM number or a localised friendly name.

The application is a **native WinUI 3** program. The Windows UI is the only frontend; there is no Python, Tauri or web layer. All layout, rendering, sensor and protocol logic lives in a Rust workspace and reaches C# through a small C ABI bridge. This is an independent clean-room implementation; no code from `mathoudebine/turing-smart-screen-python` was copied.

The panel is silent: it does not answer HELLO probes. The app speaks Rev A / `TURING_3_5` directly, streams bitmap data in 2560-byte chunks and pushes only dirty rectangles.

## Highlights

| | |
|---|---|
| **1:1 preview** | 320 × 480 portrait / 480 × 320 landscape canvas. The editor bitmap comes from the same renderer Deploy uses, with a frozen sensor snapshot so dragging never refreshes values or charts. |
| **Layers** | Reorder, hide and remove layers. Hidden layers stay in `project.json` but disappear from the preview. |
| **Frames & snapping** | Blue outline resizes X and Y independently; red outline scales proportionally. Snap to canvas and other widgets' edges and centres with red dashed guides. |
| **Widgets** | Text with editable content and `{sensor.id}` / `{time:hh:mm:ss}` placeholders; image with PNG alpha and opacity; a universal sensor chart with configurable source. |
| **DYNAMIC pages** | One rotating widget with three pages, each using the full widget catalogue. Edit it on a full-canvas artboard that mirrors the editor, with 25% ghost previews, cross-layer guides and the same inspector. |
| **STREAMERS** | Twitch and Kick live badges and full-page "went live" notifications driven by the official APIs, with cached circular avatars and timed notification pages. |
| **Sensors** | AMD only: GPU via ADLX, CPU temperature via LibreHardwareMonitor, CPU/RAM/disk/network via `sysinfo`, GPU usage via WDDM to match Task Manager. |
| **Assets** | Shared font and image stores in `%APPDATA%\RustyTuring`, with refresh buttons and file watchers. |
| **Tray runtime** | Keeps the panel updated from `currently_deployed` on a 1/2/5 s tick, skips identical frames, handles brightness and exits cleanly with `ToBlack` + `ScreenOff`. |
| **Autostart** | Enabled by default. One UAC consent installs an elevated Task Scheduler task; later logons start silently in the tray. |

## Widget catalog

Widgets are added from **+ Add widget** on the preview bar.

- **Text** — a single line with font, size, colour + alpha, alignment, position and centring. Type `{cpu.temp}` or `{time:hh:mm:ss}` to bind live data.
- **Image** — a picture from the shared `Images` store. `Keep proportions` letterboxes it; `Stretch` fills the frame. PNG alpha and per-widget opacity are honoured, with pixel W/H fields and centring.
- **Chart** — a line chart of the last 20 readings from any numeric sensor. Percentage sensors use a fixed 0..100 Y scale; temperatures have a 100 floor; other metrics use a padded dynamic max. Axis and line colours, widths, W/H and centring are editable.
- **Time / Date / CPU / GPU / Memory / Disk / Network / System** — text widgets pre-bound to a live sensor. The chart sensor picker uses the same friendly titles.
- **DYNAMIC** - one rotating widget with three editable pages. Each page uses the same widget catalogue as the editor: text, image, line chart and every sensor widget. Only one DYNAMIC widget is allowed per project; it opens its own tab that mirrors the editor 1:1 at the full 480 × 320 or 320 × 480 canvas, and it stores its pages in a `dynamic.json` next to the project.
- **NOTIFICATIONS** - a full-page Twitch alert. Any DYNAMIC page that contains it stops rotating and appears only when one of its logins goes live. File it on one of the three pages, choose `Text beside avatar` or `Text below avatar`, and edit the message, font, size, colour and duration.
- **IS LIVE?** - one to four Twitch logins as circular avatars, with a red ring while offline and a green ring while live. The frame ratio picks a row, a column or a 2 x 2 grid; resizing the box scales the avatars.

## DYNAMIC pages

The **DYNAMIC** tab appears in the sidebar as soon as a DYNAMIC widget exists and disappears with it. It is the same editor: the same toolbar, the same searchable Add widget flyout, the same artboard, gestures, layers list and inspector.

- Three pages. Empty pages are skipped on the panel and draw nothing.
- The panel rotates through the non-empty pages every 30 seconds. Pressing a page number switches immediately and restarts the countdown; opening the tab pauses the rotation and closing it restarts the countdown.
- The design space is the whole canvas, so what you place is what you see. The widget frame on the main editor decides where the finished design appears:
  - **Stretch** fills the frame, scaling X and Y independently and keeping glyph sizes.
  - **Scale** keeps the design aspect ratio, centres it and scales everything, glyphs included.
- Text alignment works in both axes: left, centre, right and top, middle, bottom.
- Every inner widget has the same inspector as in the editor. Text edits content, font, size, colour and alignment; sensors edit font, size, colour and alignment; image edits file, scaling and opacity; chart edits sensor, axis and line colours, widths, axes and Y range. Position, size and centring are shared.
- Old pages that stored the sensor id as the widget kind (`gpu.temp`, `cpu.usage`, and so on) keep loading and rendering without rewriting the file.
- Pages are per project: each project folder keeps its own `dynamic.json`, which Deploy and Save as copy along with `project.json`.
- The tab shows the layout in context: the main canvas and the other pages are drawn behind the active page at 25% opacity. A Layers-style **Preview layers** list has an eye toggle for Main canvas, Page 1, Page 2 and Page 3. Ghosts are editor-only, they are never saved to `dynamic.json` and never reach the panel, and the toggles reset when the app restarts.
- Alignment guides work across layers. While an inner element is dragged, red dashed lines snap it to the canvas and to the edges and centres of every visible ghost - the main canvas and the other pages. A layer whose eye is off is hidden and never attracts the element.
- The inspector ends with the same **Center on canvas**, **Center H** and **Center V** buttons as the editor, so an inner element can be centred without dragging.
- Edits are coalesced to one repaint per frame and the ghost stack is cached in Rust, so sliders, colour picking and typing stay responsive.

## STREAMERS

The **STREAMERS** category adds two widgets that watch Twitch and Kick side by side. Both use the official APIs with application credentials, so there is no per-user sign-in and no browser window.

The program ships **no** credentials for either platform. Every user registers their own free application and the app only ever talks to the platform with those per-user credentials.

### Twitch

1. Open the Twitch developer console (the **Create your own Twitch app** link in the settings card) and register an application. Any name and any OAuth redirect URL such as `http://localhost` are fine.
2. Paste its **Client ID** and **Client Secret** into **App Settings > Twitch streamers**.
3. Press **Save and test**. The status line reports how many logins are being watched.

### Kick

1. Open `kick.com/settings/developer` (the **Create your own Kick app** link in the settings card). Two-factor authentication is required. Any redirect URL such as `http://localhost` is fine.
2. Paste its **Client ID** and **Client Secret** into **App Settings > Kick streamers**.
3. Press **Save and test**.

Both secrets are encrypted with Windows DPAPI for the current user and never leave the PC. One poll interval, 15 to 300 seconds and 30 by default, is shared by both platforms. Statuses are requested only for the names that a deployed project actually uses.

### Streamer rows

Each STREAMERS widget stores a list of streamers. Add one with **+**, type the channel name, and tick **Kick** to watch that name on Kick instead of Twitch. The same widget can mix both platforms, so a Twitch login and a Kick login with the same nickname are two separate entries. **x** removes a row. Older projects that stored plain comma-separated logins keep working as an empty list; re-add the streamers once.

### NOTIFICATIONS

A notification is a normal DYNAMIC page containing a NOTIFICATIONS widget.

- A page with a NOTIFICATIONS widget is excluded from the 30-second rotation. It is shown only when one of that widget's streamers starts a stream.
- The alert stays for the widget's own duration (5 to 600 seconds, default 30), then the panel returns to the previous page and the rotation continues.
- Layouts are `Text beside avatar` and `Text below avatar`. The avatar is circular and comes from the platform; offline it is the dimmed placeholder.
- The message uses `{nickname}` for the platform display name, for example `{nickname} went live`. Font, size, colour and opacity match the text widget.
- Several streamers can be listed per widget (up to 8). A trigger shows the first notification page that watches that platform and login.
- When several streamers go live at once, the alerts queue up and play one after the other. The queue is bounded and duplicate streamers are coalesced.
- Changing the page by hand, or opening the DYNAMIC tab, cancels the active alert and clears the queue.

### IS LIVE?

A passive indicator with no notification behaviour:

- One to four streamers. Layout is `Automatic`, `Row`, `Column` or `2 x 2 grid`; automatic picks by the frame ratio.
- The red ring means offline, the green ring means live. Offline avatars are dimmed.
- Resizing the frame scales the avatars and the ring thickness; the circles stay round.

### Behaviour and offline safety

- The editor preview is always a static offline placeholder: no network call is made while editing.
- The tray runtime polls both platforms in its own thread. The render and COM threads never wait for the network.
- Avatars are cached in `%APPDATA%\RustyTuring\Streamers` as `twitch_<login>.png` and `kick_<login>.png`. Kick profile pictures are fetched even for offline channels. PNG, JPEG, WebP and GIF pictures decode; Kick serves WebP.
- A missing credential, an expired token, a rate limit or a bad login never breaks the panel: statuses fall back to offline and the placeholder avatar is drawn. A failure on one platform never marks the other offline.
- Requests are app-scoped: each streamer is resolved once per interval, and the interval respects both platforms' rate limits.


## Asset libraries

Application data lives in `%APPDATA%\RustyTuring`, so it survives updates and moving the executable.

| Library | Contents |
|---|---|
| `Fonts` | TTF fonts. Noto Sans is bundled and seeded as the default. Drop in a TTF or use **Add font**; the catalog refreshes automatically. |
| `Images` | PNG/JPEG graphics for the Image widget. Refreshed on demand or by the file watcher. |
| `Localization` | EN/PL UI catalogs. Drop in another `<code>.json` and use Reload languages - no rebuild needed. |
| `Projects` | Self-contained project folders with `project.json`. |
| `currently_deployed` | The snapshot and manifest that are the only source for the panel. |

Selecting an asset in the inspector references it by file name. Deploy copies the project files into `currently_deployed`; the opened project is never overwritten by Deploy.

## Getting started

### Requirements

- Windows 11 (Windows 10 19041+ also works)
- Rust (stable) and .NET 8 SDK to build
- Windows App SDK 2.7.0 (restored by NuGet)
- The published 1.2 release is self-contained: it includes the .NET 8 and Windows App SDK runtimes, and `rts_ffi.dll` links the C runtime statically - no separate VC++ Redistributable needed

### Build and run

PowerShell needs `dotnet` on `PATH` in this shell:

```powershell
cargo test --workspace

$env:PATH = 'C:\Program Files\dotnet;' + $env:PATH
dotnet build .\native\RustyTuringScreen\RustyTuringScreen.csproj
.\native\RustyTuringScreen\bin\Debug\net8.0-windows10.0.26100.0\win-x64\RustyTuringScreen.exe
```

`dotnet build` first runs `cargo build -p rts-ffi` and copies `rts_ffi.dll` into the output directory; `SkipUnchangedFiles="false"` prevents a stale DLL from surviving. Both toolchains should report **0 errors / 0 warnings**.

```powershell
dotnet publish .\native\RustyTuringScreen\RustyTuringScreen.csproj -c Release -o publish
```

The published folder is about 235 MB and can be copied to another Windows machine as a folder, not a single-file executable. The app starts in the tray by default; `--window` opens the full UI.

### Command line

```powershell
cargo run -p rts-cli -- detect
cargo run -p rts-cli -- test-pattern
cargo run -p rts-cli -- sensors
cargo run -p rts-cli -- validate .\examples\demo\project.json
cargo run -p rts-cli -- preview .\examples\demo\project.json .\native\RustyTuringScreen\Assets .\preview.png
cargo run -p rts-cli -- deploy .\examples\demo\project.json .\native\RustyTuringScreen\Assets
```

## The edit → deploy → tray workflow

1. **Create** a project on the Home page (portrait or landscape). It is stored under the projects root from App Settings, by default `%APPDATA%\RustyTuring\Projects`.
2. **Add widgets** from the flyout and tune them in the inspector. Edits stay in memory; there is no autosave.
3. **Save** writes `project.json`. **Deploy** writes a snapshot to `currently_deployed` without saving the opened project.
4. **Tray runtime** reads that snapshot every tick, resolves live sensors, rotates landscape to native 320 × 480 and pushes only what changed. Opening the editor does not pause it.
5. **Quit** from the tray clears the panel to black, turns the backlight off and releases the COM port.

Windows session shutdown and `ProcessExit` use the same screen-off path, with a fast variant that skips the full black frame.

## Verification

1. `cargo test --workspace` - 88 core + 3 FFI tests, no warnings.
2. `dotnet build .\native\RustyTuringScreen\RustyTuringScreen.csproj` - 0 errors, 0 warnings.
3. `cargo run -p rts-cli -- sensors` - compare `cpu.usage` and `ram.used_pct` with Task Manager, and `gpu0.usage` with the busiest WDDM GPU engine.
4. Use `test-pattern` on the physical COM3 panel before changing protocol code.
5. Check affected screens in both English and Polish.

## Repository layout

```text
crates/
  rts-core/src/       device, protocol, renderer, project, sensors, runtime, geometry, assets, presence
  rts-cli/src/        detect | test-pattern | sensors | validate | preview | deploy
  rts-ffi/src/        the C ABI bridge (rts_* + rts_free_string)
native/RustyTuringScreen/
  MainWindow.xaml(.cs), RustNative.cs, TrayIcon.cs, LhmSensorBridge.cs, AutostartManager.cs,
  StreamerEditor.xaml(.cs), AppPaths.cs, AppSettingsStore.cs, Localization/, Assets/
docs/
  TECHNICAL.md        how the code actually works
  FORMAT.md           project.json and deployment format
logo/                 vector masters and generated icons
screenshots/          Home and editor captures used in this README
PLAN.md               goals and confirmed decisions
AGENTS.md             rules for AI agents
CHANGELOG.md          release history
NOTICE.md             third-party licences
LICENSE               GPL-3.0-or-later
```

`rts-core` has no UI dependency. C# contains no business logic: it calls `rts_*`, parses JSON and updates the UI. Each FFI call returns `{"ok":true,"data":…}` or `{"ok":false,"error":"…"}`, and the caller releases the string with `rts_free_string`.

## Documentation

- [Technical deep-dive](docs/TECHNICAL.md) - module-by-module explanation of the pipeline.
- [Project format](docs/FORMAT.md) - `project.json`, widgets and deployment files.
- [Plan](PLAN.md) - goals, scope and confirmed decisions.
- [AI agent rules](AGENTS.md) - architecture, commands and hard-won workarounds.

## License

**GPL-3.0-or-later** - full text in [LICENSE](LICENSE).

Bundled Noto Sans is licensed under [SIL OFL 1.1](native/RustyTuringScreen/Assets/Fonts/OFL-NotoSans.txt). LibreHardwareMonitorLib 0.9.6 is MPL-2.0; see [NOTICE.md](NOTICE.md).

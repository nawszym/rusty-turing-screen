# Plan

Goals and confirmed decisions. Historical - new work should be recorded in
`CHANGELOG.md`.

## Scope

One device: the official 3.5" Turing Smart Screen, 320x480 portrait, Rev A /
`TURING_3_5`. One frontend: WinUI 3 on Windows 11. Business logic in Rust;
C# only drives the UI. AMD sensors only.

## Confirmed decisions

| Decision | Choice |
|---|---|
| Frontend | WinUI 3 only. Older prototypes removed. |
| Bridge | C ABI, JSON strings, `rts_free_string`, Cdecl + LPUTF8Str. |
| Detection | USB identity (VID/PID, optional serial), never COM number or friendly name. |
| Protocol | Rev A, silent panel, little-endian RGB565, 2560-byte chunks, one writer thread. |
| Orientation | Native 320x480; landscape is a logical 480x320 view rotated only on Deploy. |
| Preview | Rendered in Rust from the same JSON as Deploy; no WinUI text on the artboard. |
| Storage | `%APPDATA%\RustyTuring`; `currently_deployed` is the panel's source of truth. |
| Autosave | None. Save writes the project; Deploy writes a snapshot. |
| CPU temperature | LibreHardwareMonitor only; `N/A` without elevation. No WMI/sysinfo fallback. |
| GPU usage | WDDM busiest engine to match Task Manager; ADLX for other GPU metrics. |
| Delivery | Self-contained `win-x64` publish folder, GitHub release asset. |

## Done for 1.0

- Workspace, C ABI bridge, WinUI shell, tray runtime, clean exit path.
- Text, image and sensor-chart widgets; layers, grid, widget snapping with guides.
- Asset stores with refresh buttons and file watchers.
- EN/PL localisation, autostart with one-time elevation, brightness control.
- Rust tests and .NET build with zero errors and warnings.
- Self-contained 1.0 release published on GitHub.

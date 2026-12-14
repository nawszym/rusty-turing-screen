//! C ABI for the native WinUI 3 shell.
//!
//! Every `rts_*` function returns a UTF-8 JSON string allocated by Rust:
//! `{"ok":true,"data":…}` or `{"ok":false,"error":"…"}`.
//! The caller must release it with `rts_free_string`.

use std::ffi::{CStr, CString};
use std::fs;
use std::os::raw::c_char;
use std::path::Path;
use std::sync::{OnceLock, RwLock};

use anyhow::Result;
use serde_json::{json, Value};

/// Snapshot used by editor previews only. Frozen when a project is opened so
/// holding a widget never re-reads live sensors or chart history.
static EDITOR_SNAPSHOT: OnceLock<RwLock<Option<rts_core::sensors::SensorSnapshot>>> = OnceLock::new();

fn parse_dynamic(json: &str) -> Result<rts_core::dynamic::DynamicConfig> {
    let mut config: rts_core::dynamic::DynamicConfig = serde_json::from_str(json)?;
    config.normalize();
    Ok(config)
}

/// Parses the editor layer toggles for the DYNAMIC tab:
/// `{"main":true,"pages":[true,false,true],"opacity":25}`.
fn parse_edit_layers(json: &str) -> Result<rts_core::render::DynamicEditLayers> {
    let value: Value = serde_json::from_str(json).unwrap_or(Value::Null);
    let mut pages = [true; 3];
    if let Some(items) = value.get("pages").and_then(Value::as_array) {
        for (index, item) in items.iter().take(3).enumerate() {
            pages[index] = item.as_bool().unwrap_or(true);
        }
    }
    let opacity = value.get("opacity").and_then(Value::as_f64).unwrap_or(25.0);
    Ok(rts_core::render::DynamicEditLayers {
        main_canvas: value.get("main").and_then(Value::as_bool).unwrap_or(true),
        pages,
        ghost_opacity: (opacity / 100.0).clamp(0.0, 1.0) as f32,
    })
}

unsafe fn read_input(ptr: *const c_char) -> String {
    if ptr.is_null() {
        String::new()
    } else {
        CStr::from_ptr(ptr).to_string_lossy().into_owned()
    }
}

/// Wraps a result in the standard JSON envelope.
fn respond(result: Result<Value>) -> *mut c_char {
    let payload = match result {
        Ok(data) => json!({ "ok": true, "data": data }),
        Err(error) => json!({ "ok": false, "error": error.to_string() }),
    };
    CString::new(payload.to_string())
        .expect("JSON cannot contain a raw NUL byte")
        .into_raw()
}

/// Releases a string returned by any other `rts_*` function.
#[no_mangle]
pub extern "C" fn rts_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe { drop(CString::from_raw(ptr)) };
    }
}

#[no_mangle]
pub extern "C" fn rts_version() -> *mut c_char {
    respond(Ok(json!({
        "name": "Rusty Turing Screen",
        "version": env!("CARGO_PKG_VERSION"),
        "device": "turing-smart-screen-3.5",
        "fingerprint": rts_core::device_fingerprint()
    })))
}

/// Smoke-test entry point: proves the WinUI -> Rust bridge works end to end.
#[no_mangle]
pub extern "C" fn rts_ping() -> *mut c_char {
    respond(Ok(json!("pong")))
}

/// Locates the screen by USB identity. `data` is `null` when it is unplugged.
#[no_mangle]
pub extern "C" fn rts_detect() -> *mut c_char {
    let result = (|| -> Result<Value> {
        let device = rts_core::detect().map_err(anyhow::Error::msg)?;
        Ok(json!({ "found": device.is_some(), "device": device }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_create_project(path: *const c_char, name: *const c_char) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let path = unsafe { read_input(path) };
        let name = unsafe { read_input(name) };
        let file = Path::new(&path);
        rts_core::project::Project::new(&name)
            .save(file)
            .map_err(anyhow::Error::msg)?;
        Ok(json!({ "file": file.to_string_lossy() }))
    })();
    respond(result)
}

/// Creates a new project folder under the app-data Projects directory.
#[no_mangle]
pub extern "C" fn rts_create_project_in(
    destination: *const c_char,
    name: *const c_char,
    author: *const c_char,
    orientation: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let destination = unsafe { read_input(destination) };
        let name = unsafe { read_input(name) };
        let author = unsafe { read_input(author) };
        let orientation = unsafe { read_input(orientation) };
        let (folder, project) = rts_core::project::create_project_in(
            Path::new(&destination), &name, &author, &orientation,
        ).map_err(anyhow::Error::msg)?;
        Ok(json!({
            "file": folder.join("project.json").to_string_lossy(),
            "folder": folder.to_string_lossy(),
            "name": project.name,
            "orientation": project.orientation,
        }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_projects_list(root: *const c_char) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let root = unsafe { read_input(root) };
        Ok(json!(rts_core::project::list_projects(Path::new(&root))
            .map_err(anyhow::Error::msg)?))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_recent_list(store: *const c_char) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let store = unsafe { read_input(store) };
        Ok(json!(rts_core::recent::load(Path::new(&store)).map_err(anyhow::Error::msg)?))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_recent_add(
    store: *const c_char,
    project_file: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let store = unsafe { read_input(store) };
        let project_file = unsafe { read_input(project_file) };
        let file = Path::new(&project_file);
        let project = rts_core::project::Project::load(file).map_err(anyhow::Error::msg)?;
        Ok(json!(rts_core::recent::record(
            Path::new(&store), file, &project.name,
        ).map_err(anyhow::Error::msg)?))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_recent_remove(
    store: *const c_char,
    project_file: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let store = unsafe { read_input(store) };
        let project_file = unsafe { read_input(project_file) };
        Ok(json!(rts_core::recent::remove(
            Path::new(&store), Path::new(&project_file),
        ).map_err(anyhow::Error::msg)?))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_recent_clear(store: *const c_char) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let store = unsafe { read_input(store) };
        Ok(json!(rts_core::recent::clear(Path::new(&store)).map_err(anyhow::Error::msg)?))
    })();
    respond(result)
}

/// Loads a project and records it in the recent list in one call.
#[no_mangle]
pub extern "C" fn rts_open_project(
    store: *const c_char,
    project_file: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let store = unsafe { read_input(store) };
        let project_file = unsafe { read_input(project_file) };
        let file = Path::new(&project_file);
        let project = rts_core::project::Project::load(file).map_err(anyhow::Error::msg)?;
        let items = rts_core::recent::record(Path::new(&store), file, &project.name)
            .unwrap_or_else(|_| rts_core::recent::load(Path::new(&store)).unwrap_or_default());
        Ok(json!({
            "project": serde_json::to_value(project)?,
            "recent": items
        }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_load_project(path: *const c_char) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let path = unsafe { read_input(path) };
        let text = fs::read_to_string(&path)?;
        Ok(serde_json::from_str(&text)?)
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_save_project(path: *const c_char, json_data: *const c_char) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let path = unsafe { read_input(path) };
        let json_data = unsafe { read_input(json_data) };
        let project: rts_core::project::Project = serde_json::from_str(&json_data)?;
        project.save(Path::new(&path)).map_err(anyhow::Error::msg)?;
        Ok(json!({ "ok": true }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_validate_project(path: *const c_char) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let path = unsafe { read_input(path) };
        let project = rts_core::project::Project::load(Path::new(&path))
            .map_err(anyhow::Error::msg)?;
        Ok(json!(rts_core::project::validate(&project)))
    })();
    respond(result)
}

/// Renders a project into a PNG file for the WinUI preview image.
#[no_mangle]
pub extern "C" fn rts_render_preview(
    json_data: *const c_char,
    assets_dir: *const c_char,
    output_png: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let json_data = unsafe { read_input(json_data) };
        let assets_dir = unsafe { read_input(assets_dir) };
        let output = unsafe { read_input(output_png) };
        let project: rts_core::project::Project = serde_json::from_str(&json_data)?;
        let (width, height) = rts_core::project::canvas_size(&project.orientation);
        rts_core::render::render_project_png(&json_data, &assets_dir, Path::new(&output))
            .map_err(anyhow::Error::msg)?;
        Ok(json!({
            "file": output,
            "width": width,
            "height": height
        }))
    })();
    respond(result)
}

fn project_from_json(text: &str) -> Result<rts_core::project::Project> {
    Ok(serde_json::from_str(text)?)
}

fn project_json(project: &rts_core::project::Project) -> Result<String> {
    Ok(serde_json::to_string(project)?)
}

#[no_mangle]
pub extern "C" fn rts_ensure_defaults(
    app_data_root: *const c_char,
    bundled_dir: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let root = unsafe { read_input(app_data_root) };
        let bundled = unsafe { read_input(bundled_dir) };
        rts_core::fonts::ensure_default(Path::new(&root), Path::new(&bundled))
            .map_err(anyhow::Error::msg)?;
        Ok(json!({ "ok": true }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_fonts_list(app_data_root: *const c_char) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let root = unsafe { read_input(app_data_root) };
        Ok(json!(rts_core::fonts::list(Path::new(&root)).map_err(anyhow::Error::msg)?))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_fonts_add(
    app_data_root: *const c_char,
    source: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let root = unsafe { read_input(app_data_root) };
        let source = unsafe { read_input(source) };
        Ok(json!(rts_core::fonts::add(Path::new(&root), Path::new(&source))
            .map_err(anyhow::Error::msg)?))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_fonts_remove(
    app_data_root: *const c_char,
    file: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let root = unsafe { read_input(app_data_root) };
        let file = unsafe { read_input(file) };
        rts_core::fonts::remove(Path::new(&root), &file).map_err(anyhow::Error::msg)?;
        Ok(json!({ "ok": true }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_images_list(app_data_root: *const c_char) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let root = unsafe { read_input(app_data_root) };
        Ok(json!(rts_core::images::list(Path::new(&root)).map_err(anyhow::Error::msg)?))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_images_add(
    app_data_root: *const c_char,
    source: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let root = unsafe { read_input(app_data_root) };
        let source = unsafe { read_input(source) };
        Ok(json!(rts_core::images::add(Path::new(&root), Path::new(&source))
            .map_err(anyhow::Error::msg)?))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_images_remove(
    app_data_root: *const c_char,
    file: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let root = unsafe { read_input(app_data_root) };
        let file = unsafe { read_input(file) };
        rts_core::images::remove(Path::new(&root), &file).map_err(anyhow::Error::msg)?;
        Ok(json!({ "ok": true }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_text_frame_size(
    json_data: *const c_char,
    assets_dir: *const c_char,
    id: *const c_char,
    font_size: f32,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let json_data = unsafe { read_input(json_data) };
        let assets_dir = unsafe { read_input(assets_dir) };
        let id = unsafe { read_input(id) };
        let (width, height) = rts_core::render::text_frame_size(
            &json_data, &assets_dir, &id, font_size,
        ).map_err(anyhow::Error::msg)?;
        Ok(json!({ "w": width, "h": height }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_map_point(
    orientation: *const c_char,
    x: u32,
    y: u32,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let orientation = unsafe { read_input(orientation) };
        let (native_x, native_y) = rts_core::project::editor_to_native(&orientation, x, y);
        Ok(json!({ "x": native_x, "y": native_y }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_supported_widgets() -> *mut c_char {
    respond(Ok(json!(rts_core::project::supported_widgets())))
}

/// Widget kinds accepted inside a DYNAMIC page. Derived from the main Add
/// catalogue, excluding the nested `dynamic` widget.
#[no_mangle]
pub extern "C" fn rts_dynamic_kinds() -> *mut c_char {
    respond(Ok(json!(rts_core::dynamic::inner_kinds())))
}

#[no_mangle]
pub extern "C" fn rts_add_element(json_data: *const c_char, kind: *const c_char) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let mut project = project_from_json(&unsafe { read_input(json_data) })?;
        let id = rts_core::project::add_element(&mut project, &unsafe { read_input(kind) })
            .map_err(anyhow::Error::msg)?;
        Ok(json!({ "project": project_json(&project)?, "id": id }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_set_element(
    json_data: *const c_char,
    id: *const c_char,
    patch_json: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let mut project = project_from_json(&unsafe { read_input(json_data) })?;
        let patch: Value = serde_json::from_str(&unsafe { read_input(patch_json) })?;
        rts_core::project::set_element(&mut project, &unsafe { read_input(id) }, &patch)
            .map_err(anyhow::Error::msg)?;
        Ok(json!({ "project": project_json(&project)? }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_remove_element(json_data: *const c_char, id: *const c_char) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let mut project = project_from_json(&unsafe { read_input(json_data) })?;
        rts_core::project::remove_element(&mut project, &unsafe { read_input(id) })
            .map_err(anyhow::Error::msg)?;
        Ok(json!({ "project": project_json(&project)? }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_set_visibility(
    json_data: *const c_char,
    id: *const c_char,
    visible: bool,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let mut project = project_from_json(&unsafe { read_input(json_data) })?;
        rts_core::project::set_element_visibility(
            &mut project, &unsafe { read_input(id) }, visible,
        ).map_err(anyhow::Error::msg)?;
        Ok(json!({ "project": project_json(&project)? }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_move_layer(
    json_data: *const c_char,
    id: *const c_char,
    delta: i32,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let mut project = project_from_json(&unsafe { read_input(json_data) })?;
        rts_core::project::move_layer(&mut project, &unsafe { read_input(id) }, delta)
            .map_err(anyhow::Error::msg)?;
        Ok(json!({ "project": project_json(&project)? }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_frame_geometry(input_json: *const c_char) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let input: rts_core::geometry::GeometryInput =
            serde_json::from_str(&unsafe { read_input(input_json) })?;
        Ok(json!(rts_core::geometry::frame_geometry(&input)))
    })();
    respond(result)
}

fn device_command<F>(action: F) -> Result<Value>
where
    F: FnOnce(&rts_core::protocol::Screen) -> std::result::Result<(), String>,
{
    use rts_core::protocol::Screen;

    let device = rts_core::detect().map_err(anyhow::Error::msg)?
        .ok_or_else(|| anyhow::anyhow!("screen not found on any COM port"))?;
    let screen = Screen::open(&device.port).map_err(anyhow::Error::msg)?;
    action(&screen).map_err(anyhow::Error::msg)?;
    Ok(json!({ "port": device.port }))
}

#[no_mangle]
pub extern "C" fn rts_brightness(percent: u8) -> *mut c_char {
    respond(device_command(|screen| screen.set_brightness(percent)))
}

#[no_mangle]
pub extern "C" fn rts_clear() -> *mut c_char {
    respond(device_command(|screen| screen.clear()))
}

#[no_mangle]
pub extern "C" fn rts_screen(on: bool) -> *mut c_char {
    respond(device_command(|screen| {
        if on { screen.screen_on() } else { screen.screen_off() }
    }))
}

/// Orientation indices match the editor combo: portrait, landscape,
/// reverse portrait, reverse landscape.
#[no_mangle]
pub extern "C" fn rts_orientation(value: u8) -> *mut c_char {
    use rts_core::protocol::Orientation;

    respond(device_command(|screen| {
        let orientation = match value {
            0 => Orientation::Portrait,
            1 => Orientation::Landscape,
            2 => Orientation::ReversePortrait,
            _ => Orientation::ReverseLandscape,
        };
        screen.set_orientation(orientation)
    }))
}

/// One shared sensor poller for the lifetime of the process.
fn sensor_hub() -> &'static rts_core::sensors::SensorHub {
    rts_core::runtime::sensor_hub()
}

/// One shared background runtime for the lifetime of the process.
fn runtime() -> &'static rts_core::runtime::RtsRuntime {
    static RUNTIME: OnceLock<rts_core::runtime::RtsRuntime> = OnceLock::new();
    RUNTIME.get_or_init(rts_core::runtime::RtsRuntime::start)
}

#[no_mangle]
pub extern "C" fn rts_sensors() -> *mut c_char {
    let result = (|| -> Result<Value> {
        Ok(json!(sensor_hub().snapshot()))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_runtime_start() -> *mut c_char {
    runtime();
    respond(Ok(json!({ "started": true })))
}

#[no_mangle]
pub extern "C" fn rts_runtime_set_project(
    json_data: *const c_char,
    assets_dir: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        runtime().set_project(unsafe { read_input(json_data) }, unsafe { read_input(assets_dir) });
        Ok(json!({ "ok": true }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_runtime_set_project_file(
    path: *const c_char,
    assets_dir: *const c_char,
) -> *mut c_char {
    runtime().set_project_file(unsafe { read_input(path) }, unsafe { read_input(assets_dir) });
    respond(Ok(json!({ "ok": true })))
}

#[no_mangle]
pub extern "C" fn rts_runtime_clear_project() -> *mut c_char {
    runtime().clear_project();
    respond(Ok(json!({ "ok": true })))
}

#[no_mangle]
pub extern "C" fn rts_runtime_set_mode(mode: *const c_char) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let value = unsafe { read_input(mode) };
        let parsed = rts_core::runtime::RuntimeMode::parse(&value)
            .ok_or_else(|| anyhow::anyhow!("unknown runtime mode '{value}'"))?;
        runtime().set_mode(parsed);
        Ok(json!({ "mode": value }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_runtime_set_interval(ms: u32) -> *mut c_char {
    runtime().set_interval_ms(ms as u64);
    respond(Ok(json!({ "interval_ms": ms })))
}

#[no_mangle]
pub extern "C" fn rts_runtime_set_editing(active: bool) -> *mut c_char {
    runtime().set_editing(active);
    respond(Ok(json!({ "editing": active })))
}

#[no_mangle]
pub extern "C" fn rts_runtime_refresh_now() -> *mut c_char {
    runtime().refresh_now();
    respond(Ok(json!({ "ok": true })))
}

#[no_mangle]
pub extern "C" fn rts_runtime_stop() -> *mut c_char {
    runtime().stop();
    respond(Ok(json!({ "ok": true })))
}

#[no_mangle]
pub extern "C" fn rts_runtime_release_port() -> *mut c_char {
    runtime().release_port_blocking();
    respond(Ok(json!({ "ok": true })))
}

#[no_mangle]
pub extern "C" fn rts_runtime_set_brightness(choice: i32) -> *mut c_char {
    runtime().set_brightness(choice);
    respond(Ok(json!({ "choice": choice })))
}

#[no_mangle]
pub extern "C" fn rts_runtime_shutdown(off_backlight: bool, fast: bool) -> *mut c_char {
    runtime().shutdown(off_backlight, fast);
    respond(Ok(json!({ "ok": true })))
}

#[no_mangle]
pub extern "C" fn rts_runtime_status() -> *mut c_char {
    respond(Ok(json!(runtime().status())))
}

/// Replaces sensor values supplied externally (LibreHardwareMonitor in C#).
/// `input` is a JSON array of `SensorValue` objects; `[]` clears the override.
#[no_mangle]
pub extern "C" fn rts_sensors_override(input: *const c_char) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let raw = unsafe { read_input(input) };
        let values: Vec<rts_core::sensors::SensorValue> = serde_json::from_str(&raw)?;
        let count = values.len();
        rts_core::runtime::sensor_hub().set_overrides(values);
        Ok(json!({ "applied": count }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_dynamic_load(path: *const c_char) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let path = unsafe { read_input(path) };
        let config = rts_core::dynamic::DynamicConfig::load_or_default(Path::new(&path));
        Ok(serde_json::to_value(config)?)
    })();
    respond(result)
}

/// Normalizes `dynamic.json` content and forces the full-canvas design space for
/// the requested orientation (landscape 480x320, portrait 320x480).
#[no_mangle]
pub extern "C" fn rts_dynamic_prepare(
    json_data: *const c_char,
    landscape: bool,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let json_data = unsafe { read_input(json_data) };
        let mut config = parse_dynamic(&json_data)?;
        config.apply_orientation(landscape);
        Ok(serde_json::to_value(config)?)
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_dynamic_save(
    path: *const c_char,
    json_data: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let path = unsafe { read_input(path) };
        let json_data = unsafe { read_input(json_data) };
        let mut config: rts_core::dynamic::DynamicConfig = serde_json::from_str(&json_data)?;
        config.normalize();
        config.save(Path::new(&path)).map_err(anyhow::Error::msg)?;
        Ok(json!({ "ok": true }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_dynamic_add_element(
    json_data: *const c_char,
    kind: *const c_char,
    page: i32,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let json_data = unsafe { read_input(json_data) };
        let kind = unsafe { read_input(kind) };
        if !rts_core::dynamic::is_inner_kind(&kind) {
            anyhow::bail!("unsupported dynamic element '{kind}'");
        }
        let mut config: rts_core::dynamic::DynamicConfig = serde_json::from_str(&json_data)?;
        config.normalize();
        let millis = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let count = config.pages.iter().map(|page| page.elements.len()).sum::<usize>();
        let id = format!("dyn:{millis}:{count}");
        let (w, h) = rts_core::dynamic::inner_default_box(&kind);
        let element = rts_core::dynamic::DynamicElement {
            id: id.clone(),
            kind: kind.clone(),
            x: 8,
            y: 8,
            w,
            h,
            props: rts_core::dynamic::inner_default_props(&kind),
        };
        let page_index = (page.max(0) as usize).min(config.pages.len() - 1);
        config.pages[page_index].elements.push(element);
        Ok(json!({ "json": config, "id": id }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_dynamic_set_element(
    json_data: *const c_char,
    id: *const c_char,
    patch: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let json_data = unsafe { read_input(json_data) };
        let id = unsafe { read_input(id) };
        let patch: Value = serde_json::from_str(&unsafe { read_input(patch) })?;
        let mut config: rts_core::dynamic::DynamicConfig = serde_json::from_str(&json_data)?;
        config.normalize();
        let mut found = false;
        for page in &mut config.pages {
            for element in &mut page.elements {
                if element.id != id { continue; }
                found = true;
                for (key, value) in patch.as_object().ok_or_else(|| anyhow::anyhow!("patch must be an object"))? {
                    match key.as_str() {
                        "x" => element.x = value.as_i64().unwrap_or(element.x as i64) as i32,
                        "y" => element.y = value.as_i64().unwrap_or(element.y as i64) as i32,
                        "w" => element.w = value.as_u64().unwrap_or(element.w as u64) as u32,
                        "h" => element.h = value.as_u64().unwrap_or(element.h as u64) as u32,
                        "props" => {
                            let mut props = element.props.as_object().cloned().unwrap_or_default();
                            for (prop_key, prop_value) in value.as_object().ok_or_else(|| anyhow::anyhow!("props must be an object"))? {
                                props.insert(prop_key.clone(), prop_value.clone());
                            }
                            element.props = Value::Object(props);
                        }
                        _ => {}
                    }
                }
            }
        }
        if !found { anyhow::bail!("no dynamic element '{id}'"); }
        Ok(json!({ "json": config }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_dynamic_remove_element(
    json_data: *const c_char,
    id: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let json_data = unsafe { read_input(json_data) };
        let id = unsafe { read_input(id) };
        let mut config: rts_core::dynamic::DynamicConfig = serde_json::from_str(&json_data)?;
        config.normalize();
        for page in &mut config.pages {
            page.elements.retain(|element| element.id != id);
        }
        Ok(json!({ "json": config }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_dynamic_move_element(
    json_data: *const c_char,
    id: *const c_char,
    delta: i32,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let json_data = unsafe { read_input(json_data) };
        let id = unsafe { read_input(id) };
        let mut config = parse_dynamic(&json_data)?;
        let mut found = None;
        for (page_index, page) in config.pages.iter().enumerate() {
            if let Some(index) = page.elements.iter().position(|element| element.id == id) {
                found = Some((page_index, index));
                break;
            }
        }
        if let Some((page_index, index)) = found {
            let last = config.pages[page_index].elements.len().saturating_sub(1);
            let target = (index as i32 + delta).clamp(0, last as i32) as usize;
            let element = config.pages[page_index].elements.remove(index);
            config.pages[page_index].elements.insert(target, element);
        }
        Ok(json!({ "json": config }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_dynamic_state() -> *mut c_char {
    respond(Ok(runtime().dynamic_state()))
}

#[no_mangle]
pub extern "C" fn rts_dynamic_set_page(page: i32) -> *mut c_char {
    runtime().set_dynamic_page(page.max(0) as usize);
    respond(Ok(json!({ "ok": true })))
}

#[no_mangle]
pub extern "C" fn rts_dynamic_set_editing(active: bool) -> *mut c_char {
    runtime().set_dynamic_editing(active);
    respond(Ok(json!({ "ok": true })))
}

#[no_mangle]
pub extern "C" fn rts_dynamic_set_config(json_data: *const c_char) -> *mut c_char {
    runtime().set_dynamic(&unsafe { read_input(json_data) });
    respond(Ok(json!({ "ok": true })))
}

/// Installs one platform's app credentials. The Client Secret arrives already
/// decrypted by C# and is kept in memory only; it is never returned. An empty
/// pair disables that platform without touching the other one.
#[no_mangle]
pub extern "C" fn rts_streamers_configure(
    platform: *const c_char,
    client_id: *const c_char,
    client_secret: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let platform = parse_platform(&unsafe { read_input(platform) })?;
        let client_id = unsafe { read_input(client_id) };
        let client_secret = unsafe { read_input(client_secret) };
        rts_core::presence::configure(platform, &client_id, &client_secret);
        Ok(rts_core::presence::status_json())
    })();
    respond(result)
}

/// Sets the shared poll cadence in milliseconds. Rust clamps it to 15..300 s.
#[no_mangle]
pub extern "C" fn rts_streamers_set_interval(interval_ms: i32) -> *mut c_char {
    rts_core::presence::set_interval_ms(interval_ms.max(0) as u64);
    respond(Ok(rts_core::presence::status_json()))
}

/// Wakes the poller so the next tick happens immediately.
#[no_mangle]
pub extern "C" fn rts_streamers_refresh() -> *mut c_char {
    rts_core::presence::refresh_now();
    respond(Ok(rts_core::presence::status_json()))
}

/// Blocking credential and presence check for one platform. C# calls it on a
/// worker thread from the settings card, never from the UI thread or the render
/// loop.
#[no_mangle]
pub extern "C" fn rts_streamers_check(platform: *const c_char) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let platform = parse_platform(&unsafe { read_input(platform) })?;
        Ok(rts_core::presence::check_now(platform))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_streamers_status() -> *mut c_char {
    respond(Ok(rts_core::presence::status_json()))
}

fn parse_platform(value: &str) -> Result<rts_core::project::Platform> {
    rts_core::project::Platform::parse(value)
        .ok_or_else(|| anyhow::anyhow!("unknown streamer platform '{value}'"))
}

/// Freezes the current sensor snapshot for editor previews. Called when a
/// project is opened or created; Deploy and the runtime keep using live data.
#[no_mangle]
pub extern "C" fn rts_editor_freeze_snapshot() -> *mut c_char {
    let result = (|| -> Result<Value> {
        let snapshot = sensor_hub().snapshot();
        let updated_ms = snapshot.updated_ms;
        *EDITOR_SNAPSHOT.get_or_init(|| RwLock::new(None))
            .write()
            .map_err(|_| anyhow::anyhow!("editor snapshot lock poisoned"))? = Some(snapshot);
        Ok(json!({ "updated_ms": updated_ms }))
    })();
    respond(result)
}

/// Renders a single element with a transparent background for the live canvas.
#[no_mangle]
pub extern "C" fn rts_element_preview(
    json_data: *const c_char,
    assets_dir: *const c_char,
    id: *const c_char,
    output_png: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let json_data = unsafe { read_input(json_data) };
        let assets_dir = unsafe { read_input(assets_dir) };
        let id = unsafe { read_input(id) };
        let output = unsafe { read_input(output_png) };
        rts_core::render::render_element_png(&json_data, &assets_dir, &id, Path::new(&output))
            .map_err(anyhow::Error::msg)?;
        Ok(json!({ "file": output }))
    })();
    respond(result)
}

/// Renders straight into a caller-owned BGRA buffer. Used by the editor during
/// drag: no PNG encode and no file I/O, so pointer feedback stays responsive.
#[no_mangle]
pub extern "C" fn rts_render_bgra(
    json_data: *const c_char,
    assets_dir: *const c_char,
    out_ptr: *mut u8,
    out_len: usize,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let json_data = unsafe { read_input(json_data) };
        let assets_dir = unsafe { read_input(assets_dir) };
        let frame = rts_core::render::render_project(&json_data, &assets_dir)
            .map_err(anyhow::Error::msg)?;
        if out_ptr.is_null() {
            anyhow::bail!("null BGRA output buffer");
        }
        if out_len < frame.bgra.len() {
            anyhow::bail!("BGRA buffer too small: {} < {}", out_len, frame.bgra.len());
        }
        unsafe {
            std::ptr::copy_nonoverlapping(frame.bgra.as_ptr(), out_ptr, frame.bgra.len());
        }
        Ok(json!({ "bytes": frame.bgra.len() }))
    })();
    respond(result)
}

/// Renders a PNG preview with live sensor values substituted.
/// Renders into a BGRA buffer using the cached sensor snapshot. The editor
/// uses this for sensor widgets without polling the hardware again.
#[no_mangle]
pub extern "C" fn rts_render_bgra_sensors(
    json_data: *const c_char,
    assets_dir: *const c_char,
    out_ptr: *mut u8,
    out_len: usize,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let json_data = unsafe { read_input(json_data) };
        let assets_dir = unsafe { read_input(assets_dir) };
        let frozen = EDITOR_SNAPSHOT.get_or_init(|| RwLock::new(None))
            .read()
            .map_err(|_| anyhow::anyhow!("editor snapshot lock poisoned"))?;
        let live;
        let snapshot = match frozen.as_ref() {
            Some(snapshot) => snapshot,
            None => {
                live = sensor_hub().snapshot();
                &live
            }
        };
        let frame = rts_core::render::render_project_with_sensors(
            &json_data, &assets_dir, Some(snapshot),
        ).map_err(anyhow::Error::msg)?;
        if out_ptr.is_null() {
            anyhow::bail!("null BGRA output buffer");
        }
        if out_len < frame.bgra.len() {
            anyhow::bail!("BGRA buffer too small: {} < {}", out_len, frame.bgra.len());
        }
        unsafe {
            std::ptr::copy_nonoverlapping(frame.bgra.as_ptr(), out_ptr, frame.bgra.len());
        }
        Ok(json!({ "bytes": frame.bgra.len(), "updated_ms": snapshot.updated_ms }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_render_bgra_dynamic(
    json_data: *const c_char,
    dynamic_json: *const c_char,
    page: i32,
    assets_dir: *const c_char,
    out_ptr: *mut u8,
    out_len: usize,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let json_data = unsafe { read_input(json_data) };
        let dynamic = parse_dynamic(&unsafe { read_input(dynamic_json) })?;
        let assets_dir = unsafe { read_input(assets_dir) };
        let frame = rts_core::render::render_project_with_sensors_dynamic(
            &json_data, &assets_dir, None,
            Some((&dynamic, page.max(0) as usize)),
        ).map_err(anyhow::Error::msg)?;
        if out_ptr.is_null() { anyhow::bail!("null BGRA output buffer"); }
        if out_len < frame.bgra.len() { anyhow::bail!("BGRA buffer too small"); }
        unsafe { std::ptr::copy_nonoverlapping(frame.bgra.as_ptr(), out_ptr, frame.bgra.len()); }
        Ok(json!({ "bytes": frame.bgra.len() }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_render_bgra_sensors_dynamic(
    json_data: *const c_char,
    dynamic_json: *const c_char,
    page: i32,
    assets_dir: *const c_char,
    out_ptr: *mut u8,
    out_len: usize,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let json_data = unsafe { read_input(json_data) };
        let dynamic = parse_dynamic(&unsafe { read_input(dynamic_json) })?;
        let assets_dir = unsafe { read_input(assets_dir) };
        let frozen = EDITOR_SNAPSHOT.get_or_init(|| RwLock::new(None))
            .read()
            .map_err(|_| anyhow::anyhow!("editor snapshot lock poisoned"))?;
        let live;
        let snapshot = match frozen.as_ref() {
            Some(snapshot) => snapshot,
            None => { live = sensor_hub().snapshot(); &live }
        };
        let frame = rts_core::render::render_project_with_sensors_dynamic(
            &json_data, &assets_dir, Some(snapshot),
            Some((&dynamic, page.max(0) as usize)),
        ).map_err(anyhow::Error::msg)?;
        if out_ptr.is_null() { anyhow::bail!("null BGRA output buffer"); }
        if out_len < frame.bgra.len() { anyhow::bail!("BGRA buffer too small"); }
        unsafe { std::ptr::copy_nonoverlapping(frame.bgra.as_ptr(), out_ptr, frame.bgra.len()); }
        Ok(json!({ "bytes": frame.bgra.len(), "updated_ms": snapshot.updated_ms }))
    })();
    respond(result)
}

/// Renders the DYNAMIC tab artboard with ghost layers. Editor only; the panel
/// never receives these frames.
#[no_mangle]
pub extern "C" fn rts_render_bgra_dynamic_edit(
    json_data: *const c_char,
    dynamic_json: *const c_char,
    page: i32,
    layers_json: *const c_char,
    assets_dir: *const c_char,
    out_ptr: *mut u8,
    out_len: usize,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let json_data = unsafe { read_input(json_data) };
        let dynamic = parse_dynamic(&unsafe { read_input(dynamic_json) })?;
        let layers = parse_edit_layers(&unsafe { read_input(layers_json) })?;
        let assets_dir = unsafe { read_input(assets_dir) };
        let frame = rts_core::render::render_dynamic_edit_preview(
            &json_data, &assets_dir, None, &dynamic,
            page.max(0) as usize, layers,
        ).map_err(anyhow::Error::msg)?;
        if out_ptr.is_null() { anyhow::bail!("null BGRA output buffer"); }
        if out_len < frame.bgra.len() { anyhow::bail!("BGRA buffer too small"); }
        unsafe { std::ptr::copy_nonoverlapping(frame.bgra.as_ptr(), out_ptr, frame.bgra.len()); }
        Ok(json!({ "bytes": frame.bgra.len() }))
    })();
    respond(result)
}

/// Same as `rts_render_bgra_dynamic_edit`, resolving placeholders from the
/// frozen editor snapshot.
#[no_mangle]
pub extern "C" fn rts_render_bgra_sensors_dynamic_edit(
    json_data: *const c_char,
    dynamic_json: *const c_char,
    page: i32,
    layers_json: *const c_char,
    assets_dir: *const c_char,
    out_ptr: *mut u8,
    out_len: usize,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let json_data = unsafe { read_input(json_data) };
        let dynamic = parse_dynamic(&unsafe { read_input(dynamic_json) })?;
        let layers = parse_edit_layers(&unsafe { read_input(layers_json) })?;
        let assets_dir = unsafe { read_input(assets_dir) };
        let frozen = EDITOR_SNAPSHOT.get_or_init(|| RwLock::new(None))
            .read()
            .map_err(|_| anyhow::anyhow!("editor snapshot lock poisoned"))?;
        let live;
        let snapshot = match frozen.as_ref() {
            Some(snapshot) => snapshot,
            None => { live = sensor_hub().snapshot(); &live }
        };
        let frame = rts_core::render::render_dynamic_edit_preview(
            &json_data, &assets_dir, Some(snapshot), &dynamic,
            page.max(0) as usize, layers,
        ).map_err(anyhow::Error::msg)?;
        if out_ptr.is_null() { anyhow::bail!("null BGRA output buffer"); }
        if out_len < frame.bgra.len() { anyhow::bail!("BGRA buffer too small"); }
        unsafe { std::ptr::copy_nonoverlapping(frame.bgra.as_ptr(), out_ptr, frame.bgra.len()); }
        Ok(json!({ "bytes": frame.bgra.len(), "updated_ms": snapshot.updated_ms }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_render_live(
    json_data: *const c_char,
    assets_dir: *const c_char,
    output_png: *const c_char,
) -> *mut c_char {
    let result = (|| -> Result<Value> {
        let json_data = unsafe { read_input(json_data) };
        let assets_dir = unsafe { read_input(assets_dir) };
        let output = unsafe { read_input(output_png) };
        let snapshot = sensor_hub().snapshot();
        rts_core::render::render_project_png_with_sensors(
            &json_data, &assets_dir, Path::new(&output), Some(&snapshot),
        ).map_err(anyhow::Error::msg)?;
        Ok(json!({ "file": output, "updated_ms": snapshot.updated_ms }))
    })();
    respond(result)
}

/// Renders and pushes a project to the detected screen.
#[no_mangle]
pub extern "C" fn rts_deploy(
    json_data: *const c_char,
    assets_dir: *const c_char,
) -> *mut c_char {
    use rts_core::protocol::Screen;

    let result = (|| -> Result<Value> {
        let json_data = unsafe { read_input(json_data) };
        let assets_dir = unsafe { read_input(assets_dir) };
        let snapshot = sensor_hub().snapshot();
        let frame = rts_core::render::render_project_with_sensors(
            &json_data, &assets_dir, Some(&snapshot),
        ).map_err(anyhow::Error::msg)?;
        let device = rts_core::detect()
            .map_err(anyhow::Error::msg)?
            .ok_or_else(|| anyhow::anyhow!("screen not found on any COM port"))?;
        let screen = Screen::open(&device.port).map_err(anyhow::Error::msg)?;
        let native = rts_core::render::rotate_to_native(&frame).map_err(anyhow::Error::msg)?;
        let bytes = native.len() * 2;
        screen
            .send_region(
                0, 0,
                rts_core::DISPLAY_WIDTH as u16,
                rts_core::DISPLAY_HEIGHT as u16,
                &native,
            )
            .map_err(anyhow::Error::msg)?;
        runtime().seed_last_frame(native);
        Ok(json!({
            "port": device.port,
            "bytes": bytes,
            "logical": format!("{}x{}", frame.width, frame.height),
            "native": format!("{}x{}", rts_core::DISPLAY_WIDTH, rts_core::DISPLAY_HEIGHT),
        }))
    })();
    respond(result)
}

#[no_mangle]
pub extern "C" fn rts_deploy_dynamic(
    json_data: *const c_char,
    dynamic_json: *const c_char,
    page: i32,
    assets_dir: *const c_char,
) -> *mut c_char {
    use rts_core::protocol::Screen;
    let result = (|| -> Result<Value> {
        let json_data = unsafe { read_input(json_data) };
        let dynamic = parse_dynamic(&unsafe { read_input(dynamic_json) })?;
        let assets_dir = unsafe { read_input(assets_dir) };
        let snapshot = sensor_hub().snapshot();
        let frame = rts_core::render::render_project_with_sensors_dynamic(
            &json_data, &assets_dir, Some(&snapshot),
            Some((&dynamic, page.max(0) as usize)),
        ).map_err(anyhow::Error::msg)?;
        let device = rts_core::detect()
            .map_err(anyhow::Error::msg)?
            .ok_or_else(|| anyhow::anyhow!("screen not found on any COM port"))?;
        let screen = Screen::open(&device.port).map_err(anyhow::Error::msg)?;
        let native = rts_core::render::rotate_to_native(&frame).map_err(anyhow::Error::msg)?;
        let bytes = native.len() * 2;
        screen.send_region(
            0, 0, rts_core::DISPLAY_WIDTH as u16, rts_core::DISPLAY_HEIGHT as u16, &native,
        ).map_err(anyhow::Error::msg)?;
        runtime().seed_last_frame(native);
        Ok(json!({ "port": device.port, "bytes": bytes, "page": page.max(0) }))
    })();
    respond(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_snapshot_is_frozen_once() {
        let ptr = rts_editor_freeze_snapshot();
        assert!(!ptr.is_null());
        let text = unsafe { CStr::from_ptr(ptr) }.to_str().unwrap().to_owned();
        rts_free_string(ptr);
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["ok"], true);
        let frozen = EDITOR_SNAPSHOT.get().unwrap().read().unwrap();
        let snapshot = frozen.as_ref().expect("freeze should store a snapshot");
        assert_eq!(value["data"]["updated_ms"], snapshot.updated_ms);
    }

    #[test]
    fn ping_envelope_is_valid() {
        let ptr = rts_ping();
        assert!(!ptr.is_null());
        let text = unsafe { CStr::from_ptr(ptr) }.to_str().unwrap().to_owned();
        rts_free_string(ptr);
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["ok"], true);
        assert_eq!(value["data"], "pong");
    }

    #[test]
    fn dynamic_add_accepts_every_inner_kind() {
        let default_json = serde_json::to_string(
            &rts_core::dynamic::DynamicConfig::default(),
        ).unwrap();
        let json = std::ffi::CString::new(default_json).unwrap();
        for widget in rts_core::dynamic::inner_kinds() {
            let kind = std::ffi::CString::new(widget.kind.clone()).unwrap();
            let ptr = rts_dynamic_add_element(json.as_ptr(), kind.as_ptr(), 0);
            assert!(!ptr.is_null());
            let text = unsafe { CStr::from_ptr(ptr) }.to_str().unwrap().to_owned();
            rts_free_string(ptr);
            let value: Value = serde_json::from_str(&text).unwrap();
            assert_eq!(value["ok"], true, "{} rejected", widget.kind);
            let element = &value["data"]["json"]["pages"][0]["elements"][0];
            assert_eq!(element["type"], widget.kind);
            if let Some(sensor) = rts_core::dynamic::inner_sensor_id(&widget.kind) {
                assert_eq!(element["props"]["sensor"], sensor);
            }
        }
    }
}

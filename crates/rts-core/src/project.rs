//! Designer project model: a flat JSON document shared by the renderer and
//! the WinUI editor. Coordinates are device pixels in the 320x480 frame.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
#[cfg(test)]
use std::time::{SystemTime, UNIX_EPOCH};

/// Physical panel pixel dimensions (always portrait).
pub fn native_size() -> (u32, u32) {
    (320, 480)
}

/// Logical editor canvas size for a project orientation.
pub fn canvas_size(orientation: &str) -> (u32, u32) {
    match orientation {
        "landscape" | "reverse_landscape" => (480, 320),
        _ => (320, 480),
    }
}

/// Converts an editor point to the physical framebuffer coordinate.
///
/// The panel is always portrait. In portrait mode the mapping is identity.
/// In landscape mode the editor shows a 480x320 rotated view of the same
/// 320x480 framebuffer: logical `(u, v)` maps to native `(v, 479 - u)`.
pub fn editor_to_native(orientation: &str, x: u32, y: u32) -> (u32, u32) {
    let (canvas_w, canvas_h) = canvas_size(orientation);
    let x = x.min(canvas_w.saturating_sub(1));
    let y = y.min(canvas_h.saturating_sub(1));
    let (native_w, native_h) = native_size();
    if matches!(orientation, "landscape" | "reverse_landscape") {
        (y.min(native_w - 1), native_h - 1 - x)
    } else {
        (x.min(native_w - 1), y.min(native_h - 1))
    }
}

/// Inverse of [`editor_to_native`].
pub fn native_to_editor(orientation: &str, x: u32, y: u32) -> (u32, u32) {
    let (native_w, native_h) = native_size();
    let x = x.min(native_w.saturating_sub(1));
    let y = y.min(native_h.saturating_sub(1));
    if matches!(orientation, "landscape" | "reverse_landscape") {
        (native_h - 1 - y, x.min(479))
    } else {
        (x, y)
    }
}

pub const SCHEMA_VERSION: u32 = 1;

fn default_schema() -> u32 { SCHEMA_VERSION }
fn default_background() -> String { "#000000".to_owned() }
fn default_brightness() -> u8 { 80 }
fn default_true() -> bool { true }
fn empty_props() -> Value { Value::Object(serde_json::Map::new()) }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Project {
    #[serde(default = "default_schema")]
    pub schema_version: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub author: String,
    #[serde(default = "default_background")]
    /// `#RRGGBB`
    pub background: String,
    #[serde(default)]
    pub orientation: String,
    #[serde(default = "default_brightness")]
    pub brightness: u8,
    #[serde(default)]
    pub elements: Vec<Element>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Element {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    #[serde(default)]
    pub z: u32,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default)]
    pub locked: bool,
    /// Type-specific properties (text, font, color, bind, min/max, ...).
    #[serde(default = "empty_props")]
    pub props: Value,
}

impl Project {
    pub fn new(name: &str) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            name: name.to_owned(),
            author: String::new(),
            background: "#000000".to_owned(),
            orientation: "portrait".to_owned(),
            brightness: 80,
            elements: Vec::new(),
        }
    }

    /// Elements in draw order, bottom first.
    pub fn ordered_elements(&self) -> Vec<&Element> {
        let mut items: Vec<&Element> = self.elements.iter().filter(|e| e.visible).collect();
        items.sort_by_key(|e| (e.z, e.id.clone()));
        items
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        serde_json::from_str(&text)
            .map_err(|error| format!("invalid project {}: {error}", path.display()))
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
        }
        let text = serde_json::to_string_pretty(self)
            .map_err(|error| format!("cannot serialize project: {error}"))?;
        fs::write(path, text)
            .map_err(|error| format!("cannot write {}: {error}", path.display()))
    }
}

/// Hard limit for the status widget. The panel has room for four avatars and
/// the widget specification caps the list at four.
pub const MAX_IS_LIVE_STREAMERS: usize = 4;
/// A notification page can watch a larger group, but the list stays bounded so
/// the poller never fans out without limit.
pub const MAX_NOTIFICATION_STREAMERS: usize = 8;
pub const DEFAULT_NOTIFICATION_SECONDS: u32 = 30;
pub const MIN_NOTIFICATION_SECONDS: u32 = 5;
pub const MAX_NOTIFICATION_SECONDS: u32 = 600;

/// True for the two STREAMERS catalogue kinds.
pub fn is_streamer_widget(kind: &str) -> bool {
    matches!(kind, "notifications" | "is-live")
}

/// One platform a STREAMERS widget can watch. Every platform uses its own
/// per-user application credentials; the program ships none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Platform {
    Twitch,
    Kick,
}

impl Platform {
    pub const ALL: [Platform; 2] = [Platform::Twitch, Platform::Kick];

    pub fn as_str(self) -> &'static str {
        match self {
            Platform::Twitch => "twitch",
            Platform::Kick => "kick",
        }
    }

    /// Human-readable name used in validation messages and the settings card.
    pub fn label(self) -> &'static str {
        match self {
            Platform::Twitch => "Twitch",
            Platform::Kick => "Kick",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "twitch" => Some(Platform::Twitch),
            "kick" => Some(Platform::Kick),
            _ => None,
        }
    }
}

/// One entry of `props.streamers`, stored as `{ "login": ..., "platform": ... }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamerRef {
    pub platform: Platform,
    pub login: String,
}

impl StreamerRef {
    pub fn new(platform: Platform, login: &str) -> Self {
        Self {
            platform,
            login: login.trim().to_owned(),
        }
    }

    /// Case-insensitive identity used by the poller and the alert queue.
    pub fn key(&self) -> (Platform, String) {
        (self.platform, self.login.to_ascii_lowercase())
    }
}

/// Streamers stored in `props.streamers`. A streamer is an object with a
/// `login` and a `platform`; anything else (including the bare strings used
/// before 1.3) is ignored, exactly like an empty list.
pub fn streamer_entries(props: &Value) -> Vec<StreamerRef> {
    props
        .get("streamers")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let platform = item.get("platform")
                        .and_then(Value::as_str)
                        .and_then(Platform::parse)?;
                    let login = item.get("login").and_then(Value::as_str)?.trim();
                    if login.is_empty() {
                        None
                    } else {
                        Some(StreamerRef::new(platform, login))
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Platform-specific login rules. Twitch logins are ASCII letters, digits and
/// underscores; Kick channel slugs may also contain a hyphen. Both are capped
/// at 25 characters, which is what the platforms themselves accept.
pub(crate) fn valid_streamer_login(platform: Platform, login: &str) -> bool {
    let length = login.chars().count();
    (1..=25).contains(&length)
        && login.chars().all(|character| {
            character.is_ascii_alphanumeric()
                || character == '_'
                || (platform == Platform::Kick && character == '-')
        })
}

/// Returns human-readable problems; an empty vector means the project is valid.
pub fn validate(project: &Project) -> Vec<String> {
    let mut problems = Vec::new();

    if project.schema_version != SCHEMA_VERSION {
        problems.push(format!("unsupported schema version {}", project.schema_version));
    }
    if project.brightness > 100 {
        problems.push("brightness must be 0..100".to_owned());
    }
    if !matches!(
        project.orientation.as_str(),
        "portrait" | "reverse_portrait" | "landscape" | "reverse_landscape"
    ) {
        problems.push(format!("unknown orientation '{}'", project.orientation));
    }
    if parse_hex_color(&project.background).is_none() {
        problems.push("background must be #RRGGBB".to_owned());
    }

    if project.elements.iter().filter(|element| element.kind == "dynamic").count() > 1 {
        problems.push("only one DYNAMIC widget is allowed per project".to_owned());
    }

    // Elements may extend outside the canvas; Deploy clips them to the panel.
    let mut ids = std::collections::HashSet::new();
    for element in &project.elements {
        if !ids.insert(&element.id) {
            problems.push(format!("duplicate element id '{}'", element.id));
        }
        if element.w == 0 || element.h == 0 {
            problems.push(format!("element '{}' has zero size", element.id));
        }
        if !SUPPORTED_KINDS.contains(&element.kind.as_str()) {
            problems.push(format!("unknown element type '{}'", element.kind));
        }
        if is_streamer_widget(&element.kind) {
            let entries = streamer_entries(&element.props);
            let limit = if element.kind == "is-live" {
                MAX_IS_LIVE_STREAMERS
            } else {
                MAX_NOTIFICATION_STREAMERS
            };
            if entries.len() > limit {
                problems.push(format!(
                    "element '{}' has {} streamers; at most {limit} are allowed",
                    element.id,
                    entries.len()
                ));
            }
            let mut seen = std::collections::HashSet::new();
            for streamer in &entries {
                if !valid_streamer_login(streamer.platform, &streamer.login) {
                    problems.push(format!(
                        "element '{}' has an invalid {} login '{}'",
                        element.id, streamer.platform.label(), streamer.login
                    ));
                }
                if !seen.insert(streamer.key()) {
                    problems.push(format!(
                        "element '{}' repeats the {} login '{}'",
                        element.id, streamer.platform.label(), streamer.login
                    ));
                }
            }
            if element.kind == "notifications" {
                let seconds = element.props.get("duration_s")
                    .and_then(Value::as_u64)
                    .unwrap_or(DEFAULT_NOTIFICATION_SECONDS as u64);
                if !(MIN_NOTIFICATION_SECONDS as u64..=MAX_NOTIFICATION_SECONDS as u64)
                    .contains(&seconds)
                {
                    problems.push(format!(
                        "element '{}' notification duration must be {MIN_NOTIFICATION_SECONDS}..{MAX_NOTIFICATION_SECONDS} s",
                        element.id
                    ));
                }
            }
        }
    }

    problems
}

pub(crate) fn default_props(kind: &str) -> Value {
    match kind {
        "text" => serde_json::json!({
            "text": "Text", "font": "", "size": 20, "color": "#FFFFFF",
            "align": "center", "valign": "center", "fit": "none",
            "auto_scale": false, "alpha": 255
        }),
        "image" => serde_json::json!({ "path": "", "fit": "contain", "alpha": 255 }),
        "dynamic" => serde_json::json!({ "file": "dynamic.json" }),
        "rect" => serde_json::json!({ "color": "#000000" }),
        "line" => serde_json::json!({ "color": "#000000" }),
        "progress" => serde_json::json!({
            "value": 0.0, "min": 0.0, "max": 100.0,
            "color": "#00AAFF", "background": "#FFFFFF", "outline": false
        }),
        "radial" => serde_json::json!({
            "value": 0.0, "min": 0.0, "max": 100.0,
            "radius": 56, "bar_width": 8, "color": "#00AAFF", "center_text": ""
        }),
        "linegraph" => serde_json::json!({
            "bind": "cpu.usage", "values": [], "min": 0.0, "max": null,
            "color": "#00FF9C",
            "axisColor": "#00FF9C", "axisAlpha": 255,
            "lineColor": "#00FF9C", "lineAlpha": 255,
            "showXAxis": true, "showYAxis": true,
            "axisWidth": 1, "lineWidth": 2
        }),
        "notifications" => serde_json::json!({
            "streamers": [], "layout": "side", "duration_s": 30,
            "text": "{nickname} went live",
            "font": "", "size": 18, "color": "#FFFFFF", "alpha": 255
        }),
        "is-live" => serde_json::json!({
            "streamers": [], "layout": "auto",
            "font": "", "size": 12, "color": "#FFFFFF"
        }),
        _ => Value::Object(serde_json::Map::new()),
    }
}

pub(crate) fn default_size(kind: &str) -> (u32, u32) {
    match kind {
        "text" => (200, 40),
        "radial" => (120, 120),
        "linegraph" => (120, 120),
        "dynamic" => (480, 320),
        "progress" => (200, 20),
        "line" => (100, 2),
        "notifications" => (240, 96),
        "is-live" => (160, 48),
        _ => (100, 100),
    }
}

/// Default properties for any catalogue kind. Sensor catalogue entries are
/// stored as text widgets pre-bound to their sensor placeholder.
pub fn widget_default_props(kind: &str) -> Value {
    if let Some(sensor) = sensor_widget(kind) {
        let mut props = default_props("text");
        props["text"] = serde_json::json!(format!("{{{sensor}}}"));
        props["sensor"] = serde_json::json!(sensor);
        props
    } else {
        default_props(kind)
    }
}

/// Default frame size for any catalogue kind. Sensor entries use the text box.
pub fn widget_default_size(kind: &str) -> (u32, u32) {
    if sensor_widget(kind).is_some() {
        default_size("text")
    } else {
        default_size(kind)
    }
}

fn sanitize_name(name: &str) -> String {
    let invalid = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
    let cleaned: String = name
        .trim()
        .chars()
        .map(|character| if invalid.contains(&character) { '_' } else { character })
        .collect();
    let cleaned = cleaned.trim().to_owned();
    if cleaned.is_empty() { "Untitled".to_owned() } else { cleaned }
}

/// Creates `<root>/<sanitized name>/project.json`. Never overwrites a folder.
pub fn create_project_in(
    root: &Path,
    name: &str,
    author: &str,
    orientation: &str,
) -> Result<(PathBuf, Project), String> {
    if !matches!(
        orientation,
        "portrait" | "landscape" | "reverse_portrait" | "reverse_landscape"
    ) {
        return Err(format!("unknown orientation '{orientation}'"));
    }
    let base = sanitize_name(name);
    let mut folder = root.join(&base);
    let mut suffix = 2;
    while folder.exists() {
        folder = root.join(format!("{base}-{suffix}"));
        suffix += 1;
    }
    fs::create_dir_all(&folder)
        .map_err(|error| format!("cannot create {}: {error}", folder.display()))?;

    let mut project = Project::new(name);
    project.author = author.to_owned();
    project.orientation = orientation.to_owned();
    let file = folder.join("project.json");
    project.save(&file)?;
    Ok((folder, project))
}

/// Adds a new element of `kind` and returns its generated id.
pub fn add_element(project: &mut Project, kind: &str) -> Result<String, String> {
    let sensor = sensor_widget(kind);
    if sensor.is_none() && !SUPPORTED_KINDS.contains(&kind) {
        return Err(format!("unknown element type '{kind}'"));
    }
    let mut index = project.elements.len() + 1;
    let mut id = format!("{kind}{index}");
    while project.elements.iter().any(|element| element.id == id) {
        index += 1;
        id = format!("{kind}{index}");
    }
    let element_kind = if sensor.is_some() { "text" } else { kind };
    let (w, h) = if element_kind == "dynamic" {
        let landscape = matches!(
            project.orientation.as_str(), "landscape" | "reverse_landscape");
        crate::dynamic::DynamicConfig::base_size(landscape)
    } else {
        widget_default_size(kind)
    };
    let props = widget_default_props(kind);
    project.elements.push(Element {
        id: id.clone(),
        kind: element_kind.to_owned(),
        x: 20,
        y: 20,
        w,
        h,
        z: project.elements.len() as u32,
        visible: true,
        locked: false,
        props,
    });
    Ok(id)
}

/// Applies a partial patch: geometry flags at the top level, props merged.
pub fn set_element(project: &mut Project, id: &str, patch: &Value) -> Result<(), String> {
    let element = project.elements.iter_mut()
        .find(|element| element.id == id)
        .ok_or_else(|| format!("no element with id '{id}'"))?;

    if let Some(value) = patch.get("x").and_then(Value::as_i64) { element.x = value as i32; }
    if let Some(value) = patch.get("y").and_then(Value::as_i64) { element.y = value as i32; }
    if let Some(value) = patch.get("w").and_then(Value::as_u64) { element.w = value as u32; }
    if let Some(value) = patch.get("h").and_then(Value::as_u64) { element.h = value as u32; }
    if let Some(value) = patch.get("z").and_then(Value::as_u64) { element.z = value as u32; }
    if let Some(value) = patch.get("visible").and_then(Value::as_bool) { element.visible = value; }
    if let Some(value) = patch.get("locked").and_then(Value::as_bool) { element.locked = value; }

    if let Some(props) = patch.get("props").and_then(Value::as_object) {
        let target = element.props.as_object_mut()
            .ok_or_else(|| format!("element '{id}' has invalid props"))?;
        for (key, value) in props {
            target.insert(key.clone(), value.clone());
        }
    }
    Ok(())
}

pub fn remove_element(project: &mut Project, id: &str) -> Result<(), String> {
    let before = project.elements.len();
    project.elements.retain(|element| element.id != id);
    if project.elements.len() == before {
        return Err(format!("no element with id '{id}'"));
    }
    Ok(())
}

pub fn set_element_visibility(project: &mut Project, id: &str, visible: bool) -> Result<(), String> {
    let element = project.elements.iter_mut()
        .find(|element| element.id == id)
        .ok_or_else(|| format!("no element with id '{id}'"))?;
    element.visible = visible;
    Ok(())
}

/// Swaps z with the neighbouring element in draw order.
pub fn move_layer(project: &mut Project, id: &str, delta: i32) -> Result<(), String> {
    let mut ordered: Vec<usize> = (0..project.elements.len()).collect();
    ordered.sort_by_key(|&index| (project.elements[index].z, project.elements[index].id.clone()));
    let position = ordered.iter().position(|&index| project.elements[index].id == id)
        .ok_or_else(|| format!("no element with id '{id}'"))?;
    let target = (position as i32 + delta).clamp(0, ordered.len() as i32 - 1) as usize;
    if position == target { return Ok(()); }
    ordered.swap(position, target);
    for (z, &index) in ordered.iter().enumerate() {
        project.elements[index].z = z as u32;
    }
    Ok(())
}

pub const SUPPORTED_KINDS: &[&str] = &[
    "text", "image", "rect", "line", "progress", "radial", "linegraph", "dynamic",
    "notifications", "is-live",
    // Temporary no-op widget used to verify the editor/layer pipeline.
    "placeholder",
];

/// Catalog-only widget kinds. Each one is a plain text widget pre-bound to a
/// sensor, grouped like Rusty-Watch's widget categories.
/// (catalog kind, category, sensor id)
pub const SENSOR_WIDGETS: &[(&str, &str, &str)] = &[
    ("sensor-time", "time", "time"),
    ("sensor-date", "date", "date"),
    ("sensor-cpu-usage", "cpu", "cpu.usage"),
    ("sensor-cpu-temp", "cpu", "cpu.temp"),
    ("sensor-gpu-usage", "gpu", "gpu0.usage"),
    ("sensor-gpu-temp", "gpu", "gpu0.temp"),
    ("sensor-gpu-hotspot", "gpu", "gpu0.hotspot"),
    ("sensor-gpu-power", "gpu", "gpu0.power"),
    ("sensor-gpu-clock", "gpu", "gpu0.clock"),
    ("sensor-gpu-fan-rpm", "gpu", "gpu0.fan_rpm"),
    ("sensor-gpu-vram-total", "gpu", "gpu0.vram_total"),
    ("sensor-gpu-vram-used", "gpu", "gpu0.vram_used"),
    ("sensor-gpu-vram-pct", "gpu", "gpu0.vram_pct"),
    ("sensor-ram-used-pct", "memory", "ram.used_pct"),
    ("sensor-ram-used-bytes", "memory", "ram.used_bytes"),
    ("sensor-ram-total-bytes", "memory", "ram.total_bytes"),
    ("sensor-swap-used-pct", "memory", "swap.used_pct"),
    ("sensor-disk-used-pct", "disk", "disk.used_pct"),
    ("sensor-disk-used-bytes", "disk", "disk.used_bytes"),
    ("sensor-disk-total-bytes", "disk", "disk.total_bytes"),
    ("sensor-net-down-bytes", "network", "net.down_bytes"),
    ("sensor-net-up-bytes", "network", "net.up_bytes"),
    ("sensor-net-down-bps", "network", "net.down_bps"),
    ("sensor-net-up-bps", "network", "net.up_bps"),
    ("sensor-uptime", "system", "uptime"),
];

#[derive(Debug, Clone, Serialize)]
pub struct ProjectSummary {
    pub name: String,
    pub folder: String,
    pub file: String,
}

/// Lists saved projects under the app-data projects directory.
pub fn list_projects(root: &Path) -> Result<Vec<ProjectSummary>, String> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("cannot read projects: {error}")),
    };
    let mut result = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read project entry: {error}"))?;
        let path = entry.path();
        if !path.is_dir() { continue; }
        let file = path.join("project.json");
        if !file.is_file() { continue; }
        let folder = path.file_name().and_then(|value| value.to_str())
            .unwrap_or_default().to_owned();
        let name = fs::read_to_string(&file).ok()
            .and_then(|json| serde_json::from_str::<Project>(&json).ok())
            .map(|project| project.name)
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| folder.clone());
        result.push(ProjectSummary {
            name,
            folder,
            file: file.to_string_lossy().into_owned(),
        });
    }
    result.sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));
    Ok(result)
}

pub fn sensor_widget(kind: &str) -> Option<&'static str> {
    SENSOR_WIDGETS.iter()
        .find(|(widget, _, _)| *widget == kind)
        .map(|(_, _, sensor)| *sensor)
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SupportedWidget {
    pub kind: String,
    pub category: String,
    /// Live sensor id for catalogue entries that are sensor bound.
    pub sensor: String,
}

/// Read-only catalog shown in the Add widget flyout. At this stage every
/// sensor entry is a text widget, grouped like Rusty-Watch's categories.
pub fn supported_widgets() -> Vec<SupportedWidget> {
    let mut result = vec![
        SupportedWidget {
            kind: "text".to_owned(),
            category: "text".to_owned(),
            sensor: String::new(),
        },
        SupportedWidget {
            kind: "image".to_owned(),
            category: "image".to_owned(),
            sensor: String::new(),
        },
        SupportedWidget {
            kind: "linegraph".to_owned(),
            category: "chart".to_owned(),
            sensor: String::new(),
        },
        SupportedWidget {
            kind: "dynamic".to_owned(),
            category: "dynamic".to_owned(),
            sensor: String::new(),
        },
        SupportedWidget {
            kind: "notifications".to_owned(),
            category: "streamers".to_owned(),
            sensor: String::new(),
        },
        SupportedWidget {
            kind: "is-live".to_owned(),
            category: "streamers".to_owned(),
            sensor: String::new(),
        },
    ];
    result.extend(SENSOR_WIDGETS.iter().map(|(kind, category, sensor)| SupportedWidget {
        kind: (*kind).to_owned(),
        category: (*category).to_owned(),
        sensor: (*sensor).to_owned(),
    }));
    result
}


/// Parses `#RRGGBB` into 8-bit channels.
pub fn parse_hex_color(text: &str) -> Option<(u8, u8, u8)> {
    let hex = text.strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let red = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let green = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let blue = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some((red, green, blue))
}

#[cfg(test)]
fn temp_project_path() -> std::path::PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    std::env::temp_dir().join(format!("rts-project-{nanos}.json"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn new_project_defaults_to_black_background_and_white_text() {
        let project = Project::new("Defaults");
        assert_eq!(project.background, "#000000");
        let mut with_text = project.clone();
        let id = add_element(&mut with_text, "text").expect("text widget added");
        let element = with_text.elements.iter().find(|item| item.id == id).unwrap();
        assert_eq!(element.props["color"], "#FFFFFF");
    }

    #[test]
    fn round_trip_project_json() {
        let path = temp_project_path();
        let mut project = Project::new("Test");
        project.elements.push(Element {
            id: "title".into(),
            kind: "text".into(),
            x: 10,
            y: 20,
            w: 200,
            h: 32,
            z: 0,
            visible: true,
            locked: false,
            props: json!({ "text": "CPU 42%", "size": 20, "color": "#000000" }),
        });

        project.save(&path).unwrap();
        let loaded = Project::load(&path).unwrap();
        fs::remove_file(&path).unwrap();

        assert_eq!(loaded, project);
        assert!(validate(&loaded).is_empty());
    }

    #[test]
    fn validation_allows_outside_canvas_but_rejects_bad_colors() {
        let mut project = Project::new("Bad");
        project.background = "red".into();
        project.elements.push(Element {
            id: "off".into(),
            kind: "rect".into(),
            x: 300,
            y: 0,
            w: 50,
            h: 10,
            z: 0,
            visible: true,
            locked: false,
            props: json!({}),
        });
        let problems = validate(&project);
        assert!(!problems.iter().any(|p| p.contains("outside")));
        assert!(problems.iter().any(|p| p.contains("#RRGGBB")));
    }

    #[test]
    fn add_set_remove_and_layer_moves() {
        let mut project = Project::new("Edits");
        let id = add_element(&mut project, "text").unwrap();
        assert_eq!(id, "text1");

        set_element(&mut project, &id, &json!({ "x": 50, "props": { "text": "Live" } })).unwrap();
        let element = project.elements.iter().find(|e| e.id == id).unwrap();
        assert_eq!(element.x, 50);
        assert_eq!(element.props["text"], "Live");

        let second = add_element(&mut project, "rect").unwrap();
        move_layer(&mut project, &id, 1).unwrap();
        assert!(project.elements.iter().find(|e| e.id == id).unwrap().z
            > project.elements.iter().find(|e| e.id == second).unwrap().z);

        set_element_visibility(&mut project, &id, false).unwrap();
        assert!(!project.elements.iter().find(|e| e.id == id).unwrap().visible);

        remove_element(&mut project, &id).unwrap();
        assert_eq!(project.elements.len(), 1);
    }

    #[test]
    fn creates_project_in_folder_with_orientation() {
        let root = std::env::temp_dir().join(format!("rts-create-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (folder, project) = create_project_in(&root, "My Layout", "Dev", "landscape").unwrap();
        assert_eq!(project.orientation, "landscape");
        assert_eq!(canvas_size(&project.orientation), (480, 320));
        assert!(folder.join("project.json").exists());
        let (second, _) = create_project_in(&root, "My Layout", "Dev", "portrait").unwrap();
        assert_eq!(second.file_name().unwrap().to_string_lossy(), "My Layout-2");
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn editor_native_mapping_respects_boundaries() {
        assert_eq!(native_size(), (320, 480));
        assert_eq!(canvas_size("portrait"), (320, 480));
        assert_eq!(canvas_size("landscape"), (480, 320));

        assert_eq!(editor_to_native("portrait", 50, 70), (50, 70));
        assert_eq!(editor_to_native("landscape", 0, 0), (0, 479));
        assert_eq!(editor_to_native("landscape", 479, 0), (0, 0));
        assert_eq!(editor_to_native("landscape", 0, 319), (319, 479));

        for &(orientation, x, y) in &[
            ("portrait", 0u32, 0u32),
            ("portrait", 319, 479),
            ("landscape", 0, 0),
            ("landscape", 479, 319),
            ("landscape", 123, 45),
        ] {
            let native = editor_to_native(orientation, x, y);
            assert_eq!(native_to_editor(orientation, native.0, native.1), (x, y));
        }
    }

    #[test]
    fn sensor_widgets_are_text_widgets_bound_to_sensors() {
        let catalog = supported_widgets();
        assert_eq!(catalog.len(), SENSOR_WIDGETS.len() + 6);
        assert_eq!(catalog[0].kind, "text");
        let categories: std::collections::HashSet<&str> =
            catalog.iter().map(|widget| widget.category.as_str()).collect();
        assert_eq!(categories.len(), 13);
        let streamers: Vec<&str> = catalog
            .iter()
            .filter(|widget| widget.category == "streamers")
            .map(|widget| widget.kind.as_str())
            .collect();
        assert_eq!(streamers, vec!["notifications", "is-live"]);

        let mut project = Project::new("Sensors");
        let id = add_element(&mut project, "sensor-cpu-temp").expect("sensor widget added");
        let element = project.elements.iter().find(|item| item.id == id).unwrap();
        assert_eq!(element.kind, "text");
        assert_eq!(element.props["text"], "{cpu.temp}");
        assert_eq!(element.props["sensor"], "cpu.temp");
    }

    #[test]
    fn hex_color_parsing() {
        assert_eq!(parse_hex_color("#FF8000"), Some((255, 128, 0)));
        assert_eq!(parse_hex_color("#FFF"), None);
    }

    #[test]
    fn draw_order_uses_z_and_skips_hidden() {
        let mut project = Project::new("Order");
        project.elements.push(Element {
            id: "back".into(), kind: "rect".into(), x: 0, y: 0, w: 10, h: 10,
            z: 0, visible: true, locked: false, props: json!({}),
        });
        project.elements.push(Element {
            id: "hidden".into(), kind: "rect".into(), x: 0, y: 0, w: 10, h: 10,
            z: 1, visible: false, locked: false, props: json!({}),
        });
        project.elements.push(Element {
            id: "front".into(), kind: "rect".into(), x: 0, y: 0, w: 10, h: 10,
            z: 2, visible: true, locked: false, props: json!({}),
        });
        let ids: Vec<&str> = project.ordered_elements().iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, vec!["back", "front"]);
    }

    #[test]
    fn streamer_widgets_have_catalogue_defaults() {
        let mut project = Project::new("Streamers");
        let notifications = add_element(&mut project, "notifications").unwrap();
        let is_live = add_element(&mut project, "is-live").unwrap();
        let find = |id: &str| project.elements.iter().find(|item| item.id == id).unwrap();

        let notifications = find(&notifications);
        assert_eq!(notifications.kind, "notifications");
        assert_eq!(notifications.w, 240);
        assert_eq!(notifications.h, 96);
        assert_eq!(notifications.props["layout"], "side");
        assert_eq!(
            notifications.props["duration_s"],
            DEFAULT_NOTIFICATION_SECONDS as u64
        );

        let is_live = find(&is_live);
        assert_eq!(is_live.kind, "is-live");
        assert_eq!(is_live.w, 160);
        assert_eq!(is_live.h, 48);
        assert_eq!(is_live.props["layout"], "auto");
        assert_eq!(streamer_entries(&is_live.props), Vec::<StreamerRef>::new());
    }

    #[test]
    fn streamer_validation_rejects_bad_lists_and_duration() {
        let mut project = Project::new("Streamers");
        let id = add_element(&mut project, "is-live").unwrap();
        {
            let element = project.elements.iter_mut().find(|item| item.id == id).unwrap();
            element.props["streamers"] = json!([
                { "login": "alice", "platform": "twitch" },
                { "login": "bob", "platform": "kick" }
            ]);
        }
        assert!(validate(&project).is_empty());

        {
            let element = project.elements.iter_mut().find(|item| item.id == id).unwrap();
            element.props["streamers"] = json!([
                { "login": "alice", "platform": "twitch" },
                { "login": "ALICE", "platform": "twitch" },
                { "login": "alice", "platform": "kick" },
                { "login": "Bad Name", "platform": "twitch" },
                { "login": "bad name", "platform": "kick" },
                { "login": "miau-chan", "platform": "kick" }
            ]);
        }
        let problems = validate(&project);
        assert!(problems.iter().any(|problem| problem.contains("at most 4")));
        assert!(problems.iter().any(|problem| problem.contains("repeats the Twitch login")));
        assert!(problems.iter().any(|problem| problem.contains("invalid Twitch login")));
        assert!(problems.iter().any(|problem| problem.contains("invalid Kick login")));
        // The same nickname on two platforms is not a duplicate.
        assert!(!problems.iter().any(|problem| problem.contains("repeats the Kick login")));

        {
            let element = project.elements.iter_mut().find(|item| item.id == id).unwrap();
            element.props["streamers"] = json!([{ "login": "alice", "platform": "twitch" }]);
        }
        let notifications = add_element(&mut project, "notifications").unwrap();
        {
            let element = project.elements.iter_mut()
                .find(|item| item.id == notifications).unwrap();
            element.props["streamers"] = json!([{ "login": "alice", "platform": "twitch" }]);
            element.props["duration_s"] = json!(2);
        }
        let problems = validate(&project);
        assert!(problems.iter().any(|problem| problem.contains("notification duration")));
    }

    #[test]
    fn streamer_entries_only_accept_objects() {
        let props = json!({
            "streamers": [
                { "login": " ArQuel ", "platform": "Twitch" },
                { "login": "miau-chan", "platform": "kick" },
                { "login": "ignored", "platform": "youtube" },
                "legacy-string"
            ]
        });
        let entries = streamer_entries(&props);
        assert_eq!(
            entries,
            vec![
                StreamerRef::new(Platform::Twitch, "ArQuel"),
                StreamerRef::new(Platform::Kick, "miau-chan")
            ]
        );
        assert_eq!(entries[0].key(), (Platform::Twitch, "arquel".to_owned()));
    }
}

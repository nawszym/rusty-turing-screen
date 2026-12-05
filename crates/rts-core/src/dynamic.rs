//! Single DYNAMIC widget model: one per project, with three editable pages.
//!
//! Coordinates of inner elements are stored in the widget's design (base)
//! space, independent of how the widget is stretched or scaled on the main
//! canvas. All six supported inner kinds render as text.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::Path;

use crate::project::SupportedWidget;

pub const SCHEMA_VERSION: u32 = 1;
pub const PAGE_COUNT: usize = 3;
/// The sub-canvas design space matches the full logical canvas for the
/// project orientation: landscape 480x320, portrait 320x480. The DYNAMIC tab
/// therefore edits at the same resolution as the main editor, while the widget
/// frame on the main canvas only defines where that design is shown.
pub const BASE_LANDSCAPE_W: u32 = 480;
pub const BASE_LANDSCAPE_H: u32 = 320;
pub const BASE_PORTRAIT_W: u32 = 320;
pub const BASE_PORTRAIT_H: u32 = 480;
pub const DEFAULT_BASE_W: u32 = BASE_LANDSCAPE_W;
pub const DEFAULT_BASE_H: u32 = BASE_LANDSCAPE_H;
pub const ROTATION_MS: u64 = 30_000;

fn default_schema() -> u32 { SCHEMA_VERSION }
fn default_base_w() -> u32 { DEFAULT_BASE_W }
fn default_base_h() -> u32 { DEFAULT_BASE_H }
fn default_mode() -> String { "stretch".to_owned() }
fn empty_props() -> Value { Value::Object(serde_json::Map::new()) }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DynamicConfig {
    #[serde(default = "default_schema")]
    pub schema_version: u32,
    #[serde(default = "default_base_w")]
    pub base_width: u32,
    #[serde(default = "default_base_h")]
    pub base_height: u32,
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default)]
    pub pages: Vec<DynamicPage>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DynamicPage {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub elements: Vec<DynamicElement>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DynamicElement {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    #[serde(default = "empty_props")]
    pub props: Value,
}

/// Kinds available on the DYNAMIC sub-canvas. The list is derived from the
/// main Add widget catalogue so both surfaces stay in sync: text, image,
/// line graph and every sensor widget. Nested `dynamic` and the temporary
/// `placeholder` widget are excluded.
pub fn inner_kinds() -> Vec<SupportedWidget> {
    crate::project::supported_widgets()
        .into_iter()
        .filter(|widget| widget.kind != "dynamic" && widget.kind != "placeholder")
        .collect()
}

/// Older DYNAMIC files stored the sensor id as the element kind. They keep
/// loading and rendering; the renderer resolves them through this alias table.
const LEGACY_INNER_KINDS: &[(&str, &str)] = &[
    ("gpu.usage", "gpu0.usage"),
    ("gpu.temp", "gpu0.temp"),
    ("cpu.usage", "cpu.usage"),
    ("cpu.temp", "cpu.temp"),
    ("ram.used_pct", "ram.used_pct"),
];

fn legacy_inner_sensor(kind: &str) -> Option<&'static str> {
    LEGACY_INNER_KINDS
        .iter()
        .find(|(legacy, _)| *legacy == kind)
        .map(|(_, sensor)| *sensor)
}

/// Live sensor id for a DYNAMIC element kind, including legacy aliases.
pub fn inner_sensor_id(kind: &str) -> Option<&'static str> {
    legacy_inner_sensor(kind).or_else(|| crate::project::sensor_widget(kind))
}

/// True for every kind that can live inside a DYNAMIC page.
pub fn is_inner_kind(kind: &str) -> bool {
    matches!(kind, "text" | "image" | "linegraph") || inner_sensor_id(kind).is_some()
}

/// Text drawn for a sensor kind. `text` keeps its own literal content.
pub fn inner_placeholder(kind: &str) -> Option<String> {
    if kind == "text" {
        Some("Text".to_owned())
    } else {
        inner_sensor_id(kind).map(|sensor| format!("{{{sensor}}}"))
    }
}

/// Default properties for a new DYNAMIC element, in design units.
pub fn inner_default_props(kind: &str) -> Value {
    if kind == "text" {
        let mut props = crate::project::widget_default_props("text");
        props["size"] = serde_json::json!(16);
        props["color"] = serde_json::json!("#FFFFFF");
        props["align"] = serde_json::json!("left");
        props["valign"] = serde_json::json!("top");
        props
    } else if let Some(sensor) = inner_sensor_id(kind) {
        let mut props = crate::project::widget_default_props("text");
        props["text"] = serde_json::json!(format!("{{{sensor}}}"));
        props["sensor"] = serde_json::json!(sensor);
        props["size"] = serde_json::json!(16);
        props["color"] = serde_json::json!("#FFFFFF");
        props["align"] = serde_json::json!("left");
        props["valign"] = serde_json::json!("top");
        props
    } else {
        crate::project::widget_default_props(kind)
    }
}

/// Default box for a new DYNAMIC element. Sensor and text widgets use a text
/// row; image and chart widgets start square.
pub fn inner_default_box(kind: &str) -> (u32, u32) {
    match kind {
        "image" | "linegraph" => (120, 120),
        _ => (96, 20),
    }
}

impl Default for DynamicConfig {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            base_width: DEFAULT_BASE_W,
            base_height: DEFAULT_BASE_H,
            mode: default_mode(),
            pages: (1..=PAGE_COUNT)
                .map(|index| DynamicPage {
                    name: format!("Page {index}"),
                    elements: Vec::new(),
                })
                .collect(),
        }
    }
}

impl DynamicConfig {
    /// Guarantees exactly three pages and sane dimensions after loading an
    /// older or hand-edited file.
    pub fn normalize(&mut self) {
        self.schema_version = SCHEMA_VERSION;
        self.base_width = self.base_width.clamp(8, 480);
        self.base_height = self.base_height.clamp(8, 480);
        if !matches!(self.mode.as_str(), "stretch" | "scale") {
            self.mode = default_mode();
        }
        while self.pages.len() < PAGE_COUNT {
            self.pages.push(DynamicPage {
                name: format!("Page {}", self.pages.len() + 1),
                elements: Vec::new(),
            });
        }
        self.pages.truncate(PAGE_COUNT);
    }

    /// Fixed design-space size for the given project orientation.
    pub fn base_size(landscape: bool) -> (u32, u32) {
        if landscape {
            (BASE_LANDSCAPE_W, BASE_LANDSCAPE_H)
        } else {
            (BASE_PORTRAIT_W, BASE_PORTRAIT_H)
        }
    }

    /// Forces the design space to the orientation default and keeps every
    /// inner element inside it. Element data stays in design units; only
    /// out-of-bounds values are clamped so a hand-edited or migrated file
    /// cannot render outside the frame.
    pub fn apply_orientation(&mut self, landscape: bool) {
        let (width, height) = Self::base_size(landscape);
        self.base_width = width;
        self.base_height = height;
        for page in &mut self.pages {
            for element in &mut page.elements {
                element.w = element.w.clamp(1, width);
                element.h = element.h.clamp(1, height);
                element.x = element.x.clamp(0, (width - element.w) as i32);
                element.y = element.y.clamp(0, (height - element.h) as i32);
            }
        }
    }

    pub fn is_page_empty(&self, index: usize) -> bool {
        self.pages.get(index).map(|page| page.elements.is_empty()).unwrap_or(true)
    }

    /// Next non-empty page after `from`, wrapping. `None` when all are empty.
    pub fn next_non_empty(&self, from: usize) -> Option<usize> {
        if self.pages.iter().all(|page| page.elements.is_empty()) {
            return None;
        }
        for step in 1..=PAGE_COUNT {
            let index = (from + step) % PAGE_COUNT;
            if !self.is_page_empty(index) {
                return Some(index);
            }
        }
        None
    }

    pub fn first_non_empty(&self) -> usize {
        (0..PAGE_COUNT).find(|index| !self.is_page_empty(*index)).unwrap_or(0)
    }

    pub fn load_or_default(path: &Path) -> Self {
        let Ok(text) = fs::read_to_string(path) else { return Self::default() };
        let mut config: Self = serde_json::from_str(&text).unwrap_or_default();
        config.normalize();
        config
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|error| error.to_string())?;
        fs::write(path, text).map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_three_empty_pages() {
        let config = DynamicConfig::default();
        assert_eq!(config.pages.len(), 3);
        assert!(config.pages.iter().all(|page| page.elements.is_empty()));
        assert_eq!(config.next_non_empty(0), None);
    }

    #[test]
    fn rotation_skips_empty_pages() {
        let mut config = DynamicConfig::default();
        config.pages[0].elements.push(DynamicElement {
            id: "dyn:a".to_owned(), kind: "text".to_owned(), x: 0, y: 0,
            w: 40, h: 20, props: serde_json::json!({ "text": "A" }),
        });
        config.pages[2].elements.push(DynamicElement {
            id: "dyn:c".to_owned(), kind: "text".to_owned(), x: 0, y: 0,
            w: 40, h: 20, props: serde_json::json!({ "text": "C" }),
        });
        assert_eq!(config.next_non_empty(0), Some(2));
        assert_eq!(config.next_non_empty(2), Some(0));
        assert_eq!(config.first_non_empty(), 0);
    }

    #[test]
    fn orientation_sets_fixed_base_and_clamps_elements() {
        let mut config = DynamicConfig::default();
        config.pages[0].elements.push(DynamicElement {
            id: "dyn:a".to_owned(), kind: "text".to_owned(), x: 290, y: 10,
            w: 100, h: 20, props: serde_json::json!({ "text": "A" }),
        });
        config.apply_orientation(false);
        assert_eq!((config.base_width, config.base_height), (320, 480));
        assert_eq!(config.pages[0].elements[0].x, 220);
        assert_eq!(config.pages[0].elements[0].w, 100);
        config.apply_orientation(true);
        assert_eq!((config.base_width, config.base_height), (480, 320));
        assert_eq!(config.pages[0].elements[0].x, 220);
    }

    #[test]
    fn normalize_repairs_hand_edited_config() {
        let mut config = DynamicConfig {
            schema_version: 99,
            base_width: 0,
            base_height: 5000,
            mode: "broken".to_owned(),
            pages: Vec::new(),
        };
        config.normalize();
        assert_eq!(config.schema_version, SCHEMA_VERSION);
        assert_eq!(config.base_width, 8);
        assert_eq!(config.base_height, 480);
        assert_eq!(config.mode, "stretch");
        assert_eq!(config.pages.len(), 3);
    }

    #[test]
    fn inner_kinds_cover_the_catalogue_without_nested_dynamic() {
        let kinds: Vec<String> = inner_kinds().into_iter().map(|widget| widget.kind).collect();
        assert!(kinds.contains(&"text".to_owned()));
        assert!(kinds.contains(&"image".to_owned()));
        assert!(kinds.contains(&"linegraph".to_owned()));
        assert!(kinds.contains(&"sensor-cpu-usage".to_owned()));
        assert!(kinds.contains(&"sensor-uptime".to_owned()));
        assert!(!kinds.contains(&"dynamic".to_owned()));
        assert!(!kinds.contains(&"placeholder".to_owned()));
        assert_eq!(kinds.len(), crate::project::supported_widgets().len() - 1);
    }

    #[test]
    fn legacy_kinds_resolve_to_sensor_aliases() {
        for (legacy, sensor) in [
            ("gpu.usage", "gpu0.usage"),
            ("gpu.temp", "gpu0.temp"),
            ("cpu.usage", "cpu.usage"),
            ("cpu.temp", "cpu.temp"),
            ("ram.used_pct", "ram.used_pct"),
        ] {
            assert!(is_inner_kind(legacy), "{legacy} should still load");
            assert_eq!(inner_sensor_id(legacy), Some(sensor));
            assert_eq!(
                inner_placeholder(legacy),
                Some(format!("{{{sensor}}}"))
            );
            assert_eq!(inner_default_props(legacy)["sensor"], sensor);
        }
        assert!(!is_inner_kind("dynamic"));
        assert!(!is_inner_kind("placeholder"));
        assert_eq!(inner_sensor_id("sensor-gpu-temp"), Some("gpu0.temp"));
    }
}

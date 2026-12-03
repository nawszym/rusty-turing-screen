//! Single DYNAMIC widget model: one per project, with three editable pages.
//!
//! Coordinates of inner elements are stored in the widget's design (base)
//! space, independent of how the widget is stretched or scaled on the main
//! canvas. All six supported inner kinds render as text.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::Path;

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

/// Kinds available on the DYNAMIC sub-canvas. Every one renders as text with
/// a sensor placeholder, except `text` which uses its own literal content.
pub const INNER_KINDS: &[(&str, &str)] = &[
    ("gpu.usage", "{gpu0.usage}"),
    ("gpu.temp", "{gpu0.temp}"),
    ("cpu.usage", "{cpu.usage}"),
    ("cpu.temp", "{cpu.temp}"),
    ("ram.used_pct", "{ram.used_pct}"),
    ("text", "Text"),
];

pub fn inner_kind_title(kind: &str) -> &'static str {
    match kind {
        "gpu.usage" => "GPU %",
        "gpu.temp" => "GPU TEMP",
        "cpu.usage" => "CPU %",
        "cpu.temp" => "CPU TEMP",
        "ram.used_pct" => "MEMORY %",
        _ => "TEXT",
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
}

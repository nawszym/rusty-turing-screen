//! Recently opened projects shown on the Home page.
//!
//! Stored as JSON in the app-data folder (`recent.json`). Kept in core so the
//! logic is testable without the UI.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const MAX_RECENT: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentProject {
    pub name: String,
    /// Path to `project.json`.
    pub file: String,
    /// Opening timestamp, milliseconds since Unix epoch.
    pub opened_at: i64,
}

pub fn store_file(data_dir: &Path) -> PathBuf {
    data_dir.join("recent.json")
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

/// Windows comparison key: case-insensitive, slash-normalized.
fn file_key(file: &Path) -> String {
    let resolved = file.canonicalize().unwrap_or_else(|_| file.to_path_buf());
    resolved.to_string_lossy().replace('/', "\\").to_lowercase()
}

pub fn load(store: &Path) -> Result<Vec<RecentProject>, String> {
    if !store.exists() {
        return Ok(Vec::new());
    }
    let raw = std::fs::read_to_string(store)
        .map_err(|error| format!("cannot read {}: {error}", store.display()))?;
    let raw = raw.trim_start_matches('\u{feff}');
    if raw.trim().is_empty() {
        return Ok(Vec::new());
    }

    let value: serde_json::Value = serde_json::from_str(raw)
        .map_err(|error| format!("invalid recent projects file {}: {error}", store.display()))?;
    let entries = match value {
        serde_json::Value::Array(items) => items,
        serde_json::Value::Object(mut map) => {
            if let Some(serde_json::Value::Array(items)) = map.remove("value") {
                items
            } else if map.contains_key("name") && map.contains_key("file") {
                vec![serde_json::Value::Object(map)]
            } else {
                return Err(format!("invalid recent projects file {}", store.display()));
            }
        }
        _ => return Err(format!("invalid recent projects file {}", store.display())),
    };

    entries
        .into_iter()
        .map(|item| {
            serde_json::from_value(item)
                .map_err(|error| format!("invalid recent project entry: {error}"))
        })
        .collect()
}

fn write(store: &Path, items: &[RecentProject]) -> Result<(), String> {
    if let Some(parent) = store.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    let raw = serde_json::to_string_pretty(items)
        .map_err(|error| format!("cannot serialize recent projects: {error}"))?;
    std::fs::write(store, format!("{raw}\n"))
        .map_err(|error| format!("cannot write {}: {error}", store.display()))
}

pub fn record(store: &Path, file: &Path, name: &str) -> Result<Vec<RecentProject>, String> {
    let key = file_key(file);
    let mut items = load(store)?;
    items.retain(|item| file_key(Path::new(&item.file)) != key);
    items.insert(0, RecentProject {
        name: name.to_owned(),
        file: file.to_string_lossy().into_owned(),
        opened_at: now_millis(),
    });
    items.truncate(MAX_RECENT);
    write(store, &items)?;
    Ok(items)
}

pub fn remove(store: &Path, file: &Path) -> Result<Vec<RecentProject>, String> {
    let key = file_key(file);
    let mut items = load(store)?;
    items.retain(|item| file_key(Path::new(&item.file)) != key);
    write(store, &items)?;
    Ok(items)
}

pub fn clear(store: &Path) -> Result<Vec<RecentProject>, String> {
    write(store, &[])?;
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rts-recent-{}-{label}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        store_file(&dir)
    }

    #[test]
    fn missing_store_is_empty() {
        let store = temp_store("missing");
        assert!(load(&store).unwrap().is_empty());
    }

    #[test]
    fn record_and_clear() {
        let store = temp_store("record");
        let file = Path::new("C:\\projects\\Demo\\project.json");
        record(&store, file, "Demo").unwrap();
        let items = load(&store).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "Demo");
        clear(&store).unwrap();
        assert!(load(&store).unwrap().is_empty());
        std::fs::remove_dir_all(store.parent().unwrap()).ok();
    }

    #[test]
    fn accepts_utf8_bom() {
        let store = temp_store("bom");
        record(&store, Path::new("C:\\p\\bom\\project.json"), "BOM").unwrap();
        let raw = std::fs::read_to_string(&store).unwrap();
        std::fs::write(&store, format!("\u{feff}{raw}")).unwrap();
        assert_eq!(load(&store).unwrap()[0].name, "BOM");
        std::fs::remove_dir_all(store.parent().unwrap()).ok();
    }
}

//! Shared font assets, mirroring Rusty-Watch's font store.
//!
//! Installed fonts live in `%APPDATA%\RustyTuring\Fonts`. The bundled default
//! is `NotoSans-Regular.ttf` — the same file Rusty-Watch uses for the watch
//! system font — displayed simply by its font name (e.g. "Noto Sans").

use serde::Serialize;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const FONT_DIR: &str = "Fonts";
pub const DEFAULT_FONT_FILE: &str = "NotoSans-Regular.ttf";

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FontAsset {
    pub file: String,
    /// Family name read from the TTF `name` table (ID 1), e.g. "Noto Sans".
    pub family: String,
    /// The bundled default font cannot be removed.
    pub is_default: bool,
}

pub fn fonts_dir(app_data_root: &Path) -> PathBuf {
    app_data_root.join(FONT_DIR)
}

pub fn is_default(file: &str) -> bool {
    file.eq_ignore_ascii_case(DEFAULT_FONT_FILE)
}

pub fn ensure_default(app_data_root: &Path, bundled_dir: &Path) -> Result<(), String> {
    let directory = fonts_dir(app_data_root);
    fs::create_dir_all(&directory)
        .map_err(|error| format!("cannot create font directory: {error}"))?;
    let target = directory.join(DEFAULT_FONT_FILE);
    if target.exists() {
        return Ok(());
    }
    let source = bundled_dir.join(DEFAULT_FONT_FILE);
    fs::copy(&source, &target)
        .map_err(|error| format!("cannot copy default font from {}: {error}", source.display()))?;
    Ok(())
}

pub fn list(app_data_root: &Path) -> Result<Vec<FontAsset>, String> {
    let directory = fonts_dir(app_data_root);
    let entries = match fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("cannot read font directory: {error}")),
    };

    let mut result = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read font: {error}"))?;
        let path = entry.path();
        if !path.is_file() || !is_ttf(&path) {
            continue;
        }
        let file = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_owned();
        let family = read_family_name(&path).unwrap_or_else(|_| {
            Path::new(&file)
                .file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or(&file)
                .to_owned()
        });
        let default = is_default(&file);
        result.push(FontAsset { file, family, is_default: default });
    }

    result.sort_by(|a, b| {
        b.is_default.cmp(&a.is_default)
            .then_with(|| a.family.to_lowercase().cmp(&b.family.to_lowercase()))
    });
    Ok(result)
}

pub fn add(app_data_root: &Path, source: &Path) -> Result<FontAsset, String> {
    if !source.is_file() {
        return Err(format!("file does not exist: {}", source.display()));
    }
    if !is_ttf(source) {
        return Err("font must be a .ttf file".to_owned());
    }
    let family = read_family_name(source)
        .map_err(|error| format!("invalid TTF file: {error}"))?;
    let name = source
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("font.ttf");
    let file = sanitize_file_name(name);
    if is_default(&file) {
        return Err("the default font cannot be replaced".to_owned());
    }

    let directory = fonts_dir(app_data_root);
    fs::create_dir_all(&directory)
        .map_err(|error| format!("cannot create font directory: {error}"))?;
    let target = directory.join(&file);
    if target.exists() {
        return Err(format!("font {file} is already installed"));
    }
    fs::copy(source, &target).map_err(|error| format!("cannot copy font: {error}"))?;
    Ok(FontAsset { file, family, is_default: false })
}

pub fn remove(app_data_root: &Path, file: &str) -> Result<(), String> {
    if is_default(file) {
        return Err("the default font cannot be removed".to_owned());
    }
    if file.contains('/') || file.contains('\\') || file.contains("..") || !is_ttf(Path::new(file)) {
        return Err("invalid font file name".to_owned());
    }
    let path = fonts_dir(app_data_root).join(file);
    fs::remove_file(&path).map_err(|error| format!("cannot remove font: {error}"))
}

fn is_ttf(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.eq_ignore_ascii_case("ttf"))
        .unwrap_or(false)
}

fn sanitize_file_name(name: &str) -> String {
    let safe_input = name.replace(['/', '\\'], "_");
    let stem = Path::new(&safe_input)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("font");
    let mut safe: String = stem
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric()
                || character == ' '
                || character == '-'
                || character == '_'
                || character == '.'
            {
                character
            } else {
                '_'
            }
        })
        .collect();
    if safe.trim_matches('.').trim().is_empty() {
        safe = "font".to_owned();
    }
    safe.truncate(80);
    safe.push_str(".ttf");
    safe
}

fn read_family_name(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    parse_family_name(&bytes)
}

/// Reads the `name` table's family name (name ID 1) from a TTF file.
fn parse_family_name(bytes: &[u8]) -> Result<String, String> {
    if bytes.len() < 12 {
        return Err("file too short".to_owned());
    }
    let num_tables = u16::from_be_bytes([bytes[4], bytes[5]]) as usize;
    let mut name_table = None;
    for index in 0..num_tables {
        let offset = 12 + index * 16;
        if offset + 16 > bytes.len() {
            break;
        }
        if &bytes[offset..offset + 4] == b"name" {
            let start = u32::from_be_bytes([
                bytes[offset + 8], bytes[offset + 9], bytes[offset + 10], bytes[offset + 11],
            ]) as usize;
            let length = u32::from_be_bytes([
                bytes[offset + 12], bytes[offset + 13], bytes[offset + 14], bytes[offset + 15],
            ]) as usize;
            if start.checked_add(length).map(|end| end <= bytes.len()).unwrap_or(false) {
                name_table = Some(&bytes[start..start + length]);
            }
            break;
        }
    }

    let table = name_table.ok_or_else(|| "missing 'name' table".to_owned())?;
    if table.len() < 6 {
        return Err("corrupt 'name' table".to_owned());
    }
    let count = u16::from_be_bytes([table[2], table[3]]) as usize;
    let string_offset = u16::from_be_bytes([table[4], table[5]]) as usize;
    let mut fallback = None;
    for index in 0..count {
        let offset = 6 + index * 12;
        if offset + 12 > table.len() {
            break;
        }
        let platform = u16::from_be_bytes([table[offset], table[offset + 1]]);
        let name_id = u16::from_be_bytes([table[offset + 6], table[offset + 7]]);
        if name_id != 1 {
            continue;
        }
        let length = u16::from_be_bytes([table[offset + 8], table[offset + 9]]) as usize;
        let relative = u16::from_be_bytes([table[offset + 10], table[offset + 11]]) as usize;
        let start = string_offset + relative;
        if start.checked_add(length).map(|end| end > table.len()).unwrap_or(true) {
            continue;
        }
        let raw = &table[start..start + length];
        let decoded = if platform == 3 {
            let units: Vec<u16> = raw
                .chunks_exact(2)
                .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
                .collect();
            String::from_utf16_lossy(&units)
        } else {
            String::from_utf8_lossy(raw).into_owned()
        };
        let trimmed = decoded.trim().to_owned();
        if trimmed.is_empty() {
            continue;
        }
        if platform == 3 && !trimmed.is_ascii() {
            return Ok(trimmed);
        }
        if fallback.is_none() {
            fallback = Some(trimmed);
        }
    }
    fallback.ok_or_else(|| "no family name in TTF".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_font_is_seeded_and_listed() {
        let root = std::env::temp_dir().join(format!("rts-fonts-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let bundled = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../native/RustyTuringScreen/Assets/Fonts");
        ensure_default(&root, &bundled).unwrap();
        let fonts = list(&root).unwrap();
        assert_eq!(fonts.len(), 1);
        assert!(fonts[0].is_default);
        assert_eq!(fonts[0].file, DEFAULT_FONT_FILE);
        assert!(fonts[0].family.to_lowercase().contains("noto"));
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn default_font_cannot_be_removed() {
        assert!(remove(Path::new("unused"), DEFAULT_FONT_FILE).is_err());
    }
}

//! Shared image assets for the editor's image widget.
//!
//! Images live in `%APPDATA%\RustyTuring\Images` and are referenced by file
//! name from a project's `props.path`. The renderer resolves them against the
//! `Images` subfolder of the app-data root. Only PNG/JPEG are supported by the
//! `image` crate features enabled in this workspace.

use serde::Serialize;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const IMAGE_DIR: &str = "Images";

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImageAsset {
    pub file: String,
    pub width: u32,
    pub height: u32,
}

pub fn images_dir(app_data_root: &Path) -> PathBuf {
    app_data_root.join(IMAGE_DIR)
}

pub fn ensure_dir(app_data_root: &Path) -> Result<(), String> {
    fs::create_dir_all(images_dir(app_data_root))
        .map_err(|error| format!("cannot create image directory: {error}"))
}

pub fn list(app_data_root: &Path) -> Result<Vec<ImageAsset>, String> {
    let entries = match fs::read_dir(images_dir(app_data_root)) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("cannot read image directory: {error}")),
    };

    let mut result = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read image: {error}"))?;
        let path = entry.path();
        if !path.is_file() || !is_supported(&path) {
            continue;
        }
        let file = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_owned();
        let (width, height) = image::image_dimensions(&path)
            .map_err(|error| format!("cannot read {file}: {error}"))?;
        result.push(ImageAsset { file, width, height });
    }
    result.sort_by(|a, b| a.file.to_lowercase().cmp(&b.file.to_lowercase()));
    Ok(result)
}

pub fn add(app_data_root: &Path, source: &Path) -> Result<ImageAsset, String> {
    if !source.is_file() {
        return Err(format!("file does not exist: {}", source.display()));
    }
    if !is_supported(source) {
        return Err("image must be a .png, .jpg or .jpeg file".to_owned());
    }
    let (width, height) = image::image_dimensions(source)
        .map_err(|error| format!("invalid image: {error}"))?;
    let file = sanitize_file_name(
        source.file_name().and_then(|name| name.to_str()).unwrap_or("image.png"),
    );
    fs::create_dir_all(images_dir(app_data_root))
        .map_err(|error| format!("cannot create image directory: {error}"))?;
    let target = images_dir(app_data_root).join(&file);
    if target.exists() {
        return Err(format!("image {file} is already installed"));
    }
    fs::copy(source, &target).map_err(|error| format!("cannot copy image: {error}"))?;
    Ok(ImageAsset { file, width, height })
}

pub fn remove(app_data_root: &Path, file: &str) -> Result<(), String> {
    if file.contains('/') || file.contains('\\') || file.contains("..") || !is_supported(Path::new(file)) {
        return Err("invalid image file name".to_owned());
    }
    fs::remove_file(images_dir(app_data_root).join(file))
        .map_err(|error| format!("cannot remove image: {error}"))
}

fn is_supported(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| {
            extension.eq_ignore_ascii_case("png")
                || extension.eq_ignore_ascii_case("jpg")
                || extension.eq_ignore_ascii_case("jpeg")
        })
        .unwrap_or(false)
}

fn sanitize_file_name(name: &str) -> String {
    let safe_input = name.replace(['/', '\\'], "_");
    let stem = Path::new(&safe_input)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("image");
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
        safe = "image".to_owned();
    }
    safe.truncate(80);
    safe.push_str(".png");
    safe
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supported_extensions() {
        assert!(is_supported(Path::new("a.png")));
        assert!(is_supported(Path::new("a.JPG")));
        assert!(!is_supported(Path::new("a.gif")));
        assert!(!is_supported(Path::new("a.exe")));
    }

    #[test]
    fn file_names_are_sanitized() {
        assert_eq!(sanitize_file_name("my image.png"), "my image.png");
        assert_eq!(sanitize_file_name("../evil/jpg"), "image.png");
        assert_eq!(sanitize_file_name("..."), "image.png");
    }

    #[test]
    fn empty_store_lists_nothing() {
        let root = std::env::temp_dir().join(format!("rts-images-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        assert!(list(&root).unwrap().is_empty());
        fs::remove_dir_all(&root).ok();
    }
}

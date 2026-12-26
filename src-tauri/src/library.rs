use serde::Serialize;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageInfo {
    pub path: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
}

fn is_supported(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    match ext.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" | "png" | "webp" | "bmp" => true,
        // macOS can show these natively; Windows cannot.
        "heic" | "heif" | "tif" | "tiff" => cfg!(target_os = "macos"),
        _ => false,
    }
}

/// Walks the folders and reads each image's size from its header only,
/// so scanning a folder of 4K files stays fast and light.
pub fn scan(folders: &[PathBuf]) -> Vec<ImageInfo> {
    let mut images: Vec<ImageInfo> = folders
        .iter()
        .flat_map(|folder| WalkDir::new(folder).follow_links(false).into_iter())
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file() && is_supported(entry.path()))
        .filter_map(|entry| {
            let path = entry.path();
            let size = imagesize::size(path).ok()?;
            Some(ImageInfo {
                path: path.to_string_lossy().into_owned(),
                name: entry.file_name().to_string_lossy().into_owned(),
                width: size.width as u32,
                height: size.height as u32,
            })
        })
        .collect();
    images.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    images.dedup_by(|a, b| a.path == b.path);
    images
}

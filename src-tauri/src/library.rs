use serde::Serialize;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    Image,
    Video,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaInfo {
    pub path: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub kind: MediaKind,
}

pub fn kind_of(path: &Path) -> Option<MediaKind> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" | "png" | "webp" | "bmp" => Some(MediaKind::Image),
        // macOS can show these natively; Windows cannot.
        "heic" | "heif" | "tif" | "tiff" if cfg!(target_os = "macos") => Some(MediaKind::Image),
        "mp4" | "m4v" | "mov" => Some(MediaKind::Video),
        // WebView2 (Chromium) plays WebM; AVFoundation does not.
        "webm" if cfg!(windows) => Some(MediaKind::Video),
        _ => None,
    }
}

fn read_info(path: &Path, name: String) -> Option<MediaInfo> {
    let kind = kind_of(path)?;
    let (width, height) = match kind {
        MediaKind::Image => {
            let size = imagesize::size(path).ok()?;
            (size.width as u32, size.height as u32)
        }
        // Unknown size is fine for video: it still plays, it just gets no badge.
        MediaKind::Video => crate::mp4::video_size(path).unwrap_or((0, 0)),
    };
    Some(MediaInfo {
        path: path.to_string_lossy().into_owned(),
        name,
        width,
        height,
        kind,
    })
}

/// Walks the folders and reads each file's size from its header only,
/// so scanning a folder of 4K images or videos stays fast and light.
pub fn scan(folders: &[PathBuf]) -> Vec<MediaInfo> {
    let mut items: Vec<MediaInfo> = folders
        .iter()
        .flat_map(|folder| WalkDir::new(folder).follow_links(false).into_iter())
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .filter_map(|entry| {
            read_info(entry.path(), entry.file_name().to_string_lossy().into_owned())
        })
        .collect();
    items.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    items.dedup_by(|a, b| a.path == b.path);
    items
}

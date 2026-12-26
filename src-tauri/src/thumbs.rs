use image::codecs::jpeg::JpegEncoder;
use image::ImageReader;
use std::collections::hash_map::DefaultHasher;
use std::fs::{self, File};
use std::hash::{Hash, Hasher};
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use crate::library::{kind_of, MediaKind};
use crate::platform;

const THUMB_WIDTH: u32 = 480;
const THUMB_HEIGHT: u32 = 300;

/// Cache file name that changes whenever the source file changes.
fn cache_path(cache_dir: &Path, src: &Path, prefix: &str) -> Result<PathBuf, String> {
    let meta = fs::metadata(src).map_err(|e| e.to_string())?;
    let mut hasher = DefaultHasher::new();
    src.hash(&mut hasher);
    meta.len().hash(&mut hasher);
    meta.modified().ok().hash(&mut hasher);
    Ok(cache_dir.join(format!("{prefix}{:016x}.jpg", hasher.finish())))
}

fn write_jpeg(img: &image::RgbImage, out: &Path, quality: u8) -> Result<(), String> {
    let tmp = out.with_extension("tmp");
    {
        let file = File::create(&tmp).map_err(|e| e.to_string())?;
        JpegEncoder::new_with_quality(BufWriter::new(file), quality)
            .encode_image(img)
            .map_err(|e| e.to_string())?;
    }
    fs::rename(&tmp, out).map_err(|e| e.to_string())
}

/// Returns a small cached JPEG for `src` (an image or a video), creating it
/// on first request. The UI only ever loads these, never the 4K originals.
pub fn thumbnail(cache_dir: &Path, src: &Path) -> Result<PathBuf, String> {
    let kind = kind_of(src);
    // "v2": older video thumbnails could be an all-black opening frame.
    let prefix = if kind == Some(MediaKind::Video) { "v2-" } else { "" };
    let out = cache_path(cache_dir, src, prefix)?;
    if out.exists() {
        return Ok(out);
    }
    let thumb = match kind {
        Some(MediaKind::Video) => platform::video_frame(src, THUMB_WIDTH, THUMB_HEIGHT)?,
        _ => ImageReader::open(src)
            .map_err(|e| e.to_string())?
            .with_guessed_format()
            .map_err(|e| e.to_string())?
            .decode()
            .map_err(|e| e.to_string())?
            .thumbnail(THUMB_WIDTH, THUMB_HEIGHT)
            .to_rgb8(),
    };
    write_jpeg(&thumb, &out, 80)?;
    Ok(out)
}

/// A full-size still of a video, used as the regular desktop picture while
/// the video plays, so Mission Control, Space switches and the login screen
/// match the live wallpaper.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn video_poster(cache_dir: &Path, src: &Path) -> Result<PathBuf, String> {
    let out = cache_path(cache_dir, src, "poster-")?;
    if !out.exists() {
        write_jpeg(&platform::video_frame(src, 7680, 4320)?, &out, 92)?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library;

    #[test]
    fn scans_4k_image_and_makes_small_cached_thumbnail() {
        let root = std::env::temp_dir().join(format!("wallx-test-{}", std::process::id()));
        let lib = root.join("lib");
        let cache = root.join("cache");
        fs::create_dir_all(&lib).unwrap();
        fs::create_dir_all(&cache).unwrap();

        let src = lib.join("uhd.png");
        image::RgbImage::from_fn(3840, 2160, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 128]))
            .save(&src)
            .unwrap();
        fs::write(lib.join("notes.txt"), "not an image").unwrap();

        let items = library::scan(&[lib.clone()]);
        assert_eq!(items.len(), 1);
        assert_eq!((items[0].width, items[0].height), (3840, 2160));

        let thumb = thumbnail(&cache, &src).unwrap();
        let (w, h) = image::image_dimensions(&thumb).unwrap();
        assert!(w <= THUMB_WIDTH && h <= THUMB_HEIGHT, "thumb is {w}x{h}");
        // Second call is served from the cache.
        assert_eq!(thumbnail(&cache, &src).unwrap(), thumb);

        fs::remove_dir_all(&root).unwrap();
    }
}

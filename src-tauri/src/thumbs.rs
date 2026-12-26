use image::codecs::jpeg::JpegEncoder;
use image::ImageReader;
use std::collections::hash_map::DefaultHasher;
use std::fs::{self, File};
use std::hash::{Hash, Hasher};
use std::io::BufWriter;
use std::path::{Path, PathBuf};

const THUMB_WIDTH: u32 = 480;
const THUMB_HEIGHT: u32 = 300;

/// Returns a small cached JPEG for `src`, creating it on first request.
/// The UI only ever loads these, never the full 4K originals.
pub fn thumbnail(cache_dir: &Path, src: &Path) -> Result<PathBuf, String> {
    let meta = fs::metadata(src).map_err(|e| e.to_string())?;
    let mut hasher = DefaultHasher::new();
    src.hash(&mut hasher);
    meta.len().hash(&mut hasher);
    meta.modified().ok().hash(&mut hasher);
    let out = cache_dir.join(format!("{:016x}.jpg", hasher.finish()));
    if out.exists() {
        return Ok(out);
    }

    let img = ImageReader::open(src)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())?;
    let thumb = img.thumbnail(THUMB_WIDTH, THUMB_HEIGHT).to_rgb8();

    let tmp = out.with_extension("tmp");
    {
        let file = File::create(&tmp).map_err(|e| e.to_string())?;
        JpegEncoder::new_with_quality(BufWriter::new(file), 80)
            .encode_image(&thumb)
            .map_err(|e| e.to_string())?;
    }
    fs::rename(&tmp, &out).map_err(|e| e.to_string())?;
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

        let images = library::scan(&[lib.clone()]);
        assert_eq!(images.len(), 1);
        assert_eq!((images[0].width, images[0].height), (3840, 2160));

        let thumb = thumbnail(&cache, &src).unwrap();
        let (w, h) = image::image_dimensions(&thumb).unwrap();
        assert!(w <= THUMB_WIDTH && h <= THUMB_HEIGHT, "thumb is {w}x{h}");
        // Second call is served from the cache.
        assert_eq!(thumbnail(&cache, &src).unwrap(), thumb);

        fs::remove_dir_all(&root).unwrap();
    }
}

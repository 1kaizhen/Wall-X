//! Reads a video's frame size from its MP4 / QuickTime header boxes.
//! Only box headers and the small `tkhd`/`hdlr` boxes are read: the
//! (often huge) media data is skipped, so this takes microseconds.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

struct BoxHeader {
    kind: [u8; 4],
    body: u64,
    end: u64,
}

fn children(file: &mut File, start: u64, end: u64) -> Vec<BoxHeader> {
    let mut boxes = Vec::new();
    let mut pos = start;
    while pos + 8 <= end {
        let mut head = [0u8; 8];
        if file.seek(SeekFrom::Start(pos)).is_err() || file.read_exact(&mut head).is_err() {
            break;
        }
        let size32 = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as u64;
        let kind = [head[4], head[5], head[6], head[7]];
        let (size, header_len) = match size32 {
            0 => (end - pos, 8),
            1 => {
                let mut large = [0u8; 8];
                if file.read_exact(&mut large).is_err() {
                    break;
                }
                (u64::from_be_bytes(large), 16)
            }
            n => (n, 8),
        };
        if size < header_len || pos + size > end {
            break;
        }
        boxes.push(BoxHeader {
            kind,
            body: pos + header_len,
            end: pos + size,
        });
        pos += size;
    }
    boxes
}

fn find(file: &mut File, start: u64, end: u64, kind: &[u8; 4]) -> Option<BoxHeader> {
    children(file, start, end).into_iter().find(|b| &b.kind == kind)
}

fn read_at(file: &mut File, pos: u64, buf: &mut [u8]) -> Option<()> {
    file.seek(SeekFrom::Start(pos)).ok()?;
    file.read_exact(buf).ok()
}

/// Width and height of the first video track, if the file has one.
pub fn video_size(path: &Path) -> Option<(u32, u32)> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let moov = find(&mut file, 0, len, b"moov")?;

    for trak in children(&mut file, moov.body, moov.end)
        .into_iter()
        .filter(|b| &b.kind == b"trak")
    {
        // Skip audio and other non-video tracks.
        let mdia = find(&mut file, trak.body, trak.end, b"mdia")?;
        let hdlr = find(&mut file, mdia.body, mdia.end, b"hdlr")?;
        let mut handler = [0u8; 4];
        read_at(&mut file, hdlr.body + 8, &mut handler)?;
        if &handler != b"vide" {
            continue;
        }

        let tkhd = find(&mut file, trak.body, trak.end, b"tkhd")?;
        let mut version = [0u8; 1];
        read_at(&mut file, tkhd.body, &mut version)?;
        // Width/height are 16.16 fixed-point at the end of the box.
        let offset = if version[0] == 1 { 88 } else { 76 };
        let mut dims = [0u8; 8];
        read_at(&mut file, tkhd.body + offset, &mut dims)?;
        let width = u32::from_be_bytes([dims[0], dims[1], dims[2], dims[3]]) >> 16;
        let height = u32::from_be_bytes([dims[4], dims[5], dims[6], dims[7]]) >> 16;
        if width > 0 && height > 0 {
            return Some((width, height));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mp4_box(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(body);
        out
    }

    fn track(handler: &[u8; 4], width: u32, height: u32) -> Vec<u8> {
        let mut tkhd = vec![0u8; 76]; // version 0 header fields
        tkhd.extend_from_slice(&(width << 16).to_be_bytes());
        tkhd.extend_from_slice(&(height << 16).to_be_bytes());
        let mut hdlr = vec![0u8; 8];
        hdlr.extend_from_slice(handler);
        hdlr.extend_from_slice(&[0u8; 12]);
        let mdia = mp4_box(b"mdia", &mp4_box(b"hdlr", &hdlr));
        mp4_box(b"trak", &[mp4_box(b"tkhd", &tkhd), mdia].concat())
    }

    #[test]
    fn reads_video_track_size_and_skips_audio() {
        let moov = mp4_box(
            b"moov",
            &[track(b"soun", 0, 0), track(b"vide", 3840, 2160)].concat(),
        );
        let file = [mp4_box(b"ftyp", b"isom"), mp4_box(b"mdat", &[0u8; 64]), moov].concat();
        let path = std::env::temp_dir().join(format!("wallx-mp4-{}.mp4", std::process::id()));
        std::fs::write(&path, file).unwrap();
        assert_eq!(video_size(&path), Some((3840, 2160)));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn non_video_file_has_no_size() {
        let path = std::env::temp_dir().join(format!("wallx-junk-{}.mp4", std::process::id()));
        std::fs::write(&path, b"definitely not an mp4").unwrap();
        assert_eq!(video_size(&path), None);
        std::fs::remove_file(path).unwrap();
    }

    /// Optional check against a real file: WALLX_SAMPLE_VIDEO=/path/to.mp4 cargo test
    #[test]
    fn reads_real_sample_if_given() {
        let Ok(sample) = std::env::var("WALLX_SAMPLE_VIDEO") else { return };
        let size = video_size(Path::new(&sample));
        println!("{sample}: {size:?}");
        assert!(size.is_some());
        #[cfg(target_os = "macos")]
        {
            let frame = crate::platform::video_frame(Path::new(&sample), 480, 300).unwrap();
            println!("frame: {}x{}", frame.width(), frame.height());
            assert!(frame.width() <= 480 && frame.height() <= 300 && frame.width() > 0);
        }
    }
}

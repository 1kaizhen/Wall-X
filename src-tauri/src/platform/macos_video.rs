//! Live (video) wallpaper on macOS.
//!
//! One borderless window per display sits at the desktop level: above the
//! desktop picture, below the icons, on every Space, ignoring the mouse.
//! Displays showing the same video share one AVQueuePlayer, so each video is
//! decoded once (by the hardware decoder) however many displays show it.

use super::macos::{on_main, screen_id};
use super::{LiveStatus, Target};
use crate::config::FitMode;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AllocAnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBackingStoreType, NSBitmapImageFileType, NSBitmapImageRep, NSBitmapImageRepPropertyKey,
    NSColor, NSScreen, NSWindow, NSWindowCollectionBehavior, NSWindowOcclusionState,
    NSWindowStyleMask,
};
use objc2_av_foundation::{
    AVAssetImageGenerator, AVLayerVideoGravityResize, AVLayerVideoGravityResizeAspect,
    AVLayerVideoGravityResizeAspectFill, AVPlayerItem, AVPlayerLayer, AVPlayerLooper,
    AVQueuePlayer, AVURLAsset,
};
use objc2_core_foundation::CGSize;
use objc2_core_graphics::{CGWindowLevelForKey, CGWindowLevelKey};
use objc2_core_media::CMTime;
use objc2_foundation::{NSDictionary, NSString, NSURL};
use objc2_quartz_core::CAAutoresizingMask;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use tauri::AppHandle;

struct Playing {
    path: PathBuf,
    player: Retained<AVQueuePlayer>,
    _looper: Retained<AVPlayerLooper>,
}

struct LiveScreen {
    target: Target,
    fit: FitMode,
    window: Retained<NSWindow>,
    video: Rc<Playing>,
}

thread_local! {
    // Only ever touched on the main thread.
    static LIVE: RefCell<Vec<LiveScreen>> = const { RefCell::new(Vec::new()) };
}

fn file_url(path: &Path) -> Result<Retained<NSURL>, String> {
    let path = path.to_str().ok_or("Path is not valid UTF-8")?;
    Ok(NSURL::fileURLWithPath(&NSString::from_str(path)))
}

pub fn play(app: &AppHandle, targets: &[Target], fit: FitMode) -> Result<(), String> {
    let targets = targets.to_vec();
    on_main(app, move |mtm| {
        // Displays whose video did not change keep playing without a restart.
        let (mut screens, stale): (Vec<_>, Vec<_>) = LIVE
            .take()
            .into_iter()
            .partition(|s| s.fit == fit && targets.contains(&s.target));
        let result = targets.into_iter().try_for_each(|target| {
            if !screens.iter().any(|s| s.target == target) {
                if let Some(screen) = unsafe { open(mtm, target, fit, &screens)? } {
                    screens.push(screen);
                }
            }
            Ok(())
        });
        // Close the old windows last, so the desktop never shows in between.
        close(stale);
        if result.is_err() {
            close(screens);
            return result;
        }
        for screen in &screens {
            unsafe { screen.video.player.play() };
        }
        LIVE.set(screens);
        Ok(())
    })?
}

unsafe fn load(mtm: MainThreadMarker, path: &Path) -> Result<Playing, String> {
    let item = AVPlayerItem::playerItemWithURL(&*file_url(path)?, mtm);
    let player = AVQueuePlayer::new(mtm);
    // AVPlayerLooper gives gap-free looping, unlike seeking back at the end.
    let looper = AVPlayerLooper::playerLooperWithPlayer_templateItem(&player, &item);
    player.setMuted(true);
    // A wallpaper must never keep the display awake.
    player.setPreventsDisplaySleepDuringVideoPlayback(false);
    Ok(Playing {
        path: path.to_path_buf(),
        player,
        _looper: looper,
    })
}

/// Opens the window for one display. `None` if it was just unplugged.
unsafe fn open(
    mtm: MainThreadMarker,
    target: Target,
    fit: FitMode,
    others: &[LiveScreen],
) -> Result<Option<LiveScreen>, String> {
    let screens = NSScreen::screens(mtm);
    let Some(screen) = screens.iter().find(|s| screen_id(s) == target.display.id) else {
        return Ok(None);
    };
    let video = match others.iter().find(|s| s.video.path == target.path) {
        Some(other) => other.video.clone(),
        None => Rc::new(load(mtm, &target.path)?),
    };
    let gravity = match fit {
        FitMode::Fill => AVLayerVideoGravityResizeAspectFill,
        FitMode::Fit | FitMode::Center => AVLayerVideoGravityResizeAspect,
        FitMode::Stretch => AVLayerVideoGravityResize,
    }
    .ok_or("AVFoundation is unavailable")?;

    let window = NSWindow::initWithContentRect_styleMask_backing_defer(
        NSWindow::alloc(mtm),
        screen.frame(),
        NSWindowStyleMask::Borderless,
        NSBackingStoreType::Buffered,
        false,
    );
    window.setReleasedWhenClosed(false);
    window.setLevel(CGWindowLevelForKey(CGWindowLevelKey::DesktopWindowLevelKey) as isize);
    window.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    window.setIgnoresMouseEvents(true);
    // "Hide Wall-X" hides its window, not the wallpaper.
    window.setCanHide(false);
    window.setHasShadow(false);
    window.setBackgroundColor(Some(&NSColor::blackColor()));

    let view = window.contentView().ok_or("Window has no content view")?;
    view.setWantsLayer(true);
    let host = view.layer().ok_or("View has no layer")?;
    let layer = AVPlayerLayer::playerLayerWithPlayer(Some(&video.player));
    layer.setVideoGravity(gravity);
    // Render at the display's real pixel density (2x on Retina), not 1x.
    layer.setContentsScale(screen.backingScaleFactor());
    layer.setFrame(view.bounds());
    layer.setAutoresizingMask(
        CAAutoresizingMask::LayerWidthSizable | CAAutoresizingMask::LayerHeightSizable,
    );
    host.addSublayer(&layer);
    window.orderFront(None);

    Ok(Some(LiveScreen {
        target,
        fit,
        window,
        video,
    }))
}

/// A video stops for good once the last display showing it is gone.
fn close(screens: Vec<LiveScreen>) {
    for screen in screens {
        if Rc::strong_count(&screen.video) == 1 {
            unsafe { screen.video.player.pause() };
        }
        screen.window.orderOut(None);
        screen.window.close();
    }
}

pub fn stop(app: &AppHandle) {
    let _ = on_main(app, |_| close(LIVE.take()));
}

pub fn set_paused(app: &AppHandle, paused: bool) {
    let _ = on_main(app, move |_| {
        LIVE.with_borrow(|screens| {
            for screen in screens {
                unsafe {
                    if paused {
                        screen.video.player.pause()
                    } else {
                        screen.video.player.play()
                    }
                }
            }
        })
    });
}

/// Cheap check run every couple of seconds while a video plays:
/// is any of it visible?
pub fn poll(app: &AppHandle) -> LiveStatus {
    on_main(app, |_| {
        LIVE.with_borrow(|screens| LiveStatus {
            active: !screens.is_empty(),
            // Hidden by full-screen apps, maximised windows, the lock screen
            // or a sleeping display.
            covered: !screens
                .iter()
                .any(|s| s.window.occlusionState().contains(NSWindowOcclusionState::Visible)),
        })
    })
    .unwrap_or_default()
}

/// Average brightness of a picture, 0 to 255, from a sample of its pixels.
fn brightness(img: &image::RgbImage) -> u64 {
    let (mut sum, mut count) = (0u64, 0u64);
    for p in img.pixels().step_by(97) {
        sum += p.0.iter().map(|c| u64::from(*c)).sum::<u64>() / 3;
        count += 1;
    }
    sum / count.max(1)
}

/// One frame from the video, scaled to fit `max_w` x `max_h`. Looks further in when the
/// video opens on black, and settles for the brightest frame it saw.
pub fn video_frame(path: &Path, max_w: u32, max_h: u32) -> Result<image::RgbImage, String> {
    unsafe {
        let url = file_url(path)?;
        let asset = AVURLAsset::URLAssetWithURL_options(&url, None);
        let generator = AVAssetImageGenerator::assetImageGeneratorWithAsset(&asset);
        generator.setAppliesPreferredTrackTransform(true);
        generator.setMaximumSize(CGSize::new(f64::from(max_w), f64::from(max_h)));
        let mut best: Option<(u64, image::RgbImage)> = None;
        for seconds in [0.5, 2.0, 5.0, 10.0] {
            let frame = match frame_at(&generator, seconds) {
                Ok(frame) => frame,
                // Past the end of a short video.
                Err(_) if best.is_some() => break,
                Err(err) => return Err(err),
            };
            let light = brightness(&frame);
            if best.as_ref().is_none_or(|(most, _)| light > *most) {
                best = Some((light, frame));
            }
            if light >= 16 {
                break;
            }
        }
        best.map(|(_, frame)| frame).ok_or_else(|| "The video has no frames".into())
    }
}

fn frame_at(generator: &AVAssetImageGenerator, seconds: f64) -> Result<image::RgbImage, String> {
    unsafe {
        // The synchronous call is deprecated in favour of a callback, but this
        // already runs on a background thread, where blocking is what we want.
        #[allow(deprecated)]
        let frame = generator
            .copyCGImageAtTime_actualTime_error(CMTime::with_seconds(seconds, 600), std::ptr::null_mut())
            .map_err(|e| e.localizedDescription().to_string())?;

        let rep = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &frame);
        let no_options = NSDictionary::<NSBitmapImageRepPropertyKey, AnyObject>::new();
        let png = rep
            .representationUsingType_properties(NSBitmapImageFileType::PNG, &no_options)
            .ok_or("Could not encode the video frame")?;
        image::load_from_memory(&png.to_vec())
            .map(|img| img.to_rgb8())
            .map_err(|e| e.to_string())
    }
}

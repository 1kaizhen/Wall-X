//! Live (video) wallpaper on macOS.
//!
//! One borderless window per display sits at the desktop level: above the
//! desktop picture, below the icons, on every Space, ignoring the mouse.
//! All windows share a single AVQueuePlayer, so the video is decoded once
//! (by the hardware decoder) however many displays there are.

use super::macos::on_main;
use super::LiveStatus;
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
use tauri::AppHandle;

struct Live {
    player: Retained<AVQueuePlayer>,
    _looper: Retained<AVPlayerLooper>,
    windows: Vec<Retained<NSWindow>>,
    screens: Vec<[f64; 4]>,
}

thread_local! {
    // Only ever touched on the main thread.
    static LIVE: RefCell<Option<Live>> = const { RefCell::new(None) };
}

fn file_url(path: &Path) -> Result<Retained<NSURL>, String> {
    let path = path.to_str().ok_or("Path is not valid UTF-8")?;
    Ok(NSURL::fileURLWithPath(&NSString::from_str(path)))
}

fn screen_layout(mtm: MainThreadMarker) -> Vec<[f64; 4]> {
    NSScreen::screens(mtm)
        .iter()
        .map(|s| {
            let f = s.frame();
            [f.origin.x, f.origin.y, f.size.width, f.size.height]
        })
        .collect()
}

pub fn play(app: &AppHandle, path: &Path, fit: FitMode) -> Result<(), String> {
    let path: PathBuf = path.to_path_buf();
    on_main(app, move |mtm| unsafe { start(mtm, &path, fit) })?
}

unsafe fn start(mtm: MainThreadMarker, path: &Path, fit: FitMode) -> Result<(), String> {
    stop_on_main();

    let url = file_url(path)?;
    let item = AVPlayerItem::playerItemWithURL(&url, mtm);
    let player = AVQueuePlayer::new(mtm);
    // AVPlayerLooper gives gap-free looping, unlike seeking back at the end.
    let looper = AVPlayerLooper::playerLooperWithPlayer_templateItem(&player, &item);
    player.setMuted(true);
    // A wallpaper must never keep the display awake.
    player.setPreventsDisplaySleepDuringVideoPlayback(false);

    let gravity = match fit {
        FitMode::Fill => AVLayerVideoGravityResizeAspectFill,
        FitMode::Fit | FitMode::Center => AVLayerVideoGravityResizeAspect,
        FitMode::Stretch => AVLayerVideoGravityResize,
    }
    .ok_or("AVFoundation is unavailable")?;

    let level = CGWindowLevelForKey(CGWindowLevelKey::DesktopWindowLevelKey) as isize;
    let mut windows = Vec::new();
    for screen in NSScreen::screens(mtm).iter() {
        // Render at the display's real pixel density (2x on Retina), not 1x.
        let scale = screen.backingScaleFactor();
        let window = NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            screen.frame(),
            NSWindowStyleMask::Borderless,
            NSBackingStoreType::Buffered,
            false,
        );
        window.setReleasedWhenClosed(false);
        window.setLevel(level);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        window.setIgnoresMouseEvents(true);
        window.setHasShadow(false);
        window.setBackgroundColor(Some(&NSColor::blackColor()));

        let view = window.contentView().ok_or("Window has no content view")?;
        view.setWantsLayer(true);
        let host = view.layer().ok_or("View has no layer")?;
        let layer = AVPlayerLayer::playerLayerWithPlayer(Some(&player));
        layer.setVideoGravity(gravity);
        layer.setContentsScale(scale);
        layer.setFrame(view.bounds());
        layer.setAutoresizingMask(
            CAAutoresizingMask::LayerWidthSizable | CAAutoresizingMask::LayerHeightSizable,
        );
        host.addSublayer(&layer);

        window.orderFront(None);
        windows.push(window);
    }

    player.play();
    LIVE.with(|live| {
        *live.borrow_mut() = Some(Live {
            player,
            _looper: looper,
            windows,
            screens: screen_layout(mtm),
        })
    });
    Ok(())
}

fn stop_on_main() {
    if let Some(live) = LIVE.with(|live| live.borrow_mut().take()) {
        unsafe { live.player.pause() };
        for window in &live.windows {
            window.orderOut(None);
            window.close();
        }
    }
}

pub fn stop(app: &AppHandle) {
    let _ = on_main(app, |_| stop_on_main());
}

pub fn set_paused(app: &AppHandle, paused: bool) {
    let _ = on_main(app, move |_| {
        LIVE.with(|live| {
            if let Some(live) = live.borrow().as_ref() {
                unsafe {
                    if paused {
                        live.player.pause()
                    } else {
                        live.player.play()
                    }
                }
            }
        })
    });
}

/// Cheap check run every couple of seconds while a video plays:
/// is any of it visible, and did the display layout change?
pub fn poll(app: &AppHandle) -> LiveStatus {
    on_main(app, |mtm| {
        LIVE.with(|live| match live.borrow().as_ref() {
            None => LiveStatus::default(),
            Some(live) => LiveStatus {
                active: true,
                // Hidden by full-screen apps, maximised windows, the lock screen
                // or a sleeping display.
                covered: !live
                    .windows
                    .iter()
                    .any(|w| w.occlusionState().contains(NSWindowOcclusionState::Visible)),
                screens_changed: screen_layout(mtm) != live.screens,
            },
        })
    })
    .unwrap_or_default()
}

/// One frame from the video, scaled to fit `max_w` x `max_h`.
pub fn video_frame(path: &Path, max_w: u32, max_h: u32) -> Result<image::RgbImage, String> {
    unsafe {
        let url = file_url(path)?;
        let asset = AVURLAsset::URLAssetWithURL_options(&url, None);
        let generator = AVAssetImageGenerator::assetImageGeneratorWithAsset(&asset);
        generator.setAppliesPreferredTrackTransform(true);
        generator.setMaximumSize(CGSize::new(f64::from(max_w), f64::from(max_h)));
        // The synchronous call is deprecated in favour of a callback, but this
        // already runs on a background thread, where blocking is what we want.
        #[allow(deprecated)]
        let frame = generator
            .copyCGImageAtTime_actualTime_error(CMTime::with_seconds(0.5, 600), std::ptr::null_mut())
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

//! Native wallpaper back-ends. Images go straight to the OS at full
//! resolution; videos play in desktop-level windows behind the icons.

use crate::config::FitMode;
use std::path::Path;
use tauri::AppHandle;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod macos_video;
#[cfg(target_os = "macos")]
use macos_video as video;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
mod windows_video;
#[cfg(windows)]
use windows_video as video;

#[cfg(not(any(target_os = "macos", windows)))]
mod unsupported;
#[cfg(not(any(target_os = "macos", windows)))]
use unsupported as video;

/// What the live-wallpaper watchdog needs to know.
#[derive(Clone, Copy, Debug, Default)]
pub struct LiveStatus {
    pub active: bool,
    /// Nothing of the video is visible (full-screen app, lock screen, ...).
    pub covered: bool,
    /// Displays were added, removed or rearranged.
    pub screens_changed: bool,
}

/// One-time OS tweaks at startup.
pub fn init() {
    #[cfg(windows)]
    windows::init();
}

/// Sets a still image as the wallpaper on every display. Blocking.
pub fn set_wallpaper(app: &AppHandle, path: &Path, fit: FitMode) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return macos::set_wallpaper(app, path, fit);

    #[cfg(windows)]
    {
        let _ = app;
        return windows::set_wallpaper(path, fit);
    }

    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (app, path, fit);
        Err("Wall-X supports macOS and Windows only".into())
    }
}

/// Starts looping a video behind the desktop icons on every display. Blocking.
pub fn live_play(app: &AppHandle, path: &Path, fit: FitMode) -> Result<(), String> {
    video::play(app, path, fit)
}

pub fn live_stop(app: &AppHandle) {
    video::stop(app)
}

pub fn live_set_paused(app: &AppHandle, paused: bool) {
    video::set_paused(app, paused)
}

pub fn live_poll(app: &AppHandle) -> LiveStatus {
    video::poll(app)
}

/// A still frame from a video, scaled to fit the given box. Blocking.
pub fn video_frame(path: &Path, max_w: u32, max_h: u32) -> Result<image::RgbImage, String> {
    video::video_frame(path, max_w, max_h)
}

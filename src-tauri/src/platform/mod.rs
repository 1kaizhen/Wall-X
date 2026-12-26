//! Native wallpaper back-ends. Images go straight to the OS at full
//! resolution; videos play in desktop-level windows behind the icons.

use crate::config::FitMode;
use serde::Serialize;
use std::path::{Path, PathBuf};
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

/// A connected display. The id stays the same across restarts and replugging.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Display {
    pub id: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// A wallpaper and the display it goes on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub display: Display,
    pub path: PathBuf,
}

/// Connected displays, left to right. Blocking.
pub fn displays(app: &AppHandle) -> Result<Vec<Display>, String> {
    #[cfg(target_os = "macos")]
    let mut list = macos::displays(app)?;
    #[cfg(windows)]
    let mut list = {
        let _ = app;
        windows::displays()?
    };
    #[cfg(not(any(target_os = "macos", windows)))]
    let mut list: Vec<Display> = {
        let _ = app;
        Vec::new()
    };
    list.sort_by_key(|d| (d.x, d.y));
    Ok(list)
}

/// What the live-wallpaper watchdog needs to know.
#[derive(Clone, Copy, Debug, Default)]
pub struct LiveStatus {
    pub active: bool,
    /// Nothing of the video is visible (full-screen app, lock screen, ...).
    pub covered: bool,
}

/// One-time OS tweaks at startup.
pub fn init() {
    #[cfg(windows)]
    windows::init();
}

/// Sets still images as the wallpaper of the given displays. Blocking.
pub fn set_wallpapers(app: &AppHandle, targets: &[Target], fit: FitMode) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return macos::set_wallpapers(app, targets, fit);

    #[cfg(windows)]
    {
        let _ = app;
        return windows::set_wallpapers(targets, fit);
    }

    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (app, targets, fit);
        Err("Wall-X supports macOS and Windows only".into())
    }
}

/// Loops videos behind the desktop icons of the given displays, and stops
/// any that were playing elsewhere. Blocking.
pub fn live_play(app: &AppHandle, targets: &[Target], fit: FitMode) -> Result<(), String> {
    video::play(app, targets, fit)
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

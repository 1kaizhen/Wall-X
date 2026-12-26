//! Native wallpaper setters. The original file is handed straight to the OS,
//! so 4K (and larger) images are shown at full quality with no re-encoding.

use crate::config::FitMode;
use std::path::Path;
use tauri::AppHandle;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

/// One-time OS tweaks at startup.
pub fn init() {
    #[cfg(windows)]
    windows::init();
}

/// Sets `path` as the wallpaper on every connected display.
/// Blocking: call it from a background thread, not from an async task directly.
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

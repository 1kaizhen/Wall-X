use super::{LiveStatus, Target};
use crate::config::FitMode;
use std::path::Path;
use tauri::AppHandle;

pub fn play(_: &AppHandle, _: &[Target], _: FitMode) -> Result<(), String> {
    Err("Live wallpapers support macOS and Windows only".into())
}
pub fn stop(_: &AppHandle) {}
pub fn set_paused(_: &AppHandle, _: bool) {}
pub fn poll(_: &AppHandle) -> LiveStatus {
    LiveStatus::default()
}
pub fn video_frame(_: &Path, _: u32, _: u32) -> Result<image::RgbImage, String> {
    Err("Unsupported platform".into())
}

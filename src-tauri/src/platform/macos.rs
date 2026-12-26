use crate::config::FitMode;
use objc2::runtime::AnyObject;
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSImageScaling, NSScreen, NSWorkspace, NSWorkspaceDesktopImageAllowClippingKey,
    NSWorkspaceDesktopImageOptionKey, NSWorkspaceDesktopImageScalingKey,
};
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use tauri::AppHandle;

/// Runs `f` on the main thread (where AppKit must be used) and returns its result.
/// Safe to call from the main thread itself.
pub(super) fn on_main<R: Send + 'static>(
    app: &AppHandle,
    f: impl FnOnce(MainThreadMarker) -> R + Send + 'static,
) -> Result<R, String> {
    if let Some(mtm) = MainThreadMarker::new() {
        return Ok(f(mtm));
    }
    let (tx, rx) = mpsc::channel();
    app.run_on_main_thread(move || {
        let mtm = MainThreadMarker::new().expect("run_on_main_thread runs on the main thread");
        let _ = tx.send(f(mtm));
    })
    .map_err(|e| e.to_string())?;
    rx.recv().map_err(|e| e.to_string())
}

pub fn set_wallpaper(app: &AppHandle, path: &Path, fit: FitMode) -> Result<(), String> {
    let path: PathBuf = path.to_path_buf();
    on_main(app, move |mtm| set_on_main(mtm, &path, fit))?
}

fn set_on_main(mtm: MainThreadMarker, path: &Path, fit: FitMode) -> Result<(), String> {
    let path_str = path.to_str().ok_or("Path is not valid UTF-8")?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(path_str));

    let (scaling, allow_clipping) = match fit {
        FitMode::Fill => (NSImageScaling::ScaleProportionallyUpOrDown, true),
        FitMode::Fit => (NSImageScaling::ScaleProportionallyUpOrDown, false),
        FitMode::Stretch => (NSImageScaling::ScaleAxesIndependently, true),
        FitMode::Center => (NSImageScaling::ScaleNone, false),
    };
    let scaling = NSNumber::new_usize(scaling.0);
    let allow_clipping = NSNumber::new_bool(allow_clipping);

    let keys: [&NSWorkspaceDesktopImageOptionKey; 2] = unsafe {
        [
            NSWorkspaceDesktopImageScalingKey,
            NSWorkspaceDesktopImageAllowClippingKey,
        ]
    };
    let values: [&AnyObject; 2] = [&scaling, &allow_clipping];
    let options = NSDictionary::from_slices(&keys, &values);

    let workspace = NSWorkspace::sharedWorkspace();
    for screen in NSScreen::screens(mtm).iter() {
        unsafe { workspace.setDesktopImageURL_forScreen_options_error(&url, &screen, &options) }
            .map_err(|e| e.localizedDescription().to_string())?;
    }
    Ok(())
}

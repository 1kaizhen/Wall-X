use super::{Display, Target};
use crate::config::FitMode;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSImageScaling, NSScreen, NSWorkspace, NSWorkspaceDesktopImageAllowClippingKey,
    NSWorkspaceDesktopImageOptionKey, NSWorkspaceDesktopImageScalingKey,
};
use objc2_foundation::{ns_string, NSDictionary, NSNumber, NSString, NSURL};
use std::ffi::c_void;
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

#[link(name = "ColorSync", kind = "framework")]
extern "C" {
    fn CGDisplayCreateUUIDFromDisplayID(display: u32) -> *mut c_void;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFUUIDCreateString(allocator: *const c_void, uuid: *const c_void) -> *mut NSString;
    fn CFRelease(object: *const c_void);
}

/// The display's UUID, which survives restarts and replugging. The plain
/// display number does not always.
pub(super) fn screen_id(screen: &NSScreen) -> String {
    let number = screen
        .deviceDescription()
        .objectForKey(ns_string!("NSScreenNumber"))
        .and_then(|n| n.downcast::<NSNumber>().ok())
        .map_or(0, |n| n.unsignedIntValue());
    // Both calls follow the Create rule: we own what they return. CFString
    // and NSString are toll-free bridged.
    let uuid = unsafe {
        let uuid = CGDisplayCreateUUIDFromDisplayID(number);
        if uuid.is_null() {
            None
        } else {
            let text = Retained::from_raw(CFUUIDCreateString(std::ptr::null(), uuid));
            CFRelease(uuid);
            text
        }
    };
    uuid.map_or_else(|| number.to_string(), |s| s.to_string())
}

pub fn displays(app: &AppHandle) -> Result<Vec<Display>, String> {
    on_main(app, |mtm| {
        NSScreen::screens(mtm)
            .iter()
            .map(|screen| {
                let frame = screen.frame();
                Display {
                    id: screen_id(&screen),
                    name: screen.localizedName().to_string(),
                    x: frame.origin.x as i32,
                    y: frame.origin.y as i32,
                    width: frame.size.width as u32,
                    height: frame.size.height as u32,
                }
            })
            .collect()
    })
}

pub fn set_wallpapers(app: &AppHandle, targets: &[Target], fit: FitMode) -> Result<(), String> {
    let targets = targets.to_vec();
    on_main(app, move |mtm| set_on_main(mtm, &targets, fit))?
}

fn set_on_main(mtm: MainThreadMarker, targets: &[Target], fit: FitMode) -> Result<(), String> {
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
        let id = screen_id(&screen);
        let Some(target) = targets.iter().find(|t| t.display.id == id) else {
            continue;
        };
        let path = target.path.to_str().ok_or("Path is not valid UTF-8")?;
        let url = NSURL::fileURLWithPath(&NSString::from_str(path));
        unsafe { workspace.setDesktopImageURL_forScreen_options_error(&url, &screen, &options) }
            .map_err(|e| e.localizedDescription().to_string())?;
    }
    Ok(())
}

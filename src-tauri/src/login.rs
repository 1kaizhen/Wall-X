//! "Open at login".
//!
//! Normally a login item (macOS) or a Run key (Windows). An MSIX package gets
//! a private copy of the registry, so a Run key set there does nothing; it has
//! a startup task instead, declared in `packaging/msix/AppxManifest.xml`.

use crate::state::AppState;
use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;

/// Opens Wall-X at login unless the user turned that off. The first launch
/// switches it on; later ones refresh the path, in case the app has moved.
/// Development builds only work next to their dev server, so they never do.
pub fn set_up(app: &AppHandle) {
    // The package's startup task is on from the start, and Windows owns its path.
    if cfg!(debug_assertions) || packaged::is_packaged() {
        return;
    }
    let state = app.state::<AppState>();
    let first = !state.inner.lock().unwrap().config.login_item_set_up;
    let login = app.autolaunch();
    if !first && !login.is_enabled().unwrap_or(false) {
        return;
    }
    let result = login.enable().map_err(|e| e.to_string()).and_then(|()| {
        let mut inner = state.inner.lock().unwrap();
        inner.config.login_item_set_up = true;
        state.save(&inner)
    });
    if let Err(err) = result {
        eprintln!("[wall-x] could not open at login: {err}");
    }
}

pub fn is_enabled(app: &AppHandle) -> Result<bool, String> {
    if packaged::is_packaged() {
        return packaged::is_enabled();
    }
    app.autolaunch().is_enabled().map_err(|e| e.to_string())
}

pub fn set_enabled(app: &AppHandle, on: bool) -> Result<(), String> {
    if packaged::is_packaged() {
        return packaged::set_enabled(on);
    }
    let login = app.autolaunch();
    if on { login.enable() } else { login.disable() }.map_err(|e| e.to_string())
}

#[cfg(windows)]
mod packaged {
    use windows::core::h;
    use windows::ApplicationModel::{Package, StartupTask, StartupTaskState};

    pub fn is_packaged() -> bool {
        Package::Current().is_ok()
    }

    fn task() -> windows::core::Result<StartupTask> {
        // The same id as in AppxManifest.xml.
        StartupTask::GetAsync(h!("WallXStartup"))?.join()
    }

    fn is_on(state: StartupTaskState) -> bool {
        state == StartupTaskState::Enabled || state == StartupTaskState::EnabledByPolicy
    }

    pub fn is_enabled() -> Result<bool, String> {
        let state = task().and_then(|t| t.State()).map_err(|e| e.to_string())?;
        Ok(is_on(state))
    }

    pub fn set_enabled(on: bool) -> Result<(), String> {
        let task = task().map_err(|e| e.to_string())?;
        if !on {
            return task.Disable().map_err(|e| e.to_string());
        }
        let state = task
            .RequestEnableAsync()
            .and_then(|request| request.join())
            .map_err(|e| e.to_string())?;
        // Once turned off in Windows itself, only the user can turn it back on.
        if is_on(state) {
            Ok(())
        } else {
            Err("Windows is blocking this. Turn Wall-X on in Windows Settings > Apps > Startup.".into())
        }
    }
}

#[cfg(not(windows))]
mod packaged {
    pub fn is_packaged() -> bool {
        false
    }
    pub fn is_enabled() -> Result<bool, String> {
        Ok(false)
    }
    pub fn set_enabled(_on: bool) -> Result<(), String> {
        Ok(())
    }
}

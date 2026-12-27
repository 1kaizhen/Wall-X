use crate::config::{Layout, Settings};
use crate::library::{self, MediaInfo, MediaKind};
use crate::platform::{Display, Target};
use crate::state::{AppState, Inner};
use crate::{displays, live, login, pause, platform, thumbs, window};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    folders: Vec<String>,
    settings: Settings,
    displays: Vec<DisplayInfo>,
    items: Vec<MediaInfo>,
    paused: bool,
}

#[derive(Serialize)]
pub struct DisplayInfo {
    #[serde(flatten)]
    display: Display,
    wallpaper: Option<String>,
}

fn snapshot(state: &AppState) -> Snapshot {
    let connected = state.displays.lock().unwrap().clone();
    let inner = state.inner.lock().unwrap();
    Snapshot {
        folders: inner
            .config
            .folders
            .iter()
            .map(|f| f.to_string_lossy().into_owned())
            .collect(),
        settings: inner.config.settings.clone(),
        displays: connected
            .into_iter()
            .map(|display| DisplayInfo {
                wallpaper: inner
                    .config
                    .layout
                    .on(&display.id)
                    .map(|p| p.to_string_lossy().into_owned()),
                display,
            })
            .collect(),
        items: inner.items.clone(),
        paused: state.paused.load(Ordering::SeqCst),
    }
}

async fn blocking<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> Result<R, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())
}

/// Re-reads every library folder off the main thread.
pub async fn rescan_library(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let folders = state.inner.lock().unwrap().config.folders.clone();
    let items = blocking(move || library::scan(&folders)).await?;
    {
        let mut inner = state.inner.lock().unwrap();
        inner.items = items;
        inner.bag.clear();
    }
    let _ = app.emit("library-changed", ());
    Ok(())
}

/// Makes the desktop match `layout` on the connected displays.
async fn render(
    app: &AppHandle,
    connected: &[Display],
    layout: &Layout,
    fit: crate::config::FitMode,
    force: bool,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    let (mut stills, mut videos) = (Vec::new(), Vec::new());
    for display in connected {
        // Skip files that are gone, so one of them cannot block the other displays.
        let Some(path) = layout.on(&display.id).filter(|p| p.exists()) else {
            continue;
        };
        let target = Target {
            display: display.clone(),
            path: path.clone(),
        };
        match library::kind_of(path) {
            Some(MediaKind::Image) => stills.push(target),
            Some(MediaKind::Video) => videos.push(target),
            None => {}
        }
    }

    #[cfg(target_os = "macos")]
    if !videos.is_empty() {
        // Best effort: a matching still for Mission Control and the login screen.
        let (handle, dir, targets) = (app.clone(), state.thumb_dir.clone(), videos.clone());
        let _ = blocking(move || {
            let posters: Vec<Target> = targets
                .into_iter()
                .filter_map(|t| {
                    let path = thumbs::video_poster(&dir, &t.path).ok()?;
                    Some(Target { path, ..t })
                })
                .collect();
            platform::set_wallpapers(&handle, &posters, fit)
        })
        .await;
    }
    #[cfg(not(target_os = "macos"))]
    let _ = &state;

    if !stills.is_empty() {
        let handle = app.clone();
        blocking(move || platform::set_wallpapers(&handle, &stills, fit)).await??;
    }
    if videos.is_empty() {
        live::stop(app).await;
        Ok(())
    } else {
        live::start(app, videos, fit, force).await
    }
}

/// Changes which wallpaper goes where, applies it, remembers it and tells the
/// UI. Nothing is remembered if it could not be applied.
async fn change(
    app: &AppHandle,
    force: bool,
    edit: impl FnOnce(&mut Inner, &mut Layout, &[Display]) -> Result<(), String>,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _one_at_a_time = state.apply_lock.lock().await;
    let connected = displays::refresh(app).await?;
    let (layout, fit) = {
        let mut inner = state.inner.lock().unwrap();
        let mut layout = inner.config.layout.clone();
        edit(&mut inner, &mut layout, &connected)?;
        (layout, inner.config.settings.fit)
    };
    render(app, &connected, &layout, fit, force).await?;
    {
        let mut inner = state.inner.lock().unwrap();
        if inner.config.layout != layout {
            inner.config.layout = layout;
            state.save(&inner)?;
        }
    }
    state.watch_displays.notify_one();
    let _ = app.emit("wallpaper-changed", ());
    Ok(())
}

/// Puts the remembered wallpapers back, after a launch or a display change.
pub async fn reapply(app: &AppHandle, force: bool) -> Result<(), String> {
    change(app, force, |_, _, _| Ok(())).await
}

pub async fn rotate(app: &AppHandle) -> Result<(), String> {
    change(app, true, |inner, layout, connected| inner.advance(layout, connected)).await?;
    // A manual change restarts the countdown to the next automatic one.
    app.state::<AppState>().reschedule.notify_one();
    Ok(())
}

#[tauri::command]
pub async fn get_state(app: AppHandle) -> Result<Snapshot, String> {
    displays::refresh(&app).await?;
    Ok(snapshot(&app.state::<AppState>()))
}

#[tauri::command]
pub async fn add_folder(app: AppHandle, path: String) -> Result<Snapshot, String> {
    let state = app.state::<AppState>();
    {
        let mut inner = state.inner.lock().unwrap();
        let path = PathBuf::from(path);
        if !path.is_dir() {
            return Err("That folder does not exist.".into());
        }
        if !inner.config.folders.contains(&path) {
            inner.config.folders.push(path);
            state.save(&inner)?;
        }
    }
    rescan_library(&app).await?;
    Ok(snapshot(&state))
}

#[tauri::command]
pub async fn remove_folder(app: AppHandle, path: String) -> Result<Snapshot, String> {
    let state = app.state::<AppState>();
    {
        let mut inner = state.inner.lock().unwrap();
        let path = PathBuf::from(path);
        inner.config.folders.retain(|f| f != &path);
        state.save(&inner)?;
    }
    rescan_library(&app).await?;
    Ok(snapshot(&state))
}

#[tauri::command]
pub async fn rescan(app: AppHandle) -> Result<Snapshot, String> {
    rescan_library(&app).await?;
    Ok(snapshot(&app.state::<AppState>()))
}

#[tauri::command]
pub async fn set_wallpaper(app: AppHandle, path: String, display: Option<String>) -> Result<(), String> {
    // Only files from the user's own library can be applied.
    let known = app
        .state::<AppState>()
        .inner
        .lock()
        .unwrap()
        .items
        .iter()
        .any(|i| i.path == path);
    if !known {
        return Err("That file is not in your library.".into());
    }
    if !Path::new(&path).exists() {
        return Err("That file no longer exists.".into());
    }
    // Picking a wallpaper by hand means "show me this now".
    pause::set(&app, false).await;
    change(&app, true, |_, layout, connected| {
        if display.as_ref().is_some_and(|id| !connected.iter().any(|d| &d.id == id)) {
            return Err("That display is no longer connected.".into());
        }
        layout.assign(path.into(), display.as_deref(), connected);
        Ok(())
    })
    .await?;
    app.state::<AppState>().reschedule.notify_one();
    Ok(())
}

#[tauri::command]
pub async fn update_settings(app: AppHandle, settings: Settings) -> Result<Snapshot, String> {
    let state = app.state::<AppState>();
    let (fit_changed, new_theme) = {
        let mut inner = state.inner.lock().unwrap();
        if inner.config.settings.shuffle != settings.shuffle {
            inner.bag.clear();
        }
        let fit_changed = inner.config.settings.fit != settings.fit;
        let new_theme = (inner.config.settings.theme != settings.theme).then_some(settings.theme);
        inner.config.settings = settings;
        state.save(&inner)?;
        (fit_changed, new_theme)
    };
    if let Some(theme) = new_theme {
        window::set_theme(&app, theme);
    }
    state.reschedule.notify_one();
    // The current wallpapers pick up the new fit right away.
    if fit_changed {
        reapply(&app, true).await?;
    }
    Ok(snapshot(&state))
}

#[tauri::command]
pub async fn set_paused(app: AppHandle, paused: bool) -> Result<Snapshot, String> {
    pause::set(&app, paused).await;
    Ok(snapshot(&app.state::<AppState>()))
}

#[tauri::command]
pub async fn open_at_login(app: AppHandle) -> Result<bool, String> {
    blocking(move || login::is_enabled(&app)).await?
}

/// Returns the setting as the system now has it.
#[tauri::command]
pub async fn set_open_at_login(app: AppHandle, on: bool) -> Result<bool, String> {
    blocking(move || {
        login::set_enabled(&app, on)?;
        login::is_enabled(&app)
    })
    .await?
}

#[tauri::command]
pub async fn get_thumbnail(state: State<'_, AppState>, path: String) -> Result<String, String> {
    let _permit = state.thumb_permits.acquire().await.map_err(|e| e.to_string())?;
    let dir = state.thumb_dir.clone();
    let thumb = blocking(move || thumbs::thumbnail(&dir, Path::new(&path))).await??;
    Ok(thumb.to_string_lossy().into_owned())
}

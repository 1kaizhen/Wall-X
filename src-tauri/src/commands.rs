use crate::config::Settings;
use crate::library::{self, MediaInfo, MediaKind};
use crate::state::AppState;
use crate::{live, pause, platform, thumbs};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    folders: Vec<String>,
    settings: Settings,
    current: Option<String>,
    items: Vec<MediaInfo>,
    paused: bool,
}

fn snapshot(state: &AppState) -> Snapshot {
    let inner = state.inner.lock().unwrap();
    Snapshot {
        folders: inner
            .config
            .folders
            .iter()
            .map(|f| f.to_string_lossy().into_owned())
            .collect(),
        settings: inner.config.settings.clone(),
        current: inner
            .config
            .current
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned()),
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

/// Applies an image or a video as the wallpaper, remembers it and tells the UI.
pub async fn apply(app: &AppHandle, path: String) -> Result<(), String> {
    let state = app.state::<AppState>();
    let fit = state.inner.lock().unwrap().config.settings.fit;
    let target = PathBuf::from(&path);

    match library::kind_of(&target).ok_or("Wall-X cannot use this file type.")? {
        MediaKind::Image => {
            live::stop(app).await;
            let handle = app.clone();
            blocking(move || platform::set_wallpaper(&handle, &target, fit)).await??;
        }
        MediaKind::Video => {
            #[cfg(target_os = "macos")]
            {
                // Best effort: a matching still for Mission Control and the login screen.
                let (handle, dir, src) = (app.clone(), state.thumb_dir.clone(), target.clone());
                let _ = blocking(move || {
                    thumbs::video_poster(&dir, &src)
                        .and_then(|poster| platform::set_wallpaper(&handle, &poster, fit))
                })
                .await;
            }
            live::start(app, &target, fit).await?;
        }
    }

    {
        let mut inner = state.inner.lock().unwrap();
        inner.config.current = Some(PathBuf::from(&path));
        state.save(&inner)?;
    }
    let _ = app.emit("wallpaper-changed", &path);
    // A manual change restarts the countdown to the next automatic one.
    state.reschedule.notify_one();
    Ok(())
}

/// Live wallpapers only run while Wall-X does, so bring the last one back at launch.
pub async fn restore_live(app: &AppHandle) {
    let current = app.state::<AppState>().inner.lock().unwrap().config.current.clone();
    if let Some(path) = current {
        if library::kind_of(&path) == Some(MediaKind::Video) && path.exists() {
            if let Err(err) = apply(app, path.to_string_lossy().into_owned()).await {
                eprintln!("[wall-x] could not restore live wallpaper: {err}");
            }
        }
    }
}

pub async fn rotate(app: &AppHandle) -> Result<(), String> {
    let next = app.state::<AppState>().inner.lock().unwrap().pick_next();
    match next {
        Some(path) => apply(app, path).await,
        None => Err("Your library is empty. Add a folder first.".into()),
    }
}

#[tauri::command]
pub async fn get_state(state: State<'_, AppState>) -> Result<Snapshot, String> {
    Ok(snapshot(&state))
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
pub async fn set_wallpaper(app: AppHandle, path: String) -> Result<(), String> {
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
    // Picking a wallpaper by hand means "show me this now".
    pause::set(&app, false).await;
    apply(&app, path).await
}

#[tauri::command]
pub async fn next_wallpaper(app: AppHandle) -> Result<(), String> {
    pause::set(&app, false).await;
    rotate(&app).await
}

#[tauri::command]
pub async fn update_settings(app: AppHandle, settings: Settings) -> Result<Snapshot, String> {
    let state = app.state::<AppState>();
    let replay_video = {
        let mut inner = state.inner.lock().unwrap();
        if inner.config.settings.shuffle != settings.shuffle {
            inner.bag.clear();
        }
        let fit_changed = inner.config.settings.fit != settings.fit;
        inner.config.settings = settings;
        state.save(&inner)?;
        // A playing video can pick up the new fit right away.
        inner
            .config
            .current
            .clone()
            .filter(|p| fit_changed && library::kind_of(p) == Some(MediaKind::Video))
    };
    state.reschedule.notify_one();
    if let Some(path) = replay_video {
        apply(&app, path.to_string_lossy().into_owned()).await?;
    }
    Ok(snapshot(&state))
}

#[tauri::command]
pub async fn set_paused(app: AppHandle, paused: bool) -> Result<Snapshot, String> {
    pause::set(&app, paused).await;
    Ok(snapshot(&app.state::<AppState>()))
}

#[tauri::command]
pub async fn get_thumbnail(state: State<'_, AppState>, path: String) -> Result<String, String> {
    let _permit = state.thumb_permits.acquire().await.map_err(|e| e.to_string())?;
    let dir = state.thumb_dir.clone();
    let thumb = blocking(move || thumbs::thumbnail(&dir, Path::new(&path))).await??;
    Ok(thumb.to_string_lossy().into_owned())
}

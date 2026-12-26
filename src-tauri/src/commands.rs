use crate::config::Settings;
use crate::library::{self, ImageInfo};
use crate::platform;
use crate::state::AppState;
use crate::thumbs;
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    folders: Vec<String>,
    settings: Settings,
    current: Option<String>,
    images: Vec<ImageInfo>,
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
        images: inner.images.clone(),
    }
}

/// Re-reads every library folder off the main thread.
pub async fn rescan_library(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    let folders = state.inner.lock().unwrap().config.folders.clone();
    let images = tauri::async_runtime::spawn_blocking(move || library::scan(&folders))
        .await
        .map_err(|e| e.to_string())?;
    {
        let mut inner = state.inner.lock().unwrap();
        inner.images = images;
        inner.bag.clear();
    }
    let _ = app.emit("library-changed", ());
    Ok(())
}

/// Applies a wallpaper, remembers it and tells the UI.
pub async fn apply(app: &AppHandle, path: String) -> Result<(), String> {
    let state = app.state::<AppState>();
    let fit = state.inner.lock().unwrap().config.settings.fit;

    let handle = app.clone();
    let target = PathBuf::from(&path);
    tauri::async_runtime::spawn_blocking(move || platform::set_wallpaper(&handle, &target, fit))
        .await
        .map_err(|e| e.to_string())??;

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
    // Only images from the user's own library can be applied.
    let known = app
        .state::<AppState>()
        .inner
        .lock()
        .unwrap()
        .images
        .iter()
        .any(|i| i.path == path);
    if !known {
        return Err("That image is not in your library.".into());
    }
    apply(&app, path).await
}

#[tauri::command]
pub async fn next_wallpaper(app: AppHandle) -> Result<(), String> {
    rotate(&app).await
}

#[tauri::command]
pub async fn update_settings(app: AppHandle, settings: Settings) -> Result<Snapshot, String> {
    let state = app.state::<AppState>();
    {
        let mut inner = state.inner.lock().unwrap();
        if inner.config.settings.shuffle != settings.shuffle {
            inner.bag.clear();
        }
        inner.config.settings = settings;
        state.save(&inner)?;
    }
    state.reschedule.notify_one();
    Ok(snapshot(&state))
}

#[tauri::command]
pub async fn get_thumbnail(state: State<'_, AppState>, path: String) -> Result<String, String> {
    let _permit = state.thumb_permits.acquire().await.map_err(|e| e.to_string())?;
    let dir = state.thumb_dir.clone();
    let thumb = tauri::async_runtime::spawn_blocking(move || {
        thumbs::thumbnail(&dir, std::path::Path::new(&path))
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(thumb.to_string_lossy().into_owned())
}

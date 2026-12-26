//! Notices displays being plugged in, unplugged or rearranged, and puts the
//! right wallpaper back on each of them.

use crate::{commands, window};
use crate::library::{self, MediaKind};
use crate::state::AppState;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

const POLL_EVERY: Duration = Duration::from_secs(2);

/// Whether Wall-X has to act when displays change. A single still image is
/// left to the OS, which remembers it per display.
fn must_reapply(app: &AppHandle) -> bool {
    let inner = app.state::<AppState>().inner.lock().unwrap().config.layout.clone();
    let shared_video = inner.current.as_deref().and_then(library::kind_of) == Some(MediaKind::Video);
    shared_video || !inner.displays.is_empty()
}

/// Asks the OS for the connected displays and remembers them.
pub async fn refresh(app: &AppHandle) -> Result<Vec<crate::platform::Display>, String> {
    let handle = app.clone();
    let list = tauri::async_runtime::spawn_blocking(move || crate::platform::displays(&handle))
        .await
        .map_err(|e| e.to_string())??;
    *app.state::<AppState>().displays.lock().unwrap() = list.clone();
    Ok(list)
}

/// Runs for as long as the app does, but only looks while it matters: the
/// window is open, a video plays, or displays have their own wallpapers.
/// The first pass also brings live wallpapers back at launch.
pub async fn watch(app: AppHandle) {
    let mut seen = Vec::new();
    loop {
        if !must_reapply(&app) && app.get_webview_window(window::MAIN).is_none() {
            app.state::<AppState>().watch_displays.notified().await;
        }
        match refresh(&app).await {
            // No displays at all means they are asleep or still being set up.
            Ok(now) if !now.is_empty() && now != seen => {
                seen = now;
                if must_reapply(&app) {
                    if let Err(err) = commands::reapply(&app, false).await {
                        eprintln!("[wall-x] could not restore wallpapers: {err}");
                    }
                }
                let _ = app.emit("displays-changed", ());
            }
            Ok(_) => {}
            Err(err) => eprintln!("[wall-x] could not read displays: {err}"),
        }
        tokio::time::sleep(POLL_EVERY).await;
    }
}

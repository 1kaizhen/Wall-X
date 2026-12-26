//! Pause / resume, shared by the tray menu and the window.
//! Paused means: a live wallpaper freezes on its current frame (no decoding,
//! no GPU work) and the rotation timer stops.

use crate::platform;
use crate::state::AppState;
use crate::tray::{pause_label, PauseItem};
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager};

pub async fn set(app: &AppHandle, paused: bool) {
    let state = app.state::<AppState>();
    if state.paused.swap(paused, Ordering::SeqCst) == paused {
        return;
    }
    state.pause_dirty.store(true, Ordering::SeqCst);

    // Act now rather than on the watchdog's next tick. If the desktop is
    // hidden, the watchdog pauses the video again within a couple of seconds.
    let handle = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || platform::live_set_paused(&handle, paused)).await;

    if let Some(item) = app.try_state::<PauseItem>() {
        let _ = item.0.set_text(pause_label(paused));
    }
    // Restart the rotation countdown from now.
    state.reschedule.notify_one();
    let _ = app.emit("pause-changed", paused);
}

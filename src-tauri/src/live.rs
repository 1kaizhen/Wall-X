//! Starts and stops the live (video) wallpaper and runs its watchdog.

use crate::config::FitMode;
use crate::platform;
use crate::power;
use crate::state::AppState;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// How often the watchdog looks. Checking a window's visibility is a few
/// microseconds of work, far less than decoding a single video frame.
const POLL_EVERY: Duration = Duration::from_secs(2);
/// Battery state is read every this many polls (30 s).
const BATTERY_EVERY: u32 = 15;

async fn blocking<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> Result<R, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())
}

pub async fn start(app: &AppHandle, path: &Path, fit: FitMode) -> Result<(), String> {
    let generation = app.state::<AppState>().live_gen.fetch_add(1, Ordering::SeqCst) + 1;
    let (handle, target) = (app.clone(), path.to_path_buf());
    blocking(move || platform::live_play(&handle, &target, fit)).await??;
    tauri::async_runtime::spawn(watchdog(app.clone(), generation, path.to_path_buf(), fit));
    Ok(())
}

pub async fn stop(app: &AppHandle) {
    app.state::<AppState>().live_gen.fetch_add(1, Ordering::SeqCst);
    let handle = app.clone();
    let _ = blocking(move || platform::live_stop(&handle)).await;
}

/// Pauses the video while nobody can see it (or on battery, if the user
/// asked), and rebuilds the windows when displays change. Ends as soon as
/// a different wallpaper is applied.
async fn watchdog(app: AppHandle, generation: u64, path: PathBuf, fit: FitMode) {
    let current = |app: &AppHandle| app.state::<AppState>().live_gen.load(Ordering::SeqCst) == generation;
    let mut paused = false;
    let mut on_battery = false;
    let mut tick: u32 = 0;

    loop {
        tokio::time::sleep(POLL_EVERY).await;
        if !current(&app) {
            return;
        }

        let pause_on_battery = app
            .state::<AppState>()
            .inner
            .lock()
            .unwrap()
            .config
            .settings
            .pause_on_battery;
        if !pause_on_battery {
            on_battery = false;
        } else if tick % BATTERY_EVERY == 0 {
            on_battery = blocking(power::on_battery).await.unwrap_or(false);
        }
        tick = tick.wrapping_add(1);

        let handle = app.clone();
        let status = blocking(move || platform::live_poll(&handle)).await.unwrap_or_default();
        if !current(&app) || !status.active {
            return;
        }

        if status.screens_changed {
            let (handle, target) = (app.clone(), path.clone());
            if let Err(err) = blocking(move || platform::live_play(&handle, &target, fit)).await {
                eprintln!("[wall-x] could not rebuild live wallpaper: {err}");
            }
            paused = false;
            continue;
        }

        let state = app.state::<AppState>();
        let user_paused = state.paused.load(Ordering::SeqCst);
        let resync = state.pause_dirty.swap(false, Ordering::SeqCst);
        let should_pause = user_paused || status.covered || on_battery;
        if should_pause != paused || resync {
            paused = should_pause;
            let handle = app.clone();
            let _ = blocking(move || platform::live_set_paused(&handle, should_pause)).await;
        }
    }
}

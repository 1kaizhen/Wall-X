//! Starts and stops the live (video) wallpaper and runs its watchdog.

use crate::config::FitMode;
use crate::platform::{self, Target};
use crate::power;
use crate::state::AppState;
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

/// Plays these videos and nothing else. If they already play, `force` decides
/// whether they start over.
pub async fn start(app: &AppHandle, targets: Vec<Target>, fit: FitMode, force: bool) -> Result<(), String> {
    let state = app.state::<AppState>();
    let plan = Some((targets.clone(), fit));
    if !force && *state.live_plan.lock().unwrap() == plan {
        return Ok(());
    }
    let generation = state.live_gen.fetch_add(1, Ordering::SeqCst) + 1;
    let handle = app.clone();
    let result = blocking(move || platform::live_play(&handle, &targets, fit)).await.and_then(|r| r);
    *state.live_plan.lock().unwrap() = plan.filter(|_| result.is_ok());
    result?;
    tauri::async_runtime::spawn(watchdog(app.clone(), generation));
    Ok(())
}

pub async fn stop(app: &AppHandle) {
    let state = app.state::<AppState>();
    state.live_gen.fetch_add(1, Ordering::SeqCst);
    *state.live_plan.lock().unwrap() = None;
    let handle = app.clone();
    let _ = blocking(move || platform::live_stop(&handle)).await;
}

/// Pauses the videos while nobody can see them (or on battery, if the user
/// asked). Ends as soon as different wallpapers are applied.
async fn watchdog(app: AppHandle, generation: u64) {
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

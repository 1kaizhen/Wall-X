use crate::commands;
use crate::power;
use crate::state::AppState;
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// Sleeps until the next change is due. There is no polling: between changes
/// this task uses no CPU at all. Settings changes wake it via `reschedule`.
pub async fn run(app: AppHandle) {
    loop {
        let state = app.state::<AppState>();
        let (minutes, pause_on_battery) = {
            let inner = state.inner.lock().unwrap();
            let s = &inner.config.settings;
            (s.interval_minutes, s.pause_on_battery)
        };

        if minutes == 0 {
            state.reschedule.notified().await;
            continue;
        }

        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(u64::from(minutes) * 60)) => {
                let empty = state.inner.lock().unwrap().items.is_empty();
                if empty || state.paused.load(std::sync::atomic::Ordering::SeqCst) {
                    continue;
                }
                if pause_on_battery
                    && tauri::async_runtime::spawn_blocking(power::on_battery)
                        .await
                        .unwrap_or(false)
                {
                    continue;
                }
                if let Err(err) = commands::rotate(&app).await {
                    eprintln!("[wall-x] scheduled change failed: {err}");
                }
            }
            _ = state.reschedule.notified() => {}
        }
    }
}

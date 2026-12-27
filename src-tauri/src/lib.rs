mod commands;
mod config;
mod displays;
mod library;
mod live;
mod mp4;
mod pause;
mod platform;
mod power;
mod scheduler;
mod state;
mod thumbs;
mod tray;
mod window;

use config::Config;
use state::AppState;
use tauri::{AppHandle, Manager, RunEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

/// Passed by the login item so Wall-X starts quietly in the tray.
const HIDDEN_FLAG: &str = "--hidden";

/// Opens Wall-X at login unless the user turned that off. The first launch
/// switches it on; later ones refresh the path, in case the app has moved.
/// Development builds only work next to their dev server, so they never do.
fn set_up_login_item(app: &AppHandle) {
    if cfg!(debug_assertions) {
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Must be registered first: a second launch just opens the window.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::show(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![HIDDEN_FLAG]),
        ))
        .setup(|app| {
            // Menu-bar app: in the Dock only while its window is open.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            platform::init();

            let config_path = app.path().app_config_dir()?.join("config.json");
            let thumb_dir = app.path().app_cache_dir()?.join("thumbs");
            std::fs::create_dir_all(&thumb_dir)?;
            let config = Config::load(&config_path);
            app.manage(AppState::new(config, config_path, thumb_dir));

            tray::create(app.handle())?;
            set_up_login_item(app.handle());

            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                if let Err(err) = commands::rescan_library(&handle).await {
                    eprintln!("[wall-x] library scan failed: {err}");
                }
                tauri::async_runtime::spawn(displays::watch(handle.clone()));
                scheduler::run(handle).await;
            });

            if !std::env::args().any(|arg| arg == HIDDEN_FLAG) {
                window::show(app.handle());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::add_folder,
            commands::remove_folder,
            commands::rescan,
            commands::set_wallpaper,
            commands::update_settings,
            commands::get_thumbnail,
            commands::set_paused,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Wall-X")
        .run(|app, event| {
            // A click on the Dock icon brings the window back.
            #[cfg(target_os = "macos")]
            if let RunEvent::Reopen { .. } = event {
                return window::show(app);
            }
            #[cfg(not(target_os = "macos"))]
            let _ = app;
            // Keep running in the tray after the last window closes.
            // Quit from the tray menu passes an exit code and is not blocked.
            if let RunEvent::ExitRequested { api, code, .. } = event {
                if code.is_none() {
                    api.prevent_exit();
                }
            }
        });
}

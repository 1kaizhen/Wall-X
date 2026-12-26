use crate::{commands, window};
use crate::pause;
use crate::state::AppState;
use std::sync::atomic::Ordering;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, Wry};

/// The Pause/Resume menu item, kept so its label can follow the state.
pub struct PauseItem(pub MenuItem<Wry>);

pub fn pause_label(paused: bool) -> &'static str {
    if paused {
        "Resume Wallpaper"
    } else {
        "Pause Wallpaper"
    }
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let next = MenuItem::with_id(app, "next", "Next Wallpaper", true, None::<&str>)?;
    let pause_item = MenuItem::with_id(app, "pause", pause_label(false), true, None::<&str>)?;
    let open = MenuItem::with_id(app, "open", "Open Wall-X", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Wall-X", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let separator2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(
        app,
        &[&next, &pause_item, &separator, &open, &separator2, &quit],
    )?;
    app.manage(PauseItem(pause_item));

    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("Wall-X")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "next" => {
                // Nothing to rotate through yet: let the user add a folder.
                if app.state::<AppState>().inner.lock().unwrap().items.is_empty() {
                    return window::show(app);
                }
                let app = app.clone();
                // Menu events arrive on the main thread; do the work off it.
                tauri::async_runtime::spawn(async move {
                    pause::set(&app, false).await;
                    if let Err(err) = commands::rotate(&app).await {
                        eprintln!("[wall-x] {err}");
                    }
                });
            }
            "pause" => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let paused = app.state::<AppState>().paused.load(Ordering::SeqCst);
                    pause::set(&app, !paused).await;
                });
            }
            "open" => window::show(app),
            "quit" => app.exit(0),
            _ => {}
        });
    // macOS colours a template image itself, to suit a light or dark menu bar.
    #[cfg(target_os = "macos")]
    {
        tray = tray.icon_templated(tauri::include_image!("icons/menu-bar.png"));
    }
    // The colour icon reads well on both light and dark taskbars.
    #[cfg(not(target_os = "macos"))]
    {
        tray = tray.icon(tauri::include_image!("icons/32x32.png"));
    }
    tray.build(app)?;
    Ok(())
}

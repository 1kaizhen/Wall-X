use crate::{commands, window};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::AppHandle;

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let next = MenuItem::with_id(app, "next", "Next Wallpaper", true, None::<&str>)?;
    let open = MenuItem::with_id(app, "open", "Open Wall-X", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Wall-X", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&next, &open, &separator, &quit])?;

    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("Wall-X")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "next" => {
                let app = app.clone();
                // Menu events arrive on the main thread; do the work off it.
                tauri::async_runtime::spawn(async move {
                    if let Err(err) = commands::rotate(&app).await {
                        eprintln!("[wall-x] {err}");
                    }
                });
            }
            "open" => window::show(app),
            "quit" => app.exit(0),
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

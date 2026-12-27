use crate::config::Theme;
use crate::state::AppState;
#[cfg(target_os = "macos")]
use tauri::TitleBarStyle;
use tauri::{window::Color, AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

pub const MAIN: &str = "main";

/// The page's name for the theme, the OS look that goes with it, and the
/// window's own colour (`--frame` in `styles.css`).
fn look(theme: Theme) -> (&'static str, tauri::Theme, Color) {
    match theme {
        Theme::Dark => ("dark", tauri::Theme::Dark, Color(17, 17, 19, 255)),
        Theme::Dim => ("dim", tauri::Theme::Dark, Color(27, 40, 49, 255)),
        Theme::Light => ("light", tauri::Theme::Light, Color(233, 233, 230, 255)),
    }
}

/// Makes the open window's menus, title bar and background follow the theme.
pub fn set_theme(app: &AppHandle, theme: Theme) {
    if let Some(window) = app.get_webview_window(MAIN) {
        let (_, os, frame) = look(theme);
        let _ = window.set_theme(Some(os));
        let _ = window.set_background_color(Some(frame));
    }
}

/// In the Dock, with its icon, while the window is open; only in the menu bar
/// otherwise. Without this a minimised window sits in the Dock with no icon.
#[cfg(target_os = "macos")]
fn show_in_dock(app: &AppHandle, visible: bool) {
    let policy = if visible {
        tauri::ActivationPolicy::Regular
    } else {
        tauri::ActivationPolicy::Accessory
    };
    if let Err(err) = app.set_activation_policy(policy) {
        eprintln!("[wall-x] could not change the Dock icon: {err}");
    }
}

/// Shows the settings window, creating it if needed. Closing the window
/// destroys it, so no webview sits in memory while Wall-X runs in the tray.
pub fn show(app: &AppHandle) {
    // The window shows the connected displays, so start watching them.
    app.state::<AppState>().watch_displays.notify_one();
    if let Some(window) = app.get_webview_window(MAIN) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    let theme = app.state::<AppState>().inner.lock().unwrap().config.settings.theme;
    let (name, os, frame) = look(theme);
    let builder = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::default())
        .title("Wall-X")
        .inner_size(1000.0, 700.0)
        .min_inner_size(720.0, 480.0)
        .theme(Some(os))
        // The window and the page start in the right colours, so nothing flashes.
        .background_color(frame)
        .initialization_script(format!(
            "window.__THEME__ = '{name}'; if (document.documentElement) document.documentElement.dataset.theme = '{name}';"
        ))
        .center();
    // The toolbar doubles as the title bar: traffic lights sit inside it.
    #[cfg(target_os = "macos")]
    let builder = builder.title_bar_style(TitleBarStyle::Overlay).hidden_title(true);
    match builder.build() {
        Ok(window) => {
            #[cfg(target_os = "macos")]
            {
                show_in_dock(app, true);
                let app = app.clone();
                window.on_window_event(move |event| {
                    if matches!(event, tauri::WindowEvent::Destroyed) {
                        show_in_dock(&app, false);
                    }
                });
            }
            let _ = window.set_focus();
        }
        Err(err) => eprintln!("[wall-x] could not open window: {err}"),
    }
}

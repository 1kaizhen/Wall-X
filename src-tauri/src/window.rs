#[cfg(target_os = "macos")]
use tauri::TitleBarStyle;
use tauri::{window::Color, AppHandle, Manager, Theme, WebviewUrl, WebviewWindowBuilder};

pub const MAIN: &str = "main";

/// Shows the settings window, creating it if needed. Closing the window
/// destroys it, so no webview sits in memory while Wall-X runs in the tray.
pub fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    let builder = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::default())
        .title("Wall-X")
        .inner_size(1000.0, 700.0)
        .min_inner_size(720.0, 480.0)
        .theme(Some(Theme::Dark))
        // Matches the page, so the window never flashes white while it loads.
        .background_color(Color(17, 17, 19, 255))
        .center();
    // The toolbar doubles as the title bar: traffic lights sit inside it.
    #[cfg(target_os = "macos")]
    let builder = builder.title_bar_style(TitleBarStyle::Overlay).hidden_title(true);
    match builder.build() {
        Ok(window) => {
            let _ = window.set_focus();
        }
        Err(err) => eprintln!("[wall-x] could not open window: {err}"),
    }
}

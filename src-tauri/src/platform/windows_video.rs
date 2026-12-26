//! Live (video) wallpaper on Windows.
//!
//! Each monitor gets a borderless WebView2 window playing the video with
//! Chromium's hardware decoder. The window is re-parented into the desktop
//! so it sits behind the icons, the same technique dedicated live-wallpaper
//! apps use. It handles both the classic desktop layout and the one in
//! Windows 11 24H2+, where the icon layer moved inside `Progman`.

use super::LiveStatus;
use crate::config::FitMode;
use std::ffi::c_void;
use std::path::Path;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use windows::core::{w, BOOL, HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SHQueryUserNotificationState,
    QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SIIGBF_RESIZETOFIT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, FindWindowW, GetSystemMetrics, GetWindowLongPtrW,
    SendMessageTimeoutW, SetLayeredWindowAttributes, SetParent, SetWindowLongPtrW, SetWindowPos,
    GWL_EXSTYLE, GWL_STYLE, LWA_ALPHA, SMTO_NORMAL, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_SHOWWINDOW, WS_CAPTION, WS_CHILD, WS_EX_LAYERED,
    WS_POPUP, WS_THICKFRAME,
};

const LABEL_PREFIX: &str = "live-";

/// Where our windows go: their new parent, and the window to sit just behind.
struct DesktopHost {
    parent: HWND,
    behind: Option<HWND>,
    modern: bool,
}

unsafe extern "system" fn find_legacy_worker(top: HWND, out: LPARAM) -> BOOL {
    let has_icons =
        FindWindowExW(Some(top), None, w!("SHELLDLL_DefView"), PCWSTR::null()).is_ok();
    if has_icons {
        // The WorkerW right after the icon host is the one behind the icons.
        if let Ok(worker) = FindWindowExW(None, Some(top), w!("WorkerW"), PCWSTR::null()) {
            *(out.0 as *mut HWND) = worker;
            return BOOL(0);
        }
    }
    BOOL(1)
}

unsafe fn desktop_host() -> Option<DesktopHost> {
    let progman = FindWindowW(w!("Progman"), PCWSTR::null()).ok()?;
    // Asks Explorer to create the WorkerW layer behind the icons.
    let _ = SendMessageTimeoutW(
        progman,
        0x052C,
        WPARAM(0xD),
        LPARAM(0x1),
        SMTO_NORMAL,
        1000,
        None,
    );

    // Windows 11 24H2+: icons and the wallpaper WorkerW are children of Progman.
    if FindWindowExW(Some(progman), None, w!("WorkerW"), PCWSTR::null()).is_ok() {
        let icons =
            FindWindowExW(Some(progman), None, w!("SHELLDLL_DefView"), PCWSTR::null()).ok();
        return Some(DesktopHost {
            parent: progman,
            behind: icons,
            modern: true,
        });
    }

    // Classic layout: a top-level WorkerW sits behind the icon window.
    let mut worker = HWND::default();
    let _ = EnumWindows(
        Some(find_legacy_worker),
        LPARAM(&mut worker as *mut HWND as isize),
    );
    (!worker.is_invalid()).then_some(DesktopHost {
        parent: worker,
        behind: None,
        modern: false,
    })
}

unsafe fn attach(hwnd: HWND, host: &DesktopHost, x: i32, y: i32, w: i32, h: i32) -> Result<(), String> {
    let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
    let strip = (WS_POPUP.0 | WS_CAPTION.0 | WS_THICKFRAME.0) as isize;
    SetWindowLongPtrW(hwnd, GWL_STYLE, (style & !strip) | WS_CHILD.0 as isize);
    if host.modern {
        // Progman composes its children; they must be layered to show up.
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as isize);
        SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA).map_err(|e| e.to_string())?;
    }
    SetParent(hwnd, Some(host.parent)).map_err(|e| e.to_string())?;
    SetWindowPos(
        hwnd,
        host.behind,
        x,
        y,
        w,
        h,
        SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
    )
    .map_err(|e| e.to_string())
}

/// Percent-encodes everything except unreserved URL characters.
fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn live_windows(app: &AppHandle) -> Vec<tauri::WebviewWindow> {
    app.webview_windows()
        .into_iter()
        .filter(|(label, _)| label.starts_with(LABEL_PREFIX))
        .map(|(_, window)| window)
        .collect()
}

pub fn play(app: &AppHandle, path: &Path, fit: FitMode) -> Result<(), String> {
    stop(app);
    app.asset_protocol_scope()
        .allow_file(path)
        .map_err(|e| e.to_string())?;

    let src = format!("http://asset.localhost/{}", encode(&path.to_string_lossy()));
    let object_fit = match fit {
        FitMode::Fill => "cover",
        FitMode::Fit => "contain",
        FitMode::Stretch => "fill",
        FitMode::Center => "none",
    };
    let config = serde_json::json!({ "src": src, "fit": object_fit });
    let init = format!("window.__WALLX_LIVE = {config};");

    let host = unsafe { desktop_host() }.ok_or("Could not find the Windows desktop layer")?;
    let (origin_x, origin_y) =
        unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN)) };

    let monitors = app.available_monitors().map_err(|e| e.to_string())?;
    for (i, monitor) in monitors.iter().enumerate() {
        let window = WebviewWindowBuilder::new(
            app,
            format!("{LABEL_PREFIX}{i}"),
            WebviewUrl::App("live.html".into()),
        )
        .title("Wall-X Live")
        .initialization_script(&init)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .build()
        .map_err(|e| e.to_string())?;

        let hwnd = window.hwnd().map_err(|e| e.to_string())?;
        let pos = monitor.position();
        let size = monitor.size();
        // Child coordinates are relative to the desktop, whose origin is the
        // top-left of the whole virtual screen.
        unsafe {
            attach(
                HWND(hwnd.0 as *mut c_void),
                &host,
                pos.x - origin_x,
                pos.y - origin_y,
                size.width as i32,
                size.height as i32,
            )?;
        }
    }
    Ok(())
}

pub fn stop(app: &AppHandle) {
    for window in live_windows(app) {
        let _ = window.destroy();
    }
}

pub fn set_paused(app: &AppHandle, paused: bool) {
    let script = format!("window.__wallx && window.__wallx.setPaused({paused})");
    for window in live_windows(app) {
        let _ = window.eval(&script);
    }
}

pub fn poll(app: &AppHandle) -> LiveStatus {
    let windows = live_windows(app);
    if windows.is_empty() {
        return LiveStatus::default();
    }
    // Full-screen games, videos and presentations hide the desktop anyway.
    let covered = unsafe { SHQueryUserNotificationState() }
        .map(|s| s == QUNS_BUSY || s == QUNS_RUNNING_D3D_FULL_SCREEN || s == QUNS_PRESENTATION_MODE)
        .unwrap_or(false);
    let monitors = app.available_monitors().map(|m| m.len()).unwrap_or(windows.len());
    LiveStatus {
        active: true,
        covered,
        screens_changed: monitors != windows.len(),
    }
}

/// One frame from the video via the Windows shell's thumbnail provider.
pub fn video_frame(path: &Path, max_w: u32, max_h: u32) -> Result<image::RgbImage, String> {
    unsafe {
        let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let result = shell_thumbnail(path, max_w, max_h);
        if initialized {
            CoUninitialize();
        }
        result
    }
}

unsafe fn shell_thumbnail(path: &Path, max_w: u32, max_h: u32) -> Result<image::RgbImage, String> {
    let factory: IShellItemImageFactory =
        SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)
            .map_err(|e| e.message().to_string())?;
    let size = SIZE {
        cx: max_w as i32,
        cy: max_h as i32,
    };
    let bitmap = factory
        .GetImage(size, SIIGBF_RESIZETOFIT)
        .map_err(|e| e.message().to_string())?;

    let mut info = BITMAP::default();
    GetObjectW(
        HGDIOBJ(bitmap.0),
        std::mem::size_of::<BITMAP>() as i32,
        Some(&mut info as *mut BITMAP as *mut c_void),
    );
    let (width, height) = (info.bmWidth, info.bmHeight);
    if width <= 0 || height <= 0 {
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        return Err("Empty thumbnail".into());
    }

    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // negative = rows top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bgra = vec![0u8; (width * height * 4) as usize];
    let dc = CreateCompatibleDC(None);
    let rows = GetDIBits(
        dc,
        bitmap,
        0,
        height as u32,
        Some(bgra.as_mut_ptr() as *mut c_void),
        &mut header,
        DIB_RGB_COLORS,
    );
    let _ = DeleteDC(dc);
    let _ = DeleteObject(HGDIOBJ(bitmap.0));
    if rows == 0 {
        return Err("Could not read the thumbnail".into());
    }

    let rgb: Vec<u8> = bgra
        .chunks_exact(4)
        .flat_map(|px| [px[2], px[1], px[0]])
        .collect();
    image::RgbImage::from_raw(width as u32, height as u32, rgb).ok_or("Bad thumbnail size".into())
}

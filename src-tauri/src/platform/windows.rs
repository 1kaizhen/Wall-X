use super::{Display, Target};
use crate::config::FitMode;
use std::ffi::c_void;
use windows::core::{w, HSTRING};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_DWORD};
use windows::Win32::UI::Shell::{
    DesktopWallpaper, IDesktopWallpaper, DWPOS_CENTER, DWPOS_FILL, DWPOS_FIT, DWPOS_STRETCH,
};

/// By default Windows re-compresses JPEG wallpapers at 85% quality, which
/// visibly softens 4K images. Ask it to keep them at full quality.
pub fn init() {
    let quality: u32 = 100;
    unsafe {
        let _ = RegSetKeyValueW(
            HKEY_CURRENT_USER,
            w!("Control Panel\\Desktop"),
            w!("JPEGImportQuality"),
            REG_DWORD.0,
            Some(&quality as *const u32 as *const c_void),
            std::mem::size_of::<u32>() as u32,
        );
    }
}

/// Runs `f` with the shell's wallpaper service, with COM set up around it.
fn with_service<R>(
    f: impl FnOnce(&IDesktopWallpaper) -> windows::core::Result<R>,
) -> Result<R, String> {
    unsafe {
        // S_OK and S_FALSE both need a matching CoUninitialize; a mode clash does not.
        let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let result = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)
            .and_then(|service: IDesktopWallpaper| f(&service));
        if initialized {
            CoUninitialize();
        }
        result.map_err(|e| e.message().to_string())
    }
}

/// Connected monitors, identified by device path, in virtual-screen pixels.
pub fn displays() -> Result<Vec<Display>, String> {
    with_service(|service| unsafe {
        let mut list = Vec::new();
        for i in 0..service.GetMonitorDevicePathCount()? {
            let raw = service.GetMonitorDevicePathAt(i)?;
            let id = raw.to_string();
            CoTaskMemFree(Some(raw.0 as *const c_void));
            let Ok(id) = id else { continue };
            // Unplugged monitors are listed too, but have no area.
            let Ok(rect) = service.GetMonitorRECT(&HSTRING::from(id.as_str())) else {
                continue;
            };
            let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
            if id.is_empty() || width <= 0 || height <= 0 {
                continue;
            }
            list.push(Display {
                id,
                name: format!("Display {}", list.len() + 1),
                x: rect.left,
                y: rect.top,
                width: width as u32,
                height: height as u32,
            });
        }
        Ok(list)
    })
}

pub fn set_wallpapers(targets: &[Target], fit: FitMode) -> Result<(), String> {
    let position = match fit {
        FitMode::Fill => DWPOS_FILL,
        FitMode::Fit => DWPOS_FIT,
        FitMode::Stretch => DWPOS_STRETCH,
        FitMode::Center => DWPOS_CENTER,
    };
    with_service(|service| unsafe {
        service.SetPosition(position)?;
        for target in targets {
            service.SetWallpaper(
                &HSTRING::from(target.display.id.as_str()),
                &HSTRING::from(target.path.as_os_str()),
            )?;
        }
        Ok(())
    })
}

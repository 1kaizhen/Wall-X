use crate::config::FitMode;
use std::ffi::c_void;
use std::path::Path;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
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

pub fn set_wallpaper(path: &Path, fit: FitMode) -> Result<(), String> {
    let position = match fit {
        FitMode::Fill => DWPOS_FILL,
        FitMode::Fit => DWPOS_FIT,
        FitMode::Stretch => DWPOS_STRETCH,
        FitMode::Center => DWPOS_CENTER,
    };
    unsafe {
        // S_OK and S_FALSE both need a matching CoUninitialize; a mode clash does not.
        let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let result = (|| -> windows::core::Result<()> {
            let wallpaper: IDesktopWallpaper =
                CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;
            wallpaper.SetPosition(position)?;
            // A null monitor id applies the image to every monitor.
            wallpaper.SetWallpaper(PCWSTR::null(), &HSTRING::from(path.as_os_str()))?;
            Ok(())
        })();
        if initialized {
            CoUninitialize();
        }
        result.map_err(|e| e.message().to_string())
    }
}

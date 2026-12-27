# Wall-X

A small wallpaper manager for **macOS** and **Windows**, built with [Tauri 2](https://v2.tauri.app), Rust and React.

- Sets wallpapers through each OS's own API, on every display, at full resolution (4K, 5K, 8K…).
- **Live wallpapers:** plays MP4 / MOV videos (plus WebM on Windows) behind the desktop icons, looping, muted,
  at the video's own frame rate and resolution. Displays showing the same video share one decode.
- **Pause / Resume** from the menu bar or tray, or from the window: freezes the video and stops the timer.
- Click a wallpaper to pick it, then **Set wallpaper** to use it.
- Rotates on a schedule (or never), in order or shuffled. Shuffle shows every image once before any repeats.
- Fill / Fit / Stretch / Center.
- Three themes: Dark (true black, for OLED), Dim and White (off-white).
- **A wallpaper per display:** with more than one display connected, choose one above the gallery, then set a wallpaper.
  Unplugged displays get theirs back when they return.
- Opens at login by default (quietly, in the tray). Turn it off in Settings.
- Lives in the menu bar / system tray, with **Next Wallpaper**, **Open** and **Quit**.
  On macOS it is in the Dock only while its window is open.

## Install

| File | For |
| --- | --- |
| [`installers/dmg`](installers/dmg) | macOS (Apple silicon and Intel): open it and drag Wall-X to Applications |
| [`installers/exe`](installers/exe) | Windows 10/11: the normal installer |
| [`installers/msix`](installers/msix) | Windows: a package for testing and the Microsoft Store, see below |

None of these are signed with a paid certificate yet, so macOS and Windows warn before the first launch.

The MSIX is unsigned, so double-clicking it does not work. To try it on Windows 11, run PowerShell **as administrator**:

```powershell
Add-AppxPackage -Path .\Wall-X_0.1.0_x64.msix -AllowUnsigned
```

## Why it uses little power

| What | How |
| --- | --- |
| No webview while hidden | Closing the window **destroys** it. Only the small Rust process stays in the tray. |
| Next to no polling | The scheduler sleeps until the next change is due. Displays are only checked (every 2 s) while the window is open, a video plays, or displays have their own wallpapers. |
| Battery aware | "Pause on battery" skips scheduled changes, and freezes live wallpapers, while a laptop is unplugged. |
| Hardware video decoding | macOS plays through AVFoundation (`AVPlayerLayer`), Windows through WebView2/Chromium. Both decode on the graphics chip. |
| Paused when hidden | Live wallpapers pause when a full-screen app, the lock screen or a sleeping display hides them. |
| Display can still sleep | The video never keeps the screen awake. |
| No 4K decoding in the UI | Sizes are read from file headers. The grid shows cached 480 px thumbnails, made once, at most 2 at a time, and only for images scrolled into view. |
| Originals go straight to the OS | Images are never re-encoded. On Windows, Wall-X also sets `JPEGImportQuality=100`, so Windows stops re-compressing JPEG wallpapers to 85%. |
| Small release binary | `opt-level = "s"`, LTO, stripped symbols, only the image decoders it needs. |

## Prerequisites

- **Node.js** 20+ and npm
- **Rust** (stable), via <https://rustup.rs>
- **macOS:** Xcode Command Line Tools (`xcode-select --install`)
- **Windows:** [Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) ("Desktop development with C++") and WebView2. WebView2 is preinstalled on Windows 10/11.

See <https://v2.tauri.app/start/prerequisites/> for details.

## Develop

```bash
npm install
npm run tauri dev
```

## Build installers

```bash
npm run tauri build
```

Output goes to `src-tauri/target/release/bundle/`: `.app` / `.dmg` on macOS, `.msi` / `.exe` (NSIS) on Windows.
Build each platform's installer on that platform, or use CI (for example [tauri-action](https://github.com/tauri-apps/tauri-action)).

The MSIX is packed from the built `wall-x.exe`, on any OS:

```bash
python3 packaging/msix/build.py path/to/wall-x.exe installers/msix/Wall-X_0.1.0_x64.msix
```

For the Microsoft Store, add `--name`, `--publisher` and `--publisher-name` from Partner Center's *Product identity* page.
Microsoft signs the package when it is published.

## Tests

```bash
cd src-tauri && cargo test
```

## Project layout

```
src/                     React UI (only runs while the window is open)
  App.tsx                settings, folders, wallpaper grid
  Thumbnail.tsx          loads thumbnails lazily
  useGlider.ts           moves the highlight in tabs and option rows
  SetButton.tsx          "Set wallpaper", with a picture of the picked one
  useGlidingGrid.ts      cards glide when the number of columns changes
  Resizer.tsx            drag handle for the settings panel
  api.ts                 typed wrappers around the Rust commands
src-tauri/
  src/lib.rs             app setup, plugins, keeps running in the tray
  src/commands.rs        commands the UI calls (add folder, set wallpaper, ...)
  src/login.rs           "Open at login", including inside an MSIX package
  src/scheduler.rs       sleep-based rotation timer
  src/state.rs           shared state + next-image picking (order / shuffle bag)
  src/displays.rs        notices displays being plugged in or out
  src/library.rs         folder scan (reads headers only)
  src/thumbs.rs          cached thumbnail generation
  src/power.rs           battery detection
  src/platform/macos.rs  NSWorkspace setDesktopImageURL, per screen
  src/platform/windows.rs IDesktopWallpaper COM API, all monitors
  src/platform/macos_video.rs   live wallpaper: desktop-level windows + AVQueuePlayer/AVPlayerLooper
  src/platform/windows_video.rs live wallpaper: WebView2 windows re-parented behind the icons
  src/live.rs            starts/stops live wallpapers; watchdog for pause-when-hidden
  src/pause.rs           pause / resume (tray + UI)
  src/mp4.rs             reads a video's size from its MP4/MOV header
public/live.html, live.js  the page Windows uses to play live wallpapers
  src/tray.rs, window.rs tray menu, window that is created and destroyed on demand
  capabilities/          the permissions the UI has
packaging/msix/          MSIX manifest and the script that packs it
installers/              ready-made installers
assets/app-icon.svg      icon source; the sizes made from it are in `src-tauri/icons`
                         (`menu-bar.png` is the one-colour macOS menu bar version)
```

Settings live in the OS app-config folder (`config.json`), thumbnails in the app-cache folder.

## Known limits

- **macOS Spaces:** macOS only lets apps set the wallpaper of the *current* Space on each display. Other Spaces keep their own wallpaper.
- **Frame rate:** a live wallpaper plays at the video's own rate. On a 120 Hz display, 30 and 60 fps videos map
  cleanly onto the refresh rate, and 120 fps videos play at a full 120.
- **Live wallpapers on Windows** use the same "behind the desktop icons" technique as other live-wallpaper apps.
  If Explorer restarts, choose the wallpaper again.
- **MSIX:** Windows keeps the package's registry changes private, so the JPEG quality setting above has no effect there
  and Windows may compress JPEG wallpapers slightly.
- HEIC/TIFF files are listed on macOS (it can display them), but show no thumbnail in the grid.
- Linux is not supported yet. `platform/mod.rs` is where a backend would go.

## Credits

Icons: [Solar](https://www.figma.com/community/file/1166831539721848736) by 480 Design, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).

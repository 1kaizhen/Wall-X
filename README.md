# Wall-X

A small wallpaper manager for **macOS** and **Windows**, built with [Tauri 2](https://v2.tauri.app), Rust and React.

- Sets wallpapers through each OS's own API, on every display, at full resolution (4K, 5K, 8K…).
- Rotates on a schedule (or never), in order or shuffled. Shuffle shows every image once before any repeats.
- Fill / Fit / Stretch / Center.
- Lives in the menu bar / system tray, with **Next Wallpaper**, **Open** and **Quit**.
- Can open at login (starts hidden in the tray).

## Why it uses little power

| What | How |
| --- | --- |
| No webview while hidden | Closing the window **destroys** it. Only the small Rust process stays in the tray. |
| No polling | The scheduler sleeps until the next change is due and uses no CPU in between. |
| Battery aware | "Pause on battery" skips scheduled changes while a laptop is unplugged. |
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

## Tests

```bash
cd src-tauri && cargo test
```

## Project layout

```
src/                     React UI (only runs while the window is open)
  App.tsx                settings, folders, wallpaper grid
  Thumbnail.tsx          loads thumbnails lazily
  api.ts                 typed wrappers around the Rust commands
src-tauri/
  src/lib.rs             app setup, plugins, keeps running in the tray
  src/commands.rs        commands the UI calls (add folder, set wallpaper, ...)
  src/scheduler.rs       sleep-based rotation timer
  src/state.rs           shared state + next-image picking (order / shuffle bag)
  src/library.rs         folder scan (reads headers only)
  src/thumbs.rs          cached thumbnail generation
  src/power.rs           battery detection
  src/platform/macos.rs  NSWorkspace setDesktopImageURL, per screen
  src/platform/windows.rs IDesktopWallpaper COM API, all monitors
  src/tray.rs, window.rs tray menu, window that is created and destroyed on demand
  capabilities/          the permissions the UI has
assets/app-icon.svg      icon source (`npx tauri icon assets/app-icon.svg` to regenerate)
```

Settings live in the OS app-config folder (`config.json`), thumbnails in the app-cache folder.

## Known limits

- **macOS Spaces:** macOS only lets apps set the wallpaper of the *current* Space on each display. Other Spaces keep their own wallpaper.
- HEIC/TIFF files are listed on macOS (it can display them), but show no thumbnail in the grid.
- Linux is not supported yet. `platform/mod.rs` is where a backend would go.

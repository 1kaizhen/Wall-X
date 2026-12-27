import { convertFileSrc, invoke } from "@tauri-apps/api/core";

export type FitMode = "fill" | "fit" | "stretch" | "center";

/** Dark is true black; light is off-white. */
export type Theme = "dark" | "dim" | "light";

export interface Settings {
  intervalMinutes: number;
  shuffle: boolean;
  fit: FitMode;
  pauseOnBattery: boolean;
  theme: Theme;
}

export type MediaKind = "image" | "video";

export interface MediaInfo {
  path: string;
  name: string;
  /** 0 when a video's size could not be read. */
  width: number;
  height: number;
  kind: MediaKind;
}

export interface Display {
  id: string;
  name: string;
  width: number;
  height: number;
  wallpaper: string | null;
}

export interface Snapshot {
  folders: string[];
  settings: Settings;
  /** Connected displays, left to right. */
  displays: Display[];
  items: MediaInfo[];
  paused: boolean;
}

export const api = {
  getState: () => invoke<Snapshot>("get_state"),
  addFolder: (path: string) => invoke<Snapshot>("add_folder", { path }),
  removeFolder: (path: string) => invoke<Snapshot>("remove_folder", { path }),
  rescan: () => invoke<Snapshot>("rescan"),
  /** `display` is a display id, or null for every display. */
  setWallpaper: (path: string, display: string | null) => invoke<void>("set_wallpaper", { path, display }),
  setPaused: (paused: boolean) => invoke<Snapshot>("set_paused", { paused }),
  openAtLogin: () => invoke<boolean>("open_at_login"),
  setOpenAtLogin: (on: boolean) => invoke<boolean>("set_open_at_login", { on }),
  updateSettings: (settings: Settings) => invoke<Snapshot>("update_settings", { settings }),
};

// Thumbnail URLs are cached for the life of the window so scrolling never
// asks the backend twice for the same image.
const thumbCache = new Map<string, Promise<string>>();

export function thumbnailUrl(path: string): Promise<string> {
  let url = thumbCache.get(path);
  if (!url) {
    url = invoke<string>("get_thumbnail", { path }).then((file) => convertFileSrc(file));
    url.catch(() => thumbCache.delete(path));
    thumbCache.set(path, url);
  }
  return url;
}

export function resolutionLabel(width: number, height: number): string | null {
  const long = Math.max(width, height);
  if (long >= 7680) return "8K";
  if (long >= 6016) return "6K";
  if (long >= 5120) return "5K";
  if (long >= 3840) return "4K";
  return null;
}

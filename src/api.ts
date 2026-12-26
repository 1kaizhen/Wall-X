import { convertFileSrc, invoke } from "@tauri-apps/api/core";

export type FitMode = "fill" | "fit" | "stretch" | "center";

export interface Settings {
  intervalMinutes: number;
  shuffle: boolean;
  fit: FitMode;
  pauseOnBattery: boolean;
}

export interface ImageInfo {
  path: string;
  name: string;
  width: number;
  height: number;
}

export interface Snapshot {
  folders: string[];
  settings: Settings;
  current: string | null;
  images: ImageInfo[];
}

export const api = {
  getState: () => invoke<Snapshot>("get_state"),
  addFolder: (path: string) => invoke<Snapshot>("add_folder", { path }),
  removeFolder: (path: string) => invoke<Snapshot>("remove_folder", { path }),
  rescan: () => invoke<Snapshot>("rescan"),
  setWallpaper: (path: string) => invoke<void>("set_wallpaper", { path }),
  next: () => invoke<void>("next_wallpaper"),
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

export const isUhd = (img: ImageInfo) => Math.max(img.width, img.height) >= 3840;

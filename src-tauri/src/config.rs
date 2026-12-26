use serde::{Deserialize, Serialize};
use crate::platform::Display;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// How the image is laid out on screens whose aspect ratio differs from it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FitMode {
    #[default]
    Fill,
    Fit,
    Stretch,
    Center,
}

/// Colours of the Wall-X window. The matching palettes are in `styles.css`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// True black, for OLED screens.
    Dark,
    #[default]
    Dim,
    /// Off-white.
    Light,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// 0 turns automatic rotation off.
    pub interval_minutes: u32,
    pub shuffle: bool,
    pub fit: FitMode,
    /// Skip scheduled changes while a laptop runs on battery.
    pub pause_on_battery: bool,
    pub theme: Theme,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            interval_minutes: 30,
            shuffle: true,
            fit: FitMode::Fill,
            pause_on_battery: true,
            theme: Theme::default(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub folders: Vec<PathBuf>,
    pub settings: Settings,
    /// Opening at login was switched on once; from then on it is the user's choice.
    pub login_item_set_up: bool,
    #[serde(flatten)]
    pub layout: Layout,
}

/// Which wallpaper goes on which display.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Layout {
    /// Shown on every display that has no wallpaper of its own.
    pub current: Option<PathBuf>,
    /// Display id -> its own wallpaper. Unplugged displays keep their entry.
    pub displays: BTreeMap<String, PathBuf>,
}

impl Layout {
    pub fn on(&self, display_id: &str) -> Option<&PathBuf> {
        self.displays.get(display_id).or(self.current.as_ref())
    }

    /// Puts `path` on one display, or on all of them when `target` is `None`.
    pub fn assign(&mut self, path: PathBuf, target: Option<&str>, connected: &[Display]) {
        match (target, connected) {
            (Some(id), _) => {
                self.displays.insert(id.to_owned(), path);
            }
            // On the only connected display, leave the unplugged ones as they were.
            (None, [only]) if !self.displays.is_empty() => {
                self.displays.insert(only.id.clone(), path);
            }
            _ => {
                self.displays.clear();
                self.current = Some(path);
            }
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Writes to a temp file and renames it, so a crash never leaves half a config.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let tmp = path.with_extension("json.tmp");
        let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        fs::write(&tmp, json).map_err(|e| e.to_string())?;
        fs::rename(&tmp, path).map_err(|e| e.to_string())
    }
}

use serde::{Deserialize, Serialize};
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

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// 0 turns automatic rotation off.
    pub interval_minutes: u32,
    pub shuffle: bool,
    pub fit: FitMode,
    /// Skip scheduled changes while a laptop runs on battery.
    pub pause_on_battery: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            interval_minutes: 30,
            shuffle: true,
            fit: FitMode::Fill,
            pause_on_battery: true,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub folders: Vec<PathBuf>,
    pub settings: Settings,
    pub current: Option<PathBuf>,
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

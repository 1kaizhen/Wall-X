use crate::config::Config;
use crate::library::ImageInfo;
use std::path::PathBuf;
use std::sync::Mutex;
use tokio::sync::{Notify, Semaphore};

pub struct Inner {
    pub config: Config,
    pub images: Vec<ImageInfo>,
    /// Shuffle bag: every image is shown once before any repeats.
    pub bag: Vec<String>,
}

pub struct AppState {
    pub inner: Mutex<Inner>,
    /// Wakes the scheduler so it restarts its countdown with new settings.
    pub reschedule: Notify,
    /// Caps parallel thumbnail decodes, keeping CPU spikes (and fans) down.
    pub thumb_permits: Semaphore,
    pub config_path: PathBuf,
    pub thumb_dir: PathBuf,
}

impl AppState {
    pub fn new(config: Config, config_path: PathBuf, thumb_dir: PathBuf) -> Self {
        Self {
            inner: Mutex::new(Inner {
                config,
                images: Vec::new(),
                bag: Vec::new(),
            }),
            reschedule: Notify::new(),
            thumb_permits: Semaphore::new(2),
            config_path,
            thumb_dir,
        }
    }

    pub fn save(&self, inner: &Inner) -> Result<(), String> {
        inner.config.save(&self.config_path)
    }
}

impl Inner {
    /// Picks the next image: in name order, or from the shuffle bag.
    pub fn pick_next(&mut self) -> Option<String> {
        if self.images.is_empty() {
            return None;
        }
        let current = self
            .config
            .current
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned());

        if !self.config.settings.shuffle {
            let next = current
                .and_then(|c| self.images.iter().position(|i| i.path == c))
                .map(|idx| (idx + 1) % self.images.len())
                .unwrap_or(0);
            return Some(self.images[next].path.clone());
        }

        if self.bag.is_empty() {
            self.bag = self
                .images
                .iter()
                .map(|i| i.path.clone())
                .filter(|p| Some(p) != current.as_ref() || self.images.len() == 1)
                .collect();
            fastrand::shuffle(&mut self.bag);
        }
        self.bag.pop()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inner_with(n: usize, shuffle: bool) -> Inner {
        let mut config = Config::default();
        config.settings.shuffle = shuffle;
        Inner {
            config,
            images: (0..n)
                .map(|i| ImageInfo {
                    path: format!("/w/{i}.jpg"),
                    name: format!("{i}.jpg"),
                    width: 3840,
                    height: 2160,
                })
                .collect(),
            bag: Vec::new(),
        }
    }

    #[test]
    fn sequential_wraps_around() {
        let mut inner = inner_with(3, false);
        inner.config.current = Some("/w/2.jpg".into());
        assert_eq!(inner.pick_next().as_deref(), Some("/w/0.jpg"));
    }

    #[test]
    fn shuffle_shows_every_image_before_repeating() {
        let mut inner = inner_with(5, true);
        inner.config.current = Some("/w/0.jpg".into());
        let mut seen: Vec<String> = (0..4).map(|_| inner.pick_next().unwrap()).collect();
        seen.sort();
        assert_eq!(seen, ["/w/1.jpg", "/w/2.jpg", "/w/3.jpg", "/w/4.jpg"]);
    }

    #[test]
    fn empty_library_picks_nothing() {
        assert!(inner_with(0, true).pick_next().is_none());
    }
}

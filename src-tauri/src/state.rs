use crate::config::{Config, FitMode, Layout};
use crate::library::MediaInfo;
use crate::platform::{Display, Target};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::Mutex;
use tokio::sync::{Notify, Semaphore};

pub struct Inner {
    pub config: Config,
    pub items: Vec<MediaInfo>,
    /// Shuffle bag: every wallpaper is shown once before any repeats.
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
    /// Bumped whenever the live wallpaper starts or stops; ends old watchdogs.
    pub live_gen: AtomicU64,
    /// The videos playing right now, or `None` when no live wallpaper runs.
    pub live_plan: Mutex<Option<(Vec<Target>, FitMode)>>,
    /// Displays connected when we last looked.
    pub displays: Mutex<Vec<Display>>,
    /// Wakes the display watcher when it may have something to watch for.
    pub watch_displays: Notify,
    /// Only one wallpaper change runs at a time.
    pub apply_lock: tokio::sync::Mutex<()>,
    /// User pressed Pause: the video freezes and the timer stops.
    pub paused: AtomicBool,
    /// Tells the watchdog its idea of the play/pause state is out of date.
    pub pause_dirty: AtomicBool,
}

impl AppState {
    pub fn new(config: Config, config_path: PathBuf, thumb_dir: PathBuf) -> Self {
        Self {
            inner: Mutex::new(Inner {
                config,
                items: Vec::new(),
                bag: Vec::new(),
            }),
            reschedule: Notify::new(),
            thumb_permits: Semaphore::new(2),
            config_path,
            thumb_dir,
            live_gen: AtomicU64::new(0),
            live_plan: Mutex::new(None),
            displays: Mutex::new(Vec::new()),
            watch_displays: Notify::new(),
            apply_lock: tokio::sync::Mutex::new(()),
            paused: AtomicBool::new(false),
            pause_dirty: AtomicBool::new(false),
        }
    }

    pub fn save(&self, inner: &Inner) -> Result<(), String> {
        inner.config.save(&self.config_path)
    }
}

impl Inner {
    /// Picks the wallpaper after `after`, or one from the shuffle bag.
    /// A new bag leaves out `shown` when there is anything else to show.
    fn pick_next(&mut self, after: Option<&str>, shown: &[String]) -> Option<String> {
        let pool: Vec<String> = self.items.iter().map(|i| i.path.clone()).collect();
        if !self.config.settings.shuffle {
            let next = after
                .and_then(|a| pool.iter().position(|p| p == a))
                .map_or(0, |i| (i + 1) % pool.len());
            return pool.get(next).cloned();
        }
        // Skip what is already showing, unless there is nothing else.
        let fresh = |bag: &[String]| bag.iter().rposition(|p| !shown.contains(p));
        if fresh(&self.bag).is_none() {
            self.bag = pool.iter().filter(|p| !shown.contains(p)).cloned().collect();
            if self.bag.is_empty() {
                self.bag = pool;
            }
            fastrand::shuffle(&mut self.bag);
        }
        let pick = fresh(&self.bag).or(self.bag.len().checked_sub(1))?;
        Some(self.bag.remove(pick))
    }

    /// Moves `layout` on by one change. Displays that share a wallpaper keep
    /// sharing; displays with their own each get a different next one.
    pub fn advance(&mut self, layout: &mut Layout, connected: &[Display]) -> Result<(), String> {
        const EMPTY: &str = "No wallpapers yet. Add a folder in Wall-X first.";
        let text = |p: &PathBuf| p.to_string_lossy().into_owned();
        if layout.displays.is_empty() {
            let current = layout.current.as_ref().map(text);
            let shown: Vec<String> = current.iter().cloned().collect();
            let next = self.pick_next(current.as_deref(), &shown).ok_or(EMPTY)?;
            layout.current = Some(next.into());
            return Ok(());
        }
        let mut shown: Vec<String> = connected.iter().filter_map(|d| layout.on(&d.id)).map(text).collect();
        for display in connected {
            let next = self.pick_next(shown.last().map(String::as_str), &shown).ok_or(EMPTY)?;
            layout.displays.insert(display.id.clone(), next.clone().into());
            shown.push(next);
        }
        Ok(())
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
            items: (0..n)
                .map(|i| MediaInfo {
                    path: format!("/w/{i}.jpg"),
                    name: format!("{i}.jpg"),
                    width: 3840,
                    height: 2160,
                    kind: crate::library::MediaKind::Image,
                })
                .collect(),
            bag: Vec::new(),
        }
    }

    fn displays(ids: &[&str]) -> Vec<Display> {
        ids.iter()
            .map(|id| Display {
                id: id.to_string(),
                name: id.to_string(),
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            })
            .collect()
    }

    fn shared(path: &str) -> Layout {
        Layout {
            current: Some(path.into()),
            ..Default::default()
        }
    }

    fn on(layout: &Layout, id: &str) -> String {
        layout.on(id).unwrap().to_string_lossy().into_owned()
    }

    #[test]
    fn sequential_wraps_around() {
        let mut inner = inner_with(3, false);
        let mut layout = shared("/w/2.jpg");
        inner.advance(&mut layout, &displays(&["a"])).unwrap();
        assert_eq!(layout, shared("/w/0.jpg"));
    }

    #[test]
    fn shuffle_shows_every_image_before_repeating() {
        let mut inner = inner_with(5, true);
        let mut layout = shared("/w/0.jpg");
        let mut seen: Vec<String> = (0..4)
            .map(|_| {
                inner.advance(&mut layout, &displays(&["a"])).unwrap();
                on(&layout, "a")
            })
            .collect();
        seen.sort();
        assert_eq!(seen, ["/w/1.jpg", "/w/2.jpg", "/w/3.jpg", "/w/4.jpg"]);
    }

    #[test]
    fn shuffle_never_repeats_one_set_by_hand() {
        for _ in 0..50 {
            let mut inner = inner_with(3, true);
            inner.config.layout = shared("/w/0.jpg");
            let one = displays(&["a"]);
            let mut layout = inner.config.layout.clone();
            inner.advance(&mut layout, &one).unwrap();
            // Set the one that is still waiting in the bag.
            let waiting = inner.bag[0].clone();
            layout.assign(waiting.clone().into(), None, &one);
            inner.advance(&mut layout, &one).unwrap();
            assert_ne!(on(&layout, "a"), waiting);
        }
    }

    #[test]
    fn empty_library_picks_nothing() {
        let mut layout = Layout::default();
        assert!(inner_with(0, true).advance(&mut layout, &displays(&["a"])).is_err());
        assert!(inner_with(0, false).advance(&mut layout, &displays(&["a"])).is_err());
    }

    #[test]
    fn displays_with_their_own_wallpaper_stay_different() {
        for shuffle in [false, true] {
            let mut inner = inner_with(4, shuffle);
            let both = displays(&["a", "b"]);
            let mut layout = shared("/w/0.jpg");
            layout.assign("/w/1.jpg".into(), Some("b"), &both);
            assert_eq!((on(&layout, "a"), on(&layout, "b")), ("/w/0.jpg".into(), "/w/1.jpg".into()));
            inner.advance(&mut layout, &both).unwrap();
            let mut seen = [on(&layout, "a"), on(&layout, "b")];
            seen.sort();
            assert_eq!(seen, ["/w/2.jpg", "/w/3.jpg"]);
        }
    }

    #[test]
    fn unplugged_display_keeps_its_wallpaper() {
        let mut layout = shared("/w/0.jpg");
        layout.assign("/w/1.jpg".into(), Some("b"), &displays(&["a", "b"]));
        layout.assign("/w/2.jpg".into(), None, &displays(&["a"]));
        assert_eq!((on(&layout, "a"), on(&layout, "b")), ("/w/2.jpg".into(), "/w/1.jpg".into()));
        // With both connected, "all displays" really means all.
        layout.assign("/w/3.jpg".into(), None, &displays(&["a", "b"]));
        assert_eq!(layout, shared("/w/3.jpg"));
    }

    #[test]
    fn reads_older_configs() {
        let config: Config = serde_json::from_str(r#"{"folders":["/w"],"active":["/w/1.jpg"],"current":"/w/0.jpg"}"#).unwrap();
        assert_eq!(config.layout, shared("/w/0.jpg"));
        assert_eq!(config.settings.theme, crate::config::Theme::Dim);
        let saved = serde_json::to_string(&config).unwrap();
        let again: Config = serde_json::from_str(&saved).unwrap();
        assert_eq!(again.layout, config.layout);
    }
}

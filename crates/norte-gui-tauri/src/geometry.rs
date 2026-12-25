//! The window's size and whether it was maximized, kept across runs in
//! `<state dir>/window.json`. Not its POSITION: Wayland never tells a client
//! where its window is nor lets it choose, so a saved position would work on
//! X11 and Windows and silently do nothing on the most common Linux desktop.
//!
//! Sizes are LOGICAL pixels, so a file written at 100 % restores the same
//! window at 200 %.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The smallest window `tauri.conf.json` allows; a saved size below it is
/// a corrupt file, not a choice.
pub const MIN: (f64, f64) = (640.0, 400.0);

/// Larger than any screen: a saved size above it is a corrupt file.
const MAX: f64 = 32_768.0;

/// What is kept between runs.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Geometry {
    /// Logical width of the window when NOT maximized.
    pub width: f64,
    /// Logical height of the window when NOT maximized.
    pub height: f64,
    /// Whether it was maximized when it closed.
    pub maximized: bool,
}

impl Geometry {
    /// The saved geometry, if its size is one a window can have.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let g: Self = serde_json::from_str(text).ok()?;
        sane(g.width, g.height).then_some(g)
    }

    /// The size to open with on a screen of `screen` logical pixels: the
    /// saved one, shrunk to fit if the screen is now smaller (a laptop
    /// unplugged from its monitor), never below [`MIN`].
    #[must_use]
    pub fn fit(self, screen: Option<(f64, f64)>) -> (f64, f64) {
        let (w, h) = screen.map_or((self.width, self.height), |(sw, sh)| {
            (self.width.min(sw), self.height.min(sh))
        });
        (w.max(MIN.0), h.max(MIN.1))
    }
}

fn sane(w: f64, h: f64) -> bool {
    (MIN.0..=MAX).contains(&w) && (MIN.1..=MAX).contains(&h)
}

/// The size to restore to while the window is maximized.
///
/// Fed every resize. A maximized window's size is the screen's, so it is
/// only recorded while NOT maximized — but the toolkit may report the
/// maximized size a moment before it reports the window maximized (GTK sends
/// the two as separate events, in no promised order). So it keeps the one
/// before as well, and [`Tracker::restored`] skips the newest when it is the
/// size the maximized window has now.
#[derive(Debug, Default)]
pub struct Tracker {
    last: Option<(f64, f64)>,
    before: Option<(f64, f64)>,
}

impl Tracker {
    /// Starts from the size the window was opened with.
    #[must_use]
    pub fn new(size: (f64, f64)) -> Self {
        Self {
            last: Some(size),
            before: None,
        }
    }

    /// A resize to `size`, `maximized` or not. Minimized windows report
    /// sizes that mean nothing; those fall under [`MIN`] and are dropped.
    pub fn resized(&mut self, size: (f64, f64), maximized: bool) {
        if maximized || !sane(size.0, size.1) || self.last == Some(size) {
            return;
        }
        self.before = self.last;
        self.last = Some(size);
    }

    /// What to save when closing with the window at `now`.
    #[must_use]
    pub fn closing(&self, now: (f64, f64), maximized: bool) -> Option<Geometry> {
        let (width, height) = if maximized {
            match (self.last, self.before) {
                (Some(l), Some(b)) if l == now => b,
                (Some(l), _) if l != now => l,
                _ => return None,
            }
        } else {
            now
        };
        sane(width, height).then_some(Geometry {
            width,
            height,
            maximized,
        })
    }
}

/// Where the geometry lives, if there is a state directory.
#[must_use]
pub fn path() -> Option<PathBuf> {
    norte_config::dirs::state_dir().map(|d| d.join("window.json"))
}

/// The saved geometry; a missing or broken file is none (the window then
/// opens at `tauri.conf.json`'s size).
#[must_use]
pub fn load(path: &Path) -> Option<Geometry> {
    Geometry::parse(&std::fs::read_to_string(path).ok()?)
}

/// Writes `g` through a temp file and a rename, so a crash mid-write leaves
/// the previous file.
///
/// # Errors
/// Creating the directory, writing or renaming failed.
pub fn save(path: &Path, g: &Geometry) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    let text = serde_json::to_string(g).map_err(std::io::Error::other)?;
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const G: Geometry = Geometry {
        width: 1000.0,
        height: 700.0,
        maximized: false,
    };

    #[test]
    fn a_saved_file_round_trips() {
        let dir = std::env::temp_dir().join(format!("norte-geom-{}", std::process::id()));
        let p = dir.join("state").join("window.json");
        save(&p, &G).expect("saves");
        assert_eq!(load(&p), Some(G));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_broken_or_impossible_file_is_ignored() {
        for text in [
            "",
            "{",
            r#"{"width":10,"height":700,"maximized":false}"#,
            r#"{"width":1000,"height":1e9,"maximized":false}"#,
            r#"{"width":"x","height":700,"maximized":false}"#,
        ] {
            assert_eq!(Geometry::parse(text), None, "{text}");
        }
    }

    #[test]
    fn the_size_shrinks_to_a_smaller_screen_and_never_below_the_minimum() {
        assert_eq!(G.fit(None), (1000.0, 700.0));
        assert_eq!(G.fit(Some((1920.0, 1080.0))), (1000.0, 700.0));
        assert_eq!(G.fit(Some((800.0, 600.0))), (800.0, 600.0));
        assert_eq!(G.fit(Some((300.0, 200.0))), MIN);
    }

    #[test]
    fn closing_unmaximized_saves_the_size_it_has() {
        let t = Tracker::new((1200.0, 800.0));
        assert_eq!(
            t.closing((900.0, 650.0), false),
            Some(Geometry {
                width: 900.0,
                height: 650.0,
                maximized: false
            })
        );
    }

    /// The maximized size must never become the size to restore to: the
    /// next run would open a window the size of the screen, not maximized.
    #[test]
    fn closing_maximized_saves_the_size_before_maximizing() {
        let screen = (1920.0, 1050.0);
        // The flag first, then the size.
        let mut t = Tracker::new((1200.0, 800.0));
        t.resized((900.0, 650.0), false);
        t.resized(screen, true);
        assert_eq!(
            t.closing(screen, true).map(|g| (g.width, g.height)),
            Some((900.0, 650.0))
        );
        // The size first, still flagged as not maximized.
        let mut t = Tracker::new((1200.0, 800.0));
        t.resized((900.0, 650.0), false);
        t.resized(screen, false);
        let g = t.closing(screen, true).expect("a geometry");
        assert_eq!((g.width, g.height, g.maximized), (900.0, 650.0, true));
    }

    #[test]
    fn a_minimized_window_does_not_record_its_size() {
        let mut t = Tracker::new((1200.0, 800.0));
        t.resized((0.0, 0.0), false);
        t.resized((1.0, 1.0), false);
        assert_eq!(
            t.closing((1920.0, 1050.0), true).map(|g| g.width),
            Some(1200.0)
        );
    }
}

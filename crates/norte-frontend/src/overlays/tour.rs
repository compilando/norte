//! The tour (ADR 0210): six stops, each lighting one area of the screen
//! with a note that names the reader's OWN chords.
//!
//! Pure: the stops, their texts and which commands they teach. Each
//! frontend resolves an [`Area`] to its geometry and paints the spotlight;
//! a stop whose area is not on screen says where to find it instead.

use norte_i18n::{Lang, t_in};

/// One stop, in the order they are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// The two listings and switching between them.
    Listings,
    /// Copy and move between panels.
    CopyMove,
    /// The menu bar.
    Menu,
    /// Places and favorites.
    Places,
    /// The command box and the assistant.
    BoxAndAssistant,
    /// Undo.
    Undo,
}

/// The stops, in order.
pub const STOPS: [Stop; 6] = [
    Stop::Listings,
    Stop::CopyMove,
    Stop::Menu,
    Stop::Places,
    Stop::BoxAndAssistant,
    Stop::Undo,
];

/// What a stop lights.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Area {
    /// The listings.
    Listings,
    /// The menu bar.
    MenuBar,
    /// The places sidebar.
    Places,
    /// The command box.
    CommandBox,
}

impl Area {
    /// Its wire name, for a renderer.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Listings => "listings",
            Self::MenuBar => "menubar",
            Self::Places => "places",
            Self::CommandBox => "commandbox",
        }
    }
}

impl Stop {
    /// The area it lights; `None` for a stop about no particular place.
    #[must_use]
    pub fn area(self) -> Option<Area> {
        match self {
            Self::Listings | Self::CopyMove => Some(Area::Listings),
            Self::Menu => Some(Area::MenuBar),
            Self::Places => Some(Area::Places),
            Self::BoxAndAssistant => Some(Area::CommandBox),
            Self::Undo => None,
        }
    }

    /// The commands whose chords its note names.
    #[must_use]
    pub fn commands(self) -> &'static [&'static str] {
        match self {
            Self::Listings => &["pane.switch"],
            Self::CopyMove => &["pane.copy", "pane.move"],
            Self::Menu => &["app.menu"],
            Self::Places => &["layout.places", "pane.hotlist"],
            Self::BoxAndAssistant => &["app.orders", "layout.assistant"],
            Self::Undo => &["app.undo"],
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Listings => "listings",
            Self::CopyMove => "copy-move",
            Self::Menu => "menu",
            Self::Places => "places",
            Self::BoxAndAssistant => "box",
            Self::Undo => "undo",
        }
    }
}

/// One command its note names: what it does and the reader's chord, or
/// where to find it when their preset binds none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TourKey {
    /// What the command does (`help-cmd-*`).
    pub label: String,
    /// The chord, painted; `None` when unbound.
    pub chord: Option<String>,
}

/// What a frontend paints for the current stop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TourView {
    /// `n/6 · title`.
    pub title: String,
    /// What it is for.
    pub text: String,
    /// The commands, with the reader's chords.
    pub keys: Vec<TourKey>,
    /// What to light, if it is on screen.
    pub area: Option<Area>,
    /// Where to find it, when its area is not on screen.
    pub where_: Option<String>,
    /// How to move on: Enter, Backspace, Esc.
    pub hint: String,
    /// Said for a command with no chord.
    pub unbound: String,
    /// 0-based position.
    pub index: usize,
    /// How many stops.
    pub count: usize,
}

/// What a key or a click does to the tour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TourInput {
    /// Enter, →, a click: the next stop (past the last, it closes).
    Next,
    /// Backspace, ←: the previous stop.
    Back,
    /// Esc: leave.
    Leave,
}

/// The tour in progress.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tour {
    at: usize,
}

impl Tour {
    /// At the first stop.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The current stop.
    #[must_use]
    pub fn stop(&self) -> Stop {
        STOPS[self.at.min(STOPS.len() - 1)]
    }

    /// Applies `input`; `false` when the tour is over.
    pub fn apply(&mut self, input: TourInput) -> bool {
        match input {
            TourInput::Next if self.at + 1 >= STOPS.len() => false,
            TourInput::Next => {
                self.at += 1;
                true
            }
            TourInput::Back => {
                self.at = self.at.saturating_sub(1);
                true
            }
            TourInput::Leave => false,
        }
    }

    /// What to paint. `chord` names a command's chord in the reader's keymap
    /// (`palette::first_chord`); `shown` says whether an area is on screen
    /// now.
    #[must_use]
    pub fn view(
        &self,
        lang: Lang,
        chord: &dyn Fn(&str) -> Option<String>,
        shown: &dyn Fn(Area) -> bool,
    ) -> TourView {
        let stop = self.stop();
        let key = stop.key();
        let area = stop.area().filter(|a| shown(*a));
        let where_ = stop
            .area()
            .filter(|a| !shown(*a))
            .map(|a| t_in(lang, &format!("tour-where-{}", a.id())));
        TourView {
            title: format!(
                "{}/{} · {}",
                self.at + 1,
                STOPS.len(),
                t_in(lang, &format!("tour-{key}-title"))
            ),
            text: t_in(lang, &format!("tour-{key}-text")),
            keys: stop
                .commands()
                .iter()
                .map(|cmd| TourKey {
                    label: t_in(lang, &format!("help-cmd-{}", cmd.replace('.', "-"))),
                    chord: chord(cmd),
                })
                .collect(),
            area,
            where_,
            hint: t_in(lang, "tour-hint"),
            unbound: t_in(lang, "tour-unbound"),
            index: self.at,
            count: STOPS.len(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::Effective;
    use crate::palette::first_chord;

    fn effective(preset: &str) -> Effective {
        use crate::keymap::{CATALOGUE, Screen, parse_keymap, presets};
        let kf = parse_keymap(presets::source(preset).expect("preset")).expect("parses");
        let known: Vec<&str> = CATALOGUE.iter().map(|d| d.name).collect();
        Effective::build_for(&kf, &[], &known, Screen::Browse).expect("builds")
    }

    #[test]
    fn six_stops_in_order_and_past_the_last_it_closes() {
        let mut t = Tour::new();
        let mut seen = vec![t.stop()];
        while t.apply(TourInput::Next) {
            seen.push(t.stop());
        }
        assert_eq!(seen, STOPS);
        let mut t = Tour::new();
        assert!(t.apply(TourInput::Back), "back on the first stays");
        assert_eq!(t.stop(), Stop::Listings);
        assert!(!t.apply(TourInput::Leave));
    }

    /// The chord is the reader's: F5 in orthodox; vim's own `y`-style
    /// binding wherever it differs. Never hard-coded text.
    #[test]
    fn the_chords_come_from_the_readers_keymap() {
        let mut t = Tour::new();
        t.apply(TourInput::Next);
        let eff = effective("orthodox");
        let v = t.view(Lang::En, &|c| first_chord(c, &eff), &|_| true);
        assert_eq!(v.keys[0].chord.as_deref(), Some("F5"), "{v:?}");
        assert_eq!(v.area, Some(Area::Listings));
        assert!(v.title.starts_with("2/6 · "), "{}", v.title);
    }

    /// A command the preset does not bind says so, never a made-up chord.
    #[test]
    fn an_unbound_command_has_no_chord() {
        let t = Tour::new();
        let v = t.view(Lang::En, &|_| None, &|_| true);
        assert!(v.keys.iter().all(|k| k.chord.is_none()));
        assert!(!v.unbound.is_empty());
    }

    /// A hidden area lights nothing and says where to find it.
    #[test]
    fn a_hidden_area_says_where_to_find_it() {
        let mut t = Tour::new();
        while t.stop() != Stop::Places {
            t.apply(TourInput::Next);
        }
        let v = t.view(Lang::En, &|_| None, &|a| a != Area::Places);
        assert_eq!(v.area, None);
        assert!(v.where_.as_deref().is_some_and(|w| !w.is_empty()));
        let v = t.view(Lang::En, &|_| None, &|_| true);
        assert_eq!(v.area, Some(Area::Places));
        assert_eq!(v.where_, None);
    }

    /// Every text exists in both languages: a missing key paints its id.
    #[test]
    fn every_stop_is_written_in_both_languages() {
        for lang in [Lang::En, Lang::Es] {
            let mut t = Tour::new();
            loop {
                let v = t.view(lang, &|_| None, &|_| false);
                for s in [&v.title, &v.text, &v.hint, &v.unbound]
                    .into_iter()
                    .chain(v.where_.as_ref())
                    .chain(v.keys.iter().map(|k| &k.label))
                {
                    assert!(
                        !s.contains("tour-") && !s.contains("help-cmd-"),
                        "{lang:?}: {s}"
                    );
                }
                if !t.apply(TourInput::Next) {
                    break;
                }
            }
        }
    }

    /// Every command a stop teaches is in the catalogue.
    #[test]
    fn every_command_exists() {
        for s in STOPS {
            for c in s.commands() {
                assert!(crate::keymap::CATALOGUE.iter().any(|d| d.name == *c), "{c}");
            }
        }
    }
}

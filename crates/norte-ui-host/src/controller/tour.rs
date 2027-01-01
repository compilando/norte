//! The tour (ADR 0210): the shared model's stops, with the reader's chords.
//!
//! Part of `controller`, like `wizard.rs`. The renderer knows what is
//! painted, so the host sends the stop's area and the "where to find it"
//! text together and the renderer picks (`TourView`).

// Same `impl State` split as its siblings (see `layout.rs`).
#[allow(clippy::wildcard_imports)]
use super::*;

use norte_frontend::tour::{Tour, TourInput};

impl State {
    /// `app.tour`: from the first stop.
    pub(super) fn open_tour(&mut self) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        self.tour = Some(Tour::new());
        (self.applied(), vec![self.parche_tour()])
    }

    /// A key, a click or a button; past the last stop or `Leave`, it closes.
    pub(super) fn tour_input(
        &mut self,
        input: TourInput,
    ) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        let Some(t) = self.tour.as_mut() else {
            return (Self::stale(StaleAction::Modal), Vec::new());
        };
        if !t.apply(input) {
            self.tour = None;
        }
        (self.applied(), vec![self.parche_tour()])
    }

    /// While the tour is up every key is its own: it SHOWS the screen.
    pub(super) fn key_in_tour(
        &mut self,
        k: &crate::keys::KeyInput,
    ) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        let plain = !k.ctrl && !k.alt && !k.meta;
        let input = match k.key.as_str() {
            "Enter" | "enter" | "ArrowRight" | "right" | "Right" | " " | "space" if plain => {
                TourInput::Next
            }
            "Backspace" | "backspace" | "ArrowLeft" | "left" | "Left" if plain => TourInput::Back,
            "Escape" | "esc" | "Esc" => TourInput::Leave,
            _ => return (self.applied(), Vec::new()),
        };
        self.tour_input(input)
    }

    fn parche_tour(&mut self) -> BridgeEnvelope<UiUpdate> {
        let change = ViewChange::Tour {
            tour: self.vista_tour(),
        };
        self.parche(vec![change])
    }

    /// The current stop, for the bridge.
    pub(super) fn vista_tour(&self) -> Option<crate::dto::TourView> {
        use crate::dto::{TourKeyView, TourView};
        let t = self.tour.as_ref()?;
        let chord = |c: &str| norte_frontend::palette::first_chord(c, &self.effective);
        // `shown` = false: the host does not know what is painted, so it
        // always sends the "where" text and the renderer uses it when the
        // area is not on screen.
        let v = t.view(self.lang, &chord, &|_| false);
        Some(TourView {
            title: v.title,
            text: v.text,
            keys: v
                .keys
                .into_iter()
                .map(|k| TourKeyView {
                    label: k.label,
                    bound: k.chord.is_some(),
                    chord: k.chord.unwrap_or_else(|| v.unbound.clone()),
                })
                .collect(),
            area: t.stop().area().map(|a| a.id().to_owned()),
            where_: v.where_.unwrap_or_default(),
            hint: v.hint,
        })
    }
}

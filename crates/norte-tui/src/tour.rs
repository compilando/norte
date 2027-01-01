//! The tour in the terminal (ADR 0210): keys, clicks and where each stop's
//! area is on screen. The stops and texts are `norte_frontend::tour`'s.

use crossterm::event::{KeyCode, KeyEvent, MouseEvent, MouseEventKind};
use norte_frontend::tour::{Tour, TourInput, TourView};
use ratatui::layout::Rect;

use crate::app::App;

/// `app.tour`: from the first stop. Closes whatever overlay would hide the
/// screen it is about to show.
pub fn open(app: &mut App) {
    app.menu = None;
    app.tour = Some(Tour::new());
}

/// A key while the tour is up. Every key is the tour's: the screen behind
/// is being shown, not used.
pub fn apply_key(app: &mut App, key: KeyEvent) {
    let input = match key.code {
        KeyCode::Enter | KeyCode::Right | KeyCode::Char(' ') => TourInput::Next,
        KeyCode::Backspace | KeyCode::Left => TourInput::Back,
        KeyCode::Esc => TourInput::Leave,
        _ => return,
    };
    step(app, input);
}

/// A click anywhere goes on (spec: "clicking anywhere advances").
/// `true` = it was the tour's.
pub fn on_mouse(app: &mut App, ev: MouseEvent) -> bool {
    if app.tour.is_none() {
        return false;
    }
    if matches!(ev.kind, MouseEventKind::Down(_)) {
        step(app, TourInput::Next);
    }
    true
}

fn step(app: &mut App, input: TourInput) {
    if let Some(t) = app.tour.as_mut()
        && !t.apply(input)
    {
        app.tour = None;
    }
}

/// What to paint over `screen`, and the rectangle it lights (if any).
#[must_use]
pub fn view(app: &App, tour: &Tour, screen: Rect) -> (TourView, Option<Rect>) {
    let chords = &*app.help_chords;
    let v = tour.view(
        norte_i18n::active(),
        &|c| norte_help::ChordResolver::chord(chords, c),
        &|a| crate::ui::tour_area(app, a, screen).is_some(),
    );
    let rect = v.area.and_then(|a| crate::ui::tour_area(app, a, screen));
    (v, rect)
}

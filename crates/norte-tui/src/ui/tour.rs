//! The tour's spotlight (ADR 0210): the stop's area stays as it is, the
//! rest is dimmed, and a note beside the area names the reader's keys.

use norte_frontend::tour::{Area, Tour};
use norte_theme::Role;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};

use super::text::cells;
use super::welcome::wrap;
use crate::app::App;

/// Where `area` is on `screen` now, or `None` when it is not painted.
#[must_use]
pub fn tour_area(app: &App, area: Area, screen: Rect) -> Option<Rect> {
    match area {
        Area::Listings => super::geometry::pane_rects(app, screen)
            .into_iter()
            .filter(|r| r.width > 0 && r.height > 0)
            .reduce(Rect::union),
        Area::MenuBar => (app.menu_bar && screen.height > 0)
            .then(|| Rect::new(screen.x, screen.y, screen.width, 1)),
        Area::Places => {
            let res = super::geometry::resolved_for(app, screen);
            super::geometry::placed_of_kind(&res, &app.layout, "places").map(|(_, r)| r)
        }
        // The order box is a line that opens on `:`/`@`: at rest there is
        // nothing to light, so the note says where it appears.
        Area::CommandBox => None,
    }
}

/// Paints the tour over the finished frame.
pub(crate) fn draw_tour(frame: &mut Frame<'_>, tour: &Tour, app: &App) {
    let screen = frame.area();
    let (v, lit) = crate::tour::view(app, tour, screen);
    let theme = &app.theme;
    // Dim everything outside the lit area.
    let buf = frame.buffer_mut();
    for y in screen.top()..screen.bottom() {
        for x in screen.left()..screen.right() {
            if lit.is_some_and(|r| r.contains((x, y).into())) {
                continue;
            }
            let cell = &mut buf[(x, y)];
            cell.set_style(cell.style().add_modifier(Modifier::DIM));
        }
    }
    let width = screen.width.saturating_sub(4).min(60);
    if width < 12 {
        return;
    }
    let inner_w = usize::from(width.saturating_sub(4));
    let title = theme.role(Role::Title).add_modifier(Modifier::BOLD);
    let muted = theme.role(Role::Muted);
    let mut lines = vec![
        Line::from(Span::styled(v.title.clone(), title)),
        Line::default(),
    ];
    lines.extend(wrap(&v.text, inner_w).into_iter().map(Line::from));
    if let Some(w) = &v.where_ {
        lines.push(Line::default());
        lines.extend(
            wrap(w, inner_w)
                .into_iter()
                .map(|l| Line::from(Span::styled(l, title))),
        );
    }
    if !v.keys.is_empty() {
        lines.push(Line::default());
    }
    for k in &v.keys {
        let chord = k.chord.clone().unwrap_or_else(|| v.unbound.clone());
        let room = inner_w.saturating_sub(cells(&chord) + 2);
        let label = super::text::take_width(&k.label, room);
        lines.push(Line::from(vec![
            Span::styled(format!("{chord}  "), title),
            Span::raw(label),
        ]));
    }
    lines.push(Line::default());
    lines.push(Line::from(Span::styled(v.hint.clone(), muted)));
    let height = u16::try_from(lines.len() + 2)
        .unwrap_or(u16::MAX)
        .min(screen.height);
    let note = place_note(screen, lit, width, height);
    frame.render_widget(Clear, note);
    frame.render_widget(
        Paragraph::new(lines).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(title)
                .style(super::base_style(theme)),
        ),
        note,
    );
}

/// Below the lit area if it fits, else above, else inside its bottom edge
/// (the listings fill the screen: the note covers their last rows, not the
/// middle the reader is asked to look at).
fn place_note(screen: Rect, lit: Option<Rect>, width: u16, height: u16) -> Rect {
    let centred = Rect::new(
        screen.x + screen.width.saturating_sub(width) / 2,
        screen.y + screen.height.saturating_sub(height) / 2,
        width,
        height,
    );
    let Some(area) = lit else {
        return centred;
    };
    let x = area
        .x
        .saturating_add(2)
        .min(screen.right().saturating_sub(width));
    if area.bottom().saturating_add(height) <= screen.bottom() {
        Rect::new(x, area.bottom(), width, height)
    } else if area.y >= screen.y.saturating_add(height) {
        Rect::new(x, area.y - height, width, height)
    } else {
        let top = area.bottom().saturating_sub(height).max(screen.y);
        Rect::new(x, top, width, height.min(screen.bottom() - top))
    }
}

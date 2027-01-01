//! The first-run welcome, full screen (spec 2027-01-01, ADR 0209): steps on
//! the left, the step in the middle, a live miniature of norte beside or
//! under it. One geometry ([`plan`]) feeds the painter and the mouse, so
//! what is painted and what a click hits cannot drift apart.

use norte_frontend::layout::Rect as LRect;
use norte_frontend::wizard::{Body, Button, Step, StepState, Wizard};
use norte_frontend::wizard_preview::{PreviewSlot, preview};
use norte_i18n::Lang;
use norte_theme::Role;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use unicode_width::UnicodeWidthStr;

use super::text::{cells, take_width};
use crate::app::App;
use crate::theme::TuiTheme;

/// Width of the step list.
const STEPS_W: u16 = 26;
/// Below this the step list becomes one line on top and the preview goes.
const FULL_MIN_W: u16 = 70;
/// Below this (either way) the welcome is a plain list.
const TINY_W: u16 = 40;
const TINY_H: u16 = 12;
/// Below this height, no side miniature.
const PREVIEW_MIN_H: u16 = 20;

/// Where a click lands.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WelcomeZones {
    /// The step list's rows.
    pub steps: Vec<(Rect, Step)>,
    /// The step's rows, by index into [`Body::rows`].
    pub rows: Vec<(Rect, usize)>,
    /// The buttons.
    pub buttons: Vec<(Rect, Button)>,
    /// The icons toggle's two options.
    pub toggle: Vec<(Rect, usize)>,
}

/// Everything painted, placed.
struct Plan {
    body: Body,
    steps: Vec<(Rect, Step, String, StepState)>,
    /// Narrow screens: `3/8 · Look` instead of the list.
    top: Option<(Rect, String)>,
    heading: Rect,
    lead: (Rect, Vec<String>),
    toggle: Vec<(Rect, usize)>,
    toggle_label: Option<Rect>,
    field: Option<Rect>,
    rows: Vec<(Rect, usize)>,
    keys: Option<Rect>,
    status: Option<Rect>,
    preview: Option<Rect>,
    buttons: Vec<(Rect, Button)>,
    hint: Rect,
}

/// Word wrap by cells; a word wider than `width` is split. Never cuts a
/// word that fits on a line of its own.
pub(super) fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let need = if line.is_empty() {
            word.width()
        } else {
            line.width() + 1 + word.width()
        };
        if need <= width {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
            continue;
        }
        if !line.is_empty() {
            out.push(std::mem::take(&mut line));
        }
        let mut rest = word;
        while rest.width() > width && width > 0 {
            let head = take_width(rest, width);
            rest = &rest[head.len()..];
            out.push(head);
        }
        line.push_str(rest);
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}

/// `text` in `width` cells: whole, or the words that fit and `…` — never a
/// word cut in half. Nothing at all if not even one word fits.
fn cut_at_word(text: &str, width: usize) -> String {
    if cells(text) <= width {
        return text.to_owned();
    }
    let mut out = String::new();
    for word in text.split(' ') {
        let next = if out.is_empty() {
            word.to_owned()
        } else {
            format!("{out} {word}")
        };
        if cells(&next) + 1 > width {
            break;
        }
        out = next;
    }
    if out.is_empty() {
        return String::new();
    }
    // A dangling dash reads as a cut too.
    let out = out.trim_end_matches([' ', '—', '-', ',']);
    format!("{out}…")
}

fn rect(x: u16, y: u16, w: u16, h: u16) -> Rect {
    Rect::new(x, y, w, h)
}

fn button_text(b: Button, lang: Lang) -> String {
    format!("[ {} ]", b.label(lang))
}

#[expect(
    clippy::too_many_lines,
    reason = "one geometry for painter and mouse: splitting it splits the contract"
)]
fn plan(w: &Wizard, lang: Lang, area: Rect) -> Plan {
    let body = w.body(lang);
    let tiny = area.width < TINY_W || area.height < TINY_H;
    let full = !tiny && area.width >= FULL_MIN_W;
    let bottom = area.y + area.height;
    let hint = rect(
        area.x + 1,
        bottom.saturating_sub(1),
        area.width.saturating_sub(2),
        1,
    );
    let buttons_y = bottom.saturating_sub(if tiny { 2 } else { 3 });
    // Buttons right-aligned, two cells apart.
    let mut buttons = Vec::new();
    let mut x = area.x + area.width.saturating_sub(2);
    for b in body.buttons.iter().rev() {
        let wdt = u16::try_from(cells(&button_text(*b, lang))).unwrap_or(0);
        x = x.saturating_sub(wdt);
        buttons.push((rect(x, buttons_y, wdt, 1), *b));
        x = x.saturating_sub(2);
    }
    buttons.reverse();

    let mut steps = Vec::new();
    let mut top = None;
    let right = if full {
        // Scrolled so the step you are on is always listed: a short screen
        // drops steps from the far end, never the current one.
        let all = w.steps(lang);
        let room = usize::from(buttons_y.saturating_sub(area.y + 3));
        let here = all
            .iter()
            .position(|(_, _, s)| *s == norte_frontend::wizard::StepState::Current)
            .unwrap_or(0);
        let skip = (here + 1).saturating_sub(room);
        for (i, (step, name, state)) in all.into_iter().skip(skip).take(room).enumerate() {
            let y = area.y + 3 + u16::try_from(i).unwrap_or(0);
            steps.push((rect(area.x + 2, y, STEPS_W - 3, 1), step, name, state));
        }
        rect(
            area.x + STEPS_W + 2,
            area.y + 1,
            area.width.saturating_sub(STEPS_W + 4),
            buttons_y.saturating_sub(area.y + 2),
        )
    } else {
        let (n, of) = w.position();
        let y = area.y;
        top = Some((
            rect(area.x + 1, y, area.width.saturating_sub(2), 1),
            format!("{n}/{of} · {}", body.heading),
        ));
        rect(
            area.x + 1,
            area.y + 2,
            area.width.saturating_sub(2),
            buttons_y.saturating_sub(area.y + 3),
        )
    };

    // Side-by-side preview when there is room for both; else under. Short
    // screens get none: a miniature squeezed into a few rows reads as
    // broken.
    let side = full && right.width >= 90 && area.height >= PREVIEW_MIN_H;
    let text_w = if side {
        right.width - right.width * 45 / 100 - 2
    } else {
        right.width
    };
    let mut y = right.y;
    let end = right.y + right.height;
    let heading = rect(right.x, y, text_w, 1);
    if full {
        y += 2;
    }
    let lead_lines = if tiny {
        Vec::new()
    } else {
        wrap(&body.lead, usize::from(text_w))
    };
    // What is being CHOSEN wins over the explanation: the toggle, the
    // field and up to three rows (plus the keys and status lines) are
    // reserved first, and the lead gets what is left — whole lines.
    let below = u16::from(body.toggle.is_some()) * 2
        + u16::from(body.field.is_some()) * 2
        + u16::try_from(body.rows.len()).unwrap_or(u16::MAX).min(3)
        + u16::from(!body.status.is_empty())
        + u16::from(has_keys(&body));
    let lead_room = end.saturating_sub(y).saturating_sub(below);
    let lead_h = u16::try_from(lead_lines.len())
        .unwrap_or(u16::MAX)
        .min(lead_room.saturating_sub(1).max(u16::from(lead_room == 1)));
    let lead = (rect(right.x, y, text_w, lead_h), lead_lines);
    y += lead_h + u16::from(lead_h > 0);

    let mut toggle = Vec::new();
    let mut toggle_label = None;
    if let Some(t) = &body.toggle
        && y < end
    {
        let label_w = u16::try_from(cells(&t.label) + 2).unwrap_or(0);
        toggle_label = Some(rect(right.x, y, label_w, 1));
        let mut x = right.x + label_w;
        for (i, opt) in t.options.iter().enumerate() {
            let wdt = u16::try_from(cells(opt) + 4).unwrap_or(0);
            toggle.push((rect(x, y, wdt, 1), i));
            x += wdt + 1;
        }
        y += 2;
    }
    let field = body.field.as_ref().filter(|_| y < end).map(|_| {
        let r = rect(right.x, y, text_w.min(48), 1);
        y += 2;
        r
    });
    // Rows: as many as fit above a keys line and a status line.
    let reserve = u16::from(!body.status.is_empty()) + u16::from(has_keys(&body));
    let under_min = 8;
    let avail = end.saturating_sub(y).saturating_sub(reserve);
    let want = u16::try_from(body.rows.len()).unwrap_or(u16::MAX);
    let room_under = !side && full && avail >= want.saturating_add(under_min + 1);
    let shown = want.min(avail);
    let offset = usize::from(
        u16::try_from(body.cursor)
            .unwrap_or(0)
            .saturating_sub(shown.saturating_sub(1)),
    );
    let rows: Vec<(Rect, usize)> = (0..shown)
        .map(|i| (rect(right.x, y + i, text_w, 1), offset + usize::from(i)))
        .filter(|(_, i)| *i < body.rows.len())
        .collect();
    y += shown;
    let keys = has_keys(&body).then(|| {
        let r = rect(right.x, y, text_w, 1);
        y += 1;
        r
    });
    let status = (!body.status.is_empty()).then(|| {
        let r = rect(right.x, y, text_w, 1);
        y += 1;
        r
    });
    // A miniature keeps a screen's proportions (cells are ~2:1, a terminal
    // ~3:1 in cells), not the column's: a tall empty box reads as broken.
    let screen_h = |w: u16, room: u16| (w / 3).max(10).min(room);
    let preview = if side {
        let px = right.x + text_w + 2;
        let pw = right.x + right.width - px;
        Some(rect(px, right.y, pw, screen_h(pw, right.height)))
    } else if room_under {
        let py = y + 1;
        Some(rect(
            right.x,
            py,
            right.width,
            screen_h(right.width, end.saturating_sub(py)),
        ))
    } else {
        None
    };
    Plan {
        body,
        steps,
        top,
        heading,
        lead,
        toggle,
        toggle_label,
        field,
        rows,
        keys,
        status,
        preview,
        buttons,
        hint,
    }
}

fn has_keys(body: &Body) -> bool {
    body.rows
        .get(body.cursor)
        .is_some_and(|r| !r.keys.is_empty())
}

/// Where a click lands on the welcome, for `area` (the whole frame).
#[must_use]
pub fn welcome_zones(app: &App, area: Rect) -> WelcomeZones {
    let Some(w) = app.wizard.as_ref() else {
        return WelcomeZones::default();
    };
    let p = plan(w, norte_i18n::active(), area);
    WelcomeZones {
        steps: p.steps.iter().map(|(r, s, _, _)| (*r, *s)).collect(),
        rows: p.rows,
        buttons: p.buttons,
        toggle: p.toggle,
    }
}

fn line(frame: &mut Frame<'_>, r: Rect, spans: Vec<Span<'static>>) {
    if r.width > 0 && r.height > 0 {
        frame.render_widget(Paragraph::new(Line::from(spans)), r);
    }
}

/// The logo, the step list and the rule beside it.
fn draw_steps(frame: &mut Frame<'_>, p: &Plan, theme: &TuiTheme, area: Rect) {
    if p.steps.is_empty() {
        return;
    }
    let title = theme.role(Role::Title).add_modifier(Modifier::BOLD);
    let muted = theme.role(Role::Muted);
    line(
        frame,
        rect(area.x + 2, area.y + 1, STEPS_W - 3, 1),
        vec![Span::styled("n o r t e", title)],
    );
    for (r, _, name, state) in &p.steps {
        let (mark, style) = match state {
            StepState::Done => ("✓ ", muted),
            StepState::Current => ("▸ ", title),
            StepState::Pending => ("  ", muted),
        };
        line(
            frame,
            *r,
            vec![Span::styled(format!("{mark}{name}"), style)],
        );
    }
    let rule_x = area.x + STEPS_W;
    let sep = theme.role(Role::Separator);
    for y in area.y + 1..area.y + area.height.saturating_sub(1) {
        line(frame, rect(rule_x, y, 1, 1), vec![Span::styled("│", sep)]);
    }
}

/// Look's icons toggle and Assistant's key field.
fn draw_inputs(frame: &mut Frame<'_>, p: &Plan, theme: &TuiTheme) {
    let sel = theme.role(Role::Selection);
    if let (Some(r), Some(t)) = (p.toggle_label, &p.body.toggle) {
        line(frame, r, vec![Span::raw(format!("{}:", t.label))]);
        for (r, i) in &p.toggle {
            let on = *i == t.on;
            let text = if on {
                format!("(•) {}", t.options[*i])
            } else {
                format!("( ) {}", t.options[*i])
            };
            let style = if on && p.body.rows_focused {
                sel
            } else {
                Style::default()
            };
            line(frame, *r, vec![Span::styled(text, style)]);
        }
    }
    if let (Some(r), Some(f)) = (p.field, &p.body.field) {
        let input = theme.role(Role::InputBackground);
        let caret = if f.focused { "▏" } else { "" };
        let label = format!("{}: ", f.label);
        let lw = u16::try_from(cells(&label)).unwrap_or(0);
        line(frame, rect(r.x, r.y, lw, 1), vec![Span::raw(label)]);
        let box_w = r.width.saturating_sub(lw);
        let shown = format!("{}{caret}", f.masked);
        let pad = usize::from(box_w).saturating_sub(cells(&shown));
        line(
            frame,
            rect(r.x + lw, r.y, box_w, 1),
            vec![Span::styled(format!("{shown}{}", " ".repeat(pad)), input)],
        );
    }
}

/// The step's rows, details in one column: the widest label sets it
/// (capped, so one long name does not push every detail off the line).
fn draw_rows(frame: &mut Frame<'_>, p: &Plan, theme: &TuiTheme, with_cursor: bool) {
    let title = theme.role(Role::Title).add_modifier(Modifier::BOLD);
    let muted = theme.role(Role::Muted);
    let sel = theme.role(Role::Selection);
    let label_w = p
        .body
        .rows
        .iter()
        .map(|r| cells(&r.label))
        .max()
        .unwrap_or(0)
        .min(24);
    for (r, i) in &p.rows {
        let Some(row) = p.body.rows.get(*i) else {
            continue;
        };
        let here = with_cursor && *i == p.body.cursor;
        let marker = if here { "▸ " } else { "  " };
        let pad = label_w.saturating_sub(cells(&row.label));
        let left = format!("{marker}{}{}", row.label, " ".repeat(pad));
        let width = usize::from(r.width);
        let style = match (here, p.body.rows_focused) {
            (true, true) => sel,
            (true, false) => title,
            _ => Style::default(),
        };
        let mut spans = vec![Span::styled(take_width(&left, width), style)];
        let used = cells(&left);
        if !row.detail.is_empty() && used + 3 < width {
            spans.push(Span::styled(
                format!("   {}", cut_at_word(&row.detail, width - used - 3)),
                muted,
            ));
        }
        line(frame, *r, spans);
    }
}

/// The cursor row's keys, in whole `chord what` groups or none: a cut one
/// names a key that does not exist.
fn draw_keys(frame: &mut Frame<'_>, p: &Plan, theme: &TuiTheme) {
    let (Some(r), Some(row)) = (p.keys, p.body.rows.get(p.body.cursor)) else {
        return;
    };
    let muted = theme.role(Role::Muted);
    let mut spans = vec![Span::raw("  ")];
    let mut used = 2;
    for (i, (what, chord)) in row.keys.iter().enumerate() {
        let sep = if i > 0 { 3 } else { 0 };
        let need = sep + cells(chord) + 1 + cells(what);
        if used + need > usize::from(r.width) {
            break;
        }
        used += need;
        if i > 0 {
            spans.push(Span::styled(" · ", muted));
        }
        spans.push(Span::styled(chord.clone(), theme.role(Role::Badge)));
        spans.push(Span::styled(format!(" {what}"), muted));
    }
    line(frame, r, spans);
}

/// Paints the welcome over the whole frame. Nothing of the panes is drawn
/// under it: this is a screen, not a popup.
pub(crate) fn draw_welcome(frame: &mut Frame<'_>, w: &Wizard, app: &App) {
    let theme = &app.theme;
    let lang = norte_i18n::active();
    let area = frame.area();
    let p = plan(w, lang, area);
    let title = theme.role(Role::Title).add_modifier(Modifier::BOLD);
    let muted = theme.role(Role::Muted);
    let sel = theme.role(Role::Selection);

    draw_steps(frame, &p, theme, area);
    if let Some((r, text)) = &p.top {
        line(frame, *r, vec![Span::styled(text.clone(), title)]);
    }
    if p.top.is_none() {
        line(
            frame,
            p.heading,
            vec![Span::styled(p.body.heading.clone(), title)],
        );
    }
    for (i, l) in p.lead.1.iter().enumerate() {
        let y = p.lead.0.y + u16::try_from(i).unwrap_or(u16::MAX);
        if y < p.lead.0.y + p.lead.0.height {
            line(
                frame,
                rect(p.lead.0.x, y, p.lead.0.width, 1),
                vec![Span::raw(l.clone())],
            );
        }
    }
    draw_inputs(frame, &p, theme);
    draw_rows(frame, &p, theme, w.step() != Step::Done);
    draw_keys(frame, &p, theme);
    if let Some(r) = p.status {
        line(
            frame,
            r,
            vec![Span::styled(p.body.status.clone(), theme.role(Role::Info))],
        );
    }
    if let Some(r) = p.preview {
        draw_preview(frame, w, theme, lang, r);
    }
    for (i, (r, b)) in p.buttons.iter().enumerate() {
        let focused = p.body.focused_button == Some(i);
        let style = if focused {
            sel
        } else {
            theme.role(Role::Button)
        };
        line(frame, *r, vec![Span::styled(button_text(*b, lang), style)]);
    }
    line(
        frame,
        p.hint,
        vec![Span::styled(
            super::text::fit_hint_groups(&p.body.hint, usize::from(p.hint.width)),
            muted,
        )],
    );
}

fn draw_preview(frame: &mut Frame<'_>, w: &Wizard, theme: &TuiTheme, lang: Lang, r: Rect) {
    let spec = w.preview();
    let area = LRect::new(r.x, r.y, r.width, r.height);
    for slot in preview(&spec, area, lang) {
        draw_slot(frame, &slot, spec.icons, theme);
    }
}

fn draw_slot(frame: &mut Frame<'_>, slot: &PreviewSlot, icons: bool, theme: &TuiTheme) {
    let r = Rect::new(slot.rect.x, slot.rect.y, slot.rect.width, slot.rect.height);
    if r.width < 2 || r.height == 0 {
        return;
    }
    let inner = if r.height >= 3 {
        let border = if slot.active {
            Role::BorderFocus
        } else {
            Role::BorderUnfocused
        };
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(theme.role(border))
            .style(theme.role(if slot.active {
                Role::PaneFocusBackground
            } else {
                Role::PaneBackground
            }));
        let inner = block.inner(r);
        frame.render_widget(block, r);
        inner
    } else {
        r
    };
    let width = usize::from(inner.width);
    for (i, row) in slot.rows.iter().enumerate() {
        let Ok(dy) = u16::try_from(i) else { break };
        if dy >= inner.height {
            break;
        }
        let mark = if icons { row.icon } else { row.badge };
        let left = if mark.is_empty() {
            row.name.clone()
        } else {
            format!("{mark} {}", row.name)
        };
        let right = &row.right;
        let gap = width.saturating_sub(cells(&left) + cells(right));
        let text = if gap == 0 {
            take_width(&left, width)
        } else {
            format!("{left}{}{right}", " ".repeat(gap))
        };
        let style = if row.selected {
            theme.role(Role::Selection)
        } else if row.dir {
            theme.role(Role::Info)
        } else {
            Style::default()
        };
        line(
            frame,
            Rect::new(inner.x, inner.y + dy, inner.width, 1),
            vec![Span::styled(text, style)],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::wrap;

    /// `[Esc]` goes FIRST: the footer drops whole groups from the end on a
    /// narrow screen, and Esc is the one key that says how not to answer.
    #[test]
    fn the_footer_starts_with_esc() {
        for lang in [norte_i18n::Lang::Es, norte_i18n::Lang::En] {
            let hint = norte_i18n::t_in(lang, "wizard-hint");
            assert!(hint.starts_with("[Esc]"), "{lang:?}: {hint}");
        }
    }

    #[test]
    fn wrap_never_cuts_a_word_that_fits() {
        let lines = wrap("one two three four five", 9);
        assert_eq!(lines, ["one two", "three", "four five"]);
        assert_eq!(wrap("abcdefghij", 4), ["abcd", "efgh", "ij"]);
    }
}

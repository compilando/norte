//! Paints the assistant panel (ADR 0186): the turns, newest at the bottom,
//! and the input line. Model text is masked before it reaches the terminal —
//! a name the model echoes can carry an escape sequence.

use norte_frontend::assistant::{Found, StepRow, Turn};
use norte_i18n::t;
use norte_theme::Role;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};

use crate::app::App;

/// `text` masked and cut into lines of at most `width` CELLS, at a space
/// when the line has one: a wide character takes two cells, and a word cut
/// in the middle reads as two.
fn wrapped(text: &str, width: usize) -> Vec<String> {
    use unicode_width::UnicodeWidthChar;
    let width = width.max(2);
    let masked = norte_encoding::mask_terminal_hazards_keep_lines(text);
    let mut out = Vec::new();
    for raw in masked.lines() {
        let mut line = String::new();
        let mut cells = 0;
        // Where the last space in `line` is, as (byte index, cells before).
        let mut space: Option<(usize, usize)> = None;
        for c in raw.chars() {
            let w = c.width().unwrap_or(0);
            if cells + w > width {
                // A space at the break is the break: it starts no line.
                if c == ' ' {
                    out.push(std::mem::take(&mut line));
                    cells = 0;
                    space = None;
                    continue;
                }
                match space {
                    Some((at, before)) if before > 0 => {
                        let rest = line.split_off(at + 1);
                        line.truncate(at);
                        out.push(std::mem::replace(&mut line, rest));
                        cells -= before + 1;
                    }
                    _ => {
                        out.push(std::mem::take(&mut line));
                        cells = 0;
                    }
                }
                space = None;
            }
            if c == ' ' {
                space = Some((line.len(), cells));
            }
            line.push(c);
            cells += w;
        }
        out.push(line);
    }
    out
}

/// A command masked and cut into rows of at most `width` cells, by cells and
/// never at a word: every character survives the cut, and each row but the
/// last ends in `↩`, so a space before the cut shows as a gap.
fn command_rows(line: &str, width: usize) -> Vec<String> {
    use unicode_width::UnicodeWidthChar;
    // One cell for the mark.
    let room = width.max(3) - 1;
    let masked = norte_encoding::mask_terminal_hazards(line);
    let mut out = Vec::new();
    let mut row = String::new();
    let mut cells = 0;
    for c in masked.chars() {
        let w = c.width().unwrap_or(0);
        if cells + w > room && !row.is_empty() {
            row.push('↩');
            out.push(std::mem::take(&mut row));
            cells = 0;
        }
        row.push(c);
        cells += w;
    }
    out.push(row);
    out
}

/// The end of `s` that fits `width` cells: the input shows what was typed
/// last.
fn tail_cells(s: &str, width: usize) -> String {
    use unicode_width::UnicodeWidthChar;
    let mut cells = 0;
    let mut out: Vec<char> = Vec::new();
    for c in s.chars().rev() {
        cells += c.width().unwrap_or(0);
        if cells > width {
            break;
        }
        out.push(c);
    }
    out.into_iter().rev().collect()
}

pub(crate) fn draw_assistant(frame: &mut Frame<'_>, area: Rect, app: &App, with_keyboard: bool) {
    let theme = &app.theme;
    let border = if with_keyboard {
        Role::BorderFocus
    } else {
        Role::BorderUnfocused
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .title(format!(" {} ", t("assistant-title")))
        .title_style(theme.role(Role::Title))
        .border_style(theme.role(border));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.width < 4 || inner.height < 2 {
        return;
    }
    let width = usize::from(inner.width).saturating_sub(4);
    let a = &app.assistant;
    let (mut lines, selected_from) = conversation(app, width, with_keyboard);
    let mut picker = skill_picker(app, width);
    // The picker never takes the whole panel: the conversation keeps a row.
    picker.truncate(usize::from(inner.height).saturating_sub(2));
    let below = u16::try_from(picker.len()).unwrap_or(0) + 1;
    let room = usize::from(inner.height.saturating_sub(below));
    // Anchored at the bottom, unless that hides the selected turn's start.
    let skip = lines
        .len()
        .saturating_sub(room)
        .min(selected_from.unwrap_or(usize::MAX));
    let body = Rect {
        height: inner.height.saturating_sub(below),
        ..inner
    };
    frame.render_widget(Paragraph::new(lines.split_off(skip)), body);
    let picker_at = Rect {
        y: body.y + body.height,
        height: below - 1,
        ..inner
    };
    frame.render_widget(Paragraph::new(picker), picker_at);
    let input = norte_encoding::mask_terminal_hazards(a.input());
    let tail = tail_cells(&input, width);
    let caret = if with_keyboard { "_" } else { "" };
    let line = Line::from(vec![
        Span::styled("❯ ", theme.role(Role::Title)),
        Span::styled(format!("{tail}{caret}"), theme.role(Role::Regular)),
    ]);
    let at = Rect {
        y: inner.y + inner.height - 1,
        height: 1,
        ..inner
    };
    frame.render_widget(Paragraph::new(line), at);
}

/// A count as the panel says it: `212`, or `at least 5000` at the cap.
fn count_text(n: u64, at_least: bool) -> String {
    if at_least {
        norte_i18n::ta("assistant-at-least", &[("n", &n.to_string())])
    } else {
        n.to_string()
    }
}

/// One step as a row: `find /d … 212`. The path is masked: a name the
/// model chose reaches the terminal here.
fn step_text(row: &StepRow) -> String {
    let mut s = row.tool.clone();
    if let Some(skill) = &row.skill {
        s.push(' ');
        s.push_str(skill);
    } else if let Some(p) = &row.path {
        s.push(' ');
        s.push_str(&norte_frontend::path_display(p).0);
    }
    if row.refused {
        s.push_str(" … ");
        s.push_str(&t("assistant-step-refused"));
    } else if let Some(n) = row.count {
        s.push_str(" … ");
        s.push_str(&count_text(n, row.at_least));
    }
    s
}

/// A `Steps` turn: one line folded, a row per step unfolded, and what a
/// `find` counted, which Enter opens.
fn steps_turn(
    rows: &[StepRow],
    ms: u64,
    found: Option<&Found>,
    unfolded: bool,
    selected: bool,
    push: &mut dyn FnMut(&str, &str, Role),
) {
    let summary = norte_frontend::assistant::steps_summary(rows, ms, norte_i18n::active());
    push(if unfolded { "▾ " } else { "▸ " }, &summary, Role::Info);
    if unfolded {
        for row in rows {
            push("  · ", &step_text(row), Role::Info);
        }
    }
    if let Some((_, n, at_least)) = found {
        let n = count_text(*n, *at_least);
        let see = norte_i18n::ta("assistant-see-found", &[("n", &n)]);
        let see = if selected {
            format!("[Enter] {see}")
        } else {
            see
        };
        push("  ", &see, Role::Match);
    }
}

/// Up to five skills `/` could be, under the input: `/count — Counts…`.
fn skill_picker(app: &App, width: usize) -> Vec<Line<'static>> {
    app.assistant
        .skill_matches()
        .into_iter()
        .take(5)
        .map(|s| {
            let text =
                norte_encoding::mask_terminal_hazards(&format!("/{} — {}", s.name, s.description));
            Line::styled(
                format!("  {}", head_cells(&text, width)),
                app.theme.role(Role::Info),
            )
        })
        .collect()
}

/// The start of `s` that fits `width` cells.
fn head_cells(s: &str, width: usize) -> String {
    use unicode_width::UnicodeWidthChar;
    let mut cells = 0;
    s.chars()
        .take_while(|c| {
            cells += c.width().unwrap_or(0);
            cells <= width
        })
        .collect()
}

/// The conversation's lines, and where the selected turn starts.
fn conversation(
    app: &App,
    width: usize,
    with_keyboard: bool,
) -> (Vec<Line<'static>>, Option<usize>) {
    let theme = &app.theme;
    let here = app.focused().dir();
    let a = &app.assistant;
    let mut lines: Vec<Line<'static>> = Vec::new();
    // Where the selected turn starts: the view must show it, hint included,
    // or Enter would apply an order the reader cannot see.
    let mut selected_from = None;
    for (i, turn) in a.turns().iter().enumerate() {
        let selected = with_keyboard && i == a.cursor();
        if selected {
            selected_from = Some(lines.len());
        }
        // A command is cut by cells, never at a word: nothing is lost at the
        // cut, and each character outside ASCII is marked.
        if let Turn::Command { line, .. } = turn {
            let (plain, odd) = if selected {
                (theme.role(Role::Selection), theme.role(Role::Selection))
            } else {
                (theme.role(Role::Match), theme.role(Role::Error))
            };
            let odd = odd.add_modifier(ratatui::style::Modifier::UNDERLINED);
            for (k, row) in command_rows(line, width).into_iter().enumerate() {
                let mut spans = vec![Span::styled(if k == 0 { "$ " } else { "  " }, plain)];
                spans.extend(row.chars().map(|c| {
                    let style = if c.is_ascii() || c == '↩' {
                        plain
                    } else {
                        odd
                    };
                    Span::styled(c.to_string(), style)
                }));
                lines.push(Line::from(spans));
            }
        }
        let mut push = |prefix: &str, text: &str, role: Role| {
            for (k, l) in wrapped(text, width).into_iter().enumerate() {
                let p = if k == 0 { prefix } else { "  " };
                let mut style = theme.role(role);
                if selected {
                    style = theme.role(Role::Selection);
                }
                lines.push(Line::from(vec![Span::styled(format!("{p}{l}"), style)]));
            }
        };
        match turn {
            Turn::Reader(s) => push("› ", s, Role::Title),
            Turn::Order {
                text,
                note,
                written_for,
            } => {
                push("✦ ", text, Role::Match);
                push("  ", note, Role::Info);
                if written_for != here {
                    let (w, _) = norte_frontend::path_display(written_for);
                    push(
                        "  ",
                        &norte_i18n::ta("assistant-written-for", &[("dir", &w)]),
                        Role::Warning,
                    );
                }
                if selected {
                    push("  ", &t("assistant-apply-hint"), Role::Info);
                }
            }
            Turn::Answer(s) => push("  ", s, Role::Regular),
            Turn::Command { shell, line, why } => {
                if !line.is_ascii() {
                    push("  ", &t("assistant-command-non-ascii"), Role::Warning);
                }
                push("  ", why, Role::Info);
                push(
                    "  ",
                    &norte_i18n::ta("assistant-command-for", &[("shell", shell)]),
                    Role::Info,
                );
                if selected {
                    push("  ", &t("assistant-command-hint"), Role::Info);
                }
            }
            Turn::Failed(s) => push("! ", s, Role::Warning),
            Turn::Steps { rows, ms, find } => {
                let unfolded = a.unfolded(a.first() + i);
                steps_turn(rows, *ms, find.as_ref(), unfolded, selected, &mut push);
            }
        }
    }
    after_the_turns(app, width, with_keyboard, &mut lines);
    (lines, selected_from)
}

/// Below the turns: the run in flight's steps and its spinner line, or the
/// first-time hint.
fn after_the_turns(app: &App, width: usize, with_keyboard: bool, lines: &mut Vec<Line<'static>>) {
    let (a, info) = (&app.assistant, app.theme.role(Role::Info));
    if a.pending() {
        for row in a.live_steps() {
            for l in wrapped(&step_text(row), width) {
                lines.push(Line::styled(format!("· {l}"), info));
            }
        }
        // Esc cancels only from inside the panel: the hint says so only there.
        let hint = if with_keyboard {
            format!(" ({})", t("assistant-thinking-esc"))
        } else {
            String::new()
        };
        lines.push(Line::styled(
            format!("  {}{hint}", t("assistant-thinking")),
            info,
        ));
    } else if a.turns().is_empty() {
        for l in wrapped(&t("assistant-empty"), width) {
            lines.push(Line::styled(format!("  {l}"), info));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use unicode_width::UnicodeWidthStr;

    /// A command is cut by cells and NOTHING is dropped at the cut: word
    /// wrapping swallowed the space there, so `rm -rf ~ /x` and `rm -rf ~/x`
    /// painted alike. The cut is marked, and a space before it shows as a
    /// gap before the mark.
    #[test]
    fn a_command_keeps_every_character_where_it_breaks() {
        assert_eq!(command_rows("rm -rf ~ /x", 10), ["rm -rf ~ ↩", "/x"]);
        assert_eq!(command_rows("rm -rf ~/x", 10), ["rm -rf ~/↩", "x"]);
        assert_eq!(command_rows("echo hi", 10), ["echo hi"]);
        let long = "a b".repeat(20);
        let rows = command_rows(&long, 7);
        assert!(rows.iter().all(|r| r.width() <= 7), "{rows:?}");
        assert_eq!(rows.concat().replace('↩', ""), long);
        // A wide character that does not fit goes whole to the next row.
        assert_eq!(command_rows("ab日本", 4), ["ab↩", "日↩", "本"]);
    }

    /// The setup help and multi-line answers keep their lines; masking the
    /// break first turned the help into one line full of `�`.
    #[test]
    fn a_line_break_starts_a_line() {
        assert_eq!(
            wrapped("[ai]\nenabled = true", 40),
            ["[ai]", "enabled = true"]
        );
    }

    #[test]
    fn wraps_at_a_space_and_by_cells() {
        assert_eq!(wrapped("copy the pdfs", 9), ["copy the", "pdfs"]);
        assert_eq!(wrapped("abcd efgh", 4), ["abcd", "efgh"]);
        // A zero-width char before the space: the cut still fits.
        assert!(
            wrapped("\u{200B} abc日", 4).iter().all(|l| l.width() <= 4),
            "{:?}",
            wrapped("\u{200B} abc日", 4)
        );
        // Wide characters: four ideographs are eight cells.
        let w = wrapped("日本語日本語", 8);
        assert_eq!(w, ["日本語日", "本語"]);
        assert!(w.iter().all(|l| l.width() <= 8));
        // A word longer than the line is cut, not lost.
        assert_eq!(wrapped("abcdefghij", 4).concat(), "abcdefghij");
        assert!(wrapped("", 4).is_empty(), "an empty note takes no line");
    }

    #[test]
    fn the_input_shows_its_end_by_cells() {
        assert_eq!(tail_cells("hola mundo", 5), "mundo");
        assert_eq!(tail_cells("ab日本", 4), "日本");
        assert_eq!(tail_cells("ab日本", 3), "本");
    }
}

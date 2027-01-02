//! Paints the assistant panel (ADR 0186): the turns, newest at the bottom,
//! and the input line. Model text is masked before it reaches the terminal —
//! a name the model echoes can carry an escape sequence.

use norte_frontend::assistant::{Found, StepRow, Turn};
use norte_i18n::t;
use norte_proto::methods::AiTable;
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
    let ctx = crate::assistant::panes_ctx(app);
    let mut picker = skill_picker(app, width);
    if picker.is_empty() {
        picker = mention_picker(app, &ctx, width);
    }
    // The picker never takes the whole panel: the conversation and the
    // context line keep a row each.
    picker.truncate(usize::from(inner.height).saturating_sub(3));
    picker.push(context_line(app, &ctx, usize::from(inner.width)));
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
    // The prompt dims without the keys; with them, the terminal's own
    // cursor blinks at the end of the line, where typing goes.
    let prompt = if with_keyboard {
        Role::Title
    } else {
        Role::BorderUnfocused
    };
    let x = {
        use unicode_width::UnicodeWidthStr;
        2 + u16::try_from(tail.width()).unwrap_or(u16::MAX)
    };
    let line = Line::from(vec![
        Span::styled("❯ ", theme.role(prompt)),
        Span::styled(tail, theme.role(Role::Regular)),
    ]);
    let at = Rect {
        y: inner.y + inner.height - 1,
        height: 1,
        ..inner
    };
    frame.render_widget(Paragraph::new(line), at);
    if with_keyboard && x < at.width {
        frame.set_cursor_position((at.x + x, at.y));
    }
}

/// One step as a row; masked where it is painted (`wrapped`), since a name
/// the model chose is in it.
fn step_text(row: &StepRow) -> String {
    norte_frontend::assistant::step_line(row, norte_i18n::active())
}

/// The most rows an unfolded table shows; the rest are counted.
const TABLE_ROWS_SHOWN: usize = 20;

/// A run's table (ADR 0202): its summary line, and unfolded a header and
/// up to [`TABLE_ROWS_SHOWN`] rows as columns that fit `width` cells.
fn table_turn(
    table: &AiTable,
    unfolded: bool,
    width: usize,
    push: &mut dyn FnMut(&str, &str, Role),
) {
    let lang = norte_i18n::active();
    let summary = norte_frontend::assistant::table_summary(table, lang);
    push(if unfolded { "▾ " } else { "▸ " }, &summary, Role::Info);
    if !unfolded {
        return;
    }
    let shown = norte_frontend::assistant::table_cells(table, lang, TABLE_ROWS_SHOWN);
    let widths = column_widths(&shown, width.saturating_sub(2));
    for (i, row) in shown.iter().enumerate() {
        let line: Vec<String> = row
            .iter()
            .zip(&widths)
            .map(|(c, w)| fitted(c, *w))
            .collect();
        let role = if i == 0 { Role::Title } else { Role::Regular };
        push("  ", line.join("  ").trim_end(), role);
    }
    let more = table.rows.len().saturating_sub(TABLE_ROWS_SHOWN);
    if more > 0 {
        push(
            "  ",
            &norte_i18n::ta_in(lang, "assistant-table-more", &[("n", &more.to_string())]),
            Role::Info,
        );
    }
}

/// Each column's width in cells, two between columns, the line within
/// `avail`: narrow columns keep their width, the rest share what is left
/// equally. The name column never goes below 12.
fn column_widths(rows: &[Vec<String>], avail: usize) -> Vec<usize> {
    use unicode_width::UnicodeWidthStr;
    let n = rows.first().map_or(0, Vec::len);
    let natural: Vec<usize> = (0..n)
        .map(|c| {
            rows.iter()
                .map(|r| r.get(c).map_or(0, |s| s.width()))
                .max()
                .unwrap_or(0)
        })
        .collect();
    let mut room = avail.saturating_sub(2 * n.saturating_sub(1));
    let mut widths = vec![0; n];
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&c| natural[c]);
    for (k, &c) in order.iter().enumerate() {
        let share = room / (n - k);
        let floor = if c == 0 { 12 } else { 1 };
        widths[c] = natural[c].min(share.max(floor));
        room = room.saturating_sub(widths[c]);
    }
    widths
}

/// `s` in exactly `w` cells: padded, or cut with `…`.
fn fitted(s: &str, w: usize) -> String {
    use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
    let mut out = String::new();
    if s.width() <= w {
        out.push_str(s);
        out.push_str(&" ".repeat(w - s.width()));
        return out;
    }
    let mut used = 0;
    for c in s.chars() {
        let cw = c.width().unwrap_or(0);
        if used + cw + 1 > w {
            break;
        }
        out.push(c);
        used += cw;
    }
    out.push('…');
    out.push_str(&" ".repeat(w.saturating_sub(used + 1)));
    out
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
    if let Some(found) = found {
        let see = norte_frontend::assistant::see_found(found, norte_i18n::active());
        let see = if selected {
            format!("[Enter] {see}")
        } else {
            see
        };
        push("  ", &see, Role::Match);
    }
}

/// An import turn's line (spec 2026-12-22 §3), and under it, once selected
/// and undoable, what Enter does.
fn imported_row(turn: &Turn, selected: bool) -> String {
    let summary = norte_frontend::assistant::imported_summary(turn, norte_i18n::active());
    match turn {
        Turn::Imported { undo: Some(_), .. } if selected => {
            format!("{summary}\n{}", t("assistant-imported-undo"))
        }
        _ => summary,
    }
}

/// The egress line and its role: a warning when content went to a remote
/// model.
fn egress_row(e: &norte_frontend::assistant::Egress) -> (String, Role) {
    let line = norte_frontend::assistant::egress_line(
        &e.provider,
        e.files,
        e.bytes,
        e.how,
        norte_i18n::active(),
    );
    let role = if e.how == norte_proto::methods::AiConsentHow::Local {
        Role::Info
    } else {
        Role::Warning
    };
    (line, role)
}

/// Up to five skills `/` could be, under the input: `/count — Counts…`; a
/// broken one muted, with why.
fn skill_picker(app: &App, width: usize) -> Vec<Line<'static>> {
    let mark = norte_i18n::t("assistant-skill-broken-mark");
    app.assistant
        .skill_matches()
        .into_iter()
        .take(5)
        .map(|s| {
            let (what, role) = match &s.broken {
                Some(why) => (format!("{mark}: {why}"), Role::Muted),
                None => (s.description.clone(), Role::Info),
            };
            let text = norte_encoding::mask_terminal_hazards(&format!("/{} — {what}", s.name));
            Line::styled(
                format!("  {}", head_cells(&text, width)),
                app.theme.role(role),
            )
        })
        .collect()
}

/// Up to five things `@` could name, under the input: the panes, then the
/// active listing's entries (ADR 0204).
fn mention_picker(
    app: &App,
    ctx: &norte_frontend::assistant::PanesCtx<'_>,
    width: usize,
) -> Vec<Line<'static>> {
    use norte_frontend::assistant::MentionItem;
    app.assistant
        .mention_matches(ctx)
        .into_iter()
        .take(5)
        .map(|m| {
            let label = match &m {
                MentionItem::Pane { n, path } => {
                    format!("@{n} {}", norte_frontend::path_display(path).0)
                }
                MentionItem::Entry { .. } => m.insert(),
                MentionItem::Norte => format!("@norte {}", t("assistant-mention-norte")),
            };
            let text = norte_encoding::mask_terminal_hazards(&label);
            Line::styled(
                format!("  {}", head_cells(&text, width)),
                app.theme.role(Role::Info),
            )
        })
        .collect()
}

/// The panes the next message works on (ADR 0204): `@1 ~/a  @2 ~/b`, the
/// active one bold, the ones out of reach muted — mention them to use them.
fn context_line(
    app: &App,
    ctx: &norte_frontend::assistant::PanesCtx<'_>,
    width: usize,
) -> Line<'static> {
    use ratatui::style::Modifier;
    let reach = app.assistant.reach();
    let mut spans = vec![Span::raw(" ")];
    // Each pane gets its share, its path cut from the left: every number
    // stays in view, which is what the line is for.
    let share = width.saturating_sub(1) / ctx.panes.len().max(1);
    for p in &ctx.panes {
        let n = format!("@{} ", p.n);
        let room = share.saturating_sub(n.len() + 2);
        let path = norte_encoding::mask_terminal_hazards(&norte_frontend::path_display(&p.path).0);
        let text = format!("{n}{}", norte_frontend::display::head_ellipsis(&path, room));
        let in_reach = p.active || p.other || reach.contains(&p.slot);
        let mut style = app
            .theme
            .role(if in_reach { Role::Regular } else { Role::Muted });
        if p.active {
            style = style.add_modifier(Modifier::BOLD);
        }
        spans.push(Span::styled(text, style));
        spans.push(Span::raw("  "));
    }
    Line::from(spans)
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
                let shell = norte_i18n::ta("assistant-command-for", &[("shell", shell)]);
                push("  ", &shell, Role::Info);
                if selected {
                    push("  ", &t("assistant-command-hint"), Role::Info);
                }
            }
            Turn::Failed(s) => push("! ", s, Role::Warning),
            Turn::Steps {
                rows,
                ms,
                find,
                egress,
                ..
            } => {
                let unfolded = a.unfolded(a.first() + i);
                steps_turn(rows, *ms, find.as_ref(), unfolded, selected, &mut push);
                // What file content left, always in view: never folded.
                if let Some(e) = egress {
                    let (line, role) = egress_row(e);
                    push("  ↗ ", &line, role);
                }
            }
            Turn::Table { table } => {
                let unfolded = a.unfolded(a.first() + i);
                table_turn(table, unfolded, width, &mut push);
            }
            Turn::Imported { .. } => push("  ⇣ ", &imported_row(turn, selected), Role::Info),
            Turn::Help { titles } => push("  ? ", &help_row(titles), Role::Info),
        }
    }
    after_the_turns(app, width, with_keyboard, &mut lines);
    (lines, selected_from)
}

/// Which of norte's help pages went with the question (ADR 0211).
fn help_row(titles: &[String]) -> String {
    norte_frontend::assistant::help_summary(titles, norte_i18n::active())
}

/// The most code rows a command card shows at once; ↑/↓ scroll the rest.
const CARD_CODE_ROWS: usize = 12;

/// A command card (spec 2026-12-22 §2–3): where it writes in its own colour
/// (a warning unless only new, undoable files come of it), and the code in
/// a window of [`CARD_CODE_ROWS`], cut by cells so nothing is lost at a
/// cut, saying how much lies above and below.
fn command_card(
    app: &App,
    card: &norte_frontend::assistant::CommandCard,
    width: usize,
    lines: &mut Vec<Line<'static>>,
) {
    let warn = app.theme.role(Role::Warning);
    let info = app.theme.role(Role::Info);
    let say = |lines: &mut Vec<Line<'static>>, mark: &str, text: &str, style| {
        for (r, l) in wrapped(text, width).into_iter().enumerate() {
            let m = if r == 0 { mark } else { "  " };
            lines.push(Line::styled(format!("{m}{l}"), style));
        }
    };
    // What it is for, then the question, then what that means.
    say(lines, "  ", &card.why, app.theme.role(Role::Regular));
    say(lines, "? ", &card.head, warn);
    say(lines, "  ", &card.isolation, info);
    let writes = if card.writes_safe { info } else { warn };
    say(lines, "  ", &card.writes, writes);
    // Cut by cells, never re-wrapped: indentation and every space stay.
    let rows: Vec<String> = card
        .code
        .iter()
        .flat_map(|c| command_rows(c, width.saturating_sub(2)))
        .collect();
    let top = app
        .assistant
        .card_scroll()
        .min(rows.len().saturating_sub(CARD_CODE_ROWS));
    let shown = rows.len().min(top + CARD_CODE_ROWS);
    if top > 0 {
        let above = norte_i18n::ta("assistant-card-above", &[("n", &top.to_string())]);
        say(lines, "  ", &above, info);
    }
    let code = app.theme.role(Role::Match);
    for r in &rows[top..shown] {
        lines.push(Line::styled(format!("  {r}"), code));
    }
    if shown < rows.len() {
        let n = (rows.len() - shown).to_string();
        let more = norte_i18n::ta("assistant-card-more", &[("n", &n)]);
        say(lines, "  ", &more, info);
    }
    say(lines, "  ", &card.answers, warn);
}

/// Below the turns: the run in flight's steps and its spinner line, or the
/// first-time hint.
fn after_the_turns(app: &App, width: usize, with_keyboard: bool, lines: &mut Vec<Line<'static>>) {
    let (a, info) = (&app.assistant, app.theme.role(Role::Info));
    if a.pending() {
        let muted = app.theme.role(Role::Muted);
        for row in a.live_steps() {
            for l in wrapped(&step_text(row), width) {
                lines.push(Line::styled(format!("· {l}"), info));
            }
            // A command running (ADR 0201): its last lines, as it prints them.
            for out in &row.tail {
                for l in wrapped(out, width.saturating_sub(2)) {
                    lines.push(Line::styled(format!("  │ {l}"), muted));
                }
            }
        }
        // The run's question, above the spinner: paths in it are the
        // model's choice, masked by `wrapped`.
        if let Some(asking) = a.asking() {
            let warn = app.theme.role(Role::Warning);
            if let Some(card) =
                norte_frontend::assistant::command_card(asking, norte_i18n::active())
            {
                command_card(app, &card, width, lines);
            } else {
                let rows = norte_frontend::assistant::ask_lines(asking, norte_i18n::active());
                for (k, text) in rows.iter().enumerate() {
                    for (r, l) in wrapped(text, width).into_iter().enumerate() {
                        let mark = if k == 0 && r == 0 { "? " } else { "  " };
                        lines.push(Line::styled(format!("{mark}{l}"), warn));
                    }
                }
            }
            // `3` on a command card: the input below is the note.
            if a.noting() {
                for l in wrapped(&t("assistant-note-prompt"), width) {
                    lines.push(Line::styled(format!("  {l}"), info));
                }
            }
            return;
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
        // How to name panes and files (ADR 0204): the window folds it; here
        // it shows while the conversation is empty, and F1 has it too.
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            format!("  {}", t("assistant-mentions-help-title")),
            info.add_modifier(ratatui::style::Modifier::BOLD),
        ));
        for item in t("assistant-mentions-help").lines() {
            for (i, l) in wrapped(item, width.saturating_sub(2))
                .into_iter()
                .enumerate()
            {
                let lead = if i == 0 { "  · " } else { "    " };
                lines.push(Line::styled(format!("{lead}{l}"), info));
            }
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

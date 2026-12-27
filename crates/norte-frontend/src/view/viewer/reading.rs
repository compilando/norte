//! Navigation within the bounded read. Search logical lines so a resize
//! cannot change the matches, even when a match crosses a soft break.

use super::{Viewer, hex_rows, render_line};
use crate::ansi::StyledLine;
use crate::display::cells;
use crate::keymap::{Chord, KeyCode};
use crate::path_edit::PathEdit;
use unicode_width::UnicodeWidthChar;

#[derive(Default)]
pub(super) struct Reading {
    prompt: Option<Prompt>,
    query: String,
    matches: Vec<Hit>,
    current: usize,
    wrap: Option<Wrap>,
}

enum Prompt {
    Find(PathEdit),
    Line { input: PathEdit, invalid: bool },
}

impl Prompt {
    fn input(&mut self) -> &mut PathEdit {
        match self {
            Self::Find(input) => input,
            Self::Line { input, invalid } => {
                *invalid = false;
                input
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Hit {
    line: usize,
    start: usize,
    end: usize,
}

/// Offsets into the concatenated, already masked lines. A long line with
/// thousands of continuations is rendered once, never once per continuation.
struct Wrap {
    text: String,
    rows: Vec<Piece>,
}

struct Piece {
    line: usize,
    column: usize,
    byte: usize,
}

impl Wrap {
    fn new(viewer: &Viewer) -> Self {
        let mut text = String::new();
        let mut rows = Vec::new();
        viewer.each_line(|line, value| {
            let mut column = 0;
            let mut left = 0;
            rows.push(Piece {
                line,
                column,
                byte: text.len(),
            });
            for (byte, ch) in value.char_indices() {
                let width = ch.width().unwrap_or(0);
                if width > 0 && column > left && column + width - left > viewer.columns {
                    rows.push(Piece {
                        line,
                        column,
                        byte: text.len() + byte,
                    });
                    left = column;
                }
                column += width;
            }
            text.push_str(value);
        });
        Self { text, rows }
    }

    fn row(&self, line: usize, column: usize) -> usize {
        self.rows
            .partition_point(|p| (p.line, p.column) <= (line, column))
            .saturating_sub(1)
    }

    fn slice(&self, row: usize) -> &str {
        let end = self.rows.get(row + 1).map_or(self.text.len(), |p| p.byte);
        &self.text[self.rows[row].byte..end]
    }

    fn styled(&self, lines: &[StyledLine], row: usize) -> StyledLine {
        let piece = &self.rows[row];
        let first = self.row(piece.line, 0);
        let start = piece.byte - self.rows[first].byte;
        let end = start + self.slice(row).len();
        let mut at = 0;
        let mut out = Vec::new();
        for span in &lines[piece.line] {
            if at >= end {
                break;
            }
            let from = start.saturating_sub(at);
            let to = (end - at).min(span.text.len());
            if from < to {
                out.push(crate::ansi::StyledSpan {
                    text: span.text[from..to].to_owned(),
                    role: span.role,
                    fg: span.fg,
                    bg: span.bg,
                });
            }
            at += span.text.len();
        }
        out
    }
}

impl Viewer {
    fn each_line(&self, mut visit: impl FnMut(usize, &str)) {
        if let Some(p) = self.preview() {
            for (i, spans) in p.styled.iter().enumerate() {
                let line: String = spans.iter().map(|s| s.text.as_str()).collect();
                visit(i, &line);
            }
        } else if self.hex {
            for i in 0..self.total_rows() {
                visit(i, &hex_rows(&self.bytes, i, 1)[0]);
            }
        } else {
            for (i, line) in self.text.lines().enumerate() {
                visit(i, &render_line(line));
            }
        }
    }

    /// Actual content area, excluding the borders.
    pub fn set_viewport(&mut self, columns: usize, rows: usize) {
        self.page = rows.max(1);
        let columns = columns.max(1);
        if self.columns != columns {
            self.columns = columns;
            if self.reading.wrap.is_some() {
                self.reflow(true);
            }
        }
    }

    /// Height of one page, with the old fallback until the first frame.
    #[must_use]
    pub const fn page_size(&self) -> usize {
        self.page
    }

    fn position(&self) -> (usize, usize) {
        self.piece(self.scroll)
            .map_or((self.scroll, self.hscroll), |p| (p.line, p.column))
    }

    fn piece(&self, row: usize) -> Option<&Piece> {
        self.reading.wrap.as_ref()?.rows.get(row)
    }

    pub(super) fn visual_row(&self, line: usize, col: usize) -> usize {
        self.reading
            .wrap
            .as_ref()
            .map_or(line, |w| w.row(line, col))
    }

    fn reflow(&mut self, enabled: bool) {
        let (line, col) = self.position();
        let on_hit = self.found_row() == Some(self.scroll);
        self.reading.wrap = enabled.then(|| Wrap::new(self));
        self.scroll = self.visual_row(line, col);
        self.hscroll = if enabled { 0 } else { col };
        if on_hit {
            self.show_hit();
        }
    }

    /// Toggle soft breaks without changing the source or its line numbers.
    pub fn toggle_wrap(&mut self) {
        if !self.hex && (!self.is_image_by_bytes() || self.is_forced()) {
            self.reflow(self.reading.wrap.is_none());
        }
    }

    pub(super) fn wrapped_len(&self) -> Option<usize> {
        self.reading.wrap.as_ref().map(|w| w.rows.len())
    }

    pub(super) fn wrapped_rows(&self, height: usize) -> Option<Vec<String>> {
        let w = self.reading.wrap.as_ref()?;
        let end = self.scroll.saturating_add(height).min(w.rows.len());
        Some((self.scroll..end).map(|i| w.slice(i).to_owned()).collect())
    }

    pub(super) fn wrapped_styles(
        &self,
        lines: &[StyledLine],
        height: usize,
    ) -> Option<Vec<StyledLine>> {
        let w = self.reading.wrap.as_ref()?;
        let end = self.scroll.saturating_add(height).min(w.rows.len());
        Some((self.scroll..end).map(|i| w.styled(lines, i)).collect())
    }

    /// A late preview must not replace an active prompt or its results.
    #[must_use]
    pub fn reading_active(&self) -> bool {
        self.reading.prompt.is_some()
            || !self.reading.query.is_empty()
            || self.reading.wrap.is_some()
    }

    /// Start a literal search. Typing replaces the previous query.
    pub fn start_find(&mut self) {
        self.reading.prompt = Some(Prompt::Find(PathEdit::new(self.reading.query.clone())));
    }

    /// Ask for a one-based source line (dump row in hex).
    pub fn start_goto(&mut self) {
        self.reading.prompt = Some(Prompt::Line {
            input: PathEdit::new(String::new()),
            invalid: false,
        });
    }

    /// Whether a field owns the keyboard.
    #[must_use]
    pub fn editing(&self) -> bool {
        self.reading.prompt.is_some()
    }

    /// Consume every key while a field owns the keyboard, including commands.
    pub fn reading_key(&mut self, key: Chord) -> bool {
        let Some(prompt) = &mut self.reading.prompt else {
            return false;
        };
        let (mods, code) = key.parts();
        if mods.ctrl || mods.alt || mods.cmd {
            return true;
        }
        match code {
            KeyCode::Esc => self.reading.prompt = None,
            KeyCode::Enter => self.submit(),
            KeyCode::Char(c) => {
                self.reading_insert(&c.to_string());
            }
            KeyCode::Backspace => prompt.input().backspace(),
            KeyCode::Delete => prompt.input().delete(),
            KeyCode::Left => prompt.input().left(),
            KeyCode::Right => prompt.input().right(),
            KeyCode::Home => prompt.input().home(),
            KeyCode::End => prompt.input().end(),
            _ => {}
        }
        true
    }

    /// Insert a bounded, single-line paste without submitting it.
    pub fn reading_insert(&mut self, text: &str) -> bool {
        let Some(prompt) = &mut self.reading.prompt else {
            return false;
        };
        let input = prompt.input();
        let used = if input.all_selected() {
            0
        } else {
            input.text().chars().count()
        };
        let first = text
            .split(['\r', '\n', '\u{0085}', '\u{2028}', '\u{2029}'])
            .next()
            .unwrap_or_default();
        input.insert(&first.chars().take(256 - used).collect::<String>());
        true
    }

    fn submit(&mut self) {
        match self.reading.prompt.take() {
            Some(Prompt::Find(input)) => self.find(input.text()),
            Some(Prompt::Line { input, .. }) => {
                let line = input
                    .text()
                    .trim()
                    .parse::<u64>()
                    .ok()
                    .and_then(|n| n.checked_sub(self.line_base()))
                    .and_then(|n| usize::try_from(n).ok());
                let count = self.reading.wrap.as_ref().map_or_else(
                    || self.total_rows(),
                    |w| w.rows.last().map_or(0, |p| p.line + 1),
                );
                if let Some(line) = line.filter(|&n| n < count) {
                    self.explicit_dump |= self.hex;
                    self.scroll = self.visual_row(line, 0);
                    self.hscroll = 0;
                } else {
                    self.reading.prompt = Some(Prompt::Line {
                        input,
                        invalid: true,
                    });
                }
            }
            None => {}
        }
    }

    fn line_base(&self) -> u64 {
        if self.hex { 1 } else { self.first_line }
    }

    fn find(&mut self, query: &str) {
        query.clone_into(&mut self.reading.query);
        self.reading.matches = Vec::new();
        self.reading.current = 0;
        if query.is_empty() {
            return;
        }
        let Ok(pattern) = regex::RegexBuilder::new(&regex::escape(query))
            .case_insensitive(true)
            .build()
        else {
            return;
        };
        let mut matches = Vec::new();
        self.each_line(|line, text| {
            let mut byte = 0;
            let mut column = 0;
            for m in pattern.find_iter(text) {
                let start = column + cells(&text[byte..m.start()]);
                column = start + cells(m.as_str());
                byte = m.end();
                matches.push(Hit {
                    line,
                    start,
                    end: column,
                });
            }
        });
        let position = self.position();
        self.reading.current = matches
            .iter()
            .position(|m| (m.line, m.start) >= position)
            .unwrap_or(0);
        self.reading.matches = matches;
        self.show_hit();
    }

    /// Go around in both directions, including matches on the same line.
    pub fn next_match(&mut self, forward: bool) {
        let count = self.reading.matches.len();
        if count == 0 {
            self.start_find();
            return;
        }
        self.reading.current = (self.reading.current + if forward { 1 } else { count - 1 }) % count;
        self.show_hit();
    }

    fn show_hit(&mut self) {
        let Some(hit) = self.active_hit() else { return };
        self.scroll = self.visual_row(hit.line, hit.start);
        self.hscroll = if self.reading.wrap.is_none() && hit.end > self.columns {
            hit.start
                .saturating_sub((self.columns / 4).min(super::AIM_LEAD))
        } else {
            0
        };
    }

    pub(super) fn has_query(&self) -> bool {
        !self.reading.query.is_empty()
    }

    pub(super) fn row_at(&self, row: usize) -> String {
        if let Some(w) = &self.reading.wrap {
            return w.slice(row).to_owned();
        }
        if let Some(p) = self.preview() {
            return super::scroll_styled(&p.styled[row], self.hscroll)
                .into_iter()
                .map(|s| s.text)
                .collect();
        }
        let full = if self.hex {
            hex_rows(&self.bytes, row, 1).pop().unwrap_or_default()
        } else {
            render_line(self.text.lines().nth(row).unwrap_or_default())
        };
        self.truncated_row(full)
    }

    fn active_hit(&self) -> Option<Hit> {
        self.reading.matches.get(self.reading.current).copied()
    }

    pub(super) fn found_row(&self) -> Option<usize> {
        self.active_hit().map(|m| self.visual_row(m.line, m.start))
    }

    pub(super) fn cell_offset(&self, row: usize) -> usize {
        self.piece(row).map_or(self.hscroll, |p| p.column)
    }

    pub(super) fn found_range(&self, row: usize) -> Option<(usize, usize)> {
        let hit = self.active_hit()?;
        let first = self.found_row()?;
        let last = self.visual_row(hit.line, hit.end.saturating_sub(1));
        (first..=last)
            .contains(&row)
            .then_some((hit.start, hit.end))
    }

    /// Status for the localized frontend, including the logical line when wrapped.
    #[must_use]
    pub fn reading_status(&self, t: impl Fn(&str) -> String) -> String {
        if let Some(prompt) = &self.reading.prompt {
            let (label, input) = match prompt {
                Prompt::Find(input) => ("viewer-find", input),
                Prompt::Line {
                    input,
                    invalid: true,
                } => ("viewer-invalid-line", input),
                Prompt::Line { input, .. } => ("viewer-goto", input),
            };
            let mut value = input.text().to_owned();
            if input.all_selected() && !value.is_empty() {
                value = format!("[{value}]");
            } else {
                let byte = value
                    .char_indices()
                    .nth(input.cursor())
                    .map_or(value.len(), |(i, _)| i);
                value.insert(byte, '▏');
            }
            return format!("{}  {value}", t(label));
        }
        let mut parts = Vec::new();
        if !self.reading.query.is_empty() {
            let count = self.reading.matches.len();
            let position = if count == 0 {
                t("viewer-not-found")
            } else {
                format!("{}/{count}", self.reading.current + 1)
            };
            parts.push(format!("{position}  /{}", self.reading.query));
        }
        if self.reading.wrap.is_some() {
            parts.push(format!(
                "{} {}",
                t("viewer-wrap"),
                self.first_line.saturating_add(self.position().0 as u64)
            ));
        }
        parts.join(" · ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::parse_chord;

    fn viewer(text: &str) -> Viewer {
        Viewer::new(
            norte_proto::VPath::parse("mem:///notes").unwrap(),
            text.as_bytes().to_vec(),
            false,
        )
    }

    fn key(v: &mut Viewer, name: &str) {
        assert!(v.reading_key(parse_chord(name).unwrap()));
    }

    fn submit(v: &mut Viewer, text: &str) {
        assert!(v.reading_insert(text));
        key(v, "enter");
    }

    #[test]
    fn search_counts_literal_unicode_matches_and_visits_each_in_both_directions() {
        let mut v = viewer("skip\n漢\tÁ.+ á.+\ná.+\n");
        v.scroll_down(1);
        v.start_find();
        submit(&mut v, "á.+");
        assert_eq!(v.highlight_chars(1), [(7, 10)]);
        assert!(v.reading_status(str::to_owned).contains("1/3"));
        v.next_match(true);
        assert_eq!(v.highlight_chars(1), [(11, 14)]);
        v.next_match(true);
        assert_eq!(v.scroll, 2);
        v.next_match(true);
        assert_eq!(v.scroll, 1);
        v.next_match(false);
        assert_eq!(v.scroll, 2);
        v.start_find();
        key(&mut v, "q");
        key(&mut v, "esc");
        assert_eq!(v.highlight_chars(2), [(0, 3)]);
        v.start_find();
        submit(&mut v, "missing");
        assert!(v.reading_status(str::to_owned).contains("viewer-not-found"));
        assert_eq!(v.highlight_line(), None);
        v.start_find();
        key(&mut v, "backspace");
        key(&mut v, "enter");
        assert!(!v.reading_active());
    }

    #[test]
    fn search_reveals_offscreen_hits_and_paste_never_submits() {
        let mut v = viewer("x\n0123456789漢x\n");
        v.set_viewport(5, 3);
        v.start_find();
        v.reading_insert("漢\u{202e}x\nq");
        assert!(v.editing());
        assert_eq!(v.scroll, 0);
        key(&mut v, "enter");
        assert_eq!(v.rows(1), ["9漢x"]);
        assert_eq!(v.highlight_chars(1), [(1, 3)]);
        v.scroll_right(2);
        assert_eq!(v.rows(1), [" x"]);
        assert_eq!(v.highlight_chars(1), [(0, 2)]);
        v.scroll_right(usize::MAX);
        v.scroll_down(usize::MAX);
        assert_eq!(v.rows(1), ["x"]);
    }

    #[test]
    fn wrap_preserves_logical_positions_marks_and_empty_lines_on_resize() {
        let mut v = viewer("abc漢e\u{301}x\n\n123456789\nend");
        v.set_viewport(4, 2);
        v.toggle_wrap();
        assert_eq!(
            v.rows(10),
            ["abc", "漢e\u{301}x", "", "1234", "5678", "9", "end"]
        );
        v.scroll_right(20);
        assert_eq!(v.hscroll(), 0);
        v.start_find();
        submit(&mut v, "56789");
        assert_eq!(v.scroll, 4);
        assert_eq!(v.highlight_chars(4), [(0, 4)]);
        assert_eq!(v.highlight_chars(5), [(0, 1)]);
        v.set_viewport(6, 3);
        assert_eq!(v.rows(1), ["123456"]);
        assert_eq!(v.highlight_chars(v.scroll), [(4, 6)]);
        assert_eq!(v.highlight_chars(v.scroll + 1), [(0, 3)]);
        v.start_goto();
        submit(&mut v, "4");
        assert_eq!(v.rows(1), ["end"]);
        v.toggle_wrap();
        assert_eq!(v.scroll, 3);
        assert_eq!(v.page_size(), 3);
        v.start_goto();
        submit(&mut v, "0");
        assert!(v.editing());
        assert_eq!(v.scroll, 3);
        key(&mut v, "backspace");
        submit(&mut v, "1");
        assert_eq!(v.scroll, 0);
    }

    #[test]
    fn goto_uses_real_file_numbers_in_a_partial_read() {
        let mut v = viewer("a\nb\nc");
        v.first_line = 131;
        v.start_goto();
        submit(&mut v, "133");
        assert_eq!(v.rows(1), ["c"]);
        v.start_goto();
        submit(&mut v, "130");
        assert!(v.editing());
        key(&mut v, "esc");
        assert_eq!(v.scroll, 2);
    }

    #[test]
    fn hex_and_encoding_use_the_original_bytes_behind_a_preview() {
        let mut v = Viewer::with_plugin_preview(viewer("").path, "plugin".into(), "Rendered", true)
            .with_source(b"Raw".to_vec(), false);
        v.toggle_hex();
        assert_eq!(v.preview_plugin(), None);
        assert!(v.plugin_styled_rows(1).is_none());
        assert!(!v.preview_lossy());
        assert!(v.rows(1)[0].contains("52 61 77"));
        v.toggle_hex();
        assert_eq!(v.rows(1), ["Rendered"]);
        v.cycle_encoding();
        assert_eq!(v.rows(1), ["Raw"]);
        assert!(v.is_forced());
        v.reset_encoding();
        assert_eq!(v.preview_plugin(), Some("plugin"));
        assert_eq!(v.rows(1), ["Rendered"]);
    }

    #[test]
    fn preview_keeps_its_spans_and_dump_search_resets_on_mode_change() {
        let mut v =
            Viewer::with_plugin_preview(viewer("").path, "plugin".into(), "ab\x1b[31mcd漢z", false);
        v.set_viewport(3, 5);
        v.toggle_wrap();
        let styled = v.plugin_styled_rows(5).unwrap();
        assert_eq!(styled[0][1].text, "c");
        assert_eq!(styled[1][0].text, "d漢");
        assert!(styled[1][0].fg.is_some());
        v.start_find();
        submit(&mut v, "d漢");
        assert_eq!(v.highlight_chars(1), [(0, 2)]);

        let mut v = viewer("AB");
        v.toggle_hex();
        v.start_find();
        submit(&mut v, "41 42");
        assert_eq!(v.highlight_chars(0), [(10, 15)]);
        v.toggle_hex();
        assert!(!v.reading_active());
        assert!(v.highlight_line().is_none());
    }
}

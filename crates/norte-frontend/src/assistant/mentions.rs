//! `@` mentions in the assistant's input (ADR 0204): which pane, folder or
//! file the reader named, the picker `@` opens, and "panel 3" typed in
//! words. Shared by both frontends; they only paint it.
//!
//! The syntax is English in every locale (`@1`, `@left`, `@right`, and the
//! category words `@file`, `@folder`, `@pane`); only the words a reader
//! types for "pane" come from the locale ([`PaneWords`]).

use norte_proto::methods::{AI_MAX_MENTIONS, AI_MAX_PANES, AiMention, AiPane};
use norte_proto::{Entry, EntryKind, Segment, VPath};

/// One open listing pane as the frontend numbers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaneRef {
    /// What stays the pane's while its number and folder change: the
    /// frontend's slot id. Reach follows it.
    pub slot: u64,
    /// The number shown on the pane, from 1, in reading order.
    pub n: u32,
    /// The folder it lists.
    pub path: VPath,
    /// The focused one: the run's `here`.
    pub active: bool,
    /// The other one: the run's `other`.
    pub other: bool,
}

/// What a message is written against: the open panes, in reading order,
/// and the active pane's listing (what a bare `@name` is looked up in).
#[derive(Debug, Clone, Default)]
pub struct PanesCtx<'a> {
    /// Every open listing pane.
    pub panes: Vec<PaneRef>,
    /// The active pane's entries, as loaded.
    pub entries: &'a [Entry],
}

impl PanesCtx<'_> {
    /// The two classic panes, `1` the active one and `2` the other, with no
    /// listing: for a frontend that numbers nothing else.
    #[must_use]
    pub fn two(here: &VPath, other: Option<&VPath>) -> PanesCtx<'static> {
        let mut panes = vec![PaneRef {
            slot: 0,
            n: 1,
            path: here.clone(),
            active: true,
            other: false,
        }];
        panes.extend(other.map(|o| PaneRef {
            slot: 1,
            n: 2,
            path: o.clone(),
            active: false,
            other: true,
        }));
        PanesCtx {
            panes,
            entries: &[],
        }
    }

    /// The focused pane.
    #[must_use]
    pub fn active(&self) -> Option<&PaneRef> {
        self.panes.iter().find(|p| p.active)
    }

    /// The other pane.
    #[must_use]
    pub fn other(&self) -> Option<&PaneRef> {
        self.panes.iter().find(|p| p.other)
    }

    /// The pane shown as `n`.
    #[must_use]
    pub fn numbered(&self, n: u32) -> Option<&PaneRef> {
        self.panes.iter().find(|p| p.n == n)
    }
}

/// One row of the `@` picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MentionItem {
    /// An open pane.
    Pane {
        /// Its number.
        n: u32,
        /// Its folder.
        path: VPath,
    },
    /// An entry of the active pane.
    Entry {
        /// Its name, for display.
        name: String,
        /// Where it is.
        path: VPath,
        /// A folder (picking it descends) or not.
        dir: bool,
    },
    /// `@norte`: ask norte's own help (ADR 0211).
    Norte,
}

impl MentionItem {
    /// What picking it writes: `@2`, `@informe.pdf`, `@fotos/` (a folder
    /// ends in `/`, names escaped as a mention spells them; a file named
    /// `2`, `left` or `~` as `@./2`, so it never reads as a pane).
    #[must_use]
    pub fn insert(&self) -> String {
        match self {
            Self::Pane { n, .. } => format!("@{n}"),
            Self::Entry { name, dir, .. } => {
                format!("@{}{}", spell(name), if *dir { "/" } else { "" })
            }
            Self::Norte => "@norte".to_owned(),
        }
    }
}

/// Every pane, then the active pane's entries up to `cap`: the rows a
/// renderer that owns its text field filters as the reader types.
#[must_use]
pub fn mention_candidates(ctx: &PanesCtx<'_>, cap: usize) -> Vec<MentionItem> {
    let panes = ctx.panes.iter().map(|p| MentionItem::Pane {
        n: p.n,
        path: p.path.clone(),
    });
    let entries = ctx
        .entries
        .iter()
        .filter_map(|e| typable(e).map(|name| (name, e)))
        .take(cap)
        .map(|(name, e)| MentionItem::Entry {
            name,
            path: e.path.clone(),
            dir: e.kind == EntryKind::Dir,
        });
    panes.chain(entries).collect()
}

/// The words a reader types for "pane", "left" and "right" in their
/// language: `panel 3` becomes `@3` as they type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaneWords {
    /// "pane", "panel".
    pub pane: Vec<String>,
    /// "left".
    pub left: Vec<String>,
    /// "right".
    pub right: Vec<String>,
}

impl Default for PaneWords {
    fn default() -> Self {
        let words = |w: &[&str]| w.iter().map(|s| (*s).to_owned()).collect();
        Self {
            pane: words(&["pane", "panel"]),
            left: words(&["left"]),
            right: words(&["right"]),
        }
    }
}

impl PaneWords {
    /// The words of `lang`, from `assistant-pane-words`, `-left` and
    /// `-right` (comma-separated).
    #[must_use]
    pub fn for_lang(lang: norte_i18n::Lang) -> Self {
        let list = |id: &str| {
            norte_i18n::t_in(lang, id)
                .split(',')
                .map(|w| w.trim().to_lowercase())
                .filter(|w| !w.is_empty())
                .collect()
        };
        Self {
            pane: list("assistant-pane-words"),
            left: list("assistant-pane-left"),
            right: list("assistant-pane-right"),
        }
    }
}

/// Why a message is not sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MentionError {
    /// `@n` names a pane that is not open.
    ClosedPane(u32),
    /// More than [`AI_MAX_MENTIONS`] mentions.
    TooMany,
}

/// The reason, translated, for the input line.
#[must_use]
pub fn mention_error_text(e: MentionError, lang: norte_i18n::Lang) -> String {
    match e {
        MentionError::ClosedPane(n) => {
            norte_i18n::ta_in(lang, "assistant-mention-closed", &[("n", &n.to_string())])
        }
        MentionError::TooMany => norte_i18n::ta_in(
            lang,
            "assistant-mention-too-many",
            &[("max", &AI_MAX_MENTIONS.to_string())],
        ),
    }
}

/// The picker's longest list.
pub const MENTION_MATCHES_MAX: usize = 50;

/// What a message names: its mentions in order, and the slots of the panes
/// among them.
#[derive(Debug, Default)]
pub(crate) struct Scan {
    pub(crate) mentions: Vec<AiMention>,
    pub(crate) slots: Vec<u64>,
}

/// One resolved `@word`.
enum Named {
    Pane(u32, u64),
    Path(VPath),
}

/// The `@` tokens of `text`, in order, without the `@`, unescaped (`\ `
/// is a space inside a name), each with its byte start and end in `text`.
fn tokens(text: &str) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let mut chars = text.char_indices().peekable();
    let mut at_start = true;
    while let Some((i, c)) = chars.next() {
        if c.is_whitespace() {
            at_start = true;
            continue;
        }
        if !at_start {
            continue;
        }
        at_start = false;
        if c != '@' {
            // Skip the rest of this word, escapes included.
            while let Some(&(_, d)) = chars.peek() {
                if d.is_whitespace() {
                    break;
                }
                chars.next();
                if d == '\\' {
                    chars.next();
                }
            }
            continue;
        }
        let mut word = String::new();
        let mut end = i + 1;
        while let Some(&(_, d)) = chars.peek() {
            if d.is_whitespace() {
                break;
            }
            chars.next();
            end += d.len_utf8();
            if d == '\\' {
                if let Some((_, e)) = chars.next() {
                    end += e.len_utf8();
                    word.push(e);
                }
            } else {
                word.push(d);
            }
        }
        out.push((i, end, word));
    }
    out
}

/// `@word` resolved against `ctx`: `Ok(None)` is plain text.
fn resolve(word: &str, ctx: &PanesCtx<'_>) -> Result<Option<Named>, MentionError> {
    if !word.is_empty() && word.bytes().all(|b| b.is_ascii_digit()) {
        let n = word.parse::<u32>().unwrap_or(u32::MAX);
        return ctx
            .numbered(n)
            .map(|p| Some(Named::Pane(p.n, p.slot)))
            .ok_or(MentionError::ClosedPane(n));
    }
    let pane = |p: Option<&PaneRef>| p.map(|p| Named::Pane(p.n, p.slot));
    match word {
        "" | "file" | "folder" | "pane" => return Ok(None),
        "left" => return Ok(pane(ctx.panes.first())),
        "right" => return Ok(pane(ctx.panes.last())),
        _ => {}
    }
    let Some(active) = ctx.active() else {
        return Ok(None);
    };
    let (base, rest) = if let Some(rest) = word.strip_prefix('/') {
        (top(&active.path), rest)
    } else if word == "~" || word.starts_with("~/") {
        (crate::shell::home_vpath(), word.trim_start_matches('~'))
    } else {
        // The entry that carries the name, byte for byte, and only one: a
        // results tab's hit is not under the pane's folder, and a path
        // rebuilt from the spelling could name another file.
        let word = word.strip_prefix("./").unwrap_or(word);
        let (first, rest) = word.split_once('/').unwrap_or((word, ""));
        let mut carriers = ctx.entries.iter().filter(|e| {
            e.path
                .file_name()
                .is_some_and(|n| n.as_bytes() == first.as_bytes())
        });
        let (Some(e), None) = (carriers.next(), carriers.next()) else {
            return Ok(None);
        };
        (e.path.clone(), rest)
    };
    Ok(join(&base, rest).map(Named::Path))
}

/// `rest`'s segments under `base`; `.`/`..` or an empty name is `None`.
fn join(base: &VPath, rest: &str) -> Option<VPath> {
    let mut at = base.clone();
    for part in rest.split('/').filter(|p| !p.is_empty()) {
        at = at.join(Segment::new(part.as_bytes().to_vec()).ok()?);
    }
    Some(at)
}

/// The root of `path`'s provider.
fn top(path: &VPath) -> VPath {
    let mut at = path.clone();
    while let Some(up) = at.parent() {
        at = up;
    }
    at
}

/// `e`'s name, if it can be typed as it is: UTF-8 with nothing a screen
/// masks. A stand-in for one that cannot would name some other file.
fn typable(e: &Entry) -> Option<String> {
    let name = std::str::from_utf8(e.path.file_name()?.as_bytes()).ok()?;
    (!name.is_empty() && norte_encoding::mask_terminal_hazards(name) == name)
        .then(|| name.to_owned())
}

/// A name as a mention writes it: escaped, and behind `./` when bare it
/// would read as a pane (`2`, `left`), a category word, the home folder or
/// `@norte`.
fn spell(name: &str) -> String {
    let reserved = name.bytes().all(|b| b.is_ascii_digit())
        || matches!(name, "left" | "right" | "file" | "folder" | "pane")
        || reads_as_norte(name)
        || name.starts_with('~');
    if reserved {
        format!("./{}", escape(name))
    } else {
        escape(name)
    }
}

/// What `text` names, or why it cannot be sent.
pub(crate) fn scan(text: &str, ctx: &PanesCtx<'_>) -> Result<Scan, MentionError> {
    let mut scan = Scan::default();
    for (_, _, word) in tokens(text) {
        let mention = match resolve(&word, ctx)? {
            None => continue,
            Some(Named::Pane(n, slot)) => {
                scan.slots.push(slot);
                AiMention::Pane { n }
            }
            Some(Named::Path(path)) => AiMention::Path { path },
        };
        if !scan.mentions.contains(&mention) {
            scan.mentions.push(mention);
        }
    }
    if scan.mentions.len() > AI_MAX_MENTIONS {
        return Err(MentionError::TooMany);
    }
    Ok(scan)
}

/// The panes a request carries: every open one, or, past
/// [`AI_MAX_PANES`], the active, the other and those in `keep` first, then
/// the rest in reading order.
pub(crate) fn wire_panes(ctx: &PanesCtx<'_>, keep: &[u64]) -> Vec<AiPane> {
    let first = |p: &&PaneRef| p.active || p.other || keep.contains(&p.slot);
    let mut chosen: Vec<&PaneRef> = ctx.panes.iter().filter(first).collect();
    chosen.extend(ctx.panes.iter().filter(|p| !first(p)));
    chosen.truncate(AI_MAX_PANES);
    chosen.sort_by_key(|p| p.n);
    chosen
        .into_iter()
        .map(|p| AiPane {
            n: p.n,
            path: p.path.clone(),
            active: p.active,
        })
        .collect()
}

/// The kind a category word narrows the picker to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Category {
    File,
    Folder,
    Pane,
}

/// The mention being typed at the end of `input`: where it starts, its
/// category word if any, and what follows.
fn under_cursor(input: &str) -> Option<(usize, Option<Category>, String)> {
    let (start, end, word) = tokens(input).pop()?;
    let ends_in_space = input.ends_with(char::is_whitespace);
    let category = |w: &str| match w {
        "file" => Some(Category::File),
        "folder" => Some(Category::Folder),
        "pane" => Some(Category::Pane),
        _ => None,
    };
    let after = &input[end..];
    match category(&word) {
        // `@file ` then a word without spaces: the category's prefix.
        Some(c) if after.starts_with(' ') && !after[1..].contains(char::is_whitespace) => {
            Some((start, Some(c), after[1..].to_owned()))
        }
        _ if ends_in_space || !after.is_empty() => None,
        _ => Some((start, None, word)),
    }
}

/// A mention word (what follows `@`, up to a space) that reads as `@norte`
/// and not as a file: `norte`, then at most sentence punctuation, so
/// `@norte?` asks norte and `@norte.txt` names a file (ADR 0211).
pub(crate) fn reads_as_norte(word: &str) -> bool {
    word.strip_prefix("norte")
        .is_some_and(|rest| rest.chars().all(|c| "?!,;:.".contains(c)))
}

/// `@norte` is what is being typed at the end of `input` (`@n`, `@nor`…),
/// with no category word in front.
pub(crate) fn typing_norte(input: &str) -> bool {
    under_cursor(input).is_some_and(|(_, category, prefix)| {
        category.is_none() && !prefix.is_empty() && "norte".starts_with(prefix.as_str())
    })
}

/// The picker's rows for what is typed at the end of `input`.
pub(crate) fn matches(input: &str, ctx: &PanesCtx<'_>) -> Vec<MentionItem> {
    let Some((_, category, prefix)) = under_cursor(input) else {
        return Vec::new();
    };
    if prefix.contains('/') {
        return Vec::new();
    }
    let mut out: Vec<MentionItem> = Vec::new();
    if matches!(category, None | Some(Category::Pane)) {
        out.extend(
            ctx.panes
                .iter()
                .filter(|p| p.n.to_string().starts_with(&prefix))
                .map(|p| MentionItem::Pane {
                    n: p.n,
                    path: p.path.clone(),
                }),
        );
    }
    if category != Some(Category::Pane) {
        let lower = prefix.to_lowercase();
        let room = MENTION_MATCHES_MAX.saturating_sub(out.len());
        // Painted every frame over listings of 100k entries: nothing is
        // allocated for a name that does not match.
        out.extend(
            ctx.entries
                .iter()
                .filter(|e| match category {
                    Some(Category::File) => e.kind != EntryKind::Dir,
                    Some(Category::Folder) => e.kind == EntryKind::Dir,
                    _ => true,
                })
                .filter(|e| {
                    e.path
                        .file_name()
                        .and_then(|n| std::str::from_utf8(n.as_bytes()).ok())
                        .is_some_and(|n| starts_with_folded(n, &lower))
                })
                .filter_map(|e| typable(e).map(|name| (name, e)))
                .take(room)
                .map(|(name, e)| MentionItem::Entry {
                    name,
                    path: e.path.clone(),
                    dir: e.kind == EntryKind::Dir,
                }),
        );
    }
    out.truncate(MENTION_MATCHES_MAX);
    out
}

/// `name` starts with `lower` (already lowercased), ignoring case.
fn starts_with_folded(name: &str, lower: &str) -> bool {
    let mut folded = name.chars().flat_map(char::to_lowercase);
    lower.chars().all(|c| folded.next() == Some(c))
}

/// A name as a mention writes it: spaces and backslashes escaped.
fn escape(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        if c.is_whitespace() || c == '\\' {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Tab: `input` with the mention at its end completed — the one match
/// whole (a folder with `/`, anything else with a space), else the longest
/// prefix every entry shares. `None` when nothing changes.
pub(crate) fn complete(input: &str, ctx: &PanesCtx<'_>) -> Option<String> {
    let (start, _, prefix) = under_cursor(input)?;
    let found = matches(input, ctx);
    let done = match found.as_slice() {
        [MentionItem::Pane { n, .. }] => format!("@{n} "),
        [m @ MentionItem::Entry { dir, .. }] => {
            format!("{}{}", m.insert(), if *dir { "" } else { " " })
        }
        [] => return None,
        many => {
            let names: Vec<&str> = many
                .iter()
                .filter_map(|m| match m {
                    MentionItem::Entry { name, .. } => Some(name.as_str()),
                    MentionItem::Pane { .. } | MentionItem::Norte => None,
                })
                .collect();
            if names.len() != many.len() {
                return None;
            }
            let common = common_prefix(&names);
            if common.chars().count() <= prefix.chars().count() {
                return None;
            }
            format!("@{}", spell(common))
        }
    };
    Some(format!("{}{done}", &input[..start]))
}

fn common_prefix<'a>(names: &[&'a str]) -> &'a str {
    let Some(first) = names.first() else {
        return "";
    };
    let mut end = first.len();
    for name in &names[1..] {
        end = first
            .char_indices()
            .zip(name.chars())
            .find(|((_, a), b)| a != b)
            .map_or(end.min(name.len()), |((i, _), _)| i.min(end));
    }
    &first[..end]
}

/// Backspace on a whole mention at the end of `input`: `input` without it.
pub(crate) fn backspace(input: &str, ctx: &PanesCtx<'_>) -> Option<String> {
    if input.ends_with(char::is_whitespace) {
        return None;
    }
    let (start, end, word) = tokens(input).pop()?;
    (end == input.len() && matches!(resolve(&word, ctx), Ok(Some(_))))
        .then(|| input[..start].to_owned())
}

/// After a space is typed: `<pane word> <n> ` → `@n `, `<pane word> <left
/// word> ` → `@left ` (and right), when that pane is open.
pub(crate) fn rewrite_words(input: &str, words: &PaneWords, ctx: &PanesCtx<'_>) -> Option<String> {
    let body = input.strip_suffix(' ')?;
    let (head, second) = body.rsplit_once(' ')?;
    let (lead, first) = head.rsplit_once(' ').unwrap_or(("", head));
    if !words
        .pane
        .iter()
        .any(|w| w.eq_ignore_ascii_case(first) || *w == first.to_lowercase())
    {
        return None;
    }
    let second_l = second.to_lowercase();
    let to = if second.bytes().all(|b| b.is_ascii_digit()) && !second.is_empty() {
        let n = second.parse::<u32>().ok()?;
        ctx.numbered(n)?;
        format!("@{n}")
    } else if words.left.contains(&second_l) && !ctx.panes.is_empty() {
        "@left".to_owned()
    } else if words.right.contains(&second_l) && !ctx.panes.is_empty() {
        "@right".to_owned()
    } else {
        return None;
    };
    let sep = if lead.is_empty() { "" } else { " " };
    Some(format!("{lead}{sep}{to} "))
}

#[cfg(test)]
mod tests {
    use super::super::Assistant;
    use super::*;

    fn vp(s: &str) -> VPath {
        VPath::parse(s).expect("wire")
    }

    fn entry(wire: &str, dir: bool) -> Entry {
        serde_json::from_value(serde_json::json!({
            "path": wire,
            "kind": if dir { "dir" } else { "file" },
        }))
        .expect("entry")
    }

    fn listing() -> Vec<Entry> {
        vec![
            entry("file:///casa/docs/informe.pdf", false),
            entry("file:///casa/docs/notas.txt", false),
            entry("file:///casa/docs/fotos", true),
        ]
    }

    fn pane(slot: u64, n: u32, path: &str, active: bool, other: bool) -> PaneRef {
        PaneRef {
            slot,
            n,
            path: vp(path),
            active,
            other,
        }
    }

    fn three(entries: &[Entry]) -> PanesCtx<'_> {
        PanesCtx {
            panes: vec![
                pane(5, 1, "file:///casa/docs", true, false),
                pane(6, 2, "file:///casa/fotos", false, true),
                pane(7, 3, "sftp://obra/", false, false),
            ],
            entries,
        }
    }

    fn typed(text: &str) -> Assistant {
        let mut a = Assistant::default();
        a.push_str(text);
        a
    }

    #[test]
    fn submit_sends_every_pane_and_the_mentions() {
        let entries = listing();
        let ctx = three(&entries);
        let mut a = typed("copia @informe.pdf a @3");
        let p = a.submit(&ctx).expect("no error").expect("a request");
        assert_eq!(p.panes.len(), 3);
        assert_eq!(
            p.mentions,
            vec![
                AiMention::Path {
                    path: vp("file:///casa/docs/informe.pdf")
                },
                AiMention::Pane { n: 3 },
            ]
        );
        assert_eq!(p.here, vp("file:///casa/docs"));
        assert_eq!(p.other, Some(vp("file:///casa/fotos")));
        assert!(p.panes.iter().any(|x| x.n == 1 && x.active));
    }

    #[test]
    fn reach_follows_the_slot() {
        let entries = listing();
        let mut a = typed("mira @3");
        a.submit(&three(&entries)).expect("ok").expect("sent");
        assert!(a.reach().contains(&7));
        a.land(Ok(norte_proto::methods::AiChatTurn::Answer {
            text: "ok".into(),
        }));
        // Slot 7 now shows another folder and is numbered 2.
        let moved = PanesCtx {
            panes: vec![
                pane(5, 1, "file:///casa/docs", true, false),
                pane(7, 2, "sftp://obra/2026", false, true),
            ],
            entries: &entries,
        };
        a.push_str("y ahora lo mismo");
        let p = a.submit(&moved).expect("ok").expect("sent");
        assert!(a.reach().contains(&7));
        assert!(
            p.panes
                .iter()
                .any(|x| x.n == 2 && x.path == vp("sftp://obra/2026"))
        );
        assert_eq!(p.mentions, vec![AiMention::Pane { n: 2 }]);
    }

    #[test]
    fn a_closed_pane_mention_is_refused_before_sending() {
        let entries = listing();
        let mut a = typed("lista @4");
        assert_eq!(a.submit(&three(&entries)), Err(MentionError::ClosedPane(4)));
        assert_eq!(a.input(), "lista @4");
        assert!(a.turns().is_empty());
    }

    #[test]
    fn an_unresolved_mention_is_plain_text() {
        let entries = listing();
        let mut a = typed("abre @nada.txt");
        let p = a.submit(&three(&entries)).expect("ok").expect("sent");
        assert!(p.mentions.is_empty());
        assert_eq!(
            p.messages.last().map(|m| m.text.as_str()),
            Some("abre @nada.txt")
        );
    }

    #[test]
    fn left_right_and_absolute_paths_resolve() {
        let entries = listing();
        let mut a = typed("de @left a @right y @/srv/x");
        let p = a.submit(&three(&entries)).expect("ok").expect("sent");
        assert_eq!(
            p.mentions,
            vec![
                AiMention::Pane { n: 1 },
                AiMention::Pane { n: 3 },
                AiMention::Path {
                    path: vp("file:///srv/x")
                },
            ]
        );
    }

    #[test]
    fn pane_words_rewrite_only_existing_numbers() {
        let entries = listing();
        let ctx = three(&entries);
        let words = PaneWords {
            pane: vec!["panel".into()],
            left: vec!["izq".into(), "izquierdo".into()],
            right: vec!["dcha".into()],
        };
        let type_all = |text: &str, ctx: &PanesCtx<'_>| {
            let mut a = Assistant::default();
            a.set_pane_words(words.clone());
            for c in text.chars() {
                a.push_char_in(c, ctx);
            }
            a.input().to_owned()
        };
        assert_eq!(type_all("mira el panel 3 ", &ctx), "mira el @3 ");
        let two = PanesCtx {
            panes: ctx.panes[..2].to_vec(),
            entries: &entries,
        };
        assert_eq!(type_all("mira el panel 3 ", &two), "mira el panel 3 ");
        assert_eq!(type_all("panel izq ", &ctx), "@left ");
        assert_eq!(type_all("Panel 2 ", &ctx), "@2 ");
    }

    #[test]
    fn tab_completes_a_unique_mention() {
        let entries = listing();
        let mut a = typed("ver @inf");
        assert!(a.complete_mention(&three(&entries)));
        assert_eq!(a.input(), "ver @informe.pdf ");
        let more = vec![
            entry("file:///casa/docs/informe.pdf", false),
            entry("file:///casa/docs/info.txt", false),
        ];
        let mut a = typed("@inf");
        assert!(a.complete_mention(&three(&more)));
        assert_eq!(a.input(), "@info");
        let mut a = typed("@fo");
        assert!(a.complete_mention(&three(&entries)));
        assert_eq!(a.input(), "@fotos/");
    }

    #[test]
    fn a_name_with_a_space_is_escaped_and_resolved() {
        let entries = vec![entry("file:///casa/docs/mi%20informe.pdf", false)];
        let ctx = three(&entries);
        let mut a = typed("lee @mi");
        assert!(a.complete_mention(&ctx));
        assert_eq!(a.input(), "lee @mi\\ informe.pdf ");
        let p = a.submit(&ctx).expect("ok").expect("sent");
        assert_eq!(
            p.mentions,
            vec![AiMention::Path {
                path: vp("file:///casa/docs/mi%20informe.pdf")
            }]
        );
    }

    #[test]
    fn backspace_removes_a_whole_mention() {
        let entries = listing();
        let ctx = three(&entries);
        let mut a = typed("ver @informe.pdf");
        a.backspace_in(&ctx);
        assert_eq!(a.input(), "ver ");
        // Half typed, it is just text.
        let mut a = typed("ver @inf");
        a.backspace_in(&ctx);
        assert_eq!(a.input(), "ver @in");
    }

    #[test]
    fn category_words_narrow_the_picker() {
        let entries = listing();
        let ctx = three(&entries);
        let names = |text: &str| {
            typed(text)
                .mention_matches(&ctx)
                .into_iter()
                .map(|m| match m {
                    MentionItem::Pane { n, .. } => format!("@{n}"),
                    MentionItem::Entry { name, .. } => name,
                    MentionItem::Norte => "@norte".into(),
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(names("@file inf"), vec!["informe.pdf"]);
        assert_eq!(names("@folder "), vec!["fotos"]);
        assert_eq!(names("@pane "), vec!["@1", "@2", "@3"]);
        assert!(names("@fichero ").is_empty());
        assert_eq!(
            names("@"),
            vec!["@1", "@2", "@3", "informe.pdf", "notas.txt", "fotos"]
        );
    }

    #[test]
    fn past_the_cap_the_active_other_and_mentioned_panes_stay() {
        let panes: Vec<PaneRef> = (1..=20)
            .map(|n| pane(u64::from(n), n, &format!("file:///p{n}"), n == 9, n == 10))
            .collect();
        let ctx = PanesCtx {
            panes,
            entries: &[],
        };
        let mut a = typed("en @20");
        let p = a.submit(&ctx).expect("ok").expect("sent");
        assert_eq!(p.panes.len(), AI_MAX_PANES);
        for n in [9, 10, 20] {
            assert!(p.panes.iter().any(|x| x.n == n), "{n}");
        }
    }

    #[test]
    fn too_many_mentions_are_refused() {
        let text = (0..=AI_MAX_MENTIONS)
            .map(|i| format!("@/x{i}"))
            .collect::<Vec<_>>()
            .join(" ");
        let mut a = typed(&text);
        let entries = listing();
        assert_eq!(a.submit(&three(&entries)), Err(MentionError::TooMany));
    }

    /// Review: an escape before a name that ends in a multi-byte letter
    /// put the picker's cut inside it (a panic on every paint), and any
    /// escape stopped the picker following the name.
    #[test]
    fn an_escaped_accented_name_keeps_the_picker_alive() {
        let entries = vec![entry("file:///casa/docs/foto%20caf%C3%A9", false)];
        let ctx = three(&entries);
        let mut a = typed("ver @foto");
        assert!(a.complete_mention(&ctx));
        assert_eq!(a.input(), "ver @foto\\ café ");
        assert!(a.mention_matches(&ctx).is_empty());
        assert_eq!(typed("ver @foto\\ ca").mention_matches(&ctx).len(), 1);
        let mut a = typed("ver @foto\\ café");
        a.backspace_in(&ctx);
        assert_eq!(a.input(), "ver ");
    }

    fn named(text: &str, ctx: &PanesCtx<'_>) -> Vec<AiMention> {
        typed(text).submit(ctx).expect("ok").expect("sent").mentions
    }

    /// Review: a name resolves to the entry that carries it, not to the
    /// pane's folder joined with its spelling — a results tab's hit lives
    /// below it — and a name two entries share names neither.
    #[test]
    fn a_name_resolves_to_its_entry() {
        let entries = vec![
            entry("file:///casa/docs/sub/a%C3%B1o.txt", false),
            entry("file:///casa/docs/a/x.txt", false),
            entry("file:///casa/docs/b/x.txt", false),
        ];
        let ctx = three(&entries);
        assert_eq!(
            named("lee @año.txt", &ctx),
            vec![AiMention::Path {
                path: vp("file:///casa/docs/sub/a%C3%B1o.txt")
            }]
        );
        assert!(named("lee @x.txt", &ctx).is_empty());
    }

    /// Review: a name that cannot be typed as it is (not UTF-8, a control
    /// character) is not offered — its stand-in would name another file —
    /// and the stand-in typed names only the file that carries it.
    #[test]
    fn a_name_that_cannot_be_typed_is_not_offered() {
        let entries = vec![
            entry("file:///casa/docs/a%FFb", false),
            entry("file:///casa/docs/c%01d", false),
            entry("file:///casa/docs/a%EF%BF%BDb", false),
        ];
        let ctx = three(&entries);
        let offered: Vec<String> = mention_candidates(&ctx, 10)
            .into_iter()
            .filter_map(|m| match m {
                MentionItem::Entry { name, .. } => Some(name),
                MentionItem::Pane { .. } | MentionItem::Norte => None,
            })
            .collect();
        assert_eq!(offered, vec!["a\u{FFFD}b"]);
        assert_eq!(typed("@a").mention_matches(&ctx).len(), 1);
        assert_eq!(
            named("lee @a\u{FFFD}b", &ctx),
            vec![AiMention::Path {
                path: vp("file:///casa/docs/a%EF%BF%BDb")
            }]
        );
    }

    /// Review: the pane words come from the reader's language with no
    /// setup — they were English unless a frontend set them, and none did.
    #[test]
    fn the_pane_words_follow_the_language() {
        norte_i18n::force(norte_i18n::Lang::Es);
        let entries = listing();
        let ctx = three(&entries);
        let mut a = Assistant::default();
        for c in "copia al panel izq ".chars() {
            a.push_char_in(c, &ctx);
        }
        assert_eq!(a.input(), "copia al @left ");
    }

    /// Review: a file called like a pane word, a number or `~` is picked
    /// as `@./name`, never as the pane or the home folder it spells.
    #[test]
    fn a_file_named_like_a_pane_or_home_is_itself() {
        let entries = vec![
            entry("file:///casa/docs/2", false),
            entry("file:///casa/docs/~", true),
            entry("file:///casa/docs/left", false),
        ];
        let ctx = three(&entries);
        let inserts: Vec<String> = mention_candidates(&ctx, 10)
            .iter()
            .filter(|m| matches!(m, MentionItem::Entry { .. }))
            .map(MentionItem::insert)
            .collect();
        assert_eq!(inserts, vec!["@./2", "@./~/", "@./left"]);
        let mut a = typed("lee @lef");
        assert!(a.complete_mention(&ctx));
        assert_eq!(a.input(), "lee @./left ");
        assert_eq!(
            named("lee @./2 @./~/ @./left", &ctx),
            vec![
                AiMention::Path {
                    path: vp("file:///casa/docs/2")
                },
                AiMention::Path {
                    path: vp("file:///casa/docs/~")
                },
                AiMention::Path {
                    path: vp("file:///casa/docs/left")
                },
            ]
        );
    }
}

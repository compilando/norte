//! The assistant panel's conversation (ADR 0186), the same model for the
//! terminal and the window: what the reader typed, what came back, which
//! turn the cursor is on, and the request the next Enter sends.
//!
//! An `Order` turn is a proposal. Applying it is the reader's gesture, and
//! it runs through the box's own executor (ADR 0185) — nothing here runs
//! anything.

use std::collections::BTreeSet;

use norte_proto::methods::{
    AI_ANSWER_NOTE_MAX, AI_CHAT_MAX_MESSAGES, AI_CHAT_MAX_TEXT_BYTES, AI_MAX_MENTIONS,
    AI_SKILL_NAME_MAX, AiChatMessage, AiChatRole, AiChatTurn, AiCommandKill, AiConsentHow,
    AiFindQuery, AiMention, AiRowFailure, AiRunAnswer, AiRunAsk, AiRunCap, AiRunEvent, AiRunParams,
    AiScript, AiScriptLang, AiSkillInfo, AiTable, AiUndoRange, AiWrites,
};
use norte_proto::methods::{AI_HELP_SKILL, AiHelpPage, AiSkillSource};
use norte_proto::{TaskId, VPath};

use crate::help_chords::Chords;

mod about;
mod mentions;
pub use mentions::{
    MENTION_MATCHES_MAX, MentionError, MentionItem, PaneRef, PaneWords, PanesCtx,
    mention_candidates, mention_error_text,
};

/// What a run is waiting for the reader to say (ADR 0200).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asking {
    /// May these files' content go to this provider?
    Consent {
        /// The skill reading them.
        skill: String,
        /// Where the content would go.
        provider: String,
        /// The folder read, which an "always" would cover.
        root: VPath,
        /// "Always" is an answer: the reader named the skill.
        offers_always: bool,
        /// How many files.
        files: u64,
        /// Their size, in bytes.
        bytes: u64,
        /// The first few of them.
        first: Vec<VPath>,
    },
    /// The run reached a cap: go on for as much again?
    Cap {
        /// Which cap.
        cap: AiRunCap,
        /// Files or bytes sent so far.
        done: u64,
    },
    /// May this shell line run (ADR 0201)?
    Command {
        /// The line, verbatim: the card shows every byte of it.
        line: String,
        /// The folder it runs in.
        cwd: VPath,
        /// Why, in the model's words.
        why: String,
        /// Where its output goes.
        provider: String,
        /// Isolated by a sandbox; `false` = it can reach what the reader can.
        sandboxed: bool,
        /// "Always" is an answer: every part needing one is a plain program.
        offers_always: bool,
        /// What "always" would let run here without asking.
        programs: Vec<String>,
        /// A script instead of the line: shown whole.
        script: Option<AiScript>,
        /// Where it may write.
        writes: AiWrites,
        /// The text of the folder file the line runs, and whether it is
        /// only its start.
        file_text: Option<(String, bool)>,
    },
}

/// How long a card is up before a key answers it, in ms: a key typed
/// before it appeared must not be a yes (ADR 0200). Shortened by tests.
pub static ANSWER_DELAY_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(500);

impl Asking {
    /// "Always" is one of its answers: a consent for a skill the reader
    /// named, or a command with no dangerous or content part; never a cap.
    #[must_use]
    pub fn offers_always(&self) -> bool {
        matches!(
            self,
            Self::Consent {
                offers_always: true,
                ..
            } | Self::Command {
                offers_always: true,
                ..
            }
        )
    }
}

/// What a run said it sent, and on what authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Egress {
    /// Where it went.
    pub provider: String,
    /// How many files.
    pub files: u64,
    /// How many bytes.
    pub bytes: u64,
    /// Asked now, a standing "always", or a local model.
    pub how: AiConsentHow,
}

/// One tool call of a run, as the panel lists it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StepRow {
    /// The tool (`list`, `find`, `skill`…).
    pub tool: String,
    /// What it looked at, if anything.
    pub path: Option<VPath>,
    /// How many entries a `find` counted.
    pub count: Option<u64>,
    /// The count stopped at its cap: "at least".
    pub at_least: bool,
    /// The core refused the call (outside the panes, through a link…).
    pub refused: bool,
    /// How long it took; 0 while it runs.
    pub ms: u64,
    /// The skill a `skill` step followed.
    pub skill: Option<String>,
    /// The shell line a `run` step ran or handed over (ADR 0201).
    pub line: Option<String>,
    /// Its command's task while it runs: what the stop key cancels.
    pub task: Option<TaskId>,
    /// The last lines it printed, while it runs.
    pub tail: Vec<String>,
    /// How it ended: its exit code…
    pub exit: Option<i32>,
    /// …or that it was killed.
    pub killed: Option<AiCommandKill>,
    /// It needed a terminal: it went to a new tab, not run here.
    pub handed: bool,
    /// What a `find` looked for (its name pattern), once it is done.
    pub what: Option<String>,
}

/// A run's `find` with hits: its query, the count and whether it is a floor.
pub type Found = (AiFindQuery, u64, bool);

/// One turn of the conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Turn {
    /// What the reader wrote.
    Reader(String),
    /// A vetted order, with the folder it was written for.
    Order {
        /// The line.
        text: String,
        /// What it does, in the model's words.
        note: String,
        /// The focused folder when it was asked: Apply runs against the
        /// CURRENT pane, and the panel says when the two differ.
        written_for: VPath,
    },
    /// Prose.
    Answer(String),
    /// A system command the reader runs themselves, in a new terminal tab.
    Command {
        /// The shell it was written for (`sh`, `powershell`).
        shell: String,
        /// The line, already vetted by the daemon.
        line: String,
        /// Why, in the model's words.
        why: String,
    },
    /// Why there was no turn, already translated; never sent back.
    Failed(String),
    /// What a run did before its answer (ADR 0199): folded to one line,
    /// unfolded to a row per step. Never sent back.
    Steps {
        /// One per tool call, in order.
        rows: Vec<StepRow>,
        /// The steps' time added up.
        ms: u64,
        /// The last `find`, if it counted anything: "See the N".
        find: Option<Found>,
        /// What file content left, when any did: always shown, folded or
        /// not.
        egress: Option<Egress>,
    },
    /// The table a run built (ADR 0202): after its steps, before its
    /// answer. Never sent back as a message; the newest one rides in the
    /// next request, for `export`.
    Table {
        /// As the daemon sent it; cells are masked when painted
        /// ([`table_cells`]).
        table: AiTable,
    },
    /// What a command left in `$OUT`, now new files in the folder (spec
    /// 2026-12-22 §3). Kept however the run ends — the files are there —
    /// and never sent back.
    Imported {
        /// By their final names.
        files: Vec<VPath>,
        /// How many took a ` (n)` name.
        renamed: u32,
        /// Links, devices and names never imported.
        skipped: u32,
        /// Past the caps.
        left_out: u32,
        /// What Undo takes back (`journal.undo_after`); `None` without a
        /// journal.
        undo: Option<AiUndoRange>,
    },
    /// The question went with norte's own help (ADR 0211): the titles of
    /// the pages sent, so the reader sees it happened. Never sent back.
    Help {
        /// The pages' titles, best first.
        titles: Vec<String>,
    },
}

/// The line a [`Turn::Help`] shows: which help pages went with the
/// question, in `lang`.
#[must_use]
pub fn help_summary(titles: &[String], lang: norte_i18n::Lang) -> String {
    norte_i18n::ta_in(
        lang,
        "assistant-help-used",
        &[("topics", titles.join(", ").as_str())],
    )
}

/// How many turns in a row the last help pages keep riding without a
/// question of their own (ADR 0211): "and how do I change it?" still has
/// them.
const STICKY_TURNS: u8 = 3;

/// What Apply acts on: an order runs in the panes, a command opens in a
/// new terminal tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Actionable<'a> {
    /// A `:` order.
    Order(&'a str),
    /// A system command line.
    Command(&'a str),
    /// What a `find` found: opened as a results tab.
    Found(&'a AiFindQuery),
    /// What a command brought in: undone as one range, after a
    /// confirmation ([`crate::orders::import_undo_cut`]).
    Undo(AiUndoRange),
}

/// The most turns the conversation keeps; older ones fall off. Only the
/// newest [`AI_CHAT_MAX_MESSAGES`] are ever sent, and every repaint wraps
/// all that are kept.
pub const MAX_TURNS: usize = 200;

/// The conversation.
#[derive(Debug, Clone, Default)]
pub struct Assistant {
    turns: Vec<Turn>,
    input: String,
    pending: Option<VPath>,
    cursor: usize,
    /// Bumped by every request and every cancel: an answer carrying an
    /// older one is for a request nobody is waiting for any more.
    generation: u64,
    /// How many turns the cap has dropped: what turns an index into a
    /// stable name, since a turn dropping shifts every index after it.
    dropped: usize,
    /// The run in flight's steps so far.
    live: Vec<StepRow>,
    /// Its last `find` with hits.
    live_find: Option<Found>,
    /// What `ai.skills` listed; `None` until it answers, and then a
    /// `/name` is the daemon's to judge.
    skills: Option<Vec<AiSkillInfo>>,
    /// The `Steps` turns shown unfolded, by absolute number.
    unfolded: BTreeSet<usize>,
    /// The question the run in flight waits on, with its id and when it
    /// came. Boxed, like the egress: the controller's futures carry this
    /// struct, and clippy caps their size.
    asking: Option<Box<(u32, Asking, std::time::Instant)>>,
    /// What the run in flight said it sent.
    live_egress: Option<Box<Egress>>,
    /// The run in flight's newest table. Boxed like the egress.
    live_table: Option<Box<AiTable>>,
    /// What the run in flight's commands brought in, as turns to land.
    live_imports: Vec<Turn>,
    /// The first code row a terminal shows of the card's code, which may
    /// be longer than the panel.
    card_scroll: usize,
    /// "3" on a command card: the input is the note to the model, and this
    /// is the draft it replaced, given back after.
    noting: Option<String>,
    /// A line the run handed to a terminal tab, `(line, folder)`, until the
    /// frontend opens it.
    handover: Option<(String, VPath)>,
    /// The panes a message of this conversation mentioned, by slot: they
    /// stay in reach for the next ones (ADR 0204).
    reach: BTreeSet<u64>,
    /// Set from outside, or rarely: boxed together because the TUI's `App`
    /// holds this inline and its futures sit at clippy's `large_futures`
    /// limit. A field added here costs nothing there.
    extras: Box<Extras>,
}

#[derive(Debug, Clone, Default)]
struct Extras {
    /// The words that turn "panel 3" into `@3` as it is typed: set, or the
    /// active language's, read when used so a language switch applies.
    words: Option<PaneWords>,
    /// The reader's keys, to render norte's help with (ADR 0211); `None`
    /// until the frontend sets them, and then nothing is routed.
    chords: Option<std::sync::Arc<Chords>>,
    /// The last help pages sent, and the quiet turns they have ridden since.
    sticky: Option<(Vec<AiHelpPage>, u8)>,
}

/// `/name rest` → the name and the rest, when the name could be a skill's
/// (`[a-z0-9-]`): `/home/x …` is a path, not a skill.
fn skill_prefix(text: &str) -> Option<(&str, &str)> {
    let rest = text.strip_prefix('/')?;
    let (name, body) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    let shaped = !name.is_empty()
        && name.len() <= AI_SKILL_NAME_MAX
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    shaped.then_some((name, body.trim()))
}

/// `text` cut to at most `max` bytes, on a char boundary.
fn capped(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_owned();
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

impl Assistant {
    /// The turns, oldest first.
    #[must_use]
    pub fn turns(&self) -> &[Turn] {
        &self.turns
    }

    /// What is being typed.
    #[must_use]
    pub fn input(&self) -> &str {
        &self.input
    }

    /// Whether a request is in flight.
    #[must_use]
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }

    /// The turn under the cursor.
    #[must_use]
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Types a character.
    pub fn push_char(&mut self, c: char) {
        if self.input.len() + c.len_utf8() <= AI_CHAT_MAX_TEXT_BYTES {
            self.input.push(c);
        }
    }

    /// Appends a paste (its first line), within the cap.
    pub fn push_str(&mut self, s: &str) {
        for c in s.lines().next().unwrap_or("").chars() {
            self.push_char(c);
        }
    }

    /// Deletes the last character.
    pub fn backspace(&mut self) {
        self.input.pop();
    }

    /// The cursor one turn up.
    pub fn up(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    /// The cursor one turn down.
    pub fn down(&mut self) {
        self.cursor = (self.cursor + 1).min(self.turns.len().saturating_sub(1));
    }

    /// Types a character; a space may turn "panel 3" into `@3` when pane 3
    /// is open (ADR 0204).
    pub fn push_char_in(&mut self, c: char, ctx: &PanesCtx<'_>) {
        self.push_char(c);
        if c != ' ' {
            return;
        }
        let words = match &self.extras.words {
            Some(w) => mentions::rewrite_words(&self.input, w, ctx),
            None => mentions::rewrite_words(
                &self.input,
                &PaneWords::for_lang(norte_i18n::active()),
                ctx,
            ),
        };
        if let Some(done) = words {
            self.input = done;
        }
    }

    /// Deletes the last character, or the whole mention it ends.
    pub fn backspace_in(&mut self, ctx: &PanesCtx<'_>) {
        match mentions::backspace(&self.input, ctx) {
            Some(rest) => self.input = rest,
            None => self.backspace(),
        }
    }

    /// The `@` picker's rows for the mention being typed.
    #[must_use]
    pub fn mention_matches(&self, ctx: &PanesCtx<'_>) -> Vec<MentionItem> {
        let mut out = mentions::matches(&self.input, ctx);
        if self.knows_norte() && mentions::typing_norte(&self.input) {
            out.insert(0, MentionItem::Norte);
            out.truncate(MENTION_MATCHES_MAX);
        }
        out
    }

    /// Whether `@norte` means anything here: norte's own help skill is
    /// listed, built in and usable, and the reader's keys are set
    /// (ADR 0211). A picker that owns its text field offers
    /// [`MentionItem::Norte`] only then.
    #[must_use]
    pub fn knows_norte(&self) -> bool {
        self.extras.chords.is_some() && self.help_available()
    }

    /// Tab on a mention: the one match, or the prefix the matches share.
    pub fn complete_mention(&mut self, ctx: &PanesCtx<'_>) -> bool {
        match mentions::complete(&self.input, ctx) {
            Some(done) => {
                self.input = done;
                true
            }
            // `@no` and nothing else it could be: `@norte`.
            None if self.knows_norte()
                && mentions::typing_norte(&self.input)
                && mentions::matches(&self.input, ctx).is_empty() =>
            {
                let start = self.input.rfind('@').unwrap_or(self.input.len());
                self.input.truncate(start);
                self.input.push_str("@norte ");
                true
            }
            None => false,
        }
    }

    /// The panes this conversation mentioned, by slot.
    #[must_use]
    pub fn reach(&self) -> &BTreeSet<u64> {
        &self.reach
    }

    /// The reader's words for "pane", "left" and "right", instead of the
    /// active language's.
    pub fn set_pane_words(&mut self, words: PaneWords) {
        self.extras.words = Some(words);
    }

    /// The reader's Enter: the request to send, or `None` while one is in
    /// flight or there is nothing typed. The history is the newest turns
    /// that fit [`AI_CHAT_MAX_MESSAGES`]; an order goes back as its line,
    /// a failure not at all.
    ///
    /// # Errors
    /// A mention that cannot be sent ([`MentionError`]): nothing is sent
    /// and the input stays as it was.
    pub fn submit(&mut self, ctx: &PanesCtx<'_>) -> Result<Option<AiRunParams>, MentionError> {
        if self.pending.is_some() || self.input.trim().is_empty() || ctx.active().is_none() {
            return Ok(None);
        }
        // `@norte` asks for the help, never names a file (ADR 0211).
        let scan = mentions::scan(&about::strip_norte(&self.input), ctx)?;
        let text = std::mem::take(&mut self.input);
        Ok(self.ask_scanned(&text, ctx, scan))
    }

    /// A message that does not come from the input (`@` in the box, the
    /// window's own field): the request, or `None` while a turn is in flight
    /// or there is nothing to say. The input is left as it is.
    ///
    /// `/name rest` follows skill `name` with `rest` as the message; a name
    /// the listed skills lack, or a broken one, is refused here with why,
    /// and nothing is sent. Before the list arrives the daemon judges it.
    ///
    /// # Errors
    /// As [`Assistant::submit`].
    pub fn ask(
        &mut self,
        text: &str,
        ctx: &PanesCtx<'_>,
    ) -> Result<Option<AiRunParams>, MentionError> {
        let scan = mentions::scan(&about::strip_norte(text), ctx)?;
        Ok(self.ask_scanned(text, ctx, scan))
    }

    /// The reader's keys, which norte's help is rendered with before it
    /// goes with a question (ADR 0211). Until set, nothing is routed.
    /// Set again whenever the keymap or the language changes.
    pub fn set_chords(&mut self, chords: std::sync::Arc<Chords>) {
        self.extras.chords = Some(chords);
        // Rendered with the old keys: never sent again.
        self.extras.sticky = None;
    }

    /// Whether the daemon has norte's own help skill, usable: built in,
    /// not broken. A user file that took its name is never routed to.
    fn help_available(&self) -> bool {
        self.skills.iter().flatten().any(|s| {
            s.name == AI_HELP_SKILL && s.source == AiSkillSource::Builtin && s.broken.is_none()
        })
    }

    /// The help pages that go with `text`: this question's own, or the last
    /// ones while they are still sticky and it `names` nothing (a message
    /// with a mention is about that, and ends them). `None` sends the
    /// question as is.
    fn help_for(&mut self, text: &str, names: bool) -> Option<Vec<AiHelpPage>> {
        let chords = self.extras.chords.clone().filter(|_| self.knows_norte())?;
        let topics = match about::route(text, norte_i18n::active(), chords.as_ref()) {
            about::Route::Words(t) | about::Route::Forced(t) => t,
            about::Route::None => Vec::new(),
        };
        let pages = about::pages(&topics, chords.as_ref());
        if !pages.is_empty() {
            self.extras.sticky = Some((pages.clone(), 0));
            return Some(pages);
        }
        match self.extras.sticky.as_mut() {
            Some((pages, quiet)) if *quiet < STICKY_TURNS && !names => {
                *quiet += 1;
                Some(pages.clone())
            }
            _ => {
                self.extras.sticky = None;
                None
            }
        }
    }

    fn ask_scanned(
        &mut self,
        text: &str,
        ctx: &PanesCtx<'_>,
        scan: mentions::Scan,
    ) -> Option<AiRunParams> {
        let text = capped(text.trim(), AI_CHAT_MAX_TEXT_BYTES);
        let active = ctx.active()?;
        if self.pending.is_some() || text.is_empty() {
            return None;
        }
        let here = active.path.clone();
        let other = ctx.other().map(|o| o.path.clone());
        let (skill, body) = match skill_prefix(&text) {
            Some((name, body)) => {
                if let Some(why) = self.refusal(name) {
                    self.push(Turn::Failed(why));
                    return None;
                }
                let body = if body.is_empty() { text.as_str() } else { body };
                (Some(name.to_owned()), body.to_owned())
            }
            None => (None, text.clone()),
        };
        // A skill the reader chose wins over the help, and ends it.
        let help = if skill.is_none() {
            self.help_for(&text, !scan.mentions.is_empty())
        } else {
            self.extras.sticky = None;
            None
        };
        let skill = skill.or_else(|| help.as_ref().map(|_| AI_HELP_SKILL.to_owned()));
        let body = match about::strip_norte(&body) {
            // `@norte` alone: the question it stands for.
            b if b.is_empty() => norte_i18n::t("assistant-norte-alone"),
            b => b,
        };
        self.push(Turn::Reader(text));
        if let Some(pages) = &help {
            self.push(Turn::Help {
                titles: pages.iter().map(|p| p.title.clone()).collect(),
            });
        }
        self.pending = Some(here.clone());
        self.generation += 1;
        self.live.clear();
        self.live_find = None;
        self.live_egress = None;
        self.live_table = None;
        self.live_imports.clear();
        self.asking = None;
        let mut messages: Vec<AiChatMessage> = self
            .turns
            .iter()
            .filter_map(|t| {
                let (role, text) = match t {
                    Turn::Reader(s) => (AiChatRole::User, s.as_str()),
                    Turn::Order { text, .. } => (AiChatRole::Assistant, text.as_str()),
                    Turn::Answer(s) => (AiChatRole::Assistant, s.as_str()),
                    Turn::Command { line, .. } => (AiChatRole::Assistant, line.as_str()),
                    Turn::Failed(_)
                    | Turn::Steps { .. }
                    | Turn::Table { .. }
                    | Turn::Imported { .. }
                    | Turn::Help { .. } => return None,
                };
                Some(AiChatMessage {
                    role,
                    text: capped(text, AI_CHAT_MAX_TEXT_BYTES),
                })
            })
            .collect();
        // The skill's name is the request's, not the message's.
        if let Some(last) = messages.last_mut() {
            last.text = body;
        }
        let skip = messages.len().saturating_sub(AI_CHAT_MAX_MESSAGES);
        messages.drain(..skip);
        // A pane mentioned earlier stays in reach while it is open, under
        // whatever number it has now; one closed since falls away.
        self.reach.extend(scan.slots.iter().copied());
        let mut mentions = scan.mentions;
        for pane in ctx.panes.iter().filter(|p| self.reach.contains(&p.slot)) {
            let m = AiMention::Pane { n: pane.n };
            if !mentions.contains(&m) && mentions.len() < AI_MAX_MENTIONS {
                mentions.push(m);
            }
        }
        let keep: Vec<u64> = self.reach.iter().copied().collect();
        Some(AiRunParams {
            skill,
            // Only one the daemon takes: a table it refuses would fail
            // this request and every later one.
            table: self
                .last_table()
                .filter(|t| t.check_carried().is_ok())
                .cloned(),
            panes: mentions::wire_panes(ctx, &keep),
            mentions,
            help: help.unwrap_or_default(),
            ..AiRunParams::new(messages, here, other)
        })
    }

    /// The newest table the conversation still keeps: what `export`
    /// writes when the next run has none of its own.
    #[must_use]
    pub fn last_table(&self) -> Option<&AiTable> {
        self.turns.iter().rev().find_map(|t| match t {
            Turn::Table { table } => Some(table),
            _ => None,
        })
    }

    /// Why `/name` is not sent, translated; `None` sends it.
    fn refusal(&self, name: &str) -> Option<String> {
        let listed = self.skills.as_ref()?;
        let lang = norte_i18n::active();
        // A hidden skill is norte's to pick, never the reader's (ADR 0211).
        match listed.iter().find(|s| s.name == name && !s.hidden) {
            Some(AiSkillInfo {
                broken: Some(why), ..
            }) => Some(norte_i18n::ta_in(
                lang,
                "assistant-skill-broken",
                &[("name", name), ("why", why)],
            )),
            Some(_) => None,
            None => Some(norte_i18n::ta_in(
                lang,
                "assistant-no-skill",
                &[("name", name)],
            )),
        }
    }

    /// The skills `ai.skills` listed, for `/` and Tab.
    pub fn set_skills(&mut self, skills: Vec<AiSkillInfo>) {
        self.skills = Some(skills);
    }

    /// `ai.skills` has not answered yet.
    #[must_use]
    pub fn skills_unknown(&self) -> bool {
        self.skills.is_none()
    }

    /// Every listed skill the reader may pick, the broken ones included:
    /// `/` shows those with their reason, so a file the reader wrote never
    /// vanishes unexplained. Hidden ones are norte's own (ADR 0211).
    pub fn listed_skills(&self) -> impl Iterator<Item = &AiSkillInfo> {
        self.skills.iter().flatten().filter(|s| !s.hidden)
    }

    /// While the input is `/` and part of a name: the listed skills it
    /// could be, broken ones included. Empty once a space follows the name.
    #[must_use]
    pub fn skill_matches(&self) -> Vec<&AiSkillInfo> {
        let Some(typed) = self.input.strip_prefix('/') else {
            return Vec::new();
        };
        if typed.contains(char::is_whitespace) {
            return Vec::new();
        }
        self.listed_skills()
            .filter(|s| s.name.starts_with(typed))
            .collect()
    }

    /// A `/name` or an `@mention` is being typed at the end of the input:
    /// Tab completes it. Otherwise Tab leaves the panel, as it leaves a
    /// listing.
    #[must_use]
    pub fn completing(&self) -> bool {
        let skill = self.input.starts_with('/') && !self.input.contains(char::is_whitespace);
        let last = self.input.rsplit(char::is_whitespace).next().unwrap_or("");
        skill || last.starts_with('@')
    }

    /// Tab: the input becomes `/<name> ` when exactly one usable skill
    /// matches; a broken one is shown, never completed.
    pub fn complete_skill(&mut self) -> bool {
        let usable: Vec<&AiSkillInfo> = self
            .skill_matches()
            .into_iter()
            .filter(|s| s.broken.is_none())
            .collect();
        let only = match usable.as_slice() {
            [one] => one.name.clone(),
            _ => return false,
        };
        self.input = format!("/{only} ");
        true
    }

    /// The run in flight's events: its steps as they happen, and its turn.
    /// Events of an earlier run, or of a cancelled one, are dropped.
    pub fn on_events(&mut self, generation: u64, events: &[AiRunEvent]) {
        if generation != self.generation || self.pending.is_none() {
            return;
        }
        for event in events {
            match event {
                AiRunEvent::Step { tool, path, .. } => self.live.push(StepRow {
                    tool: tool.clone(),
                    path: path.clone(),
                    ..StepRow::default()
                }),
                AiRunEvent::CommandStarted {
                    step, task, line, ..
                } => {
                    if let Some(row) = self.live_row(*step) {
                        row.task = Some(*task);
                        row.line = Some(line.clone());
                    }
                }
                AiRunEvent::Output { step, lines } => {
                    if let Some(row) = self.live_row(*step) {
                        row.tail.clone_from(lines);
                    }
                }
                AiRunEvent::CommandDone { step, exit, killed } => {
                    if let Some(row) = self.live_row(*step) {
                        row.task = None;
                        row.tail.clear();
                        row.exit = *exit;
                        row.killed = *killed;
                    }
                }
                AiRunEvent::Handover { line, cwd, .. } => {
                    if let Some(row) = self.live.iter_mut().rev().find(|r| r.tool == "run") {
                        row.line = Some(line.clone());
                        row.handed = true;
                    }
                    self.handover = Some((line.clone(), cwd.clone()));
                }
                AiRunEvent::StepDone {
                    step,
                    count,
                    at_least,
                    refused,
                    ms,
                    find,
                    ..
                } => {
                    if let Some(row) = self.live_row(*step) {
                        row.count = *count;
                        row.at_least = *at_least;
                        row.refused = *refused;
                        row.ms = *ms;
                        row.what = find.as_ref().map(|q| q.name.clone());
                    }
                    if let (Some(q), Some(n)) = (find, count)
                        && *n > 0
                    {
                        self.live_find = Some((q.clone(), *n, *at_least));
                    }
                }
                AiRunEvent::Skill { name } => {
                    if let Some(row) = self.live.iter_mut().rev().find(|r| r.tool == "skill") {
                        row.skill = Some(name.clone());
                    }
                }
                AiRunEvent::Ask { id, ask } => {
                    // A newer question: the run waits until it is
                    // cancelled, which the reader can always do.
                    if let Some(asking) = asking_of(ask) {
                        self.asking = Some(Box::new((*id, asking, std::time::Instant::now())));
                        self.card_scroll = 0;
                    }
                }
                AiRunEvent::Egress {
                    provider,
                    files,
                    bytes,
                    how,
                } => {
                    self.live_egress = Some(Box::new(Egress {
                        provider: provider.clone(),
                        files: *files,
                        bytes: *bytes,
                        how: *how,
                    }));
                }
                AiRunEvent::Table { table, .. } => {
                    self.live_table = Some(Box::new(table.clone()));
                }
                AiRunEvent::Imported { .. } => self.live_imports.extend(imported_turn(event)),
                AiRunEvent::Turn { turn } => self.land_for(generation, Ok(turn.clone())),
                // A later daemon's event: nothing this panel can show.
                _ => {}
            }
        }
    }

    /// The question the run in flight waits on.
    #[must_use]
    pub fn asking(&self) -> Option<&Asking> {
        self.asking.as_deref().map(|(_, a, _)| a)
    }

    /// The card has been up long enough for a key to be an answer to it,
    /// not one typed before it appeared ([`ANSWER_DELAY_MS`]).
    #[must_use]
    pub fn answer_ready(&self) -> bool {
        let delay = std::time::Duration::from_millis(
            ANSWER_DELAY_MS.load(std::sync::atomic::Ordering::Relaxed),
        );
        self.asking
            .as_deref()
            .is_some_and(|(_, _, at)| at.elapsed() >= delay)
    }

    /// Answers the question: the card goes, and the id and answer to send
    /// come back. `None` when nothing asks, for "always" where it is not
    /// offered, and for "no" to a command: that opens the note
    /// ([`Self::noting`]), and [`Self::answer_with_note`] sends it.
    pub fn answer(&mut self, answer: AiRunAnswer) -> Option<(u32, AiRunAnswer)> {
        let (id, asking, _) = self.asking.as_deref()?;
        if answer == AiRunAnswer::Always && !asking.offers_always() {
            return None;
        }
        if answer == AiRunAnswer::No
            && matches!(asking, Asking::Command { .. })
            && self.noting.is_none()
        {
            self.noting = Some(std::mem::take(&mut self.input));
            return None;
        }
        let id = *id;
        self.end_card();
        Some((id, answer))
    }

    /// "No" to a command, with what the reader told the model (blank = no
    /// note), cut to [`AI_ANSWER_NOTE_MAX`] characters. The draft the note
    /// replaced comes back to the input.
    pub fn answer_with_note(&mut self, note: &str) -> Option<(u32, AiRunAnswer, Option<String>)> {
        let (id, asking, _) = self.asking.as_deref()?;
        if !matches!(asking, Asking::Command { .. }) {
            return None;
        }
        let id = *id;
        self.end_card();
        let note = note.trim();
        let note = (!note.is_empty()).then(|| note.chars().take(AI_ANSWER_NOTE_MAX).collect());
        Some((id, AiRunAnswer::No, note))
    }

    /// The card goes; a note being written gives the input back its draft.
    fn end_card(&mut self) {
        self.asking = None;
        if let Some(draft) = self.noting.take() {
            self.input = draft;
        }
    }

    /// Moves the card's code one row down (or up), for a terminal whose
    /// panel shows only part of it; the painter clamps it.
    pub fn scroll_card(&mut self, down: bool) {
        self.card_scroll = if down {
            self.card_scroll.saturating_add(1)
        } else {
            self.card_scroll.saturating_sub(1)
        };
    }

    /// The first code row to show ([`Self::scroll_card`]).
    #[must_use]
    pub fn card_scroll(&self) -> usize {
        self.card_scroll
    }

    /// "3" was pressed on a command card: the input is the note.
    #[must_use]
    pub fn noting(&self) -> bool {
        self.noting.is_some()
    }

    /// The line the run handed over and the run's folder, once: the
    /// frontend opens it in a new terminal tab there, typed and not run
    /// (ADR 0198's path). The tab's shell is the reader's default, as for
    /// Apply on a command turn: `Handover.shell` only says what the line
    /// was written for.
    pub fn take_handover(&mut self) -> Option<(String, VPath)> {
        self.handover.take()
    }

    /// The command running now: what the stop key cancels.
    #[must_use]
    pub fn running_command(&self) -> Option<TaskId> {
        self.live.iter().rev().find_map(|r| r.task)
    }

    /// The live row of step `step` (counted from 1).
    fn live_row(&mut self, step: u32) -> Option<&mut StepRow> {
        let index = usize::try_from(step).ok()?.checked_sub(1)?;
        self.live.get_mut(index)
    }

    /// The run in flight's steps so far.
    #[must_use]
    pub fn live_steps(&self) -> &[StepRow] {
        &self.live
    }

    /// Folds or unfolds the `Steps` or `Table` turn numbered `abs`; `false`
    /// if that is not such a turn still kept.
    pub fn toggle_unfold(&mut self, abs: usize) -> bool {
        let folds = abs
            .checked_sub(self.dropped)
            .and_then(|i| self.turns.get(i))
            .is_some_and(|t| matches!(t, Turn::Steps { .. } | Turn::Table { .. }));
        if folds && !self.unfolded.remove(&abs) {
            self.unfolded.insert(abs);
        }
        folds
    }

    /// Whether the turn numbered `abs` is shown unfolded.
    #[must_use]
    pub fn unfolded(&self, abs: usize) -> bool {
        self.unfolded.contains(&abs)
    }

    /// The answer to the request in flight: a turn, or why there is none.
    /// With nothing in flight — it was cancelled — it is dropped.
    pub fn land(&mut self, res: Result<AiChatTurn, String>) {
        let Some(written_for) = self.pending.take() else {
            return;
        };
        // What the run did goes before what it said.
        let rows = std::mem::take(&mut self.live);
        let find = self.live_find.take();
        let egress = self.live_egress.take().map(|e| *e);
        // A run that ended in an error — cancelled from anywhere — leaves
        // no table, as a cancel here does.
        let table = self.live_table.take().filter(|_| res.is_ok());
        self.end_card();
        if !rows.is_empty() {
            let ms = rows.iter().map(|r| r.ms).sum();
            self.push(Turn::Steps {
                rows,
                ms,
                find,
                egress,
            });
        }
        if let Some(table) = table {
            self.push(Turn::Table { table: *table });
        }
        // Unlike a table, kept on an error too: the files are there.
        for t in std::mem::take(&mut self.live_imports) {
            self.push(t);
        }
        let turn = match res {
            Ok(AiChatTurn::Order { text, note }) => Turn::Order {
                text,
                note,
                written_for,
            },
            Ok(AiChatTurn::Answer { text }) => Turn::Answer(plain(&text)),
            Ok(AiChatTurn::Command { shell, line, why }) => Turn::Command { shell, line, why },
            Ok(AiChatTurn::Unknown) => Turn::Failed(norte_i18n::t_in(
                norte_i18n::active(),
                "assistant-newer-kind",
            )),
            Err(why) => Turn::Failed(why),
        };
        self.push(turn);
    }

    /// [`Self::land`] for an answer to request `generation`: one for an
    /// earlier request, or a cancelled one, is dropped.
    pub fn land_for(&mut self, generation: u64, res: Result<AiChatTurn, String>) {
        if generation == self.generation {
            self.land(res);
        }
    }

    /// The current request's number, for [`Self::land_for`].
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Stops waiting for the turn in flight, and says so in `lang`. `false`
    /// if there was none.
    pub fn cancel(&mut self, lang: norte_i18n::Lang) -> bool {
        if self.pending.take().is_none() {
            return false;
        }
        self.generation += 1;
        self.live.clear();
        self.live_find = None;
        self.live_table = None;
        self.end_card();
        // A cancelled run may still have sent: the egress line says so even
        // with no turn to carry it.
        if let Some(e) = self.live_egress.take() {
            let line = egress_line(&e.provider, e.files, e.bytes, e.how, lang);
            self.push(Turn::Failed(line));
        }
        // Files a command already brought in stay, with their Undo.
        for t in std::mem::take(&mut self.live_imports) {
            self.push(t);
        }
        self.push(Turn::Failed(norte_i18n::t_in(lang, "assistant-cancelled")));
        true
    }

    /// The absolute number of the first kept turn: turn `i` of
    /// [`Self::turns`] is `first() + i` for as long as it is kept.
    #[must_use]
    pub fn first(&self) -> usize {
        self.dropped
    }

    /// What Apply acts on in the turn numbered `abs` (see [`Self::first`]),
    /// if it is still kept and is actionable: a click that names a dropped
    /// turn finds nothing rather than its neighbour.
    #[must_use]
    pub fn actionable_numbered(&self, abs: usize) -> Option<Actionable<'_>> {
        self.actionable_at(abs.checked_sub(self.dropped)?)
    }

    /// Appends a turn under the cursor, dropping the oldest beyond
    /// [`MAX_TURNS`].
    fn push(&mut self, turn: Turn) {
        self.turns.push(turn);
        let over = self.turns.len().saturating_sub(MAX_TURNS);
        self.turns.drain(..over);
        self.dropped += over;
        self.cursor = self.turns.len() - 1;
    }

    /// What Apply acts on under the cursor, if the cursor is on an order or
    /// a command.
    #[must_use]
    pub fn selected_actionable(&self) -> Option<Actionable<'_>> {
        self.actionable_at(self.cursor)
    }

    /// What Apply acts on in turn `i`, if that turn is an order or a
    /// command (a click on its button).
    #[must_use]
    pub fn actionable_at(&self, i: usize) -> Option<Actionable<'_>> {
        match self.turns.get(i) {
            Some(Turn::Order { text, .. }) => Some(Actionable::Order(text)),
            Some(Turn::Command { line, .. }) => Some(Actionable::Command(line)),
            Some(Turn::Steps {
                find: Some((q, _, _)),
                ..
            }) => Some(Actionable::Found(q)),
            Some(Turn::Imported { undo: Some(r), .. }) => Some(Actionable::Undo(*r)),
            _ => None,
        }
    }
}

/// An answer as a console shows it: the Markdown a model writes even when
/// asked not to (`**bold**`, `# heading`, `* bullet`) reduced to plain text.
/// Only `**` and line-leading marks go: a lone `*` or `_` can be part of a
/// name (`__init__.py`).
fn plain(text: &str) -> String {
    text.lines()
        .map(|line| {
            let line = line.replace("**", "");
            let indent = line.len() - line.trim_start().len();
            let (lead, rest) = line.split_at(indent);
            let hashes = rest.chars().take_while(|c| *c == '#').count();
            if (1..=6).contains(&hashes) && rest[hashes..].starts_with(' ') {
                format!("{lead}{}", &rest[hashes + 1..])
            } else if let Some(item) = rest.strip_prefix("* ") {
                format!("{lead}- {item}")
            } else {
                line
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Why a turn did not come, as the panel says it: with AI off or no
/// provider, what to add to `norte.toml`; otherwise the error's sentence.
#[must_use]
pub fn failure_text(e: &norte_proto::Error, lang: norte_i18n::Lang) -> String {
    match e {
        norte_proto::Error::Unsupported => setup_help(lang).join("\n"),
        norte_proto::Error::PolicyDenied { rule } if rule == "ai-disabled" => {
            setup_help(lang).join("\n")
        }
        // Which of the three stopped it, and what to change (ADR 0031: a
        // refusal names its rule).
        norte_proto::Error::PolicyDenied { rule } if rule == "ai-local-only" => {
            norte_i18n::t_in(lang, "assistant-denied-local-only")
        }
        norte_proto::Error::PolicyDenied { rule } if rule == "ai-denied-path" => {
            norte_i18n::t_in(lang, "assistant-denied-path")
        }
        // The provider's own words: they name what was wrong (a parameter,
        // a model) far better than any category could.
        norte_proto::Error::ProviderRejected { status, message } => {
            let status = status.to_string();
            if message.trim().is_empty() {
                norte_i18n::ta_in(
                    lang,
                    "assistant-provider-rejected-bare",
                    &[("status", &status)],
                )
            } else {
                norte_i18n::ta_in(
                    lang,
                    "assistant-provider-rejected",
                    &[("status", &status), ("message", message)],
                )
            }
        }
        _ => norte_i18n::t_in(lang, crate::error::error_key(e)),
    }
}

/// A `Steps` turn folded to one line: `3 steps · 1.2 s`.
#[must_use]
pub fn steps_summary(rows: &[StepRow], ms: u64, lang: norte_i18n::Lang) -> String {
    let n = rows.len().to_string();
    #[expect(clippy::cast_precision_loss, reason = "a duration shown to a tenth")]
    let secs = format!("{:.1}", ms as f64 / 1000.0);
    // Two ids, not a Fluent plural: the args are text, and "1" never
    // selects `[one]`.
    let id = if rows.len() == 1 {
        "assistant-steps-one"
    } else {
        "assistant-steps"
    };
    norte_i18n::ta_in(lang, id, &[("n", &n), ("secs", &secs)])
}

/// The Fluent id of a failed row's category.
#[must_use]
pub fn failure_key(f: AiRowFailure) -> &'static str {
    match f {
        AiRowFailure::Unreadable => "assistant-table-failed-unreadable",
        AiRowFailure::NoText => "assistant-table-failed-no-text",
        AiRowFailure::Provider => "assistant-table-failed-provider",
        AiRowFailure::Invalid => "assistant-table-failed-invalid",
        // `Unknown`, and whatever a later daemon names.
        _ => "assistant-table-failed-unknown",
    }
}

/// A table in one line: `12 rows · 2 failed`, and for `classify` the
/// count per label, most first (`bill 7 · letter 3`). Counted here from
/// the rows: the numbers are the table's, never the model's. Not masked —
/// labels are the model's words, masked as each frontend paints.
#[must_use]
pub fn table_summary(t: &AiTable, lang: norte_i18n::Lang) -> String {
    let mut rows = t.rows.len().to_string();
    if t.at_least || t.truncated {
        rows = norte_i18n::ta_in(lang, "assistant-at-least", &[("n", &rows)]);
    }
    let failed = t.failed().to_string();
    let mut s = norte_i18n::ta_in(
        lang,
        "assistant-table-summary",
        &[("rows", &rows), ("failed", &failed)],
    );
    if t.tool == "classify" {
        let mut by: Vec<(&str, usize)> = Vec::new();
        for r in t.rows.iter().filter(|r| r.failed.is_none()) {
            let label = r.cells.get(1).map_or("", String::as_str);
            match by.iter_mut().find(|(l, _)| *l == label) {
                Some((_, n)) => *n += 1,
                None => by.push((label, 1)),
            }
        }
        // Most first; ties keep the order the files came in.
        by.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
        for (label, n) in by {
            s.push_str(" · ");
            s.push_str(&norte_i18n::ta_in(
                lang,
                "assistant-table-label-count",
                &[("label", label), ("n", &n.to_string())],
            ));
        }
    }
    s
}

/// The table to paint: the header, then a row per file up to `max_rows`,
/// every cell masked (`crate::display_name`); a failed row's empty cells
/// say why. Only the rows shown are masked: a table may hold thousands.
#[must_use]
pub fn table_cells(t: &AiTable, lang: norte_i18n::Lang, max_rows: usize) -> Vec<Vec<String>> {
    let width = t.columns.len();
    let mask = |c: &str| crate::display_name(c.as_bytes()).0;
    let mut out = Vec::with_capacity(t.rows.len().min(max_rows) + 1);
    out.push(t.columns.iter().map(|c| mask(c)).collect());
    for r in t.rows.iter().take(max_rows) {
        let why = r.failed.map(|f| norte_i18n::t_in(lang, failure_key(f)));
        out.push(
            (0..width)
                .map(|i| match (r.cells.get(i).map(String::as_str), &why) {
                    (None | Some(""), Some(why)) => why.clone(),
                    (cell, _) => mask(cell.unwrap_or("")),
                })
                .collect(),
        );
    }
    out
}

/// A count as the panel says it: `212`, or `at least 5000` at the cap.
fn count_text(n: u64, at_least: bool, lang: norte_i18n::Lang) -> String {
    if at_least {
        norte_i18n::ta_in(lang, "assistant-at-least", &[("n", &n.to_string())])
    } else {
        n.to_string()
    }
}

/// One step as a row, as a sentence: `find *.pdf in ~/d → 212 found`,
/// `run in ~/d`. Not masked: a name the model chose is in it, so each
/// frontend masks it as it paints. A tool this build does not know keeps
/// its own name.
#[must_use]
pub fn step_line(row: &StepRow, lang: norte_i18n::Lang) -> String {
    let key = format!("assistant-tool-{}", row.tool);
    // A missing id translates to itself.
    let known = norte_i18n::t_in(lang, &key);
    let named = known != key;
    let verb = if named { known } else { row.tool.clone() };
    let place = row
        .path
        .as_ref()
        .map(|p| home_tilde(&crate::path_display(p).0, home_display().as_deref()));
    let mut s = if let Some(skill) = &row.skill {
        format!("{verb} {skill}")
    } else if let Some(line) = &row.line {
        format!("{verb} {line}")
    } else {
        match (&row.what, &place) {
            (Some(what), Some(at)) => format!(
                "{verb} {}",
                norte_i18n::ta_in(lang, "assistant-step-in", &[("what", what), ("where", at)])
            ),
            (None, Some(at)) if named => {
                let in_ =
                    norte_i18n::ta_in(lang, "assistant-step-in", &[("what", ""), ("where", at)]);
                format!("{verb} {}", in_.trim_start())
            }
            (_, Some(at)) => format!("{verb} {at}"),
            (_, None) => verb,
        }
    };
    if row.what.is_some()
        && let Some(n) = row.count
        && !row.refused
    {
        s.push_str(" → ");
        s.push_str(&if n == 1 && !row.at_least {
            norte_i18n::t_in(lang, "assistant-step-found-one")
        } else {
            norte_i18n::ta_in(
                lang,
                "assistant-step-found",
                &[("n", &count_text(n, row.at_least, lang))],
            )
        });
        return s;
    }
    let ended = if row.handed {
        Some(norte_i18n::t_in(lang, "assistant-handover"))
    } else if let Some(kill) = row.killed {
        Some(norte_i18n::t_in(
            lang,
            if kill == AiCommandKill::Timeout {
                "assistant-step-killed-timeout"
            } else {
                "assistant-step-killed-cancel"
            },
        ))
    } else {
        row.exit.map(|code| {
            norte_i18n::ta_in(lang, "assistant-step-exit", &[("code", &code.to_string())])
        })
    };
    if let Some(ended) = ended {
        s.push_str(" … ");
        s.push_str(&ended);
    } else if row.refused {
        s.push_str(" … ");
        s.push_str(&norte_i18n::t_in(lang, "assistant-step-refused"));
    } else if let Some(n) = row.count {
        s.push_str(" … ");
        s.push_str(&count_text(n, row.at_least, lang));
    }
    s
}

/// The question a run asks, as the panel keeps it; `None` for a kind of
/// question a later daemon added.
fn asking_of(ask: &AiRunAsk) -> Option<Asking> {
    Some(match ask {
        AiRunAsk::Consent {
            skill,
            provider,
            root,
            offers_always,
            files,
            bytes,
            first,
        } => Asking::Consent {
            skill: skill.clone(),
            provider: provider.clone(),
            root: root.clone(),
            offers_always: *offers_always,
            files: *files,
            bytes: *bytes,
            first: first.clone(),
        },
        AiRunAsk::Cap { cap, done } => Asking::Cap {
            cap: *cap,
            done: *done,
        },
        AiRunAsk::Command {
            line,
            cwd,
            why,
            provider,
            sandboxed,
            offers_always,
            programs,
            script,
            writes,
            file_text,
            file_cut,
        } => Asking::Command {
            line: line.clone(),
            cwd: cwd.clone(),
            why: why.clone(),
            provider: provider.clone(),
            sandboxed: *sandboxed,
            offers_always: *offers_always,
            programs: programs.clone(),
            script: script.clone(),
            writes: *writes,
            file_text: file_text.clone().map(|t| (t, *file_cut)),
        },
        _ => return None,
    })
}

/// A command card in its parts (ADR 0201, spec 2026-12-22 §2–3), so a
/// frontend can paint each as it needs — the terminal scrolls `code`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandCard {
    /// What it is for, in the model's words: read first.
    pub why: String,
    /// The question: run it, and where.
    pub head: String,
    /// How isolated, and who sees what it prints.
    pub isolation: String,
    /// Where it writes ([`card_writes_line`]).
    pub writes: String,
    /// It writes only new files that can be undone: the one reassuring
    /// case, painted apart from the warnings.
    pub writes_safe: bool,
    /// What would run, a row per line: the line verbatim (not masked: each
    /// frontend masks as it paints), or a script's header and masked
    /// code; then the file a line runs, masked, with its header.
    pub code: Vec<String>,
    /// The answers on offer, as the terminal's key legend.
    pub answers: String,
}

/// A command question as a [`CommandCard`]; `None` for any other.
#[must_use]
pub fn command_card(asking: &Asking, lang: norte_i18n::Lang) -> Option<CommandCard> {
    let Asking::Command {
        line,
        cwd,
        why,
        provider,
        sandboxed,
        offers_always,
        programs,
        script,
        writes,
        file_text,
    } = asking
    else {
        return None;
    };
    let t = |id: &str| norte_i18n::t_in(lang, id);
    let isolation = t(if *sandboxed {
        "assistant-ask-command-sandboxed"
    } else {
        "assistant-ask-command-not-isolated"
    });
    let where_ = home_tilde(&crate::path_display(cwd).0, home_display().as_deref());
    let head = norte_i18n::ta_in(lang, "assistant-ask-command", &[("cwd", &where_)]);
    let isolation = norte_i18n::ta_in(
        lang,
        "assistant-ask-command-isolation",
        &[
            ("isolation", &isolation),
            ("provider", &provider_display(provider)),
        ],
    );
    let mut code = Vec::new();
    match script {
        // Every line of the code that would run, masked.
        Some(s) => {
            code.push(script_header(s, lang));
            code.extend(masked_lines(&s.body));
        }
        // Every byte of it, a row per line of it.
        None => code.extend(line.split('\n').map(|l| format!("  {l}"))),
    }
    if let Some((text, cut)) = file_text {
        code.push(t("assistant-card-runs-file"));
        code.extend(masked_lines(text));
        if *cut {
            code.push(format!("  {}", t("assistant-card-cut")));
        }
    }
    let always = norte_i18n::ta_in(
        lang,
        "assistant-ask-command-always",
        &[("programs", &programs.join(" "))],
    );
    Some(CommandCard {
        why: why.clone(),
        head,
        isolation,
        writes: card_writes_line(*writes, *sandboxed, lang),
        writes_safe: *writes == AiWrites::Out && *sandboxed,
        code,
        answers: answers_legend(
            &t("assistant-ask-run"),
            offers_always.then_some(always.as_str()),
            &t("assistant-ask-no-note"),
        ),
    })
}

/// A script's header: `Python script · 12 lines`.
#[must_use]
pub fn script_header(s: &norte_proto::methods::AiScript, lang: norte_i18n::Lang) -> String {
    let n = s.body.lines().count();
    norte_i18n::ta_in(
        lang,
        if n == 1 {
            "assistant-card-script-one"
        } else {
            "assistant-card-script"
        },
        &[
            ("lang", script_lang_display(s.lang)),
            ("lines", &n.to_string()),
        ],
    )
}

/// A command card as rows: why, the question, isolation, where it writes,
/// the code, answers.
fn command_lines(asking: &Asking, lang: norte_i18n::Lang) -> Vec<String> {
    let Some(c) = command_card(asking, lang) else {
        return Vec::new();
    };
    let mut lines = vec![c.why, c.head, c.isolation, c.writes];
    lines.extend(c.code);
    lines.push(c.answers);
    lines
}

/// The card's line on where a command writes (spec 2026-12-22 §3): new
/// files that can be undone, unless nothing isolates it; or the folder
/// itself. A mode from a later daemon reads as the folder: the cautious
/// claim.
#[must_use]
pub fn card_writes_line(writes: AiWrites, sandboxed: bool, lang: norte_i18n::Lang) -> String {
    norte_i18n::t_in(
        lang,
        match (writes, sandboxed) {
            (AiWrites::Out, true) => "assistant-card-writes-out",
            (AiWrites::Out, false) => "assistant-card-writes-out-open",
            _ => "assistant-card-writes-here",
        },
    )
}

/// A folder as the reader says it: `~/Downloads` under their home.
#[must_use]
pub fn home_tilde(display: &str, home: Option<&str>) -> String {
    let Some(home) = home.filter(|h| !h.is_empty() && *h != "/") else {
        return display.to_owned();
    };
    match display.strip_prefix(home) {
        Some("") => "~".to_owned(),
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        _ => display.to_owned(),
    }
}

/// This process's home folder, for display only (lossy).
fn home_display() -> Option<String> {
    std::env::home_dir().map(|h| h.to_string_lossy().into_owned())
}

/// A provider's name as its maker spells it, when it is one of the known
/// ones; the reader's own name for it otherwise.
#[must_use]
pub fn provider_display(name: &str) -> String {
    let known = match name {
        "openai" => "OpenAI",
        "openrouter" => "OpenRouter",
        "anthropic" => "Anthropic",
        "claude" => "Claude",
        "ollama" => "Ollama",
        "gemini" => "Gemini",
        "vertex" => "Vertex AI",
        "mistral" => "Mistral",
        "groq" => "Groq",
        "deepseek" => "DeepSeek",
        _ => return name.to_owned(),
    };
    known.to_owned()
}

/// A script's language as a person names it.
#[must_use]
pub fn script_lang_display(l: AiScriptLang) -> &'static str {
    match l {
        AiScriptLang::Sh => "shell",
        AiScriptLang::Python => "Python",
        AiScriptLang::Powershell => "PowerShell",
        AiScriptLang::Unknown => "?",
    }
}

/// An `Imported` event as the turn it lands as.
fn imported_turn(e: &AiRunEvent) -> Option<Turn> {
    let AiRunEvent::Imported {
        files,
        renamed,
        skipped,
        left_out,
        undo,
        ..
    } = e
    else {
        return None;
    };
    Some(Turn::Imported {
        files: files.clone(),
        renamed: *renamed,
        skipped: *skipped,
        left_out: *left_out,
        undo: *undo,
    })
}

/// Code as card rows, indented, each one masked (`crate::display_name`):
/// a control or bidi character in the model's code never reaches the
/// screen as itself.
fn masked_lines(text: &str) -> impl Iterator<Item = String> + '_ {
    text.lines()
        .map(|l| format!("  {}", crate::display_name(l.as_bytes()).0))
}

/// An import turn in one line: `3 new files · 1 renamed · 2 left out`.
/// Empty for any other turn.
#[must_use]
pub fn imported_summary(t: &Turn, lang: norte_i18n::Lang) -> String {
    let Turn::Imported {
        files,
        renamed,
        skipped,
        left_out,
        ..
    } = t
    else {
        return String::new();
    };
    // What came, by name (a folder too), masked: the first three, then `…`.
    let mut names: Vec<String> = files
        .iter()
        .take(3)
        .filter_map(|f| f.segments().last().map(|s| crate::display_name(s).0))
        .collect();
    if files.len() > 3 {
        names.push("…".to_owned());
    }
    let mut s = norte_i18n::ta_in(
        lang,
        if files.len() == 1 {
            "assistant-imported-one"
        } else {
            "assistant-imported"
        },
        &[
            ("n", &files.len().to_string()),
            ("names", &names.join(", ")),
        ],
    );
    for (n, id) in [
        (renamed, "assistant-imported-renamed"),
        (skipped, "assistant-imported-skipped"),
        (left_out, "assistant-imported-left-out"),
    ] {
        if *n > 0 {
            s.push_str(" · ");
            s.push_str(&norte_i18n::ta_in(lang, id, &[("n", &n.to_string())]));
        }
    }
    s
}

/// The card for a question, translated: what would leave and where, the
/// first files, and the answers on offer (1, 2, 3 — no 2 for a cap). Not
/// masked: file names are in it, so each frontend masks as it paints.
#[must_use]
pub fn ask_lines(asking: &Asking, lang: norte_i18n::Lang) -> Vec<String> {
    let t = |id: &str| norte_i18n::t_in(lang, id);
    match asking {
        Asking::Consent {
            skill,
            provider,
            root,
            offers_always,
            files,
            bytes,
            first,
        } => {
            let size = crate::human_bytes(*bytes);
            let mut lines = vec![
                norte_i18n::ta_in(
                    lang,
                    "assistant-ask-consent",
                    &[
                        ("provider", provider),
                        ("files", &files.to_string()),
                        ("size", &size),
                    ],
                ),
                norte_i18n::ta_in(
                    lang,
                    "assistant-ask-consent-from",
                    &[("skill", skill), ("root", &crate::path_display(root).0)],
                ),
            ];
            lines.extend(
                first
                    .iter()
                    .map(|p| format!("  {}", crate::path_display(p).0)),
            );
            let more = files.saturating_sub(first.len() as u64);
            if more > 0 {
                lines.push(norte_i18n::ta_in(
                    lang,
                    "assistant-ask-more",
                    &[("n", &more.to_string())],
                ));
            }
            lines.push(answers_legend(
                &t("assistant-ask-once"),
                offers_always.then(|| t("assistant-ask-always")).as_deref(),
                &t("assistant-ask-no"),
            ));
            lines
        }
        Asking::Command { .. } => command_lines(asking, lang),
        Asking::Cap { cap, done } => {
            let line = match cap {
                AiRunCap::Bytes => norte_i18n::ta_in(
                    lang,
                    "assistant-ask-cap-bytes",
                    &[("size", &crate::human_bytes(*done))],
                ),
                _ => norte_i18n::ta_in(
                    lang,
                    "assistant-ask-cap-files",
                    &[("done", &done.to_string())],
                ),
            };
            vec![
                line,
                answers_legend(&t("assistant-ask-continue"), None, &t("assistant-ask-stop")),
            ]
        }
    }
}

/// A card's key legend, numbered with no gap: `1 yes · 2 always · 3 no`,
/// or `1 yes · 2 no` when there is no "always" ([`digit_answer`]).
#[must_use]
pub fn answers_legend(yes: &str, always: Option<&str>, no: &str) -> String {
    match always {
        Some(always) => format!("1 {yes} · 2 {always} · 3 {no}"),
        None => format!("1 {yes} · 2 {no}"),
    }
}

/// The answer a digit gives a card: 1 yes; 2 "always" where offered, else
/// no; 3 always no, so the old habit still says no.
#[must_use]
pub fn digit_answer(c: char, offers_always: bool) -> Option<AiRunAnswer> {
    match c {
        '1' => Some(AiRunAnswer::Once),
        '2' if offers_always => Some(AiRunAnswer::Always),
        '2' | '3' => Some(AiRunAnswer::No),
        _ => None,
    }
}

/// The line that says what file content left, and on what authority.
#[must_use]
pub fn egress_line(
    provider: &str,
    files: u64,
    bytes: u64,
    how: AiConsentHow,
    lang: norte_i18n::Lang,
) -> String {
    let (files, size) = (files.to_string(), crate::human_bytes(bytes));
    if how == AiConsentHow::Local {
        return norte_i18n::ta_in(
            lang,
            "assistant-egress-local",
            &[("provider", provider), ("files", &files), ("size", &size)],
        );
    }
    let how = norte_i18n::t_in(
        lang,
        if how == AiConsentHow::Always {
            "assistant-egress-always"
        } else {
            "assistant-egress-once"
        },
    );
    norte_i18n::ta_in(
        lang,
        "assistant-egress",
        &[
            ("provider", provider),
            ("files", &files),
            ("size", &size),
            ("how", &how),
        ],
    )
}

/// What a `find` found, as the action that opens it: `See the 212`.
#[must_use]
pub fn see_found(found: &Found, lang: norte_i18n::Lang) -> String {
    let (_, n, at_least) = found;
    if *n == 1 && !*at_least {
        return norte_i18n::t_in(lang, "assistant-see-found-one");
    }
    let n = count_text(*n, *at_least, lang);
    norte_i18n::ta_in(lang, "assistant-see-found", &[("n", &n)])
}

/// What the panel shows with AI off: where to turn it on (Settings → AI,
/// ADR 0194) and what that means for the reader's files.
#[must_use]
pub fn setup_help(lang: norte_i18n::Lang) -> Vec<String> {
    vec![
        norte_i18n::t_in(lang, "assistant-setup-1"),
        norte_i18n::t_in(lang, "assistant-setup-2"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use norte_proto::methods::{
        AI_TABLE_FILE_COLUMN, AiFindKind, AiRunAsk, AiSkillContent, AiSkillSource, AiTableRow,
    };

    fn here() -> VPath {
        VPath::parse("file:///home").expect("vpath")
    }

    /// A message from `here()`, one pane, no mentions.
    trait OnePane {
        fn submit2(&mut self) -> Option<AiRunParams>;
        fn ask2(&mut self, text: &str) -> Option<AiRunParams>;
    }

    impl OnePane for Assistant {
        fn submit2(&mut self) -> Option<AiRunParams> {
            self.submit(&PanesCtx::two(&here(), None))
                .expect("no mention")
        }
        fn ask2(&mut self, text: &str) -> Option<AiRunParams> {
            self.ask(text, &PanesCtx::two(&here(), None))
                .expect("no mention")
        }
    }

    fn typed(a: &mut Assistant, s: &str) {
        a.push_str(s);
    }

    #[test]
    fn tab_completes_only_what_is_being_typed() {
        let cases = [
            ("", false),
            ("copy the pdfs", false),
            ("/cou", true),
            ("/count ", false),
            ("unzip @pho", true),
            ("unzip @photos.zip ", false),
            ("@", true),
        ];
        for (input, completing) in cases {
            let mut a = Assistant::default();
            typed(&mut a, input);
            assert_eq!(a.completing(), completing, "{input:?}");
        }
    }

    #[test]
    fn submit_sends_the_history_and_where_the_reader_is() {
        let mut a = Assistant::default();
        typed(&mut a, "hola");
        let p = a.submit2().expect("request");
        assert_eq!(p.messages.len(), 1);
        assert_eq!(p.here, here());
        a.land(Ok(AiChatTurn::Answer { text: "hi".into() }));
        typed(&mut a, "copy the pdfs");
        let p = a.submit2().expect("request");
        let roles: Vec<AiChatRole> = p.messages.iter().map(|m| m.role).collect();
        assert_eq!(
            roles,
            [AiChatRole::User, AiChatRole::Assistant, AiChatRole::User]
        );
    }

    #[test]
    fn a_second_submit_while_pending_sends_nothing() {
        let mut a = Assistant::default();
        typed(&mut a, "one");
        assert!(a.submit2().is_some());
        typed(&mut a, "two");
        assert!(a.submit2().is_none());
        assert_eq!(a.input(), "two", "what was typed is kept");
    }

    #[test]
    fn nothing_typed_sends_nothing() {
        let mut a = Assistant::default();
        typed(&mut a, "   ");
        assert!(a.submit2().is_none());
    }

    #[test]
    fn apply_takes_the_order_under_the_cursor() {
        let mut a = Assistant::default();
        typed(&mut a, "copy");
        let _ = a.submit2();
        a.land(Ok(AiChatTurn::Order {
            text: "sel *.pdf | cp >other".into(),
            note: "n".into(),
        }));
        assert_eq!(
            a.selected_actionable(),
            Some(Actionable::Order("sel *.pdf | cp >other"))
        );
        a.up();
        assert_eq!(
            a.selected_actionable(),
            None,
            "the reader's turn is not an order"
        );
        let Turn::Order { written_for, .. } = &a.turns()[1] else {
            panic!()
        };
        assert_eq!(written_for, &here());
    }

    /// A message from outside the input (`@` in the box, the window's own
    /// field) never touches what is typed, and while a turn is in flight it
    /// is refused — not parked to be glued onto the next message.
    #[test]
    fn ask_never_parks_text_while_a_turn_is_in_flight() {
        let mut a = Assistant::default();
        typed(&mut a, "half typed");
        assert!(a.ask2("a").is_some());
        assert_eq!(a.input(), "half typed", "the input is not touched");
        assert!(a.ask2("b").is_none(), "refused while pending");
        a.land(Ok(AiChatTurn::Answer { text: "ok".into() }));
        let p = a.ask2("c").expect("request");
        assert_eq!(p.messages.last().map(|m| m.text.as_str()), Some("c"));
        assert!(p.messages.iter().all(|m| m.text != "b" && m.text != "bc"));
    }

    #[test]
    fn a_failure_is_shown_but_never_sent_back() {
        let mut a = Assistant::default();
        typed(&mut a, "one");
        let _ = a.submit2();
        a.land(Err("AI is off".into()));
        assert!(!a.pending());
        typed(&mut a, "two");
        let p = a.submit2().expect("request");
        assert!(p.messages.iter().all(|m| m.text != "AI is off"));
        assert_eq!(p.messages.len(), 2);
    }

    #[test]
    fn a_turn_of_a_later_kind_says_it_needs_a_newer_norte() {
        let mut a = Assistant::default();
        typed(&mut a, "one");
        let _ = a.submit2();
        a.land(Ok(AiChatTurn::Unknown));
        assert!(!a.pending());
        assert!(
            matches!(a.turns().last(), Some(Turn::Failed(why)) if !why.starts_with("assistant-"))
        );
    }

    #[test]
    fn the_history_keeps_the_newest_that_fit() {
        let mut a = Assistant::default();
        for i in 0..30 {
            typed(&mut a, &format!("q{i}"));
            let _ = a.submit2();
            a.land(Ok(AiChatTurn::Answer {
                text: format!("a{i}"),
            }));
        }
        typed(&mut a, "last");
        let p = a.submit2().expect("request");
        assert_eq!(p.messages.len(), AI_CHAT_MAX_MESSAGES);
        assert_eq!(p.messages.last().map(|m| m.text.as_str()), Some("last"));
    }

    #[test]
    fn typing_stops_at_the_cap_on_a_char_boundary() {
        let mut a = Assistant::default();
        for _ in 0..AI_CHAT_MAX_TEXT_BYTES {
            a.push_char('é');
        }
        assert!(a.input().len() <= AI_CHAT_MAX_TEXT_BYTES);
        assert!(a.input().is_char_boundary(a.input().len()));
        assert_eq!(capped("añb", 2), "a");
    }

    /// A refusal says WHICH rule stopped it and what to change — "denied by
    /// policy" alone left a reader with local-only on and a cloud provider
    /// with nothing to act on (2026-12-20).
    #[test]
    fn a_refusal_names_its_rule() {
        let lang = norte_i18n::Lang::En;
        let denied = |rule: &str| norte_proto::Error::PolicyDenied { rule: rule.into() };
        let local = failure_text(&denied("ai-local-only"), lang);
        assert!(local.contains("Local models only"), "{local}");
        let path = failure_text(&denied("ai-denied-path"), lang);
        assert!(path.contains("never leave"), "{path}");
        assert_ne!(local, path);
    }

    /// Markdown a model writes anyway reads as clutter in a console panel:
    /// `**` and heading hashes go, `* ` bullets become `- `. Names keep their
    /// underscores (`__init__.py`).
    #[test]
    fn an_answer_drops_markdown_emphasis() {
        let mut a = Assistant::default();
        typed(&mut a, "x");
        a.submit2().expect("request");
        a.land(Ok(AiChatTurn::Answer {
            text: "## Files\n- **Dónde cabe Zen**: a page\n* __init__.py".into(),
        }));
        assert_eq!(
            a.turns().last(),
            Some(&Turn::Answer(
                "Files\n- Dónde cabe Zen: a page\n- __init__.py".into()
            ))
        );
    }

    /// A provider's refusal shows its status and its own words: "internal
    /// error" over an `OpenAI` 400 told the reader nothing (2026-12-20).
    #[test]
    fn a_provider_refusal_shows_what_the_provider_said() {
        let e = norte_proto::Error::ProviderRejected {
            status: 400,
            message: "Unsupported parameter: 'max_tokens'".into(),
        };
        let text = failure_text(&e, norte_i18n::Lang::En);
        assert!(text.contains("400"), "{text}");
        assert!(
            text.contains("Unsupported parameter: 'max_tokens'"),
            "{text}"
        );
        let bare = norte_proto::Error::ProviderRejected {
            status: 404,
            message: String::new(),
        };
        let text = failure_text(&bare, norte_i18n::Lang::En);
        assert!(text.contains("404"), "{text}");
    }

    #[test]
    fn setup_help_reads_in_both_locales() {
        for lang in [norte_i18n::Lang::En, norte_i18n::Lang::Es] {
            let lines = setup_help(lang);
            assert!(
                !lines[0].starts_with("assistant-"),
                "{lang:?}: {}",
                lines[0]
            );
            // ADR 0194: the way in is Settings → AI, not hand-written TOML.
            assert!(
                lines
                    .iter()
                    .all(|l| !l.contains("[ai]") && !l.contains(" = ")),
                "{lang:?}: {lines:?}"
            );
            assert!(lines[0].contains("F11"), "{lang:?}: {}", lines[0]);
        }
    }

    /// A cancelled turn says so, and its late answer is dropped — also one
    /// carrying the generation of a request made before a newer one.
    #[test]
    fn a_cancelled_turn_drops_its_late_answer() {
        let mut a = Assistant::default();
        a.ask2("one").expect("request");
        let first = a.generation();
        assert!(a.cancel(norte_i18n::Lang::En));
        assert!(!a.pending());
        assert!(matches!(a.turns().last(), Some(Turn::Failed(_))));
        assert!(!a.cancel(norte_i18n::Lang::En), "nothing left to cancel");
        a.land_for(
            first,
            Ok(AiChatTurn::Answer {
                text: "late".into(),
            }),
        );
        assert_eq!(a.turns().len(), 2, "the late answer is dropped");

        a.ask2("two").expect("request");
        a.land_for(
            first,
            Ok(AiChatTurn::Answer {
                text: "stale".into(),
            }),
        );
        assert!(a.pending(), "an older request's answer is not this one's");
        a.land_for(a.generation(), Ok(AiChatTurn::Answer { text: "ok".into() }));
        assert_eq!(a.turns().last(), Some(&Turn::Answer("ok".into())));
        a.land(Ok(AiChatTurn::Answer {
            text: "unasked".into(),
        }));
        assert_eq!(a.turns().last(), Some(&Turn::Answer("ok".into())));
    }

    /// The conversation keeps at most `MAX_TURNS`, the cursor on the last.
    #[test]
    fn the_conversation_is_capped() {
        let mut a = Assistant::default();
        for i in 0..MAX_TURNS {
            a.ask2(&format!("q{i}")).expect("request");
            a.land(Ok(AiChatTurn::Answer { text: "a".into() }));
        }
        assert_eq!(a.turns().len(), MAX_TURNS);
        assert_eq!(a.cursor(), MAX_TURNS - 1);
        assert_eq!(a.turns().last(), Some(&Turn::Answer("a".into())));
    }

    /// A turn keeps its number when older ones are dropped: a click that
    /// names a dropped turn finds nothing, never its neighbour.
    #[test]
    fn an_order_keeps_its_number_across_the_cap() {
        let mut a = Assistant::default();
        a.ask2("q").expect("request");
        a.land(Ok(AiChatTurn::Order {
            text: "sel *".into(),
            note: String::new(),
        }));
        let abs = a.first() + 1;
        assert_eq!(a.actionable_numbered(abs), Some(Actionable::Order("sel *")));
        for _ in 0..MAX_TURNS / 2 - 1 {
            a.ask2("q").expect("request");
            a.land(Ok(AiChatTurn::Answer { text: "a".into() }));
        }
        assert_eq!(a.first(), 0, "nothing dropped yet");
        assert_eq!(a.actionable_numbered(abs), Some(Actionable::Order("sel *")));
        a.ask2("q").expect("request");
        a.land(Ok(AiChatTurn::Answer { text: "a".into() }));
        assert_eq!(a.first(), 2);
        assert_eq!(a.actionable_numbered(abs), None, "dropped: found nothing");
        assert_eq!(a.actionable_numbered(0), None);
    }

    /// A command turn is what Apply acts on, goes back to the model as its
    /// line (so it knows what it proposed), and is numbered like an order:
    /// once dropped by the cap, its number finds nothing.
    #[test]
    fn a_command_turn_is_actionable_and_goes_back_as_its_line() {
        let mut a = Assistant::default();
        a.ask2("disk?").expect("request");
        a.land(Ok(AiChatTurn::Command {
            shell: "sh".into(),
            line: "df -h".into(),
            why: "Disk use.".into(),
        }));
        assert_eq!(
            a.turns().last(),
            Some(&Turn::Command {
                shell: "sh".into(),
                line: "df -h".into(),
                why: "Disk use.".into(),
            })
        );
        assert_eq!(a.selected_actionable(), Some(Actionable::Command("df -h")));
        let abs = a.first() + 1;
        assert_eq!(
            a.actionable_numbered(abs),
            Some(Actionable::Command("df -h"))
        );
        let p = a.ask2("thanks").expect("request");
        assert_eq!(p.messages[1].role, AiChatRole::Assistant);
        assert_eq!(p.messages[1].text, "df -h");
        for _ in 0..MAX_TURNS {
            a.land(Ok(AiChatTurn::Answer { text: "a".into() }));
            a.ask2("q").expect("request");
        }
        assert_eq!(a.actionable_numbered(abs), None, "dropped: found nothing");
    }

    fn skill_info(name: &str, broken: Option<&str>) -> AiSkillInfo {
        AiSkillInfo {
            name: name.into(),
            title: name.into(),
            description: "d".into(),
            family: "basic".into(),
            content: AiSkillContent::None,
            source: AiSkillSource::Builtin,
            broken: broken.map(str::to_owned),
            hidden: false,
        }
    }

    fn with_skills() -> Assistant {
        let mut a = Assistant::default();
        a.set_skills(vec![
            skill_info("count", None),
            skill_info("copy-list", None),
            skill_info("find", None),
            skill_info("bad", Some("bad.md: no front matter")),
        ]);
        a
    }

    fn step(n: u32, tool: &str) -> AiRunEvent {
        AiRunEvent::Step {
            step: n,
            tool: tool.into(),
            path: Some(here()),
        }
    }

    fn done(n: u32, ms: u64, find: Option<(u64, bool)>) -> AiRunEvent {
        AiRunEvent::StepDone {
            step: n,
            count: find.map(|(c, _)| c),
            at_least: find.is_some_and(|(_, l)| l),
            unreadable: None,
            refused: false,
            ms,
            find: find.map(|_| query()),
        }
    }

    /// 2026-12-22: one result read "See the 1".
    #[test]
    fn see_found_says_one_result_as_such() {
        assert_eq!(see_found(&(query(), 1, false), EN), "See the result");
        assert_eq!(
            see_found(&(query(), 1, false), norte_i18n::Lang::Es),
            "Ver el resultado"
        );
        assert_eq!(see_found(&(query(), 212, false), EN), "See the 212");
    }

    fn query() -> AiFindQuery {
        AiFindQuery {
            root: here(),
            name: "*.pdf".into(),
            min_bytes: None,
            max_bytes: None,
            days: None,
            recursive: true,
            kind: AiFindKind::File,
        }
    }

    fn answer(text: &str) -> AiRunEvent {
        AiRunEvent::Turn {
            turn: AiChatTurn::Answer { text: text.into() },
        }
    }

    #[test]
    fn a_slash_name_picks_the_skill_and_sends_the_rest() {
        let mut a = with_skills();
        let p = a.ask2("/count pdfs here").expect("request");
        assert_eq!(p.skill.as_deref(), Some("count"));
        assert_eq!(
            p.messages.last().map(|m| m.text.as_str()),
            Some("pdfs here")
        );
        assert!(matches!(a.turns().last(), Some(Turn::Reader(t)) if t == "/count pdfs here"));
    }

    #[test]
    fn an_unknown_skill_is_refused_without_a_request() {
        let mut a = with_skills();
        assert!(a.ask2("/nope pdfs").is_none());
        assert!(!a.pending());
        assert!(matches!(a.turns().last(), Some(Turn::Failed(why)) if why.contains("nope")));
        assert!(a.ask2("/bad pdfs").is_none(), "broken");
        assert!(matches!(a.turns().last(), Some(Turn::Failed(why)) if why.contains("bad")));
    }

    /// A broken skill says WHY: "no skill called" sent the reader looking
    /// for a file that is right there.
    #[test]
    fn a_broken_skill_says_why() {
        let mut a = with_skills();
        assert!(a.ask2("/bad pdfs").is_none());
        assert!(
            matches!(a.turns().last(), Some(Turn::Failed(why)) if why.contains("no front matter")),
            "{:?}",
            a.turns().last()
        );
    }

    /// Before `ai.skills` answered (`@/largest` straight from the box), the
    /// daemon decides: refusing here refused every built-in.
    #[test]
    fn a_skill_before_the_list_arrives_is_left_to_the_daemon() {
        let mut a = Assistant::default();
        let p = a.ask2("/largest here").expect("request");
        assert_eq!(p.skill.as_deref(), Some("largest"));
        assert!(a.skills_unknown());
        a.set_skills(Vec::new());
        assert!(!a.skills_unknown(), "an empty list is a list");
    }

    /// A path typed first is a message, not a skill name.
    #[test]
    fn a_path_is_not_a_skill() {
        let mut a = with_skills();
        let p = a.ask2("/home/x what is it").expect("request");
        assert_eq!(p.skill, None);
        assert_eq!(p.messages[0].text, "/home/x what is it");
    }

    #[test]
    fn live_steps_follow_the_events_of_the_current_run_only() {
        let mut a = Assistant::default();
        a.ask2("x").expect("request");
        let generation = a.generation();
        a.on_events(generation - 1, &[step(1, "list")]);
        assert!(a.live_steps().is_empty(), "an earlier run's event");
        a.on_events(generation, &[step(1, "list"), done(1, 7, None)]);
        assert_eq!(a.live_steps().len(), 1);
        assert_eq!(a.live_steps()[0].tool, "list");
        assert_eq!(a.live_steps()[0].ms, 7);
    }

    #[test]
    fn landing_files_the_steps_before_the_answer() {
        let mut a = Assistant::default();
        a.ask2("pdfs?").expect("request");
        let generation = a.generation();
        a.on_events(
            generation,
            &[
                step(1, "list"),
                done(1, 5, None),
                step(2, "find"),
                done(2, 10, Some((3, false))),
            ],
        );
        a.on_events(generation, &[answer("3 pdf")]);
        assert!(!a.pending());
        assert!(a.live_steps().is_empty());
        let kinds: Vec<&str> = a
            .turns()
            .iter()
            .map(|t| match t {
                Turn::Reader(_) => "reader",
                Turn::Steps { .. } => "steps",
                Turn::Answer(_) => "answer",
                _ => "other",
            })
            .collect();
        assert_eq!(kinds, ["reader", "steps", "answer"]);
        let Turn::Steps { rows, ms, find, .. } = &a.turns()[1] else {
            panic!()
        };
        assert_eq!(rows.len(), 2);
        assert_eq!(*ms, 15);
        assert_eq!(find.as_ref().map(|(_, n, l)| (*n, *l)), Some((3, false)));
    }

    #[test]
    fn a_find_with_hits_is_actionable_and_one_without_is_not() {
        for (count, actionable) in [(3, true), (0, false)] {
            let mut a = Assistant::default();
            a.ask2("pdfs?").expect("request");
            let generation = a.generation();
            a.on_events(
                generation,
                &[
                    step(1, "find"),
                    done(1, 1, Some((count, false))),
                    answer("ok"),
                ],
            );
            let q = query();
            let found = a.actionable_at(1);
            assert_eq!(
                found,
                actionable.then_some(Actionable::Found(&q)),
                "count {count}"
            );
        }
    }

    #[test]
    fn steps_are_not_sent_back_to_the_model() {
        let mut a = Assistant::default();
        a.ask2("pdfs?").expect("request");
        let generation = a.generation();
        a.on_events(
            generation,
            &[step(1, "list"), done(1, 1, None), answer("ok")],
        );
        let p = a.ask2("more").expect("request");
        let roles: Vec<AiChatRole> = p.messages.iter().map(|m| m.role).collect();
        assert_eq!(
            roles,
            [AiChatRole::User, AiChatRole::Assistant, AiChatRole::User]
        );
    }

    #[test]
    fn tab_completes_the_only_matching_skill() {
        let mut a = with_skills();
        a.push_str("/co");
        let names: Vec<&str> = a.skill_matches().iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["count", "copy-list"]);
        assert!(!a.complete_skill(), "two match");
        a.push_str("u");
        assert!(a.complete_skill());
        assert_eq!(a.input(), "/count ");
        assert!(a.skill_matches().is_empty(), "past the name");
        let mut b = with_skills();
        b.push_str("/ba");
        let listed: Vec<&str> = b.skill_matches().iter().map(|s| s.name.as_str()).collect();
        assert_eq!(listed, ["bad"], "a broken skill is listed, with its reason");
        assert!(!b.complete_skill(), "but never completed");
    }

    #[test]
    fn only_a_steps_turn_unfolds() {
        let mut a = Assistant::default();
        a.ask2("x").expect("request");
        let generation = a.generation();
        a.on_events(
            generation,
            &[step(1, "list"), done(1, 1, None), answer("ok")],
        );
        let first = a.first();
        assert!(!a.toggle_unfold(first), "a reader's turn");
        assert!(a.toggle_unfold(first + 1));
        assert!(a.unfolded(first + 1));
        assert!(a.toggle_unfold(first + 1));
        assert!(!a.unfolded(first + 1));
        assert!(!a.toggle_unfold(first + 2), "an answer");
    }

    fn consent_ask(id: u32) -> AiRunEvent {
        consent_ask_with(id, true)
    }

    fn consent_ask_with(id: u32, offers_always: bool) -> AiRunEvent {
        AiRunEvent::Ask {
            id,
            ask: AiRunAsk::Consent {
                skill: "read".into(),
                provider: "claude".into(),
                root: here(),
                offers_always,
                files: 2,
                bytes: 2048,
                first: vec![VPath::parse("file:///d/a.pdf").expect("wire")],
            },
        }
    }

    #[test]
    fn an_ask_shows_a_card_until_answered() {
        let mut a = Assistant::default();
        a.ask2("lee").expect("request");
        assert_eq!(a.answer(AiRunAnswer::Once), None, "nothing asks yet");
        a.on_events(a.generation(), &[step(1, "read"), consent_ask(4)]);
        assert!(matches!(a.asking(), Some(Asking::Consent { files: 2, .. })));
        assert_eq!(
            a.answer(AiRunAnswer::Always),
            Some((4, AiRunAnswer::Always))
        );
        assert!(a.asking().is_none(), "the card goes with the answer");
        assert!(a.pending(), "the run goes on");
    }

    #[test]
    fn always_is_not_offered_for_a_cap() {
        let mut a = Assistant::default();
        a.ask2("lee").expect("request");
        let cap = AiRunEvent::Ask {
            id: 2,
            ask: AiRunAsk::Cap {
                cap: AiRunCap::Files,
                done: 20,
            },
        };
        a.on_events(a.generation(), &[cap]);
        assert_eq!(a.answer(AiRunAnswer::Always), None);
        assert!(a.asking().is_some(), "still asking");
        let asking = a.asking().expect("asking").clone();
        let lines = ask_lines(&asking, norte_i18n::Lang::En).join("\n");
        assert!(lines.contains("20"), "{lines}");
        assert!(!lines.contains(&norte_i18n::t_in(
            norte_i18n::Lang::En,
            "assistant-ask-always"
        )));
        assert_eq!(a.answer(AiRunAnswer::No), Some((2, AiRunAnswer::No)));
    }

    /// A key that was on its way when the card appeared is no answer: the
    /// card is ready only after [`ANSWER_DELAY_MS`].
    #[test]
    fn a_fresh_card_is_not_ready_for_keys() {
        let mut a = Assistant::default();
        a.ask2("lee").expect("request");
        assert!(!a.answer_ready(), "nothing asks");
        a.on_events(a.generation(), &[consent_ask(1)]);
        assert!(!a.answer_ready(), "just appeared");
        ANSWER_DELAY_MS.store(0, std::sync::atomic::Ordering::Relaxed);
        assert!(a.answer_ready());
    }

    /// A skill the model chose: its card has no "always", and 2 answers
    /// nothing.
    #[test]
    fn always_is_not_offered_when_the_model_chose_the_skill() {
        let mut a = Assistant::default();
        a.ask2("lee").expect("request");
        a.on_events(a.generation(), &[consent_ask_with(3, false)]);
        let asking = a.asking().expect("asking").clone();
        assert!(!asking.offers_always());
        let lines = ask_lines(&asking, norte_i18n::Lang::En).join("\n");
        assert!(!lines.contains(&norte_i18n::t_in(
            norte_i18n::Lang::En,
            "assistant-ask-always"
        )));
        assert_eq!(a.answer(AiRunAnswer::Always), None);
        assert_eq!(a.answer(AiRunAnswer::Once), Some((3, AiRunAnswer::Once)));
    }

    #[test]
    fn egress_lands_with_the_turn() {
        let mut a = Assistant::default();
        a.ask2("lee").expect("request");
        let egress = AiRunEvent::Egress {
            provider: "claude".into(),
            files: 2,
            bytes: 2048,
            how: AiConsentHow::Once,
        };
        a.on_events(
            a.generation(),
            &[step(1, "read"), done(1, 3, None), egress, answer("done")],
        );
        let Some(Turn::Steps {
            egress: Some(e), ..
        }) = a.turns().iter().find(|t| matches!(t, Turn::Steps { .. }))
        else {
            panic!("{:?}", a.turns());
        };
        assert_eq!((e.files, e.bytes), (2, 2048));
        for lang in [norte_i18n::Lang::En, norte_i18n::Lang::Es] {
            let line = egress_line(&e.provider, e.files, e.bytes, e.how, lang);
            assert!(line.contains("claude") && line.contains('2'), "{line}");
        }
        let local = egress_line("ollama", 1, 10, AiConsentHow::Local, norte_i18n::Lang::En);
        assert_ne!(
            local,
            egress_line("ollama", 1, 10, AiConsentHow::Once, norte_i18n::Lang::En)
        );
    }

    /// The run says what left with the step that read; a cancel before its
    /// end still shows it, and a later, larger total replaces the earlier.
    #[test]
    fn a_cancel_after_a_read_still_says_what_left() {
        let mut a = Assistant::default();
        a.ask2("lee").expect("request");
        let said = |files| AiRunEvent::Egress {
            provider: "claude".into(),
            files,
            bytes: 2048,
            how: AiConsentHow::Once,
        };
        a.on_events(
            a.generation(),
            &[step(1, "read"), done(1, 3, None), said(1)],
        );
        a.on_events(
            a.generation(),
            &[step(2, "read"), done(2, 3, None), said(3)],
        );
        assert!(a.cancel(norte_i18n::Lang::En));
        let want = egress_line("claude", 3, 2048, AiConsentHow::Once, norte_i18n::Lang::En);
        assert!(
            a.turns()
                .iter()
                .any(|t| matches!(t, Turn::Failed(s) if *s == want)),
            "{:?}",
            a.turns()
        );
    }

    #[test]
    fn a_stale_ask_is_dropped() {
        let mut a = Assistant::default();
        a.ask2("lee").expect("request");
        let old = a.generation();
        a.cancel(norte_i18n::Lang::En);
        a.ask2("otra").expect("request");
        a.on_events(old, &[consent_ask(1)]);
        assert!(a.asking().is_none());
        a.on_events(a.generation(), &[consent_ask(1)]);
        assert!(a.cancel(norte_i18n::Lang::En));
        assert!(a.asking().is_none(), "cancelling takes the card away");
    }

    // ---------- run (ADR 0201) ----------

    const EN: norte_i18n::Lang = norte_i18n::Lang::En;

    fn command_card(sandboxed: bool, offers_always: bool) -> Assistant {
        let mut a = Assistant::default();
        a.ask2("junta las capturas").expect("request");
        let ask = AiRunEvent::Ask {
            id: 7,
            ask: AiRunAsk::Command {
                line: "img2pdf a.png -o b.pdf".into(),
                cwd: VPath::parse("file:///home/d").expect("wire"),
                why: "one PDF".into(),
                provider: "claude".into(),
                sandboxed,
                offers_always,
                programs: vec!["img2pdf".into()],
                script: None,
                writes: norte_proto::methods::AiWrites::Here,
                file_text: None,
                file_cut: false,
            },
        };
        a.on_events(a.generation(), &[step(1, "run"), ask]);
        a
    }

    fn card(a: &Assistant) -> Vec<String> {
        ask_lines(a.asking().expect("asking"), EN)
    }

    /// A card for `ask`, as the run would send it.
    fn card_for(ask: AiRunAsk) -> Vec<String> {
        let mut a = Assistant::default();
        a.ask2("haz").expect("request");
        a.on_events(
            a.generation(),
            &[step(1, "run"), AiRunEvent::Ask { id: 7, ask }],
        );
        card(&a)
    }

    fn ask_with(
        script: Option<norte_proto::methods::AiScript>,
        writes: AiWrites,
        sandboxed: bool,
        file_text: Option<&str>,
    ) -> AiRunAsk {
        AiRunAsk::Command {
            line: if script.is_some() {
                String::new()
            } else {
                "sh x.sh".into()
            },
            cwd: VPath::parse("file:///home/d").expect("wire"),
            why: "w".into(),
            provider: "claude".into(),
            sandboxed,
            offers_always: false,
            programs: Vec::new(),
            script,
            writes,
            file_text: file_text.map(str::to_owned),
            file_cut: file_text.is_some(),
        }
    }

    /// Spec 2026-12-22 §3: the card says where a command writes, in its
    /// own line — and that "out" without a sandbox is not a promise.
    #[test]
    fn the_card_says_where_it_writes() {
        for (writes, sandboxed, says) in [
            (AiWrites::Out, true, "assistant-card-writes-out"),
            (AiWrites::Out, false, "assistant-card-writes-out-open"),
            (AiWrites::Here, true, "assistant-card-writes-here"),
            (AiWrites::Unknown, true, "assistant-card-writes-here"),
        ] {
            assert_eq!(
                card_writes_line(writes, sandboxed, EN),
                norte_i18n::t_in(EN, says)
            );
            let lines = card_for(ask_with(None, writes, sandboxed, None));
            assert!(
                lines.contains(&norte_i18n::t_in(EN, says)),
                "{says}: {lines:?}"
            );
        }
    }

    /// A script, and a file a line runs, are shown line by line, each one
    /// masked: a bidi override in the code never reaches the card.
    #[test]
    fn script_lines_are_masked() {
        let script = norte_proto::methods::AiScript {
            lang: norte_proto::methods::AiScriptLang::Python,
            body: "print('a')\nx = '\u{202e}gpj.exe'\n".into(),
        };
        let lines = card_for(ask_with(Some(script), AiWrites::Out, true, None));
        let all = lines.join("\n");
        assert!(all.contains("Python script · 2 lines"), "{all}");
        assert!(all.contains("print('a')"), "{all}");
        assert!(!all.contains('\u{202e}'), "{all}");
        let lines = card_for(ask_with(
            None,
            AiWrites::Here,
            true,
            Some("echo hi\n\u{202e}rm -rf x\n"),
        ));
        let all = lines.join("\n");
        assert!(all.contains("sh x.sh"), "{all}");
        assert!(all.contains("Runs this file:"), "{all}");
        assert!(all.contains("echo hi"), "{all}");
        assert!(all.contains("… cut"), "{all}");
        assert!(!all.contains('\u{202e}'), "{all}");
    }

    fn imported(step: u32, n: usize) -> AiRunEvent {
        AiRunEvent::Imported {
            step,
            files: (0..n)
                .map(|i| VPath::parse(&format!("file:///home/d/f{i}.pdf")).expect("wire"))
                .collect(),
            renamed: 1,
            skipped: 0,
            left_out: 2,
            undo: Some(AiUndoRange {
                seq: 10,
                upto_seq: 12,
            }),
        }
    }

    /// Spec 2026-12-22 §3: what a command brought in is a turn of its own,
    /// with the range its Undo takes; never sent back to the model.
    #[test]
    fn an_import_is_a_turn_with_its_undo() {
        let mut a = Assistant::default();
        a.ask2("haz").expect("request");
        a.on_events(a.generation(), &[step(1, "run"), imported(1, 3)]);
        a.land(Ok(AiChatTurn::Answer {
            text: "hecho".into(),
        }));
        let i = a
            .turns()
            .iter()
            .position(|t| matches!(t, Turn::Imported { .. }))
            .expect("an import turn");
        let Turn::Imported {
            files,
            undo,
            left_out,
            ..
        } = &a.turns()[i]
        else {
            unreachable!()
        };
        assert_eq!(files.len(), 3);
        assert_eq!(*left_out, 2);
        assert_eq!(
            *undo,
            Some(AiUndoRange {
                seq: 10,
                upto_seq: 12
            })
        );
        assert!(
            matches!(a.turns()[i + 1], Turn::Answer(_)),
            "before the answer"
        );
        assert_eq!(
            a.actionable_at(i),
            Some(Actionable::Undo(AiUndoRange {
                seq: 10,
                upto_seq: 12
            })),
            "Apply on it is its Undo"
        );
        let summary = imported_summary(&a.turns()[i], EN);
        // 2026-12-22: "1 new file" for a folder of 11 PDFs said nothing of
        // what came; the turn names it.
        assert!(
            summary.starts_with("3 new: f0.pdf, f1.pdf, f2.pdf"),
            "{summary}"
        );
        assert!(summary.contains('1') && summary.contains('2'), "{summary}");
        let mut b = Assistant::default();
        b.ask2("haz").expect("request");
        b.on_events(b.generation(), &[step(1, "run"), imported(1, 5)]);
        b.land(Ok(AiChatTurn::Answer {
            text: "hecho".into(),
        }));
        let five = b
            .turns()
            .iter()
            .find(|t| matches!(t, Turn::Imported { .. }))
            .expect("an import turn");
        assert!(
            imported_summary(five, EN).starts_with("5 new: f0.pdf, f1.pdf, f2.pdf, …"),
            "{}",
            imported_summary(five, EN)
        );
        let next = a.ask2("otra").expect("request");
        assert!(
            next.messages.iter().all(|m| !m.text.contains("f0.pdf")),
            "{next:?}"
        );
    }

    /// The files are in the folder however the run ends: a cancel keeps
    /// the import as a landed turn, with its Undo, not a live one lost.
    #[test]
    fn a_cancelled_run_keeps_no_import_turn_unlanded() {
        let mut a = Assistant::default();
        a.ask2("haz").expect("request");
        a.on_events(a.generation(), &[step(1, "run"), imported(1, 1)]);
        assert!(a.cancel(EN));
        assert!(
            a.turns()
                .iter()
                .any(|t| matches!(t, Turn::Imported { undo: Some(_), .. })),
            "{:?}",
            a.turns()
        );
        // And the next run starts with none of it live.
        a.ask2("otra").expect("request");
        a.land(Ok(AiChatTurn::Answer { text: "ok".into() }));
        let n = a
            .turns()
            .iter()
            .filter(|t| matches!(t, Turn::Imported { .. }))
            .count();
        assert_eq!(n, 1);
    }

    #[test]
    fn a_command_card_shows_the_whole_line_cwd_sandbox_and_provider() {
        for (sandboxed, says) in [
            (true, "assistant-ask-command-sandboxed"),
            (false, "assistant-ask-command-not-isolated"),
        ] {
            let lines = card(&command_card(sandboxed, true)).join("\n");
            for want in [
                "img2pdf a.png -o b.pdf",
                "/home/d",
                "Claude",
                "one PDF",
                &norte_i18n::t_in(EN, says),
            ] {
                assert!(lines.contains(want), "{want:?} in {lines}");
            }
        }
    }

    /// 2026-12-23: the card read "? ▸ run in /home/…   sandbox · output
    /// goes to openai", then the code, and the reason last as "Why: …".
    /// It now says what it will do, then asks, then what that means.
    #[test]
    fn the_command_card_says_why_first_then_asks() {
        let lines = card(&command_card(true, true));
        assert_eq!(lines[0], "one PDF");
        assert_eq!(lines[1], "Run it in /home/d?");
        assert_eq!(lines[2], "Isolated · Claude will see what it prints");
        assert!(!lines.iter().any(|l| l.contains("Why:")), "{lines:?}");
    }

    #[test]
    fn a_digit_answers_as_its_legend_numbers_it() {
        assert_eq!(digit_answer('1', false), Some(AiRunAnswer::Once));
        assert_eq!(digit_answer('2', true), Some(AiRunAnswer::Always));
        assert_eq!(digit_answer('2', false), Some(AiRunAnswer::No));
        // The old habit still says no.
        assert_eq!(digit_answer('3', false), Some(AiRunAnswer::No));
        assert_eq!(digit_answer('4', true), None);
    }

    #[test]
    fn home_reads_as_a_tilde() {
        assert_eq!(
            home_tilde("/home/ana/Downloads", Some("/home/ana")),
            "~/Downloads"
        );
        assert_eq!(home_tilde("/home/ana", Some("/home/ana")), "~");
        assert_eq!(
            home_tilde("/home/anabel", Some("/home/ana")),
            "/home/anabel"
        );
        assert_eq!(home_tilde("/srv/x", None), "/srv/x");
    }

    #[test]
    fn a_known_provider_is_spelt_as_its_maker_does() {
        assert_eq!(provider_display("openai"), "OpenAI");
        assert_eq!(provider_display("openrouter"), "OpenRouter");
        assert_eq!(provider_display("claude"), "Claude");
        assert_eq!(provider_display("mi-servidor"), "mi-servidor");
    }

    #[test]
    fn the_script_header_counts_its_lines() {
        let asking = Asking::Command {
            line: String::new(),
            cwd: VPath::parse("file:///home/d").expect("wire"),
            why: "unpack".into(),
            provider: "openai".into(),
            sandboxed: true,
            offers_always: false,
            programs: Vec::new(),
            script: Some(norte_proto::methods::AiScript {
                lang: AiScriptLang::Python,
                body: "import os\nprint(1)\nprint(2)".into(),
            }),
            writes: norte_proto::methods::AiWrites::Out,
            file_text: None,
        };
        let c = super::command_card(&asking, EN).expect("a command card");
        assert_eq!(c.code[0], "Python script · 3 lines");
    }

    /// The steps read as what was done: "find C10.zip in … → 1 found",
    /// not "find /home … 1".
    #[test]
    fn steps_read_as_sentences() {
        let mut a = Assistant::default();
        a.ask2("x").expect("request");
        a.on_events(
            a.generation(),
            &[step(1, "find"), done(1, 5, Some((212, false)))],
        );
        assert_eq!(
            step_line(&a.live_steps()[0], EN),
            "find *.pdf in /home → 212 found"
        );
        a.on_events(
            a.generation(),
            &[step(2, "find"), done(2, 5, Some((1, false)))],
        );
        assert_eq!(
            step_line(&a.live_steps()[1], EN),
            "find *.pdf in /home → 1 found"
        );
        a.on_events(a.generation(), &[step(3, "run")]);
        assert_eq!(step_line(&a.live_steps()[2], EN), "run in /home");
        a.on_events(a.generation(), &[step(4, "frob")]);
        assert_eq!(step_line(&a.live_steps()[3], EN), "frob /home");
    }

    #[test]
    fn always_names_the_programs() {
        let lines = card(&command_card(true, true));
        let last = lines.last().expect("answers");
        assert!(last.contains("2 always img2pdf here"), "{last}");
        let lines = card(&command_card(true, false));
        let last = lines.last().expect("answers");
        // No gap: the no is 2 when there is no always.
        assert_eq!(last, "1 Run · 2 No, and I'll say why…");
        assert!(
            command_card(true, true)
                .asking()
                .expect("asking")
                .offers_always()
        );
    }

    #[test]
    fn three_on_a_command_card_opens_the_note() {
        let mut a = command_card(true, true);
        typed(&mut a, "draft");
        assert_eq!(a.answer(AiRunAnswer::No), None, "nothing sent yet");
        assert!(a.noting());
        assert!(a.asking().is_some(), "the card stays");
        assert_eq!(a.input(), "", "the input is the note now");
    }

    #[test]
    fn the_note_goes_with_no() {
        let mut a = command_card(true, true);
        typed(&mut a, "draft");
        a.answer(AiRunAnswer::No);
        typed(&mut a, "  use pdfunite ");
        let note = a.input().to_owned();
        assert_eq!(
            a.answer_with_note(&note),
            Some((7, AiRunAnswer::No, Some("use pdfunite".into())))
        );
        assert!(!a.noting() && a.asking().is_none());
        assert_eq!(a.input(), "draft", "the draft comes back");
        // Enter on an empty note is a plain no.
        let mut a = command_card(true, true);
        a.answer(AiRunAnswer::No);
        assert_eq!(a.answer_with_note(""), Some((7, AiRunAnswer::No, None)));
    }

    #[test]
    fn a_handover_is_taken_once() {
        let mut a = Assistant::default();
        a.ask2("instala").expect("request");
        let handover = AiRunEvent::Handover {
            line: "sudo apt install img2pdf".into(),
            shell: "sh".into(),
            cwd: here(),
        };
        a.on_events(a.generation(), &[step(1, "run"), handover]);
        // The run's folder, not wherever the pane is by now.
        assert_eq!(
            a.take_handover(),
            Some(("sudo apt install img2pdf".into(), here()))
        );
        assert_eq!(a.take_handover(), None);
        let row = step_line(&a.live_steps()[0], EN);
        assert!(row.contains("sudo apt install img2pdf"), "{row}");
        assert!(
            row.contains(&norte_i18n::t_in(EN, "assistant-handover")),
            "{row}"
        );
    }

    #[test]
    fn output_updates_the_live_step_tail() {
        let mut a = Assistant::default();
        a.ask2("cuánto ocupa").expect("request");
        let started = AiRunEvent::CommandStarted {
            step: 1,
            task: norte_proto::TaskId::new(9),
            line: "du -sh *".into(),
            sandboxed: true,
        };
        let out = |lines: &[&str]| AiRunEvent::Output {
            step: 1,
            lines: lines.iter().map(|s| (*s).to_owned()).collect(),
        };
        a.on_events(a.generation(), &[step(1, "run"), started, out(&["a", "b"])]);
        assert_eq!(a.live_steps()[0].tail, ["a", "b"]);
        assert_eq!(a.running_command(), Some(norte_proto::TaskId::new(9)));
        assert!(step_line(&a.live_steps()[0], EN).contains("du -sh *"));
        a.on_events(a.generation(), &[out(&["c"])]);
        assert_eq!(a.live_steps()[0].tail, ["c"]);
        let finished = AiRunEvent::CommandDone {
            step: 1,
            exit: Some(0),
            killed: None,
        };
        a.on_events(a.generation(), &[finished]);
        assert_eq!(a.running_command(), None);
        let row = step_line(&a.live_steps()[0], EN);
        let exit = norte_i18n::ta_in(EN, "assistant-step-exit", &[("code", "0")]);
        assert!(row.contains(&exit), "{row}");
    }

    #[test]
    fn a_killed_step_says_so() {
        for (kill, says) in [
            (AiCommandKill::Timeout, "assistant-step-killed-timeout"),
            (AiCommandKill::Cancel, "assistant-step-killed-cancel"),
        ] {
            let mut a = Assistant::default();
            a.ask2("x").expect("request");
            let killed = AiRunEvent::CommandDone {
                step: 1,
                exit: None,
                killed: Some(kill),
            };
            a.on_events(a.generation(), &[step(1, "run"), killed]);
            let row = step_line(&a.live_steps()[0], EN);
            assert!(row.contains(&norte_i18n::t_in(EN, says)), "{row}");
        }
    }

    // ---------- tables (ADR 0202) ----------

    fn row(file: &str, cell: &str, failed: Option<AiRowFailure>) -> AiTableRow {
        AiTableRow {
            path: Some(here()),
            cells: vec![file.into(), cell.into()],
            failed,
        }
    }

    fn classified() -> AiTable {
        AiTable {
            tool: "classify".into(),
            columns: vec![AI_TABLE_FILE_COLUMN.into(), "label".into()],
            rows: vec![
                row("a.pdf", "bill", None),
                row("b.pdf", "bill", None),
                row("c.pdf", "letter", None),
                row("d.pdf", "", Some(AiRowFailure::NoText)),
            ],
            at_least: false,
            truncated: false,
        }
    }

    fn table_event(t: AiTable) -> AiRunEvent {
        AiRunEvent::Table { step: 1, table: t }
    }

    /// A run that classified, then answered.
    fn ran_a_table(a: &mut Assistant) {
        let g = a.generation();
        a.on_events(
            g,
            &[
                step(1, "classify"),
                done(1, 10, None),
                table_event(classified()),
                answer("4 files: 2 bill, 1 letter, 1 failed"),
            ],
        );
    }

    #[test]
    fn a_table_lands_between_the_steps_and_the_answer() {
        let mut a = Assistant::default();
        a.ask2("sort these").expect("request");
        ran_a_table(&mut a);
        let kinds: Vec<&str> = a
            .turns()
            .iter()
            .map(|t| match t {
                Turn::Reader(_) => "reader",
                Turn::Steps { .. } => "steps",
                Turn::Table { .. } => "table",
                Turn::Answer(_) => "answer",
                _ => "other",
            })
            .collect();
        assert_eq!(kinds, ["reader", "steps", "table", "answer"]);
        assert_eq!(a.last_table(), Some(&classified()));
    }

    #[test]
    fn the_next_request_carries_the_last_table() {
        let mut a = Assistant::default();
        let first = a.ask2("sort these").expect("request");
        assert_eq!(first.table, None, "no table yet");
        ran_a_table(&mut a);
        let next = a.ask2("export it").expect("request");
        assert_eq!(next.table, Some(classified()));
    }

    #[test]
    fn a_table_is_never_sent_as_a_message() {
        let mut a = Assistant::default();
        a.ask2("sort these").expect("request");
        ran_a_table(&mut a);
        let next = a.ask2("export it").expect("request");
        let texts: Vec<&str> = next.messages.iter().map(|m| m.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "sort these",
                "4 files: 2 bill, 1 letter, 1 failed",
                "export it"
            ]
        );
    }

    /// A cancelled run's table is not the conversation's: nothing shows it.
    #[test]
    fn a_cancelled_run_leaves_no_table() {
        let mut a = Assistant::default();
        a.ask2("sort these").expect("request");
        let g = a.generation();
        a.on_events(g, &[step(1, "classify"), table_event(classified())]);
        assert!(a.cancel(EN));
        assert_eq!(a.last_table(), None);
    }

    /// A run that ended in an error leaves no table, wherever it was
    /// stopped from (another client, the daemon).
    #[test]
    fn a_run_that_failed_leaves_no_table() {
        let mut a = Assistant::default();
        a.ask2("sort these").expect("request");
        let g = a.generation();
        a.on_events(g, &[step(1, "classify"), table_event(classified())]);
        a.land_for(g, Err("cancelled".into()));
        assert_eq!(a.last_table(), None);
    }

    /// A table the daemon would refuse is not carried: one bad table must
    /// not make every later request fail.
    #[test]
    fn a_table_the_daemon_would_refuse_is_not_carried() {
        let mut a = Assistant::default();
        a.ask2("sort these").expect("request");
        let mut wide = classified();
        wide.columns = (0..=norte_proto::methods::AI_TABLE_MAX_COLUMNS)
            .map(|i| format!("c{i}"))
            .collect();
        let g = a.generation();
        a.on_events(g, &[step(1, "extract"), table_event(wide), answer("done")]);
        let next = a.ask2("export it").expect("request");
        assert_eq!(next.table, None);
    }

    #[test]
    fn the_summary_counts_failed_rows_and_labels() {
        let s = table_summary(&classified(), EN);
        assert!(s.contains('4') && s.contains('1'), "{s}");
        assert!(s.contains("bill 2"), "{s}");
        assert!(s.contains("letter 1"), "{s}");
        assert!(
            s.find("bill").expect("bill") < s.find("letter").expect("letter"),
            "most first: {s}"
        );
        let mut x = classified();
        x.tool = "extract".into();
        assert!(
            !table_summary(&x, EN).contains("bill 2"),
            "labels are classify's"
        );
    }

    #[test]
    fn cells_are_masked() {
        let mut t = classified();
        t.rows[0].cells[1] = "bi\u{1b}[31mll\u{202e}".into();
        let cells = table_cells(&t, EN, usize::MAX);
        assert_eq!(table_cells(&t, EN, 2).len(), 3, "the header and two rows");
        assert_eq!(cells[0], ["file", "label"], "the header first");
        assert!(
            !cells[1][1].contains(['\u{1b}', '\u{202e}']),
            "{:?}",
            cells[1][1]
        );
        assert_eq!(
            cells[4][1],
            norte_i18n::t_in(EN, "assistant-table-failed-no-text")
        );
    }

    /// Every category the wire declares is translated in both locales.
    #[test]
    fn every_row_failure_is_translated() {
        for f in [
            AiRowFailure::Unreadable,
            AiRowFailure::NoText,
            AiRowFailure::Provider,
            AiRowFailure::Invalid,
            AiRowFailure::Unknown,
        ] {
            let id = failure_key(f);
            for lang in [EN, norte_i18n::Lang::Es] {
                assert_ne!(norte_i18n::t_in(lang, id), id, "{id} in {lang:?}");
            }
        }
    }

    // ---------- questions about norte (ADR 0211) ----------

    fn orthodox_chords() -> std::sync::Arc<Chords> {
        use crate::keymap::{CATALOGUE, Effective, Screen, parse_keymap, presets};
        let kf = parse_keymap(presets::source("orthodox").expect("preset")).expect("parses");
        let known: Vec<&str> = CATALOGUE.iter().map(|d| d.name).collect();
        let eff = |s| Effective::build_for(&kf, &[], &known, s).expect("builds");
        std::sync::Arc::new(Chords::new(
            &eff(Screen::Browse),
            &eff(Screen::Viewer),
            &eff(Screen::Dialog),
            EN,
        ))
    }

    fn help_skill() -> AiSkillInfo {
        AiSkillInfo {
            hidden: true,
            ..skill_info(AI_HELP_SKILL, None)
        }
    }

    fn with_help() -> Assistant {
        let mut a = Assistant::default();
        a.set_skills(vec![skill_info("count", None), help_skill()]);
        a.set_chords(orthodox_chords());
        a
    }

    fn answered(a: &mut Assistant) {
        a.land(Ok(AiChatTurn::Answer { text: "a".into() }));
    }

    #[test]
    fn a_routed_question_sends_the_hidden_skill_and_pages() {
        let mut a = with_help();
        let p = a.ask2("what key opens the terminal?").expect("request");
        assert_eq!(p.skill.as_deref(), Some(AI_HELP_SKILL));
        assert!(!p.help.is_empty());
        assert!(a.turns().iter().any(|t| matches!(t, Turn::Help { .. })));
        let last = p.messages.last().expect("the question");
        assert_eq!(last.text, "what key opens the terminal?");
    }

    /// No built-in, usable `norte-help` listed (a user file that took the
    /// name, a broken one, none): no routing.
    #[test]
    fn without_the_builtin_help_skill_nothing_is_routed() {
        let user = AiSkillInfo {
            source: AiSkillSource::User,
            ..help_skill()
        };
        let broken = AiSkillInfo {
            broken: Some("x".into()),
            ..help_skill()
        };
        for skills in [vec![skill_info("count", None)], vec![user], vec![broken]] {
            let mut a = Assistant::default();
            a.set_skills(skills);
            a.set_chords(orthodox_chords());
            let p = a.ask2("what key opens the terminal?").expect("request");
            assert_eq!(p.skill, None);
            assert!(p.help.is_empty());
        }
    }

    #[test]
    fn a_chosen_skill_wins_over_at_norte() {
        let mut a = with_help();
        let p = a.ask2("/count @norte pdfs").expect("request");
        assert_eq!(p.skill.as_deref(), Some("count"));
        assert!(p.help.is_empty());
        assert_eq!(p.messages.last().expect("msg").text, "pdfs");
    }

    #[test]
    fn at_norte_alone_asks_about_norte() {
        let mut a = with_help();
        let p = a.ask2("@norte").expect("request");
        assert_eq!(p.skill.as_deref(), Some(AI_HELP_SKILL));
        assert_eq!(p.help[0].topic, "index");
        let text = &p.messages.last().expect("msg").text;
        assert!(!text.is_empty() && !text.contains("@norte"), "{text}");
    }

    #[test]
    fn pages_stick_for_three_quiet_turns() {
        let mut a = with_help();
        a.ask2("what key opens the terminal?").expect("routed");
        answered(&mut a);
        for i in 0..3 {
            let p = a.ask2("and the other one?").expect("request");
            assert_eq!(p.skill.as_deref(), Some(AI_HELP_SKILL), "quiet turn {i}");
            assert!(!p.help.is_empty(), "quiet turn {i}");
            answered(&mut a);
        }
        let p = a.ask2("and now?").expect("request");
        assert!(
            p.help.is_empty() && p.skill.is_none(),
            "dropped after three"
        );
        answered(&mut a);
        // A chosen skill drops them at once.
        a.ask2("what key opens the terminal?").expect("routed");
        answered(&mut a);
        a.ask2("/count pdfs").expect("request");
        answered(&mut a);
        let p = a.ask2("and the other one?").expect("request");
        assert!(p.help.is_empty());
    }

    /// A message that names something is about that thing: it drops the
    /// sticky pages, so it gets the generic run's tools.
    #[test]
    fn a_mention_ends_the_sticky_pages() {
        let mut a = with_help();
        a.ask2("what key opens the terminal?").expect("routed");
        answered(&mut a);
        let p = a.ask2("list @1").expect("request");
        assert!(p.help.is_empty() && p.skill.is_none(), "{:?}", p.skill);
        answered(&mut a);
        let p = a.ask2("and the other one?").expect("request");
        assert!(p.help.is_empty(), "ended, not skipped");
    }

    /// New keys or a new language: pages rendered with the old ones are
    /// not sent again.
    #[test]
    fn new_chords_drop_the_sticky_pages() {
        let mut a = with_help();
        a.ask2("what key opens the terminal?").expect("routed");
        answered(&mut a);
        a.set_chords(orthodox_chords());
        let p = a.ask2("and the other one?").expect("request");
        assert!(p.help.is_empty());
    }

    /// What would read as `@norte` is spelled apart; any other name starting
    /// with `norte` is a plain file mention.
    #[test]
    fn a_file_that_reads_as_at_norte_is_spelled_apart() {
        let entry = |name: &str| MentionItem::Entry {
            name: name.into(),
            path: here(),
            dir: false,
        };
        assert_eq!(entry("norte.").insert(), "@./norte.");
        assert_eq!(entry("norte?").insert(), "@./norte?");
        assert_eq!(entry("norte.txt").insert(), "@norte.txt");
        assert_eq!(entry("nortes").insert(), "@nortes");
    }

    #[test]
    fn the_norte_help_skill_is_hidden() {
        let mut a = with_help();
        assert!(!a.listed_skills().any(|s| s.name == AI_HELP_SKILL));
        typed(&mut a, "/nor");
        assert!(a.skill_matches().is_empty());
        assert!(a.ask2("/norte-help hi").is_none(), "refused");
        assert!(matches!(a.turns().last(), Some(Turn::Failed(_))));
    }

    #[test]
    fn turn_help_is_never_sent_back() {
        let mut a = with_help();
        a.ask2("what key opens the terminal?").expect("routed");
        answered(&mut a);
        let p = a.ask2("thanks").expect("request");
        let roles: Vec<_> = p.messages.iter().map(|m| m.role).collect();
        assert_eq!(
            roles,
            [AiChatRole::User, AiChatRole::Assistant, AiChatRole::User]
        );
    }

    /// `@norte` is the help; a FILE named `norte` is written `@./norte`.
    #[test]
    fn the_picker_offers_at_norte_and_spells_a_file_named_norte() {
        let mut a = with_help();
        typed(&mut a, "what is @no");
        let ctx = PanesCtx::two(&here(), None);
        assert_eq!(a.mention_matches(&ctx).first(), Some(&MentionItem::Norte));
        assert_eq!(MentionItem::Norte.insert(), "@norte");
        let file = MentionItem::Entry {
            name: "norte".into(),
            path: here(),
            dir: false,
        };
        assert_eq!(file.insert(), "@./norte");
        assert!(a.complete_mention(&ctx));
        assert_eq!(a.input(), "what is @norte ");
        // Without the help skill, `@no` is only a name.
        let mut b = Assistant::default();
        b.set_chords(orthodox_chords());
        typed(&mut b, "@no");
        assert!(b.mention_matches(&ctx).is_empty());
        assert!(!b.complete_mention(&ctx));
    }

    #[test]
    fn the_help_line_is_translated() {
        for lang in [EN, norte_i18n::Lang::Es] {
            let s = help_summary(&["Copying".into(), "Shell".into()], lang);
            assert!(s.contains("Copying") && s.contains("Shell"), "{s}");
            assert!(!s.contains("assistant-help-used"), "{s}");
        }
    }
}

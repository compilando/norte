//! The assistant panel in the window (ADR 0186): the same conversation model
//! as the terminal (`norte_frontend::assistant`), a turn asked of the backend
//! in the background, and Apply through the order line's executor.
//!
//! Part of `controller`: these are methods of `State`.

#[allow(clippy::wildcard_imports)]
use super::*;

use norte_frontend::assistant::{Actionable, Turn};
use norte_proto::methods::{AiRunAnswer, AiRunEvent, AiRunParams};

/// The panel's kind id.
pub(super) const KIND: &str = "assistant";

/// How long a run may take without asking the reader anything, in ms: the
/// daemon's own bound for a turn, so a provider that stalls without
/// closing does not leave the panel waiting. Shortened by tests.
static RUN_MAX_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(5 * 60 * 1000);

/// Shortens the run's deadline, for tests.
pub(crate) fn set_run_max(d: std::time::Duration) {
    RUN_MAX_MS.store(
        u64::try_from(d.as_millis()).unwrap_or(u64::MAX),
        std::sync::atomic::Ordering::Relaxed,
    );
}

/// `bg` to the host's loop; `false` once the host is gone.
async fn tell(mailbox: &mpsc::Sender<Message>, bg: Background) -> bool {
    mailbox
        .send(Message::Background(Box::new(bg)))
        .await
        .is_ok()
}

/// Starts the run and forwards its events until its turn. The start is
/// awaited whole even if `stop` fires: a run the daemon already began must
/// be cancelled, not forgotten. `stop` fires when its sender is dropped.
/// The driver's ends besides the mailbox: what stops it, and the reader's
/// answers to the run's questions.
struct RunLines {
    stop: tokio::sync::oneshot::Receiver<()>,
    answers: mpsc::UnboundedReceiver<Answer>,
}

/// The reader's answer to question `.0`, with the note a "no" to a command
/// carries (ADR 0201).
pub(super) type Answer = (u32, AiRunAnswer, Option<String>);

async fn drive_run(
    backend: Arc<dyn HostBackend>,
    params: AiRunParams,
    generation: u64,
    mailbox: mpsc::Sender<Message>,
    lines: RunLines,
) {
    let RunLines {
        mut stop,
        mut answers,
    } = lines;
    let (task, mut rx) = match backend.ai_run(params).await {
        Ok(started) => started,
        Err(e) => {
            tell(&mailbox, Background::AssistantEnded(generation, e)).await;
            return;
        }
    };
    // While a card waits or a command runs, the run's clock stops and the
    // wait's own ceiling runs instead, as in the daemon (ADR 0200, 0201).
    let run_max =
        std::time::Duration::from_millis(RUN_MAX_MS.load(std::sync::atomic::Ordering::Relaxed));
    let deadline = tokio::time::sleep(run_max);
    tokio::pin!(deadline);
    let mut clock = norte_client::ai_clock::RunClock::default();
    loop {
        tokio::select! {
            biased;
            _ = &mut stop => {
                (task.cancel)();
                return;
            }
            () = &mut deadline => {
                (task.cancel)();
                let why = Error::ProviderUnavailable { retryable: true };
                tell(&mailbox, Background::AssistantEnded(generation, why)).await;
                return;
            }
            Some((ask, answer, note)) = answers.recv() => {
                // A card the run already moved past is a normal race: its
                // refusal says nothing the reader needs.
                let _ = backend.ai_answer(task.id, ask, answer, note).await;
                clock.on_answer(deadline.as_mut());
            }
            batch = rx.recv() => {
                let Some(batch) = batch else { break };
                let turned = batch
                    .events
                    .iter()
                    .any(|e| matches!(e, AiRunEvent::Turn { .. }));
                clock.on_events(&batch.events, run_max.saturating_mul(3), deadline.as_mut());
                if !tell(&mailbox, Background::AssistantEvents(generation, batch.events)).await {
                    (task.cancel)();
                    return;
                }
                if turned {
                    return;
                }
            }
        }
    }
    // The feed closed before a turn: the run ended without one, or its feed
    // overflowed. Stopped either way; its end says why.
    (task.cancel)();
    let mut progress = task.progress;
    let why = match progress.wait_for(|p| p.state.is_terminal()).await {
        Ok(p) => match &p.state {
            norte_proto::TaskState::Failed { error } => error.clone(),
            _ => Error::Internal { panic: false },
        },
        Err(_) => Error::Internal { panic: false },
    };
    tell(&mailbox, Background::AssistantEnded(generation, why)).await;
}

/// A table's header, its first [`crate::dto::ASSISTANT_TABLE_ROWS`] rows
/// and which of them failed, every cell masked (`table_cells`) and clamped.
fn table_view(
    table: &norte_proto::methods::AiTable,
    lang: norte_i18n::Lang,
) -> (Vec<String>, Vec<Vec<String>>, Vec<bool>) {
    let rows = crate::dto::ASSISTANT_TABLE_ROWS;
    let mut grid = norte_frontend::assistant::table_cells(table, lang, rows).into_iter();
    let columns = grid
        .next()
        .unwrap_or_default()
        .into_iter()
        .map(clamp_display)
        .collect();
    let cells = grid
        .map(|r| r.into_iter().map(clamp_display).collect())
        .collect();
    let failed = table
        .rows
        .iter()
        .take(rows)
        .map(|r| r.failed.is_some())
        .collect();
    (columns, cells, failed)
}

/// `… N more` for the rows a snapshot leaves out; empty when none.
fn more_rows(rows: usize, lang: norte_i18n::Lang) -> String {
    let more = rows.saturating_sub(crate::dto::ASSISTANT_TABLE_ROWS);
    if more == 0 {
        return String::new();
    }
    norte_i18n::ta_in(lang, "assistant-table-more", &[("n", &more.to_string())])
}

/// What file content a run sent, as its `steps` turn's note; empty when
/// nothing left.
fn egress_note(e: Option<&norte_frontend::assistant::Egress>, lang: norte_i18n::Lang) -> String {
    e.map_or_else(String::new, |e| {
        norte_frontend::assistant::egress_line(&e.provider, e.files, e.bytes, e.how, lang)
    })
}

/// A model-chosen string as the renderer may show it.
fn shown(s: &str) -> String {
    clamp_display(norte_encoding::mask_terminal_hazards(s))
}

/// Code as the card's rows, hiding none of it: each line masked and cut
/// into rows of at most [`crate::dto::ASSISTANT_CODE_ROW_BYTES`] (a cut
/// row ends in `↩`), never clamped with `…`; a run of three or more blank
/// lines is one row that counts them, so padding cannot push code out of
/// sight. The core already bounds the whole (16 KiB).
fn code_rows(code: &str, lang: norte_i18n::Lang) -> Vec<String> {
    let max = crate::dto::ASSISTANT_CODE_ROW_BYTES;
    let mut rows = Vec::new();
    let mut blank = 0usize;
    let flush = |rows: &mut Vec<String>, blank: &mut usize| {
        if *blank >= 3 {
            let n = blank.to_string();
            rows.push(norte_i18n::ta_in(
                lang,
                "assistant-code-blank",
                &[("n", &n)],
            ));
        } else {
            rows.extend(std::iter::repeat_n(String::new(), *blank));
        }
        *blank = 0;
    };
    for line in code.lines() {
        if line.trim().is_empty() {
            blank += 1;
            continue;
        }
        flush(&mut rows, &mut blank);
        let masked = norte_encoding::mask_terminal_hazards(line);
        let mut rest = masked.as_str();
        while rest.len() > max {
            let mut cut = max;
            while !rest.is_char_boundary(cut) {
                cut -= 1;
            }
            rows.push(format!("{}↩", &rest[..cut]));
            rest = &rest[cut..];
        }
        rows.push(rest.to_owned());
    }
    flush(&mut rows, &mut blank);
    rows
}

impl State {
    /// The panel's projection.
    pub(super) fn assistant_view(&self, id: u32) -> crate::dto::AssistantSlotView {
        let here = self.slot().pane.dir().clone();
        let first = self.assistant.first();
        let turns = self
            .assistant
            .turns()
            .iter()
            .enumerate()
            .map(|(i, t)| self.turn_view(t, first + i, &here))
            .collect();
        let live = self
            .assistant
            .live_steps()
            .iter()
            .map(|r| shown(&norte_frontend::assistant::step_line(r, self.lang)))
            .collect();
        crate::dto::AssistantSlotView {
            slot_id: id,
            turns,
            pending: self.assistant.pending(),
            empty: norte_i18n::t_in(self.lang, "assistant-empty"),
            first: u32::try_from(first).unwrap_or(u32::MAX),
            live,
            skills: self.skills_view(),
            ask: self.ask_view(),
            running: self.assistant.running_command().is_some(),
            tail: self.command_tail(),
            context: self.context_view(),
            mentions: self.mentions_view(),
        }
    }

    /// The visible listings' numbers, `(slot_id, n)` from 1 in reading
    /// order (ADR 0204): a slot behind a tab has none. A results tab has
    /// one, as in the terminal: active, it is where a message works.
    pub(super) fn pane_numbers(&self) -> Vec<(u32, u32)> {
        self.tree
            .slot_ids()
            .into_iter()
            .map(|SlotId(id)| id)
            .filter(|id| !self.hidden(*id) && self.slots.contains_key(id))
            .zip(1..)
            .collect()
    }

    /// The open panes as the assistant takes them (ADR 0204).
    pub(super) fn panes_ctx(&self) -> norte_frontend::assistant::PanesCtx<'_> {
        let active = self.active();
        let numbers = self.pane_numbers();
        // With the panel focused the target role sits on the listing the
        // reader came from, which is also `active()`, so `slot_dest` has
        // nothing. The other pane is then the only other listing, if there
        // is exactly one; with more, none is guessed (as F5's rule).
        let other = self.slot_dest().ok().or_else(|| {
            let mut rest = numbers.iter().map(|(id, _)| *id).filter(|id| *id != active);
            match (rest.next(), rest.next()) {
                (Some(id), None) => Some(id),
                _ => None,
            }
        });
        let panes = numbers
            .into_iter()
            .map(|(id, n)| norte_frontend::assistant::PaneRef {
                slot: u64::from(id),
                n,
                path: self.slots[&id].pane.dir().clone(),
                active: id == active,
                other: Some(id) == other,
            })
            .collect();
        norte_frontend::assistant::PanesCtx {
            panes,
            // Not the `..` row: by name it reads as a child of the folder.
            entries: self.slot().pane.real_entries(),
        }
    }

    /// Adds the assistant panel to `changes` when its context moved since
    /// it last crossed (ADR 0204): a focus change, a pane opened or closed,
    /// or the active listing re-listed. The paths that do so do not know
    /// the panel shows them — the command bar's mechanism.
    pub(super) fn follow_assistant_context(&mut self, changes: &mut Vec<ViewChange>) {
        let Some(id) = self.slot_of_kind(KIND) else {
            self.last_assistant_context = None;
            return;
        };
        let now = (self.context_view(), self.slot().pane.listing_epoch());
        if self.last_assistant_context.as_deref() == Some(&now) {
            return;
        }
        self.last_assistant_context = Some(Box::new(now));
        let painted = changes.iter().any(|c| {
            matches!(c, ViewChange::Slot { slot } if matches!(&**slot, crate::dto::SlotView::Assistant(_)))
        });
        if !painted {
            changes.push(ViewChange::Slot {
                slot: Box::new(crate::dto::SlotView::Assistant(Box::new(
                    self.assistant_view(id.0),
                ))),
            });
        }
    }

    /// The context line: every numbered pane and whether it is in reach.
    fn context_view(&self) -> Vec<crate::dto::AssistantPaneView> {
        let ctx = self.panes_ctx();
        let reach = self.assistant.reach();
        ctx.panes
            .iter()
            .map(|p| crate::dto::AssistantPaneView {
                n: p.n,
                display: norte_frontend::path_display(&p.path).0,
                active: p.active,
                in_reach: p.active || p.other || reach.contains(&p.slot),
            })
            .collect()
    }

    /// The `@` picker's candidates, sanitized.
    fn mentions_view(&self) -> Vec<crate::dto::MentionItemView> {
        use norte_frontend::assistant::MentionItem;
        let ctx = self.panes_ctx();
        // `@norte` first, when it means something here (ADR 0211).
        let norte = self.assistant.knows_norte().then_some(MentionItem::Norte);
        norte
            .into_iter()
            .chain(norte_frontend::assistant::mention_candidates(
                &ctx,
                crate::dto::ASSISTANT_MENTION_ENTRIES,
            ))
            .map(|m| {
                let (label, kind) = match &m {
                    MentionItem::Pane { n, path } => (
                        format!("@{n} {}", norte_frontend::path_display(path).0),
                        "pane",
                    ),
                    MentionItem::Entry { name, dir, .. } => {
                        (name.clone(), if *dir { "dir" } else { "file" })
                    }
                    MentionItem::Norte => (
                        format!(
                            "@norte {}",
                            norte_i18n::t_in(self.lang, "assistant-mention-norte")
                        ),
                        "norte",
                    ),
                };
                crate::dto::MentionItemView {
                    label: shown(&label),
                    insert: shown(&m.insert()),
                    kind: kind.to_owned(),
                }
            })
            .collect()
    }

    /// One turn, numbered `abs`, as the renderer sees it, masked.
    fn turn_view(&self, t: &Turn, abs: usize, here: &VPath) -> crate::dto::AssistantTurnView {
        use norte_frontend::assistant::{see_found, step_line};
        let (kind, text, note, written_for) = match t {
            Turn::Reader(s) => ("reader", s.clone(), String::new(), String::new()),
            Turn::Order {
                text,
                note,
                written_for,
            } => {
                let w = if written_for == here {
                    String::new()
                } else {
                    let (dir, _) = norte_frontend::path_display(written_for);
                    norte_i18n::ta_in(self.lang, "assistant-written-for", &[("dir", &dir)])
                };
                ("order", text.clone(), note.clone(), w)
            }
            Turn::Answer(s) => ("answer", s.clone(), String::new(), String::new()),
            Turn::Command { line, why, .. } => {
                ("command", line.clone(), why.clone(), String::new())
            }
            Turn::Failed(s) => ("failed", s.clone(), String::new(), String::new()),
            // The note says what file content left, if any.
            Turn::Steps {
                rows, ms, egress, ..
            } => (
                "steps",
                norte_frontend::assistant::steps_summary(rows, *ms, self.lang),
                egress_note(egress.as_ref(), self.lang),
                String::new(),
            ),
            // The note counts the rows the snapshot leaves out.
            Turn::Table { table } => (
                "table",
                norte_frontend::assistant::table_summary(table, self.lang),
                more_rows(table.rows.len(), self.lang),
                String::new(),
            ),
            Turn::Imported { .. } => (
                "imported",
                norte_frontend::assistant::imported_summary(t, self.lang),
                String::new(),
                String::new(),
            ),
            // Which help pages went with the question (ADR 0211).
            Turn::Help { titles } => (
                "help",
                norte_frontend::assistant::help_summary(titles, self.lang),
                String::new(),
                String::new(),
            ),
        };
        // An order or a command is ONE line the reader applies: a
        // break in it stays visible as `�`. Prose keeps its lines.
        let text = if kind == "order" || kind == "command" {
            norte_encoding::mask_terminal_hazards(&text)
        } else {
            norte_encoding::mask_terminal_hazards_keep_lines(&text)
        };
        let shell = match t {
            Turn::Command { shell, .. } => norte_encoding::mask_terminal_hazards(shell),
            _ => String::new(),
        };
        let (rows, unfolded, found) = match t {
            Turn::Steps { rows, find, .. } => (
                rows.iter()
                    .map(|r| shown(&step_line(r, self.lang)))
                    .collect(),
                self.assistant.unfolded(abs),
                find.as_ref()
                    .map(|f| shown(&see_found(f, self.lang)))
                    .unwrap_or_default(),
            ),
            Turn::Table { .. } => (Vec::new(), self.assistant.unfolded(abs), String::new()),
            _ => (Vec::new(), false, String::new()),
        };
        let (columns, cells, failed) = match t {
            // Folded, only the summary: masking and sending thousands of
            // cells on every snapshot is what the window never shows.
            Turn::Table { table } if unfolded => table_view(table, self.lang),
            _ => (Vec::new(), Vec::new(), Vec::new()),
        };
        let undo = match t {
            Turn::Imported { undo: Some(_), .. } => {
                norte_i18n::t_in(self.lang, "assistant-imported-undo-button")
            }
            _ => String::new(),
        };
        crate::dto::AssistantTurnView {
            kind: kind.to_owned(),
            text: clamp_display(text),
            note: shown(&note),
            written_for: clamp_display(written_for),
            shell: clamp_display(shell),
            rows,
            unfolded,
            found,
            columns,
            cells,
            failed,
            undo,
        }
    }

    /// The skills `/` offers, masked; a broken one says why.
    fn skills_view(&self) -> Vec<crate::dto::AssistantSkillView> {
        self.assistant
            .listed_skills()
            .map(|s| crate::dto::AssistantSkillView {
                name: shown(&s.name),
                description: shown(&s.description),
                broken: s.broken.as_deref().map_or_else(String::new, |why| {
                    let mark = norte_i18n::t_in(self.lang, "assistant-skill-broken-mark");
                    shown(&format!("{mark}: {why}"))
                }),
            })
            .collect()
    }

    /// The running command's last lines, masked (ADR 0201).
    fn command_tail(&self) -> Vec<String> {
        self.assistant
            .live_steps()
            .iter()
            .rev()
            .find(|r| r.task.is_some())
            .map(|r| r.tail.iter().map(|l| shown(l)).collect())
            .unwrap_or_default()
    }

    /// The run's question, masked: paths in it are the model's choice.
    fn ask_view(&self) -> Option<crate::dto::AssistantAskView> {
        use norte_frontend::assistant::Asking;
        let a = self.assistant.asking()?;
        let mut view = crate::dto::AssistantAskView {
            lines: Vec::new(),
            offers_always: a.offers_always(),
            cap: matches!(a, Asking::Cap { .. }),
            command: String::new(),
            body: Vec::new(),
            always: String::new(),
            script: String::new(),
            file_text: Vec::new(),
            writes: String::new(),
            writes_warn: false,
        };
        let (
            Asking::Command {
                line,
                programs,
                script,
                file_text,
                ..
            },
            Some(card),
        ) = (a, norte_frontend::assistant::command_card(a, self.lang))
        else {
            let mut lines = norte_frontend::assistant::ask_lines(a, self.lang);
            // The last line is the terminal's key legend; the window paints
            // buttons instead.
            lines.pop();
            view.lines = lines.iter().map(|l| shown(l)).collect();
            return Some(view);
        };
        // What runs travels apart, whole, to be shown as code: the rows
        // are why, the question (where), and how isolated.
        view.lines = vec![shown(&card.why), shown(&card.head), shown(&card.isolation)];
        let always = norte_i18n::ta_in(
            self.lang,
            "assistant-ask-command-always",
            &[("programs", &programs.join(" "))],
        );
        view.always = shown(&always);
        view.writes = shown(&card.writes);
        view.writes_warn = !card.writes_safe;
        match script {
            Some(s) => {
                view.body = code_rows(&s.body, self.lang);
                view.script = shown(&norte_frontend::assistant::script_header(s, self.lang));
            }
            None => view.command = norte_encoding::mask_terminal_hazards_keep_lines(line),
        }
        if let Some((text, cut)) = file_text {
            let head = norte_i18n::t_in(self.lang, "assistant-card-runs-file");
            let tail = cut.then(|| norte_i18n::t_in(self.lang, "assistant-card-cut"));
            view.file_text = std::iter::once(head)
                .chain(code_rows(text, self.lang))
                .chain(tail)
                .collect();
        }
        Some(view)
    }

    /// The reader's keys, for the help pages a question about norte takes
    /// (ADR 0211): the two screens help itself resolves in here.
    pub(super) fn assistant_chords(&mut self) {
        let chords = norte_frontend::help_chords::Chords::over(
            &[&self.effective, &self.effective_visor],
            self.lang,
        );
        self.assistant.set_chords(Arc::new(chords));
    }

    /// The panel changed: its slot travels alone.
    pub(super) fn repaint_assistant(&mut self) -> Vec<BridgeEnvelope<UiUpdate>> {
        let Some(id) = self.slot_of_kind(KIND) else {
            return Vec::new();
        };
        let view = self.assistant_view(id.0);
        vec![self.parche(vec![ViewChange::Slot {
            slot: Box::new(crate::dto::SlotView::Assistant(Box::new(view))),
        }])]
    }

    /// Sends what was typed, if nothing is in flight.
    pub(super) fn assistant_submit(
        &mut self,
        text: &str,
        backend: &Arc<dyn HostBackend>,
        mailbox: &mpsc::Sender<Message>,
    ) -> Vec<BridgeEnvelope<UiUpdate>> {
        // `ask`, not the input buffer: the window's field is the renderer's,
        // so parked text would be invisible and glued onto the next message.
        // Taken out for the call: the panes borrow the listing, `ask` the
        // conversation, and both are `self`'s.
        let mut assistant = std::mem::take(&mut self.assistant);
        let asked = assistant.ask(text, &self.panes_ctx());
        self.assistant = assistant;
        let run = match asked {
            Ok(Some(run)) => run,
            Err(e) => {
                return self.say_text(norte_frontend::assistant::mention_error_text(
                    e,
                    norte_i18n::active(),
                ));
            }
            // Busy, or refused with a turn that says why (an unknown skill).
            Ok(None) if self.assistant.pending() => return self.say("assistant-busy"),
            Ok(None) => return self.repaint_assistant(),
        };
        let generation = self.assistant.generation();
        let (stop, stopped) = tokio::sync::oneshot::channel();
        let (answers, answers_rx) = mpsc::unbounded_channel();
        tokio::spawn(drive_run(
            Arc::clone(backend),
            run,
            generation,
            mailbox.clone(),
            RunLines {
                stop: stopped,
                answers: answers_rx,
            },
        ));
        // A run still in flight is dropped here, which stops it.
        self.assistant_stop = Some(stop);
        self.assistant_answers = Some(answers);
        self.repaint_assistant()
    }

    /// A batch of the run: its steps, and at last its turn. The
    /// conversation outlives the panel, so a turn that lands with it closed
    /// is kept for when it reopens; one for a cancelled request is dropped.
    pub(super) fn assistant_events(
        &mut self,
        generation: u64,
        events: &[AiRunEvent],
        backend: &Arc<dyn HostBackend>,
        mailbox: &mpsc::Sender<Message>,
    ) -> Vec<BridgeEnvelope<UiUpdate>> {
        self.assistant.on_events(generation, events);
        let mut out = Vec::new();
        // A line that needs a terminal (ADR 0201): a new tab with it typed,
        // never run — what Apply on a command turn does.
        if let Some((line, cwd)) = self.assistant.take_handover() {
            out.extend(self.start_pasted(&line, Some(cwd), backend, mailbox).1);
        }
        out.extend(self.repaint_assistant());
        out
    }

    /// The run ended without a turn: why, as the panel says it.
    pub(super) fn assistant_ended(
        &mut self,
        generation: u64,
        why: &Error,
    ) -> Vec<BridgeEnvelope<UiUpdate>> {
        let why = norte_frontend::assistant::failure_text(why, self.lang);
        self.assistant.land_for(generation, Err(why));
        self.repaint_assistant()
    }

    /// What a `find` found, as a results tab next to the active listing,
    /// running the same query.
    fn open_found(
        &mut self,
        q: &norte_proto::methods::AiFindQuery,
        backend: &Arc<dyn HostBackend>,
        mailbox: &mpsc::Sender<Message>,
    ) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        use norte_frontend::results::{MAX_HITS, ResultSet, SavedSearch};
        let set = ResultSet::new(SavedSearch::from_find(q), MAX_HITS);
        let (slot, mut out) = self.open_results_slot(set, Vec::new(), backend, mailbox);
        self.launch_results(slot, backend, mailbox);
        out.extend(self.repaint_results(slot));
        (self.applied(), out)
    }

    /// The skills, asked for each time the panel is shown: a recipe written
    /// meanwhile is offered. A daemon that cannot list them offers none.
    fn fetch_skills(backend: &Arc<dyn HostBackend>, mailbox: &mpsc::Sender<Message>) {
        let (backend, mailbox) = (Arc::clone(backend), mailbox.clone());
        tokio::spawn(async move {
            if let Ok(skills) = backend.ai_skills().await {
                tell(&mailbox, Background::AssistantSkills(skills)).await;
            }
        });
    }

    /// The reader's answer to the card up, to the run's driver.
    fn assistant_answer(
        &mut self,
        answer: &str,
        note: Option<&str>,
    ) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        let answer = match answer {
            "once" => AiRunAnswer::Once,
            "always" => AiRunAnswer::Always,
            _ => AiRunAnswer::No,
        };
        // A card up for less than a moment: the key or click was aimed at
        // what was there before it (ADR 0200).
        if !self.assistant.answer_ready() {
            return (Self::stale(StaleAction::Generation), Vec::new());
        }
        // The window's note is its own input: a "no" to a command goes with
        // it at once, never through the terminal's note mode.
        let command = matches!(
            self.assistant.asking(),
            Some(norte_frontend::assistant::Asking::Command { .. })
        );
        let sent = if command && answer == AiRunAnswer::No {
            self.assistant.answer_with_note(note.unwrap_or_default())
        } else {
            self.assistant.answer(answer).map(|(a, b)| (a, b, None))
        };
        // Nothing asked, or `always` where not offered: the card a renderer
        // answered is not the one there now.
        let Some(sent) = sent else {
            return (Self::stale(StaleAction::Generation), Vec::new());
        };
        if let Some(line) = &self.assistant_answers {
            let _ = line.send(sent);
        }
        (self.applied(), self.repaint_assistant())
    }

    /// The panel's actions. Each names its slot: one that is not the panel's
    /// is a race with an earlier layout.
    pub(super) fn assistant_action(
        &mut self,
        action: &UiAction,
        backend: &Arc<dyn HostBackend>,
        mailbox: &mpsc::Sender<Message>,
    ) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        let slot_id = match action {
            UiAction::AssistantSubmit { slot_id, .. }
            | UiAction::AssistantApply { slot_id, .. }
            | UiAction::AssistantCopy { slot_id, .. }
            | UiAction::AssistantUnfold { slot_id, .. }
            | UiAction::AssistantAnswer { slot_id, .. }
            | UiAction::AssistantStopCommand { slot_id }
            | UiAction::AssistantCancel { slot_id } => *slot_id,
            _ => return (Self::stale(StaleAction::Modal), Vec::new()),
        };
        if self.slot_of_kind(KIND).is_none_or(|s| s.0 != slot_id) {
            return (Self::stale(StaleAction::Generation), Vec::new());
        }
        match action {
            UiAction::AssistantSubmit { text, .. } => (
                self.applied(),
                self.assistant_submit(text, backend, mailbox),
            ),
            UiAction::AssistantApply { turn, .. } => {
                // The turn's NUMBER, not its index: older turns dropped by
                // the cap would shift an index onto its neighbour.
                let target = usize::try_from(*turn)
                    .ok()
                    .and_then(|n| self.assistant.actionable_numbered(n));
                if let Some(Actionable::Command(line)) = target {
                    // A system command: a NEW terminal tab with the line
                    // typed, never run (ADR 0153).
                    let line = line.to_owned();
                    return self.start_pasted(&line, None, backend, mailbox);
                }
                if let Some(Actionable::Found(q)) = target {
                    let q = q.clone();
                    return self.open_found(&q, backend, mailbox);
                }
                if let Some(Actionable::Undo(range)) = target {
                    Self::import_undo(range, backend, mailbox);
                    return (self.applied(), Vec::new());
                }
                let numbered = match target {
                    Some(Actionable::Order(t)) => Some(t),
                    _ => None,
                };
                let order = numbered.and_then(|t| norte_orders::parse(t).ok());
                match (order, numbered) {
                    // The order line's executor: preview, read-only refusal
                    // and the usual confirmation, exactly as if typed.
                    (Some(order), _) => self.run_order(&order, false, backend, mailbox),
                    // An order this build cannot parse (a newer core's
                    // grammar): said, not a silent click.
                    (None, Some(_)) => (self.applied(), self.say("assistant-unparsable")),
                    (None, None) => (Self::stale(StaleAction::Generation), Vec::new()),
                }
            }
            UiAction::AssistantCopy { turn, .. } => {
                let line = usize::try_from(*turn)
                    .ok()
                    .and_then(|n| self.assistant.actionable_numbered(n));
                let Some(Actionable::Command(line)) = line else {
                    return (Self::stale(StaleAction::Generation), Vec::new());
                };
                let bytes = line.as_bytes().to_vec();
                if !self.native(crate::dto::NativeEffect::CopyBytes { bytes, count: 1 }) {
                    return Self::without_desktop();
                }
                (self.applied(), self.say("assistant-command-copied"))
            }
            UiAction::AssistantCancel { .. } => {
                // The run itself stops too: a remote model would bill for
                // an answer nobody reads.
                self.assistant_stop = None;
                self.assistant.cancel(self.lang);
                (self.applied(), self.repaint_assistant())
            }
            UiAction::AssistantAnswer { answer, note, .. } => {
                self.assistant_answer(answer, note.as_deref())
            }
            UiAction::AssistantStopCommand { .. } => {
                let Some(task) = self.assistant.running_command() else {
                    return (Self::stale(StaleAction::Generation), Vec::new());
                };
                // Fire and forget: the run's own events say it stopped.
                let backend = Arc::clone(backend);
                tokio::spawn(async move {
                    let _ = backend.ai_stop_command(task).await;
                });
                (self.applied(), Vec::new())
            }
            UiAction::AssistantUnfold { turn, .. } => {
                let toggled = usize::try_from(*turn).is_ok_and(|n| self.assistant.toggle_unfold(n));
                if !toggled {
                    return (Self::stale(StaleAction::Generation), Vec::new());
                }
                (self.applied(), self.repaint_assistant())
            }
            _ => (Self::stale(StaleAction::Modal), Vec::new()),
        }
    }

    /// `@` in the box: the panel opens (if it was not) and the text goes as
    /// the reader's first message.
    pub(super) fn ask_assistant(
        &mut self,
        text: &str,
        backend: &Arc<dyn HostBackend>,
        mailbox: &mpsc::Sender<Message>,
    ) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        let (ack, mut out) = self.show_assistant(backend, mailbox);
        out.append(&mut self.assistant_submit(text, backend, mailbox));
        (ack, out)
    }

    /// Opens the panel if it is not there, brings it to the front if it is
    /// behind another tab, and gives it the keyboard — what the terminal's
    /// `open_assistant` does.
    pub(super) fn show_assistant(
        &mut self,
        backend: &Arc<dyn HostBackend>,
        mailbox: &mpsc::Sender<Message>,
    ) -> (ActionAck, Vec<BridgeEnvelope<UiUpdate>>) {
        let (ack, mut out) = match self.slot_of_kind(KIND) {
            None => self.open_slot_of_kind(KIND, backend, mailbox),
            Some(id)
                if self
                    .tree
                    .tabs_of(id)
                    .is_some_and(|(t, a)| t.get(a) != Some(&id)) =>
            {
                self.choose_tab(id.0, backend, mailbox)
            }
            Some(_) => (self.applied(), Vec::new()),
        };
        if let Some(id) = self.slot_of_kind(KIND) {
            Self::fetch_skills(backend, mailbox);
            self.roles.set(RoleId::Active, id);
            self.reconciles_roles();
            out.push(self.parche(vec![ViewChange::Layout(self.layout())]));
            // Painted after the layout, so the renderer focuses its input.
            out.extend(self.repaint_assistant());
        }
        (ack, out)
    }
}

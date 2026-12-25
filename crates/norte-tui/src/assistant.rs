//! The assistant panel in the terminal (ADR 0186): typing, sending a turn as
//! a job of the loop, and Apply — which hands the order to the box's own
//! executor (`crate::orders::run`), so every confirmation still asks.

use std::time::Duration;

use crossterm::event::{KeyCode, KeyModifiers};
use norte_core::backend::Backend;
use norte_frontend::assistant::{Actionable, PaneRef, PanesCtx};
use norte_frontend::shell_profiles::ShellProfile;
use norte_proto::methods::{AiRunAnswer, AiRunEvent, AiRunParams};
use norte_proto::{Error, TaskState};
use tokio::sync::mpsc;
use tokio_util::sync::{CancellationToken, DropGuard};

use crate::app::{App, KeyOwner};
use crate::console::Console;
use crate::jobs::InFlight;
use crate::navigate::{cd, settle_cd};

/// The panel's kind id.
pub const KIND: &str = "assistant";

/// Whether this key belongs to the panel's input: plain keys the input uses,
/// with the panel holding the keyboard. A chord with ctrl/alt writes
/// nothing, so `alt+Y` still closes the panel from inside; Tab and the F
/// keys reach the panel commands, as in the window — except Tab while `/`
/// offers skills or `@` mentions, which completes.
#[must_use]
pub fn types_text(app: &App, mods: KeyModifiers, code: KeyCode) -> bool {
    let completes = code == KeyCode::Tab
        && (!app.assistant.skill_matches().is_empty()
            || !app.assistant.mention_matches(&panes_ctx(app)).is_empty());
    app.key_owner() == KeyOwner::Assistant
        && (mods.is_empty() || mods == KeyModifiers::SHIFT)
        && (completes || !matches!(code, KeyCode::Tab | KeyCode::BackTab | KeyCode::F(_)))
}

/// The visible listings as the assistant takes them (ADR 0204): numbered
/// from 1, left to right, the focused one active and the destination the
/// other.
#[must_use]
pub fn panes_ctx(app: &App) -> PanesCtx<'_> {
    panes_ctx_of(&app.panes, app.focus(), app.target_index())
}

/// [`panes_ctx`] from the panes alone, so it can be held while the
/// assistant, another field of the app, is changed.
fn panes_ctx_of(
    panes: &crate::panel::PaneSlots,
    focus: usize,
    other: Option<usize>,
) -> PanesCtx<'_> {
    let refs = (0..panes.len())
        .map(|i| PaneRef {
            slot: u64::from(panes.slot_of(i).0),
            n: u32::try_from(i + 1).unwrap_or(u32::MAX),
            path: panes[i].dir().clone(),
            active: i == focus,
            other: Some(i) == other,
        })
        .collect();
    PanesCtx {
        panes: refs,
        // Not the `..` row: by name it reads as a child of the folder.
        entries: panes[focus].real_entries(),
    }
}

/// Sends what is typed, if anything and if nothing is in flight.
pub fn submit(app: &mut App, backend: &Backend, work: &mut InFlight) {
    let ctx = panes_ctx_of(&app.panes, app.focus(), app.target_index());
    match app.assistant.submit(&ctx) {
        Ok(Some(params)) => send(app, backend, work, params),
        Ok(None) => {}
        Err(e) => {
            app.message = Some(norte_frontend::assistant::mention_error_text(
                e,
                norte_i18n::active(),
            ));
        }
    }
}

/// Sends `text` as the reader's message without touching the input (`@` in
/// the box); while a turn is in flight it is refused and said.
pub fn ask(app: &mut App, backend: &Backend, work: &mut InFlight, text: &str) {
    let ctx = panes_ctx_of(&app.panes, app.focus(), app.target_index());
    match app.assistant.ask(text, &ctx) {
        Ok(Some(params)) => send(app, backend, work, params),
        Ok(None) if app.assistant.pending() => {
            app.message = Some(norte_i18n::t("assistant-busy"));
        }
        Ok(None) => {}
        Err(e) => {
            app.message = Some(norte_frontend::assistant::mention_error_text(
                e,
                norte_i18n::active(),
            ));
        }
    }
}

/// What a run's driver tells the loop.
#[derive(Debug)]
pub enum RunMsg {
    /// A batch of the run's events; the last one carries its turn.
    Events(Vec<AiRunEvent>),
    /// The run ended without a turn, and why.
    Ended(Error),
}

/// The run in flight (ADR 0199): at most one. Closing the panel does not
/// stop it — the conversation outlives the panel — but dropping it does.
pub struct RunJob {
    generation: u64,
    rx: mpsc::UnboundedReceiver<RunMsg>,
    answers: mpsc::UnboundedSender<Answer>,
    _stop: DropGuard,
}

/// The reader's answer to question `.0`, with the note a "no" to a command
/// carries.
type Answer = (u32, AiRunAnswer, Option<String>);

impl RunJob {
    /// The driver's next message; `None` once it is done.
    pub async fn next(&mut self) -> Option<RunMsg> {
        self.rx.recv().await
    }

    /// Hands the reader's answer to question `ask` to the driver, which
    /// owns the run.
    pub fn answer(&self, ask: u32, answer: AiRunAnswer, note: Option<String>) {
        let _ = self.answers.send((ask, answer, note));
    }
}

/// How long a run may take without asking the reader anything, in ms: the
/// daemon's own bound for a turn, so a provider that stalls without
/// closing does not leave the panel waiting. Shortened by tests.
static RUN_MAX_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(5 * 60 * 1000);

fn run_max() -> Duration {
    Duration::from_millis(RUN_MAX_MS.load(std::sync::atomic::Ordering::Relaxed))
}

/// Shortens the run's deadline, for tests.
#[doc(hidden)]
pub fn set_run_max(d: Duration) {
    RUN_MAX_MS.store(
        u64::try_from(d.as_millis()).unwrap_or(u64::MAX),
        std::sync::atomic::Ordering::Relaxed,
    );
}

fn send(app: &App, backend: &Backend, work: &mut InFlight, params: AiRunParams) {
    let (tx, rx) = mpsc::unbounded_channel();
    let (answers, answers_rx) = mpsc::unbounded_channel();
    let stop = CancellationToken::new();
    tokio::spawn(drive(
        backend.clone(),
        params,
        Channels { tx, answers_rx },
        stop.clone(),
    ));
    // A run still in flight is dropped, which stops it.
    work.assistant = Some(RunJob {
        generation: app.assistant.generation(),
        rx,
        answers,
        _stop: stop.drop_guard(),
    });
}

/// The driver's two ends: what it tells the loop, and the reader's answers.
struct Channels {
    tx: mpsc::UnboundedSender<RunMsg>,
    answers_rx: mpsc::UnboundedReceiver<Answer>,
}

/// Starts the run and forwards its events until its turn. The start is
/// awaited whole even if `stop` fires: a run the daemon already began must
/// be cancelled, not forgotten.
async fn drive(backend: Backend, params: AiRunParams, ch: Channels, stop: CancellationToken) {
    let Channels { tx, mut answers_rx } = ch;
    let (task, mut rx) = match backend.ai_run(params).await {
        Ok(started) => started,
        Err(e) => {
            let _ = tx.send(RunMsg::Ended(e));
            return;
        }
    };
    // While a card waits or a command runs, the run's clock stops and the
    // wait's own ceiling runs instead, as in the daemon (ADR 0200, 0201).
    let run_max = run_max();
    let deadline = tokio::time::sleep(run_max);
    tokio::pin!(deadline);
    let mut clock = norte_core::ai_clock::RunClock::default();
    loop {
        tokio::select! {
            biased;
            () = stop.cancelled() => {
                task.cancel();
                return;
            }
            () = &mut deadline => {
                task.cancel();
                let _ = tx.send(RunMsg::Ended(Error::ProviderUnavailable { retryable: true }));
                return;
            }
            Some((ask, answer, note)) = answers_rx.recv() => {
                // A card the run already moved past is a normal race: its
                // refusal says nothing the reader needs.
                let _ = backend.ai_answer(task.id(), ask, answer, note).await;
                clock.on_answer(deadline.as_mut());
            }
            batch = rx.recv() => {
                let Some(batch) = batch else { break };
                let turned = batch
                    .events
                    .iter()
                    .any(|e| matches!(e, AiRunEvent::Turn { .. }));
                clock.on_events(&batch.events, run_max.saturating_mul(3), deadline.as_mut());
                if tx.send(RunMsg::Events(batch.events)).is_err() {
                    task.cancel();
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
    task.cancel();
    let why = match task.join().await {
        TaskState::Failed { error } => error,
        _ => Error::Internal { panic: false },
    };
    let _ = tx.send(RunMsg::Ended(why));
}

/// A message of the run's driver; `None` is the driver gone. A line the
/// run handed over (ADR 0201) opens in a new terminal tab from `shell`,
/// typed and not run.
pub fn harvest(app: &mut App, work: &mut InFlight, msg: Option<RunMsg>, shell: &ShellProfile) {
    app.needs_frame = true;
    let Some(generation) = work.assistant.as_ref().map(|j| j.generation) else {
        return;
    };
    let lang = norte_i18n::active();
    match msg {
        Some(RunMsg::Events(events)) => {
            app.assistant.on_events(generation, &events);
            if let Some((line, cwd)) = app.assistant.take_handover()
                && let Err(msg) = crate::termpanel::start_pasted(app, shell, &line, Some(&cwd))
            {
                app.message = Some(msg);
            }
        }
        Some(RunMsg::Ended(e)) => {
            work.assistant = None;
            let why = norte_frontend::assistant::failure_text(&e, lang);
            app.assistant.land_for(generation, Err(why));
        }
        None => {
            work.assistant = None;
            // After its turn this lands nothing; a driver that died without
            // one is said, or the panel would wait forever.
            let why = norte_i18n::t_in(lang, "err-internal");
            app.assistant.land_for(generation, Err(why));
        }
    }
}

/// The skills, fetched again each time `/` starts a message: a recipe
/// written meanwhile is offered. A daemon that cannot list them offers none.
async fn refresh_skills(app: &mut App, backend: &Backend) {
    if let Ok(skills) = backend.ai_skills().await {
        app.assistant.set_skills(skills);
    }
}

/// A key with the panel holding the keyboard. Enter sends what is typed;
/// with nothing typed and the cursor on an order, Enter APPLIES it.
pub async fn on_key(
    app: &mut App,
    backend: &Backend,
    events: &mut Console<'_>,
    work: &mut InFlight,
    shell: &ShellProfile,
    mods: KeyModifiers,
    code: KeyCode,
) {
    let plain = mods.is_empty() || mods == KeyModifiers::SHIFT;
    if mods.contains(KeyModifiers::CONTROL) && code == KeyCode::Char('c') {
        app.quit = true;
        return;
    }
    app.needs_frame = true;
    // The panel's own key, like Enter here: it never reaches a preset.
    if mods == KeyModifiers::CONTROL && code == KeyCode::Char('y') {
        copy(app).await;
        return;
    }
    if plain && app.assistant.asking().is_some() && answer_card(app, work, code) {
        return;
    }
    let empty = app.assistant.input().is_empty();
    match code {
        // With nothing typed, Space folds or unfolds the steps or the table
        // under the cursor; on any other turn it types.
        KeyCode::Char(' ')
            if plain && empty && {
                let abs = app.assistant.first() + app.assistant.cursor();
                app.assistant.toggle_unfold(abs)
            } => {}
        KeyCode::Char(c) if plain => {
            let ctx = panes_ctx_of(&app.panes, app.focus(), app.target_index());
            app.assistant.push_char_in(c, &ctx);
            if c == '/' && empty {
                refresh_skills(app, backend).await;
            }
        }
        // Tab completes a `/name` or `@mention` being typed; otherwise it
        // moves on, as from a listing, and Shift+Tab goes back to the pane.
        KeyCode::Tab if plain && !app.assistant.completing() => app.switch_focus(),
        KeyCode::BackTab => app.return_keys_to_panes(),
        KeyCode::Tab if plain => {
            if !app.assistant.complete_skill() {
                let ctx = panes_ctx_of(&app.panes, app.focus(), app.target_index());
                app.assistant.complete_mention(&ctx);
            }
        }
        KeyCode::Backspace if plain => {
            let ctx = panes_ctx_of(&app.panes, app.focus(), app.target_index());
            app.assistant.backspace_in(&ctx);
        }
        KeyCode::Up if plain => app.assistant.up(),
        KeyCode::Down if plain => app.assistant.down(),
        // Esc first stops a command the run is running (the run goes on),
        // then a turn in flight; with none, it gives the keys back.
        KeyCode::Esc if plain => {
            if let Some(task) = app.assistant.running_command() {
                // Already ended is a normal race: nothing to say.
                let _ = backend.ai_stop_command(task).await;
            } else if app.assistant.cancel(norte_i18n::active()) {
                // Dropping the job stops the run.
                work.assistant = None;
            } else {
                app.return_keys_to_panes();
            }
        }
        KeyCode::Enter if plain => {
            // Strictly empty: a line of spaces is not "apply".
            if app.assistant.input().is_empty() {
                apply(app, backend, events, work, shell).await;
            } else {
                submit(app, backend, work);
            }
        }
        _ => {}
    }
}

/// A key while the run asks (ADR 0200): `1` once (or continue), `2`
/// always, `3`/Esc no (or stop) — Esc answers, it does not cancel the run.
/// A yes is never a key typed ahead: Enter answers nothing, and a digit
/// counts only on an empty line once the card has been up a moment;
/// otherwise it is typed. `false` for a key that keeps its usual meaning.
///
/// On a command card (ADR 0201) `3` opens a note instead: the input is
/// what the model will read, Enter sends the no with it, Esc a plain no.
fn answer_card(app: &mut App, work: &InFlight, code: KeyCode) -> bool {
    let command = matches!(
        app.assistant.asking(),
        Some(norte_frontend::assistant::Asking::Command { .. })
    );
    // ↑/↓ on a command card scroll its code: all of it must be readable
    // before a yes, and the turns behind it are not what is being asked.
    if command && matches!(code, KeyCode::Up | KeyCode::Down) {
        app.assistant.scroll_card(code == KeyCode::Down);
        return true;
    }
    if command && (app.assistant.noting() || code == KeyCode::Esc) {
        let note = match code {
            KeyCode::Enter => app.assistant.input().to_owned(),
            KeyCode::Esc => String::new(),
            _ => return false,
        };
        if let Some((ask, answer, note)) = app.assistant.answer_with_note(&note)
            && let Some(job) = &work.assistant
        {
            job.answer(ask, answer, note);
        }
        return true;
    }
    let answer = match code {
        KeyCode::Esc => AiRunAnswer::No,
        // Swallowed: with a run in flight it would send nothing anyway.
        KeyCode::Enter => return true,
        KeyCode::Char(c @ '1'..='3') if app.assistant.input().is_empty() => {
            // Too soon: aimed at no card, and dropped.
            if !app.assistant.answer_ready() {
                return true;
            }
            let always = app
                .assistant
                .asking()
                .is_some_and(norte_frontend::assistant::Asking::offers_always);
            match norte_frontend::assistant::digit_answer(c, always) {
                Some(answer) => answer,
                None => return true,
            }
        }
        _ => return false,
    };
    // `2` where not offered: the card stays, nothing is sent.
    if let Some((ask, answer)) = app.assistant.answer(answer)
        && let Some(job) = &work.assistant
    {
        job.answer(ask, answer, None);
    }
    true
}

/// Puts the command under the cursor on the clipboard (or arms OSC 52 when
/// there is no helper), and says which happened.
pub async fn copy(app: &mut App) {
    let Some(Actionable::Command(line)) = app.assistant.selected_actionable() else {
        app.message = Some(norte_i18n::t("assistant-nothing-to-copy"));
        return;
    };
    let bytes = line.as_bytes().to_vec();
    let sent = bytes.clone();
    // The helper is a child process: off the loop turn (rule 2).
    let outcome =
        tokio::task::spawn_blocking(move || norte_frontend::shell::copy_to_clipboard(&sent))
            .await
            .unwrap_or(norte_frontend::shell::ClipboardOutcome::Failed);
    app.message = Some(match outcome {
        norte_frontend::shell::ClipboardOutcome::Done(_) => {
            norte_i18n::t("assistant-command-copied")
        }
        norte_frontend::shell::ClipboardOutcome::NoHelper => {
            app.pending_osc52 = Some(norte_frontend::shell::osc52(&bytes));
            norte_i18n::t("assistant-command-copied-osc52")
        }
        norte_frontend::shell::ClipboardOutcome::Failed => norte_i18n::t("assistant-copy-failed"),
    });
}

/// An import's Undo (spec 2026-12-22 §3): the journal from the import's
/// last entry down, counted, and the timeline's own confirmation — whose
/// Yes is `journal.undo_after { seq, upto_seq }`.
async fn undo_import(app: &mut App, backend: &Backend, range: norte_proto::methods::AiUndoRange) {
    use norte_frontend::orders::{IMPORT_UNDO_MAX_PAGES, UndoRefusal, import_undo_cut};
    // Page on until the range's floor: a large import is more than one
    // page, and the count must reach the range's floor.
    let mut page = norte_proto::methods::JournalListResult {
        rows: Vec::new(),
        next_before_seq: Some(range.upto_seq.saturating_add(1)),
    };
    for _ in 0..IMPORT_UNDO_MAX_PAGES {
        let Some(before) = page.next_before_seq else {
            break;
        };
        if page.rows.last().is_some_and(|r| r.seq <= range.seq) {
            break;
        }
        match backend
            .journal_list(
                Some(before),
                norte_proto::methods::JOURNAL_LIST_MAX_PAGE,
                None,
            )
            .await
        {
            Ok(p) => {
                page.rows.extend(p.rows);
                page.next_before_seq = p.next_before_seq;
            }
            Err(e) => {
                app.message = Some(crate::app::error_message(&e));
                return;
            }
        }
    }
    match import_undo_cut(&page.rows, page.next_before_seq, range) {
        Ok(cut) => {
            app.modal = Some(crate::app::Modal::ConfirmUndoAfter {
                seq: cut.seq,
                to_undo: cut.summary.to_undo,
                irreversible: cut.summary.irreversible,
                foreign: cut.summary.foreign,
                techo: cut.techo,
            });
        }
        Err(UndoRefusal::Nothing) => {
            app.message = Some(norte_i18n::t("assistant-imported-undo-nothing"));
        }
        Err(UndoRefusal::TooFar) => {
            app.message = Some(norte_i18n::t("assistant-imported-undo-too-far"));
        }
    }
}

/// Acts on the turn under the cursor. An order runs through the box's
/// executor, against the CURRENT pane: the same preview and confirmations
/// as typing it with `:`. A command opens in a new terminal tab from
/// `shell`, typed and not run.
pub async fn apply(
    app: &mut App,
    backend: &Backend,
    events: &mut Console<'_>,
    work: &mut InFlight,
    shell: &ShellProfile,
) {
    let text = match app.assistant.selected_actionable() {
        Some(Actionable::Order(text)) => text.to_owned(),
        Some(Actionable::Command(line)) => {
            let line = line.to_owned();
            if let Err(msg) = crate::termpanel::start_pasted(app, shell, &line, None) {
                app.message = Some(msg);
            }
            return;
        }
        // What a `find` found opens as a results tab: the same query, run
        // again, so it can be worked in and refreshed.
        Some(Actionable::Found(q)) => {
            let search = norte_frontend::results::SavedSearch::from_find(q);
            app.return_keys_to_panes();
            let _slot =
                crate::jobs::launch_results(app, backend, &mut work.search, search, None).await;
            return;
        }
        Some(Actionable::Undo(range)) => {
            undo_import(app, backend, range).await;
            return;
        }
        None => return,
    };
    let Ok(order) = norte_orders::parse(&text) else {
        // Vetted by the core's grammar; only a core newer than this
        // frontend's gets here, and silence would read as a dead key.
        app.message = Some(norte_i18n::t("assistant-unparsable"));
        return;
    };
    app.return_keys_to_panes();
    if let Some(norte_frontend::goto::Action::Ir(dir)) =
        crate::orders::run(app, backend, work, &order).await
    {
        let outcome = cd(app, backend, events, dir).await;
        settle_cd(
            app,
            backend,
            &mut work.fill,
            &mut work.decorate,
            &mut work.probed,
            &mut work.search,
            outcome,
        );
    }
}

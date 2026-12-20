//! The assistant panel in the terminal (ADR 0186): typing, sending a turn as
//! a job of the loop, and Apply — which hands the order to the box's own
//! executor (`crate::orders::run`), so every confirmation still asks.

use std::time::Duration;

use crossterm::event::{KeyCode, KeyModifiers};
use norte_core::backend::Backend;
use norte_frontend::assistant::Actionable;
use norte_frontend::shell_profiles::ShellProfile;
use norte_proto::methods::{AiRunEvent, AiRunParams};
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
/// offers skills, which completes the name.
#[must_use]
pub fn types_text(app: &App, mods: KeyModifiers, code: KeyCode) -> bool {
    let completes = code == KeyCode::Tab && !app.assistant.skill_matches().is_empty();
    app.key_owner() == KeyOwner::Assistant
        && (mods.is_empty() || mods == KeyModifiers::SHIFT)
        && (completes || !matches!(code, KeyCode::Tab | KeyCode::BackTab | KeyCode::F(_)))
}

/// Sends what is typed, if anything and if nothing is in flight.
pub fn submit(app: &mut App, backend: &Backend, work: &mut InFlight) {
    let here = app.focused().dir().clone();
    let other = app.target_index().map(|i| app.panes[i].dir().clone());
    let Some(params) = app.assistant.submit(&here, other.as_ref()) else {
        return;
    };
    send(app, backend, work, params);
}

/// Sends `text` as the reader's message without touching the input (`@` in
/// the box); while a turn is in flight it is refused and said.
pub fn ask(app: &mut App, backend: &Backend, work: &mut InFlight, text: &str) {
    let here = app.focused().dir().clone();
    let other = app.target_index().map(|i| app.panes[i].dir().clone());
    match app.assistant.ask(text, &here, other.as_ref()) {
        Some(params) => send(app, backend, work, params),
        None if app.assistant.pending() => {
            app.message = Some(norte_i18n::t("assistant-busy"));
        }
        None => {}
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
    _stop: DropGuard,
}

impl RunJob {
    /// The driver's next message; `None` once it is done.
    pub async fn next(&mut self) -> Option<RunMsg> {
        self.rx.recv().await
    }
}

/// How long a run may take, the daemon's own bound for a turn: a provider
/// that stalls without closing must not leave the panel waiting.
const RUN_MAX: Duration = Duration::from_mins(5);

fn send(app: &App, backend: &Backend, work: &mut InFlight, params: AiRunParams) {
    let (tx, rx) = mpsc::unbounded_channel();
    let stop = CancellationToken::new();
    tokio::spawn(drive(backend.clone(), params, tx, stop.clone()));
    // A run still in flight is dropped, which stops it.
    work.assistant = Some(RunJob {
        generation: app.assistant.generation(),
        rx,
        _stop: stop.drop_guard(),
    });
}

/// Starts the run and forwards its events until its turn. The start is
/// awaited whole even if `stop` fires: a run the daemon already began must
/// be cancelled, not forgotten.
async fn drive(
    backend: Backend,
    params: AiRunParams,
    tx: mpsc::UnboundedSender<RunMsg>,
    stop: CancellationToken,
) {
    let (task, mut rx) = match backend.ai_run(params).await {
        Ok(started) => started,
        Err(e) => {
            let _ = tx.send(RunMsg::Ended(e));
            return;
        }
    };
    let deadline = tokio::time::sleep(RUN_MAX);
    tokio::pin!(deadline);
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
            batch = rx.recv() => {
                let Some(batch) = batch else { break };
                let turned = batch
                    .events
                    .iter()
                    .any(|e| matches!(e, AiRunEvent::Turn { .. }));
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

/// A message of the run's driver; `None` is the driver gone.
pub fn harvest(app: &mut App, work: &mut InFlight, msg: Option<RunMsg>) {
    app.needs_frame = true;
    let Some(generation) = work.assistant.as_ref().map(|j| j.generation) else {
        return;
    };
    let lang = norte_i18n::active();
    match msg {
        Some(RunMsg::Events(events)) => app.assistant.on_events(generation, &events),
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
    let empty = app.assistant.input().is_empty();
    match code {
        // With nothing typed, Space folds or unfolds the steps under the
        // cursor; on any other turn it types.
        KeyCode::Char(' ')
            if plain && empty && {
                let abs = app.assistant.first() + app.assistant.cursor();
                app.assistant.toggle_unfold(abs)
            } => {}
        KeyCode::Char(c) if plain => {
            app.assistant.push_char(c);
            if c == '/' && empty {
                refresh_skills(app, backend).await;
            }
        }
        KeyCode::Tab if plain => {
            app.assistant.complete_skill();
        }
        KeyCode::Backspace if plain => app.assistant.backspace(),
        KeyCode::Up if plain => app.assistant.up(),
        KeyCode::Down if plain => app.assistant.down(),
        // Esc first stops a turn in flight; with none, it gives the keys
        // back.
        KeyCode::Esc if plain => {
            if app.assistant.cancel(norte_i18n::active()) {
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
            if let Err(msg) = crate::termpanel::start_pasted(app, shell, &line) {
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

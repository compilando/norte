//! `run` in `ai.run` (ADR 0201): the assistant runs a shell line in the
//! active pane's folder — without asking only what lists names and sizes in
//! the panes; anything else after the reader's yes — as a task of its own,
//! journaled, its output counted in what left.
#![cfg(unix)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use norte_ai::AiCaps;
use norte_core::ai::AiConfig;
use norte_core::ai_read::AnswerError;
use norte_core::ai_run::AiRunLimits;
use norte_core::journal::Actor;
use norte_core::{Engine, Journal, SqliteJournal, TaskHandle};
use norte_proto::methods::{
    AiChatMessage, AiChatRole, AiCommandKill, AiConsentHow, AiConsentKind, AiRunAnswer, AiRunAsk,
    AiRunEvent, AiRunParams,
};
use norte_proto::{TaskId, TaskKind, TaskState, VPath};
use norte_vfs::Provider;

use super::ai_run::{ANSWER, Rig, builtins, enabled, rig_on};

const REMOTE: AiCaps = AiCaps::STREAMING.union(AiCaps::JSON_OUTPUT);

fn run_call(line: &str) -> String {
    serde_json::json!({
        "kind": "tool", "text": "", "note": "", "tool": "run", "path": "", "n": 0,
        "line": line, "why": "because", "interactive": false, "timeout_s": 0,
    })
    .to_string()
}

struct Cmd {
    r: Rig,
    dir: tempfile::TempDir,
    here: VPath,
    journal: Arc<SqliteJournal>,
    /// The tasks the engine handed over, as the daemon's registry gets them.
    adopted: Arc<Mutex<Vec<TaskHandle>>>,
}

/// A remote provider (unless `local`) over a real folder, with a journal
/// and a task sink.
async fn cmd(script: &[&str], config: AiConfig, local: bool) -> Cmd {
    let dir = tempfile::tempdir().expect("tmp");
    let journal = Arc::new(SqliteJournal::new(
        Journal::open_in_memory().await.expect("journal"),
    ));
    let engine = Arc::new(Engine::with_journal(Arc::clone(&journal)));
    engine.register_provider(
        Arc::new(norte_vfs_local::LocalProvider::rooted("/")) as Arc<dyn Provider>
    );
    let adopted = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&adopted);
    engine.set_task_sink(Arc::new(move |h: TaskHandle, _actor: Actor| {
        sink.lock().expect("sink").push(h);
    }));
    let script: Vec<Option<&str>> = script.iter().map(|s| Some(*s)).collect();
    let r = rig_on(engine, &script, config, local, REMOTE);
    let here = norte_core::policy::local_root_vpath(dir.path()).expect("absolute");
    Cmd {
        r,
        dir,
        here,
        journal,
        adopted,
    }
}

fn params(here: &VPath) -> AiRunParams {
    AiRunParams {
        messages: vec![AiChatMessage {
            role: AiChatRole::User,
            text: "do it".to_owned(),
        }],
        here: here.clone(),
        other: None,
        skill: None,
        table: None,
    }
}

/// Every event of a run over `here`, each ask answered by `answer`.
async fn go(
    c: &Cmd,
    here: &VPath,
    answer: impl Fn(&AiRunAsk) -> (AiRunAnswer, Option<String>),
) -> (Vec<AiRunEvent>, TaskState) {
    let (handle, mut rx, answers) =
        c.r.engine
            .ai_run_as(
                params(here),
                builtins(),
                AiRunLimits::default(),
                Actor::User,
            )
            .expect("starts");
    let mut events = Vec::new();
    tokio::time::timeout(Duration::from_secs(20), async {
        while let Some(batch) = rx.recv().await {
            for e in batch.events {
                if let AiRunEvent::Ask { id, ask } = &e {
                    let (a, note) = answer(ask);
                    answers
                        .answer_with_note(*id, a, note)
                        .expect("the pending ask");
                }
                events.push(e);
            }
        }
    })
    .await
    .expect("the run ends");
    (events, handle.join().await)
}

fn never(ask: &AiRunAsk) -> (AiRunAnswer, Option<String>) {
    panic!("asked: {ask:?}")
}

fn once(_: &AiRunAsk) -> (AiRunAnswer, Option<String>) {
    (AiRunAnswer::Once, None)
}

/// What the model read in its `n`th request.
fn request(c: &Cmd, n: usize) -> String {
    c.r.seen.lock().expect("seen")[n].1.clone()
}

fn done(events: &[AiRunEvent]) -> Option<(Option<i32>, Option<AiCommandKill>)> {
    events.iter().find_map(|e| match e {
        AiRunEvent::CommandDone { exit, killed, .. } => Some((*exit, *killed)),
        _ => None,
    })
}

fn asks(events: &[AiRunEvent]) -> Vec<&AiRunAsk> {
    events
        .iter()
        .filter_map(|e| match e {
            AiRunEvent::Ask { ask, .. } => Some(ask),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn a_metadata_line_runs_without_asking() {
    let c = cmd(&[&run_call("ls"), ANSWER], enabled(), false).await;
    std::fs::write(c.dir.path().join("seen-by-ls.txt"), b"x").expect("write");
    let (events, end) = go(&c, &c.here, never).await;
    assert_eq!(end, TaskState::Completed);
    assert_eq!(done(&events), Some((Some(0), None)), "{events:?}");
    let result = request(&c, 1);
    assert!(result.contains("seen-by-ls.txt"), "{result}");
    assert!(result.contains("exit 0"), "{result}");
    assert!(result.contains("DATA"), "{result}");
}

#[tokio::test]
async fn an_other_line_asks_and_once_runs_it() {
    let c = cmd(&[&run_call("touch made"), ANSWER], enabled(), false).await;
    let (events, end) = go(&c, &c.here, once).await;
    assert_eq!(end, TaskState::Completed);
    let asked = asks(&events);
    assert_eq!(asked.len(), 1, "{events:?}");
    let AiRunAsk::Command {
        line,
        cwd,
        why,
        offers_always,
        programs,
        ..
    } = asked[0]
    else {
        panic!("{asked:?}");
    };
    assert_eq!(
        (line.as_str(), cwd, why.as_str()),
        ("touch made", &c.here, "because")
    );
    assert!(*offers_always);
    assert_eq!(programs, &["touch"]);
    assert!(c.dir.path().join("made").exists());
}

#[tokio::test]
async fn no_with_a_note_reaches_the_model() {
    let c = cmd(&[&run_call("touch made"), ANSWER], enabled(), false).await;
    let (events, _) = go(&c, &c.here, |_| {
        (AiRunAnswer::No, Some("use pdfunite".to_owned()))
    })
    .await;
    assert!(done(&events).is_none(), "nothing ran: {events:?}");
    assert!(!c.dir.path().join("made").exists());
    let result = request(&c, 1);
    assert!(
        result.contains("the reader declined: use pdfunite"),
        "{result}"
    );
}

#[tokio::test]
async fn always_grants_only_the_other_programs() {
    // `rm` is dangerous: "always" is not offered, and answering it anyway
    // is refused.
    let c = cmd(
        &[
            &run_call("img2pdf a.png -o b.pdf && rm a.png"),
            ANSWER,
            &run_call("img2pdf a.png -o b.pdf && touch x"),
            ANSWER,
            &run_call("img2pdf c.png -o d.pdf"),
            ANSWER,
        ],
        enabled(),
        false,
    )
    .await;
    let (handle, mut rx, answers) =
        c.r.engine
            .ai_run_as(
                params(&c.here),
                builtins(),
                AiRunLimits::default(),
                Actor::User,
            )
            .expect("starts");
    while let Some(batch) = rx.recv().await {
        for e in batch.events {
            if let AiRunEvent::Ask { id, ask } = e {
                let AiRunAsk::Command { offers_always, .. } = ask else {
                    panic!("{ask:?}");
                };
                assert!(!offers_always);
                assert_eq!(
                    answers.answer(id, AiRunAnswer::Always),
                    Err(AnswerError::AlwaysNotOffered)
                );
                answers.answer(id, AiRunAnswer::No).expect("pending");
            }
        }
    }
    handle.join().await;
    assert!(c.r.engine.ai_consents(&builtins()).is_empty(), "no grant");

    let (events, _) = go(&c, &c.here, |ask| {
        let AiRunAsk::Command {
            offers_always,
            programs,
            ..
        } = ask
        else {
            panic!("{ask:?}");
        };
        assert!(offers_always);
        assert_eq!(programs, &["img2pdf", "touch"]);
        (AiRunAnswer::Always, None)
    })
    .await;
    assert!(done(&events).is_some(), "it ran: {events:?}");
    let mut granted: Vec<String> =
        c.r.engine
            .ai_consents(&builtins())
            .into_iter()
            .filter(|g| g.kind == AiConsentKind::Command)
            .map(|g| g.program)
            .collect();
    granted.sort();
    assert_eq!(granted, ["img2pdf", "touch"]);

    // Covered now: no question.
    let (events, _) = go(&c, &c.here, never).await;
    assert!(done(&events).is_some(), "{events:?}");
}

#[tokio::test]
async fn content_never_offers_always() {
    let c = cmd(&[&run_call("cat notes.txt"), ANSWER], enabled(), false).await;
    let (events, _) = go(&c, &c.here, |ask| {
        assert!(
            matches!(
                ask,
                AiRunAsk::Command {
                    offers_always: false,
                    ..
                }
            ),
            "{ask:?}"
        );
        (AiRunAnswer::No, None)
    })
    .await;
    assert_eq!(asks(&events).len(), 1);
}

#[tokio::test]
async fn local_only_keeps_the_output_on_this_machine() {
    let config = AiConfig {
        local_only: true,
        ..enabled()
    };
    // A remote provider never gets as far as `run`: the gate stops the run.
    let remote = cmd(&[&run_call("seq 3"), ANSWER], config.clone(), false).await;
    let refused = remote.r.engine.ai_run_as(
        params(&remote.here),
        builtins(),
        AiRunLimits::default(),
        Actor::User,
    );
    assert!(refused.is_err(), "a remote run under local-only");
    // A local one runs it, and says nothing left.
    let local = cmd(&[&run_call("seq 3"), ANSWER], config, true).await;
    let (events, end) = go(&local, &local.here, once).await;
    assert_eq!(end, TaskState::Completed);
    assert_eq!(done(&events), Some((Some(0), None)), "{events:?}");
    assert!(
        events.iter().all(|e| !matches!(
            e,
            AiRunEvent::Egress { how, .. } if *how != AiConsentHow::Local
        )),
        "{events:?}"
    );
}

#[tokio::test]
async fn a_remote_pane_refuses_run() {
    let c = cmd(&[&run_call("ls"), ANSWER], enabled(), false).await;
    c.r.mem
        .mkdir(&VPath::parse("mem:///d").expect("vp"))
        .await
        .expect("mkdir");
    let (events, _) = go(&c, &VPath::parse("mem:///d").expect("vp"), never).await;
    assert!(done(&events).is_none(), "{events:?}");
    assert!(
        request(&c, 1).contains("only in a local folder"),
        "{}",
        request(&c, 1)
    );
}

#[tokio::test]
async fn an_interactive_line_is_handed_over() {
    let c = cmd(
        &[&run_call("sudo apt install img2pdf"), ANSWER],
        enabled(),
        false,
    )
    .await;
    let (events, _) = go(&c, &c.here, never).await;
    let handed = events.iter().find_map(|e| match e {
        AiRunEvent::Handover { line, cwd, .. } => Some((line.clone(), cwd.clone())),
        _ => None,
    });
    assert_eq!(
        handed,
        Some(("sudo apt install img2pdf".to_owned(), c.here.clone()))
    );
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, AiRunEvent::CommandStarted { .. })),
        "{events:?}"
    );
    assert!(c.adopted.lock().expect("sink").is_empty(), "no task");
    assert!(request(&c, 1).contains("terminal tab"));
}

/// A model that marks every line interactive would open a tab per call:
/// a run hands over at most three, and the fourth is refused to the model.
#[tokio::test]
async fn a_run_hands_over_at_most_three_lines() {
    let calls: Vec<String> = (0..4)
        .map(|i| run_call(&format!("sudo apt install p{i}")))
        .collect();
    let mut script: Vec<&str> = calls.iter().map(String::as_str).collect();
    script.push(ANSWER);
    let c = cmd(&script, enabled(), false).await;
    let (events, _) = go(&c, &c.here, never).await;
    let handed = events
        .iter()
        .filter(|e| matches!(e, AiRunEvent::Handover { .. }))
        .count();
    assert_eq!(handed, 3, "{events:?}");
    assert!(
        request(&c, 4).contains("terminal tabs"),
        "{}",
        request(&c, 4)
    );
}

/// The command would leave `late` behind two seconds in; cancelled at its
/// first output, it never does. (A pid would not do: under `bwrap` the
/// shell's `$$` is the namespace's.)
#[tokio::test]
async fn cancelling_the_run_kills_the_command() {
    let c = cmd(
        &[&run_call("echo go; sleep 2; touch late")],
        enabled(),
        false,
    )
    .await;
    let (handle, mut rx, answers) =
        c.r.engine
            .ai_run_as(
                params(&c.here),
                builtins(),
                AiRunLimits::default(),
                Actor::User,
            )
            .expect("starts");
    let mut output = false;
    while let Some(batch) = rx.recv().await {
        for e in batch.events {
            match e {
                AiRunEvent::Ask { id, .. } => answers.answer(id, AiRunAnswer::Once).expect("ask"),
                AiRunEvent::Output { .. } if !output => {
                    output = true;
                    handle.cancel();
                }
                _ => {}
            }
        }
    }
    assert!(output, "the command printed before the cancel");
    assert_eq!(handle.join().await, TaskState::Cancelled);
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(
        !c.dir.path().join("late").exists(),
        "the command outlived the run"
    );
}

#[tokio::test]
async fn stopping_the_command_lets_the_run_go_on() {
    let c = cmd(&[&run_call("sleep 30"), ANSWER], enabled(), false).await;
    let adopted = Arc::clone(&c.adopted);
    let (handle, mut rx, _answers) =
        c.r.engine
            .ai_run_as(
                params(&c.here),
                builtins(),
                AiRunLimits::default(),
                Actor::User,
            )
            .expect("starts");
    let mut events = Vec::new();
    tokio::time::timeout(Duration::from_secs(10), async {
        while let Some(batch) = rx.recv().await {
            for e in batch.events {
                if let AiRunEvent::CommandStarted { task, .. } = &e {
                    stop(&adopted, *task);
                }
                events.push(e);
            }
        }
    })
    .await
    .expect("the run goes on");
    assert_eq!(handle.join().await, TaskState::Completed);
    assert_eq!(
        done(&events),
        Some((None, Some(AiCommandKill::Cancel))),
        "{events:?}"
    );
    assert!(
        request(&c, 1).contains("killed: cancel"),
        "{}",
        request(&c, 1)
    );
    assert!(
        events.iter().any(|e| matches!(e, AiRunEvent::Turn { .. })),
        "a final turn"
    );
}

/// Without a daemon nobody lists the command: the engine stops it by id
/// itself, for an embedded panel's Esc.
#[tokio::test]
async fn the_engine_stops_a_command_by_its_id() {
    let c = cmd(&[&run_call("sleep 30"), ANSWER], enabled(), false).await;
    let engine = Arc::clone(&c.r.engine);
    let (handle, mut rx, _answers) = engine
        .ai_run_as(
            params(&c.here),
            builtins(),
            AiRunLimits::default(),
            Actor::User,
        )
        .expect("starts");
    let mut events = Vec::new();
    let mut started = None;
    tokio::time::timeout(Duration::from_secs(10), async {
        while let Some(batch) = rx.recv().await {
            for e in batch.events {
                if let AiRunEvent::CommandStarted { task, .. } = &e {
                    assert!(c.r.engine.stop_ai_command(*task), "known while it runs");
                    started = Some(*task);
                }
                events.push(e);
            }
        }
    })
    .await
    .expect("the run goes on");
    assert_eq!(handle.join().await, TaskState::Completed);
    assert_eq!(done(&events), Some((None, Some(AiCommandKill::Cancel))));
    let task = started.expect("a command ran");
    assert!(!c.r.engine.stop_ai_command(task), "forgotten once it ends");
}

/// The run's clock pauses on `CommandStarted` for the command's ceiling: a
/// command still waiting in the queue must not say it started, or the wait
/// eats the time its own timeout counts on.
#[tokio::test]
async fn a_queued_command_says_it_started_only_when_it_runs() {
    let c = cmd(&[&run_call("ls"), ANSWER], enabled(), false).await;
    let release = tokio_util::sync::CancellationToken::new();
    let holders = c.r.engine.hold_ai_command_queue_for_test(&release).await;
    let (handle, mut rx, _answers) =
        c.r.engine
            .ai_run_as(
                params(&c.here),
                builtins(),
                AiRunLimits::default(),
                Actor::User,
            )
            .expect("starts");
    let mut events = Vec::new();
    // While the queue is full the command cannot run: no CommandStarted.
    let _ = tokio::time::timeout(Duration::from_millis(500), async {
        while let Some(batch) = rx.recv().await {
            events.extend(batch.events);
        }
    })
    .await;
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, AiRunEvent::CommandStarted { .. })),
        "{events:?}"
    );
    release.cancel();
    while let Some(batch) = rx.recv().await {
        events.extend(batch.events);
    }
    assert_eq!(handle.join().await, TaskState::Completed);
    assert_eq!(done(&events), Some((Some(0), None)), "{events:?}");
    drop(holders);
}

/// `task.cancel` on the command's id, as the daemon does it.
fn stop(adopted: &Mutex<Vec<TaskHandle>>, task: TaskId) {
    adopted
        .lock()
        .expect("sink")
        .iter()
        .find(|h| h.id() == task)
        .expect("the command was handed to the sink")
        .cancel();
}

#[tokio::test]
async fn the_command_is_journaled_irreversible() {
    let c = cmd(&[&run_call("ls"), ANSWER], enabled(), false).await;
    let (_, end) = go(&c, &c.here, never).await;
    assert_eq!(end, TaskState::Completed);
    let rows = c
        .journal
        .journal()
        .page(None, 10, None)
        .await
        .expect("page");
    let row = rows
        .iter()
        .find(|r| r.entry.op == "command")
        .expect("journaled");
    assert_eq!(row.entry.path, c.here.to_wire().as_bytes());
    assert_eq!(row.entry.reversal, "irreversible");
    let what: serde_json::Value =
        serde_json::from_slice(row.entry.reversal_ref.as_deref().expect("what ran")).expect("json");
    assert_eq!(what["line"], "ls");
    assert!(what["sandboxed"].is_boolean());
}

/// Journaled before it starts: a run cancelled mid-command still leaves
/// the entry (security review).
#[tokio::test]
async fn a_cancelled_command_is_journaled_all_the_same() {
    let c = cmd(&[&run_call("echo go; sleep 30")], enabled(), false).await;
    let (handle, mut rx, _answers) =
        c.r.engine
            .ai_run_as(
                params(&c.here),
                builtins(),
                AiRunLimits::default(),
                Actor::User,
            )
            .expect("starts");
    while let Some(batch) = rx.recv().await {
        if batch
            .events
            .iter()
            .any(|e| matches!(e, AiRunEvent::CommandStarted { .. }))
        {
            handle.cancel();
        }
    }
    assert_eq!(handle.join().await, TaskState::Cancelled);
    let rows = c
        .journal
        .journal()
        .page(None, 10, None)
        .await
        .expect("page");
    assert!(rows.iter().any(|r| r.entry.op == "command"), "journaled");
}

#[tokio::test]
async fn egress_counts_the_output_but_not_metadata() {
    let c = cmd(
        &[&run_call("ls"), &run_call("seq 3"), ANSWER],
        enabled(),
        false,
    )
    .await;
    let (events, _) = go(&c, &c.here, once).await;
    let egress: Vec<(u64, u64)> = events
        .iter()
        .filter_map(|e| match e {
            AiRunEvent::Egress { files, bytes, .. } => Some((*files, *bytes)),
            _ => None,
        })
        .collect();
    // `ls` sent nothing that counts; `seq 3` sent "1\n2\n3\n".
    assert_eq!(egress, [(0, 6)], "{events:?}");
}

#[tokio::test]
async fn the_command_task_is_listed() {
    let c = cmd(&[&run_call("ls"), ANSWER], enabled(), false).await;
    let (events, _) = go(&c, &c.here, never).await;
    let started = events
        .iter()
        .find_map(|e| match e {
            AiRunEvent::CommandStarted { task, .. } => Some(*task),
            _ => None,
        })
        .expect("started");
    let adopted = c.adopted.lock().expect("sink");
    let h = adopted
        .iter()
        .find(|h| h.id() == started)
        .expect("handed over");
    assert_eq!(h.progress().borrow().kind, TaskKind::AiCommand);
}

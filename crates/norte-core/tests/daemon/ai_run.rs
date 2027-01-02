//! `ai.run` and `ai.skills` over the socket (ADR 0199): events to the owner
//! only, the terminal after the turn, human-only, a skill resolved before
//! any task, and a run that dies with its owner.

use super::index_ai::{spawn_daemon_ai, spawn_daemon_ai_slow};
use super::*;

const ANSWER: &str = r#"{"kind":"answer","text":"nothing here","note":""}"#;

fn run(skill: Option<&str>) -> methods::AiRunParams {
    methods::AiRunParams {
        skill: skill.map(str::to_owned),
        ..methods::AiRunParams::new(
            vec![methods::AiChatMessage {
                role: methods::AiChatRole::User,
                text: "what is here?".to_owned(),
            }],
            vp("mem:///"),
            None,
        )
    }
}

/// The owner's `ai.events` and the run's terminal, in arrival order.
async fn drain_run(c: &mut Client, task_id: u64) -> (Vec<methods::AiRunEvent>, TaskProgress) {
    let mut events = Vec::new();
    let mut terminal = None;
    loop {
        let to = if terminal.is_some() {
            Duration::from_millis(400)
        } else {
            Duration::from_secs(5)
        };
        let n = match tokio::time::timeout(to, c.notification()).await {
            Ok(Some(n)) => n,
            Ok(None) => break,
            Err(_) => {
                assert!(terminal.is_some(), "timeout waiting for the run");
                break;
            }
        };
        if n.method == methods::AI_EVENTS {
            let batch: methods::AiRunEvents =
                serde_json::from_value(n.params.expect("params")).expect("AiRunEvents");
            if batch.task_id.get() == task_id {
                events.extend(batch.events);
            }
        } else if n.method == methods::TASK_PROGRESS {
            let p: TaskProgress =
                serde_json::from_value(n.params.expect("params")).expect("TaskProgress");
            if p.task_id.get() == task_id && p.state.is_terminal() {
                terminal = Some(p);
            }
        }
    }
    (events, terminal.expect("the run's terminal"))
}

fn rpc_code(err: ClientError) -> (i64, String) {
    match err {
        ClientError::Rpc(rpc) => (rpc.code, rpc.message),
        other => panic!("expected Rpc, got {other:?}"),
    }
}

#[tokio::test]
async fn ai_run_streams_events_to_its_owner_only() {
    let daemon = spawn_daemon_ai(ANSWER).await;
    let mut owner = connected_client(&daemon).await;
    let mut other = connected_client(&daemon).await;
    let task: FsTaskResult = owner
        .call(methods::AI_RUN, &run(None))
        .await
        .expect("ai.run");
    let task_id = task.task_id.get();
    let mut other_saw_events = false;
    loop {
        let notif = tokio::time::timeout(Duration::from_secs(5), other.notification())
            .await
            .expect("the other's notification")
            .expect("the other alive");
        if notif.method == methods::AI_EVENTS {
            other_saw_events = true;
        } else if notif.method == methods::TASK_PROGRESS {
            let progress: TaskProgress =
                serde_json::from_value(notif.params.expect("params")).expect("progress");
            if progress.task_id.get() == task_id && progress.state.is_terminal() {
                break;
            }
        }
    }
    assert!(!other_saw_events, "another connection never sees the run");
    let (events, _) = drain_run(&mut owner, task_id).await;
    assert!(
        events.iter().any(|e| matches!(
            e,
            methods::AiRunEvent::Turn { turn: methods::AiChatTurn::Answer { text } } if text == "nothing here"
        )),
        "{events:?}"
    );
}

#[tokio::test]
async fn ai_run_ends_with_a_terminal_snapshot_after_the_turn() {
    let d = spawn_daemon_ai(ANSWER).await;
    let mut a = connected_client(&d).await;
    let task: FsTaskResult = a.call(methods::AI_RUN, &run(None)).await.expect("ai.run");
    let (events, terminal) = drain_run(&mut a, task.task_id.get()).await;
    assert_eq!(terminal.state, TaskState::Completed);
    assert_eq!(terminal.kind, norte_proto::TaskKind::AiRun);
    assert!(matches!(
        events.last(),
        Some(methods::AiRunEvent::Turn { .. })
    ));
}

/// Refused before its params are read, like `ai.chat`.
#[tokio::test]
async fn an_agent_may_not_start_a_run() {
    let d = spawn_daemon_policy().await;
    let agent = connected_agent(&d, "s1").await;
    for params in [
        serde_json::json!({ "esto": "no" }),
        serde_json::to_value(run(None)).expect("json"),
    ] {
        let err = agent
            .call::<_, FsTaskResult>(methods::AI_RUN, &params)
            .await
            .expect_err("denied");
        match err {
            ClientError::Rpc(rpc) => assert!(
                matches!(rpc.data, Some(Error::PolicyDenied { ref rule }) if rule == "not-approved"),
                "{:?}",
                rpc.data
            ),
            other => panic!("expected Rpc, got {other:?}"),
        }
    }
    let err = agent
        .call::<_, methods::AiSkillsResult>(methods::AI_SKILLS, &methods::AiSkillsParams {})
        .await
        .expect_err("skills denied too");
    assert!(matches!(err, ClientError::Rpc(_)));
}

/// The owner gone while the model thinks: the run is cancelled, not left
/// holding a scheduler slot until its deadline.
#[tokio::test]
async fn an_owner_that_goes_away_cancels_the_run() {
    let daemon = spawn_daemon_ai_slow(ANSWER, Duration::from_mins(1)).await;
    let owner = connected_client(&daemon).await;
    let mut watcher = connected_client(&daemon).await;
    let task: FsTaskResult = owner
        .call(methods::AI_RUN, &run(None))
        .await
        .expect("ai.run");
    let task_id = task.task_id.get();
    drop(owner);
    let state = loop {
        let notif = tokio::time::timeout(Duration::from_secs(5), watcher.notification())
            .await
            .expect("the run ends within seconds of its owner leaving")
            .expect("the watcher alive");
        if notif.method == methods::TASK_PROGRESS {
            let progress: TaskProgress =
                serde_json::from_value(notif.params.expect("params")).expect("progress");
            if progress.task_id.get() == task_id && progress.state.is_terminal() {
                break progress.state;
            }
        }
    };
    assert_eq!(state, TaskState::Cancelled);
}

#[tokio::test]
async fn ai_skills_lists_builtins_and_a_broken_user_file() {
    let d = spawn_daemon_ai(ANSWER).await;
    let skills = d.config_dir().join("skills");
    std::fs::create_dir_all(&skills).expect("mkdir");
    std::fs::write(skills.join("bad.md"), "no front matter").expect("write");
    let c = connected_client(&d).await;
    let r: methods::AiSkillsResult = c
        .call(methods::AI_SKILLS, &methods::AiSkillsParams {})
        .await
        .expect("ai.skills");
    let names: Vec<&str> = r.skills.iter().map(|s| s.name.as_str()).collect();
    for builtin in ["count", "find", "largest"] {
        assert!(names.contains(&builtin), "{names:?}");
    }
    let bad = r.skills.iter().find(|s| s.name == "bad").expect("listed");
    assert!(bad.broken.is_some());
    assert_eq!(bad.source, methods::AiSkillSource::User);
}

/// A skill that does not resolve never becomes a task: the reader learns
/// why at once, and `task.list` stays as it was.
#[tokio::test]
async fn an_unknown_or_broken_skill_is_refused_before_the_task() {
    let d = spawn_daemon_ai(ANSWER).await;
    let skills = d.config_dir().join("skills");
    std::fs::create_dir_all(&skills).expect("mkdir");
    std::fs::write(skills.join("bad.md"), "no front matter").expect("write");
    let c = connected_client(&d).await;
    let too_long = "x".repeat(methods::AI_SKILL_NAME_MAX + 1);
    for (skill, says) in [("nope", "nope"), ("bad", "bad"), (too_long.as_str(), "")] {
        let err = c
            .call::<_, FsTaskResult>(methods::AI_RUN, &run(Some(skill)))
            .await
            .expect_err("refused");
        let (code, message) = rpc_code(err);
        assert_eq!(code, codes::INVALID_PARAMS, "{message}");
        assert!(message.contains(says), "{message}");
    }
    let list: methods::TaskListResult = c
        .call(methods::TASK_LIST, &methods::TaskListParams {})
        .await
        .expect("task.list");
    assert!(list.tasks.is_empty(), "{:?}", list.tasks);
}

/// A table the client carries back (ADR 0202) is client input: a ragged
/// one is refused before any task, a well-formed one starts the run.
#[tokio::test]
async fn a_carried_table_out_of_shape_is_refused_before_the_task() {
    let d = spawn_daemon_ai(ANSWER).await;
    let mut c = connected_client(&d).await;
    let table = methods::AiTable {
        tool: "extract".to_owned(),
        columns: vec!["file".to_owned(), "issuer".to_owned()],
        rows: vec![methods::AiTableRow {
            path: None,
            cells: vec!["a.pdf".to_owned()],
            failed: None,
        }],
        at_least: false,
        truncated: false,
    };
    let ragged = methods::AiRunParams {
        table: Some(table.clone()),
        ..run(None)
    };
    let err = c
        .call::<_, FsTaskResult>(methods::AI_RUN, &ragged)
        .await
        .expect_err("refused");
    assert_eq!(rpc_code(err).0, codes::INVALID_PARAMS);
    let list: methods::TaskListResult = c
        .call(methods::TASK_LIST, &methods::TaskListParams {})
        .await
        .expect("task.list");
    assert!(list.tasks.is_empty(), "{:?}", list.tasks);
    let mut fine = table;
    fine.rows[0].cells.push("ACME".to_owned());
    let started: FsTaskResult = c
        .call(
            methods::AI_RUN,
            &methods::AiRunParams {
                table: Some(fine),
                ..run(None)
            },
        )
        .await
        .expect("starts");
    let _ = drain_run(&mut c, started.task_id.get()).await;
}

/// Panes and mentions (1.2.0, ADR 0204) are capped like the messages: one
/// over is refused before any task, exactly the cap starts the run. Pane
/// numbers start at 1 and name one pane each.
#[tokio::test]
async fn too_many_panes_or_mentions_are_refused_before_the_task() {
    let d = spawn_daemon_ai(ANSWER).await;
    let mut c = connected_client(&d).await;
    let pane = |n: usize| methods::AiPane {
        n: u32::try_from(n).expect("small"),
        path: vp("mem:///"),
        active: n == 1,
    };
    let panes = |count: usize| (1..=count).map(pane).collect::<Vec<_>>();
    let mentions = |count: usize| vec![methods::AiMention::Pane { n: 1 }; count];
    // A pane numbered 0, or two with one number: `@n` would name nothing
    // or either.
    let zero = vec![pane(0)];
    let twice = vec![pane(1), pane(2), pane(1)];
    for over in [
        methods::AiRunParams {
            panes: panes(methods::AI_MAX_PANES + 1),
            ..run(None)
        },
        methods::AiRunParams {
            mentions: mentions(methods::AI_MAX_MENTIONS + 1),
            ..run(None)
        },
        methods::AiRunParams {
            panes: zero,
            ..run(None)
        },
        methods::AiRunParams {
            panes: twice,
            ..run(None)
        },
    ] {
        let err = c
            .call::<_, FsTaskResult>(methods::AI_RUN, &over)
            .await
            .expect_err("refused");
        assert_eq!(rpc_code(err).0, codes::INVALID_PARAMS);
    }
    let list: methods::TaskListResult = c
        .call(methods::TASK_LIST, &methods::TaskListParams {})
        .await
        .expect("task.list");
    assert!(list.tasks.is_empty(), "{:?}", list.tasks);
    let started: FsTaskResult = c
        .call(
            methods::AI_RUN,
            &methods::AiRunParams {
                panes: panes(methods::AI_MAX_PANES),
                mentions: mentions(methods::AI_MAX_MENTIONS),
                ..run(None)
            },
        )
        .await
        .expect("starts");
    let _ = drain_run(&mut c, started.task_id.get()).await;
}

/// Help pages (1.5.0, ADR 0211) are client input: only under the help
/// skill, capped in number and bytes, each a built-in topic. Refused before
/// any task; exactly at the caps, the run starts.
#[tokio::test]
async fn help_pages_are_checked_before_the_task() {
    let d = spawn_daemon_ai(ANSWER).await;
    let mut c = connected_client(&d).await;
    let page = |topic: &str, bytes: usize| methods::AiHelpPage {
        topic: topic.to_owned(),
        title: "t".to_owned(),
        text: "x".repeat(bytes),
    };
    // Titles and texts count together: three one-byte titles.
    let third = methods::AI_MAX_HELP_BYTES / 3;
    let rest = methods::AI_MAX_HELP_BYTES - 2 * third - 3;
    let help = |pages: Vec<methods::AiHelpPage>| methods::AiRunParams {
        help: pages,
        ..run(Some(methods::AI_HELP_SKILL))
    };
    for over in [
        // Pages with no skill, and with another one.
        methods::AiRunParams {
            help: vec![page("copying", 10)],
            ..run(None)
        },
        methods::AiRunParams {
            help: vec![page("copying", 10)],
            ..run(Some("count"))
        },
        help(vec![page("copying", 1); methods::AI_MAX_HELP_PAGES + 1]),
        help(vec![
            page("copying", third),
            page("shell", third),
            page("index", rest + 1),
        ]),
        help(vec![page("nope", 10)]),
        // The title rides in every request too: it counts.
        help(vec![methods::AiHelpPage {
            title: "t".repeat(methods::AI_MAX_HELP_BYTES),
            ..page("copying", 1)
        }]),
    ] {
        let err = c
            .call::<_, FsTaskResult>(methods::AI_RUN, &over)
            .await
            .expect_err("refused");
        assert_eq!(rpc_code(err).0, codes::INVALID_PARAMS);
    }
    let list: methods::TaskListResult = c
        .call(methods::TASK_LIST, &methods::TaskListParams {})
        .await
        .expect("task.list");
    assert!(list.tasks.is_empty(), "{:?}", list.tasks);
    let started: FsTaskResult = c
        .call(
            methods::AI_RUN,
            &help(vec![
                page("copying", third),
                page("shell", third),
                page("index", rest),
            ]),
        )
        .await
        .expect("starts");
    let _ = drain_run(&mut c, started.task_id.get()).await;
}

// ---------- ai.answer, ai.consents, ai.consent_revoke (ADR 0200) ----------

/// A remote provider that answers from a script, one reply per request.
struct Scripted(std::sync::Mutex<Vec<String>>);

#[async_trait]
impl norte_ai::AiProvider for Scripted {
    #[expect(clippy::unnecessary_literal_bound, reason = "the trait's signature")]
    fn id(&self) -> &str {
        "remote"
    }
    fn capabilities(&self) -> norte_ai::AiCaps {
        norte_ai::AiCaps::STREAMING
    }
    fn is_local(&self) -> bool {
        false
    }
    async fn chat(
        &self,
        _req: norte_ai::ChatRequest,
    ) -> Result<norte_ai::ChatStream, norte_ai::AiError> {
        use futures::StreamExt as _;
        let mut script = self.0.lock().expect("script");
        let reply = if script.is_empty() {
            ANSWER.to_owned()
        } else {
            script.remove(0)
        };
        if reply == STALL {
            return Ok(futures::stream::pending().boxed());
        }
        Ok(futures::stream::iter(vec![Ok(reply)]).boxed())
    }
    async fn list_models(&self) -> Result<Vec<norte_ai::ModelInfo>, norte_ai::AiError> {
        Ok(Vec::new())
    }
}

const READ: &str = r#"{"kind":"tool","text":"","note":"","tool":"read","path":".","n":0,"name":"*.txt","min_bytes":0,"max_bytes":0,"days":0,"recursive":true,"type":"file"}"#;

/// A reply that never comes: the provider stalls.
const STALL: &str = "<stall>";

/// A daemon whose provider is remote and reads first, with `a.txt` under
/// `mem:///`; `run_max` shortens the run's deadline.
async fn spawn_reader(run_max: Option<Duration>) -> TestDaemon {
    spawn_reader_with(run_max, &[READ, ANSWER, READ, ANSWER]).await
}

async fn spawn_reader_with(run_max: Option<Duration>, script: &[&str]) -> TestDaemon {
    let dir = tempfile::tempdir().expect("tempdir");
    let socket = dir.path().join("d.sock");
    let engine = Arc::new(Engine::new());
    let mem = Arc::new(MemProvider::new());
    engine.register_provider(Arc::clone(&mem) as Arc<dyn Provider>);
    // For `run`, which works only in a local folder.
    engine.register_provider(
        Arc::new(norte_vfs_local::LocalProvider::rooted("/")) as Arc<dyn Provider>
    );
    engine.set_ai_provider(Arc::new(Scripted(std::sync::Mutex::new(
        script.iter().map(|s| (*s).to_owned()).collect(),
    ))));
    engine.set_ai_config(norte_core::ai::AiConfig {
        enabled: true,
        ..Default::default()
    });
    if let Some(d) = run_max {
        engine.set_ai_run_max(d);
    }
    write_file(&mem, "mem:///a.txt", b"alpha").await;
    let daemon = Daemon::bind(
        engine,
        DaemonConfig {
            socket_path: Some(socket.clone()),
            idle_timeout: None,
            listing_ttl: Duration::from_mins(2),
            plugins_dir: Some(dir.path().to_path_buf()),
            state_dir: None,
        },
    )
    .await
    .expect("bind");
    let run = tokio::spawn(daemon.run());
    TestDaemon {
        socket,
        run,
        dir,
        mem,
    }
}

/// Starts a `read` run and waits for its first question.
async fn until_ask(c: &mut Client) -> (u64, u32) {
    let task: FsTaskResult = c
        .call(methods::AI_RUN, &run(Some("read")))
        .await
        .expect("ai.run");
    let task_id = task.task_id.get();
    loop {
        let n = tokio::time::timeout(Duration::from_secs(5), c.notification())
            .await
            .expect("an ask within seconds")
            .expect("alive");
        if n.method != methods::AI_EVENTS {
            continue;
        }
        let batch: methods::AiRunEvents =
            serde_json::from_value(n.params.expect("params")).expect("events");
        for e in batch.events {
            if let methods::AiRunEvent::Ask { id, .. } = e {
                return (task_id, id);
            }
        }
    }
}

fn answer(task_id: u64, ask: u32, answer: methods::AiRunAnswer) -> methods::AiAnswerParams {
    methods::AiAnswerParams {
        task_id: norte_proto::TaskId::new(task_id),
        ask,
        answer,
        note: None,
    }
}

#[tokio::test]
async fn answer_reaches_the_run() {
    let d = spawn_reader(None).await;
    let mut c = connected_client(&d).await;
    let (task_id, ask) = until_ask(&mut c).await;
    let _: methods::AiAnswerResult = c
        .call(
            methods::AI_ANSWER,
            &answer(task_id, ask, methods::AiRunAnswer::Once),
        )
        .await
        .expect("ai.answer");
    let (events, terminal) = drain_run(&mut c, task_id).await;
    assert_eq!(terminal.state, TaskState::Completed);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, methods::AiRunEvent::Egress { files: 1, .. })),
        "{events:?}"
    );
}

/// The run does not exist for anyone but its owner.
#[tokio::test]
async fn another_connection_cannot_answer() {
    let d = spawn_reader(None).await;
    let mut c = connected_client(&d).await;
    let other = connected_client(&d).await;
    let (task_id, ask) = until_ask(&mut c).await;
    let err = other
        .call::<_, methods::AiAnswerResult>(
            methods::AI_ANSWER,
            &answer(task_id, ask, methods::AiRunAnswer::Once),
        )
        .await
        .expect_err("not the owner");
    match err {
        ClientError::Rpc(rpc) => {
            assert!(matches!(rpc.data, Some(Error::NotFound)), "{:?}", rpc.data);
        }
        other => panic!("expected Rpc, got {other:?}"),
    }
}

#[tokio::test]
async fn an_answer_without_an_ask_is_invalid() {
    let d = spawn_reader(None).await;
    let mut c = connected_client(&d).await;
    let (task_id, ask) = until_ask(&mut c).await;
    let err = c
        .call::<_, methods::AiAnswerResult>(
            methods::AI_ANSWER,
            &answer(task_id, ask + 1, methods::AiRunAnswer::Once),
        )
        .await
        .expect_err("not the pending ask");
    assert_eq!(rpc_code(err).0, codes::INVALID_PARAMS);
    let _: methods::AiAnswerResult = c
        .call(
            methods::AI_ANSWER,
            &answer(task_id, ask, methods::AiRunAnswer::No),
        )
        .await
        .expect("the pending one");
}

/// The reader's note to the model is bounded on the wire: a longer one is
/// the caller's mistake, and the question stays pending for a good answer.
#[tokio::test]
async fn a_note_longer_than_500_is_invalid_params() {
    let d = spawn_reader(None).await;
    let mut c = connected_client(&d).await;
    let (task_id, ask) = until_ask(&mut c).await;
    let long = methods::AiAnswerParams {
        note: Some("x".repeat(methods::AI_ANSWER_NOTE_MAX + 1)),
        ..answer(task_id, ask, methods::AiRunAnswer::No)
    };
    let err = c
        .call::<_, methods::AiAnswerResult>(methods::AI_ANSWER, &long)
        .await
        .expect_err("too long");
    assert_eq!(rpc_code(err).0, codes::INVALID_PARAMS);
    // Characters, not bytes: 500 of them in a two-byte script is fine.
    let at_most = methods::AiAnswerParams {
        note: Some("ñ".repeat(methods::AI_ANSWER_NOTE_MAX)),
        ..answer(task_id, ask, methods::AiRunAnswer::No)
    };
    let _: methods::AiAnswerResult = c
        .call(methods::AI_ANSWER, &at_most)
        .await
        .expect("the pending one");
}

/// Review Focus 1: the reader thinking over the card is not the provider
/// stalling. The wait below is longer than the run's deadline on purpose,
/// and shorter than a question's own ceiling (three deadlines).
#[tokio::test]
async fn an_ask_does_not_spend_the_deadline() {
    let d = spawn_reader(Some(Duration::from_millis(400))).await;
    let mut c = connected_client(&d).await;
    let (task_id, ask) = until_ask(&mut c).await;
    tokio::time::sleep(Duration::from_millis(800)).await;
    let _: methods::AiAnswerResult = c
        .call(
            methods::AI_ANSWER,
            &answer(task_id, ask, methods::AiRunAnswer::Once),
        )
        .await
        .expect("still waiting");
    let (_, terminal) = drain_run(&mut c, task_id).await;
    assert_eq!(terminal.state, TaskState::Completed);
}

/// The clock starts again when the answer is TAKEN, not at the run's next
/// event: a provider that stalls after the answer still runs out.
#[tokio::test]
async fn a_stall_after_the_answer_still_runs_out() {
    let d = spawn_reader_with(Some(Duration::from_millis(300)), &[READ, STALL]).await;
    let mut c = connected_client(&d).await;
    let (task_id, ask) = until_ask(&mut c).await;
    let _: methods::AiAnswerResult = c
        .call(
            methods::AI_ANSWER,
            &answer(task_id, ask, methods::AiRunAnswer::Once),
        )
        .await
        .expect("ai.answer");
    let (_, terminal) = drain_run(&mut c, task_id).await;
    assert_ne!(terminal.state, TaskState::Completed);
}

/// A card nobody answers (a frozen window, a client that cannot show it)
/// does not hold the run forever: a question has its own ceiling.
#[tokio::test]
async fn an_unanswered_question_ends_the_run() {
    let d = spawn_reader(Some(Duration::from_millis(100))).await;
    let mut c = connected_client(&d).await;
    let (task_id, _) = until_ask(&mut c).await;
    let (_, terminal) = drain_run(&mut c, task_id).await;
    assert_ne!(terminal.state, TaskState::Completed);
}

#[tokio::test]
async fn consents_list_and_revoke() {
    let d = spawn_reader(None).await;
    let mut c = connected_client(&d).await;
    let (task_id, ask) = until_ask(&mut c).await;
    let _: methods::AiAnswerResult = c
        .call(
            methods::AI_ANSWER,
            &answer(task_id, ask, methods::AiRunAnswer::Always),
        )
        .await
        .expect("ai.answer");
    drain_run(&mut c, task_id).await;
    let list: methods::AiConsentsResult = c
        .call(methods::AI_CONSENTS, &methods::AiConsentsParams {})
        .await
        .expect("ai.consents");
    assert_eq!(list.consents.len(), 1, "{list:?}");
    let g = &list.consents[0];
    assert_eq!((g.skill.as_str(), g.provider.as_str()), ("read", "remote"));
    assert_eq!(g.root, vp("mem:///"));
    let revoke = methods::AiConsentRevokeParams {
        skill: g.skill.clone(),
        provider: g.provider.clone(),
        root: g.root.clone(),
        kind: g.kind,
        program: g.program.clone(),
    };
    // Naming another kind revokes nothing of this one.
    let other_kind = methods::AiConsentRevokeParams {
        kind: methods::AiConsentKind::Command,
        ..revoke.clone()
    };
    let r: methods::AiConsentRevokeResult = c
        .call(methods::AI_CONSENT_REVOKE, &other_kind)
        .await
        .expect("revoke a command grant");
    assert!(!r.removed, "a command revoke took a content grant");
    let r: methods::AiConsentRevokeResult = c
        .call(methods::AI_CONSENT_REVOKE, &revoke)
        .await
        .expect("revoke");
    assert!(r.removed);
    let r: methods::AiConsentRevokeResult = c
        .call(methods::AI_CONSENT_REVOKE, &revoke)
        .await
        .expect("revoke again");
    assert!(!r.removed);
    let list: methods::AiConsentsResult = c
        .call(methods::AI_CONSENTS, &methods::AiConsentsParams {})
        .await
        .expect("ai.consents");
    assert!(list.consents.is_empty());
}

#[tokio::test]
async fn an_agent_may_not_see_or_change_consents() {
    let d = spawn_daemon_policy().await;
    let agent = connected_agent(&d, "s1").await;
    let err = agent
        .call::<_, methods::AiConsentsResult>(methods::AI_CONSENTS, &methods::AiConsentsParams {})
        .await
        .expect_err("denied");
    assert!(
        matches!(&err, ClientError::Rpc(rpc) if matches!(rpc.data, Some(Error::PolicyDenied { .. }))),
        "{err:?}"
    );
    let revoke = methods::AiConsentRevokeParams {
        skill: "read".into(),
        provider: "remote".into(),
        root: vp("mem:///"),
        kind: methods::AiConsentKind::Content,
        program: String::new(),
    };
    let err = agent
        .call::<_, methods::AiConsentRevokeResult>(methods::AI_CONSENT_REVOKE, &revoke)
        .await
        .expect_err("denied");
    assert!(matches!(err, ClientError::Rpc(_)));
}

// ---------- run (ADR 0201) ----------

/// A `run` call for `line`, as the model writes it.
fn run_call(line: &str) -> String {
    serde_json::json!({
        "kind": "tool", "text": "", "note": "", "tool": "run", "path": "", "n": 0,
        "line": line, "why": "test", "interactive": false, "timeout_s": 0,
    })
    .to_string()
}

/// [`spawn_reader_with`] plus the local disk, and a run over a fresh
/// folder on it.
async fn spawn_runner(
    run_max: Option<Duration>,
    script: &[&str],
) -> (TestDaemon, methods::AiRunParams, tempfile::TempDir) {
    let d = spawn_reader_with(run_max, script).await;
    let folder = tempfile::tempdir().expect("tempdir");
    let here = norte_core::policy::local_root_vpath(folder.path()).expect("absolute");
    (d, methods::AiRunParams { here, ..run(None) }, folder)
}

/// A command may outlast the run's deadline: it has its own timeout, and
/// the clock waits for it as it waits for the reader.
#[tokio::test]
async fn a_running_command_does_not_spend_the_deadline() {
    let line = run_call("sleep 1");
    let (d, params, _folder) =
        spawn_runner(Some(Duration::from_millis(300)), &[&line, ANSWER]).await;
    let mut c = connected_client(&d).await;
    let task: FsTaskResult = c.call(methods::AI_RUN, &params).await.expect("ai.run");
    let (events, terminal) = drain_run(&mut c, task.task_id.get()).await;
    assert_eq!(terminal.state, TaskState::Completed, "{events:?}");
    assert!(
        events
            .iter()
            .any(|e| matches!(e, methods::AiRunEvent::CommandDone { exit: Some(0), .. })),
        "{events:?}"
    );
}

/// The command is a task like any other: `task.list` shows it, and
/// `task.cancel` on it stops the command and not the run.
#[tokio::test]
async fn the_command_is_listed_and_cancelled_as_a_task() {
    let line = run_call("sleep 30");
    let (d, params, _folder) = spawn_runner(None, &[&line, ANSWER]).await;
    let mut c = connected_client(&d).await;
    let other = connected_client(&d).await;
    let task: FsTaskResult = c.call(methods::AI_RUN, &params).await.expect("ai.run");
    let command = loop {
        let n = tokio::time::timeout(Duration::from_secs(5), c.notification())
            .await
            .expect("the command starts")
            .expect("alive");
        if n.method != methods::AI_EVENTS {
            continue;
        }
        let batch: methods::AiRunEvents =
            serde_json::from_value(n.params.expect("params")).expect("events");
        if let Some(t) = batch.events.iter().find_map(|e| match e {
            methods::AiRunEvent::CommandStarted { task, .. } => Some(*task),
            _ => None,
        }) {
            break t;
        }
    };
    let list: methods::TaskListResult = other
        .call(methods::TASK_LIST, &methods::TaskListParams {})
        .await
        .expect("task.list");
    assert!(
        list.tasks
            .iter()
            .any(|t| t.task_id == command && t.kind == norte_proto::TaskKind::AiCommand),
        "{:?}",
        list.tasks
    );
    let _: methods::TaskCancelResult = other
        .call(
            methods::TASK_CANCEL,
            &methods::TaskCancelParams { task_id: command },
        )
        .await
        .expect("task.cancel");
    let (events, terminal) = drain_run(&mut c, task.task_id.get()).await;
    assert_eq!(terminal.state, TaskState::Completed, "{events:?}");
    assert!(
        events.iter().any(|e| matches!(
            e,
            methods::AiRunEvent::CommandDone {
                killed: Some(methods::AiCommandKill::Cancel),
                ..
            }
        )),
        "{events:?}"
    );
}

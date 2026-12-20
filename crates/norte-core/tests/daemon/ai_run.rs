//! `ai.run` and `ai.skills` over the socket (ADR 0199): events to the owner
//! only, the terminal after the turn, human-only, a skill resolved before
//! any task, and a run that dies with its owner.

use super::index_ai::{spawn_daemon_ai, spawn_daemon_ai_slow};
use super::*;

const ANSWER: &str = r#"{"kind":"answer","text":"nothing here","note":""}"#;

fn run(skill: Option<&str>) -> methods::AiRunParams {
    methods::AiRunParams {
        messages: vec![methods::AiChatMessage {
            role: methods::AiChatRole::User,
            text: "what is here?".to_owned(),
        }],
        here: vp("mem:///"),
        other: None,
        skill: skill.map(str::to_owned),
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

//! `read` in `ai.run` (ADR 0200): the run asks before content leaves for a
//! remote provider, sends only what the reader allowed and nothing under a
//! denied prefix, caps what it sends, and says what left — however the run
//! ends.

use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use norte_ai::{AiCaps, AttachLimits};
use norte_core::ai::AiConfig;
use norte_core::ai_read::AnswerError;
use norte_core::ai_run::AiRunLimits;
use norte_core::journal::Actor;
use norte_proto::methods::{
    AiConsentHow, AiRunAnswer, AiRunAsk, AiRunCap, AiRunEvent, AiRunParams,
};
use norte_proto::{TaskState, VPath};
use norte_testkit::MemProvider;
use norte_vfs::Provider;

use super::ai_run::{ANSWER, Rig, builtins, enabled, rig_attach, rig_with, run};

fn vp(s: &str) -> VPath {
    VPath::parse(s).expect("wire")
}

fn read(name: &str) -> String {
    format!(
        r#"{{"kind":"tool","text":"","note":"","tool":"read","path":".","n":0,"name":"{name}","min_bytes":0,"max_bytes":0,"days":0,"recursive":true,"type":"file"}}"#
    )
}

const REMOTE: AiCaps = AiCaps::STREAMING.union(AiCaps::JSON_OUTPUT);

async fn put(mem: &MemProvider, wire: &str, body: &[u8]) {
    let mut sink = mem.write(&vp(wire)).await.expect("write");
    sink.write(Bytes::copy_from_slice(body))
        .await
        .expect("chunk");
    sink.commit().await.expect("commit");
}

/// `mem:///d` with two text files, a private folder and the other pane.
async fn docs(mem: &MemProvider) {
    for d in ["mem:///d", "mem:///d/priv", "mem:///o"] {
        mem.mkdir(&vp(d)).await.expect("mkdir");
    }
    put(mem, "mem:///d/a.txt", b"alpha secret").await;
    put(mem, "mem:///d/b.txt", b"beta secret").await;
    put(mem, "mem:///d/priv/c.txt", b"gamma secret").await;
}

fn denied() -> AiConfig {
    AiConfig {
        denied_prefixes: vec![vp("mem:///d/priv")],
        ..enabled()
    }
}

/// Every event of a run, answering each ask with `answer`.
async fn go(
    r: &Rig,
    p: AiRunParams,
    limits: AiRunLimits,
    answer: impl Fn(&AiRunAsk) -> AiRunAnswer,
) -> (Vec<AiRunEvent>, TaskState) {
    let (handle, mut rx, answers) = r
        .engine
        .ai_run_as(p, builtins(), limits, Actor::User)
        .expect("starts");
    let mut events = Vec::new();
    while let Some(batch) = rx.recv().await {
        for e in batch.events {
            if let AiRunEvent::Ask { id, ask } = &e {
                answers.answer(*id, answer(ask)).expect("the pending ask");
            }
            events.push(e);
        }
    }
    (events, handle.join().await)
}

fn sent(r: &Rig, needle: &str) -> bool {
    r.seen
        .lock()
        .unwrap()
        .iter()
        .any(|(_, m)| m.contains(needle))
}

fn egress(events: &[AiRunEvent]) -> Option<(u64, AiConsentHow)> {
    events.iter().find_map(|e| match e {
        AiRunEvent::Egress { files, how, .. } => Some((*files, *how)),
        _ => None,
    })
}

#[tokio::test]
async fn read_asks_before_sending_to_a_remote_provider() {
    let call = read("*.txt");
    let r = rig_with(&[Some(&call), Some(ANSWER)], denied(), false, REMOTE);
    docs(&r.mem).await;
    let (events, _) = go(&r, run("lee", Some("read")), AiRunLimits::default(), |_| {
        AiRunAnswer::No
    })
    .await;
    let at = events
        .iter()
        .position(|e| matches!(e, AiRunEvent::Step { tool, .. } if tool == "read"))
        .expect("a read step");
    match &events[at + 1] {
        AiRunEvent::Ask {
            id: 1,
            ask:
                AiRunAsk::Consent {
                    skill,
                    provider,
                    root,
                    offers_always: true,
                    files: 2,
                    bytes: 23,
                    first,
                },
        } => {
            assert_eq!(skill, "read");
            assert_eq!(provider, "scripted");
            assert_eq!(*root, vp("mem:///d"));
            assert_eq!(first.len(), 2);
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn once_sends_and_says_so() {
    let call = read("*.txt");
    let r = rig_with(&[Some(&call), Some(ANSWER)], denied(), false, REMOTE);
    docs(&r.mem).await;
    let (events, end) = go(&r, run("lee", Some("read")), AiRunLimits::default(), |_| {
        AiRunAnswer::Once
    })
    .await;
    assert_eq!(end, TaskState::Completed);
    assert!(sent(&r, "alpha secret") && sent(&r, "beta secret"));
    assert_eq!(egress(&events), Some((2, AiConsentHow::Once)));
    let e = events
        .iter()
        .position(|e| matches!(e, AiRunEvent::Egress { .. }));
    let t = events
        .iter()
        .position(|e| matches!(e, AiRunEvent::Turn { .. }));
    assert!(e < t, "egress before the turn: {events:?}");
}

/// The egress is said with the step that read, before the model call that
/// carries the content: a frontend that cancels while that call hangs has
/// already heard it (its feed closes at cancel, so an egress at the run's
/// end never reaches it). Said once while the totals stay put.
#[tokio::test]
async fn the_egress_comes_with_the_read_step_not_only_at_the_end() {
    let call = read("*.txt");
    // The model never answers after the read: the run hangs there.
    let r = rig_with(&[Some(&call), None], denied(), false, REMOTE);
    docs(&r.mem).await;
    let (handle, mut rx, answers) = r
        .engine
        .ai_run_as(
            run("lee", Some("read")),
            builtins(),
            AiRunLimits::default(),
            Actor::User,
        )
        .expect("starts");
    let mut events = Vec::new();
    let heard = tokio::time::timeout(Duration::from_secs(5), async {
        while let Some(batch) = rx.recv().await {
            for e in batch.events {
                if let AiRunEvent::Ask { id, .. } = &e {
                    answers.answer(*id, AiRunAnswer::Once).expect("pending");
                }
                let egress = matches!(e, AiRunEvent::Egress { files: 2, .. });
                events.push(e);
                if egress {
                    return;
                }
            }
        }
    })
    .await;
    handle.cancel_token().cancel();
    assert!(
        heard.is_ok(),
        "no egress while the run is alive: {events:?}"
    );
    let said = events
        .iter()
        .filter(|e| matches!(e, AiRunEvent::Egress { .. }))
        .count();
    assert_eq!(said, 1, "{events:?}");
}

/// Review Focus 4: after a No, no request carries a byte of either file.
#[tokio::test]
async fn no_sends_nothing() {
    let call = read("*.txt");
    let r = rig_with(&[Some(&call), Some(ANSWER)], denied(), false, REMOTE);
    docs(&r.mem).await;
    let (events, _) = go(&r, run("lee", Some("read")), AiRunLimits::default(), |_| {
        AiRunAnswer::No
    })
    .await;
    assert!(!sent(&r, "alpha") && !sent(&r, "beta"));
    assert!(r.files.lock().unwrap().iter().all(Vec::is_empty));
    assert_eq!(egress(&events), None);
    assert!(sent(&r, "declined"), "the model is told why");
}

#[tokio::test]
async fn always_is_remembered_for_the_next_run() {
    let call = read("*.txt");
    let r = rig_with(
        &[Some(&call), Some(ANSWER), Some(&call), Some(ANSWER)],
        denied(),
        false,
        REMOTE,
    );
    docs(&r.mem).await;
    go(&r, run("lee", Some("read")), AiRunLimits::default(), |_| {
        AiRunAnswer::Always
    })
    .await;
    let (events, _) = go(
        &r,
        run("otra vez", Some("read")),
        AiRunLimits::default(),
        |a| panic!("asked again: {a:?}"),
    )
    .await;
    assert_eq!(egress(&events), Some((2, AiConsentHow::Always)));
}

#[tokio::test]
async fn a_local_provider_never_asks() {
    let call = read("*.txt");
    let r = rig_with(&[Some(&call), Some(ANSWER)], denied(), true, REMOTE);
    docs(&r.mem).await;
    let (events, _) = go(&r, run("lee", Some("read")), AiRunLimits::default(), |a| {
        panic!("asked: {a:?}")
    })
    .await;
    assert_eq!(egress(&events), Some((2, AiConsentHow::Local)));
}

#[tokio::test]
async fn local_only_refuses_a_remote_read() {
    let r = rig_with(
        &[Some(ANSWER)],
        AiConfig {
            local_only: true,
            ..denied()
        },
        false,
        REMOTE,
    );
    docs(&r.mem).await;
    let started = r.engine.ai_run_as(
        run("lee", Some("read")),
        builtins(),
        AiRunLimits::default(),
        Actor::User,
    );
    assert!(started.is_err());
    assert!(!sent(&r, "secret"));
}

/// Review Focus 2: a denied file is neither on the card nor sent.
#[tokio::test]
async fn read_cuts_denied_files_from_the_card_and_the_send() {
    let call = read("*.txt");
    let r = rig_with(&[Some(&call), Some(ANSWER)], denied(), false, REMOTE);
    docs(&r.mem).await;
    let (events, _) = go(&r, run("lee", Some("read")), AiRunLimits::default(), |_| {
        AiRunAnswer::Once
    })
    .await;
    let card = events.iter().find_map(|e| match e {
        AiRunEvent::Ask {
            ask: AiRunAsk::Consent { files, first, .. },
            ..
        } => Some((*files, first.clone())),
        _ => None,
    });
    let (files, first) = card.expect("asked");
    assert_eq!(files, 2);
    assert!(!first.contains(&vp("mem:///d/priv/c.txt")));
    assert!(!sent(&r, "gamma"));
}

#[tokio::test]
async fn a_vision_provider_gets_the_image_as_an_attachment() {
    let call = read("*.png");
    let r = rig_with(
        &[Some(&call), Some(ANSWER)],
        denied(),
        false,
        REMOTE | AiCaps::VISION,
    );
    docs(&r.mem).await;
    put(&r.mem, "mem:///d/f.png", b"\x89PNG\r\n\x1a\nrest").await;
    let (events, _) = go(
        &r,
        run("mira", Some("read")),
        AiRunLimits::default(),
        |_| AiRunAnswer::Once,
    )
    .await;
    assert_eq!(egress(&events), Some((1, AiConsentHow::Once)));
    assert!(
        r.files
            .lock()
            .unwrap()
            .iter()
            .any(|f| f == &["image/png".to_owned()]),
        "{:?}",
        r.files.lock().unwrap()
    );
}

/// What the model was told after a read whose files were all refused.
async fn read_refused(call: &str, file: &str, body: &[u8], attach: AttachLimits) -> Rig {
    let r = rig_attach(
        Arc::new(norte_core::Engine::new()),
        &[Some(call), Some(ANSWER)],
        denied(),
        false,
        REMOTE | AiCaps::VISION,
        attach,
    );
    docs(&r.mem).await;
    put(&r.mem, file, body).await;
    go(
        &r,
        run("mira", Some("read")),
        AiRunLimits::default(),
        |_| AiRunAnswer::Once,
    )
    .await;
    assert!(
        r.files.lock().unwrap().iter().all(Vec::is_empty),
        "nothing attached: {:?}",
        r.files.lock().unwrap()
    );
    r
}

/// Spec 2026-12-22 §4: an image over the provider's limit is not sent,
/// and the model learns why and how to get past it.
#[tokio::test]
async fn an_image_over_the_limit_is_not_read_and_says_why() {
    let mut big = b"\x89PNG\r\n\x1a\n".to_vec();
    big.resize(3 * 1024 * 1024, 0);
    let attach = AttachLimits {
        image_max: 2 * 1024 * 1024,
        ..AttachLimits::default()
    };
    let r = read_refused(&read("*.png"), "mem:///d/big.png", &big, attach).await;
    assert!(
        sent(
            &r,
            "too large for this model (3.0 MB, limit 2 MB); make a smaller copy into $OUT first"
        ),
        "{:?}",
        r.seen.lock().unwrap()
    );
}

#[tokio::test]
async fn a_mime_the_provider_does_not_take_says_convert() {
    let attach = AttachLimits {
        image_mimes: &["image/png", "image/jpeg"],
        ..AttachLimits::default()
    };
    let r = read_refused(
        &read("*.gif"),
        "mem:///d/a.gif",
        b"GIF89a\x01\0\x01\0",
        attach,
    )
    .await;
    assert!(
        sent(
            &r,
            "not a format this model takes (image/gif); convert a copy into $OUT first"
        ),
        "{:?}",
        r.seen.lock().unwrap()
    );
}

#[tokio::test]
async fn a_text_provider_gets_pdf_text_not_bytes() {
    let call = read("*.pdf");
    let r = rig_with(&[Some(&call), Some(ANSWER)], denied(), false, REMOTE);
    docs(&r.mem).await;
    put(
        &r.mem,
        "mem:///d/n.pdf",
        &super::ai_text::pdf(Some("Total 1234 euros")),
    )
    .await;
    go(&r, run("lee", Some("read")), AiRunLimits::default(), |_| {
        AiRunAnswer::Once
    })
    .await;
    assert!(sent(&r, "Total 1234 euros"));
    assert!(r.files.lock().unwrap().iter().all(Vec::is_empty));
}

#[tokio::test]
async fn the_files_cap_asks_to_continue() {
    let call = read("*.txt");
    let r = rig_with(&[Some(&call), Some(ANSWER)], denied(), false, REMOTE);
    docs(&r.mem).await;
    let limits = AiRunLimits {
        read_max_files: 1,
        ..AiRunLimits::default()
    };
    let (events, _) = go(&r, run("lee", Some("read")), limits, |a| match a {
        AiRunAsk::Cap { .. } => AiRunAnswer::No,
        _ => AiRunAnswer::Once,
    })
    .await;
    assert!(
        events.iter().any(|e| matches!(
            e,
            AiRunEvent::Ask {
                ask: AiRunAsk::Cap {
                    cap: AiRunCap::Files,
                    done: 1
                },
                ..
            }
        )),
        "{events:?}"
    );
    assert_eq!(egress(&events), Some((1, AiConsentHow::Once)));
}

#[tokio::test]
async fn unreadable_files_are_counted_not_hidden() {
    let call = read("*.txt");
    let r = rig_with(&[Some(&call), Some(ANSWER)], denied(), true, REMOTE);
    docs(&r.mem).await;
    put(&r.mem, "mem:///d/bin.txt", b"\0\x01\x02").await;
    let (events, _) = go(&r, run("lee", Some("read")), AiRunLimits::default(), |_| {
        AiRunAnswer::Once
    })
    .await;
    assert!(
        events.iter().any(|e| matches!(
            e,
            AiRunEvent::StepDone {
                unreadable: Some(1),
                ..
            }
        )),
        "{events:?}"
    );
    assert!(sent(&r, "bin.txt"), "named to the model with why");
}

/// Rule 3: cancelling while the card waits ends the run.
#[tokio::test]
async fn cancel_while_asking_ends_the_run() {
    let call = read("*.txt");
    let r = rig_with(&[Some(&call), Some(ANSWER)], denied(), false, REMOTE);
    docs(&r.mem).await;
    let (handle, mut rx, _answers) = r
        .engine
        .ai_run_as(
            run("lee", Some("read")),
            builtins(),
            AiRunLimits::default(),
            Actor::User,
        )
        .expect("starts");
    let end = tokio::time::timeout(Duration::from_secs(5), async {
        while let Some(batch) = rx.recv().await {
            if batch
                .events
                .iter()
                .any(|e| matches!(e, AiRunEvent::Ask { .. }))
            {
                handle.cancel();
            }
        }
        handle.join().await
    })
    .await
    .expect("ends");
    assert_eq!(end, TaskState::Cancelled);
    assert!(!sent(&r, "secret"));
}

/// The protocol's promise: a run that ends badly after sending still says
/// what it sent.
#[tokio::test]
async fn a_cancelled_run_still_says_what_it_sent() {
    let call = read("*.txt");
    // The model never answers after the read: the run is cancelled there.
    let r = rig_with(&[Some(&call), None], denied(), false, REMOTE);
    docs(&r.mem).await;
    let (handle, mut rx, answers) = r
        .engine
        .ai_run_as(
            run("lee", Some("read")),
            builtins(),
            AiRunLimits::default(),
            Actor::User,
        )
        .expect("starts");
    let seen = Arc::clone(&r.seen);
    let mut events = Vec::new();
    let end = tokio::time::timeout(Duration::from_secs(5), async {
        while let Some(batch) = rx.recv().await {
            for e in batch.events {
                if let AiRunEvent::Ask { id, .. } = &e {
                    answers.answer(*id, AiRunAnswer::Once).expect("pending");
                    let seen = Arc::clone(&seen);
                    let h = handle.cancel_token();
                    tokio::spawn(async move {
                        while seen.lock().unwrap().len() < 2 {
                            tokio::task::yield_now().await;
                        }
                        h.cancel();
                    });
                }
                events.push(e);
            }
        }
        handle.join().await
    })
    .await
    .expect("ends");
    assert_eq!(end, TaskState::Cancelled);
    assert_eq!(egress(&events), Some((2, AiConsentHow::Once)));
}

#[tokio::test]
async fn the_model_may_choose_a_send_skill_and_is_asked() {
    let choose = r#"{"kind":"tool","text":"","note":"","tool":"skill","path":"read","n":0}"#;
    let call = read("*.txt");
    let r = rig_with(
        &[Some(choose), Some(&call), Some(ANSWER)],
        denied(),
        false,
        REMOTE,
    );
    docs(&r.mem).await;
    let (events, _) = go(&r, run("lee", None), AiRunLimits::default(), |_| {
        AiRunAnswer::No
    })
    .await;
    assert!(
        events
            .iter()
            .any(|e| matches!(e, AiRunEvent::Skill { name } if name == "read"))
    );
    assert!(events.iter().any(|e| matches!(e, AiRunEvent::Ask { .. })));
}

/// A grant never covers a skill the model chose, so its card does not
/// offer "always", and answering it anyway is refused: no grant that
/// would sit in Settings doing nothing.
#[tokio::test]
async fn a_skill_the_model_chose_does_not_offer_always() {
    let choose = r#"{"kind":"tool","text":"","note":"","tool":"skill","path":"read","n":0}"#;
    let call = read("*.txt");
    let r = rig_with(
        &[Some(choose), Some(&call), Some(ANSWER)],
        denied(),
        false,
        REMOTE,
    );
    docs(&r.mem).await;
    let (handle, mut rx, answers) = r
        .engine
        .ai_run_as(
            run("lee", None),
            builtins(),
            AiRunLimits::default(),
            Actor::User,
        )
        .expect("starts");
    let mut offered = None;
    tokio::time::timeout(Duration::from_secs(5), async {
        while let Some(batch) = rx.recv().await {
            for e in batch.events {
                if let AiRunEvent::Ask {
                    id,
                    ask: AiRunAsk::Consent { offers_always, .. },
                } = e
                {
                    offered = Some(offers_always);
                    assert_eq!(
                        answers.answer(id, AiRunAnswer::Always),
                        Err(AnswerError::AlwaysNotOffered)
                    );
                    answers.answer(id, AiRunAnswer::Once).expect("pending");
                }
            }
        }
        handle.join().await
    })
    .await
    .expect("ends");
    assert_eq!(offered, Some(false));
    assert!(r.engine.ai_consents(&builtins()).is_empty(), "no grant");
}

fn read_at(path: &str, name: &str) -> String {
    read(name).replace(r#""path":".""#, &format!(r#""path":"{path}""#))
}

/// `mem:///d/a/x1.txt` and `mem:///d/z/x2.txt`, besides [`docs`].
async fn two_folders(mem: &MemProvider) {
    docs(mem).await;
    mem.mkdir(&vp("mem:///d/a")).await.expect("mkdir");
    mem.mkdir(&vp("mem:///d/z")).await.expect("mkdir");
    put(mem, "mem:///d/a/x1.txt", b"one inside").await;
    put(mem, "mem:///d/z/x2.txt", b"two outside").await;
}

/// "Always" covers the folder that was read, not the whole pane.
#[tokio::test]
async fn always_covers_the_folder_read_not_the_pane() {
    let (first, second) = (read_at("a", "*.txt"), read_at(".", "*.txt"));
    let r = rig_with(
        &[Some(&first), Some(ANSWER), Some(&second), Some(ANSWER)],
        denied(),
        false,
        REMOTE,
    );
    two_folders(&r.mem).await;
    go(&r, run("lee", Some("read")), AiRunLimits::default(), |_| {
        AiRunAnswer::Always
    })
    .await;
    let (events, _) = go(
        &r,
        run("todo", Some("read")),
        AiRunLimits::default(),
        |_| AiRunAnswer::No,
    )
    .await;
    assert!(events.iter().any(|e| matches!(e, AiRunEvent::Ask { .. })));
    assert!(!sent(&r, "two outside"));
}

/// Review: a covered first batch let every later batch of the call through
/// with no card.
#[tokio::test]
async fn a_grant_covers_only_the_files_under_it() {
    let (first, second) = (read_at("a", "*.txt"), read_at(".", "x*.txt"));
    let r = rig_with(
        &[Some(&first), Some(ANSWER), Some(&second), Some(ANSWER)],
        denied(),
        false,
        REMOTE,
    );
    two_folders(&r.mem).await;
    go(&r, run("lee", Some("read")), AiRunLimits::default(), |_| {
        AiRunAnswer::Always
    })
    .await;
    let limits = AiRunLimits {
        read_max_files: 1,
        ..AiRunLimits::default()
    };
    go(&r, run("todo", Some("read")), limits, |a| match a {
        AiRunAsk::Cap { .. } => AiRunAnswer::Once,
        _ => AiRunAnswer::No,
    })
    .await;
    assert!(!sent(&r, "two outside"));
}

/// A standing "always" is the reader's choice of skill: one the model
/// picked asks.
#[tokio::test]
async fn a_skill_the_model_chose_asks_even_with_a_grant() {
    let choose = r#"{"kind":"tool","text":"","note":"","tool":"skill","path":"read","n":0}"#;
    let call = read("*.txt");
    let r = rig_with(
        &[
            Some(&call),
            Some(ANSWER),
            Some(choose),
            Some(&call),
            Some(ANSWER),
        ],
        denied(),
        false,
        REMOTE,
    );
    docs(&r.mem).await;
    go(&r, run("lee", Some("read")), AiRunLimits::default(), |_| {
        AiRunAnswer::Always
    })
    .await;
    let (events, _) = go(&r, run("lee", None), AiRunLimits::default(), |_| {
        AiRunAnswer::No
    })
    .await;
    assert!(events.iter().any(|e| matches!(e, AiRunEvent::Ask { .. })));
}

#[tokio::test]
async fn without_a_skill_read_is_not_offered() {
    let call = read("*.txt");
    let r = rig_with(&[Some(&call), Some(ANSWER)], denied(), true, REMOTE);
    docs(&r.mem).await;
    let (events, _) = go(&r, run("lee", None), AiRunLimits::default(), |a| {
        panic!("asked: {a:?}")
    })
    .await;
    assert!(
        events
            .iter()
            .any(|e| matches!(e, AiRunEvent::StepDone { refused: true, .. }))
    );
    assert!(!sent(&r, "secret"));
}

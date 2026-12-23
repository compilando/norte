//! What a run may act on (ADR 0204): `here`, `other`, the panes the reader
//! mentioned and the folders they named — never past a denied prefix or a
//! link — and the files they named, sent without a card.

use bytes::Bytes;
use norte_ai::AiCaps;
use norte_core::ai::AiConfig;
use norte_core::ai_run::AiRunLimits;
use norte_core::journal::Actor;
use norte_proto::methods::{AiMention, AiPane, AiRunAnswer, AiRunAsk, AiRunEvent, AiRunParams};
use norte_proto::{TaskState, VPath};
use norte_testkit::MemProvider;
use norte_vfs::Provider;

use super::ai_run::{ANSWER, Rig, builtins, enabled, rig_with, run};

const REMOTE: AiCaps = AiCaps::STREAMING.union(AiCaps::JSON_OUTPUT);

fn vp(s: &str) -> VPath {
    VPath::parse(s).expect("wire")
}

fn tool_at(tool: &str, path: &str, name: &str) -> String {
    serde_json::json!({
        "kind": "tool", "text": "", "note": "", "tool": tool, "path": path, "n": 0,
        "name": name, "min_bytes": 0, "max_bytes": 0, "days": 0,
        "recursive": true, "type": "file",
    })
    .to_string()
}

async fn put(mem: &MemProvider, wire: &str, body: &[u8]) {
    let mut sink = mem.write(&vp(wire)).await.expect("write");
    sink.write(Bytes::copy_from_slice(body))
        .await
        .expect("chunk");
    sink.commit().await.expect("commit");
}

/// `here` = `mem:///d`, `other` = `mem:///o`, a third pane at `mem:///p`,
/// a folder no pane shows at `mem:///x`, and `mem:///etc` behind links.
async fn world(mem: &MemProvider) {
    for d in [
        "mem:///d",
        "mem:///o",
        "mem:///p",
        "mem:///x",
        "mem:///x/ok",
        "mem:///x/priv",
        "mem:///etc",
    ] {
        mem.mkdir(&vp(d)).await.expect("mkdir");
    }
    put(mem, "mem:///d/a.txt", b"alpha named").await;
    put(mem, "mem:///d/b.txt", b"beta unnamed").await;
    put(mem, "mem:///p/in-p.txt", b"pane three").await;
    put(mem, "mem:///x/ok/in-ok.txt", b"named folder").await;
    put(mem, "mem:///x/priv/in-priv.txt", b"closed").await;
    put(mem, "mem:///etc/passwd", b"root").await;
    mem.symlink(&vp("mem:///d/docs"), b"/etc", norte_vfs::SymlinkKind::Dir)
        .await
        .expect("symlink");
    mem.symlink(&vp("mem:///lnk"), b"/etc", norte_vfs::SymlinkKind::Dir)
        .await
        .expect("symlink");
}

fn panes() -> Vec<AiPane> {
    [("mem:///d", true), ("mem:///o", false), ("mem:///p", false)]
        .into_iter()
        .zip(1..)
        .map(|((path, active), n)| AiPane {
            n,
            path: vp(path),
            active,
        })
        .collect()
}

fn with(mentions: Vec<AiMention>) -> AiRunParams {
    AiRunParams {
        panes: panes(),
        mentions,
        ..run("x", Some("read"))
    }
}

async fn go(
    r: &Rig,
    p: AiRunParams,
    answer: impl Fn(&AiRunAsk) -> AiRunAnswer,
) -> (Vec<AiRunEvent>, TaskState) {
    let (handle, mut rx, answers) = r
        .engine
        .ai_run_as(p, builtins(), AiRunLimits::default(), Actor::User)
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

/// Whether the run's first step was refused.
fn refused(events: &[AiRunEvent]) -> bool {
    events
        .iter()
        .find_map(|e| match e {
            AiRunEvent::StepDone { refused, .. } => Some(*refused),
            _ => None,
        })
        .expect("a step ended")
}

fn sent(r: &Rig, needle: &str) -> bool {
    r.seen
        .lock()
        .expect("seen")
        .iter()
        .any(|(_, m)| m.contains(needle))
}

fn no(_: &AiRunAsk) -> AiRunAnswer {
    AiRunAnswer::No
}

/// A pane only LISTED is told, not reachable; mentioned, it is.
#[tokio::test]
async fn a_mentioned_pane_is_in_reach() {
    let call = tool_at("find", "/p", "*.txt");
    for (mentions, out) in [(vec![AiMention::Pane { n: 3 }], false), (vec![], true)] {
        let r = rig_with(&[Some(&call), Some(ANSWER)], enabled(), true, REMOTE);
        world(&r.mem).await;
        let (events, _) = go(&r, with(mentions.clone()), no).await;
        assert_eq!(refused(&events), out, "{mentions:?}: {events:?}");
        assert_eq!(sent(&r, "in-p.txt"), !out, "{mentions:?}");
        if out {
            assert!(sent(&r, "outside the reader's panes"));
        }
    }
}

/// A pane number no pane carries grants nothing.
#[tokio::test]
async fn a_mention_of_a_pane_not_open_grants_nothing() {
    let call = tool_at("find", "/p", "*.txt");
    let r = rig_with(&[Some(&call), Some(ANSWER)], enabled(), true, REMOTE);
    world(&r.mem).await;
    let (events, _) = go(&r, with(vec![AiMention::Pane { n: 9 }]), no).await;
    assert!(refused(&events), "{events:?}");
}

/// Naming a file is the consent to send it: no card for it. Its unnamed
/// sibling in the same call still asks, alone on the card.
#[tokio::test]
async fn a_mentioned_file_is_read_without_a_card() {
    let named = AiMention::Path {
        path: vp("mem:///d/a.txt"),
    };
    let alone = tool_at("read", ".", "a.txt");
    let r = rig_with(&[Some(&alone), Some(ANSWER)], enabled(), false, REMOTE);
    world(&r.mem).await;
    let (events, end) = go(&r, with(vec![named.clone()]), |a| panic!("asked: {a:?}")).await;
    assert_eq!(end, TaskState::Completed);
    assert!(sent(&r, "alpha named"), "{events:?}");

    let both = tool_at("read", ".", "*.txt");
    let r = rig_with(&[Some(&both), Some(ANSWER)], enabled(), false, REMOTE);
    world(&r.mem).await;
    let (events, _) = go(&r, with(vec![named]), no).await;
    let cards: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            AiRunEvent::Ask {
                ask: AiRunAsk::Consent { files, first, .. },
                ..
            } => Some((*files, first.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(cards, vec![(1, vec![vp("mem:///d/b.txt")])], "{events:?}");
    assert!(sent(&r, "alpha named"));
    assert!(!sent(&r, "beta unnamed"));
}

/// Review MAJOR: a named file is its own root, but never its own link
/// anchor. Swapped for a link after the run checked it (here while a card
/// waits; in life, by a command the reader approved), it is not followed
/// and not sent, though naming it skips the card.
#[tokio::test]
async fn a_named_file_swapped_for_a_link_is_not_sent() {
    // One read selects both; its card asks for b.txt alone, and a.txt is
    // read after the answer.
    let both = tool_at("read", ".", "*.txt");
    let r = rig_with(&[Some(&both), Some(ANSWER)], enabled(), false, REMOTE);
    world(&r.mem).await;
    let named = AiMention::Path {
        path: vp("mem:///d/a.txt"),
    };
    let (handle, mut rx, answers) = r
        .engine
        .ai_run_as(
            with(vec![named]),
            builtins(),
            AiRunLimits::default(),
            Actor::User,
        )
        .expect("starts");
    let mut events = Vec::new();
    while let Some(batch) = rx.recv().await {
        for e in batch.events {
            if let AiRunEvent::Ask { id, .. } = &e {
                // The card for b.txt: meanwhile, a.txt becomes a link.
                r.mem.remove(&vp("mem:///d/a.txt")).await.expect("rm");
                r.mem
                    .symlink(
                        &vp("mem:///d/a.txt"),
                        b"/etc/passwd",
                        norte_vfs::SymlinkKind::File,
                    )
                    .await
                    .expect("symlink");
                answers.answer(*id, AiRunAnswer::Once).expect("pending");
            }
            events.push(e);
        }
    }
    assert_eq!(handle.join().await, TaskState::Completed, "{events:?}");
    assert!(sent(&r, "beta unnamed"), "{events:?}");
    assert!(!sent(&r, "root"), "the link's target left: {events:?}");
    // Refused as a link, not merely unreadable: a provider that follows
    // links (the local one) would otherwise have sent the target.
    assert!(sent(&r, "links are not followed"), "{events:?}");
}

/// A named folder outside every pane comes into reach; one under a denied
/// prefix, or reached through a link (inside a pane or out of one), does
/// not.
#[tokio::test]
async fn a_mention_does_not_open_a_denied_or_linked_root() {
    let config = AiConfig {
        denied_prefixes: vec![vp("mem:///x/priv")],
        ..enabled()
    };
    for (path, at, out, leak) in [
        ("mem:///x/ok", "/x/ok", false, "in-ok.txt"),
        ("mem:///x/priv", "/x/priv", true, "in-priv.txt"),
        ("mem:///d/docs", "docs", true, "passwd"),
        ("mem:///lnk", "/lnk", true, "passwd"),
    ] {
        let call = tool_at("find", at, "*");
        let r = rig_with(&[Some(&call), Some(ANSWER)], config.clone(), true, REMOTE);
        world(&r.mem).await;
        let mention = AiMention::Path { path: vp(path) };
        let (events, _) = go(&r, with(vec![mention]), no).await;
        assert_eq!(refused(&events), out, "{path}: {events:?}");
        assert_eq!(sent(&r, leak), !out, "{path}");
    }
}

/// A pane on another provider is named by its full URI.
#[tokio::test]
async fn a_pane_on_another_provider_is_named_by_its_uri() {
    let call = tool_at("find", "mem:///p", "*.txt");
    let r = rig_with(&[Some(&call), Some(ANSWER)], enabled(), true, REMOTE);
    world(&r.mem).await;
    let (events, _) = go(&r, with(vec![AiMention::Pane { n: 3 }]), no).await;
    assert!(!refused(&events), "{events:?}");
    assert!(sent(&r, "in-p.txt"));
}

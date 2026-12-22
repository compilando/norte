//! The "always" grants for file content (ADR 0200): keyed on the skill's
//! name AND hash, the provider and a root; kept in the user's state,
//! revocable, and never fatal when the file is broken.

use norte_core::ai_chat::Writes::{Here, Out};
use norte_core::ai_consent::{ConsentKey, ConsentStore};
use norte_proto::{Segment, VPath};

fn vp(s: &str) -> VPath {
    VPath::parse(s).expect("wire")
}

fn key(hash: &str, provider: &str, root: &str) -> ConsentKey {
    ConsentKey {
        skill: "read".to_owned(),
        skill_hash: hash.to_owned(),
        provider: provider.to_owned(),
        root: vp(root),
    }
}

fn store(dir: &tempfile::TempDir) -> ConsentStore {
    ConsentStore::open(dir.path().join("ai-consent.json"))
}

#[test]
fn always_covers_the_root_and_below() {
    let dir = tempfile::tempdir().expect("tmp");
    let mut s = store(&dir);
    s.grant(key("h1", "claude", "file:///casa/docs"), 1)
        .expect("grant");
    assert!(s.covers("read", "h1", "claude", &vp("file:///casa/docs")));
    assert!(s.covers("read", "h1", "claude", &vp("file:///casa/docs/2025/a.pdf")));
    // A sibling that shares the prefix as text is not below.
    assert!(!s.covers("read", "h1", "claude", &vp("file:///casa/docsx/a.pdf")));
}

#[test]
fn a_wider_root_asks_again() {
    let dir = tempfile::tempdir().expect("tmp");
    let mut s = store(&dir);
    s.grant(key("h1", "claude", "file:///casa/docs"), 1)
        .expect("grant");
    assert!(!s.covers("read", "h1", "claude", &vp("file:///casa/b.pdf")));
}

#[test]
fn an_edited_skill_asks_again() {
    let dir = tempfile::tempdir().expect("tmp");
    let mut s = store(&dir);
    s.grant(key("h1", "claude", "file:///casa"), 1)
        .expect("grant");
    assert!(!s.covers("read", "h2", "claude", &vp("file:///casa/a.pdf")));
    assert!(!s.covers("summarise", "h1", "claude", &vp("file:///casa/a.pdf")));
}

#[test]
fn another_provider_asks_again() {
    let dir = tempfile::tempdir().expect("tmp");
    let mut s = store(&dir);
    s.grant(key("h1", "claude", "file:///casa"), 1)
        .expect("grant");
    assert!(!s.covers("read", "h1", "openai", &vp("file:///casa/a.pdf")));
}

#[test]
fn a_new_always_replaces_the_old() {
    let dir = tempfile::tempdir().expect("tmp");
    let mut s = store(&dir);
    s.grant(key("h1", "claude", "file:///casa"), 1)
        .expect("grant");
    s.grant(key("h2", "claude", "file:///casa"), 2)
        .expect("grant");
    let all = s.list(|_| Some("h2".to_owned()));
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].granted_ms, 2);
    assert!(!s.covers("read", "h1", "claude", &vp("file:///casa/a.pdf")));
}

#[test]
fn a_grant_for_an_edited_skill_is_not_listed() {
    let dir = tempfile::tempdir().expect("tmp");
    let mut s = store(&dir);
    s.grant(key("h1", "claude", "file:///casa"), 1)
        .expect("grant");
    assert_eq!(s.list(|_| Some("h1".to_owned())).len(), 1);
    assert!(s.list(|_| Some("h9".to_owned())).is_empty());
    assert!(s.list(|_| None).is_empty(), "a skill that is gone");
}

#[test]
fn revoke_forgets_it() {
    let dir = tempfile::tempdir().expect("tmp");
    let mut s = store(&dir);
    s.grant(key("h1", "claude", "file:///casa"), 1)
        .expect("grant");
    assert!(
        s.revoke("read", "claude", &vp("file:///casa"))
            .expect("revoke")
    );
    assert!(!s.covers("read", "h1", "claude", &vp("file:///casa/a.pdf")));
    assert!(
        !s.revoke("read", "claude", &vp("file:///casa"))
            .expect("revoke")
    );
    // And it stays forgotten.
    assert!(!store(&dir).covers("read", "h1", "claude", &vp("file:///casa/a.pdf")));
}

/// A revoke that could not be written keeps the grant where it was, in
/// memory too: a retry must not read "nothing to remove" while the file
/// still holds it for the next start.
#[test]
fn a_revoke_that_cannot_be_saved_keeps_the_grant() {
    let dir = tempfile::tempdir().expect("tmp");
    let blocker = dir.path().join("not-a-dir");
    std::fs::write(&blocker, b"x").expect("write");
    let mut s = ConsentStore::open(blocker.join("ai-consent.json"));
    let _ = s.grant(key("h1", "claude", "file:///casa"), 1);
    assert!(s.revoke("read", "claude", &vp("file:///casa")).is_err());
    assert!(s.covers("read", "h1", "claude", &vp("file:///casa/a.pdf")));
}

/// The file names granted folders: only its owner reads it.
#[cfg(unix)]
#[test]
fn the_store_is_private() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().expect("tmp");
    store(&dir)
        .grant(key("h1", "claude", "file:///casa"), 1)
        .expect("grant");
    let mode = std::fs::metadata(dir.path().join("ai-consent.json"))
        .expect("meta")
        .permissions()
        .mode();
    assert_eq!(mode & 0o077, 0, "{mode:o}");
}

/// One writer per state dir, daemon or embedded frontend: the first to
/// lock writes and keeps its grants; the second asks every time and writes
/// nothing, so it can neither undo a revoke nor cover with a stale grant.
#[test]
fn the_first_to_lock_keeps_the_grants_the_second_writes_nothing() {
    let dir = tempfile::tempdir().expect("tmp");
    let path = dir.path().join("ai-consent.json");
    let mut first = ConsentStore::open_locked(path.clone()).expect("opens");
    assert!(first.persists());
    first
        .grant(key("h1", "claude", "file:///casa"), 1)
        .expect("grant");
    let mut second = ConsentStore::open_locked(path.clone()).expect("opens");
    assert!(!second.persists());
    assert!(!second.covers("read", "h1", "claude", &vp("file:///casa/a.pdf")));
    second
        .grant(key("h1", "other", "file:///casa"), 2)
        .expect("in memory");
    let on_disk = std::fs::read_to_string(&path).expect("written");
    assert!(
        on_disk.contains("claude") && !on_disk.contains("other"),
        "{on_disk}"
    );
    drop(first);
    // The writer gone, the next one to open is the writer.
    let third = ConsentStore::open_locked(path).expect("opens");
    assert!(third.persists());
    assert!(third.covers("read", "h1", "claude", &vp("file:///casa/a.pdf")));
}

#[test]
fn a_grant_survives_reopening() {
    let dir = tempfile::tempdir().expect("tmp");
    store(&dir)
        .grant(key("h1", "claude", "file:///casa"), 1)
        .expect("grant");
    assert!(store(&dir).covers("read", "h1", "claude", &vp("file:///casa/a.pdf")));
}

#[test]
fn a_broken_store_is_empty_not_fatal() {
    let dir = tempfile::tempdir().expect("tmp");
    std::fs::write(dir.path().join("ai-consent.json"), b"{ not json").expect("write");
    let mut s = store(&dir);
    assert!(s.list(|_| Some("h1".to_owned())).is_empty());
    s.grant(key("h1", "claude", "file:///casa"), 1)
        .expect("grant");
    assert!(store(&dir).covers("read", "h1", "claude", &vp("file:///casa/a.pdf")));
}

/// A store written before command grants existed (ADR 0200's shape, only
/// `grants`) still loads, and covers no command.
#[test]
fn a_store_from_plan_4a_still_loads() {
    let dir = tempfile::tempdir().expect("tmp");
    std::fs::write(
        dir.path().join("ai-consent.json"),
        br#"{"grants":[{"skill":"read","skill_hash":"h1","provider":"claude","root":"file:///casa","granted_ms":1}]}"#,
    )
    .expect("write");
    let s = store(&dir);
    assert!(s.covers("read", "h1", "claude", &vp("file:///casa/a.pdf")));
    assert!(!s.covers_command("ls", "claude", &vp("file:///casa"), Here));
}

/// Spec 2026-12-22 §3: a grant from before modes was given with the folder
/// writable and covers both; one given for `out` covers only `out`.
#[test]
fn an_old_grant_covers_both_modes_a_new_out_grant_only_out() {
    let dir = tempfile::tempdir().expect("tmp");
    std::fs::write(
        dir.path().join("ai-consent.json"),
        br#"{"commands":[{"program":"sort","provider":"claude","root":"file:///casa","granted_ms":1}]}"#,
    )
    .expect("write");
    let mut s = store(&dir);
    assert!(s.covers_command("sort", "claude", &vp("file:///casa"), Here));
    assert!(s.covers_command("sort", "claude", &vp("file:///casa"), Out));
    s.grant_command("tar", "claude", &vp("file:///casa"), Out, 2)
        .expect("grant");
    assert!(s.covers_command("tar", "claude", &vp("file:///casa"), Out));
    assert!(!s.covers_command("tar", "claude", &vp("file:///casa"), Here));
    s.grant_command("tar", "claude", &vp("file:///casa"), Here, 3)
        .expect("grant");
    assert!(s.covers_command("tar", "claude", &vp("file:///casa"), Here));
    assert!(s.covers_command("tar", "claude", &vp("file:///casa"), Out));
}

#[test]
fn a_command_grant_covers_subfolders_not_siblings() {
    let dir = tempfile::tempdir().expect("tmp");
    let mut s = store(&dir);
    s.grant_command("img2pdf", "claude", &vp("file:///casa/docs"), Here, 1)
        .expect("grant");
    assert!(s.covers_command("img2pdf", "claude", &vp("file:///casa/docs"), Here));
    assert!(s.covers_command("img2pdf", "claude", &vp("file:///casa/docs/2025"), Here));
    assert!(!s.covers_command("img2pdf", "claude", &vp("file:///casa/docsx"), Here));
    assert!(!s.covers_command("img2pdf", "claude", &vp("file:///casa"), Here));
    assert!(!s.covers_command("convert", "claude", &vp("file:///casa/docs"), Here));
    // A command grant is not a content grant.
    assert!(!s.covers("img2pdf", "", "claude", &vp("file:///casa/docs/a.pdf")));
}

#[test]
fn another_provider_is_not_covered() {
    let dir = tempfile::tempdir().expect("tmp");
    let mut s = store(&dir);
    s.grant_command("git status", "claude", &vp("file:///casa"), Here, 1)
        .expect("grant");
    assert!(!s.covers_command("git status", "openai", &vp("file:///casa"), Here));
}

#[test]
fn revoke_removes_only_the_named_kind() {
    let dir = tempfile::tempdir().expect("tmp");
    let mut s = store(&dir);
    s.grant(key("h1", "claude", "file:///casa"), 1)
        .expect("grant");
    s.grant_command("read", "claude", &vp("file:///casa"), Here, 2)
        .expect("grant");
    assert_eq!(s.list(|_| Some("h1".to_owned())).len(), 2);
    assert!(
        s.revoke_command("read", "claude", &vp("file:///casa"))
            .expect("revoke")
    );
    assert!(s.covers("read", "h1", "claude", &vp("file:///casa/a.pdf")));
    assert!(!s.covers_command("read", "claude", &vp("file:///casa"), Here));
    let left = s.list(|_| Some("h1".to_owned()));
    assert_eq!(left.len(), 1);
    assert!(left[0].kind.is_content());
    // And the other way round.
    s.grant_command("read", "claude", &vp("file:///casa"), Here, 3)
        .expect("grant");
    assert!(
        s.revoke("read", "claude", &vp("file:///casa"))
            .expect("revoke")
    );
    assert!(s.covers_command("read", "claude", &vp("file:///casa"), Here));
}

#[test]
fn command_grants_are_listed_with_their_program() {
    let dir = tempfile::tempdir().expect("tmp");
    let mut s = store(&dir);
    s.grant_command("img2pdf", "claude", &vp("file:///casa"), Here, 7)
        .expect("grant");
    // A command grant has no skill hash to go stale.
    let all = s.list(|_| None);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].program, "img2pdf");
    assert_eq!(all[0].kind, norte_proto::methods::AiConsentKind::Command);
    assert_eq!(all[0].granted_ms, 7);
}

#[test]
fn command_grants_survive_reopen() {
    let dir = tempfile::tempdir().expect("tmp");
    store(&dir)
        .grant_command("img2pdf", "claude", &vp("file:///casa"), Here, 1)
        .expect("grant");
    store(&dir)
        .grant(key("h1", "claude", "file:///casa"), 2)
        .expect("grant");
    let s = store(&dir);
    assert!(s.covers_command("img2pdf", "claude", &vp("file:///casa/x"), Here));
    assert!(s.covers("read", "h1", "claude", &vp("file:///casa/a.pdf")));
}

#[test]
fn a_non_utf8_root_round_trips() {
    let dir = tempfile::tempdir().expect("tmp");
    for h in norte_testkit::corpus::hostile_names() {
        let Ok(seg) = Segment::new(h.bytes.clone()) else {
            continue;
        };
        let root = vp("file:///casa").join(seg);
        let mut s = store(&dir);
        s.grant(
            ConsentKey {
                skill: "read".to_owned(),
                skill_hash: "h1".to_owned(),
                provider: "claude".to_owned(),
                root: root.clone(),
            },
            1,
        )
        .expect("grant");
        assert!(
            store(&dir).covers("read", "h1", "claude", &root),
            "{}",
            h.id
        );
    }
}

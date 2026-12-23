use super::*;

// ---------------------------------------------------------------------------
// A re-list nobody here asked for (#106): the folder watch, a task's end,
// Ctrl+R. With the watch, it now runs whenever ANOTHER program writes to a
// folder on screen — a download in progress re-lists about once a second —
// so what the reader does while one is in flight must survive it.
// ---------------------------------------------------------------------------

fn name_at(b: &norte_ui_host::dto::BrowserSlotView, key: Option<RowKey>) -> Option<String> {
    let key = key?;
    b.rows
        .iter()
        .find(|r| r.key == key)
        .map(|r| r.display_name.clone())
}

fn marked_names(b: &norte_ui_host::dto::BrowserSlotView) -> Vec<String> {
    b.rows
        .iter()
        .filter(|r| r.marked)
        .map(|r| r.display_name.clone())
        .collect()
}

fn key_of(b: &norte_ui_host::dto::BrowserSlotView, name: &str) -> RowKey {
    b.rows
        .iter()
        .find(|r| r.display_name == name)
        .unwrap_or_else(|| panic!("{name} is listed"))
        .key
}

/// The cursor moved and the marks changed WHILE the re-list was in flight:
/// the landing keeps what the reader did since, not what there was when it
/// was requested. It used to snapshot both at request time and put them
/// back on landing — the cursor jumped back, an unmarked file came back
/// marked, and the next F8 took a file the reader had just let go of.
#[tokio::test]
async fn what_the_reader_did_during_a_relist_survives_it() {
    let mut fake = Fake::default();
    fake.put(
        "mem:///casa",
        vec![
            (b"a.txt".to_vec(), false),
            (b"b.txt".to_vec(), false),
            (b"c.txt".to_vec(), false),
        ],
    );
    let fake = Arc::new(fake);
    let (h, snap) = host_en(Arc::clone(&fake), "mem:///casa").await;
    let b = listing_of(&snap, 1);
    h.dispatch(UiAction::ToggleMark {
        slot_id: 1,
        key: key_of(b, "a.txt"),
        generation: b.generation,
    })
    .await
    .expect("host alive");

    let gate = Arc::new(backend_fake::Gate::default());
    *fake.hold_next_list.lock().expect("hold") = Some(Arc::clone(&gate));
    h.dispatch(UiAction::RefreshSlot { slot_id: 1 })
        .await
        .expect("host alive");
    settle().await;

    // While it is held: unmark a, mark b, and move the cursor to c.
    let mut sub = h.subscribe();
    h.dispatch(UiAction::Resync).await.expect("host alive");
    let now = next_snapshot(&mut sub).await;
    let b = listing_of(&now, 1);
    for name in ["a.txt", "b.txt"] {
        h.dispatch(UiAction::ToggleMark {
            slot_id: 1,
            key: key_of(b, name),
            generation: b.generation,
        })
        .await
        .expect("host alive");
    }
    h.dispatch(UiAction::SelectRow {
        slot_id: 1,
        key: key_of(b, "c.txt"),
        generation: b.generation,
    })
    .await
    .expect("host alive");

    gate.open();
    let landed = snapshot_until(&h, &mut sub, "the re-list landed", |s| {
        let b = listing_of(s, 1);
        matches!(b.state, norte_ui_host::dto::SlotState::Ready).then(|| b.clone())
    })
    .await;
    assert_eq!(marked_names(&landed), vec!["b.txt".to_owned()]);
    assert_eq!(name_at(&landed, landed.cursor).as_deref(), Some("c.txt"));
}

/// A real folder on disk the host watches, listed by the fake under its
/// `file://` name: writing into it is what fires the watch.
async fn watched(entries: &[&str]) -> (tempfile::TempDir, Arc<Fake>, UiHost) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let url = format!("file://{}", tmp.path().display());
    let mut fake = Fake::default();
    fake.put(
        &VPath::parse(&url).expect("vpath").to_wire(),
        entries.iter().map(|n| (n.as_bytes().to_vec(), false)),
    );
    let fake = Arc::new(fake);
    let (h, _snap) = host_en(Arc::clone(&fake), &url).await;
    settle().await;
    (tmp, fake, h)
}

/// Writes into the watched folder until the host has listed it again.
async fn poke_until_reread(tmp: &tempfile::TempDir, fake: &Fake) {
    let before = fake.listings.load(Ordering::SeqCst);
    for i in 0..100 {
        std::fs::write(tmp.path().join(format!("poke{i}")), b"x").expect("write");
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        if fake.listings.load(Ordering::SeqCst) > before {
            settle().await;
            return;
        }
    }
    panic!("the watch never re-read the folder");
}

/// What the host sent on its own: every message it published, in order.
async fn published(sub: &mut norte_ui_host::UiSubscription) -> Vec<UiUpdate> {
    let mut out = Vec::new();
    while let Ok(Some(u)) =
        tokio::time::timeout(std::time::Duration::from_millis(50), sub.recv()).await
    {
        if let Update::Message(m) = u {
            out.push(m.payload);
        }
    }
    out
}

fn went_loading(updates: &[UiUpdate]) -> bool {
    updates.iter().any(|u| match u {
        UiUpdate::Patch(p) => p.changes.iter().any(|c| {
            matches!(
                c,
                norte_ui_host::dto::ViewChange::SlotState {
                    state: norte_ui_host::dto::SlotState::Loading { .. },
                    ..
                }
            )
        }),
        _ => false,
    })
}

/// Another program writes into the folder on screen and what the pane
/// lists did not change: nothing is painted. Each watch re-read used to
/// flip the slot to "loading", land a first page and send a whole
/// snapshot — in `/tmp`, with 21 881 entries and a test suite writing
/// into it, the pane redrew about once a second.
#[tokio::test]
async fn a_reread_that_finds_the_same_listing_paints_nothing() {
    let (tmp, fake, h) = Box::pin(watched(&["a.txt", "b.txt"])).await;
    let mut sub = h.subscribe();
    poke_until_reread(&tmp, &fake).await;
    let updates = published(&mut sub).await;
    assert!(!went_loading(&updates), "no loading state: {updates:?}");
    assert!(
        !updates.iter().any(|u| matches!(u, UiUpdate::Snapshot(_))),
        "no snapshot for a listing that did not change"
    );
}

/// When it DID change, the new listing replaces the old one whole — never
/// a first page that grows — and without passing through "loading".
#[tokio::test]
async fn a_reread_that_finds_a_change_shows_it_without_loading() {
    let (tmp, fake, h) = Box::pin(watched(&["a.txt", "b.txt"])).await;
    let gone = VPath::parse(&format!("file://{}", tmp.path().display()))
        .expect("vpath")
        .join(norte_proto::Segment::new(b"b.txt".to_vec()).expect("segment"))
        .to_wire();
    fake.disappeared.lock().expect("disappeared").insert(gone);
    let mut sub = h.subscribe();
    poke_until_reread(&tmp, &fake).await;
    let updates = published(&mut sub).await;
    assert!(!went_loading(&updates), "no loading state: {updates:?}");
    let mut sub = h.subscribe();
    h.dispatch(UiAction::Resync).await.expect("host alive");
    let now = next_snapshot(&mut sub).await;
    let names: Vec<_> = listing_of(&now, 1)
        .rows
        .iter()
        .map(|r| r.display_name.clone())
        .collect();
    assert!(names.contains(&"a.txt".to_owned()), "{names:?}");
    assert!(!names.contains(&"b.txt".to_owned()), "{names:?}");
}

/// A re-list asked for while another is in flight is not dropped: the one
/// in flight may have read the folder BEFORE the change that asked for the
/// second, so once it lands the folder is read again.
#[tokio::test]
async fn a_relist_asked_for_while_one_is_in_flight_runs_after_it() {
    let mut fake = Fake::default();
    fake.put("mem:///casa", vec![(b"a.txt".to_vec(), false)]);
    let fake = Arc::new(fake);
    let (h, _snap) = host_en(Arc::clone(&fake), "mem:///casa").await;
    settle().await;
    let gate = Arc::new(backend_fake::Gate::default());
    *fake.hold_next_list.lock().expect("hold") = Some(Arc::clone(&gate));
    h.dispatch(UiAction::RefreshSlot { slot_id: 1 })
        .await
        .expect("host alive");
    settle().await;
    let before = fake.listings.load(Ordering::SeqCst);
    h.dispatch(UiAction::RefreshSlot { slot_id: 1 })
        .await
        .expect("host alive");
    settle().await;
    assert_eq!(
        fake.listings.load(Ordering::SeqCst),
        before,
        "nothing more is requested while one is in flight"
    );
    gate.open();
    let mut sub = h.subscribe();
    snapshot_until(&h, &mut sub, "a second listing after the first", |_| {
        (fake.listings.load(Ordering::SeqCst) > before).then_some(())
    })
    .await;
}

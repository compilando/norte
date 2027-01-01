use super::*;

// ---------------------------------------------------------------------------
// Searching the subtree (task 6.1).
// ---------------------------------------------------------------------------

/// Waits for the next update with the search.
pub(super) async fn next_search(
    sub: &mut norte_ui_host::UiSubscription,
) -> Option<norte_ui_host::dto::SearchView> {
    for _ in 0..20 {
        let next = tokio::time::timeout(WAIT_MAX, sub.recv())
            .await
            .expect("an update before the deadline")
            .expect("the host is still alive");
        if let Update::Message(m) = next
            && let UiUpdate::Patch(p) = &m.payload
        {
            for c in &p.changes {
                if let norte_ui_host::dto::ViewChange::Search { search } = c {
                    return search.clone();
                }
            }
        }
    }
    panic!("no update with a search ever arrived");
}

/// A tree with hits prepared for a pattern.
pub(super) fn tree_with_findings(pattern: &str, paths: &[&str]) -> Arc<Fake> {
    let base = fake_tree();
    let mut f = Fake {
        findings: [(
            pattern.to_owned(),
            paths
                .iter()
                .map(|r| norte_proto::VPath::parse(r).expect("vpath"))
                .collect(),
        )]
        .into_iter()
        .collect(),
        ..Fake::default()
    };
    f.tree.clone_from(&base.tree);
    Arc::new(f)
}

/// Searching opens its prompt, launches the Task and hits arrive in batches:
/// the view opens ALREADY saying it is running, and fills up afterward.
#[tokio::test]
async fn searching_opens_its_view_and_hits_arrive_in_batches() {
    let backend = tree_with_findings("*.txt", &["mem:///casa/notas.txt", "mem:///casa/docs"]);
    let (h, _snap) = host_tree(Arc::clone(&backend)).await;
    let mut sub = h.subscribe();

    by_palette(&h, &mut sub, "pane.search").await;
    // The prompt asks for the pattern.
    h.dispatch(UiAction::Resync).await.expect("host alive");
    let snap = next_snapshot(&mut sub).await;
    let dialog = snap
        .dialogs
        .iter()
        .find(|d| !d.fields.is_empty())
        .expect("the search prompt asks for a pattern");
    h.dispatch(UiAction::DialogField {
        id: dialog.id,
        field: "name".to_owned(),
        value: norte_ui_host::action::DialogFieldValue::Text {
            text: "*.txt".to_owned(),
        },
    })
    .await
    .expect("host alive");
    h.dispatch(UiAction::Dialog {
        id: dialog.id,
        choice: "confirm".to_owned(),
        secret: None,
    })
    .await
    .expect("host alive");

    let first = next_search(&mut sub).await.expect("the view opens");
    assert_eq!(first.query, "*.txt");
    assert!(
        first.running,
        "it opens ALREADY saying it is running: waiting for the first \
         batch is a window that does not react to a key that did do something"
    );

    let mut with_rows = None;
    for _ in 0..20 {
        let Some(v) = next_search(&mut sub).await else {
            continue;
        };
        if !v.rows.is_empty() {
            with_rows = Some(v);
            break;
        }
    }
    let v = with_rows.expect("hits arrive");
    assert_eq!(v.rows.len(), 2);
    assert_eq!(v.rows[0].name, "notas.txt");
    assert!(
        !v.rows[0].parent.is_empty(),
        "and where it is: {:?}",
        v.rows[0]
    );
    assert!(
        !v.status.is_empty() && !v.status.starts_with("search-status"),
        "the status phrase comes translated: {:?}",
        v.status
    );
    assert_eq!(
        backend.searches.lock().expect("mutex").as_slice(),
        &["*.txt".to_owned()],
        "and the pattern reached the wire as-is"
    );
}

/// Zero skipped is NOT a warning, and any that there are read as a warning.
///
/// The window used to use its own key — "N entries were skipped", with no
/// mark that makes it read as a warning — and painted it EVEN with N equal
/// to zero: i.e. it announced an incomplete listing that was complete,
/// spending the only signal there is for when something is really missing.
#[tokio::test]
async fn the_skipped_notice_stays_silent_at_zero_and_is_marked_above_it() {
    for (skipped, expects_notice) in [(None, false), (Some(0), false), (Some(2), true)] {
        let mut f = Fake::default();
        f.tree.clone_from(&fake_tree().tree);
        f.skipped = skipped;
        let (_h, snap) = host_tree(Arc::new(f)).await;
        let note = &listing_of(&snap, 1).skipped_note;

        assert_eq!(
            !note.is_empty(),
            expects_notice,
            "with {skipped:?} skipped the note was {note:?}"
        );
        if expects_notice {
            assert!(
                note.contains('⚠'),
                "a warning with no mark reads as a plain counter: {note:?}"
            );
            assert!(note.contains('2'), "{note:?}");
        }
    }
}

/// And the header says the other three things only the terminal used to say.
///
/// All three under the same rule: a listing that shows less than there is —
/// or does not show what there is — is never silent. The NAMES one was the
/// most costly: the window transcribed with another encoding and said so
/// nowhere except the toggle's message, which the next key carries away.
#[tokio::test]
async fn the_header_says_names_are_reinterpreted_and_how_much_is_marked() {
    let (h, snap) = host_tree(fake_tree()).await;
    let mut sub = h.subscribe();
    let before = listing_of(&snap, 1);
    assert_eq!(
        before.names_note, "",
        "with nothing reinterpreted it says nothing"
    );
    assert_eq!(
        before.marked_note, "",
        "whoever marks nothing gains no noise"
    );

    run_by_palette(&h, &mut sub, "pane.names-encoding").await;
    let with_names = snapshot_until(&h, &mut sub, "the header with the encoding", |s| {
        let b = listing_of(s, 1);
        (!b.names_note.is_empty()).then(|| b.names_note.clone())
    })
    .await;
    assert!(
        !with_names.contains("status-names"),
        "translated, not the key: {with_names}"
    );

    mark_all(&h, &mut sub, 1).await;
    let marked = snapshot_until(&h, &mut sub, "the header with what is marked", |s| {
        let b = listing_of(s, 1);
        (!b.marked_note.is_empty()).then(|| b.marked_note.clone())
    })
    .await;
    assert!(
        !marked.contains("status-marked"),
        "translated, not the key: {marked}"
    );
}

/// A search that FAILED does not read as one that finished with no hits.
///
/// The host used to mark any terminal state as "no longer alive" and paint
/// `search-status-done`, so a search that broke on the second directory and
/// another that walked the whole tree said the same thing: "0 hits". That is
/// not an interface imprecision — it is a false claim about the disk, and
/// whoever reads it stops searching.
#[tokio::test]
async fn a_failed_search_says_so_and_does_not_fake_zero_hits() {
    let mut f = Fake::default();
    f.tree.clone_from(&fake_tree().tree);
    f.search_outcome = Some(norte_proto::TaskState::Failed {
        error: norte_proto::Error::PermissionDenied,
    });
    let (h, _snap) = host_tree(Arc::new(f)).await;
    let mut sub = h.subscribe();

    let _ = search(&h, &mut sub, "*.txt").await;
    let view = snapshot_until(&h, &mut sub, "the search with its outcome", |s| {
        s.search.clone().filter(|b| !b.running)
    })
    .await;

    let zero_hits = norte_i18n::ta_in(norte_i18n::Lang::Es, "search-status-done", &[("n", "0")]);
    assert_ne!(
        view.status, zero_hits,
        "a broken search is NOT a search with no results"
    );
    assert!(
        view.status
            .contains(&norte_frontend::error::error_category_in(
                norte_i18n::Lang::Es,
                &norte_proto::Error::PermissionDenied
            )),
        "and it says WHY it broke: {}",
        view.status
    );
}

/// And one that did not even get to be QUEUED stops saying it is searching.
///
/// The other path, and the one with no test: there is no Task there, so
/// there is no progress to carry the outcome. The view used to stay at
/// "searching…" forever while the error went through the bar and the next
/// key carried it away.
#[tokio::test]
async fn a_search_that_never_gets_queued_stops_saying_it_is_searching() {
    let mut f = Fake::default();
    f.tree.clone_from(&fake_tree().tree);
    f.search_error = Some(norte_proto::Error::ProviderUnavailable { retryable: false });
    let (h, _snap) = host_tree(Arc::new(f)).await;
    let mut sub = h.subscribe();

    let _ = search(&h, &mut sub, "*.txt").await;
    let view = snapshot_until(&h, &mut sub, "the search that never started", |s| {
        s.search.clone().filter(|b| !b.running)
    })
    .await;

    assert!(
        view.status
            .contains(&norte_frontend::error::error_category_in(
                norte_i18n::Lang::Es,
                &norte_proto::Error::ProviderUnavailable { retryable: false }
            )),
        "it says why it never started, and persistently: {}",
        view.status
    );
}

/// And one the reader CANCELLED does not either: what was found holds, what
/// is missing was never looked at.
#[tokio::test]
async fn a_cancelled_search_does_not_read_as_finished() {
    let mut f = Fake::default();
    f.tree.clone_from(&fake_tree().tree);
    f.search_outcome = Some(norte_proto::TaskState::Cancelled);
    let (h, _snap) = host_tree(Arc::new(f)).await;
    let mut sub = h.subscribe();

    let _ = search(&h, &mut sub, "*.txt").await;
    let view = snapshot_until(&h, &mut sub, "the cancelled search", |s| {
        s.search.clone().filter(|b| !b.running)
    })
    .await;

    assert_eq!(
        view.status,
        norte_i18n::ta_in(
            norte_i18n::Lang::Es,
            "search-status-cancelled",
            &[("n", &view.rows.len().to_string())]
        ),
        "cancelled has its own phrase, distinct from the terminal one"
    );
}

/// Launches the `pattern` search through the prompt and returns its first
/// view.
pub(super) async fn search(
    h: &UiHost,
    sub: &mut norte_ui_host::UiSubscription,
    pattern: &str,
) -> norte_ui_host::dto::SearchView {
    by_palette(h, sub, "pane.search").await;
    h.dispatch(UiAction::Resync).await.expect("host alive");
    let snap = next_snapshot(sub).await;
    // Search's is a FORM since bridge 91: it is located by its fields, not by
    // a single-box dialog's `input` — which is still what semantic search's
    // is.
    let dialog = snap
        .dialogs
        .iter()
        .find(|d| !d.fields.is_empty())
        .expect("the search prompt asks for a pattern");
    h.dispatch(UiAction::DialogField {
        id: dialog.id,
        field: "name".to_owned(),
        value: norte_ui_host::action::DialogFieldValue::Text {
            text: pattern.to_owned(),
        },
    })
    .await
    .expect("host alive");
    h.dispatch(UiAction::Dialog {
        id: dialog.id,
        choice: "confirm".to_owned(),
        secret: None,
    })
    .await
    .expect("host alive");
    next_search(sub).await.expect("the view opens")
}

/// Closing a search with NO hits still cancels it.
///
/// The search used to be named by its first batch, and the core does NOT
/// send empty batches (`norte-core/src/search.rs`: `if batch.is_empty() {
/// return FlushOutcome::Continue }`). So over a tree with no matches the id
/// never arrived, `esc` had nothing to cancel, and the daemon kept walking
/// the whole subtree for a surface already closed. Cancellation existed and
/// was unreachable: rule 3 broken from the UI side.
#[tokio::test]
async fn closing_a_search_with_no_hits_cancels_it_anyway() {
    let backend = tree_with_findings("*.txt", &["mem:///casa/notas.txt"]);
    let (h, _snap) = host_tree(Arc::clone(&backend)).await;
    let mut sub = h.subscribe();

    let v = search(&h, &mut sub, "*.zzz").await;
    assert_eq!(v.query, "*.zzz");
    assert!(v.rows.is_empty(), "there is nothing to find");

    h.dispatch(press("Escape")).await.expect("host alive");
    h.dispatch(UiAction::Resync).await.expect("host alive");
    assert!(
        next_snapshot(&mut sub).await.search.is_none(),
        "the view closes"
    );
    assert_eq!(
        backend.cancellations.load(Ordering::SeqCst),
        1,
        "and the Task gets cancelled EVEN THOUGH not one batch arrived: it \
         is the only thing that stops the daemon"
    );
}

/// Waits until the fake has seen `n` search cancellations.
async fn cancellations_reach(backend: &Fake, n: usize) {
    for _ in 0..200 {
        if backend.cancellations.load(Ordering::SeqCst) >= n {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    // A little more, so an EXTRA cancellation would also show.
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert_eq!(backend.cancellations.load(Ordering::SeqCst), n);
}

/// Letting go of a search before the daemon has acknowledged it still
/// cancels it, as soon as it lands (`abandoned`): the forwarder is the only
/// one who knows the id by then.
#[tokio::test]
async fn closing_a_search_before_the_id_is_known_still_cancels() {
    let backend = tree_with_findings("*.txt", &["mem:///casa/notas.txt"]);
    let gate = Arc::new(tokio::sync::Notify::new());
    *backend.search_ack_gate.lock().expect("gate mutex") = Some(Arc::clone(&gate));
    let (h, _snap) = host_tree(Arc::clone(&backend)).await;
    let mut sub = h.subscribe();

    let _ = search(&h, &mut sub, "*.txt").await;
    h.dispatch(press("Escape")).await.expect("host alive");
    assert_eq!(
        backend.cancellations.load(Ordering::SeqCst),
        0,
        "the first search has not been acknowledged yet"
    );
    gate.notify_one();
    cancellations_reach(&backend, 1).await;
}

/// A search launched over an open one CANCELS the one it replaces: the
/// daemon stops walking, not only the epoch stops listening.
///
/// The keys cannot do it — the open view keeps them — but the menu bar
/// can: `Find › Search` opens the dialog over the view.
#[tokio::test]
async fn a_search_launched_over_an_open_one_cancels_it() {
    let backend = tree_with_findings("*.txt", &["mem:///casa/notas.txt"]);
    let (h, _snap) = host_tree(Arc::clone(&backend)).await;
    let mut sub = h.subscribe();

    let _ = search(&h, &mut sub, "*.txt").await;
    // The first one's Task is known: its row is on the board, and the
    // forwarder named it to the view right behind it.
    snapshot_until(&h, &mut sub, "the first search on the board", |s| {
        s.tasks.iter().any(|t| t.kind == "search").then_some(())
    })
    .await;
    assert_eq!(backend.cancellations.load(Ordering::SeqCst), 0);

    let (menu, row) = norte_frontend::menu::MENUS
        .iter()
        .enumerate()
        .find_map(|(m, menu)| {
            menu.items()
                .position(|c| c == "pane.search")
                .map(|r| (m, r))
        })
        .expect("the menu bar offers the search");
    h.dispatch(UiAction::MenuOpen {
        menu: u32::try_from(menu).expect("fits"),
    })
    .await
    .expect("host alive");
    h.dispatch(UiAction::MenuActivateRow {
        row: u32::try_from(row).expect("fits"),
    })
    .await
    .expect("host alive");
    h.dispatch(UiAction::Resync).await.expect("host alive");
    let snap = next_snapshot(&mut sub).await;
    assert!(snap.search.is_some(), "the first view is still open");
    let dialog = snap
        .dialogs
        .iter()
        .find(|d| !d.fields.is_empty())
        .expect("the search prompt opened over the view");
    h.dispatch(UiAction::DialogField {
        id: dialog.id,
        field: "name".to_owned(),
        value: norte_ui_host::action::DialogFieldValue::Text {
            text: "*.md".to_owned(),
        },
    })
    .await
    .expect("host alive");
    h.dispatch(UiAction::Dialog {
        id: dialog.id,
        choice: "confirm".to_owned(),
        secret: None,
    })
    .await
    .expect("host alive");
    assert_eq!(
        backend.cancellations.load(Ordering::SeqCst),
        1,
        "the replaced search's Task is cancelled as the new one launches"
    );
}

/// A stray batch from the PREVIOUS search does not fill the new one's list.
///
/// The old search's forwarder is not aborted — its `tokio::spawn` keeps no
/// handle — so it can keep spitting out batches after `esc`. With the search
/// being named by its first batch, whichever arrived first christened it:
/// the PREVIOUS search's hits filled the list labelled with the NEW query,
/// and `enter` navigated to a file matching the old pattern.
#[tokio::test]
async fn a_batch_from_the_previous_search_does_not_fill_the_new_one() {
    let backend = tree_with_findings("*.txt", &["mem:///casa/notas.txt"]);
    let (h, _snap) = host_tree(Arc::clone(&backend)).await;
    let mut sub = h.subscribe();

    // The first finds something; it is closed before looking at it.
    let _ = search(&h, &mut sub, "*.txt").await;
    h.dispatch(press("Escape")).await.expect("host alive");

    // The second finds nothing.
    let v = search(&h, &mut sub, "*.zzz").await;
    assert_eq!(v.query, "*.zzz");

    // And it keeps finding nothing no matter how much the mailbox is
    // drained: whatever is left of the first is not its own.
    for _ in 0..20 {
        h.dispatch(UiAction::Resync).await.expect("host alive");
        let snap = next_snapshot(&mut sub).await;
        let Some(s) = snap.search else { continue };
        assert!(
            s.rows.is_empty(),
            "a `*.txt` batch cannot show up under `*.zzz`: {:?}",
            s.rows
        );
    }
}

/// A modal dialog keeps the keyboard.
///
/// `key_of_an_overlay` routed nine surfaces and NOT the dialog, which is
/// the only one with a real `aria-modal`, so keys fell to the listing
/// UNDERNEATH: with a name prompt open, `Backspace` navigated to the parent
/// and `Enter` entered the directory under the cursor instead of confirming.
/// It is the surface where a file name's bytes get approved, and the one
/// that in phase 5 will ask before deleting.
#[tokio::test]
async fn a_dialog_keeps_the_keyboard() {
    let backend = tree_with_findings("*.txt", &["mem:///casa/notas.txt"]);
    let (h, _snap) = host_tree(Arc::clone(&backend)).await;
    let mut sub = h.subscribe();

    // The cursor is put on a DIRECTORY, which is what `Enter` would open.
    h.dispatch(UiAction::Resync).await.expect("host alive");
    let before = next_snapshot(&mut sub).await;
    let SlotView::Browser(b0) = &before.slots[0] else {
        panic!("the first slot is a listing");
    };
    let where_ = b0.path_display.clone();

    by_palette(&h, &mut sub, "pane.search").await;
    h.dispatch(UiAction::Resync).await.expect("host alive");
    let snap = next_snapshot(&mut sub).await;
    let dialog = snap
        .dialogs
        .iter()
        .find(|d| !d.fields.is_empty())
        .expect("the prompt asks for a pattern")
        .clone();

    // Navigation keys do NOT reach the listing underneath.
    for k in ["Backspace", "ArrowDown", "Home"] {
        h.dispatch(press(k)).await.expect("host alive");
    }
    h.dispatch(UiAction::Resync).await.expect("host alive");
    let during = next_snapshot(&mut sub).await;
    let SlotView::Browser(b1) = &during.slots[0] else {
        panic!("the first slot is a listing");
    };
    assert_eq!(
        b1.path_display, where_,
        "the panel underneath has not moved: the modal keeps the keys"
    );
    assert!(
        during.dialogs.iter().any(|d| d.id == dialog.id),
        "and the dialog is still open"
    );

    // `Enter` CONFIRMS the dialog, it does not open the directory under the
    // cursor.
    h.dispatch(UiAction::DialogField {
        id: dialog.id,
        field: "name".to_owned(),
        value: norte_ui_host::action::DialogFieldValue::Text {
            text: "*.txt".to_owned(),
        },
    })
    .await
    .expect("host alive");
    h.dispatch(press("Enter")).await.expect("host alive");
    let v = next_search(&mut sub)
        .await
        .expect("confirming with the keyboard launches the search");
    assert_eq!(v.query, "*.txt");
}

/// `Escape` cancels the topmost dialog, and only the dialog.
#[tokio::test]
async fn escape_cancels_the_topmost_dialog() {
    let backend = tree_with_findings("*.txt", &[]);
    let (h, _snap) = host_tree(Arc::clone(&backend)).await;
    let mut sub = h.subscribe();

    by_palette(&h, &mut sub, "pane.search").await;
    h.dispatch(UiAction::Resync).await.expect("host alive");
    assert!(
        next_snapshot(&mut sub)
            .await
            .dialogs
            .iter()
            .any(|d| !d.fields.is_empty()),
        "the prompt opens"
    );
    h.dispatch(press("Escape")).await.expect("host alive");
    h.dispatch(UiAction::Resync).await.expect("host alive");
    let snap = next_snapshot(&mut sub).await;
    assert!(snap.dialogs.is_empty(), "and `esc` closes it");
    assert!(
        snap.search.is_none(),
        "with nothing launched: cancelling is cancelling"
    );
}

/// Going to a result navigates to its DIRECTORY and leaves the cursor on top
/// of it, with no path reconstruction.
#[tokio::test]
async fn going_to_a_result_navigates_and_leaves_the_cursor_on_it() {
    let mut f = Fake::default();
    f.put("mem:///casa", vec![(b"docs".to_vec(), true)]);
    f.put(
        "mem:///casa/docs",
        vec![(b"a.md".to_vec(), false), (b"hallado.md".to_vec(), false)],
    );
    f.findings = [(
        "hallado*".to_owned(),
        vec![norte_proto::VPath::parse("mem:///casa/docs/hallado.md").expect("vpath")],
    )]
    .into_iter()
    .collect();
    let (h, _snap) = host_tree(Arc::new(f)).await;
    let mut sub = h.subscribe();

    by_palette(&h, &mut sub, "pane.search").await;
    h.dispatch(UiAction::Resync).await.expect("host alive");
    let snap = next_snapshot(&mut sub).await;
    let dialog = snap
        .dialogs
        .iter()
        .find(|d| !d.fields.is_empty())
        .expect("the prompt is there");
    h.dispatch(UiAction::DialogField {
        id: dialog.id,
        field: "name".to_owned(),
        value: norte_ui_host::action::DialogFieldValue::Text {
            text: "hallado*".to_owned(),
        },
    })
    .await
    .expect("host alive");
    h.dispatch(UiAction::Dialog {
        id: dialog.id,
        choice: "confirm".to_owned(),
        secret: None,
    })
    .await
    .expect("host alive");
    for _ in 0..20 {
        let Some(v) = next_search(&mut sub).await else {
            continue;
        };
        if !v.rows.is_empty() {
            break;
        }
    }

    h.dispatch(UiAction::SearchActivateRow { row: 0 })
        .await
        .expect("host alive");
    let mut arrived = false;
    for _ in 0..20 {
        h.dispatch(UiAction::Resync).await.expect("host alive");
        let snap = next_snapshot(&mut sub).await;
        if listing(&snap).path_display.contains("docs") {
            assert!(snap.search.is_none(), "the search closes on going");
            let under_cursor = listing(&snap)
                .rows
                .iter()
                .find(|r| Some(r.key) == listing(&snap).cursor)
                .map(|r| r.display_name.clone());
            assert_eq!(
                under_cursor.as_deref(),
                Some("hallado.md"),
                "and the cursor ends up ON the hit, matched byte for byte"
            );
            arrived = true;
            break;
        }
    }
    assert!(arrived, "the panel navigated to the hit's directory");
}

/// An empty pattern launches nothing and says so: it would match the whole
/// tree.
#[tokio::test]
async fn an_empty_pattern_launches_nothing() {
    let backend = tree_with_findings("*", &[]);
    let (h, _snap) = host_tree(Arc::clone(&backend)).await;
    let mut sub = h.subscribe();
    by_palette(&h, &mut sub, "pane.search").await;
    h.dispatch(UiAction::Resync).await.expect("host alive");
    let snap = next_snapshot(&mut sub).await;
    let dialog = snap
        .dialogs
        .iter()
        .find(|d| !d.fields.is_empty())
        .expect("the prompt is there");
    h.dispatch(UiAction::Dialog {
        id: dialog.id,
        choice: "confirm".to_owned(),
        secret: None,
    })
    .await
    .expect("host alive");
    h.dispatch(UiAction::Resync).await.expect("host alive");
    let after = next_snapshot(&mut sub).await;
    assert!(after.search.is_none(), "no search was opened");
    assert!(
        backend.searches.lock().expect("mutex").is_empty(),
        "and nothing reached the wire"
    );
}

/// **The window's filters reach the wire** (bridge 91).
///
/// This was the gap: the terminal has offered seven fields and four switches
/// since protocol 0.81.0 and this window sent a name glob and nothing else.
/// A filter that does not apply does not look like a missing feature — it
/// looks like a search that found more things.
///
/// Checked against what REACHED THE WIRE and not against the view: what has
/// to be shown is that the form turns into parameters, not that it paints
/// nicely.
#[tokio::test]
async fn the_forms_filters_reach_the_wire() {
    use norte_ui_host::action::DialogFieldValue as Value;

    let backend = tree_with_findings("*", &[]);
    let (h, _snap) = host_tree(Arc::clone(&backend)).await;
    let mut sub = h.subscribe();
    by_palette(&h, &mut sub, "pane.search").await;
    h.dispatch(UiAction::Resync).await.expect("host alive");
    let snap = next_snapshot(&mut sub).await;
    let dialog = snap
        .dialogs
        .iter()
        .find(|d| !d.fields.is_empty())
        .expect("the search prompt is a form");

    // The seven fields and the five controls, with their stable ids.
    let ids: Vec<&str> = dialog.fields.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "name",
            "content",
            "exclude",
            "min-size",
            "max-size",
            "days",
            "encoding",
            "regex",
            "case",
            "whole-word",
            "recursive",
            "kinds",
        ],
        "the fields travel in the order they are painted"
    );

    // A FILTER alone is already a search: "everything heavier than a
    // megabyte" needs no name at all.
    h.dispatch(UiAction::DialogField {
        id: dialog.id,
        field: "min-size".to_owned(),
        value: Value::Text {
            text: "1M".to_owned(),
        },
    })
    .await
    .expect("host alive");
    // And a switch does not send its target state: it says it was TOUCHED.
    h.dispatch(UiAction::DialogField {
        id: dialog.id,
        field: "recursive".to_owned(),
        value: Value::Toggled,
    })
    .await
    .expect("host alive");
    h.dispatch(UiAction::Dialog {
        id: dialog.id,
        choice: "confirm".to_owned(),
        secret: None,
    })
    .await
    .expect("host alive");

    let requested = backend.params_search.lock().expect("mutex").clone();
    let params = requested.first().expect("the search reached the wire");
    assert_eq!(params.min_size, Some(1024 * 1024), "\"1M\" is bytes");
    assert!(
        !params.recursive,
        "the subfolders switch got turned off: {params:?}"
    );
    assert!(
        params.name_glob.is_none() && params.name_regex.is_none(),
        "and no name, because none was typed"
    );
}

/// **An unreadable field does NOT close the form.**
///
/// Validation lives before popping the dialog off the stack, and not inside
/// what runs afterward: there the form is already gone, and a badly written
/// `1 gigabyte` used to take down all twelve controls while the notice
/// pointed at a field that no longer existed — advice that cannot be
/// followed.
#[tokio::test]
async fn an_unreadable_field_does_not_take_down_the_form() {
    use norte_ui_host::action::DialogFieldValue as Value;

    let backend = tree_with_findings("*", &[]);
    let (h, _snap) = host_tree(Arc::clone(&backend)).await;
    let mut sub = h.subscribe();
    by_palette(&h, &mut sub, "pane.search").await;
    h.dispatch(UiAction::Resync).await.expect("host alive");
    let snap = next_snapshot(&mut sub).await;
    let dialog = snap
        .dialogs
        .iter()
        .find(|d| !d.fields.is_empty())
        .expect("the search prompt is a form");

    for (field, text) in [("name", "*.rs"), ("min-size", "1 gigabyte")] {
        h.dispatch(UiAction::DialogField {
            id: dialog.id,
            field: field.to_owned(),
            value: Value::Text {
                text: text.to_owned(),
            },
        })
        .await
        .expect("host alive");
    }

    let ack = h
        .dispatch(UiAction::Dialog {
            id: dialog.id,
            choice: "confirm".to_owned(),
            secret: None,
        })
        .await
        .expect("host alive");
    assert!(
        matches!(&ack, ActionAck::Unavailable { reason_key } if reason_key == "search-bad-field"),
        "it refuses naming the reason: {ack:?}"
    );

    h.dispatch(UiAction::Resync).await.expect("host alive");
    let after = next_snapshot(&mut sub).await;
    let still = after
        .dialogs
        .iter()
        .find(|d| d.id == dialog.id)
        .expect("the form is still open");
    let value = |id: &str| {
        still
            .fields
            .iter()
            .find(|f| f.id == id)
            .map(|f| f.value.clone())
            .unwrap_or_default()
    };
    assert_eq!(value("name"), "*.rs", "and what was typed was not lost");
    assert_eq!(value("min-size"), "1 gigabyte");
    assert!(
        backend.searches.lock().expect("mutex").is_empty(),
        "and nothing reached the wire"
    );
}

/// The class cycle goes and comes back, and what reaches the wire is its
/// class.
#[tokio::test]
async fn the_class_cycle_sends_the_class_to_the_wire() {
    use norte_ui_host::action::DialogFieldValue as Value;

    let backend = tree_with_findings("*", &[]);
    let (h, _snap) = host_tree(Arc::clone(&backend)).await;
    let mut sub = h.subscribe();
    by_palette(&h, &mut sub, "pane.search").await;
    h.dispatch(UiAction::Resync).await.expect("host alive");
    let snap = next_snapshot(&mut sub).await;
    let dialog = snap
        .dialogs
        .iter()
        .find(|d| !d.fields.is_empty())
        .expect("the search prompt is a form");

    // One turn of the cycle: "anything" → "files".
    h.dispatch(UiAction::DialogField {
        id: dialog.id,
        field: "kinds".to_owned(),
        value: Value::Cycled,
    })
    .await
    .expect("host alive");
    h.dispatch(UiAction::Dialog {
        id: dialog.id,
        choice: "confirm".to_owned(),
        secret: None,
    })
    .await
    .expect("host alive");

    let requested = backend.params_search.lock().expect("mutex").clone();
    let params = requested.first().expect("the search reached the wire");
    assert_eq!(
        params.kinds,
        vec![norte_proto::EntryKind::File],
        "the cycle left \"files\", and a single class is already a criterion"
    );
}

/// A field this form does not have is refused NAMING IT, and it is not
/// answered "resync": the dialog is open and is the same one, so saying it
/// is stale would hide the renderer's bug.
#[tokio::test]
async fn a_field_that_does_not_exist_is_refused_without_faking_a_stale_modal() {
    use norte_ui_host::action::DialogFieldValue as Value;

    let backend = tree_with_findings("*", &[]);
    let (h, _snap) = host_tree(Arc::clone(&backend)).await;
    let mut sub = h.subscribe();
    by_palette(&h, &mut sub, "pane.search").await;
    h.dispatch(UiAction::Resync).await.expect("host alive");
    let snap = next_snapshot(&mut sub).await;
    let dialog = snap
        .dialogs
        .iter()
        .find(|d| !d.fields.is_empty())
        .expect("the search prompt is a form");

    let ack = h
        .dispatch(UiAction::DialogField {
            id: dialog.id,
            field: "no-existe".to_owned(),
            value: Value::Text {
                text: "x".to_owned(),
            },
        })
        .await
        .expect("host alive");
    assert!(
        matches!(&ack, ActionAck::Unavailable { reason_key } if reason_key == "host-unknown-field"),
        "{ack:?}"
    );

    // And a switch receives no text nor is a text field "toggled".
    let ack = h
        .dispatch(UiAction::DialogField {
            id: dialog.id,
            field: "name".to_owned(),
            value: Value::Toggled,
        })
        .await
        .expect("host alive");
    assert!(
        matches!(&ack, ActionAck::Unavailable { reason_key } if reason_key == "host-unknown-field"),
        "each control answers its own: {ack:?}"
    );
}

/// A hostile name reaches the results masked and MARKED.
#[tokio::test]
async fn a_hostile_hit_is_marked() {
    let hostile = "mem:///casa/ca%CC%81f%C3%A9%E2%80%AE.txt";
    let backend = tree_with_findings("*", &[hostile]);
    let (h, _snap) = host_tree(Arc::clone(&backend)).await;
    let mut sub = h.subscribe();
    by_palette(&h, &mut sub, "pane.search").await;
    h.dispatch(UiAction::Resync).await.expect("host alive");
    let snap = next_snapshot(&mut sub).await;
    let dialog = snap
        .dialogs
        .iter()
        .find(|d| !d.fields.is_empty())
        .expect("the prompt is there");
    h.dispatch(UiAction::DialogField {
        id: dialog.id,
        field: "name".to_owned(),
        value: norte_ui_host::action::DialogFieldValue::Text {
            text: "*".to_owned(),
        },
    })
    .await
    .expect("host alive");
    h.dispatch(UiAction::Dialog {
        id: dialog.id,
        choice: "confirm".to_owned(),
        secret: None,
    })
    .await
    .expect("host alive");
    for _ in 0..20 {
        let Some(v) = next_search(&mut sub).await else {
            continue;
        };
        if let Some(row) = v.rows.first() {
            assert!(
                !row.name.contains('\u{202e}'),
                "a bidi override crossed over raw: {:?}",
                row.name
            );
            assert!(row.hostile, "and it is MARKED: {row:?}");
            return;
        }
    }
    panic!("the hits never arrived");
}

// ---------------------------------------------------------------------------
// Semantic search (task 6.1).
// ---------------------------------------------------------------------------

/// The window asks the index by MEANING, and what comes back is navigated
/// like any other hit.
///
/// The catalogue bound `pane.semantic-search` from the keymap and the host
/// answered `NotHere`: the capability existed in the daemon and in the TUI,
/// and here there was no way to request it.
#[tokio::test]
async fn the_window_searches_by_meaning() {
    let fake = tree_as_fake();
    *fake.semantic.lock().expect("semantics") = Some(vec![
        norte_proto::methods::SemanticHit {
            path: VPath::parse("mem:///casa/docs/a.md").expect("vpath"),
            score: 0.91,
        },
        norte_proto::methods::SemanticHit {
            path: VPath::parse("mem:///casa/notas.txt").expect("vpath"),
            score: 0.42,
        },
    ]);
    let backend = Arc::new(fake);
    let (h, _snap) = host_tree(Arc::clone(&backend)).await;
    let mut sub = h.subscribe();

    run_by_palette(&h, &mut sub, "pane.semantic-search").await;
    let id = next_dialogs(&mut sub).await[0].id;
    h.dispatch(UiAction::DialogInput {
        id,
        text: "invoices from last year".to_owned(),
    })
    .await
    .expect("host alive");
    h.dispatch(UiAction::Dialog {
        id,
        choice: "confirm".to_owned(),
        secret: None,
    })
    .await
    .expect("host alive");

    // The view opens ALREADY, empty and running; hits arrive afterward.
    let mut view = next_search(&mut sub).await.expect("the search opens");
    for _ in 0..20 {
        if !view.rows.is_empty() {
            break;
        }
        view = next_search(&mut sub).await.expect("still open");
    }
    assert!(view.semantic, "the view says this is semantic");
    assert_eq!(view.rows.len(), 2);
    assert_eq!(view.rows[0].name, "a.md");
    // The score is SHOWN: without it, two hits at 0.91 and 0.42 read as
    // equally good and the order looks arbitrary.
    assert!(view.rows[0].score.is_some_and(|s| s > 0.9));
    let requested = backend
        .semanticas_requested
        .lock()
        .expect("requested")
        .clone();
    assert_eq!(requested.len(), 1);
    assert_eq!(requested[0].0, "invoices from last year");
    assert!(
        requested[0].1 <= norte_proto::methods::INDEX_SEMANTIC_MAX_K,
        "k is clamped to what the daemon accepts: {}",
        requested[0].1
    );
}

/// With no index, it SAYS what is missing and how to fix it.
///
/// `NotFound` here is not "no results": it is "this root has no rows in the
/// index", and confusing it with an empty search leaves the reader believing
/// there is nothing like what they searched for.
#[tokio::test]
async fn a_semantic_search_with_no_index_says_it_needs_building() {
    let fake = tree_as_fake();
    // With no `semantic`: the fake answers `NotFound`.
    let (h, _snap) = host_tree(Arc::new(fake)).await;
    let mut sub = h.subscribe();

    run_by_palette(&h, &mut sub, "pane.semantic-search").await;
    let id = next_dialogs(&mut sub).await[0].id;
    h.dispatch(UiAction::DialogInput {
        id,
        text: "lo que sea".to_owned(),
    })
    .await
    .expect("host alive");
    h.dispatch(UiAction::Dialog {
        id,
        choice: "confirm".to_owned(),
        secret: None,
    })
    .await
    .expect("host alive");

    for _ in 0..40 {
        if next_notice(&mut sub).await == "msg-semantic-no-index" {
            return;
        }
    }
    panic!("nobody said the index needs building");
}

/// An EMPTY query does not leave the process.
#[tokio::test]
async fn an_empty_semantic_query_is_not_sent() {
    let fake = tree_as_fake();
    let backend = Arc::new(fake);
    let (h, _snap) = host_tree(Arc::clone(&backend)).await;
    let mut sub = h.subscribe();
    run_by_palette(&h, &mut sub, "pane.semantic-search").await;
    let id = next_dialogs(&mut sub).await[0].id;
    h.dispatch(UiAction::Dialog {
        id,
        choice: "confirm".to_owned(),
        secret: None,
    })
    .await
    .expect("host alive");
    settle().await;
    assert!(
        backend
            .semanticas_requested
            .lock()
            .expect("requested")
            .is_empty()
    );
}

/// An empty AI instruction leaves the field IN FRONT, like its twin.
///
/// The terminal leaves the modal open with the error underneath. The window
/// had already swallowed the dialog and put the message on the bar: a "write
/// an instruction" over a screen with nowhere to write it is not a refusal,
/// it is a dead end. Semantic search — the same case, three files over — had
/// already been fixed this way.
#[tokio::test]
async fn an_empty_ai_instruction_returns_the_field() {
    let backend = Arc::new(tree_as_fake());
    let (h, _snap) = host_tree(Arc::clone(&backend)).await;
    let mut sub = h.subscribe();
    run_by_palette(&h, &mut sub, "pane.ai-rename").await;
    let id = next_dialogs(&mut sub).await[0].id;
    h.dispatch(UiAction::Dialog {
        id,
        choice: "confirm".to_owned(),
        secret: None,
    })
    .await
    .expect("host alive");
    settle().await;

    let snap = snapshot(&h, &mut sub).await;
    assert!(
        snap.dialogs.iter().any(|d| d.input.is_some()),
        "the field comes back: {:?}",
        snap.dialogs
    );
    assert!(
        backend.instructions.lock().expect("requested").is_empty(),
        "and nothing goes out to the AI provider"
    );
}

/// In READ ONLY it is not even asked: the query leaves the process toward the
/// AI provider, same as the rename plan.
#[tokio::test]
async fn in_read_only_there_is_no_semantic_search() {
    let fake = tree_as_fake();
    let backend = Arc::new(fake);
    let (h, _snap) = UiHost::start(UiHostOptions {
        backend: Arc::clone(&backend) as Arc<dyn norte_ui_host::backend::HostBackend>,
        initial_dir: dir(),
        initial_dir_requested: false,
        attach: false,
        locale: "es".to_owned(),
        keymap: norte_ui_host::keys::keymap_de_preset_con(
            "orthodox",
            norte_ui_host::commands::Effects::SoloRead,
        )
        .expect("preset"),
        keymap_viewer: norte_ui_host::keys::keymap_visor_de_preset("orthodox").expect("preset"),
        keymap_dialog: norte_ui_host::keys::preset_dialog_keymap("orthodox").expect("preset"),
        layout: norte_frontend::layout::presets::tree("simple").expect("layout"),
        viewport: (120, 40),
        settings: test_settings(),
        paths: norte_ui_host::settings::HostPaths::default(),
        theme: norte_ui_host::pickers::HostTheme::default(),
        user_layouts: Vec::new(),
        profile: None,
        columns: norte_ui_host::default_columns(),
        effects: norte_ui_host::commands::Effects::SoloRead,
        log_ring: None,
    })
    .await
    .expect("starts");

    let mut sub = h.subscribe();
    h.dispatch(key_mod("p", true, false))
        .await
        .expect("host alive");
    let g = next_goto(&mut sub).await.expect("the box opens");
    // Looked up by label, which is what the reader sees.
    let label =
        norte_frontend::whichkey::command_label("pane.semantic-search", norte_i18n::Lang::Es);
    let texts = goto_texts(&g);
    assert!(
        !texts.contains(&label),
        "a window with no effects does not offer asking a model: {texts:?}"
    );
    assert!(
        backend
            .semanticas_requested
            .lock()
            .expect("requested")
            .is_empty()
    );
}

/// Runs a command through the PALETTE, which is the way to reach whatever no
/// preset binds (semantic search is one).
pub(super) async fn run_by_palette(
    h: &UiHost,
    sub: &mut norte_ui_host::controller::UiSubscription,
    command: &str,
) {
    let ack = execute_via_palette_ack(h, sub, command).await;
    assert!(
        matches!(ack, ActionAck::Applied { .. }),
        "the palette could not run `{command}`: {ack:?}"
    );
}

/// Throws away everything the host has already published and nobody has
/// read.
///
/// It does not wait: what is not there now was not pending. A zero deadline
/// does not work — `recv` needs one turn to see what is already queued — so
/// it is given one millisecond, which is plenty for what is already
/// published and far too little to wait for something that has not happened
/// yet.
pub(super) async fn drain_snapshots(sub: &mut norte_ui_host::controller::UiSubscription) {
    while tokio::time::timeout(std::time::Duration::from_millis(1), sub.recv())
        .await
        .is_ok()
    {}
}

/// Like [`run_by_palette`], but returning the ACK: what is sometimes
/// checked is the refusal.
pub(super) async fn execute_via_palette_ack(
    h: &UiHost,
    sub: &mut norte_ui_host::controller::UiSubscription,
    command: &str,
) -> ActionAck {
    h.dispatch(key_mod("p", true, false))
        .await
        .expect("host alive");
    let _ = next_goto(sub).await;
    for c in command.chars() {
        h.dispatch(press(&c.to_string())).await.expect("host alive");
    }
    for _ in 0..40 {
        // What is PENDING is thrown away before requesting the snapshot.
        // This loop is a stateful walk — it reads the cursor, presses down,
        // reads again — so a stale snapshot makes it count the same step
        // twice and land on the command next to it: this was seen with
        // `pane.edit`, which ended up running `pane.edit-new`, a dialog
        // instead of an effect.
        //
        // Anything that publishes a snapshot on its own triggers it: the
        // answer to an attribute catalogue, a volume, a capability. Throwing
        // them away is correct because the only one that matters is the one
        // after `Resync`, which is by definition the newest.
        drain_snapshots(sub).await;
        h.dispatch(UiAction::Resync).await.expect("host alive");
        let g = next_snapshot(sub)
            .await
            .goto
            .expect("the box is still open");
        assert!(
            !g.lines.is_empty(),
            "`{command}` does not show up in the box with the query `{}`",
            g.query
        );
        // A row's `desc` is the command's id; its `text` is the name.
        let under_cursor = g
            .cursor
            .and_then(|c| usize::try_from(c).ok())
            .and_then(|c| g.lines.get(c));
        if let Some(norte_ui_host::dto::GotoLineView::Row { desc, .. }) = under_cursor
            && desc == command
        {
            return h.dispatch(press("Enter")).await.expect("host alive");
        }
        // `ArrowDown`, not `Down`: the box accepts the browser's name or
        // the project's, lowercase, and `Down` is neither — this helper had
        // been working since phase 2 only when the sought command happened
        // to land FIRST.
        h.dispatch(press("ArrowDown")).await.expect("host alive");
    }
    panic!("`{command}` does not appear among what the filter leaves");
}

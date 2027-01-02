use super::*;

use norte_ui_host::action::WizardSecret;

/// What is in the user layer's `norte.toml`, if it exists.
fn toml_de(root: &std::path::Path) -> Option<String> {
    std::fs::read_to_string(root.join("norte.toml")).ok()
}
use norte_ui_host::dto::WizardView;

// ---------------------------------------------------------------------------
// The first-run welcome in the window (ADR 0209): the same model as the
// terminal's, driven by keys, clicks and buttons; what it writes, what it
// applies at once, and that the API key never travels back to a view.
// ---------------------------------------------------------------------------

// Step positions in `WizardView.steps` (the language step shown).
const LOOK: usize = 2;
const PANELS: usize = 3;
const KEYS: usize = 4;
const ASSISTANT: usize = 5;
const PRIVACY: usize = 6;
const DONE: usize = 7;

/// The position of the step shown. By index, not name: the host's locale
/// decides the names.
fn current(w: &WizardView) -> usize {
    w.steps
        .iter()
        .position(|s| s.state == "current")
        .unwrap_or(usize::MAX)
}

/// A snapshot's welcome, once it shows step `at`.
async fn on_step(h: &UiHost, sub: &mut norte_ui_host::UiSubscription, at: usize) -> WizardView {
    snapshot_until(h, sub, "the welcome on its step", |s| {
        s.wizard.clone().filter(|w| current(w) == at)
    })
    .await
}

/// The Next button, clicked.
async fn next(h: &UiHost) {
    h.dispatch(UiAction::WizardButton {
        button: "next".to_owned(),
    })
    .await
    .expect("host alive");
}

/// Opens the welcome and walks Enter by Enter to Panels.
async fn to_panels(h: &UiHost, sub: &mut norte_ui_host::UiSubscription) {
    h.dispatch(UiAction::WizardOpen).await.expect("host alive");
    for _ in 0..3 {
        h.dispatch(press("Enter")).await.expect("host alive");
    }
    on_step(h, sub, PANELS).await;
}

/// A layout clicked on Panels is written as `[ui] layout` and applied at
/// once; Esc on a later step keeps what was answered so far.
#[tokio::test]
async fn panels_writes_and_applies_the_layout_and_esc_saves_so_far() {
    let root = tempfile::tempdir().expect("temp");
    let (h, snap) = host_with_layers(root.path()).await;
    let before = snap.slots.len();
    let mut sub = h.subscribe();
    to_panels(&h, &mut sub).await;
    // simple, orthodox, krusader, explorer, full.
    h.dispatch(UiAction::WizardActivateRow { row: 4 })
        .await
        .expect("host alive");
    let w = snapshot_until(&h, &mut sub, "the row chosen", |s| {
        s.wizard.clone().filter(|w| w.cursor == 4)
    })
    .await;
    assert_eq!(current(&w), PANELS, "a click chooses; Next goes on");
    next(&h).await;
    on_step(&h, &mut sub, KEYS).await;
    h.dispatch(press("Escape")).await.expect("host alive");
    let written = snapshot_until(&h, &mut sub, "the layout written", |_| {
        toml_de(root.path()).filter(|s| s.contains("layout ="))
    })
    .await;
    assert!(written.contains("layout = \"full\""), "{written}");
    snapshot_until(&h, &mut sub, "the full layout applied", |s| {
        (s.wizard.is_none() && s.slots.len() > before).then_some(())
    })
    .await;
}

/// A click on an answered step goes back to it; one ahead does nothing.
#[tokio::test]
async fn a_click_on_a_done_step_goes_back_and_ahead_does_nothing() {
    let root = tempfile::tempdir().expect("temp");
    let (h, _snap) = host_with_layers(root.path()).await;
    let mut sub = h.subscribe();
    to_panels(&h, &mut sub).await;
    h.dispatch(UiAction::WizardJump { step: DONE as u64 })
        .await
        .expect("host alive");
    let w = snapshot_until(&h, &mut sub, "the welcome", |s| s.wizard.clone()).await;
    assert_eq!(current(&w), PANELS);
    h.dispatch(UiAction::WizardJump { step: LOOK as u64 })
        .await
        .expect("host alive");
    on_step(&h, &mut sub, LOOK).await;
}

/// The key typed into the Assistant step reaches the test and the keyring
/// and never a view; the provider lands in `[ai]` and the key does not.
#[tokio::test]
async fn the_key_never_reaches_a_view_and_the_provider_is_saved() {
    let root = tempfile::tempdir().expect("temp");
    let mut f = Fake::default();
    *f.ai.status.get_mut().expect("lock") = Some(super::settings_ai::empty_status());
    let fake = Arc::new(f);
    let h = super::settings_ai::host_ai(Arc::clone(&fake), root.path()).await;
    let mut sub = h.subscribe();
    to_panels(&h, &mut sub).await;
    // Panels and Keys as they are.
    h.dispatch(press("Enter")).await.expect("host alive");
    h.dispatch(press("Enter")).await.expect("host alive");
    on_step(&h, &mut sub, ASSISTANT).await;
    // Row 0 is "Not now"; row 1 the first provider, whose form Next opens.
    h.dispatch(UiAction::WizardActivateRow { row: 1 })
        .await
        .expect("host alive");
    next(&h).await;
    h.dispatch(UiAction::WizardType {
        secret: WizardSecret("sk-live-NEVERSHOWN".to_owned()),
    })
    .await
    .expect("host alive");
    let w = snapshot_until(&h, &mut sub, "the field typed", |s| {
        s.wizard
            .clone()
            .filter(|w| w.field.as_ref().is_some_and(|f| !f.masked.is_empty()))
    })
    .await;
    let json = serde_json::to_string(&w).expect("json");
    assert!(!json.contains("NEVERSHOWN"), "{json}");
    let tested = |fake: &Fake| {
        fake.ai
            .calls
            .lock()
            .expect("lock")
            .iter()
            .any(|c| c.starts_with("ai_provider_test"))
    };
    assert!(!tested(&fake), "typing does not test");
    h.dispatch(UiAction::WizardButton {
        button: "test".to_owned(),
    })
    .await
    .expect("host alive");
    snapshot_until(&h, &mut sub, "the test ran", |_| {
        tested(&fake).then_some(())
    })
    .await;
    settle().await;
    // Next goes on only if the test's model was picked.
    h.dispatch(press("Enter")).await.expect("host alive");
    on_step(&h, &mut sub, PRIVACY).await;
    h.dispatch(press("Enter")).await.expect("host alive");
    on_step(&h, &mut sub, DONE).await;
    h.dispatch(press("Enter")).await.expect("host alive");
    let written = snapshot_until(&h, &mut sub, "the provider written", |_| {
        toml_de(root.path()).filter(|s| s.contains("[ai.providers."))
    })
    .await;
    assert!(!written.contains("NEVERSHOWN"), "{written}");
    let calls = fake.ai.calls.lock().expect("lock").clone();
    assert!(
        calls.iter().any(|c| c.starts_with("ai_secret_set:")),
        "{calls:?}"
    );
}

/// Enter over the reset question answers no: nothing is touched.
#[tokio::test]
async fn setup_reset_enter_cancels() {
    let root = tempfile::tempdir().expect("temp");
    std::fs::write(root.path().join("norte.toml"), "[ui]\ntheme = \"nord\"\n").expect("w");
    let (h, _snap) = host_with_layers(root.path()).await;
    let mut sub = h.subscribe();
    super::search::run_by_palette(&h, &mut sub, "app.setup-reset").await;
    let d = next_dialogs(&mut sub).await;
    assert_eq!(d.len(), 1);
    h.dispatch(press("Enter")).await.expect("host alive");
    let no_welcome = snapshot_until(&h, &mut sub, "the question gone", |s| {
        s.dialogs.is_empty().then_some(s.wizard.is_none())
    })
    .await;
    assert!(no_welcome);
    settle().await;
    assert!(toml_de(root.path()).expect("file").contains("nord"));
}

/// Approved, the reset backs the file up, keeps the favorites, rereads and
/// opens the welcome on the defaults.
#[tokio::test]
async fn setup_reset_approved_reopens_the_welcome() {
    let root = tempfile::tempdir().expect("temp");
    let before = "[ui]\ntheme = \"nord\"\n\n[[hotlist]]\nname = \"w\"\npath = \"file:///w\"\n";
    std::fs::write(root.path().join("norte.toml"), before).expect("w");
    let (h, _snap) = host_with_layers(root.path()).await;
    let mut sub = h.subscribe();
    super::search::run_by_palette(&h, &mut sub, "app.setup-reset").await;
    let d = next_dialogs(&mut sub).await;
    h.dispatch(UiAction::Dialog {
        id: d[0].id,
        choice: "approve".to_owned(),
        secret: None,
    })
    .await
    .expect("host alive");
    snapshot_until(&h, &mut sub, "the welcome again", |s| s.wizard.clone()).await;
    let now = toml_de(root.path()).expect("file");
    assert!(now.contains("file:///w") && !now.contains("nord"), "{now}");
    let backups = std::fs::read_dir(root.path())
        .expect("dir")
        .filter_map(Result::ok)
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("norte.toml.bak-")
        })
        .count();
    assert_eq!(backups, 1);
}

/// A webview reload sends `wizard_open` again: the welcome stays on its
/// step instead of starting over.
#[tokio::test]
async fn reload_keeps_the_step() {
    let root = tempfile::tempdir().expect("temp");
    let (h, _snap) = host_with_layers(root.path()).await;
    let mut sub = h.subscribe();
    to_panels(&h, &mut sub).await;
    h.dispatch(UiAction::WizardOpen).await.expect("host alive");
    let w = snapshot_until(&h, &mut sub, "the welcome", |s| s.wizard.clone()).await;
    assert_eq!(current(&w), PANELS);
}

/// With the language pinned (`--lang`), the list shows one step fewer: a
/// click sends the index SHOWN, and must land on that step, not on the
/// one at that index of the full list.
#[tokio::test]
async fn a_click_on_a_step_with_the_language_pinned_lands_on_it() {
    norte_i18n::start(Some(norte_i18n::Lang::Es), None);
    let root = tempfile::tempdir().expect("temp");
    let (h, _snap) = host_with_layers(root.path()).await;
    let mut sub = h.subscribe();
    h.dispatch(UiAction::WizardOpen).await.expect("host alive");
    // Welcome, Look, Panels…: no Language.
    for _ in 0..2 {
        h.dispatch(press("Enter")).await.expect("host alive");
    }
    on_step(&h, &mut sub, 2).await;
    h.dispatch(UiAction::WizardJump { step: 1 })
        .await
        .expect("host alive");
    on_step(&h, &mut sub, 1).await;
}

/// A dialog that opens while the welcome is up is answered by the dialog,
/// never by the key field: a paste then must not land in the AI key.
#[tokio::test]
async fn a_paste_with_a_dialog_open_never_reaches_the_key() {
    let root = tempfile::tempdir().expect("temp");
    let (h, _snap) = host_with_layers(root.path()).await;
    let mut sub = h.subscribe();
    super::search::run_by_palette(&h, &mut sub, "app.setup-reset").await;
    assert_eq!(next_dialogs(&mut sub).await.len(), 1);
    h.dispatch(UiAction::WizardOpen).await.expect("host alive");
    for _ in 0..5 {
        next(&h).await;
    }
    h.dispatch(UiAction::WizardActivateRow { row: 1 })
        .await
        .expect("host alive");
    next(&h).await;
    let w = snapshot_until(&h, &mut sub, "the key field", |s| {
        s.wizard.clone().filter(|w| w.field.is_some())
    })
    .await;
    assert_eq!(w.field.as_ref().map(|f| f.masked.as_str()), Some(""));
    h.dispatch(UiAction::WizardType {
        secret: WizardSecret("hunter2".to_owned()),
    })
    .await
    .expect("host alive");
    settle().await;
    super::search::drain_snapshots(&mut sub).await;
    h.dispatch(UiAction::Resync).await.expect("host alive");
    let snap = next_snapshot(&mut sub).await;
    let w = snap.wizard.expect("welcome");
    assert_eq!(w.field.map(|f| f.masked), Some(String::new()));
    assert_eq!(snap.dialogs.len(), 1, "the question is still there");
}

/// A read-only window refuses the reset even from the menu, which does not
/// go through the keymap's filter.
#[tokio::test]
async fn a_read_only_window_refuses_the_reset_from_the_menu() {
    let (h, _snap) = super::orders::host_read_only(fake_tree()).await;
    let mut sub = h.subscribe();
    let (menu, row) = norte_frontend::menu::MENUS
        .iter()
        .enumerate()
        .find_map(|(m, menu)| {
            menu.items()
                .position(|c| c == "app.setup-reset")
                .map(|r| (m, r))
        })
        .expect("the menu bar offers the reset");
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
    assert!(snap.dialogs.is_empty(), "no reset question in read-only");
}

/// `app.tour` opens on the first stop; Enter, a click on the veil and the
/// buttons move it; the note names the reader's chord; Esc leaves.
#[tokio::test]
async fn the_tour_walks_its_stops_with_the_readers_chords() {
    let (h, _snap) = host(vec!["a"]).await;
    let mut sub = h.subscribe();
    super::search::run_by_palette(&h, &mut sub, "app.tour").await;
    let first = snapshot_until(&h, &mut sub, "the tour up", |s| s.tour.clone()).await;
    assert!(first.title.starts_with("1/6"), "{first:?}");
    assert_eq!(first.area.as_deref(), Some("listings"));
    h.dispatch(press("Enter")).await.expect("host alive");
    let copy = snapshot_until(&h, &mut sub, "stop 2", |s| {
        s.tour.clone().filter(|t| t.title.starts_with("2/6"))
    })
    .await;
    assert!(
        copy.keys.iter().any(|k| k.bound && k.chord == "F5"),
        "orthodox copies with F5: {copy:?}"
    );
    h.dispatch(UiAction::OverlayDismiss)
        .await
        .expect("host alive");
    snapshot_until(&h, &mut sub, "a click goes on", |s| {
        s.tour.clone().filter(|t| t.title.starts_with("3/6"))
    })
    .await;
    h.dispatch(UiAction::TourBack).await.expect("host alive");
    snapshot_until(&h, &mut sub, "back", |s| {
        s.tour.clone().filter(|t| t.title.starts_with("2/6"))
    })
    .await;
    h.dispatch(press("Escape")).await.expect("host alive");
    snapshot_until(&h, &mut sub, "left", |s| s.tour.is_none().then_some(())).await;
}

/// "Show me around" on the last step finishes the welcome, then the tour.
#[tokio::test]
async fn show_me_around_finishes_then_tours() {
    let root = tempfile::tempdir().expect("temp");
    let (h, _snap) = host_with_layers(root.path()).await;
    let mut sub = h.subscribe();
    h.dispatch(UiAction::WizardOpen).await.expect("host alive");
    // Enter through every step with its default answer.
    let mut there = false;
    for _ in 0..12 {
        h.dispatch(press("Enter")).await.expect("host alive");
        if on_step_or_done(&h, &mut sub, DONE).await {
            there = true;
            break;
        }
    }
    assert!(there, "Enter reaches the last step");
    h.dispatch(UiAction::WizardButton {
        button: "tour".to_owned(),
    })
    .await
    .expect("host alive");
    let t = snapshot_until(&h, &mut sub, "the tour after the welcome", |s| {
        s.wizard.is_none().then(|| s.tour.clone()).flatten()
    })
    .await;
    assert!(t.title.starts_with("1/6"), "{t:?}");
    assert!(toml_de(root.path()).is_some(), "the welcome wrote first");
    // One sentence for the whole welcome, not "<title> saved: false" for
    // its last write.
    let done =
        [norte_i18n::Lang::En, norte_i18n::Lang::Es].map(|l| norte_i18n::t_in(l, "wizard-done"));
    snapshot_until(&h, &mut sub, "the welcome's saved message", |s| {
        s.status
            .message
            .as_ref()
            .filter(|m| done.contains(m))
            .map(drop)
    })
    .await;
}

/// Whether the welcome now shows `at`. Settled and drained first: a
/// snapshot already queued would answer for the step before.
async fn on_step_or_done(h: &UiHost, sub: &mut norte_ui_host::UiSubscription, at: usize) -> bool {
    settle().await;
    super::search::drain_snapshots(sub).await;
    h.dispatch(UiAction::Resync).await.expect("host alive");
    let snap = next_snapshot(sub).await;
    snap.wizard.is_some_and(|w| current(&w) == at)
}

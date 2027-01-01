use super::*;

use norte_ui_host::action::{AiDialogForm, AiDialogOp};
use norte_ui_host::dto::{AiRowView, SettingsSectionView, SettingsView};

// ---------------------------------------------------------------------------
// Settings → AI in the window (ADR 0194): the section from `ai.status`, the
// provider dialog, and a change applied key → config → reload, off the
// actor.
// ---------------------------------------------------------------------------

/// `ai.status` of a machine with AI configured but no provider yet.
pub(super) fn empty_status() -> norte_proto::methods::AiStatusResult {
    norte_proto::methods::AiStatusResult {
        enabled: false,
        local_only: false,
        chat: None,
        documents: None,
        embed: None,
        max_output_tokens: None,
        providers: Vec::new(),
    }
}

/// A host over `fake`, writing its configuration to `root`.
pub(super) async fn host_ai(fake: Arc<Fake>, root: &std::path::Path) -> UiHost {
    use norte_ui_host::settings::{ConfigLayer, HostPath, HostPaths};
    *fake.ai.config.lock().expect("lock") = Some(root.to_path_buf());
    let (h, _snap) = UiHost::start(UiHostOptions {
        backend: fake,
        initial_dir: dir(),
        initial_dir_requested: false,
        attach: false,
        locale: "en".to_owned(),
        keymap: norte_ui_host::keys::keymap_de_preset("orthodox").expect("preset"),
        keymap_viewer: norte_ui_host::keys::keymap_visor_de_preset("orthodox").expect("preset"),
        keymap_dialog: norte_ui_host::keys::preset_dialog_keymap("orthodox").expect("preset"),
        layout: norte_frontend::layout::presets::tree("orthodox").expect("layout"),
        viewport: (120, 40),
        settings: test_settings(),
        paths: HostPaths {
            config_layers: vec![(
                ConfigLayer::User,
                HostPath {
                    path: root.to_path_buf(),
                    missing: false,
                },
            )],
            ..HostPaths::default()
        },
        theme: norte_ui_host::pickers::HostTheme::default(),
        user_layouts: Vec::new(),
        profile: None,
        columns: norte_ui_host::default_columns(),
        effects: norte_ui_host::commands::Effects::Full,
        log_ring: None,
    })
    .await
    .expect("starts");
    h
}

/// The AI section's rows, if the view has it.
fn ai_rows(v: &SettingsView) -> Option<&[AiRowView]> {
    v.sections.iter().find_map(|s| match s {
        SettingsSectionView::Ai { rows, .. } => Some(rows.as_slice()),
        _ => None,
    })
}

/// The flat row of the AI section's "+ Add provider".
fn add_row(v: &SettingsView) -> u32 {
    let mut flat = 0usize;
    for s in &v.sections {
        match s {
            SettingsSectionView::Settings { rows, .. } => flat += rows.len(),
            SettingsSectionView::Paths { rows, .. } => flat += rows.len(),
            SettingsSectionView::Ai { rows, .. } => {
                let at = rows
                    .iter()
                    .position(|r| matches!(r, AiRowView::Add { .. }))
                    .expect("the section offers to add one");
                return u32::try_from(flat + at).expect("fits");
            }
        }
    }
    panic!("the AI section is there")
}

/// Opens settings, waits for the AI section and opens "+ Add provider".
async fn open_add_dialog(h: &UiHost, sub: &mut norte_ui_host::UiSubscription) {
    h.dispatch(press("F11")).await.expect("host alive");
    let v = snapshot_until(h, sub, "the AI section is listed", |s| {
        s.settings.clone().filter(|v| ai_rows(v).is_some())
    })
    .await;
    h.dispatch(UiAction::SettingsActivate { row: add_row(&v) })
        .await
        .expect("host alive");
    snapshot_until(h, sub, "the provider dialog is open", |s| {
        s.settings.as_ref()?.ai_dialog.clone()
    })
    .await;
}

fn form(name: &str, model: &str, key: &str) -> AiDialogForm {
    AiDialogForm {
        name: name.to_owned(),
        base_url: String::new(),
        model: model.to_owned(),
        secret: key.to_owned(),
    }
}

/// With a profile set, `[ai]` still goes to the user layer: it is carved
/// out of profiles (the daemon loads it without one), so written into the
/// profile the reload would never see it.
#[tokio::test]
async fn with_a_profile_set_ai_is_still_written_to_the_user_layer() {
    let root = tempfile::tempdir().expect("temp");
    let photos = root.path().join("profiles").join("fotos");
    std::fs::create_dir_all(&photos).expect("mkdir");
    std::fs::write(photos.join("norte.toml"), "[profile]\ntitle = \"Fotos\"\n").expect("write");
    let mut f = Fake::default();
    *f.ai.status.get_mut().expect("lock") = Some(empty_status());
    let fake = Arc::new(f);
    let h = host_ai(Arc::clone(&fake), root.path()).await;
    let mut sub = h.subscribe();
    super::search::run_by_palette(&h, &mut sub, "profile.pick").await;
    snapshot_until(&h, &mut sub, "the profile picker with its list", |s| {
        s.profiles
            .as_ref()
            .filter(|p| !p.rows.is_empty())
            .map(|_| ())
    })
    .await;
    h.dispatch(press("Enter")).await.expect("host alive");
    snapshot_until(&h, &mut sub, "the profile set", |s| {
        s.profiles.is_none().then_some(())
    })
    .await;

    open_add_dialog(&h, &mut sub).await;
    h.dispatch(UiAction::AiDialog {
        op: AiDialogOp::Save,
        form: form("anthropic", "claude-x", "sk-typed"),
    })
    .await
    .expect("host alive");
    // Wait for the save to END (the dialog closes after key, writes and
    // reload), not for the table to appear: the table is written one key
    // at a time, and polling the file once caught it with its header and
    // no `model` yet — red one run in a few under load.
    snapshot_until(&h, &mut sub, "the save finished", |s| {
        s.settings
            .as_ref()
            .filter(|v| v.ai_dialog.is_none())
            .map(|_| ())
    })
    .await;
    let user = std::fs::read_to_string(root.path().join("norte.toml")).expect("the user layer");
    assert!(user.contains("[ai.providers.anthropic]"), "{user}");
    assert!(user.contains("claude-x"), "{user}");
    let profile = std::fs::read_to_string(photos.join("norte.toml")).expect("read");
    assert!(
        !profile.contains("[ai"),
        "the profile is untouched: {profile}"
    );
}

/// Save stores the key, THEN writes the table, THEN reloads — and the
/// section then lists the provider `ai.status` reports.
///
/// The order is the point: a config naming a provider whose key the
/// keyring refused would be a provider that fails at first use, and a
/// reload before the write would load the old file.
#[tokio::test]
async fn adding_a_provider_stores_the_key_writes_and_reloads() {
    let root = tempfile::tempdir().expect("temp");
    let mut f = Fake::default();
    *f.ai.status.get_mut().expect("lock") = Some(empty_status());
    let fake = Arc::new(f);
    let h = host_ai(Arc::clone(&fake), root.path()).await;
    let mut sub = h.subscribe();
    open_add_dialog(&h, &mut sub).await;

    // What the daemon will report once reloaded.
    let mut after = empty_status();
    after
        .providers
        .push(norte_proto::methods::AiProviderStatus {
            name: "anthropic".to_owned(),
            kind: "anthropic".to_owned(),
            model: "claude-x".to_owned(),
            base_url: None,
            is_local: false,
            reads_documents: true,
            reads_images: true,
            key: norte_proto::methods::AiKeyOrigin::Keyring,
        });
    *fake.ai.status.lock().expect("lock") = Some(after);

    h.dispatch(UiAction::AiDialog {
        op: AiDialogOp::Save,
        form: form("anthropic", "claude-x", "sk-typed"),
    })
    .await
    .expect("host alive");
    let rows = snapshot_until(&h, &mut sub, "the provider is listed", |s| {
        let v = s.settings.as_ref()?;
        if v.ai_dialog.is_some() {
            return None;
        }
        let rows = ai_rows(v)?;
        rows.iter()
            .any(|r| matches!(r, AiRowView::Provider { name, .. } if name == "anthropic"))
            .then(|| rows.to_vec())
    })
    .await;

    let calls: Vec<String> = fake
        .ai
        .calls
        .lock()
        .expect("lock")
        .iter()
        .filter(|c| *c != "ai_status")
        .cloned()
        .collect();
    assert_eq!(
        calls,
        ["ai_secret_set:anthropic", "ai_reload+config"],
        "key first, then the file, then the reload"
    );
    let toml = std::fs::read_to_string(root.path().join("norte.toml")).expect("written");
    assert!(toml.contains("[ai.providers.anthropic]"), "{toml}");
    assert!(toml.contains("claude-x"), "{toml}");
    assert!(!toml.contains("sk-typed"), "the key never goes to the file");
    let Some(AiRowView::Provider { key, badges, .. }) = rows
        .iter()
        .find(|r| matches!(r, AiRowView::Provider { .. }))
    else {
        unreachable!()
    };
    assert_eq!(key, "key in the keyring");
    assert_eq!(badges, &["PDF".to_owned(), "images".to_owned()]);
}

/// Closing the dialog while a test is on its way DROPS the backend call:
/// the daemon's cancel-on-drop then withdraws it, and no request keeps a
/// provider busy for a dialog nobody looks at.
#[tokio::test]
async fn closing_the_dialog_cancels_the_test() {
    let root = tempfile::tempdir().expect("temp");
    let mut f = Fake::default();
    *f.ai.status.get_mut().expect("lock") = Some(empty_status());
    f.ai.gate_test = Some(Arc::new(backend_fake::Gate::default()));
    let fake = Arc::new(f);
    let h = host_ai(Arc::clone(&fake), root.path()).await;
    let mut sub = h.subscribe();
    open_add_dialog(&h, &mut sub).await;

    h.dispatch(UiAction::AiDialog {
        op: AiDialogOp::Test,
        form: form("anthropic", "", "sk-typed"),
    })
    .await
    .expect("host alive");
    snapshot_until(&h, &mut sub, "the test is running", |s| {
        (s.settings.as_ref()?.ai_dialog.as_ref()?.test == "running").then_some(())
    })
    .await;
    // The call reached the backend and is held there.
    let started = tokio::time::timeout(WAIT_MAX, async {
        while !fake
            .ai
            .calls
            .lock()
            .expect("lock")
            .iter()
            .any(|c| c.starts_with("ai_provider_test"))
        {
            tokio::task::yield_now().await;
        }
    })
    .await;
    assert!(started.is_ok(), "the test reached the backend");
    assert!(!fake.ai.test_dropped.load(Ordering::SeqCst), "still held");

    h.dispatch(UiAction::AiDialog {
        op: AiDialogOp::Cancel,
        form: AiDialogForm::default(),
    })
    .await
    .expect("host alive");
    let dropped = tokio::time::timeout(WAIT_MAX, async {
        while !fake.ai.test_dropped.load(Ordering::SeqCst) {
            tokio::task::yield_now().await;
        }
    })
    .await;
    assert!(
        dropped.is_ok(),
        "closing the dialog dropped the test's call"
    );
}

/// A key typed in the dialog crosses to the host on Test or Save and goes
/// no further than the backend call: no view carries it, only dots.
#[tokio::test]
async fn the_key_is_not_in_any_view() {
    const KEY: &str = "sk-very-secret-4242";
    let root = tempfile::tempdir().expect("temp");
    let mut f = Fake::default();
    *f.ai.status.get_mut().expect("lock") = Some(empty_status());
    let fake = Arc::new(f);
    let h = host_ai(Arc::clone(&fake), root.path()).await;
    let mut sub = h.subscribe();
    open_add_dialog(&h, &mut sub).await;

    h.dispatch(UiAction::AiDialog {
        op: AiDialogOp::Test,
        form: form("anthropic", "", KEY),
    })
    .await
    .expect("host alive");
    let snap = snapshot_until(&h, &mut sub, "the test answered", |s| {
        let d = s.settings.as_ref()?.ai_dialog.as_ref()?;
        (d.test == "passed").then(|| s.clone())
    })
    .await;
    let json = serde_json::to_string(&snap).expect("serializes");
    assert!(!json.contains(KEY), "the key is in the snapshot");
    assert!(!json.contains("4242"), "not even its tail");
    let d = snap.settings.and_then(|v| v.ai_dialog).expect("open");
    assert_eq!(d.key_dots, "••••••••", "dots, at most eight");
    assert_eq!(d.models, ["m-1"], "the test's models are offered");
    assert!(
        fake.ai
            .calls
            .lock()
            .expect("lock")
            .iter()
            .any(|c| c == "ai_provider_test+key"),
        "the typed key did reach the test"
    );
}

/// ADR 0200: the standing grants are rows after the providers; activating
/// one takes it back and the list is asked again.
#[tokio::test]
async fn settings_ai_lists_and_revokes_consents() {
    let root = tempfile::tempdir().expect("temp");
    let mut f = Fake::default();
    *f.ai.status.get_mut().expect("lock") = Some(empty_status());
    *f.ai.consents.get_mut().expect("lock") = vec![norte_proto::methods::AiConsentInfo {
        skill: "read".to_owned(),
        provider: "work".to_owned(),
        root: VPath::parse("mem:///casa").expect("wire"),
        granted_ms: 1,
        kind: norte_proto::methods::AiConsentKind::Content,
        program: String::new(),
    }];
    let fake = Arc::new(f);
    let h = host_ai(Arc::clone(&fake), root.path()).await;
    let mut sub = h.subscribe();
    h.dispatch(press("F11")).await.expect("host alive");
    let v = snapshot_until(&h, &mut sub, "the grant is listed", |s| {
        let v = s.settings.clone()?;
        ai_rows(&v)?
            .iter()
            .any(|r| matches!(r, AiRowView::Consent { .. }))
            .then_some(v)
    })
    .await;
    let mut flat = 0usize;
    let mut row = None;
    for s in &v.sections {
        match s {
            SettingsSectionView::Settings { rows, .. } => flat += rows.len(),
            SettingsSectionView::Paths { rows, .. } => flat += rows.len(),
            SettingsSectionView::Ai { rows, .. } => {
                let at = rows
                    .iter()
                    .position(|r| matches!(r, AiRowView::Consent { .. }))
                    .expect("listed");
                let AiRowView::Consent { label, .. } = &rows[at] else {
                    unreachable!()
                };
                assert!(label.contains("read") && label.contains("work"), "{label}");
                row = Some(u32::try_from(flat + at).expect("fits"));
            }
        }
    }
    h.dispatch(UiAction::SettingsActivate {
        row: row.expect("the AI section"),
    })
    .await
    .expect("host alive");
    snapshot_until(&h, &mut sub, "the grant is gone", |s| {
        let v = s.settings.as_ref()?;
        (!ai_rows(v)?
            .iter()
            .any(|r| matches!(r, AiRowView::Consent { .. })))
        .then_some(())
    })
    .await;
    assert!(
        fake.ai
            .calls
            .lock()
            .expect("lock")
            .iter()
            .any(|c| c == "ai_consent_revoke:read")
    );
}

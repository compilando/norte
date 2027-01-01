//! Settings → AI in the terminal (ADR 0194): the screen `ctrl+a` opens
//! over settings, its provider dialog, and a save applied key → config →
//! reload. The screen's keys are pure (`AiScreen::key` returns what to
//! launch), so the order is checked by running the job against a recording
//! `AiOps`, and the render with a `TestBackend`.

use std::sync::{Arc, Mutex};

use crossterm::event::{KeyCode, KeyModifiers};
use futures::future::BoxFuture;
use norte_proto::Error;
use norte_proto::methods::{
    AiConsentInfo, AiConsentRevokeParams, AiKeyOrigin, AiProviderSpec, AiProviderStatus,
    AiProviderTestResult, AiStatusResult,
};
use norte_tui::ai_screen::{Act, AiOps, AiScreen, run_job};
use norte_tui::app::{App, Pane};
use norte_tui::ui;
use ratatui::Terminal;
use ratatui::backend::TestBackend;

fn status(providers: Vec<AiProviderStatus>) -> AiStatusResult {
    AiStatusResult {
        enabled: false,
        local_only: false,
        chat: None,
        documents: None,
        embed: None,
        max_output_tokens: None,
        providers,
    }
}

fn provider(name: &str, key: AiKeyOrigin) -> AiProviderStatus {
    AiProviderStatus {
        name: name.to_owned(),
        kind: "anthropic".to_owned(),
        model: "claude-x".to_owned(),
        base_url: None,
        is_local: false,
        reads_documents: true,
        reads_images: false,
        key,
    }
}

fn app_with(screen: AiScreen) -> App {
    let _ = norte_i18n::force(norte_i18n::Lang::Es);
    let d = norte_proto::VPath::parse("file:///x").expect("wire");
    let mut app = App::new(Pane::new(d.clone(), Vec::new()), Pane::new(d, Vec::new()));
    app.ai_screen = Some(screen);
    app
}

fn painted(app: &App) -> String {
    let mut t = Terminal::new(TestBackend::new(100, 30)).expect("term");
    t.draw(|f| ui::draw(f, app)).expect("draw");
    t.backend()
        .buffer()
        .content()
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect()
}

fn press(s: &mut AiScreen, code: KeyCode) -> Act {
    s.key(KeyModifiers::NONE, code)
}

fn type_text(s: &mut AiScreen, text: &str) {
    for c in text.chars() {
        press(s, KeyCode::Char(c));
    }
}

/// Opens "+ Add provider" on a screen with no providers.
fn add_dialog() -> AiScreen {
    let mut s = AiScreen::loaded(&status(Vec::new()));
    // The add row is the last one.
    press(&mut s, KeyCode::End);
    assert!(matches!(press(&mut s, KeyCode::Enter), Act::None));
    assert!(s.dialog.is_some(), "Enter on the add row opens the dialog");
    s
}

/// Tabs until the dialog's focus is on `field`.
fn focus(s: &mut AiScreen, field: norte_tui::ai_screen::Field) {
    for _ in 0..12 {
        if s.dialog.as_ref().expect("open").field == field {
            return;
        }
        press(s, KeyCode::Tab);
    }
    panic!("the dialog never reached {field:?}");
}

#[test]
fn the_ai_section_lists_providers_with_their_key_origin() {
    let app = app_with(AiScreen::loaded(&status(vec![
        provider("anthropic", AiKeyOrigin::Keyring),
        provider("local", AiKeyOrigin::Missing),
    ])));
    let screen = painted(&app);
    assert!(screen.contains("anthropic"), "{screen}");
    assert!(screen.contains("clave en el llavero"), "{screen}");
    assert!(screen.contains("sin clave"), "the one with no key says so");
    assert!(screen.contains("PDF"), "what it reads besides text");
}

/// The recording side of `AiOps`.
#[derive(Default)]
struct Recorder {
    calls: Mutex<Vec<String>>,
    dir: Mutex<Option<std::path::PathBuf>>,
}

impl AiOps for Recorder {
    fn status(&self) -> BoxFuture<'static, Result<AiStatusResult, Error>> {
        self.calls.lock().expect("lock").push("status".to_owned());
        Box::pin(async { Ok(status(vec![provider("anthropic", AiKeyOrigin::Keyring)])) })
    }
    fn test(
        &self,
        _spec: AiProviderSpec,
        _key: Option<String>,
    ) -> BoxFuture<'static, Result<AiProviderTestResult, Error>> {
        Box::pin(async { Err(Error::Unsupported) })
    }
    fn secret_set(
        &self,
        name: String,
        _key: String,
    ) -> BoxFuture<'static, Result<AiKeyOrigin, Error>> {
        self.calls
            .lock()
            .expect("lock")
            .push(format!("secret_set:{name}"));
        Box::pin(async { Ok(AiKeyOrigin::Keyring) })
    }
    fn secret_forget(&self, name: String) -> BoxFuture<'static, Result<bool, Error>> {
        self.calls
            .lock()
            .expect("lock")
            .push(format!("secret_forget:{name}"));
        Box::pin(async { Ok(true) })
    }
    fn reload(&self) -> BoxFuture<'static, Result<Vec<String>, Error>> {
        let written = self
            .dir
            .lock()
            .expect("lock")
            .as_ref()
            .and_then(|d| std::fs::read_to_string(d.join("norte.toml")).ok())
            .is_some_and(|t| t.contains("[ai.providers.anthropic]"));
        self.calls
            .lock()
            .expect("lock")
            .push(if written { "reload+config" } else { "reload" }.to_owned());
        Box::pin(async { Ok(Vec::new()) })
    }
    fn consents(&self) -> BoxFuture<'static, Result<Vec<AiConsentInfo>, Error>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn consent_revoke(&self, p: AiConsentRevokeParams) -> BoxFuture<'static, Result<bool, Error>> {
        self.calls
            .lock()
            .expect("lock")
            .push(format!("revoke:{}", p.skill));
        Box::pin(async { Ok(true) })
    }
}

/// ADR 0200: the standing grants are listed after the providers, and
/// Enter on one takes it back — the bar says so and the row goes.
#[test]
fn the_ai_screen_lists_and_revokes_a_consent() {
    let grant = AiConsentInfo {
        skill: "read".to_owned(),
        provider: "anthropic".to_owned(),
        root: norte_proto::VPath::parse("file:///casa/docs").expect("wire"),
        granted_ms: 1,
        kind: norte_proto::methods::AiConsentKind::Content,
        program: String::new(),
    };
    let mut s = AiScreen::loaded(&status(vec![provider("anthropic", AiKeyOrigin::Keyring)]));
    s.land_consents(Ok(vec![grant.clone()]));
    let mut app = app_with(s);
    let screen = painted(&app);
    assert!(
        screen.contains("Envía siempre: read → anthropic"),
        "{screen}"
    );
    assert!(screen.contains("Intro lo retira"), "{screen}");
    let s = app.ai_screen.as_mut().expect("screen");
    press(s, KeyCode::End);
    match press(s, KeyCode::Enter) {
        Act::Revoke(p) => assert_eq!((p.skill, p.root), (grant.skill, grant.root)),
        _ => panic!("Enter on a grant revokes it"),
    }
    norte_tui::ai_screen::harvest(
        &mut app,
        Ok(norte_tui::ai_screen::AiOutcome::Revoked {
            removed: Ok(true),
            consents: Ok(Vec::new()),
        }),
    );
    assert!(
        app.message
            .as_deref()
            .is_some_and(|m| m.contains("Permiso retirado")),
        "{:?}",
        app.message
    );
    assert!(!painted(&app).contains("Envía siempre"), "the row is gone");
}

/// Same order as the window: the key first — a config never names a
/// provider whose key could not be stored —, then the file, then the
/// reload; and the screen then lists what `ai.status` reports.
#[tokio::test]
async fn saving_runs_secret_then_writes_then_reload() {
    use norte_tui::ai_screen::Field;
    let _ = norte_i18n::force(norte_i18n::Lang::Es);
    let root = tempfile::tempdir().expect("temp");
    let mut s = add_dialog();
    focus(&mut s, Field::Model);
    type_text(&mut s, "claude-x");
    focus(&mut s, Field::Key);
    type_text(&mut s, "sk-typed");
    focus(&mut s, Field::Save);
    let Act::Run(job) = press(&mut s, KeyCode::Enter) else {
        panic!("Save launches the job")
    };

    let rec = Arc::new(Recorder::default());
    *rec.dir.lock().expect("lock") = Some(root.path().to_path_buf());
    let applied = run_job(
        Arc::clone(&rec) as Arc<dyn AiOps>,
        *job,
        root.path().to_path_buf(),
    )
    .await;
    assert_eq!(
        *rec.calls.lock().expect("lock"),
        ["secret_set:anthropic", "reload+config", "status"],
        "key, then the file, then the reload"
    );
    let toml = std::fs::read_to_string(root.path().join("norte.toml")).expect("written");
    assert!(toml.contains("claude-x"), "{toml}");
    assert!(!toml.contains("sk-typed"), "the key never goes to the file");

    let said = s.land_applied(&applied);
    assert!(
        s.dialog.is_none(),
        "a save that went well closes the dialog"
    );
    assert!(
        said.contains("guardado"),
        "the bar says what happened: {said}"
    );
    let app = app_with(s);
    assert!(painted(&app).contains("anthropic"));
}

#[test]
fn the_key_is_never_painted() {
    use norte_tui::ai_screen::Field;
    let mut s = add_dialog();
    focus(&mut s, Field::Key);
    type_text(&mut s, "sk-secret-77");
    let app = app_with(s);
    let screen = painted(&app);
    assert!(!screen.contains("sk-secret"), "{screen}");
    assert!(!screen.contains("77"), "not even its tail");
    assert!(screen.contains("••••"), "dots say something was typed");
}

/// The welcome's provider goes through the SAME job as Settings → AI
/// (ADR 0209): the status it is checked against, the key, the file, the
/// reload. (A FIRST provider also writes `enabled = true`; this status
/// already has one, so it must not.)
#[tokio::test]
async fn the_welcomes_provider_is_saved_through_the_same_job() {
    use norte_frontend::ai_settings::{Preset, ProviderDialog};
    let root = tempfile::tempdir().expect("temp");
    let mut d = ProviderDialog::new(Preset::OpenAi);
    d.model = "gpt-x".to_owned();
    for c in "sk-welcome".chars() {
        d.push_key_char(c);
    }
    let rec = Arc::new(Recorder::default());
    *rec.dir.lock().expect("lock") = Some(root.path().to_path_buf());
    let applied = norte_tui::ai_screen::save_dialog(
        Arc::clone(&rec) as Arc<dyn AiOps>,
        d,
        root.path().to_path_buf(),
    )
    .await;
    assert!(applied.result.is_ok(), "{:?}", applied.result.err());
    assert_eq!(
        *rec.calls.lock().expect("lock"),
        ["status", "secret_set:openai", "reload", "status"],
    );
    let toml = std::fs::read_to_string(root.path().join("norte.toml")).expect("written");
    assert!(toml.contains("[ai.providers.openai]"), "{toml}");
    assert!(!toml.contains("enabled"), "{toml}");
    assert!(
        !toml.contains("sk-welcome"),
        "the key never goes to the file"
    );
}

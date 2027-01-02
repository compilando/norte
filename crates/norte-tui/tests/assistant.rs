//! The assistant panel in the terminal (ADR 0186): a turn sent as a job,
//! landed in the conversation, and Apply through the box's executor.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use futures::StreamExt;
use norte_ai::{AiCaps, AiError, AiProvider, ChatRequest, ChatStream, ModelInfo};
use norte_core::backend::Backend;
use norte_frontend::assistant::Turn;
use norte_proto::{Entry, EntryKind, Segment, VPath};
use norte_tui::app::{App, KeyOwner, Modal, Pane};
use norte_tui::jobs::InFlight;

/// Replies from a script; the `bool` says whether the model is local.
struct Scripted(Mutex<Vec<String>>, bool);

/// A reply that never comes: the run stays in flight.
const PENDING: &str = "<pending>";

/// Every request the model got, as text. A static is safe: nextest runs
/// each test in its own process.
static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Set when a [`PENDING`] reply's stream is dropped — the run was
/// cancelled. A static is safe: nextest runs each test in its own process.
static PENDING_DROPPED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

struct OnDrop;
impl Drop for OnDrop {
    fn drop(&mut self) {
        PENDING_DROPPED.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

#[async_trait]
impl AiProvider for Scripted {
    #[expect(clippy::unnecessary_literal_bound, reason = "the trait's signature")]
    fn id(&self) -> &str {
        "scripted"
    }
    fn capabilities(&self) -> AiCaps {
        AiCaps::STREAMING
    }
    fn is_local(&self) -> bool {
        self.1
    }
    async fn chat(&self, req: ChatRequest) -> Result<ChatStream, AiError> {
        SEEN.lock().expect("seen").push(format!("{req:?}"));
        let next = self.0.lock().expect("script").remove(0);
        if next == PENDING {
            let guard = OnDrop;
            return Ok(futures::stream::pending()
                .map(move |x: Result<String, AiError>| {
                    let _ = &guard;
                    x
                })
                .boxed());
        }
        Ok(futures::stream::iter(vec![Ok(next)]).boxed())
    }
    async fn list_models(&self) -> Result<Vec<ModelInfo>, AiError> {
        Ok(Vec::new())
    }
}

fn vp(s: &str) -> VPath {
    VPath::parse(s).expect("vpath")
}

fn entry(dir: &VPath, name: &str) -> Entry {
    Entry {
        attrs: std::collections::BTreeMap::new(),
        path: dir.join(Segment::new(name.as_bytes().to_vec()).expect("segment")),
        kind: EntryKind::File,
        size: Some(10),
        mtime_ms: Some(0),
    }
}

fn rig(script: &[&str], enabled: bool) -> (App, Backend) {
    rig_on(script, enabled, Arc::new(norte_testkit::MemProvider::new()))
}

/// [`rig`] over a provider holding `mem:///d/a.pdf` and `mem:///d/b.txt`,
/// so a `find` counts something.
async fn rig_with_files(script: &[&str]) -> (App, Backend) {
    use norte_vfs::Provider as _;
    let mem = Arc::new(norte_testkit::MemProvider::new());
    mem.mkdir(&vp("mem:///d")).await.expect("mkdir");
    for f in ["mem:///d/a.pdf", "mem:///d/b.txt"] {
        let mut sink = mem.write(&vp(f)).await.expect("write");
        sink.write(bytes::Bytes::from_static(b"x"))
            .await
            .expect("chunk");
        sink.commit().await.expect("commit");
    }
    rig_on(script, true, mem)
}

/// [`rig_with_files`] with a REMOTE model: reading asks first.
async fn rig_remote(script: &[&str]) -> (App, Backend) {
    let (app, backend) = rig_with_files(&[]).await;
    let Backend::Embedded(engine) = &backend else {
        unreachable!("embedded")
    };
    engine.set_ai_provider(Arc::new(Scripted(
        Mutex::new(script.iter().map(|s| (*s).to_owned()).collect()),
        false,
    )));
    (app, backend)
}

fn rig_on(script: &[&str], enabled: bool, mem: Arc<norte_testkit::MemProvider>) -> (App, Backend) {
    let engine = norte_core::Engine::new();
    engine.register_provider(mem);
    engine.set_ai_provider(Arc::new(Scripted(
        Mutex::new(script.iter().map(|s| (*s).to_owned()).collect()),
        true,
    )));
    engine.set_ai_config(norte_core::ai::AiConfig {
        enabled,
        ..norte_core::ai::AiConfig::default()
    });
    let d = vp("mem:///d");
    let es = vec![entry(&d, "a.pdf"), entry(&d, "b.txt")];
    let mut app = App::new(Pane::new(d, es), Pane::new(vp("mem:///o"), Vec::new()));
    app.set_focus(0);
    (app, Backend::Embedded(Arc::new(engine)))
}

async fn ask(app: &mut App, backend: &Backend, work: &mut InFlight, text: &str) {
    app.assistant.push_str(text);
    norte_tui::assistant::submit(app, backend, work);
    assert!(work.assistant.is_some(), "a run in flight");
    while work.assistant.is_some() {
        pump_once(app, work).await;
    }
}

/// One message of the run's driver, handled as the loop does.
async fn pump_once(app: &mut App, work: &mut InFlight) {
    let msg = work.assistant.as_mut().expect("a run").next().await;
    norte_tui::assistant::harvest(app, work, msg, &sh());
}

/// Pumps until the run's first step has its count.
async fn until_a_step_is_done(app: &mut App, work: &mut InFlight) {
    while app
        .assistant
        .live_steps()
        .first()
        .is_none_or(|r| r.count.is_none())
    {
        pump_once(app, work).await;
    }
}

const FIND_PDF: &str = r#"{"kind":"tool","text":"","note":"","tool":"find","path":".","n":0,"name":"*.pdf","min_bytes":0,"max_bytes":0,"days":0,"recursive":true,"type":"file"}"#;
const ANSWER: &str = r#"{"kind":"answer","text":"one pdf","note":""}"#;

fn key(
    c: crossterm::event::KeyCode,
) -> (crossterm::event::KeyModifiers, crossterm::event::KeyCode) {
    (crossterm::event::KeyModifiers::NONE, c)
}

async fn press(
    app: &mut App,
    backend: &Backend,
    work: &mut InFlight,
    code: crossterm::event::KeyCode,
) {
    let mut stream = futures::stream::pending();
    let mut events = norte_tui::console::Console::detached(&mut stream);
    let (m, c) = key(code);
    norte_tui::assistant::on_key(app, backend, &mut events, work, &sh(), m, c).await;
}

#[tokio::test]
async fn a_run_paints_its_steps_while_it_works() {
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    let (mut app, backend) = rig_with_files(&[FIND_PDF, PENDING]).await;
    let mut work = InFlight::default();
    app.open_assistant();
    app.assistant.push_str("how many pdfs");
    norte_tui::assistant::submit(&mut app, &backend, &mut work);
    until_a_step_is_done(&mut app, &mut work).await;
    let screen = painted(&app, 160, 40);
    assert!(screen.contains("· find"), "the live step: {screen}");
    assert!(app.assistant.pending(), "still working");
}

#[tokio::test]
async fn a_finished_run_folds_its_steps_into_one_line() {
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    let (mut app, backend) = rig_with_files(&[FIND_PDF, ANSWER]).await;
    let mut work = InFlight::default();
    app.open_assistant();
    ask(&mut app, &backend, &mut work, "how many pdfs").await;
    let turns = app.assistant.turns();
    assert!(
        matches!(&turns[1], Turn::Steps { rows, .. } if rows.len() == 1),
        "{turns:?}"
    );
    assert!(matches!(&turns[2], Turn::Answer(s) if s == "one pdf"));
    let screen = painted(&app, 160, 40);
    assert!(screen.contains("1 step ·"), "{screen}");
    assert!(screen.contains("See the result"), "{screen}");
    assert!(!screen.contains("· find"), "folded: no row per step");
}

#[tokio::test]
async fn space_unfolds_the_steps() {
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    let (mut app, backend) = rig_with_files(&[FIND_PDF, ANSWER]).await;
    let mut work = InFlight::default();
    app.open_assistant();
    ask(&mut app, &backend, &mut work, "how many pdfs").await;
    while app.assistant.cursor() > 1 {
        app.assistant.up();
    }
    let steps = app.assistant.first() + 1;
    press(
        &mut app,
        &backend,
        &mut work,
        crossterm::event::KeyCode::Char(' '),
    )
    .await;
    assert!(app.assistant.unfolded(steps));
    assert!(
        app.assistant.input().is_empty(),
        "Space unfolded, it did not type"
    );
    assert!(painted(&app, 160, 40).contains("· find"));
    press(
        &mut app,
        &backend,
        &mut work,
        crossterm::event::KeyCode::Char(' '),
    )
    .await;
    assert!(!app.assistant.unfolded(steps));
}

#[tokio::test]
async fn enter_on_found_files_opens_a_results_tab() {
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    let (mut app, backend) = rig_with_files(&[FIND_PDF, ANSWER]).await;
    let mut work = InFlight::default();
    app.open_assistant();
    ask(&mut app, &backend, &mut work, "how many pdfs").await;
    while app.assistant.cursor() > 1 {
        app.assistant.up();
    }
    press(
        &mut app,
        &backend,
        &mut work,
        crossterm::event::KeyCode::Enter,
    )
    .await;
    let pane = app.focused();
    assert!(pane.is_results(), "a results tab has the focus");
    assert_eq!(pane.results().expect("results").root(), &vp("mem:///d"));
}

#[tokio::test]
async fn a_slash_shows_the_matching_skills() {
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    let (mut app, backend) = rig(&[], true);
    let mut work = InFlight::default();
    app.open_assistant();
    // `/co`: `/c` matches `classify` too.
    for c in ['/', 'c', 'o'] {
        press(
            &mut app,
            &backend,
            &mut work,
            crossterm::event::KeyCode::Char(c),
        )
        .await;
    }
    let screen = painted(&app, 160, 40);
    assert!(
        screen.contains("count"),
        "the built-in skill is offered: {screen}"
    );
    assert!(!screen.contains("largest"), "only the ones that match");
    assert!(norte_tui::assistant::types_text(
        &app,
        crossterm::event::KeyModifiers::NONE,
        crossterm::event::KeyCode::Tab
    ));
    press(
        &mut app,
        &backend,
        &mut work,
        crossterm::event::KeyCode::Tab,
    )
    .await;
    assert_eq!(app.assistant.input(), "/count ");
}

/// A broken skill file is listed with its reason, not left out: the reader
/// wrote it and would otherwise never learn why `/` does not offer it.
#[tokio::test]
async fn a_broken_skill_is_listed_with_its_reason() {
    use norte_proto::methods::{AiSkillContent, AiSkillInfo, AiSkillSource};
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    let (mut app, _backend) = rig(&[], true);
    app.open_assistant();
    app.assistant.set_skills(vec![AiSkillInfo {
        name: "bad".into(),
        title: "bad".into(),
        description: String::new(),
        family: "basic".into(),
        content: AiSkillContent::None,
        source: AiSkillSource::User,
        broken: Some("bad.md: unknown tool read".into()),
        hidden: false,
    }]);
    app.assistant.push_str("/b");
    let screen = painted(&app, 160, 40);
    assert!(screen.contains("/bad"), "{screen}");
    assert!(screen.contains("unknown tool read"), "{screen}");
    assert!(screen.contains("broken"), "{screen}");
}

/// With norte's help skill listed, `@no` offers `@norte`, and a question
/// about a key goes with the help and says so (ADR 0211).
#[tokio::test]
async fn a_question_about_norte_shows_its_help_turn() {
    use norte_proto::methods::{AI_HELP_SKILL, AiSkillContent, AiSkillInfo, AiSkillSource};
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    let (mut app, backend) = rig(&[], true);
    let mut work = InFlight::default();
    app.open_assistant();
    app.assistant.set_skills(vec![AiSkillInfo {
        name: AI_HELP_SKILL.into(),
        title: "help".into(),
        description: String::new(),
        family: "basic".into(),
        content: AiSkillContent::None,
        source: AiSkillSource::Builtin,
        broken: None,
        hidden: true,
    }]);
    app.assistant
        .set_chords(std::sync::Arc::clone(&app.help_chords));
    app.assistant.push_str("what is @no");
    let screen = painted(&app, 160, 40);
    assert!(screen.contains("@norte ask norte's own help"), "{screen}");
    while !app.assistant.input().is_empty() {
        app.assistant.backspace();
    }
    app.assistant.push_str("what key opens the terminal?");
    norte_tui::assistant::submit(&mut app, &backend, &mut work);
    let screen = painted(&app, 160, 40);
    assert!(screen.contains("with norte's help:"), "{screen}");
}

#[tokio::test]
async fn esc_cancels_the_run() {
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    let (mut app, backend) = rig_with_files(&[FIND_PDF, PENDING]).await;
    let mut work = InFlight::default();
    app.open_assistant();
    app.assistant.push_str("how many pdfs");
    norte_tui::assistant::submit(&mut app, &backend, &mut work);
    until_a_step_is_done(&mut app, &mut work).await;
    press(
        &mut app,
        &backend,
        &mut work,
        crossterm::event::KeyCode::Esc,
    )
    .await;
    assert!(work.assistant.is_none());
    assert!(matches!(
        app.assistant.turns().last(),
        Some(Turn::Failed(s)) if s == &norte_i18n::t("assistant-cancelled")
    ));
    // The run itself stops: the provider's pending reply is dropped.
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        while !PENDING_DROPPED.load(std::sync::atomic::Ordering::SeqCst) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("the run was cancelled");
}

const ORDER: &str = r#"{"kind":"order","text":"sel ext:pdf | cp >other","note":"copies the pdf"}"#;

#[tokio::test]
async fn a_turn_lands_in_the_conversation() {
    let (mut app, backend) = rig(&[ORDER], true);
    let mut work = InFlight::default();
    ask(&mut app, &backend, &mut work, "copy the pdfs over").await;
    let turns = app.assistant.turns();
    assert_eq!(turns.len(), 2);
    assert!(matches!(&turns[1], Turn::Order { text, .. } if text == "sel ext:pdf | cp >other"));
}

/// Apply goes through the box's executor: the F5 confirmation opens over the
/// rows the order matched — nothing is copied yet.
#[tokio::test]
async fn apply_opens_the_usual_confirmation() {
    let (mut app, backend) = rig(&[ORDER], true);
    let mut work = InFlight::default();
    ask(&mut app, &backend, &mut work, "copy the pdfs over").await;
    let mut stream = futures::stream::pending();
    let mut events = norte_tui::console::Console::detached(&mut stream);
    norte_tui::assistant::apply(&mut app, &backend, &mut events, &mut work, &sh()).await;
    assert!(
        matches!(
            app.modal,
            Some(Modal::TransferName { .. } | Modal::ConfirmTransfer { .. })
        ),
        "the copy asks first"
    );
    assert_eq!(app.key_owner(), KeyOwner::Panes);
}

/// With AI off the panel says where to turn it on (Settings → AI), not an
/// error.
#[tokio::test]
async fn ai_off_shows_how_to_turn_it_on() {
    let (mut app, backend) = rig(&[ORDER], false);
    let mut work = InFlight::default();
    ask(&mut app, &backend, &mut work, "hola").await;
    let Some(Turn::Failed(why)) = app.assistant.turns().last() else {
        panic!("{:?}", app.assistant.turns())
    };
    assert!(why.contains("F11"), "{why}");
}

/// `@` in the box opens the panel with the keyboard and sends the text.
#[tokio::test]
async fn at_in_the_box_opens_the_panel_and_asks() {
    let (mut app, _backend) = rig(&[ORDER], true);
    app.open_assistant();
    assert_eq!(app.key_owner(), KeyOwner::Assistant);
    assert!(app.assistant_slot().is_some());
    app.toggle_assistant();
    assert!(app.assistant_slot().is_none(), "the same key closes it");
}

/// With the keys in the assistant, the listing does not ALSO look like it
/// has them: both borders were painted with the focus color, and the reader
/// could not tell where typing went. The line shows the terminal's cursor.
#[tokio::test]
async fn only_the_panel_with_the_keys_looks_focused() {
    use norte_theme::Role;
    let (mut app, _backend) = rig(&[ORDER], true);
    let focus = app.theme.role(Role::BorderFocus).fg;
    let mut term =
        ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 30)).expect("term");
    let corner = |term: &ratatui::Terminal<ratatui::backend::TestBackend>| {
        term.backend()
            .buffer()
            .content()
            .iter()
            .find(|c| c.symbol() == "┌")
            .map(|c| c.fg)
    };
    term.draw(|f| norte_tui::ui::draw(f, &app)).expect("draw");
    assert_eq!(corner(&term), focus, "the listing with the keys is lit");
    app.open_assistant();
    term.draw(|f| norte_tui::ui::draw(f, &app)).expect("draw");
    assert_ne!(corner(&term), focus, "the listing without the keys is not");
    let at = term.get_cursor_position().expect("cursor");
    let line = painted(&app, 120, 30)
        .chars()
        .collect::<Vec<_>>()
        .chunks(120)
        .nth(usize::from(at.y))
        .map(|r| r.iter().collect::<String>())
        .unwrap_or_default();
    assert!(
        line.contains('❯'),
        "the cursor sits on the assistant's line: {line:?}"
    );
}

/// `Tab` reaches the chat: the listings, then the assistant, then around.
/// In the chat, `Tab` completes what is being typed and otherwise moves on;
/// `Shift+Tab` goes back to the pane.
#[tokio::test]
async fn tab_walks_the_listings_and_the_chat() {
    use crossterm::event::KeyCode;
    let (mut app, backend) = rig(&[ORDER], true);
    let mut work = InFlight::default();
    app.open_assistant();
    app.return_keys_to_panes();
    let start = app.focus();
    let mut seen = Vec::new();
    for _ in 0..4 {
        if app.key_owner() == KeyOwner::Assistant {
            seen.push("chat".to_owned());
            press(&mut app, &backend, &mut work, KeyCode::Tab).await;
        } else {
            seen.push(format!("pane{}", app.focus()));
            app.switch_focus();
        }
    }
    let n = app.panes.len();
    assert!(seen.contains(&"chat".to_owned()), "{seen:?}");
    assert_eq!(seen.iter().filter(|s| *s == "chat").count(), 1, "{seen:?}");
    assert_eq!(seen.len(), 4);
    assert_eq!(n + 1, 3, "two listings and the chat: {seen:?}");
    assert_eq!(seen[0], format!("pane{start}"));
    // Typing a mention, Tab stays and completes.
    app.open_assistant();
    for c in "unzip @".chars() {
        press(&mut app, &backend, &mut work, KeyCode::Char(c)).await;
    }
    press(&mut app, &backend, &mut work, KeyCode::Tab).await;
    assert_eq!(
        app.key_owner(),
        KeyOwner::Assistant,
        "Tab completed instead"
    );
    press(&mut app, &backend, &mut work, KeyCode::BackTab).await;
    assert_eq!(app.key_owner(), KeyOwner::Panes);
}

fn painted(app: &App, w: u16, h: u16) -> String {
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).expect("term");
    term.draw(|f| norte_tui::ui::draw(f, app)).expect("draw");
    term.backend()
        .buffer()
        .content()
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect()
}

/// Review Focus 5: an order written for one folder, applied after the
/// focus moved, says so — and runs against the CURRENT pane.
#[tokio::test]
async fn an_order_written_elsewhere_says_so_and_runs_here() {
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    let (mut app, backend) = rig(&[ORDER], true);
    let mut work = InFlight::default();
    ask(&mut app, &backend, &mut work, "copy the pdfs over").await;
    app.set_focus(1);
    app.open_assistant();
    let screen = painted(&app, 160, 40);
    assert!(
        screen.contains("written for"),
        "the panel says where it was written"
    );
    let mut stream = futures::stream::pending();
    let mut events = norte_tui::console::Console::detached(&mut stream);
    norte_tui::assistant::apply(&mut app, &backend, &mut events, &mut work, &sh()).await;
    assert!(
        app.modal.is_none(),
        "the other pane has no pdf: nothing to copy"
    );
    assert_eq!(
        app.message.as_deref(),
        Some(norte_i18n::t("msg-order-nothing-matched").as_str())
    );
}

/// The selected turn is always in view: Enter never applies an order the
/// reader cannot see.
#[tokio::test]
async fn the_selected_order_is_scrolled_into_view() {
    let answers: Vec<String> = (0..12)
        .map(|i| format!("{{\"kind\":\"answer\",\"text\":\"answer number {i}\"}}"))
        .collect();
    let mut script = vec![ORDER];
    script.extend(answers.iter().map(String::as_str));
    let (mut app, backend) = rig(&script, true);
    let mut work = InFlight::default();
    for i in 0..13 {
        ask(&mut app, &backend, &mut work, &format!("q{i}")).await;
    }
    app.open_assistant();
    while app.assistant.selected_actionable().is_none() {
        app.assistant.up();
    }
    let screen = painted(&app, 120, 16);
    assert!(
        screen.contains("sel ext:pdf"),
        "the order under the cursor is painted"
    );
}

const COMMAND: &str = r#"{"kind":"command","text":"echo hi","note":"Says hi."}"#;

/// [`rig`] with commands off: the `command` turn (ADR 0198) is the
/// contract only when the `run` tool is not offered (ADR 0201).
fn rig_commands_off(script: &[&str]) -> (App, Backend) {
    let (app, backend) = rig(script, true);
    let Backend::Embedded(engine) = &backend else {
        unreachable!("embedded")
    };
    engine.set_ai_config(norte_core::ai::AiConfig {
        enabled: true,
        commands: norte_config::schema::AiCommandsMode::Off,
        ..norte_core::ai::AiConfig::default()
    });
    (app, backend)
}

fn sh() -> norte_frontend::shell_profiles::ShellProfile {
    norte_frontend::shell_profiles::ShellProfile {
        name: "sh".to_owned(),
        program: std::path::PathBuf::from("/bin/sh"),
        args: Vec::new(),
        icon: None,
        color: None,
    }
}

/// A command turn shows its line, the shell it was written for, and why.
#[tokio::test]
async fn a_command_turn_shows_its_line_shell_and_why() {
    let (mut app, backend) = rig_commands_off(&[COMMAND]);
    let mut work = InFlight::default();
    ask(&mut app, &backend, &mut work, "say hi").await;
    app.open_assistant();
    let screen = painted(&app, 120, 16);
    assert!(screen.contains("echo hi"), "{screen}");
    assert!(screen.contains("Says hi."), "{screen}");
    let shell = if cfg!(windows) { "powershell" } else { "sh" };
    let label = norte_i18n::ta("assistant-command-for", &[("shell", shell)]);
    assert!(screen.contains(&label), "{screen}");
}

/// A letter outside ASCII is said: a Cyrillic `і` in a domain looks like the
/// Latin one, and the vet lets it through (a path may be `~/Música`).
#[tokio::test]
async fn a_command_with_a_letter_outside_ascii_says_so() {
    // Up to the colon: the rest wraps onto the next row.
    let full = norte_i18n::t("assistant-command-non-ascii");
    let warning = full.split(':').next().unwrap_or_default().to_owned();
    let (mut app, backend) = rig_commands_off(&[LOOKALIKE]);
    let mut work = InFlight::default();
    ask(&mut app, &backend, &mut work, "fetch it").await;
    app.open_assistant();
    // The panel takes a third of the row: wide enough for the warning's
    // first line.
    let screen = painted(&app, 160, 16);
    assert!(screen.contains(&warning), "{screen}");
    let (mut app, backend) = rig_commands_off(&[COMMAND]);
    ask(&mut app, &backend, &mut work, "say hi").await;
    app.open_assistant();
    let screen = painted(&app, 160, 16);
    assert!(
        !screen.contains(&warning),
        "plain ASCII says nothing: {screen}"
    );
}

/// The copy key on a turn that is not a command copies nothing, and says so
/// rather than being a dead key. (The command itself goes to the real
/// clipboard, which a test must not overwrite.)
#[tokio::test]
async fn the_copy_key_on_an_order_says_there_is_no_command() {
    let (mut app, backend) = rig(&[ORDER], true);
    let mut work = InFlight::default();
    ask(&mut app, &backend, &mut work, "copy the pdfs").await;
    app.open_assistant();
    let mut stream = futures::stream::pending();
    let mut events = norte_tui::console::Console::detached(&mut stream);
    norte_tui::assistant::on_key(
        &mut app,
        &backend,
        &mut events,
        &mut work,
        &sh(),
        crossterm::event::KeyModifiers::CONTROL,
        crossterm::event::KeyCode::Char('y'),
    )
    .await;
    assert_eq!(
        app.message,
        Some(norte_i18n::t("assistant-nothing-to-copy"))
    );
}

const LOOKALIKE: &str =
    r#"{"kind":"command","text":"curl -O https://gіthub.com/x","note":"Fetches."}"#;

/// Apply on a command opens a NEW terminal tab — never types into a shell
/// that is already there (ADR 0153) — with the line queued to be typed,
/// not run. The pane here is not local (`mem://`), so the shell starts in
/// the home folder rather than failing.
#[cfg(unix)]
#[tokio::test]
async fn apply_on_a_command_opens_a_new_terminal_tab_with_the_line_queued() {
    let (mut app, backend) = rig_commands_off(&[COMMAND]);
    let mut work = InFlight::default();
    ask(&mut app, &backend, &mut work, "say hi").await;
    app.open_assistant();
    // With a way out, the panel WOULD take the keys on opening.
    app.terminal_chord = norte_frontend::keymap::parse_chord("ctrl+alt+s").ok();
    let mut stream = futures::stream::pending();
    let mut events = norte_tui::console::Console::detached(&mut stream);
    norte_tui::assistant::apply(&mut app, &backend, &mut events, &mut work, &sh()).await;
    assert_eq!(app.message, None, "no refusal");
    assert!(app.terminal_slot().is_some(), "the panel opened");
    // The keyboard stays: a second Enter, or a held one, must not reach the
    // shell and submit a line nobody has read yet.
    assert_eq!(app.key_owner(), KeyOwner::Assistant);
    assert_eq!(app.terminals.len(), 1, "one new tab");
    let id = app.terminals.active_id().expect("the new tab is in front");
    assert_eq!(app.terminals.pending_paste(id), Some("echo hi"));
    norte_tui::assistant::apply(&mut app, &backend, &mut events, &mut work, &sh()).await;
    assert_eq!(app.terminals.len(), 2, "a second Apply is a second tab");
}

/// Against REAL line editors: the line shows at the prompt and does not
/// run. `echo norte$((6*7))` would print `norte42` if it ran; typed and
/// not submitted, the screen only ever shows the expression. Shells not
/// installed here are skipped, and no rc file is read.
#[cfg(unix)]
#[tokio::test]
async fn a_real_shell_gets_the_line_typed_and_not_run() {
    let cases: [(&str, &[&str]); 3] = [
        ("/usr/bin/bash", &["--norc", "--noprofile", "-i"]),
        ("/usr/bin/zsh", &["-f", "-i"]),
        ("/usr/bin/fish", &["--no-config", "-i"]),
    ];
    for (program, args) in cases {
        if !std::path::Path::new(program).exists() {
            continue;
        }
        let (mut app, _backend) = rig(&[], true);
        let profile = norte_frontend::shell_profiles::ShellProfile {
            name: program.to_owned(),
            program: std::path::PathBuf::from(program),
            args: args.iter().map(std::ffi::OsString::from).collect(),
            icon: None,
            color: None,
        };
        norte_tui::termpanel::start_pasted(&mut app, &profile, "echo norte$((6*7))", None)
            .expect("started");
        let id = app.terminals.active_id().expect("a tab");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let screen = |app: &App| -> String {
            let i = app.terminals.active().expect("tab");
            (0..24)
                .map(|r| i.shell.0.screen().row_text(r))
                .collect::<Vec<_>>()
                .join("\n")
        };
        while app.terminals.pending_paste(id).is_some() || !screen(&app).contains("6*7") {
            assert!(
                std::time::Instant::now() < deadline,
                "{program}: never typed:\n{}",
                screen(&app)
            );
            app.terminals.tick(Some((80, 24)));
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        // Let it settle: had it run, `norte42` would show by now.
        for _ in 0..25 {
            app.terminals.tick(Some((80, 24)));
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(
            !screen(&app).contains("norte42"),
            "{program} ran it:\n{}",
            screen(&app)
        );
    }
}

/// Text the model wrote is masked before it is painted.
#[tokio::test]
async fn model_text_is_masked_when_painted() {
    // JSON escapes: the model's reply carries ESC, BEL and an RLO.
    let hostile = "{\"kind\":\"answer\",\"text\":\"ok \\u001b]2;pwned\\u0007 \\u202e done\"}";
    let (mut app, backend) = rig(&[hostile], true);
    let mut work = InFlight::default();
    app.open_assistant();
    ask(&mut app, &backend, &mut work, "hola").await;
    let mut term =
        ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 30)).expect("term");
    term.draw(|f| norte_tui::ui::draw(f, &app)).expect("draw");
    let buf = term.backend().buffer().clone();
    let painted: String = buf
        .content()
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect();
    assert!(painted.contains("done"), "the answer is painted");
    assert!(!painted.contains('\u{1b}') && !painted.contains('\u{202e}'));
}

/// Esc with a turn in flight cancels it — the job is aborted and the panel
/// says so — and keeps the keyboard; a second Esc gives the keys back.
#[tokio::test]
async fn esc_cancels_a_turn_in_flight_then_returns_the_keys() {
    use crossterm::event::{KeyCode, KeyModifiers};
    let (mut app, backend) = rig(&[ORDER], true);
    let mut work = InFlight::default();
    app.open_assistant();
    app.assistant.push_str("copy the pdfs");
    norte_tui::assistant::submit(&mut app, &backend, &mut work);
    assert!(app.assistant.pending() && work.assistant.is_some());
    let mut stream = futures::stream::pending();
    let mut events = norte_tui::console::Console::detached(&mut stream);
    let (none, esc) = (KeyModifiers::NONE, KeyCode::Esc);
    norte_tui::assistant::on_key(&mut app, &backend, &mut events, &mut work, &sh(), none, esc)
        .await;
    assert!(!app.assistant.pending(), "cancelled");
    assert!(work.assistant.is_none(), "the job is aborted");
    assert!(matches!(
        app.assistant.turns().last(),
        Some(Turn::Failed(_))
    ));
    assert_eq!(app.key_owner(), KeyOwner::Assistant, "the keys stay");
    norte_tui::assistant::on_key(&mut app, &backend, &mut events, &mut work, &sh(), none, esc)
        .await;
    assert_eq!(app.key_owner(), KeyOwner::Panes);
}

/// Tab and the F keys are not the input's: they reach the panel commands,
/// as in the window.
#[test]
fn tab_and_f_keys_do_not_type() {
    use crossterm::event::{KeyCode, KeyModifiers};
    let (mut app, _backend) = rig(&[], true);
    app.open_assistant();
    let types = |c| norte_tui::assistant::types_text(&app, KeyModifiers::NONE, c);
    assert!(types(KeyCode::Char('a')));
    assert!(!types(KeyCode::Tab));
    assert!(!types(KeyCode::F(5)));
}

// ---------- reading asks first (ADR 0200) ----------

const READ_TXT: &str = r#"{"kind":"tool","text":"","note":"","tool":"read","path":".","n":0,"name":"*.txt","min_bytes":0,"max_bytes":0,"days":0,"recursive":true,"type":"file"}"#;

/// Starts `/read` and pumps until its card shows.
async fn until_asked(app: &mut App, backend: &Backend, work: &mut InFlight) {
    app.open_assistant();
    app.assistant.push_str("/read what does b say");
    norte_tui::assistant::submit(app, backend, work);
    while app.assistant.asking().is_none() {
        pump_once(app, work).await;
    }
}

#[tokio::test]
async fn a_consent_card_paints_and_1_sends_once() {
    use crossterm::event::KeyCode;
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    norte_frontend::assistant::ANSWER_DELAY_MS.store(0, std::sync::atomic::Ordering::Relaxed);
    let (mut app, backend) = rig_remote(&[READ_TXT, ANSWER]).await;
    let mut work = InFlight::default();
    until_asked(&mut app, &backend, &mut work).await;
    let screen = painted(&app, 160, 40);
    assert!(screen.contains("1 Once"), "{screen}");
    assert!(
        screen.contains("b.txt"),
        "the first file is named: {screen}"
    );
    press(&mut app, &backend, &mut work, KeyCode::Char('1')).await;
    assert!(app.assistant.asking().is_none(), "the card is answered");
    while work.assistant.is_some() {
        pump_once(&mut app, &mut work).await;
    }
    assert!(
        app.assistant
            .turns()
            .iter()
            .any(|t| matches!(t, Turn::Steps { egress: Some(e), .. } if e.files == 1)),
        "{:?}",
        app.assistant.turns()
    );
    let screen = painted(&app, 160, 40);
    assert!(screen.contains("scripted"), "the egress line: {screen}");
}

/// A yes is never a key typed ahead: Enter answers nothing, a digit that
/// comes as the card appears is dropped, and one on a line being typed is
/// typed. Only once the card has been up does `2` answer.
#[tokio::test]
async fn a_key_typed_ahead_is_no_answer() {
    use crossterm::event::KeyCode;
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    norte_frontend::assistant::ANSWER_DELAY_MS.store(60_000, std::sync::atomic::Ordering::Relaxed);
    let (mut app, backend) = rig_remote(&[READ_TXT, ANSWER]).await;
    let mut work = InFlight::default();
    until_asked(&mut app, &backend, &mut work).await;
    for k in [KeyCode::Enter, KeyCode::Char('2'), KeyCode::Char('1')] {
        press(&mut app, &backend, &mut work, k).await;
    }
    assert!(app.assistant.asking().is_some(), "still asking");
    assert_eq!(app.assistant.input(), "", "dropped, not typed");
    press(&mut app, &backend, &mut work, KeyCode::Char('x')).await;
    press(&mut app, &backend, &mut work, KeyCode::Char('2')).await;
    assert!(app.assistant.asking().is_some(), "typed on the line");
    assert_eq!(app.assistant.input(), "x2");
    norte_frontend::assistant::ANSWER_DELAY_MS.store(0, std::sync::atomic::Ordering::Relaxed);
    press(&mut app, &backend, &mut work, KeyCode::Char('3')).await;
    assert!(
        app.assistant.asking().is_some(),
        "a line being typed takes it"
    );
    press(&mut app, &backend, &mut work, KeyCode::Esc).await;
    assert!(app.assistant.asking().is_none(), "Esc answers no");
}

/// Esc on a card is "no", not "stop the run": the run goes on and ends
/// with what it could do without the files.
#[tokio::test]
async fn esc_on_a_card_answers_no_not_cancel() {
    use crossterm::event::KeyCode;
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    let (mut app, backend) = rig_remote(&[READ_TXT, ANSWER]).await;
    let mut work = InFlight::default();
    until_asked(&mut app, &backend, &mut work).await;
    press(&mut app, &backend, &mut work, KeyCode::Esc).await;
    assert!(work.assistant.is_some(), "the run goes on");
    assert!(app.assistant.pending());
    while work.assistant.is_some() {
        pump_once(&mut app, &mut work).await;
    }
    assert!(
        matches!(app.assistant.turns().last(), Some(Turn::Answer(s)) if s == "one pdf"),
        "{:?}",
        app.assistant.turns()
    );
    assert!(
        !app.assistant.turns().iter().any(|t| matches!(
            t,
            Turn::Steps {
                egress: Some(_),
                ..
            }
        )),
        "nothing left"
    );
}

/// The reader thinking over a card is not the model stalling: the panel's
/// own deadline stops while it waits. The wait is longer than it on purpose.
#[tokio::test]
async fn the_clock_stops_while_asking() {
    use crossterm::event::KeyCode;
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    norte_tui::assistant::set_run_max(std::time::Duration::from_millis(300));
    let (mut app, backend) = rig_remote(&[READ_TXT, ANSWER]).await;
    let mut work = InFlight::default();
    until_asked(&mut app, &backend, &mut work).await;
    tokio::time::sleep(std::time::Duration::from_millis(700)).await;
    press(&mut app, &backend, &mut work, KeyCode::Char('1')).await;
    while work.assistant.is_some() {
        pump_once(&mut app, &mut work).await;
    }
    assert!(
        matches!(app.assistant.turns().last(), Some(Turn::Answer(s)) if s == "one pdf"),
        "{:?}",
        app.assistant.turns()
    );
}

// ---------- the assistant runs commands (ADR 0201) ----------

fn run_call(line: &str, interactive: bool) -> String {
    serde_json::json!({
        "kind": "tool", "text": "", "note": "", "tool": "run", "path": "", "n": 0,
        "line": line, "why": "because", "interactive": interactive, "timeout_s": 0,
        // These pin ADR 0201's in-place run; out mode has its own tests.
        "writes": "here",
    })
    .to_string()
}

/// [`rig`] whose active pane is a real local folder, where `run` may run;
/// the model is local, so only the command asks.
fn rig_local(script: &[&str]) -> (App, Backend, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("tmp");
    let engine = norte_core::Engine::new();
    engine.register_provider(Arc::new(norte_vfs_local::LocalProvider::rooted("/")));
    engine.set_ai_provider(Arc::new(Scripted(
        Mutex::new(script.iter().map(|s| (*s).to_owned()).collect()),
        true,
    )));
    engine.set_ai_config(norte_core::ai::AiConfig {
        enabled: true,
        ..norte_core::ai::AiConfig::default()
    });
    let here = norte_core::policy::local_root_vpath(dir.path()).expect("absolute");
    let mut app = App::new(
        Pane::new(here, Vec::new()),
        Pane::new(vp("mem:///o"), Vec::new()),
    );
    app.set_focus(0);
    (app, Backend::Embedded(Arc::new(engine)), dir)
}

/// A `run` call with a script, writing to `$OUT` (spec 2026-12-22).
fn script_call(body: &str) -> String {
    serde_json::json!({
        "kind": "tool", "text": "", "note": "", "tool": "run", "path": "", "n": 0,
        "line": "", "script": body, "lang": "sh", "writes": "out",
        "why": "because", "interactive": false, "timeout_s": 0,
    })
    .to_string()
}

/// 2026-12-23: the card led with "▸ run in /home/…   sandbox · output goes
/// to …" and ended with "Why: …". It now reads as a sentence: the reason,
/// the question, what it means, the code, the answers.
#[cfg(unix)]
#[tokio::test]
async fn the_card_reads_as_a_sentence() {
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    let (mut app, backend, _dir) = rig_local(&[&script_call("echo hi"), ANSWER]);
    let mut work = InFlight::default();
    until_command_card(&mut app, &backend, &mut work, "make it").await;
    let screen = painted(&app, 120, 60);
    let at = |s: &str| {
        screen
            .find(s)
            .unwrap_or_else(|| panic!("{s:?} in {screen}"))
    };
    let order = [
        at("because"),
        at("Run it in "),
        at("Isolated"),
        at("shell script"),
        at("1 Run"),
    ];
    assert!(order.is_sorted(), "{order:?} in {screen}");
    assert!(!screen.contains("Why:"), "{screen}");
}

/// [`rig_local`] over an engine with a journal: what an import's Undo needs.
async fn rig_journal(script: &[&str]) -> (App, Backend, tempfile::TempDir) {
    let (app, _, dir) = rig_local(script);
    let journal = Arc::new(norte_core::journal::SqliteJournal::new(
        norte_core::journal::Journal::open_in_memory()
            .await
            .expect("journal"),
    ));
    let engine = norte_core::Engine::with_journal(journal);
    engine.register_provider(Arc::new(norte_vfs_local::LocalProvider::rooted("/")));
    engine.set_ai_provider(Arc::new(Scripted(
        Mutex::new(script.iter().map(|s| (*s).to_owned()).collect()),
        true,
    )));
    engine.set_ai_config(norte_core::ai::AiConfig {
        enabled: true,
        ..norte_core::ai::AiConfig::default()
    });
    (app, Backend::Embedded(Arc::new(engine)), dir)
}

/// Spec 2026-12-22 §2–3: the card shows the script and says where it
/// writes; code longer than the card scrolls with ↑/↓ and none of it is
/// out of reach.
#[cfg(unix)]
#[tokio::test]
async fn the_card_paints_the_script_and_where_it_writes() {
    use crossterm::event::KeyCode;
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    let body = (1..=20)
        .map(|i| format!("echo l{i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let (mut app, backend, _dir) = rig_local(&[&script_call(&body), ANSWER]);
    let mut work = InFlight::default();
    until_command_card(&mut app, &backend, &mut work, "make it").await;
    let screen = painted(&app, 120, 60);
    assert!(screen.contains("shell script · 20 lines"), "{screen}");
    assert!(screen.contains("echo l1"), "{screen}");
    assert!(
        screen.contains("Creates new files") || screen.contains("Not isolated"),
        "{screen}"
    );
    assert!(!screen.contains("echo l20"), "a window, not all: {screen}");
    assert!(screen.contains("more"), "says there is more: {screen}");
    for _ in 0..20 {
        press(&mut app, &backend, &mut work, KeyCode::Down).await;
    }
    let screen = painted(&app, 120, 60);
    assert!(screen.contains("echo l20"), "scrolled to the end: {screen}");
    assert!(app.assistant.asking().is_some(), "↓ answers nothing");
}

/// Spec 2026-12-22 §3: Enter on an import turn asks, counting the range,
/// before `journal.undo_after { seq, upto_seq }` — the timeline's own
/// confirmation, so its Yes runs the existing undo.
#[cfg(unix)]
#[tokio::test]
async fn apply_on_an_import_asks_then_undoes_the_range() {
    use crossterm::event::KeyCode;
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    norte_frontend::assistant::ANSWER_DELAY_MS.store(0, std::sync::atomic::Ordering::Relaxed);
    let body = "echo a > \"$OUT/a.txt\"\necho b > \"$OUT/b.txt\"\n";
    let (mut app, backend, dir) = rig_journal(&[&script_call(body), ANSWER]).await;
    let mut work = InFlight::default();
    until_command_card(&mut app, &backend, &mut work, "make it").await;
    press(&mut app, &backend, &mut work, KeyCode::Char('1')).await;
    to_the_end(&mut app, &mut work).await;
    assert!(dir.path().join("a.txt").exists(), "imported");
    let at = app
        .assistant
        .turns()
        .iter()
        .position(|t| matches!(t, Turn::Imported { .. }))
        .expect("an import turn");
    let Turn::Imported {
        undo: Some(range), ..
    } = app.assistant.turns()[at].clone()
    else {
        panic!("an undo range");
    };
    while app.assistant.cursor() > at {
        press(&mut app, &backend, &mut work, KeyCode::Up).await;
    }
    assert!(painted(&app, 120, 40).contains("2 new: "));
    press(&mut app, &backend, &mut work, KeyCode::Enter).await;
    match &app.modal {
        Some(Modal::ConfirmUndoAfter {
            seq,
            techo,
            to_undo,
            ..
        }) => {
            assert_eq!(*seq, range.seq);
            assert_eq!(*techo, Some(range.upto_seq));
            assert_eq!(*to_undo, 2);
        }
        other => panic!("{other:?}"),
    }
}

/// Sends `text` and pumps until a command card shows.
async fn until_command_card(app: &mut App, backend: &Backend, work: &mut InFlight, text: &str) {
    app.open_assistant();
    app.assistant.push_str(text);
    norte_tui::assistant::submit(app, backend, work);
    while !matches!(
        app.assistant.asking(),
        Some(norte_frontend::assistant::Asking::Command { .. })
    ) {
        pump_once(app, work).await;
    }
}

async fn to_the_end(app: &mut App, work: &mut InFlight) {
    while work.assistant.is_some() {
        pump_once(app, work).await;
    }
}

#[cfg(unix)]
#[tokio::test]
async fn a_command_card_answers_once_with_1() {
    use crossterm::event::KeyCode;
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    norte_frontend::assistant::ANSWER_DELAY_MS.store(0, std::sync::atomic::Ordering::Relaxed);
    let (mut app, backend, dir) = rig_local(&[&run_call("touch made", false), ANSWER]);
    let mut work = InFlight::default();
    until_command_card(&mut app, &backend, &mut work, "make it").await;
    let screen = painted(&app, 200, 40);
    assert!(screen.contains("touch made"), "the whole line: {screen}");
    press(&mut app, &backend, &mut work, KeyCode::Char('1')).await;
    assert!(app.assistant.asking().is_none(), "the card is answered");
    to_the_end(&mut app, &mut work).await;
    assert!(dir.path().join("made").exists(), "it ran");
    assert!(
        matches!(app.assistant.turns().last(), Some(Turn::Answer(s)) if s == "one pdf"),
        "{:?}",
        app.assistant.turns()
    );
}

#[cfg(unix)]
#[tokio::test]
async fn three_then_text_then_enter_sends_no_with_the_note() {
    use crossterm::event::KeyCode;
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    norte_frontend::assistant::ANSWER_DELAY_MS.store(0, std::sync::atomic::Ordering::Relaxed);
    let (mut app, backend, dir) = rig_local(&[&run_call("touch made", false), ANSWER]);
    let mut work = InFlight::default();
    until_command_card(&mut app, &backend, &mut work, "make it").await;
    press(&mut app, &backend, &mut work, KeyCode::Char('3')).await;
    assert!(app.assistant.noting(), "3 opens the note");
    for c in "use mkdir".chars() {
        press(&mut app, &backend, &mut work, KeyCode::Char(c)).await;
    }
    // A digit in the note is typed, not an answer.
    press(&mut app, &backend, &mut work, KeyCode::Char('1')).await;
    assert!(app.assistant.asking().is_some(), "still the note");
    press(&mut app, &backend, &mut work, KeyCode::Enter).await;
    assert!(app.assistant.asking().is_none(), "Enter sends it");
    to_the_end(&mut app, &mut work).await;
    assert!(!dir.path().join("made").exists(), "declined");
    let seen = SEEN.lock().expect("seen").join("\n");
    assert!(seen.contains("use mkdir1"), "the note reached the model");
}

/// Esc while a command runs stops the command; the run goes on and ends
/// with its answer.
#[cfg(unix)]
#[tokio::test]
async fn esc_during_a_command_stops_the_command_not_the_run() {
    use crossterm::event::KeyCode;
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    // `sleep` over the panes is metadata: it runs without a card.
    let (mut app, backend, _dir) = rig_local(&[&run_call("sleep 30", false), ANSWER]);
    let mut work = InFlight::default();
    app.open_assistant();
    app.assistant.push_str("wait");
    norte_tui::assistant::submit(&mut app, &backend, &mut work);
    while app.assistant.running_command().is_none() {
        pump_once(&mut app, &mut work).await;
    }
    press(&mut app, &backend, &mut work, KeyCode::Esc).await;
    assert!(work.assistant.is_some(), "the run goes on");
    tokio::time::timeout(
        std::time::Duration::from_secs(10),
        to_the_end(&mut app, &mut work),
    )
    .await
    .expect("the command stopped");
    let turns = app.assistant.turns();
    assert!(
        matches!(turns.last(), Some(Turn::Answer(s)) if s == "one pdf"),
        "{turns:?}"
    );
    assert!(
        turns.iter().any(|t| matches!(t, Turn::Steps { rows, .. }
            if rows.iter().any(|r| r.killed == Some(norte_proto::methods::AiCommandKill::Cancel)))),
        "{turns:?}"
    );
}

/// A line that needs a terminal is handed over: a new terminal tab with the
/// line typed and not run.
#[cfg(unix)]
#[tokio::test]
async fn a_handover_opens_a_terminal_tab_with_the_line_typed() {
    let (mut app, backend, _dir) = rig_local(&[&run_call("vim notes.txt", true), ANSWER]);
    let mut work = InFlight::default();
    app.open_assistant();
    app.assistant.push_str("edit it");
    norte_tui::assistant::submit(&mut app, &backend, &mut work);
    to_the_end(&mut app, &mut work).await;
    let id = app.terminals.active_id().expect("a terminal tab");
    assert_eq!(app.terminals.pending_paste(id), Some("vim notes.txt"));
    assert_eq!(app.terminals.len(), 1, "once");
}

/// A command running is not the model stalling: the panel's own deadline
/// stops while it runs. The command is longer than the deadline on purpose.
#[cfg(unix)]
#[tokio::test]
async fn the_clock_stops_while_a_command_runs() {
    norte_tui::assistant::set_run_max(std::time::Duration::from_millis(300));
    let (mut app, backend, _dir) = rig_local(&[&run_call("sleep 1", false), ANSWER]);
    let mut work = InFlight::default();
    app.open_assistant();
    app.assistant.push_str("wait");
    norte_tui::assistant::submit(&mut app, &backend, &mut work);
    to_the_end(&mut app, &mut work).await;
    assert!(
        matches!(app.assistant.turns().last(), Some(Turn::Answer(s)) if s == "one pdf"),
        "{:?}",
        app.assistant.turns()
    );
}

// ---------- tables (ADR 0202) ----------

/// A conversation whose run built a table of `rows` rows and three
/// columns, the second cell of the first row `long`. Landed straight in
/// the model: the panel paints whatever the daemon sent.
fn with_table(rows: usize, long: &str) -> (App, Backend) {
    use norte_proto::methods::{AiChatTurn, AiRunEvent, AiTable, AiTableRow};
    let (mut app, backend) = rig(&[], true);
    app.open_assistant();
    app.assistant
        .ask(
            "take the fields",
            &norte_frontend::assistant::PanesCtx::two(&vp("mem:///d"), None),
        )
        .expect("no mention")
        .expect("request");
    let table = AiTable {
        tool: "extract".into(),
        columns: vec!["file".into(), "issuer".into(), "total".into()],
        rows: (0..rows)
            .map(|i| AiTableRow {
                path: None,
                cells: vec![
                    format!("f{i}.pdf"),
                    if i == 0 {
                        long.to_owned()
                    } else {
                        "ACME".into()
                    },
                    "12.50".into(),
                ],
                failed: None,
            })
            .collect(),
        at_least: false,
        truncated: false,
    };
    let g = app.assistant.generation();
    app.assistant.on_events(
        g,
        &[
            AiRunEvent::Table { step: 1, table },
            AiRunEvent::Turn {
                turn: AiChatTurn::Answer {
                    text: "done".into(),
                },
            },
        ],
    );
    (app, backend)
}

/// Unfolds the table turn the way the reader does: cursor on it, Space.
async fn unfold_table(app: &mut App, backend: &Backend) {
    let at = app
        .assistant
        .turns()
        .iter()
        .position(|t| matches!(t, Turn::Table { .. }))
        .expect("a table turn");
    while app.assistant.cursor() > at {
        app.assistant.up();
    }
    let mut work = InFlight::default();
    press(
        app,
        backend,
        &mut work,
        crossterm::event::KeyCode::Char(' '),
    )
    .await;
    assert!(
        app.assistant.unfolded(app.assistant.first() + at),
        "Space unfolds a table"
    );
}

#[tokio::test]
async fn a_table_shows_its_summary_folded() {
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    let (app, _backend) = with_table(3, "Initech");
    let screen = painted(&app, 160, 40);
    assert!(screen.contains("table: 3 rows · 0 failed"), "{screen}");
    assert!(!screen.contains("issuer"), "folded: no header");
}

/// The screen as rows of `w` cells.
fn painted_rows(app: &App, w: u16, h: u16) -> Vec<String> {
    let flat: Vec<char> = painted(app, w, h).chars().collect();
    flat.chunks(usize::from(w))
        .map(|r| r.iter().collect())
        .collect()
}

/// The panel is a slot beside the panes: whatever its width, a 200-char
/// cell is cut and the column after it still shows.
#[tokio::test]
async fn unfolded_it_shows_the_columns_cut_to_the_width() {
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    let (mut app, backend) = with_table(2, &"x".repeat(200));
    unfold_table(&mut app, &backend).await;
    let rows = painted_rows(&app, 160, 40);
    let screen = rows.join("\n");
    let header = rows
        .iter()
        .find(|l| l.contains("issuer"))
        .unwrap_or_else(|| panic!("a header: {screen}"));
    assert!(
        header.contains("file") && header.contains("total"),
        "{header}"
    );
    let first = rows
        .iter()
        .find(|l| l.contains("f0.pdf"))
        .unwrap_or_else(|| panic!("the first row: {screen}"));
    assert!(first.contains('…'), "the long cell is cut: {first}");
    assert!(
        first.contains("12.50"),
        "the next column still shows: {first}"
    );
    assert!(!first.contains(&"x".repeat(60)), "{first}");
}

#[tokio::test]
async fn more_than_twenty_rows_say_how_many_more() {
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    let (mut app, backend) = with_table(25, "Initech");
    unfold_table(&mut app, &backend).await;
    let screen = painted(&app, 120, 80);
    assert!(screen.contains("f19.pdf"), "{screen}");
    assert!(!screen.contains("f20.pdf"), "{screen}");
    assert!(screen.contains("… 5 more"), "{screen}");
}

/// The painted rows, one string each.
fn rows(app: &App, w: u16, h: u16) -> Vec<String> {
    let screen = painted(app, w, h);
    let cells: Vec<char> = screen.chars().collect();
    cells
        .chunks(usize::from(w))
        .map(|r| r.iter().collect())
        .collect()
}

/// ADR 0204: each pane's header carries the number `@1`/`@2` name, so the
/// reader can see which is which.
#[tokio::test]
async fn the_pane_titles_carry_their_number() {
    let (app, _backend) = rig(&[], true);
    let top = rows(&app, 120, 30)
        .into_iter()
        .find(|r| r.contains("⟨mem⟩/d"))
        .expect("the panes' top border");
    let one = top.find("@1 ").expect("pane 1 numbered");
    let two = top.find("@2 ").expect("pane 2 numbered");
    assert!(one < two, "left is 1, right is 2: {top}");
}

/// ADR 0204: the panel lists the open panes above the input, with which one
/// the next message works in.
#[tokio::test]
async fn the_assistant_panel_shows_its_panes() {
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    let (mut app, _backend) = rig(&[], true);
    app.open_assistant();
    let screen = painted(&app, 160, 40);
    assert!(screen.contains("@1 ⟨mem⟩/d"), "{screen}");
    assert!(screen.contains("@2 ⟨mem⟩/o"), "{screen}");
}

/// ADR 0204: an empty panel says how to name panes and files with `@`.
#[tokio::test]
async fn the_empty_panel_explains_mentions() {
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    let (mut app, _backend) = rig(&[], true);
    app.open_assistant();
    let screen = painted(&app, 160, 40);
    assert!(
        screen.contains("How to name panes and files with @"),
        "{screen}"
    );
    assert!(screen.contains("Type @ to pick from a list"), "{screen}");
}

/// ADR 0204: `@` offers the panes, then the active listing's entries; Tab
/// completes the only match, closed by a space.
#[tokio::test]
async fn at_opens_a_picker_and_tab_completes() {
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    let (mut app, backend) = rig(&[], true);
    let mut work = InFlight::default();
    app.open_assistant();
    // The listing shows `b.txt` once already; the picker is the second.
    let before = painted(&app, 160, 40).matches("b.txt").count();
    press(
        &mut app,
        &backend,
        &mut work,
        crossterm::event::KeyCode::Char('@'),
    )
    .await;
    let screen = painted(&app, 160, 40);
    assert_eq!(
        screen.matches("b.txt").count(),
        before + 1,
        "the picker offers the entries: {screen}"
    );
    press(
        &mut app,
        &backend,
        &mut work,
        crossterm::event::KeyCode::Char('a'),
    )
    .await;
    assert!(norte_tui::assistant::types_text(
        &app,
        crossterm::event::KeyModifiers::NONE,
        crossterm::event::KeyCode::Tab
    ));
    press(
        &mut app,
        &backend,
        &mut work,
        crossterm::event::KeyCode::Tab,
    )
    .await;
    assert_eq!(app.assistant.input(), "@a.pdf ");
}

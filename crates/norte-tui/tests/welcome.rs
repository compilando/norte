//! The first-run welcome, full screen (ADR 0209): what is painted, what a
//! click hits, and that the API key never reaches the screen.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use norte_frontend::tour::Stop;
use norte_frontend::wizard::{Button, Outcome, Step, Wizard, WizardInit};
use norte_proto::{Entry, EntryKind, Segment, VPath};
use norte_tui::app::{App, Pane};
use norte_tui::ui;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;

fn app(lang: norte_i18n::Lang) -> App {
    let _ = norte_i18n::force(lang);
    let dir = VPath::parse("file:///casa").expect("wire");
    let entries: Vec<Entry> = (0..3)
        .map(|i| Entry {
            attrs: std::collections::BTreeMap::new(),
            path: dir
                .join(Segment::new(format!("listed{i:02}").into_bytes()).expect("segment"))
                .clone(),
            kind: EntryKind::File,
            size: Some(1),
            mtime_ms: None,
        })
        .collect();
    let mut app = App::new(
        Pane::new(dir.clone(), entries.clone()),
        Pane::new(dir, entries),
    );
    app.wizard = Some(Wizard::new(WizardInit {
        presets: vec!["orthodox".into(), "vim".into(), "krusader".into()],
        themes: vec!["default".into(), "nord".into()],
        languages: vec![norte_i18n::Lang::En, norte_i18n::Lang::Es],
        current_lang: Some(lang),
        current_preset: "orthodox".into(),
        current_theme: "default".into(),
        current_layout: None,
        layout_customised: false,
        icons: true,
    }));
    app
}

fn painted(app: &mut App, w: u16, h: u16) -> Vec<String> {
    app.last_frame = Some(Rect::new(0, 0, w, h));
    let mut t = Terminal::new(TestBackend::new(w, h)).expect("term");
    t.draw(|f| ui::draw(f, app)).expect("draw");
    let buf = t.backend().buffer();
    (0..h)
        .map(|y| {
            (0..w)
                .map(|x| buf[(x, y)].symbol().to_owned())
                .collect::<String>()
                .trim_end()
                .to_owned()
        })
        .collect()
}

fn key(app: &mut App, code: KeyCode) -> Option<Outcome> {
    norte_tui::wizard::apply_key(app, KeyEvent::new(code, KeyModifiers::NONE))
}

fn step(app: &App) -> Step {
    app.wizard.as_ref().expect("open").step()
}

fn walk_to(app: &mut App, to: Step) {
    while step(app) != to {
        let _ = key(app, KeyCode::Enter);
    }
}

fn click(app: &mut App, r: Rect) -> Option<Outcome> {
    norte_tui::wizard::on_mouse(
        app,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: r.x,
            row: r.y,
            modifiers: KeyModifiers::NONE,
        },
    )
}

#[test]
fn the_body_is_not_painted_under_the_welcome() {
    let mut app = app(norte_i18n::Lang::En);
    let screen = painted(&mut app, 120, 40).join("\n");
    assert!(!screen.contains("listed00"), "{screen}");
    assert!(screen.contains("n o r t e"), "{screen}");
}

#[test]
fn the_lead_is_never_cut_mid_word() {
    for (w, h) in [(120, 40), (80, 24), (60, 20)] {
        let mut app = app(norte_i18n::Lang::Es);
        walk_to(&mut app, Step::Look);
        let screen = painted(&mut app, w, h).join(" ");
        let lead = norte_i18n::t_in(norte_i18n::Lang::Es, "wizard-lead-look");
        for word in lead.split_whitespace() {
            assert!(screen.contains(word), "{w}x{h}: «{word}» missing\n{screen}");
        }
    }
}

#[test]
fn a_wide_screen_shows_the_preview_and_a_narrow_one_the_position() {
    let mut app = app(norte_i18n::Lang::En);
    walk_to(&mut app, Step::Panels);
    let wide = painted(&mut app, 120, 40).join("\n");
    assert!(
        wide.contains("README.md"),
        "the miniature is there:\n{wide}"
    );
    let narrow = painted(&mut app, 60, 20).join("\n");
    assert!(narrow.contains("/8 · Panels"), "{narrow}");
    assert!(!narrow.contains("README.md"), "no preview at 60:\n{narrow}");
}

/// Wide but short: a side miniature squeezed into a few rows reads as
/// broken, so below 20 rows there is none.
#[test]
fn a_short_wide_screen_has_no_side_preview() {
    let mut app = app(norte_i18n::Lang::En);
    walk_to(&mut app, Step::Panels);
    let screen = painted(&mut app, 130, 15).join("\n");
    assert!(!screen.contains("README.md"), "{screen}");
}

/// The step list never silently drops the step you are on.
#[test]
fn the_current_step_is_always_listed() {
    let mut app = app(norte_i18n::Lang::En);
    walk_to(&mut app, Step::Done);
    let screen = painted(&mut app, 100, 13).join("\n");
    assert!(screen.contains("▸ Ready"), "{screen}");
}

/// On Look at 80×13, the themes win over the lead: what you are choosing
/// must be on screen.
#[test]
fn the_rows_win_over_the_lead() {
    let mut app = app(norte_i18n::Lang::En);
    walk_to(&mut app, Step::Look);
    let screen = painted(&mut app, 80, 13).join("\n");
    assert!(screen.contains("nord"), "{screen}");
}

/// A row's detail that does not fit is cut at a word, with `…`.
#[test]
fn a_detail_is_cut_at_a_word() {
    let mut app = app(norte_i18n::Lang::Es);
    walk_to(&mut app, Step::Panels);
    let rows = norte_frontend::wizard::LAYOUTS;
    let details: Vec<String> = rows
        .iter()
        .map(|l| norte_i18n::t_in(norte_i18n::Lang::Es, &format!("wizard-layout-{l}")))
        .collect();
    let screen = painted(&mut app, 50, 24);
    let mut seen = 0;
    for line in screen.iter().filter(|l| rows.iter().any(|r| l.contains(r))) {
        // After the label: the row starts with the cursor marker's spaces.
        let body = line.trim_start_matches([' ', '▸']);
        let Some(at) = body.find("   ") else {
            continue;
        };
        let detail = body[at..].trim();
        if detail.is_empty() {
            continue;
        }
        seen += 1;
        assert!(
            details.iter().any(|d| d == detail) || detail.ends_with('…'),
            "cut mid-word: «{line}»"
        );
    }
    assert!(seen > 0, "no detail painted at 50 columns");
}

#[test]
fn a_tiny_screen_is_still_answerable() {
    let mut app = app(norte_i18n::Lang::En);
    let screen = painted(&mut app, 38, 11).join("\n");
    let start = norte_i18n::t_in(norte_i18n::Lang::En, "wizard-welcome-start");
    assert!(screen.contains(&start[..10]), "{screen}");
    assert!(screen.contains("[Esc]"), "how to leave is said:\n{screen}");
}

#[test]
fn clicking_next_advances_and_a_done_step_jumps_back() {
    let mut app = app(norte_i18n::Lang::En);
    let _ = painted(&mut app, 120, 40);
    let zones = ui::welcome_zones(&app, Rect::new(0, 0, 120, 40));
    let next = zones
        .buttons
        .iter()
        .find(|(_, b)| *b == Button::Next)
        .expect("a Next button")
        .0;
    assert_eq!(click(&mut app, next), None);
    assert_eq!(step(&app), Step::Language);
    walk_to(&mut app, Step::Keys);
    let zones = ui::welcome_zones(&app, Rect::new(0, 0, 120, 40));
    let look = zones
        .steps
        .iter()
        .find(|(_, s)| *s == Step::Look)
        .expect("Look in the list")
        .0;
    let _ = click(&mut app, look);
    assert_eq!(step(&app), Step::Look);
}

#[test]
fn clicking_a_row_chooses_it() {
    let mut app = app(norte_i18n::Lang::En);
    walk_to(&mut app, Step::Look);
    let _ = painted(&mut app, 120, 40);
    let zones = ui::welcome_zones(&app, Rect::new(0, 0, 120, 40));
    let nord = zones.rows.iter().find(|(_, i)| *i == 1).expect("row 1").0;
    assert_eq!(click(&mut app, nord), None);
    assert_eq!(step(&app), Step::Look, "a click chooses; Next goes on");
    assert_eq!(app.wizard.as_ref().map(Wizard::cursor), Some(1));
}

#[test]
fn the_key_is_never_painted() {
    let mut app = app(norte_i18n::Lang::En);
    walk_to(&mut app, Step::Assistant);
    let _ = key(&mut app, KeyCode::Down); // the first provider
    let _ = key(&mut app, KeyCode::Enter);
    for c in "sk-secret-77".chars() {
        let _ = key(&mut app, KeyCode::Char(c));
    }
    let screen = painted(&mut app, 120, 40).join("\n");
    assert!(!screen.contains("sk-secret"), "{screen}");
    assert!(screen.contains("••••"), "dots say something was typed");
    assert!(!format!("{:?}", app.wizard).contains("sk-secret"));
}

#[test]
fn choosing_a_language_keeps_the_welcome_on_the_next_step() {
    let mut app = app(norte_i18n::Lang::En);
    let _ = key(&mut app, KeyCode::Enter);
    assert_eq!(step(&app), Step::Language);
    let _ = key(&mut app, KeyCode::Down);
    let out = key(&mut app, KeyCode::Enter);
    assert_eq!(out, Some(Outcome::Language("es".into())));
    assert_eq!(step(&app), Step::Look, "the welcome goes on");
}

#[test]
fn a_click_outside_every_zone_does_nothing() {
    let mut app = app(norte_i18n::Lang::En);
    let _ = painted(&mut app, 120, 40);
    assert_eq!(click(&mut app, Rect::new(119, 20, 1, 1)), None);
    assert_eq!(step(&app), Step::Welcome);
}

/// `app.setup` opens the welcome on what is in use: a reader who runs it
/// again must not see their layout offered as if they had none.
#[test]
fn app_setup_opens_the_welcome_on_current_values() {
    let dir = tempfile::tempdir().expect("tmp");
    std::fs::write(
        dir.path().join("norte.toml"),
        "[ui]\nlayout = \"krusader\"\n",
    )
    .expect("w");
    let cfg = norte_tui::config::load(&norte_config::Layers {
        dirs: vec![(dir.path().to_path_buf(), norte_config::Layer::User)],
    })
    .expect("cfg");
    let mut app = app(norte_i18n::Lang::En);
    app.wizard = None;
    let init = norte_tui::wizard::init(&app, &cfg);
    assert_eq!(init.current_layout.as_deref(), Some("krusader"));
    norte_tui::wizard::open(&mut app, &cfg);
    assert_eq!(step(&app), Step::Welcome);
}

/// Enter over the reset question answers no — the favorites' rule: a
/// stray Enter must not cost the reader their settings.
#[test]
fn setup_reset_asks_and_enter_cancels() {
    use norte_tui::app::{DialogOutcome, Modal, dialog_action};
    let m = Modal::ConfirmSetupReset;
    assert_eq!(
        dialog_action(&m, "dialog.confirm"),
        Some(DialogOutcome::Cancelled)
    );
    assert_eq!(
        dialog_action(&m, "dialog.cancel"),
        Some(DialogOutcome::Cancelled)
    );
    assert_eq!(
        dialog_action(&m, "dialog.approve"),
        Some(DialogOutcome::Confirmed)
    );
    assert_eq!(dialog_action(&m, "dialog.newer"), None);
}

#[tokio::test]
async fn setup_reset_approved_backs_up_keeps_favorites_and_opens_the_welcome() {
    let dir = tempfile::tempdir().expect("tmp");
    let file = dir.path().join("norte.toml");
    let before = "[ui]\ntheme = \"nord\"\n\n[[hotlist]]\nname = \"w\"\npath = \"file:///w\"\n";
    std::fs::write(&file, before).expect("w");
    let mut app = app(norte_i18n::Lang::En);
    app.wizard = None;
    norte_tui::wizard::reset_and_open(&mut app, dir.path().to_path_buf(), "20270101-120000".into())
        .await;
    let backup = dir.path().join("norte.toml.bak-20270101-120000");
    assert_eq!(std::fs::read_to_string(&backup).expect("backup"), before);
    let now = std::fs::read_to_string(&file).expect("file");
    assert!(
        now.contains("hotlist") && now.contains("file:///w"),
        "{now}"
    );
    assert!(!now.contains("nord"), "{now}");
    assert_eq!(step(&app), Step::Welcome);
    assert!(app.reload_soon);
    let msg = app.message.clone().expect("said");
    assert!(msg.contains("norte.toml.bak-20270101-120000"), "{msg}");
}

/// The tour: over the screen, the reader's chord in its note, Enter goes
/// on, a click too, Esc leaves.
#[test]
fn app_tour_opens_and_esc_leaves() {
    let mut app = app(norte_i18n::Lang::En);
    app.wizard = None;
    norte_tui::tour::open(&mut app);
    let first = painted(&mut app, 120, 40).join("\n");
    assert!(first.contains("1/6"), "{first}");
    assert!(
        first.contains("listed00"),
        "the screen stays under it:\n{first}"
    );
    norte_tui::tour::apply_key(&mut app, KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    let copy = painted(&mut app, 120, 40).join("\n");
    assert!(copy.contains("2/6") && copy.contains("F5"), "{copy}");
    let _ = norte_tui::mouse::handle(
        &mut app,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 3,
            row: 3,
            modifiers: KeyModifiers::NONE,
        },
    );
    assert!(painted(&mut app, 120, 40).join("\n").contains("3/6"));
    norte_tui::tour::apply_key(&mut app, KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    assert!(app.tour.is_none());
}

/// A question that arrives during the tour is never hidden under it, and a
/// click on it does not move the tour on.
#[test]
fn a_question_during_the_tour_stays_on_top() {
    let mut app = app(norte_i18n::Lang::En);
    app.wizard = None;
    norte_tui::tour::open(&mut app);
    app.modal = Some(norte_tui::app::Modal::ConfirmQuit);
    let shown = painted(&mut app, 120, 40).join("\n");
    assert!(!shown.contains("1/6"), "the tour waits:\n{shown}");
    let _ = norte_tui::mouse::handle(
        &mut app,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 3,
            row: 3,
            modifiers: KeyModifiers::NONE,
        },
    );
    assert_eq!(
        app.tour.as_ref().map(norte_frontend::tour::Tour::stop),
        Some(Stop::Listings)
    );
}

/// In each of the five layouts, every stop either lights something on
/// screen or says where to find it — never neither.
#[test]
fn every_stop_lights_its_area_or_says_where_it_is() {
    let screen = Rect::new(0, 0, 120, 40);
    for name in norte_frontend::wizard::LAYOUTS {
        let mut app = app(norte_i18n::Lang::En);
        app.wizard = None;
        app.set_layout(norte_frontend::layout::presets::tree(name).expect("preset"));
        let _ = painted(&mut app, 120, 40);
        let mut tour = norte_frontend::tour::Tour::new();
        loop {
            let (v, lit) = norte_tui::tour::view(&app, &tour, screen);
            if tour.stop().area().is_some() {
                assert!(
                    lit.is_some() != v.where_.is_some(),
                    "{name} {:?}: lit {lit:?}, where {:?}",
                    tour.stop(),
                    v.where_
                );
            }
            // And the RIGHT answer, not just one of the two.
            let expect_lit = match tour.stop() {
                Stop::Listings | Stop::CopyMove => true,
                Stop::Places => ["krusader", "explorer", "full"].contains(&name),
                _ => lit.is_some(),
            };
            assert_eq!(lit.is_some(), expect_lit, "{name} {:?}", tour.stop());
            if !tour.apply(norte_frontend::tour::TourInput::Next) {
                break;
            }
        }
    }
}

/// A second reset in the same second must not overwrite the first backup:
/// it says so and leaves everything as it was.
#[tokio::test]
async fn a_reset_that_cannot_back_up_touches_nothing() {
    let dir = tempfile::tempdir().expect("tmp");
    let file = dir.path().join("norte.toml");
    std::fs::write(&file, "[ui]\ntheme = \"nord\"\n").expect("w");
    std::fs::write(dir.path().join("norte.toml.bak-x"), "old").expect("w");
    let mut app = app(norte_i18n::Lang::En);
    app.wizard = None;
    norte_tui::wizard::reset_and_open(&mut app, dir.path().to_path_buf(), "x".into()).await;
    assert!(app.wizard.is_none());
    assert!(std::fs::read_to_string(&file).expect("f").contains("nord"));
    assert!(!app.reload_soon);
}

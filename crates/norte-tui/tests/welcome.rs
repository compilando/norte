//! The first-run welcome, full screen (ADR 0209): what is painted, what a
//! click hits, and that the API key never reaches the screen.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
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
    let _ = click(&mut app, nord);
    assert_eq!(step(&app), Step::Panels, "a click on a row confirms it");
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

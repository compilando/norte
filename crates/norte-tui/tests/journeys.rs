//! What a person does with the keyboard, end to end: every key goes through
//! the real chain (`keys::on_key`) with the shipped `orthodox` preset, over a
//! real embedded engine — no handler called directly, which is how the
//! routing bugs slipped past suites that were green.
//!
//! The family these pin: after visiting a panel, the listing the keys come
//! back to ANSWERS them. It broke more than once in the window (2026-12-25,
//! 2026-12-26) while every unit test passed.

use std::sync::Arc;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use norte_core::Engine;
use norte_core::backend::Backend;
use norte_frontend::keymap::{CATALOGUE, Effective, Resolver, Screen, presets};
use norte_proto::VPath;
use norte_testkit::MemProvider;
use norte_tui::app::{App, KeyOwner, Pane};
use norte_tui::jobs::InFlight;
use norte_vfs::Provider;

fn vp(wire: &str) -> VPath {
    VPath::parse(wire).expect("test wire")
}

/// A session at `mem:///` with folders `a`..`f` and a file, both panes
/// listed, the keys on the left one.
struct Rig {
    app: App,
    backend: Backend,
    work: InFlight,
    resolvers: [Resolver; 3],
}

async fn rig() -> Rig {
    let engine = Engine::new();
    let mem = Arc::new(MemProvider::new());
    engine.register_provider(Arc::clone(&mem) as Arc<dyn Provider>);
    for dir in ["a", "b", "c", "d", "e", "f"] {
        mem.mkdir(&vp(&format!("mem:///{dir}")))
            .await
            .expect("mkdir");
    }
    let sink = mem.write(&vp("mem:///z.txt")).await.expect("write");
    sink.commit().await.expect("commit");
    let root = vp("mem:///");
    let mut app = App::new(Pane::new(root.clone(), vec![]), Pane::new(root, vec![]));
    app.set_focus(0);
    let backend = Backend::Embedded(Arc::new(engine));
    let mut stream = futures::stream::pending::<std::io::Result<crossterm::event::Event>>();
    let mut events = norte_tui::console::Console::detached(&mut stream);
    let _ = norte_tui::refresh::refresh_panes(&mut app, &backend, &mut events).await;
    let src = presets::source("orthodox").expect("the preset exists");
    let kf = norte_frontend::keymap::parse_keymap(src).expect("the preset parses");
    let known: Vec<&str> = CATALOGUE.iter().map(|d| d.name).collect();
    let build = |s| Resolver::new(Effective::build_for(&kf, &[], &known, s).expect("merges"));
    Rig {
        app,
        backend,
        work: InFlight::default(),
        resolvers: [
            build(Screen::Browse),
            build(Screen::Viewer),
            build(Screen::Dialog),
        ],
    }
}

impl Rig {
    async fn press(&mut self, mods: KeyModifiers, code: KeyCode) {
        let cfg = norte_tui::config::load(&norte_config::Layers { dirs: vec![] }).expect("config");
        let mut cap = norte_tui::mouse::Capture::new();
        let mut stream = futures::stream::pending();
        let mut events = norte_tui::console::Console::detached(&mut stream);
        let [browse, viewer, dialog] = &mut self.resolvers;
        norte_tui::keys::on_key(
            &mut self.app,
            &self.backend,
            &mut cap,
            &mut events,
            browse,
            viewer,
            dialog,
            &mut Vec::new(),
            norte_i18n::Lang::En,
            norte_tui::nav::Mode::default(),
            norte_tui::config::ConfirmQuit::default(),
            &cfg,
            None,
            None,
            &mut self.work,
            KeyEvent::new(code, mods),
        )
        .await;
    }

    async fn key(&mut self, code: KeyCode) {
        self.press(KeyModifiers::NONE, code).await;
    }

    async fn alt(&mut self, c: char) {
        let shift = if c.is_ascii_uppercase() {
            KeyModifiers::SHIFT
        } else {
            KeyModifiers::NONE
        };
        self.press(KeyModifiers::ALT | shift, KeyCode::Char(c))
            .await;
    }

    /// Alt+O until `owner` has the keys; false if a whole lap missed it.
    async fn reach(&mut self, owner: KeyOwner) -> bool {
        for _ in 0..12 {
            if self.app.key_owner() == owner {
                return true;
            }
            self.alt('o').await;
        }
        self.app.key_owner() == owner
    }

    /// Down moves the cursor of the listing that has the keys.
    async fn arrows_move_the_listing(&mut self) -> bool {
        if self.app.key_owner() != KeyOwner::Panes {
            return false;
        }
        let pane = self.app.focus();
        let before = self.app.focused().cursor();
        self.key(KeyCode::Down).await;
        let moved = self.app.focus() == pane && self.app.focused().cursor() == before + 1;
        self.key(KeyCode::Up).await;
        moved && self.app.focused().cursor() == before
    }
}

/// The side panels of the orthodox preset, by the chord that opens them.
const PANELS: &[(char, KeyOwner)] = &[
    ('b', KeyOwner::Places),
    ('q', KeyOwner::Preview),
    ('j', KeyOwner::Processes),
    ('l', KeyOwner::Log),
    ('Y', KeyOwner::Assistant),
    ('z', KeyOwner::DiskMap),
    ('T', KeyOwner::Timeline),
    ('F', KeyOwner::Search),
    ('t', KeyOwner::Tree),
];

/// Every side panel: opened by its chord, reached with Alt+O, left by Esc,
/// by Tab or by the rest of the Alt+O lap — and the listing answers the
/// arrows again. The search panel keeps Tab: it walks its own fields.
#[tokio::test]
async fn every_panel_gives_the_arrows_back_to_the_listing() {
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    let mut failed = Vec::new();
    for &(chord, owner) in PANELS {
        for leave in ["esc", "tab", "alt+o"] {
            if leave == "tab" && owner == KeyOwner::Search {
                continue;
            }
            let mut r = rig().await;
            assert!(r.arrows_move_the_listing().await, "the rig");
            r.alt(chord).await;
            if !r.reach(owner).await {
                failed.push(format!("{owner:?}: Alt+O never reached it"));
                continue;
            }
            match leave {
                "esc" => r.key(KeyCode::Esc).await,
                "tab" => r.key(KeyCode::Tab).await,
                _ => {
                    r.alt('o').await;
                    let _ = r.reach(KeyOwner::Panes).await;
                }
            }
            if !r.arrows_move_the_listing().await {
                failed.push(format!(
                    "{owner:?} left by {leave}: {:?}",
                    r.app.key_owner()
                ));
            }
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// What paints over the panes — help, settings, the theme picker, the box,
/// a dialog, the viewer, the menu, the orders line, the quick search — is
/// shut with Esc, and the arrows move the listing again.
#[tokio::test]
async fn every_overlay_shuts_with_esc_and_gives_the_arrows_back() {
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    let none = KeyModifiers::NONE;
    let cases: &[(&str, KeyModifiers, KeyCode)] = &[
        ("help", none, KeyCode::F(1)),
        ("settings", none, KeyCode::F(11)),
        ("theme", KeyModifiers::ALT, KeyCode::Char('9')),
        ("box", KeyModifiers::CONTROL, KeyCode::Char('g')),
        ("mkdir", none, KeyCode::F(7)),
        ("menu", none, KeyCode::F(9)),
        ("orders", none, KeyCode::Char(':')),
        ("quick search", none, KeyCode::Char('/')),
    ];
    let mut failed = Vec::new();
    for &(what, mods, code) in cases {
        let mut r = rig().await;
        r.press(mods, code).await;
        if r.arrows_move_the_listing().await {
            failed.push(format!("{what}: did not open, or let the arrows through"));
        }
        r.key(KeyCode::Esc).await;
        if !r.arrows_move_the_listing().await {
            failed.push(format!("{what}: Esc left the arrows dead"));
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// The viewer on a file, and back: F3, Esc, and the cursor is still on the
/// file and answers.
#[tokio::test]
async fn the_viewer_and_back() {
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    let mut r = rig().await;
    r.key(KeyCode::End).await;
    let at = r.app.focused().cursor();
    r.key(KeyCode::F(3)).await;
    assert!(r.app.viewer.is_some(), "F3 opens the viewer");
    r.key(KeyCode::Esc).await;
    assert!(r.app.viewer.is_none(), "Esc closes it");
    assert_eq!(r.app.focused().cursor(), at);
    r.key(KeyCode::Up).await;
    assert_eq!(r.app.focused().cursor(), at - 1);
}

/// Into a folder and out, by keys only, the other pane walking on its own.
#[tokio::test]
async fn into_a_folder_out_and_the_other_pane() {
    let _ = norte_i18n::force(norte_i18n::Lang::En);
    let mut r = rig().await;
    let root = r.app.focused().dir().clone();
    r.key(KeyCode::Home).await;
    r.key(KeyCode::Down).await;
    r.key(KeyCode::Down).await;
    let folder = r.app.focused().cursor_entry().map(|e| e.path.clone());
    r.key(KeyCode::Enter).await;
    assert_ne!(r.app.focused().dir(), &root, "Enter went in");
    r.key(KeyCode::Backspace).await;
    assert_eq!(r.app.focused().dir(), &root, "Backspace came out");
    assert_eq!(
        r.app.focused().cursor_entry().map(|e| e.path.clone()),
        folder,
        "on the folder it left"
    );
    r.key(KeyCode::Tab).await;
    assert_eq!(r.app.focus(), 1);
    assert!(r.arrows_move_the_listing().await, "the other pane answers");
    r.key(KeyCode::Tab).await;
    assert_eq!(r.app.focus(), 0);
    assert!(r.arrows_move_the_listing().await);
}

//! Basic navigation, end to end through `dispatch` over a real embedded
//! engine: entering a folder and coming back — by the parent key, the `..`
//! row, or the trail — leaves the cursor ON that folder, also when the
//! folder you come back to changed while you were away.
//!
//! The last case is the one that broke (2026-12-24): the cursor memory kept
//! a ROW, and a home folder that gained a file put it one row off.

use std::sync::Arc;

use norte_core::Engine;
use norte_core::backend::Backend;
use norte_proto::VPath;
use norte_testkit::MemProvider;
use norte_tui::app::{App, Pane};
use norte_tui::keymap::Command;
use norte_vfs::Provider;

fn vp(wire: &str) -> VPath {
    VPath::parse(wire).expect("test wire")
}

/// `mem:///` with three folders and a file: `Musica`, `Videocapturas`,
/// `Zeta`, `a.txt`.
async fn rig() -> (App, Backend, Arc<MemProvider>) {
    let engine = Engine::new();
    let mem = Arc::new(MemProvider::new());
    engine.register_provider(Arc::clone(&mem) as Arc<dyn Provider>);
    for dir in ["Musica", "Videocapturas", "Zeta"] {
        mem.mkdir(&vp(&format!("mem:///{dir}")))
            .await
            .expect("mkdir");
    }
    let sink = mem.write(&vp("mem:///a.txt")).await.expect("write");
    sink.commit().await.expect("commit");
    let root = vp("mem:///");
    let mut app = App::new(Pane::new(root.clone(), vec![]), Pane::new(root, vec![]));
    app.set_focus(0);
    // `[ui] parent_entry`'s default, which a bare `App` does not apply.
    app.set_parent_row(true);
    let backend = Backend::Embedded(Arc::new(engine));
    let mut stream = futures::stream::pending::<std::io::Result<crossterm::event::Event>>();
    let mut events = norte_tui::console::Console::detached(&mut stream);
    let _ = norte_tui::refresh::refresh_panes(&mut app, &backend, &mut events).await;
    (app, backend, mem)
}

async fn run(app: &mut App, backend: &Backend, cmd: Command) {
    let cfg = norte_tui::config::load(&norte_config::Layers { dirs: vec![] }).expect("config");
    let mut stream = futures::stream::pending::<std::io::Result<crossterm::event::Event>>();
    let mut events = norte_tui::console::Console::detached(&mut stream);
    let _ = norte_tui::dispatch::dispatch(
        app,
        backend,
        &mut events,
        &[],
        norte_i18n::Lang::En,
        norte_tui::nav::Mode::default(),
        norte_tui::config::ConfirmQuit::default(),
        &cfg,
        cmd,
    )
    .await;
}

/// The cursor onto the entry called `name`.
fn point(app: &mut App, name: &str) {
    let want = app
        .focused()
        .dir()
        .join(norte_proto::Segment::new(name.as_bytes().to_vec()).expect("a name"));
    let i = app
        .focused()
        .entries()
        .iter()
        .position(|e| e.path == want)
        .unwrap_or_else(|| panic!("{name} is not listed"));
    app.focused_mut().set_cursor(i);
}

/// What is under the cursor, by name; `..` for the parent row.
fn under(app: &App) -> String {
    if app.focused().cursor_is_parent_row() {
        return "..".to_owned();
    }
    app.focused()
        .selected()
        .and_then(|e| e.path.file_name())
        .map(|n| String::from_utf8_lossy(n.as_bytes()).into_owned())
        .unwrap_or_default()
}

async fn enter_videocapturas(app: &mut App, backend: &Backend) {
    point(app, "Videocapturas");
    run(app, backend, Command::NavEnter).await;
    assert_eq!(app.focused().dir(), &vp("mem:///Videocapturas"));
}

#[tokio::test]
async fn the_parent_key_lands_on_the_folder_it_left() {
    let (mut app, backend, _mem) = rig().await;
    enter_videocapturas(&mut app, &backend).await;
    run(&mut app, &backend, Command::NavParent).await;
    assert_eq!(app.focused().dir(), &vp("mem:///"));
    assert_eq!(under(&app), "Videocapturas");
}

#[tokio::test]
async fn enter_on_the_parent_row_lands_on_the_folder_it_left() {
    let (mut app, backend, _mem) = rig().await;
    enter_videocapturas(&mut app, &backend).await;
    app.focused_mut().set_cursor(0);
    assert_eq!(under(&app), "..", "the listing starts on `..`");
    run(&mut app, &backend, Command::NavEnter).await;
    assert_eq!(app.focused().dir(), &vp("mem:///"));
    assert_eq!(under(&app), "Videocapturas");
}

#[tokio::test]
async fn back_lands_on_the_folder_and_forward_goes_into_it_again() {
    let (mut app, backend, _mem) = rig().await;
    enter_videocapturas(&mut app, &backend).await;
    run(&mut app, &backend, Command::NavBack).await;
    assert_eq!(app.focused().dir(), &vp("mem:///"));
    assert_eq!(under(&app), "Videocapturas");
    run(&mut app, &backend, Command::NavForward).await;
    assert_eq!(app.focused().dir(), &vp("mem:///Videocapturas"));
}

#[tokio::test]
async fn back_follows_the_folder_when_the_parent_gained_an_entry() {
    let (mut app, backend, mem) = rig().await;
    enter_videocapturas(&mut app, &backend).await;
    mem.mkdir(&vp("mem:///Descargas")).await.expect("mkdir");
    run(&mut app, &backend, Command::NavBack).await;
    assert_eq!(app.focused().dir(), &vp("mem:///"));
    assert_eq!(
        under(&app),
        "Videocapturas",
        "not the row it used to sit on"
    );
}

#[tokio::test]
async fn parent_follows_the_folder_when_the_parent_lost_an_entry() {
    let (mut app, backend, mem) = rig().await;
    enter_videocapturas(&mut app, &backend).await;
    mem.remove(&vp("mem:///Musica")).await.expect("rm");
    run(&mut app, &backend, Command::NavParent).await;
    assert_eq!(under(&app), "Videocapturas");
}

/// Back at the start of the trail stays put: nothing to go back to.
#[tokio::test]
async fn back_with_no_trail_stays_where_it_is() {
    let (mut app, backend, _mem) = rig().await;
    point(&mut app, "Zeta");
    run(&mut app, &backend, Command::NavBack).await;
    assert_eq!(app.focused().dir(), &vp("mem:///"));
    assert_eq!(under(&app), "Zeta");
}

//! Does a FOLDER fit at the destination (#149)? The listing carries no
//! size for one, so the transfer dialog counts it while it is open and
//! warns when the number lands — and the count dies with the dialog.

use norte_proto::VPath;
use norte_tui::app::{App, Modal, Pane, SpaceCount, TransferKind};
use tokio::sync::watch;

fn vp(wire: &str) -> VPath {
    let _ = norte_i18n::force(norte_i18n::Lang::Es);
    VPath::parse(wire).expect("valid wire")
}

fn progress(state: norte_proto::TaskState, bytes: u64) -> norte_proto::TaskProgress {
    norte_proto::TaskProgress {
        task_id: norte_proto::TaskId::new(7),
        kind: norte_proto::TaskKind::DirSize,
        state,
        bytes_done: bytes,
        bytes_total: None,
        entries_done: 3,
        entries_total: None,
        current: None,
        unreadable: None,
        unvisited: None,
    }
}

/// The app with the copy dialog over a folder open, counting it against
/// `free` bytes; the sender drives the count and the token sees a cancel.
fn counting(
    free: u64,
) -> (
    App,
    watch::Sender<norte_proto::TaskProgress>,
    norte_core::backend::TaskRef,
) {
    let mut app = App::new(
        Pane::new(vp("file:///casa"), Vec::new()),
        Pane::new(vp("file:///medios"), Vec::new()),
    );
    app.modal = Some(Modal::ConfirmTransfer {
        kind: TransferKind::Copy,
        items: vec![vp("file:///casa/fotos")],
        to: vp("file:///medios"),
        space: None,
        confine: None,
    });
    let (tx, rx) = watch::channel(progress(norte_proto::TaskState::Running, 0));
    let task = norte_core::backend::TaskRef::synthetic_for_tests(norte_proto::TaskId::new(7), rx);
    app.space_count = Some(SpaceCount {
        task: task.observer(),
        free,
    });
    (app, tx, task)
}

fn space(app: &App) -> Option<String> {
    match &app.modal {
        Some(Modal::ConfirmTransfer { space, .. }) => space.clone(),
        other => panic!("not the transfer dialog: {other:?}"),
    }
}

#[test]
fn a_folder_that_does_not_fit_warns_when_its_count_lands() {
    let (mut app, tx, _task) = counting(1_000);
    app.poll_space_count();
    assert_eq!(space(&app), None, "still counting: nothing to say yet");
    tx.send(progress(norte_proto::TaskState::Completed, 5_000))
        .expect("send");
    app.poll_space_count();
    assert!(space(&app).is_some(), "5 kB into 1 kB is said");
    assert!(app.space_count.is_none(), "the count is done");
}

#[test]
fn a_folder_that_fits_says_nothing() {
    let (mut app, tx, _task) = counting(10_000);
    tx.send(progress(norte_proto::TaskState::Completed, 5_000))
        .expect("send");
    app.poll_space_count();
    assert_eq!(space(&app), None);
    assert!(app.space_count.is_none());
}

/// Closing the dialog (Esc, or confirming) stops the count: walking a
/// large tree for a question nobody is asking any more is rule 3's waste.
#[test]
fn closing_the_dialog_cancels_the_count() {
    let (mut app, _tx, task) = counting(1_000);
    let norte_core::backend::TaskCanceller::Embedded(token) = task.canceller() else {
        panic!("a synthetic task cancels with an embedded token");
    };
    assert!(!token.is_cancelled());
    app.modal = None;
    app.poll_space_count();
    assert!(app.space_count.is_none());
    assert!(token.is_cancelled(), "the count was cancelled");
}

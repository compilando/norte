use super::*;

use norte_ui_host::dto::NativeEffect;
use std::time::Duration;

// ---------------------------------------------------------------------------
// Dragging files OUT of the window, to the desktop or a browser (ADR 0196):
// the host decides WHAT travels — the pressed row, or the marks when the
// pressed row is one of them — and asks the hosting process for the native
// drag. Only files on this disk can be handed to another program.
// ---------------------------------------------------------------------------

fn key_named(snap: &norte_ui_host::ViewSnapshot, name: &str) -> RowKey {
    listing(snap)
        .rows
        .iter()
        .find(|r| r.display_name == name)
        .unwrap_or_else(|| panic!("{name} is listed"))
        .key
}

async fn local_host() -> (UiHost, norte_ui_host::ViewSnapshot) {
    let mut fake = Fake::default();
    fake.put(
        "file:///casa",
        vec![
            (b"a.pdf".to_vec(), false),
            (b"b.pdf".to_vec(), false),
            (b"c.pdf".to_vec(), false),
        ],
    );
    Box::pin(host_en_con(Arc::new(fake), "file:///casa", test_settings())).await
}

async fn dragged(h: &UiHost, snap: &norte_ui_host::ViewSnapshot, name: &str) -> Vec<String> {
    let mut effects = h.native_effects();
    h.dispatch(UiAction::DragOut {
        slot_id: 1,
        key: key_named(snap, name),
        generation: listing(snap).generation,
    })
    .await
    .expect("host alive");
    let effect = tokio::time::timeout(Duration::from_secs(2), effects.recv())
        .await
        .expect("in time")
        .expect("an effect");
    let NativeEffect::DragOut { paths } = effect else {
        panic!("{effect:?}")
    };
    paths.iter().map(VPath::to_wire).collect()
}

#[tokio::test]
async fn an_unmarked_row_drags_only_itself() {
    let (h, snap) = local_host().await;
    // Another row marked: pressing an UNMARKED one drags just that one, as
    // every desktop does — the marks are not what the hand grabbed.
    h.dispatch(UiAction::ToggleMark {
        slot_id: 1,
        key: key_named(&snap, "a.pdf"),
        generation: listing(&snap).generation,
    })
    .await
    .expect("host alive");
    assert_eq!(dragged(&h, &snap, "c.pdf").await, ["file:///casa/c.pdf"]);
}

#[tokio::test]
async fn a_marked_row_drags_every_mark() {
    let (h, snap) = local_host().await;
    for name in ["a.pdf", "b.pdf"] {
        h.dispatch(UiAction::ToggleMark {
            slot_id: 1,
            key: key_named(&snap, name),
            generation: listing(&snap).generation,
        })
        .await
        .expect("host alive");
    }
    let mut got = dragged(&h, &snap, "b.pdf").await;
    got.sort();
    assert_eq!(got, ["file:///casa/a.pdf", "file:///casa/b.pdf"]);
}

/// A remote file cannot be handed to another program as a path: the drag
/// is refused and the bar says why — never a half drag of what is local.
#[tokio::test]
async fn a_remote_row_is_not_dragged_and_says_why() {
    let mut fake = Fake::default();
    fake.put("mem:///casa", vec![(b"a.pdf".to_vec(), false)]);
    let (h, snap) = host_en_con(Arc::new(fake), "mem:///casa", test_settings()).await;
    let mut effects = h.native_effects();
    let ack = h
        .dispatch(UiAction::DragOut {
            slot_id: 1,
            key: key_named(&snap, "a.pdf"),
            generation: listing(&snap).generation,
        })
        .await
        .expect("host alive");
    assert!(
        matches!(&ack, ActionAck::Unavailable { reason_key } if reason_key == "host-not-local"),
        "{ack:?}"
    );
    assert!(effects.try_recv().is_err(), "no native drag");
}

/// The `..` row is a way up, not a file: nothing to drag.
#[tokio::test]
async fn the_go_up_row_is_not_dragged() {
    let mut fake = Fake::default();
    fake.put("file:///casa", vec![(b"a.pdf".to_vec(), false)]);
    let mut cfg = test_settings();
    cfg.common.ui_parent_entry = Some(true);
    let (h, snap) = host_en_con(Arc::new(fake), "file:///casa", cfg).await;
    let up = listing(&snap)
        .rows
        .iter()
        .find(|r| r.display_name == "..")
        .expect("the `..` row")
        .key;
    let mut effects = h.native_effects();
    let ack = h
        .dispatch(UiAction::DragOut {
            slot_id: 1,
            key: up,
            generation: listing(&snap).generation,
        })
        .await
        .expect("host alive");
    assert!(matches!(ack, ActionAck::Unavailable { .. }), "{ack:?}");
    assert!(effects.try_recv().is_err());
}

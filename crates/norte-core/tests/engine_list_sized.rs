//! `fs.list { sized }` (1.1.0): sorting by date or size needs every entry's
//! metadata, and the local provider's ordinary listing is lazy (#52) — no
//! `stat`, so a directory never had a date and "by date" sorted it by name.

use std::sync::Arc;

use futures::StreamExt;
use norte_core::Engine;
use norte_proto::{Entry, EntryKind, VPath};
use norte_vfs::Provider;

fn vp(wire: &str) -> VPath {
    VPath::parse(wire).expect("valid wire")
}

async fn listed(engine: &Engine, sized: bool) -> Vec<Entry> {
    let mut s = engine
        .list_with_sized(&vp("file:///"), &norte_vfs::ListOptions::default(), sized)
        .await
        .expect("lists");
    let mut out = Vec::new();
    while let Some(e) = s.next().await {
        out.push(e.expect("entry"));
    }
    out
}

#[tokio::test]
async fn a_sized_listing_carries_every_entrys_date_and_size() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir(dir.path().join("folder")).expect("dir");
    std::fs::write(dir.path().join("file.txt"), b"12345").expect("file");
    let engine = Engine::new();
    engine.register_provider(
        Arc::new(norte_vfs_local::LocalProvider::rooted(dir.path())) as Arc<dyn Provider>
    );

    let lazy = listed(&engine, false).await;
    assert!(
        lazy.iter().all(|e| e.mtime_ms.is_none()),
        "the premise: the plain listing does not stat"
    );

    let sized = listed(&engine, true).await;
    let folder = sized
        .iter()
        .find(|e| e.kind == EntryKind::Dir)
        .expect("the folder");
    assert!(
        folder.mtime_ms.is_some(),
        "a directory has a date to sort by"
    );
    let file = sized
        .iter()
        .find(|e| e.kind == EntryKind::File)
        .expect("the file");
    assert_eq!(file.size, Some(5));
    assert!(file.mtime_ms.is_some());
}

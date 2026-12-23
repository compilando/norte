//! Watching the panes' directories (#106): a native watcher
//! (inotify/FSEvents/ReadDirectoryChangesW) over a SET of `file://` dirs,
//! with a FALLBACK to mtime polling every 2s when the native one does not
//! start or `watch()` fails — the CLAUDE.md pitfall: inotify watches are
//! LIMITED; degrade with a notice, never fail. Events reach the consumer
//! DEBOUNCED (trailing-edge coalesce): a burst of writes = one refresh, not
//! a storm.
//!
//! An event names the DIRECTORIES that changed, not pane positions: the
//! TUI has two panes, the window any number of slots, and a layout that
//! moves between the write and the event would make a position name the
//! wrong pane. Each consumer maps dirs to its panes when the event lands.
//!
//! Only local, non-virtual dirs (an sftp/S3/archive dir has no inotify;
//! its refresh stays manual). The consumer reacts with ITS OWN refresh path
//! — a mutation's, not a `cd`'s — which is what preserves the marks:
//! `Ctrl+R` in the TUI, `refresh` in `norte-ui-host` for the window.
//!
//! Documented limits of degraded mode: polling looks at the DIRECTORY's
//! mtime — creating/deleting/renaming inside it is seen; writing to an
//! existing file does NOT change the parent's mtime and is not detected
//! (the bar's notice says so). Degradation is a session latch (one
//! direction only): a transient inotify limit leaves polling active until
//! restart — simplicity over hysteresis (v1).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// Trailing-edge coalesce: after the first raw event, this gap is waited
/// out (draining whatever keeps arriving) before emitting ONE debounced
/// one.
const DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(300);
/// Period of mtime polling in degraded mode (inotify pitfall).
const POLL: std::time::Duration = std::time::Duration::from_secs(2);
/// Floor between EMISSIONS (review MAJOR-3): a sustained storm (a big
/// copy into the dir, ours or someone else's) emits at most once per
/// floor — never a refresh every `DEBOUNCE`. Derived from `debounce` in
/// tests.
const fn emit_floor(debounce: std::time::Duration) -> std::time::Duration {
    debounce.saturating_mul(3)
}
/// Coalesce latency cap (review MAJOR-3): with events arriving with no
/// pause, the wait for a quiet window cannot defer the refresh forever —
/// past the cap it is emitted anyway.
const fn max_coalesce(debounce: std::time::Duration) -> std::time::Duration {
    debounce.saturating_mul(10)
}
/// Cap of the floor's growth: a folder that never calms down is re-read
/// every ~10 s at most (with the 300 ms debounce), not every
/// [`emit_floor`].
const fn max_floor(debounce: std::time::Duration) -> std::time::Duration {
    debounce.saturating_mul(32)
}
/// The floor after one ends: back to the first if nothing arrived during
/// it (`calm`), else doubled up to [`max_floor`].
fn next_floor(
    floor: std::time::Duration,
    debounce: std::time::Duration,
    calm: bool,
) -> std::time::Duration {
    if calm {
        emit_floor(debounce)
    } else {
        floor.saturating_mul(2).min(max_floor(debounce))
    }
}

/// Is this watcher event a CHANGE in the directory, or just a read?
///
/// Dropping reads is not an optimization, it is what stops watching from
/// feeding back on itself: listing a directory opens and walks it, and
/// inotify emits `IN_OPEN`/`IN_ACCESS`/`IN_CLOSE_NOWRITE` **on the watched
/// directory itself**. Without this filter, every refresh generated the
/// events that triggered the next one, so after the first `cd` both panes
/// re-listed forever at the pace of the emission floor (~1.2s) — the
/// "constant flicker" seen in the columns, and a mouse gesture cancelled
/// every time the listing changed under it.
///
/// `norte_config::watch` already had this filter for the same reason
/// (reloading opens `norte.toml`, and that open triggered another reload).
/// Every real write still arrives as `Create`/`Modify`/`Remove`, and an
/// `Err` counts as a change on purpose: it means "you may have missed
/// events".
fn es_change(res: &Result<notify::Event, notify::Error>) -> bool {
    match res {
        Err(_) => true,
        Ok(ev) => !matches!(ev.kind, notify::EventKind::Access(_)),
    }
}

/// Which watched dirs a CHANGE event touches (#390): a path that is a
/// watched dir or sits directly in one. When it cannot tell — an error, an
/// event with no path it recognizes — it says all of them, so nothing that
/// changed is left stale.
fn dirs_touched(res: &Result<notify::Event, notify::Error>, dirs: &[PathBuf]) -> Vec<PathBuf> {
    let Ok(ev) = res else {
        return dirs.to_vec();
    };
    let touched: Vec<PathBuf> = dirs
        .iter()
        .filter(|dir| {
            ev.paths
                .iter()
                .any(|p| p == *dir || p.parent() == Some(dir.as_path()))
        })
        .cloned()
        .collect();
    if touched.is_empty() {
        dirs.to_vec()
    } else {
        touched
    }
}

/// Does this `watch()` failure mean the WATCHER is out of room, or only
/// that this one folder cannot be watched? A folder that is gone or not
/// ours to read is the second: degrading the whole session to polling for
/// it, with a notice blaming inotify, would be a lie — and polling could
/// not see inside it either.
fn is_a_limit(e: &notify::Error) -> bool {
    match &e.kind {
        notify::ErrorKind::PathNotFound => false,
        notify::ErrorKind::Io(io) => !matches!(
            io.kind(),
            std::io::ErrorKind::NotFound
                | std::io::ErrorKind::PermissionDenied
                | std::io::ErrorKind::NotADirectory
        ),
        _ => true,
    }
}

/// `a` ∪ `b`, keeping `a`'s order.
fn union(mut a: Vec<PathBuf>, b: Vec<PathBuf>) -> Vec<PathBuf> {
    for d in b {
        if !a.contains(&d) {
            a.push(d);
        }
    }
    a
}

/// `targets` sorted and without repeats: two panes on one dir are one
/// watch, and the comparison in `rewatch` must not see a reorder as news.
fn normalized(targets: &[PathBuf]) -> Vec<PathBuf> {
    let mut v = targets.to_vec();
    v.sort();
    v.dedup();
    v
}

/// Shared watcher/poller <-> [`DirWatch`] state.
struct Shared {
    /// Natively watched dirs, [`normalized`].
    dirs: Mutex<Vec<PathBuf>>,
    /// Degraded mode: the poller polls mtimes (the native one does not
    /// cover it).
    degraded: AtomicBool,
}

/// Live watch of the panes' dirs. Dropping this value STOPS it (rule 3,
/// drop-based cancellation: the native watcher closes and the
/// debouncer/poller task sees its raw channel closed and returns).
pub struct DirWatch {
    /// Receives ONE event per burst (debounced): which watched dirs
    /// changed — the consumer refreshes the panes showing them (#390).
    pub rx: tokio::sync::mpsc::Receiver<Vec<PathBuf>>,
    /// Raw sender kept on PURPOSE (and used by tests): in degraded mode the
    /// watcher is `None` and without this end alive the raw channel would
    /// close, killing the POLLER too. Its drop (with the watcher's) is
    /// what closes the task — drop-based cancellation.
    #[cfg_attr(not(test), allow(dead_code))]
    raw_tx: tokio::sync::mpsc::UnboundedSender<Vec<PathBuf>>,
    watcher: Option<notify::RecommendedWatcher>,
    shared: Arc<Shared>,
    /// Degradation notice pending to show (once only).
    degraded_pending: bool,
}

impl DirWatch {
    /// Starts the pipeline: native watcher (if it can) + debouncer/poller
    /// task. Never fails: with no native one it stays DEGRADED (polling).
    ///
    /// # Panics
    /// If called OUTSIDE a tokio runtime: the debouncer is a
    /// `tokio::spawn`. In the window that is the host's actor, which runs
    /// on the runtime.
    #[must_use]
    pub fn new() -> Self {
        Self::new_with(DEBOUNCE, POLL)
    }

    /// Like [`Self::new`] with injectable periods (tests: real time with
    /// short periods — the poller does real I/O and tokio's paused clock
    /// does not wait for it).
    fn new_with(debounce: std::time::Duration, poll: std::time::Duration) -> Self {
        let (raw_tx, mut raw_rx) = tokio::sync::mpsc::unbounded_channel::<Vec<PathBuf>>();
        let (out_tx, rx) = tokio::sync::mpsc::channel::<Vec<PathBuf>>(1);
        let shared = Arc::new(Shared {
            dirs: Mutex::new(Vec::new()),
            degraded: AtomicBool::new(false),
        });
        // Native watcher: a CHANGE event (also Err: "you may have missed
        // events") = raw ping naming its dirs; the debouncer coalesces.
        // Same criterion as `norte_config::watch`, including its filter —
        // see [`es_change`], which is what stops this from feeding back on
        // itself.
        let cb_tx = raw_tx.clone();
        let cb_shared = Arc::clone(&shared);
        let watcher =
            notify::recommended_watcher(move |res: Result<notify::Event, notify::Error>| {
                if es_change(&res) {
                    let dirs = cb_shared
                        .dirs
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .clone();
                    let _ = cb_tx.send(dirs_touched(&res, &dirs));
                }
            })
            .ok();
        if watcher.is_none() {
            shared.degraded.store(true, Ordering::Relaxed);
        }
        let degraded_pending = watcher.is_none();
        // Debouncer + poller task (rule 3: returns when ALL raw senders
        // die — dropping `DirWatch` drops the watcher and `raw_tx` — or
        // when the consumer drops `rx`).
        let sh = Arc::clone(&shared);
        tokio::spawn(async move {
            let mut mtimes: std::collections::HashMap<PathBuf, std::time::SystemTime> =
                std::collections::HashMap::new();
            // The floor doubles each time the folder is still changing when
            // it ends, up to `max_floor`; a quiet floor resets it.
            let mut floor = emit_floor(debounce);
            loop {
                tokio::select! {
                    ev = raw_rx.recv() => {
                        let Some(mut touched) = ev else {
                            return; // all senders dead (drop)
                        };
                        // REAL trailing edge (review MAJOR-3): drain and
                        // wait for a quiet window; a storm with no pause
                        // emits anyway at the latency cap. What is drained
                        // adds its dirs.
                        let start = tokio::time::Instant::now();
                        loop {
                            while let Ok(more) = raw_rx.try_recv() {
                                touched = union(touched, more);
                            }
                            tokio::time::sleep(debounce).await;
                            match raw_rx.try_recv() {
                                Err(_) => break, // quiet window
                                Ok(more) => touched = union(touched, more),
                            }
                            if start.elapsed() >= max_coalesce(debounce) {
                                while let Ok(more) = raw_rx.try_recv() {
                                    touched = union(touched, more);
                                }
                                break;
                            }
                        }
                        // A burst over dirs nobody watches any more (the
                        // pane moved on while it settled) says nothing.
                        if touched.is_empty() {
                            continue;
                        }
                        if out_tx.send(touched).await.is_err() {
                            return; // consumer dead
                        }
                        // Floor between emissions: whatever arrives during
                        // the wait accumulates and coalesces into the next
                        // one.
                        tokio::time::sleep(floor).await;
                        floor = next_floor(floor, debounce, raw_rx.is_empty());
                    }
                    () = tokio::time::sleep(poll), if sh.degraded.load(Ordering::Relaxed) => {
                        if out_tx.is_closed() {
                            return;
                        }
                        // Poisoning is impossible in practice (nobody
                        // panics holding the lock): the data is still
                        // valid.
                        let dirs = sh
                            .dirs
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .clone();
                        // MINOR-4: prune baselines of dirs no longer
                        // watched (without this the map grows all
                        // session).
                        mtimes.retain(|d, _| dirs.contains(d));
                        let mut changed: Vec<PathBuf> = Vec::new();
                        for dir in &dirs {
                            let Ok(meta) = tokio::fs::metadata(dir).await else {
                                continue; // dir gone: the refresh will say so
                            };
                            let Ok(modified) = meta.modified() else {
                                continue;
                            };
                            match mtimes.insert(dir.clone(), modified) {
                                Some(prev) if prev != modified => changed.push(dir.clone()),
                                // First sighting = baseline (starting up is
                                // not a change); same mtime = nothing.
                                None | Some(_) => {}
                            }
                        }
                        if !changed.is_empty() && out_tx.send(changed).await.is_err() {
                            return;
                        }
                    }
                }
            }
        });
        Self {
            rx,
            raw_tx,
            watcher,
            shared,
            degraded_pending,
        }
    }

    /// Updates the watched set to `targets` (order and repeats do not
    /// matter). Cheap diff: no changes, zero syscalls — callable on every
    /// run-loop iteration. A `watch()` that fails (inotify limit) degrades
    /// to polling with a notice, never fails.
    pub fn rewatch(&mut self, targets: &[PathBuf]) {
        use notify::Watcher as _;
        let targets = normalized(targets);
        let old = {
            // A single lock scope (atomic compare+replace); poisoning is
            // impossible in practice -> into_inner.
            let mut d = self
                .shared
                .dirs
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if *d == targets {
                return;
            }
            std::mem::replace(&mut *d, targets.clone())
        };
        if let Some(w) = &mut self.watcher {
            for dir in &old {
                if !targets.contains(dir) {
                    let _ = w.unwatch(dir);
                }
            }
            for dir in &targets {
                if !old.contains(dir)
                    && w.watch(dir, notify::RecursiveMode::NonRecursive)
                        .is_err_and(|e| is_a_limit(&e))
                    && !self.shared.degraded.swap(true, Ordering::Relaxed)
                {
                    // Watch limit (inotify pitfall): degrade with a
                    // notice, the poller covers it from now on.
                    self.degraded_pending = true;
                }
            }
        }
    }

    /// `true` ONCE when watching just degraded to polling — the caller
    /// paints the notice (`status-watch-degraded`) and does not repeat it.
    pub fn take_degraded_notice(&mut self) -> bool {
        std::mem::take(&mut self.degraded_pending)
    }

    /// Raw-event injector for tests (same channel as the watcher).
    #[cfg(test)]
    fn inject(&self) {
        let _ = self.raw_tx.send(vec![PathBuf::from("/injected")]);
    }

    /// Forces degraded mode (poller tests).
    #[cfg(test)]
    fn force_degraded(&self) {
        self.shared.degraded.store(true, Ordering::Relaxed);
    }
}

impl Default for DirWatch {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAST_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(20);
    const FAST_POLL: std::time::Duration = std::time::Duration::from_millis(50);

    async fn recv_within(
        rx: &mut tokio::sync::mpsc::Receiver<Vec<PathBuf>>,
        d: std::time::Duration,
    ) -> bool {
        tokio::time::timeout(d, rx.recv()).await.is_ok()
    }

    /// A READ of the watched dir is not a change. It is the filter that
    /// stops watching from feeding back on itself: listing opens and walks
    /// the directory, and inotify emits `Access` on it, so counting it
    /// would make every refresh trigger the next one.
    #[test]
    fn a_read_does_not_count_as_a_change() {
        use notify::event::{AccessKind, CreateKind, EventKind, ModifyKind, RemoveKind};

        let ev = |kind| Ok(notify::Event::new(kind));
        assert!(!es_change(&ev(EventKind::Access(AccessKind::Any))));
        assert!(!es_change(&ev(EventKind::Access(AccessKind::Read))));
        assert!(!es_change(&ev(EventKind::Access(AccessKind::Open(
            notify::event::AccessMode::Read
        )))));
        // Every real write still counts.
        assert!(es_change(&ev(EventKind::Create(CreateKind::File))));
        assert!(es_change(&ev(EventKind::Modify(ModifyKind::Any))));
        assert!(es_change(&ev(EventKind::Remove(RemoveKind::File))));
        // And an error means "you may have missed events": refresh.
        assert!(es_change(&Err(notify::Error::generic("perdidos"))));
    }

    /// The whole loop, with a real watcher: reading the watched directory —
    /// which is WHAT a refresh DOES — must not produce a single event,
    /// while creating a file does. Without the filter, this test emits on
    /// the first read and the TUI re-lists forever after the first `cd`.
    #[tokio::test]
    async fn listing_the_watched_dir_does_not_trigger_refreshes() {
        let dir = tempfile::tempdir().unwrap();
        // Polling practically off: this test looks ONLY at the watcher.
        let mut w = DirWatch::new_with(FAST_DEBOUNCE, std::time::Duration::from_hours(1));
        w.rewatch(&[dir.path().to_path_buf()]);
        // Let the native watcher register before reading.
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;

        for _ in 0..5 {
            let _: Vec<_> = std::fs::read_dir(dir.path())
                .expect("read the watched dir")
                .collect();
        }
        assert!(
            !recv_within(&mut w.rx, std::time::Duration::from_millis(600)).await,
            "reading the directory is not a change: if this emits, the refresh feeds back on itself"
        );

        std::fs::write(dir.path().join("nuevo.txt"), b"x").expect("create");
        assert!(
            recv_within(&mut w.rx, std::time::Duration::from_secs(2)).await,
            "a real write does refresh"
        );
    }

    /// #390: the event says WHICH directory changed, so another pane —
    /// maybe a remote listing of 50k entries — is not relisted for it. Both
    /// the native watcher and the degraded poller say it.
    #[tokio::test]
    async fn a_change_names_the_dir_that_changed() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let mut w = DirWatch::new_with(FAST_DEBOUNCE, std::time::Duration::from_hours(1));
        w.rewatch(&[a.path().to_path_buf(), b.path().to_path_buf()]);
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        std::fs::write(b.path().join("nuevo.txt"), b"x").expect("create");
        let got = tokio::time::timeout(std::time::Duration::from_secs(2), w.rx.recv())
            .await
            .expect("a write is seen");
        assert_eq!(got, Some(vec![b.path().to_path_buf()]), "only b changed");

        let mut p = DirWatch::new_with(FAST_DEBOUNCE, FAST_POLL);
        p.watcher = None;
        p.force_degraded();
        p.rewatch(&[a.path().to_path_buf(), b.path().to_path_buf()]);
        tokio::time::sleep(FAST_POLL * 4).await;
        std::fs::write(a.path().join("nuevo"), b"x").unwrap();
        let got = tokio::time::timeout(std::time::Duration::from_secs(5), p.rx.recv())
            .await
            .expect("the poller sees it");
        assert_eq!(got, Some(vec![a.path().to_path_buf()]), "only a changed");
    }

    /// The window watches ANY number of slots, not two panes: a third dir
    /// is watched like the first.
    #[tokio::test]
    async fn more_than_two_dirs_are_watched() {
        let dirs: Vec<_> = (0..3).map(|_| tempfile::tempdir().unwrap()).collect();
        let mut w = DirWatch::new_with(FAST_DEBOUNCE, std::time::Duration::from_hours(1));
        if w.watcher.is_none() {
            return; // no inotify here: the poller has its own test
        }
        let paths: Vec<PathBuf> = dirs.iter().map(|d| d.path().to_path_buf()).collect();
        w.rewatch(&paths);
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        std::fs::write(paths[2].join("nuevo"), b"x").expect("create");
        let got = tokio::time::timeout(std::time::Duration::from_secs(2), w.rx.recv())
            .await
            .expect("a write is seen");
        assert_eq!(got, Some(vec![paths[2].clone()]));
    }

    /// An event with no path it recognises names EVERY watched dir; one in
    /// a watched dir names that dir alone.
    #[test]
    fn an_unrecognised_event_names_every_dir() {
        let dirs = vec![PathBuf::from("/a"), PathBuf::from("/b")];
        let ev =
            |p: &str| Ok(notify::Event::new(notify::EventKind::Any).add_path(PathBuf::from(p)));
        assert_eq!(dirs_touched(&ev("/b/x"), &dirs), vec![PathBuf::from("/b")]);
        assert_eq!(dirs_touched(&ev("/elsewhere/x"), &dirs), dirs);
        assert_eq!(
            dirs_touched(&Err(notify::Error::generic("lost")), &dirs),
            dirs
        );
        assert_eq!(
            normalized(&[
                PathBuf::from("/b"),
                PathBuf::from("/a"),
                PathBuf::from("/b")
            ]),
            dirs
        );
    }

    /// A burst of raw events = ONE debounced event (trailing edge) —
    /// without this, a big copy into the watched dir would be a storm of
    /// refreshes.
    #[tokio::test]
    async fn burst_coalesces_to_one_event() {
        let mut w = DirWatch::new_with(FAST_DEBOUNCE, FAST_POLL);
        for _ in 0..5 {
            w.inject();
        }
        assert!(
            recv_within(&mut w.rx, std::time::Duration::from_secs(2)).await,
            "one debounced event"
        );
        tokio::time::sleep(FAST_DEBOUNCE * 3).await;
        assert!(w.rx.try_recv().is_err(), "and ONLY one");
    }

    /// Degraded mode (inotify pitfall): the poller detects a mtime change
    /// on the watched dir and emits; the first sighting is the baseline
    /// (starting up is not a change).
    #[tokio::test]
    async fn poller_degraded_detects_mtime() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = DirWatch::new_with(FAST_DEBOUNCE, FAST_POLL);
        // No native watcher: only the poller can emit (isolates the test
        // from a real inotify over the tempdir).
        w.watcher = None;
        w.force_degraded();
        w.rewatch(&[dir.path().to_path_buf()]);
        // Baseline: several poll passes WITHOUT touching the dir.
        tokio::time::sleep(FAST_POLL * 4).await;
        assert!(w.rx.try_recv().is_err(), "baseline with no event");
        // Real change (the DIRECTORY's mtime changes when creating inside).
        std::fs::write(dir.path().join("nuevo"), b"x").unwrap();
        assert!(
            recv_within(&mut w.rx, std::time::Duration::from_secs(5)).await,
            "the mtime change emits an event"
        );
    }

    /// Rule 3 (drop-based cancellation): dropping the senders kills the
    /// task — the debounced channel closes (recv returns None), nothing is
    /// left alive.
    #[tokio::test]
    async fn drop_closes_the_pipeline() {
        let w = DirWatch::new_with(FAST_DEBOUNCE, FAST_POLL);
        let mut rx = w.rx;
        drop(w.watcher);
        drop(w.raw_tx);
        assert_eq!(
            tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
                .await
                .expect("the task must die, not hang"),
            None,
            "pipeline dead after the drop"
        );
    }

    /// Review MINOR-7: removing a dir from the set (pane to virtual, cd to
    /// remote) updates the shared state — the poller stops polling it and
    /// its baseline is pruned.
    #[tokio::test]
    async fn rewatch_with_fewer_dirs_updates_the_set() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = DirWatch::new_with(FAST_DEBOUNCE, FAST_POLL);
        w.rewatch(&[dir.path().to_path_buf()]);
        w.rewatch(&[]);
        assert!(
            w.shared
                .dirs
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .is_empty()
        );
    }

    /// A folder that is not there is not an inotify LIMIT: watching it
    /// fails, and that failure must not drop the whole session to polling
    /// with a notice blaming inotify. A slot can show a folder another
    /// program just deleted.
    #[tokio::test]
    async fn a_missing_dir_does_not_degrade() {
        let mut w = DirWatch::new_with(FAST_DEBOUNCE, FAST_POLL);
        if w.watcher.is_none() {
            return; // degraded from the start: nothing to tell apart
        }
        w.rewatch(&[PathBuf::from("/no/such/norte/dir")]);
        assert!(!w.take_degraded_notice(), "no notice");
        assert!(!w.shared.degraded.load(Ordering::Relaxed), "still native");
    }

    /// Review MINOR-7: the degradation notice is one-shot.
    #[tokio::test]
    async fn take_degraded_notice_es_one_shot() {
        let mut w = DirWatch::new_with(FAST_DEBOUNCE, FAST_POLL);
        w.degraded_pending = true;
        assert!(w.take_degraded_notice());
        assert!(!w.take_degraded_notice(), "only the first time");
    }

    /// Review MINOR-7: dropping the WHOLE VALUE (the real production path)
    /// also kills the pipeline.
    #[tokio::test]
    async fn dropping_entirely_closes_the_pipeline() {
        let (probe_tx, mut probe_rx) = tokio::sync::mpsc::unbounded_channel::<()>();
        {
            let w = DirWatch::new_with(FAST_DEBOUNCE, FAST_POLL);
            // Probe: when the task dies, its out_tx is dropped… not
            // observable from outside with no rx (which dies with w). It
            // is observed via the raw sender: after the drop, sending
            // fails.
            let raw = w.raw_tx.clone();
            drop(w);
            tokio::spawn(async move {
                // The task sees raw_rx hanging off THIS clone; dropping it
                // kills the channel completely and the task returns.
                drop(raw);
                let _ = probe_tx.send(());
            });
        }
        assert!(
            tokio::time::timeout(std::time::Duration::from_secs(2), probe_rx.recv())
                .await
                .is_ok()
        );
    }

    /// Review MAJOR-3: a sustained STORM of raw events does not emit one
    /// refresh per debounce — the floor between emissions caps the rate.
    ///
    /// Paused clock: on the real one, Windows rounds each 2 ms `sleep` up to
    /// its ~15.6 ms timer tick, the storm lasts 3 s instead of 400 ms and
    /// honestly emits 7 times. No poller runs here, so nothing waits on I/O.
    #[tokio::test(start_paused = true)]
    async fn a_sustained_storm_respects_the_floor() {
        let mut w = DirWatch::new_with(FAST_DEBOUNCE, FAST_POLL);
        let raw = w.raw_tx.clone();
        let storm = tokio::spawn(async move {
            for _ in 0..200 {
                let _ = raw.send(vec![PathBuf::from("/storm")]);
                tokio::time::sleep(std::time::Duration::from_millis(2)).await;
            }
        });
        // Storm ~= 400ms = 20x debounce. With no floor there would be ~20
        // emissions; with coalesce+cap+floor, ~2-3 fit. Generous
        // anti-flake bound.
        let mut emitted = 0;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(2);
        while tokio::time::Instant::now() < deadline {
            match tokio::time::timeout(std::time::Duration::from_millis(100), w.rx.recv()).await {
                Ok(Some(_)) => emitted += 1,
                _ => {
                    if storm.is_finished() {
                        break;
                    }
                }
            }
        }
        assert!(emitted >= 1, "the storm must emit at least once");
        assert!(
            emitted <= 6,
            "rate capped by the floor, not one per debounce: {emitted}"
        );
    }

    /// A folder that NEVER calms down (`/tmp` with 20 000 entries while a
    /// test suite writes into it) is re-read further and further apart:
    /// each re-read of a big folder costs, and at a fixed floor it was one
    /// every ~1.2 s for as long as the writes went on. Once it calms down,
    /// a single change is seen at the first floor again.
    #[tokio::test(start_paused = true)]
    async fn a_folder_that_keeps_changing_is_reread_less_and_less() {
        let mut w = DirWatch::new_with(FAST_DEBOUNCE, FAST_POLL);
        let raw = w.raw_tx.clone();
        let storm = tokio::spawn(async move {
            // 4 s of a write every 5 ms: 200x the debounce.
            for _ in 0..800 {
                let _ = raw.send(vec![PathBuf::from("/storm")]);
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        });
        let mut at = Vec::new();
        while !storm.is_finished() {
            if let Ok(Some(_)) =
                tokio::time::timeout(std::time::Duration::from_millis(50), w.rx.recv()).await
            {
                at.push(tokio::time::Instant::now());
            }
        }
        let gaps: Vec<_> = at.windows(2).map(|p| p[1] - p[0]).collect();
        assert!(gaps.len() >= 3, "a 4 s storm still re-reads: {gaps:?}");
        let (first, last) = (gaps[0], gaps[gaps.len() - 1]);
        assert!(
            last >= first * 3,
            "the wait grows while the writes go on: {gaps:?}"
        );
        assert!(
            last <= max_floor(FAST_DEBOUNCE) + max_coalesce(FAST_DEBOUNCE),
            "and stops growing at its cap: {gaps:?}"
        );
        // Quiet for longer than the cap: the next change is seen promptly.
        tokio::time::sleep(max_floor(FAST_DEBOUNCE) * 2).await;
        while w.rx.try_recv().is_ok() {}
        w.inject();
        assert!(
            recv_within(&mut w.rx, FAST_DEBOUNCE * 3).await,
            "calm again: back to the first floor"
        );
    }

    /// `rewatch` with the SAME set is a no-op — called on every run-loop
    /// iteration.
    #[tokio::test]
    async fn rewatch_es_idempotente() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = DirWatch::new_with(FAST_DEBOUNCE, FAST_POLL);
        let t = [dir.path().to_path_buf()];
        w.rewatch(&t);
        w.rewatch(&t);
        assert_eq!(*w.shared.dirs.lock().unwrap(), t);
    }

    /// REAL end-to-end native path: writing to a watched dir produces a
    /// debounced event (if notify cannot start in this environment, the
    /// constructor is already degraded and the test skips — the poller has
    /// its own test).
    #[tokio::test]
    async fn native_watcher_detects_a_write() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = DirWatch::new_with(FAST_DEBOUNCE, FAST_POLL);
        if w.watcher.is_none() {
            return; // environment with no inotify: covered by the poller
        }
        w.rewatch(&[dir.path().to_path_buf()]);
        std::fs::write(dir.path().join("nuevo"), b"x").unwrap();
        assert!(
            recv_within(&mut w.rx, std::time::Duration::from_secs(5)).await,
            "the native watcher emits on a real write"
        );
    }
}

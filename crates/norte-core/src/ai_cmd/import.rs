//! What a command left in `$OUT`, brought into the run's folder as new,
//! journaled files (spec 2026-12-22 §3): never over another file, one
//! journal range that undoes them all.
// Task 7 of the scripts plan wires the import into `run`; drop this then.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use norte_proto::{CollisionPolicy, Error, Segment, SymlinkPolicy, TaskState, VPath};
use tokio_util::sync::CancellationToken;

use crate::engine::TransferOptions;
use crate::journal::Actor;

/// The most files one import brings in.
pub(crate) const IMPORT_MAX_FILES: usize = 1000;
/// The most bytes one import brings in.
pub(crate) const IMPORT_MAX_BYTES: u64 = 4 << 30;
/// The scratches' folder under the daemon's state.
pub(crate) const SCRATCH_DIR: &str = "ai-out";
/// A name the engine's own transfers stage under: never imported.
const STAGING: &[u8] = b".norte-partial";

/// One command's `$OUT`: an owner-only folder, removed when dropped.
pub(crate) struct Scratch {
    pub dir: PathBuf,
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let dir = std::mem::take(&mut self.dir);
        let remove = move || {
            if let Err(e) = std::fs::remove_dir_all(&dir)
                && e.kind() != std::io::ErrorKind::NotFound
            {
                tracing::warn!(error = %e, "ai scratch: not removed");
            }
        };
        if tokio::runtime::Handle::try_current().is_ok() {
            drop(crate::blocking::spawn_blocking(remove));
        } else {
            remove();
        }
    }
}

/// What an import brought in.
#[derive(Debug, Default)]
pub(crate) struct Imported {
    /// By their final names, in the run's folder.
    pub files: Vec<VPath>,
    /// How many took a ` (n)` name.
    pub renamed: u32,
    /// Links, devices, FIFOs, sockets and staging names.
    pub skipped: u32,
    /// Past the caps, or after a copy that failed.
    pub left_out: u32,
    /// The newest journal entry once it is in: the top of its undo range.
    pub upto_seq: Option<i64>,
    /// Why a copy failed, stopping the import.
    pub error: Option<Error>,
}

/// Removes every scratch a daemon that died left behind. Blocking.
pub(crate) fn sweep_scratch(state_dir: &Path) {
    let dir = state_dir.join(SCRATCH_DIR);
    if let Err(e) = std::fs::remove_dir_all(&dir)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(error = %e, "ai scratch: sweep failed");
    }
}

/// An owner-only folder that did not exist (`create_dir` never follows a
/// planted link at its last component).
fn private_dir(p: &Path) -> std::io::Result<()> {
    let mut b = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(p)
}

/// `name`, then `stem (2).ext` … `stem (99).ext`, in bytes; a leading dot
/// is not an extension.
fn free_names(name: &[u8]) -> impl Iterator<Item = Vec<u8>> + '_ {
    let dot = name.iter().rposition(|b| *b == b'.').filter(|i| *i > 0);
    let (stem, ext) = dot.map_or((name, &b""[..]), |i| name.split_at(i));
    (1..=99u32).map(move |n| {
        if n == 1 {
            name.to_vec()
        } else {
            let mut v = stem.to_vec();
            v.extend_from_slice(format!(" ({n})").as_bytes());
            v.extend_from_slice(ext);
            v
        }
    })
}

/// The scratch made fit to copy: every link, device, FIFO and socket, and
/// every file past the caps, removed from it — a copy that met a FIFO would
/// wait on it forever. Returns the top-level entries left, by name, and the
/// counts. Blocking.
fn prune(dir: &Path) -> std::io::Result<(Vec<std::ffi::OsString>, u32, u32)> {
    fn walk(
        dir: &Path,
        files: &mut usize,
        bytes: &mut u64,
        skipped: &mut u32,
        left_out: &mut u32,
    ) -> std::io::Result<()> {
        let mut entries: Vec<_> = std::fs::read_dir(dir)?.collect::<Result<_, _>>()?;
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for e in entries {
            let p = e.path();
            let meta = std::fs::symlink_metadata(&p)?;
            if meta.is_dir() {
                walk(&p, files, bytes, skipped, left_out)?;
            } else if !meta.is_file() {
                *skipped += 1;
                std::fs::remove_file(&p)?;
            } else if *files >= IMPORT_MAX_FILES || *bytes + meta.len() > IMPORT_MAX_BYTES {
                *left_out += 1;
                std::fs::remove_file(&p)?;
            } else {
                *files += 1;
                *bytes += meta.len();
            }
        }
        Ok(())
    }
    let (mut files, mut bytes, mut skipped, mut left_out) = (0, 0, 0, 0);
    let mut top: Vec<_> = std::fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    top.sort_by_key(std::fs::DirEntry::file_name);
    let mut kept = Vec::new();
    for e in top {
        let p = e.path();
        let name = e.file_name();
        let meta = std::fs::symlink_metadata(&p)?;
        if name.as_encoded_bytes().starts_with(STAGING) || !(meta.is_dir() || meta.is_file()) {
            skipped += 1;
            if meta.is_dir() {
                std::fs::remove_dir_all(&p)?;
            } else {
                std::fs::remove_file(&p)?;
            }
            continue;
        }
        if meta.is_dir() {
            walk(&p, &mut files, &mut bytes, &mut skipped, &mut left_out)?;
        } else if files >= IMPORT_MAX_FILES || bytes + meta.len() > IMPORT_MAX_BYTES {
            left_out += 1;
            std::fs::remove_file(&p)?;
            continue;
        } else {
            files += 1;
            bytes += meta.len();
        }
        kept.push(name);
    }
    Ok((kept, skipped, left_out))
}

/// A scratch that could not be made or read: logged, the wire gets `Io`.
fn scratch_error(e: &std::io::Error) -> Error {
    tracing::warn!(error = %e, "ai scratch");
    Error::Io { retryable: false }
}

/// Makes scratch names unique within this process.
static NEXT: AtomicU64 = AtomicU64::new(0);

impl crate::Engine {
    /// Where the daemon keeps the scratches: set once, at start.
    pub(crate) fn set_ai_out_root(&self, state_dir: &Path) {
        let _ = self.ai_out_root.set(state_dir.join(SCRATCH_DIR));
    }

    /// A fresh, empty, owner-only scratch for one command.
    pub(crate) async fn ai_scratch(&self) -> Result<Scratch, Error> {
        let root = self.ai_out_root.get().cloned();
        let name = format!(
            "norte-ai-out-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        crate::blocking::spawn_blocking(move || {
            let root = match root {
                Some(root) => {
                    match private_dir(&root) {
                        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e),
                        _ => {}
                    }
                    root
                }
                None => std::env::temp_dir(),
            };
            let dir = root.join(name);
            private_dir(&dir)?;
            Ok(Scratch { dir })
        })
        .await
        .map_err(|_| Error::Cancelled)?
        .map_err(|e| scratch_error(&e))
    }

    /// Brings what `scratch` holds into `into`, each top-level entry under
    /// its first free name, as `actor`'s journaled copies.
    pub(crate) async fn ai_import(
        &self,
        scratch: &Scratch,
        into: &VPath,
        actor: &Actor,
        cancel: &CancellationToken,
    ) -> Result<Imported, Error> {
        let dir = scratch.dir.clone();
        let (kept, skipped, left_out) = crate::blocking::spawn_blocking(move || prune(&dir))
            .await
            .map_err(|_| Error::Cancelled)?
            .map_err(|e| scratch_error(&e))?;
        let mut out = Imported {
            skipped,
            left_out,
            ..Imported::default()
        };
        let opts = TransferOptions {
            on_collision: CollisionPolicy::Fail,
            symlinks: SymlinkPolicy::Skip,
            ..TransferOptions::default()
        };
        let total = kept.len();
        for (i, name) in kept.iter().enumerate() {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let from = crate::policy::local_root_vpath(&scratch.dir.join(name))
                .ok_or(Error::InvalidPath)?;
            match self
                .import_one(&from, name.as_encoded_bytes(), into, &opts, actor, cancel)
                .await?
            {
                Ok((to, renamed)) => {
                    out.files.push(to);
                    out.renamed += u32::from(renamed);
                }
                Err(e) => {
                    out.left_out += u32::try_from(total - i).unwrap_or(u32::MAX);
                    out.error = Some(e);
                    break;
                }
            }
        }
        if !out.files.is_empty()
            && let Some(journal) = self.journal().await
        {
            out.upto_seq = journal
                .journal()
                .head()
                .await
                .ok()
                .flatten()
                .map(|(s, _)| s);
        }
        Ok(out)
    }

    /// One entry under its first free name: the final path and whether it
    /// took a ` (n)`; or why it did not come in. `Err` only on a cancel.
    async fn import_one(
        &self,
        from: &VPath,
        name: &[u8],
        into: &VPath,
        opts: &TransferOptions,
        actor: &Actor,
        cancel: &CancellationToken,
    ) -> Result<Result<(VPath, bool), Error>, Error> {
        let mut last = None;
        for (n, candidate) in free_names(name).enumerate() {
            let Ok(segment) = Segment::new(candidate) else {
                return Ok(Err(Error::InvalidPath));
            };
            let to = into.join(segment);
            let handle = match self.copy_with_as(from, &to, *opts, actor.clone()).await {
                Ok(h) => h,
                Err(e) => return Ok(Err(e)),
            };
            let stop = handle.cancel_token();
            let state = tokio::select! {
                biased;
                () = cancel.cancelled() => {
                    stop.cancel();
                    return Err(Error::Cancelled);
                }
                s = handle.join() => s,
            };
            match state {
                TaskState::Completed => return Ok(Ok((to, n > 0))),
                TaskState::Failed {
                    error: e @ Error::Conflict { .. },
                } => last = Some(e),
                TaskState::Failed { error } => return Ok(Err(error)),
                _ => return Err(Error::Cancelled),
            }
        }
        Ok(Err(last.unwrap_or(Error::Cancelled)))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::journal::{Journal, Reversal, SqliteJournal};

    struct Rig {
        engine: crate::Engine,
        journal: Arc<SqliteJournal>,
        state: tempfile::TempDir,
        folder: tempfile::TempDir,
    }

    impl Rig {
        fn here(&self) -> VPath {
            crate::policy::local_root_vpath(self.folder.path()).expect("absolute")
        }
    }

    async fn rig() -> Rig {
        let journal = Arc::new(SqliteJournal::new(
            Journal::open_in_memory().await.expect("journal"),
        ));
        let engine = crate::Engine::with_journal(Arc::clone(&journal));
        engine.register_provider(Arc::new(norte_vfs_local::LocalProvider::rooted("/")));
        let state = tempfile::tempdir().expect("tmp");
        engine.set_ai_out_root(state.path());
        Rig {
            engine,
            journal,
            state,
            folder: tempfile::tempdir().expect("tmp"),
        }
    }

    async fn import(r: &Rig, s: &Scratch) -> Imported {
        r.engine
            .ai_import(s, &r.here(), &Actor::User, &CancellationToken::new())
            .await
            .expect("imports")
    }

    fn names(i: &Imported) -> Vec<Vec<u8>> {
        i.files
            .iter()
            .map(|f| f.segments().last().expect("named").to_vec())
            .collect()
    }

    #[test]
    fn free_names_suffix_before_the_extension() {
        let n: Vec<_> = free_names(b"a.tar.gz").take(3).collect();
        assert_eq!(n, [&b"a.tar.gz"[..], b"a.tar (2).gz", b"a.tar (3).gz"]);
        let n: Vec<_> = free_names(b".env").take(2).collect();
        assert_eq!(n, [&b".env"[..], b".env (2)"]);
    }

    #[tokio::test]
    async fn import_brings_files_and_folders() {
        let r = rig().await;
        let s = r.engine.ai_scratch().await.expect("scratch");
        std::fs::write(s.dir.join("a.pdf"), b"pdf").expect("write");
        std::fs::create_dir(s.dir.join("sub")).expect("mkdir");
        std::fs::write(s.dir.join("sub/b.txt"), b"b").expect("write");
        let i = import(&r, &s).await;
        assert!(i.error.is_none(), "{:?}", i.error);
        assert_eq!(names(&i), [&b"a.pdf"[..], b"sub"]);
        assert_eq!(
            std::fs::read(r.folder.path().join("a.pdf")).expect("a"),
            b"pdf"
        );
        assert_eq!(
            std::fs::read(r.folder.path().join("sub/b.txt")).expect("b"),
            b"b"
        );
        assert_eq!((i.renamed, i.skipped, i.left_out), (0, 0, 0));
    }

    #[tokio::test]
    async fn a_taken_name_is_renamed_not_overwritten() {
        let r = rig().await;
        std::fs::write(r.folder.path().join("a.pdf"), b"old").expect("write");
        std::fs::create_dir(r.folder.path().join("sub")).expect("mkdir");
        let s = r.engine.ai_scratch().await.expect("scratch");
        std::fs::write(s.dir.join("a.pdf"), b"new").expect("write");
        std::fs::create_dir(s.dir.join("sub")).expect("mkdir");
        std::fs::write(s.dir.join("sub/x"), b"x").expect("write");
        let i = import(&r, &s).await;
        assert!(i.error.is_none(), "{:?}", i.error);
        assert_eq!(names(&i), [&b"a (2).pdf"[..], b"sub (2)"]);
        assert_eq!(
            std::fs::read(r.folder.path().join("a.pdf")).expect("a"),
            b"old"
        );
        assert_eq!(
            std::fs::read(r.folder.path().join("a (2).pdf")).expect("a2"),
            b"new"
        );
        assert!(r.folder.path().join("sub (2)/x").exists());
        assert!(!r.folder.path().join("sub/x").exists());
        assert_eq!(i.renamed, 2);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn links_and_fifos_are_skipped() {
        let r = rig().await;
        let s = r.engine.ai_scratch().await.expect("scratch");
        std::os::unix::fs::symlink("/etc/passwd", s.dir.join("link")).expect("link");
        std::fs::create_dir(s.dir.join("sub")).expect("mkdir");
        std::os::unix::fs::symlink("/etc", s.dir.join("sub/inner")).expect("link");
        let made = std::process::Command::new("mkfifo")
            .arg(s.dir.join("sub/fifo"))
            .status()
            .is_ok_and(|st| st.success());
        std::fs::write(s.dir.join("sub/ok"), b"ok").expect("write");
        let i = import(&r, &s).await;
        assert!(i.error.is_none(), "{:?}", i.error);
        assert_eq!(names(&i), [&b"sub"[..]]);
        assert_eq!(i.skipped, 2 + u32::from(made));
        assert!(!r.folder.path().join("link").exists());
        assert!(r.folder.path().join("sub/ok").exists());
        assert!(std::fs::symlink_metadata(r.folder.path().join("sub/inner")).is_err());
        assert!(std::fs::symlink_metadata(r.folder.path().join("sub/fifo")).is_err());
    }

    #[tokio::test]
    async fn caps_leave_the_rest_out() {
        let r = rig().await;
        let s = r.engine.ai_scratch().await.expect("scratch");
        std::fs::create_dir(s.dir.join("many")).expect("mkdir");
        for n in 0..=IMPORT_MAX_FILES {
            std::fs::write(s.dir.join(format!("many/{n:05}")), b"").expect("write");
        }
        let i = import(&r, &s).await;
        assert!(i.error.is_none(), "{:?}", i.error);
        assert_eq!(i.left_out, 1);
        let came = std::fs::read_dir(r.folder.path().join("many"))
            .expect("many")
            .count();
        assert_eq!(came, IMPORT_MAX_FILES);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn import_keeps_odd_names_and_refuses_staging_ones() {
        use std::os::unix::ffi::OsStrExt as _;
        let r = rig().await;
        let s = r.engine.ai_scratch().await.expect("scratch");
        let odd = norte_testkit::corpus::hostile_names()
            .into_iter()
            .find(|n| std::str::from_utf8(&n.bytes).is_err() && !n.bytes.starts_with(b"."))
            .expect("a non-UTF-8 name in the corpus");
        std::fs::write(s.dir.join(std::ffi::OsStr::from_bytes(&odd.bytes)), b"o").expect("write");
        std::fs::write(s.dir.join(".norte-partial.x"), b"p").expect("write");
        let i = import(&r, &s).await;
        assert!(i.error.is_none(), "{:?}", i.error);
        assert_eq!(names(&i), std::slice::from_ref(&odd.bytes));
        assert_eq!(i.skipped, 1);
        assert!(
            r.folder
                .path()
                .join(std::ffi::OsStr::from_bytes(&odd.bytes))
                .exists()
        );
        assert!(!r.folder.path().join(".norte-partial.x").exists());
    }

    #[tokio::test]
    async fn import_into_a_folder_gone_reports_it() {
        let r = rig().await;
        let s = r.engine.ai_scratch().await.expect("scratch");
        std::fs::write(s.dir.join("a"), b"a").expect("write");
        std::fs::write(s.dir.join("b"), b"b").expect("write");
        let gone = r.here().join(Segment::new(b"gone".to_vec()).expect("seg"));
        let i = r
            .engine
            .ai_import(&s, &gone, &Actor::User, &CancellationToken::new())
            .await
            .expect("answers");
        assert!(i.files.is_empty());
        assert!(i.error.is_some());
        assert_eq!(i.left_out, 2);
        assert_eq!(i.upto_seq, None);
    }

    #[tokio::test]
    async fn one_undo_takes_the_whole_import() {
        let r = rig().await;
        let before = r
            .journal
            .journal()
            .record(
                "command",
                b"x",
                None,
                Reversal::Irreversible,
                None,
                &Actor::User,
            )
            .await
            .expect("recorded");
        let s = r.engine.ai_scratch().await.expect("scratch");
        std::fs::write(s.dir.join("a"), b"a").expect("write");
        std::fs::create_dir(s.dir.join("d")).expect("mkdir");
        std::fs::write(s.dir.join("d/b"), b"b").expect("write");
        let i = import(&r, &s).await;
        let upto = i.upto_seq.expect("a range");
        assert!(upto > before);
        let range = r
            .journal
            .journal()
            .revertible_for_after(&Actor::User, before, Some(upto))
            .await
            .expect("lists");
        assert!(!range.is_empty());
        for f in &i.files {
            let wire = f.to_wire();
            assert!(
                range.iter().any(|e| e.path == wire.as_bytes()),
                "{wire} undoable in the range"
            );
        }
    }

    #[tokio::test]
    async fn the_scratch_is_removed_and_swept() {
        let r = rig().await;
        let s = r.engine.ai_scratch().await.expect("scratch");
        let dir = s.dir.clone();
        assert!(dir.starts_with(r.state.path().join(SCRATCH_DIR)));
        std::fs::write(dir.join("x"), b"x").expect("write");
        // Off the runtime the drop removes it at once: no clock to race.
        std::thread::spawn(move || drop(s)).join().expect("dropped");
        assert!(!dir.exists());
        let left = r.state.path().join(SCRATCH_DIR).join("left");
        std::fs::create_dir_all(&left).expect("mkdir");
        sweep_scratch(r.state.path());
        assert!(!r.state.path().join(SCRATCH_DIR).exists());
    }
}

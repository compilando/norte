//! What a command left in `$OUT`, brought into the run's folder as new,
//! journaled files (spec 2026-12-22 §3): never over another file, one
//! journal range that undoes them all.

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
            if let Err(e) = remove_tree(&dir) {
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
    /// Links, devices, FIFOs, sockets, staging and VCS names, and the names
    /// the [`Guard`] refuses.
    pub skipped: u32,
    /// Past the caps, or after a copy that failed.
    pub left_out: u32,
    /// The newest journal entry just before the first copy: the floor of
    /// its undo range, which `journal.undo_after` keeps.
    pub from_seq: Option<i64>,
    /// The newest journal entry once it is in: the top of its undo range.
    pub upto_seq: Option<i64>,
    /// Why a copy failed, stopping the import.
    pub error: Option<Error>,
    /// Why nothing was even tried.
    pub refused: Option<&'static str>,
}

/// Removes every scratch a daemon that died left behind. Blocking.
pub(crate) fn sweep_scratch(state_dir: &Path) {
    if let Err(e) = remove_tree(&state_dir.join(SCRATCH_DIR)) {
        tracing::warn!(error = %e, "ai scratch: sweep failed");
    }
}

/// Gives the owner back every folder under `dir` (a command may have
/// closed one, `chmod 0`), never following a link. Blocking.
fn open_up(dir: &Path) {
    let Ok(meta) = std::fs::symlink_metadata(dir) else {
        return;
    };
    if !meta.is_dir() {
        return;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o700 != 0o700 {
            let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
        }
    }
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            open_up(&e.path());
        }
    }
}

/// Removes `dir` and all it holds, even folders a command closed; gone
/// already is fine. Blocking.
fn remove_tree(dir: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => {
            open_up(dir);
            match std::fs::remove_dir_all(dir) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                r => r,
            }
        }
        Ok(()) => Ok(()),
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

/// The deepest folder an import keeps.
const IMPORT_MAX_DEPTH: usize = 32;
/// Folders whose content a program runs on its own when the reader merely
/// looks (`git status` in a prompt runs `core.fsmonitor`): never imported,
/// at any depth.
const VCS: &[&[u8]] = &[b".git", b".hg", b".svn", b".bzr"];

/// What the import must not create in the folder it lands in — what place
/// mode's sandbox keeps read-only (`plan_layers`), since the import writes
/// outside any sandbox.
pub(crate) struct Guard {
    /// The destination, on this machine.
    pub into: PathBuf,
    /// The folders on the commands' `PATH`.
    pub path: Vec<PathBuf>,
}

impl Guard {
    /// The guard for `into` now; `None` when the folder is inside a dot
    /// folder of the home (startup files, autostart): nothing comes in.
    pub(crate) fn for_folder(
        into: PathBuf,
        home: Option<&Path>,
        path: Vec<PathBuf>,
    ) -> Option<Self> {
        let in_dot = home
            .and_then(|h| into.strip_prefix(h).ok())
            .and_then(|rest| rest.components().next())
            .is_some_and(|c| c.as_os_str().as_encoded_bytes().starts_with(b"."));
        (!in_dot).then_some(Self { into, path })
    }

    /// A top-level name the import refuses: any dot name (a home's startup
    /// files, a repository's config) and any name that would create or hold
    /// a `PATH` folder.
    fn refuses(&self, name: &std::ffi::OsStr) -> bool {
        let dest = self.into.join(name);
        name.as_encoded_bytes().starts_with(b".")
            || self
                .path
                .iter()
                .any(|p| p.is_absolute() && p.starts_with(&dest))
    }
}

/// Counts as the scratch is pruned.
#[derive(Default)]
struct Pruned {
    entries: usize,
    bytes: u64,
    skipped: u32,
    left_out: u32,
}

fn remove(p: &Path, dir: bool) -> std::io::Result<()> {
    if dir {
        std::fs::remove_dir_all(p)
    } else {
        std::fs::remove_file(p)
    }
}

/// One folder of the scratch, streamed (a folder of millions of names is
/// never held whole).
fn walk(dir: &Path, depth: usize, n: &mut Pruned) -> std::io::Result<()> {
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        let p = e.path();
        let name = e.file_name();
        let meta = std::fs::symlink_metadata(&p)?;
        let bytes = name.as_encoded_bytes();
        if !(meta.is_dir() || meta.is_file()) || bytes.starts_with(STAGING) || VCS.contains(&bytes)
        {
            n.skipped += 1;
            remove(&p, meta.is_dir())?;
        } else if n.entries >= IMPORT_MAX_FILES
            || n.bytes + meta.len() > IMPORT_MAX_BYTES
            || (meta.is_dir() && depth >= IMPORT_MAX_DEPTH)
        {
            n.left_out += 1;
            remove(&p, meta.is_dir())?;
        } else {
            n.entries += 1;
            if meta.is_dir() {
                walk(&p, depth + 1, n)?;
            } else {
                n.bytes += meta.len();
            }
        }
    }
    Ok(())
}

/// The scratch made fit to copy: every link, device, FIFO and socket,
/// staging and VCS name, name the [`Guard`] refuses, and entry past the
/// caps (files and folders alike), removed from it — a copy that met a FIFO
/// would wait on it forever. Returns the top-level entries left, in name
/// order, and the counts. Blocking.
fn prune(dir: &Path, guard: &Guard) -> std::io::Result<(Vec<std::ffi::OsString>, u32, u32)> {
    let mut n = Pruned::default();
    let mut kept = Vec::new();
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        let p = e.path();
        let name = e.file_name();
        let meta = std::fs::symlink_metadata(&p)?;
        let refused = !(meta.is_dir() || meta.is_file())
            || name.as_encoded_bytes().starts_with(STAGING)
            || guard.refuses(&name);
        if refused {
            n.skipped += 1;
            remove(&p, meta.is_dir())?;
        } else if n.entries >= IMPORT_MAX_FILES || n.bytes + meta.len() > IMPORT_MAX_BYTES {
            n.left_out += 1;
            remove(&p, meta.is_dir())?;
        } else {
            n.entries += 1;
            if meta.is_dir() {
                walk(&p, 1, &mut n)?;
            } else {
                n.bytes += meta.len();
            }
            kept.push(name);
        }
    }
    kept.sort();
    Ok((kept, n.skipped, n.left_out))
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
        // Not guessable ahead: another user cannot pre-create it in a
        // shared temporary folder (`create_dir` would refuse it, safely).
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        let name = format!(
            "norte-ai-out-{}-{}-{nanos:09}",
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
        let native = norte_vfs::native::vpath_to_native(into).map_err(|_| Error::InvalidPath)?;
        let path = super::exec::scrubbed_env()
            .into_iter()
            .find(|(k, _)| k == "PATH")
            .map(|(_, v)| std::env::split_paths(&v).collect())
            .unwrap_or_default();
        let Some(guard) = Guard::for_folder(native, std::env::home_dir().as_deref(), path) else {
            return Ok(Imported {
                refused: Some("the folder is inside a hidden folder of the home"),
                ..Imported::default()
            });
        };
        let dir = scratch.dir.clone();
        // A folder the command closed is opened first: unreadable, it would
        // end the run, and unwritable, it would outlive the scratch.
        let pruned = crate::blocking::spawn_blocking(move || {
            open_up(&dir);
            prune(&dir, &guard)
        })
        .await
        .map_err(|_| Error::Cancelled)?;
        let (kept, skipped, left_out) = match pruned {
            Ok(p) => p,
            // What `$OUT` holds could not be read: said, and the run goes on.
            Err(e) => {
                return Ok(Imported {
                    error: Some(scratch_error(&e)),
                    ..Imported::default()
                });
            }
        };
        let mut out = Imported {
            skipped,
            left_out,
            ..Imported::default()
        };
        let journal = self.journal().await;
        let head = async || match &journal {
            Some(j) => j.journal().head().await.ok().flatten().map(|(s, _)| s),
            None => None,
        };
        // The undo range's floor: what the reader did while the command
        // ran is below it, untouched by this import's Undo.
        out.from_seq = head().await;
        let opts = TransferOptions {
            on_collision: CollisionPolicy::Fail,
            symlinks: SymlinkPolicy::Skip,
            ..TransferOptions::default()
        };
        let total = kept.len();
        for (i, name) in kept.iter().enumerate() {
            // A cancel keeps what already came in: it is journaled, and the
            // panel's Undo must reach it.
            let step = if cancel.is_cancelled() {
                Err(Error::Cancelled)
            } else {
                match crate::policy::local_root_vpath(&scratch.dir.join(name)) {
                    Some(from) => self
                        .import_one(&from, name.as_encoded_bytes(), into, &opts, actor, cancel)
                        .await
                        .unwrap_or(Err(Error::Cancelled)),
                    None => Err(Error::InvalidPath),
                }
            };
            match step {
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
        if !out.files.is_empty() {
            out.upto_seq = head().await;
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
        // The folder counts too: it and 999 files fill the cap.
        assert_eq!(i.left_out, 2);
        let came = std::fs::read_dir(r.folder.path().join("many"))
            .expect("many")
            .count();
        assert_eq!(came, IMPORT_MAX_FILES - 1);
    }

    /// Security review, BLOCKER: the import writes outside any sandbox, so
    /// it must refuse what place mode's sandbox keeps read-only.
    #[test]
    fn the_guard_refuses_what_place_mode_protects() {
        let home = Path::new("/home/u");
        let g = Guard::for_folder(home.into(), Some(home), vec!["/home/u/bin".into()])
            .expect("a guard");
        for refused in [".gitconfig", ".zshenv", ".git", "bin"] {
            assert!(g.refuses(std::ffi::OsStr::new(refused)), "{refused}");
        }
        assert!(!g.refuses(std::ffi::OsStr::new("a.pdf")));
        let g = Guard::for_folder(
            "/home".into(),
            Some(home),
            vec!["/home/u/.local/bin".into()],
        )
        .expect("a guard");
        assert!(!g.refuses(std::ffi::OsStr::new("x")));
        assert!(
            Guard::for_folder("/home/u/.config/autostart".into(), Some(home), Vec::new()).is_none()
        );
        assert!(Guard::for_folder("/home/u/docs".into(), Some(home), Vec::new()).is_some());
    }

    #[tokio::test]
    async fn dot_names_and_nested_repositories_never_come_in() {
        let r = rig().await;
        let s = r.engine.ai_scratch().await.expect("scratch");
        std::fs::write(s.dir.join(".gitconfig"), b"[core]\n").expect("write");
        std::fs::create_dir_all(s.dir.join("proj/.git")).expect("mkdir");
        std::fs::write(s.dir.join("proj/.git/config"), b"[core]\n").expect("write");
        std::fs::write(s.dir.join("proj/.norte-partial.x"), b"p").expect("write");
        std::fs::write(s.dir.join("proj/main.c"), b"int main;").expect("write");
        let i = import(&r, &s).await;
        assert!(i.error.is_none(), "{:?}", i.error);
        assert_eq!(names(&i), [&b"proj"[..]]);
        assert_eq!(i.skipped, 3);
        assert!(!r.folder.path().join(".gitconfig").exists());
        assert!(!r.folder.path().join("proj/.git").exists());
        assert!(!r.folder.path().join("proj/.norte-partial.x").exists());
        assert!(r.folder.path().join("proj/main.c").exists());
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

    /// Final review: the undo range starts where the import does, not at
    /// the command's entry — what the reader did while the command ran is
    /// not in it.
    #[tokio::test]
    async fn the_range_starts_at_the_import_not_the_command() {
        let r = rig().await;
        let record = |what: &'static str| {
            r.journal
                .journal()
                .record(what, b"x", None, Reversal::Irreversible, None, &Actor::User)
        };
        let command = record("command").await.expect("recorded");
        let meanwhile = record("reader").await.expect("recorded");
        let s = r.engine.ai_scratch().await.expect("scratch");
        std::fs::write(s.dir.join("a"), b"a").expect("write");
        let i = import(&r, &s).await;
        assert!(command < meanwhile);
        assert_eq!(i.from_seq, Some(meanwhile), "the floor is the head before");
        assert!(i.upto_seq.expect("a range") > meanwhile);
    }

    /// Final review: a folder the command left unreadable comes in (the
    /// scratch is opened up first) and the scratch still goes.
    #[cfg(unix)]
    #[tokio::test]
    async fn an_unreadable_folder_comes_in_and_the_scratch_goes() {
        use std::os::unix::fs::PermissionsExt;
        let r = rig().await;
        let s = r.engine.ai_scratch().await.expect("scratch");
        let dir = s.dir.clone();
        std::fs::create_dir(dir.join("d")).expect("mkdir");
        std::fs::write(dir.join("d/f"), b"f").expect("write");
        std::fs::set_permissions(dir.join("d"), std::fs::Permissions::from_mode(0o000))
            .expect("chmod");
        let i = import(&r, &s).await;
        assert!(i.error.is_none(), "{:?}", i.error);
        assert!(r.folder.path().join("d/f").exists());
        std::fs::set_permissions(dir.join("d"), std::fs::Permissions::from_mode(0o000))
            .expect("chmod again");
        std::thread::spawn(move || drop(s)).join().expect("dropped");
        assert!(!dir.exists(), "a closed folder does not keep the scratch");
    }

    /// Final review: a cancel mid-import answers what came in, never an
    /// error that drops it.
    #[tokio::test]
    async fn a_cancelled_import_answers_what_it_did() {
        let r = rig().await;
        let s = r.engine.ai_scratch().await.expect("scratch");
        std::fs::write(s.dir.join("a"), b"a").expect("write");
        std::fs::write(s.dir.join("b"), b"b").expect("write");
        let cancel = CancellationToken::new();
        cancel.cancel();
        let i = r
            .engine
            .ai_import(&s, &r.here(), &Actor::User, &cancel)
            .await
            .expect("answers");
        assert!(i.files.is_empty());
        assert_eq!(i.left_out, 2);
        assert!(matches!(i.error, Some(Error::Cancelled)), "{:?}", i.error);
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

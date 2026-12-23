//! What the model is told about the machine before it proposes a command
//! (spec 2026-12-22 §1): the OS, the shell, whether commands are isolated,
//! and which general-purpose programs are on the `PATH` commands get —
//! found by looking, never by running them.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Programs many people have and a model reaches for. Never one per job:
/// a name earns its place by being general-purpose.
pub(crate) const PROGRAMS: &[&str] = &[
    "7z",
    "awk",
    "convert",
    "curl",
    "exiftool",
    "ffmpeg",
    "find",
    "git",
    "gs",
    "gzip",
    "img2pdf",
    "jq",
    "libreoffice",
    "magick",
    "mlr",
    "mutool",
    "node",
    "ocrmypdf",
    "pandoc",
    "pdftoppm",
    "pdftotext",
    "perl",
    "pwsh",
    "python",
    "python3",
    "qpdf",
    "rsync",
    "ruby",
    "sed",
    "soffice",
    "sqlite3",
    "tar",
    "tesseract",
    "unzip",
    "wget",
    "xmllint",
    "xz",
    "zip",
    "zstd",
];

/// A probe this old is looked at again: the reader may have installed
/// something since.
pub(crate) const PROBE_TTL: Duration = Duration::from_mins(10);

/// What a run tells the model about the machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AiEnv {
    /// The [`PROGRAMS`] found, in that order.
    pub programs: Vec<&'static str>,
    /// Commands run under `bwrap`.
    pub sandboxed: bool,
    /// The reader's home folder: where to look for a file that is in
    /// neither pane.
    pub home: Option<PathBuf>,
}

/// The [`PROGRAMS`] that some folder of `path` holds as an executable file.
/// Blocking: call it through `spawn_blocking`.
pub(crate) fn probe(path: Option<&OsStr>) -> Vec<&'static str> {
    let Some(path) = path else {
        return Vec::new();
    };
    let dirs: Vec<_> = std::env::split_paths(path).collect();
    PROGRAMS
        .iter()
        .copied()
        .filter(|name| dirs.iter().any(|d| executable(&d.join(exe(name)))))
        .collect()
}

/// The first executable `name` in an absolute folder of `path` (a relative
/// one would be looked up here and run from the command's folder).
/// Blocking.
pub(crate) fn which(name: &str, path: Option<&OsStr>) -> Option<PathBuf> {
    std::env::split_paths(path?)
        .filter(|d| d.is_absolute())
        .map(|d| d.join(exe(name)))
        .find(|p| executable(p))
}

#[cfg(windows)]
fn exe(name: &str) -> String {
    format!("{name}.exe")
}

#[cfg(not(windows))]
fn exe(name: &str) -> String {
    name.to_owned()
}

#[cfg(unix)]
fn executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn executable(p: &Path) -> bool {
    std::fs::metadata(p).is_ok_and(|m| m.is_file())
}

/// The line the run's prompt carries.
pub(crate) fn env_line(env: &AiEnv) -> String {
    let found = if env.programs.is_empty() {
        "none of the usual ones".to_owned()
    } else {
        env.programs.join(", ")
    };
    let home = env.home.as_ref().map_or_else(String::new, |h| {
        format!(" The reader's home folder is `{}`.", h.display())
    });
    format!(
        "Environment: {os}, shell `{shell}`; commands {isolated}.{home} Programs \
         found: {found}. Other programs may exist; a missing one fails and you \
         read the error.",
        os = std::env::consts::OS,
        shell = crate::ai_chat::shell_label(),
        isolated = if env.sandboxed {
            "are isolated"
        } else {
            "are NOT isolated"
        },
    )
}

impl crate::Engine {
    /// The home folder the model is told, instead of this process's: for a
    /// harness that plays the reader in a folder of its own. Set once,
    /// before the first run.
    pub fn set_ai_home(&self, home: PathBuf) {
        let _ = self.ai_home.set(home);
    }

    /// The machine as the model is told it, probed at most every
    /// [`PROBE_TTL`].
    pub(crate) async fn ai_env(&self) -> Arc<AiEnv> {
        if let Ok(guard) = self.ai_env.lock()
            && let Some((at, env)) = guard.as_ref()
            && at.elapsed() < PROBE_TTL
        {
            return Arc::clone(env);
        }
        let home = self.ai_home.get().cloned().or_else(std::env::home_dir);
        let fallback = home.clone();
        let env = crate::blocking::spawn_blocking(|| AiEnv {
            programs: probe(
                super::exec::scrubbed_env()
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("PATH"))
                    .map(|(_, v)| v.as_os_str()),
            ),
            sandboxed: super::exec::find_bwrap().is_some(),
            home,
        })
        .await
        .map_or_else(
            |_| {
                Arc::new(AiEnv {
                    programs: Vec::new(),
                    sandboxed: false,
                    home: fallback,
                })
            },
            Arc::new,
        );
        if let Ok(mut guard) = self.ai_env.lock() {
            *guard = Some((Instant::now(), Arc::clone(&env)));
        }
        env
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn probe_finds_only_executables() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().expect("tempdir");
        let file = |name: &str, mode: u32| {
            let p = dir.path().join(name);
            std::fs::write(&p, b"#!/bin/sh\n").expect("write");
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).expect("chmod");
        };
        file("pandoc", 0o755);
        file("jq", 0o644);
        file("notalisted", 0o755);
        std::fs::create_dir(dir.path().join("ffmpeg")).expect("mkdir");
        assert_eq!(probe(Some(dir.path().as_os_str())), ["pandoc"]);
    }

    #[test]
    fn probe_with_no_path_finds_nothing() {
        assert!(probe(None).is_empty());
    }

    #[test]
    fn the_line_names_the_environment() {
        let line = env_line(&AiEnv {
            programs: vec!["pandoc", "python3"],
            sandboxed: true,
            home: Some(PathBuf::from("/home/ana")),
        });
        // 2026-12-22: told no home, the model could not look for a file
        // in neither pane ("extract C10.zip" with it in ~/Downloads).
        assert!(line.contains("home folder is `/home/ana`"), "{line}");
        assert!(line.contains("pandoc, python3"), "{line}");
        assert!(line.contains("are isolated"), "{line}");
        assert!(line.contains(std::env::consts::OS), "{line}");
        let open = env_line(&AiEnv {
            programs: Vec::new(),
            sandboxed: false,
            home: None,
        });
        assert!(open.contains("NOT isolated"), "{open}");
        assert!(!open.contains("home folder"), "{open}");
    }
}

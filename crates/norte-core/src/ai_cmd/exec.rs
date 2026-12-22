//! Running one shell line for the assistant (ADR 0201): `sh -c` in its own
//! process group, stdin closed, the environment scrubbed, inside `bwrap`
//! when there is one; output kept to its first and last 15 000 bytes, a
//! live tail for the panel, and the whole group killed on timeout or
//! cancel.

use std::collections::VecDeque;
use std::ffi::OsStr;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use norte_proto::methods::{AI_RUN_OUTPUT_LINE_MAX, AI_RUN_OUTPUT_LINES, AiCommandKill};
use tokio::io::AsyncReadExt as _;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::ai_chat::ScriptLang;

/// What the model gets of a command's output, at most.
pub(crate) const OUTPUT_MAX: usize = 30_000;
const HALF: usize = OUTPUT_MAX / 2;
/// `timeout_s` when the model gives none (or 0).
pub(crate) const TIMEOUT_DEFAULT_S: u64 = 120;
/// `timeout_s` is clamped to this.
pub(crate) const TIMEOUT_MAX_S: u64 = 600;
/// How often the live tail goes to the panel, at most.
const TAIL_EVERY: Duration = Duration::from_millis(250);
/// TERM → KILL, and how long the pipes may stay open after the shell is
/// gone.
const GRACE: Duration = Duration::from_secs(2);
const CHUNK: usize = 8 * 1024;
// A run's clock waits for one command up to the SDK's ceiling (the daemon
// and the panels share `norte_client::ai_clock`): it must cover the
// longest a command can take, kill and drain included.
const _: () = assert!(
    norte_client::ai_clock::AI_COMMAND_CEILING.as_secs() >= TIMEOUT_MAX_S + 2 * GRACE.as_secs()
);

/// `bwrap`'s view of the machine (ADR 0201 §4.6): `/` read-only, a private
/// `/tmp`, the working folder read-write, and what follows.
#[derive(Debug, Clone, Default)]
pub(crate) struct Sandbox {
    pub bwrap: PathBuf,
    /// Mounts over the writable working folder, in order, each covering
    /// what came before: what [`plan_layers`] takes back from it, so no
    /// command plants a program on `PATH` or a line in a shell's startup
    /// file for the next one, outside the sandbox.
    pub layers: Vec<Layer>,
    /// Folders under an empty tmpfs: vetoed ones, norte's config and state,
    /// and the sockets a command could reach the reader's session through
    /// (`$XDG_RUNTIME_DIR`: norte's daemon, D-Bus, the keyring, gpg). Each
    /// must exist and be a folder, or `bwrap` refuses to start.
    pub hidden: Vec<PathBuf>,
    /// Vetoed files, read as empty (`/dev/null` bound over them).
    pub hidden_files: Vec<PathBuf>,
}

/// One mount over the working folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Layer {
    ReadOnly(PathBuf),
    Writable(PathBuf),
}

/// What the working folder `cwd` gives back read-only, in order:
///
/// - the home, when it is under `cwd`, whole — so a dotfile cannot be
///   CREATED either (`~/.zshenv`) — with its `plain` entries (not dot, not
///   links, as the caller listed them) writable again;
/// - `cwd` itself when it is inside a dot folder of the home (`~/.config`:
///   startup files, autostart, user units), which a grant given at `~`
///   covers;
/// - the `PATH` folders under `cwd`, last, over a plain entry they sit in.
pub(crate) fn plan_layers(
    cwd: &Path,
    home: Option<&Path>,
    path: &[PathBuf],
    plain: &[PathBuf],
) -> Vec<Layer> {
    let mut layers = Vec::new();
    if let Some(home) = home {
        if home.starts_with(cwd) {
            layers.push(Layer::ReadOnly(home.to_path_buf()));
            layers.extend(plain.iter().cloned().map(Layer::Writable));
        } else if cwd.strip_prefix(home).is_ok_and(|rest| {
            rest.components()
                .next()
                .is_some_and(|c| c.as_os_str().as_encoded_bytes().starts_with(b"."))
        }) {
            return vec![Layer::ReadOnly(cwd.to_path_buf())];
        }
    }
    layers.extend(
        path.iter()
            .filter(|p| p.is_absolute() && p.starts_with(cwd))
            .cloned()
            .map(Layer::ReadOnly),
    );
    layers
}

/// `bwrap` at a fixed path owned by root and writable by nobody else: one
/// on `PATH` could be a program an earlier command planted. Blocking: call
/// it through `spawn_blocking`.
pub(crate) fn find_bwrap() -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt as _;
        ["/usr/bin/bwrap", "/bin/bwrap", "/usr/local/bin/bwrap"]
            .into_iter()
            .map(PathBuf::from)
            .find(|p| {
                std::fs::metadata(p).is_ok_and(|m| {
                    m.is_file() && m.uid() == 0 && m.mode() & 0o022 == 0 && m.mode() & 0o111 != 0
                })
            })
    }
    #[cfg(not(target_os = "linux"))]
    None
}

#[cfg(windows)]
fn find_on_path(name: &OsStr) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(name))
        .find(|p| is_executable(p))
}

#[cfg(windows)]
fn is_executable(p: &Path) -> bool {
    std::fs::metadata(p).is_ok_and(|m| m.is_file())
}

/// Resolves the shell [`argv`] uses where that touches the disk (Windows'
/// `PATH` lookup), so `argv` does not on an async thread. Blocking: call it
/// through `spawn_blocking`.
pub(crate) fn warm_shell() {
    let _ = shell();
}

/// What a command runs: a shell line, or a script file by its interpreter
/// (spec 2026-12-22 §2).
pub(crate) enum Runnable<'a> {
    Line(&'a str),
    Script {
        interpreter: &'a Path,
        /// The script, written by the daemon where only it can write.
        file: &'a Path,
    },
}

/// The scratch a command in out mode writes to (spec 2026-12-22 §3).
pub(crate) struct OutDir {
    /// Where it is on the machine, in the daemon's state.
    pub host: PathBuf,
    /// What the command sees as `$OUT`: [`OUT_INSIDE`] under `bwrap`,
    /// `host` without it.
    pub inside: PathBuf,
}

/// `$OUT` inside the sandbox, on its private `/tmp`.
pub(crate) const OUT_INSIDE: &str = "/tmp/norte-out";

/// The `XDG_*` homes a sandboxed command gets, in either mode, on the
/// private `/tmp`: the real ones are read-only there, and programs that
/// cannot write their cache (fontconfig, an office suite) fail.
const XDG: &[(&str, &str)] = &[
    ("XDG_CONFIG_HOME", "/tmp/xdg/config"),
    ("XDG_CACHE_HOME", "/tmp/xdg/cache"),
    ("XDG_DATA_HOME", "/tmp/xdg/data"),
    ("XDG_STATE_HOME", "/tmp/xdg/state"),
];

/// Whether a command in `cwd` gets the [`XDG`] homes: only under `bwrap`,
/// and only when `cwd` does not hold `/tmp` — there the folder's own mount
/// covers the private `/tmp`, and a `/tmp/xdg` another user planted would
/// be the command's config.
pub(crate) fn private_homes(cwd: &Path, sandboxed: bool) -> bool {
    sandboxed && !Path::new("/tmp").starts_with(cwd)
}

/// The program and arguments that run `line` in `cwd`, writing in place.
#[cfg(test)]
pub(crate) fn argv(line: &str, cwd: &Path, sandbox: Option<&Sandbox>) -> (OsString, Vec<OsString>) {
    argv_for(&Runnable::Line(line), cwd, sandbox, None)
}

/// The program and arguments that run `what` in `cwd`. With `out`, under
/// `bwrap`, the folder is read-only and only the scratch is writable.
pub(crate) fn argv_for(
    what: &Runnable<'_>,
    cwd: &Path,
    sandbox: Option<&Sandbox>,
    out: Option<&OutDir>,
) -> (OsString, Vec<OsString>) {
    let inside_script = |file: &Path| {
        let mut name = OsString::from("/tmp/norte-script");
        if let Some(ext) = file.extension() {
            name.push(".");
            name.push(ext);
        }
        PathBuf::from(name)
    };
    let (shell, shell_args) = match what {
        Runnable::Line(line) => {
            let (shell, mut shell_args) = shell();
            shell_args.push((*line).into());
            (shell, shell_args)
        }
        Runnable::Script { interpreter, file } => {
            let mut args = script_flags(interpreter);
            args.push(if sandbox.is_some() {
                inside_script(file).into_os_string()
            } else {
                file.as_os_str().to_owned()
            });
            (interpreter.as_os_str().to_owned(), args)
        }
    };
    let Some(sb) = sandbox else {
        return (shell, shell_args);
    };
    // Order matters: each mount covers what came before it. A private `/tmp`
    // first (the real one holds other programs' sockets), then the working
    // folder, which may be under it, then what is taken back from it.
    let mut a: Vec<OsString> = [
        "--ro-bind",
        "/",
        "/",
        "--dev",
        "/dev",
        "--proc",
        "/proc",
        "--tmpfs",
        "/tmp",
        "--setenv",
        "TMPDIR",
        "/tmp",
    ]
    .map(OsString::from)
    .into();
    if out.is_some() {
        // Nothing writable, so nothing to take back: no layers.
        a.extend(["--ro-bind".into(), cwd.into(), cwd.into()]);
    } else {
        a.extend(["--bind".into(), cwd.into(), cwd.into()]);
        for layer in &sb.layers {
            let (how, p) = match layer {
                Layer::ReadOnly(p) => ("--ro-bind", p),
                Layer::Writable(p) => ("--bind", p),
            };
            a.extend([how.into(), p.into(), p.into()]);
        }
    }
    for dir in &sb.hidden {
        a.extend(["--tmpfs".into(), dir.into()]);
    }
    for file in &sb.hidden_files {
        a.extend(["--ro-bind".into(), "/dev/null".into(), file.into()]);
    }
    // After the hidden folders: the script and the scratch live in the
    // daemon's state, which is one of them.
    if let Runnable::Script { file, .. } = what {
        a.extend(["--ro-bind".into(), file.into(), inside_script(file).into()]);
    }
    if let Some(out) = out {
        a.extend(["--bind".into(), (&out.host).into(), OUT_INSIDE.into()]);
    }
    if private_homes(cwd, true) {
        for (_, dir) in XDG {
            a.extend(["--dir".into(), (*dir).into()]);
        }
    }
    a.extend(
        [
            "--unshare-pid",
            "--unshare-ipc",
            "--die-with-parent",
            "--new-session",
            "--chdir",
        ]
        .map(OsString::from),
    );
    a.push(cwd.into());
    a.push("--".into());
    a.push(shell);
    a.extend(shell_args);
    (sb.bwrap.clone().into_os_string(), a)
}

/// What a script's interpreter needs before the file: PowerShell's
/// non-interactive `-File`; nothing for the others.
fn script_flags(interpreter: &Path) -> Vec<OsString> {
    let name = interpreter
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if name == "pwsh" || name == "powershell" {
        ["-NoProfile", "-NonInteractive", "-File"]
            .map(OsString::from)
            .into()
    } else {
        Vec::new()
    }
}

/// The program that runs a script in `lang`: `/bin/sh` by its path, the
/// first `python3` (then `python`) on `path`, PowerShell only on Windows.
/// Blocking: call it through `spawn_blocking`.
pub(crate) fn interpreter(lang: ScriptLang, path: Option<&OsStr>) -> Option<PathBuf> {
    match lang {
        ScriptLang::Sh => cfg!(unix).then(|| PathBuf::from("/bin/sh")),
        ScriptLang::Python => ["python3", "python"]
            .into_iter()
            .find_map(|n| super::env::which(n, path)),
        ScriptLang::PowerShell if cfg!(windows) => ["pwsh", "powershell"]
            .into_iter()
            .find_map(|n| super::env::which(n, path)),
        ScriptLang::PowerShell => None,
    }
}

/// The command's environment: `base`, plus `$OUT` in out mode and, with
/// `homes` ([`private_homes`]), the [`XDG`] homes on the private `/tmp`.
pub(crate) fn run_env(
    mut base: Vec<(OsString, OsString)>,
    out: Option<&OutDir>,
    homes: bool,
) -> Vec<(OsString, OsString)> {
    let mut set = |k: &str, v: OsString| {
        base.retain(|(n, _)| n != k);
        base.push((k.into(), v));
    };
    if let Some(out) = out {
        set("OUT", out.inside.clone().into_os_string());
    }
    if homes {
        for (k, v) in XDG {
            set(k, (*v).into());
        }
    }
    base
}

/// `/bin/sh` by its path: a `sh` on `PATH` could be one a command planted.
#[cfg(unix)]
fn shell() -> (OsString, Vec<OsString>) {
    ("/bin/sh".into(), vec!["-c".into()])
}

/// Which PowerShell, looked up on `PATH` once: the lookup touches the disk
/// once per `PATH` folder, so [`warm_shell`] does it off the async threads.
#[cfg(windows)]
static WINDOWS_SHELL: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();

#[cfg(windows)]
fn shell() -> (OsString, Vec<OsString>) {
    let program = *WINDOWS_SHELL.get_or_init(|| {
        if find_on_path(OsStr::new("pwsh.exe")).is_some() {
            "pwsh.exe"
        } else {
            "powershell.exe"
        }
    });
    (
        program.into(),
        vec![
            "-NoProfile".into(),
            "-NonInteractive".into(),
            "-Command".into(),
        ],
    )
}

/// The variables a command gets (ADR 0201): an allowlist, because a
/// denylist of secret-looking names always misses one (`GITHUB_PAT`,
/// `MYSQL_PWD`, `BW_SESSION`, a password inside `DATABASE_URL`), and the
/// session's sockets (`DBUS_SESSION_BUS_ADDRESS`, `SSH_AUTH_SOCK`,
/// `DISPLAY`) are ways out of the sandbox.
const KEEP: &[&str] = &[
    "HOME",
    "LANG",
    "LANGUAGE",
    "LOGNAME",
    "PATH",
    "SHELL",
    "TERM",
    "TMPDIR",
    "TZ",
    "USER",
    // Windows: what programs need to start at all.
    "APPDATA",
    "COMSPEC",
    "HOMEDRIVE",
    "HOMEPATH",
    "LOCALAPPDATA",
    "NUMBER_OF_PROCESSORS",
    "OS",
    "PATHEXT",
    "PROCESSOR_ARCHITECTURE",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "PSMODULEPATH",
    "SYSTEMDRIVE",
    "SYSTEMROOT",
    "TEMP",
    "TMP",
    "USERNAME",
    "USERPROFILE",
    "WINDIR",
];

/// This process's environment, kept to [`KEEP`] and `LC_*`.
pub(crate) fn scrubbed_env() -> Vec<(OsString, OsString)> {
    scrubbed(std::env::vars_os())
}

/// [`scrubbed_env`] over any set of variables. A kept value with a
/// password in a URL (`http://u:p@proxy`) goes too.
pub(crate) fn scrubbed(
    vars: impl IntoIterator<Item = (OsString, OsString)>,
) -> Vec<(OsString, OsString)> {
    vars.into_iter()
        .filter(|(name, value)| {
            let upper = name.to_string_lossy().to_uppercase();
            (KEEP.contains(&upper.as_str()) || upper.starts_with("LC_"))
                && !has_url_password(&value.to_string_lossy())
        })
        .collect()
}

/// `scheme://user:password@host` somewhere in `value`.
fn has_url_password(value: &str) -> bool {
    value.match_indices("://").any(|(at, _)| {
        let rest = &value[at + 3..];
        let authority = rest.split(['/', ' ']).next().unwrap_or_default();
        authority
            .rsplit_once('@')
            .is_some_and(|(userinfo, _)| userinfo.contains(':'))
    })
}

/// How a command ended, and what it printed.
#[derive(Debug)]
pub(crate) struct Ran {
    /// `None` when a signal ended it (or the platform gave no code).
    pub exit: Option<i32>,
    pub killed: Option<AiCommandKill>,
    pub ms: u64,
    /// [`capped`]: stdout and stderr interleaved by arrival.
    pub output: Vec<u8>,
    /// Bytes dropped between the head and the tail.
    pub cut: u64,
}

/// The first and the last [`OUTPUT_MAX`]/2 bytes, and what fell between:
/// memory stays bounded whatever the command prints.
#[derive(Debug)]
struct Capture {
    head: Vec<u8>,
    tail: VecDeque<u8>,
    cut: u64,
}

impl Capture {
    fn new() -> Self {
        Self {
            head: Vec::with_capacity(HALF),
            tail: VecDeque::with_capacity(HALF + CHUNK),
            cut: 0,
        }
    }

    fn push(&mut self, mut bytes: &[u8]) {
        let room = HALF - self.head.len();
        let n = room.min(bytes.len());
        self.head.extend_from_slice(&bytes[..n]);
        bytes = &bytes[n..];
        if bytes.len() >= HALF {
            let skip = bytes.len() - HALF;
            self.cut += (self.tail.len() + skip) as u64;
            self.tail.clear();
            self.tail.extend(&bytes[skip..]);
            return;
        }
        self.tail.extend(bytes);
        let over = self.tail.len().saturating_sub(HALF);
        if over > 0 {
            self.tail.drain(..over);
            self.cut += over as u64;
        }
    }

    /// The last lines, for the panel: at most [`AI_RUN_OUTPUT_LINES`] of
    /// [`AI_RUN_OUTPUT_LINE_MAX`] characters, a `\r` redraw showing its
    /// last state.
    fn last_lines(&self) -> Vec<String> {
        const WINDOW: usize = 4 * 1024;
        let (a, b) = self.tail.as_slices();
        let mut end: Vec<u8> = if self.tail.is_empty() {
            self.head[self.head.len().saturating_sub(WINDOW)..].to_vec()
        } else {
            a.iter().chain(b).copied().collect()
        };
        if end.len() > WINDOW {
            end.drain(..end.len() - WINDOW);
        }
        let text = String::from_utf8_lossy(&end);
        let mut lines: Vec<String> = text
            .trim_end_matches(['\n', '\r'])
            .rsplit('\n')
            .take(AI_RUN_OUTPUT_LINES)
            .map(|l| {
                let shown = l.trim_end_matches('\r').rsplit('\r').next().unwrap_or("");
                shown.chars().take(AI_RUN_OUTPUT_LINE_MAX).collect()
            })
            .collect();
        lines.reverse();
        lines
    }

    fn finish(self) -> (Vec<u8>, u64) {
        let (a, b) = self.tail.as_slices();
        let mut tail = a.to_vec();
        tail.extend_from_slice(b);
        (capped(&self.head, &tail, self.cut), self.cut)
    }
}

/// `head`, a `[… N bytes cut …]` line when `cut` > 0, then `tail`.
pub(crate) fn capped(head: &[u8], tail: &[u8], cut: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(head.len() + tail.len() + 40);
    out.extend_from_slice(head);
    if cut > 0 {
        out.extend_from_slice(format!("\n[… {cut} bytes cut …]\n").as_bytes());
    }
    out.extend_from_slice(tail);
    out
}

/// Kills the group if [`run_line`] is dropped before the command ends:
/// `kill_on_drop` alone reaches only the shell, not what it started.
struct GroupGuard {
    pid: Option<u32>,
}

impl Drop for GroupGuard {
    fn drop(&mut self) {
        if let Some(pid) = self.pid {
            signal_group(pid, true);
        }
    }
}

/// Runs `argv` and waits for it, the timeout or `cancel`.
///
/// # Errors
/// Starting the program (not on `PATH`, `cwd` gone).
pub(crate) async fn run_line(
    argv: (OsString, Vec<OsString>),
    cwd: &Path,
    env: Vec<(OsString, OsString)>,
    timeout: Duration,
    cancel: &CancellationToken,
    tail: &mpsc::Sender<Vec<String>>,
) -> io::Result<Ran> {
    let (program, words) = argv;
    let mut cmd = tokio::process::Command::new(program);
    cmd.args(words)
        .current_dir(cwd)
        .env_clear()
        .envs(env)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    // Its own group: what the TERM/KILL reaches, the shell AND what it left
    // running in the background.
    #[cfg(unix)]
    cmd.process_group(0);
    let started = Instant::now();
    let mut child = cmd.spawn()?;
    let mut guard = GroupGuard { pid: child.id() };

    let (tx, mut rx) = mpsc::channel::<Vec<u8>>(16);
    if let Some(out) = child.stdout.take() {
        crate::blocking::spawn(pump(out, tx.clone()));
    }
    if let Some(err) = child.stderr.take() {
        crate::blocking::spawn(pump(err, tx.clone()));
    }
    drop(tx);

    let mut capture = Capture::new();
    let mut dirty = false;
    let mut killed = None;
    let mut status = None;
    let mut eof = false;
    let deadline = tokio::time::sleep(timeout);
    let mut escalate = None::<tokio::time::Instant>;
    let mut drain_until = None::<tokio::time::Instant>;
    let mut tick = tokio::time::interval(TAIL_EVERY);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let wait = child.wait();
    tokio::pin!(deadline, wait);

    loop {
        if eof && status.is_some() {
            break;
        }
        tokio::select! {
            chunk = rx.recv(), if !eof => match chunk {
                Some(c) => {
                    capture.push(&c);
                    dirty = true;
                }
                None => eof = true,
            },
            s = &mut wait, if status.is_none() => {
                status = Some(s?);
                guard.pid = None;
                drain_until = Some(tokio::time::Instant::now() + GRACE);
            }
            // The shell is gone but something it left holds the pipes.
            () = sleep_until(drain_until), if drain_until.is_some() && !eof => break,
            () = &mut deadline, if killed.is_none() && status.is_none() => {
                killed = Some(AiCommandKill::Timeout);
                escalate = stop(guard.pid);
            }
            () = cancel.cancelled(), if killed.is_none() && status.is_none() => {
                killed = Some(AiCommandKill::Cancel);
                escalate = stop(guard.pid);
            }
            () = sleep_until(escalate), if escalate.is_some() && status.is_none() => {
                escalate = None;
                if let Some(pid) = guard.pid {
                    signal_group(pid, true);
                }
            }
            _ = tick.tick() => if dirty {
                dirty = false;
                let _ = tail.try_send(capture.last_lines());
            }
        }
    }
    if dirty {
        let _ = tail.try_send(capture.last_lines());
    }
    let status = status.unwrap_or_default();
    let (output, cut) = capture.finish();
    Ok(Ran {
        exit: status.code(),
        killed,
        ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        output,
        cut,
    })
}

async fn sleep_until(at: Option<tokio::time::Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

async fn pump(mut from: impl tokio::io::AsyncRead + Unpin, to: mpsc::Sender<Vec<u8>>) {
    let mut buf = vec![0; CHUNK];
    loop {
        match from.read(&mut buf).await {
            Ok(0) | Err(_) => return,
            Ok(n) => {
                if to.send(buf[..n].to_vec()).await.is_err() {
                    return;
                }
            }
        }
    }
}

/// TERM now; the KILL that follows is due at the returned instant.
fn stop(pid: Option<u32>) -> Option<tokio::time::Instant> {
    let pid = pid?;
    signal_group(pid, false);
    Some(tokio::time::Instant::now() + GRACE)
}

#[cfg(unix)]
fn signal_group(pid: u32, kill: bool) {
    use rustix::process::{Pid, Signal, kill_process_group};
    let Some(pid) = i32::try_from(pid).ok().and_then(Pid::from_raw) else {
        return;
    };
    // The group may be gone already: nothing to report.
    let _ = kill_process_group(pid, if kill { Signal::KILL } else { Signal::TERM });
}

#[cfg(windows)]
fn signal_group(pid: u32, _kill: bool) {
    // No TERM to send a tree on Windows: /T /F ends it at once.
    let _ = std::process::Command::new("taskkill")
        .args(["/T", "/F", "/PID", &pid.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrubbed_env_keeps_only_the_allowlist() {
        let vars = [
            ("MY_API_KEY", "v"),
            ("GITHUB_PAT", "v"),
            ("MYSQL_PWD", "v"),
            ("BW_SESSION", "v"),
            ("NORTE_X", "v"),
            ("PATH", "/usr/bin"),
            ("LANG", "C"),
            ("LC_ALL", "C"),
            ("DATABASE_URL", "postgres://u:p@db/x"),
            ("SSH_AUTH_SOCK", "/run/a"),
            ("DBUS_SESSION_BUS_ADDRESS", "unix:path=/run/bus"),
            ("DISPLAY", ":0"),
            // Kept by name, dropped for its value.
            ("TZ", "http://u:secret@x/"),
        ]
        .map(|(n, v)| (OsString::from(n), OsString::from(v)));
        let kept: Vec<_> = scrubbed(vars).into_iter().map(|(n, _)| n).collect();
        assert_eq!(kept, ["PATH", "LANG", "LC_ALL"].map(OsString::from));
        assert!(!has_url_password("https://example.org/a:b@c"));
        assert!(has_url_password("x https://u:p@h"));
    }

    #[test]
    fn reading_is_bounded_while_the_command_runs() {
        let mut c = Capture::new();
        let chunk = vec![b'a'; CHUNK];
        let mut total = 0u64;
        while total < 50 * 1024 * 1024 {
            c.push(&chunk);
            total += CHUNK as u64;
            assert!(
                c.head.capacity() + c.tail.capacity() <= 2 * OUTPUT_MAX,
                "{} + {}",
                c.head.capacity(),
                c.tail.capacity()
            );
        }
        assert_eq!(c.cut, total - OUTPUT_MAX as u64);
        // One push bigger than a half keeps its own end.
        let mut c = Capture::new();
        let mut big = vec![b'x'; 3 * OUTPUT_MAX];
        *big.last_mut().expect("non-empty") = b'z';
        c.push(&big);
        assert_eq!(c.cut, 2 * OUTPUT_MAX as u64);
        assert_eq!(c.tail.back(), Some(&b'z'));
    }

    #[test]
    fn the_live_tail_is_the_last_lines_cut_to_size() {
        let mut c = Capture::new();
        for i in 0..20 {
            c.push(format!("line {i}\n").as_bytes());
        }
        c.push(b"10%\r50%\r100%\n");
        c.push(&[b'w'; 1000]);
        let lines = c.last_lines();
        assert_eq!(lines.len(), AI_RUN_OUTPUT_LINES);
        assert_eq!(lines[AI_RUN_OUTPUT_LINES - 2], "100%");
        assert_eq!(
            lines[AI_RUN_OUTPUT_LINES - 1].chars().count(),
            AI_RUN_OUTPUT_LINE_MAX
        );
    }

    fn ro(p: &str) -> Layer {
        Layer::ReadOnly(p.into())
    }

    fn rw(p: &str) -> Layer {
        Layer::Writable(p.into())
    }

    /// Final review 1: with the pane at `~`, a granted program could CREATE
    /// `~/.zshenv`, which only existing dotfiles bound read-only did not
    /// stop. The home goes read-only whole and its plain entries come back.
    #[test]
    fn the_home_is_read_only_but_for_its_plain_entries() {
        let path = ["/home/u/bin".into(), "/usr/bin".into()];
        let plain = ["/home/u/docs".into(), "/home/u/bin".into()];
        let home = Path::new("/home/u");
        assert_eq!(
            plan_layers(Path::new("/home/u"), Some(home), &path, &plain),
            [
                ro("/home/u"),
                rw("/home/u/docs"),
                rw("/home/u/bin"),
                ro("/home/u/bin")
            ]
        );
        assert_eq!(
            plan_layers(Path::new("/home"), Some(home), &[], &plain),
            [ro("/home/u"), rw("/home/u/docs"), rw("/home/u/bin")],
            "above the home too"
        );
    }

    /// A grant given at `~` covers `~/.config` too: inside a dot folder of
    /// the home nothing is writable.
    #[test]
    fn inside_a_dot_folder_of_the_home_nothing_is_writable() {
        let home = Path::new("/home/u");
        assert_eq!(
            plan_layers(Path::new("/home/u/.config/fish"), Some(home), &[], &[]),
            [ro("/home/u/.config/fish")]
        );
    }

    #[test]
    fn a_path_folder_under_the_work_folder_is_read_only() {
        let path = ["/home/u/p/bin".into(), "/usr/bin".into()];
        assert_eq!(
            plan_layers(
                Path::new("/home/u/p"),
                Some(Path::new("/home/u")),
                &path,
                &[]
            ),
            [ro("/home/u/p/bin")]
        );
    }

    #[cfg(unix)]
    #[test]
    fn argv_without_sandbox_is_sh_c() {
        let (p, a) = argv("ls -l", Path::new("/w"), None);
        assert_eq!(p, "/bin/sh");
        assert_eq!(a, ["-c", "ls -l"].map(OsString::from));
    }

    #[cfg(unix)]
    #[test]
    fn argv_with_sandbox_binds_cwd_and_tmp_and_hides_denied() {
        let sb = Sandbox {
            bwrap: "/usr/bin/bwrap".into(),
            layers: vec![ro("/w"), rw("/w/docs"), ro("/w/.local")],
            hidden: vec!["/w/secret".into(), "/home/u/.config/norte".into()],
            hidden_files: vec!["/w/.netrc".into()],
        };
        let (p, a) = argv("ls", Path::new("/w"), Some(&sb));
        assert_eq!(p, "/usr/bin/bwrap");
        let want = [
            "--ro-bind",
            "/",
            "/",
            "--dev",
            "/dev",
            "--proc",
            "/proc",
            "--tmpfs",
            "/tmp",
            "--setenv",
            "TMPDIR",
            "/tmp",
            "--bind",
            "/w",
            "/w",
            "--ro-bind",
            "/w",
            "/w",
            "--bind",
            "/w/docs",
            "/w/docs",
            "--ro-bind",
            "/w/.local",
            "/w/.local",
            "--tmpfs",
            "/w/secret",
            "--tmpfs",
            "/home/u/.config/norte",
            "--ro-bind",
            "/dev/null",
            "/w/.netrc",
            "--dir",
            "/tmp/xdg/config",
            "--dir",
            "/tmp/xdg/cache",
            "--dir",
            "/tmp/xdg/data",
            "--dir",
            "/tmp/xdg/state",
            "--unshare-pid",
            "--unshare-ipc",
            "--die-with-parent",
            "--new-session",
            "--chdir",
            "/w",
            "--",
            "/bin/sh",
            "-c",
            "ls",
        ]
        .map(OsString::from);
        assert_eq!(a, want);
    }

    /// Security review: a folder that holds `/tmp` covers the private one;
    /// a `/tmp/xdg` planted there must not become the command's config.
    #[test]
    fn no_private_homes_where_the_folder_holds_tmp() {
        assert!(private_homes(Path::new("/w"), true));
        assert!(!private_homes(Path::new("/w"), false));
        assert!(!private_homes(Path::new("/"), true));
        assert!(!private_homes(Path::new("/tmp"), true));
        assert!(private_homes(Path::new("/tmp/x"), true));
        let sb = Sandbox {
            bwrap: "/usr/bin/bwrap".into(),
            ..Sandbox::default()
        };
        let (_, a) = argv("ls", Path::new("/"), Some(&sb));
        assert!(pos(&a, &["--dir", "/tmp/xdg/config"]).is_none(), "{a:?}");
    }

    fn out_dir() -> OutDir {
        OutDir {
            host: "/state/ai-out/7".into(),
            inside: OUT_INSIDE.into(),
        }
    }

    fn pos(a: &[OsString], seq: &[&str]) -> Option<usize> {
        a.windows(seq.len())
            .position(|w| w.iter().zip(seq).all(|(x, y)| x == y))
    }

    #[cfg(unix)]
    #[test]
    fn out_mode_binds_the_folder_read_only_and_out_writable() {
        let sb = Sandbox {
            bwrap: "/usr/bin/bwrap".into(),
            layers: vec![rw("/w/docs")],
            hidden: vec!["/state".into()],
            hidden_files: Vec::new(),
        };
        let out = out_dir();
        let (_, a) = argv_for(
            &Runnable::Line("ls"),
            Path::new("/w"),
            Some(&sb),
            Some(&out),
        );
        assert!(pos(&a, &["--ro-bind", "/w", "/w"]).is_some(), "{a:?}");
        assert!(pos(&a, &["--bind", "/w", "/w"]).is_none(), "{a:?}");
        // Nothing writable to take back: no layer re-opens a folder.
        assert!(
            pos(&a, &["--bind", "/w/docs", "/w/docs"]).is_none(),
            "{a:?}"
        );
        let bind_out = pos(&a, &["--bind", "/state/ai-out/7", OUT_INSIDE]).expect("out bound");
        let last_tmpfs = a.iter().rposition(|w| w == "--tmpfs").expect("tmpfs");
        assert!(
            bind_out > last_tmpfs,
            "the scratch lives in the hidden state dir: {a:?}"
        );
        for d in [
            "/tmp/xdg/config",
            "/tmp/xdg/cache",
            "/tmp/xdg/data",
            "/tmp/xdg/state",
        ] {
            assert!(pos(&a, &["--dir", d]).is_some(), "{d}: {a:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn here_mode_is_unchanged() {
        let sb = Sandbox {
            bwrap: "/usr/bin/bwrap".into(),
            layers: vec![ro("/w"), rw("/w/docs")],
            hidden: vec!["/w/secret".into()],
            hidden_files: vec!["/w/.netrc".into()],
        };
        assert_eq!(
            argv_for(&Runnable::Line("ls"), Path::new("/w"), Some(&sb), None),
            argv("ls", Path::new("/w"), Some(&sb))
        );
        assert_eq!(
            argv_for(&Runnable::Line("ls"), Path::new("/w"), None, None),
            argv("ls", Path::new("/w"), None)
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_script_runs_its_interpreter_on_the_bound_file() {
        let what = Runnable::Script {
            interpreter: Path::new("/usr/bin/python3"),
            file: Path::new("/state/ai-out/7.py"),
        };
        let (p, a) = argv_for(&what, Path::new("/w"), None, None);
        assert_eq!(p, "/usr/bin/python3");
        assert_eq!(a, ["/state/ai-out/7.py"].map(OsString::from));
        let sb = Sandbox {
            bwrap: "/usr/bin/bwrap".into(),
            hidden: vec!["/state".into()],
            ..Sandbox::default()
        };
        let (p, a) = argv_for(&what, Path::new("/w"), Some(&sb), Some(&out_dir()));
        assert_eq!(p, "/usr/bin/bwrap");
        let bind = pos(
            &a,
            &["--ro-bind", "/state/ai-out/7.py", "/tmp/norte-script.py"],
        )
        .expect("script bound");
        assert!(bind > a.iter().rposition(|w| w == "--tmpfs").expect("tmpfs"));
        assert!(
            a.ends_with(&["--", "/usr/bin/python3", "/tmp/norte-script.py"].map(OsString::from)),
            "{a:?}"
        );
    }

    #[test]
    fn run_env_sets_out_in_out_mode_and_xdg_with_private_homes() {
        let base = vec![(OsString::from("PATH"), OsString::from("/usr/bin"))];
        let get = |env: &[(OsString, OsString)], k: &str| {
            env.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone())
        };
        let out = out_dir();
        let env = run_env(base.clone(), Some(&out), true);
        assert_eq!(get(&env, "OUT"), Some(OUT_INSIDE.into()));
        assert_eq!(get(&env, "XDG_CACHE_HOME"), Some("/tmp/xdg/cache".into()));
        assert_eq!(get(&env, "XDG_CONFIG_HOME"), Some("/tmp/xdg/config".into()));
        let unsandboxed = OutDir {
            host: "/state/ai-out/7".into(),
            inside: "/state/ai-out/7".into(),
        };
        let env = run_env(base.clone(), Some(&unsandboxed), false);
        assert_eq!(get(&env, "OUT"), Some("/state/ai-out/7".into()));
        assert_eq!(get(&env, "XDG_CACHE_HOME"), None);
        // Here mode under bwrap: the homes, no `$OUT`.
        let env = run_env(base.clone(), None, true);
        assert_eq!(get(&env, "OUT"), None);
        assert_eq!(get(&env, "XDG_STATE_HOME"), Some("/tmp/xdg/state".into()));
        assert_eq!(run_env(base.clone(), None, false), base);
    }

    #[cfg(unix)]
    #[test]
    fn interpreter_prefers_python3() {
        use std::os::unix::fs::PermissionsExt as _;
        let d = tempfile::tempdir().expect("tmp");
        let (a, b) = (d.path().join("a"), d.path().join("b"));
        for dir in [&a, &b] {
            std::fs::create_dir(dir).expect("mkdir");
        }
        let mk = |p: PathBuf| {
            std::fs::write(&p, b"").expect("write");
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        };
        mk(a.join("python"));
        mk(b.join("python3"));
        let path = std::env::join_paths([&a, &b]).expect("path");
        assert_eq!(
            interpreter(ScriptLang::Python, Some(&path)),
            Some(b.join("python3"))
        );
        assert_eq!(
            interpreter(ScriptLang::Sh, None),
            Some(PathBuf::from("/bin/sh"))
        );
        assert_eq!(interpreter(ScriptLang::PowerShell, Some(&path)), None);
        // A relative folder is never searched: it would run from `cwd`.
        // `../../scripts` names this repository's executable scripts from
        // the crate's folder, where tests run.
        let rel = OsString::from("../../scripts");
        let abs = std::env::current_dir().expect("cwd").join(&rel);
        assert!(super::super::env::which("wt.sh", Some(abs.as_os_str())).is_some());
        assert_eq!(super::super::env::which("wt.sh", Some(&rel)), None);
    }

    #[cfg(target_os = "linux")]
    async fn run_sandboxed(
        what: &Runnable<'_>,
        work: &Path,
        sb: &Sandbox,
        out: &OutDir,
        secs: u64,
    ) -> Ran {
        let (tx, _rx) = mpsc::channel(4);
        run_line(
            argv_for(what, work, Some(sb), Some(out)),
            work,
            run_env(scrubbed_env(), Some(out), true),
            Duration::from_secs(secs),
            &CancellationToken::new(),
            &tx,
        )
        .await
        .expect("runs")
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn a_script_writes_to_out_and_not_to_the_folder() {
        let Some(bwrap) = find_bwrap() else {
            eprintln!("no bwrap: skipped");
            return;
        };
        let root = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).expect("tmp");
        let (work, state) = (root.path().join("work"), root.path().join("state"));
        let scratch = state.join("out");
        for d in [&work, &scratch] {
            std::fs::create_dir_all(d).expect("mkdir");
        }
        let file = state.join("s.sh");
        std::fs::write(
            &file,
            "echo a > x\necho b > \"$OUT/y\"\necho \"$XDG_CACHE_HOME\"\n",
        )
        .expect("write");
        let sb = Sandbox {
            bwrap,
            hidden: vec![state.clone()],
            ..Sandbox::default()
        };
        let out = OutDir {
            host: scratch.clone(),
            inside: OUT_INSIDE.into(),
        };
        let what = Runnable::Script {
            interpreter: Path::new("/bin/sh"),
            file: &file,
        };
        let ran = run_sandboxed(&what, &work, &sb, &out, 20).await;
        let text = String::from_utf8_lossy(&ran.output);
        assert!(!work.join("x").exists(), "{text}");
        assert_eq!(
            std::fs::read(scratch.join("y")).expect("y in the scratch"),
            b"b\n"
        );
        assert!(text.contains("/tmp/xdg/cache"), "{text}");
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn a_script_is_killed_at_its_timeout() {
        let Some(bwrap) = find_bwrap() else {
            eprintln!("no bwrap: skipped");
            return;
        };
        let root = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).expect("tmp");
        let (work, scratch) = (root.path().join("work"), root.path().join("out"));
        for d in [&work, &scratch] {
            std::fs::create_dir_all(d).expect("mkdir");
        }
        let file = root.path().join("s.sh");
        std::fs::write(&file, "sleep 30\n").expect("write");
        let sb = Sandbox {
            bwrap,
            ..Sandbox::default()
        };
        let out = OutDir {
            host: scratch,
            inside: OUT_INSIDE.into(),
        };
        let what = Runnable::Script {
            interpreter: Path::new("/bin/sh"),
            file: &file,
        };
        let ran = run_sandboxed(&what, &work, &sb, &out, 1).await;
        assert_eq!(ran.killed, Some(AiCommandKill::Timeout));
    }

    #[cfg(unix)]
    async fn run(line: &str, timeout: Duration, cancel: &CancellationToken) -> Ran {
        let (tx, _rx) = mpsc::channel(4);
        run_line(
            argv(line, Path::new("/"), None),
            Path::new("/"),
            scrubbed_env(),
            timeout,
            cancel,
            &tx,
        )
        .await
        .expect("runs")
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn output_keeps_head_and_tail_and_says_the_cut() {
        let ran = run(
            "head -c 100000 /dev/zero | tr '\\0' a",
            Duration::from_secs(20),
            &CancellationToken::new(),
        )
        .await;
        assert_eq!(ran.cut, 70_000);
        let marker = "\n[… 70000 bytes cut …]\n";
        assert_eq!(ran.output.len(), OUTPUT_MAX + marker.len());
        assert!(String::from_utf8_lossy(&ran.output).contains(marker));
        assert_eq!(ran.exit, Some(0));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn exit_code_is_reported() {
        let ran = run("exit 3", Duration::from_secs(20), &CancellationToken::new()).await;
        assert_eq!(ran.exit, Some(3));
        assert_eq!(ran.killed, None);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn stdin_is_closed() {
        let t = Instant::now();
        let ran = run("cat", Duration::from_secs(20), &CancellationToken::new()).await;
        assert_eq!(ran.exit, Some(0));
        assert!(t.elapsed() < Duration::from_secs(5));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn the_timeout_kills_a_command_that_ignores_term() {
        let t = Instant::now();
        let ran = run(
            "trap '' TERM; sleep 30",
            Duration::from_secs(1),
            &CancellationToken::new(),
        )
        .await;
        assert_eq!(ran.killed, Some(AiCommandKill::Timeout));
        assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_cancel_kills_the_whole_group() {
        let cancel = CancellationToken::new();
        let (tx, mut rx) = mpsc::channel(4);
        // The shell's pid (its group) and the background child's.
        let line = "echo $$; sleep 30 & echo $!; sleep 30; wait";
        let running = run_line(
            argv(line, Path::new("/"), None),
            Path::new("/"),
            scrubbed_env(),
            Duration::from_mins(1),
            &cancel,
            &tx,
        );
        let watch = async {
            loop {
                let lines = rx.recv().await.expect("a tail");
                if lines.len() >= 2 {
                    cancel.cancel();
                    return lines;
                }
            }
        };
        let (ran, pids) = tokio::join!(running, watch);
        let ran = ran.expect("runs");
        assert_eq!(ran.killed, Some(AiCommandKill::Cancel));
        // The shell went at the TERM, not at the end of its `sleep 30`.
        assert!(ran.ms < 5_000, "{} ms", ran.ms);
        let pid = |s: &str| {
            rustix::process::Pid::from_raw(s.trim().parse().expect("a pid")).expect("not 0")
        };
        let (group, background) = (pid(&pids[0]), pid(&pids[1]));
        let t = Instant::now();
        // The child the shell left behind went with it: what makes this a
        // GROUP kill and not the shell's alone (`kill_on_drop`'s reach).
        while rustix::process::test_kill_process(background).is_ok()
            || rustix::process::test_kill_process_group(group).is_ok()
        {
            assert!(
                t.elapsed() < Duration::from_secs(5),
                "the group outlived the cancel"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn bwrap_hides_a_denied_folder() {
        let Some(bwrap) = find_bwrap() else {
            eprintln!("no bwrap: skipped");
            return;
        };
        // Not under `/tmp`: the sandbox's own `/tmp` would hide it all and
        // the test would pass measuring nothing.
        let root = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).expect("tmp");
        let (work, denied, outside) = (
            root.path().join("work"),
            root.path().join("denied"),
            root.path().join("outside"),
        );
        for d in [&work, &denied, &outside] {
            std::fs::create_dir(d).expect("mkdir");
        }
        std::fs::write(denied.join("secret.txt"), b"s").expect("write");
        let netrc = outside.join("netrc");
        std::fs::write(&netrc, b"password hunter2").expect("write");
        let in_tmp = tempfile::NamedTempFile::new_in("/tmp").expect("tmp file");
        let sb = Sandbox {
            bwrap,
            hidden: vec![denied.clone()],
            hidden_files: vec![netrc.clone()],
            ..Sandbox::default()
        };
        let line = format!(
            "ls -A '{}'; cat '{}'; ls /tmp; touch '{}'",
            denied.display(),
            netrc.display(),
            outside.join("x").display()
        );
        let (tx, _rx) = mpsc::channel(4);
        let ran = run_line(
            argv(&line, &work, Some(&sb)),
            &work,
            scrubbed_env(),
            Duration::from_secs(20),
            &CancellationToken::new(),
            &tx,
        )
        .await
        .expect("runs");
        let out = String::from_utf8_lossy(&ran.output);
        assert!(!out.contains("secret.txt"), "{out}");
        assert!(!out.contains("hunter2"), "a vetoed file reads empty: {out}");
        let tmp_name = in_tmp.path().file_name().expect("name").to_string_lossy();
        assert!(!out.contains(&*tmp_name), "the real /tmp: {out}");
        assert_ne!(ran.exit, Some(0), "{out}");
        assert!(!outside.join("x").exists());
        // The working folder is writable.
        let ran = run_line(
            argv("touch made", &work, Some(&sb)),
            &work,
            scrubbed_env(),
            Duration::from_secs(20),
            &CancellationToken::new(),
            &tx,
        )
        .await
        .expect("runs");
        assert_eq!(
            ran.exit,
            Some(0),
            "{}",
            String::from_utf8_lossy(&ran.output)
        );
        assert!(work.join("made").exists());
    }

    /// Final review 1, end to end: at the home, no startup file can be
    /// created, and its plain folders stay writable.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn bwrap_at_the_home_creates_no_startup_file() {
        let Some(bwrap) = find_bwrap() else {
            eprintln!("no bwrap: skipped");
            return;
        };
        let root = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).expect("tmp");
        let home = root.path().join("home");
        let docs = home.join("docs");
        std::fs::create_dir_all(&docs).expect("mkdir");
        let sb = Sandbox {
            bwrap,
            layers: plan_layers(&home, Some(&home), &[], std::slice::from_ref(&docs)),
            ..Sandbox::default()
        };
        let (tx, _rx) = mpsc::channel(4);
        let ran = run_line(
            argv("touch .zshenv; touch docs/x", &home, Some(&sb)),
            &home,
            scrubbed_env(),
            Duration::from_secs(20),
            &CancellationToken::new(),
            &tx,
        )
        .await
        .expect("runs");
        assert!(
            !home.join(".zshenv").exists(),
            "{:?}",
            String::from_utf8_lossy(&ran.output)
        );
        assert!(docs.join("x").exists());
    }
}

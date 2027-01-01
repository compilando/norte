//! Shell integration — the PURE half (design
//! `docs/superpowers/specs/2026-08-10-shell-integration-design.md`).
//!
//! Nothing here touches a terminal or spawns anything, so all of it is
//! unit-testable without a tty. This module carries `--pick` (§B): the
//! picker's byte-exact output; `cd_bytes`/`Shell` (§C): what goes in the
//! `--cd-file` and the wrapper text `norte shell-init` prints; and
//! `login_shell`/`terminal_candidates`/`next_norte_level` (§D/§E): WHICH
//! program a suspension or the GUI launches, and the marker its child
//! inherits.
//!
//! The `*_from` functions take the environment as an ARGUMENT and the thin
//! wrappers read `std::env` and call them. That split is not decoration: a
//! test that set a process-wide env var would race every other test in the
//! same binary, and `std::env::set_var` is `unsafe` since Rust 2024 anyway
//! (rule 5 — this crate forbids `unsafe`).

/// The picker's output: every path's bytes, each followed by a NUL.
///
/// A local (`file://`) path comes out in NATIVE form (`/tmp/a`), because
/// that is what the tool on the other side of the pipe will open — a
/// `norte-vfs-local::vpath_to_native` failure (not `file://`, or an
/// authority that makes it someone else's provider) falls back to the wire
/// form, which is the only lossless thing to say about a location that has
/// no native path at all.
///
/// NUL-terminated, not NUL-separated: a single result is unambiguous on its
/// own and `xargs -0` is happy either way. The bytes are the path's,
/// untouched — a name is bytes (rule 1) and a picker that lossily decodes is
/// a picker that opens the wrong file.
#[must_use]
pub fn pick_bytes(paths: &[norte_proto::VPath]) -> Vec<u8> {
    let mut out = Vec::new();
    for p in paths {
        match norte_vfs::native::vpath_to_native(p).map(plain) {
            #[cfg(unix)]
            Ok(native) => {
                use std::os::unix::ffi::OsStrExt;
                out.extend_from_slice(native.as_os_str().as_bytes());
            }
            // Windows has no byte-exact `OsStr` accessor: a picker that
            // round-trips arbitrary bytes on that platform is not part of
            // this item (design §B says so explicitly).
            #[cfg(not(unix))]
            Ok(native) => {
                out.extend_from_slice(native.to_string_lossy().into_owned().as_bytes());
            }
            Err(_) => out.extend_from_slice(p.to_wire().as_bytes()),
        }
        out.push(0);
    }
    out
}

/// The native path as a shell or another tool spells it: without the `\\?\`
/// prefix when dropping it loses nothing ([`child_cwd`]) — `cmd` refuses a
/// verbatim cwd — and with it when the path only exists because of it.
fn plain(native: std::path::PathBuf) -> std::path::PathBuf {
    child_cwd(&native).unwrap_or(native)
}

/// What to write into the `--cd-file`, or `None` when the pane is not local.
///
/// `Some` is the directory's native bytes with a trailing NUL. `None` means
/// write nothing at all — an empty file tells the wrapper to leave the shell
/// where it is, and a norte that died mid-write can therefore never move a
/// shell to half a path. Whether a pane is local IS whether
/// `norte_vfs::native::vpath_to_native` accepts it: `file://` with no
/// authority, exactly the same test `pick_bytes` uses for its native/wire
/// split — so a `sftp://`/`s3://` pane, or a `file://` one with an
/// authority, is `None` here too.
///
/// Unlike [`pick_bytes`] there is no wire-form fallback: a shell can only
/// `cd` into a real directory on disk, and a wire form is not one.
#[must_use]
pub fn cd_bytes(dir: &norte_proto::VPath) -> Option<Vec<u8>> {
    let native = plain(norte_vfs::native::vpath_to_native(dir).ok()?);
    #[cfg(unix)]
    let mut bytes = {
        use std::os::unix::ffi::OsStrExt;
        native.as_os_str().as_bytes().to_vec()
    };
    // Same Windows caveat as `pick_bytes`: no byte-exact `OsStr` accessor, so
    // this is lossy there. A Windows picker/cd is not part of this item.
    #[cfg(not(unix))]
    let mut bytes = native.to_string_lossy().into_owned().into_bytes();
    bytes.push(0);
    Some(bytes)
}

/// A shell we can emit a cd-on-quit wrapper for (`norte shell-init`, §C).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    /// bash.
    Bash,
    /// zsh.
    Zsh,
    /// fish.
    Fish,
}

/// bash/zsh's wrapper, verbatim (design §C, ONE deviation from its literal
/// text — see below). Reads the cd-file with `IFS= read -r -d ''`, never
/// `$(cat …)` — command substitution cannot carry a NUL and strips trailing
/// newlines, corrupting any directory name that ends in one. Invokes
/// `command ntc`, never bare `ntc`: this function is itself bound to the name
/// `ntc`, so a bare call would recurse forever.
///
/// The design's draft named the exit-code variable `status`, which zsh
/// reserves (it aliases `$status` to `$?` itself): `local status=$?` fails
/// there with "read-only variable: status", caught by actually running zsh
/// against this wrapper rather than only reading the shell code. Renamed to
/// `rc` for both shells, so bash and zsh keep sharing one wrapper body.
const BASH_ZSH_WRAPPER: &str = "\
ntc() {
    local f
    f=\"$(mktemp \"${TMPDIR:-/tmp}/ntc-cd.XXXXXX\")\" || return 1
    command ntc --cd-file \"$f\" \"$@\"
    local rc=$?
    local dir
    IFS= read -r -d '' dir < \"$f\"
    rm -f -- \"$f\"
    if [ -n \"$dir\" ]; then
        cd -- \"$dir\" || return $?
    fi
    return $rc
}
";

/// fish's wrapper, verbatim (design §C). `string split0` is fish's NUL-safe
/// read, the equivalent of bash/zsh's `read -d ''` above; same
/// `command ntc` rule against recursion.
const FISH_WRAPPER: &str = "\
function ntc
    set -l f (mktemp (test -n \"$TMPDIR\"; and echo $TMPDIR; or echo /tmp)/ntc-cd.XXXXXX)
    or return 1
    command ntc --cd-file $f $argv
    set -l status_code $status
    set -l dir (string split0 < $f)
    rm -f -- $f
    if test -n \"$dir[1]\"
        cd -- $dir[1]
    end
    return $status_code
end
";

impl Shell {
    /// `"bash"`/`"zsh"`/`"fish"`, else `None`. What `norte shell-init` and
    /// `norte doctor` parse; case-sensitive on purpose — a shell name is not
    /// user prose, it is one of exactly three tokens a rc file will pass
    /// verbatim.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "bash" => Some(Self::Bash),
            "zsh" => Some(Self::Zsh),
            "fish" => Some(Self::Fish),
            _ => None,
        }
    }

    /// The wrapper's source, for `eval` (bash/zsh) or `source` (fish).
    #[must_use]
    pub fn wrapper(self) -> &'static str {
        match self {
            Self::Bash | Self::Zsh => BASH_ZSH_WRAPPER,
            Self::Fish => FISH_WRAPPER,
        }
    }
}

/// The environment variable a norte-launched child inherits, one higher than
/// the one norte itself was started with.
///
/// Same idea as `SHLVL`: a user who opens a shell from norte (`app.terminal`)
/// and runs `ntc` inside it has two of them, and without a marker the second
/// quit looks like the first one failing. norte never READS this back into
/// behaviour — the consumer is the user's own prompt, which is exactly where
/// the information is needed.
pub const LEVEL_VAR: &str = "NORTE_LEVEL";

/// The user's interactive shell: on unix their `/etc/passwd` entry, else
/// `$SHELL`, else `/bin/sh` (`%COMSPEC%`, else `cmd.exe`, on Windows).
///
/// The passwd entry first because `$SHELL` is whatever the PARENT set: a
/// window started by a tool that runs its own shell (an AI agent's zsh, a
/// `nix develop`) otherwise hands that shell to every terminal the reader
/// opens from norte. Users outside `/etc/passwd` (LDAP, NSS) fall back to
/// `$SHELL`, as before.
///
/// Reads the system; the decisions are [`passwd_shell`] and
/// [`login_shell_from`].
#[must_use]
pub fn login_shell() -> std::path::PathBuf {
    // Read ONCE per process: a login shell does not change under a running
    // program. The first caller may be on an async path (the command box);
    // a deliberate exception to rule 2 — one small local read per process,
    // never one per keystroke.
    #[cfg(unix)]
    {
        static PASSWD: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
        if let Some(shell) = PASSWD.get_or_init(|| {
            let uid = current_uid()?;
            // A shell passwd names but the system lacks (a container, an
            // uninstalled one) would fail every terminal: `$SHELL` then.
            passwd_shell(&std::fs::read("/etc/passwd").ok()?, uid).filter(|s| s.is_file())
        }) {
            return shell.clone();
        }
    }
    let var = if cfg!(windows) { "COMSPEC" } else { "SHELL" };
    login_shell_from(std::env::var_os(var).as_deref())
}

/// The effective uid without `unsafe` (rule 5): `/proc/self` belongs to it.
/// `None` where there is no `/proc` (macOS), and `$SHELL` decides there.
#[cfg(unix)]
fn current_uid() -> Option<u32> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self").ok().map(|m| m.uid())
}

/// The login shell of `uid` in a passwd file's bytes, if it is one a
/// terminal can start: absolute, and not a `nologin`/`false` that refuses.
///
/// Bytes, not text: a path in passwd is a path like any other (rule 1).
#[must_use]
pub fn passwd_shell(passwd: &[u8], uid: u32) -> Option<std::path::PathBuf> {
    let want = uid.to_string();
    let line = passwd.split(|b| *b == b'\n').find(|line| {
        let mut fields = line.split(|b| *b == b':');
        fields.nth(2) == Some(want.as_bytes())
    })?;
    let shell = line.split(|b| *b == b':').nth(6)?;
    let shell = shell.strip_suffix(b"\r").unwrap_or(shell);
    if shell.first() != Some(&b'/') {
        return None;
    }
    let name = shell.rsplit(|b| *b == b'/').next().unwrap_or_default();
    if name == b"nologin" || name == b"false" {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Some(std::path::PathBuf::from(std::ffi::OsStr::from_bytes(shell)))
    }
    #[cfg(not(unix))]
    {
        Some(std::path::PathBuf::from(
            String::from_utf8_lossy(shell).into_owned(),
        ))
    }
}

/// Prefixes of the variables an AI coding agent sets in ITS environment to
/// tell its own children apart. A program norte launches is the reader's,
/// not the agent's: a shell that inherited `CLAUDECODE` behaves as if an
/// agent were driving it (prompts, hooks, tools that change mode).
///
/// Hygiene, not a boundary: a hostile parent controls far more of the
/// environment (`PATH`, `LD_PRELOAD`) than any list can scrub.
pub const AGENT_VAR_PREFIXES: [&str; 2] = ["CLAUDECODE", "CLAUDE_CODE_"];

/// Of `names`, the ones a launched program must not inherit: the agent's
/// markers, and only when `CLAUDECODE` says an agent is there — without
/// it, a `CLAUDE_CODE_*` is a setting the reader exported themselves.
#[must_use]
pub fn agent_vars_from(
    names: impl IntoIterator<Item = std::ffi::OsString>,
) -> Vec<std::ffi::OsString> {
    let starts = |n: &std::ffi::OsString, p: &str| n.as_encoded_bytes().starts_with(p.as_bytes());
    let marked: Vec<_> = names
        .into_iter()
        .filter(|n| AGENT_VAR_PREFIXES.iter().any(|p| starts(n, p)))
        .collect();
    if marked.iter().any(|n| starts(n, AGENT_VAR_PREFIXES[0])) {
        marked
    } else {
        Vec::new()
    }
}

/// The agent variables in norte's own environment: what
/// [`scrub_child_env`] removes, for spawners that are not a
/// `std::process::Command` (a pty).
#[must_use]
pub fn agent_vars() -> Vec<std::ffi::OsString> {
    agent_vars_from(std::env::vars_os().map(|(k, _)| k))
}

/// The variables a shell norte starts in its OWN terminal gets: the
/// `NORTE_LEVEL` contract and, on unix, `SHELL` set to the reader's
/// [`login_shell`] — what tmux or `:sh` inside it start.
#[must_use]
pub fn inner_shell_env() -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    let mut env = vec![(LEVEL_VAR.into(), next_norte_level().into())];
    if cfg!(unix) {
        env.push(("SHELL".into(), login_shell().into_os_string()));
    }
    env
}

/// Prepares the environment of a program norte launches for the reader (a
/// terminal, an opener, a handed-off shell): without an agent's markers
/// ([`AGENT_VAR_PREFIXES`]) and, on unix, with `SHELL` set to the reader's
/// [`login_shell`] — a terminal emulator starts `$SHELL`, so this is what
/// makes it start theirs.
pub fn scrub_child_env(cmd: &mut std::process::Command) {
    scrub_child_env_with(cmd, agent_vars(), &login_shell());
}

/// Testable core of [`scrub_child_env`].
pub fn scrub_child_env_with(
    cmd: &mut std::process::Command,
    remove: impl IntoIterator<Item = std::ffi::OsString>,
    shell: &std::path::Path,
) {
    for name in remove {
        cmd.env_remove(name);
    }
    if cfg!(unix) {
        cmd.env("SHELL", shell);
    }
}

/// Testable core of [`login_shell`].
///
/// An ABSENT variable and an EMPTY one are the same answer, deliberately:
/// `SHELL=` is what a stripped `env -i` leaves behind, and
/// `Command::new("")` is not an error here — it is a confusing spawn failure
/// several stack frames later, with no hint that the environment was the
/// problem. The fallback is a path POSIX requires to exist.
///
/// A RELATIVE `$SHELL` gets the same answer, and that one is a security
/// decision rather than a convenience (S4 security review, MAJOR-2). The
/// child is spawned with `Command::current_dir` pointing at the directory the
/// user is BROWSING, and on unix `current_dir` is applied before the program
/// is resolved — so `SHELL=bash` with a `.` (or an empty component) anywhere
/// in `PATH` would execute a file called `bash` out of a directory whose
/// contents nobody vouched for: extract a hostile archive, walk into it,
/// press the key. `$SHELL` is conventionally an absolute path out of
/// `/etc/passwd`; refusing anything else costs nothing real and closes that
/// door for good.
///
/// The value is taken as bytes (`OsStr`), never through a lossy `String`: a
/// shell can live under a non-UTF-8 path like anything else (rule 1).
#[must_use]
pub fn login_shell_from(env_shell: Option<&std::ffi::OsStr>) -> std::path::PathBuf {
    let fallback = if cfg!(windows) { "cmd.exe" } else { "/bin/sh" };
    match env_shell {
        Some(s) if !s.is_empty() && std::path::Path::new(s).is_absolute() => {
            std::path::PathBuf::from(s)
        }
        _ => std::path::PathBuf::from(fallback),
    }
}

/// The argv that opens `file` in the user's editor (#133).
///
/// `$VISUAL` first, then `$EDITOR`, then a fallback POSIX requires to exist.
/// That order is the convention every editor-launching tool follows, and
/// getting it backwards is how a user who set `VISUAL` for their GUI editor
/// ends up in `vi`.
#[must_use]
pub fn editor_argv(file: &std::path::Path) -> Vec<std::ffi::OsString> {
    editor_argv_from(
        std::env::var_os("VISUAL").as_deref(),
        std::env::var_os("EDITOR").as_deref(),
        file,
    )
}

/// Testable core of [`editor_argv`].
///
/// **The path is its OWN argument and is never interpolated into a command
/// line.** Going through `$SHELL -c "$EDITOR <path>"` would mean quoting a
/// filename that norte treats as bytes — a name with a quote, a newline or a
/// `$` in it either breaks the line or executes part of itself (rule 1 plus
/// the obvious). Passing argv directly means the bytes reach the editor
/// exactly as they are on disk.
///
/// The editor SPEC is split on ASCII whitespace, so `EDITOR="code -w"` works.
/// The cost of that convenience is an editor whose own program path contains a
/// space, which would have to be spelled without one; the trade is worth it
/// because flags in `$EDITOR` are common and spaces in `/usr/bin` are not.
///
/// An absent or empty spec is the same answer, for the same reason
/// [`login_shell_from`] treats them alike: `EDITOR=` is what a stripped
/// environment leaves, and spawning `""` is a confusing failure several frames
/// later rather than an error anyone can read.
///
/// # A relative `$EDITOR` is normal, and that is why the guard is elsewhere
///
/// [`login_shell_from`] refuses a relative `$SHELL` outright, and this
/// function deliberately does NOT do the same (#302): `EDITOR=vim` or
/// `EDITOR="code -w"` is what everybody's shell profile says, while a relative
/// `$SHELL` is a misconfiguration. The hazard is the same either way — the
/// child is spawned with the BROWSED directory as `current_dir`, which unix
/// applies before resolving the program — so the guard sits at the launch
/// instead: `argv[0]` is resolved to an absolute path with
/// [`crate::openers::resolve_program`], which ignores the relative and empty
/// `PATH` entries that make the attack possible, and the child is never given
/// the bare name.
#[must_use]
pub fn editor_argv_from(
    visual: Option<&std::ffi::OsStr>,
    editor: Option<&std::ffi::OsStr>,
    file: &std::path::Path,
) -> Vec<std::ffi::OsString> {
    use std::ffi::OsString;
    #[cfg(unix)]
    fn split(spec: &std::ffi::OsStr) -> Vec<OsString> {
        use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
        spec.as_bytes()
            .split(u8::is_ascii_whitespace)
            .filter(|t| !t.is_empty())
            .map(|t| OsString::from_vec(t.to_vec()))
            .collect()
    }
    #[cfg(not(unix))]
    fn split(spec: &std::ffi::OsStr) -> Vec<OsString> {
        spec.to_string_lossy()
            .split_ascii_whitespace()
            .map(OsString::from)
            .collect()
    }

    let chosen = [visual, editor]
        .into_iter()
        .flatten()
        .find(|s| !s.is_empty())
        .map(split)
        .filter(|v| !v.is_empty());
    let mut argv = chosen.unwrap_or_else(|| {
        vec![OsString::from(if cfg!(windows) {
            "notepad.exe"
        } else {
            "vi"
        })]
    });
    argv.push(file.as_os_str().to_os_string());
    argv
}

// The editor with NO file —an empty buffer— used to live here, and it was
// half of `pane.edit-new`, which created the file outside norte: the editor
// created it on save, with no policy, no journal and no undo. Since #290 the
// daemon creates the file (`fs.create`) and the editor opens on top of it, so
// the only thing needed is `editor_argv`. It is removed rather than left
// behind: a function that only serves to skip the journal again is an
// invitation to do so.

/// The argv that runs ONE command line through `shell`, non-interactively.
///
/// The flag is a DECISION and belongs here, not in a frontend (rule 7): POSIX
/// shells take `-c`, `cmd.exe` takes `/C` and PowerShell takes `-Command`. A
/// TUI that hardcodes `-c` gives a Windows user a usage error from `cmd.exe`
/// and a command that never ran (S4 rust review, MAJOR-1).
///
/// The line travels as ONE argument, never split: the shell owns that
/// grammar — pipes, quoting, globs — and any splitting norte did here would
/// be a second, different grammar that disagrees with the one about to parse
/// it.
#[must_use]
pub fn shell_command_argv(shell: &std::path::Path, cmd: &str) -> Vec<std::ffi::OsString> {
    vec![
        shell.as_os_str().to_os_string(),
        std::ffi::OsString::from(command_flag_for(shell)),
        std::ffi::OsString::from(cmd),
    ]
}

/// The "run this one line" flag of a shell, by file name.
///
/// Matching on the file name and not the whole path so `/usr/bin/pwsh` and a
/// bare `pwsh` agree. Anything unrecognised gets the POSIX `-c`, which is the
/// right default on unix and the right guess for a POSIX-ish shell installed
/// on Windows (`bash.exe` from Git for Windows takes `-c`, not `/C`).
///
/// The last component is taken by splitting on BOTH separators rather than
/// through `Path::file_name`, which only knows the host's: a unix build
/// handed `C:\...\cmd.exe` would otherwise see the whole string as one name
/// and answer `-c`. The decision should not depend on which OS is asking.
fn command_flag_for(shell: &std::path::Path) -> &'static str {
    let full = shell.to_string_lossy().to_ascii_lowercase();
    let name = full.rsplit(['/', '\\']).next().unwrap_or(&full);
    match name.trim_end_matches(".exe") {
        "cmd" => "/C",
        "powershell" | "pwsh" => "-Command",
        _ => "-c",
    }
}

/// The directory as a child process can receive it, or `None` when it cannot.
///
/// On unix this is the path unchanged. On Windows it is the point where two
/// requirements of this repository collide (S4 encoding audit, M5):
/// `norte_vfs::native::vpath_to_native` deliberately returns a VERBATIM
/// (`\\?\`) path so that reserved names, trailing dots and spaces, and paths
/// over 260 characters survive at all — and `CreateProcessW`'s
/// `lpCurrentDirectory` does not accept that namespace, nor does `wt -d`.
/// Handing one over either fails the spawn or, worse, opens the terminal
/// somewhere else.
///
/// So the prefix is stripped when stripping is LOSSLESS, and the answer is
/// `None` when it is not — a path that only exists because of the prefix
/// cannot be a child's working directory, and saying so is better than
/// opening a shell in a directory that is not the one on screen. The caller
/// turns `None` into a message.
#[must_use]
pub fn child_cwd(dir: &std::path::Path) -> Option<std::path::PathBuf> {
    #[cfg(not(windows))]
    {
        Some(dir.to_path_buf())
    }
    #[cfg(windows)]
    {
        let text = dir.to_str()?;
        let Some(stripped) = text.strip_prefix(VERBATIM_PREFIX) else {
            return Some(dir.to_path_buf());
        };
        // UNC in verbatim form (`\\?\UNC\server\share`) has no plain spelling
        // that means the same thing to `CreateProcessW`.
        // In UTF-16 units, against a cwd's limit: MAX_PATH less 12 for an 8.3
        // name.
        if stripped.encode_utf16().count() >= 248 || stripped.starts_with("UNC\\") {
            return None;
        }
        // Without the prefix, Win32 path munging eats a trailing dot or space
        // and reinterprets a reserved device name — the very things the
        // prefix was there to protect.
        for (i, component) in stripped.split('\\').enumerate() {
            // The drive (`C:`) is the one component a `:` belongs in.
            if component.is_empty() || (i == 0 && component.len() == 2 && component.ends_with(':'))
            {
                continue;
            }
            if component.ends_with('.') || component.ends_with(' ') {
                return None;
            }
            // `a:b` is stream `b` of `a` once the prefix is gone; `CON:` a device.
            if component.contains([':', '<', '>', '"', '|', '?', '*']) {
                return None;
            }
            // `CON .txt` is CON too: Win32 trims the stem's trailing spaces.
            let stem = component
                .split_once('.')
                .map_or(component, |(s, _)| s)
                .trim_end_matches(' ')
                .to_ascii_uppercase();
            if WIN_RESERVED.contains(&stem.as_str()) {
                return None;
            }
        }
        Some(std::path::PathBuf::from(stripped))
    }
}

/// The verbatim prefix `norte_vfs::native::vpath_to_native` puts on every
/// Windows path.
#[cfg(windows)]
const VERBATIM_PREFIX: &str = r"\\?\";

/// The device names Win32 still reinterprets in a non-verbatim path.
#[cfg(windows)]
const WIN_RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9", "COM¹", "COM²",
    "COM³", "LPT¹", "LPT²", "LPT³", "CONIN$", "CONOUT$",
];

/// The terminal emulators probed, in order, when `$TERMINAL` says nothing.
///
/// Deliberately SHORT and unix-only. It is not a compatibility list to grow
/// forever: `$TERMINAL` and `xdg-terminal-exec` are the answers a desktop is
/// supposed to give, and this is the fallback for a desktop that gives
/// neither.
#[cfg(all(unix, not(target_os = "macos")))]
const UNIX_TERMINALS: &[&str] = &[
    "ghostty",
    "kitty",
    "alacritty",
    "wezterm",
    "konsole",
    // GNOME's default since 47, then its earlier one.
    "ptyxis",
    "kgx",
    "gnome-terminal",
    "foot",
    "xfce4-terminal",
    // Debian's alternative: whatever the system administrator chose, so
    // after every emulator we can give a flag to.
    "x-terminal-emulator",
    "xterm",
];

/// The cwd argument a known terminal emulator needs, if it needs one.
///
/// Every candidate is also spawned with `current_dir(dir)` set, which is what
/// makes `xterm` and `$TERMINAL` land in the right place. These flags exist
/// for the emulators that do NOT honour the launching process's cwd: a
/// `gnome-terminal` or `konsole` served by an already-running instance takes
/// the SERVER's cwd, so the child would open in the user's home and look like
/// norte simply ignored the pane.
///
/// Only members of [`UNIX_TERMINALS`] appear here — a closed set whose flags
/// we can state. `$TERMINAL` is an arbitrary program and gets no flag guessed
/// at it: an unknown flag does not degrade, it stops the terminal opening at
/// all.
#[cfg(all(unix, not(target_os = "macos")))]
fn cwd_args(program: &str, dir: &std::path::Path) -> Vec<std::ffi::OsString> {
    use std::ffi::OsString;
    // Byte-exact concatenation: `OsString::push` never goes through `str`, so
    // a directory whose name is not UTF-8 survives into the argv (rule 1).
    let glued = |flag: &str| {
        let mut s = OsString::from(flag);
        s.push(dir.as_os_str());
        vec![s]
    };
    let separate = |flag: &str| vec![OsString::from(flag), OsString::from(dir.as_os_str())];
    match program {
        "ghostty" | "gnome-terminal" | "ptyxis" | "kgx" | "foot" | "xfce4-terminal" => {
            glued("--working-directory=")
        }
        "kitty" => glued("--directory="),
        "alacritty" => separate("--working-directory"),
        "wezterm" => vec![
            OsString::from("start"),
            OsString::from("--cwd"),
            OsString::from(dir.as_os_str()),
        ],
        "konsole" => separate("--workdir"),
        // `xterm` has no such flag and inherits the cwd, which is the case
        // `current_dir` already covers.
        _ => Vec::new(),
    }
}

/// The flag a known terminal emulator needs before the command it should RUN,
/// and whether that command must be the last thing on the line (fase 9).
///
/// Same closed set and same reasoning as [`cwd_args`]: the flag differs per
/// emulator, and guessing one does not degrade — it stops the terminal
/// opening at all. `$TERMINAL` gets `-e`, which is the near-universal
/// spelling and the one an unknown emulator most likely honours; if it does
/// not, the launch fails and the caller says so instead of opening a terminal
/// that runs nothing.
#[cfg(all(unix, not(target_os = "macos")))]
fn exec_flag(program: &str) -> &'static str {
    match program {
        // `--` rather than `-e`: gnome-terminal deprecated `-e` and parses
        // what follows as ONE string, so a command with arguments arrived
        // mangled.
        // ptyxis's `-x` takes the whole command as ONE string, like
        // gnome-terminal's `-e`.
        "gnome-terminal" | "ptyxis" => "--",
        // xfce4-terminal's `-e` takes one string; `-x` takes the rest of
        // the line.
        "xfce4-terminal" => "-x",
        // Everything else on the list takes `-e` followed by the argv, and
        // ghostty takes `-e` too since 1.0.
        _ => "-e",
    }
}

/// Every argv worth trying to open a terminal emulator that RUNS `orden`
/// (fase 9: the window handing the screen back to `ntc`).
///
/// A list and not one answer, for the same reason as
/// [`terminal_candidates`]: choosing needs a PATH probe, and this function
/// does no I/O.
///
/// `orden` is already resolved and quoted by the caller — the program and its
/// arguments, in order. It goes at the END of the line, after the emulator's
/// exec flag, which is where every emulator on the list expects it.
#[must_use]
pub fn terminal_command_candidates(orden: &[String]) -> Vec<Vec<std::ffi::OsString>> {
    terminal_command_candidates_from(std::env::var_os("TERMINAL").as_deref(), orden)
}

/// Testable core of [`terminal_command_candidates`].
#[must_use]
pub fn terminal_command_candidates_from(
    env_terminal: Option<&std::ffi::OsStr>,
    orden: &[String],
) -> Vec<Vec<std::ffi::OsString>> {
    use std::ffi::OsString;
    #[cfg_attr(
        not(all(unix, not(target_os = "macos"))),
        expect(unused_mut, reason = "only the freedesktop branch pushes first")
    )]
    let mut out: Vec<Vec<OsString>> = Vec::new();
    if orden.is_empty() {
        return out;
    }
    let tail: Vec<OsString> = orden.iter().map(OsString::from).collect();
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(t) = env_terminal.filter(|t| !t.is_empty()) {
            let known = std::path::Path::new(t)
                .file_name()
                .and_then(std::ffi::OsStr::to_str)
                .filter(|n| UNIX_TERMINALS.contains(n));
            let mut argv = vec![OsString::from(t)];
            argv.push(OsString::from(exec_flag(known.unwrap_or(""))));
            argv.extend(tail.clone());
            out.push(argv);
        }
        for t in UNIX_TERMINALS {
            let mut argv = vec![OsString::from(*t)];
            argv.push(OsString::from(exec_flag(t)));
            argv.extend(tail.clone());
            out.push(argv);
        }
    }
    // macOS and Windows are not in scope today: the handoff is phase 9's and
    // this machine is Linux, so inventing the spelling of `open -a Terminal`
    // with a command inside would be writing something nobody can test.
    // Returning the empty list is the honest thing — the caller says so
    // instead of swallowing it.
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    {
        let _ = (env_terminal, tail);
    }
    out
}

/// The bytes to put on the clipboard for `paths`: one per line, no trailing
/// newline.
///
/// Same spelling rule as [`pick_bytes`] — native form where there is one,
/// because that is what the tool on the other side will open, and the wire
/// form where there is not, because that is the only true thing to say about
/// a location that is not on this disk. The separator is a newline and not a
/// NUL: this goes to a human's clipboard, and every paste target in existence
/// splits on newlines.
///
/// BYTES, and never a `String`: a name is bytes (rule 1), and a path decoded
/// with replacement characters pastes as a path that opens something else.
///
/// ```
/// use norte_frontend::shell::clipboard_bytes;
/// use norte_proto::VPath;
///
/// let a = VPath::parse("file:///tmp/a").expect("vpath");
/// let b = VPath::parse("file:///tmp/b").expect("vpath");
/// assert_eq!(clipboard_bytes(&[a, b]), b"/tmp/a\n/tmp/b");
/// ```
#[must_use]
pub fn clipboard_bytes(paths: &[norte_proto::VPath]) -> Vec<u8> {
    let mut out = Vec::new();
    for (i, p) in paths.iter().enumerate() {
        if i > 0 {
            out.push(b'\n');
        }
        match norte_vfs::native::vpath_to_native(p) {
            #[cfg(unix)]
            Ok(native) => {
                use std::os::unix::ffi::OsStrExt;
                out.extend_from_slice(native.as_os_str().as_bytes());
            }
            #[cfg(not(unix))]
            Ok(native) => out.extend_from_slice(native.to_string_lossy().as_bytes()),
            Err(_) => out.extend_from_slice(p.to_wire().as_bytes()),
        }
    }
    out
}

/// `true` if this location has a native path — i.e. it is on THIS filesystem.
///
/// What it gates: an `xdg-open` cannot be handed an `sftp://`, and a terminal
/// has nowhere to sit inside one. Answering "no" is what lets the caller say
/// so instead of opening something else.
///
/// ```
/// use norte_frontend::shell::is_local;
/// use norte_proto::VPath;
///
/// assert!(is_local(&VPath::parse("file:///tmp").expect("vpath")));
/// assert!(!is_local(&VPath::parse("sftp://host/tmp").expect("vpath")));
/// ```
#[must_use]
pub fn is_local(path: &norte_proto::VPath) -> bool {
    norte_vfs::native::vpath_to_native(path).is_ok()
}

/// The DESKTOP's notification programs we know how to invoke, in order
/// (#285).
///
/// Same shape as [`directory_picker_candidates`] and for the same reason: a
/// list, with no `PATH` probing, and whoever runs it tries them in order.
///
/// The text goes as an ARGUMENT and never inside a command line. It matters
/// doubly here: the body carries a file name, and a name with a quote or a
/// `$` either breaks the line or executes part of itself.
///
/// ```
/// use norte_frontend::shell::notify_candidates;
/// let cands = notify_candidates("norte", "done");
/// for argv in &cands {
///     assert!(argv.len() >= 3, "program, title and body travel separately");
/// }
/// ```
#[must_use]
pub fn notify_candidates(title: &str, body: &str) -> Vec<Vec<std::ffi::OsString>> {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        vec![
            vec![
                "notify-send".into(),
                // So the notification can be closed and does not stack:
                // norte sends one per event, not a stream.
                "--app-name=norte".into(),
                title.into(),
                body.into(),
            ],
            vec!["kdialog".into(), "--passivepopup".into(), {
                let mut s = std::ffi::OsString::from(title);
                s.push("\n");
                s.push(body);
                s
            }],
        ]
    }
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    {
        let _ = (title, body);
        Vec::new()
    }
}

/// The DESKTOP's directory pickers we know how to invoke, in order (#284).
///
/// A LIST and not a choice, for the same reason as [`terminal_candidates`]:
/// choosing needs a `PATH` probe and this function does no I/O. Empty means
/// there is none here, and that gets SAID instead of swallowed — "nothing
/// happened" about a picker that never opened is what leaves someone waiting
/// for a window.
///
/// Each candidate prints the chosen directory to `stdout` and exits with a
/// nonzero code if closed without choosing, which is what lets cancelling and
/// choosing be told apart without parsing text.
///
/// The set is CLOSED —zenity, kdialog, yad— because the arguments differ for
/// each one, and guessing an unknown program's is how you end up opening a
/// FILE picker where a directory one was asked for.
///
/// ```
/// use norte_frontend::shell::directory_picker_candidates;
/// let cands = directory_picker_candidates(std::path::Path::new("/tmp"));
/// // On a machine with none, the list is empty and the caller says so.
/// for argv in &cands {
///     assert!(!argv.is_empty(), "a candidate with no program is not launched");
/// }
/// ```
#[must_use]
pub fn directory_picker_candidates(from: &std::path::Path) -> Vec<Vec<std::ffi::OsString>> {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let d = from.as_os_str().to_os_string();
        // The trailing `/` is what makes zenity and yad ENTER the directory,
        // instead of leaving it marked from the parent.
        let start_flag = || {
            let mut s = std::ffi::OsString::from("--filename=");
            s.push(&d);
            s.push("/");
            s
        };
        vec![
            vec![
                "zenity".into(),
                "--file-selection".into(),
                "--directory".into(),
                start_flag(),
            ],
            vec!["kdialog".into(), "--getexistingdirectory".into(), d.clone()],
            vec![
                "yad".into(),
                "--file".into(),
                "--directory".into(),
                start_flag(),
            ],
        ]
    }
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    {
        let _ = from;
        Vec::new()
    }
}

/// The `VPath` of a NATIVE path arriving from outside — the desktop's
/// directory picker (#284) —, or `None` if it cannot be named.
///
/// It goes here and not in the host because whoever receives that path is a
/// frontend, and the conversion has a rule that cannot be reinvented: **the
/// bytes are the bytes**. A file name is not guaranteed UTF-8 (hard rule 1),
/// and a path decoded lossily along the way opens a different file.
///
/// ```
/// use norte_frontend::shell::vpath_from_native_path;
/// assert!(vpath_from_native_path("/tmp").is_some());
/// // A relative path names nothing without a "from", so it is refused.
/// assert!(vpath_from_native_path("tmp").is_none());
/// ```
#[must_use]
pub fn vpath_from_native_path(native: &str) -> Option<norte_proto::VPath> {
    let p = std::path::Path::new(native);
    if !p.is_absolute() {
        return None;
    }
    norte_vfs::native::vpath_from_native(p).ok()
}

/// The user's home directory as a `VPath`, or the local root if the
/// environment does not say: the last-resort destination for a pane left
/// with nowhere to go (`pane.disconnect`,
/// [`crate::nav::return_after_disconnect`]).
///
/// The root and not an error: a destination that does not exist would leave
/// the pane staring at a closed connection, which is the one thing
/// unacceptable there.
///
/// Takes the WHOLE `Path`, without going through `to_str()`: a `$HOME` that
/// is not UTF-8 is a perfectly valid home (hard rule 1), and decoding it
/// lossily used to send the user to `/` without saying why.
///
/// **Called from async context and accepted knowingly**: with no `$HOME`,
/// `home_dir` falls back to `getpwuid_r`, which can end up in NSS
/// (`/etc/passwd`, or LDAP on a machine with a network home directory). It
/// does not go through `spawn_blocking` because the case is a session with
/// no `$HOME` —where nothing about the environment is normal anymore— and
/// wrapping it would force a decision both frontends make in the middle of
/// painting to become async. If it ever hangs, it is here.
///
/// Since 2026-09-21 it is also called by anchoring the tree
/// (`Tree::anchor_near`, in the TUI and in the host) once per pane opening:
/// the same exception, at the same frequency as a gesture.
///
/// ```
/// use norte_frontend::shell::home_vpath;
/// // Always names something: with `$HOME` or without it.
/// assert_eq!(home_vpath().scheme(), "file");
/// ```
#[must_use]
pub fn home_vpath() -> norte_proto::VPath {
    std::env::home_dir()
        .and_then(|h| norte_vfs::native::vpath_from_native(&h).ok())
        .unwrap_or_else(|| {
            norte_proto::VPath::parse("file:///")
                .unwrap_or_else(|_| unreachable!("`file:///` parsea"))
        })
}

/// Every argv worth trying, in order, to put text on the system clipboard —
/// for a frontend that has no terminal to ask (the GUI, task 6.5).
///
/// A LIST, like [`terminal_candidates`], and for the same reason: choosing
/// needs a PATH probe and this function does no I/O. Empty means nothing
/// plausible exists here, which the caller REPORTS rather than swallowing —
/// "copied" over an empty clipboard is the kind of lie that is only found out
/// when the paste goes somewhere else.
///
/// The text always goes on the helper's STDIN, never in the argv. Two
/// reasons, and the second is the one that matters: a path is BYTES (rule 1)
/// and an argv is not a good place for arbitrary ones, and a path that starts
/// with `-` would otherwise be read as a flag by whichever helper is
/// installed.
///
/// Reads the environment; the decision is [`clipboard_candidates_from`].
#[must_use]
pub fn clipboard_candidates() -> Vec<Vec<std::ffi::OsString>> {
    clipboard_candidates_from(
        std::env::var_os("WAYLAND_DISPLAY").as_deref(),
        std::env::var_os("DISPLAY").as_deref(),
    )
}

/// Testable core of [`clipboard_candidates`].
///
/// On unix the session type decides the ORDER and not the membership: a
/// Wayland session usually still has `xclip` working through `XWayland`, and a
/// user who has one and not the other should not be told there is no
/// clipboard. What the environment buys is trying the native one first.
///
/// macOS is `pbcopy` and Windows is `clip.exe`; both ship with the system, so
/// there is nothing to choose between.
///
/// ```
/// use norte_frontend::shell::clipboard_candidates_from;
/// use std::ffi::OsStr;
///
/// let wayland = clipboard_candidates_from(Some(OsStr::new("wayland-0")), None);
/// # #[cfg(all(unix, not(target_os = "macos")))]
/// assert_eq!(wayland.first().and_then(|a| a.first()), Some(&"wl-copy".into()));
/// // Nothing declared: the list is still offered — a helper can be there
/// // without either variable, and probing is the caller's job anyway.
/// assert!(!clipboard_candidates_from(None, None).is_empty());
/// ```
#[must_use]
pub fn clipboard_candidates_from(
    wayland: Option<&std::ffi::OsStr>,
    x11: Option<&std::ffi::OsStr>,
) -> Vec<Vec<std::ffi::OsString>> {
    use std::ffi::OsString;
    let argv = |parts: &[&str]| -> Vec<OsString> { parts.iter().map(OsString::from).collect() };
    if cfg!(target_os = "macos") {
        return vec![argv(&["pbcopy"])];
    }
    if cfg!(target_os = "windows") {
        return vec![argv(&["clip.exe"])];
    }
    let wl = vec![argv(&["wl-copy"])];
    let x = vec![
        argv(&["xclip", "-selection", "clipboard"]),
        argv(&["xsel", "--clipboard", "--input"]),
    ];
    // Wayland first only if the session declares it; otherwise X11 first.
    // Both sets are always offered: XWayland is normal, and telling someone
    // who has `xclip` that there is no clipboard would be false.
    let wayland_first = wayland.is_some_and(|v| !v.is_empty());
    let x11_first = !wayland_first && x11.is_some_and(|v| !v.is_empty());
    let mut out = Vec::new();
    if wayland_first || !x11_first {
        out.extend(wl.clone());
        out.extend(x.clone());
    } else {
        out.extend(x);
        out.extend(wl);
    }
    out
}

/// Every argv worth trying, in order, to open a terminal emulator sitting in
/// `dir` — for a frontend that cannot suspend (the GUI, §E).
///
/// A LIST and not one answer because choosing needs a PATH probe, and this
/// function does no I/O (rule 2: the caller probes with
/// [`crate::openers::program_available`] off the UI thread). Empty means
/// nothing plausible exists on this platform, which the caller reports rather
/// than swallowing.
///
/// Reads the environment; the decision itself is
/// [`terminal_candidates_from`].
#[must_use]
pub fn terminal_candidates(
    configured: Option<&[String]>,
    dir: &std::path::Path,
) -> Vec<Vec<std::ffi::OsString>> {
    terminal_candidates_from(configured, std::env::var_os("TERMINAL").as_deref(), dir)
}

/// The directory a child process launched "in" pane `dir` sits in, or
/// `None` when there is none: a remote or archive pane, or (Windows) a
/// path [`child_cwd`] refuses. The ONE door every launcher goes through,
/// and what `Facts::pane_on_disk` asks, so the menu that dims "terminal
/// here" and the launch that refuses agree.
#[must_use]
pub fn shell_dir(dir: &norte_proto::VPath) -> Option<std::path::PathBuf> {
    norte_vfs::native::vpath_to_native(dir)
        .ok()
        .and_then(|native| child_cwd(&native))
}

/// Whether `dir` is inside an archive whose file is on this disk — nested
/// archives included — so its folder is some `..` away. What
/// `Facts::pane_in_archive` asks: a zip on a remote server has no folder a
/// terminal could open in.
#[must_use]
pub fn archive_on_disk(dir: &norte_proto::VPath) -> bool {
    let mut outer = None;
    let mut cur = dir.clone();
    while let Ok(Some(a)) = cur.archive_split() {
        cur = a.outer.clone();
        outer = Some(a.outer);
    }
    outer.is_some_and(|f| norte_vfs::native::vpath_to_native(&f).is_ok())
}

/// Windows' probe list, outside the `cfg` so every platform tests it.
///
/// The directory is NOT in any argv: it travels only as the process's cwd,
/// which every launcher sets. `wt` re-parses its own command line and
/// splits on `;` even inside a quoted argument, so `-d C:\x\a;calc` opened
/// a tab in `C:\x\a` and ran `calc` (corpus `win_wt_semicolon`); `-d .`
/// gives it nothing to parse.
#[cfg_attr(not(any(windows, test)), expect(dead_code, reason = "Windows only"))]
fn windows_terminals(dir: &std::path::Path) -> Vec<Vec<std::ffi::OsString>> {
    use std::ffi::OsString;
    let _ = dir;
    vec![
        vec![
            OsString::from("wt"),
            OsString::from("-d"),
            OsString::from("."),
        ],
        vec![OsString::from("cmd")],
    ]
}

/// Whether a window opened by this process lands in front of the reader:
/// where "terminal here" may launch an emulator instead of suspending into a
/// shell, and where the handoff has a desktop to go to (ADR 0180).
#[must_use]
pub fn has_desktop() -> bool {
    has_desktop_from(|k| std::env::var_os(k))
}

/// Starts `program` in `cwd` and lets it go: a terminal emulator that must
/// outlive the frontend that opened it.
///
/// Its own process group on unix, so the hangup sent when the reader's
/// terminal closes does not take the emulator with it; a console of its own
/// on Windows, so a `cmd` does not share the TUI's — and NOT a new process
/// group there, which would disable Ctrl+C in everything run from that
/// `cmd`. Stdio is null, and a thread reaps the child so a long session
/// does not collect zombies.
///
/// `cwd` must come from [`shell_dir`]: on Windows a verbatim path is not a
/// usable working directory.
///
/// # Errors
/// The program did not start.
pub fn spawn_detached(
    program: &std::path::Path,
    args: &[std::ffi::OsString],
    cwd: &std::path::Path,
) -> std::io::Result<()> {
    let mut child = detached_command(program, args, cwd).spawn()?;
    // A reaper that cannot be created costs one zombie, not a crash.
    let _ = std::thread::Builder::new()
        .name("norte-reap".into())
        .spawn(move || {
            let _ = child.wait();
        });
    Ok(())
}

/// The command [`spawn_detached`] starts, scrubbed like every launch.
fn detached_command(
    program: &std::path::Path,
    args: &[std::ffi::OsString],
    cwd: &std::path::Path,
) -> std::process::Command {
    use std::process::Stdio;
    let mut cmd = std::process::Command::new(program);
    cmd.args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    scrub_child_env(&mut cmd);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        cmd.creation_flags(CREATE_NEW_CONSOLE);
    }
    cmd
}

/// Testable core of [`has_desktop`]; `var` reads one environment variable.
///
/// Linux/BSD: a display (`WAYLAND_DISPLAY` or `DISPLAY`), which an `ssh -X`
/// session also has — the window goes where the reader is. macOS and
/// Windows always have a screen, but over ssh (`SSH_CONNECTION`/`SSH_TTY`)
/// it is the remote machine's, so there is none for the reader.
#[must_use]
pub fn has_desktop_from(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> bool {
    let set = |k: &str| var(k).is_some_and(|v| !v.is_empty());
    if cfg!(any(target_os = "macos", windows)) {
        !set("SSH_CONNECTION") && !set("SSH_TTY")
    } else {
        set("WAYLAND_DISPLAY") || set("DISPLAY")
    }
}

/// Testable core of [`terminal_candidates`].
///
/// `configured` is `[ui] terminal`, an argv template with `openers.toml`'s
/// field codes (`%d` = `dir`). When it is set and not empty it is the ONLY
/// candidate: the reader chose it, and a choice that fails must say so
/// rather than quietly open something else.
///
/// Otherwise, order on unix: `$TERMINAL` (the user's explicit answer, which
/// beats every probe), then `xdg-terminal-exec` (the desktop's own answer),
/// then the crate-private `UNIX_TERMINALS` probe list — a closed set, because
/// the cwd flag differs per emulator and guessing one is how you launch a
/// terminal in the wrong directory. macOS is `open -a Terminal <dir>`, which
/// is the desktop's answer and the only one. Windows is `wt` then `cmd`.
#[must_use]
pub fn terminal_candidates_from(
    configured: Option<&[String]>,
    env_terminal: Option<&std::ffi::OsStr>,
    dir: &std::path::Path,
) -> Vec<Vec<std::ffi::OsString>> {
    use std::ffi::OsString;
    if let Some(cfg) = configured.filter(|c| !c.is_empty()) {
        return vec![crate::openers::expand_argv(cfg, &[], dir)];
    }
    let mut out: Vec<Vec<OsString>> = Vec::new();
    // `$TERMINAL` first on every platform: an explicit answer is never
    // overruled by a probe. Empty is treated as unset, like `$SHELL`.
    if let Some(t) = env_terminal.filter(|t| !t.is_empty()) {
        #[cfg_attr(
            not(all(unix, not(target_os = "macos"))),
            expect(unused_mut, reason = "only the freedesktop branch adds a cwd flag")
        )]
        let mut argv = vec![OsString::from(t)];
        // `TERMINAL=gnome-terminal` is an ordinary setting, and it needs the
        // same cwd flag the probe list would have given it (S4 rust review,
        // m1): without it the user hits exactly the server-owned-cwd bug
        // `cwd_args` exists to prevent, because their configuration took the
        // one branch that skipped it. Matched on the FILE NAME, so
        // `/usr/bin/konsole` counts; anything not on the closed list still
        // gets nothing guessed at it.
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            if let Some(known) = std::path::Path::new(t)
                .file_name()
                .and_then(std::ffi::OsStr::to_str)
                .filter(|n| UNIX_TERMINALS.contains(n))
            {
                argv.extend(cwd_args(known, dir));
            }
        }
        out.push(argv);
    }
    #[cfg(target_os = "macos")]
    {
        out.push(vec![
            OsString::from("open"),
            OsString::from("-a"),
            OsString::from("Terminal"),
            OsString::from(dir.as_os_str()),
        ]);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        out.push(vec![OsString::from("xdg-terminal-exec")]);
        for program in UNIX_TERMINALS {
            let mut argv = vec![OsString::from(*program)];
            argv.extend(cwd_args(program, dir));
            out.push(argv);
        }
    }
    #[cfg(windows)]
    out.extend(windows_terminals(dir));
    // `dir` is genuinely unused on a platform with no branch above; naming it
    // keeps the signature stable rather than cfg-ing the parameter itself.
    let _ = dir;
    out
}

/// The FIRST candidate of [`terminal_candidates`], with no PATH probe.
///
/// `None` when the platform offers none. This is the documented "what would
/// we run, absent any probe" accessor and nothing in norte calls it: the GUI
/// uses the full list, because reporting "nothing found" honestly means
/// naming everything that was tried (S4 rust review, m2 — kept deliberately,
/// as the named first-choice question, rather than left as an accident).
#[must_use]
pub fn terminal_argv(dir: &std::path::Path) -> Option<Vec<std::ffi::OsString>> {
    terminal_candidates(None, dir).into_iter().next()
}

/// Testable core of [`terminal_argv`].
#[must_use]
pub fn terminal_argv_from(
    env_terminal: Option<&std::ffi::OsStr>,
    dir: &std::path::Path,
) -> Option<Vec<std::ffi::OsString>> {
    terminal_candidates_from(None, env_terminal, dir)
        .into_iter()
        .next()
}

/// The value of [`LEVEL_VAR`] a child should get.
///
/// Reads the environment; the decision itself is [`next_norte_level_from`].
#[must_use]
pub fn next_norte_level() -> String {
    next_norte_level_from(std::env::var_os(LEVEL_VAR).as_deref())
}

/// Testable core of [`next_norte_level`].
///
/// Anything that is not a plain decimal `u32` counts as zero, so the child
/// gets `"1"`. That is the only safe reading: the variable is inherited from
/// whatever launched norte, so it is UNTRUSTED input — a negative number, a
/// 4 GiB string, `1; rm -rf /`, or a non-UTF-8 byte sequence must all produce
/// a plain small decimal rather than propagating. Saturating at
/// [`u32::MAX`] rather than wrapping: a counter that goes back to zero after
/// enough nesting is a counter that lies, and an overflow would panic in
/// debug.
#[must_use]
pub fn next_norte_level_from(current: Option<&std::ffi::OsStr>) -> String {
    let n: u32 = current
        .and_then(std::ffi::OsStr::to_str)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    n.saturating_add(1).to_string()
}

#[cfg(test)]
mod child_env_tests {
    use super::*;
    use std::ffi::OsString;

    const PASSWD: &[u8] = b"root:x:0:0:root:/root:/bin/bash\n\
        # a comment\n\
        oscar:x:1000:1000::/home/oscar:/usr/bin/fish\n\
        svc:x:998:998::/:/usr/sbin/nologin\n\
        rel:x:997:997::/:fish\n\
        nada:x:996:996::/:\n";

    /// The login shell is the user's passwd entry, found by uid.
    #[test]
    fn the_passwd_entry_names_the_shell() {
        assert_eq!(
            passwd_shell(PASSWD, 1000),
            Some(std::path::PathBuf::from("/usr/bin/fish"))
        );
        assert_eq!(
            passwd_shell(PASSWD, 0),
            Some(std::path::PathBuf::from("/bin/bash"))
        );
    }

    /// No entry, an empty or relative shell, or one that refuses logins:
    /// no answer, so the caller falls back to `$SHELL`.
    #[test]
    fn an_unusable_entry_gives_no_shell() {
        assert_eq!(passwd_shell(PASSWD, 4242), None, "no such uid");
        assert_eq!(passwd_shell(PASSWD, 998), None, "nologin");
        assert_eq!(passwd_shell(PASSWD, 997), None, "relative");
        assert_eq!(passwd_shell(PASSWD, 996), None, "empty");
        assert_eq!(passwd_shell(b"garbage\n\xff\xfe:::\n", 0), None);
    }

    /// An AI agent's markers never reach a program norte launches; every
    /// other variable does.
    #[test]
    fn only_the_agents_markers_are_dropped() {
        let names = [
            "CLAUDECODE",
            "CLAUDE_CODE_ENTRYPOINT",
            "PATH",
            "HOME",
            "CLAUDE",
        ]
        .map(OsString::from);
        assert_eq!(
            agent_vars_from(names),
            [
                OsString::from("CLAUDECODE"),
                "CLAUDE_CODE_ENTRYPOINT".into()
            ]
        );
    }

    /// Without `CLAUDECODE` no agent started norte: a `CLAUDE_CODE_*` the
    /// reader exported themselves (`CLAUDE_CODE_USE_BEDROCK`) is theirs.
    #[test]
    fn the_readers_own_settings_stay_when_no_agent_started_norte() {
        let names = ["CLAUDE_CODE_USE_BEDROCK", "PATH"].map(OsString::from);
        assert!(agent_vars_from(names).is_empty());
    }

    /// A passwd written with CRLF still names the shell, without the `\r`.
    #[test]
    fn a_crlf_passwd_names_the_shell() {
        assert_eq!(
            passwd_shell(b"oscar:x:1000:1000::/home/oscar:/usr/bin/fish\r\n", 1000),
            Some(std::path::PathBuf::from("/usr/bin/fish"))
        );
    }

    /// A detached launch (the terminal-here path) is scrubbed too: it
    /// carries the login shell as `SHELL`.
    #[cfg(unix)]
    #[test]
    fn a_detached_launch_is_scrubbed() {
        let cmd = detached_command(
            std::path::Path::new("/bin/true"),
            &[],
            std::path::Path::new("/"),
        );
        let shell = login_shell();
        assert!(
            cmd.get_envs()
                .any(|(k, v)| k == "SHELL" && v == Some(shell.as_os_str())),
            "{:?}",
            cmd.get_envs().collect::<Vec<_>>()
        );
    }

    /// The command loses the markers and gets the login shell as `SHELL`.
    #[cfg(unix)]
    #[test]
    fn a_scrubbed_command_carries_the_login_shell() {
        let mut cmd = std::process::Command::new("/bin/true");
        scrub_child_env_with(
            &mut cmd,
            [OsString::from("CLAUDECODE")],
            std::path::Path::new("/usr/bin/fish"),
        );
        let envs: Vec<_> = cmd.get_envs().collect();
        assert!(envs.contains(&(std::ffi::OsStr::new("CLAUDECODE"), None)));
        assert!(envs.contains(&(
            std::ffi::OsStr::new("SHELL"),
            Some(std::ffi::OsStr::new("/usr/bin/fish"))
        )));
    }
}

#[cfg(test)]
mod tests {
    /// #133: `$VISUAL` governs over `$EDITOR`, and the path ALWAYS goes as
    /// its own argument — never interpolated into a command line, which is
    /// how a name with a quote ends up executing part of itself.
    #[test]
    fn the_editor_comes_from_visual_then_editor_and_the_path_travels_apart() {
        use std::ffi::OsStr;
        let f = std::path::Path::new("/tmp/a b.txt");
        assert_eq!(
            editor_argv_from(Some(OsStr::new("hx")), Some(OsStr::new("nano")), f),
            [OsStr::new("hx"), OsStr::new("/tmp/a b.txt")]
        );
        assert_eq!(
            editor_argv_from(None, Some(OsStr::new("nano")), f),
            [OsStr::new("nano"), OsStr::new("/tmp/a b.txt")]
        );
    }

    /// A spec with flags gets split: `EDITOR="code -w"` is normal.
    #[test]
    fn an_editor_with_flags_gets_split() {
        use std::ffi::OsStr;
        let f = std::path::Path::new("/x");
        assert_eq!(
            editor_argv_from(Some(OsStr::new("code  -w")), None, f),
            [OsStr::new("code"), OsStr::new("-w"), OsStr::new("/x")]
        );
    }

    /// Absent and EMPTY are the same answer, as in `login_shell_from`:
    /// `EDITOR=` is what a stripped environment leaves, and launching `""`
    /// is a confusing failure three frames down instead of an error anyone
    /// can read.
    #[test]
    fn with_no_editor_there_is_a_fallback_that_exists() {
        use std::ffi::OsStr;
        let f = std::path::Path::new("/x");
        let expected: &str = if cfg!(windows) { "notepad.exe" } else { "vi" };
        assert_eq!(
            editor_argv_from(None, None, f),
            [OsStr::new(expected), OsStr::new("/x")]
        );
        assert_eq!(
            editor_argv_from(Some(OsStr::new("")), Some(OsStr::new("   ")), f),
            [OsStr::new(expected), OsStr::new("/x")]
        );
    }

    /// A name that is NOT UTF-8 reaches the editor byte for byte (hard rule 1).
    #[cfg(unix)]
    #[test]
    fn a_non_utf8_name_reaches_the_editor_intact() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt as _;
        let raw = OsStr::from_bytes(b"/tmp/raro\xff.txt");
        let argv = editor_argv_from(Some(OsStr::new("nano")), None, std::path::Path::new(raw));
        assert_eq!(argv[1].as_bytes(), b"/tmp/raro\xff.txt");
    }

    use super::*;
    use norte_proto::VPath;

    /// A local root as `file://` wire and as native bytes: `/tmp` has no
    /// drive, so on Windows it is not local at all.
    #[cfg(unix)]
    const ROOT: (&str, &[u8]) = ("file:///tmp", b"/tmp/");
    #[cfg(windows)]
    const ROOT: (&str, &[u8]) = ("file:///C:/tmp", b"C:\\tmp\\");
    /// An absolute shell that is not the fallback.
    #[cfg(unix)]
    const ABS_SHELL: &str = "/bin/zsh";
    #[cfg(windows)]
    const ABS_SHELL: &str = r"C:\Program Files\PowerShell\7\pwsh.exe";

    fn native(tail: &[u8]) -> Vec<u8> {
        [ROOT.1, tail].concat()
    }

    /// NUL-TERMINATED, not NUL-separated: one result is unambiguous and
    /// `xargs -0` is happy either way. The bytes are the path's, untouched —
    /// a name is bytes (rule 1) and a picker that lossily decodes is a picker
    /// that opens the wrong file.
    #[test]
    fn pick_bytes_terminates_every_path_with_nul() {
        let a = VPath::parse(&format!("{}/a", ROOT.0)).unwrap();
        let b = VPath::parse(&format!("{}/b", ROOT.0)).unwrap();
        assert_eq!(
            pick_bytes(&[a, b]),
            [native(b"a\0"), native(b"b\0")].concat()
        );
    }

    /// A name that exists only thanks to `\\?\` keeps it: without the prefix
    /// `C:\tmp\CON` is the console device, and the tool would open that.
    #[cfg(windows)]
    #[test]
    fn a_path_that_needs_the_prefix_keeps_it() {
        let p = VPath::parse("file:///C:/tmp/CON").unwrap();
        assert_eq!(pick_bytes(&[p]), b"\\\\?\\C:\\tmp\\CON\0".to_vec());
    }

    /// A remote path has no native form, so what comes out is the wire form —
    /// which is what the tool asked norte to pick.
    #[test]
    fn pick_bytes_of_a_remote_path_is_its_wire_form() {
        let p = VPath::parse("sftp://host/x").unwrap();
        assert_eq!(pick_bytes(&[p]), b"sftp://host/x\0".to_vec());
    }

    /// Nothing selected is an empty output, never a stray NUL: a consumer
    /// that reads one empty record would open the current directory.
    #[test]
    fn pick_bytes_of_nothing_is_nothing() {
        assert!(pick_bytes(&[]).is_empty());
    }

    /// A directory is bytes and the file is NUL-delimited, so a name ending
    /// in a newline survives — `$(...)` would eat it, which is why the
    /// wrapper reads a file instead.
    #[test]
    fn cd_bytes_are_the_raw_directory_plus_a_nul() {
        let p = VPath::parse(&format!("{}/we%0Aird", ROOT.0)).unwrap();
        assert_eq!(cd_bytes(&p), Some(native(b"we\nird\0")));
    }

    /// Not `file://` writes NOTHING: there is no local cwd that corresponds
    /// to `sftp://host/x`, and an empty file is the wrapper's signal to leave
    /// the shell where it is.
    #[test]
    fn cd_bytes_of_a_remote_pane_are_nothing() {
        assert_eq!(cd_bytes(&VPath::parse("sftp://host/x").unwrap()), None);
        assert_eq!(cd_bytes(&VPath::parse("s3://b/k").unwrap()), None);
    }

    /// The wrapper must call the BINARY, not itself. A function named `ntc`
    /// that runs `ntc` is infinite recursion, and it is the one way this can
    /// fail catastrophically — so it is pinned for all three shells.
    #[test]
    fn every_wrapper_calls_the_binary_not_the_function() {
        for sh in [Shell::Bash, Shell::Zsh, Shell::Fish] {
            let w = sh.wrapper();
            assert!(w.contains("command ntc"), "{sh:?} recurses: {w}");
        }
    }

    /// No wrapper may read the cd-file with command substitution: it cannot
    /// carry a NUL and it strips trailing newlines.
    #[test]
    fn no_wrapper_uses_command_substitution_on_the_cd_file() {
        for sh in [Shell::Bash, Shell::Zsh, Shell::Fish] {
            let w = sh.wrapper();
            assert!(!w.contains("$(cat"), "{sh:?} uses $(cat …)");
            assert!(!w.contains("(cat "), "{sh:?} uses (cat …)");
        }
    }

    /// `$SHELL` wins; without it, something that certainly exists. Never an
    /// empty argv — `Command::new("")` is a confusing spawn error much later.
    #[test]
    fn login_shell_falls_back_to_a_real_shell() {
        assert_eq!(
            login_shell_from(Some(ABS_SHELL.as_ref())),
            std::path::PathBuf::from(ABS_SHELL)
        );
        assert!(!login_shell_from(None).as_os_str().is_empty());
        assert!(
            !login_shell_from(Some("".as_ref())).as_os_str().is_empty(),
            "`SHELL=` is what `env -i` leaves behind, and it is not a shell"
        );
    }

    /// A RELATIVE `$SHELL` is refused (S4 security review, MAJOR-2): the
    /// child is spawned with the BROWSED directory as cwd, and on unix that
    /// cwd is applied before the program is resolved — so `SHELL=bash` plus a
    /// `.` in `PATH` runs a `bash` out of whatever the user just walked into.
    #[test]
    fn a_relative_login_shell_is_refused_not_resolved_against_the_browsed_dir() {
        let fallback = login_shell_from(None);
        for relative in ["bash", "./bash", "../bin/bash", "bin/sh"] {
            assert_eq!(
                login_shell_from(Some(relative.as_ref())),
                fallback,
                "{relative:?} must not become a program looked up next to the user's files"
            );
        }
        assert_ne!(
            login_shell_from(Some(ABS_SHELL.as_ref())),
            fallback,
            "an absolute one is still honoured"
        );
    }

    /// The one-shot flag is a per-shell DECISION, and it lives here rather
    /// than in a frontend: `cmd.exe -c` is a usage error and a command that
    /// never ran.
    #[test]
    fn the_one_shot_flag_follows_the_shell() {
        let flag = |p: &str| {
            shell_command_argv(std::path::Path::new(p), "echo hi")[1]
                .to_string_lossy()
                .into_owned()
        };
        assert_eq!(flag("/bin/sh"), "-c");
        assert_eq!(flag("/usr/bin/zsh"), "-c");
        assert_eq!(flag(r"C:\Windows\System32\cmd.exe"), "/C");
        assert_eq!(flag("CMD.EXE"), "/C");
        assert_eq!(flag("/usr/bin/pwsh"), "-Command");
        assert_eq!(
            flag("/usr/bin/bash.exe"),
            "-c",
            "a POSIX shell on Windows is still a POSIX shell"
        );
        // And the line is ONE argument, whatever it contains.
        let a = shell_command_argv(std::path::Path::new("/bin/sh"), "ls | wc -l && echo 'a b'");
        assert_eq!(a.len(), 3);
        assert_eq!(a[2], std::ffi::OsString::from("ls | wc -l && echo 'a b'"));
    }

    /// On unix a directory is handed to a child unchanged; the interesting
    /// half of [`child_cwd`] is Windows-only and tested there.
    #[cfg(not(windows))]
    #[test]
    fn a_unix_directory_reaches_the_child_unchanged() {
        let d = std::path::Path::new("/tmp/x");
        assert_eq!(child_cwd(d).as_deref(), Some(d));
    }

    /// Windows: the verbatim prefix is stripped when that is lossless, and
    /// REFUSED when the path only exists because of it (S4 encoding audit,
    /// M5) — `CreateProcessW` and `wt -d` do not speak that namespace, and a
    /// silently munged path opens the terminal somewhere else.
    #[cfg(windows)]
    #[test]
    fn a_windows_verbatim_path_is_stripped_or_refused_never_munged() {
        use std::path::{Path, PathBuf};
        assert_eq!(
            child_cwd(Path::new(r"\\?\C:\proj")),
            Some(PathBuf::from(r"C:\proj"))
        );
        // Trailing dot/space and reserved names: Win32 would rewrite them.
        assert_eq!(child_cwd(Path::new(r"\\?\C:\proj\build.")), None);
        assert_eq!(child_cwd(Path::new(r"\\?\C:\proj\build ")), None);
        assert_eq!(child_cwd(Path::new(r"\\?\C:\CON")), None);
        assert_eq!(child_cwd(Path::new(r"\\?\C:\con.txt")), None);
        // Encoding audit: the stem's trailing spaces, Win10's superscript
        // ports and console names, and a `:` that becomes a stream.
        for hostile in [r"CON .txt", "COM¹", "lpt².log", "CONOUT$", "a:b", "CON:"] {
            let p = format!(r"\\?\C:\{hostile}");
            assert_eq!(child_cwd(Path::new(&p)), None, "{hostile:?}");
        }
        // Over a cwd's limit — counted in UTF-16 units, not bytes — and
        // verbatim UNC.
        let long = format!(r"\\?\C:\{}", "x".repeat(250));
        assert_eq!(child_cwd(Path::new(&long)), None);
        let fits = format!(r"\\?\C:\{}", "ñ".repeat(200));
        assert!(
            child_cwd(Path::new(&fits)).is_some(),
            "200 units, 400 bytes"
        );
        assert_eq!(child_cwd(Path::new(r"\\?\UNC\server\share")), None);
    }

    /// A shell path is BYTES like any other path (rule 1): a `$SHELL` that is
    /// not UTF-8 must come out unchanged, not lossily decoded into a program
    /// that does not exist.
    #[cfg(unix)]
    #[test]
    fn login_shell_keeps_non_utf8_bytes() {
        use std::os::unix::ffi::OsStrExt;
        let raw = std::ffi::OsStr::from_bytes(b"/opt/sh\xFF/bash");
        assert_eq!(
            login_shell_from(Some(raw)).as_os_str().as_bytes(),
            b"/opt/sh\xFF/bash"
        );
    }

    /// The GUI has no host terminal to suspend, so it launches one.
    /// `$TERMINAL` is the user's explicit answer and beats every probe.
    #[test]
    fn terminal_argv_prefers_the_configured_terminal() {
        let dir = std::path::Path::new("/tmp/x");
        let argv = terminal_argv_from(Some("kitty".as_ref()), dir).expect("configured");
        assert_eq!(argv[0], std::ffi::OsString::from("kitty"));
        // An arbitrary `$TERMINAL` gets no flag guessed at it — the cwd
        // travels through `current_dir`. (One we KNOW does get its flag; see
        // `a_configured_terminal_we_know_still_gets_its_cwd_flag`.)
        let argv = terminal_argv_from(Some("myterm".as_ref()), dir).expect("configured");
        assert_eq!(argv, vec![std::ffi::OsString::from("myterm")]);
    }

    /// A `$TERMINAL` that NAMES one of the emulators we know still gets its
    /// cwd flag (S4 rust review, m1): otherwise the one branch a user's own
    /// configuration takes is the branch that skips the fix.
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn a_configured_terminal_we_know_still_gets_its_cwd_flag() {
        let dir = std::path::Path::new("/tmp/x");
        let argv = terminal_argv_from(Some("gnome-terminal".as_ref()), dir).expect("configured");
        assert_eq!(
            argv[1],
            std::ffi::OsString::from("--working-directory=/tmp/x"),
            "a gnome-terminal served by a running instance takes the SERVER's cwd"
        );
        // Full path, same answer.
        let argv = terminal_argv_from(Some("/usr/bin/konsole".as_ref()), dir).expect("configured");
        assert_eq!(argv[1], std::ffi::OsString::from("--workdir"));
        // And something we do not know still gets nothing guessed at it.
        let argv = terminal_argv_from(Some("myterm".as_ref()), dir).expect("configured");
        assert_eq!(argv.len(), 1);
    }

    /// An empty `$TERMINAL` is an unset one (same rule as `$SHELL`), so the
    /// probe list still gets its turn instead of the list starting with `""`.
    #[test]
    fn an_empty_terminal_variable_does_not_become_a_candidate() {
        let dir = std::path::Path::new("/tmp/x");
        for c in terminal_candidates_from(None, Some("".as_ref()), dir) {
            assert!(!c[0].is_empty(), "an empty program name is not a candidate");
        }
    }

    /// Every candidate is a non-empty argv whose `[0]` is the program to
    /// probe on the PATH, and the list is ordered `$TERMINAL` first.
    #[test]
    fn the_candidate_list_is_ordered_and_never_carries_an_empty_argv() {
        let dir = std::path::Path::new("/tmp/x");
        let all = terminal_candidates_from(None, Some("myterm".as_ref()), dir);
        assert_eq!(all[0], vec![std::ffi::OsString::from("myterm")]);
        assert!(all.iter().all(|c| !c.is_empty()));
        assert!(
            all.len() > 1,
            "an unset `$TERMINAL` must still leave something to try"
        );
    }

    /// The emulators that ignore the launching process's cwd are handed the
    /// directory explicitly, BYTE-EXACTLY: a name that is not UTF-8 reaches
    /// the argv unchanged rather than through a lossy `String` (rule 1).
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn a_known_emulator_gets_the_directory_byte_for_byte() {
        use std::os::unix::ffi::{OsStrExt, OsStringExt};
        let dir = std::path::PathBuf::from(std::ffi::OsString::from_vec(b"/tmp/w\xFFird".to_vec()));
        let all = terminal_candidates_from(None, None, &dir);
        let konsole = all
            .iter()
            .find(|c| c[0] == "konsole")
            .expect("konsole is on the probe list");
        assert_eq!(konsole[1], std::ffi::OsString::from("--workdir"));
        assert_eq!(konsole[2].as_bytes(), b"/tmp/w\xFFird");
        let gnome = all
            .iter()
            .find(|c| c[0] == "gnome-terminal")
            .expect("gnome-terminal is on the probe list");
        assert_eq!(gnome[1].as_bytes(), b"--working-directory=/tmp/w\xFFird");
    }

    /// `[ui] terminal` is the reader's explicit choice: the ONLY candidate,
    /// so a configured program that fails says so instead of another one
    /// opening, and its `%d` is the pane's directory.
    #[test]
    fn a_configured_terminal_is_the_only_candidate_and_expands_the_dir() {
        use std::ffi::OsString;
        let dir = std::path::Path::new("/home/u/src");
        let cfg = ["wezterm", "start", "--cwd", "%d"].map(str::to_owned);
        let all = terminal_candidates_from(Some(&cfg), Some("kitty".as_ref()), dir);
        assert_eq!(
            all.len(),
            1,
            "configured wins over $TERMINAL and every probe: {all:?}"
        );
        assert_eq!(
            all[0],
            ["wezterm", "start", "--cwd", "/home/u/src"]
                .map(OsString::from)
                .to_vec()
        );
        // An empty list is no configuration at all.
        assert!(terminal_candidates_from(Some(&[]), Some("kitty".as_ref()), dir).len() > 1);
    }

    /// `%d` carries the directory's exact bytes, whole, as ONE argument,
    /// over the whole hostile corpus.
    #[cfg(unix)]
    #[test]
    fn every_hostile_dir_survives_the_configured_template() {
        use std::os::unix::ffi::OsStrExt;
        let cfg = ["foot", "-D", "%d"].map(str::to_owned);
        for name in norte_testkit::corpus::hostile_names() {
            if name.bytes.contains(&0) {
                continue;
            }
            let mut bytes = b"/tmp/".to_vec();
            bytes.extend_from_slice(&name.bytes);
            let dir = std::path::Path::new(std::ffi::OsStr::from_bytes(&bytes));
            let all = terminal_candidates_from(Some(&cfg), None, dir);
            assert_eq!(all[0].len(), 3, "{:?}", name.bytes);
            assert_eq!(all[0][2].as_bytes(), &bytes[..], "{:?}", name.bytes);
        }
    }

    /// A detached launch runs in `cwd` and does not wait for the child: the
    /// call returns while the program is still running.
    #[cfg(unix)]
    #[test]
    fn a_detached_launch_sits_in_its_dir_and_does_not_wait() {
        let d = tempfile::tempdir().unwrap();
        let start = std::time::Instant::now();
        spawn_detached(
            std::path::Path::new("/bin/sh"),
            &["-c".into(), "pwd > out; exec sleep 20".into()],
            d.path(),
        )
        .expect("spawns");
        // The child lives 20 s; a launcher that waited would be caught by a
        // margin no load eats.
        assert!(
            start.elapsed() < std::time::Duration::from_secs(15),
            "it waited"
        );
        let out = d.path().join("out");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
        while !std::fs::read_to_string(&out).is_ok_and(|s| s.ends_with('\n')) {
            assert!(std::time::Instant::now() < deadline, "never ran");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let pwd = std::fs::read_to_string(&out).unwrap();
        assert_eq!(
            std::fs::canonicalize(pwd.trim_end()).unwrap(),
            std::fs::canonicalize(d.path()).unwrap()
        );
    }

    /// The one door from a pane's location to the directory a child process
    /// sits in: a remote or archive pane has none.
    #[cfg(unix)]
    #[test]
    fn shell_dir_is_the_native_dir_or_nothing() {
        let tmp = std::env::temp_dir();
        let vp = norte_vfs::native::vpath_from_native(&tmp).expect("vpath");
        assert_eq!(shell_dir(&vp), Some(tmp));
        for wire in ["mem:///", "sftp://h/x", "zip+file:///tmp/a.zip/!/inner"] {
            let vp = VPath::parse(wire).expect(wire);
            assert_eq!(shell_dir(&vp), None, "{wire}");
        }
    }

    /// "Go up to its folder" is only true of an archive whose file sits on
    /// this disk, nested or not; a zip on an sftp server has no such folder.
    #[cfg(unix)]
    #[test]
    fn an_archive_is_on_disk_only_when_its_file_is() {
        for (wire, on_disk) in [
            ("zip+file:///tmp/a.zip/!/inner", true),
            ("zip+tar+file:///b.tar/!/i.zip/!/f", true),
            ("zip+sftp://h/a.zip/!/inner", false),
            ("file:///tmp", false),
            ("sftp://h/x", false),
        ] {
            let vp = VPath::parse(wire).expect(wire);
            assert_eq!(archive_on_disk(&vp), on_disk, "{wire}");
        }
    }

    /// No Windows candidate carries the directory: `wt` re-parses its own
    /// command line and splits on `;` even inside a quoted argument, so a
    /// folder named `a;calc` became a second subcommand. The directory
    /// travels only as the process's cwd (`-d .`). Over the whole corpus,
    /// `win_wt_semicolon` included.
    #[test]
    fn no_windows_candidate_carries_the_directory() {
        for name in norte_testkit::corpus::hostile_names() {
            let lossy = String::from_utf8_lossy(&name.bytes);
            let dir = std::path::PathBuf::from(format!("C:\\tmp\\{lossy}"));
            let all = windows_terminals(&dir);
            assert_eq!(all[0][0], "wt");
            for argv in &all {
                for a in argv {
                    assert!(
                        !a.to_string_lossy().contains(&*lossy),
                        "{}: {argv:?} carries the directory",
                        name.id
                    );
                }
            }
        }
    }

    fn env<'a>(
        pairs: &'a [(&'a str, &'a str)],
    ) -> impl Fn(&str) -> Option<std::ffi::OsString> + 'a {
        move |k| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| std::ffi::OsString::from(v))
        }
    }

    /// On Linux a desktop is a display, and an `ssh -X` session counts: the
    /// window opens where the reader is.
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn a_desktop_on_linux_is_a_display_even_over_ssh_x() {
        assert!(!has_desktop_from(env(&[])));
        assert!(!has_desktop_from(env(&[("DISPLAY", "")])));
        assert!(has_desktop_from(env(&[("WAYLAND_DISPLAY", "wayland-0")])));
        assert!(has_desktop_from(env(&[
            ("DISPLAY", "localhost:10.0"),
            ("SSH_CONNECTION", "x")
        ])));
    }

    /// On macOS and Windows the screen is always there, and over ssh it is
    /// the REMOTE machine's: `open -a Terminal` would open where nobody is.
    #[cfg(any(target_os = "macos", windows))]
    #[test]
    fn over_ssh_a_mac_or_windows_screen_is_not_the_readers() {
        assert!(has_desktop_from(env(&[])));
        assert!(!has_desktop_from(env(&[(
            "SSH_CONNECTION",
            "1.2.3.4 5 6.7.8.9 22"
        )])));
        assert!(!has_desktop_from(env(&[("SSH_TTY", "/dev/ttys001")])));
    }

    /// The default terminals of current desktops (GNOME's ptyxis and
    /// Console, sway's foot, Xfce's) and Debian's alternative, with the flags
    /// their manuals give (verified 2026-10-13).
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn the_probe_list_knows_the_current_desktops_terminals() {
        let dir = std::path::Path::new("/w");
        let all = terminal_candidates_from(None, None, dir);
        let find = |p: &str| {
            all.iter()
                .find(|a| a[0] == p)
                .unwrap_or_else(|| panic!("{p} missing: {all:?}"))
        };
        for p in ["ptyxis", "kgx", "foot", "xfce4-terminal"] {
            assert_eq!(find(p)[1], "--working-directory=/w", "{p}");
        }
        // An ALTERNATIVE names any program: no flag guessed at it.
        assert_eq!(find("x-terminal-emulator").len(), 1);
    }

    /// And the flag before a command to RUN, per their manuals: ptyxis wants
    /// `--` (its `-x` takes ONE string), xfce4-terminal `-x` (its `-e` takes
    /// one string too).
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn each_new_emulator_runs_an_argv_with_its_own_flag() {
        assert_eq!(exec_flag("ptyxis"), "--");
        assert_eq!(exec_flag("xfce4-terminal"), "-x");
        assert_eq!(exec_flag("kgx"), "-e");
        assert_eq!(exec_flag("foot"), "-e");
    }

    /// `NORTE_LEVEL` is INHERITED, so it is untrusted input. Nothing a parent
    /// process can put in it may produce anything but a small decimal.
    #[test]
    fn the_level_marker_survives_a_hostile_value() {
        assert_eq!(next_norte_level_from(None), "1");
        assert_eq!(next_norte_level_from(Some("".as_ref())), "1");
        assert_eq!(next_norte_level_from(Some("2".as_ref())), "3");
        assert_eq!(next_norte_level_from(Some("-1".as_ref())), "1");
        assert_eq!(next_norte_level_from(Some("1e9".as_ref())), "1");
        assert_eq!(next_norte_level_from(Some(" 2 ".as_ref())), "1");
        assert_eq!(next_norte_level_from(Some("1; rm -rf /".as_ref())), "1");
        assert_eq!(
            next_norte_level_from(Some("99999999999999999999".as_ref())),
            "1",
            "beyond u32 does not parse, so it is not a level"
        );
        assert_eq!(
            next_norte_level_from(Some(u32::MAX.to_string().as_ref())),
            u32::MAX.to_string(),
            "saturates rather than wrapping to zero or panicking in debug"
        );
    }

    /// Non-UTF-8 in the marker is not a level either — and must not panic.
    #[cfg(unix)]
    #[test]
    fn a_non_utf8_level_marker_restarts_the_count() {
        use std::os::unix::ffi::OsStrExt;
        let raw = std::ffi::OsStr::from_bytes(b"\xFF\xFE");
        assert_eq!(next_norte_level_from(Some(raw)), "1");
    }

    /// `Shell::parse` accepts exactly the three names `shell-init`/`doctor`
    /// document, and nothing else — not a capitalised variant, not a path.
    #[test]
    fn shell_parse_is_exact_and_closed() {
        assert_eq!(Shell::parse("bash"), Some(Shell::Bash));
        assert_eq!(Shell::parse("zsh"), Some(Shell::Zsh));
        assert_eq!(Shell::parse("fish"), Some(Shell::Fish));
        assert_eq!(Shell::parse("Bash"), None);
        assert_eq!(Shell::parse("sh"), None);
        assert_eq!(Shell::parse(""), None);
    }
}

/// How an attempt to write to the system clipboard ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardOutcome {
    /// Written, with the helper that did it (so it can be SAID which one).
    Done(String),
    /// No helper is installed. This is NOT a failure: over an SSH session
    /// it is normal, and a terminal still has OSC 52 ([`osc52`]).
    NoHelper,
    /// There was a helper and it failed to write.
    Failed,
}

/// Writes `bytes` to the clipboard with the first helper that EXISTS.
///
/// Shared by both frontends (#286): the window has no terminal to ask, and
/// the terminal does — but when `wl-copy` or `xclip` is available, using it
/// beats OSC 52, because the helper ANSWERS and the escape sequence does
/// not.
///
/// The text always goes over STDIN and never in the argv: a path is BYTES
/// (hard rule 1), and one starting with `-` would be read as a flag by
/// whichever helper is running.
#[must_use]
pub fn copy_to_clipboard(bytes: &[u8]) -> ClipboardOutcome {
    use std::io::Write as _;
    for argv in clipboard_candidates() {
        let Some(program) = argv.first() else {
            continue;
        };
        let Some(path) = crate::openers::resolve_program(program) else {
            continue;
        };
        let child = std::process::Command::new(&path)
            .args(&argv[1..])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        let Ok(mut child) = child else {
            continue;
        };
        // The text over STDIN and stdin CLOSED afterwards: `wl-copy` and
        // `xclip` remain owners of the selection until the stream ends, and
        // without closing it the clipboard stays half-done forever.
        let written = child
            .stdin
            .take()
            .map(|mut w| w.write_all(bytes).and_then(|()| w.flush()));
        return match written {
            Some(Ok(())) => ClipboardOutcome::Done(program.to_string_lossy().into_owned()),
            _ => ClipboardOutcome::Failed,
        };
    }
    ClipboardOutcome::NoHelper
}

/// The OSC 52 sequence that puts `bytes` on the TERMINAL's clipboard.
///
/// This is the output the graphical window does not have and the terminal
/// does, and the only one that works over SSH with nothing installed on the
/// other end: whoever receives the sequence is the emulator the human is
/// looking at, not the machine norte runs on.
///
/// **A terminal that does not support it ignores it silently**, and there is
/// no way to ask. That is why the caller uses it as a LAST resort and says
/// which path it took: "copied" over an empty clipboard is the kind of lie
/// that is only found out when pasting somewhere else.
///
/// ```
/// use norte_frontend::shell::osc52;
/// assert_eq!(osc52(b"hola"), b"\x1b]52;c;aG9sYQ==\x07".to_vec());
/// ```
#[must_use]
pub fn osc52(bytes: &[u8]) -> Vec<u8> {
    use base64::Engine as _;
    let payload = base64::engine::general_purpose::STANDARD.encode(bytes);
    let mut out = Vec::with_capacity(payload.len() + 8);
    out.extend_from_slice(b"\x1b]52;c;");
    out.extend_from_slice(payload.as_bytes());
    out.push(0x07);
    out
}

//! The window fixes its own environment before GTK loads, by re-executing
//! itself at most once (ADR 0192).
//!
//! Every fix here is a variable that GTK, `WebKit` or the dynamic loader reads
//! at load time, so it must be in the environment before the first GTK call,
//! and setting one on the running process is `unsafe` (rule 5). Hence one
//! restart that carries all of them.

use std::ffi::{OsStr, OsString};
use std::path::Path;

use crate::appimage;

/// Set on the re-executed process, so that it does not try again. Its value
/// is that process's id: `exec` keeps the id, so only the restart itself
/// matches, and a norte started from the window's terminal, which inherits
/// the variable, still decides for itself.
pub const GUARD: &str = "NORTE_GUI_RELAUNCHED";

/// `WebKitGTK`'s switch for its DMA-BUF renderer, which paints nothing on X11
/// (ADR 0192).
pub const DMABUF: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";

/// What the decision reads from the environment.
#[derive(Debug, Default, Clone)]
pub struct Env {
    /// [`GUARD`]: the id of the process that is already the restart.
    pub guard: Option<OsString>,
    /// This process's id, to compare with [`Env::guard`].
    pub pid: u32,
    /// `APPDIR`, set by an `AppImage`'s runtime.
    pub appdir: Option<OsString>,
    /// `LD_PRELOAD` as the user left it.
    pub ld_preload: Option<OsString>,
    /// `GDK_BACKEND`: GTK's backend list, in order.
    pub gdk_backend: Option<OsString>,
    /// `WAYLAND_DISPLAY`.
    pub wayland_display: Option<OsString>,
    /// `DISPLAY`.
    pub display: Option<OsString>,
    /// [`DMABUF`], if the user set it: any value of theirs wins.
    pub dmabuf: Option<OsString>,
}

impl Env {
    /// This process's environment.
    #[must_use]
    pub fn current() -> Self {
        let var = std::env::var_os;
        Self {
            guard: var(GUARD),
            pid: std::process::id(),
            appdir: var("APPDIR"),
            ld_preload: var("LD_PRELOAD"),
            gdk_backend: var("GDK_BACKEND"),
            wayland_display: var("WAYLAND_DISPLAY"),
            display: var("DISPLAY"),
            dmabuf: var(DMABUF),
        }
    }
}

/// The variables to restart with; empty when there is nothing to fix.
#[must_use]
pub fn changes(env: &Env, exists: impl Fn(&Path) -> bool) -> Vec<(&'static str, OsString)> {
    if env.guard.as_deref() == Some(OsStr::new(&env.pid.to_string())) {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Some(p) = appimage::preload(env.appdir.as_deref(), env.ld_preload.as_deref(), exists) {
        out.push(("LD_PRELOAD", p));
    }
    if env.dmabuf.is_none() && on_x11(env) {
        out.push((DMABUF, OsString::from("1")));
    }
    out
}

/// Whether GTK will open the window on X11: the first `GDK_BACKEND` entry
/// it can use, `*` (and an unset list) meaning GTK's own order, Wayland
/// first. Approximate, and on purpose towards X11: a wrong yes costs some
/// CPU, a wrong no a blank window (ADR 0192).
#[must_use]
pub fn on_x11(env: &Env) -> bool {
    let set = |v: &Option<OsString>| v.as_deref().is_some_and(|s| !s.is_empty());
    let (wayland, x11) = (set(&env.wayland_display), set(&env.display));
    let list = env
        .gdk_backend
        .as_deref()
        .filter(|b| !b.is_empty())
        .unwrap_or(OsStr::new("*"))
        .to_string_lossy();
    for backend in list.split(',').map(str::trim) {
        match backend {
            "wayland" | "*" if wayland => return false,
            "x11" | "*" if x11 => return true,
            _ => {}
        }
    }
    false
}

/// Re-executes this process with [`changes`] applied, when there are any.
/// Returns only if there was nothing to do or the exec failed, and then the
/// window starts as it would have without the fixes.
#[cfg(target_os = "linux")]
pub fn relaunch_if_needed() {
    use std::os::unix::process::CommandExt;

    let fixes = changes(&Env::current(), Path::is_file);
    if fixes.is_empty() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let err = std::process::Command::new(exe)
        .args(std::env::args_os().skip(1))
        .envs(fixes)
        .env(GUARD, std::process::id().to_string())
        .exec();
    eprintln!("norte-gui: could not restart with a fixed environment: {err}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[expect(clippy::unnecessary_wraps, reason = "every `Env` field is an Option")]
    fn os(s: &str) -> Option<OsString> {
        Some(OsString::from(s))
    }

    fn none(_: &Path) -> bool {
        false
    }

    /// A Wayland desktop: both displays, as KDE and GNOME export them.
    fn desktop() -> Env {
        Env {
            wayland_display: os("wayland-0"),
            display: os(":1"),
            ..Env::default()
        }
    }

    #[test]
    fn a_native_wayland_window_is_left_alone() {
        assert!(changes(&desktop(), none).is_empty());
    }

    /// The case confirmed by hand on 2026-12-18: KDE, forced onto `XWayland`.
    #[test]
    fn forced_onto_xwayland_the_dmabuf_renderer_is_turned_off() {
        let env = Env {
            gdk_backend: os("x11"),
            ..desktop()
        };
        assert_eq!(changes(&env, none), vec![(DMABUF, OsString::from("1"))]);
    }

    #[test]
    fn an_x11_session_turns_it_off_too() {
        let env = Env {
            display: os(":0"),
            ..Env::default()
        };
        assert!(on_x11(&env));
    }

    #[test]
    fn a_value_the_user_set_wins_even_zero() {
        let env = Env {
            gdk_backend: os("x11"),
            dmabuf: os("0"),
            ..desktop()
        };
        assert!(changes(&env, none).is_empty());
    }

    #[test]
    fn the_backend_list_is_read_in_order() {
        let list = |b: &str| Env {
            gdk_backend: os(b),
            ..desktop()
        };
        assert!(!on_x11(&list("wayland,x11")));
        assert!(on_x11(&list("x11,wayland")));
        assert!(!on_x11(&list("*")));
        // Wayland asked for and unreachable: GTK falls through to X11.
        let env = Env {
            gdk_backend: os("wayland,x11"),
            display: os(":0"),
            ..Env::default()
        };
        assert!(on_x11(&env));
    }

    #[test]
    fn no_display_or_another_backend_is_not_x11() {
        assert!(!on_x11(&Env::default()));
        let env = Env {
            gdk_backend: os("broadway"),
            ..desktop()
        };
        assert!(!on_x11(&env));
    }

    /// The `AppImage`'s GTK hook exports `GDK_BACKEND=x11`: both fixes, and
    /// still one restart.
    #[test]
    fn an_appimage_gets_both_fixes_in_one_restart() {
        let env = Env {
            appdir: os("/tmp/.mount_x"),
            gdk_backend: os("x11"),
            ..desktop()
        };
        let host = |p: &Path| p == Path::new("/usr/lib/libwayland-client.so.0");
        assert_eq!(
            changes(&env, host),
            vec![
                (
                    "LD_PRELOAD",
                    OsString::from("/usr/lib/libwayland-client.so.0")
                ),
                (DMABUF, OsString::from("1")),
            ]
        );
    }

    #[test]
    fn the_restarted_process_does_not_loop() {
        let env = Env {
            guard: os("4242"),
            pid: 4242,
            appdir: os("/tmp/.mount_x"),
            gdk_backend: os("x11"),
            ..desktop()
        };
        assert!(changes(&env, |_| true).is_empty());
    }

    /// A norte started from norte's own terminal inherits the guard. It is
    /// another process, so it decides for itself: skipping would leave an
    /// `AppImage` launched from there grey.
    #[test]
    fn a_child_of_the_window_decides_again() {
        let env = Env {
            guard: os("4242"),
            pid: 4243,
            gdk_backend: os("x11"),
            ..desktop()
        };
        assert_eq!(changes(&env, none), vec![(DMABUF, OsString::from("1"))]);
    }
}

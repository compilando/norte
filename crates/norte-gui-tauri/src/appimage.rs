//! Inside an `AppImage`, the window prefers the host's libwayland (#430).
//!
//! The `AppImage` carries libwayland from its Ubuntu 22.04 build baseline
//! (< 1.23) and its runtime puts `$APPDIR/usr/lib` first, so on a newer host
//! the webview loads that old copy and paints a flat grey window. linuxdeploy
//! offers no exclusion Tauri's build of it honours, and an `apprun-hooks`
//! script cannot be added from the Tauri config, so the binary fixes it: it
//! re-executes itself once with the host's copies in `LD_PRELOAD`
//! ([`crate::relaunch`], ADR 0192).
//!
//! A re-exec and not a late `dlopen`: libgtk pulls libwayland in as a
//! `DT_NEEDED` dependency, so it is resolved before `main` runs.

use std::ffi::{OsStr, OsString};
use std::path::Path;

/// The host libraries to prefer, in preload order.
const LIBS: [&str; 3] = [
    "libwayland-client.so.0",
    "libwayland-cursor.so.0",
    "libwayland-egl.so.1",
];

/// Where a host keeps them: the multiarch directory of THIS architecture
/// first, then Fedora's `lib64`, then Arch's `lib` (on Fedora `/usr/lib` is
/// the 32-bit one, hence last).
#[cfg(target_arch = "aarch64")]
const DIRS: [&str; 3] = ["/usr/lib/aarch64-linux-gnu", "/usr/lib64", "/usr/lib"];
#[cfg(not(target_arch = "aarch64"))]
const DIRS: [&str; 3] = ["/usr/lib/x86_64-linux-gnu", "/usr/lib64", "/usr/lib"];

/// The `LD_PRELOAD` to re-execute with, or `None` when there is nothing to
/// do: not inside an `AppImage` (`appdir`), or a host without libwayland,
/// which keeps the bundled copy. What `current` already preloads is kept,
/// first, and a host copy already in it is not added again.
#[must_use]
pub fn preload(
    appdir: Option<&OsStr>,
    current: Option<&OsStr>,
    exists: impl Fn(&Path) -> bool,
) -> Option<OsString> {
    if appdir.is_none_or(OsStr::is_empty) {
        return None;
    }
    // `ld.so` splits the list on colons and spaces.
    let already: Vec<&[u8]> = current.map_or_else(Vec::new, |c| {
        c.as_encoded_bytes()
            .split(|b| *b == b':' || *b == b' ')
            .collect()
    });
    let found: Vec<_> = LIBS
        .iter()
        .filter_map(|lib| {
            DIRS.iter()
                .map(|dir| Path::new(dir).join(lib))
                .find(|p| exists(p))
        })
        .filter(|p| !already.contains(&p.as_os_str().as_encoded_bytes()))
        .collect();
    if found.is_empty() {
        return None;
    }
    let mut out = OsString::new();
    if let Some(c) = current.filter(|c| !c.is_empty()) {
        out.push(c);
        out.push(":");
    }
    for (i, p) in found.iter().enumerate() {
        if i > 0 {
            out.push(":");
        }
        out.push(p.as_os_str());
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(have: &'static [&'static str]) -> impl Fn(&Path) -> bool {
        move |p| have.iter().any(|h| Path::new(h) == p)
    }

    const FEDORA: &[&str] = &[
        "/usr/lib64/libwayland-client.so.0",
        "/usr/lib64/libwayland-cursor.so.0",
        "/usr/lib64/libwayland-egl.so.1",
        // The 32-bit copy must lose to lib64.
        "/usr/lib/libwayland-client.so.0",
    ];

    #[test]
    fn outside_an_appimage_nothing_changes() {
        assert_eq!(preload(None, None, host(FEDORA)), None);
        assert_eq!(preload(Some(OsStr::new("")), None, host(FEDORA)), None);
    }

    #[test]
    fn a_host_without_libwayland_keeps_the_bundled_copy() {
        let appdir = Some(OsStr::new("/tmp/.mount_x"));
        assert_eq!(preload(appdir, None, host(&[])), None);
    }

    #[test]
    fn the_host_copies_are_preloaded_from_the_right_directory() {
        let appdir = Some(OsStr::new("/tmp/.mount_x"));
        assert_eq!(
            preload(appdir, None, host(FEDORA)),
            Some(OsString::from(
                "/usr/lib64/libwayland-client.so.0:/usr/lib64/libwayland-cursor.so.0:/usr/lib64/libwayland-egl.so.1"
            ))
        );
        let arch: &[&str] = &["/usr/lib/libwayland-client.so.0"];
        assert_eq!(
            preload(appdir, None, host(arch)),
            Some(OsString::from("/usr/lib/libwayland-client.so.0"))
        );
    }

    #[test]
    fn a_preload_the_user_already_set_is_kept_first() {
        let appdir = Some(OsStr::new("/tmp/.mount_x"));
        let arch: &[&str] = &["/usr/lib/libwayland-client.so.0"];
        assert_eq!(
            preload(appdir, Some(OsStr::new("/opt/x.so")), host(arch)),
            Some(OsString::from("/opt/x.so:/usr/lib/libwayland-client.so.0"))
        );
    }

    /// An `AppImage` started from the window's terminal inherits the
    /// window's preload: nothing left to add, so no restart for it.
    #[test]
    fn an_inherited_preload_is_not_added_twice() {
        let appdir = Some(OsStr::new("/tmp/.mount_y"));
        let inherited = OsStr::new("/opt/x.so:/usr/lib/libwayland-client.so.0");
        let arch: &[&str] = &["/usr/lib/libwayland-client.so.0"];
        assert_eq!(preload(appdir, Some(inherited), host(arch)), None);
    }
}

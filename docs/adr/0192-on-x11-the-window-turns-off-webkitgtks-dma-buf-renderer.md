# 0192 - On X11 the window turns off WebKitGTK's DMA-BUF renderer

- Status: accepted
- Date: 2026-12-18
- Decision makers: Oscar González (ran #261's human matrix and confirmed the
  blank window and the workaround on real hardware), with the mechanism
  chosen by the implementer
- Related: #261 (the window's test matrix), #430 (the `AppImage`'s
  libwayland), `docs/gui-matrix-261.md`.

## Context and problem statement

On X11 the window opened as a flat grey rectangle. The page behind it was
alive — the e2e harness read a complete DOM, menus and dialogs included —
but WebKitGTK painted nothing. #261's harness found it on Xvfb and traced it
to WebKitGTK's DMA-BUF renderer (`MESA-EGL: DRI3 error`); setting
`WEBKIT_DISABLE_DMABUF_RENDERER=1` makes it paint, and the harness has set it
ever since.

What the harness could not say was whether a real desktop is affected. On
2026-12-18 it was checked by hand on KDE Plasma (Wayland, a real GPU) with
the window forced onto XWayland:

| command | result |
| --- | --- |
| `GDK_BACKEND=x11 ntc-gui` | grey window |
| `WEBKIT_DISABLE_DMABUF_RENDERER=1 GDK_BACKEND=x11 ntc-gui` | paints |

So it is not an Xvfb artefact, and the condition is wider than "an X server
without DRI3": XWayland on a desktop with working graphics fails the same
way. It also matters beyond people who choose X11: the `AppImage`'s GTK hook
exports `GDK_BACKEND=x11`, so every `AppImage` launch runs on X11.

The variable is read when WebKit initialises, so it must be in the
environment before the first GTK call. The process cannot set it on itself:
`std::env::set_var` is `unsafe` in edition 2024, and rule 5 keeps `unsafe`
out of this crate.

## Considered options

1. **Re-execute once with the variable set, in the same re-exec #430
   added.** On X11, and only if the user has not set the variable
   themselves, the window restarts itself with
   `WEBKIT_DISABLE_DMABUF_RENDERER=1`. The `AppImage`'s libwayland preload
   joins the same exec, so there is still at most one restart.
   - Good: every way of launching is covered (deb, rpm, `AppImage`, a dev
     build, a desktop file someone wrote by hand). No `unsafe`, no new
     dependency. An explicit value from the user, `0` included, wins.
   - Bad: an extra `exec` on X11 launches, a few milliseconds. On X11
     WebKit composites through shared memory instead of DMA-BUF: more CPU
     for scrolling and animations on machines where DMA-BUF did work.
2. **Set it from a launcher script or the desktop file.** The packages
   start the window through a wrapper that exports the variable.
   - Good: no code in the binary.
   - Bad: covers only the launches that go through the wrapper. `ntc-gui`
     from a terminal, a dev build and the `AppImage`'s own `AppRun` all
     bypass it, and a missed path is the grey window again, with nothing
     on screen saying why.
3. **Probe the display and turn DMA-BUF off only where it fails.**
   - Good: keeps DMA-BUF where it works.
   - Bad: the obvious probe (DRI3 present?) gives the wrong answer on the
     machine above, where XWayland has DRI3 and it still fails. A probe
     that renders a frame to see means a new X dependency and a slower
     start. A wrong "it works" is a blank window.
4. **Record X11 as a limitation and document the variable.**
   - Good: nothing to build.
   - Bad: the failure is silent — a grey window with no message — and the
     `AppImage` puts every user of it on X11. Nobody would find the docs.

## Decision outcome

Option 1. The window decides it will run on X11 from the environment GTK
reads: the first `GDK_BACKEND` entry it can use (`x11` with a `DISPLAY`,
`wayland` with a `WAYLAND_DISPLAY`, `*` meaning GTK's own order, wayland
first). Unset `GDK_BACKEND` means that same default order. If X11 is where
it lands and `WEBKIT_DISABLE_DMABUF_RENDERER` is unset, the restart sets it.

The decision errs towards turning DMA-BUF off. A wrong "this is X11" costs
some CPU; a wrong "this is Wayland" costs the window.

The two environment fixes now share one module, `relaunch`, and one guard
variable, `NORTE_GUI_RELAUNCHED`. `appimage` keeps only its pure decision
about the preload. #430's guard had not been released, so renaming it breaks
nobody.

### Consequences

- Good: the window paints on X11 and XWayland, and in every `AppImage`,
  without the user knowing the variable exists.
- Good: one restart at most, whatever the number of fixes; a new one is a
  new entry in `relaunch::changes`, not a second exec.
- Bad: on X11 machines where DMA-BUF worked, rendering takes the
  shared-memory path. Setting `WEBKIT_DISABLE_DMABUF_RENDERER=0` opts back
  in.
- Bad: the restart's environment is inherited by what the window launches
  (a terminal, an opener). An unset variable is harmless to non-WebKit
  programs, but this is the same leak #430 already has, and it is tracked
  with it.
  *Amended 2026-12-19:* the guard's value is the restarted process's id,
  which `exec` keeps, so a norte started from the window's terminal no
  longer takes the inherited guard for its own and skips its fixes; and a
  host libwayland already in the inherited `LD_PRELOAD` is not added twice.
  The preload itself still reaches children. It names the host's own
  libraries, so a 64-bit program loads what it would anyway; a 32-bit one
  gets an `ld.so` "wrong ELF class" warning and runs. Scrubbing it would
  mean every spawn site in four crates; not done.
- Bad: the decision reads GTK's backend choice from the environment instead
  of asking GTK. If GTK changes its default order, this follows the old one
  until someone notices; the failure mode is the safe side above only when
  GTK moves towards X11.

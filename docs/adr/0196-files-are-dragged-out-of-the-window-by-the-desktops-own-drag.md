# 0196 - Files are dragged out of the window by the desktop's own drag

- Status: accepted
- Date: 2026-12-20
- Decision makers: Oscar González ("native drag", over the webview's own
  drag), with the rest chosen by the implementer
- Protocol: unchanged. Bridge: 123 → 124 (the action `drag_out`).
- New dependency: `drag` ~2.1 in `norte-gui-tauri` only.

## Context and problem statement

The window received files dropped from the desktop (#283) but could not give
any away: dragging a PDF from a pane into a browser's upload field, a mail or
a desktop folder did nothing. That is the everyday way to hand a file to
another program, and every file manager on the desktop does it.

## Considered options

1. **The webview's HTML5 drag** (`dataTransfer` with `text/uri-list` or
   `DownloadURL`).
   - Good: no dependency.
   - Bad: WebKitGTK does not export a `file://` list as files to other
     programs reliably; what arrives, if anything, is a link, and it differs
     per engine (WebView2, WKWebView). The webview would also have to know
     paths, which ADR 0066 D11 keeps out of it.
2. **A hand-written GTK drag source** in the window's process.
   - Good: no new crate.
   - Bad: three native implementations (GTK, OLE on Windows, AppKit on
     macOS) to write and keep, `unsafe` on two of them.
3. **The `drag` crate** (chosen): CrabNebula's, from the Tauri ecosystem,
   MIT/Apache, maintained; one call, `start_drag(window, Files(paths), …)`,
   over GTK, OLE and AppKit.
   - Good: the desktop's own drag; small (one module per platform).
   - Bad: pinned to `~2.1` — 2.2 moved to gtk 0.19, and two `gtk-sys` cannot
     link into one binary while Tauri 2.11 is on gtk 0.18. On Windows it adds
     `windows` 0.52 and `windows-core` 0.58 beside Tauri's versions.

## Decision

Option 3, with the host deciding what travels:

- The renderer sends `drag_out { slot_id, key, generation }` once the pointer
  leaves a pressed row by 6 px with the button held. It names the ROW, never
  files.
- The host drags the marks when the pressed row is marked, otherwise that row
  alone (the hand grabbed that row); never the `..` row; and only local
  `file://` entries — all or nothing, a remote or archived one refuses the
  drag and says so (`host-not-local`). It emits `NativeEffect::DragOut`.
- The window's process converts to native paths and starts the drag on the
  event loop's thread. It offers a COPY: a move out of the window would be a
  deletion the journal never records.

The terminal has no equivalent: a terminal has no drag source.

## Consequences

- Good: a file goes from a pane to a browser, a mail or the desktop with the
  hand, as everywhere else.
- Bad: a remote file cannot be dragged out; download it first.
- Bad: names that are not UTF-8 travel as the bytes the OS gives the drag
  (`PathBuf`), which is right, but nothing here tests the receiving side;
  the native drag is tested by hand.

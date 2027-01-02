# English catalog for norte. Full parity with es.ftl (tested).

# The language's own name, as a chooser shows it to someone who may not read
# the current one (ADR 0188). A translation in `<config>/locales/<tag>.ftl`
# should carry its own.
language-name = English

# --- TUI modals ---
modal-trash-title = To trash
modal-trash-note = recoverable from the system trash
modal-delete-permanent-title = PERMANENT delete
modal-delete-permanent-warning = ⚠ NO trash here: this cannot be undone
modal-copy-title = Copy
modal-move-title = Move
modal-drop-title = Copy what you dropped
modal-collision-title = Collision
modal-collision-body = destination already exists:
modal-approval-title = Agent approval
modal-semantic-title = Search by meaning
modal-semantic-scope = across the whole index (built with `norte index build`)
msg-semantic-no-index = nothing indexed yet: run `norte index build` and then `norte index embed`
msg-semantic-unsupported = this daemon cannot search by meaning
msg-semantic-bad-hits = the answer did not look like a result set and was discarded
search-title-semantic = By meaning
modal-approval-ttl = expires in { $s } s
modal-approval-ttl-unknown = deadline unknown (rebuilt after a reconnect): it may already have expired
dialog-subject = asks to:
dialog-asker = agent:
msg-approval-not-delivered = approval { $id } did not reach the daemon: the operation is still denied
msg-approval-expired = approval { $id } expired before your answer: the operation was denied
msg-approval-already-decided = approval { $id } had already been decided by someone
msg-approval-unknown = approval { $id } is not from this daemon (did it restart?)
msg-dialog-dropped = too many open dialogs: the oldest one was dropped
modal-approval-body = agent "{ $session }" requests { $op }:
modal-approval-mode = permissions: { $mode }
# #315: the SCOPE. Without these two lines a recursive change over a root was
# asked as "1 path" and what got approved was the whole tree.
modal-approval-recursive = and EVERYTHING inside it!
modal-approval-recursive-dirs = and EVERYTHING inside it! (folders: { $mode })
# The window joins it with the op: its dialog has ONE subject field.
modal-approval-op-mode = { $op } { $mode }
modal-approval-path = { $badge }path { $n }: { $path }
# H3c: the footer of a modal a help page is covering. While that help is open
# it owns the keys, so the modal's verbs do nothing — a footer that kept
# offering them would lie. The box and the question stay visible (the modal is
# painted last); only the verbs are replaced by what is true.
modal-hint-help-open = close the help to answer this
modal-trust-host-title = Unknown host key
modal-trust-host-host = { $badge }host: { $host }
modal-trust-host-algo = { $badge }algorithm: { $algo }
modal-trust-host-fp = { $badge }fingerprint: { $fingerprint }
modal-trust-host-note = compare it out of band before trusting.
modal-ask-secret-title = Connection password
modal-ask-secret-conn = { $badge }connection: { $conn }
modal-ask-secret-endpoint = { $badge }connecting to: { $endpoint }
modal-ask-secret-field = password: { $dots }
modal-ask-secret-note = this session only: it is not saved anywhere.
modal-lua-trust-title = Run project init.lua?
modal-lua-trust-body = { $path } (sha256 { $hash }) will run WITH YOUR PERMISSIONS. A cloned repo's script can do anything you can. y = trust and run · n/Esc = deny (remembered until the file changes)
modal-confirm-quit-title = Quit norte?
modal-confirm-quit-body = Close the application.
modal-mark-pattern-add = Mark by pattern
modal-mark-pattern-remove = Unmark by pattern
modal-mark-pattern-hint = glob, for example *.rs
modal-mark-pattern-keys = [enter] confirm · [esc] cancel
modal-mkdir = Create directory
modal-mkdir-hint = name of the new directory
# #306: save the workspace as a profile. The footer says WHAT is saved, which
# is the question of whoever opens this dialog.
modal-profile-save-as = Save as profile
modal-profile-save-as-hint = profile name; the arrangement and where each panel is are saved
modal-new-file = Create file
modal-new-file-hint = name of the new file
modal-transfer-name-copy = Copy to
modal-transfer-name-move = Move to
modal-transfer-name-hint = destination name (edit to rename)
# Both labels live in their own COLUMN, never inside the text: a directory can
# be called `docs → /home/BURN`, and with the arrow in-band that line reads as
# two paths.
modal-transfer-from = From
modal-transfer-to = To
# The typed destination: F5/F6 when there is no other panel to copy to (the
# `simple` layout). The address is the wire form, the same one `[[hotlist]]`
# takes, prefilled with this panel's own.
modal-transfer-dest-copy = Copy to address
modal-transfer-dest-move = Move to address
modal-transfer-dest-hint = address, for example file:///home/you/work
# Shown by a free-text prompt that can open already long (the transfer address).
modal-command-line-too-long = the command line is full ({ $max } characters); the rest was not typed
# Batch rename WITHOUT AI (#310): a template and the same reviewable plan.
# Checksums (#311).
modal-checksums-create = sha256 sums
modal-checksums-verify = Checksum verification
modal-checksums-hint = Enter: copy the list · Esc: close
# A verification has no digests to copy: its footer does not offer the key.
modal-checksums-hint-verify = Esc: close
checksum-not-a-file = not a file
checksum-unnameable = unnameable here
modal-checksums-more = … and { $n } more
checksum-ok = ok
checksum-mismatch = MISMATCH
checksum-missing = missing
checksum-unreadable = unreadable
msg-checksum-started = computing sums…
msg-disk-map-started = measuring the directory…
msg-disk-map-partial = the map stopped short: what it measured is a lower bound
msg-checksum-all-ok = { $n } checked, all ok
msg-checksum-bad = { $n } do not match or are missing
msg-checksum-copied = sums copied to the clipboard
msg-checksum-nothing-to-copy = there is no sum to copy
msg-checksum-not-a-sums-file = this does not look like a sums file
msg-checksum-done-hidden = sums computed (close the dialog to see them)
msg-checksum-copied-osc52 = sums copied (through the terminal; it may not honour it)
# What could not be read is NOT swallowed: checking 37 of 40 lines and saying
# "40 ok" is the wrong answer.
msg-checksum-unreadable-lines = { $n } checked; { $refused } lines could not be read
msg-checksum-sums-too-big = the sums file is too big to check in full
msg-checksum-sums-utf16 = the sums file is UTF-16; save it as UTF-8
msg-checksum-partial = the batch did not finish: what was computed is partial and is not compared
msg-checksum-failed = computing the sums failed
modal-rename-batch = Rename in batch — template
modal-rename-batch-hint = `[N]` name · `[E]` extension · `[C]` counter (`[C3]` zero-padded) · Enter: ask for a plan
msg-rename-pattern-empty = the template is empty
msg-rename-pattern-bad-result = that template would leave a name empty or with a `/` in it
msg-rename-batch-nothing = nothing to rename
msg-rename-batch-no-changes = the template leaves every name unchanged
# Organize a directory (phase 8). The summary goes BEFORE the tree: it is what
# you need to decide without counting lines.
modal-organize-plan = Organize — review the tree
modal-organize-approval-title = Agent approval — organize
modal-organize-summary = creates { $dirs } folders and moves { $files } files
modal-organize-approval-summary = agent { $agent } asks to organize: creates { $dirs } folders and moves { $files } files{ $hidden ->
    [0] {""}
   *[other] , plus { $hidden } moves not shown
} · expires in { $s } s
msg-organize-running = asking for a plan to organize…
msg-organize-empty = the plan moves nothing
msg-organize-failed = could not ask for the plan: { $error }
# A plan that cannot be approved is not shown: without a token there is
# nothing to redeem, and opening the tree would promise a button that cannot
# do anything.
msg-organize-invalid-plan = the plan is not applicable and was discarded whole
msg-organize-hidden = the tree is ready: close this dialog and ask again
# An extension does not list directories: we hand it the names, and that list
# has a cap. The AI has no such limit, because the core lists for it.
msg-organize-too-many = this directory has too many entries for an extension to organize
# Handing the screen over between frontends (phase 9). Each refusal says WHICH
# of the two things is missing, because they are fixed differently.
msg-handoff-needs-daemon = handing over needs the daemon: without it there is no session to share (start with --daemon)
msg-handoff-needs-desktop = handing over needs a desktop: there is nowhere here to open a window
msg-handoff-failed = the screen could not be handed over; you are still where you were
# The handoff's window did not live (it exited at once, or could not be
# launched). The terminal stays and takes the screen back: the reason is the
# exit code or the system error, which is what lets anyone find out why.
msg-handoff-window-died = the window did not start ({ $reason }); you are still here, with your screen
msg-handoff-running = handing the screen over…
msg-handoff-no-terminal = there is no terminal emulator to open `ntc` in; you are still here, with your screen
msg-handoff-terminal-failed = the terminal emulator did not start; you are still here, with your screen
host-handoff-not-owner = this window does not hold the screen: another one does, and only its owner can hand it over
modal-ai-rename = AI rename — instruction
modal-ai-rename-hint = Enter: request plan · Esc: cancel
modal-ai-rename-empty-instruction = type an instruction first
modal-ai-rename-plan = Rename plan — review it
modal-ai-rename-dir = in: { $dir }
modal-ai-rename-pair-from = { $n }. { $from }
modal-ai-rename-pair-to = → { $to }
modal-ai-rename-more = … { $shown }/{ $total } (scroll: ↓/↑)
modal-ai-rename-real-steps = { $n } will actually be renamed
modal-ai-rename-hidden-hostile = ⚠ a name you cannot see is painted differently from what it is
modal-ai-rename-apply = Apply
modal-ai-rename-discard = Discard
gui-modal-ai-rename-plan-hint = y or Apply: apply · n/Esc or Discard: discard
modal-ai-rename-plan-hint = y/Enter: apply · n/Esc: discard
# The plan cannot be applied (collisions, or still being checked): the footer
# must not offer a key that does nothing.
modal-rename-batch-plan-hint-blocked = n/Esc: discard
# State of the transactional batch plan (fs.rename_batch_plan), shown under
# the pairs. "pending" = the core has not answered yet.
modal-rename-batch-pending = batch: checking…
modal-rename-batch-applicable = batch: applicable — one task, one undo
modal-rename-batch-not-applicable = batch: NOT applicable — nothing will be renamed
# The check itself did not happen (or failed). Distinct from "checking…": that
# one resolves by itself, this one does not, and a spinner that never advances
# is a lie. The reason went to the bar.
modal-rename-batch-unchecked = batch: NOT checked — nothing will be renamed
# Planner machinery: renames through a temporary name to break a cycle. Only
# the COUNT is shown; the temporary names are never presented as proposals.
modal-rename-batch-temp = via { $n } internal step(s) (a cycle needs a detour)
# One collision per line. The offending name goes LAST so a truncation can
# never swallow the verdict.
modal-rename-batch-collision = ✗ { $n }. { $kind }: { $name }
# Same line for a verdict whose pair_index does not point at any row of the
# request: the index is dropped rather than pointing at a row that is not there.
modal-rename-batch-collision-unindexed = ✗ { $kind }: { $name }
modal-rename-batch-collision-prefix = ✗ { $n }. { $kind }:
modal-rename-batch-collision-prefix-unindexed = ✗ { $kind }:
modal-rename-batch-temp-part = { $n } planner temp step(s)
modal-rename-batch-collision-internal = another pair took it
modal-rename-batch-collision-external = already exists
modal-rename-batch-collision-absent-source = source not there
modal-rename-batch-collision-ambiguous-source = ambiguous source
modal-rename-batch-collision-unknown = unknown verdict
modal-rename-batch-collision-more = … { $shown }/{ $total } collisions
modal-semantic = Semantic search
modal-semantic-hint = Enter searches · Esc cancels
modal-semantic-empty-query = Type a query first
modal-semantic-hits = Semantic hits
modal-semantic-hit = { $n }. { $path } · { $score }
modal-semantic-more = … { $shown }/{ $total } (scroll: ↓/↑)
modal-semantic-hits-hint = y/Enter: open location · n/Esc: close
modal-volumes-more = … { $shown }/{ $total } (scroll: ↓/↑)
msg-transfer-name-fffd = the name still contains the replacement character — retype it cleanly
msg-transfer-name-same = same name and place: nothing to do
msg-transfer-name-failed = could not enqueue — the name is kept

# --- Status bar messages ---
msg-done = done
msg-pack-warnings = packed, but { $risky } name(s) mean something else on another system
msg-pack-warnings-partial = packed, but at least { $risky } name(s) mean something else on another system
msg-cancelled = cancelled
msg-cancelling = cancelling…
msg-pausing = pausing… (it stops at the end of the current chunk or file)
msg-resuming = resuming…
msg-pause-unsupported = this daemon cannot pause tasks: update it to be able to
msg-pause-not-this = this task cannot be paused: only copy, move and delete can
msg-retrying = repeating the transfer…
msg-no-retry = there is no failed transfer to repeat
msg-queue-on = transfers you start now go to the queue: one at a time
msg-queue-off = transfers you start now run in parallel
msg-queued-moved = moved in the queue
msg-queued-not-moved = it does not move there: it is already running, or already first
msg-no-tasks = no running tasks
msg-task-finished = that task already finished
msg-error = error: { $error }
msg-refresh-error = refresh: { $error }
# Errors by CATEGORY (spec §17.7): localized, never the OS's own string.
err-not-found = not found
err-permission-denied = permission denied
err-conflict-exists = destination already exists
err-conflict-case = name collides by case with an existing entry
err-conflict-normalization = name collides after Unicode normalization
err-conflict-type = destination is a different type
# Says what happened and, from that, what to do: recreate the folder and retry.
# This used to surface as "not found", which mid-copy reads as something
# missing in the source.
err-conflict-destination-gone = the destination folder is gone: it was deleted or moved while copying
err-conflict = conflict at the destination
err-provider-unavailable = the location is unavailable (retryable)
err-no-space = no space left on destination
err-io = I/O error
err-busy = another program has the file open; close it and retry
err-cancelled = cancelled
err-policy-denied = denied by policy
err-provider-rejected = the AI provider refused the request
err-encoding-loss = the operation would lose data in transcoding
err-unsupported = not supported here
err-invalid-path = invalid path
err-internal = internal error
err-loop = symlink loop
err-corrupt = not a valid archive/container
err-limit-exceeded = container exceeds local safety limits (not opened)
err-host-key-unknown = unknown host key (first contact)
err-secret-needed = the connection secret is missing (set NORTE_SECRET_<CONNECTION>)
err-host-key-mismatch = host key MISMATCH — possible MITM
err-cursor-expired = the listing expired; refresh
err-plan-stale = the folder changed; review the rename plan again
err-plan-not-executable = the rename plan has name collisions
err-journal-unavailable = this session's journal cannot be opened, so nothing was changed: nothing would be recorded and nothing could be undone. The reason reported alongside names what to repair — the state directory, or journal.db inside it
err-unknown = unknown error
err-config-io = cannot read { $path }: { $error }
err-config-parse = invalid TOML in { $path }: { $detail }
err-keymap-preset-unknown = unknown preset { $name }; available: { $available }
err-keymap-invalid = invalid keymap: { $detail }
# --- Lua scripting (M4, ADR 0026) — detalles SIEMPRE por detail_for_bar ---
err-lua-load = init.lua ({ $layer }): { $detail }
err-lua-profile-ignored = the profile's init.lua was ignored: a profile declares, it does not run code
err-lua-unknown = unknown Lua command: { $name }
err-lua-command = Lua command failed: { $detail }
err-lua-cancelled = Lua command cancelled
err-lua-timeout = Lua command timed out
err-lua-statusbar = Lua statusbar disabled: { $detail }
err-lua-no-state-dir = project init.lua not loaded: no state directory (XDG_STATE_HOME/HOME)
# Already at the top: there is no parent directory (root `/` or a Windows
# drive root).
msg-nav-at-top = already at the top
# The back/forward trail ran out: the key SAYS so, because a key that stays
# silent is indistinguishable from a broken one.
msg-nav-no-back = no further back
msg-nav-no-jump-point = this panel has no jump point
msg-nav-jump-point-set = jump point set here
msg-history-cleared = history cleared
msg-popular-cleared = popular directories cleared
msg-nav-no-forward = nothing to go forward to
# A virtual search pane is not a location: a list of hits cannot be sent to
# the other pane nor brought from it.
msg-pane-not-a-location = search results are not a location: nothing to send
# `pane.send-left`/`-right` with no listing beside the focused one on either
# side (a single pane, or panes stacked one above the other).
msg-pane-nothing-beside = no panel beside this one: nothing to send
# A pasted newline must never submit a field (#143): only the first line is
# inserted, and this says how many more were dropped.
msg-paste-truncated = pasted the first line; { $lines } more discarded
msg-view-error = view: { $error }
msg-viewer-no-sibling = no more files of this kind in this listing
msg-config-reloaded = config reloaded
msg-lang-pinned = config reloaded; the language stays { $lang } this run (--lang or NORTE_LANG)
msg-profile-switched = profile: { $profile }
msg-profile-switched-partial = profile: { $profile } — needs a restart to apply: { $keys }
msg-profile-config-ignored = profile: { $profile } — { $n } line(s) of the profile are not understood and were ignored; see the log
msg-profile-start-orphans = [profile.start] names { $n } slot(s) this layout does not place: { $ids }
msg-profile-not-applied = the profile { $profile } could not be applied
# #306: saving the workspace as a profile.
msg-profile-saved = profile saved: { $name }
msg-profile-save-failed = the profile could not be saved: { $error }
msg-profile-name-invalid = that name will not do for a profile: it becomes a directory
msg-no-config-dir = there is no configuration directory to save it in
msg-daemon-lost = daemon connection lost; reconnecting…
msg-daemon-restored = reconnected to daemon
msg-daemon-handover = the daemon is handing over; it will be back
msg-daemon-stopping = the daemon is stopping
msg-daemon-incompatible = the daemon now running is from another norte version; close every norte window and terminal and start again
msg-config-not-applied = config NOT applied: { $error }
msg-no-trash-here = no trash here: F8 again for permanent
msg-list-incomplete = incomplete listing: cut off while filling
msg-lua-busy = a Lua command is already running (queued)
msg-lua-queue-full = Lua command discarded: queue full
msg-lua-denied-changed = project init.lua previously denied; it has changed (not loaded)
msg-lua-symlink = project init.lua is a symlink; not loaded
msg-lua-keymap-project = project keymap.toml: { $n } lua:/user: binding(s) ignored (not trusted)
# `--cd-file` (S3, shell.rs `cd_bytes`): the active pane was not `file://`, so
# nothing was written to the cd-file and the wrapper leaves the shell where it
# is. `$path` is already run through `path_display`'s hostile-name masking,
# with a leading `!` in place of the badge colour a plain stderr line cannot
# carry.
msg-cd-not-local = the active pane was { $path }; the shell stays put
pane-loading = loading… ({ $n })
quicksearch-partial = (partial)

# --- Task panel ---
task-cancelled = cancelled

# --- Viewer ---
viewer-forced = (forced)
viewer-lossy = lossy (�)
viewer-truncated = [head]
viewer-find = Find
viewer-goto = Go to line
viewer-invalid-line = Line outside the loaded range
viewer-not-found = No matches
viewer-wrap = Wrap · line
viewer-binary = binary
viewer-plugin-preview = via { $plugin }
# The header declares a size this window will not decode. A 64 KB PNG can
# claim 60000x60000 and cost the decoder gigabytes; reading the header and
# refusing is the only cheap defence.
viewer-image-too-large = image too large to preview
# The header does not say anything we understand. Treating that as "go
# ahead" is the door the budget exists to close.
viewer-image-unreadable = image header not understood
viewer-image-loading = loading image…
viewer-plugin-preview-lossy = [lossy decode]
# Fix round 2 (Task 5, phase 5 WOW): the original long text did not fit
# next to the scroll position (`pos`) in 80 columns — not even alone, in
# ES. Shortened to what fits in both languages with `pos` alongside.
viewer-image-needs-previewer = no image previewer approved yet — press F12
# Task 5b (fase 5 WOW, review finding from T6): counterpart of the key above
# for `Modo::Kitty`, which needs a `thumbnail` plugin approved (not a
# `previewer`) — the help topic tells the two extensions apart, and pointing
# the reader at the wrong one is worse than not warning at all. Same 80
# column budget with `pos` next to it.
viewer-image-needs-thumbnail = no image thumbnail plugin approved yet — press F12
# The OTHER reason there are no pixels under Kitty, and F12 does not fix it:
# the thumbnail extension is approved, enabled and answered — in JPEG or
# WebP, and kitty's protocol only places PNG (`f=100`). With the notice
# above the reader went to F12, found everything in order and was left
# without a clue. The mimetype is NOT interpolated: it is THIRD-PARTY text
# and the status bar is no place to mask it. Same 80 column budget.
viewer-image-thumbnail-format = the thumbnail extension did not answer in PNG
eol-mixed = mixed EOL
eol-none = no EOL

# --- CLI ---
cli-runtime-error = norte: could not start the runtime: { $error }
cli-enqueue-copy = could not enqueue the copy
cli-enqueue-move = could not enqueue the move
cli-enqueue-delete = could not enqueue the delete
cli-enqueue-mkdir = could not enqueue the mkdir
cli-enqueue-undo = could not enqueue the undo
cli-run-needs-selection = this action needs a `sel` first: there is no pane to take marks from
cli-run-needs-pane = cd and catalogue commands act on a pane; run them in the box
cli-run-undo-needs-yes = undo changes your files: add --yes to run it from a script
cli-run-would = { $action }: { $n } matched
# S3 (shell-integration): `Shell::parse`'s vocabulary is exactly these three
# tokens — named here instead of echoed back the way `cli-help-unknown-topic`
# does, because this one is a closed set, not a corpus the user could plausibly
# have misspelled a new page against.
cli-shell-init-unknown = unknown shell "{ $shell }" — supported: bash, zsh, fish
# `norte update check` (ADR 0183).
cli-update-available = norte { $version } is available (you have { $current }): { $url }
cli-update-current = norte { $current } is the latest release.
cli-update-failed = could not check for a newer release: { $reason }
# `norte theme import` (spec 2026-09-11, F5).
cli-theme-imported = imported theme { $name } → { $path } (over { $base })
cli-theme-ignored = warning: { $count } entries are not colours and were skipped: { $ids }
cli-theme-used = [ui] theme = "{ $name }" written to { $path }
cli-theme-err-no-config-dir = cannot find the user configuration directory
cli-theme-err-name-invalid = not a valid theme name: use letters, digits, -, _ and ., not starting with a dot (--name)
cli-theme-err-name-preset = "{ $name }" is a bundled preset, which always wins over a file of that name: choose another --name
cli-theme-err-exists = { $path } already exists: pass --force to replace it
cli-theme-err-depth = the include chain has more than { $max } includes
cli-theme-err-cycle = the include chain loops back to { $path }
cli-theme-err-read = cannot read theme file { $path }
cli-theme-err-too-big = { $path } is larger than { $max } MiB: not a theme
cli-theme-err-parse = { $path } is not a VSCode theme
cli-theme-err-binary = { $path } is not text in an encoding norte can tell: if it is UTF-16 without a byte-order mark, save it as UTF-8
cli-theme-err-use = the theme was imported, but [ui] theme could not be written
cli-theme-header-imported = Imported from a VS Code theme by `norte theme import`.
cli-theme-header-source = Source: { $file }
cli-theme-header-base = Base: { $base } — whatever the theme does not define comes from that preset.
cli-theme-header-ignored = Skipped, not colours: { $count }
cli-list-failed = list failed
cli-entry-unreadable = unreadable entry
cli-serialize-failed = could not serialize
cli-compare-failed = compare failed
cli-compare-incomplete = compare did not finish cleanly: { $state }
cli-sync-failed = sync failed
cli-sync-incomplete = sync plan did not finish cleanly: { $state }
cli-sync-empty = nothing to synchronize
cli-sync-plan = Sync plan:
cli-sync-unjournalled = without a journal this sync cannot be applied — norte refuses to write a tree it could not undo. Another process holds it (a running `ntc` or daemon owns journal.db exclusively): use --daemon to go through it
cli-sync-journal-unreadable = without a journal this sync cannot be applied — norte refuses to write a tree it could not undo. This session's journal could NOT BE OPENED (it is not merely held by another process), so `--daemon` is no remedy: the daemon refuses to start on that same file. The reason above names what to repair
cli-ai-rename-refused = these renames were NOT made: this session's journal could not be opened, so nothing would be recorded and nothing could be undone
cli-sync-noninteractive = there is no terminal to ask, and nothing was applied — use --yes to apply without a question
cli-sync-blocked = the plan cannot run, so nothing was applied
# The last twelve messages the CLI still printed in Spanish from inside the
# code (#319). They are startup warnings and empty-result notes: nobody had
# translated them because each one arrived alone, in a change about something
# else. `$error` is the library's own message and stays outside the
# translation, like everywhere else.
cli-warn-no-index = warning: index unavailable ({ $error }); index.* will answer Unsupported
cli-warn-ai-invalid = warning: [ai] is not valid ({ $error }); ai.* will answer Unsupported
cli-warn-ai-load-failed = warning: loading [ai] failed ({ $error }); ai.* will answer Unsupported
cli-no-results = (no results)
cli-spool-swept = swept { $count } orphaned sync plans
cli-spool-sweep-failed = warning: could not sweep { $path }: { $error }
cli-spool-partial = warning: swept { $removed } orphaned sync plans and { $failed } could not be removed in { $path }
cli-warn-ai-unavailable = warning: AI provider unavailable ({ $error }); ai.* will answer Unsupported
cli-warn-archive-invalid = warning: norte.toml could not be read ({ $error }); the [archive] limits stay at their defaults
# Printed under a plugin that is installed and NOT approved: installing does
# not activate, and saying only "installed" would leave the reader waiting for
# something that is not going to happen.
cli-plugin-unapproved = still NOT approved: approve it and switch it on in the extension manager
cli-plugin-installed = installed: { $id } ({ $name })
cli-plugin-replaced = replaced: { $id } ({ $name })
# Replacing withdraws the approval: the .wasm is another one, and the manifest
# digest alone would not have noticed.
cli-plugin-replaced-consent = approval WITHDRAWN: the .wasm is another binary, and the manifest digest would not have noticed
cli-plugin-uninstalled = uninstalled: { $id }
# Uninstalling withdraws the approval too, on purpose: a plugin installed later
# under the same id must not inherit consent given to another binary.
cli-plugin-uninstalled-consent = its approval went with it: a plugin with the same id installs unapproved
cli-plugin-uninstall-invalid-id = not a plugin id: expected reverse-DNS, e.g. `org.foo.bar`
cli-plugin-uninstall-not-installed = { $id } is not installed
cli-plugin-uninstall-io = uninstalling: { $error }
cli-plugin-uninstall-daemon-stale = a daemon is running and will keep listing it until it restarts; `norte --daemon plugin uninstall` removes it through the daemon
cli-plugin-list-empty = no plugins installed
cli-plugin-list-broken = { $count } broken plugin(s) not listed — `norte doctor` says why
cli-plugin-state-approved = approved
cli-plugin-state-unapproved = NOT approved
cli-plugin-state-enabled = on
cli-plugin-state-disabled = off
# A blocker is two fields on two lines, not one joined by `: ` — the same
# reason as the failure rows below (corpus `cause_join_spoof`).
cli-sync-blocker = { $rel }
cli-sync-blocker-why = { $why }
cli-sync-blockers-more = … and { $n } more
cli-sync-integrity = the plan above is not all of the plan that would be applied, so it will not be: { $detail }
cli-sync-nothing-to-apply = every step is a skip: there is nothing to apply
cli-sync-confirm = Apply this plan? [y/N]
cli-sync-abort = aborted; nothing was applied
cli-sync-done = applied: { $done } done, { $failed } failed, { $skipped } skipped
cli-sync-cancelled = cancelled — what was applied before the cut stays, journalled; the rest was not applied
# One failure is THREE fields on THREE lines, never one joined by `: ` and
# ` → `: both joiners are ordinary printable characters that the name masker
# leaves alone, so a filename can forge a whole fabricated row in band (corpus
# `cause_join_spoof`). A newline is Cc, so it is masked — a name cannot forge
# a line break, which makes it the pipe's structural separator.
cli-sync-step-dest = to the destination: { $dest }
cli-sync-step-reason = why: { $reason }
cli-sync-failure = { $rel }
cli-sync-failure-dest = on the destination: { $dest }
cli-sync-failure-cause = failed: { $cause }
cli-cancelling = cancelling…
cli-cancelled-clean = cancelled (destination clean)
cli-final-error = error: { $error }
cli-unexpected-state = unexpected final state: { $state }
cli-daemon-listening = daemon listening on { $socket }
cli-mcp-serving = MCP over stdio (session { $session }); Ctrl-D to stop
cli-scope-granted = scope granted
cli-undo-done = session { $session } undone
cli-undo-failed = undo incomplete: { $error }
cli-undo-report = { $undone } reverted, { $skipped_irreversible } irreversible skipped
cli-undo-left-in-place = { $count } created item(s) left in place (destination has no trash); delete explicitly if you want them gone
cli-undo-blocked = undo stopped at journal entry { $seq } ({ $error }): earlier entries were NOT undone
cli-undo-report-unavailable = undo finished but its report could not be fetched ({ $error }): outcome unverified
cli-audit-open-failed = could not open the journal (is the daemon running? audit needs it stopped)
cli-audit-empty = journal is empty: nothing to anchor
cli-audit-anchored = anchored journal head at seq { $seq }
cli-audit-anchored-marker = the format marker (seq 0) is anchored too: a re-declared format can no longer pass as "I cannot read this"
cli-audit-marker-ok = the format marker (seq 0) is anchored and matches
cli-audit-marker-unanchored = the journal declares a format marker and NOTHING anchors it: a re-declared or injected marker would look identical from here. Run `norte audit anchor`, and if you already had, its anchor file was removed
cli-audit-only-marker = no mutations yet: the format marker is anchored and there is nothing else to anchor
cli-audit-chain-ok = hash chain intact ({ $entries } entries)
cli-audit-chain-broken = hash chain BROKEN at journal entry { $seq }
cli-audit-chain-unknown-format = journal declares format { $declared }, this build knows { $known }: it CANNOT be verified here — upgrade norte and verify again. This is not a clean bill of health, and not an accusation either: a re-declared marker looks the same from here, so read the anchor report below before believing either reading.
cli-audit-chain-unverifiable-from = first entry this build could not recompute: { $seq }
cli-audit-chain-not-certified = the chain was NOT certified by this build (verdict unknown to this version): treat the journal as unverified
cli-audit-format-unreadable = unreadable
cli-audit-no-anchors = no anchors file: run `norte audit anchor` to pin the current head (absence is a FAILURE unless --allow-no-anchors: an attacker can simply delete the file)
cli-audit-anchor-bad = anchor at line { $line } FAILED: { $detail }
cli-audit-coverage = anchor coverage: up to seq { $anchored } of chain head { $head }
cli-audit-verdict-bad-line = unreadable anchor line
cli-audit-verdict-bad-mac = invalid MAC (forged anchor, or key rotated without re-anchoring?)
cli-audit-verdict-missing = anchored seq { $seq } NO LONGER EXISTS (tail truncation/rollback)
cli-audit-verdict-mismatch = seq { $seq } exists with a DIFFERENT hash (history rewritten)
cli-audit-anchors-ok = { $count } anchor(s) verified against the chain
cli-audit-anchors-compacted = { $count } anchor(s) point at entries a signed compaction dropped
cli-audit-base-ok = compacted journal: entries up to seq { $seq } were dropped by a signed compaction
cli-audit-base-unsigned = the journal says entries up to seq { $seq } were compacted, and NO signature in journal-compactions.jsonl vouches for it: that is what a truncation would look like
cli-journal-bad-date = not a date: { $date } (expected YYYY-MM-DD)
cli-journal-none = there is no journal yet: nothing to compact
cli-journal-not-clean = not compacting: the journal does not pass `norte audit verify` (above), and a compaction would sign over what it found
cli-journal-uncovered = not compacting: entries up to seq { $seq } would go, and the anchors only reach seq { $anchored }. Run `norte audit anchor` first: an entry dropped without an anchor checked against it can never be checked again
cli-journal-vacuum-failed = the entries were dropped, but the file could not be shrunk yet: { $error }
cli-journal-nothing = nothing to compact before { $date } (the newest entry and whole batches are always kept)
cli-journal-would-drop = would drop entries up to seq { $seq }; nothing was changed
cli-journal-compacted = dropped { $count } entries, up to seq { $seq }. They can no longer be undone. Keep the line above off this machine too, and run `norte audit anchor`
cli-audit-anchors-ok-unverified-chain = { $count } anchor(s) match the STORED hashes — which is not a verified chain: this build could not recompute the entries they cover
cli-plugin-run-failed = plugin run failed: { $error }
cli-daemon-stopped = shutdown requested
# A handover asked of a daemon too old to know what one is. It performed an
# ordinary shutdown instead, so the frontends were told nothing and will not
# come back on their own — which is worth saying, because the CLI would
# otherwise report success for something that did not happen. This is the
# FIRST upgrade to 0.46 by definition, so it is the common case, not a corner.
cli-daemon-handover-unsupported = this daemon speaks protocol { $version } and does not know about handovers: it was stopped instead, so open windows will not reconnect on their own
cli-daemon-handover-requested = handover requested: the windows will come back when the replacement is up
daemon-version-mismatch = a daemon from another norte version is running on { $socket } and this one cannot talk to it ({ $detail }). Close every norte window and terminal still open, or stop that daemon with the norte it came with (`norte daemon stop`), then start again

cli-daemon-hard-shutdown = second signal: cancelling tasks…
cli-hostkey-unknown = first connection to { $host }:{ $port } — unregistered host key
cli-hostkey-fingerprint = fingerprint { $algo }: { $fingerprint }
cli-hostkey-prompt = Trust this key and record it in known_hosts? [y/N]
cli-hostkey-refused = connection aborted: host key not confirmed
cli-hostkey-noninteractive = non-interactive input: confirm the host key with `norte connect <url>` in a terminal, or pre-populate known_hosts (env NORTE_KNOWN_HOSTS)
cli-hostkey-trusted = host key recorded
cli-connect-ok = connection established: { $target }
cli-connect-failed = could not connect
cli-connect-daemon-unsupported = `norte connect` does not work with --daemon yet (use embedded mode)
cli-invalid-url = invalid remote URL: { $url }
cli-confirm-read = confirmation read
cli-inline-password = the URL must not carry an inline password (user:pass@…); secrets go through the keyring/env/secrets.age
cli-connection-degraded = ⚠ { $scheme }://{ $host }: UNENCRYPTED session (server rejected AUTH TLS, tls="allow"). Data and credentials travel in cleartext.
status-connection-degraded = ⚠ UNENCRYPTED session
status-connections-degraded = ⚠ UNENCRYPTED session (and { $n } more)
status-degraded-subject = { $banner } — scheme { $scheme }, host { $host } ({ $reason })
degraded-reason-ftp-plaintext = FTP without encryption
degraded-reason-tls-auth-rejected = the server rejected TLS
degraded-reason-unknown = unknown reason
# A `plugin.notice` (0.69.0, ADR 0100): what a hook plugin said about a
# mutation the journal recorded, attributed to the plugin — and the daemon
# saying it switched a plugin's hooks off. `$plugin` and `$text` are wire
# text, already masked.
msg-plugin-notice = ⚑ { $plugin }: { $text }
msg-update-available = norte { $version } is available — `norte update check` says where
msg-plugin-hooks-disabled = ⚑ { $plugin }: its hooks were switched off after three failures in a row — disable and re-enable it in the extension manager to try again
msg-plugin-effect-denied = ⚑ { $plugin }: your policy denied a file this plugin asked to write (rule for actor "plugin"); said once while norte runs
status-connection-failed = ✗ could not connect
status-failed-subject = { $banner } — scheme { $scheme }, host { $host } ({ $reason })
failed-reason-secret-missing = the secret is missing
failed-reason-secret-empty = the configured secret is EMPTY
failed-reason-secret-not-utf8 = the secret is not valid text
failed-reason-secret-store = the secret store could not be read
failed-reason-auth-rejected = the server rejected the credentials
failed-reason-no-user = the user is missing
failed-reason-agent = the SSH agent could not authenticate
failed-reason-rsa-too-small = the RSA key is too short (2048 bits minimum); ask for a new one
failed-reason-unknown = unknown reason
status-archive-skipped = ⚠ { $n } entries omitted (hostile names/limits)
status-names-encoding = names: { $enc }
status-hidden = { $n } hidden
# --- Column cells (#108) ---
col-time-now = now
col-header-name = Name
col-header-size = Size
col-header-mtime = Modified
col-header-kind = Kind
col-header-folder = Folder
col-kind-dir = dir
col-kind-file = file
col-kind-symlink = symlink
col-kind-other = other
col-time-min = { $n }m ago
col-time-hour = { $n }h ago
col-time-day = { $n }d ago
col-time-year = { $n }y ago
col-cell-yes = yes
col-cell-no = no
col-attr-posix-mode = Mode
col-attr-posix-uid = UID
col-attr-posix-gid = GID
col-attr-posix-owner = Owner
col-attr-posix-group = Group
col-attr-posix-nlink = Links
col-attr-posix-ctime-ms = Changed
col-attr-win-attributes = Attributes
col-attr-s3-etag = ETag
col-attr-s3-content-type = Content type
col-attr-archive-method = Method
col-attr-archive-packed-size = Packed
col-attr-archive-crc32 = CRC-32
pane-footer-counts = { $dirs } · { $files } · { $size }
pane-footer-dirs-one = 1 dir
pane-footer-dirs = { $n } dirs
pane-footer-files-one = 1 file
pane-footer-files = { $n } files
pane-footer-free = { $free } free
status-marked = { $n } marked, { $size }
status-marked-with-dirs = { $n } marked, { $size } + { $dirs } dirs
# The items on the status bar's right half (ADR 0132): the sort column's
# label and each item's tooltip.
status-item-sort-name = Name
status-item-sort-size = Size
status-item-sort-mtime = Date
status-item-sort-ext = Extension
status-item-position-tip = Cursor position in the listing
status-item-marks-tip = What is marked in this pane
status-item-sort-tip = Order of the listing. Click to change it
status-item-encoding-tip = How names are read. Click to reinterpret them
status-item-tasks-tip = { $n } tasks running. Click to see the jobs

## The light progress bar (ADR 0146)
strip-running-copy = copying
strip-running-move = moving
strip-running-delete = deleting
strip-running-other = working on
strip-paused = paused
strip-done-copy = copied
strip-done-move = moved
strip-done-delete = deleted
strip-done-other = done
strip-done-many = { $n ->
    [one] 1 done
   *[other] { $n } done
}
strip-failed = { $n ->
    [one] 1 failed
   *[other] { $n } failed
}
status-item-notices-tip = { $n } unread notices. Click to open the log
# An item contributed by a plugin (ADR 0137): whose it is and which column.
status-item-plugin-tip = From plugin { $plugin }, column { $column }, for the entry under the cursor
status-marks-pruned = { $n } marks dropped, their entries are gone
status-watch-degraded = directory watching degraded to polling (inotify limit?) — creates/deletes/renames show up within seconds; edits to existing files are not detected
msg-names-encoding = names shown as { $enc } (display only; bytes unchanged)
msg-names-encoding-off = names shown as-is (reinterpretation off)
msg-hidden-shown = hidden entries shown
msg-project-config-skipped = { $n } project config did not load and was ignored
msg-mkdir-in-search = search results have no destination directory — leave the search first
msg-ai-rename-running = AI rename: thinking… (Esc cancels)
# GUI variant: the GUI has no path to abort the in-flight request, so it must
# not promise "Esc cancels" (never a false affordance).
gui-msg-ai-rename-running = AI rename: thinking…
# A retained plan (waiting behind an open modal) was replaced by a newer
# request before the human could review it — the loss is said, never silent.
gui-msg-ai-rename-superseded = AI rename: previous plan discarded (new request)
msg-ai-rename-empty = AI rename: the model proposed no changes
msg-rename-plan-refused = the extension proposes nothing: { $why }
msg-ai-rename-failed = AI rename failed: { $error }
msg-ai-rename-invalid-plan = AI rename: invalid plan from the daemon — nothing applied
msg-ai-rename-in-search = AI rename is not available in a search pane
# The AI plan is applied through the transactional batch executor (spec §17):
# ONE task, ONE undoable journal unit, rollback on failure.
msg-rename-batch-plan-failed = batch rename: could not check the plan: { $error }
msg-rename-batch-no-plan = batch rename: no checked plan — nothing applied
msg-rename-batch-collisions = batch rename: the plan collides — nothing applied
msg-rename-batch-applied = batch rename: { $n } rename(s) submitted as one batch
msg-rename-batch-failed = batch rename failed: { $error }
msg-semantic-running = Semantic search: thinking… (Esc cancels)
# GUI variant: the GUI has no path to abort the in-flight request, so it must
# not promise "Esc cancels" (never a false affordance).
gui-msg-semantic-running = Semantic search: thinking…
# Retained hits (waiting behind an open modal) were replaced by a newer
# result before the human could review them — the loss is said, never silent.
gui-msg-semantic-superseded = Semantic search: previous hits discarded (new result)
msg-semantic-empty = Semantic search: no hits
msg-semantic-failed = Semantic search failed: { $error }
msg-semantic-invalid = Semantic search: invalid response from the daemon — nothing shown
msg-semantic-in-search = Semantic search is not available in a search pane
# GUI-only (2026-08-10-volumes.md task V4): same doctrine as the semantic
# search trio above — "running" cannot promise "Esc cancels" (no abort path),
# a superseded fetch says so instead of dropping it silently, and "failed"
# wraps the daemon's already-flattened error text.
gui-msg-volumes-running = Drives: loading…
gui-msg-action-rejected = the window sent an order the core does not understand
gui-msg-volumes-superseded = Drives: previous list discarded (new result)
gui-msg-volumes-failed = Could not list drives: { $error }
msg-hidden-hidden = hidden entries hidden
# H3b: Enter on a help row that documents an OVERLAY verb (`dialog.*`). Those
# are not dispatchable from a pane, so nothing runs — said out loud, because a
# swallowed Enter reads as a command that ran.
msg-help-not-runnable = that row documents an overlay key, not a command a pane can run
msg-help-modal-waiting = answer the dialog first: a command run from here would push it off the screen
# H3c (review MAJOR-2): F1 over a dialog no page documents yet. The index is
# NOT opened over it — a page covering a live question freezes its keys and
# explains something else — so the reader is told instead, and the dialog stays
# answerable.
msg-help-no-dialog-page = no help page explains this dialog yet: answer it, and press F1 for the index
msg-marked-by-pattern = { $n } marks changed
msg-mouse-capture-failed = the terminal did not accept mouse capture: norte stays keyboard-only
# Drag in flight, BOTH frontends: what a release would do right now. Never
# GUI-only — the TUI status bar says the same thing from the same source
# (`Drag::pending`), so the two cannot promise different drops.
drag-copy = Drop to COPY { $n } item(s) → { $to }   (hold shift to move)
drag-move = Drop to MOVE { $n } item(s) → { $to }   (release shift to copy)
msg-open-missing-program = opener needs `{ $program }` — not installed
msg-open-remote = openers only work on local files
msg-open-launched = opened with { $program }
msg-open-failed = could not launch { $program }: { $error }
# #135 (S4) — suspension. A pane that is not `file://` has no directory a
# local shell could sit in, so the shell is declined rather than opened
# somewhere else. `$path` arrives already sanitised (`path_display`): the line
# lands in the user's own terminal, after norte has released it.
msg-shell-remote = the active pane is { $path }; a shell there would not be where you are looking
msg-shell-failed = could not run { $program }: { $error }
# The pane IS local, but its native form is one only the `\\?\` verbatim
# namespace can express (a reserved device name, a trailing dot or space, or
# over 260 characters) — and `CreateProcessW` does not accept that namespace.
# Stripping it would silently open the child somewhere else.
msg-shell-cwd-unsupported = { $path } cannot be a program's working directory on this system
# Printed on the HOST terminal after a suspension that waits (after a command
# line runs): the panels are gone and this is the only thing telling the reader
# norte is still there.
msg-shell-press-key = [norte] press any key to return
# `app.toggle-panels` hands the terminal to a LIVE shell (#142), and the key
# that takes the panels back is the same one that gave them away. A preset that
# binds the command to a SEQUENCE leaves no such key — its first chord belongs
# to the shell, where the reader is typing — so the terminal is not handed over
# at all rather than handed over with no way back.
msg-subshell-no-key = bind app.toggle-panels to a single key to use the shell: a key sequence cannot bring the panels back
# The subshell is POSIX: a pty, a `cd`, and prompt hooks for bash/zsh/fish.
# Windows gets a refusal rather than a half-working feature.
# The shell said where it is and norte could not go there. The path is NOT
# interpolated: it is what the shell printed, and a follow that sometimes does
# not happen without saying so is indistinguishable from one that is broken.
msg-subshell-bad-cwd = the shell reported a directory norte cannot open; the panel stayed where it was
# The GUI's `app.terminal` (§E): nothing on this desktop answered, so say what
# was tried instead of doing nothing.
# `$configured` is the user's own $TERMINAL and `$tried` is norte's own
# closed list. They are SEPARATE arguments on purpose: joining an untrusted
# value into a `", "`-separated report lets one setting read as two entries
# (`TERMINAL='kitty, konsole'`), which is the arrow-join spoof wearing a
# comma. Nothing untrusted ever shares a joiner with anything.
msg-terminal-none = $TERMINAL is { $configured } and no terminal emulator was found; norte also tried its own list ({ $tried })
msg-terminal-none-unset = $TERMINAL is not set and no terminal emulator was found; norte tried { $tried }
help-cmd-app-terminal = open a shell in the active pane's directory
help-cmd-app-handoff = hand the screen to the other frontend and carry on there (daemon only)
help-cmd-app-toggle-panels = hide the panels and show the terminal
help-cmd-pane-command-line = open the command bar: each order runs in the active pane's folder
cli-ls-skipped = warning: { $n } container entries omitted from the index (hostile names/limits)

# --- Help (F1) — built from the effective keymap ---
help-title = Help
help-toc = Sections of this page
help-rail-keys-title = Keys on this page
help-rail-see-title = See also
help-section-browse = Browsing (panes)
help-section-viewer = Viewer
help-section-dialog = Dialogs and overlays
help-dialog-note = each dialog supports its own subset of these keys
# The caveat of the KEYBOARD sheet (K3b), printed once under its title. Two
# claims, and the second is the one worth the line: a row without the mark is
# a command norte has built, but this command has no frontend, so it cannot
# say which of the two implements it — asking would need a running app.
keys-page-note = Keys norte has not built yet are listed too, marked with the issue that tracks them. A key without that mark is built; which frontend implements it is not knowable from here.
# --- Help overlay (H3b) — sidebar group headers and the synthetic keyboard
# page. `help-group-{tag}` is looked up from the corpus' OWN first tag (see
# the front matter of `norte-help/topics/*/*.md`): a new tag there needs its
# entry here, in both locales, or the sidebar paints the lookup key.
help-group-basics = Basics
help-group-doing = Doing things
help-group-remote = Remote & archives
# H3e: the group the plugin pages sit under, after everything the host wrote.
# Not a corpus tag — `norte_frontend::help` emits it for the plugin rows.
help-group-agents = Agents & policy
help-group-extensions = Extensions
# H3e: the provenance line under a plugin page's title. `help-plugin-origin` is
# UNCONDITIONAL on any plugin page and the others are appended when true — a
# plugin that declares no publisher and ships a clean file must not be able to
# make the line vanish and have its page read as a built-in one.
# `truncated`/`lossy` come from the HOST, not from re-parsing the text (it
# arrives already short and already decoded), so this is the only place a reader
# learns a page was cut.
help-plugin-origin = from an extension
help-plugin-by = published by { $who }
help-plugin-truncated = cut short
help-plugin-lossy = some bytes did not decode
# H3g: `norte help` writes to a stream that may not be a terminal, so its
# callouts are ASCII WORDS where the TUI paints `ℹ`/`⚠`/`💡` and the see-also
# row is spelled out instead of implied by a style.
help-see-also = See also
help-callout-note = note
help-callout-warn = warning
help-callout-tip = tip
cli-help-unknown-topic = no help page is called { $id } — `norte help --list` names them all
cli-help-no-matches = nothing matches { $query }
# The synthetic `keys` entry gets NO header: it is a group of one by
# construction and its header would be the same word as its only row, so the
# sidebar does not paint it (`ui::draw_help`). Hence no `help-group-keys`.
help-topic-keys = Keyboard
# H3f: footer of the GUI's help overlay. A FIXED string, unlike the TUI's
# footer, which is generated from the `dialog` keymap — the GUI has no such
# context and routes these keys by hardcoded GPUI names (`help_view::on_key`),
# so a generated hint would have nothing to generate from. Rebinding does not
# change these keys, and this string must change if `on_key` does.
help-hint-gui = ⇥ index ↔ text · ⏎ run · / filter · ⌫ back · Ctrl+P palette · Esc close
help-cmd-app-quit = quit norte
help-cmd-app-help = this help
help-cmd-app-theme = choose theme
help-cmd-app-extensions = extension manager
help-cmd-app-agents = agent sessions
agents-note = only the agent sessions THIS window has seen ask for permission; it is not the system’s roster of agents
agents-empty = no agent has asked for permission since this window opened
agents-not-listening = this window is mounted without effects: it does not receive permission requests, so this list is empty for that reason and not because nobody asked
agents-forgotten = { $n } sessions were forgotten to the cap: this list is not complete
host-undo-already-running = that session already has an undo running
agents-title = Agent sessions
agents-counts = asked { $seen }, approved from here { $approved }
host-no-session = no session is selected
modal-undo-session-title = undo everything this session did?
modal-undo-session-scope = reverts ALL of its operations, newest first; whatever cannot be reverted is named in the report
help-cmd-app-palette = command palette
help-cmd-app-goto = go anywhere
help-cmd-app-orders = type an order (sel … | cp >other)
help-cmd-app-undo = undo my last operation (asks first)
help-cmd-app-setup = run the first-run welcome again
help-cmd-app-setup-reset = reset settings keeping favorites, then the welcome (asks first)
help-cmd-app-tour = show me around: a short tour of the screen
setup-reset-title = Reset settings
setup-reset-ask = Start norte.toml over? Favorites and the assistant's limits (denied folders, local only, commands) are kept; everything else goes back to the defaults. A copy of the current file is saved next to it first. Enter cancels.
setup-reset-button = Reset
setup-reset-done = Settings reset. The old file is at { $backup }
setup-reset-none = There were no settings to reset.
setup-reset-failed = Could not reset the settings: { $error }
# Section titles for "go anywhere" (phase 6). The order they appear in is
# fixed by `norte_frontend::goto::ORDEN`, not by this file.
goto-title = Go to
goto-section-path = Path
goto-section-history = History
goto-section-popular = Frequent
goto-section-favorites = Favorites
goto-section-connections = Connections
goto-section-commands = Commands
goto-section-index = Found by the index
goto-title-help = Help topics
goto-prefix-commands = Run a command
goto-prefix-places = Go to a place
goto-title-order = Order
goto-title-ask = Ask the assistant
goto-prefix-ask = Ask the assistant in plain words
goto-hint-ask = Describe the task · nothing is applied without your confirmation
assistant-title = Assistant
assistant-busy = the assistant is still answering — ask again when it is done
assistant-apply = Apply…
assistant-placeholder = Ask in plain words, then Enter
# The words a reader types for a pane, comma-separated: "pane 3" → @3.
# The mention syntax itself (@1, @left, @file) stays English everywhere.
assistant-pane-words = pane, panel
assistant-pane-left = left
assistant-pane-right = right
assistant-mention-closed = There is no pane { $n } open
assistant-mention-too-many = At most { $max } mentions in one message
assistant-context-label = Open panes
assistant-context-active = The active pane: the next message works here
assistant-context-in = In reach: the assistant may act on it
assistant-context-out = Out of reach: mention it to use it
assistant-mentions-help-title = How to name panes and files with @
assistant-mentions-help =
    Without @, the assistant works on the active pane (highlighted) and the other one.
    @1, @2… names a pane by the number in its header; @left and @right too.
    @name names a file or folder of the active pane: its content is sent without asking.
    @/path or @~/path names any other folder or file.
    Type @ to pick from a list; Tab completes.
    Example: unzip @photos.zip into @2
assistant-thinking = thinking…
assistant-thinking-esc = Esc cancels
assistant-cancelled = cancelled
assistant-no-skill = there is no skill called { $name }: type / to see them
assistant-skill-broken = the skill { $name } cannot be used: { $why }
assistant-skill-broken-mark = broken
assistant-help-used = with norte's help: { $topics }
assistant-norte-alone = What can norte do, and where do I start?
assistant-mention-norte = ask norte's own help
assistant-steps = { $n } steps · { $secs } s
assistant-steps-one = 1 step · { $secs } s
assistant-see-found = See the { $n }
assistant-see-found-one = See the result
assistant-at-least = at least { $n }
assistant-step-refused = refused
assistant-ask-consent = Send the content of these files to { $provider }? { $files } files · { $size }
assistant-ask-consent-from = skill { $skill } · in { $root }
assistant-ask-more = … and { $n } more
assistant-ask-once = Once
assistant-ask-always = Always, for this skill and folder
assistant-ask-no = No
assistant-ask-cap-files = Files sent in this run: { $done } — that is the cap. Go on?
assistant-ask-cap-bytes = Sent in this run: { $size } — that is the cap. Go on?
assistant-ask-continue = Go on
assistant-ask-stop = Stop here
assistant-ask-command = Run it in { $cwd }?
assistant-ask-command-isolation = { $isolation } · { $provider } will see what it prints
assistant-ask-command-sandboxed = Isolated
assistant-ask-command-not-isolated = Not isolated
assistant-ask-command-always = always { $programs } here
assistant-ask-run = Run
assistant-ask-no-note = No, and I'll say why…
assistant-tool-find = find
assistant-tool-list = list
assistant-tool-stat = look at
assistant-tool-read = read
assistant-tool-run = run
assistant-tool-classify = classify
assistant-tool-extract = extract
assistant-tool-export = export
assistant-step-in = { $what } in { $where }
assistant-step-found = { $n } found
assistant-step-found-one = 1 found
assistant-note-prompt = Tell it why (Enter sends; empty is a plain no):
assistant-step-exit = exit { $code }
assistant-step-killed-timeout = killed: timeout
assistant-step-killed-cancel = stopped
assistant-handover = handed to a terminal tab
assistant-card-writes-out = Creates new files; you can undo it
assistant-card-writes-out-open = Not isolated: it could also change files in this folder
assistant-card-writes-here = Writes in this folder — cannot be undone
assistant-card-script = { $lang } script · { $lines } lines
assistant-card-script-one = { $lang } script · 1 line
assistant-card-show-script = ▸ show script
assistant-card-runs-file = Runs this file:
assistant-card-cut = … cut
assistant-imported = { $n } new: { $names }
assistant-imported-one = 1 new: { $names }
assistant-imported-renamed = { $n } renamed
assistant-imported-skipped = { $n } skipped
assistant-imported-left-out = { $n } left out
assistant-imported-undo = Enter: undo
assistant-imported-undo-button = Undo
assistant-code-blank = … { $n } blank lines
assistant-card-more = … { $n } more (↓)
assistant-card-above = … { $n } above (↑)
assistant-imported-undo-nothing = nothing of that is left to undo
assistant-imported-undo-too-far = that import is too far back: undo it from the timeline (log)
assistant-egress = content sent to { $provider }: { $files } files · { $size } ({ $how })
assistant-egress-once = you said yes
assistant-egress-always = a standing yes, see Settings → AI
assistant-egress-local = read on this machine by { $provider }: { $files } files · { $size }
assistant-table-summary = table: { $rows } rows · { $failed } failed
assistant-table-label-count = { $label } { $n }
assistant-table-more = … { $n } more
assistant-table-failed-unreadable = could not be read
assistant-table-failed-no-text = no text in it
assistant-table-failed-provider = the model did not answer
assistant-table-failed-invalid = the answer did not fit
assistant-table-failed-unknown = failed
assistant-cancel = Cancel
assistant-unparsable = this order does not parse here; type it with : to see why
assistant-empty =
    Works on the open panes.
    @ mentions a pane or a file · / picks a skill
    Nothing is applied without your confirmation.
assistant-apply-hint = Enter with an empty line applies it — the usual confirmation still asks
assistant-open-terminal = Open in terminal
assistant-command-for = for { $shell }
assistant-command-hint = Enter with an empty line opens it in a new terminal tab, typed and not run · ctrl+y copies it
assistant-copy = Copy
assistant-command-non-ascii = Has characters outside ASCII (marked): check they are what they look like
assistant-command-copied = Command copied
assistant-command-copied-osc52 = Command sent to the terminal clipboard (OSC 52); check by pasting
assistant-copy-failed = the clipboard refused the command
assistant-nothing-to-copy = Only a command can be copied
assistant-hint-open = on an empty line opens the last command in a new terminal tab
assistant-hint-send = sends
assistant-hint-apply = on an empty line applies the last order
assistant-hint-cancel = stops the answer
assistant-hint-stop-command = stops the command; the assistant goes on
assistant-stop-command = Stop the command
assistant-written-for = written for { $dir }; it runs here
assistant-newer-kind =the assistant replied in a way this norte does not know yet: update norte
assistant-setup-1 = The assistant is off. Turn it on in Settings (F11) → AI — in the terminal, ctrl+a there — and add a provider with its key.
assistant-setup-2 = Names and sizes go to that provider; a local one (Ollama) keeps them on this machine.
assistant-denied-local-only = "Local models only" is on, and the assistant's provider is in the cloud. Turn it off in Settings (F11) → AI, or choose a local provider (Ollama, LM Studio) for the assistant.
assistant-provider-rejected = The provider refused the request ({ $status }): { $message }
assistant-provider-rejected-bare = The provider refused the request ({ $status }) without saying why. Check the model in Settings (F11) → AI → Test.
assistant-denied-path = This folder is one whose names and contents never leave this machine ([ai] denied_prefixes), so the assistant cannot look at it.
goto-prefix-order =Run an order (sel ext:pdf | cp >other)
goto-hint-order = sel ext:pdf age<30d | cp >other · trash · mkdir NAME · cd PATH · log · undo N
order-error-empty = nothing to run
order-error-unknown-verb = not a verb nor a command
order-error-not-yet = redo is not available yet
order-error-stands-alone = log and undo cannot be piped
order-error-bad-term = this word means nothing here
order-error-bad-number = not a number with a valid unit (K M G T · s m h d w)
order-error-bad-escape = an escape is \xHH, \\, \ (space), \| or \'
order-error-missing-dest = where to? (>other, >here or >PATH)
order-error-missing-arg = this verb needs an argument
order-error-unterminated = a quote is never closed
order-error-invisible-char = an invisible character is glued to this word; delete it, or write it as \xHH if it really is part of a name
order-error-no-other-pane = there is no other pane
order-error-bad-path = not a valid path
order-error-one-action = only the last stage may act (sel … | sel … | cp >other)
order-error-unknown-command = no such command
order-error-unknown-command-nearest = no such command — did you mean { $nearest }?
msg-order-preview = { $n ->
    [one] 1 item · { $size }
   *[other] { $n } items · { $size }
}
msg-order-nothing-matched = nothing matched — nothing was run
msg-order-measuring = measuring the rows the order needs…
msg-order-stale = the order was not run: the pane changed while it was measuring
msg-order-journal-failed = could not read the history: { $err }
msg-order-unmeasured ={ $n } not measured yet (Enter measures them)
msg-order-bare-key = did you mean { $key }…? Without it, that word is a file name
msg-order-undo-too-far = that goes further back than one page of history: undo from the timeline (log)
goto-empty = nothing matches that
goto-index-off = the semantic index is not switched on
goto-path-desc = go to this path
goto-hint = > commands · : orders · @ assistant · ? help
goto-box-label = Search places and commands (>)
# The category a command row is filed under: its id's namespace.
cmd-ns-app = App
cmd-ns-cursor = Cursor
cmd-ns-dialog = Dialog
cmd-ns-layout = Layout
cmd-ns-mark = Marks
cmd-ns-nav = Navigate
cmd-ns-pane = Panel
cmd-ns-profile = Profile
cmd-ns-task = Tasks
cmd-ns-terminal = Terminal
cmd-ns-viewer = Viewer
# User commands (commands.toml, ADR 0177)
cmd-ns-user = User
user-cmd-unknown = no user command named { $id } in commands.toml
user-cmd-remote = user commands run on local folders
user-cmd-no-targets = { $label }: nothing selected
user-cmd-too-long = { $label }: { $count } items do not fit on one command line
user-cmd-missing = { $program } not found
user-cmd-confirm-title = Run command
# Three ids, not a plural selector: args travel as STRINGS, so `[0]`/`[one]`
# never match (see `modal-chmod-one`). `confirm_text` picks by the count.
user-cmd-confirm-none = Run { $label }?
user-cmd-confirm-one = Run { $label } on 1 item?
user-cmd-confirm = Run { $label } on { $count } items?
user-cmd-started = { $label } started
user-cmd-ok = { $label } finished
user-cmd-failed = { $label } exited with code { $code }
user-cmd-signalled = { $label } was ended by a signal
user-cmd-not-started = { $label } could not start: { $error }
user-cmd-no-description = { $label } has no description
msg-user-cmd-undefined = { $n } key(s) run user commands commands.toml does not define ({ $first })
msg-goto-bad-path = that path cannot be read as a destination
msg-path-edit-refused = this path has characters that reorder the screen, so it cannot be edited as text
msg-path-edit-no-listing = the focused panel does not show a folder, so there is no path to edit
msg-path-edit-too-long = this path is too long to edit as text in the window
msg-goto-no-home = there is no HOME in the environment, so "~" names nothing
help-cmd-app-settings = settings
help-cmd-app-pick-accept = accept the selection and exit (picker mode)
# --- Command palette (H1 T4) — a free-text filter editor like the search
# dialog (decision 8): its keys are hardcoded, NOT resolved through the
# `dialog` context, so this hint is a static string like `search-hint`.
#
# Arrows and paging are NOT listed, for the reason `without_navigation` gives
# (H1 MAJOR-1): they are self-evident and the box is 60 cells wide, so spelling
# them out cut the rest of the footer mid-word instead.
palette-title = Command palette
palette-hint = [enter] run · [esc] close
# The menu bar's name for a screen reader. Only the WINDOW paints it: in the
# terminal the bar is a row of text, with no landmark to label.
menu-bar-label = Menu bar
# The same for the panel bar (#324), which in the window is a row of buttons
# with a landmark of its own.
panelbar-label = Panel bar
# The layout buttons on the right of the menu bar (ADR 0133).
layout-buttons-label = Layout
# The window buttons with the custom title bar (ADR 0136).
window-controls-label = Window
window-minimize = Minimize
window-maximize = Maximize or restore
window-close = Close
# A bar button's attention mark, for a screen reader.
panelbar-attention = Something new
# The footer of the search box in commands mode (`>`), after `palette-hint`:
# F1 on a row opens its help, in the terminal and in the window alike. Only
# the TUI's box paints this footer; the window's box shows no key footer, so
# a window-side footer would take both keys from here, not a wording of its
# own.
palette-hint-help = [f1] help
# H3c: F1 on a row opens the page that documents that command. When no page
# does, the palette stays open and says so — opening the index instead would
# leave the reader working out what it had to do with what they asked.
msg-palette-no-help = no help page documents this command yet
# --- Settings overlay (S3) — same free-text-filter idiom as the palette
# above (decision 8): search is always active, Enter toggles/cycles/edits.
settings-title = Settings
settings-search-placeholder = Search settings
settings-hint = [tab] side · [ and ] section · [enter] edit · [ctrl+r] reset · [ctrl+a] AI · [esc] close
settings-edit-hint = [enter] save · [esc] cancel
# obsolete: all 33 entries used to live here. Removed next cycle.
settings-section-general = General
settings-section-appearance = Appearance
settings-section-panes = Panes and listing
settings-section-open-with = Open with
settings-section-input = Keyboard and mouse
settings-section-behavior = Behaviour
settings-section-plugins = Plugins
settings-count = {$shown} of {$total}
settings-modified = not the factory value
settings-default-placeholder = whatever norte ships
settings-reset = Reset
settings-reset-done = "{$name}" is back to its factory value
# Removing the key from YOUR layer does not always restore the factory
# value: if the profile or the project set the same one, the value changes
# and still is not the default. Say so, rather than leave the reader
# thinking it did not work.
settings-still-set-elsewhere = "{$name}" is still set by another layer (profile or project): it does not go back to the factory value
settings-plugins-name = Plugin settings
settings-plugins-note = No installed plugin declares configurable settings.
settings-plugins-open-hint = [enter] open this plugin's settings
settings-plugins-key-count = {$count} settings
# --- GUI settings view (S4) — mouse-driven full-view swap over the same
# catalog/state machine as the overlay above.
# Task 4.5: the read-only settings view of the graphical window. The paths
# section is DIAGNOSTIC, not configuration: it answers "where does what I am
# looking at come from". Locations only — never a value, so nothing secret.
settings-section-paths = Where things live
settings-section-ai = AI
ai-row-enabled = AI enabled
ai-row-local-only = Local models only
ai-row-role-chat = Assistant uses
ai-row-role-documents = Reads documents with
ai-row-role-embed = Semantic search with
ai-row-output-cap = Longest answer
ai-row-add-provider = Add a provider…
ai-row-consent = Always sends: { $skill } → { $provider } · { $root }
ai-row-consent-command = Always runs: { $program } · output to { $provider } · { $root }
ai-consent-revoke-hint = Enter takes it back
ai-consent-revoked = Consent withdrawn: the assistant will ask again
ai-consent-revoke-failed = The consent could not be withdrawn: { $why }
ai-role-none = none
ai-output-cap-none = each operation's own
ai-dialog-title-new = New AI provider
ai-dialog-title-edit = Edit AI provider
ai-dialog-preset = Provider
ai-dialog-preset-anthropic = Anthropic
ai-dialog-preset-openai = OpenAI
ai-dialog-preset-ollama = Ollama (on this machine)
ai-dialog-preset-gemini = Google Gemini
ai-dialog-preset-vertex = Google Vertex AI (gcloud)
ai-dialog-preset-openrouter = OpenRouter
ai-dialog-preset-mistral = Mistral
ai-dialog-preset-groq = Groq
ai-dialog-preset-deepseek = DeepSeek
ai-dialog-preset-xai = xAI (Grok)
ai-dialog-preset-lmstudio = LM Studio (on this machine)
ai-dialog-preset-other = Other (OpenAI-compatible)
ai-dialog-name = Name
ai-dialog-base-url = Address
ai-dialog-model = Model
ai-dialog-key = API key
ai-dialog-key-stored = leave blank to keep the stored key
ai-dialog-documents = Reads PDFs and documents
ai-dialog-vision = Reads images
ai-dialog-test = Test
ai-dialog-testing = Testing…
ai-dialog-save = Save
ai-dialog-test-ok = It answered: { $count } models
ai-dialog-ask-enable = Turn AI on now?
ai-dialog-cancel = Cancel
ai-dialog-remove = Remove
ai-dialog-remove-confirm = Remove it and forget its key
ai-dialog-saving = Saving…
ai-tri-auto = as its kind says
ai-tri-yes = yes
ai-tri-no = no
ai-badge-documents = PDF
ai-badge-vision = images
ai-saved = AI settings saved
ai-removed = Provider removed and its key forgotten
ai-reload-notice = AI: { $notice }
ai-unavailable = This daemon does not offer AI settings; update it.
ai-loading = Asking the daemon…
ai-key-store-failed = The key could not be stored: there is no system keyring, and secrets.age has no passphrase. Set NORTE_SECRETS_KEY or create secrets.key in norte's config folder, then save again.
ai-screen-hint = [↑/↓] move · [enter] change · [←/→] role · [esc] back
ai-dialog-hint = [tab] next · [←/→] choose · [enter] act · [ctrl+d] remove · [esc] cancel
ai-dialog-error-bad-name = A name is 1 to 32 lowercase letters, digits, - or _.
ai-dialog-error-name-taken = Another provider already has that name.
ai-dialog-error-needs-base-url = This provider needs an address.
ai-dialog-error-needs-project = Put your Google Cloud project in the address, in place of PROJECT-ID.
ai-dialog-error-needs-model = Choose a model (Test lists them).
ai-test-reason-auth = The key was refused.
ai-test-reason-network = Could not reach it.
ai-test-reason-timeout = It did not answer in time.
ai-test-reason-not-found = Nothing at that address.
ai-test-reason-protocol = It answered, but not like this kind of provider.
ai-test-reason-rate-limited = The key works, but the account is out of quota or going too fast.
ai-test-reason-key-unreadable = The stored key cannot be read: unlock the keyring or the secrets file.
ai-test-reason-other = It failed for another reason; the log has the detail.
ai-test-reason-unknown = It failed for a reason this version does not know.
ai-key-origin-missing = no key
ai-key-origin-not-needed = needs no key
ai-conflict-local-only = "Local models only" is on but the assistant uses a cloud provider: every request will be refused.
ai-key-origin-unreadable = key unreadable
ai-key-origin-env = key from the environment
ai-key-origin-keyring = key in the keyring
ai-key-origin-age = key in secrets.age
ai-key-origin-unknown = key stored elsewhere
settings-path-config-system = System config
settings-path-config-user = Your config
settings-path-config-profile = Active profile
settings-path-config-project = Project config
settings-path-state = State (session, history)
settings-path-logs = Logs
settings-path-socket = Daemon socket
settings-path-missing = not there
settings-restart-badge = restart required
modal-setting-edit = Change setting
settings-hint-gui = [↑/↓/pgup/pgdn/click] navigate · [enter/click] edit · [ctrl+k] shortcuts · [esc] close
# P1: prefix on a plugin-contributed row (`palette::plugin_rows`) — no
# built-in row ever carries it, so a plugin cannot spoof a built-in command
# by copying its exact display text.
palette-plugin-prefix = extension
# A RENAMER row (C3, ADR 0095): proposes a rename plan that is reviewed like
# the AI's. A different label because it does a different thing.
palette-renamer-prefix = rename
palette-organizer-prefix = organize
theme-picker-title = Theme
columns-picker-title = Columns — { $target }
columns-picker-target-default = all schemes
columns-picker-hint-toggle = toggles
columns-picker-hint-move = moves
columns-picker-hint-sort = sorts
columns-picker-hint-format = format
columns-picker-hint-apply = applies
columns-picker-hint-close = closes
msg-columns-saved = columns saved
ext-title = Extensions
ext-empty = no extensions installed
ext-unapproved = not approved
# Task 4.5: the graphical window's read-only extension manager reuses the
# three above and adds these. The state is TWO independent facts —
# approved, and switched on — because an extension approved and then
# switched off is not the same as one nobody has looked at yet, and
# "loading" is not "none" either. `ext-config-*` say what bounds a
# plugin's `[config]` key; an `enum` lists its values instead.
ext-loading = asking the daemon what is installed…
ext-state-on = approved · on
ext-state-off = approved · off
ext-config-title = Its settings
ext-commands-title = Commands
# Puente 61: the window's manager gains a detail pane with buttons. The
# four verbs are the keyboard's (`dialog.add`, `dialog.toggle-enabled`,
# `dialog.remove`, `app.help`) with their state resolved into a label, so a
# button never says "toggle". The counters are composed by the renderer as
# `N installed · M on`: two nouns, no placeholders, because the window's
# catalogue has no arguments to fill.
ext-approve = Approve
ext-revoke = Revoke
ext-enable = Enable
ext-disable = Disable
ext-uninstall = Uninstall
ext-help = Help
ext-settings = Settings
ext-close = Close
ext-installed = installed
ext-enabled = on
ext-actions = actions on this extension
ext-detail-hint = press Enter, or click the row, to see its settings
ext-errors-title = Did not load
ext-broken-only-uninstall = this extension did not load: the only thing to do with it here is uninstall it
ext-broken-not-id = this directory cannot be uninstalled from here: its name is not an extension id, or a loaded extension already uses that id — remove it by hand
ext-counts-commands = commands
ext-counts-columns = columns
plugin-output-title = Extension output
plugin-output-empty = (it printed nothing)
plugin-output-truncated = the output was cut: it was longer than fits
# The output of a program the window ran and waited for (#312).
program-output-title = Program output
program-output-compare = Compare two files
# What a program launched by `openers.toml` or `[ui] editor` printed, when the
# rule says to wait for it rather than let it go.
program-output-open = Open
program-output-edit = Edit
program-output-failed = the program did not run, or ran out of time
# The `[ui] diff` program (or `diff`) is not on the PATH.
host-program-missing = no program to do it with: it is not on the PATH
ext-config-none = This extension declares no settings.
ext-config-range = between {$min} and {$max}
ext-config-min = at least {$min}
ext-config-max = at most {$max}
# Task 4.5: the two list pickers and the theme view of the graphical
# window. The connections picker is NOT here: reading connections.toml
# means pulling the connection crate — russh, opendal, suppaftp, age, the
# keyring — into this window for a list it cannot act on yet. A theme's
# `effects` are interpreted per renderer: the ones this one cannot paint
# are NAMED, because a retro theme that looks identical reads as broken.
picker-volumes-title = Volumes
picker-volumes-title-left = Volumes (left pane)
picker-volumes-title-right = Volumes (right pane)
picker-volumes-loading = asking the host for its mount table…
picker-connections-title = Connections
picker-connections-loading = asking the daemon which connections exist…
picker-connections-empty = no connections configured (connections.toml)
picker-volumes-empty = the host reported no volumes
picker-history-title = History
picker-history-empty = this panel has not been anywhere else yet
picker-history-title-left = History — left panel
picker-history-title-right = History — right panel
picker-popular-title = Popular directories
picker-popular-empty = no popular directories yet
picker-hotlist-title = Favorites
picker-hotlist-empty = no favorites configured
picker-hotlist-add = Add current folder
places-favorites-empty = No favorites yet · { $chord } opens Favorites, where you can add one
# The layout picker's legend, for kinds that are not panels.
layout-legend-browser = File list
layout-legend-status = Status bar
layout-legend-tasks = Tasks
picker-volume-space = {$free} free of {$total}
# How much is left is known, but not of how much. It happens — a mount that
# half answers — and saying "unknown" there throws away the one number there
# is: how much is left is the half you look at before copying.
picker-volume-free = {$free} free
picker-volume-read-only = read-only
theme-title = Theme
theme-roles = What each role is painted with
theme-effects-unsupported = This theme declares effects that this window does not paint:
history-title = History
history-empty = no history yet
history-title-left = History — left panel
history-title-right = History — right panel
popular-title = Popular directories
popular-empty = no popular directories yet
history-mark-current = here
history-mark-forward = forward
hotlist-title = Favorites
hotlist-empty = empty — add the current directory from the popup
hotlist-name-prompt = name:
hotlist-invalid = invalid path
hotlist-add-row = + Add this folder…
hotlist-remove-ask = Remove favorite “{ $name }”? Enter cancels.
hotlist-remove-title = Remove favorite
hotlist-remove-button = Remove
# 2026-08-10-volumes.md §D: the drive picker (`pane.select-drive*`), a third
# `NavPopupKind` beside history and hotlist.
volumes-title = Drives
volumes-empty = no volumes found
# The in-popup unfiltered toggle's two modes (design §E) — the footer says
# which one is showing, so the toggle is never silent about what it did.
volumes-mode-filtered = system filesystems hidden
volumes-mode-all = showing everything
volume-eject-ask = Eject “{ $name }”? Enter cancels.
volume-eject-title = Eject
volume-eject-button = Eject
volume-ejecting = ejecting… wait before pulling it out
volume-ejected = ejected: you can pull it out now
volume-unmounted-still-on = unmounted, but the drive is still on (another part of it is mounted, or it refused): do not pull it out yet
volume-eject-running = another volume is still being ejected
volume-eject-busy = it is still in use (an open file, a terminal inside it): close that and try again
volume-eject-unsupported = this volume cannot be ejected from here (only removable drives, on Linux with UDisks)
# A size the filesystem did not answer in time (design §A): never a bare `0`,
# which would read as "full" — the opposite of "unknown".
volumes-size-unknown = unknown
# L3: the places sidebar (`layout.places`) — a panel, not a popup, so its
# labels are LABELS: 14 cells of room and no sentence fits in them.
places-title = Places
places-section-drives = Drives
places-section-favorites = Favorites
places-empty = nothing here yet

# Phase A: the processes panel and the attributes sheet. Two new panels
# opened by hand; the usual task strip is left untouched.
processes-title = Processes
log-level = level
log-level-error = error
log-level-warn = warn
log-level-info = info
log-level-debug = debug
log-level-trace = trace
log-filter = filter module or message
log-follow = go to the end
log-detached = detached from the end
processes-empty = nothing running
processes-has-keyboard = this panel has the keyboard · Esc returns it

# The log panel (#323). The title carries the level because a panel that looks
# empty has to tell "nothing happened" apart from "you are filtering it out".
log-title = Log
disk-map-title = Disk map
disk-map-measuring = measuring
# A measurement still running, with what it has counted so far.
disk-map-progress = measuring · { $entries } items · { $size }
# The disk map's legend in the window: what each colour is.
disk-map-class-directory = Folders
disk-map-class-code = Code
disk-map-class-archive = Archives
disk-map-class-image = Images
disk-map-class-media = Audio and video
disk-map-class-document = Documents
disk-map-class-other = Other
disk-map-empty = Nothing to draw: the directory is empty, or nothing in it takes up space.
slot-retry = retry
# Waiting for a listing (#323). Three pieces and not one sentence: the renderer
# composes them with the PATH in its own node, because a path glued inside the
# sentence reads as part of it — and this is also where cancelling is offered.
slot-busy = loading…
slot-busy-to = going to
log-keys = e/w/i/d/t level · / filter · End to follow · Esc returns the keyboard
# Only offered when the daemon serves its log (#328): announcing a control that
# would cycle three views of the SAME ring promises something that is not there.
log-keys-source = s source
log-empty = nothing to show with this filter
log-no-ring = no log installed in this process
log-dropped = { $n } old lines dropped
# With TWO rings on screen (#328) each count says which one it means: this
# process's counts what has been evicted since it started, the daemon's counts
# what this opening of the panel missed. Different numbers; never summed.
#
# "This process" and not "the window": the same phrases serve the window and
# `ntc --socket`, which is not a window; the key is named `-window` after the
# `LogSource` variant, not after a frontend.
log-dropped-window = this process discarded { $n } old lines
log-missed-daemon = you missed { $n } of the daemon's lines
# When the ring is capturing MORE than is being shown: raising it never lowers
# by itself, so the process keeps paying for that level until the panel closes.
log-capturing = capturing { $level }
# And with both in view, each level has to say whose it is: the daemon's is
# global to all its clients, never lowers, and closing this panel does not
# touch it.
log-capturing-window = this process is capturing { $level }
log-capturing-daemon = the daemon is capturing { $level }
task-failed = failed
metadata-title = Details
metadata-empty = nothing under the cursor
metadata-name = Name
metadata-kind = Kind
metadata-size = Size
metadata-mtime = Modified
# Where the `..` row leads. Only that row has it: on `..` the sheet says `..`
# and where it goes, instead of naming itself after the parent directory.
metadata-target = Leads to
metadata-kind-dir = folder
metadata-kind-file = file
metadata-kind-symlink = link
metadata-kind-other = other
# L3: what the docked viewer says INSTEAD of a file. A directory is never
# read: a preview follows the cursor, so reading whatever the cursor lands
# on is how one turns into opening a block device by accident.
preview-title = Viewer
preview-directory = A folder. Enter opens it; Details and the disk map say what it holds.
preview-empty = nothing selected
preview-not-a-file = not a regular file
# The window (#291): the read failed and the slot says so, instead of
# leaving the previous file up as if it were this one.
preview-unreadable = could not be read
msg-theme-applied = theme applied: { $name }
msg-theme-reverted = theme unchanged
msg-theme-saved = theme saved: { $name } → { $path }
msg-theme-save-failed = theme applied (not saved): { $error }
msg-hotlist-saved = favorite saved: { $name }
msg-hotlist-removed = favorite removed: { $name }
# P1: result of Enter on a plugin-command palette row — { $output } is
# untrusted plugin output, already masked+capped by `detail_for_bar` before
# reaching here (#73 pattern). The "extension:" prefix marks it as
# third-party text, same vocabulary as `palette-plugin-prefix`.
msg-plugin-run-ok = extension: { $output }
# G3c: `dialog.confirm` on a plugin with an empty `[config]` schema.
msg-plugin-config-empty = this plugin declares no configurable settings
msg-plugin-not-approved = this extension is not approved: approve it before enabling it
modal-plugin-approval-title = Grant these capabilities?
modal-plugin-approval-note = an approved extension acts on your behalf with everything listed here
msg-extensions-no-help = this extension ships no help page
# G3c: plugin.set_config succeeded — { $key } is the manifest-declared,
# charset-safe config key (never plugin free text); { $value } is the new
# value already validated client-side.
msg-plugin-config-saved = { $key } saved: { $value }
msg-settings-saved = { $name } saved: { $value }
msg-settings-saved-restart = { $name } saved: { $value } — takes effect when the window restarts
msg-settings-save-failed = not saved: { $error }
# S review I1: the background write task itself panicked or was cancelled
# (never observed in practice — the one known panic source, an unexpected
# `[section]` shape, is now a clean `Err` from `persist_set` — this is the
# defense-in-depth arm for anything else that could still crash that task).
# No `{ $error }` placeholder on purpose: a join failure carries no clean,
# localizable category the way an `io::Error` kind does.
msg-settings-save-crashed = internal error while saving — the value was not written
msg-settings-invalid-int = not a number
msg-settings-invalid-range = value must be between { $min } and { $max }
msg-settings-invalid-status-items = each item once, from: position marks sort encoding tasks notices
msg-settings-no-config-dir = no user config directory (env not set)
msg-hotlist-persist-failed = favorites not saved: { $error }
help-cmd-app-menu = menu bar
# The function-key bar's labels: written to fit a cell at 80 columns (six
# cells; F10's five), never a command's long name cut mid-phrase.
keybar-app-help = Help
keybar-app-menu = Menu
keybar-app-quit = Quit
keybar-app-terminal = Shell
keybar-pane-view = View
keybar-pane-edit = Edit
keybar-pane-copy = Copy
keybar-pane-move = Move
keybar-pane-mkdir = MkDir
keybar-pane-delete = Delete
keybar-pane-rename = Rename
keybar-pane-refresh = Reread
keybar-pane-open = Open
keybar-viewer-close = Close
keybar-viewer-zoom-in = Zoom+
keybar-viewer-zoom-out = Zoom-
keybar-viewer-zoom-fit = Fit
keybar-viewer-prev = Prev
keybar-viewer-next = Next
menu-item-pane-view = View
menu-item-pane-properties = Properties
menu-item-pane-context-menu = Context menu
menu-item-pane-dir-size = Space used
menu-item-pane-open = Open with…
menu-item-pane-copy = Copy
menu-item-pane-move = Move
menu-item-pane-rename = Rename
menu-item-pane-mkdir = New directory
menu-item-pane-link = Link in the other panel
menu-item-pane-delete = Delete
menu-item-pane-delete-permanent = Delete permanently
menu-item-app-quit = Quit
menu-item-mark-toggle = Toggle mark
menu-item-mark-all = Mark all
menu-item-mark-invert = Invert marks
menu-item-mark-clear = Clear marks
menu-item-mark-pattern-add = Mark by pattern
menu-item-mark-pattern-remove = Unmark by pattern
menu-item-pane-switch = Switch panel
menu-item-pane-mirror = Mirror to the other
menu-item-pane-pull = Pull from the other
menu-item-pane-swap = Swap panels
menu-item-layout-split-h = Split side by side
menu-item-layout-split-v = Split top and bottom
menu-item-layout-close-slot = Close panel
menu-item-layout-grow = Grow
menu-item-layout-shrink = Shrink
menu-item-layout-equalize = Equalise
menu-item-layout-flip = Flip (side by side ↔ stacked)
menu-item-layout-set-target = Set destination
# SHORT names for the panel bar (#324). Separate from the menu labels on
# purpose: those are phrases ("Places sidebar") and their initials would not
# tell the panels apart.
panelbar-places = Places
panelbar-tree = Tree
panelbar-viewer = Viewer
panelbar-processes = Tasks
panelbar-metadata = Details
panelbar-log = Log
panelbar-assistant = AI
# "Map", the short form of "Disk map": the bar must fit its names in 80
# columns, and the long one dropped it to letters (ADR 0171).
panelbar-disk-map = Map
panelbar-timeline = Timeline
panelbar-search = Search
# `Tree` and `Timeline` take the T first: `letter_of` gives this one another.
panelbar-terminal = Terminal
# The terminal panel's footer: the ONLY key the panel does not pass on to the
# shell, so the only one worth announcing.
terminal-leave = leave
terminal-none = No shell in this panel.
terminal-exited = exited with code { $code }
# The window's catalogue carries no arguments: it paints this, a space and the code.
terminal-exited-label = exited with code
terminal-new = New terminal
terminal-close = Close terminal
terminal-shell-profiles = Choose a shell
terminal-rename-prompt = Terminal name (empty = automatic)
terminal-decorate-title = Icon and colour
terminal-icon-none = No icon
terminal-color-none = No colour
# The journal timeline (phase 7).
timeline-title = Timeline
timeline-empty = nothing has been done yet
timeline-loading = reading the history…
timeline-batch = { $n } at once
timeline-irreversible = no way back
timeline-unavailable = this daemon keeps no history
timeline-undo-title = Undo back to here?
timeline-undo-body = This undoes what you did AFTER this row, newest first. The row you pointed at stays.
timeline-undo-count = { $n } entries are undone
timeline-undo-skipped = { $n } have no way back and are skipped
timeline-undo-foreign = { $n } are not yours and are left alone
timeline-undo-nothing = there is nothing of yours to undo above that row
# A row's details (click or Space).
timeline-detail-title = What happened
timeline-detail-when = When
timeline-detail-who = Who
timeline-detail-what = What
timeline-detail-path = On
timeline-detail-to = To
timeline-detail-batch = Batch
timeline-detail-undo = Undo
timeline-detail-seq = Journal entry
timeline-detail-you = you
timeline-detail-undo-yes = yes: undoing back past it brings it back
timeline-detail-undo-done = already undone
timeline-detail-undo-irreversible = no: it has no way back
timeline-detail-undo-not-yours = no: it is not yours, undo leaves it alone
msg-timeline-undo-running = undoing back to the chosen point…

# The first-run welcome (spec 2027-01-01, ADR 0209): a full screen, steps on
# the left, a live preview on the right.
wizard-title = Welcome to norte
wizard-step-welcome = Welcome
wizard-step-language = Language
wizard-step-look = Look
wizard-step-panels = Panels
wizard-step-keys = Keys
wizard-step-assistant = Assistant
wizard-step-privacy = Privacy
wizard-step-done = Ready
wizard-lead-welcome = norte is a two-panel file manager for the terminal and the desktop, with undo for everything and an assistant that asks before it touches a file. A minute here and it will feel like yours.
wizard-lead-language = Which language should norte speak? Settings can change it later.
wizard-lead-look = Pick a theme: the preview changes as you move. Then check the icons: if the preview shows boxes instead of pictures, choose ASCII.
wizard-lead-panels = How many panels, and what beside them? The preview takes each shape. Any of it can be rearranged later.
wizard-lead-keys = Which file manager do you have in your fingers? Each set shows its keys for the everyday four.
wizard-lead-assistant = The assistant (type @ anywhere) can organise, rename and explain files — only with your approval. Pick a provider and paste its key, or leave it for later: Settings → AI keeps it.
wizard-lead-privacy = Should norte ask GitHub, once a day at start, whether a newer release exists? It installs nothing, and it is the only thing it sends over the network without you asking.
wizard-lead-done = That is all. Here is what you chose; everything can be changed in Settings.
wizard-welcome-start = Set it up (about a minute)
wizard-welcome-skip = Skip, use the defaults
wizard-icons-label = Icons
wizard-icons-yes = Pictures
wizard-icons-no = ASCII
wizard-layout-keep = Keep my current panels
wizard-layout-simple = one listing, nothing else
wizard-layout-orthodox = two listings side by side — the classic
wizard-layout-krusader = places sidebar and two listings
wizard-layout-explorer = places, one listing and a preview
wizard-layout-full = places, two listings, preview and details
wizard-key-copy = copy
wizard-key-rename = rename
wizard-key-down = down
wizard-key-palette = all commands
wizard-preview-readme = Notes about this folder.
wizard-preview-task = copy finished
wizard-ai-not-now = Not now
wizard-ai-key = API key
wizard-ai-testing = Testing the key…
wizard-ai-passed = It works. Pick a model, or go on with the first.
wizard-ai-failed = The provider refused it. Check the key, or choose Not now.
wizard-updates-no = No — never check by itself
wizard-updates-yes = Yes — once a day, and say so in the status bar
wizard-button-back = Back
wizard-button-next = Next
wizard-button-skip = Skip
wizard-button-test = Test
wizard-button-start = Start using norte
wizard-button-tour = Show me around
tour-listings-title = Your listings
tour-listings-text = Two folders side by side. The one with the cursor is where you act; the other is where things go.
tour-copy-move-title = Copy and move
tour-copy-move-text = Mark files in one listing and send them to the other. Nothing is overwritten without asking.
tour-menu-title = The menu
tour-menu-text = Every command lives in a menu, with its key beside it. When you forget a key, look here.
tour-places-title = Places and favorites
tour-places-text = Your disks, your home and the folders you keep coming back to. Add the current one to favorites.
tour-box-title = Orders and the assistant
tour-box-text = Type an order (: then sel *.jpg | cp >other) or ask in plain words (@): you see what it will do before it runs.
tour-undo-title = Undo
tour-undo-text = Copied, moved or renamed the wrong thing? Undo puts it back, and asks first.
tour-where-listings = The listings are hidden right now: View brings them back.
tour-where-menubar = The menu bar is hidden: F9 opens it anyway.
tour-where-places = This layout has no places sidebar: View → Places shows it.
tour-where-commandbox = The command box opens where you type : or @.
tour-hint = Enter next · Backspace back · Esc leave
tour-unbound = in the menu
# `[Esc]` first: a narrow screen drops groups from the end.
wizard-hint = [Esc] finish here [Enter] next [Tab] buttons [Backspace] back
wizard-preset-orthodox = mc-style: F-keys, Tab between panes. The default.
wizard-preset-vim = hjkl, counts, : for the palette.
wizard-preset-cua = Ctrl+C/X/V and Windows-style keys.
wizard-preset-krusader = Krusader's bindings, transcribed.
wizard-preset-far = FAR Manager's bindings, transcribed.
wizard-preset-norton = Norton Commander's bindings.
wizard-preset-total-commander = Total Commander's bindings, transcribed.
wizard-done = Saved. Change any of it later with the settings screen.
menu-item-layout-places = Places
menu-item-layout-preview = Viewer
menu-item-layout-processes = Processes
menu-item-layout-log = Log
menu-item-layout-assistant = Assistant
menu-item-layout-disk-map = Disk map
menu-item-layout-timeline = Timeline
menu-item-layout-search = Search panel
menu-item-layout-terminal = Terminal
menu-item-terminal-new = New terminal
menu-item-terminal-new-profile = New terminal with…
menu-item-terminal-next = Next terminal
menu-item-terminal-prev = Previous terminal
menu-item-terminal-rename = Rename terminal…
menu-item-terminal-decorate = Terminal icon and colour…
menu-item-terminal-close = Close terminal
menu-item-layout-metadata = Details
menu-item-layout-pick = Layout...
menu-item-profile-pick = Profile...
menu-item-pane-tab-new = New tab
menu-item-pane-tab-close = Close tab
menu-item-pane-tab-next = Next tab
menu-item-pane-tab-prev = Previous tab
menu-item-pane-tab-move-left = Move left
menu-item-pane-tab-move-right = Move right
menu-item-pane-quick-search = Quick filter
menu-item-pane-search = Search the subtree
menu-item-pane-semantic-search = Search by meaning
menu-item-pane-compare-dirs = Compare directories
menu-item-pane-sync-dirs = Synchronise
menu-item-pane-toggle-hidden = Hidden entries
menu-item-pane-columns = Columns
menu-item-pane-sort-menu = Sort by…
menu-item-pane-names-encoding = Name encoding
menu-item-app-theme = Theme
menu-item-app-settings = Settings
menu-item-app-extensions = Extensions
menu-item-app-help = Help
menu-item-app-palette = Command palette
menu-file = File
menu-mark = Mark
menu-panels = Panels
menu-tabs = Tabs
menu-find = Find
menu-view = View
menu-help = Help
# Section labels inside a menu (ADR 0125). Only groups that do not explain
# themselves carry one; the rest are a plain separator.
menu-section-archives = Archives
menu-section-pieces = Split files
menu-section-integrity = Integrity
menu-section-by-pattern = By pattern
menu-section-by-kind = By kind
menu-section-history = History
menu-section-places = Places
menu-section-shell = Shell
menu-section-contents = Contents
menu-section-split = Split
menu-section-compare = Compare
menu-section-side-panels = Side panels
menu-section-terminal = Terminals
menu-section-profiles = Profiles
# Ten groups (2026-09-10): three new titles, and labels for what until now
# was reachable only by key or from the palette.
menu-operate = Operate
menu-go = Go
menu-tools = Tools
menu-item-pane-copy-path = Copy the path
menu-item-pane-rename-batch = Rename in batch
menu-item-pane-ai-rename = Rename with AI
menu-item-pane-organize = Organize…
menu-item-pane-chmod = Permissions
menu-item-pane-pack = Pack
menu-item-pane-unpack = Unpack
menu-item-pane-test-archive = Test the archive
menu-item-pane-split-file = Split the file
menu-item-pane-combine-files = Combine the pieces
menu-item-pane-checksum = Checksums
menu-item-pane-checksum-verify = Verify checksums
menu-item-mark-restore = Restore marks
menu-item-mark-extension-add = Mark by extension
menu-item-mark-extension-remove = Unmark by extension
menu-item-mark-files = Mark the files
menu-item-mark-dirs = Mark the directories
menu-item-app-goto = Go to…
menu-item-pane-edit-path = Edit the path
menu-item-app-orders = Order line…
menu-item-app-undo = Undo last operation…
menu-item-app-tour = Show me around
menu-item-app-setup = Run the welcome again
menu-item-app-setup-reset = Reset settings and start over…
menu-item-nav-parent = Up
menu-item-nav-back = Back
menu-item-nav-jump-back = Jump back
menu-item-nav-set-jump-point = Set jump point
menu-item-pane-history-left = Left panel history
menu-item-pane-history-right = Right panel history
menu-item-pane-popular = Popular directories
menu-item-nav-forward = Forward
menu-item-pane-history = History
menu-item-pane-hotlist = Bookmarks
menu-item-pane-select-drive = Volumes
menu-item-pane-refresh = Refresh
menu-item-pane-command-line = Command bar
menu-item-app-terminal = Terminal here
menu-item-app-handoff = Carry on in the other frontend
menu-item-layout-focus-next = Next panel
menu-item-layout-focus-prev = Previous panel
menu-item-pane-mirror-target = Send what is under the cursor
menu-item-pane-send-left = Send the location leftwards
menu-item-pane-send-right = Send the location rightwards
menu-item-app-toggle-panels = Hide or show the panels
menu-item-pane-compare-files = Compare two files
menu-item-app-agents = Agents
menu-item-profile-save-as = Save profile as…
help-cmd-pane-switch = switch pane
help-cmd-pane-tab-new = new tab
help-cmd-pane-tab-close = close tab
help-cmd-pane-tab-next = next tab
help-cmd-pane-tab-prev = previous tab
help-cmd-pane-tab-move-left = move tab left
help-cmd-pane-tab-move-right = move tab right
help-cmd-pane-tab-goto-1 = go to tab 1
help-cmd-pane-tab-goto-2 = go to tab 2
help-cmd-pane-tab-goto-3 = go to tab 3
help-cmd-pane-tab-goto-4 = go to tab 4
help-cmd-pane-tab-goto-5 = go to tab 5
help-cmd-pane-tab-goto-6 = go to tab 6
help-cmd-pane-tab-goto-7 = go to tab 7
help-cmd-pane-tab-goto-8 = go to tab 8
help-cmd-pane-tab-goto-9 = go to tab 9
help-cmd-layout-split-h = split side by side
help-cmd-layout-split-v = split top and bottom
help-cmd-layout-focus-next = next panel
help-cmd-layout-focus-prev = previous panel
help-cmd-layout-close-slot = close panel
help-cmd-layout-grow = grow panel
help-cmd-layout-shrink = shrink panel
help-cmd-layout-equalize = equalise panels
help-cmd-layout-flip = flip the panel's split: side by side or stacked
help-cmd-layout-set-target = set destination
help-cmd-layout-places = show or hide the places sidebar
help-cmd-layout-preview = show or hide the docked viewer
help-cmd-layout-processes = show or hide the processes panel
help-cmd-layout-log = show or hide this session's log
help-cmd-layout-assistant = show or hide the assistant: ask in plain words, review the order it proposes
help-cmd-layout-disk-map = show or hide the disk map
help-cmd-layout-timeline = show or hide the timeline
help-cmd-layout-search = show or hide the search panel
# Not "show or hide" like its neighbours, and deliberately: the second press
# hands the keyboard back and leaves the shell running, it does not close it.
help-cmd-layout-terminal = open a terminal in a panel, or give it the keyboard
help-cmd-terminal-new = start another shell in the terminal panel
help-cmd-terminal-new-profile = start another shell in the terminal panel, choosing which one
help-cmd-terminal-close = close the terminal in front, killing its shell
help-cmd-terminal-next = bring the next terminal of the panel to the front
help-cmd-terminal-prev = bring the previous terminal of the panel to the front
help-cmd-terminal-rename = name the terminal in front
help-cmd-terminal-decorate = give the terminal in front an icon and a colour
help-cmd-layout-metadata = show or hide the details panel
help-cmd-layout-pick = choose a layout
help-cmd-profile-pick = choose a profile
help-cmd-profile-next = next profile
help-cmd-profile-prev = previous profile
help-cmd-profile-save-as = save this workspace as a profile
cmd-planned-profile-save-as = writing a profile from what is on screen comes with the rest of config editing
msg-layout-last-panel = cannot close the last panel
msg-layout-slot-closed = panel closed · { $chord } splits again
msg-layout-slot-closed-nokey = panel closed · «split side by side», in the panels menu
# A panel gesture with three or more and none designated: guessing which one is
# "the other" would send a panel somewhere nobody chose (ADR 0058 D7).
msg-no-target-designated = more than one panel: designate a destination first
# Splitting a slot that no longer fits two: the key refuses instead of making a
# panel the layout hides in the same frame.
msg-layout-split-no-room = no room for another panel here
msg-layout-move-no-room = no room for that: a panel would disappear from view
msg-transfer-dest-invalid = that is not an address: {$err}
msg-transfer-dest-same = that is where they already are: type another destination
msg-layout-load-failed = could not load layout "{$name}": {$err}
msg-session-secret-needed = «{ $conn }» needs its password: refresh that panel
msg-session-slots-timeout = { $n } panels did not list in time at startup: enter them again to fill them
pane-unlisted = not listed
modal-pack = Pack into
modal-pack-title = Pack
modal-pack-hint = Enter packs · Esc cancels
modal-pack-hint-zip = zip · Enter packs · Esc cancels
modal-pack-hint-tar = tar · Enter packs · Esc cancels
modal-pack-hint-targz = tar.gz · Enter packs · Esc cancels
modal-pack-hint-unknown = unknown extension — use .zip, .tar, .tar.gz or .tgz
modal-split = Split into pieces of
modal-split-title = Split
modal-split-hint = 4096, 10M, 700M · pieces land in the other panel · Enter splits · Esc cancels
# POSIX permissions (#314). The title says HOW MANY entries it will change.
#
# TWO ids rather than a plural selector: this crate's args travel as STRINGS,
# so Fluent cannot apply plural rules — neither `[one]`, which never matches,
# nor `[1]`, which compares a number against a text — and the singular read
# "1 entries". The code picks, because the code knows how many there are.
modal-chmod-one = Permissions of 1 entry
modal-chmod = Permissions of { $n } entries
modal-chmod-hint = in octal (755) · "-R 755" walks the tree · "-R 644,755" gives folders their own · Enter applies
msg-chmod-not-octal = that is not an octal mode: three or four digits from 0 to 7
msg-chmod-too-big = that number is beyond the permission bits: 7777 at most
# #315: two modes without `-R` mean nothing — without walking the tree there
# are no folders to apply the second one to.
msg-chmod-dir-mode-needs-recursive = the folder mode only means something with "-R"
# #121: if everything marked has a name that is not text, the list of names
# would travel empty — and empty means "the whole directory", the opposite of
# what was asked.
msg-ai-rename-marks-not-text = what you marked are not text names: the plan is not asked about that
msg-chmod-started = changing the permissions of { $n }…
msg-chmod-partial = { $n } could not be changed (a symlink, or not yours)
msg-pack-read-only = that panel is read-only: nothing can be written there
msg-pack-nothing = nothing marked and nothing under the cursor
msg-pack-unknown-format = norte writes .zip, .tar and .tar.gz; it reads .rar but cannot write it
msg-pack-bad-name = that name cannot be a filename
msg-split-needs-file = split works on a file, not on a folder
msg-split-bad-size = a size like 4096, 10M or 700M
msg-unpack-not-archive = that is not an archive norte knows how to open
msg-unpack-started = unpacking into the other panel
msg-test-archive-started = checking the archive
msg-combine-needs-first = start from the first piece (.001)
msg-combine-started = joining the pieces
msg-session-too-large = the session is too big to store; history dropped
msg-session-unreadable = the stored session could not be read; starting from the configured layout
msg-layout-applied = layout applied: { $name }
layout-picker-title = Layout
# This window does not write configuration yet: what is chosen applies to
# THIS window and is lost when it closes. Saying nothing would leave the
# user believing they had just configured norte.
columns-picker-session-only = applies to this window; not saved
# Task 6.1 in the graphical window: search over a subtree. "Running" and
# "nothing matched" are said apart, because a short list that stopped
# growing and one still growing read the same.
modal-search-title = Search in this tree
err-empty-pattern = type a pattern: an empty one matches the whole tree
modal-mark-pattern-title = mark by pattern (glob)
modal-unmark-pattern-title = unmark by pattern (glob)
err-bad-pattern = that pattern is not a valid glob
# Task 4.1 in the graphical window: what each row of the layout picker says
# about itself. The keymap-name warning is not decoration — the two settings
# share a namespace, and without the line the coincidence is a trap.
layout-picker-factory = factory
layout-picker-shares-keymap = also a keyboard preset — no keys change
layout-picker-mine = yours
layout-picker-keymap-note = the layout does not change your keys ([keymap] preset does)
profile-picker-title = Profile
profile-picker-empty = you have no profiles yet — a profile is a directory in profiles/
profile-picker-broken = will not load
profile-picker-no-state = this name cannot be saved: it will not remember your panels
profile-picker-clash-layout = a layout is also called this; picking the profile is not picking it
profile-picker-clash-keymap = a keymap preset is also called this; picking the profile binds no keys
profile-picker-clash-both = a layout and a keymap preset are also called this; picking the profile is neither
help-cmd-cursor-up = move cursor up
help-cmd-cursor-down = move cursor down
help-cmd-cursor-page-up = page up
help-cmd-cursor-page-down = page down
help-cmd-cursor-top = go to top
help-cmd-cursor-bottom = go to bottom
help-cmd-nav-enter = enter the selected directory
help-cmd-nav-parent = go to parent directory
help-cmd-nav-back = back to the previous directory
help-cmd-nav-jump-back = back to this panel's jump point
help-cmd-nav-set-jump-point = mark this directory as the panel's jump point
help-cmd-pane-history-left = directory history of the left panel
help-cmd-pane-history-right = directory history of the right panel
help-cmd-pane-popular = most visited directories
help-cmd-dialog-confirm-other = open in the other panel
help-cmd-dialog-clear = clear the list
help-cmd-dialog-top = go to the start of the list or text
help-cmd-dialog-bottom = go to the end of the list or text
help-cmd-dialog-section-prev = go to the previous section of the page
help-cmd-dialog-section-next = go to the next section of the page
help-cmd-nav-forward = forward again
help-cmd-pane-mirror = send this location to the other pane
help-cmd-pane-sync-nav = walk both panes together
msg-sync-nav-on = synchronised browsing: both panes walk together
msg-sync-nav-off = synchronised browsing off
msg-columns-sort-session-only = columns saved; sorting by an attribute lasts for this session (norte.toml only keeps the sorts that have a key)
help-cmd-pane-mirror-target = send the folder under the cursor to the other pane
help-cmd-pane-send-left = the location travels left: the left pane goes where the right one is
help-cmd-pane-send-right = the location travels right: the right pane goes where the left one is
help-cmd-pane-pull = go where the other pane is
help-cmd-pane-swap = swap the two panes
help-cmd-pane-copy = copy selection to the other pane
help-cmd-pane-move = move selection to the other pane
help-cmd-pane-delete = delete (trash when available)
help-cmd-pane-delete-permanent = PERMANENT delete
help-cmd-pane-view = view the selected file
help-cmd-pane-open = open the selected file with an external program (openers.toml)
help-cmd-pane-quick-search = quick search in pane (filter/jump)
help-cmd-pane-history = directory history
help-cmd-pane-hotlist = favorite directories
# 2026-08-10-volumes.md (closes #131): the focused pane, and the two SIDES
# Total Commander's Alt+F1/Alt+F2 name — not the focus, see the design doc §D.
help-cmd-pane-select-drive = pick a drive for the focused pane
help-cmd-pane-select-drive-left = pick a drive for the LEFT pane
help-cmd-pane-select-drive-right = pick a drive for the RIGHT pane
help-cmd-task-cancel = cancel the selected task, or the most recent one
help-cmd-task-pause = pause the selected task, or the most recent one; resume it if it is already paused
help-cmd-task-retry = repeat the transfer that failed, with the same options
help-cmd-task-queue = send the transfers you start from now to the queue, or stop doing it
help-cmd-task-up = move the selected task up the queue
help-cmd-task-down = move it down
# G3c: GUI-only commands (no TUI equivalent — its multi-select/task strip
# use different bindings) surfaced now that the GUI's command palette lists
# `app.palette`/`app.extensions` and needs help text for every GUI command.
# `mark.toggle` moved into the shared presets (#103) — kept here since the
# id predates that move and both frontends still reference it.
help-cmd-mark-toggle = toggle mark on the entry under the cursor
help-cmd-mark-all = mark every visible entry
help-cmd-mark-invert = invert the marks
help-cmd-mark-clear = clear every mark
help-cmd-mark-pattern-add = mark by pattern
help-cmd-mark-pattern-remove = unmark by pattern
help-cmd-mark-extension-add = mark the ones with the cursor's extension
help-cmd-mark-extension-remove = unmark the ones with the cursor's extension
help-cmd-mark-files = mark the files (not the folders)
help-cmd-mark-dirs = mark the folders (not the files)
help-cmd-mark-restore = bring back the previous selection
# Marking while MOVING. `mark.toggle` is the one that goes down, so these say
# the direction: without it, two rows of the reference sheet read the same.
help-cmd-mark-toggle-up = toggle the mark and move up
help-cmd-mark-toggle-page-down = mark (or unmark) a page downwards
help-cmd-mark-toggle-page-up = mark (or unmark) a page upwards
help-cmd-mark-to-top = mark up to the top, unmark the rest
help-cmd-mark-to-bottom = mark down to the bottom, unmark the rest
# Marking by extension and by kind (#313).
msg-mark-no-extension = what is under the cursor has no extension to mark by
msg-marks-restored = previous selection restored: { $n } marked
msg-marks-nothing-to-restore = there is no previous selection to restore
help-cmd-task-next = highlight the next task
help-cmd-task-prev = highlight the previous task
help-cmd-task-dismiss = dismiss finished tasks from the strip
help-cmd-viewer-close = close the viewer
help-cmd-viewer-up = one line up
help-cmd-viewer-down = one line down
help-cmd-viewer-page-up = page up
help-cmd-viewer-page-down = page down
help-cmd-viewer-top = go to top
help-cmd-viewer-bottom = go to bottom
help-cmd-viewer-encoding = reload as… (next encoding)
help-cmd-pane-names-encoding = show names as… (cp437/cp866/Shift-JIS/GBK/…; display only)
help-cmd-pane-toggle-hidden = show or hide hidden entries
help-cmd-pane-columns = column picker
help-cmd-pane-sort-name = sort by name
help-cmd-pane-sort-ext = sort by extension
help-cmd-pane-sort-size = sort by size
help-cmd-pane-sort-time = sort by date
help-cmd-pane-sort-menu = choose the sort order (opens the columns dialog)
help-cmd-pane-properties = properties of the entry
help-cmd-pane-context-menu = open the context menu on the focused item
help-cmd-pane-chmod = change the POSIX permissions
help-cmd-pane-checksum = compute the sha256 sum of what is marked
help-cmd-pane-checksum-verify = check a sums file against what it lists
help-cmd-pane-dir-size = count how much space it takes
help-cmd-pane-pack = pack into an archive
help-cmd-pane-unpack = unpack into the other panel
help-cmd-pane-test-archive = check an archive
help-cmd-pane-split-file = split a file into pieces
help-cmd-pane-combine-files = join the pieces back
help-cmd-pane-edit = edit with your editor
help-cmd-pane-edit-new = edit a new file
help-cmd-pane-connect = open a saved connection
help-cmd-pane-tree = directory tree
menu-item-pane-tree = Tree
tree-title = Tree
tree-loading = reading…
help-cmd-pane-disconnect = close this panel's connection
menu-item-pane-connect = Connect…
menu-item-pane-disconnect = Disconnect
connections-picker-title = Connections
connections-picker-empty = no connections in connections.toml
msg-connect-bad-url = that connection has an address norte cannot read: { $url }
msg-disconnect-local = this panel is local: there is no connection to close
msg-disconnect-done = connection closed
msg-disconnect-none = there was no open connection
menu-item-pane-edit = Edit
menu-item-pane-edit-new = Edit new
msg-edit-nothing = there is nothing under the cursor to edit
msg-edit-not-a-file = that is a folder: press ⏎ to enter it, it is not edited
# #303: the file was created, and between creating it and opening it it stopped
# being a regular file. One message for all three causes (a link, a folder,
# gone): naming which one would confirm it to whoever planted the link.
msg-edit-created-changed = the file was created, but it is no longer the one that was created: the editor did not open
msg-edit-created-unnamable = the file was created, but its path cannot be given to an editor on this machine
# And this one is different: it could not be ASKED. Calling a relieved daemon
# tampering is a false accusation, and teaching people to ignore the message
# above is what makes it useless the day it is true.
msg-edit-created-unchecked = the file was created, but what is there could not be checked: the editor did not open
# Comparing two files (#312): two, and it is not guessed.
msg-compare-files-need-two = mark TWO files, or put one under the cursor in each panel
msg-compare-files-not-files = that is a folder: two folders are compared with "compare directories"
props-kind = kind
props-kind-dir = folder
props-kind-file = file
props-kind-symlink = link
props-kind-other = other
props-size = size
props-size-unknown = the backend does not know
props-mtime-unknown = the backend does not know
props-modified = modified
props-path = path
props-entries = { $count } entries
props-counting = counting…
props-count-hint = not counted (close this and use "count how much space it takes")
props-hint = [Esc] close
msg-dir-size-counting = counting how much space it takes…
msg-dir-size = { $size } in { $count } entries
msg-dir-size-partial = at least { $size } in { $count } entries ({ $skipped } unreadable)
help-cmd-pane-mkdir = create a directory (F7)
help-cmd-pane-link = create a symbolic link to the entry under the cursor in the other panel, under its own name (never overwrites; undo takes it back)
help-cmd-pane-rename-batch = rename in batch with a template (reviewable plan)
help-cmd-pane-ai-rename = AI rename of the current directory (reviewable plan)
help-cmd-pane-organize = organize the directory into folders (reviewable plan)
help-cmd-pane-semantic-search = Semantic search over the index (AI)
help-cmd-pane-rename = rename in place (Shift+F6)
help-cmd-pane-refresh = reload both panes (Ctrl+R)
help-cmd-viewer-encoding-auto = back to auto-detection
help-cmd-viewer-find = find in viewer
help-cmd-viewer-find-next = next match
help-cmd-viewer-find-prev = previous match
help-cmd-viewer-goto = go to line
help-cmd-viewer-wrap = toggle line wrapping
help-cmd-viewer-hex = toggle hex view
help-cmd-viewer-zoom-in = zoom in on the image
help-cmd-viewer-zoom-out = zoom out of the image
help-cmd-viewer-zoom-fit = fit the image to the viewer
help-cmd-viewer-next = go on to the next file of the same kind
help-cmd-viewer-prev = go back to the previous file of the same kind
help-cmd-viewer-left = one column left
help-cmd-viewer-right = one column right
help-cmd-pane-search = search by name/content (Alt+F7)
help-cmd-pane-compare-dirs = compare the two panes and open the diff pane
help-cmd-pane-compare-files = compare TWO files with the program in `[ui] diff`
help-cmd-pane-sync-dirs = plan a one-way synchronisation from this pane to the other
help-cmd-pane-copy-path = copy the path of the selection to the clipboard
help-cmd-pane-edit-path = edit the pane's path
search-title = Search
search-name = Name
search-content = Content
search-exclude = Skip folders
search-min-size = Minimum size
search-max-size = Maximum size
search-days = Changed in the last
search-encoding = Encoding
search-name-hint = part of the name, or a glob like *.jpg
search-content-hint = text inside the file
search-exclude-hint = e.g. node_modules, .git
search-min-size-hint = e.g. 500K, 10M, 1.5G
search-max-size-hint = e.g. 500K, 10M, 1.5G
search-days-hint = days, e.g. 7
search-encoding-hint = automatic (or latin1, cp1252…)
search-in = Search in
search-kinds-any = anything
search-kinds-files = files
search-kinds-dirs = folders
search-hint = [tab] field · [enter] search · [esc] cancel
# The toggle labels for the WINDOW: no key name and no state inside the text —
# there the state is the checkbox itself.
search-toggle-regex = regular expressions
search-toggle-case = match case
search-toggle-whole-word = whole word
search-toggle-recursive = search subfolders
search-toggle-kinds = looking for
# What the results header shows as the query when the search is filters ONLY:
# "everything over a gigabyte" has no pattern to show.
search-query-filters-only = (filters only)
search-empty = enter a name, some content, or a filter
search-bad-field = that field cannot be read — fix it or clear it
search-status-running = search: { $n } found (searching…)
search-status-done = search: { $n } found
search-status-truncated = search: { $n } found (there are more; narrow it down)
search-status-cancelled = search: { $n } found (cancelled)
search-status-failed = search failed: { $error }
# Search results opened as a listing (2026-10-10-search-b-listing).
results-tab-title = 🔍 { $query } ({ $n })
results-location = search “{ $query }” in { $root }
results-already-there = some of these files are already in that folder
results-not-a-location = search results are not a folder: choose a folder as the destination
# The search panel (2026-10-09-search-panel): searches as you type, results
# grouped by folder and file with their matching lines.
search-panel-title = Search
search-panel-idle = Type a name or some text to search
search-panel-unreadable = { $field } cannot be read
# The counts are TWO ids each (see `modal-chmod-one`): string args never match
# a plural selector, so the code picks `-one` or the plain one.
search-panel-files-one = 1 file
search-panel-files = { $n } files
search-panel-folders-one = 1 folder
search-panel-folders = { $n } folders
search-panel-running = { $files } in { $folders } · searching…
search-panel-done = { $files } in { $folders }
search-panel-truncated = stopped at { $n } results
search-panel-cancelled = { $files } · stopped
search-panel-failed = search failed: { $error }
search-panel-more = +{ $n } more
search-panel-filters = filters ({ $n })
search-panel-root = in { $root }
search-panel-reroot = Search here
# Open as listing (F9 in the panel, a button in the window): the panel's
# files become a results tab.
search-panel-open-listing = Open as listing
search-panel-nothing-to-list = nothing to open as a listing: the search shows no files
# The viewer opened at a search result's line.
viewer-lines-from = lines from { $n }
viewer-target-past-cap = the line is past what the viewer reads

# --- Directory comparison (2026-08-11-directory-comparison.md, `Shift+F2`) ---
# The diff pane. Every row says WHAT was decided, WHICH criterion decided it
# and HOW MUCH that criterion is worth, and each of the three is a word here
# rather than a colour: spec §17 wants a textual cue, and `same/probable`
# versus `same/certain` is precisely the pair a colour-blind reader must not
# lose.
compare-title = Compare
sync-title = synchronise
sync-mode-update = update
sync-mode-mirror = mirror
gui-sync-mode-update = UPDATE: nothing is deleted at the destination
gui-sync-mode-mirror = MIRROR: what is not in the source is DELETED at the destination
host-sync-read-only = this window can only READ the plan for now · ↑↓ move · Esc close
host-sync-already = there is already a plan open or on its way
sync-hint-applying = Esc asks to cancel · Esc again closes and gives up the report
msg-sync-cancelled-late = the sync had already started: it was asked to stop
msg-sync-closed-midway = closed while writing: the destination may be half done and its report is gone
msg-sync-apply-unknown = unknown whether it started: the connection failed AFTER the request, so the destination may be being written. Check the task board before applying again
compare-header-left = left
compare-header-right = right
compare-empty = no rows yet
# Rows DID arrive, every category is switched off. Saying "no rows yet" there
# is a lie the filter line's own counts contradict — and the reader's next
# move (wait, or press 1-5) depends on which of the two it is.
compare-all-filtered = every category is hidden — 1-5 brings them back
compare-hint = tab side · 1-5 filter · ins mark · s sync · m mirror · enter go · esc close
# The GUI's OWN key line, and the only compare id that is not shared. It is
# shorter because the GUI's diff pane is smaller: marking rows exists to seed a
# synchronisation plan, and that surface (#161) is not built here yet. A key
# line that promised `s sync` in a frontend that cannot sync would be a
# documented dead shortcut — this repository has shipped one already.
gui-compare-hint = tab side · 1-5 filter · ins mark · s sync · m mirror · enter go · esc close
gui-compare-marked = marked
compare-active-side = acting on: { $side }
compare-status-running = compare: { $n } rows (comparing…)
compare-status-done = compare: { $n } rows
compare-status-unknown = compare: { $n } rows arrived, and nothing said whether that was all of them
# The row stream ended with FEWER rows than the task counted: a notification
# batch was dropped between the daemon and here. Saying "done" would be a lie
# about completeness, which on a comparison is the whole answer.
compare-status-incomplete = compare: { $n } of { $total } rows (some were lost in transit)
compare-status-cancelled = compare: { $n } rows (cancelled)
compare-status-failed = compare failed: { $error }
# Refused locally, before a round trip: the daemon answers `-32602` for it too,
# but the reader deserves the sentence without the wait.
compare-same-path = both panes are on the same directory — there is nothing to compare
compare-no-target = that row has nothing on the { $side } side
compare-side-left = left
compare-side-right = right
compare-side-unknown = an unknown side
compare-verdict-same = same
compare-paired-under = the two names are spelled differently and match anyway
compare-paired-under-singleton = WARNING: these two names may be different files that Unicode calls equal
compare-paired-under-full-fold = WARNING: these two names may be different files that this filesystem folds into one
compare-verdict-different = different
compare-verdict-only-left = only on the left
compare-verdict-only-right = only on the right
compare-verdict-type-mismatch = different kind
compare-verdict-ambiguous = ambiguous
compare-verdict-error = error
compare-verdict-unknown = verdict this version does not know
compare-confidence-certain = certain
compare-confidence-probable = probable
# NOT a failure: an archive with no trustworthy date, an object store whose
# ETag is a hash only sometimes. An honest provider, and the reason the
# confidence vocabulary exists.
compare-confidence-unknown = cannot be sure
compare-confidence-unrecognised = confidence this version does not know
compare-criterion-presence = presence
compare-criterion-kind = kind
compare-criterion-link-target = link target
compare-criterion-size = size
compare-criterion-mtime = date
compare-criterion-hash = content hash
compare-criterion-unknown = criterion this version does not know
compare-reason-case-fold = two names on one side differ only in case
compare-reason-normalization = two names on one side differ only in Unicode normalization
compare-reason-unreadable = the directory could not be listed, or an entry could not be inspected
compare-reason-dir-too-large = the directory is over the entry limit
compare-reason-read-failed = a read failed while hashing
compare-reason-unknown = reason this version does not know
compare-filter-same = same
compare-filter-different = different
compare-filter-only-left = only left
compare-filter-only-right = only right
compare-filter-problems = problems

# --- Directory synchronisation (2026-08-11-directory-sync.md) ---
# The approval dialog's vocabulary. The rule every string here obeys: a step's
# `reversal` column says how it WOULD come back, and only the destination's
# trash says whether it will. A copy onto a destination with no trash is sent
# as `delete` and the undo skips it — so nothing here promises a step comes
# back without saying which destination that is true of.
sync-step-create-dir = create directory
sync-step-copy = copy
sync-step-overwrite = overwrite
sync-step-delete-tree = delete
sync-step-skip = leave alone
sync-step-unknown = step this version does not know
# Neutral on PURPOSE: on an overwrite the undo brings the old file back, on a
# copy it removes the new one. "Puts it back" reads as the first in both.
sync-undo-reverts = the undo reverses it
sync-undo-left-behind = undo leaves it there
sync-undo-irreversible = cannot be undone
sync-undo-nothing = nothing to undo
sync-undo-unclear = this version cannot say
sync-reason-ambiguous-source = two names on the source collapse into one — neither is copied
sync-reason-unknown-confidence = the provider could not tell the two sides apart
sync-reason-unreadable = it could not be read, so the plan leaves it alone
# Covers BOTH "there is no trash" and "there is one that cannot say where it
# put things" (macOS, Windows): the wire token does not separate them, so this
# sentence must not claim either.
sync-reason-no-trash-on-target = the destination cannot give this back: it has no trash, or one that does not say where it puts things
sync-reason-non-injective-pairing = the two names may be different files that Unicode calls equal — the plan does not touch this pair
sync-reason-unknown = reason this version does not know
sync-blocker-ambiguous-dest = two names on the destination collapse into one — writing there could hit the wrong file
sync-blocker-overlap-detected = the two roots are the same tree
sync-blocker-dest-read-only = the destination does not take writes
sync-blocker-dir-too-large = a directory on the destination is over the entry limit
sync-blocker-type-mismatch-dir = a directory on one side is a file on the other
sync-blocker-unknown = blocker this version does not know
# The headline: what the undo would give back if this plan ran. "Can be
# undone" is a statement about the PLAN, never a guarantee per entry — an
# entry the trash cannot name, or a path that changed in the meantime, is
# named in the undo report instead of being touched.
space-warning = { $size } to write and { $free } free at the destination
# #164: this destination cannot open a confined root, so a write reaches its
# place by resolving a path. Someone who can drop a symlink inside the
# destination between this prompt and the write can send it elsewhere. Said,
# never refused: refusing would strand every destination that cannot offer the
# defence, which costs far more than the race it avoids.
confine-warning = this destination cannot confine writes: a symlink placed inside it could send this somewhere else
sync-outlook-full = you can undo all of this afterwards, except anything that changes in the meantime
sync-outlook-partial = some of this can be undone afterwards, and some cannot
sync-outlook-nothing = nothing here can be undone by norte
sync-outlook-unclear = this version cannot tell whether any of this can be undone
# Which destination this is. Same outlook, very different news: in the first
# the file is sitting in the system trash, in the second it is gone.
sync-trash-restorable = the destination's trash names what it buries, so the undo can find it again
sync-trash-opaque = the destination's trash does not say where it puts things: what this replaces is recoverable by hand from the system trash, but not by norte
sync-trash-absent = the destination has no trash: what this replaces or deletes is not kept anywhere
sync-trash-unknown = this version does not know what kind of trash the destination has
sync-summary-irreversible = { $n } steps are irreversible: nothing brings them back
sync-summary-actions = { $copy } to copy · { $overwrite } to overwrite · { $createdir } directories to create · { $deletetree } to delete · { $skip } left alone
sync-summary-bytes = { $bytes } to write
# `bytes` is a LOWER BOUND, never a total: a listing on file:// gives no sizes
# at all, so a confident number is the normal way to lie here.
sync-summary-bytes-partial = { $bytes } to write, plus { $n } files whose size the provider did not give
# A directory that would not list is ONE entry here, and everything inside it
# is unseen — hence "and whatever is inside them".
sync-summary-unreadable = { $n } entries could not be read: neither they nor anything inside them is covered by this plan
# The steps that arrived do not add up to what the plan closed with.
sync-summary-mismatch = { $received } steps arrived and the plan says { $n }: this plan cannot be approved
sync-summary-unnameable = { $n } steps are of a kind this version cannot show: this plan cannot be approved
sync-summary-malformed = { $n } steps contradict themselves: this plan cannot be approved
sync-summary-duplicate-ids = { $n } steps carry an id that does not advance past an earlier one: this plan cannot be approved
sync-summary-list-truncated = the list shows the first { $shown } steps; { $hidden } more are counted but not listed
# The classes add up and a number the dialog leads with does not.
sync-summary-contradictory = the plan's own totals do not match the steps it sent: this plan cannot be approved
# Blockers are never filtered by the selection, so this is about the whole
# comparison and not about what is on screen.
sync-summary-blocked = { $n } blockers stop this plan — anywhere in the two trees, not only in what you selected
# One question per outlook, saying exactly what the summary said: a headline
# that reads "some of this can be undone" over a confirmation that reads "none
# of it can" teaches the reader to skip both.
sync-confirm-delete = { $n } trees will be deleted from the destination. They go to the trash and can be restored. A tree is re-checked at the directory itself, not inside it: something added deeper since you approved will not stop the deletion. Continue?
sync-confirm-delete-final = { $n } trees will be deleted from the destination and CANNOT be restored afterwards. A tree is re-checked at the directory itself, not inside it: something added deeper since you approved will not stop the deletion. Continue?
sync-confirm-delete-partial = { $n } trees will be deleted from the destination, and { $steps } steps of this plan cannot be undone afterwards. A tree is re-checked at the directory itself, not inside it: something added deeper since you approved will not stop the deletion. Continue?
sync-confirm-delete-unclear = { $n } trees will be deleted from the destination, and this version cannot tell whether they could be restored. A tree is re-checked at the directory itself, not inside it: something added deeper since you approved will not stop the deletion. Continue?
sync-confirm-no-way-back = { $n } steps will change the destination and none of them can be undone afterwards. Continue?
sync-confirm-partial = { $n } steps of this plan cannot be undone afterwards. Continue?
sync-confirm-unclear = this version cannot tell whether these { $n } changes can be undone afterwards. Continue?
# Heading of the list of failures, and the SAME string names that list to a
# screen reader: one sentence, both surfaces. Its own name and never the step
# list's — the two sit one above the other, and a reader who lands in the
# wrong one reads "applied" where it says "failed".
sync-failures-title = steps that failed
# `sync.report` lists at most 256 failures and counts them all, so a run with
# more says so rather than letting the list read as the total.
sync-failures-more = … and { $n } more
# Why ONE step of an applied plan did not happen (`sync.report`). Shared by
# every frontend: the CLI prints them after the run, the GUI lists them under
# the plan.
sync-cause-conflict = the destination changed since the plan was made
sync-cause-denied = permission denied
sync-cause-illegal-name = the name is not legal on the destination
sync-cause-io = read or write failed
sync-cause-unknown = unrecognised failure
# The sync PANE (Ctrl+Y, or `s`/`m` inside the diff pane). Its keys are fixed,
# like the diff pane's, so the hint line is the only place they are written.
# A mode this build cannot name. It must NOT fall back to "update": saying "this
# does not delete" about a mode we cannot name asserts the SAFE half of what a
# human is approving.
sync-mode-unknown = mode this version does not know
sync-header-step = step
sync-header-path = path
sync-header-size = size
sync-planning = planning… { $n } steps so far
sync-empty = this plan has no steps: the two trees already agree
sync-status-cancelled = cancelled — { $n } steps had arrived, and there is no plan to approve
sync-status-failed = the plan failed: { $error }
sync-status-ready = { $n } steps · press a to approve
sync-status-not-approvable = { $n } steps · this plan cannot be approved
sync-status-applying = applying…
sync-status-applied = { $done } steps applied, { $failed } failed
sync-status-applied-undoable = { $done } steps applied, { $failed } failed · undo it with the undo command
sync-status-applied-not-undoable = { $done } steps applied, { $failed } failed · nothing was journalled, so there is nothing to undo
# The same report, when the run did NOT finish on its own. The counts alone
# would read as a completed sync, and the word that says otherwise must not be
# left to colour.
sync-orphan-report = the synchronisation finished with no panel open: { $done } steps applied, { $failed } failed · undo it with the undo command
sync-status-applied-cut-undoable = cancelled after applying { $done } steps ({ $failed } failed); the rest was not applied · undo it with the undo command
sync-status-applied-cut-not-undoable = cancelled after applying { $done } steps ({ $failed } failed); the rest was not applied · nothing was journalled, so there is nothing to undo
# And when it died: the error AND the counts, because a mirror that deleted
# forty trees and then failed is the last place to hide how much it wrote.
sync-status-applied-failed-undoable = it failed after applying { $done } steps ({ $failed } failed): { $error } · undo it with the undo command
sync-status-applied-failed-not-undoable = it failed after applying { $done } steps ({ $failed } failed): { $error } · nothing was journalled, so there is nothing to undo
sync-hint = ↑↓ move · a approve · Esc close
sync-hint-done = ↑↓ move · Esc close
sync-hint-confirm = y confirm · any other key cancels
# The destination spells this entry differently from the source (#152): the
# write lands on the destination's spelling, and both are shown so nobody
# reads a normalisation difference as a second file.
sync-dest-spelling = destination: { $path }
# A step's path hangs off the destination root, not the source one.
sync-anchor-dest = (destination)
sync-anchor-either = (which side is not recorded)
# A whole-tree blocker (a read-only destination) names the ROOT, which
# `rel_display` alone paints as an empty string — this is what a pane says
# there instead, so it does not read as an empty row (#193).
sync-rel-root = the whole tree
# An NFC/NFD pair (or any other byte-different, glyph-identical spelling) is
# valid UTF-8 on both sides, so neither half is masked as hostile — this is
# what explains the arrow instead (#192).
sync-dest-twin = (same on screen, different bytes)
compare-marked = { $n } marked
msg-sync-needs-daemon = synchronising needs the daemon (--daemon): it has to be journalled
msg-journal-squatted = your journal has been held by another process for minutes and no daemon is listening: nothing is being recorded
status-journal-squatted = ⛔ someone is holding your journal — nothing recorded
status-no-journal = NOT journalled: this session cannot be undone
status-journal-refused = journal UNREADABLE: this session refuses to change your files
status-session-detached = session not saved
msg-journal-busy = this session is NOT recorded in the journal: another norte process holds it (a daemon, or another window)
msg-journal-refused = this session REFUSES to change anything: its journal could not be opened ({ $motivo }). Nothing would be recorded and nothing could be undone. Repair what the reason names — the directory or the file — and try again
msg-journal-recovered = journalling resumes from your NEXT operation; one already running keeps the answer it started with
msg-sync-too-many-marks = { $n } marks is over the { $max } this request takes: mark fewer, or mark a directory that holds them
msg-sync-cannot-approve = this plan cannot be approved as it stands
msg-sync-mark-outside-roots = a marked row is in neither of the two directories: re-run the comparison
msg-sync-mark-is-the-root = a marked row is one of the two directories itself, which would mean the whole tree: mark what is inside it
err-overlapping-roots = the two directories overlap
err-overlapping-roots-same = source and destination are the same directory
err-overlapping-roots-source-inside = the source is inside the destination
err-overlapping-roots-dest-inside = the destination is inside the source
reason-needs-daemon = needs the daemon (--daemon)
reason-needs-desktop = needs a desktop: there is nowhere here to open a window
reason-inside-archive = inside an archive: go up with .. to its folder
reason-not-on-this-disk = not a folder on this disk
msg-context-stale = that row changed since the menu opened: nothing done
msg-bar-cannot-quote = norte cannot quote this name safely for { $shell }: type it

on-yes = on
on-no = off

# --- GUI (GUI-e T1) — banners, states, modals, task strip ---
gui-banner-keymap-error = keymap: { $error }
gui-banner-config-invalid = invalid configuration: { $error }
gui-banner-op-rejected = operation rejected: { $error }
gui-banner-viewer-error = viewer { $name }: { $error }
gui-banner-error = error: { $error }
gui-loading = loading…
gui-dir-empty = (empty directory)
gui-tasks-empty = (no tasks)
gui-viewer-opening = opening viewer…
gui-viewer-image-unreadable = unreadable image
gui-a11y-pane-left = left pane
gui-a11y-pane-right = right pane
gui-a11y-tasks = tasks in progress
# Name of the diff pane's row list (#158). It goes on a WRAPPER around the
# virtualised list, never on the list itself: its id feeds scrolling and
# measurement.
gui-a11y-compare-rows = comparison rows
# Name of the sync pane's step list (#161). Same wrapper rule as the diff
# pane's, and a name of its own: the pane's frame is already announced as
# "synchronise", and giving the list the same words says nothing about which
# of the two the reader is inside.
gui-a11y-sync-steps = plan steps
# Name of the sync pane's second question, the one that is answered before
# anything is written. It names the question so a reader who lands on it knows
# what the `y` answers.
gui-a11y-sync-confirm = confirm the plan
# Spoken prefix for a name the sanitiser had to alter (spec §6). A WORD and
# not the `⚠` badge: at the default symbol verbosity of NVDA and Orca a lone
# U+26A0 is not spoken at all, and under an active name reinterpretation (#57)
# the masked form carries no U+FFFD either — it is clean, legible text that
# differs from the bytes on disk, so the badge is its only marker.
gui-a11y-hostile-name = altered name
# The visible badge next to a name that does not paint as it really is
# (bidi overrides, controls, undecodable bytes). It is TEXT and not a bare
# symbol on purpose: the symbol alone is a mystery the first time, and this
# marker is the only warning the reader gets before acting on that name.
hostile-name = ⚠ altered name
# What the graphical window paints where a list has nothing in it. They are
# separate messages because they answer different questions: a directory
# with no entries, and a filter that matched none.
listing-empty = empty
# What the provider skipped is `status-archive-skipped`, shared by both
# frontends (`norte_frontend::notes::skipped`). A second wording lived here,
# without the ⚠ that makes it read as a warning, and it was the one the window
# painted: two keys for one fact is how two surfaces end up saying different
# things about the same thing.

gui-menu-acts-on = acts on { $target }
gui-menu-target-marks = { $n } marked items
gui-menu-entry-disabled = { $label } — { $reason }
gui-menu-hint = ↑/↓ move   Enter run   Esc close
gui-menu-open = Open
gui-menu-view = View
gui-menu-copy = Copy to the other pane
gui-menu-move = Move to the other pane
gui-menu-rename-ai = Rename with AI (whole folder)…
gui-menu-delete = Delete
gui-menu-copy-path = Copy path
gui-menu-copied = { $n } path(s) copied to the clipboard

# --- Why a command cannot run (H3d) — SHARED by both frontends: the GUI
# dims a context-menu entry and the TUI dims a help row with the same
# wording, from `norte_frontend::availability::reason_key`. No `gui-` prefix
# on purpose. `reason-unavailable` is the fallback for a `Reason` variant
# added after this catalogue (the enum is `#[non_exhaustive]`).
reason-read-only = read-only backend
reason-wrong-target = does not apply to this selection
reason-answered-by-overlay = the open overlay answers this key itself
# H3f/4.4: a row of the VIEWER screen, read from a help page with no viewer
# open. It is not "this frontend does not do it" — it does — and it is not
# about the selection either: the key belongs to another screen.
reason-viewer-only = only while the viewer is open
reason-unsupported = the backend does not support it
reason-plugin-inactive = the plugin is disabled or unapproved
reason-policy-denied = the policy denies it
reason-connection-degraded = degraded connection
reason-unavailable = unavailable right now
gui-modal-rename-title = Rename
gui-modal-rename-from = current: { $name }
gui-modal-rename-to = new: { $name }
gui-modal-rename-footer = Enter rename   Esc cancel
gui-menu-rename = Rename…
## Context menu
ctx-open = Open
ctx-open-here = Open
ctx-open-in-other = Open in the other pane
ctx-open-in-new-tab = Open in a new tab
ctx-copy-path = Copy path
ctx-add-favorite = Add to favorites…
ctx-remove-favorite = Remove from favorites
ctx-toggle-fold = Fold / unfold
ctx-sort-by-column = Sort by this column
ctx-hide-column = Hide this column
ctx-section-archive = Archive
ctx-section-directory = Folder
ctx-section-selection = Selection
ctx-section-more = More
ctx-section-folder = New
ctx-section-view = View
ctx-section-marks = Marks
ctx-section-ai = AI
ctx-section-connection = Connection
ctx-acts-on-dir = in { $dir }
ctx-acts-on-column = column { $column }
gui-modal-copy-title = Copy { $n } item(s) → { $to }
gui-modal-move-title = Move { $n } item(s) → { $to }
gui-modal-delete-title = Delete { $n } item(s)
gui-modal-mode-trash = TRASH
gui-modal-mode-permanent = PERMANENT
gui-modal-conflict-title = Conflict: { $conflict }
gui-modal-more = … and { $n } more
gui-modal-footer-transfer = y confirm   n/Esc cancel
gui-modal-footer-delete = y confirm   p toggle permanent   n/Esc cancel
gui-modal-footer-conflict = o overwrite   s skip   c/Esc cancel
gui-task-kind-copy = copy
gui-task-kind-move = move
gui-task-kind-delete = delete
gui-task-kind-mkdir = mkdir
gui-task-kind-create = create
gui-task-kind-undo = undo
gui-task-kind-search = search
gui-task-kind-index = index
gui-task-kind-embed = embed
gui-task-kind-rename-batch = rename
gui-task-kind-unknown = task
gui-task-kind-compare = compare
gui-task-kind-dir-size = size
gui-task-kind-dir-usage = disk map
gui-task-kind-checksum = sums
gui-task-kind-set-mode = permissions
gui-task-kind-pack = pack
gui-task-kind-test-archive = test
gui-task-kind-split = split
gui-task-kind-combine = combine
gui-task-kind-sync-plan = plan
gui-task-kind-sync = sync
gui-task-kind-ai-run = assistant
gui-task-kind-ai-command = assistant command
# It was launched by ANOTHER client of the same session. It is painted the
# same and cancelled the same — it is the same session — but the board says
# so: an operation you did not ask for, and indistinguishable from your own,
# is a surprise.
gui-task-foreign = not yours
gui-task-state-pending = pending
gui-task-state-running = running
gui-task-state-paused = paused
gui-task-state-done = done
gui-task-state-cancelled = cancelled
gui-task-state-failed = failed
gui-task-state-unknown = ?
cli-gc-result = swept { $n } orphaned partials under { $dir }
cli-gc-remote-unsupported = `norte gc` does not work with --daemon yet (use embedded mode)
cli-ai-rename-plan = Proposed renames (review before applying):
cli-ai-rename-empty = the model proposed no renames
cli-ai-rename-unjournalled = these renames will NOT be recorded in the journal, so they cannot be undone
cli-ai-rename-confirm = Apply these renames? [y/N]
cli-ai-rename-abort = aborted; nothing was renamed
cli-ai-rename-done = renamed { $n } file(s)
cli-ai-rename-invalid = the model's plan is not valid (a name is not a legal file name); nothing was renamed
cli-ai-rename-collisions = the plan cannot be applied as it stands; nothing was renamed:
cli-ai-rename-stale = the directory changed while you read the plan; nothing was renamed, run it again
gui-modal-quit-title = Quit with { $tasks } task(s) running and { $marks } mark(s)?
gui-modal-quit-title-empty = Quit norte?
gui-modal-footer-quit = y confirm   n/Esc cancel
gui-modal-footer-volumes = y/Enter open   n/Esc cancel   ↓↑ move   Tab toggle all
gui-banner-theme-io = theme { $spec }: { $error }
gui-banner-theme-parse = theme { $spec }: { $detail }
gui-banner-config-io = configuration { $path }: { $error }
gui-banner-config-parse = configuration { $path }: { $detail }
gui-banner-effects-key-skipped = theme effects: skipped { $key }
gui-banner-font-unknown = font { $family } not found; using the default

# --- Dialog footer hints (H1 T3, closes #24) — generated: supported
# dialog.* commands × the effective dialog keymap × these labels. NEVER a
# hand-written footer string again: a rebind can't desync it.
help-cmd-pane = index ↔ text
help-cmd-page-up = scroll up
help-cmd-page-down = scroll down
dialog-cmd-confirm = confirm
dialog-cmd-cancel = cancel
dialog-cmd-approve = approve
dialog-cmd-deny = deny
dialog-cmd-overwrite = overwrite
dialog-cmd-skip = skip
dialog-cmd-rename = rename
dialog-cmd-newer = keep newer
dialog-cmd-up = up
dialog-cmd-down = down
dialog-cmd-page-up = pg up
dialog-cmd-page-down = pg dn
dialog-cmd-top = home
dialog-cmd-bottom = end
dialog-cmd-section-prev = previous section
dialog-cmd-section-next = next section
dialog-cmd-add = add
dialog-cmd-toggle-enabled = toggle
dialog-cmd-remove = remove
dialog-cmd-confirm-other = other panel
dialog-cmd-clear = clear
dialog-cmd-move-up = move up
dialog-cmd-move-down = move down
dialog-cmd-sort = sort by
dialog-cmd-cycle-format = format
dialog-cmd-pane = other pane
dialog-cmd-back = back
dialog-cmd-filter = filter

# --- norte doctor (H2): read-only diagnostics over config layers,
# keymaps, plugins and connections.
cli-doctor-title = norte doctor — read-only diagnostics
cli-doctor-section-config = -- config --
cli-doctor-section-keymap = -- keymap --
cli-doctor-section-plugins = -- plugins --
cli-doctor-section-connections = -- connections --
cli-doctor-ok = OK
cli-doctor-warn = WARN
cli-doctor-error = ERROR
cli-doctor-footer-keymap-approx = note: an "unknown command" warning is an approximation against the three bundled presets' own bindings for that screen — a frontend-specific command with no default binding anywhere is invisible to this check.
cli-doctor-footer-connections-not-probed = note: keyring/age are not probed (side-effect-free diagnostics only) — only the presence of the env-var fallback is checked; use `norte connect` to test a connection for real.
# S3 (shell-integration): whether the wrapper is EVAL'd in the caller's rc
# file cannot be seen from a child process — same honesty limit as the two
# footers above — so this names the instruction instead of a pass/fail.
cli-doctor-footer-shell-init = cd-on-quit: run `eval "$(norte shell-init bash)"` (or zsh/fish) from your shell's rc file
# Waiting indicator (#323). Verbs, not nouns: the line answers "what is it
# doing", and it is only ever shown next to a spinner that is actually moving.
busy-connecting = connecting…
busy-listing = listing…
busy-opening = opening…
busy-cancel = Esc cancels
cli-paths-missing = (not there)
cli-paths-footer = note: nothing here is created by asking — a path marked "(not there)" is simply not in use yet. Layers are listed in ascending precedence: the last one wins. `norte doctor` says whether what IS there is valid.
cli-doctor-detail-connections-parse = connections.toml does not parse (fix or remove it)
cli-doctor-detail-connections-none = no connections.toml, or no connections configured
cli-doctor-detail-conn-secret-env-empty = { $detail } is set but EMPTY: give it a real value or unset it (an empty secret cannot authenticate, and used to fall through to whatever credentials the environment offers)
cli-doctor-detail-conn-secret-env-not-utf8 = { $detail } is set to bytes that are not valid UTF-8, so the secret cannot be read at all: rewrite it, or store it in the keyring or in secrets.age
cli-doctor-detail-conn-secret-env-absent = { $detail } is not set; the keyring or secrets.age may still supply the secret — this is only a warning because it cannot be checked from here
cli-doctor-detail-conn-secret-prompt = { $detail } is not set, and the entry says secret = "prompt": norte will ask for it when the connection opens
cli-doctor-detail-conn-secret-prompt-inert = { $detail } says secret = "prompt", which does nothing with this auth method — it only applies to password and access-key
cli-doctor-detail-conn-rsa-allowed = { $detail } accepts an RSA key (allow_rsa): it signs through the RUSTSEC-2023-0071 path, an accepted risk (ADR 0150) — move to ed25519 as soon as the server allows it
cli-doctor-detail-conn-rsa-allowed-inert = { $detail } says allow_rsa = true, which does nothing here — it only applies to sftp with auth = "key"
cli-doctor-detail-connection-scheme-unserved = { $detail }: nothing serves that scheme — not the core, and no installed provider plugin declares it (a typo, or a plugin still to install)
cli-doctor-detail-plugin-digest-stale = { $id }: manifest capabilities changed since approval; re-approval required
cli-doctor-detail-plugin-wit-mismatch = { $detail }: built against a WIT package this norte does not serve — rebuild the plugin against the current WIT, then approve it again
cli-doctor-detail-plugin-help-truncated = { $id }: its help.md is over the size limit and is served cut short
cli-doctor-detail-plugin-help-lossy = { $id }: its help.md has bytes that do not decode; they render as replacement characters
cli-doctor-detail-plugin-help-empty = { $id }: it announces a help.md that serves nothing: empty, unreadable, or a symlink pointing outside the plugin's own directory
cli-doctor-detail-plugin-help-bad-header = { $id }: its help.md opens a +++ header that does not parse; the whole header is ignored and its text is read as prose
cli-doctor-detail-plugin-help-foreign-command = { $detail } — its help.md declares a command it does not own; that row is dropped
cli-doctor-detail-plugin-help-shadows-topic = { $id }: its id is also a built-in help page; the plugin page is not shown

# --- Settings registry (S2): curated GENERAL settings shown by the TUI
# overlay (S3) and the GUI view (S4). One name/desc pair per entry in
# `norte_frontend::settings::catalog()`.
setting-ui-theme-name = Theme
setting-ui-theme-desc = Color preset for the UI (or a path to a custom theme file, ADR 0020).
setting-ui-lang-name = Language
setting-ui-lang-desc = Interface language; applies at once. Leave unset to follow the system's locale. More languages: `locales/<tag>.ftl` in the config directory. For a single run, `--lang` and NORTE_LANG win over it.
setting-ui-font-name = UI font
setting-ui-font-desc = Font family for GUI chrome (window text, not the listing). Ignored by the TUI.
setting-ui-mono-font-name = Monospace font
setting-ui-mono-font-desc = Font family for listings and the file viewer. Ignored by the TUI.
setting-ui-font-size-name = Font size
setting-ui-font-size-desc = Base UI font size in pixels (8-32). Ignored by the TUI.
setting-ui-quick-search-name = Quick search mode
setting-ui-quick-search-desc = What `/` does: narrow the listing (filter) or move the cursor without changing it (jump).
setting-ui-reduce-motion-name = Reduce motion
setting-ui-reduce-motion-desc = Turn off animated effects (CRT flicker, cursor blink) for accessibility. GUI only.
setting-ui-panel-bar-name = Panel bar
setting-ui-panel-bar-desc = Whether the row of panel buttons stays pinned under the menu bar. On by default: the side panels were reachable by shortcut, by menu and by the palette, and all three require knowing the panel is there. Turning it off gives the row back — every panel still opens by its own key and from the menu. Ignored by the GUI.
setting-ui-menu-bar-name = Menu bar
setting-ui-menu-bar-desc = Whether the menu bar stays pinned to the top row. On by default: several commands are only reachable through the menu, and nothing on screen said it was there. Turning it off gives the row back — the menu still opens with its key. Ignored by the GUI.
setting-ui-mouse-name = Mouse
setting-ui-mouse-desc = Whether the TUI captures the mouse (click, wheel, drag to mark). While it is captured the terminal cannot select text with the mouse; hold Shift to select anyway, or turn this off. Ignored by the GUI.
setting-updates-check-name = Check for new releases
setting-updates-check-desc = Once a day at start, asks GitHub whether a newer norte exists and says so in the status bar. It installs nothing. Off by default: it is the only thing norte sends over the network without you asking. `norte update check` asks once, whatever this says. Takes effect on the next start.
setting-ui-alt-menu-name = Alt opens the menu
setting-ui-alt-menu-desc = Whether pressing and releasing Alt on its own opens the menu bar in the TUI. Needs a terminal with the kitty keyboard protocol (kitty, foot, WezTerm, Ghostty); tmux, xterm and GNOME Terminal cannot report a lone Alt. Off by default: in that mode the terminal sends keys, not text, so a letter typed with a dead key (é) or a symbol typed with AltGr (@, #) arrives as its base key. The GUI always has it.
setting-ui-parent-entry-name = Row to go up
setting-ui-parent-entry-desc = Whether every listing carries a `..` row at the top, which goes up to the parent directory. On by default: it is what a reader coming from any manager in the family expects. It is never an operand — with the cursor on it nothing is selected, so a copy or a delete has nothing to act on.
setting-ui-show-hidden-name = Show hidden at startup
setting-ui-show-hidden-desc = What norte opens with: whether names starting with a dot are visible from the first listing. The key that toggles them changes the session and writes nothing, so this is where the default is decided.
setting-ui-editor-name = Editor
setting-ui-editor-desc = The program the edit key opens, as a command line with the field codes of `openers.toml`: `%f` the file, `%d` the pane's directory. Example: `zed %f`. Empty = the one in `$VISUAL`, in `$EDITOR`, or the POSIX fallback. Not read from the project layer: it names a program to execute.
setting-ui-editor-detached-name = The editor opens a window
setting-ui-editor-detached-desc = Whether that editor opens a window of its own instead of taking over the terminal. A terminal editor needs norte to step aside and wait for it; a windowed one hands control straight back, and waiting for it would leave the terminal blank until you close something on another screen.
setting-ui-diff-name = Compare files
setting-ui-diff-desc = The program that compares TWO files, as a command line with the field codes of `openers.toml`: `%F` is both files, `%d` the pane's directory. Example: `meld %F`. Empty = `diff -u`, whose output stays on screen until you press a key. Not read from the project layer: it names a program to execute.
setting-ui-diff-detached-name = The comparison tool opens a window
setting-ui-diff-detached-desc = Whether that comparison tool opens a window of its own (Meld, Kompare) instead of taking over the terminal. Same deal as the editor, for the same reason.
setting-ui-terminal-name = External terminal
setting-ui-terminal-desc = The emulator "Terminal here" opens, as a command line with the field codes of `openers.toml`: `%d` is the pane's directory. Examples: `foot -D %d`, `open -a iTerm %d`, `wt -d .` (the terminal starts in the pane's folder; Windows Terminal splits `%d` at a `;`). Empty = `$TERMINAL`, then the desktop's own and a list of known emulators. When set, it is the only one tried. Not read from the project layer: it names a program to execute.
setting-ui-confirm-quit-name = Confirm before quitting
setting-ui-confirm-quit-desc = When quitting asks for confirmation: only with pending work (auto), always, or never. An emergency-exit shortcut, where bound (e.g. the TUI's Ctrl+C), always bypasses this.
setting-ui-command-bar-name = Command bar
setting-ui-command-bar-desc = Whether the command line stays under the panels. Each order you type there runs in the terminal panel, in the folder of the focused pane, as a new entry that stays open with its output. The command-line key calls it up even when this is off.
setting-ui-key-bar-name = Key bar
setting-ui-key-bar-desc = Terminal only. Whether the row of function keys (F1–F10 and what each does on the current screen) stays pinned at the bottom. It is read from the keymap, so rebinding a key changes its label, and clicking a cell runs the command. The window has none: its commands live in the menu and the palette.
setting-ui-panel-bar-style-name = Panel bar labels
setting-ui-panel-bar-style-desc = How the panel bar names its buttons: the panel's name with its access letter underlined (names), or the letter alone (letters). Names fall back to letters on their own when the row is narrower than sixty cells. The terminal's column (position left) draws icons: Unicode symbols with names or icons, Nerd Font glyphs with nerd, and the letter with letters.
setting-ui-panel-bar-position-name = Panel bar position
setting-ui-panel-bar-position-desc = Where the panel bar sits: a row under the menu (top) or a column on the left edge (left). With auto, each interface picks its own: top in the terminal, which is short on width, and left in the window, which is short on height.
setting-ui-titlebar-name = Title bar
setting-ui-titlebar-desc = Who draws the window's title bar: the desktop (native) or norte (custom), which uses the menu bar as the title bar, with minimize, maximize and close, as VS Code does. Applies the next time the window opens. The terminal has no title bar.
setting-ui-status-items-name = Status bar items
setting-ui-status-items-desc = What the right half of the status bar shows, in order: position (cursor position), marks (what is marked), sort (the order), encoding (how names are read), tasks (running tasks) and notices (unread notices). Those that do not fit give way by importance; the messages and warnings on the left are not configurable.
setting-ui-pane-footer-name = Pane footer
setting-ui-pane-footer-desc = Whether every listing carries a footer with its counts (directories, files, bytes), what is marked, and the free space of the volume the directory lives on.
setting-ui-row-stripes-name = Striped rows
setting-ui-row-stripes-desc = Paint the odd rows of a listing on a band of their own, so a wide row is easy to follow from its name to its date. The colour is the theme's; the cursor, a marked row and the pointer are painted over the band.
setting-ui-copy-on-select-name = Copy on select
setting-ui-copy-on-select-desc = In the window, text you select with the mouse in the assistant or terminal panel goes to the clipboard when you let go of the button, as in a terminal emulator. In the terminal frontend, selection belongs to the terminal norte runs in.
setting-ui-date-format-name = Date format
setting-ui-date-format-desc = How the modified column prints a date when the columns setting does not fix one: the time today, day and time this year, the date before that (smart); how long ago (relative); or the full date and time (iso). All three print local time.
setting-ui-theme-light-name = Theme when the desktop is light
setting-ui-theme-light-desc = The theme the window paints when the desktop prefers a light colour scheme: a preset name or a path to a theme file, like `theme`. Empty paints `theme` in both schemes. The terminal ignores it.
setting-ui-theme-dark-name = Theme when the desktop is dark
setting-ui-theme-dark-desc = The theme the window paints when the desktop prefers a dark colour scheme. Empty paints `theme` in both schemes. The terminal ignores it.
splash-title = norte
splash-daemon-embedded = core in this process
splash-daemon-connected = connected to the daemon
splash-daemon-connecting = connecting…
splash-recent = Where you were
splash-popular = Where you go most
splash-bookmarks = Bookmarks
splash-profiles = Profiles
splash-hint = any key continues
splash-hint-home = a number opens its row · any other key continues
setting-ui-splash-name = Start screen
setting-ui-splash-desc = What the startup screen does: brief is a cover any key takes away, off shows none, and home stays until a key with recent and popular directories, bookmarks and profiles. The first-run wizard always wins over it.
setting-ui-processes-panel-name = Processes panel
setting-ui-processes-panel-desc = auto opens the panel when a task starts and closes it when the last one is gone; manual leaves it to the command and the panel bar. Opening or closing it by hand while a task runs wins until that task ends.
setting-ui-images-name = Images in the viewer
setting-ui-images-desc = auto paints an image with the terminal's own graphics when it has them, and falls back to coloured half-blocks from an approved image previewer otherwise; kitty and blocks force one of the two; off leaves the viewer showing the bytes. The window ignores this key.
setting-ui-dir-indicator-name = Slash on directories
setting-ui-dir-indicator-desc = The "/" in front of a directory: auto paints it only when the icon column is closed, because an icon already says what the row is; slash always, none never.
setting-ui-history-size-name = History size
setting-ui-history-size-desc = How many directories each panel remembers: the ones the history list shows and the steps "back" walks. Between 5 and 64; 64 is what the session keeps.
setting-ui-notice-seconds-name = Notice seconds
setting-ui-notice-seconds-desc = How long a notice stays on the status line before it moves to the notice ring and only a badge remains. 0 keeps it until the next key. Persistent banners (a degraded connection, a journal that cannot open) never expire: they are state, not notices.
setting-ui-dialog-buttons-name = Dialog buttons
setting-ui-dialog-buttons-desc = Whether a dialog's key line is painted as buttons you can click, each showing its key, instead of a plain line of keys.
setting-keymap-preset-name = Keymap preset
setting-keymap-preset-desc = Base key-binding preset (orthodox, vim, or cua). User/project layers can still rebind on top.
keymap-unavailable-not-built = { $command }: not built yet ({ $reason }, issue #{ $issue })
keymap-unavailable-not-here = { $command }: not available here
keymap-count-ignored = { $command } does not take a count ({ $count } ignored)
keymap-reason-archive-write = writing archives
keymap-reason-editor = built-in editor
keymap-reason-tree = directory tree panel
keymap-reason-tabs = panel tabs
keymap-reason-sort = sort commands
keymap-reason-task-walk = walking the task board
keymap-reason-properties = properties and directory size
keymap-reason-connections = connection management
# The SHORT form, for a surface whose ROW already names the command: the
# which-key panel (K3a) and the reference sheet (K3b, `norte help keys`
# included). Unlike `keymap-unavailable-*` — the sentence the status bar
# prints on a key that was pressed — it drops the command, but it keeps
# "not built yet": the CLI sheet writes to a pipe and cannot dim a row, and
# the bare reason would read as a description of what the key does.
# `#132` and not `issue #132`, unlike the long form: the which-key panel is
# the surface with no room, and the six extra characters pushed the NUMBER —
# the only actionable part — off the right edge of a 60-column panel. The
# clause already says "not built yet", so `#` needs no introduction.
keymap-short-not-built = not built yet ({ $reason }, #{ $issue })
keymap-short-not-here = not available here

# which-key overlay (K3a): the panel that lists what can follow a pending
# prefix.
whichkey-more-keys = more keys
# A row the panel had no room for is COUNTED, never silently dropped:
# a box that just ends implies the list ended with it.
whichkey-truncated = … { $shown }/{ $total }

# Shortcut editor (K3c): the Shortcuts screen, opened from Settings. It lists
# every bound key AND every runnable command nothing presses — the reference
# sheet above answers "what does this key do", an editor must also answer "how
# do I press X".
shortcuts-title = Shortcuts
shortcuts-hint = [↑/↓/pgup/pgdn] navigate · [enter] rebind · [ctrl+u] unbind · [esc] close
# Capture mode. Esc is what cancels it, so Esc is the one chord the editor
# cannot capture, and the reader is told rather than left pressing it. `mod+`
# is the other honesty: crossterm never delivers Cmd without the Kitty
# keyboard protocol, which norte does not enable, so a chord captured here is
# a Ctrl one on every platform (ADR 0043 decision 9).
shortcuts-capture-hint = press the new key · [esc] cancel
shortcuts-capture-note = esc cancels (so it cannot be bound here) · mod+ is ctrl in the terminal
shortcuts-confirm-hint = [enter] save · [backspace] another key · [esc] cancel
# A row for a command no key presses.
shortcuts-no-key = (no key)
# The verdict, shown BEFORE the confirmation. Only the first two can be
# confirmed at all; the rest are what the loader would reject, and refusing
# here is what stops a keymap.toml that reverts the whole map on reload.
shortcuts-verdict-free = free — nothing else uses it
shortcuts-verdict-replaces = replaces { $command }
shortcuts-verdict-replaces-unavailable = replaces { $command } ({ $reason })
shortcuts-verdict-prefix-clash = refused: { $chord } already uses it ({ $command })
shortcuts-verdict-sacred = refused: reserved for { $command }
shortcuts-verdict-digit = refused: this preset reads digits as repeat counts
shortcuts-verdict-empty = refused: no key captured
shortcuts-verdict-esc = refused: esc always cancels a pending sequence
shortcuts-verdict-unwritable = refused: { $chord } cannot be written to keymap.toml
# The door (`rebind_dry_run`) refused after the confirm. The load diagnostic
# is NOT quoted: it may embed text from a project layer that arrived with a
# cloned repository, and this goes to the status bar (#73).
shortcuts-refused-load = not saved: that binding would leave a keymap that does not load
shortcuts-refused-shadowed = not saved: { $command } keeps that key (a project keymap outranks yours)
shortcuts-refused-shadowed-unavailable = not saved: { $command } keeps that key ({ $reason }, a project keymap outranks yours)
# Unreachable while the editor is open (the same preset lookup built the maps
# it is showing), and worded rather than asserted away: rule 6 does not make
# exceptions for unreachable.
shortcuts-refused-preset = not saved: the active keymap preset is unknown
msg-shortcut-bound = { $chord } now runs { $command }
# The GUI's own unbind still matches byte-exactly and speaks about the FILE,
# never about what the key does now (#141: a `[global]` binding, a twin
# spelling, or another layer still binding the key each make "removed" true
# and useless). The TUI's unbind is worded from the rebuilt map instead —
# `msg-shortcut-unbound-cleared` below, or `msg-shortcut-bound` reused when the
# key now runs something else — and keeps this one only for its own no-op.
msg-shortcut-unbound = removed from your keymap.toml: { $chord } → { $command }
msg-shortcut-unbound-cleared = { $chord } does nothing now
msg-shortcut-nothing-to-unbind = nothing removed: nothing in that section of your keymap.toml matched that key
msg-shortcut-not-bindable = that key cannot be captured here
# K3c #141: a binding read from `[global]` merges into every screen, so
# `Screen::section` never names it and this editor must not write there from
# a row that names one screen — that write would change all three. The row
# says where it actually lives instead of silently doing nothing.
shortcuts-row-global = bound in [global]; edit keymap.toml to change it

# The GUI's own wording for the same screen (K3c c4). Two things differ from
# the terminal's and neither is cosmetic. It has a mouse, so the hint names
# click. And it CAN see Cmd/Super — gpui reports `platform`, crossterm never
# delivers it without the Kitty keyboard protocol norte does not enable — so
# a chord captured here may be one the terminal frontend can never press.
# That is not a refusal (it works in this window), so it is said on the row
# at capture time and again on the confirmation, rather than discovered
# months later in the TUI.
gui-shortcuts-hint = [↑/↓/pgup/pgdn/click] navigate · [enter] rebind · [ctrl+u] unbind · [esc] close
gui-shortcuts-capture-note = esc cancels (so it cannot be bound here) · ⌘ works in this window only
gui-shortcuts-cmd-note = ⌘ is not reachable in the terminal frontend
# The write landed but the keymap did not: this frontend watches no files, so
# a rebind reaches the keyboard only through the rebuild that follows the
# write, and that rebuild is all-or-nothing. Saying "saved" alone would
# describe a key that did not change.
gui-msg-shortcut-saved-not-applied = saved, but this window kept the previous keymap

# ---------------------------------------------------------------------------
# The graphical host: what its dialogs answer, and why an action could not be
# done. These keys are chosen in RUST and painted by the renderer through
# `t(key)`, so they appear in no `t("…")` literal on the TypeScript side and
# the renderer's own catalogue test cannot see them. Twenty-one of them were
# missing and painted as their own identifiers — including both buttons of
# the dialog where a human approves an agent's mutation.
dialog-body-truncated = … showing { $shown } of { $total }
dialog-destination = Destination:
# While the destination is being asked whether it has room (#149) and whether
# it can hold its writes down (#164). It SAYS so instead of leaving the space
# blank: without this line "I do not know yet" reads exactly like "I asked and
# there is nothing to say", and the second is a claim about the destination's
# safety.
dialog-checking-destination = checking the destination…
dialog-confirm = Confirm
# Checksums in the window (#311). The dialog is read-only: copying is the only
# thing you can do with a list of digests, and a verification has none.
dialog-copy = Copy
dialog-close = Close
modal-checksums-title = sha256 sums
err-checksum-not-a-sums-file = this does not look like a sums file
err-checksum-sums-too-big = the sums file is too big to check in full
err-checksum-sums-utf16 = the sums file is UTF-16; save it as UTF-8
err-checksum-partial = the batch did not finish: what was computed is partial and is not compared
err-checksum-failed = computing the sums failed
dialog-cancel = Cancel
# Closing the window with `[ui] confirm_quit` asking for confirmation.
dialog-quit = Close
modal-quit-title = Close norte?
modal-quit-pending = { $n ->
    [one] one operation is still running; closing leaves it half done
   *[other] { $n } operations are still running; closing leaves them half done
}
dialog-approve = Approve
dialog-deny = Deny
dialog-overwrite = Overwrite
dialog-newer = Only if newer
dialog-rename = Rename automatically
dialog-skip = Skip
modal-mkdir-title = New directory
# Permissions in the window (#314). The body says how many it covers: in
# the terminal that fits in the title, here it cannot — the title is a key.
modal-chmod-title = Change permissions
modal-chmod-count = { $n } entries
modal-new-file-title = New file
# #309: the window can now ADD a favourite, not just open the list. The name
# comes suggested, and saving REPLACES the one that already has that name.
modal-hotlist-name-title = Save as favorite
hotlist-name-empty = a favorite with no name is not saved
modal-rename-title = Rename
modal-delete-title = Move to trash?
# The three verdicts of the shared resolver, for a key that IS bound.
cmd-here = that is already what this does here
cmd-not-built = not built yet
cmd-not-here = not available on this screen
host-key-unmapped = that key is not bound
host-cannot-view-dir = a directory has no viewer
host-nothing-to-view = nothing to view
host-no-sibling = no more files of this kind in this listing
host-unknown-field = that dialog has no such field
host-column-not-sortable = that column does not sort
host-help-over-input = help does not open over a text field
host-layout-broken = that layout file does not parse
host-name-too-long = that name is too long
host-secret-empty = type the password: handing over an empty one changes identity, not session
host-secret-too-long = the password does not fit: the cap is 256 characters
host-log-level-unknown = that log level does not exist
log-source-window = from this process (the daemon logs separately)
log-source-daemon = from the daemon
log-source-both = from this process and the daemon
log-source-unsupported = this daemon does not serve its log: showing this process's
log-source-daemon-level = the level is the daemon's: global to its clients, and it only rises
host-name-not-editable = that name does not fit on screen: it cannot be edited here without truncating it
host-cannot-transfer-root = a root cannot be copied or moved
host-no-other-slot = there is no other panel
# No configuration layer to write to: neither a profile nor the user's own
# directory. Said out loud rather than swallowed — it is what separates
# "chosen" from "saved".
host-no-config-dir = there is nowhere to save the configuration
host-theme-unreadable = the theme file could not be read; keeping the previous theme
host-theme-invalid = the theme file is not valid; keeping the previous theme
# No user directory in which to look for `profiles/`.
host-no-profiles = there is nowhere to look for profiles
# `profile.next`/`prev` with nowhere to go: no profiles, or only the current one.
host-no-other-profile = there is no other profile
# The chosen profile does not load. Nothing changes: you stay where you were.
host-profile-broken = that profile cannot be loaded
notify-approval-title = norte: an agent is asking
notify-approval-body = { $op } — { $who }
notify-task-done = norte: finished
notify-task-failed = norte: something failed
notify-task-body = { $kind }: { $what }
host-pick-destination = choose the destination folder
host-bad-destination = that folder cannot be named here
host-drop-empty = nothing arrived
host-drop-unusable = what arrived are not paths on this machine
err-bad-name = that is not a legal name here
host-no-target-designated = there is more than one panel: designate a destination first
host-plan-not-applicable = the core did not accept this plan: nothing would be renamed
host-plan-abandoned = the rename plan was abandoned
host-plan-asking = asking the model for a rename plan…
host-plan-acknowledge = press a key again to answer: this window opened on its own
host-dialog-acknowledge = press a key again to answer: this dialog opened on its own
dialog-ok = Got it
modal-batch-report-title = batch rename report
modal-undo-report-title = undo report
modal-undo-summary = { $undone } reverted, { $skipped } irreversible skipped
modal-undo-left-in-place = { $n } creation(s) stay where they are: the destination has no trash, and an undo never destroys beyond recovery
modal-undo-blocked = the undo stopped at journal entry { $seq } ({ $error }): everything older than it was NOT undone
modal-undo-batch-stuck = a rename batch did not come back; it is now called:
modal-undo-denied = { $n } unit(s) the policy denied: they were left untouched
modal-undo-unsupported = this daemon cannot report on an undo, so what came back is unverified
modal-undo-report-failed = the undo report could not be fetched, so what came back is unverified
task-undo-done = { $n } reverted
task-undo-unverified = finished, report unavailable
modal-batch-summary = { $applied } applied, { $back } rolled back
modal-batch-stuck = could not be put back; it is now called:
modal-batch-stuck-journalled = the journal describes it: an undo can finish the job
modal-batch-stuck-unjournalled = the journal never recorded it: only a person can undo this
modal-batch-uncertain = unknown whether this step took effect; look here:
modal-batch-compensations-lost = { $n } lost compensations: a session undo will stop there
modal-batch-unsupported = this daemon cannot report on a batch, so the outcome is unverified
modal-batch-report-failed = the report could not be fetched, so the outcome is unverified
task-batch-applied = { $n } renamed
task-batch-half = batch left half done: { $applied } applied, { $back } rolled back
task-batch-unverified = finished, report unavailable
host-plan-unseen = scroll through the whole plan before applying it
host-same-directory = source and destination are the same directory
host-results-not-a-location = search results are not a folder: do this from a folder
host-batch-too-large = too many entries for a single transfer
host-batch-folds-to-one = two of the marks are one name on the destination
host-task-board-full = the task board is full
host-read-only = this window is mounted without effects: it does not write
host-no-tabs = this panel is not in a tab group
host-no-such-tab = there are not that many tabs
host-task-running = that task is still running: stopping it is another key
host-nothing-selected = nothing is selected
host-not-local = that is not on this disk: there is no native path to hand the desktop
host-link-wait = a new file is still being created: try the link again in a moment
host-shell-failed = the shell did not start (see the log panel)
host-no-desktop = this window has no desktop behind it: it cannot copy to the clipboard or launch anything
# #303: same wording as the TUI's msg-edit-created-changed, and for the same
# reason: one message for all three causes (a link, a folder, gone).
host-created-changed = the file was created, but it is no longer the one that was created: it was not opened
host-created-unchecked = the file was created, but what is there could not be checked: it was not opened
msg-paths-copied = { $n } path(s) on the clipboard
msg-paths-copied-osc52 = { $n } path(s) sent to the terminal clipboard (OSC 52); check by pasting
msg-clipboard-failed = the clipboard refused the paths
msg-opening-external = opening with the desktop’s application…
msg-opening-terminal = opening a terminal here…
msg-terminal-opened = opened { $program } here
msg-terminal-fallback = no terminal emulator started: opening a shell here instead
msg-terminal-configured-failed = { $program } (from [ui] terminal) did not start: { $error }; opening a shell here instead
host-plugin-running = running the extension command…
host-not-an-int = that is not a whole number
host-out-of-range = the schema bounds it between { $min } and { $max }
host-value-rejected = the value does not fit that key’s schema
host-no-extension = no extension is selected
host-extension-not-approved = approve its capabilities first: without them the core will not load it
host-extension-changed = the capabilities it declares changed since the question was asked: asking again
host-extension-too-many-caps = it declares more capabilities than fit on one screen; not granted from here
host-extension-updated = done; the catalogue is being fetched again to confirm it
modal-extension-approve-title = grant these capabilities?
# Uninstalling from the manager (ADR 0104). The note says what is lost —
# the files AND the approval — because "uninstall?" alone reads as "switch
# it off for good?", and it is not that: a plugin installed later under the
# same id starts unapproved.
modal-extension-uninstall-title = uninstall this extension?
modal-extension-uninstall-note = its files are deleted and its approval is withdrawn; this cannot be undone
dialog-uninstall = Uninstall
host-settings-closed = settings were closed; the value was not written
msg-nav-at-root = already at the root
msg-nothing-selected = nothing selected
msg-batch-summary = { $total } transfers: { $ok } ok, { $fail } failed

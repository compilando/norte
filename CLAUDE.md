# Claude Code project instructions

norte is an orthodox file manager with a headless Rust core, a JSON-RPC daemon,
TUI/GUI/CLI clients, and MCP-based agent access. Read the
[project specification](docs/spec/norte-spec.md) for the full design and
[ARCHITECTURE.md](ARCHITECTURE.md) for a repository map.

## Commands

```sh
just t norte-vfs                        # Test one crate (nextest; never `cargo test`)
just c                                  # Clippy the gate's crates, warnings denied
cargo fmt --all
just ci-fast                            # Gate minus coverage (lint test docs)
just ci                                 # Run the complete local CI suite
just disk                               # Where the build cache went
just prune                              # Reclaim it without a full rebuild
```

### Bugs: the fast lane

Decided 2026-12-20 after one sort bug took ~2 hours. A reported bug is NOT a
feature and does not get a feature's ceremony:

- **Batch them.** One `fix/batch-<date>` branch, one commit per bug (the
  test that fails, the fix, nothing else), ONE merge and ONE push of `main`
  at the end — the gate is paid per batch, not per bug. `just link` +
  `just link-gui` once, at the end; they also hand over a daemon still
  running this tree's old build (`scripts/stop-stale-daemon.sh`).
- **No plan, ledger, ADR or whole-branch review.** A reviewer only when the
  fix touches the wire, security or the journal, dispatched in parallel.
  Prove a test by mutation only when the fix is subtle.
- **Reproduce in one command**: `just repro-tui <dates|hidden|hostile|many|
  empty> [columns]`, then `just repro-keys …` / `just repro-shot`. For the
  window, `just gui-e2e`.
- **Build wire params from their constructor** in tests
  (`FsListParams { limit: Some(1), ..FsListParams::new(p) }`): a field
  added later is one line, not one edit per literal (that cost 23 edits).
- **Report as a table**, one line per bug; the why lives in the commit.
- Two worktrees (`scripts/wt.sh`) only for four or more independent bugs.

### The gate budget

**The gate is billed per PLAN, not per task.** Measured on the batch-rename
session (10 tasks, 17 agents): the gate ran 50 times and consumed 7.3 of the
12 hours — 60% of the whole session. The implementing agents spent 77%, 87%
and 98% of their lifetime waiting on it. The fix is fewer runs, not faster
ones: `target/` takes an exclusive cargo lock, so a second compile in the same
tree does not overlap, it queues.

This budget works — the session after it went from 50 gate runs to 3. It is
**not** the largest cost, though; that is the token budget below. Keep both.

| when | run | budget |
| --- | --- | --- |
| the RED→GREEN loop | `just t <crate>` (+ `just c` if you touched lint surface) | unlimited |
| every ~3 tasks of a plan | `just ci-fast` | ONE run |
| merging to `main` | the push of `main` (hook: `ci-fast` + `gui-ci`) | ONE run |
| before cutting a release | `just release-prep` (runs `just ci` + `gui-ci`) | ONE run |

**Until releases are real (decided 2026-10-04), `cov` and `just ci` are
release-time only**, and a batch is ONE branch merged ONCE: no chain of
PR → merge → PR → merge, each paying its own gate.

**Costs, measured under real load** — the numbers that used to be here (10s /
34s / 143s) were 3–7× optimistic, and budgeting against them is what produced
the 50 runs:

| step | observed |
| --- | --- |
| `just t <crate>` | ~78s |
| `just ci-fast` | ~5min after a core change (was 9; ADR 0191) |
| `just ci` | ~16min (lint 2, test 3, docs 5, cov 6) |

**`ci-fast` documents no frontend** (`docs-fast`: no norte-tui, norte-cli,
norte-mcp); `just ci` still does. **norte-core and norte-tui have ONE
integration-test binary, `tests/it.rs`**: a new file in their `tests/` needs
its `#[path] mod` line there, or it never compiles — a test in each crate
fails if one is missing (ADR 0191).
| `just gui-ci` | 1–2min |
| a release, end to end | ~60min, most of it Windows on GitHub |

**A gate that passed leaves a SEAL; the pre-push hook skips what is sealed.**
`just ci`, `just ci-fast` and `just gui-ci` write it when they finish green
(`target/.norte-gate-ok`, `target/.norte-gui-gate-ok`): a hash of the tracked
files on disk. Push that same content and the hook passes instantly. Two ways
to lose it, both measured on 2026-10-14/15 at 6–8 minutes each:

- running `just ci` as its separate recipes (`lint`, `test`, `docs`, `cov`) —
  none of them seals; only the composite does;
- changing any tracked byte between the gate and the push — a CHANGELOG line
  included.

**Never use the gate as a debugger.** A red gate tells you WHICH test failed;
re-running it to see whether your fix worked costs 4–10 minutes for a test that
takes three seconds. Reproduce the single failure (`just t <crate>` — filtering
with `-E 'test(...)'` buys nothing, compilation dominates and the whole crate
suite is seconds), fix it there, and spend the gate run once, afterwards.

**Batch the fix rounds.** Reviewer findings from three tasks are applied in ONE
pass with ONE gate run at the end, not one gate run per finding.

**Reviewer agents never compile.** They read the diff and reason. A reviewer
that runs `just ci` has doubled the cost of a review that was, at ~0 seconds of
gate time, the cheapest part of the session.

`cov` is the bulk of `just ci` and can only move if you touched proto/vfs/core
— the sole crates under the 85% gate — so it stays out of the loop entirely.

### Pushing `main` IS a gate run. Pushing a branch is not.

**The pre-push hook gates ONLY a push that updates `main`**: `ci-fast`, and
`gui-ci` too if the push touches the window. A branch push is instant — nobody
else builds branches, and gating each one doubled the merge's gate: ~15
`ci-fast` runs, over an hour of waiting, in the 2026-10-03 session.
`NORTE_GATE=1 git push` gates a branch on purpose.

So `just ci-fast && git push origin main` still runs it twice for nothing
(three duplicate runs, ~8 minutes each, on 2026-09-24). The rule is one line:
**when the merge is committed, push `main`; the hook is the gate run.** Run
`ci-fast` by hand only mid-plan, every ~3 tasks, as the table above says.

**And run `just gui-ci` BEFORE pushing `main` if you touched
`crates/norte-gui-tauri/**`, `ui/` included.** It is not in `ci-fast`
(`core_pkgs` excludes it on purpose — see the disk budget), so a green
`ci-fast` says nothing about it, and the hook finds it only after having
rebuilt the whole workspace. That is a rejected push and a second full run. It
cost two pushes that session: two `.ts` files prettier had not seen, and two
CSS variables no theme fed. `gui-ci` alone is ~1 minute against a warm target.

### Before the gate, the ten-second checks

Every one of these is seconds and each one caught something that would
otherwise have cost a full gate round trip:

| you did this | run this first | why |
| --- | --- | --- |
| added a field to a public struct | `cargo test -p <crate> --doc` | doctests build struct literals, `just t` does not run them and `just c` does not compile them |
| added a variant to a proto enum | the checklist below | six discoveries, one per gate run, versus one pass |
| just want to know it compiles | `cargo check -p <crate> --all-targets` (~5s) | `just t <crate>` is ~40s and tells you the same thing |
| added a field to a wire struct | `rg -c "StructName \{" --glob '*.rs'` | counts the literal sites you are about to break |

That last one is a design signal and not just a chore. `DaemonConfig` gained a
field and twenty literals across four crates stopped compiling; the right move
was to widen an existing field's meaning and document it, not to touch twenty
files. **Size it before you choose it.**

**A new proto enum variant touches six places**, and finding them one gate run
at a time is how an afternoon goes:

1. the variant, with its rustdoc (what a N-1 client sees);
2. its arm in every exhaustive `match` — the crates compile them on purpose so
   you have to decide;
3. the case list in `crates/norte-proto/tests/golden_types.rs`;
4. the fixture in `crates/norte-proto/tests/golden/types/*.json`;
5. `NORTE_UPDATE_SCHEMA=1 just t norte-proto`;
6. if it is user-visible: the Fluent string in **both** locales and the
   frontend `match` that translates it — `norte-frontend` has a guard that
   fails when the proto declares a value nothing translates, and that guard is
   the last thing to fire, not the first.

**A wire subtype nobody emits is a lie.** If the code that would produce it
changes shape, remove the variant in the same commit instead of leaving it as a
promise — `ConflictKind::NotTheSameNode` lived for two commits that way.

### The token budget

**Generated tokens are the wall clock.** Measured on the keymap session (K1 +
K2a, 11 dispatches, 9.7 hours): about **one million output tokens at ~48
tokens/second**, which alone accounts for roughly five and a half hours. The
gate was 78 minutes of it. Everything else — reading, editing, git — was two
minutes.

| where the session went | |
| --- | --- |
| token generation (controller + subagents) | ~1M tokens, ~5.5h equivalent |
| gate (`ci`, `ci-fast`, `t`, `c`) | 78 min |
| agents idling on `sleep` / `tail -f /dev/null` | 19 min |
| waiting for a human to answer a question | 4.9h, of which 4.6h was two questions |

So the lever is **write less**, and it is mostly the controller's to pull.

**When you do dispatch, the prompt points at the plan; it does not contain it.** Pasting a
task's full text into a subagent prompt costs 3–6k tokens of *controller
output* — 80 seconds of generation each, eleven times a session. The subagent
reading `docs/superpowers/plans/<plan>.md` costs it ~2k tokens of *input*,
which is instant. A dispatch prompt is the plan path, the task number, and the
one thing the subagent cannot derive from the file: **what the previous task
discovered.** That last part is the only reason the prompt exists; everything
else is duplication. (This contradicts `superpowers:subagent-driven-development`,
which says to inline the text. Its reasoning is file-reading overhead, and that
is not what costs here.)

**Use the cheapest model that can do the task.** Pass `model:` on the Agent
call. A pure file move, a mechanical pattern adaptation, a TOML transcribed
from a source document — none of these need the largest model, and using it
anyway is the single easiest thing to stop doing.

**Never let an agent idle.** `sleep` in the foreground is blocked; agents route
around it with `timeout N tail -f /dev/null`, which is the same waste wearing a
hat. Forbid both in dispatch prompts. If something must be waited on, it is a
background job the harness will report, not a wall-clock guess.

**Plans carry code where determinism pays for it, and not elsewhere.** A plan
with every test body written out costs thousands of controller tokens and is
the work done twice — but on this repository it has twice caught a design error
*before* an agent ran (a count over `cursor.top` cannot mean "go to line 12"; a
sacred key must also not open a sequence). Spend the tokens on the tests and
the tricky signatures; leave mechanical bodies to the agent.

**Do not block on a question you can answer yourself.** Nine of eleven
questions in that session were answered within four minutes and cost 18 minutes
total; two cost 4.6 hours because nobody was there. Every avoidable question is
a potential three-hour stall, so batch what must be asked, and otherwise state
the assumption and keep going.

**An intermittently red test is a bug, not noise.** Do not re-run it until it
goes green: that demonstrates nothing and hides the cause. There are ~26
wall-clock `sleep()`s in the suite, and under load any of them can lose its
race. Diagnose it — the repo's rule is test-first on bugs.

**Go through `just`, not through bare `cargo`, for anything that compiles the
workspace.** Cargo keys its artifacts on the feature set, so `cargo nextest run
-p norte-tui` and `just test` build two complete, separate universes of that
crate and everything under it — and cargo never garbage-collects, so both stay
on disk forever. One workspace universe is ~30 GB; this is how a target
directory reaches 300 GB. The `just` recipes all share one feature set
(`features` in the justfile) so targeted runs reuse what the gate compiled.
When space does run out, `just prune` reclaims without forcing a rebuild from
scratch (see the disk budget below for what it takes); `just prune-all` is the
hammer. `just ci` refuses to start below 40 GB free, because running out of
disk mid-build corrupts artifacts and surfaces as linker errors that look like
code bugs.

**Concurrent sessions get a worktree each: `scripts/wt.sh <name>`.** Never two
sessions on one tree. They clobber each other's edits without a word — the
serious risk — and they serialize on cargo's exclusive `target/` lock, each
recompiling what the other just built. A worktree isolates both. It is not
free: its `target/` is its own, so it is another ~30 GB and one cold build
(~250s). Use it when sessions genuinely overlap, and `git worktree remove` when
they stop — a forgotten worktree is 30 GB of nothing (`just disk` lists them).

### One explanation, one home. The rest point at it.

This is where "write less" actually bites, and it is not about being terse.
Measured on 2026-09-24: the same explanation — zsh's `push-line`, type-ahead,
the concatenated `cd` — was written **five times**: the ADR, the rustdoc of
`ir_a`, the commit message, the CHANGELOG and a test's doc comment. Four of
them were the same reasoning re-derived at ~50 tokens/second.

| what | where the reasoning lives | everywhere else |
| --- | --- | --- |
| a decision, and why not the alternative | the ADR | `(ADR 01NN)` plus one line |
| how a bug worked | the commit message, once | the issue number |
| what a reader must now do differently | the CHANGELOG | — |
| what a test pins, and how it once passed measuring nothing | the test's doc | — |
| **why this code looks wrong and is right** | the comment, right there | — |

**That last row is never waste.** A comment that stops somebody reverting a
line is worth ten times its length, and this repository has earned several of
them. Everything above it is worth writing once and referencing after.

Three places to spend less, none of which loses anything:

- **A private helper gets one line.** What it does, not the tour. `uid_propio`
  needed «el uid sin `unsafe`: el dueño de un fichero recién creado es nuestro
  euid» and got a paragraph.
- **History belongs in the commit, not in the comment.** "This used to do X and
  it failed" earns its place only when it stops somebody writing X again. If
  nobody would, it is a memoir — and the commit already has it.
- **Never narrate the code underneath.** If the comment and the three lines
  below it say the same thing, the comment is the one to cut.

And a commit message says **what the diff cannot**: what broke, what was
decided, and what is NOT covered. The mechanism goes in it once, or in the ADR
and not in it; it does not go in both.

### Who does the work: default to doing it yourself

**Measured on the debt-wave session (2026-08-14, five waves, 26 issues closed):**

| | wall clock | tokens |
| --- | --- | --- |
| 7 implementing subagents | **~7 hours** | ~2.9M |
| 4 reviewing subagents | ~20 min (they run in parallel) | 800k |

The reviewers were never the expense. The implementers were, and the reason is
not that they are slow: **a subagent rebuilds context the controller already
holds.** It re-reads the plan, the issues and the code you just read. One
implementer spent 143 minutes and 513k tokens on five coupled issues whose plan
and code the controller already had in front of it.

So the default flipped:

- **Write the code yourself.** For most tasks the controller is faster in wall
  clock, because it skips the rebuild, and the human sees progress commit by
  commit instead of waiting on a black box.
- **Dispatch only when the work is genuinely parallel across disjoint crates
  AND self-contained enough that the rebuild is small.** Two agents on disjoint
  crates was worth it once (W1: 33 minutes for six mechanical issues). It was
  not worth it for anything coupled.
- **Never two agents in one tree.** Measured cost, all in one session: one
  commit that scooped the other agent's staged files, one shared index left
  holding a state *behind* HEAD (a reversal armed for whoever committed next),
  and one empty commit whose message claimed to close an issue. If two agents
  must share a tree, each uses a private index — `env GIT_INDEX_FILE=…` per
  command, never `export`, which is not syntax in fish.
- **Reviews are dispatched by whoever does the work, before committing.** A
  controller-run review at the close sits on the critical path: the human waits
  out every minute. The same review inside the work costs nothing visible.
- **A whole-branch review is the exception**, for the three things no per-task
  review can see: coherence across tasks, the journal/policy/wire surfaces, and
  a branch two agents wrote. Each of those paid for itself this session; the
  frontend-only one did not.

**Tell every dispatched agent that nothing will notify it.** Two agents in one
session stalled waiting on a "monitor" that does not exist — one of them for
most of its life. The existing rule names `sleep` and `tail -f`; waiting on an
imaginary signal is the same waste with no command to grep for.

### Three blind spots in the RED→GREEN loop, and they are a family

All three bit in one session:

- `just t` runs **nextest, which does not run doctests**. Adding a corpus
  fixture went green locally and red two gate runs later.
- `just c` runs **clippy, which does not check intra-doc links**.
- **Neither runs `cargo doc`**, where the link lint is denied. A `[`Type`]`
  pointing outside scope passes the whole loop and fails in the recipe agents
  are told not to run.

If you touch a documented item: `cargo test -p <crate> --doc`. If you write a
doc link: `cargo doc -p <crate> --no-deps`. Seconds each.

**The trigger that keeps being missed is not "I wrote a doc".** It is **"I
added a field to a struct"**: doctests build struct literals, so a field nobody
wrote a line of prose about still breaks them, and it breaks them in the one
recipe the whole loop skips. It bit again on 2026-09-24 with a counter added to
`PolicyUndoReportResult`. When a field lands anywhere public,
`cargo test --workspace --exclude norte-gui-tauri --doc` is ~10 seconds and
saves a rejected push.

### Two git habits that are not optional

- **Read `git diff --cached --stat` before every commit.** `commit-tree` will
  happily produce an empty commit, and this session produced one whose message
  claimed to close an issue and described work it did not contain.
- **Anything over ten minutes — `just ci`, `just release-prep`, `just
  release` — runs DETACHED and is waited on by PID.** A foreground call stops
  at ten minutes and a harness background job is killed at about five, and
  splitting `just ci` into its recipes to fit loses the seal (above). So:
  `setsid nohup just ci > /tmp/ci.log 2>&1 < /dev/null & echo $! > /tmp/ci.pid`,
  then a background `p=$(cat /tmp/ci.pid); while [ -d /proc/$p ]; do sleep 30;
  done` that notifies when it ends. **Never wait with `pgrep -f <pattern>`**:
  it matches the waiting shell's own command line and reports "running"
  forever — a dead release script looked alive for half an hour that way.
  And never through `| tail`: a killed pipe leaves nothing behind.

### Tool frictions that cost round trips here

None of these is interesting. Each one cost several wasted exchanges because
somebody rediscovered it mid-task.

- **Editing files through Bash is blocked** by a hook — `sed -i`, `perl -0pi`,
  a heredoc, a Python script that writes, all of them. Use `Edit`/`Write`.
  Reaching for a shell one-liner "just this once" costs a round trip every
  time, and it costs more when the block is intermittent enough to look like
  luck.
- **`grep` through Bash gets denied** by the permission classifier; `rg` does
  not. Use `rg`, always.
- **A commit message with `<…>` or `=>` in it needs `git commit -F <file>`**:
  the hook reads the angle brackets as a redirection. The attribution trailer
  has them, so this is every commit.
- **A background job that pipes to `| tail` reports nothing when it is killed**,
  and long ones do get killed (memory pressure, the five-minute cap). Let it
  write the file and read the tail afterwards.

### A key change is not done until EVERY preset is done

**Anything that touches keys finishes in all seven presets, or it is not
finished.** A command that only one preset binds is a command most readers do
not have, and the reader never learns why: the catalogue announces it, the
reference sheet prints it, the palette offers it, and their keyboard does
nothing. That failure has landed three times — #228, #250, and the nine
`ctrl+<MAYÚSCULA>` bindings that six presets carried and no terminal can
deliver.

So, for a new or moved binding:

1. **Bind it in all seven** (`orthodox`, `vim`, `cua`, `krusader`, `far`,
   `norton`, `total-commander`) — or write in that preset's header WHY not, in
   the divergences/omissions block that is already there. "The source does not
   attest it" is a good reason; forgetting is not, and silence is
   indistinguishable from forgetting.
2. **The imported four are TRANSCRIPTIONS.** Check the real manager's
   documentation before inventing a chord. Where the source does not itemise
   something norte still needs, say so in the header — those files already do
   this for panel cursor movement.
3. **Check the chord can actually be delivered.** `shift+<single char>` is a
   dead key: the terminal sends the same byte with and without shift. Write the
   shifted character (`V`, `ctrl+P`), never `shift+v`.
4. **Check the SCREEN.** The same chord means different commands in `browse`
   and in `dialog` (`tab` is `pane.switch` in one and `dialog.pane` in the
   other). Binding in the wrong context is a no-op that tests do not catch.
5. Catalogue entry, `help-cmd-*` in **both** locales, the help topic, and the
   `norte-cli` golden (`NORTE_UPDATE_GOLDEN=1`).

### Tier work by reading the issue, never the title

Three waves in a row lost issues at dispatch time because the title said
"mechanical" and the body said "this is not a two-line fix" or "this needs an
ADR". Read the bodies before deciding what a batch contains. It costs minutes
and it is the difference between a wave that lands and a wave that stalls.

### The disk budget

**The tree reached 288 GB in six days, and 184 GiB of it was dead test
binaries.** Measured 2026-08-12. The breakdown is the whole lesson:

| where the 288 GB was | |
| --- | --- |
| 2075 test executables in `debug/deps` (1262 of them >1 day stale) | 184 GiB |
| incremental cache | 54 GB |
| `target/semver-checks` (from `release-check`) | 17 GB |
| `llvm-cov-target` | 8.3 GB |

Two causes, and neither is what you would guess:

**Cargo never deletes an artifact.** Every code change relinks ~30 test
binaries; the previous 30 stay on disk forever. Nothing in the tree was older
than 7 days, so that 288 GB was six days of accumulation — roughly 40 GB/day of
pure garbage.

**Every test binary carried its own copy of the dependencies' debuginfo.** In a
measured `ntc`, `.debug_*` was 114 MB of 266 MB, duplicated 2075 times.
`debug = "line-tables-only"` did not help: `.debug_line` (42 MB) and
`.debug_str` (37 MB) ARE the bulk.

What is in place now, and what each part buys:

| lever | effect |
| --- | --- |
| `[profile.dev.package."*"] debug = 0` | deps carry no debuginfo at all (they are ~90% of the linked code; nobody debugs inside wasmtime) |
| `[profile.dev] split-debuginfo = "unpacked"` | our debuginfo goes to `.dwo` files SHARED by every binary — 4672 of them total 0.24 GiB — instead of being copied into each |
| `[build] incremental = false` in `.cargo/config.toml` | buys nothing for full-suite runs, cost 54 GB |
| `just prune [days]` | sweeps stale test exes and `semver-checks` on top of the coverage target |

Result: `target/` 288 GB → 30 GB, test exes 90 MB → 35 MB average, `ntc`
266 MB → 171 MB. Backtraces still resolve to `file:line` in our crates —
verified with `addr2line`, which is the check to repeat if anyone touches
`profile.dev`.

**The sweep only deletes executables, never `.rlib`/`.rmeta`.** That is
deliberate: a wrongly-swept executable costs a relink (seconds under lld), a
wrongly-swept `.rlib` costs a full compile.

**First time on a machine: `make setup` then `make link-all`.** The first
bootstraps the toolchain (rustup, just, nextest); the second builds and puts
`ntc`, `norte` and `ntc-gui` in `~/.local/bin`, warns if that directory is not
on PATH, and treats the window as optional so a box without WebKitGTK/npm
still gets `ntc`. `just unlink` removes the links again, and only the ones
pointing at this tree. `link-all` is `just link` + `just link-gui` with the
first-run checks; those two stay for when you want one of them alone.

**To run the dev build: `just link`, not `just install`.** It symlinks `ntc` and
`norte` from `~/.local/bin` (which precedes cargo's bin on PATH) to this tree's
`target/debug`, so the binary is whatever the last build produced — cost zero.
**It is stale after any change until something builds the BIN target:** `just t`
and `just c` compile test binaries and never relink `ntc`, so after a version
bump `ntc --version` kept saying alpha.2 for hours while every test was green.
`just link` rebuilds it (~4 min warm); `just link-fresh` installs a wrapper that
`cargo build`s on every launch if you would rather pay at start-up. `ntc
--version` and the help frame (F1) print the git revision precisely so this is
visible. **`just link-gui` does the same for
`ntc-gui` (plus the `norte-gui` alias)**, and is a separate recipe for the same reason `core_pkgs` keeps
the window out of the gate: building it drags in WebKitGTK, GTK3, libsoup3 and
npm, and folding it into `link` would leave any machine without them unable to
get `ntc`. It rebuilds the webview bundle first, and that is not optional —
`frontendDist` is `ui/dist`, so Tauri *embeds* the webview into the binary at
compile time; skip it and the link points at a binary carrying a stale webview
inside, which nothing shows you because the executable exists and starts. `cargo install --path` compiles in a target
directory of its OWN: a full cold build and another universe of disk every time
you want to try a change. `just link release` when you need to measure the
<50 ms cold start. Keep `cargo install` for installing for real, and note that a
stale `cargo install` shadows nothing but confuses everything — the binary was
renamed `norte-tui`→`ntc` once already and the installed copy kept the old name.

**Packaging the window: `just gui-package`**, and two things about it are
load-bearing. It runs the Tauri CLI from the *crate* directory, not from `ui/`
— the CLI looks for `tauri.conf.json` in the current folder and its
subdirectories, and that file lives in the crate; run it from `ui/` and it
aborts with "Couldn't recognize the current folder as a Tauri project". And it
sets `NO_STRIP=1`, without which the AppImage fails on any up-to-date
distribution: `linuxdeploy` carries its own `strip` from an old binutils that
does not recognise the `.relr.dyn` section modern libraries use, and the
failure surfaces as `failed to run linuxdeploy` after a wall of "Unable to
recognise the format of the input file" that never mentions strip. The real fix
is building on the oldest supported glibc/WebKitGTK baseline, which phase 7
asks for anyway.

**The packages ship all three binaries, in ONE bundle** — `norte-gui` plus
`norte` and `ntc` as Tauri sidecars (`externalBin` in `tauri.conf.json`, copied
by `gui-package` for the host triple). That was #256's open question and it is
answered: one bundle, because the window starts its own daemon and a clean
install where it cannot is a window that opens to an error. `just gui-smoke`
installs the built package in a clean container and checks exactly that — the
three binaries, the first listing, and the window coming up under Xvfb. It
needs Docker and a prior `gui-package`, and deliberately not CI: a clean-install
failure should not depend on who pressed the button.

**What would be released is built by `just baseline [ref]`, never on this
machine** (ADR 0112). This machine's glibc is newer than most installed Linux
systems; a `norte` built here needed GLIBC_2.39 and did not start on Ubuntu
22.04 or Debian 12, and the smoke that ran it here was green. `baseline` clones
the ref inside a pinned Ubuntu 22.04 image, builds the `dist` tarballs and
installers and the window's deb/rpm/AppImage there, fails if any binary needs
glibc above 2.35 or reports another revision, smoke-tests every artefact on
the digest-pinned matrix in `scripts/baseline/matrix.txt`, and verifies.
`baseline-publish <tag> <dir>` uploads only a verified build of exactly that
tag. The loop for its scripts is `just baseline-selftest` (seconds, no Docker).
`just gui-smoke` stays for a package `gui-package` built here, and says
nothing about old distributions. `just baseline-prune` removes its Docker
volumes and images.

**A release is four commands, and the slow ones run detached:**

1. `just release-prep <version>` from a clean `main` — branch, every version
   string, the CHANGELOG section and links, the whole `just ci` and `gui-ci`
   (sealed), the commit. ~20 min.
2. `git switch main && git merge --no-ff chore/release-<version> && git push
   origin main` — instant: the seals cover it. If the hook runs the gate,
   something changed after prep; find out what before waiting eight minutes.
3. `git tag -a v<version> -m v<version> && git push origin v<version>` — the
   auto-mode classifier refuses this without the person's explicit go-ahead
   for THIS release; ask once, up front.
4. `just release v<version> <lead.md>` — notes from the CHANGELOG, the
   Windows runner (dependencies cached between releases), `baseline` +
   `baseline-publish`, the Windows artefacts, and the disk-compat corpus
   frozen with the published binary. ~40 min, Windows being the floor.
   Then add what the release made new to `tests/disk-compat/<version>/config`
   and commit it.

It leaves the release a **draft**, and publishing it stays a person's call.
`release.sh` is resumable — rerun it after a failure — and checks that the
Linux build and the Windows run belong to the tag's CURRENT commit, so a tag
moved before publishing (it has happened twice) is rebuilt, never reused.
Its loop is `just release-selftest`, which also exercises `prep.sh`'s edits.

**Before cutting, look at what the gate cannot see**: `cargo deny` fails on
advisories published since the last push (rustls and wasmtime both did,
mid-release, in one week). Bump in a `fix/` branch, merge, THEN prep.

## Workspace map

- `crates/norte-proto`: protocol types. Any change affects the wire format and
  requires updated golden tests, a protocol version bump, and an extra review.
- `crates/norte-vfs`: the `Provider` trait and shared types such as `VPath`,
  `Entry`, and `Capabilities`.
- `crates/norte-vfs-{local,sftp,object,archive}`: independent providers. A
  provider must not know about other providers.
- `crates/norte-core`: task scheduler, daemon, policy engine, journal, and
  sessions.
- `crates/norte-client`: the daemon client SDK (ADR 0066). It may depend on
  `norte-proto` and runtime crates and NOTHING else of ours; its
  `tests/dependency_boundary.rs` fails the build otherwise.
- `crates/norte-ui-host`: the semantic state of a graphical frontend, over the
  SDK and `norte-frontend` (ADR 0066). It must not know any painting toolkit
  nor the core — same kind of boundary test. Renderers are adapters over its
  bridge, not layers.
- `crates/norte-{index,ai,mcp,plugin-host}`: core subsystems.
- `crates/norte-{tui,cli}`: frontends. Business logic belongs in the core or
  a UI-independent shared crate. The GPUI `norte-gui` was retired on 2026-08-20
  (ADR 0065); its replacement is being built to the boundary in
  `docs/superpowers/plans/2026-08-19-multi-frontend-tauri-transition.md`.
- `crates/norte-testkit`: `MemProvider`, hostile fixtures, and proptest
  strategies.
- `docs/adr/`: architecture decision records. `docs/spec/`: specification.

## Hard rules

1. **Treat filenames as bytes.** Never assume paths are UTF-8. Use `VPath` or
   `OsString`; use `String` only for display, with an explicit lossy conversion.
   A `path.to_str().unwrap()` is grounds for rejecting a change.
2. **Do not perform blocking I/O in an async context.** Local filesystem work
   goes through `spawn_blocking` or `norte-vfs-local`. Do not call `std::fs`
   directly outside that crate.
3. **Represent every long-running operation as a task.** Its inner loop must
   check a `CancellationToken`, and each new task needs a clean-cancellation
   test.
4. **Send every mutation through the journal.** New mutations require a journal
   entry and an undo path, or an explicit `Irreversible` classification with a
   reason.
5. **Forbid `unsafe` by default.** Only `norte-vfs-local` and `norte-winpipe`
   (the Windows daemon pipe's DACL and peer identity, ADR 0159, and the
   console's code page, ADR 0162) may use it, with a `// SAFETY:` comment and
   a test.
6. **Use typed errors.** Libraries use `thiserror`; only binaries use `anyhow`.
   Do not use `unwrap()` or `expect()` outside tests unless a comment states the
   invariant that makes it safe.
7. **Keep business logic out of frontends.** Put it in the core and expose it
   through the protocol, or place presentation-only logic in a shared frontend
   crate.
8. **Justify new dependencies in the PR.** Cover the benefit, size, maintenance
   status, and alternatives considered.
9. **Do not let agents or plugins access the filesystem directly.** All access
   goes through the core and policy engine. Do not add temporary bypasses.
   One exception: the assistant's `run`, judged, asked, journaled and
   cancellable (ADR 0201).
10. **Never store secrets in configuration or logs.** Store them in the system
    keyring and keep only references in configuration.

## Conventions

- Use Conventional Commits, for example `feat(vfs): ...` or `fix(tui): ...`.
  Keep pull requests below 400 net changed lines where practical, and give each
  PR one purpose.
- **Name branches `<type>/<kebab-description>`**, with the same types the
  commits use: `feat`, `fix`, `refactor`, `test`, `chore`, `docs`, `perf`,
  `ci`, `build`. So `feat/daemon-handover`, `fix/empty-secret`,
  `refactor/controller-split`. The description says what the branch is *for*,
  not what the first commit happened to be: a branch called
  `tests/deterministic-ui-host-waits` that grew four more changes stops
  describing itself, and the name is what a reviewer reads first.
  A branch that genuinely spans several types is `chore/`, and that is usually
  a sign it should have been several branches.
- For a bug fix, add a failing test first. Encoding and path regressions also
  need a fixture in the canonical `norte-testkit` corpus.
- Add rustdoc and a doctest to every public item in protocol, VFS, and SDK
  crates. These crates enable `#![warn(missing_docs)]`.
- Route user-facing strings through Fluent resources in `i18n/`; do not
  hard-code them. Example: `t!("pane.copy.confirm")`.
- Instrument effectful core functions with `#[instrument]`. Include useful
  fields such as `task_id` and a redacted VPath.
- Record decisions that affect the protocol, licensing, security, or structural
  dependencies in a new ADR. Use the `/adr` project command.

## Review workflow

The reviewer agents (`rust-reviewer`, `protocol-guardian`, `security-reviewer`,
`encoding-auditor`, `test-engineer`) earn their keep — they have caught data
loss, wrong-file renames and overclaimed tamper evidence. What costs time is
*when* they run, not *that* they run.

**The agent doing the work dispatches its own reviewers before committing**, and
reports once with the findings already applied. One agent lifecycle instead of
three, and the reviewer's context is the code that is still warm. Pick by
surface, not by habit:

**A dispatched reviewer takes eight to ten minutes. Do not spend them
waiting.** Measured twice on 2026-09-24: a review went out and the controller
sat re-reading its own diff until the report came back. Start the next issue —
a different crate, so the reviewer's files stay still — and apply its findings
when they land, in the batch the gate budget already asks for. What you must
not do is commit the reviewed work before the report arrives: that is the
mistake this section exists to prevent, and it looks exactly like being busy.

| surface touched | reviewer |
| --- | --- |
| `norte-proto`, JSON-RPC handlers | `protocol-guardian` (mandatory) |
| journal, policy, daemon auth, secrets, plugin-host, MCP | `security-reviewer` |
| paths, filenames, archives, viewers, search | `encoding-auditor` |
| any substantial Rust diff | `rust-reviewer` |

A second, external review pass is for work whose failure is expensive and
silent — the journal, the wire, the policy gate. Frontends, tests and
end-to-end wiring do not need one.

Give a reviewer the commit range, what the change is *for*, and the specific
questions you are unsure about. A reviewer told only "review this diff" returns
a checklist; one told "I chose X over Y here, and I am unsure whether Z can
race" returns the bug.

Apply BLOCKER and MAJOR findings. Say which MINORs you skipped and why —
silently dropping them is how a review becomes theatre.

## Definition of done

A pull request includes the code, unit tests, integration tests at OS or
provider boundaries, rustdoc, and any necessary changelog entry. `just ci`
passes locally, and every `TODO` links to an issue.

## Domain pitfalls

- macOS commonly normalizes filenames to NFD. Compare in NFC while preserving
  the original bytes.
- Windows paths longer than 260 characters require the `\\?\` prefix. Reserved
  names such as `CON`, `NUL`, and `AUX`, plus trailing dots or spaces, can be
  altered unless that prefix is used.
- ZIP filename encoding depends on bit 11: UTF-8 when set, otherwise often
  CP437 or a local encoding. Do not decode names blindly.
- Evaluate case-insensitive collisions against the destination filesystem, not
  the source.
- inotify watch counts are limited. Fall back to polling with a warning instead
  of failing.
- Cancelling a copy must leave a clean destination or a `.norte-partial` file,
  never an unmarked partial file.

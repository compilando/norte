# The assistant does any task — environment, scripts, undoable `out/` — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `run` knows the environment, takes scripts, and by default writes to a scratch `$OUT` whose files come into the reader's folder as journaled, undoable creations.

**Architecture:** Everything widens ADR 0201's `run` (`crates/norte-core/src/ai_cmd/`): `RunArgs` gains `script` and `writes`; the lexer learns `$OUT`; the sandbox learns a read-only folder plus a writable scratch; a new `ai_cmd/import.rs` copies the scratch into the folder through the engine's journaled copy with `CollisionPolicy::Rename`. The wire grows additively under the unreleased 1.1.0; both panels show the script and the import line, whose Undo is the existing `journal.undo_after`.

**Tech Stack:** Rust (tokio, bwrap), serde wire types, Fluent, TS renderer (Tauri).

**Spec:** `docs/superpowers/specs/2026-12-22-assistant-scripts-and-out-design.md`

## Global Constraints

- Protocol stays 1.1.0 (unreleased); every wire change is additive and follows CLAUDE.md's six-place enum checklist; `NORTE_UPDATE_SCHEMA=1`.
- Bridge `131 → 132` on both sides (`bridge.rs`, `types.ts`) and `envelope.json`.
- Script: at most **16 KiB and 400 lines**; newline and tab allowed, no other control, bidi or invisible character.
- Script langs: `sh` (Unix, `/bin/sh` by path), `python` (first of `python3`/`python` on PATH; refused if none), `powershell` (Windows only).
- A script ALWAYS asks; never offers "always".
- `writes` default **`out`**; `here` = ADR 0201 today.
- Import caps: **1000 files, 4 GiB** per command; links/devices/FIFOs/sockets skipped, never followed.
- Cancel or **timeout**: nothing imported.
- Line that runs a folder file's code: card shows its text, up to **16 KiB** then "cut".
- Environment cache refresh: a run starting **> 10 min** after the last probe re-probes.
- Under bwrap (both modes): `XDG_CONFIG_HOME`, `XDG_CACHE_HOME`, `XDG_DATA_HOME`, `XDG_STATE_HOME` under the private `/tmp`; `HOME` unchanged.
- Filenames are bytes (rule 1); no blocking I/O on async threads (rule 2); user strings through Fluent in en AND es.
- Generalist: no list entry, prompt line or example names a kind of job.

## Review Focus

1. A script prints megabytes or loops forever: output capped and timeout kill exactly as lines (ADR 0201) — pinned in Task 5 (`a_script_is_killed_at_its_timeout_and_imports_nothing`).
2. `$OUT` holds a name that is `..`-like, has a newline, starts with `.norte-partial`, or is non-UTF-8: imported byte-exact or skipped with a reason, never outside the folder — Task 6 (`import_keeps_odd_names_and_refuses_staging_ones`).
3. The folder disappears or turns read-only between answer and import: the command's result says nothing was imported and why; the run continues — Task 6 (`import_into_a_folder_gone_reports_it`).
4. The model sends both `line` and `script`, or neither: `BadArguments`, never a silent pick — Task 2.
5. An old "always" grant (no mode in the file) after upgrade: still covers both modes; a new `out` grant does not cover `here` — Task 7.

---

### Task 1: The environment the model is told

**Files:**
- Create: `crates/norte-core/src/ai_cmd/env.rs`
- Modify: `crates/norte-core/src/ai_cmd/mod.rs`, `crates/norte-core/src/ai_chat.rs` (`system_prompt_with`), `crates/norte-core/src/ai_run.rs` (pass the env), `crates/norte-core/src/engine.rs` (cache field)
- Test: unit tests in `env.rs`; `ai_chat.rs` tests

**Interfaces:**
- Produces: `pub(crate) const PROGRAMS: &[&str]` (spec §1 list, sorted); `pub(crate) struct AiEnv { pub programs: Vec<&'static str>, pub sandboxed: bool }`; `pub(crate) fn probe(path: Option<&OsStr>) -> Vec<&'static str>` (blocking: for each `PROGRAMS` name, any `PATH` dir holding an executable regular file of that name — Unix mode `& 0o111`, Windows `name.exe`); `Engine::ai_env(&self) -> Arc<AiEnv>` (async, cached in `Engine.ai_env: Mutex<Option<(Instant, Arc<AiEnv>)>>`, re-probed through `spawn_blocking` when older than 600 s; `sandboxed = exec::find_bwrap().is_some()`).
- `system_prompt_with(here, other, run_tool, env: Option<&AiEnv>)` — the env line only when `run_tool`.

- [ ] **Step 1: Failing tests** in `env.rs`: `probe_finds_only_executables` (temp dir with `pandoc` 0o755, `jq` 0o644, `ffmpeg` a directory, `notalisted` 0o755; `probe(Some(dir))` == `["pandoc"]`; Unix only); `probe_with_no_path_finds_nothing`. In `ai_chat.rs`: `the_prompt_names_the_environment` — with `AiEnv { programs: vec!["pandoc","python3"], sandboxed: true }` the prompt contains `pandoc, python3`, `isolated`, `$OUT`, and the OS (`std::env::consts::OS`); without `run_tool` none of them.
- [ ] **Step 2:** `just t norte-core` → the three fail (missing items).
- [ ] **Step 3:** Implement. The prompt line: `Environment: {os}, shell {shell}; commands {are|are NOT} isolated. Programs found: {list}. Other programs may exist; a missing one fails and you read the error.`
- [ ] **Step 4:** `just t norte-core` → green.
- [ ] **Step 5:** Commit `feat(core): the assistant knows its environment`.

### Task 2: The contract — `script` and `writes`

**Files:**
- Modify: `crates/norte-core/src/ai_chat.rs` (`RunArgs`, the raw tool struct, the `"run"` arm, `vet_command` neighbour)
- Test: `ai_chat.rs` tests

**Interfaces:**
- Produces:
  ```rust
  pub enum Writes { Out, Here }            // Default = Out
  pub enum ScriptLang { Sh, Python, PowerShell }
  pub struct Script { pub lang: ScriptLang, pub body: String }
  pub struct RunArgs { pub line: String, pub script: Option<Script>, pub writes: Writes,
                       pub why: String, pub interactive: bool, pub timeout_s: u64 }
  pub(crate) fn vet_script(body: &str) -> Result<(), VetError>
  pub const SCRIPT_MAX_BYTES: usize = 16 * 1024; pub const SCRIPT_MAX_LINES: usize = 400;
  ```
  `line` is empty when `script` is `Some`. Wire JSON from the model: `{"tool":"run","line":…}` or `{"tool":"run","script":{"lang":"python","body":…}}`, plus `"writes":"out"|"here"`.

- [ ] **Step 1: Failing tests:** `run_takes_a_line_or_a_script_never_both` (both → `BadArguments`; neither → `BadArguments`; script only → `Ok` with `line == ""`); `writes_defaults_to_out` (absent → `Writes::Out`; `"here"` → `Here`; `"x"` → `BadArguments`); `a_script_is_vetted` (`"a\nb\tc"` ok; `\u{1b}`, `\u{202e}`, `\u{200b}`, 16 KiB + 1 byte, 401 lines → `BadArguments`); `powershell_only_on_windows_sh_never_there` (cfg-gated both ways); `a_script_is_never_interactive` (`interactive: true` with a script → `interactive == false`).
- [ ] **Step 2:** `just t norte-core` → fail.
- [ ] **Step 3:** Implement; `vet_script` applies `vet_command`'s character rules to each `\n`-separated line, with `\t` also allowed.
- [ ] **Step 4:** green.
- [ ] **Step 5:** Commit `feat(core): run takes a script and a writes mode`.

### Task 3: The wire

**Files:**
- Modify: `crates/norte-proto/src/methods.rs`, `crates/norte-proto/tests/golden_types.rs`, `crates/norte-proto/tests/golden/types/*.json`, `docs/schema/proto.schema.json`; every exhaustive `match` on `AiRunEvent` (`rg "AiRunEvent::CommandDone" crates`)
- Test: proto goldens

**Interfaces:**
- Produces (all `serde(default)` where optional):
  - `AiRunAsk::Command` gains `script: Option<AiScript>`, `writes: AiWrites`, `file_text: Option<String>`, `file_cut: bool`.
  - `pub struct AiScript { pub lang: AiScriptLang, pub body: String }`; `pub enum AiScriptLang { Sh, Python, Powershell, #[serde(other)] Unknown }` (snake_case).
  - `pub enum AiWrites { Here, Out }` — **`#[default] Here`**: a daemon from before this sends no field and writes in place.
  - `AiRunEvent::Imported { step: u32, files: Vec<VPath>, renamed: u32, skipped: u32, left_out: u32, undo: Option<AiUndoRange> }`; `pub struct AiUndoRange { pub seq: i64, pub upto_seq: i64 }`.
- Rustdoc on each says what an N-1 client sees (CLAUDE.md checklist).

- [ ] **Step 1:** Golden cases first: `ai_run_ask_command_script.json` (script + out + file_text), `ai_run_event_imported.json`, one fixture per `AiScriptLang` and `AiWrites` value; add to `golden_types.rs`.
- [ ] **Step 2:** `just t norte-proto` → fail (types missing).
- [ ] **Step 3:** Types + matches (Imported in norte-frontend's `on_events` as a no-op until Task 9; TUI/ui-host summary arms likewise).
- [ ] **Step 4:** `NORTE_UPDATE_SCHEMA=1 just t norte-proto` then `just t norte-proto`, `cargo test -p norte-proto --doc` → green.
- [ ] **Step 5:** Dispatch `protocol-guardian` (background) on this commit range; commit `feat(proto): run scripts, the writes mode and the import event`.

### Task 4: The lexer learns `$OUT` and the file a line runs

**Files:**
- Modify: `crates/norte-core/src/ai_cmd/lex.rs`, `classify.rs`
- Test: their unit tests

**Interfaces:**
- Produces: `Redirect::Scratch` (between `DevNull` and `In`): an out-target word that is `$OUT/…`, `"$OUT/…"`, `${OUT}/…`, or exactly `$OUT`/`${OUT}` followed by `/`. `Where` gains `pub out_mode: bool`. In `class`: `Redirect::Scratch` counts as `Redirect::File` unless `at.out_mode`; an ARGUMENT `$OUT…` is unchanged (arguments were never judged for `$`, except metadata paths, which stay as they are). Program position `$OUT/x` stays dangerous.
- `pub(crate) fn file_it_runs(parts: &[Part], at: &Where<'_>) -> Option<VPath>`: the first part whose program is in `lists::SHELLS` (or `.`/`source`) with a non-flag argument that resolves to a path under `at.cwd`.

- [ ] **Step 1: Failing tests:** `out_redirect_is_scratch` (`x > "$OUT/a"`, `x >${OUT}/a`, `x 2>$OUT/e` → `Scratch`; `x > $OUTX/a`, `x > $HOME/a` → `File`); `scratch_redirect_is_not_dangerous_only_in_out_mode` (`sort f > "$OUT/s"`: `out_mode` → `Content`-or-`Other` per `sort`, not `Dangerous`; `!out_mode` → `Dangerous`); `a_line_names_the_file_it_runs` (`sh x.sh` → `cwd/x.sh`; `python3 -u y.py a` → `cwd/y.py`; `. ./z` → `cwd/z`; `python3 -c 'p'` → `None`; `sh /etc/x` → `None`).
- [ ] **Step 2:** `just t norte-core` → fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** green.
- [ ] **Step 5:** Commit `feat(core): the lexer knows $OUT and the file a line runs`.

### Task 5: Running a script, and the `out` sandbox

**Files:**
- Modify: `crates/norte-core/src/ai_cmd/exec.rs`
- Test: `exec.rs` unit tests; `crates/norte-core/tests/ai_run_commands.rs` (bwrap tests skip without bwrap, as the existing ones)

**Interfaces:**
- Produces:
  ```rust
  pub(crate) enum Runnable<'a> { Line(&'a str), Script { interpreter: &'a Path, file: &'a Path } }
  pub(crate) struct OutDir { pub host: PathBuf, pub inside: PathBuf } // inside = /tmp/norte-out under bwrap, = host without
  pub(crate) fn argv(what: &Runnable<'_>, cwd: &Path, sandbox: Option<&Sandbox>, out: Option<&OutDir>) -> (OsString, Vec<OsString>)
  pub(crate) fn interpreter(lang: ScriptLang, path: Option<&OsStr>) -> Option<PathBuf> // blocking
  pub(crate) fn run_env(base: Vec<(OsString, OsString)>, out: Option<&OutDir>, sandboxed: bool) -> Vec<(OsString, OsString)>
  ```
- Under bwrap with `out`: `--ro-bind cwd cwd` instead of `--bind` (and no `layers`, nothing is writable to take back), the script file `--ro-bind` at `/tmp/norte-script.<ext>`, then `--bind host /tmp/norte-out` AFTER `--tmpfs /tmp` and after the `hidden` tmpfs mounts (the scratch lives in the state dir, which is hidden). `run_env` adds `OUT`, and under bwrap the four `XDG_*` as `/tmp/xdg/{config,cache,data,state}` (created with `--dir`).

- [ ] **Step 1: Failing tests (unit, no bwrap needed, inspect argv):** `out_mode_binds_the_folder_read_only_and_out_writable` (`--ro-bind cwd cwd` present, `--bind cwd cwd` absent, `--bind host /tmp/norte-out` after every `--tmpfs`); `here_mode_is_unchanged` (same argv as today's line test); `a_script_runs_its_interpreter_on_the_bound_file`; `run_env_sets_out_and_xdg_only_under_bwrap`; `interpreter_prefers_python3`. Integration (bwrap): `a_script_writes_to_out_and_not_to_the_folder` (script `echo a > x; echo b > "$OUT/y"` → `x` absent, `y` in scratch); `a_script_is_killed_at_its_timeout_and_imports_nothing` (`sleep 30`, `timeout_s: 1`).
- [ ] **Step 2:** `just t norte-core` → fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** green.
- [ ] **Step 5:** Commit `feat(core): scripts run, and out mode reads the folder only`.

### Task 6: Bringing `$OUT` in

**Files:**
- Create: `crates/norte-core/src/ai_cmd/import.rs`
- Modify: `crates/norte-core/src/ai_cmd/mod.rs`, `crates/norte-core/src/daemon` start-up (sweep), `ai_cmd/engine.rs` (scratch lifecycle)
- Test: `crates/norte-core/tests/ai_run_import.rs` (new; add its `#[path] mod` line to `tests/it.rs`)

**Interfaces:**
- Produces:
  ```rust
  pub(crate) const IMPORT_MAX_FILES: usize = 1000; pub(crate) const IMPORT_MAX_BYTES: u64 = 4 << 30;
  pub(crate) struct Scratch { pub dir: PathBuf } // state_dir/ai-out/<task id>, 0700; Drop removes it (spawn_blocking)
  impl Engine {
    pub(crate) async fn ai_scratch(&self, id: TaskId) -> Result<Scratch, Error>;
    pub(crate) async fn ai_import(&self, scratch: &Scratch, into: &VPath, actor: &Actor, cancel: &CancellationToken)
        -> Result<Imported, Error>;
  }
  pub(crate) struct Imported { pub files: Vec<VPath>, pub renamed: u32, pub skipped: u32, pub left_out: u32 }
  pub(crate) fn sweep_scratch(state_dir: &Path) // blocking, at daemon start
  ```
- `ai_import` walks the scratch (no-follow `symlink_metadata`), counts files and bytes against the caps (in walk order; past either cap, the rest are `left_out`), skips non-regular non-dir entries (`skipped`), refuses a top-level name starting with `.norte-partial` (`skipped`), then for each kept top-level entry calls `copy_with_as(entry, into, TransferOptions { on_collision: CollisionPolicy::Rename, symlinks: SymlinkPolicy::Skip, .. }, actor)` and joins it under `cancel`. `renamed` = files whose final name differs. Verify in Step 3 that the state dir as a SOURCE passes the policy gate for `Actor::User`; if not, record a ruling and read through `norte-vfs-local` directly with the same journaling.

- [ ] **Step 1: Failing tests:** `import_brings_files_and_folders` (`a.pdf`, `sub/b.txt` → both in the folder, `files` lists them); `a_taken_name_is_renamed_not_overwritten` (folder has `a.pdf` → new `a (2).pdf`, old intact, `renamed == 1`); `links_and_fifos_are_skipped`; `caps_leave_the_rest_out` (1001 empty files → 1000 in, `left_out == 1`); `import_keeps_odd_names_and_refuses_staging_ones` (non-UTF-8 name from the testkit corpus byte-exact; `.norte-partial.x` skipped); `import_into_a_folder_gone_reports_it`; `one_undo_takes_the_whole_import` (`undo_after { seq: before, upto_seq: after }` trashes them all); `the_scratch_is_removed_and_swept`.
- [ ] **Step 2:** `just t norte-core` → fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** green.
- [ ] **Step 5:** Dispatch `security-reviewer` (background) on Tasks 4–6 (sandbox order, `$OUT` lexing, import walk); commit `feat(core): what a command leaves in $OUT comes in as undoable files`.

### Task 7: Wiring it into `ai_command`

**Files:**
- Modify: `crates/norte-core/src/ai_cmd/engine.rs`, `crates/norte-core/src/ai_consent.rs`, `crates/norte-core/src/ai_chat.rs` (the run paragraph, spec §4)
- Test: `crates/norte-core/tests/ai_run_commands.rs`

**Interfaces:**
- Consumes: Tasks 1–6.
- `ai_command`: a script skips the lexer (judged one `Class::Content` part, program = the lang name, `offers_always = false`); `Where.out_mode = args.writes == Out`; the card carries `script`, `writes`, and `file_text` from `file_it_runs` (read with `read_upto(…, 16 KiB)`, lossy for display, `file_cut` when longer); the script body is written to a file in the scratch's sibling `script/` dir (never in `$OUT`); `journal_command` now returns `Option<i64>` (its seq) and records `writes` and, for a script, `sha256(body)` instead of the line; after `run_as_task`: if `killed` is `None` and mode is `Out`, `ai_import`, then send `AiRunEvent::Imported` with `undo = Some(AiUndoRange { seq: command_seq, upto_seq: journal head })` when any file came in; `result_text` gains the import lines (`added: …; renamed …; skipped …; left out …`) or `timed out; nothing was added; split the job or raise timeout_s`.
- `CommandGrant` gains `#[serde(default)] mode: Option<String>` (`None` = granted before modes = covers both); `covers_command(program, provider, here, writes)`; `grant_command(…, writes)`.

- [ ] **Step 1: Failing tests:** `a_script_asks_and_never_offers_always`; `the_card_shows_the_file_a_line_runs` (`sh x.sh` with `x.sh` = `echo hi` → `file_text == Some("echo hi\n")`; 20 KiB file → `file_cut`); `out_mode_imports_and_the_event_says_so` (line `printf a > "$OUT/a.txt"` → `Imported{files:[…/a.txt]}`, result text names it); `here_mode_imports_nothing`; `an_old_grant_covers_both_modes_a_new_out_grant_only_out`; `the_prompt_tells_out_and_here` (prompt contains `$OUT`, `writes: here`, and none of the words `pdf`, `image`, `payslip`).
- [ ] **Step 2:** `just t norte-core` → fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `just t norte-core`, `just c`, `cargo test -p norte-core --doc` → green.
- [ ] **Step 5:** Apply Task 3/6 reviewer findings (Critical/Important) in this pass; commit `feat(core): run scripts and import $OUT in the assistant`. Run `just ci-fast` once (mid-plan gate).

### Task 8: Images — GIF and the provider's limits

**Files:**
- Modify: `crates/norte-ai/src/provider.rs` (+ each provider), `crates/norte-core/src/ai_text.rs` (`kind_of`), `crates/norte-core/src/ai_read.rs` (`ai_content`, `ReadCtx`)
- Test: `ai_text.rs`, `ai_read.rs` tests

**Interfaces:**
- Produces: `pub struct AttachLimits { pub image_mimes: &'static [&'static str], pub image_max: u64, pub pdf_max: u64 }` and `fn attach_limits(&self) -> AttachLimits` on `AiProvider` with a default of `["image/png","image/jpeg","image/webp","image/gif"]`, 5 MiB, 32 MiB; each provider overrides from its documentation (builder's call, cite the page in a comment). `ReadCtx` gains `limits: AttachLimits`. `kind_of` detects `GIF87a`/`GIF89a`.
- Reasons (English, to the model): `too large for this model ({n} MB, limit {m} MB); make a smaller copy into $OUT first` and `not a format this model takes ({mime}); convert a copy into $OUT first`.

- [ ] **Step 1: Failing tests:** `gif_is_an_image`; `an_image_over_the_limit_is_not_read_and_says_why`; `a_mime_the_provider_does_not_take_says_convert` (`image/gif` with a provider whose list lacks it).
- [ ] **Step 2:** `just t norte-core` (and `norte-ai`) → fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** green.
- [ ] **Step 5:** Commit `feat(core): images the model cannot take say how to fix it`.

### Task 9: The frontend model — card and import turn

**Files:**
- Modify: `crates/norte-frontend/src/assistant.rs`, `i18n/en/*.ftl`, `i18n/es/*.ftl` (the assistant file)
- Test: `assistant.rs` tests

**Interfaces:**
- Produces: `Turn::Imported { files: Vec<VPath>, renamed: u32, skipped: u32, left_out: u32, undo: Option<AiUndoRange> }`, pushed on `AiRunEvent::Imported` (live, then landed like `Table`, excluded from the messages sent back); `pub fn imported_summary(t: &Turn, lang) -> String`; card text helpers `pub fn card_writes_line(writes: AiWrites, sandboxed: bool, lang) -> String` and the script/file body as masked lines (`crate::display_name` per line).
- Keys (both locales): `assistant-imported = { $n } new files` (+ renamed/skipped/left-out variants), `assistant-card-writes-out` (`Results go to new files you can undo`), `assistant-card-writes-out-open` (`Not isolated: it could also change files in this folder`), `assistant-card-writes-here` (`Writes in this folder — cannot be undone`), `assistant-card-script = { $lang } script`, `assistant-card-runs-file = Runs this file:`, `assistant-card-cut = … cut`.

- [ ] **Step 1: Failing tests:** `an_import_is_a_turn_with_its_undo`; `a_cancelled_run_keeps_no_import_turn_unlanded`; `the_card_says_where_it_writes` (three cases); `script_lines_are_masked` (`\u{202e}` never reaches the lines).
- [ ] **Step 2:** `just t norte-frontend` → fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** green (`norte-frontend` and `norte-i18n`).
- [ ] **Step 5:** Commit `feat(frontend): the script card and the import turn`.

### Task 10: TUI

**Files:**
- Modify: `crates/norte-tui/src/ui/assistant_panel.rs`, the TUI assistant controller (where `assistant_unfold` / Apply live), every preset if a key is added
- Test: `crates/norte-tui` assistant tests

**Interfaces:**
- The card shows the script (or file text) under the line, at most 12 lines with `… N more` and scroll on the card's existing keys; the writes line in its role colour (warning for `here` and not-isolated). The import turn paints `imported_summary`; Undo on it is the existing turn action (Enter/Apply on the selected turn), which calls `journal.undo_after { seq, upto_seq }` after a confirm listing `journal.list` entries in that range. No new key ⇒ no preset change.

- [ ] **Step 1: Failing tests:** `the_card_paints_the_script_and_where_it_writes`; `apply_on_an_import_asks_then_undoes_the_range`.
- [ ] **Step 2:** `just t norte-tui` → fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** green.
- [ ] **Step 5:** Commit `feat(tui): the script card and undoing an import`.

### Task 11: Window

**Files:**
- Modify: `crates/norte-ui-host/src/dto.rs`, `controller/assistant.rs`, `bridge.rs` (132), `crates/norte-gui-tauri/ui/src/types.ts` (132), `render/assistant.ts`, `style.css`, `ui/tests/*`, `crates/norte-ui-host/tests/golden/envelope.json`
- Test: ui-host controller tests; vitest

**Interfaces:**
- DTO: the card view gains `script: Option<String>` (lang label), `body: Vec<String>` (masked, clamped to 400 lines), `writes_line: String`, `writes_warn: bool`; `AssistantTurnView` kind `imported` with `text` = summary and an `undo` action (`assistant_undo_import { slot_id, turn }`) that runs the same confirm + `undo_after` as the TUI.

- [ ] **Step 1: Failing tests:** ui-host `a_script_card_reaches_the_window`, `undo_on_an_import_runs_the_range`; vitest "paints the script body as text" and "the import line has an Undo button".
- [ ] **Step 2:** `just t norte-ui-host`; `npm --prefix crates/norte-gui-tauri/ui test` → fail.
- [ ] **Step 3:** Implement; `NORTE_BLESS=1` for `envelope.json`.
- [ ] **Step 4:** `just t norte-ui-host`, `just gui-ci` → green.
- [ ] **Step 5:** Commit `feat(gui): the script card and undoing an import`.

### Task 12: ADR, help, changelog

**Files:**
- Create: `docs/adr/0203-the-assistant-runs-scripts-and-writes-to-out.md` (+ README row)
- Modify: `norte-help/topics/{en,es}/` (the assistant topic: scripts, `$OUT`, undo), `CHANGELOG.md`, the `norte-cli` help golden
- Test: `NORTE_UPDATE_GOLDEN=1 just t norte-cli`, then `just t norte-cli`

- [ ] **Step 1:** ADR 0203: context (Oscar's "cualquier tarea"), options A/B/C and out/only-out/anywhere, decision, the four builder-check calls, consequences (no isolation off Linux; a script loading other code is the reader's judgment; old grants cover both modes).
- [ ] **Step 2:** Help topic sections in both locales; CHANGELOG under Unreleased.
- [ ] **Step 3:** `NORTE_UPDATE_GOLDEN=1 just t norte-cli` then `just t norte-cli` → green.
- [ ] **Step 4:** Commit `docs: scripts and $OUT — ADR 0203, help and changelog`.

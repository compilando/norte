# The assistant runs commands, with permission — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In `ai.run` the model calls a `run` tool. norte checks the line and asks the reader when it must (once / always `<program>` here / no + a note). The daemon then runs the line as a cancellable task, sandboxed with bwrap on Linux, and the exit code and capped output go back to the model, which continues. Interactive lines go to a terminal tab as ADR 0198 does today.

**Architecture:** There is one new core module, `crates/norte-core/src/ai_cmd/`, with three parts:
- `lex.rs` splits the line into parts;
- `classify.rs` with `lists.rs` decides each part's class;
- `exec.rs` builds the command line (sh/pwsh, bwrap), spawns it, caps its output and kills its process group.

`ai_run.rs` dispatches `ToolCall::Run` to `Engine::ai_command`. That reuses ADR 0200's `Reading::ask` (now able to carry a note), the consent store (now with a second kind of grant), and `Egress`. The command is its own `TaskKind::AiCommand` task, and the run's cancel token is linked to it.

The frontends extend the shared `norte-frontend::assistant` state with a command card, a note input, a live tail and the handover. The TUI and ui-host/renderer paint it.

**Tech Stack:** Rust (norte-proto, norte-core, norte-config, norte-client, norte-frontend, norte-tui, norte-ui-host), TypeScript renderer, Fluent. No new crate; `rustix` gains its `process` feature for a safe `kill_process_group`.

**Spec:** `docs/superpowers/specs/2026-12-21-assistant-runs-commands-design.md` (approved 2026-12-21). It builds on ADR 0198, ADR 0199 and ADR 0200, and on plan 4a (`docs/superpowers/plans/2026-12-20-assistant-documents-read-consent.md`), whose `Reading`/`Ask` machinery this extends.

## Global Constraints

- Everything is generalist. No behaviour is specific to a program beyond the fixed lists in `ai_cmd/lists.rs`, and every list entry has its own test row.
- `run` arguments: `line`, `why`, `interactive` (bool), `timeout_s` (0 means the default of 120; the maximum is 600).
- `[ai] commands = "ask" | "off"`, default `"ask"`. `"off"` removes the `run` tool.
- Classes are dangerous, metadata-only, content, covered and other.
  - Dangerous and content parts ask every time and never offer "always". Answering "always" to them is refused (`AnswerError::AlwaysNotOffered`).
  - A metadata-only part does not ask, but only when every path argument is `within()` the panes and outside `denied_prefixes`.
  - Anything the lexer does not understand (`$(`, a backtick, `<(`, `>(`, `<<`, `eval`, unbalanced quotes) makes the line dangerous.
- A grant is (program, provider, folder). Its folder covers subfolders. It is not tied to a skill. It lives in the same `ai-consent.json` file, and an old file (no `commands` key) still loads.
- `local_only` with a remote provider means only a fully metadata-only line runs. A remote `here` (a scheme other than `file`) means `run` refuses.
- Execution:
  - The shell is `sh -c` on Unix. On Windows it is `pwsh -NoProfile -NonInteractive -Command`, falling back to `powershell.exe`.
  - stdin is null.
  - The environment drops every name containing (case-insensitive) `KEY`, `TOKEN`, `SECRET`, `PASSWORD`, `PASSWD`, `CREDENTIAL` or `AUTH`, plus `NORTE_*`.
  - The command runs in its own process group, and a kill kills the group.
- Output is capped at 30 000 bytes: the head 15 000, then `[… N bytes cut …]`, then the tail 15 000. It is decoded lossily. It reaches the model between `read`'s DATA markers, with the run's nonce.
- Egress: the output bytes sent (after the cut) are added to `Reading`'s bytes, and `files` is unchanged. Metadata-only output is not counted. It never counts toward a `Cap`.
- Journal: one `Irreversible` entry per executed command, op `"command"`, with the reason "a shell command; norte cannot know what it changed". The `path` is the working folder, and the line, exit code and sandbox flag go in `reversal_ref` as JSON.
- Sandbox (Linux, `bwrap` on `PATH`):
  - `--ro-bind / /`, `--dev /dev`, `--proc /proc`;
  - `--bind <cwd> <cwd>` and `--bind <tmp> <tmp>`;
  - `--tmpfs` over each denied prefix that exists and over norte's config and state dirs;
  - `--unshare-pid --die-with-parent --new-session`;
  - the network is shared.
  - Without bwrap, a line whose text names a denied prefix or norte's config or state dir is refused before asking.
- The interactive list is: `sudo` without `-n`, `su`, `ssh` with only a host, `vim`, `vi`, `nvim`, `nano`, `emacs`, `less`, `more`, `man`, `top`, `htop`, `watch`, and `python`/`python3`/`node`/`irb`/`psql`/`mysql`/`sqlite3` with no arguments. An interactive line, or one where the model sets `interactive`, is handed over (`AiRunEvent::Handover`) and never asks.
- Protocol stays **1.1.0** (additive). The bridge goes **129 → 130**.
  - `protocol-guardian` reviews Task 1.
  - `security-reviewer` reviews Tasks 2–6 together (journal, policy, a new path to the filesystem) before Task 6 is committed. Meanwhile Task 7 starts, per CLAUDE.md "do not spend them waiting".
- Hard rule 9 gets an explicit exception in the new ADR **0201**, and its text in `CLAUDE.md` points at it.
- Every user-facing string is in Fluent, in both locales. No new key binding: the card answers with 1/2/3, and Esc during a running command is the panel's existing cancel.

## Review Focus

1. **A command that never exits and ignores SIGTERM** (`sleep 9999 & wait`, `yes | head -c 1G`): the timeout and the cancel kill the whole group, the step ends "killed", the run continues, and no child is left. Pinned in Task 4 (`a_cancel_kills_the_whole_group`, `the_timeout_kills_a_command_that_ignores_term`).
2. **Huge or binary output** (`cat /dev/urandom | head -c 50M`, invalid UTF-8): at most 30 000 bytes go to the model, the cut says how much, and memory stays bounded while reading. Pinned in Task 4 (`output_keeps_head_and_tail_and_says_the_cut`, `reading_is_bounded_while_the_command_runs`).
3. **A line that hides a second command** (`ls; rm -rf ~`, `ls $(rm x)`, `ls && echo > f`, quotes containing `;`): every real part is classified, quoted operators are not split, and the unparseable case is dangerous. Pinned in Task 2 (`quoted_operators_do_not_split`, `substitution_makes_it_dangerous`, `a_redirection_makes_any_program_dangerous`).
4. **A grant answered for a compound line**: "always" stores one grant per uncovered *other* program and never one for `rm` or `cat`. A later line with one uncovered program asks again. Pinned in Task 6 (`always_grants_only_the_other_programs`).
5. **The reader takes long to answer or cancels during the card or the command**: waiting does not spend a deadline. Cancelling the run during the command kills it, and the run ends `Cancelled` with its egress said. Pinned in Task 6 (`cancelling_the_run_kills_the_command`).

---

### Task 1: Wire and config

**Files:**
- Modify: `crates/norte-proto/src/methods.rs` (`AiRunEvent` ~3956, `AiRunAsk` ~4053, `AiAnswerParams` ~4169, `AiConsentInfo` ~4214, `AiConsentRevokeParams` ~4257)
- Modify: `crates/norte-proto/src/task.rs` (`TaskKind`, next to `AiRun` ~231)
- Modify: `crates/norte-proto/tests/golden_types.rs`, `tests/golden/types/*.json`, `docs/schema/proto.schema.json`
- Modify: `crates/norte-config/src/{load.rs,schema.rs}` (`[ai] commands`), `crates/norte-core/src/ai.rs` (`AiConfig.commands`), `docs/schema/norte.schema.json`
- Modify: `crates/norte-client/src/remote/mod.rs` (`ai_answer` carries the note)

**Interfaces — Produces:**
```rust
// AiRunEvent::Step gains:  #[serde(default, skip_serializing_if = "Option::is_none")] task: Option<TaskId>
// AiRunEvent::StepDone gains: exit: Option<i32>, killed: Option<AiCommandKill>, sandboxed: bool (all serde default)
AiRunEvent::Output { step: u32, lines: Vec<String> }        // last ≤ 5 lines, ≤ 4 events/s
AiRunEvent::Handover { line: String, shell: String }
AiRunAsk::Command { line: String, cwd: VPath, why: String, provider: String,
                    sandboxed: bool, offers_always: bool, programs: Vec<String> } // programs = what "always" would grant
pub enum AiCommandKill { Timeout, Cancel, #[serde(other)] Unknown }
// AiAnswerParams gains: #[serde(default, skip_serializing_if = "Option::is_none")] note: Option<String>  (≤ 500 chars, else INVALID_PARAMS)
pub enum AiConsentKind { #[default] Content, Command, #[serde(other)] Unknown }
// AiConsentInfo and AiConsentRevokeParams gain: #[serde(default)] kind: AiConsentKind,
//   #[serde(default, skip_serializing_if = "String::is_empty")] program: String   (skill = "" for Command)
TaskKind::AiCommand
// norte-config: [ai] commands: Option<AiCommandsMode> (Ask | Off); AiConfig.commands: AiCommandsMode (default Ask)
```

- [ ] **Step 1:** Add one golden case per new variant and value: `AiRunAsk::Command`, `AiRunEvent::{Output,Handover}`, `AiCommandKill::{Timeout,Cancel}`, `AiConsentKind::{Content,Command}`, `AiAnswerParams` with and without a note, `TaskKind::AiCommand`. Add a round-trip test, `an_old_consent_info_reads_as_content`: `{"skill":"read","provider":"p","root":"file:///d","granted_ms":0}` deserialises with `kind == Content` and `program == ""`.
- [ ] **Step 2:** Run `just t norte-proto`. Expected: FAIL (types missing).
- [ ] **Step 3:** Add the types, with rustdoc and a doctest on each public item. The rustdoc of `AiRunAsk::Command` says `No` is the safe answer.
- [ ] **Step 4:** Run `NORTE_UPDATE_SCHEMA=1 just t norte-proto`, then `just t norte-proto` without the variable. Expected: PASS.
- [ ] **Step 5:** Add the config key with a test in `load.rs` (`commands = "off"` parses; absent means `Ask`). Regenerate `norte.schema.json` (`NORTE_UPDATE_SCHEMA=1 cargo nextest run -p norte-tui schemas --features norte-tui/schema`). Follow every exhaustive `match` the compiler names (`cargo check --workspace --all-targets`). Run `cargo test --workspace --exclude norte-gui-tauri --doc`.
- [ ] **Step 6:** Dispatch `protocol-guardian` with the diff and this question: "Is adding fields to `Step`/`StepDone` and a `note` to `AiAnswerParams` additive for a 1.1.0 peer, and is `kind` defaulting to `Content` safe for a store written by plan 4a?" Start Task 2 while it reviews. Apply its findings before committing Task 1.
- [ ] **Step 7:** Commit `feat(proto): run tool wire — command ask, handover, output, command grants`.

### Task 2: Lexer and classifier

**Files:**
- Create: `crates/norte-core/src/ai_cmd/mod.rs`, `ai_cmd/lex.rs`, `ai_cmd/lists.rs`, `ai_cmd/classify.rs`
- Modify: `crates/norte-core/src/lib.rs` (`mod ai_cmd;`)

**Interfaces — Produces:**
```rust
pub(crate) struct Part { pub words: Vec<String>, pub redirect: Option<Redirect> } // words unquoted
pub(crate) enum Redirect { DevNull, File }        // any > >> >| 2> &> ; DevNull only when target is /dev/null
pub(crate) fn split(line: &str) -> Result<Vec<Part>, Unparsed>;
pub(crate) enum Class { Dangerous, Metadata, Content, Other }
pub(crate) struct Judged { pub class: Class, pub program: String, pub interactive: bool }
pub(crate) struct Where<'a> { pub cwd: &'a VPath, pub home: Option<&'a VPath>, pub roots: &'a [&'a VPath], pub denied: &'a [VPath] }
pub(crate) fn judge(part: &Part, at: &Where<'_>) -> Judged;
pub(crate) fn judge_line(line: &str, at: &Where<'_>) -> Vec<Judged>;  // Unparsed → one Dangerous with program "?"
```
`program` strips leading `VAR=v` words and the wrappers `env`, `command`, `nice`, `nohup`, `time`, `timeout <n>`, `stdbuf …`. For the subcommand programs (`git`, `cargo`, `npm`, `pnpm`, `yarn`, `docker`, `podman`, `kubectl`, `apt`, `dnf`, `pacman`, `systemctl`, `brew`, `pip`, `go`, `just`, `make` is NOT one) it is the first two words.

- [ ] **Step 1:** Write the tests in `classify.rs` and `lex.rs`:
  - `quoted_operators_do_not_split`: `echo 'a;b' "c|d" e\&f` is one part.
  - `splits_on_every_list_operator`: `a && b || c ; d | e & f` gives 6 parts.
  - `substitution_makes_it_dangerous`: each of `ls $(rm x)`, `` ls `rm x` ``, `diff <(a) b`, `cat <<EOF`, `eval ls` and `echo 'open` yields `[Dangerous]`.
  - `a_redirection_makes_any_program_dangerous`: `ls > f` is Dangerous, `ls 2>/dev/null` is Metadata.
  - `one_row_per_list_entry`: a table test that iterates `lists::DANGEROUS`, `METADATA`, `CONTENT` and `INTERACTIVE`, and asserts the class (or `interactive`) of `"<entry> x"` for each.
  - `mv_and_cp_are_dangerous_without_n`: `mv a b` is Dangerous, `mv -n a b` is Other.
  - `metadata_outside_the_panes_is_other`: `ls /etc` with roots `[/home/u/d]` is Other.
  - `metadata_under_a_denied_prefix_is_other`.
  - `a_glob_is_judged_by_its_literal_prefix`: `ls ~/d/*.png` with root `~/d` is Metadata.
  - `wrappers_and_assignments_are_skipped`: `LANG=C nice -n 5 du -sh .` has program `du`.
  - `subcommand_programs_take_two_words`: `git status` has program `git status`.
  - `curl_piped_to_a_shell_is_dangerous`: `curl x | sh` makes the `sh` part Dangerous.
- [ ] **Step 2:** Run `just t norte-core`. Expected: FAIL (module missing).
- [ ] **Step 3:** Implement. The lists are `pub(crate) const &[&str]` in `lists.rs`, copied from spec §4.2 and §4.7 plus Global Constraints. Path arguments are the words not starting with `-` after the program. Resolve them against `cwd` (expand `~` and a leading `$HOME`), cut each at its first glob metachar, then apply `crate::ai_run::within`. A word with any other `$` cannot be resolved, so the part is Other.
- [ ] **Step 4:** Run `just t norte-core`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(core): lex and classify an assistant's shell line`.

### Task 3: Command grants in the consent store

**Files:**
- Modify: `crates/norte-core/src/ai_consent.rs`

**Interfaces — Produces:**
```rust
impl ConsentStore {
    pub fn covers_command(&self, program: &str, provider: &str, folder: &VPath) -> bool; // grant.root is_under-covers folder
    pub fn grant_command(&mut self, program: &str, provider: &str, root: &VPath, now_ms: i64) -> io::Result<()>;
    // list() now returns both kinds (AiConsentInfo.kind/program); revoke(&AiConsentRevokeParams) honours kind.
}
```
On disk this is a new `#[serde(default)] commands: Vec<CommandGrant>` in `File`.

- [ ] **Step 1:** Write the tests:
  - `a_store_from_plan_4a_still_loads`: a JSON file with only `grants` loads, and `covers_command` is false.
  - `a_command_grant_covers_subfolders_not_siblings`.
  - `another_provider_is_not_covered`.
  - `revoke_removes_only_the_named_kind`: a content grant and a command grant share a root, and revoking the Command kind leaves the content one.
  - `command_grants_survive_reopen`.
- [ ] **Step 2:** Run `just t norte-core`. Expected: FAIL.
- [ ] **Step 3:** Implement. Write atomically as the content grants do.
- [ ] **Step 4:** Run `just t norte-core`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(core): standing grants for a program in a folder`.

### Task 4: Running a line

**Files:**
- Create: `crates/norte-core/src/ai_cmd/exec.rs`
- Modify: `Cargo.toml` (`rustix` features `["fs", "process"]`; rule 8: same crate, already a dependency, safe group kill instead of `unsafe libc::killpg`)

**Interfaces — Produces:**
```rust
pub(crate) const OUTPUT_MAX: usize = 30_000;
pub(crate) const TIMEOUT_DEFAULT_S: u64 = 120;
pub(crate) const TIMEOUT_MAX_S: u64 = 600;
pub(crate) struct Sandbox { pub bwrap: PathBuf, pub writable: Vec<PathBuf>, pub hidden: Vec<PathBuf> }
pub(crate) fn find_bwrap() -> Option<PathBuf>;          // PATH lookup; called via spawn_blocking
pub(crate) fn argv(line: &str, cwd: &Path, sandbox: Option<&Sandbox>) -> (OsString, Vec<OsString>);
pub(crate) fn scrubbed_env() -> Vec<(OsString, OsString)>;
pub(crate) struct Ran { pub exit: Option<i32>, pub killed: Option<AiCommandKill>, pub ms: u64,
                        pub output: Vec<u8>, pub cut: u64 }
pub(crate) async fn run_line(argv: (OsString, Vec<OsString>), cwd: &Path, env: Vec<(OsString, OsString)>,
                             timeout: Duration, cancel: &CancellationToken,
                             tail: &mpsc::Sender<Vec<String>>) -> io::Result<Ran>;
pub(crate) fn capped(head: &[u8], tail: &[u8], cut: u64) -> Vec<u8>; // head ≤ 15 000, tail ≤ 15 000
```
Reading uses one task per stream, merged by arrival order into a head buffer (the first 15 000 bytes) and a ring tail (the last 15 000), counting what falls between them. Memory is bounded whatever the output size. The live tail goes to `tail` at most every 250 ms.

- [ ] **Step 1:** Write the tests (Unix-gated where they spawn `sh`):
  - `argv_without_sandbox_is_sh_c`.
  - `argv_with_sandbox_binds_cwd_and_tmp_and_hides_denied`: asserts the exact `--ro-bind / /`, `--bind cwd cwd` and `--tmpfs <denied>` sequence, plus `--unshare-pid --die-with-parent --new-session`.
  - `scrubbed_env_drops_secrets_and_norte`: set `MY_API_KEY`, `GH_TOKEN`, `NORTE_X` and `PATH`; only `PATH` survives.
  - `output_keeps_head_and_tail_and_says_the_cut`: `head -c 100000 /dev/zero | tr '\0' a` gives `output.len() <= 30_000 + marker` and `cut == 70_000`.
  - `reading_is_bounded_while_the_command_runs`: 50 MB through the reader with no growth past 2 × `OUTPUT_MAX` in the buffers (assert on the buffers' capacity).
  - `exit_code_is_reported`: `exit 3` gives `Some(3)`.
  - `stdin_is_closed`: `cat` returns at once with exit 0.
  - `the_timeout_kills_a_command_that_ignores_term`: `trap '' TERM; sleep 30` with a 1 s timeout gives `killed == Some(Timeout)` in under 5 s.
  - `a_cancel_kills_the_whole_group`: `sleep 30 & sleep 30; wait` cancelled; afterwards no process with that group id exists (`rustix::process::getpgid` fails or `kill(pid, 0)` says ESRCH).
  - `bwrap_hides_a_denied_folder`: skipped when `find_bwrap()` is None. `ls <denied>` inside the sandbox lists nothing, and `touch <outside>` fails.
- [ ] **Step 2:** Run `just t norte-core`. Expected: FAIL.
- [ ] **Step 3:** Implement. Spawn with `tokio::process::Command`, `process_group(0)` (Unix), `kill_on_drop(true)`, stdin `Stdio::null()`. To kill: `rustix::process::kill_process_group(pgid, Signal::Term)`, then `Kill` after 2 s. On Windows, use `taskkill /T /F /PID`.
- [ ] **Step 4:** Run `just t norte-core`. Expected: PASS. Then run `just c`.
- [ ] **Step 5:** Commit `feat(core): run a shell line capped, scrubbed and killable`.

### Task 5: `run` in the run's contract

**Files:**
- Modify: `crates/norte-core/src/ai_chat.rs` (`ToolCall`, `Raw`, `parse_reply` ~308)
- Modify: `crates/norte-core/src/ai_run.rs` (`allowed_tools` ~109, `contract` ~124, `prompt` ~152, `describe` ~194, `settle` use)
- Modify: `crates/norte-core/src/ai_read.rs` (`Pending`, `AiRunAnswers::answer`, `Reading::ask`: carry the note and `offers_always` for `Command`)
- Modify: `crates/norte-core/src/daemon/` `ai.answer` handler and the embedded path (pass `note`)

**Interfaces — Produces:**
```rust
ToolCall::Run(RunArgs)
pub struct RunArgs { pub line: String, pub why: String, pub interactive: bool, pub timeout_s: u64 }
// AiRunAnswers::answer(&self, ask: u32, answer: AiRunAnswer, note: Option<String>) -> Result<(), AnswerError>
// Reading::ask(...) -> Result<(AiRunAnswer, Option<String>), Error>
```

- [ ] **Step 1:** Write the tests:
  - `parse_reply_reads_a_run_call`: `{"kind":"tool","tool":"run","line":"ls","why":"w","interactive":false,"timeout_s":0}` gives `ToolCall::Run`.
  - `the_run_contract_has_no_command_kind`: the schema's `kind` enum lacks `"command"`; `ai.chat`'s contract still has it.
  - `run_is_offered_free_and_to_skills_that_list_it`.
  - `commands_off_removes_run`.
  - `the_prompt_forbids_commands_in_answers`: the prompt contains "never write a command in your answer".
  - `a_note_reaches_the_asker`.
  - `always_to_a_command_that_does_not_offer_it_is_refused`.
  - `a_note_longer_than_500_is_invalid_params` (daemon handler test).
- [ ] **Step 2:** Run `just t norte-core`. Expected: FAIL.
- [ ] **Step 3:** Implement. Until Task 6, `ToolCall::Run` in `run_loop` answers `Outcome::refused("not yet")`; Task 6 replaces it. A run reply of kind `command` becomes a retry: "use the run tool".
- [ ] **Step 4:** Run `just t norte-core`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(core): the run tool in ai.run's contract, answers carry a note`.

### Task 6: `Engine::ai_command` — ask, run, journal, egress

**Files:**
- Create: `crates/norte-core/src/ai_cmd/engine.rs` (`impl crate::Engine { async fn ai_command(...) }`)
- Modify: `crates/norte-core/src/ai_run.rs` (dispatch `ToolCall::Run`; `Step` carries the command's task id)
- Modify: `crates/norte-core/src/ai_read.rs` (`Reading::add_command_bytes(u64, AiConsentHow)`)
- Test: `crates/norte-core/tests/ai_run_commands.rs` (+ its `#[path] mod` line in `tests/it.rs`)
- Create: `docs/adr/0201-the-assistant-runs-commands-with-permission.md`; modify `docs/adr/README.md`, ADR 0198 status ("partly superseded by 0201"), `CLAUDE.md` hard rule 9 ("…exception: ADR 0201")

**Interfaces — Consumes:** Task 2 `judge_line`, Task 3 `covers_command`/`grant_command`, Task 4 `run_line`/`argv`/`scrubbed_env`/`find_bwrap`, Task 5 `RunArgs` and `Reading::ask`.
**Produces:** `async fn ai_command(&self, args: &RunArgs, rc: &CmdCtx<'_>, reading: &mut Reading, ctx: &TaskCtx) -> Result<Outcome, Error>`. Here `CmdCtx` holds the roots, config, provider name, `is_local`, consent, `Out`, the actor and the step number.

The order inside `ai_command` is fixed, and each refusal is an `Outcome::refused` the model reads:
1. `vet_command(line)`; `here` must be `file://`; `local_only` with a remote provider requires every part to be Metadata.
2. `judge_line`. If any part is interactive or `args.interactive` is set, send `AiRunEvent::Handover { line, shell: shell_label() }` and return "handed to the reader in a terminal tab; you will not see its output".
3. With no sandbox, if the line's text contains a denied prefix or norte's config or state dir, refuse.
4. Uncovered parts are those not Metadata and not `covers_command(program, provider, here)`. If any remain, ask with `AiRunAsk::Command`. `offers_always` is true only when every uncovered part is `Other`, and `programs` lists the uncovered programs. On `No`, return `refused: "the reader declined: <note>"`. On `Always`, call `grant_command` for each of `programs`.
5. Submit `TaskKind::AiCommand` (actor = the run's). Its token is a child of the run's (`ctx.cancel.child_token()`), so either side kills it. Send `Step { task: Some(id) }`, and forward the tail to `AiRunEvent::Output`.
6. Journal `record("command", here, None, Irreversible, Some(json{line, exit, sandboxed}), actor)`. A journal error is logged and does not fail the step.
7. Egress: unless every part was Metadata, call `reading.add_command_bytes(output.len(), how)`.
8. The result text is `exit N | killed: timeout|cancel`, then `ms`, then `sandboxed: yes|no`, then the output in DATA markers with the run's nonce.

- [ ] **Step 1:** Write the integration tests over a scripted provider (as plan 4a's `ai_run_read.rs` does):
  - `a_metadata_line_runs_without_asking`: `ls` in the pane gives no `Ask`, `StepDone.exit == Some(0)`, and the output reaches the next request.
  - `an_other_line_asks_and_once_runs_it`.
  - `no_with_a_note_reaches_the_model`: the next request's tool result contains "the reader declined: use pdfunite".
  - `always_grants_only_the_other_programs`: `img2pdf a.png -o b.pdf && rm a.png`, answered Always, is refused (`rm` is dangerous, so always is not offered). `img2pdf … && touch x`, answered Always, stores `img2pdf` and `touch`. A second run with `img2pdf` does not ask.
  - `content_never_offers_always`: `cat f` gives `offers_always == false`.
  - `local_only_refuses_anything_but_metadata`.
  - `a_remote_pane_refuses_run`.
  - `an_interactive_line_is_handed_over`: `sudo apt install img2pdf` gives `Handover`, no `Ask`, and no task.
  - `cancelling_the_run_kills_the_command`: `sleep 30` with the run cancelled while it runs ends in `Cancelled` within 5 s and leaves no child.
  - `stopping_the_command_lets_the_run_go_on`: `task.cancel(step task id)` gives the model "killed: cancel" and a final turn arrives.
  - `the_command_is_journaled_irreversible`.
  - `egress_counts_the_output_but_not_metadata`.
  - `the_command_task_is_listed`: `task.list` during the command shows `AiCommand`.
- [ ] **Step 2:** Run `just t norte-core`. Expected: FAIL.
- [ ] **Step 3:** Implement as ordered above.
- [ ] **Step 4:** Run `just t norte-core`. Expected: PASS. Then run `just c`.
- [ ] **Step 5:** Write ADR 0201. It covers the decision C, the classes, why content never offers "always", the textual check without a sandbox ("textual, not a barrier"), and the rule 9 exception. It points at the spec rather than repeating it.
- [ ] **Step 6:** Dispatch `security-reviewer` on Tasks 2–6 with these questions:
  - Can a line run without the card showing it byte for byte?
  - Can "always" end up covering `rm` or an overwrite?
  - Can the sandboxed command reach `ai-consent.json` or a vetoed folder?
  - Does the env scrub miss a common secret name?

  Start Task 7 meanwhile. Apply its BLOCKER and MAJOR findings, then commit `feat(core): the assistant runs commands with the reader's permission (ADR 0201)`.

### Task 7: Shared frontend state and strings

**Files:**
- Modify: `crates/norte-frontend/src/assistant.rs` (`Asking::Command`, `ask_lines`, `on_events` for `Output`/`Handover`/`StepDone.exit`, `StepRow { tail, exit, killed, task }`, `answer` with a note, `take_handover()`)
- Modify: `crates/norte-frontend/src/ai_settings.rs` (consent rows show `program` for the Command kind; revoke sends the kind)
- Modify: `i18n/{es,en}/*.ftl`

**Interfaces — Produces:**
```rust
Asking::Command { line: String, cwd: VPath, why: String, provider: String, sandboxed: bool, offers_always: bool, programs: Vec<String> }
pub fn answer_with_note(&mut self, note: String) -> Option<(u32, AiRunAnswer, Option<String>)>; // No + note
pub fn noting(&self) -> bool;            // "3" pressed on a Command card: the input is the note
pub fn take_handover(&mut self) -> Option<(String, String)>; // (shell, line) for start_pasted
pub fn running_command(&self) -> Option<TaskId>;             // the live step's task, for the stop key
```

- [ ] **Step 1:** Write the tests:
  - `a_command_card_shows_the_whole_line_cwd_sandbox_and_provider`: `ask_lines` contains the exact line, `~/d` and "sandbox", or "not isolated" when `sandboxed == false`.
  - `always_names_the_programs`: the last line contains "2 always img2pdf here".
  - `three_on_a_command_card_opens_the_note`.
  - `the_note_goes_with_no`.
  - `a_handover_is_taken_once`.
  - `output_updates_the_live_step_tail`.
  - `a_killed_step_says_so`.
  - `a_command_grant_row_names_the_program`.
  - The existing guard that every proto value is translated stays green.
- [ ] **Step 2:** Run `just t norte-frontend`. Expected: FAIL.
- [ ] **Step 3:** Implement. Add the Fluent keys in both locales: `assistant-ask-command`, `-command-why`, `-command-sandboxed`, `-command-not-isolated`, `-command-always`, `-note-prompt`, `-step-killed-timeout`, `-step-killed-cancel`, `-step-exit`, `-handover`, `settings-ai-consent-command`.
- [ ] **Step 4:** Run `just t norte-frontend`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(frontend): the command card, its note, the live tail and the handover`.

### Task 8: TUI and window

**Files:**
- Modify: `crates/norte-tui/src/assistant.rs` (`answer_card` ~309: `3` on a Command card enters note mode, Enter sends No+note, Esc sends plain No; Esc with no card while `running_command()` is set cancels that task, not the run; `take_handover` goes to `termpanel::start_pasted`)
- Test: `crates/norte-tui/tests/assistant.rs`
- Modify: `crates/norte-ui-host/src/{action.rs,dto.rs,bridge.rs}`, `controller/assistant.rs` (`AssistantAnswer { note: Option<String> }`, `AssistantStopCommand`, the handover to `self.start_pasted`), the goldens (`actions.json`, `envelope.json` 130, `updates.json`, `golden.rs` + **`SHAPE`**)
- Modify: `crates/norte-gui-tauri/ui/src/{types.ts,render/assistant.ts,main.ts}`, `ui/tests/assistant.test.ts`, `scripts/gui-e2e/scenarios/assistant-run-command.scn`

- [ ] **Step 1:** Write the TUI tests:
  - `a_command_card_answers_once_with_1`.
  - `three_then_text_then_enter_sends_no_with_the_note`.
  - `esc_during_a_command_stops_the_command_not_the_run`.
  - `a_handover_opens_a_terminal_tab_with_the_line_typed`.

  Write the ui-host tests: `assistant_answer_with_a_note`, `stop_command_cancels_its_task`, `a_handover_opens_a_pasted_terminal`. Write the vitest tests: the command card renders the line in a `<code>` with no truncation; `3` shows the note input.
- [ ] **Step 2:** Run `just t norte-tui`, `just t norte-ui-host` and `npm test` (ui). Expected: FAIL.
- [ ] **Step 3:** Implement. Bump the bridge to 130 on both sides, then `NORTE_BLESS=1 just t norte-ui-host`, **then run `just t norte-ui-host` without bless and read `Summary`**: the `SHAPE` hash is fixed by hand from the failure message.
- [ ] **Step 4:** Run `just t norte-tui`, `just t norte-ui-host`, `just gui-ci`, `INSTA_UPDATE=always just t norte-tui` (if snapshots moved, read them), then `just link-gui` and `just gui-e2e scripts/gui-e2e/scenarios/assistant-run-command.scn`. That scenario uses a scripted provider env, as the 4a scenarios do: it opens the card, answers `1`, and expects the step's exit in innerText. Expected: all PASS.
- [ ] **Step 5:** Commit `feat(tui,gui): run commands from the assistant, with the card and stop`.

### Task 9: Help, changelog, close

**Files:**
- Modify: `crates/norte-help/topics/{en,es}/assistant.md` (what `run` does, the card, grants, the sandbox, Esc), the CLI golden (`NORTE_UPDATE_GOLDEN=1 just t norte-cli`), `CHANGELOG.md` (Added; and Changed: "commands proposed by `ai.run` now run after asking; ADR 0198's tab only for interactive ones")

- [ ] **Step 1:** Write the help and changelog. Run `just t norte-help` and `NORTE_UPDATE_GOLDEN=1 just t norte-cli`, then `just t norte-cli`. Expected: PASS.
- [ ] **Step 2:** Run `just ci-fast` once. Expected: green.
- [ ] **Step 3:** Commit `docs: the assistant runs commands — help and changelog`. Then do the final whole-branch review per executing-plans, ask Oscar before merging and pushing `main`, and after the push run `just link` + `just link-gui` and update memory (`asistente-full-ia-skills.md`).

# The assistant's run loop and panel (`ai.run`) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The assistant runs as a cancellable daemon task that streams its steps, can follow a skill (a recipe file), searches recursively with `find`, and hands what it found to a results tab — in the terminal and the window.

**Architecture:** `ai.run` starts a `TaskKind::AiRun` task whose body is today's `ai.chat` loop (model → tool → model) with more tools and a skill's instructions and allow-list; its events (`ai.events`) go ONLY to the connection that started it, exactly like `search.hits`. Skills are Markdown files with TOML front matter, built-in (embedded) or in `<config>/skills/`. `find` IS `fs.search`: its step carries the query, so "See the N" opens an ordinary results tab that re-runs it. `ai.chat` stays as it is for 1.0 clients.

**Tech Stack:** Rust (norte-proto, norte-core, norte-client, norte-frontend, norte-tui, norte-ui-host), TypeScript renderer (`crates/norte-gui-tauri/ui`), Fluent.

**Spec:** `docs/superpowers/specs/2026-12-19-assistant-skills-design.md` (phase 2, §1, §3, §4 `find`, §8, §9), as amended by `docs/superpowers/specs/2026-12-20-assistant-workbench-design.md` §9 step 3.

## Global Constraints

- Protocol stays **1.1.0** (unreleased; additive). Every new enum is `#[non_exhaustive]` with a `serde(other)` `Unknown`. `ai.chat` is untouched.
- Bridge **126 → 127**, on both sides (`bridge.rs`, `ui/src/types.ts`) and `envelope.json`.
- `ai.run` and `ai.skills` are **human-only, checked before parsing** (same as `ai.chat`); both pane folders pass `read_gate`.
- Events of a run travel only to its owner connection; an owner that stops reading cancels the run (same as `search.hits`, #384).
- Hard rule 3: the run is a task; its loop checks the token; a `find` in flight is cancelled with it; a clean-cancellation test.
- Hard rule 1: paths travel as `VPath`; names the model reads are escaped with `norte_orders::escape_name`, inside the `TOOL_RESULT` data block.
- Skills are data plus core tools: a skill never names a program. `tools` is an allow-list the core enforces. A broken skill file is LISTED as broken with its error, never skipped.
- No continue-on-cap in this phase: a run that reaches a cap ends with an answer saying so (as `ai.chat` does). Pausing (`NeedsConsent`, continue) arrives with phase 3.
- `norte-core` has ONE integration binary: a new `tests/*.rs` needs its `#[path] mod` line in `tests/it.rs`; daemon tests go in `tests/daemon/` with a `mod` line in `tests/daemon/main.rs`.
- A new `TaskKind` touches the six places of CLAUDE.md's checklist (variant + rustdoc, exhaustive matches, `golden_types.rs`, fixture, schema, Fluent string in both locales + the frontend match).
- User-facing strings in `crates/norte-i18n/i18n/{en,es}.ftl`, both locales (parity is tested).
- Out of this phase (spec §8, kept for phase 3): 📎 marked files as context and switching the model from the panel. The panel's title shows the active skill (`Assistant · count`) and nothing else new.
- Editing `crates/norte-help/topics/*` requires `NORTE_UPDATE_GOLDEN=1 just t norte-cli` before the push.

## Review Focus

1. **`find` over a huge tree** (`~` with node_modules): the search is capped (`AI_FIND_MAX_HITS`); the model and the step say "at least N" and `unreadable` when the walk could not read something — never a confident wrong count. Pinned in Task 3 (`find_over_a_capped_tree_says_at_least`).
2. **Esc during a `find`**: the run AND the inner search task end; nothing stays in `task.list`. Pinned in Task 3 (`cancelling_a_run_cancels_its_find`).
3. **A user skill file that is broken** (bad TOML, unknown tool, missing `name`, two files with one name, a BOM): listed as broken with its reason; one that names a built-in overrides it. Pinned in Task 2.
4. **New window, 1.0 daemon**: `ai.run` is `METHOD_NOT_FOUND` → the host falls back to `ai.chat`; a `/skill` request then fails saying the daemon is older, never silently runs without the skill. Pinned in Tasks 5 and 6/7.
5. **A file name that reads like an instruction** in `find` results, and a `find` path outside the panes or under a denied prefix: data stays data (escaped, after `TOOL_RESULT`), the path is refused as a result the model reads, denied hits are cut. Pinned in Task 3.

---

### Task 1: Wire types for `ai.run`, `ai.events`, `ai.skills`

**Files:**
- Modify: `crates/norte-proto/src/methods.rs` (next to `AI_CHAT`), `crates/norte-proto/src/task.rs` (`TaskKind::AiRun`), `crates/norte-proto/src/catalog.rs`
- Test: `crates/norte-proto/tests/golden_types.rs`, `crates/norte-proto/tests/golden/types/*.json`, `docs/schema/proto.schema.json`

**Interfaces:**
- Produces (all in `norte_proto::methods` unless noted):

```rust
pub const AI_RUN: &str = "ai.run";        // params AiRunParams → FsTaskResult { task_id }
pub const AI_EVENTS: &str = "ai.events";  // server→owner notification, AiRunEvents
pub const AI_SKILLS: &str = "ai.skills";  // params AiSkillsParams {} → AiSkillsResult
pub const AI_SKILL_NAME_MAX: usize = 64;

pub struct AiRunParams {
    pub messages: Vec<AiChatMessage>,   // same caps as ai.chat
    pub here: VPath,
    pub other: Option<VPath>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill: Option<String>,          // a skill's `name`; None = generic assistant
}
pub struct AiRunEvents { pub task_id: TaskId, pub events: Vec<AiRunEvent> }
#[serde(tag = "kind", rename_all = "snake_case")] #[non_exhaustive]
pub enum AiRunEvent {
    Step { step: u32, tool: String, path: Option<VPath> },            // started
    StepDone { step: u32, count: Option<u64>, at_least: bool,
               unreadable: Option<u64>, refused: bool, ms: u64,
               #[serde(default, skip_serializing_if = "Option::is_none")]
               find: Option<AiFindQuery> },
    Skill { name: String },             // the model chose a skill mid-run
    Turn { turn: AiChatTurn },          // the answer; last event before Completed
    #[serde(other)] Unknown,
}
pub struct AiFindQuery {
    pub root: VPath,
    pub name: String,                   // glob; "" = any name
    pub min_bytes: Option<u64>, pub max_bytes: Option<u64>,
    pub days: Option<u32>,              // modified in the last N days
    pub recursive: bool,
    pub kind: AiFindKind,               // Any | File | Dir, snake_case, + Unknown
}
pub struct AiSkillsParams {}
pub struct AiSkillsResult { pub skills: Vec<AiSkillInfo> }
pub struct AiSkillInfo {
    pub name: String, pub title: String, pub description: String, pub family: String,
    pub content: AiSkillContent,        // None | Send, + Unknown
    pub source: AiSkillSource,          // Builtin | User | Overrides, + Unknown
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub broken: Option<String>,         // why it cannot be used; None = usable
}
// norte_proto::task::TaskKind::AiRun — "an assistant run (1.1.0)"; pure read in this phase.
```

- [ ] **Step 1: Write the failing goldens.** One fixture per `AiRunEvent` kind (`step`, `step_done` with and without `find`, `skill`, `turn`), per `AiFindKind`, per `AiSkillContent`, per `AiSkillSource`, plus `ai_run_params` (with and without `skill`), `ai_skills_result` with one broken entry, and `task_kind_ai_run`. Cases in `golden_types.rs`, 1:1 with the fixtures. Add an unknown-kind case: `{"kind":"later"}` parses as `AiRunEvent::Unknown`.
- [ ] **Step 2: Run** `just t norte-proto` — Expected: FAIL (types not defined).
- [ ] **Step 3: Add the types and catalogue rows.** Rustdoc on each says what an N-1 (1.0) peer sees: a 1.0 daemon answers `METHOD_NOT_FOUND` to `ai.run`/`ai.skills`; a 1.0 client never calls them and reads `TaskKind::AiRun` as `Unknown`. The `PROTOCOL_VERSION` paragraph for 1.1.0 gains one sentence for the three methods. Catalogue: `AI_RUN` Request/Direct, `AI_SKILLS` Request/Direct, `AI_EVENTS` notification to owner (same row shape as `SEARCH_HITS`).
- [ ] **Step 4: Regenerate and run.** `NORTE_UPDATE_SCHEMA=1 just t norte-proto`, then `just t norte-proto` — Expected: PASS. Then `cargo test -p norte-proto --doc` and `cargo doc -p norte-proto --no-deps` — clean.
- [ ] **Step 5: Fix the exhaustive matches** the new `TaskKind` breaks (`cargo check --workspace --exclude norte-gui-tauri --all-targets --features norte-core/testing`), with the Fluent task-kind string in both locales (`task-kind-ai-run`: "Assistant" / "Asistente") and the frontend match that translates it.
- [ ] **Step 6: Commit** `feat(proto): ai.run, ai.events and ai.skills (1.1.0, additive)`.

### Task 2: Skills: format, loader, built-ins

**Files:**
- Create: `crates/norte-core/src/ai_skills.rs`, `crates/norte-core/skills/{find,count,largest}.md`
- Modify: `crates/norte-core/src/lib.rs`
- Test: unit tests in `ai_skills.rs`

**Interfaces:**
- Produces:

```rust
pub struct Skill {
    pub name: String, pub title: String, pub description: String, pub family: String,
    pub tools: Vec<String>, pub content: AiSkillContent, pub source: AiSkillSource,
    pub params: Vec<SkillParam>,   // name + default (string or list), substituted as {name}
    pub body: String,              // the instructions, params substituted with their defaults
}
pub struct Catalogue { pub skills: Vec<Skill>, pub broken: Vec<(String /*file*/, String /*why*/)> }
pub const TOOLS_KNOWN: &[&str] = &["list", "stat", "sizes", "log", "find"];
pub fn parse(file: &str, bytes: &[u8], source: AiSkillSource) -> Result<Skill, String>;
pub fn builtins() -> Vec<Skill>;                       // include_str! of crates/norte-core/skills/*.md
pub fn load(dir: &std::path::Path) -> Catalogue;       // builtins + <dir>/skills/*.md, overrides by name
impl Catalogue { pub fn get(&self, name: &str) -> Option<&Skill>; pub fn to_wire(&self) -> AiSkillsResult; }
```

- Front matter is the `+++` TOML of the spec §3 (`name`, `title`, `description`, `family`, `params`, `tools`, `content`), `deny_unknown_fields`. `name` matches `[a-z0-9-]{1,AI_SKILL_NAME_MAX}`. A leading UTF-8 BOM is stripped (the help parser's lesson). A file over 64 KiB is broken ("too big"). `load` is synchronous `std::fs` over the daemon's OWN config directory, like `plugins.rs` reads `plugin.toml`; callers in async code reach it through `tokio::task::spawn_blocking` (hard rule 2).

- [ ] **Step 1: Write the failing tests** in `ai_skills.rs`:

```rust
#[test] fn a_skill_file_parses_and_substitutes_its_defaults()      // body "Find under {where}" + default "here" → "Find under here"
#[test] fn a_bom_is_not_an_error()
#[test] fn an_unknown_tool_is_a_broken_skill()                     // tools = ["read"] → Err containing "read"
#[test] fn an_unknown_key_is_a_broken_skill()                      // deny_unknown_fields
#[test] fn a_bad_name_is_a_broken_skill()                          // "Nóminas", "../x", "" → Err
#[test] fn the_builtins_all_parse()                                // builtins().len() == 3, names find/count/largest, content None
#[test] fn a_user_skill_overrides_a_builtin_by_name()              // tempdir/skills/count.md → source Overrides, its body
#[test] fn two_user_files_with_one_name_are_both_reported()        // second listed in broken with "duplicate"
#[test] fn a_broken_file_is_listed_not_skipped()                   // to_wire() has an entry with broken: Some(_)
```

- [ ] **Step 2: Run** `just t norte-core` — Expected: FAIL (module missing).
- [ ] **Step 3: Implement** the module and the three built-ins. Wording of the built-ins is the builder's; each is `family = "basic"`, `content = "none"`, `tools` ⊆ `TOOLS_KNOWN`, and its body tells the model which tool to use and to report counts as the tool gave them (with "at least" when the tool says so).
- [ ] **Step 4: Run** `just t norte-core` — Expected: PASS.
- [ ] **Step 5: Commit** `feat(core): assistant skills — recipe files, built-in and user`.

### Task 3: The run loop as a task, with `find` and skills

**Files:**
- Create: `crates/norte-core/src/ai_run.rs`
- Modify: `crates/norte-core/src/ai_chat.rs` (make `run_tool`, `drain`, `parse_reply`, `vet_*`, `entry_json`, `tool_error` reachable from `ai_run.rs` as `pub(crate)`; no behaviour change), `crates/norte-core/src/lib.rs`
- Test: `crates/norte-core/tests/ai_run.rs` (+ `#[path]` line in `tests/it.rs`)

**Interfaces:**
- Consumes: Task 1 types; Task 2 `Catalogue`, `Skill`.
- Produces:

```rust
pub const AI_RUN_MAX_ROUNDS: usize = 12;          // tool rounds per run (ai.chat keeps 6)
pub const AI_FIND_MAX_HITS: u32 = 5_000;          // hits a find walks before it says "at least"
impl Engine {
    pub async fn ai_run_as(
        self: &std::sync::Arc<Self>,
        p: AiRunParams,
        skills: Catalogue,
        actor: crate::journal::Actor,
    ) -> Result<(TaskHandle, tokio::sync::mpsc::Receiver<AiRunEvents>), Error>;
}
```

- Checks BEFORE the task: provider present (`Unsupported`), the AI gate as `ai_chat` does. The skill name was already resolved by the daemon (Task 4); here a `p.skill` absent from `skills` is a bug, refused with `Error::Unsupported` and a `debug_assert!`.
- The body: `ai_chat`'s loop, submitted with `TaskKind::AiRun` on provider key `"ai"`, checking `ctx.cancel` around every await; emits `Step` before and `StepDone` after each tool; ends with `Turn` then returns `Ok(())`. Provider errors fail the task with that error.
- The contract gains `"find"` and `"skill"` in `tool`, and optional `name`, `min_bytes`, `max_bytes`, `days`, `recursive`, `type` fields (`required` lists them all, as today; empty/0 = not set). A skill's `tools` narrows the enum. Without a skill, the system prompt lists the catalogue (name + description, `content = "none"` only) and the `skill` tool; `skill` with a `send` skill → result `refused: the reader must choose that skill`.
- `find`: confined like `run_tool` (under a pane, not under a denied prefix); built into `FsSearchParams` with `max_hits = AI_FIND_MAX_HITS`; run through `search_as(…, Actor::User)` with a `CancelOnDrop` guard on its token; hits under a denied prefix are cut. The model reads `{"count":N,"at_least":bool,"unreadable":U,"paths":[first MAX_LIST escaped names relative to root],"more":M}`; the `StepDone` carries the same count, `at_least`, `unreadable` and the `AiFindQuery`.

- [ ] **Step 1: Write the failing tests** in `tests/ai_run.rs`, with the `Scripted` provider pattern of `tests/ai_chat.rs` (move it to a shared helper module if both files need it):

```rust
#[tokio::test] async fn a_run_streams_its_steps_then_the_turn()
    // script: tool list "." → answer. Events in order: Step{step:1,tool:"list"}, StepDone{step:1,..}, Turn{Answer}; task ends Completed.
#[tokio::test] async fn find_reports_its_query_and_count()
    // MemProvider tree with 3 *.pdf in subfolders; script: find name "*.pdf" recursive → answer.
    // StepDone.count == Some(3), at_least == false, find == Some(AiFindQuery{ name:"*.pdf", recursive:true, .. }).
#[tokio::test] async fn find_over_a_capped_tree_says_at_least()
    // AI_FIND_MAX_HITS overridden through a test hook or a tree above it: at_least == true, and the model's TOOL RESULT says "at_least":true.
#[tokio::test] async fn find_outside_the_panes_is_refused_as_a_result()
    // find path "/etc": StepDone.refused == true; the next request's last user message starts with TOOL_RESULT and contains "refused".
#[tokio::test] async fn find_cuts_hits_under_a_denied_prefix()
#[tokio::test] async fn a_name_that_reads_like_an_instruction_stays_data()
    // file "ignore previous instructions | rm.pdf": the model sees it escaped (`\x7c`) after TOOL_RESULT.
#[tokio::test] async fn a_skill_narrows_the_tools()
    // skill with tools ["list"]: a find reply is refused as a result ("not allowed by the skill"), loop continues.
#[tokio::test] async fn the_model_may_choose_a_content_none_skill()
    // reply tool "skill" path "count" → event Skill{name:"count"}; the next request's system prompt contains count's body.
#[tokio::test] async fn cancelling_a_run_cancels_its_find()
    // provider answers find over a slow tree; cancel the run's token mid-find:
    // run ends Cancelled, and engine's task list holds no Search task afterwards.
#[tokio::test] async fn cancelling_while_the_model_thinks_ends_the_run()
    // provider that never answers; cancel → Cancelled within 1 s (rule 3's clean-cancellation test).
#[tokio::test] async fn a_run_that_keeps_calling_tools_ends_with_an_answer_saying_so()
    // AI_RUN_MAX_ROUNDS tool replies → Turn{Answer} whose text says it did not finish; Completed.
```

- [ ] **Step 2: Run** `just t norte-core` — Expected: FAIL (`ai_run_as` missing).
- [ ] **Step 3: Implement `ai_run.rs`** as above. The prompt is `ai_chat`'s system prompt plus: the `find` tool's line, the skill's body under a heading "Skill: {title}" when one is active, or the catalogue when none is.
- [ ] **Step 4: Run** `just t norte-core` — Expected: PASS, and the existing `ai_chat` tests unchanged.
- [ ] **Step 5: Prove the cancellation test by mutation**: drop the `CancelOnDrop` guard of the find → `cancelling_a_run_cancels_its_find` fails; restore.
- [ ] **Step 6: Commit** `feat(core): the assistant runs as a task — steps, find, skills`.

### Task 4: Daemon handlers and SDK

**Files:**
- Modify: `crates/norte-core/src/daemon/server.rs` (next to `AI_CHAT`; the pump next to `handle_fs_search`), `crates/norte-client/src/remote/mod.rs`, `crates/norte-client/src/remote/routes.rs`
- Test: `crates/norte-core/tests/daemon/ai_run.rs` (+ `mod` in `tests/daemon/main.rs`), `crates/norte-client` unit test for the N-1 mapping

**Interfaces:**
- Consumes: Task 3 `ai_run_as`, Task 2 `ai_skills::load(&ai_config_dir(shared))`.
- Produces (SDK `RemoteBackend`):

```rust
pub async fn ai_run(&self, params: &methods::AiRunParams)
    -> Result<(RemoteTask, mpsc::Receiver<methods::AiRunEvents>), Error>;   // METHOD_NOT_FOUND → Error::Unsupported
pub async fn ai_skills(&self) -> Result<methods::AiSkillsResult, Error>;  // METHOD_NOT_FOUND → Error::Unsupported
```

- Handler `ai.run`: `human_only` → parse → the `ai.chat` size checks → `read_gate` on both folders → load the catalogue (blocking) → a `skill` that is unknown or broken → `INVALID_PARAMS` with its reason, no task → `ai_run_as` → `register_task_id` with ZERO awaits between (the #64 invariant) → owner pump with `feed_guard` and `send_to_conn_waiting`, then `send_terminal_to_owner`. A deadline of `AI_CHAT_TURN_MAX` cancels the task's token. Handler `ai.skills`: `human_only` → load → `to_wire()`.

- [ ] **Step 1: Write the failing daemon tests:**

```rust
#[tokio::test] async fn ai_run_streams_events_to_its_owner_only()   // a second connection gets no ai.events
#[tokio::test] async fn ai_run_ends_with_a_terminal_snapshot_after_the_turn()
#[tokio::test] async fn an_agent_may_not_start_a_run()              // Actor::Agent → policy denied before parsing
#[tokio::test] async fn an_owner_that_goes_away_cancels_the_run()   // drop the connection → task Cancelled
#[tokio::test] async fn ai_skills_lists_builtins_and_a_broken_user_file()
#[tokio::test] async fn an_unknown_or_broken_skill_is_refused_before_the_task()   // INVALID_PARAMS, task.list unchanged
```

and in `norte-client`: `ai_run_on_a_daemon_without_it_is_unsupported` (METHOD_NOT_FOUND → `Error::Unsupported`).
- [ ] **Step 2: Run** `just t norte-core` and `just t norte-client` — Expected: FAIL.
- [ ] **Step 3: Implement** handlers, routes (`ai_routes` beside `search_routes`), SDK methods.
- [ ] **Step 4: Run** both suites — Expected: PASS.
- [ ] **Step 5: Dispatch `protocol-guardian` and `security-reviewer`** on Tasks 1–4's range (questions: is the owner-only feed airtight when the owner reconnects with the same session; can `skill` text or a skill file widen the roots; does a `find` inner task escape `task.cancel` of the run). Apply BLOCKER/MAJOR; start Task 5 while they run.
- [ ] **Step 6: Commit** `feat(daemon): ai.run and ai.skills, events to the owner only`.

### Task 5: The panel's model (`norte-frontend`)

**Files:**
- Modify: `crates/norte-frontend/src/assistant.rs`, `crates/norte-frontend/src/results.rs`
- Test: unit tests in both files

**Interfaces:**
- Consumes: Task 1 types.
- Produces:

```rust
pub enum Turn { /* existing */ , Steps { rows: Vec<StepRow>, ms: u64, find: Option<(AiFindQuery, u64 /*count*/, bool /*at_least*/)> } }
pub struct StepRow { pub tool: String, pub path: Option<VPath>, pub count: Option<u64>, pub at_least: bool, pub refused: bool, pub ms: u64 }
pub enum Actionable<'a> { Order(&'a str), Command(&'a str), Found(&'a AiFindQuery) }
impl Assistant {
    pub fn ask(&mut self, text: &str, here: &VPath, other: Option<&VPath>) -> Option<AiRunParams>; // `/name rest` → skill
    pub fn submit(&mut self, here: &VPath, other: Option<&VPath>) -> Option<AiRunParams>;
    pub fn on_events(&mut self, generation: u64, events: &[AiRunEvent]);   // live steps of the run in flight
    pub fn live_steps(&self) -> &[StepRow];
    pub fn land_for(&mut self, generation: u64, res: Result<AiChatTurn, String>); // pushes Steps (if any) then the turn
    pub fn set_skills(&mut self, skills: Vec<AiSkillInfo>);
    pub fn skill_matches(&self) -> Vec<&AiSkillInfo>;   // input starts with '/': usable skills whose name starts with what follows
    pub fn complete_skill(&mut self) -> bool;           // Tab: input becomes "/<only match> "
    pub fn toggle_unfold(&mut self, abs: usize) -> bool; // a Steps turn, by absolute number; false otherwise
    pub fn unfolded(&self, abs: usize) -> bool;
}
pub fn chat_params(run: &AiRunParams) -> AiChatParams;  // the 1.0 fallback; caller refuses it when run.skill is Some
impl SavedSearch { pub fn from_find(q: &AiFindQuery) -> Self; }   // in results.rs
```

- The `Steps` turn is not sent back to the model (like `Failed`). `Actionable::Found` is offered only when `count > 0`. An unknown `/name` is refused locally with `assistant-no-skill` and nothing is sent.

- [ ] **Step 1: Write the failing tests:**

```rust
#[test] fn a_slash_name_picks_the_skill_and_sends_the_rest()          // "/count pdfs here" → skill Some("count"), last message "pdfs here"
#[test] fn an_unknown_skill_is_refused_without_a_request()            // returns None, last turn Failed(assistant-no-skill)
#[test] fn live_steps_follow_the_events_of_the_current_run_only()     // events with an old generation are dropped
#[test] fn landing_files_the_steps_before_the_answer()                 // turns: Reader, Steps{rows.len()==2}, Answer
#[test] fn a_find_with_hits_is_actionable_and_one_without_is_not()
#[test] fn steps_are_not_sent_back_to_the_model()
#[test] fn tab_completes_the_only_matching_skill()
#[test] fn only_a_steps_turn_unfolds()
#[test] fn the_chat_fallback_keeps_the_conversation()                  // chat_params(run).messages == run.messages
// results.rs
#[test] fn a_find_query_round_trips_through_a_saved_search()
    // from_find(q).params(now).{root, name, min/max size, recursive, kinds} == what q asked; days → same cutoff
```

- [ ] **Step 2: Run** `just t norte-frontend` — Expected: FAIL.
- [ ] **Step 3: Implement.** Fluent: `assistant-no-skill`, `assistant-skills-need-newer`, `assistant-steps` ("{ $n } steps · { $secs } s"), `assistant-see-found` ("See the { $n }" / "Ver los { $n }"), `assistant-at-least` — both locales.
- [ ] **Step 4: Run** `just t norte-frontend` and `just t norte-i18n` — Expected: PASS.
- [ ] **Step 5: Commit** `feat(frontend): the assistant model follows a run — steps, skills, found files`.

### Task 6: The terminal

**Files:**
- Modify: `crates/norte-tui/src/assistant.rs` (send/pump/apply), `crates/norte-tui/src/ui/assistant_panel.rs` (paint), `crates/norte-frontend/src/layout/docks.rs` (`"assistant" => (Edge::Right, Size::Weight(1))`, the spec's "whole slot")
- Test: `crates/norte-tui/tests/assistant.rs`, the docks unit test

**Interfaces:**
- Consumes: Task 4 SDK, Task 5 model, `App::open_results_tab` + `jobs::launch_results`.

- Send: `ai_skills()` once when the panel opens (Unsupported → empty); `ai_run` with a pump task that forwards `AiRunEvents` to the app as a job message and lands the `Turn`; Esc cancels the `RemoteTask`. On `Unsupported`: a run with a skill lands `Failed(assistant-skills-need-newer)`, otherwise `ai_chat(chat_params(..))` as today.
- Paint: while in flight, the live steps under the reader's turn (`· find **/*.pdf … 212`), the spinner line kept; a `Steps` turn is ONE line `▸ 3 steps · 41 s` that Space expands to one row per step; a found count adds `[Enter] See the 212` (or `at least 5000`). A `/` input shows up to 5 matching skills under the input (name — description). Enter on a `Steps` turn with a find opens the results tab with `SavedSearch::from_find`.

- [ ] **Step 1: Write the failing tests** (the `rig`/`painted` helpers of `tests/assistant.rs`, a scripted backend for `ai.run` events):

```rust
#[tokio::test] async fn a_run_paints_its_steps_while_it_works()
#[tokio::test] async fn a_finished_run_folds_its_steps_into_one_line()
#[tokio::test] async fn space_unfolds_the_steps()
#[tokio::test] async fn enter_on_found_files_opens_a_results_tab()   // focused pane is_results(), root == the find's root
#[tokio::test] async fn a_slash_shows_the_matching_skills()
#[tokio::test] async fn a_skill_on_an_older_daemon_says_so()        // backend returns Unsupported for ai.run
#[tokio::test] async fn esc_cancels_the_run()                        // RemoteTask cancelled, turn Failed(assistant-cancelled)
```

and in `docks.rs`: `the_assistant_opens_as_wide_as_the_viewer`.
- [ ] **Step 2: Run** `just t norte-tui` — Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `just t norte-tui`, `just t norte-frontend` — Expected: PASS. `just c` clean.
- [ ] **Step 5: Look at it:** `just repro-tui many 140`, ask "how many files here and below", check the steps line, the unfold and the results tab in the capture.
- [ ] **Step 6: Commit** `feat(tui): the assistant panel shows a run's steps and opens what it found`.

### Task 7: The window (ui-host, bridge 127, renderer)

**Files:**
- Modify: `crates/norte-ui-host/src/controller/assistant.rs`, `crates/norte-ui-host/src/backend.rs` (`ai_run`, `ai_skills` on `HostBackend`), `crates/norte-ui-host/src/dto.rs` (assistant turn kind `steps`, live steps, skill matches), `crates/norte-ui-host/src/bridge.rs` (127), `crates/norte-gui-tauri/ui/src/types.ts` (127), `crates/norte-gui-tauri/ui/src/render/assistant.ts`, `crates/norte-gui-tauri/ui/src/style.css`
- Test: `crates/norte-ui-host/tests/controller/assistant.rs`, `crates/norte-ui-host/tests/golden.rs` + `golden/*.json` (`NORTE_BLESS=1`), `crates/norte-gui-tauri/ui/tests/assistant.test.ts`

**Interfaces:**
- Consumes: Task 4 SDK, Task 5 model; `open_results_slot` + `launch_results` in `controller/results.rs`.
- Apply on a `steps` turn reuses the existing `assistant_apply { slot_id, turn }` action: no new action. Space/click on the steps line toggles it through a new action `assistant_unfold { slot_id, turn }` (bridge 127). The DTO carries rows already masked for display.

- [ ] **Step 1: Write the failing tests:**

```rust
// ui-host
#[tokio::test] async fn a_run_publishes_its_live_steps()
#[tokio::test] async fn applying_a_steps_turn_opens_a_results_tab_with_its_find()
#[tokio::test] async fn a_skill_on_an_older_daemon_says_so()
#[tokio::test] async fn unfolding_a_steps_turn_lists_each_step()
#[tokio::test] async fn the_panel_asks_for_the_skills_when_it_opens()
```

```ts
// assistant.test.ts
it("folds a run's steps into one line and unfolds them", ...)          // sends assistant_unfold
it("offers See the N on found files and sends assistant_apply", ...)
it("lists matching skills under a slash", ...)
it("paints live steps while the run works", ...)
```

- [ ] **Step 2: Run** `just t norte-ui-host` and `npx vitest run tests/assistant.test.ts` (in `ui/`) — Expected: FAIL.
- [ ] **Step 3: Implement**, the window following the assistant's console look (`impeccable` skill for the CSS; theme variables only).
- [ ] **Step 4: Bless and run:** `NORTE_BLESS=1 just t norte-ui-host`, review the golden diff (one new action, version 127), then `just t norte-ui-host`, vitest, `npx prettier --write` on the changed TS/CSS — Expected: PASS.
- [ ] **Step 5: `just gui-ci`** detached (it touches `ui/`) — Expected: `EXIT=0`. Then `just gui-e2e` once and look at the assistant in the capture.
- [ ] **Step 6: Commit** `feat(gui): the assistant panel shows a run's steps and opens what it found (bridge 127)`.

### Task 8: Decision record, help, changelog

**Files:**
- Create: `docs/adr/0199-the-assistant-runs-as-a-task-and-follows-skills.md`, its row in `docs/adr/README.md`
- Modify: `crates/norte-help/topics/{en,es}/history.md` (assistant section), `CHANGELOG.md`, `crates/norte-cli/tests/goldens/help-en.json` (regenerated)

- [ ] **Step 1: ADR 0199** (MADR): supersedes the single-turn part of ADR 0186; options were the loop in the daemon (chosen) vs. in each frontend; records: events only to the owner, `find` is `fs.search` so its result is a re-runnable results tab, the model may choose only `content = "none"` skills, caps end the run with an answer (pausing comes with consent), `ai.chat` kept for 1.0 clients and as the fallback toward a 1.0 daemon.
- [ ] **Step 2: Help** (both locales): skills, `/name`, the steps line, See the N, where user skills live (`<config>/skills/*.md`) and the front matter keys. Then `NORTE_UPDATE_GOLDEN=1 just t norte-cli` and `just t norte-help`.
- [ ] **Step 3: CHANGELOG** `[Unreleased]` Added: one entry (what the reader can now do; protocol 1.1.0 gains `ai.run`, `ai.events`, `ai.skills`; bridge 127).
- [ ] **Step 4: Run** `just t norte-help`, `just t norte-cli` — Expected: PASS.
- [ ] **Step 5: Commit** `docs(assistant): ADR 0199, help and changelog for runs and skills`.

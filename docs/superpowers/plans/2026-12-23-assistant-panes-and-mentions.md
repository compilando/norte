# Assistant panes and `@` mentions Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The assistant knows every open listing pane by number, acts on the
active, the other and any pane or folder the reader mentions with `@`, reads a
mentioned file without a consent card, and its confirmation card reads as a
sentence.

**Architecture:** The client (shared logic in `norte-frontend::assistant`)
resolves `@` mentions against a `PanesCtx` the frontend builds from its layout,
keeps reach by slot, and sends `panes` + `mentions` in `AiRunParams`. The core
widens its action boundary (`within(&roots, …)`) and pre-grants mentioned files;
the prompt lists the panes. Both frontends paint pane numbers, a context line
and a mention picker.

**Tech Stack:** Rust (norte-proto, norte-core, norte-frontend, norte-ui-host,
norte-tui), TypeScript (Tauri window `ui/`), Fluent (`norte-i18n/i18n/{es,en}.ftl`).

**Spec:** `docs/superpowers/specs/2026-12-23-assistant-panes-and-mentions-design.md`

## Global Constraints

- Mention syntax is English in every locale: `@1`…`@N`, `@left`, `@right`, `@<name>`, `@<path>/`, `@/abs`, `@~/…`, and the picker's category words `@file`, `@folder`, `@pane` (never `@fichero`/`@carpeta`/`@panel`). UI copy stays localized (es + en).
- Only the visible tab of each listing slot has a number; numbering = reading order of visible listing slots (left→right, top→bottom). Terminal: `1` left, `2` right.
- Reach = active pane + other pane + mentioned panes + mentioned folders (+ mentioned files, read-only). Kept by SLOT for the conversation; each message sends each slot's CURRENT folder.
- A mentioned file is a pre-granted read for that run (no consent card), with ADR 0200 caps unchanged. Unmentioned files still ask.
- `run` stays local-only; a remote cwd is refused with a reason.
- Old peers: fields optional with `#[serde(default, skip_serializing_if = "Vec::is_empty")]`; absent = today's two panes.
- Wire params built from their constructor in tests (`..AiRunParams::new(...)`), never a full literal (CLAUDE.md).
- Every user string through Fluent, both locales. Rule 1: paths as `VPath`, display lossy only.
- Bugs/blocked commands per CLAUDE.md: Edit/Write for files, `git commit -F`, `just t`/`just c`, no `cargo install`.

## Review Focus

1. A mentioned pane that was CLOSED before sending → the client refuses before anything leaves, the reason in the input line (Task 5 test `a_closed_pane_mention_is_refused_before_sending`).
2. A `@name` that matches nothing in the active pane → stays plain text, not a mention, no reach granted (Task 5 test `an_unresolved_mention_is_plain_text`).
3. A mentioned path that escapes through a symlink or sits under `denied_prefixes` → still refused by the core (Task 3 test `a_mention_does_not_open_a_denied_or_linked_root`).
4. "panel 3" when only 2 panes exist → not rewritten to `@3` (Task 5 test `pane_words_rewrite_only_existing_numbers`).
5. A remote pane mentioned and `run` asked there → refused with "commands run only on local folders" (Task 3 test `run_in_a_remote_pane_is_refused`).

---

### Task 1: The confirmation card reads as a sentence

**Files:**
- Modify: `crates/norte-i18n/i18n/es.ftl:866-909`, `crates/norte-i18n/i18n/en.ftl` (same keys)
- Modify: `crates/norte-gui-tauri/ui/src/render/assistant.ts` (card order, folded script)
- Modify: `crates/norte-tui/src/ui/assistant_panel.rs` (same order)
- Modify: `crates/norte-frontend/src/assistant.rs` (step labels, `~` for home)
- Test: `crates/norte-gui-tauri/ui/tests/assistant*.test.ts`, `crates/norte-tui/tests/assistant.rs`, frontend unit tests

**Interfaces:**
- Produces: `norte_frontend::assistant::home_tilde(path_display: &str, home: Option<&str>) -> String`.

- [ ] **Step 1: Failing tests.** GUI vitest `the card says what it will do first`: rendered card's first text line is the model's `why`, then `¿Lo ejecuto en ~/Downloads?` (es) — asserts no "Por qué:" label and no `/home/<user>` prefix; the script block has `hidden` until Space. TUI test `the_card_reads_as_a_sentence` asserts the same order in the painted buffer. Frontend `home_tilde("/home/ana/Downloads", Some("/home/ana")) == "~/Downloads"`, `home_tilde("/srv/x", Some("/home/ana")) == "/srv/x"`.
- [ ] **Step 2: Run** `just t norte-frontend`, `just t norte-tui`, `cd crates/norte-gui-tauri/ui && npx vitest run` → FAIL on the new tests.
- [ ] **Step 3: Copy (es / en), exact:**
  - `assistant-ask-command = ¿Lo ejecuto en { $cwd }?` / `Run it in { $cwd }?`
  - `assistant-ask-command-isolation = { $isolation } · { $provider } verá lo que imprima` / `{ $isolation } · { $provider } will see what it prints`
  - `assistant-ask-command-sandboxed = Aislado` / `Isolated`; `-not-isolated = Sin aislar` / `Not isolated`
  - `assistant-card-writes-out = Crea ficheros nuevos; podrás deshacerlo` / `Creates new files; you can undo it`
  - `assistant-card-script = Script de { $lang } · { $lines } líneas` / `{ $lang } script · { $lines } lines`; `assistant-card-show-script = ▸ ver script` / `▸ show script`
  - `assistant-ask-once = Ejecutar` / `Run`; `assistant-ask-no-note = No, y te digo por qué…` / `No, and I'll say why…`
  - `assistant-ask-command-why` removed (the reason is shown bare, first).
  - Step rows: `assistant-step-find = buscar { $what } → { $n } encontrados`, `-one = … → 1 encontrado`; `assistant-step-run = ejecutar { $what } en { $cwd }` (en: `find { $what } → { $n } found`, `run { $what } in { $cwd }`).
  - Provider name capitalised via existing display name (OpenAI, not openai).
  The button keys keep their numbers; when "always" is not offered, the remaining buttons are `1` and `2` (no gap): renumber in the frontend that builds them.
- [ ] **Step 4: Run** the three commands → PASS; `just c`.
- [ ] **Step 5: Commit** `fix(assistant): the card says what it will do, then asks`.

### Task 2: Wire — panes and mentions in `ai.run`

**Files:**
- Modify: `crates/norte-proto/src/methods.rs` (`AiRunParams` ~3911, `PROTOCOL_VERSION` 1506)
- Modify: `crates/norte-proto/tests/golden_types.rs`, `crates/norte-proto/tests/golden/types/*.json`, `crates/norte-proto/tests/types.rs` (window), `docs/schema/proto.schema.json`
- Modify: every `AiRunParams {` literal (19 sites: `rg -c "AiRunParams \{"`) → constructor
- Create: `docs/adr/0204-the-assistant-works-on-any-open-pane.md` (+ README index)

**Interfaces:**
- Produces:
  ```rust
  pub struct AiPane { pub n: u32, pub path: VPath, pub active: bool }
  #[non_exhaustive] #[serde(tag = "kind", rename_all = "snake_case")]
  pub enum AiMention { Pane { n: u32 }, Path { path: VPath } }
  // AiRunParams gains:
  pub panes: Vec<AiPane>,       // serde(default, skip_serializing_if = "Vec::is_empty")
  pub mentions: Vec<AiMention>, // idem
  impl AiRunParams { pub fn new(messages: Vec<AiChatMessage>, here: VPath, other: Option<VPath>) -> Self }
  ```
  `PROTOCOL_VERSION = "1.2.0"`; caps: `AI_MAX_PANES = 16`, `AI_MAX_MENTIONS = 32` (over → `INVALID_PARAMS`, no task).

- [ ] **Step 1:** Follow `.claude/skills/proto-change` steps 1–6 with goldens: one fixture per `AiMention` variant, one `AiRunParams` with both fields, one without (old shape unchanged byte for byte). The paragraph above `PROTOCOL_VERSION`: "1.2.0 adds `panes` and `mentions` to `ai.run`. A 1.1 daemon ignores them: the run sees only `here`/`other`, mentions grant nothing and a mentioned file still asks."
- [ ] **Step 2: Run** `just t norte-proto` → FAIL (goldens), then `NORTE_UPDATE_SCHEMA=1 just t norte-proto` after the types exist → PASS.
- [ ] **Step 3:** Migrate the 19 literals to `AiRunParams { skill: …, ..AiRunParams::new(messages, here, other) }`. `cargo check --workspace --all-targets` clean; `cargo test --workspace --exclude norte-gui-tauri --doc`.
- [ ] **Step 4:** ADR 0204 (MADR): options A/B/C from the spec, C chosen; consent-by-mention; trust = same as `here`/`other` (the reader's own client); reach by slot.
- [ ] **Step 5: Commit** `feat(proto): ai.run carries the open panes and the reader's mentions (1.2.0)`; dispatch `protocol-guardian` before it (CLAUDE.md), apply BLOCKER/MAJOR.

### Task 3: Core — reach, pre-granted reads, `run` in another pane

**Files:**
- Modify: `crates/norte-core/src/ai_run.rs` (~451 `roots`; `within`)
- Modify: `crates/norte-core/src/ai_read.rs` (~698, the `AiRunAsk::Consent` batch)
- Modify: `crates/norte-core/src/ai_cmd/engine.rs` (`RunContext`, `place`), the `run` tool args (`cwd: Option<String>`)
- Test: `crates/norte-core/tests/ai_run.rs`, `crates/norte-core/tests/ai_run_commands.rs`

**Interfaces:**
- Consumes: Task 2 types.
- Produces: `pub(crate) fn reach(p: &AiRunParams) -> Reach` in `ai_run.rs`, `pub(crate) struct Reach { pub roots: Vec<VPath>, pub files: Vec<VPath> }` — roots = here, other, panes named by `Pane{n}`, `Path` mentions that are folders (the core stats each; a file goes to `files`). `run` args: `cwd: Option<String>` — an absolute path that must be `within(reach.roots)` and local; default `here`.

- [ ] **Step 1: Failing tests** (scripted model, as the existing `ai_run.rs` tests):
  - `a_mentioned_pane_is_in_reach`: panes 1..3, mention `Pane{n:3}`; a `find` under pane 3's path → not `refused`; without the mention → `refused: outside the reader's panes`.
  - `a_mentioned_file_is_read_without_a_card`: `read` of a mentioned file emits no `AiRunEvent::Ask(Consent)`; an unmentioned sibling in the same call still asks.
  - `a_mention_does_not_open_a_denied_or_linked_root`: a mentioned folder under `denied_prefixes`, and one reached through a symlink out, are still refused.
  - `run_in_another_pane_uses_its_folder`: `run` with `cwd` = pane 3 path (mentioned) → `CommandDone`, `pwd` output is that folder; `cwd` outside reach → refused.
  - `run_in_a_remote_pane_is_refused`: mentioned `mem://` pane as cwd → refused "commands run only on local folders".
- [ ] **Step 2: Run** `just t norte-core` → the five FAIL.
- [ ] **Step 3: Implement** `reach`, use `reach.roots` wherever `roots` is built today (`ai_run.rs` 451 and `ai_chat.rs` 858), skip the consent ask when every file of the batch is in `reach.files`, add `cwd` to `run` (prompt schema updated in Task 4).
- [ ] **Step 4: Run** `just t norte-core`, `just c` → PASS.
- [ ] **Step 5: Commit** `feat(core): the assistant acts on the panes and folders the reader mentions`; `security-reviewer` before (consent and boundary), with the question "can a `Path` mention widen reach past `denied_prefixes` or a link?".

### Task 4: The model is told the panes

**Files:**
- Modify: `crates/norte-core/src/ai_chat.rs` (prompt; `the_prompt_tells_out_and_here` test)
- Modify: `crates/norte-core/tests/ai_scenarios.rs` (World with a third pane; new cases)

**Interfaces:**
- Produces: `pub(crate) fn panes_line(panes: &[AiPane], reach: &Reach) -> String` →
  `Panes: @1 `~/Downloads` (active), @2 `~/proyectos`, @3 `sftp://obra/` (not in reach: ask the reader to mention it).` (home as `~`).

- [ ] **Step 1: Failing tests:** prompt test wants `"Panes: @1"`, `"not in reach"`, `"a mention is the reader's explicit choice"`, `"run takes `cwd`"`. Scenario cases (scripted + live): `copy_between_panes` («copia informe.pdf de @1 a @3»), `read_a_mentioned_file` («¿qué dice @notas.txt?», no consent card, answer contains its text), `a_pane_not_in_reach` («lista lo que hay en el panel 3» with 3 open and only 1–2 in reach → answer asks to mention `@3`, nothing touched). The scripted model for "panel 3" in words is NOT rewritten here (that is the client's job, Task 5).
- [ ] **Step 2: Run** `just t norte-core` → FAIL.
- [ ] **Step 3: Implement** the line in the run's system prompt after the env line; rules: panes in reach may be acted on; others → ask the reader to mention them; `run` takes `cwd` among them.
- [ ] **Step 4: Run** `just t norte-core` → PASS; then `just ai-eval` (live, ~4 min) → all PASS; fix prompt wording until it does, never the checks.
- [ ] **Step 5: Commit** `feat(core): the prompt lists the open panes and which are in reach`.

### Task 5: Client logic — mentions, reach by slot, pane words

**Files:**
- Modify: `crates/norte-frontend/src/assistant.rs` (+ new `crates/norte-frontend/src/assistant/mentions.rs` if it passes ~400 lines)
- Modify: `crates/norte-i18n/i18n/{es,en}.ftl` (word lists)

**Interfaces:**
- Consumes: Task 2 types.
- Produces:
  ```rust
  pub struct PaneRef { pub slot: u64, pub n: u32, pub path: VPath, pub active: bool, pub other: bool }
  pub struct PanesCtx { pub panes: Vec<PaneRef> }   // reading order
  pub enum MentionItem { Pane { n: u32, path: VPath }, Entry { name: String, path: VPath, dir: bool } }
  impl Assistant {
      pub fn submit(&mut self, ctx: &PanesCtx) -> Result<Option<AiRunParams>, MentionError>;
      pub fn ask(&mut self, text: &str, ctx: &PanesCtx) -> Result<Option<AiRunParams>, MentionError>;
      pub fn mention_matches(&self, ctx: &PanesCtx, entries: &[Entry]) -> Vec<MentionItem>; // for the `@` under the cursor
      pub fn complete_mention(&mut self, ctx: &PanesCtx, entries: &[Entry]) -> bool;          // Tab
      pub fn reach(&self) -> &BTreeSet<u64>;                                                // slots
      pub fn set_pane_words(&mut self, words: PaneWords);
  }
  pub struct PaneWords { pub pane: Vec<String>, pub left: Vec<String>, pub right: Vec<String> }
  pub enum MentionError { ClosedPane(u32) }
  ```
  Fluent: `assistant-pane-words = pane, panel` (es: `panel, panel`), `assistant-pane-left = left` (es: `izq, izquierdo, izquierda`), `assistant-pane-right = right` (es: `dcha, derecho, derecha`).

- [ ] **Step 1: Failing tests** (unit, in `assistant.rs` tests):
  - `submit_sends_every_pane_and_the_mentions`: ctx 3 panes, input `copia @informe.pdf a @3` with `informe.pdf` in the active pane's entries → `params.panes.len()==3`, `mentions == [Path(active/informe.pdf), Pane{n:3}]`, `here`/`other` from `active`/`other`.
  - `reach_follows_the_slot`: mention `@3` (slot 7) in one message; next message with slot 7 now at another folder and numbered 2 → `panes` has it as `n:2` with the new path and it is still in reach (`reach().contains(&7)`).
  - `a_closed_pane_mention_is_refused_before_sending`: `@4` with 3 panes → `Err(ClosedPane(4))`, input kept.
  - `an_unresolved_mention_is_plain_text`: `@nada.txt` not in entries → no mention, text unchanged.
  - `pane_words_rewrite_only_existing_numbers`: typing `"mira el panel 3 "` with 3 panes → input `"mira el @3 "`; with 2 panes → unchanged; `"panel izq "` → `"@left "`.
  - `tab_completes_a_unique_mention`: input `@inf`, entries `informe.pdf`, `notas.txt` → Tab → `@informe.pdf `; entries `informe.pdf`, `info.txt` → Tab → `@info` (common prefix, no space).
  - `backspace_removes_a_whole_mention`: input `ver @informe.pdf` + Backspace → `ver `.
  - `category_words_narrow_the_picker`: `@file inf` → only files starting `inf`; `@folder ` → only folders; `@pane ` → only panes; `@fichero ` → no category, matched as a name (nothing).
- [ ] **Step 2: Run** `just t norte-frontend` → FAIL.
- [ ] **Step 3: Implement.** Mentions are parsed from the text at submit (tokens `@\S+`), resolved: number → pane; `left`/`right` → first/last pane; `/…`, `~/…` → absolute (`~` from the env home the frontend knows, else unresolved); otherwise a name or `a/b/` relative to the active pane, resolved against `entries` for the first segment (deeper segments trusted to the core, which stats them). Reach set by slot grows with mentioned panes; cleared with the conversation.
- [ ] **Step 4: Run** `just t norte-frontend` → PASS. Update the two frontends' call sites minimally to the new `submit/ask` (they pass a two-pane ctx for now) so the workspace compiles: `cargo check --workspace --all-targets`.
- [ ] **Step 5: Commit** `feat(frontend): @ mentions, pane words and reach by slot`.

### Task 6: The window — numbers, context line, picker

**Files:**
- Modify: `crates/norte-ui-host/src/dto.rs` (`BrowserSlotView.pane_number: Option<u32>`, assistant view `context: Vec<AssistantPaneView>`, `mentions: Vec<MentionItemView>`), `crates/norte-ui-host/src/controller/assistant.rs` (~463 build `PanesCtx` from visible listing slots in layout reading order), `crates/norte-ui-host/src/bridge.rs` (`BRIDGE_VERSION = 133`), `crates/norte-ui-host/tests/golden/envelope.json`
- Modify: `crates/norte-gui-tauri/ui/src/types.ts` (`BRIDGE_VERSION = 133`, DTOs), `ui/src/render.ts` (~695 header badge), `ui/src/render/assistant.ts` (context line, `@` picker like the skills picker, chips strip under the field), `ui/src/style.css` (theme variables only)
- Test: `crates/norte-ui-host/tests/controller/assistant.rs`, `ui/tests/*.test.ts`, one `just gui-e2e` scene

**Interfaces:**
- Consumes: Task 5 API.
- Produces: `AssistantPaneView { n: u32, display: String, active: bool, in_reach: bool }`, `MentionItemView { label: String, insert: String, kind: "pane"|"dir"|"file" }`, `UiAction::AssistantMentionPick { insert: String }`.

- [ ] **Step 1: Failing tests:** host test `three_listing_slots_are_numbered_in_reading_order` (layout with 3 browsers → `pane_number` 1,2,3; a hidden tab → `None`); host test `the_context_line_follows_focus`; vitest `the @ picker lists panes then entries and Tab completes`; vitest `a slot header shows its number`.
- [ ] **Step 2: Run** `just t norte-ui-host`, `npx vitest run` → FAIL.
- [ ] **Step 3: Implement.** A subfolder typed after `@name/` is listed through the existing `HostBackend::list` and cached for the picker until the input leaves that prefix.
- [ ] **Step 4: Run** both + `just gui-ci` → PASS; one `just gui-e2e` scene showing the context line and a chip.
- [ ] **Step 5: Commit** `feat(window): pane numbers, the chat's context line and the @ picker (bridge 133)`.

### Task 7: The terminal — numbers, context line, picker

**Files:**
- Modify: `crates/norte-tui/src/assistant.rs` (~41/52 build the two-pane `PanesCtx`), `crates/norte-tui/src/ui/assistant_panel.rs` (context line, `@` picker as the `/` one), the pane title painter (number `1`/`2`)
- Test: `crates/norte-tui/tests/assistant.rs`

- [ ] **Step 1: Failing tests:** `the_pane_titles_carry_their_number`, `the_assistant_panel_shows_its_panes`, `at_opens_a_picker_and_tab_completes` (buffer assertions, as the existing assistant tests).
- [ ] **Step 2: Run** `just t norte-tui` → FAIL.
- [ ] **Step 3: Implement** with the Task 5 API; the picker reuses the skills picker's painter.
- [ ] **Step 4: Run** `just t norte-tui`, `just c` → PASS; `just repro-tui many` + `just repro-shot` to look at it once.
- [ ] **Step 5: Commit** `feat(tui): pane numbers, the chat's context line and the @ picker`.

### Task 8: Close

- [ ] CHANGELOG (Added: panes and mentions; Changed: the card), `just ci-fast` once, memory note, ask Oscar before merging/pushing `main`; after the push `just link` + `just link-gui`.

# AI providers, BYOK and Settings → AI — Implementation Plan (phase 1)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A reader configures cloud and local AI providers from Settings in
both frontends — key stored by the daemon in the keyring, a Test that lists
the provider's real models, roles (chat / documents / embeddings), and
capabilities that say whether a model reads PDFs and images.

**Architecture:** The daemon owns secrets and providers: new human-only
methods store a key, test a provider, report status and reload `[ai]`
without a restart. `norte.toml` stays the source of truth for everything
but the key; frontends write it with `norte_config` (as Settings does
today) and then ask the daemon to reload. A pure model in `norte-frontend`
(the AI section and the provider dialog) is painted by the TUI and by the
window through `norte-ui-host`.

**Tech Stack:** Rust (norte-ai, norte-config, norte-connect, norte-proto,
norte-core, norte-client, norte-frontend, norte-ui-host, norte-tui), the
window's TypeScript renderer, `keyring` (already a dependency of
norte-connect), Fluent.

**Spec:** `docs/superpowers/specs/2026-12-19-assistant-skills-design.md`
(§2 and §10 phase 1). Read it first.

## Global Constraints

- Keys never in `norte.toml`, logs, journal, errors or tracing fields
  (rule 10). Keyring account = `ai:<name>` (the one `resolve_and_build`
  already reads). Headless fallback = `secrets.age` via the existing
  `SecretResolver::store_in_age`.
- Every new wire method is HUMAN-only (`human_only(&actor)?`), like
  `connection.provide_secret`.
- Protocol bump is ADDITIVE: `1.0.0` → `1.1.0`. Use the `proto-change`
  skill; `protocol-guardian` reviews Task 4.
- AI stays opt-in (ADR 0031): nothing here turns `[ai] enabled` on by
  itself; saving the first provider asks the reader whether to enable AI.
- Provider kinds on disk stay `anthropic | ollama | openai-compat`. The
  dialog's "OpenAI" preset writes `openai-compat` with
  `base_url = "https://api.openai.com/v1"`.
- Provider names: `[a-z0-9_-]{1,32}` — the dialog refuses others, so no
  TOML quoting question ever arises.
- Test timeout: 10 s; it is cancelled when the dialog closes.
- Every user-facing string in BOTH `crates/norte-i18n/i18n/en.ftl` and
  `es.ftl`.
- No new catalogue command and no new chord: the AI section lives in the
  existing Settings screen and its dialog uses the dialog context's keys.
  If one is added anyway, the seven-preset rule in CLAUDE.md applies.
- Caps beyond output tokens (max files, bytes, calls) are NOT in this
  phase: nothing would enforce them until the loop exists (phase 2), and an
  unenforced knob is a lie. `max_output_tokens` is in, and enforced.
- Gate budget: `just t <crate>` in the loop; ONE `just ci-fast` after Task
  5 and one at the end; `just gui-ci` before pushing `main`.

## Review Focus

1. A key pasted with a trailing newline or spaces is trimmed; a key that is
   empty after trimming is refused at the dialog AND in the daemon (the
   #320 lesson: a silent empty secret becomes an identity change).
2. Keyring unavailable (headless, locked) → stored in `secrets.age`, and
   the reader is told WHERE; never written in plain text anywhere.
3. Test against an unreachable host, a wrong key, or a server that never
   answers → a category message (auth / network / timeout / not found)
   within 10 s, no hang, and closing the dialog cancels it.
4. Removing a provider a role names clears that role in the same write;
   otherwise the next load names a provider that does not exist.
5. `ai.reload` over a `norte.toml` that no longer parses → a notice, and
   the providers already installed keep working.

Each line has its test in the owning task (marked **[RF n]**).

---

### Task 1: Capabilities that say what a model reads, and real model lists

**Files:**
- Modify: `crates/norte-ai/src/provider.rs` (AiCaps, new `CapsOverride`)
- Modify: `crates/norte-ai/src/anthropic.rs`, `openai_compat.rs`, `ollama.rs`
- Modify: `crates/norte-ai/src/lib.rs` (re-export)

**Interfaces:**
- Produces:
  - `AiCaps::DOCUMENTS = 1 << 3` (accepts a PDF as a file),
    `AiCaps::VISION = 1 << 4` (accepts images).
  - `pub struct CapsOverride { pub documents: Option<bool>, pub vision: Option<bool> }`
    and `pub fn with_caps(inner: SharedAiProvider, o: CapsOverride) -> SharedAiProvider`
    — a delegating wrapper whose `capabilities()` sets/clears the two bits
    when the override is `Some`, everything else forwarded.
  - `list_models()` really queries: Anthropic `GET {base}/v1/models`
    (headers `x-api-key`, `anthropic-version`), OpenAI-compatible
    `GET {base}/models` (Bearer), Ollama `GET {base}/api/tags`. Returns ids
    sorted; `context_window` when the response carries it.

- [ ] **Step 1: Failing tests** (use `crate::http::testutil::{response, serve_once}`)
  - `anthropic::tests::claude_3_and_later_read_documents_and_images`:
    model `claude-sonnet-4-5` → caps contain `DOCUMENTS | VISION`;
    `claude-2.1` and `claude-instant-1.2` → neither.
  - `openai_compat::tests::the_official_api_declares_by_model`: base
    `https://api.openai.com/v1` + `gpt-4o` → both; + `gpt-3.5-turbo` →
    neither; any other host + `gpt-4o` → neither.
  - `ollama::tests::ollama_declares_neither_by_default`.
  - `provider::tests::an_override_sets_and_clears`: wrap a fake with
    `{documents: Some(true), vision: Some(false)}` over a provider that has
    VISION → caps have DOCUMENTS, lack VISION, keep STREAMING.
  - `{anthropic,openai_compat,ollama}::tests::list_models_reads_the_catalogue`:
    serve a canned body with two models → both ids, sorted.
  - `…::list_models_maps_401_to_auth`: → `AiError::Auth`.
- [ ] **Step 2:** `just t norte-ai` → the new tests FAIL.
- [ ] **Step 3:** Implement. The model→caps rule is a private
  `fn reads_files(model: &str) -> bool` per provider (prefix table, one
  line of comment per prefix family). No network to decide caps.
- [ ] **Step 4:** `just t norte-ai` → PASS; `cargo test -p norte-ai --doc`.
- [ ] **Step 5:** Commit `feat(ai): capabilities for documents and images, and real model lists`.

### Task 2: `[ai]` learns roles, overrides and an output cap; nested tables persist

**Files:**
- Modify: `crates/norte-config/src/schema.rs` (`AiSection`, `AiProviderEntry`)
- Modify: `crates/norte-config/src/load.rs` (`AiSettings`, merge, new persist fns)
- Test: in-file tests of both

**Interfaces:**
- Produces (schema, all `Option`, later-layer-wins like their siblings):
  - `[ai] chat_provider`, `document_provider`, `max_output_tokens: u32`.
  - `[ai.providers.<n>] documents: bool`, `vision: bool`.
  - `AiSettings` gains `chat_provider`, `document_provider`,
    `max_output_tokens: Option<u32>`; `AiProviderEntry` gains
    `documents`, `vision: Option<bool>`.
  - `pub fn persist_set_at(dir: &Path, table: &[&str], key: &str, value: toml_edit::Value) -> io::Result<PathBuf>`
    — `persist_set` generalised to a table PATH (`&["ai","providers","work"]`);
    `persist_set` becomes a one-line call to it. Same lock, same shape guard
    at every level.
  - `pub fn persist_remove_table(dir: &Path, table: &[&str]) -> io::Result<PathBuf>`
    — removes `[ai.providers.<n>]`; absent is `Ok`.
- [ ] **Step 1: Failing tests**
  - `load::tests::ai_roles_and_overrides_parse`: a TOML with all new keys →
    values in `AiSettings`.
  - `load::tests::persist_set_at_writes_a_nested_table`: into an empty dir,
    write `kind`, `model` under `["ai","providers","work"]` → file parses
    and has `[ai.providers.work]` with both keys (explicit table, not
    dotted keys).
  - `load::tests::persist_remove_table_keeps_siblings`: two providers,
    remove one → the other and `[ai] enabled` survive; removing an absent
    one is `Ok`.
  - `load::tests::persist_set_at_refuses_a_scalar_in_the_path`: `ai = 3` in
    the file → `InvalidData`, file unchanged.
- [ ] **Step 2:** `just t norte-config` → FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `just t norte-config` → PASS; `cargo test -p norte-config --doc`
  (struct fields changed: doctests build literals).
- [ ] **Step 5:** Commit `feat(config): AI roles, capability overrides and nested-table persistence`.

### Task 3: The core resolves roles, stores keys and reloads `[ai]`

**Files:**
- Modify: `crates/norte-connect/src/secret.rs` (store / forget in keyring)
- Modify: `crates/norte-core/src/ai.rs` (AiConfig fields, role resolution, build with overrides)
- Modify: `crates/norte-core/src/team.rs` (factor `equip_ai`)
- Modify: `crates/norte-core/src/ai_chat.rs` and rename/organize call sites (`max_tokens`)

**Interfaces:**
- Consumes: Task 1 `with_caps`, `CapsOverride`; Task 2 `AiSettings` fields.
- Produces:
  - `SecretResolver::store(&self, account: &str, secret: &Secret) -> Result<SecretOrigin, ConnectError>`:
    keyring first (`spawn_blocking`), on keyring unavailable →
    `store_in_age`; returns where it went. Rejects an empty secret
    (`SecretEmpty`) before touching anything.
  - `SecretResolver::forget(&self, account: &str) -> Result<bool, ConnectError>`:
    removes from keyring and age; `true` if anything was removed.
  - `SecretResolver::without_keyring(config_dir)` — test seam: behaves as
    if the keyring were unavailable (and is what tests use; no test touches
    the user's real keyring).
  - `AiConfig` gains `chat_provider`, `document_provider: Option<String>`,
    `max_output_tokens: Option<u32>`; `AiProviderConfig` gains
    `caps: CapsOverride`.
  - `AiConfig::chat_provider_config()`: `chat_provider` → else
    `rename_provider` (legacy name for the same slot) → else the single
    provider. `rename_provider_config()` keeps its rule but falls back to
    `chat_provider`. `document_provider_config()`: named → else chat's.
  - `build_provider` wraps with `with_caps(.., cfg.caps)`.
  - `pub async fn equip_ai(engine: &Engine, config_dir: &Path) -> Vec<Notice>`
    in `team.rs`: what `equipar` did for AI, now callable again. On a load
    error it returns the notice and leaves the installed providers and
    config untouched. `equipar` calls it.
  - Every `ChatRequest` the core builds sets
    `max_tokens = config.max_output_tokens` when present.
- [ ] **Step 1: Failing tests**
  - `secret::tests::store_without_keyring_goes_to_age_and_resolves`:
    `without_keyring` → `store("ai:x", "k")` = `Age`; `resolve` gives `k`.
  - `secret::tests::store_refuses_blank` **[RF 1]**: `"  \n"` →
    `SecretEmpty`, nothing written (age file absent).
  - `secret::tests::forget_removes_from_age`.
  - `ai::tests::chat_role_falls_back_to_rename_then_single`.
  - `ai::tests::document_role_defaults_to_chat`.
  - `ai::tests::an_override_reaches_the_built_provider`: openai-compat +
    `documents = true` → built provider's caps contain DOCUMENTS.
  - `tests/ai_chat.rs::the_output_cap_reaches_the_request`: config
    `max_output_tokens = 300`, capturing fake → request `max_tokens == Some(300)`.
  - `team::tests::reload_over_a_broken_file_keeps_what_was_installed`
    **[RF 5]**: equip with a valid file, break it, `equip_ai` again →
    one notice, `engine.ai_parts()` still `Some` with the old provider id.
- [ ] **Step 2:** `just t norte-connect`, `just t norte-core` → FAIL.
- [ ] **Step 3:** Implement. Trim happens in the daemon handler (Task 4),
  not in `store`: `store` refuses blank, it does not edit what it is given.
- [ ] **Step 4:** both suites PASS; `cargo test -p norte-core -p norte-connect --doc`.
- [ ] **Step 5:** `security-reviewer` on Tasks 3 (keys) — dispatch, keep
  working on Task 4 meanwhile, apply findings before committing Task 3.
- [ ] **Step 6:** Commit `feat(core): AI roles, keys stored by the daemon, and [ai] reload`.

### Task 4: Wire — status, test, keys and reload (proto 1.1.0)

**Files:**
- Modify: `crates/norte-proto/src/methods.rs` (+ types), goldens, schema, catalog test
- Modify: `crates/norte-core/src/daemon/server.rs` (dispatch + handlers; a new
  `daemon/ai_settings.rs` if the handlers pass ~150 lines)
- Modify: `crates/norte-client/src/…` (typed calls)
- Test: `crates/norte-core/tests/daemon/ai_settings.rs` (register in its `main.rs`/`it.rs`)

**Interfaces:**
- Produces (use the `proto-change` skill for the order of goldens/schema):
  - `ai.status` → `AiStatusResult { enabled, local_only, chat: Option<String>, documents: Option<String>, embed: Option<String>, max_output_tokens: Option<u32>, providers: Vec<AiProviderStatus> }`;
    `AiProviderStatus { name, kind, model, base_url: Option<String>, is_local: bool, reads_documents: bool, reads_images: bool, key: AiKeyOrigin }`;
    `AiKeyOrigin = none | env | keyring | age` (`#[non_exhaustive]`-style
    `Unknown` for N-1 per the repo's enum convention). Never the key.
  - `ai.provider_test { provider: AiProviderSpec, key: Option<String> }`
    → `AiProviderTestResult { models: Vec<AiModel>, reads_documents, reads_images, is_local }`,
    or error `AiTestFailed { reason: AiTestReason }` with
    `AiTestReason = auth | network | timeout | not_found | protocol | unknown`.
    `AiProviderSpec { name, kind, model, base_url, documents: Option<bool>, vision: Option<bool> }`.
    `key` given = test THAT key without storing it; absent = the stored one.
  - `ai.secret_set { name, key }` → `{ stored_in: AiKeyOrigin }`;
    the handler trims, refuses blank (`INVALID_PARAMS`).
  - `ai.secret_forget { name }` → `{ removed: bool }`.
  - `ai.reload` → `{ notices: Vec<String> }` (calls `equip_ai`).
  - All five: `human_only`. `ai.provider_test` is on the cancelable arm
    (dropping the call cancels the HTTP request) with a 10 s timeout.
  - `norte-client`: `ai_status`, `ai_provider_test`, `ai_secret_set`,
    `ai_secret_forget`, `ai_reload` with the result types above.
- [ ] **Step 1: Failing tests** (daemon, fake HTTP via `norte-ai`'s testutil
  or a local listener)
  - `an_agent_may_not_set_a_key`: agent actor → `INVALID_REQUEST` for each
    of the five.
  - `status_never_carries_the_key`: set `"sk-secret-123"`, serialize the
    status reply → the string does not contain it; `key == age` (test
    resolver without keyring).
  - `a_blank_key_is_refused` **[RF 1]**: `"  \n"` → `INVALID_PARAMS`; a
    key `"sk-1\n"` is stored as `"sk-1"`.
  - `a_test_against_nothing_says_network_within_the_timeout` **[RF 3]**:
    base_url to a closed port → `network`; to a listener that never answers
    → `timeout`, test finishes in < 12 s (use `tokio::time::pause` if the
    handler takes its timeout from a parameter the test can shorten).
  - `a_wrong_key_says_auth` **[RF 3]**: listener answering 401 → `auth`.
  - `reload_picks_up_a_new_provider`: write a provider with
    `persist_set_at`, `ai.reload` → `ai.status` lists it.
- [ ] **Step 2:** `just t norte-core`, `just t norte-proto` → FAIL.
- [ ] **Step 3:** Implement; `NORTE_UPDATE_SCHEMA=1 just t norte-proto`.
- [ ] **Step 4:** suites PASS; `cargo test -p norte-proto -p norte-client --doc`.
- [ ] **Step 5:** `protocol-guardian` + `security-reviewer` (one dispatch
  each, with the commit range and: "is a key in `ai.provider_test` params a
  leak path — logs, tracing, error Display?"). Apply BLOCKER/MAJOR.
- [ ] **Step 6:** Commit `feat(proto): AI provider status, test, keys and reload (1.1.0)`.

### Task 5: The AI section and the provider dialog, as a model

**Files:**
- Create: `crates/norte-frontend/src/ai_settings.rs` (section + dialog model)
- Modify: `crates/norte-frontend/src/settings.rs` (`Section::Ai`, ORDER, label)
- Modify: `crates/norte-frontend/src/lib.rs`
- Modify: `crates/norte-i18n/i18n/{en,es}.ftl`

**Interfaces:**
- Consumes: Task 4 `AiStatusResult`, `AiProviderTestResult`.
- Produces:
  - `Section::Ai` — a projected section like `Paths` (rows come from the
    host, not from `catalog()`), placed after `Behavior`.
  - `pub struct AiSection` built by `AiSection::from_status(&AiStatusResult)`;
    `rows() -> Vec<AiRow>`, where `AiRow` = `Toggle{Enabled|LocalOnly}`,
    `Role{Chat|Documents|Embed, current: Option<String>}`,
    `OutputCap(Option<u32>)`, `Provider(AiProviderStatus)`, `AddProvider`.
  - `AiSection::activate(&self, row: usize) -> AiEffect` and
    `cycle_role(&self, role, delta: i32) -> AiEffect`:
    `AiEffect = Write(Vec<PendingWrite>) | Remove{name, writes: Vec<PendingWrite>} | OpenDialog(ProviderDialog) | None`.
    Role cycling goes through provider names then "none" (unset).
    Removing a provider whose name a role holds returns, in `writes`, the
    unsets of those roles **[RF 4]**.
  - `pub struct ProviderDialog` with `Preset = Anthropic | OpenAi | Ollama | Other`,
    fields `name, base_url, model, key (masked in any display), documents, vision`;
    `ProviderDialog::new(preset)` fills defaults (Anthropic:
    `base_url = None`, name `anthropic`; OpenAI: `openai-compat` +
    official URL, name `openai`; Ollama: `http://127.0.0.1:11434`, name
    `local`; Other: empty base_url, required).
    `validate(&self, existing: &[String]) -> Result<(), DialogError>`
    (`BadName | NameTaken | NeedsBaseUrl | NeedsModel`).
    `test_request(&self) -> AiProviderSpec + Option<String>` (key trimmed,
    `None` when blank — blank means "keep the stored one" for an edit).
    `apply_test(&mut self, r: Result<AiProviderTestResult, AiTestReason>)`
    stores the model list; picking one sets `model`.
    `save_plan(&self, first_provider: bool) -> SavePlan` where
    `SavePlan { secret: Option<String>, writes: Vec<PendingWrite>, ask_enable: bool }`
    — the frontend runs: `ai.secret_set` (if any) → `persist_set_at` writes
    → `ai.reload`; `ask_enable` when this is the first provider and AI is off.
  - Fluent ids: `settings-section-ai`, `ai-row-*`, `ai-dialog-*`,
    `ai-test-reason-*` (one per `AiTestReason`), `ai-key-origin-*`.
- [ ] **Step 1: Failing tests** (in-file, pure)
  - `the_first_provider_asks_to_enable_ai`.
  - `removing_a_provider_clears_the_roles_that_name_it` **[RF 4]**.
  - `a_name_outside_the_charset_is_refused`: `"mi proveedor"`, `"a.b"`,
    `""`, 33 chars → `BadName`; `"work-2"` ok; existing → `NameTaken`.
  - `other_needs_a_base_url`, `the_openai_preset_writes_openai_compat`.
  - `a_blank_key_on_edit_keeps_the_stored_one`: key `"   "` →
    `save_plan().secret == None`.
  - `the_key_never_shows`: `format!("{dialog:?}")` and the display of the
    key field do not contain the typed key.
  - `every_test_reason_has_a_string`: each `AiTestReason` variant resolves
    in both locales (the repo's guard pattern for proto values).
- [ ] **Step 2:** `just t norte-frontend` → FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** PASS; `cargo test -p norte-frontend --doc`.
- [ ] **Step 5:** Commit `feat(frontend): the AI settings section and provider dialog model`.
- [ ] **Step 6:** `just ci-fast` (the plan's mid-point run).

### Task 6: The window paints it

**Files:**
- Modify: `crates/norte-ui-host/src/settings.rs` (project `Section::Ai` like `Paths`)
- Modify: `crates/norte-ui-host/src/controller/settings.rs` (actions, effects → client calls)
- Modify: `crates/norte-ui-host/src/dto.rs` (`SettingsSectionView::Ai`, dialog view)
- Modify: `crates/norte-gui-tauri/ui/src/render/settings.ts`, `types.ts`, `style.css`
- Test: `crates/norte-ui-host/tests/controller/settings_ai.rs`, `ui/tests/settings-ai.test.ts`

**Interfaces:**
- Consumes: Task 5 model, Task 4 client calls.
- Produces: the window's Settings shows the AI section (toggles, roles,
  output cap, provider rows with "key: keyring/env/age/none" and
  "reads PDF / images" badges, "+ Add provider"); the provider dialog is a
  modal with preset choice, fields, masked key, **Test** (spinner, then the
  model list or the reason), Save, Cancel. Writes go through the same
  off-actor path the existing `PendingWrite`s use (rule 2).
- [ ] **Step 1: Failing tests**
  - ui-host: `adding_a_provider_stores_the_key_writes_and_reloads`: fake
    backend records the calls in order `ai_secret_set`, (config file
    written), `ai_reload`; the section then lists the provider.
  - ui-host: `closing_the_dialog_cancels_the_test` **[RF 3]**: a test held
    by a gate, dialog closed → the backend's call future is dropped.
  - ui-host: `the_key_is_not_in_any_view`: snapshot JSON after typing a key
    does not contain it.
  - vitest: the section renders a provider row with its badges; the key
    input is `type=password`.
- [ ] **Step 2:** `just t norte-ui-host`, vitest → FAIL.
- [ ] **Step 3:** Implement; design per the window's VS Code look (ADR
  0131–0138) with the `impeccable` skill.
- [ ] **Step 4:** PASS; `just gui-ci`.
- [ ] **Step 5:** Commit `feat(gui): Settings → AI with provider dialog and Test`.

### Task 7: The TUI paints it

**Files:**
- Modify: `crates/norte-tui/src/screens/settings.rs` (+ a dialog overlay file
  next to the existing ones)
- Test: `crates/norte-tui/tests/settings_ai.rs` + its `#[path] mod` line in `tests/it.rs`

**Interfaces:**
- Consumes: Task 5 model, Task 4 client calls.
- Produces: the same section and dialog in characters; the key field
  shows `••••`; Test shows the model list as a pick list.
- [ ] **Step 1: Failing tests** (TestBackend render + key events)
  - `the_ai_section_lists_providers_with_their_key_origin`.
  - `saving_runs_secret_then_writes_then_reload` (same order as Task 6).
  - `the_key_is_never_painted`: buffer after typing does not contain it.
- [ ] **Step 2:** `just t norte-tui` → FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** PASS; tmux harness once by hand (memory
  "tui-harness-tmux"): add an Ollama provider against a closed port →
  "network" in ≤ 10 s.
- [ ] **Step 5:** Commit `feat(tui): Settings → AI with provider dialog and Test`.

### Task 8: Decision, help and changelog

**Files:**
- Create: `docs/adr/0194-ai-providers-are-configured-in-settings-and-the-daemon-keeps-the-keys.md` (use `/adr`)
- Modify: `docs/adr/README.md`, `CHANGELOG.md`, the help topic for AI
  (find it with `rg -l "ai-help|help-topic-ai" crates/norte-i18n`)

- [ ] **Step 1:** ADR: options (frontend writes keyring / daemon writes
  keyring / keys in config) and why the daemon; roles and the
  `rename_provider` legacy alias; why limits other than output tokens wait
  for phase 2.
- [ ] **Step 2:** CHANGELOG `Added`: Settings → AI, Test, keys in the
  keyring, roles, `documents`/`vision`. Help topic in both locales.
- [ ] **Step 3:** Commit `docs: AI providers in Settings (ADR 0194)`;
  merge to `main` once, `just link` + `just link-gui`, push `main` (the
  hook is the gate).

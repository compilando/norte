# Assistant documents (4a): read content, with consent — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The assistant can read what files SAY — PDF, DOCX, ODT, plain text, and images/PDF as attachments to models that take them — and nothing leaves the machine without the reader's yes for that skill, that provider and that folder.

**Architecture:** One new loop tool, `read`, that selects files like `find` and hands their content to the run's model: as an attachment when the provider declares `DOCUMENTS`/`VISION`, else as text extracted in the daemon. Before the first remote send the run ASKS (`AiRunEvent::Ask`, answered by `ai.answer`); "always" grants live in a consent store in the state dir, listed and revoked from Settings → AI. Every run that sent content ends with an egress line. Caps (files, bytes) pause with the same Ask.

**Tech Stack:** Rust (norte-core, norte-ai, norte-proto, norte-client, norte-frontend, norte-tui, norte-ui-host), TypeScript renderer, Fluent. One new crate for PDF text (Task 2, rule 8).

**Spec:** `docs/superpowers/specs/2026-12-19-assistant-skills-design.md` — §4 (`read`), §5 (scope, consent, egress), §2 (caps), §3 (skills), phase 3 of §10. Builds on ADR 0199 (`ai.run`). Phase 3's `classify`, `extract`, tables and `export` are plan **4b**, next.

## Global Constraints

- **Generalist only** (Oscar, 2026-12-20): no skill or tool for a concrete case (payslips, invoices). Built-ins are `read` ("read and answer") and `summarise`; a domain lives in the reader's question or a user skill.
- Anti-goal: content leaves the machine only with a yes for (skill, provider, scope root), never from a denied prefix; `local_only` refuses remote outright; a local provider never asks.
- Consent covers what will actually be SENT; a later send of a subset does not ask again; anything outside the consented set asks.
- "Always" key = (skill name + hash of the whole skill file, provider name, scope root); covers that root and below; stored in user STATE, not `norte.toml`; revocable in Settings → AI.
- Formats: read PDF, DOCX, ODT, plain text/Markdown/CSV; images JPEG, PNG, WebP only to a `VISION` model. No OCR: a PDF with no text and no `DOCUMENTS` provider is `no_text`, said, never guessed. Out: HEIC, `.doc`, XLSX input.
- Attachments: `DOCUMENTS` → Anthropic, OpenAI-compatible only when config says `documents = true`; `VISION` → Anthropic, OpenAI-compatible, Ollama by config (the caps already in `norte_ai::AiCaps`).
- Windows: no external programs; pure-Rust crates only.
- Protocol stays **1.1.0** (unreleased, additive); bridge **127 → 128**. `protocol-guardian` and `security-reviewer` before the wire and consent commits.
- Rule 2: PDF parsing is CPU and goes through `spawn_blocking`; a parser panic is an unreadable file, never a dead daemon.
- Names to the model escaped as today (`norte_orders::escape_name`), content inside a block marked as DATA; nothing read can widen the scope (fixed at run start: the two panes minus denied prefixes).
- Every user-facing string in Fluent, both locales; keys in all seven presets if any binding is added (none planned: the card answers with Enter/1/2/3 inside the panel).

## Review Focus

1. **The reader takes longer than five minutes to answer the card.** The daemon pump (`AI_CHAT_TURN_MAX`) and both frontends' `RUN_MAX` must not count time spent waiting on an Ask; the run is still alive and proceeds on the answer. Pinned in Tasks 6 and 7 (`an_ask_does_not_spend_the_deadline`).
2. **A file under a denied prefix inside a `read` selection**: never sent, never named on the card, not counted in its files/bytes. Pinned in Task 5 (`read_cuts_denied_files_from_the_card_and_the_send`).
3. **A malformed, encrypted or hostile PDF** (truncated, garbage, a decompression bomb by object streams): `unreadable` with a category, the run goes on, the daemon lives. Pinned in Task 2 (`a_broken_pdf_is_unreadable_not_a_panic`).
4. **"No" sends nothing**: the provider's recorded requests after a No carry no file content and no attachment. Pinned in Task 5 (`no_sends_nothing`).
5. **A skill edited after "always"** asks again; the same skill over a WIDER root asks again; a narrower root does not. Pinned in Task 4.

---

### Task 1: Wire — `Ask`, `Egress`, `ai.answer`, `ai.consents`, `ai.consent_revoke`

**Files:**
- Modify: `crates/norte-proto/src/methods.rs` (next to `AiRunEvent`, ~3897)
- Modify: `crates/norte-proto/tests/golden_types.rs`, `crates/norte-proto/tests/golden/types/*.json`, `docs/schema/proto.schema.json`, the RPC catalogue (ADR 0089) and its guard tests
- Modify: `crates/norte-client/src/remote/mod.rs` (SDK methods)

**Interfaces — Produces** (all `#[non_exhaustive]` enums with a `#[serde(other)] Unknown`, as `AiRunEvent` does):
```rust
// AiRunEvent gains:
Ask { ask: AiRunAsk },
Egress { provider: String, files: u64, bytes: u64, how: AiConsentHow },

pub enum AiRunAsk {
    /// Content of `files` files (`bytes` in all) would go to `provider`.
    Consent { skill: String, provider: String, root: VPath, files: u64, bytes: u64, first: Vec<VPath> },
    /// A cap stopped the run; `done` of it was used.
    Cap { cap: AiRunCap, done: u64 },
    Unknown,
}
pub enum AiRunCap { Files, Bytes, Unknown }
pub enum AiRunAnswer { Once, Always, No, Unknown }   // for Cap: Once = continue, No = stop
pub enum AiConsentHow { Once, Always, Local, Unknown }

pub const AI_ANSWER: &str = "ai.answer";
pub struct AiAnswerParams { pub task_id: TaskId, pub answer: AiRunAnswer }   // result: empty object
pub const AI_CONSENTS: &str = "ai.consents";
pub struct AiConsentsResult { pub consents: Vec<AiConsentInfo> }
pub struct AiConsentInfo { pub skill: String, pub provider: String, pub root: VPath, pub granted_ms: i64 }
pub const AI_CONSENT_REVOKE: &str = "ai.consent_revoke";
pub struct AiConsentRevokeParams { pub skill: String, pub provider: String, pub root: VPath }
```
SDK: `ai_answer(&AiAnswerParams)`, `ai_consents()`, `ai_consent_revoke(&AiConsentRevokeParams)`.

- [ ] **Step 1:** Golden cases, ONE fixture per value of each closed vocabulary (`AiRunAsk::Consent`, `::Cap`; `AiRunCap::Files`, `::Bytes`; `AiRunAnswer::Once/Always/No`; `AiConsentHow::Once/Always/Local`; `AiRunEvent::Ask`, `::Egress`; the three params/results). Run `just t norte-proto` — Expected: FAIL (types missing).
- [ ] **Step 2:** Add the types with rustdoc + doctests (what an N-1 client sees: an `Ask` it cannot paint is `Unknown`, and the run waits until the deadline — say so). `PROTOCOL_VERSION` stays 1.1.0; extend its paragraph.
- [ ] **Step 3:** `NORTE_UPDATE_SCHEMA=1 just t norte-proto`; catalogue entries (human-only, owner-only for `ai.answer`); SDK methods. `just t norte-proto` and `cargo test -p norte-proto --doc` — Expected: PASS. The rpc_catalogue guards stay red until Task 6 (as in ADR 0199's plan).
- [ ] **Step 4:** Dispatch `protocol-guardian` on the diff; apply BLOCKER/MAJOR. Commit `feat(proto): the assistant asks before content leaves, and says what left`.

### Task 2: Text out of documents, in the daemon

**Files:**
- Create: `crates/norte-core/src/ai_text.rs`; Modify: `crates/norte-core/src/lib.rs`, `crates/norte-core/Cargo.toml`, workspace `Cargo.toml`
- Test: `crates/norte-core/tests/ai_text.rs` (+ its `#[path] mod` line in `tests/it.rs`); fixtures under `crates/norte-testkit` (a tiny PDF with text, a PDF with no text layer, a truncated PDF, a DOCX, an ODT) built in code where possible, else committed bytes < 8 KiB each.

**Interfaces — Produces:**
```rust
pub(crate) enum DocKind { Pdf, Docx, Odt, Text, Image(&'static str /* mime */), Other }
pub(crate) fn kind_of(path: &VPath, head: &[u8]) -> DocKind;   // extension (byte-lowercased) + magic (%PDF-, PK, JPEG/PNG/RIFF-WEBP)
pub(crate) struct Extracted { pub text: String, pub truncated: bool }
pub(crate) enum Unread { NoText, Unsupported, Unreadable(String), TooBig }
impl Engine {
    pub(crate) async fn extract_text(&self, path: &VPath, max_chars: usize, cancel: &CancellationToken)
        -> Result<Result<Extracted, Unread>, Error>;
}
pub(crate) const AI_READ_MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;
```
- PDF: read the bytes through the VFS (cap `AI_READ_MAX_FILE_BYTES` → `TooBig`), parse in `spawn_blocking` inside `std::panic::catch_unwind`; empty text → `NoText`.
- DOCX/ODT: read `word/document.xml` / `content.xml` through `VPath::archive_compose("zip", path, …)` — the engine composes the archive provider (no zip dependency); text from XML with `quick-xml` (already in the lock at 0.41; becomes a direct dependency), paragraph ends (`w:p`, `text:p`, `text:h`) as newlines.
- Text: lossy UTF-8 (`String::from_utf8_lossy`), BOM dropped.

- [ ] **Step 1 (rule 8):** Pick the PDF crate. Candidates: `pdf-extract` (over `lopdf`) and `lopdf` alone. Choose by: pure Rust, builds on Windows, `cargo deny check` clean, size in `cargo tree`, last release < 12 months. Record the choice and the rejected one in Task 10's ADR draft.
- [ ] **Step 2:** Tests, each failing first: `pdf_text_comes_out`, `a_pdf_without_text_is_no_text`, `a_broken_pdf_is_unreadable_not_a_panic` (truncated bytes and 4 KiB of garbage after `%PDF-1.7`), `docx_paragraphs_become_lines`, `odt_paragraphs_become_lines`, `plain_text_drops_its_bom`, `max_chars_truncates_and_says_so`, `a_file_over_the_byte_cap_is_too_big`, `kind_by_magic_beats_a_wrong_extension` (a PDF named `.txt`), `cancel_stops_a_long_extraction`. Run `just t norte-core` — Expected: FAIL.
- [ ] **Step 3:** Implement. Run `just t norte-core` — Expected: PASS.
- [ ] **Step 4:** Commit `feat(core): text out of PDF, DOCX, ODT and plain files, in the daemon`.

### Task 3: Attachments in `norte-ai`

**Files:**
- Modify: `crates/norte-ai/src/provider.rs`, `anthropic.rs`, `openai_compat.rs`, `ollama.rs`, `fake.rs`

**Interfaces — Produces:**
```rust
pub struct Attachment { pub mime: String, pub name: String, pub bytes: bytes::Bytes }
// ChatMessage gains:
pub attachments: Vec<Attachment>,   // default empty; only on User messages
```
Serialization: Anthropic `document` (application/pdf) and `image` blocks, base64; OpenAI-compatible `file` part (`file_data` data URL) for PDF and `image_url` data URL for images; Ollama `images` (base64) for images, a PDF is `AiError::Protocol("documents unsupported")`. A provider asked to carry what its caps do not declare returns `AiError::Protocol`, never drops it silently.

- [ ] **Step 1:** Count literals first: `rg -c "ChatMessage \{" --glob '*.rs'`; add constructors (`ChatMessage::user_with(text, attachments)`) instead of touching each literal where possible.
- [ ] **Step 2:** Tests against each provider's mock HTTP server (the existing `chat_*` tests' harness): `anthropic_sends_a_pdf_as_a_document_block`, `anthropic_sends_an_image_block`, `openai_sends_a_pdf_as_a_file_part`, `openai_sends_an_image_url`, `ollama_sends_images`, `ollama_refuses_a_pdf`, `an_attachment_beyond_the_caps_is_refused`. Expected: FAIL, then implement, then PASS (`just t norte-ai`, `cargo test -p norte-ai --doc`).
- [ ] **Step 3:** Commit `feat(ai): attachments — PDFs and images to the models that take them`.

### Task 4: The consent store

**Files:**
- Create: `crates/norte-core/src/ai_consent.rs`; Modify: `crates/norte-core/src/ai_skills.rs` (`Skill` gains `pub hash: String`, blake3 or sha256 of the whole file bytes — whichever the workspace already depends on)
- Test: `crates/norte-core/tests/ai_consent.rs`

**Interfaces — Produces:**
```rust
pub struct ConsentKey { pub skill: String, pub skill_hash: String, pub provider: String, pub root: VPath }
pub struct ConsentStore { /* path: <state_dir>/ai-consent.toml */ }
impl ConsentStore {
    pub fn open(path: PathBuf) -> Self;              // missing file = empty; broken file = empty + warn!, never a failure
    pub fn covers(&self, skill: &str, hash: &str, provider: &str, file: &VPath) -> bool;
    pub fn grant(&mut self, key: ConsentKey, now_ms: i64) -> Result<(), Error>;   // atomic write (temp + rename)
    pub fn revoke(&mut self, skill: &str, provider: &str, root: &VPath) -> Result<bool, Error>;
    pub fn list(&self) -> Vec<AiConsentInfo>;
}
```
Std I/O here runs only inside `spawn_blocking` at its callers (rule 2), as `ai_skills::load` does. Roots serialize as their VPath string form (bytes-safe: the wire form).

- [ ] **Step 1:** Tests: `always_covers_the_root_and_below`, `a_wider_root_asks_again`, `an_edited_skill_asks_again` (same name, other hash), `another_provider_asks_again`, `revoke_forgets_it`, `a_broken_store_is_empty_not_fatal`, `a_non_utf8_root_round_trips` (canonical testkit corpus name). Expected: FAIL; implement; PASS.
- [ ] **Step 2:** Commit `feat(core): consent grants for content, kept in state and revocable`.

### Task 5: `read` in the loop — ask, send, cap, egress

**Files:**
- Modify: `crates/norte-core/src/ai_run.rs`, `crates/norte-core/src/ai_skills.rs` (`TOOLS_KNOWN` gains `read`), `crates/norte-core/src/ai_chat.rs` (`ToolCall::Read(FindArgs)`, parsed like `find`)
- Create: `crates/norte-core/skills/read.md`, `crates/norte-core/skills/summarise.md` (both `content = "send"`, `tools = ["list","find","stat","read"]`, generalist bodies)
- Test: `crates/norte-core/tests/ai_run.rs`

**Interfaces:**
- Consumes: Task 1 types; Task 2 `extract_text`, `kind_of`; Task 3 `Attachment`; Task 4 `ConsentStore`.
- Produces:
```rust
// AiRunLimits gains (Default in parentheses):
pub read_max_files: u32,        // (20) files one run may send before it asks to continue
pub read_max_bytes: u64,        // (20 MiB) bytes one run may send before it asks to continue
pub read_max_chars: usize,      // (48 KiB) text per file to the model
// run() gains a receiver for answers:
answers: mpsc::Receiver<AiRunAnswer>,
consent: Arc<Mutex<ConsentStore>>,
```
Behaviour:
- `read` takes the `find` arguments; it selects with the same walk (`ai_find`'s search, same caps and exclusions) and reads at most `read_max_files` of the hits, in walk order.
- A send skill may now be CHOSEN by the model (`ToolCall::Skill`): no longer refused; the Ask covers it. With no active skill, `read` is not offered (the generic toolset stays `content = "none"`).
- Remote provider and not `covers(...)` for every selected file → send `Ask::Consent` (files, bytes, first ≤ 5 names, root = the pane root the files are under), wait on `answers` (cancellation wins): `Once` → proceed, `Always` → grant (spawn_blocking) then proceed, `No` → the tool result says "the reader declined; answer without the content", and nothing of those files is sent. Local provider (`ollama`, or a `base_url` on loopback) → no Ask, `AiConsentHow::Local`. `local_only` and a remote provider → refused before any read.
- Content goes to the model in the tool result as DATA: per file a header line (escaped relative name, kind, `truncated`), then the text; for `DOCUMENTS`/`VISION` kinds the bytes ride as an `Attachment` on the next request instead of text. `NoText`, `Unsupported`, `TooBig`, `Unreadable` are listed per file with their category, and counted.
- Crossing `read_max_files` or `read_max_bytes` → `Ask::Cap`; `Once` grants the same amount again, `No` ends the read with what it has.
- At the end of the run, if anything was sent: `AiRunEvent::Egress { provider, files, bytes, how }` before the Turn, and one `tracing::info!` line with the same numbers (no names).

- [ ] **Step 1:** Tests (scripted provider, MemProvider), each failing first:
  - `read_asks_before_sending_to_a_remote_provider` — the first event after the `read` Step is `Ask::Consent { files: 2, provider: "remote", .. }`.
  - `once_sends_and_says_so` — after `Once`, the provider's next request contains the files' text; the run ends with `Egress { files: 2, how: Once, .. }`.
  - `no_sends_nothing` — after `No`, no later request contains either file's text or any attachment (Review Focus 4).
  - `always_is_remembered_for_the_next_run` — a second run over the same root sends without an Ask.
  - `a_local_provider_never_asks` — `Egress { how: Local }`.
  - `local_only_refuses_a_remote_read`.
  - `read_cuts_denied_files_from_the_card_and_the_send` (Review Focus 2).
  - `a_vision_provider_gets_the_image_as_an_attachment`; `a_text_provider_gets_pdf_text_not_bytes`.
  - `the_files_cap_asks_to_continue`.
  - `unreadable_files_are_counted_not_hidden`.
  - `cancel_while_asking_ends_the_run` (rule 3).
  - `the_model_may_choose_a_send_skill_and_is_asked` .
  Run `just t norte-core` — Expected: FAIL.
- [ ] **Step 2:** Implement. `just t norte-core`, `cargo test -p norte-core --doc` — Expected: PASS.
- [ ] **Step 3:** Dispatch `security-reviewer` (questions: can content reach the model before the answer; can a document's text change the scope or the selected set; is the "always" key forgeable through a crafted skill name or root). Apply BLOCKER/MAJOR. Commit `feat(core): the assistant reads files — asking first, capped, and saying what left`.

### Task 6: Daemon and SDK

**Files:**
- Modify: `crates/norte-core/src/daemon/server.rs` (`handle_ai_run` ~6148, three new handlers), `crates/norte-core/src/backend/rename.rs` (embedded `ai_answer`, `ai_consents`, `ai_consent_revoke`), `crates/norte-client/src/remote/mod.rs`
- Test: `crates/norte-core/tests/` daemon AI tests (where the `ai.run` ones live)

**Interfaces — Produces:** `Backend::ai_answer(task_id, AiRunAnswer)`, `Backend::ai_consents()`, `Backend::ai_consent_revoke(params)`; the run's answer sender kept per task id in the daemon, reachable ONLY from the owning connection (`ai.answer` from another connection = `NOT_FOUND`, same as an unknown task).

- [ ] **Step 1:** Tests: `answer_reaches_the_run`, `another_connection_cannot_answer`, `an_answer_without_an_ask_is_invalid`, `an_ask_does_not_spend_the_deadline` (deadline shortened through a test seam — add one beside `AI_CHAT_TURN_MAX` if none exists; the Ask waits longer than it and the run still completes after the answer — Review Focus 1), `consents_list_and_revoke` (human-only: an agent connection gets the policy refusal). Expected: FAIL; implement; PASS. The rpc_catalogue guards go green here.
- [ ] **Step 2:** Commit `feat(daemon): ai.answer, ai.consents and ai.consent_revoke`.

### Task 7: Frontend model — the card, the egress line, the clock

**Files:**
- Modify: `crates/norte-frontend/src/assistant.rs`; Fluent in `crates/norte-i18n/i18n/{en,es}.ftl`

**Interfaces — Produces:**
```rust
pub enum Asking { Consent { skill, provider, root: VPath, files: u64, bytes: u64, first: Vec<VPath> }, Cap { cap: AiRunCap, done: u64 } }
impl Assistant {
    pub fn asking(&self) -> Option<&Asking>;
    pub fn answer(&mut self, a: AiRunAnswer) -> Option<AiRunAnswer>;   // clears the card; None when nothing asks
}
pub fn ask_lines(a: &Asking, lang: Lang) -> Vec<String>;   // the card, translated, UNMASKED (callers mask)
pub fn egress_line(provider: &str, files: u64, bytes: u64, how: AiConsentHow, lang: Lang) -> String;
```
`on_events` sets `asking` on `Ask`, files an `Egress` as a note on the next turn, and ignores both for a stale generation. `Always` is not offered for a Cap.

- [ ] **Step 1:** Tests: `an_ask_shows_a_card_until_answered`, `always_is_not_offered_for_a_cap`, `egress_lands_with_the_turn`, `a_stale_ask_is_dropped`. Fluent keys (both locales): `assistant-ask-consent` (provider, files, size), `assistant-ask-once`, `assistant-ask-always`, `assistant-ask-no`, `assistant-ask-cap-files`, `assistant-ask-cap-bytes`, `assistant-ask-continue`, `assistant-ask-stop`, `assistant-egress` (with `how`), `assistant-egress-local`. Expected: FAIL; implement; PASS (`just t norte-frontend`, `just t norte-i18n`).
- [ ] **Step 2:** Commit `feat(frontend): the assistant's consent card and egress line`.

### Task 8: TUI — the card, the answer, the consents in Settings → AI

**Files:**
- Modify: `crates/norte-tui/src/assistant.rs` (`drive`: `RUN_MAX` paused while `asking`; answers sent through `backend.ai_answer`), `crates/norte-tui/src/ui/assistant_panel.rs` (the card above the input), `crates/norte-tui/src/ai_screen.rs` (a "Consents" list with revoke)
- Test: `crates/norte-tui/tests/assistant.rs`, the AI screen's tests

Keys inside the panel while a card shows: `1`/Enter = Once, `2` = Always, `3`/Esc = No (Cap: `1`/Enter continue, `3`/Esc stop). No new chord, no preset change.

- [ ] **Step 1:** Tests: `a_consent_card_paints_and_1_sends_once`, `esc_on_a_card_answers_no_not_cancel`, `the_clock_stops_while_asking` (`RUN_MAX` shortened through a test seam), `the_ai_screen_lists_and_revokes_a_consent`. Expected: FAIL; implement; PASS (`just t norte-tui`).
- [ ] **Step 2:** Look at it: `just repro-tui` with a scripted provider if the harness allows one; if not, ledger why (as Task 6 of ADR 0199's plan did).
- [ ] **Step 3:** Commit `feat(tui): the assistant asks before reading, and Settings lists the consents`.

### Task 9: Window — ui-host (bridge 128) and renderer

**Files:**
- Modify: `crates/norte-ui-host/src/{dto,action,bridge,backend}.rs`, `src/controller/{assistant,settings_ai}.rs`, `tests/backend_fake/mod.rs`, `tests/controller/assistant.rs`, goldens (`NORTE_BLESS=1`)
- Modify: `crates/norte-gui-tauri/ui/src/{types.ts,render/assistant.ts,render/ai.ts,style.css}`, `ui/tests/assistant.test.ts`

**Interfaces — Produces:** `AssistantSlotView.ask: Option<AssistantAskView { lines: Vec<String>, offers_always: bool }>` (masked), `AssistantTurnView.note` carries the egress line; actions `AssistantAnswer { slot_id, answer: "once"|"always"|"no" }`, `AiConsentRevoke { skill, provider, root }`; the Settings → AI view gains `consents: Vec<AiConsentView { skill, provider, root: String (masked display), granted: String }>`. `BRIDGE_VERSION = 128` on both sides, `envelope.json` golden.

- [ ] **Step 1:** ui-host tests: `an_ask_publishes_a_card`, `answering_reaches_the_backend_and_clears_the_card`, `drive_run_does_not_count_an_ask_against_its_deadline`, `settings_ai_lists_and_revokes_consents`. Vitest: "paints the consent card with three buttons", "a cap card offers continue and stop only", "Enter answers once, Escape answers no". Expected: FAIL; implement; PASS (`just t norte-ui-host`, `npx vitest run`).
- [ ] **Step 2:** CSS with theme variables only (the card reads as a question, not an error); `npx prettier --write`; `just gui-ci` (detached, EXIT=0); `just gui-e2e` once.
- [ ] **Step 3:** Commit `feat(gui): the assistant asks before reading; Settings → AI lists consents (bridge 128)`.

### Task 10: ADR, help, changelog

**Files:**
- Create: `docs/adr/0200-file-content-leaves-only-with-consent-per-skill-provider-and-folder.md` (+ README row): supersedes ADR 0186's "never the contents of a file"; records the consent key, local = no ask, the egress line, caps as Asks, text vs attachment by caps, the PDF crate and the rejected alternative (rule 8), generalist skills only.
- Modify: `crates/norte-help/topics/{en,es}/history.md` (assistant: reading files, the card, "always", Settings → AI consents; replace "never the contents of a file"), `CHANGELOG.md` `[Unreleased]` (protocol 1.1.0 gains `ai.answer`, `ai.consents`, `ai.consent_revoke`, `Ask`/`Egress` events; bridge 128), `crates/norte-cli/tests/goldens/help-en.json` (`NORTE_UPDATE_GOLDEN=1 just t norte-cli`)

- [ ] **Step 1:** Write; `just t norte-help`, `just t norte-cli` — Expected: PASS.
- [ ] **Step 2:** Commit `docs(assistant): ADR 0200, help and changelog for reading files`.

## After the plan

Whole-branch review on the most capable model (Review Focus above, the ledger's rulings), one fix pass, merge `--no-ff`, push `main` (the hook is the gate), `just link` + `just link-gui`, memory. Then plan **4b**: `classify`, `extract` (fan-out in the core through the document provider, per-file isolation, failed rows counted), tables in the result, `export` to CSV/XLSX/MD through the journal.

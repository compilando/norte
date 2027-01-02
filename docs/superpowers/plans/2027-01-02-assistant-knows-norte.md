# The assistant knows norte — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Questions about norte itself get answers from the built-in help, with the reader's real keys, chosen by norte before the model call (words or `@norte`).

**Architecture:** `norte-frontend` routes the reader's message, renders up to three built-in help topics with the reader's `Chords`, and sends them in `AiRunParams.help` under the hidden skill `norte-help`. `norte-core` validates the pages, and frames them as DATA after the skill body. TUI and window only paint a new `Turn::Help` line.

**Tech Stack:** Rust (norte-proto, norte-core, norte-frontend, norte-tui, norte-ui-host), TypeScript renderer (norte-gui-tauri/ui).

**Spec:** `docs/superpowers/specs/2027-01-02-assistant-knows-norte-design.md`

## Global Constraints

- Protocol `1.4.0` → `1.5.0` (additive; `proto-change` skill, goldens, schema). `protocol-guardian` reviews Task 1–2; `security-reviewer` reviews Task 2.
- Bridge `136` → `137` (new turn kind `help`), Rust and `types.ts` together.
- Caps: `AI_MAX_HELP_PAGES = 3`, `AI_MAX_HELP_BYTES = 12 * 1024` (sum of `text` bytes).
- Only built-in topics (`norte_help::topics(lang)`); never plugin topics.
- Old-daemon gate: route only when `ai.skills` lists `norte-help` (the daemon lists hidden skills with `hidden: true`; a 1.4 daemon lists none). This replaces the spec's "version ≥ 1.5.0" check and has the same effect.
- Every user-visible string through Fluent, `en.ftl` and `es.ftl`.
- Build wire params from constructors in tests (`AiRunParams { help, ..AiRunParams::new(m, here, other) }`).
- Filenames are bytes: nothing here touches paths beyond existing `here`/`other`.

## Review Focus

1. A file task phrased with a trigger word ("¿cómo copio estos pdf a la otra carpeta?") must still route AND still allow an order: test in Task 2 (an order reply under `norte-help` is accepted).
2. A reader with rebound keys must see THEIR chord in the pages: test in Task 3.
3. A hostile `help` payload from a client (unknown topic, over-cap, pages without the skill): `INVALID_PARAMS`, no task started: tests in Task 2.
4. `@norte` alone, `@norte` with `/count`, `@norte` mid-sentence, and a file literally named `norte` mentioned as `@norte/`: Task 4 tests.
5. Sticky pages must not follow the reader into an unrelated file task forever: dropped after 3 turns without a hit, on a chosen skill, on clear: Task 4 test.

---

### Task 1: The wire (proto 1.5.0)

**Files:**
- Modify: `crates/norte-proto/src/methods.rs` (`AiRunParams` ~4045, `AiSkillInfo`, `PROTOCOL_VERSION` 1549, caps near `AI_MAX_MENTIONS` 4112)
- Modify: `crates/norte-proto/tests/golden_types.rs`, `crates/norte-proto/tests/golden/types/*.json`, schema

**Interfaces:**
- Produces: `pub struct AiHelpPage { pub topic: String, pub title: String, pub text: String }` (Serialize/Deserialize/JsonSchema, Clone, PartialEq, Eq, Debug); `AiRunParams.help: Vec<AiHelpPage>` (`#[serde(default, skip_serializing_if = "Vec::is_empty")]`); `AiSkillInfo.hidden: bool` (`#[serde(default, skip_serializing_if = "std::ops::Not::not")]`); `pub const AI_MAX_HELP_PAGES: usize = 3; pub const AI_MAX_HELP_BYTES: usize = 12 * 1024;`; `pub const AI_HELP_SKILL: &str = "norte-help";`

- [ ] **Step 1:** Follow the `proto-change` skill in its order. Golden cases: `AiRunParams` with one `help` page; `AiSkillInfo` with `hidden: true`; a 1.4 JSON (no `help`, no `hidden`) still deserialises to empty/false.
- [ ] **Step 2:** Doctests on each new public item (`#![warn(missing_docs)]`). Run `cargo test -p norte-proto --doc` and `NORTE_UPDATE_SCHEMA=1 just t norte-proto`, then `just t norte-proto`: PASS.
- [ ] **Step 3:** `rg -c "AiRunParams \{" --glob '*.rs'` — literal sites outside tests that use `..AiRunParams::new` need nothing; fix any full literal.
- [ ] **Step 4:** Commit `feat(proto): help pages for the assistant and hidden skills (1.5.0)`.

### Task 2: The core — hidden skill, page checks, prompt

**Files:**
- Create: `crates/norte-core/skills/norte-help.md`
- Modify: `crates/norte-core/src/ai_skills.rs` (`Front` ~98: `#[serde(default)] hidden: bool`; `Skill.hidden: bool`; built-in list ~209; `to_wire` ~332)
- Modify: `crates/norte-core/src/ai_run.rs` (`prompt_in` ~195, `allowed_tools` ~113, param validation where `skill` is checked), `crates/norte-core/src/ai_chat.rs` (`system_prompt_with` ~390: safety-net line)
- Test: `crates/norte-core/src/ai_run.rs` unit tests; `crates/norte-core/tests/ai_run.rs`; `crates/norte-core/tests/ai_scenarios.rs`

**Interfaces:**
- Consumes: Task 1 types.
- Produces: `fn check_help(p: &AiRunParams) -> Result<(), Error>` (INVALID_PARAMS); `fn help_section(pages: &[AiHelpPage]) -> String`.

Skill front matter (copy exactly; body is the implementer's wording of spec §1):

```toml
name = "norte-help"
title = "norte's help"
description = "Answers questions about norte itself from its own help pages."
family = "basic"
tools = ["list", "stat", "sizes", "log", "find"]
content = "none"
hidden = true
```

- [ ] **Step 1: Failing tests** (`tests/ai_run.rs`, with the fake engine those tests already use):
  - `help_pages_need_the_help_skill` — `help` non-empty, `skill: None` → `INVALID_PARAMS`, no task.
  - `help_pages_are_capped` — 4 pages → error; 3 pages summing `AI_MAX_HELP_BYTES + 1` → error; exactly at the cap → accepted.
  - `an_unknown_help_topic_is_refused` — `topic: "nope"` → error; `topic: "copying"` → accepted (ids valid in either language: `norte_help::topic(Lang::En|Es, id)`).
  - `pages_reach_the_prompt_as_data` — system prompt contains the page title and text after the skill body, inside the DATA framing, and the injection-guard sentence.
  - `an_order_under_norte_help_is_accepted` — fake model replies `{"kind":"order","text":"sel ext:pdf | cp >other",...}` under `norte-help`: the run yields the order (Review Focus 1).
  - `hidden_skills_stay_out_of_the_model_catalogue` — generic run: prompt lists `find` but not `norte-help`; `to_wire()` lists it with `hidden: true`.
  - `the_generic_prompt_says_not_to_guess_about_norte` — generic prompt contains `@norte` and `F1`.
- [ ] **Step 2:** `just t norte-core`: the new tests FAIL.
- [ ] **Step 3:** Implement. `check_help` runs with the other param checks, before a task starts. `help_section` frames each page as `norte help page <topic> — <title>` then the text, after `TOOL_RESULT`-style DATA wording. Hidden skills are skipped in the `Skills you may follow` list. The safety-net line goes in `system_prompt_with` (so `ai.chat` gets it too).
- [ ] **Step 4:** `just t norte-core` PASS; `cargo test -p norte-core --doc`.
- [ ] **Step 5:** Dispatch `protocol-guardian` (Tasks 1–2 range) and `security-reviewer` (question: can a client use `help` to smuggle instructions past the framing that it could not already put in `messages`?) in parallel; do NOT wait idle — start Task 3; apply findings before committing Task 2.
- [ ] **Step 6:** Commit `feat(ai): the norte-help skill and its pages in the prompt`.

### Task 3: The router — `norte-frontend/src/assistant/about.rs`

**Files:**
- Create: `crates/norte-frontend/src/assistant/about.rs` (declare `mod about;` in `assistant.rs`)

**Interfaces:**
- Consumes: `norte_help::{topics, topic, rows_of, render_span, Topic, ChordResolver}`, `help_chords::Chords`, Task 1 `AiHelpPage` and caps.
- Produces:
  - `pub(crate) enum Route { None, Words(Vec<&'static Topic>), Forced(Vec<&'static Topic>) }`
  - `pub(crate) fn route(text: &str, lang: Lang) -> Route` — `@norte` token (whole word, not `@norte/…`) → `Forced` (the index topic `"index"` when nothing scores); else trigger word AND best score ≥ threshold → `Words`; else `None`. At most `AI_MAX_HELP_PAGES` topics, best first.
  - `pub(crate) fn strip_norte(text: &str) -> String` — removes the `@norte` token and the space after it.
  - `pub(crate) fn pages(topics: &[&Topic], chords: &Chords) -> Vec<AiHelpPage>` — plain text: headings as lines, paragraphs through `render_span`, command rows as `chord — label` (`—` when unbound), links as titles; drops lowest-ranked whole pages past `AI_MAX_HELP_BYTES`; a lone page over the cap is cut at a row boundary.

- [ ] **Step 1: Failing tests** in `about.rs`:

```rust
#[test]
fn a_question_about_a_key_routes_to_its_topic() {
    let Route::Words(t) = route("¿qué tecla abre la terminal?", Lang::Es) else { panic!() };
    assert_eq!(t[0].id.as_str(), "shell");
    let Route::Words(t) = route("what key opens the terminal?", Lang::En) else { panic!() };
    assert_eq!(t[0].id.as_str(), "shell");
}

#[test]
fn a_file_task_without_a_trigger_does_not_route() {
    assert!(matches!(route("copia los pdf a la otra carpeta", Lang::Es), Route::None));
    assert!(matches!(route("find the biggest files here", Lang::En), Route::None));
}

#[test]
fn at_norte_forces_and_alone_gives_the_index() {
    assert!(matches!(route("@norte temas", Lang::Es), Route::Forced(_)));
    let Route::Forced(t) = route("@norte", Lang::Es) else { panic!() };
    assert_eq!(t[0].id.as_str(), "index");
    assert!(matches!(route("mira @norte/notas.txt", Lang::Es), Route::None), "a path is not the token");
    assert_eq!(strip_norte("@norte ¿cómo copio?"), "¿cómo copio?");
}

#[test]
fn pages_carry_the_readers_own_chord() {
    // A keymap whose pane.copy is rebound to ctrl+k (build Effective from a
    // user TOML layer over orthodox, as keymap tests already do).
    let pages = pages(&[norte_help::topic(Lang::En, "copying").unwrap()], &rebound_chords());
    assert!(pages[0].text.contains("Ctrl+K"), "{}", pages[0].text);
    assert!(!pages[0].text.contains("F5 —"), "{}", pages[0].text);
}

#[test]
fn pages_respect_the_caps() {
    let all: Vec<_> = norte_help::topics(Lang::En).iter().collect();
    let p = pages(&all, &default_chords());
    assert!(p.len() <= AI_MAX_HELP_PAGES);
    assert!(p.iter().map(|p| p.text.len()).sum::<usize>() <= AI_MAX_HELP_BYTES);
}
```

- [ ] **Step 2:** `just t norte-frontend`: FAIL (module missing).
- [ ] **Step 3:** Implement. Lexicon and threshold are the implementer's (spec "left to the builder"); scoring over title, tags, command ids and `Chords::label` of each command, accent- and case-folded; "norte" counts as a trigger.
- [ ] **Step 4:** `just t norte-frontend` PASS.
- [ ] **Step 5:** Commit `feat(assistant): route questions about norte to its help`.

### Task 4: The assistant — submit, sticky pages, `Turn::Help`, popups

**Files:**
- Modify: `crates/norte-frontend/src/assistant.rs` (`Turn` ~151, `submit` ~431/`ask` ~454 and the builder ~464–540, `refusal`), `crates/norte-frontend/src/assistant/mentions.rs` (popup candidates)
- Modify: `crates/norte-i18n/i18n/{en,es}.ftl`

**Interfaces:**
- Consumes: Task 3 `route`, `strip_norte`, `pages`; Task 1 `AiSkillInfo.hidden`, `AI_HELP_SKILL`.
- Produces: `pub fn set_chords(&mut self, chords: Chords)` on the assistant state; `Turn::Help { titles: Vec<String> }` (never sent back to the model); `pub fn help_summary(titles: &[String], lang: Lang) -> String` (Fluent `assistant-help-used`, `$topics`); popup entry `@norte` (Fluent `assistant-mention-norte`).

Rules (spec §4 and §6): the reader chose `/skill` → no routing, `@norte` stripped; daemon's `ai.skills` lacks `norte-help` or no chords set → no routing; routed → `skill = Some(AI_HELP_SKILL)`, `help = pages`, push `Turn::Help` before the run's turns; pages kept as `sticky: Option<(Vec<AiHelpPage>, u8)>` and resent with 0 hits while the counter < 3; a new hit replaces them; a chosen skill or clearing drops them. Hidden skills never appear in the `/` popup; `/norte-help` typed is refused as unknown (`refusal`).

- [ ] **Step 1: Failing tests** (assistant.rs tests, using the existing `submit2`/`ask2` helpers):
  - `a_routed_question_sends_the_hidden_skill_and_pages` — skills list includes hidden `norte-help`; ask "¿qué tecla abre la terminal?" → `skill == Some("norte-help")`, `help` non-empty, a `Turn::Help` is in `turns`.
  - `an_old_daemon_gets_no_routing` — skills list without `norte-help` → `skill None`, `help` empty.
  - `a_chosen_skill_wins_over_at_norte` — `/count @norte` → `skill == Some("count")`, `help` empty, `@norte` absent from the message.
  - `pages_stick_for_three_quiet_turns` — routed, then 3 unrelated asks carry the pages, the 4th does not; a chosen skill drops them at once.
  - `the_norte_help_skill_is_hidden` — `/` popup candidates lack `norte-help`; `/norte-help hola` is refused.
  - `turn_help_is_never_sent_back` — messages built after a `Turn::Help` contain no help text.
- [ ] **Step 2:** `just t norte-frontend`: FAIL.
- [ ] **Step 3:** Implement; add the two Fluent keys in both locales.
- [ ] **Step 4:** `just t norte-frontend` PASS; `cargo test -p norte-frontend --doc` (new public items).
- [ ] **Step 5:** Commit `feat(assistant): norte's help rides the run, sticky for three turns`.

### Task 5: The frontends — TUI and window

**Files:**
- Modify: `crates/norte-tui/src/ui/assistant_panel.rs` (~511: paint `Turn::Help` as `  ? ` + summary, `Role::Info`); the place the TUI builds `TuiChords` (`crates/norte-tui/src/help.rs` ~192 and keymap reload) — also call `assistant.set_chords(...)`.
- Modify: `crates/norte-ui-host/src/controller/assistant.rs` `turn_view` (~364: kind `"help"`, text `help_summary`), where the host builds `Chords::over` (`crates/norte-ui-host/src/help.rs` ~108) — also `set_chords`; `crates/norte-ui-host/src/bridge.rs` `BRIDGE_VERSION = 137` + its changelog entry.
- Modify: `crates/norte-gui-tauri/ui/src/types.ts` (kind union ~741, `BRIDGE_VERSION = 137`), `crates/norte-gui-tauri/ui/src/render/assistant.ts` (paint kind `help` like an info line), `ui/tests/render.test.ts`.
- Test: `crates/norte-tui/tests/` (an assistant panel test with a `Turn::Help`), `crates/norte-ui-host/tests/controller/` (the view carries kind `help`), render test.

- [ ] **Step 1: Failing tests:** TUI paints the summary line; ui-host view has a turn with `kind == "help"` after a routed ask through a fake backend whose `ai.skills` lists the hidden skill; renderer paints `.assistant-turn[data-kind="help"]`.
- [ ] **Step 2:** `just t norte-tui`, `just t norte-ui-host`, `npm test` in `ui/`: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Same commands PASS; `just gui-ci` (window touched).
- [ ] **Step 5:** Commit `feat(tui,gui): show when the assistant answers from norte's help`.

### Task 6: Docs — ADR 0211, help topic, changelog

**Files:**
- Create: `docs/adr/0211-the-assistant-answers-about-norte-from-its-help.md` (`/adr`): the decision and why not the alternatives (spec "Approaches"), the trust split (client renders, core checks ids and caps), the hidden-skill gate replacing a version check.
- Modify: `crates/norte-help/topics/{en,es}/ai.md` — one paragraph on `@norte`; then `NORTE_UPDATE_GOLDEN=1 just t norte-cli`.
- Modify: `CHANGELOG.md` — Added: the assistant answers about norte with your keys; `@norte`.

- [ ] **Step 1:** Write the three; `just t norte-help`, `NORTE_UPDATE_GOLDEN=1 just t norte-cli`, then `just t norte-cli` without it: PASS.
- [ ] **Step 2:** `just ci-fast` (the plan's one mid-run gate).
- [ ] **Step 3:** Commit `docs(ai): ADR 0211, the @norte help and the changelog`.

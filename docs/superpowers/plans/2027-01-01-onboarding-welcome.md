# First-run welcome (delivery 1) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the first-run popup with a full-screen welcome (steps left,
live preview right) in the TUI and the window, add "run setup again" and
"reset and run setup again", and stop showing the watcher notice.

**Architecture:** The shared model `norte_frontend::wizard` is rewritten in
place (same module and type name, so the two frontends' wiring survives) and
gains a preview model built on the shared layout engine. The TUI and ui-host
paint it and write through their existing settings paths; the reset is one
`norte-config` function. No protocol change. One bridge bump (134 → 135).

**Tech Stack:** Rust (ratatui TUI, ui-host), TypeScript renderer (Tauri
webview), Fluent i18n.

**Spec:** `docs/superpowers/specs/2027-01-01-onboarding-design.md` — read it
first; its "Answers to the builder check" section is binding.

## Global Constraints

- Step order: Welcome → Language → Look → Panels → Keys → Assistant →
  Privacy → Done. Language hidden when `norte_i18n::pinned_lang()` is set.
- Layout presets offered, in this order: `simple`, `orthodox`, `krusader`,
  `explorer`, `full` (`norte_frontend::layout::presets`).
- Layout → preset pre-selection: `orthodox` → `orthodox`, `krusader` →
  `krusader`; any other layout leaves the Keys cursor where it was.
- Key samples per preset: the chords bound to `pane.copy`, `pane.move`,
  `pane.delete`, `pane.switch`, looked up with `Effective::lone_chord` and
  painted with `keymap::paint_chord`. Never hard-coded.
- Esc on the first step and "Skip, use defaults" write the current theme
  only; Esc on any later step writes every choice made so far.
- Update check starts on "no". The assistant step makes no network call
  unless the reader presses Test.
- API keys go only to the keyring (`ai.secret_set`, via `SavePlan`).
- Reset: move `norte.toml` to `norte.toml.bak-<YYYYMMDD-HHMMSS>` (local
  time), write a new file holding only the `[[hotlist]]` array, never
  overwrite an existing backup name. Confirmation with Enter = Cancel.
- New commands `app.setup` (effect `Inert`) and `app.setup-reset` (effect
  `Writes`), Help menu, no default chord.
- First-run test unchanged: no user `norte.toml` (and `NORTE_NO_WIZARD`
  unset, not `--pick`).
- Every string in `en.ftl` and `es.ftl`; rule 1 (bytes), rule 2 (reset on a
  blocking thread), rule 6 (no unwrap outside tests).
- Gate: `just t <crate>` in the loop; `just ci-fast` once after Task 4 and
  once after Task 7; `just gui-ci` before the push; ONE push of `main`.

## Review Focus

1. **A terminal narrower than 70 columns or shorter than 20 rows**: the
   preview disappears and nothing clips mid-word; below 40×12 a plain list.
   Test in Task 5.
2. **A reader whose config already has a custom layout tree** runs
   `app.setup`: Panels starts on "Keep my current panels" and Enter writes
   nothing for the layout. Test in Task 2 and Task 5.
3. **Reset with no `norte.toml` at all, or with an unparsable one**: no file
   → just opens the welcome; unparsable → refuses and says why, moving
   nothing. Test in Task 1.
4. **The language step writes mid-way and the config reloads while the
   welcome is open**: the welcome survives the reload on the step after
   Language (today's behaviour, ADR 0188). Test in Task 5 (TUI) and Task 7
   (window).
5. **Typing a key in the Assistant step**: characters go to the key field,
   not to step navigation (Backspace deletes a character there, it does not
   go back), and the key never appears in a snapshot or a log. Test in
   Task 2 and Task 5.

---

### Task 1: `norte-config` — reset keeping favorites

**Files:**
- Modify: `crates/norte-config/src/load.rs` (next to `persist_set`)
- Test: `crates/norte-config/src/load.rs` tests module

**Interfaces:**
- Produces: `pub fn reset_keeping_favorites(dir: &Path, stamp: &str) -> std::io::Result<Option<PathBuf>>`
  — BLOCKING; under the same `lock_config_file` lock as `persist_set`.
  Returns `Ok(None)` when there was no `norte.toml`, `Ok(Some(backup))`
  otherwise. `stamp` is `YYYYMMDD-HHMMSS`, passed in so tests are fixed.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn reset_keeps_only_the_favorites_and_leaves_a_backup() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("norte.toml"),
        "[ui]\ntheme = \"nord\"\n\n[[hotlist]]\nname = \"work\"\npath = \"/w\"\n").unwrap();
    let backup = reset_keeping_favorites(dir.path(), "20270101-120000").unwrap().unwrap();
    assert_eq!(backup, dir.path().join("norte.toml.bak-20270101-120000"));
    assert!(std::fs::read_to_string(&backup).unwrap().contains("theme = \"nord\""));
    let now = std::fs::read_to_string(dir.path().join("norte.toml")).unwrap();
    assert!(now.contains("name = \"work\"") && !now.contains("theme"));
}

#[test]
fn reset_without_a_file_does_nothing() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(reset_keeping_favorites(dir.path(), "20270101-120000").unwrap(), None);
    assert!(!dir.path().join("norte.toml").exists());
}

#[test]
fn reset_refuses_an_unparsable_file_and_an_existing_backup_name() {
    // unparsable: Err(InvalidData), file untouched, no backup
    // backup name taken: Err(AlreadyExists), file untouched
}
```

- [ ] **Step 2: Run** `just t norte-config` — expect the three to fail (function missing).
- [ ] **Step 3: Implement** with `toml_edit`: parse, take `hotlist` as an
  array of tables, rename the original to the backup (`std::fs::rename`,
  refusing if the target exists via `symlink_metadata`), write the new
  document atomically the way `persist_set_at` does.
- [ ] **Step 4: Run** `just t norte-config` — PASS; `cargo test -p norte-config --doc`.
- [ ] **Step 5: Commit** `feat(config): reset the user file keeping favorites`.

---

### Task 2: the shared welcome model

**Files:**
- Modify (rewrite): `crates/norte-frontend/src/overlays/wizard.rs`
- Modify: `crates/norte-i18n/i18n/{en,es}.ftl` (`wizard-*` keys: replace the
  old ones, add step names, leads, preset/layout descriptions, buttons)

**Interfaces:**
- Consumes: `ai_settings::{ProviderDialog, Preset, SavePlan, AiSection}`,
  `layout::presets`, `keymap::{Effective, paint_chord, presets::source}`.
- Produces (later tasks paint and act on these):
  - `pub enum Step { Welcome, Language, Look, Panels, Keys, Assistant, Privacy, Done }`
  - `pub enum StepState { Done, Current, Pending }`
  - `pub struct Wizard` with
    `pub fn new(opts: WizardInit) -> Self` where
    `pub struct WizardInit { pub presets: Vec<String>, pub themes: Vec<String>, pub languages: Vec<Lang>, pub current_lang: Lang, pub current_preset: String, pub current_theme: String, pub current_layout: Option<String>, pub icons: bool, pub known_commands: Vec<&'static str> }`
  - `pub fn steps(&self, lang: Lang) -> Vec<(Step, String, StepState)>`
  - `pub fn body(&self, lang: Lang) -> Body` with
    `pub struct Body { pub heading: String, pub lead: String, pub rows: Vec<BodyRow>, pub cursor: usize, pub toggle: Option<Toggle>, pub field: Option<Field>, pub buttons: Vec<Button> }`,
    `pub struct BodyRow { pub label: String, pub detail: String }`,
    `pub struct Toggle { pub label: String, pub options: [String; 2], pub on: usize }` (Look: icons),
    `pub struct Field { pub label: String, pub masked: String, pub focused: bool }` (Assistant: key),
    `pub enum Button { Back, Next, Skip, Test, Start, Tour }`
  - `pub fn preview(&self) -> PreviewSpec` — `pub struct PreviewSpec { pub layout: String, pub theme: String, pub icons: bool }`
  - input: `up`, `down`, `left`, `right`, `tab`, `confirm() -> Outcome`,
    `back()`, `dismiss() -> Outcome`, `jump(step)` (only to a Done step),
    `type_char(char)`, `activate_row(usize) -> Outcome`, `press(Button) -> Outcome`,
    `apply_test(&AiProviderTestResult)`
  - `pub enum Outcome { Continue, Language(String), Test(AiProviderSpec, Option<String>), Done(Choices), Dismissed { keep_theme: String } }`
    (the `Tour` button returns `Done` with `choices.tour = true`)
  - `pub struct Choices { pub lang, pub preset, pub theme: Option<String>, pub layout: Option<String>, pub icons: Option<bool>, pub updates: Option<bool>, pub ai: Option<SavePlan>, pub tour: bool }`
  - `pub fn key_samples(preset: &str, known: &[&str], lang: Lang) -> Vec<(String, String)>` (label, painted chord; a command the preset does not bind is omitted)

- [ ] **Step 1: Write the failing tests** (in the module's tests):
  - `the_steps_follow_the_agreed_order` — with languages: the eight in spec
    order; `Language` absent when `languages` is empty.
  - `panels_preselects_the_matching_key_preset` — choose `krusader` on
    Panels, confirm: Keys cursor on `krusader`; choose `explorer`: Keys
    cursor unchanged.
  - `a_custom_layout_starts_on_keep_current` — `current_layout: Some("mine")`
    → Panels row 0 is "keep", confirming it leaves `choices.layout == None`.
  - `esc_on_the_first_step_keeps_only_the_theme` → `Dismissed{keep_theme}`;
    `esc_later_saves_what_was_chosen` → `Done` with the chosen theme and
    preset and `layout`/`updates` still `None`.
  - `typing_in_the_key_field_never_navigates` — on Assistant with the field
    focused, `type_char('d')` and `back()` edit the field; step unchanged;
    `format!("{:?}", wizard)` does not contain the typed key.
  - `test_is_only_sent_on_press` — moving through Assistant never returns
    `Outcome::Test`; `press(Button::Test)` does.
  - `key_samples_come_from_the_keymap` — `orthodox` yields the chord
    `paint_chord` gives for `pane.copy` (F5); `vim` differs.
  - `privacy_starts_on_no` — reaching Done without touching Privacy gives
    `updates == Some(false)`.
- [ ] **Step 2: Run** `just t norte-frontend` — new tests fail.
- [ ] **Step 3: Implement** the model. The Assistant step holds an
  `Option<ProviderDialog>`: row 0 "Not now" (default), then one row per
  `Preset`; picking a preset creates the dialog and focuses the key field;
  `Next` on it with a key builds `SavePlan` via `save_plan` against an empty
  `AiSection` and stores it in `choices.ai`. Remove old `wizard-*` strings
  nothing uses.
- [ ] **Step 4: Run** `just t norte-frontend` and `cargo test -p norte-frontend --doc` — PASS.
  The two frontends will not compile yet; that is Task 5 / Task 7.
  Commit on the branch only after Task 5 compiles the TUI (keep Task 2 and 5
  as one commit if needed to keep every commit building).

---

### Task 3: the preview model

**Files:**
- Create: `crates/norte-frontend/src/overlays/wizard_preview.rs` (declare in `overlays/mod.rs`)

**Interfaces:**
- Produces:
  - `pub struct PreviewSlot { pub rect: layout::Rect, pub kind: String, pub rows: Vec<PreviewRow>, pub active: bool }`
  - `pub struct PreviewRow { pub icon: &'static str, pub badge: &'static str, pub name: String, pub right: String, pub dir: bool, pub selected: bool }`
    (`icon` is a `panelbar::icon_svg`/file-icon kind; `badge` the ASCII form)
  - `pub fn preview(spec: &PreviewSpec, area: layout::Rect, lang: Lang) -> Vec<PreviewSlot>`
    — parses the preset named `spec.layout` (falls back to `orthodox`),
    `layout::resolve(area, &tree, &KindRegistry::builtin())`, and fills each
    placed slot by kind: `browser` → the sample listing (first one active,
    its second row selected), `places` → two drives and two favorites,
    `viewer`/`metadata` → a few lines about `README.md`, `tasks`/`processes`
    → one finished copy, `status` → a path line. Unknown kinds: empty rows.
  - the sample listing (fixed, translated dir names not needed): `..`,
    `photos/`, `projects/`, `README.md`, `report.pdf`, `data.csv`, `notes.txt`.

- [ ] **Step 1: Failing tests:** `the_preview_takes_the_layout_shape` — for
  `simple` one browser slot; `orthodox` two; `krusader` places + two;
  `full` includes `viewer` and `metadata`; every rect inside `area`.
  `an_unknown_layout_falls_back_to_orthodox`.
  `a_tiny_area_still_yields_a_listing` — 20×6 gives ≥1 browser slot
  (resolve's #229 rule).
- [ ] **Step 2: Run** `just t norte-frontend` — fail.
- [ ] **Step 3: Implement.** (Check the real `KindRegistry` constructor name
  in `layout`; use whatever the TUI's `resolved_frame` uses.)
- [ ] **Step 4: Run** — PASS. Commit with Task 2 if the tree must build.

---

### Task 4: the two commands in the catalogue

**Files:**
- Modify: `crates/norte-frontend/src/keymap/catalogue.rs`,
  `crates/norte-frontend/src/chrome/menu.rs` (Help menu),
  `crates/norte-i18n/i18n/{en,es}.ftl` (`help-cmd-app-setup`,
  `help-cmd-app-setup-reset`, menu labels, `setup-reset-ask`,
  `setup-reset-title`, `setup-reset-button`, `setup-reset-done`
  (names the backup), `setup-reset-none`, `setup-reset-failed`)
- Test: the catalogue's existing set tests (`Writes` list gains
  `app.setup-reset`)

- [ ] Add `live("app.setup", false, Inert)` and
  `live("app.setup-reset", false, Writes)`; put both in the Help menu after
  the keys sheet. Run `just t norte-frontend`, update the effect-set test,
  PASS. Commit `feat(frontend): app.setup and app.setup-reset commands`.
- [ ] **Gate:** `just ci-fast` is not run yet (the frontends do not compile
  until Task 5/7 land); instead after Task 5 run it once.

---

### Task 5: the TUI welcome screen

**Files:**
- Modify: `crates/norte-tui/src/wizard.rs` (open with `WizardInit`, keys,
  mouse, finish), `crates/norte-tui/src/ui/overlays.rs` (replace
  `draw_wizard` with `draw_welcome` in a new file
  `crates/norte-tui/src/ui/welcome.rs`), the mouse zones for it,
  `crates/norte-tui/src/ui.rs` (paint full screen when `app.wizard` is
  `Some`: nothing of the body is drawn under it)
- Test: `crates/norte-tui/tests/welcome.rs` (+ its `#[path] mod` line in
  `tests/it.rs`), insta snapshots

**Interfaces:**
- Consumes: Task 2 model, Task 3 `preview`, `ai_screen::AiOps`, `config::persist_set`, `app.set_layout`.
- Produces: `pub(crate) fn draw_welcome(frame, wizard: &Wizard, app: &App)`;
  `pub fn welcome_zones(app, area) -> WelcomeZones { steps: Vec<(Rect, Step)>, rows: Vec<Rect>, buttons: Vec<(Rect, Button)> }`.

Layout: left column 26 cells (logo row `n o r t e` in Title role, then the
step list with `✓` Done / `▸` Current / dim Pending), a vertical rule, right
side: heading, lead (wrapped, never clipped mid-word), rows or toggle or
field, the preview box (when width ≥ 70 and height ≥ 20) painted from
`PreviewSlot`s in the chosen theme's roles, buttons bottom-right. Width < 70:
no preview, steps as one line on top (`2/8 · Look`). Below 40×12: the old
single list.

- [ ] **Step 1: Failing tests:**
  - snapshots `welcome_look_120x40`, `welcome_panels_80x24`,
    `welcome_keys_60x20`, `welcome_tiny_38x11`; assert no row of the buffer
    ends in a word cut with `…` inside the lead.
  - `the_body_is_not_painted_under_the_welcome` — with `app.wizard` set, no
    listing header (`Nombre▲`/`Name▲`) in the buffer.
  - `panels_step_applies_the_layout_live_and_writes_it` — confirming
    `krusader` calls `set_layout` (places slot exists) and `finish` writes
    `[ui] layout = "krusader"` (tempdir config).
  - `clicking_a_done_step_jumps_back`, `clicking_next_advances`.
  - `the_key_is_never_painted` — type `sk-secret` in Assistant: not in the
    buffer (masked), not in `format!("{app:?}")`.
  - `a_language_reload_keeps_the_welcome_on_the_next_step` (Review Focus 4).
  - `finish_saves_the_ai_plan_through_the_ops` — a recording `AiOps` sees
    `secret_set` then the `[ai]` writes, in the order `ai_screen` uses.
- [ ] **Step 2: Run** `just t norte-tui` — fail.
- [ ] **Step 3: Implement.** `finish` extends today's write list with
  `[ui] layout` and, if `choices.ai`, runs the same job `ai_screen` runs for
  a saved provider (reuse its function; do not copy it). `Outcome::Test`
  runs `AiOps::test` off the loop and feeds `apply_test` back. Left/Right
  move the theme and the icons toggle; Tab cycles rows → field → buttons.
- [ ] **Step 4: Run** `just t norte-tui`, `just c`, `cargo test -p norte-tui --doc`.
  Pixel check with `just repro-tui empty 120` + `just repro-shot` in a clean
  HOME (look at it).
- [ ] **Step 5: Commit** (Tasks 2+3+5 together if that is what keeps every
  commit building): `feat(tui): full-screen first-run welcome`.
- [ ] **Gate:** `just ci-fast` once here (norte-ui-host will fail to build
  until Task 7: if so, do Task 7's model wiring first and run the gate after
  Task 7 instead — do not run it red).

---

### Task 6: TUI — run again, reset, and the watcher notice

**Files:**
- Modify: `crates/norte-tui/src/keymap.rs` (`commands!`),
  `crates/norte-tui/src/dispatch.rs`, a confirm popup reusing the
  favorites' remove question pattern (Enter = Cancel), `crates/norte-tui/src/main.rs:464`
  (`msg-config-polling` → `tracing::warn!`, no status message)
- Test: `crates/norte-tui/tests/orders.rs`

- [ ] **Step 1: Failing tests:** `app_setup_opens_the_welcome_on_current_values`;
  `setup_reset_asks_and_enter_cancels` (file untouched);
  `setup_reset_approved_backs_up_keeps_favorites_and_opens_the_welcome`
  (tempdir, fixed stamp through an injectable clock or by reading the
  returned path); `the_polling_fallback_is_not_a_status_message`.
- [ ] **Step 2–4:** implement (reset on `spawn_blocking`, then
  `reload_soon`, then open the welcome), `just t norte-tui`, `just c`.
- [ ] **Step 5: Commit** `feat(tui): run setup again, or reset and run it`.

---

### Task 7: ui-host — the welcome, the commands, the bridge

**Files:**
- Modify: `crates/norte-ui-host/src/dto.rs` (`WizardView` replaced: steps,
  body, preview slots, buttons), `crates/norte-ui-host/src/action.rs`
  (`WizardActivateRow` kept; add `WizardJump { step: u64 }`,
  `WizardButton { button: String }`, `WizardType { text: String }`,
  `WizardToggle { option: u64 }`), `crates/norte-ui-host/src/controller/wizard.rs`
  (open with `WizardInit`, writes incl. `[ui] layout` + `apply_layout`, AI
  through `settings_ai`'s existing save path, `Outcome::Test` through its
  test path), `crates/norte-ui-host/src/commands.rs` (`IMPLEMENTADOS` +
  `efecto_de` for both commands), the reset dialog (`Pending::SetupReset`,
  Enter cancels in `input.rs`, refused in read-only windows),
  `crates/norte-ui-host/src/bridge.rs` and
  `crates/norte-gui-tauri/ui/src/types.ts` (`BRIDGE_VERSION` 135, both),
  the envelope golden.
- Test: `crates/norte-ui-host/tests/` (the existing wizard tests move to the
  new shape), Fake backend records AI calls.

- [ ] **Step 1: Failing tests:** mirror Task 5's behaviour tests at the host
  level (`panels_writes_and_applies_the_layout`, `esc_later_saves_so_far`,
  `the_key_never_reaches_a_view` — serialize the `UiUpdate` and assert the
  key is absent, `test_only_on_press`, `setup_reset_enter_cancels`,
  `setup_reset_approved_reopens_the_welcome`, `reload_keeps_the_step`).
- [ ] **Step 2–4:** implement; `just t norte-ui-host`; `NORTE_UPDATE_GOLDEN=1`
  for the bridge golden, read the diff.
- [ ] **Step 5: Commit** `feat(ui-host): the first-run welcome (bridge 135)`.
- [ ] **Gate:** `just ci-fast` once.

---

### Task 8: the window renderer

**Files:**
- Modify: `crates/norte-gui-tauri/ui/src/render/menus.ts` (`paintWizard`
  → full-screen two-column welcome), `crates/norte-gui-tauri/ui/src/style.css`
  (`.welcome*` classes, theme CSS variables only, `prefers-reduced-motion`),
  the renderer tests.
- Create: `crates/norte-gui-tauri/tests/e2e/welcome.scn` (or the harness's
  scenario folder): walk every step with the keyboard, choose `krusader` and
  a theme, finish, assert the written `norte.toml` and that the places panel
  is shown.

Preview: a CSS grid positioned from each `PreviewSlot.rect` as percentages
of the preview area; rows as in the real listing styles (reuse the listing
row classes so the theme colours them the same). Icons via the existing
`icon_svg` path or ASCII badges.

- [ ] Failing renderer tests (veil covers the app; step click sends
  `wizard_jump`; buttons send `wizard_button`; key field is
  `type=password`), implement, `just gui-ci`, `just gui-e2e <scn>`.
  Look at a screenshot (the harness's `innerText` plus one image).
- [ ] Commit `feat(gui): full-screen first-run welcome`.

---

### Task 9: docs, ADR, changelog

**Files:**
- `crates/norte-help/topics/{en,es}/` — the getting-started topic (or the
  one that documents `--setup`): the welcome, run again, reset.
- `NORTE_UPDATE_GOLDEN=1 just t norte-cli` (help golden).
- `docs/adr/0209-first-run-is-a-full-screen-welcome.md` + README row.
- `CHANGELOG.md` (Added: welcome, setup commands; Changed: Esc semantics,
  watcher notice).

- [ ] Write, regenerate the golden, `just t norte-help`, `just t norte-cli`.
- [ ] Commit `docs: first-run welcome, setup commands (ADR 0209)`.
- [ ] Dispatch `rust-reviewer` over the branch (frontend-heavy; no
  protocol/security reviewer needed: the AI path is reused unchanged, but
  ask it specifically whether the key can leak through `Debug`, a view, or a
  log). Apply BLOCKER/MAJOR, then `just gui-ci`, merge, ONE push of `main`,
  `just link` + `just link-gui`.

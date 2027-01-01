# Onboarding delivery 2: the tour, the deferred minors, the external terminal

> Executed inline (superpowers:executing-plans). One branch
> `chore/onboarding-delivery-2`, one merge, one push of `main`.

**Goal:** the tour from the spec, the ten minors the delivery-1 review deferred,
and external terminals that never inherit an agent's environment.

**Spec:** `docs/superpowers/specs/2027-01-01-onboarding-design.md` (section
"The tour"). ADR 0209 is delivery 1; the tour gets ADR 0210.

## Global constraints

- Shared model in `norte-frontend`; TUI and ui-host paint it (rule 7).
- Bridge DTO change → `BRIDGE_VERSION` 136 on both sides, goldens
  `NORTE_BLESS=1`, `SHAPE` by hand.
- Strings in en + es; help topic; `NORTE_UPDATE_GOLDEN=1` for the CLI golden.
- New command `app.tour`: catalogue (Inert), Help menu, both dispatchers,
  unbound in all seven presets (header note like app.setup's).
- No `unsafe` outside norte-vfs-local; no unwrap; filenames as bytes.

## Review focus

1. A tour stop whose area is not on screen (no places in `simple`, no
   command bar when hidden) says where to find it instead of lighting nothing.
2. The chord shown is the READER's effective binding (user overrides
   included), and a command with no binding names the menu instead.
3. A dialog arriving during the tour is painted above it and keeps the keys.
4. External terminal: no `CLAUDECODE*`/`CLAUDE_CODE_*` in the child env;
   `SHELL` = the passwd login shell; a missing passwd entry falls back to
   `$SHELL`, then `/bin/sh`; relative paths refused as today.
5. The key: never in Debug, never in the window's trace, zeroized on drop.

---

### Task 1: model minors (norte-frontend)

- `Outcome` Debug by hand: `Test(spec, <redacted>)`.
- `ProviderDialog.key` → `TypedSecret` (Zeroizing, reserved capacity).
- Panels→Keys pre-selection only while Keys was never confirmed; a layout
  with no matching preset restores the preset in use.
- `WizardInit.layout_customised: bool` → the "keep my current panels" row
  also when the live tree differs from the named preset's tree.
- Tests: `outcome_debug_never_shows_the_key`, `the_key_is_a_typed_secret`
  (capacity reserved), `preselection_follows_the_last_layout_and_respects_keys`,
  `a_customised_tree_offers_keep`.

### Task 2: config minors (norte-config)

- `reset_keeping_favorites`: missing `dir` → `Ok(None)` without creating it;
  backup written with `OpenOptions::create_new` + `io::copy` + the old mode.
- Tests: `reset_without_a_config_dir_does_nothing`,
  `reset_never_follows_a_symlink_at_the_backup_name` (unix).

### Task 3: external terminal environment

- `norte_frontend::shell`: `passwd_shell(passwd: &[u8], uid: u32) ->
  Option<PathBuf>` (pure, absolute only); `login_shell()` = passwd entry (uid
  from `/proc/self` metadata, Linux; none elsewhere) → `$SHELL` → `/bin/sh`;
  `scrub_child_env(&mut Command)` removes `CLAUDECODE*` and `CLAUDE_CODE_*`
  and sets `SHELL` to `login_shell()` on unix.
- Applied in: window `native::launch` (terminal, handoff, open), TUI
  `launch_terminal`, the terminal panel's and subshell's spawns.
- Tests: passwd parsing (present, absent, relative, non-UTF-8 bytes),
  scrub on a `Command` (`get_envs`).

### Task 4: the tour model + command (norte-frontend, catalogue)

- `overlays/tour.rs`: `Stop` (Listings, CopyMove, Menu, Places, BoxAndAssistant,
  Undo), `Area` (Listings, OtherListing, MenuBar, Places, CommandBox, None),
  `Tour { stop, .. }` with `next/back/dismiss/click`, `view(lang, chord:
  &dyn Fn(&str) -> Option<String>, shown: &dyn Fn(Area) -> bool) -> TourBody
  {title, text, keys: Vec<(label, chord)>, area: Option<Area>, where_: Option<String>,
  index, count}`.
- Wizard Done step: `Button::Tour` → `Outcome::Tour(Choices)` (finish, then
  tour).
- `app.tour` in catalogue/menu/i18n/help/presets headers.
- Tests: six stops in order; chord from the given lookup, menu text when
  unbound; a hidden area yields `where_`; Esc leaves; Done offers Tour.

### Task 5: TUI (wizard minors + tour)

- Reset opens the welcome on the effective config; a `JoinError` says failed.
- Geometry: side preview needs ≥ 20 rows; the step list scrolls to keep the
  current step visible; rows win over the lead; details cut at a word with `…`.
- Live layout honours a user `layouts/<name>.toml` (same lookup as startup).
- Tour: `App.tour`, spotlight over the resolved zone (dim the rest, note box
  beside it), keys Enter/Backspace/Esc, click advances, modal drawn above.
- Tests: each stop in each of the five layouts resolves to a zone or `where_`;
  geometry cases from the review; `app_tour_opens_and_esc_leaves`.

### Task 6: window (host + renderer)

- Host: reset ends in a snapshot; its error text via `io_key`; the live layout
  through the user layouts and applied once; `layout_customised` init.
- Renderer: printable keys while the welcome's field is focused go out as
  `wizard_type` (so the trace redacts them).
- Tour: `TourView {title, text, keys, area, where_, index, count}`, actions
  `tour_next`, `tour_back`, `tour_close`; bridge 136. The renderer finds the
  area by `data-tour` attributes and paints a spotlight; `#tour` sits before
  `#dialogs`.
- Tests: host actions; vitest spotlight + key-field typing; gui-e2e
  `tour.scn`.

### Task 7: close

ADR 0210, CHANGELOG, memory, review (rust-reviewer opus + security-reviewer
for the env scrub and the key), one fix pass, `gui-ci`, merge, push, link.

# 0209 - The first run is a full-screen welcome, run again from the Help menu

- Status: accepted
- Date: 2027-01-01
- Decision makers: Oscar González (a screen with steps and a preview,
  panels before keys, the assistant in it, reset and run again from a
  menu), with the rest chosen by the implementer
- Spec: `docs/superpowers/specs/2027-01-01-onboarding-design.md`

## Context and problem statement

The first run opened a small box over empty listings, in both the terminal
and the window. It asked three things: keys, theme, icons. People read it as
an error. It could not choose the panels, it said nothing about the
assistant, and once answered it could not be run again. The watcher's
"degraded to polling" notice was often the first line on screen.

## Considered options

1. **A better popup**: the same box, restyled.
2. **A full-screen welcome** with steps and a live preview, then a tour
   (chosen). Delivery 1 is the welcome; the tour is delivery 2.
3. **A separate setup program** (`ntc --setup` only).

## Decision outcome

**Option 2.** One model in `norte-frontend` (`overlays/wizard.rs`). It
holds the steps, the focus, the buttons, and the assistant's
`ProviderDialog`. A pure `wizard_preview` lays out a miniature of norte
from the real layout presets and resolver. Each frontend paints it and
writes through the path it already has:

- The terminal's `draw_welcome` uses one geometry for the painter and the
  mouse.
- The window's host sends `WizardView` (bridge 135), and the renderer
  places the miniature by its share of the grid.

The steps are Welcome, Language, Look, Panels, Keys, Assistant, Privacy,
Done. Panels comes before Keys: choosing a manager's layout pre-selects its
keys, but only when the layout changed, so walking past the default never
takes a vim reader's keys away.

What the welcome decides:

- **Esc finishes with what was answered.** On the first step it writes
  only the theme in use, so the file exists and the welcome is not shown
  again.
- **The language is written at once** (ADR 0188). **The layout is applied
  at once** when finishing.
- **The assistant's provider is saved by Settings → AI's path**: test on
  request only, key in the keyring, `[ai]` table, reload. The key never
  reaches a view. The window's field has no `<input>`: keys go to the host
  and a paste goes out as `wizard_type { secret }`. The DOM never holds the
  key, and the action's `Debug` and the window's trace both redact it.
- **`app.setup`** opens the welcome again on what is in use.
  **`app.setup-reset`** asks first, and only `dialog.approve` answers yes:
  Enter cancels, as removing a favorite does. It then calls
  `norte_config::reset_keeping_favorites`: a `norte.toml.bak-<stamp>`
  backup (refused if that name exists), a new file holding only
  `[[hotlist]]` and what narrows the assistant (`[ai]` `local_only`,
  `commands`, `denied_prefixes`: a deny never disappears, ADR 0035),
  then the welcome on the defaults. Read-only windows refuse it, menu
  included. Both commands are in
  the Help menu and the palette, and no preset binds them.
- **The polling notice goes to the log.** Polling still reloads, so the
  reader has nothing to do about it.

### Consequences

- Good: the first screen is a screen, not a box that reads like an error;
  every first-run question is answerable by keyboard or mouse in both
  frontends; a bad configuration can be started over without losing the
  favorites.
- Bad: `WizardView` replaced its old shape, so bridge 135 is not readable
  by a 134 renderer (they ship together).
- Not covered: the tour (delivery 2) and a "Show me around" button.

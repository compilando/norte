# First run: a welcome screen and a tour

Date: 2027-01-01. Status: approved direction (Oscar), design by Claude.

## Why

Opening norte for the first time today shows a small floating box over two
empty listings, in both the terminal and the window. It reads almost like an
error. It asks five list questions (language, keys, theme, icons, update
check), never lets you choose which panels you get, and then drops you into a
default layout with nobody showing you where anything is. The first status
line a new reader sees is a technical warning ("config: vigilancia degradada
a polling").

This must be fixed before the next beta: the first minute decides whether
someone stays.

## Goals

1. The first run is a **full-screen welcome**, never a popup, with the same
   structure in the TUI and the window: the steps on the left, a live preview
   on the right (direction "A", chosen by Oscar over a centred single
   question and a side drawer over the real app).
2. It configures what a new reader actually needs: language, look (theme and
   icons), **panels** (which layout), keys, the **AI assistant** (optional),
   privacy (update check).
3. It ends by offering a **tour** that lights up each area in turn and names
   the key for the reader's own preset.
4. The reader can **run it again**, and can **reset and run it again**, from
   the menu and the palette.
5. Fully usable by keyboard alone, and by mouse.

## Non-goals

- An interactive tutorial with practice tasks (option C, rejected: expensive,
  fragile, often skipped).
- Changing anything for someone who already has a `norte.toml`: they never
  see the welcome unless they ask for it.
- macOS-specific work.

## Anti-goals (a failure even if it works)

- Anything that still looks like a dialog or an error box.
- Any network traffic the reader did not trigger: the assistant step talks to
  a provider only when the reader presses "Test"; the update check stays off
  unless chosen.
- An API key written anywhere but the system keyring.
- A reset that loses favorites (Oscar recently lost several by accident).

## Approaches considered

| | Approach | Trade-off | Verdict |
| --- | --- | --- | --- |
| A | Full-screen welcome (steps + live preview), then a tour | Largest: two pieces, two frontends | **Chosen** |
| B | Restyle the popup, add panels step and tour | Cheaper, but still a floating box, which is the complaint | Rejected |
| C | Interactive tutorial in a practice folder | Teaches best; most expensive and fragile | Rejected |

Visual direction, within A: steps-left/preview-right (chosen) over a centred
macOS-style question and a drawer over the live app.

## What the reader sees

```
┌─ norte ──────────────────────────────────────────────────────────────┐
│  n o r t e               │  Preview                                  │
│  ✓ Welcome               │  ┌────────┬──────────────┬──────────────┐ │
│  ✓ Language              │  │ ★ work │ ▸ photos/    │ report.pdf   │ │
│  ▸ Look                  │  │ ▣ /    │   README.md  │ data.csv     │ │
│    Panels                │  └────────┴──────────────┴──────────────┘ │
│    Keys                  │  Theme   ‹ catppuccin-mocha ›              │
│    Assistant             │  Icons   (•) yes  ( ) ASCII                │
│    Privacy               │                                           │
│    Done                  │                     [Back]  [Next →]      │
└──────────────────────────────────────────────────────────────────────┘
```

Order (Oscar moved Panels before Keys): **Welcome → Language → Look →
Panels → Keys → Assistant → Privacy → Done.**

- **Welcome**: what norte is in two lines; "Start" or "Skip, use defaults".
- **Language**: as today (written at once so the rest is read in it, ADR
  0188); hidden when `--lang`/`NORTE_LANG` pinned it, as today.
- **Look**: theme (live) and icons; the emoji check is made on the preview's
  own rows instead of a sentence with three glyphs.
- **Panels** (new): the five shipped layout presets — `simple`, `orthodox`,
  `krusader`, `explorer`, `full` — each with a one-line description; the
  preview takes its real shape.
- **Keys**: the seven presets, each showing the chords its keymap binds to
  copy, move, delete and switch pane. Choosing the `orthodox` or `krusader`
  layout pre-selects the preset of the same name (the reader can change it).
- **Assistant** (new, optional): pick a provider or "Not now", paste the key,
  "Test". The key goes to the keyring through the path Settings → AI already
  uses (ADR 0194). "Not now" leaves it off; Settings → AI keeps offering it.
- **Privacy**: the update check, as today, starting on "no".
- **Done**: a summary of the choices, then "Show me around" (starts the
  tour) or "Start using norte".

Keys: Enter next/confirm, Backspace back, ↑/↓ within a step (←/→ for theme),
Tab between controls, Esc leaves. **Esc saves what was chosen up to that
step** and marks the welcome answered (today Esc writes only the theme). The
mouse works on the step list (jump back to a done step), rows and buttons.

## The preview

A miniature of norte, not a picture: the chosen layout preset resolved with
the shared layout engine (`norte_frontend::layout`) into a small area, each
slot painted with a fixed set of **sample rows** (a shared fixture: a few
folders, files, two favorites, two drives) in the chosen theme's roles, with
icons or ASCII badges as chosen. Sample data never touches the disk. The same
model feeds both frontends; each paints it with its own primitives.

Below ~70 terminal columns (or a narrow window) the preview is dropped and
the steps stack above the content; below ~40×12 the TUI falls back to a
plain list of the step's rows. Nothing may overflow or clip a question
mid-word (today's icons question does).

## Running it again, and resetting

Two new commands, in the Help menu and the palette, no default chord:

- `app.setup` — "Initial setup…": opens the welcome over the current
  configuration, cursors on the current values. `ntc --setup` already does
  this and keeps doing it.
- `app.setup-reset` — "Reset settings and run setup…": asks first, with
  **Enter = Cancel** (the rule adopted for removing favorites). On approve:
  the user `norte.toml` is moved to `norte.toml.bak-<YYYYMMDD-HHMMSS>` next
  to it, a new one is written holding only the **favorites** (`[[hotlist]]`),
  the configuration reloads, and the welcome opens. Keyring secrets,
  profiles, plugins, sessions and the journal are untouched, and the
  question says so and names the backup file. The file logic lives in
  `norte-config` (one function both frontends call), not in a frontend.

## The tour (second delivery)

Offered on "Done", and from Help ("Show me around"). Six stops, each lighting
one area and dimming the rest, with a note naming the chord **from the
reader's preset** (looked up in the keymap, never hard-coded):

1. the two listings and switching between them;
2. copy and move between panels;
3. the menu (F9);
4. places and favorites (Ctrl+D or the preset's);
5. the command box (`:`) and the assistant (`@`);
6. undo.

Enter next, Backspace back, Esc leaves; clicking anywhere advances. A stop
whose area is not on screen in the chosen layout (no places sidebar in
`simple`) says where to find it instead of lighting nothing. The stop list
and texts are a shared model; each frontend resolves "the area" to its own
geometry and paints the spotlight.

## Also in scope

- The "config watcher degraded to polling" notice must not be the first
  thing a new reader sees: log it, and show it only where diagnostics live
  (not on the first run's status line).

## Constraints

- Both frontends, shared model in `norte-frontend` (rule 7); the TUI and
  ui-host paint it. Bridge DTO changes bump `BRIDGE_VERSION` on both sides.
- Every user-visible string in both locales; a help topic section.
- New commands follow the catalogue checklist (effect, menu, both
  dispatchers, help, goldens). They are menu/palette commands with no chord;
  a preset header note is not required for an unbound command.
- Writing settings goes through the existing paths (`persist_set`, the
  window's `write_setting`, the file-icons plugin config, the AI secret path).
- Filenames as bytes, no blocking I/O in async (the reset runs on a blocking
  thread), no unwrap.

## Deliveries

1. **Welcome + run again + reset** (both frontends), replacing today's
   wizard overlay, plus the watcher-notice fix.
2. **Tour** (both frontends).

## Testing

- Model: step order, Esc-saves-so-far, layout→preset pre-selection, the
  assistant step never tests without an explicit press, language step hidden
  when pinned.
- `norte-config`: reset keeps favorites, writes the backup, refuses to
  overwrite an existing backup name, works with no file at all.
- TUI: snapshots at 120×40, 80×24 and 60×20; keys and mouse; the preview
  takes the layout's shape.
- Window: ui-host tests for every action, and a `just gui-e2e` scenario that
  walks the whole welcome and checks the written file.
- Tour: each stop resolves to an on-screen area or to its "where to find it"
  text, in every layout preset.

## Answers to the builder check

Settled from the code:

- **The assistant's "Test" needs no new RPC.** Settings → AI already calls
  `ai.provider_test` and `ai.secret_set` through the backend (`AiOps` in the
  TUI, the same calls in ui-host), and the welcome runs inside an app that
  already has its backend. The providers are `ai_settings`' presets. No
  protocol change in either delivery.
- **The layout is a config key plus a live apply.** `[ui] layout = "<name>"`
  (`ui_layout`) already selects a preset; the step writes it and applies the
  tree at once (`set_layout` in the TUI, `apply_layout` in ui-host), so the
  preview and the real app agree.
- **A reset needs no wire change.** Both frontends already reload on a
  config-file change (the watcher, and `reload_soon` in the TUI).

Claude's calls (marked so Oscar can check them):

- **First-run test unchanged: no user `norte.toml`.** No new marker key —
  one would make every existing reader without it see the welcome. After a
  reset the welcome opens at once; quitting norte mid-way leaves the
  favorites-only file and the next start does not re-open it (Help → Initial
  setup does).
- **"Skip, use defaults" and Esc on the first step write the current theme
  only**, as today's Esc does, so the file exists and the welcome is not
  asked again. Esc on a later step writes everything chosen up to it.
- **Run again over a customised layout**: when `[ui] layout` is not one of
  the five presets (or a layout tree was saved), the Panels step starts on an
  extra first row, "Keep my current panels", which writes nothing.
- **The watcher notice becomes log-only** (`tracing::warn`) in both
  frontends: it says nothing a reader can act on.
- **Tour geometry** reuses what exists: the TUI's zone functions
  (`pane_geometry`, `places_zones`, `menu_zones`, …) and DOM elements in the
  window. If a stop has no zone, delivery 2 adds one.

## Left to the builder

Exact copy (both locales), the sample rows, spacing and colours within the
theme's roles, how the window animates between steps (subtle, must respect
reduced motion), and the narrow-size thresholds within the limits above.

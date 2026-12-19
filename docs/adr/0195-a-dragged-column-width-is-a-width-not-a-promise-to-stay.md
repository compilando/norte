# 0195 - A dragged column width is a width, not a promise to stay

- Status: accepted
- Date: 2026-12-19
- Decision makers: Oscar González ("in any case, file and folder names must
  read first"), with the rule chosen by the implementer
- Amends: [0124](0124-columns-give-way-so-the-name-can-be-read.md), rule 3.
- Protocol: unchanged. Bridge: unchanged — the window receives fewer
  columns, which it already accepts.

## Context and problem statement

ADR 0124 made the other columns give way, rung by rung, until the name
reaches its target. Its rule 3 exempted any column with a `width` in its
spec: "what the user touched does not move".

Dragging a column edge writes exactly that `width`. So one drag, done once
in a wide window and usually ending near the default, took the column off
the ladder for good. Reported on 2026-12-19: `mtime`, `size` and `kind`
all carried `width = { fixed = … }` from old drags, the assistant narrowed
the pane, and the names stopped at their ten-cell floor — `Applicati…`,
`Captura …` — beside a date column with room to spare. Nothing the user
could see said why, and nothing short of editing `norte.toml` undid it.

## Decision

A fixed width says **how wide** the column is while it shows, not that it
must show. In `fitted_columns`:

- a column with `width` (or `format`) in its spec still never **compacts**
  — the short format would ignore the width the user chose;
- it **hides** on the same rung as an untouched column when the name cannot
  reach its target.

A name with a fixed width still switches the ladder off, and `attr:` /
`plugin:` columns stay off it: those are explicit requests about the
listing itself, not a side effect of a drag.

The width survives: when the pane widens again, the column comes back at
the width the user gave it.

## Alternatives considered

- **Stop persisting drags.** Loses the width the user did want, on every
  restart, to fix a narrow-pane case.
- **Ask on drag whether to pin.** A dialog for a gesture; nobody reads it.
- **Hide pinned columns only after every untouched rung.** Keeps the date
  on screen longer but changes the ladder's order, which both painters and
  their tests share; the same outcome is reached a rung or two later
  anyway, and the name is what is being read.

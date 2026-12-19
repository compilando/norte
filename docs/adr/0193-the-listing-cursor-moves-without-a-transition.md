# 0193 - The listing cursor moves without a transition

- Status: accepted
- Date: 2026-12-19
- Decision makers: Oscar González (reported the cursor felt delayed while
  holding an arrow), with the cause and the fix chosen by the implementer
- Related: spec `docs/superpowers/specs/2026-09-11-ventana-pulido-visual-design.md`
  (which asked for 80 ms transitions on the cursor and the mark; this
  reverses that item), `crates/norte-gui-tauri/ui/tests/cursor-motion.test.ts`.

## Context and problem statement

Moving the cursor in the window felt laggy, "slow or an effect". Every
listing row carried `transition: background-color 80ms, box-shadow 80ms`.
A held arrow auto-repeats every ~33 ms, so the highlight never reached its
full color before the next step: the cursor trailed behind the key. And
`color` is not transitioned, so the new cursor's selection text flipped at
once over a background still fading in, briefly unreadable.

The host side was not the cost: a cursor step is one small patch
(`controller/panel.rs`, `mover_cursor`).

## Decision

No transition on `.row`: cursor and mark changes paint in the frame that
receives them. The reduced-motion overrides for `.row` go with it. A test
reads `style.css` and fails if any rule on `.row` declares a transition.

## Alternatives considered

- **A shorter fade (20–30 ms).** Still at or above the repeat interval on
  fast keyboards, and still leaves text and background out of step.
- **Fade only on hover.** The pointer sweeping rows is not what was slow,
  and a hover that animates while the cursor does not is one more rule for a
  row's look to depend on. An orthodox manager's cursor is instant (the TUI,
  VS Code's lists).

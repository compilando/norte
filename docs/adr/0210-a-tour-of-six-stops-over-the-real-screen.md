# 0210 - A tour of six stops over the real screen

- Status: accepted
- Date: 2027-01-01
- Decision makers: Oscar González (a tour after the welcome, in both
  frontends, all of it in one package), with the rest chosen by the
  implementer
- Spec: `docs/superpowers/specs/2027-01-01-onboarding-design.md` (delivery 2)

## Context and problem statement

The welcome (ADR 0209) sets norte up, then leaves the reader in front of two
listings with nothing said about them. Someone new to orthodox managers does
not know that the second panel is where copies go, that every command has a
menu entry, or that undo exists. The help frame answers all of it, if you
already know to press F1.

## Considered options

1. **A tour over the real screen** (chosen): a few stops, each one lights an
   area and names the reader's own keys for it.
2. **A help topic opened after the welcome**: the text already exists, but a
   wall of text right after a wall of questions gets skipped.
3. **Hints sprinkled in the status bar on first use**: spread across days,
   never seen as a whole, and hard to turn off cleanly.

## Decision outcome

**Option 1.** One model in `norte-frontend` (`overlays/tour.rs`). It has six
stops: listings, copy and move, the menu, places and favorites, the order
box and the assistant, undo. Each stop names an **area** and the
**commands** to show. Each frontend decides whether that area is painted:

- The terminal lights the listings' union, the menu bar, or the places slot
  from the same geometry its painter uses. The order box is never on screen
  until you open it, so that stop always tells you how to open it.
- The window's host sends the area's name and the "where is it" sentence
  together (bridge 136). The renderer lights `.slot[data-kind]`,
  `.menubar` or `#commandbar` if one is painted. If none is, it shows the
  sentence. Only the renderer knows what is painted, so the host does not
  guess.

Keys come from the reader's preset and `[keys]` overrides: the terminal
uses the help resolver, the host uses `palette::first_chord`. An unbound
command says "in the menu" instead of a chord.

It starts from "Show me around" on the welcome's last step, or from
`app.tour` in the Help menu. `app.tour` is bound in no preset: it is a
one-off, and the menu and palette reach it. Enter, → and a click go on.
Backspace and ← go back. Esc leaves. A dialog that arrives while the tour
is up is painted over it, because `#tour` sits before `#dialogs`.

### Consequences

- Good: it teaches the layout the reader just picked, with their keys. A
  stop for something that layout lacks says where to find it, and the
  tour does not fail.
- Good: the model has no painting in it. A third frontend gets the stops
  and the text for free.
- Bad: stops are a fixed list of six. A plugin cannot add one. If that is
  ever wanted, it is a new decision.
- Neutral: it is not shown by itself. The reader asks for it on the
  welcome's last step or from the menu.

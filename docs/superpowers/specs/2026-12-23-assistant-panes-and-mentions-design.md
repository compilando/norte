# The assistant works on any open pane, and you name things with `@`

Status: draft for Oscar's approval · 2026-12-23

## Why

Oscar runs the assistant from a file manager with several panes open and wants
to say "do this in pane 1, then that in pane 2". Today the assistant only knows
two folders (the active pane's and the other one's) and nothing on screen says
which ones it is working on. Naming a file means typing its name and hoping the
model finds it. Zed's agent panel solves the same problem with `@` mentions
that become chips; that is the prior art he pointed at.

## Goals

1. **Every open listing pane has a number**, shown in its header (window and
   terminal), so "pane 3" is unambiguous.
2. **The chat says which panes it works on**: a line above the input lists
   the panes in reach, the active one marked.
3. **`@` mentions** in the chat input: panes (`@1`, `@left`, `@right`),
   folders and files (`@informe.pdf`, `@fotos/`, `@/abs/path`). Typing `@`
   opens a picker; **Tab completes**, like `/` does for skills today.
4. **Multi-pane runs**: "unpack C10.zip in @1 and move the photos to @3"
   works in one message.
5. **The confirmation card reads as a sentence** (the copy rewrite agreed on
   2026-12-23, below).

## Non-goals

- Panes that are not listings (tree, terminal, viewer, log) — later.
- Background tabs of a pane: only the visible tab of each slot has a number.
- Row-by-row live updates of listings (separate).
- Sending a pane's whole content: a pane mention puts its folder in reach, it
  does not upload its listing.

## Anti-goals

- A mention syntax that changes with the language. **Mentions are English in
  every locale** (`@left`, `@right`, `@1`) — Oscar, 2026-12-23. Only the
  syntax: the chat's copy (card, steps, buttons) stays localized, Oscar
  confirmed. Category words are English too, as Zed's: `@file`, `@folder`,
  `@pane` narrow the picker to that kind (`@file inf` → files starting
  `inf`); never `@fichero`/`@carpeta`/`@panel` (Oscar, 2026-12-23).
- Content leaving without the reader asking: only a file the reader mentions
  goes out without a card.

## Approaches (Oscar picked C)

- **A. Always all panes**: the model gets every pane's number and path and may
  act on any. Easiest to use; every open path goes to the provider each
  message, including unrelated remotes, and the action boundary covers them all.
- **B. Only mentioned panes**: active + other by default, a third only with
  `@3`. Tightest; "pane 3" typed in words is not understood.
- **C. Mixed (chosen)**: the model always gets the LIST of open panes
  (number + path, never content); it may ACT only on the active pane, the
  other pane, and panes the reader named (`@3` or "pane 3", which the input
  turns into `@3`). A file's content goes out only when the reader mentions
  that file.

## Decisions

### Consent (Oscar, 2026-12-23)

**Mentioning a file is the consent to send its content** for that run: no
"send the content of these files?" card for it. Any file the model wants to
read and the reader did NOT mention still asks, as today (ADR 0200).

### What travels (wire, additive)

`AiRunParams` gains, optional and defaulting to today's behaviour:

- `panes: Vec<AiPane>` — every visible listing pane: `{ n: u32, path: VPath,
  active: bool }`. Absent = only `here`/`other`, as now.
- `mentions: Vec<AiMention>` — `Pane(n)` or `Path(VPath)`, resolved by the
  client against the panes (relative names against the ACTIVE pane).

The daemon builds the action boundary (`within(&roots, …)` in `ai_run.rs`,
today `here` + `other`) from: active pane, other pane, every mentioned pane,
and every mentioned folder. A mentioned file is a pre-granted read for this
run. A 1.1 client sends neither field and keeps two panes. A 1.1 daemon
would ignore both (mentions would grant nothing, the card would still ask),
but it does not negotiate with a 1.2 client — said in the
`PROTOCOL_VERSION` paragraph. Bridge DTOs change too (both sides bumped).

**Reach persists for the conversation**: a pane mentioned in an earlier
message stays in reach until the conversation is cleared (the client keeps
the set, as it keeps the last table). My call: "do X in @1" then "now Y in
the same one" should work.

### What the model is told

The environment line lists the panes: `Panes: 1 ~/Downloads (active),
2 ~/proyectos, 3 sftp://obra/ (not in reach: ask the reader to mention it)`.
The prompt says mentions are the reader's explicit choice, and that `run`
takes a `cwd` among the panes in reach.

### Numbering

Reading order of the visible listing slots in the layout (left→right,
top→bottom). Terminal: two panes, `1` left and `2` right. `@left`/`@right`
are aliases for the leftmost/rightmost. A number that no longer exists when
the message is sent (pane closed) is refused by the client before anything
leaves, with the reason in the input line.

### Typing

- `@` opens the picker: panes first, then the ACTIVE pane's entries matching
  what follows; `/` descends into a folder (`@fotos/2024/`), a leading `/` or
  `~` is absolute. Tab completes the unique match or the common prefix; Enter
  or click picks; Esc closes the picker, not the chat.
- A picked mention becomes a chip (window) / a highlighted token (terminal);
  Backspace on it removes it whole.
- "pane 3" / "panel 3" typed in words becomes `@3` as you type (a word list
  per locale in Fluent, so Spanish "panel izq" → `@left`). The chip is the
  proof the assistant understood.
- Logic in `norte-frontend` (shared), as `skill_matches` is; both frontends
  only paint it. The entry list comes from the pane already loaded — no new
  daemon call for the active pane; descending into a subfolder lists it.

### Context line

Above the chat input, one line: `▌1 ~/Downloads · 2 ~/proyectos · +@3
sftp://obra/` — the active pane first and marked, in reach without `+`, out
of reach dimmed with `+@n` as a hint. Updates as focus moves (the window
already re-projects the assistant on a focus change).

### The card copy (first task)

| now | becomes |
|---|---|
| `? ▸ ejecutar en /home/oscar/Downloads` | `¿Lo ejecuto en ~/Downloads?` |
| `sandbox · la salida va a openai` | `Aislado · OpenAI verá lo que imprima` |
| `El resultado va a ficheros nuevos que puedes deshacer` | `Crea ficheros nuevos; podrás deshacerlo` |
| `script python` | `Script de Python · N líneas` |
| `Por qué: …` (last) | the model's reason, FIRST, without the label |
| buttons `1 Esta vez` / `3 no, explícale…` | `1 Ejecutar` / `3 No, y te digo por qué…` (numbers stay keyboard keys; the gap is explained or closed) |
| steps `find … 1`, `run /path` | `buscar C10.zip → 1 encontrado`, `ejecutar script en ~/Downloads` |

The script is folded by default (`▸ ver script`), unfolded with Space;
long lines wrap. Home is shown as `~`. English locale gets the same rewrite.

### Calls made after the builder check (mine, Oscar may overturn)

- **Mentions stay in the text as typed** (`@1`, `@left`, `@fotos/`): the
  model ties them to the pane list in the environment line, whose entries
  carry the same `@n` names. `mentions` carries what they resolved to; the
  text is not rewritten.
- **A mentioned file is a pre-granted read, not inlined**: the model reads
  it with the existing `read` tool, with ADR 0200's caps (size, count,
  binary refusal) unchanged; only the card is skipped. Remote files follow
  the same rules as local ones do today.
- **Reach**: a mentioned pane or folder is a root exactly as `here`/`other`
  are today (find, list, read, `run`'s cwd, `$OUT` import). A mentioned
  file adds only itself, readable; its parent does not come into reach.
- **Trust**: `panes`/`mentions` come from the reader's own client, the same
  trust `here`/`other` already have; the daemon still refuses links out and
  `denied_prefixes`. The ADR says so.
- **Identity**: the client keeps reach by SLOT, not by number, and sends
  each slot's CURRENT folder with every message; numbers are re-rendered. A
  closed pane leaves reach; a pane that navigated takes its reach along.
- **Remote panes**: `run` stays local-only as today (refused with a reason
  for a remote cwd); find/list/read work on them through the VFS.
- **Word lists**: `es` and `en` in the first cut, in both frontends' inputs.
- Versions: the next `PROTOCOL_VERSION` and bridge numbers at the time.

## Left to the builder

- Exact chip styling (within the existing terminal-style chat and theme
  variables).
- Picker paging and fuzzy vs prefix matching (prefix first, like skills).
- How many entries a `@` picker shows (as the skill picker).
- The ADR number and text (wire + boundary change ⇒ ADR, `protocol-guardian`
  and `security-reviewer` before committing).

## Done when

- `just ai-eval` gains cases: "copy X from @1 to @2", a mention of a file that
  sends without a card, a pane not in reach refused with a hint, and stays
  green against the real provider.
- Scripted scenario tests for the same in the suite.
- Window e2e: the context line, a chip, Tab completion.

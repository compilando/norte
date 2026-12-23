# 0204 - The assistant works on any open pane, and the reader names things with `@`

- Status: accepted
- Date: 2026-12-23
- Decision makers: Oscar González (approach C; every open listing pane;
  mentioning a file is the consent to send it; mentions in English in every
  locale, categories `@file`/`@folder`/`@pane`), with the rest chosen by the
  implementer
- Extends: ADR 0199 (`ai.run`), ADR 0200 (reading files asks first), ADR 0201
  (`run`).
- Protocol: 1.2.0, additive (`AiRunParams::panes`, `AiRunParams::mentions`,
  `AiPane`, `AiMention`, `AI_MAX_PANES`, `AI_MAX_MENTIONS`).
- Spec: `docs/superpowers/specs/2026-12-23-assistant-panes-and-mentions-design.md`

## Context and problem statement

The assistant knows two folders: the active pane's (`here`) and the other
pane's (`other`). A reader with three or four panes open cannot say "unpack
this in pane 1 and move the photos to pane 3", nothing on screen says which
panes the chat works on, and naming a file means typing its name and hoping
the model finds it. The question is what the model may SEE of the open panes,
what it may ACT on, and when a file's content may leave without a card.

## Considered options

1. **A: always all panes.** The model gets every pane's number and path and
   may act on any. Easiest; every open path, unrelated remotes included,
   goes to the provider each message, and the action boundary covers them
   all.
2. **B: only mentioned panes.** `here` and `other` by default, a third only
   with `@3`. Tightest; "pane 3" typed in words is not understood.
3. **C: mixed.** The model always gets the LIST of open panes (number and
   path, never content); it may act only on `here`, `other` and the panes
   and folders the reader mentioned. A file's content leaves only when the
   reader mentioned that file.

## Decision outcome

**C.** The list costs a few paths per message and lets the model understand
"pane 3" and ask the reader to mention it; acting stays bounded by what the
reader chose.

- **What travels.** `ai.run` carries `panes` (every visible listing pane:
  number, path, whether it is the active one) and `mentions` (`Pane { n }`
  or `Path { path }`). Both optional; absent is today's run. Capped at
  `AI_MAX_PANES` (16) and `AI_MAX_MENTIONS` (32): over is `INVALID_PARAMS`
  and no task.
- **Trust.** Both are written by the reader's own client, with the same
  trust as `here` and `other` today. The daemon still gates every path it
  acts on, as it gates `here`: a mention never opens a denied prefix or a
  link out of a root.
- **Reach by mention.** The run's roots are `here`, `other`, every
  mentioned pane and every mentioned folder. A pane only LISTED is told to
  the model, not reachable.
- **Consent by mention.** Naming a file is the reader's consent to send its
  content for that run: its read does not ask. Any file the reader did not
  name still asks (ADR 0200).
- **Mentions are English** in every locale (`@left`, `@right`, `@1`,
  `@file`, `@folder`, `@pane`); the chat's copy stays localized.
- **Numbers** are the visible listings in reading order, from 1, re-counted
  on every message; reach is kept by slot, so a renumbering never moves it.
  Only the visible tab of a slot has one. The window paints a badge, the
  terminal `@1 ` at the head of the title.
- **"The other pane"** is the designated destination or, with none, the
  only other visible listing; with three or more and none designated,
  none is guessed (F5's rule, ADR 0058 D7). In the window this holds while
  the panel has the keyboard too, when the target role sits on the listing
  the reader came from.
- **The picker** offers every pane, then the active listing's entries
  (never the `..` row, which by name would read as a child). The host
  sends up to 512 entries and the renderer filters them as it types, as it
  does skills; listing a subfolder after `@name/` is left for later, a path
  typed by hand still resolves.
- **A name resolves to the entry that carries it**, byte for byte and only
  if one does: never to the folder joined with its spelling (a results
  tab's hit lives below it). A name that cannot be typed as it is (not
  UTF-8, a control character) is not offered; one that would read as a
  pane, a category word or home (`2`, `left`, `~`) is written `@./name`.
- **What is closed stays closed**: a mention never brings a pane under a
  denied or protected prefix into reach, and every tool's folder is checked
  against both.
- **The pane words** ("panel izq" → `@left`) are the active language's;
  the window rewrites none yet (its field is the renderer's).

## Consequences

- Good: "do X in @1, then Y in @3" is one message; the reader sees which
  panes are in reach; naming a file is one keystroke away and asks nothing.
- Good: a client that numbers no panes (1.1, MCP) sends neither field and
  runs exactly as before.
- Bad: every message sends the open panes' paths to the provider, remotes
  included, even unmentioned ones. Paths only, never listings or content.
- Bad: a mention is a standing decision for that run; a reader who mentions
  a file by mistake has sent it. The mention as typed in the input is the
  visible proof of what will go; the terminal's Backspace takes it whole.
- A 1.1 daemon would ignore both fields — mentions would grant nothing and a
  mentioned file would still ask — but it does not negotiate with a 1.2
  client.

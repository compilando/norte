# 0203 - The assistant runs scripts and writes to `$OUT`, undoably

- Status: accepted
- Date: 2026-12-22
- Decision makers: Oscar González (all four abilities, in order; approach
  A; `out` by default), with the rest chosen by the implementer
- Extends: ADR 0201 (the `run` tool, its card, grants, sandbox and task).
- Protocol: 1.1.0, unreleased, additive (`AiRunAsk::Command.script`,
  `.writes`, `.file_text`, `.file_cut`; `AiRunEvent::Imported`;
  `AiUndoRange`; `AiWrites`, `AiScriptLang`). Bridge 132.
- Spec: `docs/superpowers/specs/2026-12-22-assistant-scripts-and-out-design.md`

## Context and problem statement

After ADR 0202 the next step on the plan was a set of document tools (PDF
pages, images). Oscar stopped it: the assistant should take on *any* task,
not grow one tool per job. A model that knows what is installed, can run a
multi-step script, and leaves its results where the reader can undo them
does the PDF job and every other one with the same code. What stood in the
way under ADR 0201: one shell line per call, a folder written in place with
no way back, and no idea which programs exist.

## Considered options

How a script runs:

1. **A: widen `run`** — `line` or `script`, plus a `writes` mode. One card,
   one grant store, one sandbox, one task kind.
2. **B: a separate `script` tool** — clearer to the model, two security
   paths to keep identical.
3. **C: the model writes a file and runs `sh file`** — nothing to build, but
   the card shows `sh file`, not what runs. Breaks ADR 0201's "the reader
   reads each byte".

Where it writes: only ever a scratch (every in-place change through a
plan); a scratch by default with `here` on request; anywhere, as ADR 0201.

## Decision outcome

**A, with `out` by default.**

- **Environment.** The system prompt says the OS, the shell, whether
  commands are isolated, and which programs of one fixed, general-purpose
  list are on the commands' `PATH` (found by looking, never by running;
  cached 10 minutes).
- **Scripts.** `sh` (by path), `python` (`python3`/`python` from the
  scrubbed `PATH`), `powershell` (Windows). Vetted like a line but newlines
  and tabs pass; 16 KiB, 400 lines. Written to a private file outside the
  folder and `$OUT`. A script **always asks and never offers "always"**: no
  lexer can judge it part by part. Its output is content for egress.
- **A line that runs a file's code** (`python x.py`, `. ./x`) shows that
  file's first 16 KiB on its card, so "write `x.sh` to `$OUT`, then run it"
  is not two innocent steps.
- **`out`.** A private `0700` scratch per command, passed as `$OUT`. Under
  `bwrap` it is the only writable place besides the private `/tmp`, and the
  folder is mounted read-only. When the command ends WELL (exit 0, not
  cancelled, not timed out), what is in `$OUT` comes into the folder as
  creations through the engine: one journal batch, never over a name
  (`name (2).ext`), links/devices/dot names/nested repositories skipped,
  capped at 1000 entries and 4 GiB. **Undo is `journal.undo_after { seq:
  the journal's head just before the copy, upto_seq: the import's last }`**:
  no new method. (The spec put the floor at the command's own entry; the
  final review moved it, so what the reader did while a long command ran
  is not in the import's Undo.) The panel shows its count with the
  timeline's own confirmation, reading as many journal pages as the range
  needs.
- **`here`** is ADR 0201 unchanged, and the card says it cannot be undone.
- **`$OUT`** is the one expansion a line may use, and only in `out` mode.
- **Grants record their mode.** One given for `out` covers only `out`; the
  ones that exist were given with the folder writable and cover both.
- **Images.** GIF is an image. A file over the provider's attachment limit,
  or in a format it does not take, is not read and the model is told to
  make a copy into `$OUT` first; the core never resizes.

Calls made after the builder check, not asked of Oscar: the file-text card
above; XDG config/cache/data/state dirs private under `bwrap` in both modes
(`HOME` stays real); a folder that holds `/tmp` refuses `out` under
`bwrap`; the Undo counts the range with the timeline's own confirmation
rather than a new dialog.

## Consequences

Positive:

- One generalist path does document, media, data and archive jobs; nothing
  in the prompt or the lists names a kind of job.
- What the assistant makes by default is undoable, in one step, through the
  journal everyone already trusts.

Negative:

- **No isolation off Linux** (no `bwrap`): `out` still imports, but the
  command could also have written in the folder, and the card says so.
- Code a script loads from other files on its own (`import`, `source` of a
  computed name) is out of any lexer's reach; asking every time is the
  whole guarantee, and the judgment is the reader's.
- A failed command's partial result is dropped (decided 2026-12-22, after
  `mkdir "$OUT/c10" && unzip c10.zip` landed an empty folder when the
  archive was `C10.zip`): all or nothing. A script that wants to keep what
  it managed ends with `exit 0` on purpose; the model is told so.
- Old "always" grants cover `out` too; they were given for a stronger
  power, so that is less, not more.
- A command's own journal entry stays irreversible: Undo removes what it
  brought in, not what it may have done elsewhere under `here`.

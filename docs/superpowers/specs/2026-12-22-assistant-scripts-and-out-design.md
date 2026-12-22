# The assistant does any task: environment, scripts, and an undoable `out/` — design

- Date: 2026-12-22
- Decision maker: Oscar
- Builds on: ADR 0199 (`ai.run`), 0200 (`read` + consent), 0201 (`run`
  with permission, bwrap), 0202 (tables).
- Replaces: phase 4 of the skills spec ("Images and PDF": `make_pdf`,
  split, convert, resize as core tools) and narrows phase 5 of the
  workbench spec (scripts on copies) to what is below.

## Intent

Oscar, 2026-12-22: "la IA debería acometer *cualquier* tarea, sin tener que
hacer cosas de PDF específicas". The assistant should not need a core tool
per kind of job. It already has `run` (ADR 0201). Three things keep it from
being a general worker:

1. **It does not know what it has.** It proposes `img2pdf` without knowing
   whether it is installed.
2. **It can only run one line.** Real jobs are a 20-line script.
3. **Nothing it makes can be undone.** Every command is journaled
   `Irreversible` and writes straight into the reader's folder.

Vision (images to a multimodal model) turned out to exist already: `read`,
`classify` and `extract` attach PNG/JPEG/WebP when the provider has
`VISION`, and PDFs when it has `DOCUMENTS` (`ai_read.rs`, `ai_content`).
What remains there is small and is in §5.

## Goals

- The model knows the OS, the shell, whether commands are isolated, and
  which common programs are on `PATH`, before it proposes anything.
- `run` takes a **script** (a body and an interpreter) as well as a line.
  The reader sees the whole script on the card before it runs.
- By default whatever a command or script writes goes to a private scratch
  folder, `$OUT`; when it ends, norte brings what is there into the reader's
  folder as **new files, journaled and undoable** (undo = trash). The
  reader's folder is read-only to it where a sandbox exists.
- Writing straight into the reader's folder stays possible, as a separate
  mode the model must ask for and the card marks as not undoable.
- Everything generalist: no tool, prompt rule or list entry exists for one
  kind of job.

## Non-goals (v1)

- Installing programs. The model may say what is missing and hand the
  install line to a terminal tab (ADR 0198), as today.
- Detecting libraries inside an interpreter (Python packages). The script
  fails and the model reads the error.
- Isolation on Windows and macOS (ADR 0201 has none there either).
- Replacing originals from `out/`. To change a file in place the model uses
  the `here` mode, or a later plan tool (phase 5 of the skills spec).
- Keeping scripts, or a script library. A script lives for one run.

## Anti-goals: it fails even if it works when…

- the card shows less than norte can see of what runs: a line or script
  that the reader did not see byte for byte, or, for a LINE that hands a
  file of the folder to an interpreter (`sh x.sh`, `python3 y.py`,
  `. ./z`), that file's text (see §2). Code a script loads from files on
  its own is out of reach of any lexer; the card says the script asks every
  time and never offers "always", which is the whole guarantee;
- `out` mode claims "undoable" when it is not: without a sandbox the
  command could also have written in the folder, and the card must say so;
- a file brought in from `out/` overwrites anything;
- a tool, prompt line or list grows for one job ("PDF", "nóminas").

## Approaches considered

- **A — widen `run` (chosen by Oscar).** `run` takes either `line` or
  `script`, and a `writes` mode. One card, one grant store, one sandbox, one
  task kind, one security path to review.
- **B — a separate `script` tool.** Clearer to the model, but it duplicates
  ADR 0201's card, task, grants and sandbox: two paths to keep safe.
- **C — the model writes a script file, then runs `sh script.sh`.** Nothing
  to build, but the card would show `sh script.sh`, not what runs. Breaks
  ADR 0201's "the reader sees each line byte for byte". Dropped.

On where things are written, Oscar chose **`out/` by default** over "only
ever `out/`" (every in-place change through a plan) and "anywhere, as
today".

## 1. Environment

At the start of each run the daemon tells the model, in the system prompt:

- the OS and the shell (`sh` / `powershell`) — `shell_label()` already
  exists;
- whether commands are isolated (bwrap found) — so it knows `out` mode
  protects the folder or not;
- **which programs from a fixed list are on the `PATH` commands get**
  (the one `exec::scrubbed_env()` passes on, the daemon's own), found by
  looking for executables in those folders, never by running them.

The list is of general-purpose tools, not of jobs: interpreters (`python3`,
`python`, `node`, `perl`, `ruby`, `pwsh`), document and media converters
(`pandoc`, `soffice`/`libreoffice`, `magick`/`convert`, `ffmpeg`,
`img2pdf`, `qpdf`, `mutool`, `pdftotext`, `pdftoppm`, `gs`, `ocrmypdf`,
`tesseract`, `exiftool`), archives (`zip`, `unzip`, `7z`, `tar`, `gzip`,
`xz`, `zstd`), data (`jq`, `sqlite3`, `csvtool`/`mlr`, `xmllint`), and the
basics (`git`, `curl`, `wget`, `rsync`, `find`, `sed`, `awk`). The list
lives in one place in the core; adding a name is one line. The builder
picks the final names; the rule is "a program many people have and a model
would reach for", never "a program for one task".

Found programs are cached for the daemon's life and refreshed when a run
starts more than 10 minutes after the last probe (a reader installs
something and asks again). The prompt says only what was found, in one
line, plus "other programs may exist; a missing one fails and you read the
error".

## 2. Scripts

`RunArgs` gains, exclusive with `line`:

```
script: { lang: "sh" | "python" | "powershell", body: String }
```

- `sh` on Unix runs `/bin/sh` by path, as lines do. `python` runs the first
  of `python3`/`python` found by §1 on the scrubbed `PATH`; refused if none.
  `powershell` only on Windows; `sh` refused on Windows.
- The body is vetted like a line, but newlines and tabs are allowed: no
  other control character, no bidi or invisible characters (ADR 0198's "what
  you see is what runs"), at most **16 KiB and 400 lines**.
- It is written to a private file the daemon owns (outside the folder,
  outside `$OUT`), mounted read-only in the sandbox, and run as
  `<interpreter> <file>`. The reader's folder never holds it.
- **A script always asks**, every time, and never offers "always": the
  lexer cannot judge it part by part, and a standing yes for code nobody
  has seen is not a grant. It is classified as content for egress (its
  output goes to the model).
- A script is never interactive (no handover).
- **A line that runs a file's code** (an interpreter from the content list
  with a file argument inside the folder, or `.`/`source` with one) shows
  that file's text on its card, up to 16 KiB (past that, the first 16 KiB
  and "cut"). Otherwise `out` mode would turn approach C into two
  innocent-looking steps: a run writes `x.sh` into `$OUT`, it is imported,
  and the next run is `sh x.sh`. (Designer's call after the builder check
  raised it; not asked of Oscar.)
- The card shows the whole body, scrollable, with the interpreter. The
  answer keys stay ADR 0201's (1 once / 3 no + note; 2 not offered).

## 3. Where it writes: `out` and `here`

`RunArgs` gains `writes: "out" | "here"`, default **`out`**, for lines and
scripts alike.

**`out`** (default):

- The daemon makes a private, empty scratch folder for the run (under the
  daemon's state dir, per run, `0700`), passed as `$OUT` in the command's
  allowlisted environment.
- With bwrap: `$OUT` is the only writable place besides the private `/tmp`;
  the reader's folder is mounted **read-only** (still the working
  directory, so relative input names work). Everything else is as ADR 0201.
- Without bwrap: the folder stays writable — nothing can stop it — and the
  card says "not isolated: it could also change files in this folder".
- When the command ends **with any exit code**, norte brings what is in
  `$OUT` into the run's folder:
  - each file, keeping subfolders, as a creation through the engine (the
    same path `export` uses, ADR 0202, without the 16 MiB in-memory cap: a
    copy task from the scratch), journaled `Created`, so undo trashes it;
  - never over anything: a taken name becomes `name (2).ext` … `(99)`;
  - all of one command's files share one journal batch, so one undo takes
    them all;
  - caps: **1000 files, 4 GiB** per command; past them nothing more is
    brought in and the model is told how many were left behind;
  - links, devices, FIFOs and sockets in `$OUT` are skipped and reported,
    never followed.
- Cancelled (run or command) or **killed by its timeout**: nothing is
  brought in — a timeout typically leaves a half-written file. The model is
  told so ("timed out; nothing was added; split the job or raise
  `timeout_s`").
- **Throwaway config and cache under bwrap** (both modes): the command sees
  `XDG_CONFIG_HOME`, `XDG_CACHE_HOME`, `XDG_DATA_HOME` and `XDG_STATE_HOME`
  pointing at folders in its private `/tmp`. Tools that keep a profile
  (`soffice`) or a cache would otherwise fail on a read-only home. `HOME`
  stays the real one, so `~/x` in a line still means the reader's file.
  Without bwrap nothing changes.
- The scratch is removed when the command's import ends, and at run end in
  any case; a daemon start removes leftovers.
- The model's result lists what was brought in (final names, and which
  were renamed) and what was skipped; the panel shows "N new files" with
  Undo.
- **That Undo is the journal's existing range undo**, `journal.undo_after
  {seq: <the command's own entry>, upto_seq: <the import's last entry>}`
  (ADR 0121; `undo_after` keeps the entry it points at, which here is the
  irreversible command, and undoes what follows up to the ceiling): no
  new wire method and no exception to the journal's order. Before it acts,
  the panel lists what that range holds (`journal.list`); anything else
  the reader did inside it while the command ran is named there.
- The command's own journal entry stays (`Irreversible`, the line or the
  script's hash, `writes: out`, sandboxed or not): the command ran, even if
  its files can be undone.

**`here`**: ADR 0201 as it is today — the folder writable, no `$OUT`, no
import. The card says, in its own line, "writes in this folder — cannot be
undone".

**`$OUT` in a line.** ADR 0201 treats any shell expansion (`$X`) as
dangerous. `$OUT` and `"$OUT"` (and `${OUT}`) are the one expansion
allowed, and only in `out` mode; in `here` mode, or any other variable,
stays dangerous.

**Grants.** An "always for `<program>` in this folder" grant records its
mode. A grant given for `out` covers only `out`; the grants that exist
today were given with the folder writable and count as `here`, and they
cover `here` and `out` both (`out` asks less of the folder than they were
given for).

## 4. What the model is told

In the run's system prompt, once:

- the environment line from §1;
- "`run` takes `line` or `script`. Write results to `$OUT`: what is there
  when the command ends is added to the reader's folder as new files they
  can undo. Use `writes: here` only to change files in place; the reader is
  told it cannot be undone.";
- "Prefer one script over many lines for a multi-step job."

No example names a kind of job.

## 5. Images: what is left

- Accept GIF (`image/gif`) where the provider takes images.
- An image or PDF over the provider's attachment limit is not read, with
  the reason: "too large for this model (N MB, limit M MB); make a smaller
  copy into $OUT first". The general tools do the shrinking; the core does
  not resize.
- An image the provider does not take (HEIC, TIFF, …) says the same: "not
  a format this model takes; convert a copy into $OUT first".

The per-provider limits belong in `norte-ai`'s caps, one number per
provider; the builder takes them from each provider's documentation.

## 6. Wire and panels (sketch; names in the plan)

Additive under protocol 1.1.0 (unreleased): `AiRunAsk::Command` gains the
script (lang + body) and the writes mode; a new event says what an import
brought in (names, renamed, skipped) with its journal batch. Both panels
show the script on the card (scrollable, monospace) and the import line
with Undo. Bridge version bump. No fallback for a client without the
script field: 1.1.0 is unreleased, so none exists.

## 7. Security

- `security-reviewer` on the plan's core tasks (sandbox layers, the import,
  `$OUT` in the lexer, script vetting).
- The import is a write path from a folder a command controlled: names are
  bytes (rule 1), every name is re-checked against the folder (no `..`, no
  separators, no `.norte-partial` prefix), links are never followed, and
  the copy reads from the scratch with no-follow.
- The scratch folder must not be inside any pane's folder or the home's
  dot folders; under bwrap it is bound at a fixed path.

## Testing

- Environment: a fake `PATH` with two executables and one non-executable
  file → the prompt names exactly the two; the cache refreshes after 10 min.
- Script: vetting (control, bidi, size, lines); always asks, never offers
  "always"; runs with the right interpreter; `python` refused when none.
- `out`: files and a subfolder brought in; a taken name renamed; a link and
  a FIFO skipped; caps; cancel brings nothing; one undo trashes all;
  scratch removed. Under bwrap: writing into the folder fails (tests that
  need bwrap skip without it, as ADR 0201's do).
- `$OUT` allowed only in `out` mode; `$HOME` still dangerous.
- Grants: an `out` grant does not cover `here`; an old grant covers both.
- Images: GIF attached; oversized and HEIC give the reasons above.
- Hostile corpus: non-UTF-8 names written into `$OUT` arrive byte-exact.

## Left to the builder

- The final program list (§1), within its rule.
- The scratch's exact location under the state dir, and the bwrap bind
  path.
- How the import reuses the engine's copy (a task per command or one per
  import), as long as it is journaled as creations in one batch and
  cancellable.
- The panels' exact layout of the script card and the import line.
- Provider attachment limits (§5).

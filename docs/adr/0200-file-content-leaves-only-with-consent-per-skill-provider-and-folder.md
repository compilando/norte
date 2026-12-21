# 0200 - File content leaves only with consent, per skill, provider and folder

- Status: accepted
- Date: 2026-12-21
- Decision makers: Oscar González (read files; every skill generalist, never
  a concrete case), with the rest chosen by the implementer
- Supersedes: ADR 0186's "the model never sees the contents of a file", and
  ADR 0199's "no tool sends content in this version"
- Protocol: 1.1.0, unreleased, additive (`AiRunEvent::Ask`/`Egress`,
  `ai.answer`, `ai.consents`, `ai.consent_revoke`). Bridge: 127 → 128
  (`AssistantSlotView.ask`, the action `assistant_answer`, the Settings → AI
  row `consent`).
- Spec: `docs/superpowers/specs/2026-12-19-assistant-skills-design.md` §2–5

## Context and problem statement

`ai.run` (ADR 0199) answers from listings, sizes and searches. "What does this
contract say about notice?" or "summarise these minutes" need the text of the
files. Sending it is the first time norte would hand the reader's data to a
third party, and the reader must decide that per case, see what left, and be
able to take back a standing yes.

## Considered options

1. **A setting**: `[ai] send_content = true`, once, for everything.
   - Good: no question ever interrupts a run.
   - Bad: one switch covers every folder, every provider and every recipe,
     including a skill the reader edits later. Nobody can say afterwards what
     left.
2. **Ask every time.**
   - Good: nothing leaves unasked.
   - Bad: a recurring task over the same folder asks forever, and a question
     that is always answered yes stops being read.
3. **Ask, with "always" scoped to (skill, provider, folder)** (chosen).

## Decision

- **A new loop tool, `read`**, selects files like `find` (files only) and
  hands their content to the run's model: as an attachment when the provider
  declares `DOCUMENTS` (PDF) or `VISION` (JPEG, PNG, WebP), else as text the
  daemon extracts (PDF, DOCX, ODT, plain text, Markdown, CSV). No OCR: a PDF
  with no text and no `DOCUMENTS` provider is `no_text`, said, never guessed.
  Extraction runs in `spawn_blocking`; a parser panic is an unreadable file,
  never a dead daemon. A file over 32 MiB is not read.
- **Before content first leaves, the run ASKS** (`AiRunEvent::Ask` with a
  consent card: skill, provider, the folder read, how many files and bytes,
  the first five names). The owner answers with `ai.answer`: once, always,
  no. "No" sends nothing. The card covers exactly the batch that would be
  sent; a file outside it asks again. A denied path is never read, named or
  counted.
- **A local provider never asks**; `local_only` refuses remote outright.
- **"Always" is keyed by (skill name + hash of the whole skill file,
  provider name, folder read)** and covers that folder and below. Editing the
  skill, another provider or a wider folder asks again. A grant covers only
  a skill the reader named: a skill the model chose asks every time, so its
  card does not offer "always" (`offers_always: false`) and the daemon
  refuses that answer. Under a grant, a file the model read may steer it to
  read more within the granted folder without asking; that is what
  "always" means, and the reason it is scoped to one folder.
- **A yes is never a key typed ahead.** Enter answers no card; a digit
  answers only on an empty line, and nothing does in the first 500 ms a card
  is up (the shared frontend model holds the clock; the window's host
  refuses an early answer, click or key).
- **Grants live in the norte state dir** (`ai-consent.json`, 0600, written
  atomically), never in `norte.toml`, under their own lock
  (`ai-consent.json.lock`): the first daemon or embedded terminal to take it
  keeps the grants, any other asks every time and writes nothing, so two of
  them never undo each other's revokes. A revoke that cannot be saved keeps
  the grant and says so. Settings → AI lists them in both frontends; Enter
  takes one back.
- **Caps are questions too.** Twenty files or 20 MiB per run, then the run
  asks to go on (once or stop; never "always").
- **The clock stops while a card waits.** The daemon and both frontends
  pause the run's deadline on an Ask and resume it when the answer is taken;
  a question unanswered for three deadlines ends the run, so a client that
  cannot show the card does not hold a provider forever.
- **Every run that sent content says so** (`AiRunEvent::Egress`: provider,
  files, bytes, and whether by "once", "always" or a local model), however
  the run ends — under its steps, in both frontends. It is said with the step
  that read, as running totals, so a frontend that stops listening (cancel,
  its own deadline) still has the last one.
- **A PDF is read on a budget**: 8 MiB per decoded stream, at most 64
  object streams, and 64 MiB decoded across the pages before it stops and
  says the text is cut — a small file whose pages share one large stream
  must not take the daemon's memory.
- **Generalist only.** The built-in skills are `read` ("read and answer")
  and `summarise`; a domain (payslips, invoices) lives in the reader's
  question or in a skill of their own.
- **PDF text with `lopdf` 0.48** (pure Rust, no default features).
  Rejected: `pdf-extract`, which pins lopdf 0.42 and through it the
  unmaintained `ttf-parser` (RUSTSEC-2026-0192, `cargo deny` red). DOCX and
  ODT are zip + `quick-xml`, already in the tree.

## Consequences

- Good: the assistant can answer about what files say, and the reader decides
  per skill, provider and folder, sees what left and can take it back.
- Good: no new program on Windows; every format is read in Rust.
- Bad: a run that reads waits on the reader; the question ceiling bounds it.
- Bad: text from PDFs with exotic font encodings is worse than a heavier
  extractor's.
- Not covered: a provider name re-pointed at another endpoint keeps its
  grants; grants for a since-edited skill are not listed, so they cannot be
  revoked until the skill is edited back. `classify`, `extract`, tables and
  `export` are the next plan.

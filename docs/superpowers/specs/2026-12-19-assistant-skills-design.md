# An assistant that works on files: skills, content and BYOK providers — design

- Date: 2026-12-19
- Decision maker: Oscar González
- Supersedes in part: ADR 0186 (metadata only, orders only), ADR 0050 (the
  agent plans and does not apply) for the one case named in §6.
- Builds on: ADR 0031 (AI is opt-in), ADR 0122 (organize is a plan), ADR
  0185/0186 (orders and the assistant panel), the rename plan (M4 IA-1).

## Intent

Today the assistant reads names, sizes and dates in the two pane folders and
proposes `:` orders. The reader wants it to do real work on what is INSIDE
files, in the folder and its subfolders, the way they would ask a colleague:

- "How many payslip PDFs are in this folder and its children, and extract
  the ISSUER (EMISOR) of each one."
- "Join into one PDF every image in this folder ending in `ok*.jpg`."

That work is organised as **skills**: recipes, from basic to complex, that
norte ships and the reader edits or adds without compiling. The panel is
redesigned to match ("full AI" in look and feel, not only capability).

Why now: the assistant is the visible face of norte's AI. Metadata-only
answers stop at "how big is it"; the questions people actually have about
their documents are about content.

## Goals

1. Skills as recipe files: a skill names its parameters, its instructions
   and the tools it may use. Built-in skills ship in the binary; user skills
   in the config directory override or extend them.
2. Core tools a skill composes: recursive search, read a document, extract
   fields into a table, create PDFs from images or PDFs, convert images,
   export a table, and propose rename/move plans.
3. v1 ships four skill families: **documents** (read, classify, extract,
   summarise), **images and PDF** (join, split, convert, resize),
   **organise by content** (rename and move from what a file says),
   **export** (CSV, XLSX, Markdown). Basic search/count skills underpin
   them all.
4. Providers: usually cloud, also local; a basic configuration with BYOK and
   the usual knobs (§2).
5. PDFs (and images) go to the model as files when the model is
   multimodal; otherwise norte extracts the text locally.
6. A new panel (§8, option C chosen with mockups): the assistant takes a
   whole slot, conversation on top, result or plan below.
7. TUI and window both: same daemon, same panel model, painted with each
   toolkit (memory "extensible-tui-gui-plugin").

## Non-goals (v1)

- Local OCR. A scanned PDF goes to a vision model or is reported as
  "no text"; never guessed.
- Skills that run programs (that is ADR 0177, user commands) or WASM. A
  skill is data plus core tools.
- Unattended or scheduled runs. Every run starts from a human in the panel.
- Agents over MCP using skills. The design makes it possible (§3); not
  built in v1.
- Streaming token-by-token answers (still dropped, as in ADR 0186). Step
  progress streams; the prose of a turn arrives whole.

## Anti-goals: it fails even if it works when…

- a file's content leaves the machine without the reader having said yes
  for that skill and that provider, or ever from a denied prefix;
- the model renames, moves, overwrites or deletes anything by itself;
- an API key appears in `norte.toml`, a log, a journal entry or the wire;
- a document's content (prompt injection) can widen what the run may touch;
- a long run cannot be cancelled, or leaves a half-written file unmarked;
- the result says "26 payslips" when it read 20 and failed 6 silently.

## Constraints

CLAUDE.md hard rules all apply. The ones this design leans on:

- Rule 3: a run is a **task** with a `CancellationToken`, progress and a
  clean-cancellation test. Rule 4: every file it creates goes through the
  journal with an undo. Rule 9: tools go through the core and the policy
  engine; nothing in a skill touches the filesystem. Rule 10: keys in the
  keyring (`ai:<name>`, resolved env → keyring → age as today). Rule 1:
  names travel as `VPath`; the model sees escaped names inside a block
  marked as data (as `ai_chat.rs` does today).
- AI stays opt-in (ADR 0031): `[ai] enabled`, `local_only`,
  `denied_prefixes` keep their meaning and the gate stays the hard barrier.
- `norte-ai` speaks to Anthropic, Ollama and OpenAI-compatible servers with
  no shared tool API, so the tool protocol stays OUR JSON contract (ADR
  0186), extended.
- Wire change: protocol bump, goldens, `protocol-guardian` mandatory;
  `security-reviewer` for consent, egress and creation.
- Windows: no external programs for PDF/image work (no `pdftotext`,
  `img2pdf`); pure-Rust crates, each justified (rule 8).
- Keys: the panel's command must be bound in all seven presets.

## Approaches considered

**A. The agent loop lives in the daemon (chosen).** `ai.chat`'s single turn
becomes a task that loops model → tool → model until it answers, proposes a
plan, or hits its caps. Skills load in the core; tools are core functions
behind the policy gate. Both frontends paint the same events. One
implementation, keys never leave the daemon, and an MCP agent could later
call the same skills. Cost: largest change, wire bump.

**B. The loop lives in each frontend** (ui-host and TUI calling the daemon
tool by tool). Rejected: the logic twice (rule 7) and keys in frontends.

**C. Skills as MCP tools for an external agent**, the panel a thin client.
Rejected as the base: the panel would depend on a third-party program. Kept
as a later extra A gives almost for free.

## The decisions, as made

| question | decision |
| --- | --- |
| what a skill is | a recipe file: name, parameters, instructions, allowed tools; core tools with policy and undo; norte ships basics; user edits without compiling |
| providers | usually cloud, also local; basic config with BYOK and the usual |
| content to the cloud | ask per skill: first time it would send content, say which files, how many, to which provider; "this time / always for this skill here / no"; "always" = skill + provider + folder tree; revocable in Settings; denied prefixes never |
| changes on disk | creating NEW files is direct (never overwrites; report + Undo); rename, move, overwrite, delete arrive as a plan with preview the human applies |
| v1 families | documents, images and PDF, organise by content, export |
| PDFs | sent as files to multimodal models; local text otherwise |
| panel | C: a whole slot, conversation above, result/plan below |

## 1. Shape of a run

```
human: "cuántas nóminas hay aquí y en subcarpetas, y el EMISOR"
  └─ ai.run (task T)            skill chosen: by the reader (/nominas) or
       │                        by the model from the catalogue
       ├─ step 1  find   pdf under ./ (14 folders) ............ 212
       ├─ step 2  classify  "payslip?" per file ............... 26
       │     └─ consent needed: 212 PDF → Anthropic? [this time|always|no]
       ├─ step 3  extract {issuer, month, net} ................ 26/26 (2 failed)
       └─ answer: prose + TABLE (rows tied to VPaths) + actions
                  [See the 26] [Export…] [Folder per issuer…] → a PLAN
```

The run is a task: it shows in the processes panel, Esc cancels it, its
steps stream as task progress events. The conversation stays held by the
client and sent with each turn (stateless, as ADR 0186); a turn's RESULT
(table, created files, plan) is addressable by the task id until the
client drops it.

## 2. Providers and configuration (BYOK)

Config stays `[ai]` + `[ai.providers.<name>]` (kind, model, base_url), with:

- **Roles**: `chat_provider` (the loop), `document_provider` (reading
  files; defaults to chat), `embed_provider` (exists). A cheap local model
  can drive and a cloud one read, or the reverse.
- **Key**: never in the file. Settings → AI: add provider → pick kind →
  paste key → stored in the keyring as `ai:<name>` → **Test** calls the
  provider's model list and shows the models to pick from. Ollama: Test
  probes the given URL (no auto-detect; opt-in stays).
- **Caps per run** (defaults are the builder's call, shown in Settings):
  max files read, max bytes sent, max model calls, max output tokens. A run
  that would cross one stops and asks to continue, saying what it has done.
- **Capabilities** become per provider+model: `AiCaps` gains `DOCUMENTS`
  (accepts PDF) and `VISION` (accepts images). Declared by the provider
  impl from the model id, overridable in config (`documents = true`) for
  OpenAI-compatible servers norte cannot know.
- TUI: the same section in its settings screen (parity is the model, not
  the widgets — ADR 0129).

## 3. Skills

### Format

Markdown with a TOML front matter, one file per skill:

```markdown
+++
name = "nominas"
title = "Nóminas: contar y extraer"
description = "Finds payslip PDFs under a folder and extracts fields."
family = "documents"
params = [
  { name = "where",  type = "folder", default = "here" },
  { name = "fields", type = "list",   default = ["issuer", "month", "net"] },
]
tools = ["find", "read", "classify", "extract", "export"]
content = "send"          # none | send  (send = may send file content to a model)
+++

Find PDFs under {where}, recursively. Classify each as payslip or not …
Extract {fields} … Answer with the count, then the table.
```

- `tools` is an ALLOW-LIST the core enforces; the model cannot call a tool
  the skill did not list. `content = "none"` skills never trigger consent.
- Built-in skills are embedded in the binary; user skills live in
  `<config>/skills/*.md` and override a built-in by `name`. A broken file
  is listed as broken with its error (like broken plugins), never skipped
  silently.
- Without a skill chosen, the model picks from the catalogue (names and
  descriptions only) or answers with the generic toolset of `content =
  "none"` (today's assistant). A skill that sends content is never picked
  silently: choosing it goes through consent.

### The v1 catalogue (to be written in the plan)

Basic: `find` (by type, name/glob, date, size, recursive), `count`,
`largest`. Documents: `classify`, `extract-fields`, `summarise`,
`nominas`, `facturas`. Images/PDF: `images-to-pdf`, `merge-pdf`,
`split-pdf`, `convert-image`, `resize-images`. Organise: `rename-by-content`,
`folder-per-field`. Export: any table → CSV/XLSX/MD.

## 4. Core tools

All run in the daemon, behind the policy read gate, confined to a **scope**
(§5), each with cancellation and caps.

| tool | does | leaves the machine |
| --- | --- | --- |
| `list`, `stat`, `sizes`, `log` | as today | names/metadata |
| `find` | recursive search with filters; streams matches | names/metadata |
| `read` | a document's content for the model: the FILE itself if the document provider has `DOCUMENTS`/`VISION`, else local text extraction (PDF text, DOCX/ODT, plain text); a PDF with no text and no vision → `no_text`, reported | content (consent) |
| `classify` | one label per file from a closed list given by the skill | content (consent) |
| `extract` | fields per file → table, through a `JsonContract`; validated locally; a failed row is a failed row, counted | content (consent) |
| `make_pdf` | images or PDFs → one new PDF, in order given | nothing |
| `split_pdf`, `convert_image`, `resize_image` | new files | nothing |
| `export` | a table → new CSV/XLSX/MD file | nothing |
| `plan` | rename/move proposals → the existing rename and organize plan surfaces (ADR 0122) | names |

`classify` and `extract` are tools, not prose, so the count the reader sees
is computed by the core from rows, not written by the model.

### Calls made after the builder check (marked: design author's call)

- **Fan-out lives in the core.** The loop model calls `classify`/`extract`
  ONCE over a set; the core makes one provider call per file, concurrency
  4 by default, one retry with backoff on rate-limit/transient errors, and
  counts every provider call against the run's cap. A file that still
  fails is a failed row with its category.
- **Per-file calls are isolated.** Each sees the skill's instructions, the
  field contract and that one file — never other files' results. The loop
  model sees only the validated rows, as DATA. Injection cannot chain
  across files, and a file's text never reaches the loop's tool choice.
- **Derived values are data, sanitised where they land.** Values headed
  for a name (`rename-by-content`, `folder-per-field`) lose separators,
  control characters, `.`/`..`, leading/trailing dots and spaces, and
  Windows-reserved names; they only ever reach disk through a PLAN the
  human previews. CSV/XLSX cells starting with `= + - @` are neutralised.
- **Attachment matrix for v1.** `DOCUMENTS` (PDF as a file): Anthropic,
  and OpenAI's own API; OpenAI-compatible servers only if config says
  `documents = true`. `VISION` (images): Anthropic, OpenAI, Ollama with a
  vision model, by config. No PDF rasteriser in v1 (no mature pure-Rust
  one): a provider without `DOCUMENTS` gets local text; a scanned PDF there
  is `no_text`.
- **Formats in v1.** Read: PDF, DOCX, ODT, plain text/Markdown/CSV; images
  JPEG, PNG, WebP (to vision models and to `make_pdf`). Out: HEIC (no
  pure-Rust decoder), legacy `.doc`, XLSX as input.
- **Caps.** Hard stops: the run pauses saying what it did; "continue"
  grants the same amount once more. Continuing never sends files outside
  what consent already covers without asking.

## 5. Scope, consent and egress

- **Scope**: the folder(s) the reader pointed at — the active pane's folder
  by default, plus marked files, plus subfolders when the request or the
  skill's `where` asks recursively. Fixed when the run starts; nothing the
  model reads (a file's text) can widen it. Denied prefixes are cut from it.
- **Consent** (per skill × provider × folder): before the first `read`/
  `classify`/`extract` that would send content to a REMOTE provider, the
  task pauses in a `NeedsConsent` state: skill, provider, how many files,
  total size, the first names. Answers: this time / always for this skill
  here / no. Local providers need no consent. `local_only` still refuses
  remote outright.
- **What consent covers** is what will actually be SENT, not what `find`
  matched: the card counts the files of the step about to send. A later
  step of the same run that sends a SUBSET of what was consented (the 26
  payslips out of 212 classified) does not ask again; one that would send
  files outside that set does.
- **"Always" is keyed on** (skill identity, provider name, scope root)
  — decided by Oscar. It covers that folder and its subfolders; the same
  skill over another folder (or a wider one: home instead of `Laboral`)
  asks once more. Skill identity = its `name` plus a hash of the whole
  file (built-in: the hash of the embedded text), so an edited, overriding
  or updated skill asks again — builder's-call-made-here, safer default.
  Stored in user state (not `norte.toml`), listed and revocable in
  Settings → AI.
- **Egress line**: every finished run says what left: "26 PDF sent to
  Anthropic (allowed: always)". Also in the log panel.

## 6. Creating files and plans

- **Create (direct)**: `make_pdf`, `export`, conversions write a NEW file in
  the scope's folder (or one the reader named). Never overwrite: a taken
  name gets a suffix. Written as `.norte-partial` then renamed (cancel
  leaves no unmarked partial). One journal entry per run, undoable as a
  batch, reusing the existing create entry kind. Undo moves the created
  files to the TRASH (never a hard delete) and only if each is still
  where it was created with the bytes it was written with; one that was
  moved or edited is left alone and reported (author's call). The panel
  lists what was created with [Undo]. This is the one
  case where the agent applies without a human click, and only because a
  creation destroys nothing; an ADR records it against ADR 0050.
- **Everything else is a plan**: rename, move, overwrite, delete, organize
  arrive in the panel as a plan with preview (the existing rename/organize
  plan views), and the human applies. Orders (`:`) remain an output for
  what the order grammar already covers.

## 7. Results

A turn's result can carry a **table**: columns plus rows, each row tied to
a `VPath` (a row without a file is allowed for totals). The panel shows a
summary first (counts, groups) and the table on demand; **See the N** opens
it as a results tab in a file pane (`results.rs`), where F3/F5/marking work
as on any results. **Export…** runs the `export` tool. Failed rows are
shown as such, with their reason category.

## 8. The panel (option C)

Chosen from three mockups (side column, result-in-a-pane, whole slot).

```
┌ ~/Documentos/Laboral ─────┐┌ ✦ Asistente · Sonnet ▾ · skill: nóminas ────┐
│ ..                        ││ › cuántas nóminas hay aquí y en subcarpetas…│
│ 2025/                     ││ He mirado 212 PDF en 14 carpetas.           │
│ 2026/                     ││ 26 son nóminas, de 2 emisores:              │
│ contrato.pdf              ││  emisor     nóminas  periodo                │
│ nomina-ene.pdf            ││  Acme S.L.  14       ene 25 – feb 26        │
│                           ││  Beta SA    12       ene 24 – dic 25        │
│                           ││ [Ver las 26] [Exportar CSV] [Carpeta por…]  │
│                           ││ ▸ 3 pasos · 41 s · 26 PDF → Anthropic       │
│                           ││ ┌ Sigue preguntando…  / skills  📎 marcados ┐│
└───────────────────────────┘└─────────────────────────────────────────────┘
```

- A slot kind (today's `layout.assistant`), opened wide: it takes a whole
  pane; the other pane stays a file pane.
- Top: the conversation; each assistant turn = prose + result block
  (summary table, created files, plan) + action buttons.
- Steps collapsed in one line (`▸ 3 steps · 41 s · egress`), expandable to
  each step with its count, failures and time; live while running.
- Input: free text; `/` opens the skill picker (name, family, what it
  sends); 📎 adds the marked files of the other pane as context; the model
  selector shows the chat provider and model.
- Consent appears inline in the conversation as a card with the three
  answers, not as a modal over the whole window.
- TUI: same structure in characters; tables as columns; buttons as keys.
- Look and feel follows the window's VS Code design (ADR 0131–0138) and the
  theme; the builder uses the `impeccable` design skill for the window.

## 9. Wire (sketch; final names in the plan)

- `ai.run` starts a run → task id. Params: conversation, scope, optional
  skill + params. Progress events: step started/progress/finished,
  `NeedsConsent`, turn finished (prose + result).
- `ai.consent` answers a paused run.
- `ai.skills` lists the catalogue (built-in + user + broken).
- `ai.providers.test` lists a provider's models (Settings).
- The bump is ADDITIVE (new methods and types, nothing removed). `ai.chat`
  stays exactly as it is — metadata only, its own code path — for N-1
  clients, under the repo's usual compatibility window; removing it is a
  later, separate breaking change.
- Result payloads are new types → goldens, schema, N-1 reading as
  `Unknown`.

## 10. Delivery in phases (each one ships)

1. **Providers**: Settings → AI in both frontends, keyring BYOK, Test,
   roles, caps, `DOCUMENTS`/`VISION`.
2. **The loop and the panel**: `ai.run` as a task, skills loader and
   format, `find`, the new panel (C) with steps, results and results tab.
   Today's metadata assistant becomes the `content = "none"` default.
3. **Documents**: `read`, `classify`, `extract`, consent, egress line, the
   documents skills, export.
4. **Images and PDF**: `make_pdf`, split, convert, resize, creation with
   journal + undo.
5. **Organise by content**: skills that end in rename/organize plans.

## Testing

- `norte-ai`'s fake provider scripts the loop: tool calls, failures,
  malformed JSON, a document whose text tries to inject a tool call.
- Each tool: confinement (scope, denied prefixes, symlink residual risk as
  today), cancellation mid-walk and mid-write (`.norte-partial`), caps.
- Consent: no remote call happens before an answer; "no" sends nothing;
  revoke works; local provider never asks.
- Count honesty: a run with failed extractions reports them.
- Hostile corpus: non-UTF-8 names through find → table → export.
- Window: e2e scenario of a run against the fake provider; TUI: tmux
  harness.

## ADRs to write

- The assistant runs skills as a task in the daemon (supersedes the
  single-turn part of 0186).
- Content leaves only with per-skill consent (amends 0186's "never
  contents").
- The agent may CREATE files without a click; everything else is a plan
  (amends 0050).
- Documents go as files to multimodal models.

## Left to the builder

PDF/image/XLSX crates (pure Rust, justified); exact wire names and type
shapes; default caps; the built-in skills' wording; i18n strings in both
locales; the binding of "open the assistant wide" in seven presets; how the
TUI paints tables and the consent card; storage format of remembered
consent.

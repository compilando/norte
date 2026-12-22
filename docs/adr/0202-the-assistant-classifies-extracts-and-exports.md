# 0202 - The assistant classifies, extracts and exports, as a table

- Status: accepted
- Date: 2026-12-22
- Decision makers: Oscar González (the spec, generalist tools and skills),
  with the rest chosen by the implementer
- Protocol: 1.1.0, unreleased, additive (`AiRunEvent::Table`,
  `AiRunParams::table`, `AiTable`, `AiTableRow`, `AiRowFailure`); bridge 131.
- Spec: `docs/superpowers/specs/2026-12-19-assistant-skills-design.md`
- Builds on: ADR 0186 (stateless turns), 0199 (`ai.run`), 0200 (consent
  before content leaves), 0201 (commands).

## Context and problem statement

`read` answers about files in prose. The reader also wants the same question
asked of many files with the answer as data: "which of these are invoices?",
"the date and total of each", and that table in a file a spreadsheet opens.
A model asked about 200 files at once miscounts, mixes them up and can be
steered by any one of them. The tools must be generalist: the labels and the
fields are the reader's words, never a kind of document norte knows.

## Considered options

1. **Who writes the rows and the counts.** (a) The model answers with the
   table and the numbers. (b) The core builds the table from validated
   per-file answers and counts it; the model only reads the result.
2. **How files reach the model.** (a) One request with every file. (b) One
   isolated request per file, a few at a time.
3. **Where the table lives between turns.** (a) The daemon keeps it by task
   id. (b) The client keeps it as a turn and sends it back with the next
   request, as the conversation already is (ADR 0186).
4. **Whether a tool may create a file without a click.** ADR 0050: the
   human applies what an agent proposes.
5. **XLSX.** (a) A crate (`rust_xlsxwriter`, `umya`). (b) By hand: one
   sheet of inline strings in a stored zip.

## Decision outcome

**1b, 2b, 3b, 4: yes, for `export` only, 5b.**

- **Rows are the core's.** `classify` and `extract` select files as `find`
  does and send each, after the same consent card and caps as `read`
  (ADR 0200), in its own request with a JSON schema: a label from the
  reader's list, or one string per field. An answer outside the schema is a
  failed row (`invalid`), as are an unreadable file, one with no text, and a
  provider error after one retry. The loop's model gets the counts computed
  from the rows (per label for `classify`) and at most 50 rows as DATA
  between markers. A file's call has its own marker, never the run's, and a
  value containing `<<<` is invalid: a file cannot close the block the loop
  reads and speak to it.
- **One file per call** is the isolation: what file A says cannot reach the
  row of file B. It costs one request per file; four run at once.
- **The client carries the table.** `AiRunEvent::Table` goes right after its
  step's `StepDone`; the panel keeps it as `Turn::Table`, never sends it as
  a message, and puts the newest in `AiRunParams::table`. The daemon
  checks a carried table's shape (`AiTable::check_carried`) before the task
  starts. A table is at most 5 000 rows, 32 columns, 500 characters a cell
  and 4 MiB serialized (`truncated` says it was cut), so an event always
  fits a frame. Nothing outlives the run in the daemon.
- **`export` creates a file without a card.** It writes the run's table, or
  the carried one, as CSV, XLSX or Markdown into a folder inside the panes,
  not reached through a link, gated as `PolicyOp::Create` and journaled as a
  creation by the reader (the run is human-only). It is safe to skip the
  click because it can only add: it never overwrites (the provider refuses
  an existing name, and `name (2)` … `name (99)` are tried), its name is one
  plain name (no separators, no leading dot, no control or bidi
  characters), it is at most 16 MiB, and undo moves it to the trash. The
  reader sees the name it wrote in the answer.
- **Formulas are text.** In CSV a cell starting with `=`, `+`, `-`, `@` or
  their fullwidth forms (after blanks or line breaks) gets a `'`; `;` and
  tab are quoted too, since a `;` locale splits there. XLSX cells are
  inline strings, never formulas, so they are written as they are (an
  amount `-120.50` stays one). Markdown escapes `|` and HTML.
- **XLSX by hand**: ~100 lines and a CRC-32, against a dependency for one
  sheet of text. A spreadsheet opens it; its test reads it back.

Three built-in skills compose the tools: `classify` (a `labels` list),
`extract-fields` (a `fields` list), `export` (a `format`, CSV by default).
An empty list makes the model ask the reader.

### Consequences

- Good: counts that are right by construction; a hostile file affects only
  its own row in `classify` (a label from the closed list); tables survive across turns with no daemon state; a file a
  spreadsheet opens, without a new dependency.
- Bad: N files are N requests (time and cost); a carried table can be
  edited by the client before `export` writes it, which only changes what
  the reader's own file says; if the table fills mid-batch, that batch's
  remaining answers are dropped after their files were sent (counted in
  the egress line); an `extract` value (at most 500 characters, inside the
  run's markers) still reaches the loop's model, as `read` content does,
  and may steer its next choice within the skill's tools.

### Not covered

- "See the N" for a table (a results tab over a fixed set of files needs a
  rule for when they change).
- An Export button in the panel: today the reader asks for it.
- A separate provider for documents: one provider per run, as ADR 0200.

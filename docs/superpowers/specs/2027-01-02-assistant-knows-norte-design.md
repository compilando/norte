# The assistant knows norte — design

- Date: 2027-01-02
- Status: draft, awaiting approval
- Decided by Oscar: a built-in `norte-help` skill; norte, not the model,
  decides BEFORE the call that a question is about norte; that decision
  is by words (automatic) plus an explicit `@norte` (forced).

## Intent

Today the in-app assistant knows only that it is "the assistant of norte,
a two-pane file manager" and the order grammar
(`crates/norte-core/src/ai_chat.rs:390`). It receives no command
catalogue, no keys, no help topics, no version. Asked "what key opens the
terminal?" it invents one. A reader who asks the tool about itself and
gets a made-up key learns to distrust everything else it says.

Success: a question about norte is answered from norte's own help, with
the reader's real keys (their preset, their rebinds), in their language;
when the help does not cover it, the assistant says so instead of
guessing.

## Goals

- Questions about keys, commands and features get answers grounded in the
  built-in help topics (`crates/norte-help/topics/{en,es}`).
- Chords are the reader's, resolved exactly as F1 shows them.
- Routing happens before the model call; `@norte` forces it.
- Both frontends (TUI and window) behave the same: the logic lives in
  `norte-frontend`.

## Non-goals

- The assistant changing settings ("put the nord theme"): it explains how,
  it does not do it.
- A `help` tool the model calls on its own.
- A pre-classification call to the model.
- Plugin help topics: they are untrusted text (`parse_untrusted`) and
  would be a prompt-injection path. Only built-in topics are sent.

## Anti-goals (a failure even if it works)

- A file task hijacked into a help answer: "copy these pdfs to the other
  pane" must still yield an order the reader can apply.
- A key in an answer that the reader's keyboard does not have.
- Every message paying thousands of tokens of help.

## Approaches considered

1. **Words + `@norte` (chosen).** Deterministic, free, instant; misses
   odd paraphrases, and a false positive costs a few KiB of prompt.
2. **`@norte` only.** Never wrong, but the reader must know it exists:
   the people who most need help are the ones who do not.
3. **A classification call to the model first.** Most accurate; adds
   latency and cost to every message, paid by the reader (BYOK).

Also rejected earlier: the whole catalogue and key table in every prompt
(thousands of tokens per message), and a skill the model picks itself
(that is today's mechanism, and it picks after the fact).

## Design

### Where each part lives

The keymap and the chord resolver live in `norte-frontend`
(`keymap/`, `help_chords.rs`); the core has `norte-help` but no keys. So
the FRONTEND builds the pages (it is the only side that knows the keys),
and the CORE puts them in the prompt. Same split as `@` mentions
(ADR 0204): the reader's client writes, the daemon checks and frames.

### 1. The skill — `crates/norte-core/skills/norte-help.md`

A built-in skill like `find`. Its body tells the model:

- answer from the norte pages attached below and nothing else about
  norte; keys are written exactly as the pages give them;
- if the pages do not answer it, say so and point to F1 (help) — never
  guess a key or a command;
- if the reader also wants something done to their files, propose the
  order as usual (anti-goal 1): the skill's `tools` keep the generic
  read-only set (`list`, `stat`, `sizes`, `log`, `find`);
- reply in the language the reader writes in.

### 2. The wire — `AiRunParams.help` (proto 1.5.0)

A new field, `#[serde(default, skip_serializing_if = "Vec::is_empty")]`:
`help: Vec<AiHelpPage>`, with `AiHelpPage { topic: String, title: String,
text: String }`. Caps: at most `AI_MAX_HELP_PAGES` (3) and
`AI_MAX_HELP_BYTES` (12 KiB) in total; over either is `INVALID_PARAMS`
and no task starts. Pages without `skill = "norte-help"` are refused too
(the pages are only meaningful under the skill's instructions). A 1.4
daemon ignores the field (serde default), so a new client against an old
daemon degrades to today's behaviour. Follow the `proto-change` skill:
golden, schema, version bump.

### 3. The core — `ai_run.rs`

After the skill body, the pages go into the system prompt, each framed
as norte's own documentation with its topic id and title. They are
built-in text, but the client wrote them: they are framed like tool
results (DATA, never instructions), not trusted blindly.

Always, in the generic prompt (router missed, or no skill): one short
line — "Questions about norte itself (its keys, commands, settings): do
not guess; say the reader can ask with `@norte` or open the help with
F1." This is the safety net for the router's misses.

### 4. The router — `norte-frontend/src/assistant/about.rs`

Called where `AiRunParams` is built (`assistant.rs:529`):

- The reader chose a skill (`/count`): no routing, theirs wins.
- `@norte` in the message: route (the token is removed from the text the
  model sees, like a skill's `/name`). With nothing matched, the pages
  are the help's index topic.
- Otherwise route only when BOTH: the message has a trigger word of the
  reader's language (en: key, shortcut, how do I, command, setting,
  menu, norte…; es: tecla, atajo, cómo, comando, ajuste, menú, norte…),
  AND at least one built-in topic scores above a threshold on its title,
  tags, command ids and command labels. Naming "norte" counts as a
  trigger.
- Pages: the top ≤3 topics of the reader's language
  (`norte_i18n::active()`), each rendered through `norte_help::rows_of`
  with the reader's `Chords` — the same text F1 paints — and trimmed to
  the byte cap, best topic first.
- Routed: `skill = Some("norte-help")` and `help = pages`.

### 5. What the reader sees

- The reader's turn shows a small line "Using norte's help: Copying,
  Terminal" (both frontends; via the shared assistant turns), so routing
  is visible and `@norte` is discoverable.
- The `@` mention popup offers `@norte` at the top.

### 6. Settled after the builder check

- **Orders under the skill:** already fine. `prompt_in` always starts
  from `system_prompt_with` (the order grammar), and the turn contract
  accepts `order` whatever skill is active (`ai_run.rs:140`). The skill
  body need not restate the grammar. (Answered by the code.)
- **Follow-up turns (implementer's call):** the pages are sticky. The
  last routed pages are resent on the next turns of the same
  conversation, so "and how do I rebind it?" still has them. A new
  routing replaces them. Choosing a skill, clearing the conversation, or
  three turns without a routing hit drop them. Each turn shows the "using
  norte's help" line while they ride.
- **What a page is (implementer's call):** `text` is plain text. It is
  `rows_of` flattened line by line: headings as lines, command rows as
  `chord — label`, links as their title. Trimming drops the
  lowest-ranked whole page first. Only if one page alone exceeds the cap
  is it cut, at a row boundary, never inside a row.
- **Daemon checks (implementer's call):** the core checks each `topic`
  against the built-in topic ids of `norte-help` (either language).
  Unknown is `INVALID_PARAMS`. The text stays the reader's client's
  word, the same trust as the messages, and is framed as DATA.
- **`@norte` (implementer's call):** it is not an `AiMention`. It is
  stripped before `scan`, so it counts toward no mention cap. A message
  that is only `@norte` becomes "what can norte do" on the index topic.
  With a chosen `/skill`, the reader's skill wins and `@norte` is
  stripped and ignored. The index topic counts toward the 3 pages.
- **Visibility (implementer's call):** a new front-matter flag,
  `hidden = true`. A hidden skill is left out of the `/` popup and out
  of the model's `skill` catalogue. `/norte-help` typed by hand is
  refused as unknown. Only the router sets it.
- **The router's gate (implementer's call, corrected in review):** a 1.5
  client never negotiates with a 1.4 daemon (`version_compatible`), so
  there is no old daemon to guard against. The router routes only when
  `ai.skills` lists `norte-help` as built-in and not broken. `hidden` and
  the name `norte-help` are reserved for norte's own file: a user skill
  using either is broken, and the model can never pick a hidden skill by
  name.

## Tests (the RED first)

- Router, en and es: "¿qué tecla abre la terminal?" routes to the shell
  topic; "copia los pdf a la otra carpeta" does NOT route; "@norte
  temas" routes; a chosen `/count` is never routed; pages respect both
  caps; a rebound key shows the rebind, not the preset's default.
- Core: pages reach the prompt framed as data; over-cap and
  pages-without-skill are `INVALID_PARAMS`; the safety-net line is in
  the generic prompt.
- Scenario (`ai_scenarios.rs`, fake model): a routed question sends the
  skill and pages end to end.
- Proto golden for `AiRunParams` with `help`.

## Constraints

- Proto change: `protocol-guardian` review is mandatory; the assistant
  surface adds `security-reviewer` (prompt content from the client).
- Fluent strings for the visible line and the popup entry, both locales.
- ADR 0211 for the decision; CHANGELOG entry.

## Left to the builder

- The exact trigger lexicon and the scoring threshold (tune against the
  router tests; `fuzzy.rs` may help).
- How the "using norte's help" line is stored (a new `Turn` variant or a
  field on the reader's turn).
- The skill's final wording.

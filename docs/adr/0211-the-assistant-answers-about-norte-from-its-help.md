# 0211 - The assistant answers about norte from its help

- Status: accepted
- Date: 2027-01-02
- Decision makers: Oscar González (a `norte-help` skill, chosen by norte
  before the model is asked; trigger words plus `@norte`), with the rest
  chosen by the implementer
- Spec: `docs/superpowers/specs/2027-01-02-assistant-knows-norte-design.md`

## Context and problem statement

The assistant's prompt said "the assistant of norte, a two-pane file
manager" and taught the order grammar. Nothing else: not the commands, not
the keys, not the help. Asked "which key opens the terminal?", the model
guessed, and a guessed key is worse than none. The help corpus already
answers these questions, and the frontend already renders it with the
reader's own keys (F1).

## Considered options

1. **Trigger words + `@norte`, decided by norte before the model** (chosen):
   deterministic, free and instant. It misses odd paraphrases, and a false
   positive costs a few KiB of prompt.
2. **`@norte` only**: never wrong, but the reader must know it exists, and
   the people who most need help are the ones who do not.
3. **A classification call to the model first**: most accurate, but it adds
   latency and cost to every message, and the reader pays (BYOK).

Also rejected: the whole catalogue and key table in every prompt (thousands
of tokens on every message), and a skill the model picks for itself (that
was already possible, and the model picks after it has decided what to say).

## Decision outcome

**Option 1.** Each side does the part only it can do:

- **The frontend writes the pages.** It alone has the keys.
  `assistant::about` scores the built-in topics against the message (titles,
  tags, command names, command labels in the reader's language). A message
  routes when a trigger word ("key", "tecla", "how", "menu"…) and a topic
  both match, or always with `@norte`, alone or in a sentence. Up to three
  pages travel in `AiRunParams.help` (proto 1.5.0), rendered as F1 renders
  them, with the reader's chords. They keep riding three quiet follow-ups,
  so "and how do I change it?" still has them. A skill the reader picks
  wins and ends them. A `help` turn shows which pages went (bridge 137).
- **The daemon checks and frames.** Pages are accepted only under
  `norte-help`, within three pages and 12 KiB (titles included), and each
  must be a built-in topic. The core puts them after the skill's
  instructions as data, with titles flattened to one line.
- **`norte-help` is hidden**, a new flag on `AiSkillInfo`. It is not in
  `/`, in Tab or in the model's catalogue, and the model cannot pick it by
  name. `hidden`, and the name itself, are reserved for the built-in file,
  so a user skill using either is broken. The router routes only when
  `ai.skills` lists `norte-help` as built in and usable. That gate replaces
  a version check: a 1.5 client never negotiates with a 1.4 daemon anyway.
- **The generic prompt** now says: never guess a key or a command about
  norte; say you are not sure, and point to `@norte` or F1.

### Consequences

- Good: the answer uses the reader's keys, in the reader's language, and
  costs nothing when the question is not about norte.
- Good: the pages are text the core checks by id and size; a client cannot
  use them to push instructions under another skill.
- Bad: a question with no trigger word and no `@norte` is not routed. The
  generic prompt's "do not guess" line is the net for that case.
- Bad: the pages are the client's rendering, so the core cannot check the
  text against the topic. Only the topic id and the size are checked. The
  text is the reader's own help, and the reader could type it anyway.

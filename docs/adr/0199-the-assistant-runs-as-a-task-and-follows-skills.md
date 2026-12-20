# 0199 - The assistant runs as a task and follows skills

- Status: accepted
- Date: 2026-12-20
- Decision makers: Oscar González (the workbench phases, "useful things"),
  with the rest chosen by the implementer
- Supersedes: the single-turn part of ADR 0186 (one question, one reply)
- Protocol: 1.1.0, unreleased, additive (`ai.run`, the `ai.events`
  notification, `ai.skills`, `TaskKind::AiRun`). Bridge: 126 → 127 (the turn
  kind `steps` with `rows`/`unfolded`/`found`, the panel's `live` and
  `skills`, the action `assistant_unfold`).
- Spec: `docs/superpowers/specs/2026-12-20-assistant-workbench-design.md` §5

## Context and problem statement

`ai.chat` was one request and one reply: the model saw what the frontend sent
and answered. Asked "how many PDFs are under here?" it could only guess from
the two listings. To answer it has to LOOK — list a folder, walk sizes, find
by name — several times, choosing each step from the last result. Recurring
questions ("what takes the most space") also deserve a written recipe the
reader can read, change and add to, not a prompt hidden in the code.

## Considered options

1. **The loop in each frontend**: the TUI and the window call the model, run
   the tools over the SDK, and call it again.
   - Good: no new method.
   - Bad: two loops to keep in step, plus a third for MCP. The tool calls
     would be the frontend's own `fs.*` calls, so the policy that the
     assistant sees only the panes' folders minus `[ai]` denials would be
     enforced in three places, or in none.
2. **The loop in the daemon, as a task** (chosen). `ai.run` answers a task
   id; the steps travel as `ai.events` notifications; the end is the task's
   terminal `task.progress`.
   - Good: one loop, one policy gate, cancel and progress through the task
     machinery every frontend already shows.
   - Bad: a new method and a notification on the wire.

## Decision

- **A run is a task** (`TaskKind::AiRun`, observation: it changes nothing,
  so it has no journal entry). Its inner loop checks the task's cancellation
  between model calls and tool calls. A frontend that goes away cancels it:
  the daemon watches the owner's connection, and the frontends cancel when
  the event feed closes early or after five minutes.
- **Events go to the owner only.** `ai.events` is sent to the connection
  that started the run, never broadcast: the steps name folders under the
  reader's panes, and another client attached to the daemon has no business
  reading them.
- **Tools are core reads**: `list`, `stat`, `sizes`, `log`, `find`, each
  under the same scope as ADR 0186 (the panes' folders, minus denied paths;
  a symlink out of scope is refused, not followed). They never read a file's
  contents.
- **`find` is `fs.search`.** Its query travels in the step
  (`AiFindQuery`), so a step that found files offers "See the N", which opens
  a results tab running that same search: the reader checks the answer
  against the files, and can re-run it.
- **Skills are recipe files**: Markdown with `+++` TOML front matter (`name`,
  `title`, `description`, `family`, `params`, `tools`, `content`). Built-ins
  are embedded; the reader's live in `<config>/skills/*.md` and override a
  built-in by name. A skill's `tools` is an allow-list the loop enforces. A
  file that cannot be used is listed as broken with its reason, never
  skipped.
- **The reader picks a skill with `/name`; the model may pick one by itself
  only if it sends no content** (`content = "none"`). A skill that would send
  file content (`content = "send"`) runs only when the reader named it.
- **Caps end the run with an answer.** After 12 tool steps the run ends with
  an answer saying it did not finish; the steps it took stay on screen. A
  `find` stops at 5 000 hits and says "at least". Pausing to ask for more needs a
  consent design and is not in this version.
- **`ai.chat` stays** for 1.0 clients. This version's frontends call only
  `ai.run`, with no fallback to `ai.chat`: a 1.1 client is refused by a 1.0
  daemon at connect (`VERSION_MISMATCH`), so that path could never run. A
  daemon that answers MethodNotFound anyway shows as an ordinary failure.
- Steps are shown, folded to one line ("3 steps · 1.2 s") that unfolds, and
  are never sent back to the model as conversation.

## Consequences

- Good: questions about the panes are answered from what the daemon found,
  and the reader sees every step it took and can open what it found.
- Good: a new recipe is a text file, not a release.
- Bad: a run costs several model calls; the round cap bounds it.
- Not covered: skills with parameters are parsed but nothing asks for them
  yet; `content = "send"` is accepted and gated but no tool sends content in
  this version.

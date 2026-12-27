# 0206 - An agent's organize is approved as a plan

- Status: accepted
- Date: 2026-12-27
- Decision makers: Oscar González (option B of #432), with the rest chosen by
  the implementer
- Amends: ADR 0122 (`fs.organize`), ADR 0071 (approvals carry detail).

## Context and problem statement

An agent that wanted to file forty invoices into folders had only `move`:
forty calls, forty policy checks, forty journal entries and, under an `ask`
rule, forty dialogs. Undo was forty steps. `fs.organize` already did the job
for a human — one gate, one batch, one undo, bound by `plan_hash` — but the
MCP bridge did not offer it, and its approval would have shown a flat list
of folders and both sides of every move, which nobody can review.

## Considered options

1. **A: `move` batches in the MCP bridge.** Groups calls client-side; the
   core still sees N operations and N approvals.
2. **B: an MCP `organize` tool over `fs.organize`, and the approval carries
   the plan.** One gate, one batch, one undo; the human reviews the tree.
3. **C: a new `fs.move_many` method.** Another mutation path, journal kind
   and undo executor for what `fs.organize` already does.

## Decision outcome

**B.**

- MCP tool `organize`: `dir` plus up to 512 `{from, to}`. `from` is a wire
  `VPath` directly inside `dir` (percent-encoding works as in every other
  tool); its name must be UTF-8, because `OrganizeMove.current` is text —
  a non-UTF-8 name is refused with a pointer to `move`. `to` is relative
  text, validated by `OrganizePlan::bind`. The bridge computes `plan_hash`
  itself: the agent is the producer, and what the hash binds is what the
  human sees.
- Protocol 1.3.0: `ApprovalDetail.organize` (`ApprovalOrganize`: redacted
  `dir`, the first 512 moves, `moves_total`, and which top-level folders
  already exist). Built lazily, only when policy asks a human: it costs a
  `stat` per top-level folder.
- Both frontends open the existing organize-tree review for it. Yes needs
  the tree read to the end, as for a plan the reader asked for; Enter does
  not approve (an agent's approval, ADR for `ApproveAgentOp`); closing
  denies. The summary line says who asks, how many moves were not sent and
  when the request expires.

- For an AGENT, the core also refuses (security review of #432): more than
  512 moves, and any move whose destination does not end in the entry's own
  name — the tree paints destinations, not sources, so a rename would be
  approved unseen; agents rename with `rename`. The destination folders are
  gated as `mkdir` as well as `move` (lexically, existing ones included), so
  a `move`-only grant does not build trees. `fs.organize` is cancellable
  while it waits on a human. In the window, the first yes on an agent's
  review only acknowledges it, and a read-only window can only deny.

### Consequences

- A 1.2.0 frontend ignores the field and shows the plain approval: the
  gate's paths, trimmed, with their total. Honest, but not reviewable as a
  tree.
- `policy.pending` keeps the same `detail`, so a frontend that reconnects
  while an organize approval is pending still gets the tree.
- The plan shown is capped at 512 moves and 128 KiB of names. The MCP
  tool's input has the same count cap; another caller of `fs.organize` can
  send more, and then `moves_total` says how many the human does not see.
- `ApprovalOrganize` carries no `plan_hash`, on purpose: a frontend must not
  be able to run the shown copy itself.

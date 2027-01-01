# 0207 - A symbolic link is absolute, and only the human creates one

- Status: accepted
- Date: 2027-01-01
- Decision makers: Oscar González (`pane.link` in the beta.8 scope), with
  the rest chosen by the implementer after the protocol and security reviews
- Amends: ADR 0004 (the journal covers every mutation).

## Context and problem statement

`pane.link` creates a symbolic link in the other pane to the entry under
the cursor. The core had no way to create one on request: the provider's
`symlink` was used only by the copy engine to preserve links. Protocol 1.4.0
adds `fs.symlink`, a Task journaled as `Created` whose undo trashes the
link. Two questions were left: what text the link holds, and who may ask
for one.

## Considered options

For the text:

1. **Relative to the link's directory** (`../docs/a.txt`), computed from
   the two `VPath`s.
2. **Absolute** in the provider's namespace (`/home/u/docs/a.txt`).

For the actor:

- **A. Any actor with `symlink` in its scope**, gated over the link and the
  target.
- **B. The human only.**

## Decision outcome

**Absolute (2), human only (B).**

A relative text is resolved by the system from the link's REAL directory.
That directory stops matching the `VPath` arithmetic as soon as a folder
above the link is itself a link. For a human this means a broken link: the
other pane sits in `~/work -> /mnt/ssd/work`. An absolute text means the
same thing wherever the link ends up.

Containment rules out A even with absolute text. The policy checks the
logical paths when the link is created. Nothing checks the link's bytes
later, and reads follow links. An agent with `symlink` and `move` in
`~/proj` could plant `proj/src/l -> ../.config/norte`, move it to
`proj/l`, and read norte's own configuration through it. Every path it
touched looked in scope. Absolute text closes that route but not the wider
`#164` family, and a door the agent did not need is not worth reasoning
about.

So:

- `Engine::symlink_as` refuses any actor but `Actor::User` with
  `PolicyDenied { rule: "out-of-scope" }`.
- `symlink` is NOT in `OpSet::all()`. `from_names` drops it like an
  unknown name, and the test that every op-kind is grantable names it as
  the one exception.
- `PolicyOp::Symlink` exists for the human's OWN rules, for example
  `ask` before linking. Its paths are `[link, target]`, in that order.
- A target on another provider is `Unsupported` and the link as its own
  target is `Loop`. Both are checked before any question is asked.
- The text is `/`-rooted. Every provider that declares `SYMLINKS` today
  is. The Windows local provider does not declare it, and a drive segment
  will need its own spelling the day it does.

The frontends ask nothing. The link takes the target's name, byte for byte,
in the other pane. It never overwrites (a taken name is `Conflict`), and
`app.undo` takes it back. A name typed by hand would bring back the
decode/re-encode problem rename has to guard against, and renaming the link
afterwards is one key away.

### Consequences

- An agent cannot create links. If one ever needs to, it takes a new ADR
  that answers the moved-link question first.
- A link moved together with its target stops pointing at it. That is the
  usual behaviour of an absolute link, and the price of this choice.
- The window refuses `pane.link` while an "edit a new file" request is
  still waiting for its task. Both are `TaskKind::Create`, and the first
  one to arrive would inherit the editor.

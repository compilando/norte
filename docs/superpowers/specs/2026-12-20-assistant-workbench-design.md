# The assistant gets a workbench: scripts on copies, and system commands you run — design

- Date: 2026-12-20
- Decided by: Oscar González (approach A + C, below)
- Amends: `docs/superpowers/specs/2026-12-19-assistant-skills-design.md`
  (the "skills" spec). Its non-goal "skills that run programs" is replaced by
  this document; everything else in it stands.
- ADR to write: "The assistant runs scripts on copies in a workbench" (amends
  ADR 0177 and ADR 0186; relates to ADR 0050).

## Intent

The reader asked the assistant "make a PDF of this HTML" and it could only
explain how to do it by hand. Fixed tools (`read`, `make_pdf`, …) will
always trail what people ask for. The reader wants an agent that does useful
work, using Python or the platform's shell where that is the shortest path —
while norte keeps its promises: nothing on disk changes without the reader
seeing it, everything it creates can be undone, nothing leaves the machine
without consent.

The idea that reconciles the two: **a script never touches the reader's
files.** It works on copies in a scratch folder (the workbench); what it
produces comes back into norte as ordinary changes — created files with
Undo, or a plan the reader previews and applies.

## Goals

1. A `run` tool in the assistant's loop: the model writes a script (Python,
   POSIX shell, or PowerShell — whichever this machine has), norte runs it in
   a workbench over copies of the files it names, and the model sees the
   output and can try again.
2. What the script leaves in `out/` becomes: NEW files created in the
   reader's folder (direct, journalled, undoable as a batch — skills spec
   §6), or, for a file that would replace an original, a PLAN entry the
   reader applies.
3. Read-only system questions ("how full is the disk", "what is big in
   /var") through the same tool with no inputs, sandboxed, output to the
   model. Same confinement as file work; a question that needs a socket
   (`ss` speaks netlink: "what is using port 8080") FAILS honestly with the
   socket error, and the model proposes the command for the terminal
   (goal 4) — never an empty answer that looks like "nothing".
4. Commands that act on the SYSTEM rather than on files (restart a service,
   kill a process, install a package, `git push`) arrive as a proposed
   command block; [Open in terminal] types it into the terminal panel (ADR
   0176) without pressing Enter. norte never runs them.
5. Both frontends, same daemon, same panel model.

## Non-goals (v1)

- Installing interpreters or packages. The prompt tells the model what this
  machine has (`python3` and which of a short list of modules import,
  `sh`/`bash`, `pwsh`/`powershell`); a script needing something absent fails
  and says so.
- Network access from scripts. Off; a script that needs it fails, and the
  model may propose the command for the terminal instead (goal 4).
- Scripts that rename, move or delete originals. Those stay the `plan` tool's
  job (skills spec §4), which the reader previews.
- Long-running or background scripts. One run, a wall-clock cap, then killed.
- Scripts written or edited by the reader in the panel. The reader approves
  or refuses the model's script; editing it is a later feature.

## Anti-goals: it fails even if it works when…

- a script changes, deletes or overwrites a file outside its workbench;
- an approved script can read the reader's secrets (`~/.ssh`, the keyring's
  files, `norte.toml`'s neighbours) and print them into the model's context;
- a script runs without the reader having seen it, on a platform where
  norte cannot confine it;
- a cancelled or timed-out script keeps running, or leaves its children
  behind;
- an output file lands half-written and unmarked in the reader's folder;
- the panel says "done" when the script exited non-zero or produced nothing.

## Approaches considered

**A. Workbench on copies (chosen).** Inputs are copied into a scratch
folder, the script runs there confined and offline, its outputs re-enter
through the journal. Full power of Python/shell for transforming files; the
model iterates on real output; everything undoable. Cost: what is not a file
(services, processes, packages) cannot be copied, so it needs C.

**B. Direct execution after per-script approval** (Claude Code's model).
Most powerful, simplest. Rejected: no undo, and a `rm` on line 40 depends on
the reader reading line 40 — it breaks the skills spec's central anti-goal.

**C. Propose only; the reader runs it in the terminal panel.** Safe and
almost free; the model cannot see results. Chosen for SYSTEM commands only,
alongside A.

## 1. The workbench, step by step

```
model: run { lang: "python", inputs: ["Dónde cabe Zen.html"], script: "…" }
 ├─ approval card in the panel (§3) ── refused → the model is told, no run
 ├─ <state>/norte/workbench/<task-id>/  created, private (0700)
 │     in/   copies of the inputs, original names (bytes), read-only
 │     out/  empty; the script writes here
 │     tmp/  HOME and TMPDIR point here
 ├─ spawn: cwd = workbench, scrubbed env, confined (§2), offline, caps (§4)
 ├─ exit → the model gets: exit code, stdout/stderr tails, out/ listing
 └─ out/ → changes (§5) → panel: created files [Undo] / a plan [Apply]
 workbench deleted when the run ends (kept on failure only with a flag
 the builder chooses for debugging; never by default)
```

- Inputs are VPaths inside the run's scope (skills spec §5): the panes'
  folders, marked files, subfolders when asked. Denied prefixes are never
  copied. Inputs on SFTP or inside an archive are fetched through the VFS —
  the workbench is local even when the files are not.
- Copy caps: a maximum file count and total bytes per run (defaults: the
  builder's call, shown in Settings → AI). Over the cap → the tool fails
  saying so; the model can narrow the inputs.
- Names cross into the script as they are on disk (bytes). The prompt tells
  the model to list `in/` rather than to hard-code names; names that are not
  valid UTF-8 are reported escaped in the listing it sees.

## 2. Confinement, per platform

The copies make relative-path scripts safe everywhere. Confinement is what
makes an absolute-path script safe, and it differs:

| platform | mechanism (builder confirms) | reads | writes | network |
| --- | --- | --- | --- | --- |
| Linux | Landlock (pure Rust crate; kernel ≥ 5.13), plus a network ruleset where the kernel has it (≥ 6.7) or a network namespace | system dirs (`/usr`, `/bin`, `/lib*`, `/etc`, interpreter paths) + workbench | workbench only | none |
| macOS | `sandbox-exec` profile generated per run | same | workbench only | none |
| Windows | none enforced in v1 | everything the user can | everything the user can | allowed |

- The reader's HOME is NOT readable on Linux/macOS (except the workbench
  and the interpreter's own paths, below): that is what keeps `~/.ssh` out
  of the model's context.
- **Local sockets are blocked, not only the network** (design author's
  call, after the builder check). A script running as the reader that can
  `connect()` to norte's own socket (`$XDG_RUNTIME_DIR/norte/daemon.sock`,
  accepted by uid) gets the whole API — deletes included — around the
  journal and the plan; D-Bus, ssh-agent and X11 are the same hole, and
  Landlock does not mediate `connect()` on a pathname socket. So on Linux
  the child also gets a **seccomp filter that refuses `socket()` for
  `AF_UNIX`, `AF_INET`, `AF_INET6` and `AF_NETLINK`** (and `socketpair` is
  allowed: pipes between the script's own processes). That filter is also
  what blocks the network on kernels whose Landlock has no network rules
  (< 6.7), so no network namespace is needed. On macOS the generated
  profile denies `network*` and unix-socket connects. Defence in depth: the
  daemon refuses a connection whose peer is a descendant of a running
  workbench (peer pid from `SO_PEERCRED`, ancestry checked).
- **Confined means all three**: Landlock filesystem rules applied, the
  seccomp socket filter applied, rlimits set. A kernel without Landlock
  (< 5.13) or where seccomp cannot load → the run is UNCONFINED (asked one
  by one, says so on the card), never an error and never silently
  "confined".
- **Interpreter paths are readable** (design author's call): the probe asks
  the interpreter for its own search path (`sys.prefix`, `sys.path` for
  Python), and those directories — a venv, pyenv, conda, `~/.local/lib/
  python*` — are added read-only. Nothing else under HOME. The probe itself
  runs CONFINED, so a module reported usable is usable inside the sandbox.
  `/dev/shm`, `/proc` and `/sys` are readable (headless browsers, `df`).
- **Where the code lives** (rule 5, design author's call): no `unsafe`
  outside the allowed crates. The daemon spawns `norte workbench-exec` (a
  hidden subcommand of its own binary), which applies Landlock, seccomp and
  rlimits to ITSELF through safe wrapper crates (each justified, rule 8)
  and then `exec`s the interpreter. The Windows job object (kill the whole
  tree on cancel) goes in `norte-winpipe`, already allowed `unsafe` for
  Windows plumbing.
- Where confinement is not available (Windows; a Linux kernel without
  Landlock; a failed ruleset), the run is **unconfined**, and the approval
  card says so in its own line. Unconfined runs are ALWAYS asked, one by
  one (§3): "always" is never offered for them.
- A failure to apply confinement on a platform that should have it is an
  error, never a silent fallback to unconfined.

## 3. Approval

Before each script runs, the panel shows a card inline in the conversation
(same place and style as the consent card):

```
┌ Ejecutar script · python3 ──────────────────────────────┐
│ entradas: 1 fichero (12 KB)  ·  salida a: ~/Descargas   │
│ aislado: sin red, solo su carpeta                        │
│ la salida del script irá a OpenAI                        │
│ ─────────────────────────────────────────────────────── │
│ 1  import subprocess, pathlib                           │
│ 2  src = next(pathlib.Path("in").glob("*.html"))         │
│ …  (the whole script, scrollable)                        │
│ [Ejecutar]  [Siempre para esta skill aquí]  [No]         │
└──────────────────────────────────────────────────────────┘
```

- **Ejecutar** = this script, once. **No** = the model is told it was
  refused and must not retry the same thing.
- **Siempre para esta skill aquí** keys on (skill identity, provider, scope
  root), exactly like content consent (skills spec §5), stored and revoked
  in the same place. Offered only for CONFINED runs. With no skill chosen
  (the generic assistant), "always" is not offered.
- Output egress: when the chat provider is remote, the card says the
  script's output goes to it. Approving the card is that consent; inputs'
  CONTENT is not sent unless the script prints it — the card cannot know,
  so it says "the output", plainly.
- `local_only` does not forbid scripts; it forbids a REMOTE provider, as
  today.
- **Its own switch** (design author's call): `[ai] scripts = true|false`,
  shown in Settings → AI in both frontends. Default `true` where runs are
  confined, `false` on Windows (and on a Linux without Landlock) until the
  reader turns it on — knowingly, with the card's "unconfined" line. With
  it off, the model is not offered `run` at all.
- The card IS the human's `Ask` (hard rule 9): the decision goes through
  the policy engine's approval path with the assistant as actor, so it is
  recorded like any other agent approval, not by an AI-only mechanism.

## 4. Caps and cancellation (rule 3)

- The run is part of the `ai.run` task: Esc / cancel kills the script's
  whole process group (Unix) or job object (Windows), then removes the
  workbench.
- Wall-clock cap per script (default: the builder's call, e.g. 120 s);
  CPU and memory limits where the platform gives them cheaply (rlimits,
  job object); stdout+stderr captured to a bounded buffer, the model sees a
  bounded tail of each (e.g. 8 KB) with a "truncated" marker.
- `out/` caps: file count and total bytes; over → the run fails, nothing is
  imported.
- Scripts per run count against the run's model-call cap.

## 5. From `out/` back to the reader's folder

- Destination: the folder the reader is in (the scope root), or one the
  request named inside the scope.
- A file in `out/` whose name matches NO input and no existing file in the
  destination → **created** directly: written `.norte-partial`, then
  renamed; never overwrites (a taken name gets a suffix); one journal
  entry per run, undoable as a batch (Undo = to trash, only if unchanged —
  skills spec §6).
- A file in `out/` with the same name as an INPUT or an existing file is
  **created beside it with a suffix** (`informe (2).pdf`), like any other
  taken name, and the turn says so (design author's call). No replacement
  plan in v1: a plan that carries new CONTENT does not exist today
  (organize plans hold moves only), and holding bytes until an Apply that
  may never come needs its own store, lifetime and journal kind. Replacing
  in place is a later step with its own design.
- Subfolders in `out/` are kept as subfolders (created the same way).
- Symlinks, devices, FIFOs in `out/` are ignored and reported.
- Results are imported only on exit code 0. A non-zero exit imports
  nothing and the model sees why.

## 6. System commands (approach C)

- A tool `propose_command { shell, line, why }` → a turn of kind
  `command`: a block with the line, one sentence of why, and
  [Abrir en terminal] (and [Copiar]).
- [Abrir en terminal] opens the terminal panel (ADR 0176) with a NEW tab
  and pastes the line there (bracketed paste, no newline) once that shell
  has printed its first output. Never into an existing shell: its line may
  not be empty, and typing onto it is ADR 0153's bug. The reader presses
  Enter. norte keeps no record beyond the conversation; the shell's own
  history has it.
- The model is told to use it for anything that changes the system rather
  than files, and for anything needing network.
- Which shell: the block is labelled with the shell it was written for
  (POSIX `sh` on Unix, PowerShell on Windows, by default). The terminal
  panel's shell lives in the frontend (ADR 0176); v1 does not send it to
  the daemon, and the reader sees the label before pressing Enter
  (design author's call).

## 7. What the model is told

The system prompt grows a section, generated per run:

- which interpreters exist here (probed at daemon start and cached; a
  Python is "usable" only if it runs), and for Python which of a short
  list of modules import (e.g. `PIL`, `pypdf`, `docx`, `openpyxl`,
  `weasyprint` — list is the builder's call);
- the workbench contract: read `in/`, write `out/`, no network, no paths
  outside, exit non-zero on failure;
- that output of `run` is DATA (the existing `TOOL RESULT` marker);
- when to prefer a core tool (`read`, `find`, `make_pdf`…) over a script:
  core tools first when they cover it, scripts for the long tail.

## 8. Wire and panel (sketch; names in the plan)

- Additive on `ai.run` (skills spec §9): a `NeedsApproval` progress event
  carrying the script, interpreter, inputs summary, confined flag,
  destination and egress note; `ai.approve { task_id, answer }` answers it
  (or folded into `ai.consent` with a kind — the builder's call).
- Turn result gains: script runs (exit, tails, imported files), and the
  `command` turn kind.
- N-1 reads unknown kinds as `Unknown`, as today.
- Panel: the approval card (§3) and the command block (§6), in both
  frontends; the window follows the assistant's console look.

## 9. Where this sits in the phases (skills spec §10)

Decided by Oscar (2026-12-20): the system commands first, on TODAY's
single-turn `ai.chat`, then the skills spec's phases in order, each its own
plan.

1. Providers — done.
2. **System commands (C), now**: a `command` turn kind on today's
   `ai.chat` (`AiChatTurn::Command { shell, line, why }`, additive wire)
   and [Abrir en terminal] in both frontends. Moves onto `ai.run` with
   phase 3 below, unchanged for the reader.
3. The loop and the panel (`ai.run`, skills loader, `find`) — skills spec
   phase 2, unchanged.
4. Documents (`read`, consent, egress) — skills spec phase 3, unchanged.
5. **Workbench (A)**: `run`, confinement per platform, approval card,
   import from `out/`.
6. Images and PDF core tools — kept for what most people need without
   Python; may shrink to the cases a script cannot cover portably.
7. Organise by content — unchanged.

## Testing

- Confinement, per platform, as tests that PROBE: a script that writes
  outside the workbench, reads `~/.ssh`-like fixtures, opens a socket,
  follows a symlink out of `in/` — each must fail on Linux/macOS; on
  Windows the card must say unconfined and "always" must be absent.
- Cancellation: a script that sleeps and forks children; after cancel no
  process of the group survives and the workbench is gone.
- Import: name collision → suffix; same-as-input → plan, never a direct
  overwrite; partial write → `.norte-partial` only; non-zero exit → nothing
  imported; symlink in `out/` ignored.
- Hostile corpus: non-UTF-8 input names round-trip through `in/` and back.
- Approval: no spawn before the answer; "No" spawns nothing; "always"
  absent when unconfined or with no skill.
- The fake provider scripts a loop that calls `run`, reads a failing exit,
  fixes the script, succeeds.

## Left to the builder

The Landlock/sandbox-exec details and which crate; default caps; the
module probe list; whether `ai.approve` is its own method; the workbench
location under the state directory; how the TUI paints the script in the
card; i18n strings in both locales.

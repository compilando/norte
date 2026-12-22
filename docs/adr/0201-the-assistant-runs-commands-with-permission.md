# 0201 - The assistant runs commands, with the reader's permission

- Status: accepted
- Date: 2026-12-21
- Decision makers: Oscar González (approach C, output to the model,
  permission as Claude Code, `bwrap` when present), with the rest chosen by
  the implementer
- Supersedes, in part: ADR 0198's "norte never runs the command". Its tab
  stays, for interactive commands and for `ai.chat`.
- Protocol: 1.1.0, unreleased, additive (`AiRunAsk::Command`,
  `AiRunEvent::CommandStarted`/`Output`/`CommandDone`/`Handover`,
  `AiAnswerParams.note`, `AiConsentKind`, `TaskKind::AiCommand`).
- Spec: `docs/superpowers/specs/2026-12-21-assistant-runs-commands-design.md`

## Context and problem statement

Under ADR 0198 the assistant proposes a shell line and the reader pastes it
into a terminal tab. The reader wants it to work like Claude Code: the
assistant runs the command, reads what it printed and goes on. That is the
first time norte lets an agent start a process on the reader's machine, which
hard rule 9 forbids unless something says otherwise.

## Considered options

Where an approved command runs (spec §3):

1. **A: the daemon runs it as a task.** Cancellable, timed, output captured
   exactly. Interactive commands cannot work.
2. **B: the terminal tab's pty runs it and norte scrapes the output.** The
   reader sees it live and `sudo` works, but capturing a pty (prompts,
   colour, pagers, a different shell each time) and knowing when it ended is
   fragile.
3. **C: A, and what needs a terminal goes to the tab as ADR 0198 does.**

## Decision outcome

Under C, what needs a terminal opens a new tab in the run's folder, with the
reader's default shell (as Apply on a command turn), at most three per run:
past that the model is told to give the reader the lines instead.

**C.** A `run` tool in `ai.run` (spec §4.1). Each part of the line, split as
a shell splits it, is judged into one class (spec §4.2):

- **Dangerous** (`rm`, `sudo`, `dd`, a write redirect, …): asks every time.
  So does anything whose program the lists cannot be sure of: a program
  named by path (`/bin/rm`), one steered by what comes before it (a
  `VAR=value`, a wrapper's option such as `env -S` or `exec -a`, `nohup`,
  `git -c`), a launcher that runs a program named in its arguments
  (`setsid`, `flock`, `busybox`, `systemd-run`, `tmux`, `npx`, `at`,
  `ssh host cmd`, …), a builtin that changes what or where the next parts
  run (`cd`, `pushd`, `export`, `set`, `alias`, `trap`, …: a later part
  would run elsewhere than it was judged), a name the shell expands (`$X`,
  `*`, `~x`), a job sent to the background with `&` (it would outlive the
  run, its cancel and its task), and a forced `git push +ref`. Flags match
  inside clusters (`-fR` has `-R`).
- **Metadata** (`ls`, `du`, `stat`, …, only over the panes' folders): runs
  without asking; its output is what `list` would have sent anyway. Its
  options are an ALLOWLIST per program (`lists::METADATA_FLAGS`, `find` has
  its own): an option that reads a list of files (`--files0-from`), writes
  one (`tree -o`) or sets something (`date -s`) is not in it, and the line
  asks; so does a glob that may expand to a name starting with `-` (`du *`
  and a file called `--files0-from=F`) unless `--` comes before it. Not
  metadata: `file`, which prints the titles and comments a document
  carries (content), and `git status`, which runs a repository's own
  `core.fsmonitor` (other). No metadata on Windows (the lexer is POSIX's,
  not PowerShell's), and none without a sandbox when a closed folder lies
  inside a pane (`ls -R` would walk into it).
- **Content** (`cat`, `grep`, interpreters, …): asks every time.
- **Other**: asks, and offers "always for `<program>` in this folder" — not
  on Windows, for the same reason as above. "Always" for a program that
  overwrites by design (`img2pdf -o`, `curl -o`, `tar -x`) covers its
  overwrites in that folder too: the card names the programs, and that is
  what the reader grants.

**Why content never offers "always".** A standing yes for `cat` in a folder
would let file content leave without the per-run consent `read` needs
(ADR 0200), through the side door. Dangerous never offers it for the obvious
reason. The core checks this twice: `answer` refuses "always" where the card
did not offer it, and `ai_command` grants only when it did.

**Without a sandbox, the check for closed folders is textual, not a
barrier.** On Linux with `bwrap` (taken only from a root-owned path, never
from `PATH`) the command sees the machine read-only, a private `/tmp`, its
folder writable, and, built after the reader answers so it sees what exists
then:

- every closed folder (the `[ai]` denied paths, norte's config and state)
  under an empty tmpfs, and every closed file read as `/dev/null`;
- the reader's session hidden: `$XDG_RUNTIME_DIR`, `/run/user`, `/run/dbus`
  (norte's own daemon socket, D-Bus and through it the keyring, the gpg and
  ssh agents), and its own IPC namespace;
- read-only again inside a writable folder, so a command cannot plant code
  that a later one, or the reader's shell, runs: the `PATH` folders; when
  the folder is the home or above it, the home itself, with only its plain
  entries (not dot, not links) writable again, so no startup file can be
  CREATED (`~/.zshenv`) either; and when the folder is inside a dot folder
  of the home (`~/.config`, which a grant given at `~` covers), all of it.

What it does not hide: abstract Unix sockets (X11's among them), which need
a network namespace, and that would take the network the reader may have
asked for. Elsewhere norte refuses a line that names a closed folder as
written, absolute or under `~`; `cd ..; cd x` walks past it. The card says
"not isolated" so the reader knows which of the two they are approving.

The command is a task of its own (`TaskKind::AiCommand`, the daemon's
`task.list`/`task.cancel`), stopped with the run; the run's clock stops while
it runs, bounded by the command's own ten-minute ceiling. The clock
(`norte_client::ai_clock::RunClock`, shared by the daemon and both panels)
knows WHY it stopped: an answer resumes a question only, since the command a
"yes" let start may already be running when the answer is seen.
`CommandStarted` goes out when the command runs, not when it is queued: time
in the queue counts on the run's clock, never against the command's own. Each one is
journaled `Irreversible` with the line and sandbox as its reference BEFORE
it starts, so a cancelled run or a client gone mid-command still leaves the
entry. Its output counts in the run's egress unless every part was
metadata. It runs under `/bin/sh` by path, and its environment is an
allowlist (`PATH`, `HOME`, the locale, `TERM`, …; Windows' basics): a
denylist of secret-looking names always misses one, and the session's
socket variables are ways out. A kept value with a password in a URL goes
too.

**Rule 9 exception.** An assistant may run a process on the reader's
machine, and only through this path: judged, asked as above, journaled, and
cancellable. Nothing else an agent does touches the filesystem directly.

### Consequences

- Good: the assistant can finish a job ("join these PDFs") instead of
  handing the reader homework, and the reader sees each line byte for byte
  before it runs.
- Good: grants are narrow (program, provider, folder) and revocable in
  Settings, next to the content grants.
- Bad: without `bwrap` (Windows, macOS, a Linux without it) a command the
  reader approved can reach anything the reader can. The card says so.
- Bad: the classification lists are norte's guess; a program missing from
  them is "other", which asks, so a gap costs a question, not a silent run.
  The lists only ever err toward asking: metadata is an allowlist of
  programs AND options, and what the lexer cannot read is dangerous.
- Bad: "always" for a program is a grant for every argument it takes in
  that folder, overwrites included. Narrow, revocable, and named on the
  card, but not a judgement of each future line.

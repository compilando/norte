# 0198 - The assistant proposes system commands; the reader runs them in a new tab

- Status: accepted; partly superseded by ADR 0201 (in `ai.run` the assistant
  runs the command; the tab stays for interactive ones and for `ai.chat`)
- Date: 2026-12-20
- Decision makers: Oscar González ("commands now", first of the workbench
  phases), with the rest chosen by the implementer
- Amends: ADR 0186 (the assistant writes orders a human applies)
- Protocol: 1.1.0, unreleased, additive (`AiChatTurn::Command`). Bridge:
  124 → 126 (the turn kind `command` and its `shell`; the action
  `assistant_copy`).
- Spec: `docs/superpowers/specs/2026-12-20-assistant-workbench-design.md` §6

## Context and problem statement

The assistant could only write `:` orders over the two panes, or prose.
Asked to restart the sound server, kill a process or install a package, it
could only explain how. Those tasks change the SYSTEM, not files in the panes,
and no order can express them. Running them for the reader would hand a
model, which may have been steered by a file name it read, a shell with the
reader's permissions.

## Considered options

1. **norte runs the command**, after a confirmation.
   - Good: one keystroke.
   - Bad: a confirmation dialog is the thing people click through. The
     command runs as the reader, outside the journal, with no undo. Rule 9
     in spirit: the agent acts on the machine.
2. **Copy to the clipboard only.**
   - Good: nothing typed anywhere.
   - Bad: the reader has to open a terminal, find the right folder and
     paste. The panel is right there.
3. **Type it into the terminal panel's active shell, without Enter.**
   - Bad: that shell's line may hold half a command. Typing onto it
     concatenates, which is ADR 0153's bug (`rm -rf tmpdir __norte_cd …`).
4. **A NEW tab of the terminal panel with the line typed, not run**
   (chosen). Copy is there too: a button in the window, `ctrl+y` in the
   terminal's panel.

## Decision

- The model may reply with kind `command`: one line, and why. The core
  refuses, and sends back to the model once, any line that is empty, longer
  than 1000 characters, multi-line, or holding any control character. The
  shell label (`sh`, `powershell`) comes from the daemon's OS, not the model.
- Apply on a command turn (its button, or Enter on an empty input) opens a
  new tab of the terminal panel from the default shell profile. The tab starts
  in the focused folder when it is local, else in the home folder: a system
  command does not need the pane's folder.
- The line is typed only once that shell turns bracketed paste on
  (`CSI ?2004h`). That is how bash ≥ 5.1, zsh and fish say their line editor
  is reading. It goes inside a bracketed paste, so nothing in it acts, and no
  Enter follows. The frontends check the same character rule again before
  opening the tab.
- The paste is for that fresh prompt and nothing else. It is dropped when the
  reader types into the tab first, or when the screen goes to the alternate
  buffer (an rc file's `exec tmux attach`, an editor): otherwise the next
  program to turn bracketed paste on — `ssh`, a REPL, an existing tmux pane —
  would receive it.
- The tab comes forward but the keyboard stays where it was, usually the
  assistant. Apply is the same Enter that applies an order; a second or held
  Enter reaching the new shell would submit the line before anyone read it.
- "Clean" means what is shown is what is typed: besides control characters,
  the line may not hold bidi overrides, invisibles, joiners or non-ASCII
  spaces. Look-alike letters (a Cyrillic `і` in a domain) pass, because a
  path may be `~/Música`; each character outside ASCII is marked where the
  line is shown, and the turn says so. The reader is the check there.
- A command is never word-wrapped where it is shown: the terminal cuts it by
  cells and marks the cut with `↩`, the window scrolls it sideways. A wrap at
  a space hid whether the space was there (`rm -rf ~ /x` against
  `rm -rf ~/x`).
- Copy goes through each frontend's own clipboard path (helpers, then OSC 52
  in the terminal; the host's native effect in the window), which says
  whether it worked.
- norte keeps no record of the command beyond the conversation and never logs
  it.

## Consequences

- Good: the reader sees the exact line at a prompt and presses Enter, or
  edits it, or closes the tab. Nothing runs that the reader did not submit.
- Good: no new preset binding. The empty Enter that applies an order applies
  a command too, and `ctrl+y` is the panel's own key, like its Enter and Esc,
  so the seven presets are unchanged.
- Bad: a shell without a line editor that announces bracketed paste (`dash`,
  `cmd`, possibly PowerShell) never gets the line typed, nor does one whose
  rc starts a full-screen program. The conversation still shows it, and Copy
  takes it.
- Bad: one more keystroke than an order: the reader moves to the tab before
  pressing Enter there.
- Bad: over a remote pane the tab opens in the home folder, which is not
  where the reader is looking. The prompt shows where it is.

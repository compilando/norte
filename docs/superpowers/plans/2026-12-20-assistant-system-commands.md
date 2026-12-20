# Assistant system commands Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The assistant can answer with a system command (restart a service, kill a process, install a package) that the reader opens in a NEW terminal-panel tab, already typed and not run, in the TUI and in the window.

**Architecture:** A third kind of assistant turn, `command`, beside `order` and `answer`, on today's single-turn `ai.chat`. The core vets the line, and the shared conversation model (`norte-frontend::assistant`) holds it. Apply on a command turn starts a fresh shell tab and pastes the line once that shell has printed something. The shared terminal model (`norte-frontend::terminals`) does the paste, so both frontends get it from one implementation. It never types into an existing shell (ADR 0153) and never sends a newline.

**Tech Stack:** Rust (norte-proto, norte-core, norte-frontend, norte-tui, norte-ui-host), TypeScript renderer (norte-gui-tauri/ui), Fluent.

**Spec:** `docs/superpowers/specs/2026-12-20-assistant-workbench-design.md` §6 and §9 step 2; context in `docs/superpowers/specs/2026-12-19-assistant-skills-design.md`.

## Global Constraints

- Wire is additive and folded into the unreleased protocol 1.1.0, with no bump. A 1.0 client reads the new kind as `AiChatTurn::Unknown` and already says "needs a newer norte".
- Bridge `BRIDGE_VERSION` goes from 124 to 125, in BOTH `crates/norte-ui-host/src/bridge.rs` and `crates/norte-gui-tauri/ui/src/types.ts`, with the envelope golden updated.
- norte never runs the command. Nothing it writes to a pty contains `\r`, `\n` or any other control byte. The line goes inside a bracketed paste (`ESC[200~` … `ESC[201~`).
- Never type into an existing shell (ADR 0153). Always use a NEW terminal-panel entry.
- The line is shown labelled with the shell it was written for: `sh` on Unix, `powershell` on Windows. The core picks the label from the OS; the model does not choose it.
- No new key binding. Enter on an empty input applies the newest actionable turn, as it does today for orders, so the seven presets are untouched.
- Every user-visible string goes in both `en.ftl` and `es.ftl`.
- Tests go through `just t <crate>`, never `cargo test`. `gui-ci` runs before pushing `main`.

## Review Focus

1. A model line carrying `\n`, `\r`, ESC, DEL or any C0/C1 control must be REFUSED by the core like a bad order, and refused again by the paste (defence in depth). An ESC would let the line end the bracketed paste early; a newline would run it. Tests are in Task 2 and Task 3.
2. Focused pane on SFTP or inside an archive: no local folder to start the shell in. The new tab starts in the reader's home directory, never fails silently, and never uses a path from the remote. Tests are in Task 4 and Task 5.
3. A layout that cannot hold a terminal panel: Apply says `cmd-not-here` and does nothing else. Tests are in Task 4 and Task 5.
4. A shell that exits before printing anything: the queued paste is dropped and never written to a dead pty. Test is in Task 3.
5. A command turn dropped by the 200-turn cap: Apply by number finds nothing and does not run its neighbour. Test is in Task 3.

---

### Task 1: Protocol — `AiChatTurn::Command`

**Files:**
- Modify: `crates/norte-proto/src/methods.rs` (enum `AiChatTurn` around line 3777; the 1.1.0 paragraph around line 1485)
- Modify: `crates/norte-proto/tests/golden_types.rs`, `crates/norte-proto/tests/golden/types/*.json` (whichever file holds the `AiChatTurn`/`AiChatResult` cases; find it with `rg -l ai_chat crates/norte-proto/tests/golden/types`)
- Regenerate: `docs/schema/proto.schema.json`

**Interfaces:**
- Produces:
  `AiChatTurn::Command { shell: String, line: String, why: String }`, serde kind `"command"`.

- [ ] **Step 1:** Add the variant before `Unknown`. Its rustdoc says:
  - it is a system command the reader runs themselves;
  - norte never runs it;
  - `line` is one line with no control characters;
  - `shell` is `"sh"` or `"powershell"`;
  - it was added in 1.1.0, and a 1.0 client reads it as `Unknown`.
- [ ] **Step 2:** Add a golden case `"ai_chat_command"`:
  `AiChatResult { turn: AiChatTurn::Command { shell: "sh".into(), line: "systemctl --user restart pipewire".into(), why: "Restarts the sound server.".into() } }`.
  Add the matching fixture.
- [ ] **Step 3:** Extend the 1.1.0 paragraph with one sentence naming `AiChatTurn::Command`.
- [ ] **Step 4:** Run `NORTE_UPDATE_SCHEMA=1 just t norte-proto`, then `cargo test -p norte-proto --doc`. Expected: green, and the schema diff shows only the new variant.
- [ ] **Step 5:** Commit `feat(proto): AiChatTurn::Command, a system command the reader runs (1.1.0)`.

### Task 2: Core — the model may propose a command; the core vets it

**Files:**
- Modify: `crates/norte-core/src/ai_chat.rs`:
  - `contract()` enum `kind` gains `"command"`;
  - `system_prompt`;
  - `Reply`, `parse_reply` and the turn loop around line 380.

**Interfaces:**
- Consumes: Task 1.
- Produces:
  - `pub fn vet_command(line: &str) -> Result<(), CommandRefused>`. `CommandRefused` is a `thiserror` enum with variants `Empty`, `TooLong` (over 1000 chars), `ControlChar` and `MultiLine`.
  - `fn shell_label() -> &'static str`: `"powershell"` under `cfg(windows)`, `"sh"` otherwise.

- [ ] **Step 1: Write the failing tests** in `ai_chat.rs`'s test module:
  ```rust
  #[test]
  fn a_command_reply_parses_and_is_vetted() {
      let r = parse_reply(r#"{"kind":"command","text":"df -h","note":"Disk use.","tool":"","path":"","n":0}"#, &here()).unwrap();
      assert!(matches!(r, Reply::Command { ref line, ref why } if line == "df -h" && why == "Disk use."));
      assert!(vet_command("df -h").is_ok());
      for bad in ["", "rm x\nreboot", "a\rb", "a\u{1b}[201~b", "a\u{7f}", "a\u{9b}b"] {
          assert!(vet_command(bad).is_err(), "{bad:?}");
      }
      assert!(vet_command(&"x".repeat(1001)).is_err());
  }
  ```
  Add a loop test with the fake provider:
  - a reply `command` with `"a\nb"` makes the core refuse it once;
  - the model then sends a clean `command`;
  - the result is `AiChatTurn::Command { shell: shell_label(), line, why }`.

  Model it on the existing order-refusal test, which uses `vetted_out`.
- [ ] **Step 2:** Run `just t norte-core`. Expected: FAIL, because `Reply::Command` does not exist.
- [ ] **Step 3: Implement.**
  - `Reply::Command { line, why }` is parsed from `text`/`note`.
  - The loop arm mirrors `Reply::Order`:
    - vet the line;
    - on the first refusal, push `refused: <reason>` and continue;
    - on the second refusal, return an `Answer` saying the command was refused.
  - In `system_prompt`, after the order grammar, add one paragraph:
    - for anything that changes the SYSTEM rather than files in the panes, or needs the network, reply with kind `command`;
    - `text` is ONE line for `{shell}`, and `note` is one sentence of why;
    - the reader runs it in a terminal, and norte never does;
    - never chain with newlines; use `&&` or `;`.
  - Interpolate `{shell}` from `shell_label()`.
- [ ] **Step 4:** Run `just t norte-core`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(ai): the assistant may propose a system command, vetted to one clean line`.

### Task 3: Shared model — the command turn and the paste into a fresh shell

**Files:**
- Modify: `crates/norte-frontend/src/assistant.rs`: `Turn`, `land`, history building around line 150, `order_at`/`order_numbered`/`selected_order`.
- Modify: `crates/norte-frontend/src/terminals.rs`: `TerminalShell` trait and `Terminals`.
- Modify: `crates/norte-i18n/i18n/{en,es}.ftl`.

**Interfaces:**
- Consumes: Task 1.
- Produces:
  - `Turn::Command { shell: String, line: String, why: String }`.
  - `pub enum Actionable<'a> { Order(&'a str), Command(&'a str) }`.
  - `Assistant::actionable_at(i) -> Option<Actionable<'_>>`, `actionable_numbered(abs) -> Option<Actionable<'_>>` and `selected_actionable() -> Option<Actionable<'_>>`. These replace the three `order_*` methods; update their callers in Tasks 4 and 5.
  - `TerminalShell::write(&mut self, bytes: &[u8])`, a new trait method. Both `Pty` newtypes implement it with `self.0.write(bytes)`.
  - `Terminals::queue_paste(&mut self, id: InstanceId, line: &str) -> bool`. It returns `false` and queues nothing when the line has a control char.
  - Inside the existing pump path, the first pump of that instance that reports output writes `ESC[200~` + line + `ESC[201~` exactly once.
  - An instance that has exited drops its queued paste.
  - i18n:
    - `assistant-open-terminal` = `Open in terminal` / `Abrir en terminal`;
    - `assistant-command-for` = `for { $shell }` / `para { $shell }`.

- [ ] **Step 1: Write the failing tests.**
  In `assistant.rs`:
  - `a_command_turn_is_actionable_and_goes_back_as_its_line`. Land a `Command`, then:
    - `selected_actionable() == Some(Actionable::Command("df -h"))`;
    - the next `submit`'s history ends with an assistant message `"df -h"`;
    - after the cap drops it, `actionable_numbered(old)` is `None`.

  In `terminals.rs`, use a fake `TerminalShell` that records writes and is scripted to report output on its second pump:
  - `a_paste_waits_for_the_first_output_and_never_carries_a_newline`. After the first pump, nothing is written. After the second, the written bytes equal `b"\x1b[200~df -h\x1b[201~"`. A third pump writes nothing more.
  - `queue_paste("a\nb")` returns `false`, and nothing is ever written.
  - `an_exited_shell_drops_its_paste`.
- [ ] **Step 2:** Run `just t norte-frontend`. Expected: FAIL to compile, because the new names are missing.
- [ ] **Step 3: Implement.** `queue_paste` uses the same control-char rule as the core's `vet_command`. Duplicate it: this crate must not depend on norte-core. Leave a one-line comment pointing at the core.
- [ ] **Step 4:** Run `just t norte-frontend`, then `just t norte-i18n`. Expected: PASS, with locale parity green.
- [ ] **Step 5:** Commit `feat(assistant): command turns in the shared model; a paste waits for the shell's first output`.

### Task 4: TUI — paint the command, Apply opens it in a new tab

**Files:**
- Modify: `crates/norte-tui/src/ui/assistant_panel.rs`. The `Turn::Order` arm around line 120 shows how to paint.
- Modify: `crates/norte-tui/src/assistant.rs`. `apply` around line 125 matches on `selected_actionable()`.
- Modify: `crates/norte-tui/src/termpanel.rs`. Add `pub fn start_pasted(app, line) -> Result<(), String>`, modelled on `start_order`:
  - open the panel if closed;
  - start the default profile;
  - cwd = `gestures::shell_cwd(app)`, falling back to the home directory when that errs because the pane is remote;
  - `queue_paste`;
  - rename the entry with the `assistant-open-terminal` label.

**Interfaces:**
- Consumes: Task 3 (`Actionable`, `queue_paste`).

- [ ] **Step 1: Write the failing tests.**
  - The render test `a_command_turn_shows_its_line_shell_and_why`: the painted lines contain the line, `for sh`, and the why. Follow the existing assistant_panel render tests.
  - The test `apply_on_a_command_opens_a_new_terminal_entry`: the number of terminal entries goes up by one and the new one has a queued paste. If no TUI test harness can start a pty, use the same seam `start_order`'s tests use. Find it with `rg -n start_order crates/norte-tui`.
  - A remote focused pane gives a home-directory cwd.
  - A layout with no room gives `cmd-not-here`.
- [ ] **Step 2:** Run `just t norte-tui`. Expected: FAIL.
- [ ] **Step 3: Implement.** Map `Actionable::Order` to today's path and `Actionable::Command` to `termpanel::start_pasted`. Put any error in `app.message`.
- [ ] **Step 4:** Run `just t norte-tui`. Expected: PASS. Then check by hand:
  ```
  just repro-tui empty
  just repro-keys …
  ```
  Use the fake provider, or a real one if configured. The new tab must show the line at the prompt and must not run it. Check this in bash, zsh and fish.
- [ ] **Step 5:** Commit `feat(tui): a command turn opens in a new terminal tab, typed and not run`.

### Task 5: Window — bridge 125, the command block, Apply and Copy

**Files:**
- Modify: `crates/norte-ui-host/src/dto.rs`. `AssistantTurnView` (around line 519) gains `pub shell: String`, empty unless `kind == "command"`.
- Modify: `crates/norte-ui-host/src/controller/assistant.rs`:
  - the view mapping around line 26;
  - the `AssistantApply` arm around line 144 matches `actionable_numbered`.
- Modify: `crates/norte-ui-host/src/controller/termpanel.rs`. Add `start_pasted(&mut self, line, backend, mailbox)`, mirroring the TUI's: a new entry via the existing `spawn_instance`/`start_user_terminal` path, then `terminals.queue_paste`.
- Modify: `crates/norte-ui-host/src/bridge.rs` and `crates/norte-gui-tauri/ui/src/types.ts`. `BRIDGE_VERSION` becomes 125, with a changelog line in `bridge.rs`'s version history.
- Modify: `crates/norte-gui-tauri/ui/src/render/assistant.ts`:
  - `lastOrder` becomes `lastActionable` and includes `"command"`;
  - a command block shows the line, `for <shell>`, the why, [↵ Abrir en terminal] (→ `assistant_apply`) and [Copiar] (`navigator.clipboard.writeText(line)`).
  - The hint's Apply label follows the newest actionable kind.
- Modify: `crates/norte-gui-tauri/ui/tests/assistant.test.ts`.

**Interfaces:**
- Consumes: Tasks 3 and 4. Same rules as the TUI for the cwd fallback and for `cmd-not-here`.

- [ ] **Step 1: Write the failing tests.**
  - ui-host controller test `applying_a_command_turn_starts_a_terminal_entry_with_the_paste`, next to the existing assistant tests. Find them with `rg -ln AssistantApply crates/norte-ui-host/tests`.
  - vitest:
    - a command turn paints the line, the shell and two buttons;
    - Apply sends `{action:"assistant_apply", slot_id, turn}`;
    - an empty Enter applies the newest command;
    - Copy calls the clipboard with the line.
- [ ] **Step 2:** Run `just t norte-ui-host` and `npx vitest run tests/assistant.test.ts` in `crates/norte-gui-tauri/ui`. Expected: FAIL.
- [ ] **Step 3: Implement.** Then bless the bridge goldens with `NORTE_BLESS=1 just t norte-ui-host`.
- [ ] **Step 4:** Run `just t norte-ui-host` and `just gui-ci`. Expected: PASS.
- [ ] **Step 5:** Commit `feat(gui): the assistant's command block — open in a new terminal tab, or copy (bridge 125)`.

### Task 6: Docs, reviews, close

**Files:**
- Create: an ADR via `/adr`, "The assistant proposes system commands; the reader runs them in a new terminal tab". It amends ADR 0186, cites ADR 0153 for "new tab, never type into an existing shell", and cites the workbench spec.
- Modify: the assistant help topic in both locales (`rg -l "assistant" crates/norte-help`): one paragraph on command turns.
- Modify: `CHANGELOG.md` `[Unreleased]` → Added.

- [ ] **Step 1:** Write the ADR, the help text and the CHANGELOG entry.
- [ ] **Step 2:** Dispatch `protocol-guardian` (Task 1 and the bridge) and `security-reviewer` (the paste into a pty: control-char rule, bracketed paste, first-output timing, new tab only) in parallel. Give them the commit range and these questions:
  - Can any byte reach the pty that ends the paste or submits the line?
  - Can the paste land in a shell other than the new tab?
- [ ] **Step 3:** Apply BLOCKER and MAJOR findings, each test-first. List the skipped MINORs with the reason.
- [ ] **Step 4:** Run `cargo test --workspace --exclude norte-gui-tauri --doc`, then `just c`. Merge to `main`, then push `main` (the hook is the gate). Then run `just link` and `just link-gui`.
- [ ] **Step 5:** Update the memory note `asistente-full-ia-skills.md` with what shipped and what is next (skills spec phase 2).

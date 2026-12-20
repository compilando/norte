# 0194 - AI providers are configured in Settings and the daemon keeps the keys

- Status: accepted
- Date: 2026-12-19
- Decision makers: Oscar González (cloud and local providers, bring your own
  key; the pure-Rust keyring), with the rest chosen by the implementer
- Protocol: 1.0.0 → 1.1.0, additive — five human-only methods
  (`ai.status`, `ai.provider_test`, `ai.secret_set`, `ai.secret_forget`,
  `ai.reload`). The same unreleased 1.1.0 also carries `fs.list { sized }`
  (every entry's size and date, for sorting by them), unrelated to AI,
  and `Error::ProviderRejected { status, message }`: a provider's 4xx
  with its own sanitized words — the one error whose text travels inside
  the taxonomy, bounded and for display only.
  Bridge: 122 → 123 (`SettingsSectionView::Ai`, `SettingsView.ai_dialog`,
  the `ai_dialog` action).
- Spec: `docs/superpowers/specs/2026-12-19-assistant-skills-design.md`,
  §2 and phase 1 of §10.

## Context and problem statement

Until now an AI provider existed only as hand-written TOML: a table in
`norte.toml`, a key exported in the environment or put by hand in the
keyring under `ai:<name>`, and a restart. Nothing told the reader whether
the key worked, which models the endpoint served, or whether the model
could read a PDF. The assistant's own help said "edit your config", which
is the help of a program that has no settings.

The "full AI" assistant needs, before any skill runs, that a reader can add
a cloud provider and a local one, paste a key once, see it work, and pick
which provider does what. Three questions decide the shape: who writes the
key, who writes the rest, and how the running daemon learns of the change.

## Considered options

1. **The frontend writes the keyring.** Each frontend links `keyring` and
   stores the key itself; the daemon reads it as today.
   - Good: no new wire method carries a key.
   - Bad: three writers of one secret (TUI, window, CLI), each with its own
     headless fallback; a remote frontend would write the keyring of the
     wrong machine; the window's webview process holding secrets is the
     surface rule 10 exists to keep small.
2. **The key goes in `norte.toml`.**
   - Good: one file, trivially portable.
   - Bad: violates rule 10 outright. Rejected without further weighing.
3. **The daemon owns the keys** (chosen). A key crosses the socket once,
   in `ai.secret_set`, and is stored by the daemon in the system keyring
   (`ai:<name>`), falling back to `secrets.age` where there is no keyring.
   Everything else stays in `norte.toml`, written by the frontend with
   `norte_config` as every other setting is; then `ai.reload` makes the
   daemon re-read `[ai]` without a restart.
   - Good: one writer of secrets, on the machine that uses them; the same
     path for every frontend, remote included; the config stays the single
     source of truth for what is not secret.
   - Bad: a key travels the socket (local, peer-checked, never logged);
     a change is three calls that must happen in order.

## Decision

Option 3.

- **Human only.** Every `ai.*` settings method refuses an agent or plugin
  actor with `PolicyDenied`: configuring where content may be sent is the
  reader's decision, like `connection.provide_secret`.
- **`[ai]` is written to the user layer, whatever profile is set.** The
  daemon loads `[ai]` without the profile layer, so a provider saved into a
  profile would be "saved" and never loaded. An edit writes the provider's
  fields, not the whole table: overrides the status cannot show
  (`documents`, `vision`) survive unless the dialog changed them.
- **Order of a change: key, then file, then reload.** A config never names
  a provider whose key the keyring refused. A change is never aborted once
  started (both frontends); only a test is.
- **Test is a result, not an error.** `ai.provider_test` lists the
  endpoint's real models or says why not (`auth`, `network`, `timeout`,
  `not_found`, …), within 10 s, and is withdrawn when the dialog closes.
  It uses the stored key only when name, kind and address match the loaded
  provider; otherwise it runs with the typed key or none, so a test cannot
  be aimed at another host to learn a stored key. It is allowed under
  `local_only`: it sends a key and a model-list request, never content.
- **Roles.** `[ai] chat_provider`, `document_provider` and
  `embed_provider` name the provider for the assistant, for reading
  documents and for semantic search. Unset, `chat_provider` falls back to
  the older `rename_provider` (kept as a legacy alias, and still what the
  rename operation reads), then to the only provider; `document_provider`
  falls back to the chat one; `embed_provider` has no fallback — no
  embeddings. Removing a provider unsets every role naming it, and
  `rename_provider` always.
- **What a model reads.** Each provider has `documents` and `vision`
  (unset = what its kind is known to support). Settings shows them as
  "PDF" / "images" badges; phase 2 uses them to decide whether a PDF goes
  to the model whole.
- **Caps.** Only `max_output_tokens` exists in this phase, and it is a cap
  (the lower of it and the operation's own limit), never a raise. Caps on
  files, bytes or calls wait for the agent loop (phase 2): nothing would
  enforce them before, and an unenforced knob is a lie.
- **The Linux keyring is always on**, through Secret Service over `zbus`
  (pure Rust). The `linux-keyring` feature, which linked libdbus, is gone:
  without a keyring a pasted key had nowhere to go but `secrets.age`.
  `zbus` 4 brings three crates RustSec marks unmaintained (merged into
  `zbus` 6); they are accepted in `deny.toml` until `keyring` moves.
- **Where it lives.** The window: an AI section in Settings (F11) with a
  provider dialog. The terminal: `ctrl+a` in Settings opens the same
  section as a screen over it — a local key of that overlay, like `ctrl+k`
  and `ctrl+r`, not a catalogue command. Both paint one shared model
  (`norte_frontend::ai_settings`).

## Consequences

- Good: adding a provider is a dialog and a Test, in both frontends; the
  key is never painted, logged or written to a file; the running daemon
  picks up the change at once.
- Good: a remote frontend configures the daemon it talks to, keyring
  included.
- Bad: a 1.1 client does not connect to a 1.0 daemon left running across
  the upgrade (`VERSION_MISMATCH`, as for any newer client). A daemon that
  answers `ai.status` with "unsupported" gets "this daemon does not offer
  AI settings" in Settings, and nothing more.
- Bad, deferred: `ai.status` reports roles already resolved, so an implicit
  fallback and an explicit choice look alike; a keyless local provider reads
  "no key"; a keyring call stuck on an unlock prompt is not bounded; an old
  keyring entry shadows a newer `secrets.age` one.
- The headless fallback (`secrets.age`) is the existing
  `SecretResolver::store_in_age`; tests switch the keyring off process-wide
  with `norte_connect::disable_keyring()`.

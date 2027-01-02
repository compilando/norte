+++
id = "ai"
title = "AI: providers, renaming, search"
tags = ["doing"]
see_also = ["finding", "agents", "settings"]
commands = ["pane.ai-rename", "pane.organize", "pane.semantic-search"]
context = ["dialog.ai-rename", "dialog.semantic-search"]
+++
Both of these are OFF until you turn them on, and both are two-step: you ask,
you get something to look at, and only then does anything happen. That shape is
the point — a model is a suggestion engine, and a suggestion you cannot inspect
before it lands is just an action you did not take.

# Renaming a directory's worth of files

{{cmd:pane.ai-rename}} asks for an instruction in your own words — *number these
by date*, *strip the download suffix* — and comes back with a **plan**: the old
name and the proposed name, pair by pair.

Nothing has been renamed at this point. Accepting the plan submits the moves,
each one an ordinary operation with its own confirmation path, journal entry
and undo. Discarding it costs nothing and leaves the directory untouched. A
plan that proposes nothing says so rather than showing an empty list you have
to interpret.

> ⚠ The instruction and the names in that directory are what leave your machine. Not the file contents — but a filename is often the more revealing of the two.

The plan is validated before you ever see it: the names it proposes are single
segments, not paths, so a plan cannot walk out of the directory it was asked
about, and one that tries is rejected whole rather than partly applied.

# Organizing a directory

{{cmd:pane.organize}} is the same deal with one more freedom: the destination
may carry **folders**. The plan comes back as a tree — what will be created,
what was already there, and what ends up inside each thing — because what
changes here is the shape of the directory, and a list of forty moves does not
let you see it.

Above the tree is the count: how many folders it creates and how many files it
moves. And it cannot be approved without reaching the end: if the tree does not
fit, you have to walk it.

Applying it is **one single batch**: the missing folders are created and
everything moves under the same identifier, so undoing it puts the files back
and takes the folders nobody else filled — in one step, not forty.

A plan can also come from an extension of kind `organizer`, which appears in the
palette with its own label. It is reviewed and applied in exactly the same way:
what makes the operation safe is not where the names came from.

# Searching by meaning

{{cmd:pane.semantic-search}} takes a question rather than a pattern and answers
from the local index — what has been indexed and only that. Hits come back
ranked, and choosing one takes you to where it lives.

It complements the ordinary search rather than replacing it: `*.rs` is a job
for a glob, and *the thing about retry backoff* is not. See [[finding]].

# Providers and keys

A provider is the model that does the work: one in the cloud with your own
key — Anthropic, OpenAI, Google Gemini, OpenRouter, Mistral, Groq, DeepSeek,
xAI or any OpenAI-compatible endpoint — or one on this machine with none
(Ollama, LM Studio, any local server). **Google Vertex AI** takes no key
either: norte asks `gcloud auth print-access-token` for one, so log in with
`gcloud auth login` first and put your project in the address in place of
`PROJECT-ID`. You add them in Settings (F11) → **AI** — in the
terminal, `ctrl+a` from Settings opens that section. You can keep several.

The provider dialog asks for a name, an address, a model and the key. **Test**
asks the provider for its models: the list comes back and you pick one, or it
says why not — wrong key, unreachable, too slow. Nothing about your files is
sent by a test.

The key goes to the daemon, which stores it in the system keyring (in
`secrets.age` where there is none). It is never written to `norte.toml`, never
shown again — only dots — and the provider row says where it lives. On a
machine with no keyring, `secrets.age` needs a passphrase first: set
`NORTE_SECRETS_KEY`, or put it in `secrets.key` (mode 0600) in norte's config
folder.

Three **roles** decide which provider does what: the assistant, reading
documents, and semantic search. Each provider also says whether it reads PDFs
and images; *as its kind says* is right for the known ones. *Longest answer*
caps how much any request may produce.

# What is on, and what never leaves

Three settings, and they are not the same knob:

| Setting | What it decides |
|-------------------|-------------------------------------------------------|
| enabled | off by default — nothing AI does anything until it is on |
| local only | refuses any provider that is not on this machine |
| denied prefixes | subtrees whose names and contents never reach a provider |

*Local only* is a hard gate in the core rather than a courtesy of the provider:
a provider that claims to be local and is not gets refused there. *Denied
prefixes* compare path segments rather than string prefixes — `~/.ssh` denied
does not accidentally deny `~/.sshfs`, and a subtree under a denied one is
denied too.

The first two are switches in Settings → AI; denied prefixes are written in
`norte.toml` under `[ai]`, see [[settings]]. Refusals name
which of the three stopped the request, because "AI failed" is not something
you can act on.

# Commands, scripts and new files

The assistant can run a command, or a whole script (`sh`, `python`,
`powershell`), when you say yes on its card. The card shows every line that
would run, and the first lines of any file a command runs; a script asks
every time and never offers *always*. It knows which common tools are
installed, so it picks what is there.

By default a command **writes into `$OUT`**, a private scratch folder: when
it ends well (exit 0; a failed command adds nothing), what it left there comes into the folder as new files — never over
an existing name — and the assistant shows *N new:* and their names with **Undo**,
which takes them all back in one step through the journal's own
confirmation. On Linux with `bwrap` the folder is read-only meanwhile; the
card says when nothing isolates the command. A command the model marks to
write in place says, on its card, that it cannot be undone.

An image or PDF too large for the model, or in a format it does not take,
is not sent: the assistant is told to make a smaller copy into `$OUT`
first.

# Panes and @ mentions

Every pane carries its number in its header (`@1`, `@2`…), and above the
assistant's input you see which panes the next message works on. Without
`@`, it works on the active pane and the other one. For anything else,
name it:

- `@3`, `@left`, `@right`: an open pane.
- `@report.pdf`, `@photos/`: a file or folder of the active pane. Naming a
  file is consent to send its content, with no card.
- `@/srv/data`, `@~/Downloads`: any other path.

`@` opens a list of the panes and what the folder holds; `@file`,
`@folder` and `@pane` narrow it, and Tab completes. In the terminal,
"pane 2" becomes `@2` as you type it. The words after `@` are English in
every language. So "unzip @photos.zip into @2" is one message.

> 💡 This is not the same thing as an agent driving norte from outside. That is a different door with its own approvals and its own undo, and it is on [[agents]].

# Asking about norte itself

Ask "which key opens the terminal?" and the assistant answers from these
help pages, with your own keys. It does this on its own when the question
is about a key, a command, a menu or a setting. To be sure, write
`@norte` in the message: "@norte how do I compare two folders?". `@norte`
alone asks where to start. A line in the conversation says which pages went
with the question. A file called `norte` is still yours: write it
`@./norte`.

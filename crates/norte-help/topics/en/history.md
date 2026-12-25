+++
id = "history"
title = "Navigation history"
tags = ["basics"]
see_also = ["panes", "tabs"]
commands = [
    "nav.back",
    "nav.forward",
    "pane.history",
    "pane.history-left",
    "pane.history-right",
    "dialog.confirm",
    "dialog.confirm-other",
    "dialog.remove",
    "dialog.clear",
    "dialog.add",
    "dialog.filter",
    "pane.popular",
    "nav.set-jump-point",
    "nav.jump-back",
    "pane.hotlist",
    "pane.edit-path",
    "app.goto",
    "app.orders",
    "layout.assistant",
]
+++

# Navigation history

Every panel remembers where it has been, and it remembers it in three ways
because they answer three different questions: where did I come from, where
have I been, and where do I always go.

## Back and forward

{{cmd:nav.back}} returns the panel to the directory it came from, and
{{cmd:nav.forward}} undoes that. Each pane walks its own trail, and neither key
moves the focus.

It is a TRAIL, not a list. From one directory to a second and then a third,
back twice reaches the first. A most-recently-used list walked as if it were a
trail would bounce between the two most recent directories forever, which is
why "where was I a moment ago" and "where has this pane been" are two different
questions here: the second one is the popup behind {{cmd:pane.history}}, and
stepping back never adds to it.

Navigating somewhere new from the middle of the trail forgets the branch you
stepped off, exactly as a browser does. A way forward into a history you have
already abandoned is the bug everyone has met.

A step that does not arrive is rewound — you never left, so the trail is put
back as it was. That covers the step that **fails** and the one you **abandon**
with Esc while it is still listing: either way the pane is showing what
it was showing, and a trail that counted the step would send you "forward" into
the directory already on screen. When the reason is that the directory is
**gone**, it also leaves the trail, the forward branch and the history popup, so
the key can never trap you on a directory that has proved not to be there. Any
other failure keeps it: a host that was down and a directory you may not read
are both still places, and either may answer next time.

A step that stops to ask about an unknown host key is the one case that waits:
it is neither taken nor put back until you answer, because trusting the key
resumes that very navigation. Trust it and the step finishes; deny it, or let
the resumed step fail, and the step is rewound like any other that never
arrived.

> 💡 When there is nothing further back, the key says so. A key that goes quiet is indistinguishable from a broken one.

## The list

{{cmd:pane.history}} opens the list of places the panel has been, newest
first. The first row is where you are now, marked "here", and the cursor
starts on the next one. Rows you can still reach with {{cmd:nav.forward}} are
marked "forward".

{{cmd:pane.history-left}} and {{cmd:pane.history-right}} open the list of one
side of the screen: what you pick moves that panel even when the focus is on
the other one.

Inside the list:

- {{cmd:dialog.confirm}} goes to the directory;
- {{cmd:dialog.confirm-other}} opens it in the OTHER panel, focus stays put;
- {{cmd:dialog.remove}} drops it from the list and from the trail;
- {{cmd:dialog.clear}} clears that panel's history;
- {{cmd:dialog.add}} saves the row as a bookmark, with a name already proposed;
- {{cmd:dialog.filter}} filters the list as you type, and `Esc` drops the
  filter.

## Popular

{{cmd:pane.popular}} lists the directories you visit most, by number of
visits. It is ONE list for the whole session, not one per panel: the question
is where you usually go, and it does not change with the side you ask from.
The list keys work here too.

## Jump point

{{cmd:nav.set-jump-point}} marks the panel's current directory and
{{cmd:nav.jump-back}} returns there from wherever you are. Returning is an
ordinary navigation, so {{cmd:nav.back}} takes you back to where you were
before the jump.

## What is kept

History, jump point and popular directories live in the session: they are
still there when you open norte again. How many directories each panel keeps
is `[ui] history_size`, between 5 and 64; 30 when unset.

Bookmarks ({{cmd:pane.hotlist}}) are something else: you choose them and they
live in your configuration.

> 💡 A directory you visit often is worth a favourite: the pane remembers where it has been, and favourites are shared by both panes.

In the window, the mouse's side buttons are back and forward. A terminal does
not receive those buttons.

# Edit the pane's path

{{cmd:pane.edit-path}} turns the pane's path into an editable line, all of
it selected, like Krusader's or a browser's location bar. Typing replaces
it; an arrow, Home or End keeps it so you can change one part. Enter goes
there, Esc leaves it as it was and Tab completes a folder name. To copy it:
Ctrl+C in the window, Ctrl+Insert in the terminal, where Ctrl+C quits norte.

A local folder is edited the way you would type it. A remote one, or one
with a name that is not text, is edited with its scheme (`sftp://…`, `%E9`
for a byte), so Enter without touching anything leaves you where you were.
Tab only completes names in the folder the pane has on screen, the only
listing at hand.

In `krusader`, `cua` and `vim` it is `ctrl+l`; in `orthodox`, `alt+L`. The
other three imported presets do not bind it —none of their sources has that
key—: Go menu.

# Go anywhere

{{cmd:app.goto}} opens one search box. Empty, it lists everything that can be
a destination, in sections: the path you are typing, this panel's history, the
places you come back to most, your bookmarks, your connections and — if you
have a semantic index — whatever the index finds. Type and the best matches
rise, with the letters that matched highlighted; the arrows move row by row,
skipping the titles, and Enter takes you there.

The first character changes what the box lists. `>` lists the commands — it is
what {{cmd:app.palette}} opens — with their category, their key and, dimmed
with the reason, the ones that cannot run here; with nothing after the `>`,
the ones you ran last come first. `?` lists the help pages. Delete the prefix
and you are back to places, without closing. `F1` on a command opens its page.

It replaces none of the lists above: each keeps its own key and its own
screen, where you see them whole and can delete entries. This is the one for
when you cannot remember which of the five held the thing you want.

Three things worth knowing. Something counts as a path if it starts with
`/`, with `~`, or carries a scheme (`sftp://…`); `~` is your home directory,
not the panel's. A relative path deliberately does not count: where you are
going cannot depend on where you were. And the semantic index is asked from
three letters on, answers when it can — it is not instant — and its section
appears at the bottom without moving what you were looking at; if you do not
have it switched on, it simply never appears.

In the `orthodox`, `cua` and `vim` presets it is `ctrl+g`. The four imported
ones do not bind it, because none of the managers they transcribe has an
equivalent key: there, you reach it from the Go menu, where it sits first. In those four,
{{cmd:app.palette}} opens the box with `>`; delete it to search places.

## Orders: `:`

{{cmd:app.orders}} opens the same box with `:` typed, and the line becomes an
order: `sel ext:pdf age<30d | cp >other`. While you type, the rows the `sel`
matches are marked; Esc puts back the marks you had. Enter runs the last
stage through the same dialog its key opens — a copy still asks.

The box suggests what can come next: verbs, keys, the extensions and names
of the pane (marked first), `>other`, `>here` and the folders you go to
often. Tab takes the first suggestion, or the one an arrow or a click
chose. While the line already makes sense Enter runs it, never a
suggestion; while it does not, Enter takes the first one only if it is a
verb or a key, never a destination or a name.

- `sel` takes terms, all of which must hold: `ext:pdf,jpg`, `name:*draft*`
  or a bare glob, `name=NAME` for exactly one name (`name=*` is the file
  called `*`), `size>10M`, `age<7d` (`s m h d w`; `m` is minutes),
  `type:file|dir|link`, and `!` in front negates one. Rows the listing has
  not measured yet are measured first; Esc stops that.
- Then one action: `cp >other`, `mv >here`, `cp >/a/path`, `trash`,
  `mkdir NAME`, `cd PATH`, or any command by its name (`pane.swap`).
- `log` opens the timeline; `undo 3` undoes your last three operations,
  after asking.

A name that is not text, or holds a space or `|`, is written with escapes:
`\xff`, `\ `, `\|`; any space, also a no-break one, separates words. A
name you type finds the entry it names even when stored decomposed, or in
the encoding the pane reads names with. A `sel` that matches nothing runs
nothing — it never falls back to the row under the cursor.

## The assistant: `@`

{{cmd:layout.assistant}} opens a panel where you describe the task in plain
words; it works on the open panes. Typing
`@` in the box does the same with what follows. Each reply is either an order
in the grammar above, which you review and apply with Enter on an empty line
(it opens the same dialog its key would), or an answer. Esc while it is
thinking cancels the question; Esc again gives the keys back.

With the panel open, {{cmd:pane.switch}} reaches it too: the listings, then
the assistant. Inside it, Tab completes an `@` or a `/` being typed and,
with nothing to complete, moves on to the next pane; Shift+Tab goes back to
the listing. Its own key gives it the keys when another panel has them, and
closes it once it has them.

For what changes the system rather than your files — restart a service, kill
a process, install a package — it replies with a **command**: one line, the
shell it is for, and why. Enter on an empty line opens it in a new tab of the
terminal panel, typed and NOT run. The keyboard stays in the assistant, so a
second Enter runs nothing: go to the tab, read the line, then press Enter
there yourself, or close the tab. To copy it instead: the Copy button in the
window, `ctrl+y` in the terminal. A character outside ASCII is marked, since
a Cyrillic `і` looks like a Latin `i` in a web address. A shell without a
modern line editor (`dash`, `cmd`) gets an empty tab, and so does one whose
start-up runs a full-screen program such as tmux; copy the line instead.

It is off until you turn it on in `norte.toml` (`[ai] enabled = true` and a
provider). It changes nothing without asking you first. To answer, it reads
names, sizes, dates and your recent operations, and only under the folders of
your two panes, minus the paths you deny in `[ai]`. It reads what a file SAYS
only after you agree, and runs a command only after you agree, as below.

### Steps and skills

To answer, the assistant looks: it lists a folder, adds up sizes, finds by
name. While it works, each step shows under your question ("find /d … 212").
When it is done they fold into one line, "3 steps · 1.2 s": Space on an empty
line (or a click in the window) unfolds them. If a step found files, the
answer offers **See the N**: Enter on an empty line opens a results tab
running that same search, so you can check the answer against the files.
After 12 steps it stops and says it did not finish.

A **skill** is a written recipe for a recurring question. Type `/` on an
empty line to list them, Tab to complete a name, then `/largest`, `/count
pdf` or `/find invoices` and Enter. Without a `/`, the assistant may follow a
skill on its own.

### Reading files

`/read` reads files and answers about them ("what notice does this contract
ask for?"); `/summarise` sums them up. They read PDF, Word (DOCX),
OpenDocument (ODT) and plain text, Markdown and CSV; images too, if the model
can see them. A scanned PDF with no text is said to have none, never guessed.

Before anything leaves your machine for a remote model, the assistant ASKS: a
card says which provider, from which folder, how many files and how much, and
the first names. Answer with **1** (once), **2** (always) or **3** (no) —
Esc is no — or with the buttons in the window. Enter answers nothing, and a
key pressed as the card appears is dropped, so nothing typed ahead says yes.
No sends nothing. "Always" holds for that skill, that provider and that
folder and below; edit the skill, change provider or read a wider folder and
it asks again. It is offered only when you name the skill with `/`: one the
assistant picked by itself asks every time. A model on your own machine
never asks.
Past 20 files or 20 MB in one question it asks again whether to go on.

Under the answer a line says what left: "↗ content sent to work: 3 files ·
1.2 MB (you said yes)". Settings → AI lists every "always" you gave; Enter
(or the button) takes one back.

### Running commands

While it looks, the assistant may ask to RUN a command — `img2pdf *.png -o
all.pdf` in the folder of the active pane. A card shows the whole line, the
folder, whether it runs in a sandbox, that its output goes to the provider,
and why. Answer **1** (once), **2** (always that program in this folder and
below) or **3** (no). After 3 you may type why — "use pdfunite" — and Enter
sends it with the no, so the assistant can try another way; Esc is a plain
no. Enter on the card answers nothing.

Listing and measuring inside your panes (`ls`, `du`, `df`, `stat`…) runs
without asking, as the assistant's own looking does. A line that deletes,
overwrites, redirects into a file, kills, uses `sudo`, changes folder (`cd`)
or leaves something running (`&`), or one norte cannot read through, asks
every time and never offers "always"; so does one that
prints what files say (`cat`, `grep`, a script), since that is file content
leaving. Settings → AI lists the "always" you gave, beside the file ones;
`[ai] commands = "off"` turns running off altogether.

While it runs, its last lines show under the steps. Esc (or Stop the command
in the window) stops the COMMAND; the assistant goes on and is told. It is
stopped anyway after 10 minutes, and its output is kept to the first and last
15 000 bytes. Every command run is written to the journal, with its line and
folder; it cannot be undone.

On Linux with `bwrap` installed, the command sees your files read-only except
the pane's folder and a private `/tmp`; the folders you deny and norte's own
settings are hidden from it. Without `bwrap`, and on Windows and macOS, the
card says "not isolated". A command that needs you at the keyboard (`sudo`,
`ssh host`, an editor) is not run: a new terminal tab opens with it typed, for
you to press Enter.

Your own skills are Markdown files in `<config>/skills/*.md`; one with the
name of a built-in replaces it. A file starts with TOML between `+++` lines:

```
+++
name = "largest"          # what you type after /: a-z, 0-9 and -
title = "What takes the most space"
description = "Finds the biggest folders and files here."
family = "basic"
tools = ["list", "sizes", "find", "stat"]   # also "log", "read"
content = "none"          # "send" to use "read": it always asks first
+++
```

followed by the instructions, in plain words. A file norte cannot use still
appears in the list, marked broken, with the reason.

### Tables

`/classify` sorts files into kinds you name ("invoices, receipts, other");
`/extract-fields` takes the values you name from each one (a date, a total,
who sent it). Each file goes to the model ON ITS OWN, after the same card as
reading, so one file can never steer what is said about another. The answer
is a table: its line says how many rows and how many failed, and for
`/classify` how many of each kind — counted by norte from the rows, never by
the model. Space on that line (a click in the window) unfolds it. A file
that could not be read, had no text or got no usable answer is a row that
says why.

`/export` writes the last table to a NEW file in the folder you are in:
CSV, Excel (`xlsx`) or Markdown. It never writes over a file: if
`invoices.csv` exists, it writes `invoices (2).csv`. The file is in the
journal, like any file norte creates. A cell that would run as a formula in a
spreadsheet (`=`, `+`, `-`, `@` first) is written with a `'` in front in
CSV.

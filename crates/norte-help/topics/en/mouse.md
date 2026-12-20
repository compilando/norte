+++
id = "mouse"
title = "Using the mouse"
tags = ["basics"]
see_also = ["selection", "panes", "copying"]
commands = ["nav.enter", "mark.toggle", "pane.copy", "pane.move"]
+++
norte listens to the mouse in both frontends, and for the gestures below the
two behave the same because the rules live in one place — all but the right
click, whose menu only the window has. In the terminal listening has a price,
and the price is at the bottom of this page — read it before wondering why you
can no longer select text.

- a left click gives that pane the focus and puts the cursor on the row you clicked
- a double click on a row does exactly what {{cmd:nav.enter}} does: walks into a directory, an archive or a remote, and leaves a file alone
- the wheel scrolls the listing **under the pointer**, focused or not, so you can read one pane while working in the other. It moves that pane's cursor, which is also what a command falls back to there when nothing is marked
- ctrl and a click toggle the mark of one row, the same mark {{cmd:mark.toggle}} sets from the keyboard
- shift and a click mark the range between the cursor and the row you clicked, and add to what was already marked
- dragging across rows marks what it sweeps, and pulling back gives those rows up again
- in the window, a right click opens a menu of the operations you already have keys for (**Shift+F10** or the **Menu** key open it from the keyboard); the terminal has no such menu
- dragging the edge of a column header resizes that column, and the width is saved on its own. In the window the edge is on the right of each header; in the terminal it is the separator that opens each column after the name, since the name is the one that grows. A click on an edge without moving changes nothing

A click never marks on its own. Marking is either a modifier or a drag, so
clicking around a listing to see what is in it cannot change what the next
command will act on.

# Dragging between panes

A drag onto the other pane **copies**. Hold shift and it **moves**. The
decision is read when you let go, not when you press, so a drag you started as
a copy stays a copy until the moment shift is down — and you can change your
mind either way, mid-gesture. Whichever it is, the drop opens the same
confirmation {{cmd:pane.copy}} and {{cmd:pane.move}} open, and is undone the
same way: a drop is an ordinary operation, not a quieter one.

What travels depends on the row you started on, which is how one gesture does
two jobs:

- a drag that starts on a row that is **already marked** takes the marks — all of them, wherever they are in that listing
- a drag that starts on an **unmarked** row takes that one row, and only from the moment the pointer crosses into the other pane. Until then the same gesture is still marking what it sweeps

That second rule is called promotion, and it exists because grabbing one file
and pulling it across is the commonest drag there is. It changes what the
gesture *does*, never what is selected: the row you pressed is not marked by
it, and any rows the sweep marked on the way out are **given back** when the
pointer leaves the pane. Come home and the sweep resumes from the same anchor,
having lost nothing.

Two ways out, both leaving the selection exactly as it was: let go over the
source pane (dropping at home does nothing) or let go anywhere that is not a
row — a border, a header, the status bar. A destination is never guessed.

Because the gesture means one thing over its own pane and another over the far
one, it says which before you let go: how many items, to which directory, and
copy or move. In the terminal that line is the status bar. It is read from the
same state the drop reads, so it cannot promise one thing and the drop do
another — but the terminal only reports the keyboard alongside a mouse report,
so pressing shift without moving updates it on the next row you cross.

# Dragging out of the window

In the window, press a file and drag it out: to a browser's upload field, a
mail, a desktop folder. It is the desktop's own drag, so whatever accepts
files from other programs accepts them from here. Grab a marked file and the
marks go together; grab an unmarked one and only it goes. The other program
gets a **copy** — nothing leaves this pane. Only files on this machine can go:
a remote or archived one says so instead of half a drag.

# The right-click menu

Both frontends open a menu at the pointer, in five places:

- a **listing row**
- the **empty part of a listing**, and its `..` row
- a **column header**
- a **Places** row (a drive, a favorite, or a section header)
- a **branch of the tree**

From the keyboard, {{cmd:pane.context-menu}} or the **Menu** key opens it on
the focused item: the listing's cursor row, the Places cursor, the tree cursor.
In the window, with any other panel focused there is nothing to open it on,
and the key says so. In the terminal the key opens it on the listing's cursor row; in Places
and the tree, use the right button. Inside it the arrows move, Enter runs the
entry, Esc closes it, and a click outside closes it too.

A row's menu starts with the operations that already have keys: open
({{cmd:nav.enter}}), {{cmd:pane.view}}, {{cmd:pane.copy}}, {{cmd:pane.move}},
{{cmd:pane.rename}}, {{cmd:pane.delete}}, and copying the path to the
clipboard. These are the same on every row; further entries (unpack an
archive, the size of a directory, batch rename for a selection, checksum…)
appear only where they apply. Every entry runs the same command the keyboard
runs — there is no second way to copy a file. Entries that cannot run right
now (a read-only listing, a remote without the capability) are shown dimmed
with the reason instead of disappearing.

What the menu acts on is decided by the row you right-clicked:

- if that row is **marked**, the menu acts on the marks, and its header says how many
- if it is **not**, the menu acts on that row alone

Getting there costs something, and it is worth knowing before it surprises
you: right-clicking an unmarked row **drops that pane's marks**. It has to,
because every command prefers the marks when there are any — leaving them
would make the menu say "1" and the copy take eleven. The discarded selection
cannot be brought back, not even by closing the menu with Esc. The trade is
deliberate: the failure it prevents is silent, and this one is visible the
instant the menu opens.

The other menus are smaller. The empty area offers new folder and file,
refresh, hidden files, sort and columns, mark all and invert, the AI
operations (rename, organize) and, on a remote, disconnect: those act on the
whole folder or connection, so they live here and not on a row. They never run
by themselves; each entry is you asking. The column header offers *sort by
this column*, *hide this column* (not for Name) and *Columns…*; hiding from
here does what the column selector does in each frontend: the window keeps it
for this window only, the terminal saves it to `norte.toml`. A drive or a favorite in Places, and a tree branch, offer open,
open in the other pane, open in a new tab and copy path. A drive or a branch
can be added to favorites — *Add to favorites…* asks for the name, prefilled,
just as the favorites picker does — and a favorite can be removed from them. A
tree branch also folds and unfolds. A Places section header offers only that:
fold and unfold.

The right button only opens the menu: it no longer selects the row or enters a
directory. The webview's own menu (Back, Reload, Inspect) is gone; text fields
keep their native copy and paste menu.

# Giving the terminal its mouse back

While norte is capturing the mouse, your terminal emulator never sees the
button presses it uses for its own text selection. Select-and-paste stops
working the way you have it in your fingers, and that surprises people far
more than the mouse support pleases them.

Two ways out, and neither needs a restart:

- hold **Shift** while you drag. Almost every emulator (xterm, GNOME Terminal, Konsole, Alacritty, kitty, WezTerm, Windows Terminal) reads Shift+drag as "this one is mine" and selects text normally. Shift is doing double duty here: the emulator keeps it for itself, so norte never sees it and neither the range marking nor the move-instead-of-copy above fires. On a terminal that passes Shift+drag through instead, you get norte's gesture and no selection
- set `mouse = false` under `[ui]` in `norte.toml`, or turn *Mouse* off in the settings screen. The capture is released as soon as the file is saved

The same release happens whenever norte hands the terminal to another program
— an editor, a pager — and is taken back when that program exits. A program
launched from norte never inherits a terminal in mouse mode.

> 💡 Everything the mouse does here, the keyboard already did. If a gesture feels missing, the key for it exists — the mouse is a second way in, never the only one.

+++
id = "copying"
title = "Copying, moving, renaming, deleting"
tags = ["doing"]
see_also = ["selection", "remote", "archives"]
commands = [
    "pane.copy",
    "pane.move",
    "pane.rename",
    "pane.rename-batch",
    "pane.checksum",
    "pane.checksum-verify",
    "pane.mkdir",
    "pane.delete",
    "pane.delete-permanent",
    "task.cancel",
    "task.pause",
    "task.retry",
    "task.queue",
    "task.up",
    "task.down",
    "task.retry",
    "dialog.overwrite",
    "dialog.skip",
    "dialog.rename",
    "dialog.newer",
]
context = [
    "dialog.confirm",
    "dialog.collision",
    "dialog.transfer-name",
    "dialog.transfer-dest",
    "dialog.mkdir",
]
+++
Mark what you want in the focused pane and press {{cmd:pane.copy}}. The other
pane is the destination, whatever it is holding — a local directory, an SSH
host, a bucket. An archive is the one thing that can only ever be a source; see
[[archives]].

{{cmd:pane.move}} moves. Within one backend that is a rename: no bytes are
read, no bytes are written, and the size of what you are moving does not matter.
Only when the two ends are different backends — or different filesystems on
this machine — does it degrade into a copy followed by a delete of the source.

{{cmd:pane.delete}} uses the trash when the backend offers one and deletes
permanently when it does not. {{cmd:pane.delete-permanent}} never uses the
trash. Both confirm first, and the confirmation says which of the two is about
to happen.

# Naming things

The confirmation for a copy or a move carries the destination NAME, and it is
editable. Leave it and the entry keeps the name it has; type over it and the
same operation lands under the name you typed. Copying something to a new name
is not a second feature — it is this field.

{{cmd:pane.rename}} opens that same prompt with both ends in the current
directory, which is what renaming is: a move that does not go anywhere. Within
one backend it costs nothing, whatever the size.

{{cmd:pane.rename-batch}} renames MANY at once from a template: `[N]` is the
name without its extension, `[E]` the extension, `[C]` a counter — `[C3]` pads
it with zeros — and everything else is literal text. It acts on what is marked,
or on the entry under the cursor when nothing is, which is the usual operand.

What comes out is not applied: it is a **plan** — old name and new name, pair
by pair — with the collisions already flagged, and nothing is touched until you
accept it. It is the same review, the same journal and the same undo as the AI
rename, because what makes the operation safe is not where the names came from.
A template that leaves everything unchanged says so rather than showing you an
empty list.

{{cmd:pane.mkdir}} asks for a name and creates a directory in the focused
pane. It is the one thing on this page that creates rather than moves, and it
is here because everything that follows — the collision, the trash, the undo —
applies to it too.

> ⚠ A name is bytes, and what you are shown is a rendering of them. When the text on screen is not what is on disk — bytes that did not decode, an override that reorders what you read — it is MARKED. Retype a name carrying the replacement character rather than confirming it: confirming would name the file after what you saw, not what was there.

## Does it fit?

The confirmation says so when what you copy or move is bigger than the free
space at the destination. It warns and lets you go on: sparse files, quotas and
compression make "does not fit" wrong often enough that the decision stays
yours. A folder's size is not in the listing, so the dialog counts it while you
read, and the line appears when the count ends; closing the dialog stops the
count. A destination that cannot tell its free space says nothing.

## A link instead of a copy

{{cmd:pane.link}} creates, in the other panel, a symbolic link to the entry
under the cursor, with the same name. Nothing is asked: it never overwrites —
a name already taken there is an error — and {{cmd:app.undo}} takes it back.
The link holds the full path of what it points at, so it keeps working
wherever you move it later. Rename it afterwards if you want another name.

# Every transfer is a task

A copy is not a frozen screen. It reports progress, it keeps going while you
navigate elsewhere, and {{cmd:task.cancel}} stops one: the task under the
cursor when a process panel has the focus, and otherwise the most recent.

What cancelling promises is per **file**: bytes go to a staging file and the
destination name does not appear until that file is complete, so no half-written
file ever wears the name you were expecting.

A cancelled **tree** is a different matter. The files already copied stay where
they landed — each one whole, none of them half-written, but the directory is
there and it is partial. Nothing sweeps it up for you.

> ⚠ Cancelling a copy INTO object storage is the one case that stays ambiguous: the server may finish a copy it had already begun, so the object can appear after you cancelled, and abandoned multipart parts can go on costing money until a lifecycle rule clears them.

# Pausing

{{cmd:task.pause}} pauses the same task that would be cancelled, and resumes it
if it is already paused. Pausing is cooperative, like cancelling: a copy stops
at the end of the chunk it was writing, with the staging file open, and carries
on from there. A copy that has no chunks — server to server, or the kernel's
fast copy on one disk — stops at the end of the current file, and until then
the bar says "pausing…", not "paused".

Only copies, moves and deletes pause: they are the ones that check whether they
have been asked to stop. On a search or a checksum you are told no, rather than
being given a pause that will not happen.

Cancelling a paused task works just like cancelling a running one. Against a
daemon older than 0.82 pausing is not possible, and you are told so.

Resumable copies are asked for explicitly, from the command line. There a
cancelled copy leaves a file whose name carries `.norte-partial` —
unmistakable at a glance, and where the next attempt picks up:

```sh
norte cp --resume sftp://host/big.iso ./big.iso
```

# Repeating what failed

{{cmd:task.retry}} launches the most recent failed transfer again, with the
SAME options and the same verb: a copy repeats as a copy. It is for what was
not your doing — a network that dropped, a destination that filled up —
without redoing the operation by hand. If it collides with a taken name
again, you are asked again, as the first time.

And in the window, while something is arriving into a pane, its bottom border
carries a thin line that fills: it says work is landing there without taking
a row from the listing.

# The queue: one at a time

Four copies to the same disk at once are slower than four in a row, and on a
spinning disk much slower. {{cmd:task.queue}} sends the transfers you start
from that moment to the **queue**: one at a time, in the order they entered.
Press it again and the next ones run in parallel again; whatever was already
queued stays in its queue.

What has not started yet can be reordered: {{cmd:task.up}} moves the task
selected in the jobs panel ahead and {{cmd:task.down}} moves it back. The one
already running does not move — pausing is for that — and you are told so.

# Repeating what failed

{{cmd:task.retry}} launches the most recent failed transfer again, with the
SAME options and the same verb: a copy repeats as a copy. It is for what was
not your doing — a network that dropped, a destination that filled up —
without redoing the operation by hand. If it collides with a taken name
again, you are asked again, as the first time.

And in the window, while something is arriving into a pane, its bottom border
carries a thin line that fills: it says work is landing there without taking
a row from the listing.

# When the name is already taken

The first collision stops the transfer and asks. Your answer is not applied to
that one entry: the whole operation is sent again with that policy in force, so
one answer governs every collision the rest of the way.

| Answer     | What happens                                                 |
|------------|--------------------------------------------------------------|
| overwrite  | what is at the destination is replaced                       |
| skip       | the colliding entries are left alone                         |
| rename     | the copy lands beside it: report.txt becomes report (1).txt  |
| keep newer | replaced only where the source is more recent, else left     |

Those four are commands like any other — {{cmd:dialog.overwrite}},
{{cmd:dialog.skip}}, {{cmd:dialog.rename}} and {{cmd:dialog.newer}} — so the
keys are yours to rebind and this page names the ones you chose.

Answer with the key the dialog shows, not with a default: there is none, because
a dialog that can destroy data should not be answerable by leaning on a key.

> ⚠ **keep newer** does not guess. When either side has no usable timestamp, that entry stops and asks again rather than being replaced or skipped on a hunch.

> ⚠ Case collisions are judged against the **destination**, not the source: `README` and `readme` live together happily on Linux and land on the same file on macOS or Windows, and it is the destination that decides.

When there is no other pane

A layout with a single listing — `simple` — has no other pane to be the
destination, and neither does a layout with three, where which one it would be
is not obvious. In both cases {{cmd:pane.copy}} **asks** instead of failing: it
opens a prompt for the destination address, prefilled with this panel's own, in
the same form `[[hotlist]]` takes (`file:///home/you/work`, `sftp://host/srv`).
Edit its tail and press ⏎; from there it is the ordinary confirmation, with the
same collisions and the same undo.

A destination is never guessed. Copying into a panel you did not have in mind
is silent data loss, and one prompt is cheaper than finding out afterwards.

# Checking it arrived whole

A copy that ends without an error says the bytes went out and came in. It does
not say they are the same bytes: a disk that lies, a network that patches badly,
an object store that reassembles a multipart. That is what checksums are for.

{{cmd:pane.checksum}} computes the sha256 of what is marked — or of what is
under the cursor, the usual operand — and shows the list. It is a task like any
other: it reports progress, {{cmd:task.cancel}} stops it, and the panel stays
usable while it works. Confirming copies the list to the clipboard in
`sha256sum` format — `digest␣␣name`, one line per file — which is what goes into
a `SHA256SUMS` and what every other tool understands.

{{cmd:pane.checksum-verify}} walks it back: over a sums file — the one under the
cursor — it reads the lines, computes what is really on disk and shows a verdict
per line: **ok**, **mismatch**, **missing**, **not a file** or **unnameable
here**. Five and not two because they are fixed in different ways. Names are
resolved against the directory of the SUMS FILE, not the panel's: a `SHA256SUMS`
speaks about what sits beside it.

What is not understood is COUNTED. A broken line does not take the others down,
but one single line falling out is enough for the summary to stop saying "all
ok": the one that fell out is precisely the one with the strange name. And a
batch cancelled halfway is compared against nothing — saying "mismatch" about a
file nobody read would be worse than saying nothing.

A directory has no sum, and asking for one does not fail the operation: that
entry comes back with no digest and says so. Summing "a tree" is a different
question — a manifest, with its format and its order — and answering it halfway
would produce a number that checks nothing.

> ⚠ A batch above 4096 paths is REJECTED rather than truncated. A silently truncated list reads as "all checked" over files nobody looked at, and checking is exactly what this exists for.

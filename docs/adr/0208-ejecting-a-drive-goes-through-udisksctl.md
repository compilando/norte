# 0208 - Ejecting a drive goes through `udisksctl`, as a plain request

- Status: accepted
- Date: 2027-01-01
- Decision makers: Oscar González (eject in the beta.8 scope, Linux first),
  with the rest chosen by the implementer

## Context and problem statement

The volumes list lets the user go to a drive but not take it away. Pulling
out a USB stick without ejecting it risks data still in the page cache.
Ejecting means unmounting the filesystem and powering the drive off. An
unprivileged user does that on Linux only through UDisks, which authorises it
with polkit for a local session. It can take minutes when a lot is still to
be written. Three questions: how to reach UDisks, what shape the request
takes on the wire, and who may ask.

## Considered options

For the route:

1. **The UDisks D-Bus API directly** (`zbus`, already a dependency through
   the keyring).
2. **`udisksctl`**, the command-line client UDisks ships.
3. **`umount` / `eject`** binaries.

For the shape:

- **A. A Task**, with progress and a journal entry.
- **B. A plain request** with a long timeout.

## Decision outcome

**`udisksctl` (2), a plain request (B), the human only.**

`udisksctl` is present wherever UDisks is, and it asks polkit exactly as the
desktop does. The D-Bus API would mean object paths, block-device lookup by
`/dev` node and polkit's interactive flag written by hand, for the same two
calls. `zbus` reaches the core only through the keyring crate, so this would
make it a direct dependency of the core. `umount` needs root for a drive
mounted by UDisks, and `eject` does not power off.

It is not a Task because there is nothing to report along the way: one call
to unmount, one to power off, and no unit of progress between them. It is not
journaled because it changes no file and has no undo (a device that has been
powered off cannot be mounted again from software). So
`host.eject` is a request with its own timeout, `HOST_EJECT_TIMEOUT_SECS`
(300 s) for the whole call. The client waits that long plus a margin. Both
frontends run it off their event loop and report when it ends.

The daemon serves each connection in order, so a request that takes minutes
would hold every listing queued behind it. The SDK therefore sends
`host.eject` on a **connection of its own**, opened for it and dropped when
it answers. That costs a handshake and no change to the wire. A Task would
have cost a new `TaskKind` for one call with no progress.

- Only `Actor::User` may ask. An agent or a plugin gets `PolicyDenied`,
  like `host.volumes` and for the same reason: a disk removed from the
  machine is not a file operation that any scope could describe.
- The core acts only on a mount the mount table lists, whose source is a
  `/dev/` node and which `classify_kind` calls `Removable`. FUSE is
  refused, because any user chooses a FUSE mount's source name. Anything
  else is `Unsupported`. A mount not in the table is `NotFound`, including
  one that was already ejected. With stacked mounts, the last entry wins,
  because that is the one the path shows.
- `udisksctl` runs from `/usr/bin` or `/bin`, never from `PATH`.
- **The mount table decides, not the tool's words.** `udisksctl` quotes the
  mount point in its errors, and the stick's label chooses that name: a
  label reading `NOT MOUNTED` would have turned a busy refusal into success.
  After the unmount the core reads the table again. If the volume is still
  there, the answer is the tool's error, or `Busy`. The text only
  classifies a failure (`Busy`, `PermissionDenied` for polkit, `Io`).
- **The drive is powered off only when nothing else of it is mounted**: no
  other partition, and no second mount of the same one. Otherwise, or if the
  reader refuses, the answer is `powered_off: false`. The frontends then say
  "unmounted, do not pull it out yet" instead of "you can pull it out".
  Unmounting one volume protects that volume's data, not the drive's.
- Neither frontend offers a new key. In the volumes list, the key that
  removes a favorite from the favorites list (`dialog.remove`) ejects. It
  asks first, and Enter cancels, exactly as removing a favorite does. A read-only window
  refuses it.

### Consequences

- macOS and Windows answer `Unsupported` until someone writes their route
  (`diskutil eject`, `CM_Request_Device_Eject`).
- A host without UDisks (a minimal server, some containers) answers
  `Unsupported`, and the help says so.
- A pane left inside the ejected volume moves to the folder that held the
  mount. Without that, the next refresh would list a directory that is gone.
- A cancelled or timed-out eject does not mean the volume stayed mounted.
  The job inside UDisks may still finish, so the frontend lists the volumes
  again.
- Known limit: a paginated listing of a folder on the stick that is still
  being read holds that folder open in the daemon. An eject at that moment
  answers `Busy`. The frontends drain listings in the background, so this
  lasts only seconds, and asking again works.
- LUKS sticks (`/dev/dm-N`) are not ejected yet: the mapper device is not
  removable in sysfs.

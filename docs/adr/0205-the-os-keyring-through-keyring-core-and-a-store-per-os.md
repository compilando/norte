# 0205 - The OS keyring through `keyring-core` and a store per OS

- Status: accepted
- Date: 2026-12-27
- Decision makers: Oscar González (migrate before 1.0.0-beta.7 rather than
  ignore the advisory), with the rest chosen by the implementer
- Amends: ADR 0015 (connections and secrets), ADR 0194 (the daemon keeps the
  AI keys in the keyring).

## Context and problem statement

RUSTSEC-2026-0724: `zbus` before 6.9 stops reading a connection when a
message header carries a field code it does not know. Any peer on the bus can
then cut a program off from D-Bus. norte reached `zbus` 4.4 through
`keyring` 3 → `secret-service` 4, and `cargo deny` refused the release.

`keyring` 4.2, the newest, still pins `zbus-secret-service-keyring-store` 1,
which is not on `zbus` 6 either. The only `zbus` 6 path is
`zbus-secret-service-keyring-store` 2 over `keyring-core` 1.

## Considered options

1. **Ignore the advisory in `deny.toml`.** The exposure is small: only peers
   on the reader's own session bus, and each keyring call opened its own
   connection, so a cut-off cost one call. It leaves a known-vulnerable D-Bus
   client in a release.
2. **`keyring` 4.** Same API family, but still `zbus` 5 underneath.
3. **`keyring-core` 1 with one store per OS**, named directly:
   `zbus-secret-service-keyring-store` 2 on Linux,
   `apple-native-keyring-store` 1 (keychain) on macOS,
   `windows-native-keyring-store` 1 on Windows.

## Decision outcome

**3.** Only it removes `zbus` < 6.9 from the tree, and it does so in one
function: `norte_connect::secret::keyring_entry` builds every entry, and the
four callers keep their logic and error mapping.

What keeps existing secrets readable (the journal's anchor key above all: a
new one would break the journal's tamper evidence):

- **Linux**: entries are built with the modifier `target=default`. The store
  searches on `service`, `username` and `target`; `keyring` 3 wrote all
  three (plus `application`, which nobody searches on). New entries carry
  `target` too, so an older norte still finds them after a downgrade.
  `keyring` 3 also fell back to a search without `target`; the store does
  not, so before generating a new anchor the journal looks once more
  without it (`untargeted_anchor`).
- **Windows**: the default store names a credential `{user}.{service}` with
  Enterprise persistence, as `keyring` 3 did.
- **macOS**: a generic password with `service` and `account` in the User
  keychain, as before.

**A store per call**, not one per process: the Linux store keeps a D-Bus
connection for its lifetime, so a cached one that was cut off (this advisory)
or that outlived a bus restart would fail every call until the daemon
restarted. `keyring` 3 also connected per call. The Linux store uses `zbus`'s
own executor (`rt-default`), not tokio's, so a connection never depends on
the runtime that opened it.

An OS with no store (not Linux, macOS or Windows) gets `NoDefaultStore`,
which counts as "no keyring here" and falls through to `secrets.age`;
`keyring` 3 without a backend gave an in-memory mock instead.

### Consequences

- Good: no `zbus` < 6.9; the lockfile lost ~450 lines (`dbus`,
  `libdbus-sys`, the `async-*` family of `zbus` 4).
- Good: the keyring's crates are now the ones its maintainers develop;
  `keyring` 4 itself is a thin wrapper over these.
- Bad: three store crates to follow instead of one.
- Neutral: the compatibility check is a test that reads the developer's real
  keyring, so it is `#[ignore]`d
  (`the_anchor_an_older_norte_saved_is_still_read`); run it by hand after
  any change to the store.

//! Secret resolution (ADR 0015 C): `NORTE_SECRET_<CONN>` (env) → OS keyring →
//! encrypted `secrets.age` file. The secret is wrapped in [`Secret`] (wiped
//! from memory when dropped, spec §265) and is NEVER logged or printed
//! (rule 10). The plaintext intermediates (decrypted map, passphrase) are
//! kept zeroized end to end.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use zeroize::{Zeroize, Zeroizing};

use crate::error::{ConnectError, SecretOrigin};

/// Service under which secrets are stored in the OS keyring.
const KEYRING_SERVICE: &str = "norte";
/// Encrypted secrets file inside the config dir.
const SECRETS_FILE: &str = "secrets.age";
/// Optional file with the `secrets.age` passphrase (must be 0600).
const SECRETS_KEY_FILE: &str = "secrets.key";
/// The highest scrypt work factor `secrets.age` is decrypted with (see
/// `age_decrypt`): fixed, so a busy machine still opens its own file.
const AGE_MAX_WORK_FACTOR: u8 = 21;

/// A secret (password/passphrase) that is wiped from memory when dropped and
/// NEVER printed. Its content only comes out through [`Secret::expose`].
#[derive(Clone)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    /// Wraps a secret.
    #[must_use]
    pub fn new(value: String) -> Self {
        Self(Zeroizing::new(value))
    }

    /// The plaintext content. Use it as late and as briefly as possible;
    /// never log it (rule 10).
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the content (rule 10).
        f.write_str("Secret(***)")
    }
}

/// conn→decrypted-secret map from `secrets.age`. Zeroizes ALL its values when
/// dropped (spec §265): the plaintext leaves no residue on the heap.
#[derive(Default)]
struct SecretMap(BTreeMap<String, String>);

impl Drop for SecretMap {
    fn drop(&mut self) {
        for v in self.0.values_mut() {
            v.zeroize();
        }
    }
}

/// Resolves a connection's secret in the order env → keyring → `age` → what
/// the human typed in THIS session.
#[derive(Debug, Clone)]
pub struct SecretResolver {
    config_dir: PathBuf,
    /// What a human answered, per connection, for this session (#325).
    ///
    /// In memory and NEVER on disk: it dies with the process. It goes ahead
    /// of the three file-based rungs because if it was already asked once,
    /// asking again on every navigation would be unacceptable — and behind
    /// nothing, because what the human just typed is more recent than
    /// anything already stored.
    ///
    /// `Mutex` and not `RwLock`: touched once per connection, not on any hot
    /// path.
    session: Arc<Mutex<BTreeMap<String, Secret>>>,
    /// `false` = the keyring rung is skipped, for reading and for storing.
    keyring: bool,
}

/// Process-wide "no keyring", for tests: the core builds resolvers deep
/// inside (`resolve_and_build`, the connection manager), and a test must not
/// read or write the developer's real keyring through them. Nextest runs
/// each test in its own process, so setting it touches no other test.
static KEYRING_OFF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Turns the keyring rung off for every resolver built afterwards in this
/// process. A test seam behind `test-seams`, which only dev-dependencies
/// turn on: a shipped binary cannot call it, so it cannot silently send a
/// key to the file or skip the keyring on forget.
#[doc(hidden)]
#[cfg(any(test, feature = "test-seams"))]
pub fn disable_keyring() {
    KEYRING_OFF.store(true, std::sync::atomic::Ordering::SeqCst);
}

impl SecretResolver {
    /// Resolver anchored at the config dir (where `secrets.age` lives).
    #[must_use]
    pub fn new(config_dir: impl Into<PathBuf>) -> Self {
        Self {
            config_dir: config_dir.into(),
            session: Arc::new(Mutex::new(BTreeMap::new())),
            keyring: !KEYRING_OFF.load(std::sync::atomic::Ordering::SeqCst),
        }
    }

    /// A resolver that never touches the OS keyring: what a box with no
    /// Secret Service gets, and what tests use.
    #[must_use]
    pub fn without_keyring(config_dir: impl Into<PathBuf>) -> Self {
        Self {
            keyring: false,
            ..Self::new(config_dir)
        }
    }

    /// Stores `secret` for `account` where it will be resolved from: the OS
    /// keyring, or `secrets.age` when there is no keyring. Returns where it
    /// went, which is what the reader is told.
    ///
    /// A secret that is blank after trimming is refused before anything is
    /// written (#320); trimming the paste is the caller's job, this only
    /// refuses.
    ///
    /// # Errors
    /// [`ConnectError::SecretEmpty`] for a blank secret;
    /// [`ConnectError::SecretStore`] when there is no keyring and no
    /// `secrets.age` passphrase, or the write fails.
    pub async fn store(
        &self,
        account: &str,
        secret: &Secret,
    ) -> Result<SecretOrigin, ConnectError> {
        if secret.expose().trim().is_empty() {
            return Err(ConnectError::SecretEmpty {
                conn: account.to_string(),
                origin: SecretOrigin::Keyring,
            });
        }
        if self.keyring {
            let acc = account.to_string();
            let value = Zeroizing::new(secret.expose().to_string());
            let stored = tokio::task::spawn_blocking(move || keyring_store(&acc, &value))
                .await
                .map_err(|_| ConnectError::SecretStore("internal resolver error"))??;
            if stored {
                return Ok(SecretOrigin::Keyring);
            }
        }
        self.store_in_age(account, secret).await?;
        Ok(SecretOrigin::AgeFile)
    }

    /// Removes `account` from the keyring and from `secrets.age`. `true` if
    /// it was in either.
    ///
    /// Both stores are tried even when the first fails, so a locked keyring
    /// does not also leave the file's copy behind; the first error wins.
    ///
    /// # Errors
    /// [`ConnectError::SecretStore`] if `secrets.age` exists and cannot be
    /// rewritten, or the keyring refused to delete an entry it holds.
    pub async fn forget(&self, account: &str) -> Result<bool, ConnectError> {
        let dir = self.config_dir.clone();
        let acc = account.to_string();
        let in_age = tokio::task::spawn_blocking(move || age_remove(&dir, &acc))
            .await
            .map_err(|_| ConnectError::SecretStore("internal resolver error"))?;
        let in_keyring = if self.keyring {
            let acc = account.to_string();
            tokio::task::spawn_blocking(move || keyring_delete(&acc))
                .await
                .map_err(|_| ConnectError::SecretStore("internal resolver error"))?
        } else {
            Ok(false)
        };
        Ok(in_age? | in_keyring?)
    }

    /// Stores for THIS session what a human just typed (#325).
    ///
    /// In memory and nothing more: there is no write-to-disk path from here,
    /// on purpose. Saving a secret for real is a separate decision, made
    /// with [`Self::store`].
    pub fn remember_for_session(&self, conn: &str, secret: Secret) {
        let mut s = self.session.lock().unwrap_or_else(PoisonError::into_inner);
        s.insert(conn.to_string(), secret);
    }

    /// Forgets what was remembered for `conn`, if there was anything. Returns
    /// whether there was.
    ///
    /// **Without this, a mistyped password is permanent.** The session rung
    /// goes AHEAD of the other three, so a wrong value not only fails: it
    /// covers up the environment variable the user would try to fix it with,
    /// and it stops the dialog from ever coming back (the core only asks
    /// when it finds NOTHING). And since the resolver lives in the daemon,
    /// not even closing the interface clears it. Whoever sees the server
    /// reject a session credential has to call this.
    pub fn forget_session(&self, conn: &str) -> bool {
        let mut s = self.session.lock().unwrap_or_else(PoisonError::into_inner);
        s.remove(conn).is_some()
    }

    /// What was remembered in this session for `conn`, if anything.
    fn remembered_this_session(&self, conn: &str) -> Option<Secret> {
        let s = self.session.lock().unwrap_or_else(PoisonError::into_inner);
        s.get(conn).cloned()
    }

    /// Resolves connection `conn`'s secret (with `keyring_account` typically
    /// the URL). `None` = there is no secret (e.g. agent auth).
    ///
    /// Order (ADR 0015 C): `NORTE_SECRET_<CONN>` → OS keyring →
    /// `secrets.age`. The first one that hits wins.
    ///
    /// A rung that hits the EMPTY string is not passed along as a secret and
    /// does NOT fall through to the next one either (#320): it is a
    /// configuration failure (`NORTE_SECRET_X=""`), and looking in the next
    /// rung would cover it up the same way passing it along used to — which
    /// is what happened before #320.
    ///
    /// The empty value that arrives here from `auth = "key"` is NOT a
    /// failure (there the secret is the passphrase of a key that may not be
    /// encrypted); `establish` filters that out in the core, which is the
    /// one that knows the auth method.
    ///
    /// # Errors
    /// [`ConnectError::SecretEmpty`] if the resolved secret is the empty
    /// string; [`ConnectError::SecretNotUtf8`] if the env var exists with
    /// bytes that do not decode; or if `secrets.age` exists but cannot be
    /// decrypted/parsed. The keyring being unavailable (headless) is NOT an
    /// error (it falls through to the next one).
    pub async fn resolve(
        &self,
        conn: &str,
        keyring_account: &str,
    ) -> Result<Option<Secret>, ConnectError> {
        Ok(self
            .resolve_with_origin(conn, keyring_account)
            .await?
            .map(|(s, _)| s))
    }

    /// Like [`Self::resolve`], but also says WHICH rung the secret came
    /// from.
    ///
    /// The origin is not diagnostic: it is what allows UNDOING a wrong
    /// answer (#325). A secret from [`SecretOrigin::Session`] was typed by a
    /// human a moment ago and could be wrong; the other three were
    /// deliberately put by someone in a place that can be edited. Only the
    /// first one gets forgotten automatically when the server rejects it —
    /// see [`Self::forget_session`].
    ///
    /// # Errors
    /// Same as [`Self::resolve`].
    #[tracing::instrument(level = "debug", skip_all, fields(conn = %conn))]
    pub async fn resolve_with_origin(
        &self,
        conn: &str,
        keyring_account: &str,
    ) -> Result<Option<(Secret, SecretOrigin)>, ConnectError> {
        // 0. What the human typed in this session (#325). Ahead of
        //    everything: if they already answered once, they are not asked
        //    again just from navigating.
        if let Some(s) = self.remembered_this_session(conn) {
            return non_empty(s, conn, SecretOrigin::Session)
                .map(|s| Some((s, SecretOrigin::Session)));
        }
        // 1. Env var (explicit override for CI/corporate).
        if let Some(s) = env_secret(conn)? {
            return non_empty(s, conn, SecretOrigin::Env).map(|s| Some((s, SecretOrigin::Env)));
        }
        // 2. OS keyring (blocking → spawn_blocking). Unavailable (headless) =
        //    falls through to the file, not an error.
        let account = keyring_account.to_string();
        let from_keyring = if self.keyring {
            tokio::task::spawn_blocking(move || keyring_lookup(&account))
                .await
                .map_err(|_| ConnectError::SecretStore("internal resolver error"))?
        } else {
            None
        };
        if let Some(s) = from_keyring {
            return non_empty(s, conn, SecretOrigin::Keyring)
                .map(|s| Some((s, SecretOrigin::Keyring)));
        }
        // 3. Encrypted `secrets.age` file (persistent headless).
        let dir = self.config_dir.clone();
        let conn_owned = conn.to_string();
        let from_age = tokio::task::spawn_blocking(move || age_lookup(&dir, &conn_owned))
            .await
            .map_err(|_| ConnectError::SecretStore("internal resolver error"))??;
        if let Some(s) = from_age {
            return non_empty(s, conn, SecretOrigin::AgeFile)
                .map(|s| Some((s, SecretOrigin::AgeFile)));
        }
        Ok(None)
    }

    /// Saves `secret` for `conn` in `secrets.age` (encrypted
    /// read-modify-write). For the phase-6 UX (`norte connect --save`).
    ///
    /// An empty secret is rejected HERE in addition to in [`Self::resolve`]:
    /// without this guard, a prompt answered blank would write an entry that
    /// poisons the connection forever —the file is encrypted and is not
    /// edited by hand— and the failure would show up on every later
    /// connection, far from the mistake. The place where the mistake is made
    /// is the one that must stop it.
    ///
    /// # Errors
    /// [`ConnectError::SecretEmpty`] if `secret` is the empty string; if
    /// there is no store passphrase; or if encryption/writing fails.
    #[tracing::instrument(level = "debug", skip_all, fields(conn = %conn))]
    pub async fn store_in_age(&self, conn: &str, secret: &Secret) -> Result<(), ConnectError> {
        if secret.expose().is_empty() {
            return Err(ConnectError::SecretEmpty {
                conn: conn.to_string(),
                origin: SecretOrigin::AgeFile,
            });
        }
        let dir = self.config_dir.clone();
        let conn = conn.to_string();
        // The value stays zeroized on the write path too.
        let value = Zeroizing::new(secret.expose().to_string());
        tokio::task::spawn_blocking(move || age_store(&dir, &conn, value.as_str()))
            .await
            .map_err(|_| ConnectError::SecretStore("internal resolver error"))?
    }
}

/// The name of the env var that resolves connection `conn`'s secret.
///
/// Convention: `NORTE_SECRET_<CONN>`, with `<CONN>` = `conn` in UPPERCASE and
/// every non-alphanumeric byte replaced by `_` (so a connection name with
/// `-`/`.`/spaces is still a valid env var in any POSIX shell). Public so
/// `norte doctor` (H2) can name the missing variable without duplicating the
/// rule — [`SecretResolver::resolve`] itself uses it as the first resolution
/// rung (`env_secret`).
///
/// ```
/// assert_eq!(norte_connect::env_key("mi-server.1"), "NORTE_SECRET_MI_SERVER_1");
/// ```
#[must_use]
pub fn env_key(conn: &str) -> String {
    let tail: String = conn
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    format!("NORTE_SECRET_{tail}")
}

/// The env var's secret, if it exists.
///
/// `var_os` and not `var`: with `var(..).ok()` bytes that do not decode were
/// indistinguishable from "the variable is not there", resolution fell
/// through to the keyring and `norte doctor` —which reads with `var_os`—
/// reported it as present. Two readers with different policies on the same
/// bytes is #320's lie all over again (rust review MAJOR-4). A secret
/// travels as a `String`, so there is nothing to preserve: it is said and it
/// stops.
fn env_secret(conn: &str) -> Result<Option<Secret>, ConnectError> {
    match std::env::var_os(env_key(conn)) {
        None => Ok(None),
        Some(raw) => raw
            .into_string()
            .map(|v| Some(Secret::new(v)))
            .map_err(|_| ConnectError::SecretNotUtf8 {
                conn: conn.to_string(),
                origin: SecretOrigin::Env,
            }),
    }
}

/// Lets `secret` through, or fails if it is the EMPTY string (#320).
///
/// An empty secret is not a secret: opendal silently discards an empty
/// `secret_access_key` (`if !v.is_empty()`), so the connection degrades to
/// the environment's credential chain without saying so. `origin` names the
/// rung where the gap showed up — it is the only thing that tells the user
/// where to look.
///
/// Only the STRICT empty string is rejected: a secret made of spaces DOES
/// travel to the server and dies with an actionable credential rejection, so
/// trimming it before comparing would only add false positives.
///
/// Takes and returns a [`Secret`] (not a `String`) on purpose: the plaintext
/// never exists again outside the wrapper that zeroizes it when dropped.
fn non_empty(secret: Secret, conn: &str, origin: SecretOrigin) -> Result<Secret, ConnectError> {
    if secret.expose().is_empty() {
        return Err(ConnectError::SecretEmpty {
            conn: conn.to_string(),
            origin,
        });
    }
    Ok(secret)
}

/// `account`'s entry in this OS's keyring (ADR 0205). A store per call, not
/// one per process: a D-Bus connection that was cut off or a bus that
/// restarted then costs one call, not the rest of the daemon's life.
fn keyring_entry(account: &str) -> keyring_core::Result<keyring_core::Entry> {
    #[cfg(target_os = "linux")]
    {
        // `target=default`: exactly what `keyring` 3 wrote and searched on
        // first, so entries match across versions in both directions.
        let store: std::sync::Arc<keyring_core::CredentialStore> =
            zbus_secret_service_keyring_store::Store::new()?;
        let mods = std::collections::HashMap::from([("target", "default")]);
        keyring_core::Entry::new_in_store_with_modifiers(&store, KEYRING_SERVICE, account, &mods)
    }
    #[cfg(target_os = "macos")]
    {
        let store: std::sync::Arc<keyring_core::CredentialStore> =
            apple_native_keyring_store::keychain::Store::new()?;
        keyring_core::Entry::new_in_store(&store, KEYRING_SERVICE, account)
    }
    #[cfg(windows)]
    {
        let store: std::sync::Arc<keyring_core::CredentialStore> =
            windows_native_keyring_store::Store::new()?;
        keyring_core::Entry::new_in_store(&store, KEYRING_SERVICE, account)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        let _ = account;
        Err(keyring_core::Error::NoDefaultStore)
    }
}

/// Looks up `account` in the OS keyring. Any failure (including "no
/// backend", typical in headless/CI) is treated as "not found": it is
/// best-effort, the env/age fallbacks are the reliable ones.
fn keyring_lookup(account: &str) -> Option<Secret> {
    let entry = keyring_entry(account).ok()?;
    match entry.get_password() {
        Ok(p) => Some(Secret::new(p)),
        Err(e) => {
            // get_password's error does not contain the password.
            tracing::debug!(error = %e, "keyring unavailable or no entry; trying the file");
            None
        }
    }
}

/// Whether `e` may mean there is no keyring to use here — no backend, no
/// D-Bus, no usable collection, a locked store — as opposed to one that
/// refused this entry. "May": a failure on an entry the keyring holds is
/// told apart by [`keyring_lacks`].
fn no_keyring(e: &keyring_core::Error) -> bool {
    matches!(
        e,
        keyring_core::Error::PlatformFailure(_)
            | keyring_core::Error::NoStorageAccess(_)
            | keyring_core::Error::NoDefaultStore
    )
}

/// Stores `value` under `account` in the OS keyring. `Ok(false)` = no
/// keyring here: the caller falls back to the file. Any other failure is an
/// error, not a fallback: writing the file then would leave an older key in
/// the keyring, which `resolve` reads first. The error never carries the
/// value.
fn keyring_store(account: &str, value: &str) -> Result<bool, ConnectError> {
    match keyring_entry(account) {
        Ok(entry) => keyring_store_in(&entry, value),
        Err(e) if no_keyring(&e) => Ok(false),
        Err(e) => {
            tracing::warn!(error = %e, "the keyring refused the key");
            Err(ConnectError::SecretStore("the keyring refused the key"))
        }
    }
}

/// [`keyring_store`] over an entry already made.
fn keyring_store_in(entry: &keyring_core::Entry, value: &str) -> Result<bool, ConnectError> {
    match entry.set_password(value) {
        Ok(()) => Ok(true),
        Err(e) => store_failed(&e, || entry.get_attributes()),
    }
}

/// What a failed keyring write means. It falls back to `secrets.age` only
/// when the keyring answers that it does not hold the entry: a locked one
/// that does hold an older key would shadow the file, since `resolve` reads
/// the keyring first, and the new secret would never be used.
fn store_failed<T>(
    e: &keyring_core::Error,
    probe: impl FnOnce() -> keyring_core::Result<T>,
) -> Result<bool, ConnectError> {
    if no_keyring(e) && keyring_lacks(&probe()) {
        tracing::debug!(error = %e, "keyring unavailable; storing in secrets.age");
        return Ok(false);
    }
    tracing::warn!(error = %e, "the keyring refused the key");
    Err(ConnectError::SecretStore(
        if matches!(e, keyring_core::Error::NoStorageAccess(_)) {
            "the keyring is locked: unlock it and try again"
        } else {
            "the keyring refused the key"
        },
    ))
}

/// Whether a probe of the entry answered "not there". Only `NoEntry`
/// counts: a probe that could not ask (the bus dropped, access denied) says
/// nothing, and reading it as "absent" is the lie these callers avoid.
///
/// The probe is `get_attributes`, which on the Secret Service and the
/// macOS Keychain fetches the secret to answer, and may show an access
/// prompt; nothing here reads or logs what it returns.
fn keyring_lacks<T>(probe: &keyring_core::Result<T>) -> bool {
    matches!(probe, Err(keyring_core::Error::NoEntry))
}

/// Removes `account` from the OS keyring; `true` if it was there. Only
/// "no such entry" and "no keyring at all" are `false`: a keyring that
/// refused the delete (locked, a dismissed prompt) still holds the key, and
/// saying "forgotten" then would be the lie a revocation cannot afford.
fn keyring_delete(account: &str) -> Result<bool, ConnectError> {
    match keyring_entry(account) {
        Ok(entry) => keyring_delete_in(&entry),
        // No store could be opened: no entry can be in it.
        Err(keyring_core::Error::PlatformFailure(_) | keyring_core::Error::NoDefaultStore) => {
            Ok(false)
        }
        Err(e) => Err(delete_refused(&e)),
    }
}

/// [`keyring_delete`] over an entry already made.
fn keyring_delete_in(entry: &keyring_core::Entry) -> Result<bool, ConnectError> {
    match entry.delete_credential() {
        Ok(()) => Ok(true),
        Err(e) => delete_failed(&e, || entry.get_attributes()),
    }
}

/// What a failed keyring delete means. A platform failure is "was not
/// there" only if the probe then answers so: a failure AFTER finding the
/// entry used to answer "was not there" while the key stayed.
fn delete_failed<T>(
    e: &keyring_core::Error,
    probe: impl FnOnce() -> keyring_core::Result<T>,
) -> Result<bool, ConnectError> {
    let maybe_absent = match e {
        keyring_core::Error::NoEntry => return Ok(false),
        keyring_core::Error::PlatformFailure(_) | keyring_core::Error::NoDefaultStore => true,
        _ => false,
    };
    if maybe_absent && keyring_lacks(&probe()) {
        return Ok(false);
    }
    Err(delete_refused(e))
}

fn delete_refused(e: &keyring_core::Error) -> ConnectError {
    tracing::warn!(error = %e, "the keyring refused to delete the key");
    ConnectError::SecretStore("the keyring refused to delete the key")
}

/// Removes `conn` from `secrets.age`; `true` if it was there. No file = no
/// entry, and nothing is created.
fn age_remove(dir: &Path, conn: &str) -> Result<bool, ConnectError> {
    let path = dir.join(SECRETS_FILE);
    let mut map = match std::fs::read(&path) {
        Ok(c) => age_decrypt(dir, &c)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(ConnectError::Io(e)),
    };
    // The removed value leaves `SecretMap`, whose drop would have wiped it.
    let Some(mut gone) = map.0.remove(conn) else {
        return Ok(false);
    };
    gone.zeroize();
    let plaintext = Zeroizing::new(
        toml::to_string(&map.0).map_err(|_| ConnectError::SecretStore("serialize"))?,
    );
    let ciphertext = age_encrypt(dir, plaintext.as_bytes())?;
    write_secret_file(&path, &ciphertext)?;
    Ok(true)
}

/// `secrets.age`'s passphrase: `NORTE_SECRETS_KEY` (env) or
/// `<dir>/secrets.key`. The content is kept zeroized; on Unix a warning is
/// issued if the file is readable by group/others (the passphrase would be
/// exposed).
fn age_passphrase(dir: &Path) -> Option<Zeroizing<String>> {
    if let Ok(p) = std::env::var("NORTE_SECRETS_KEY") {
        return Some(Zeroizing::new(p));
    }
    let path = dir.join(SECRETS_KEY_FILE);
    // Reads the WHOLE file into a zeroized buffer (no residual String).
    let raw = Zeroizing::new(std::fs::read_to_string(&path).ok()?);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(md) = std::fs::metadata(&path)
            && md.permissions().mode() & 0o077 != 0
        {
            tracing::warn!(
                "secrets.key is readable by group/others: use 0600 permissions (the passphrase is exposed)"
            );
        }
    }
    Some(Zeroizing::new(
        raw.trim_end_matches(['\r', '\n']).to_string(),
    ))
}

/// Decrypts `secrets.age` and returns `conn`'s secret (if present).
fn age_lookup(dir: &Path, conn: &str) -> Result<Option<Secret>, ConnectError> {
    let path = dir.join(SECRETS_FILE);
    let ciphertext = match std::fs::read(&path) {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(ConnectError::Io(e)),
    };
    let map = age_decrypt(dir, &ciphertext)?;
    // The copy enters `Secret` (zeroizes); `map` zeroizes the rest when dropped.
    Ok(map.0.get(conn).map(|v| Secret::new(v.clone())))
}

/// Adds/updates `conn`→`value` in `secrets.age` (read-modify-write).
fn age_store(dir: &Path, conn: &str, value: &str) -> Result<(), ConnectError> {
    let path = dir.join(SECRETS_FILE);
    let mut map = match std::fs::read(&path) {
        Ok(c) => age_decrypt(dir, &c)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => SecretMap::default(),
        Err(e) => return Err(ConnectError::Io(e)),
    };
    map.0.insert(conn.to_string(), value.to_string());
    let plaintext = Zeroizing::new(
        toml::to_string(&map.0).map_err(|_| ConnectError::SecretStore("serialize"))?,
    );
    let ciphertext = age_encrypt(dir, plaintext.as_bytes())?;
    write_secret_file(&path, &ciphertext)?;
    Ok(())
}

/// Writes `data` to `path` ATOMICALLY (tmp + rename) and with 0600
/// permissions on Unix (`secrets.age` must not be world-readable — ADR
/// 0015 C/6).
fn write_secret_file(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("age.tmp");
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    {
        let mut f = opts.open(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}

/// conn→decrypted-secret map of a `secrets.age`. Values are zeroized when
/// the [`SecretMap`] is dropped.
fn age_decrypt(dir: &Path, ciphertext: &[u8]) -> Result<SecretMap, ConnectError> {
    let passphrase =
        age_passphrase(dir).ok_or(ConnectError::SecretStore("no passphrase for secrets.age"))?;
    let decryptor = age::Decryptor::new(ciphertext)
        .map_err(|_| ConnectError::SecretStore("secrets.age unreadable"))?;
    let mut identity =
        age::scrypt::Identity::new(age::secrecy::SecretString::from(passphrase.to_string()));
    // `Identity::new` caps the work factor at what THIS machine computes in
    // ~1 s right now, plus 4. The file was encrypted with the same kind of
    // calibration, made at another moment: under heavy load (a build, a
    // test suite) the cap dropped below the file's own factor and our own
    // secrets.age read as "wrong passphrase". A fixed cap that does not
    // move with the load; 2^21 is ~2 GiB of scrypt at most, for a file this
    // process itself wrote.
    identity.set_max_work_factor(AGE_MAX_WORK_FACTOR);
    let mut reader = decryptor
        .decrypt(std::iter::once(&identity as &dyn age::Identity))
        .map_err(|_| ConnectError::SecretStore("wrong passphrase"))?;
    let mut plaintext = Zeroizing::new(String::new());
    reader
        .read_to_string(&mut plaintext)
        .map_err(|_| ConnectError::SecretStore("decryption"))?;
    // NEVER interpolate toml's error: it would carry the plaintext (the
    // secrets) into the message and from there into the logs (rule 10).
    // Static message.
    let map: BTreeMap<String, String> =
        toml::from_str(&plaintext).map_err(|_| ConnectError::SecretStore("invalid TOML"))?;
    Ok(SecretMap(map))
}

/// Encrypts `plaintext` with the store's passphrase.
fn age_encrypt(dir: &Path, plaintext: &[u8]) -> Result<Vec<u8>, ConnectError> {
    let passphrase =
        age_passphrase(dir).ok_or(ConnectError::SecretStore("no passphrase for secrets.age"))?;
    let encryptor = age::Encryptor::with_user_passphrase(age::secrecy::SecretString::from(
        passphrase.to_string(),
    ));
    let mut out = Vec::new();
    let mut writer = encryptor
        .wrap_output(&mut out)
        .map_err(|_| ConnectError::SecretStore("encryption"))?;
    writer
        .write_all(plaintext)
        .map_err(|_| ConnectError::SecretStore("encryption"))?;
    writer
        .finish()
        .map_err(|_| ConnectError::SecretStore("encryption"))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ADR 0205, by hand: on a machine whose keyring an older norte
    /// (`keyring` 3) wrote, the journal's anchor is still found and decodes.
    /// Ignored because it reads the developer's real keyring; run it with
    /// `--run-ignored only` after any change to the keyring store.
    #[test]
    #[ignore = "reads the real OS keyring"]
    fn the_anchor_an_older_norte_saved_is_still_read() {
        let hexed = keyring_entry(ANCHOR_KEY_ACCOUNT)
            .and_then(|e| e.get_password())
            .expect("the anchor in the keyring");
        assert!(decode_anchor_key(&hexed).is_some(), "the anchor decodes");
    }

    /// An entry in a private mock store (never the developer's keyring),
    /// and its mock, to make the next call fail.
    fn mock_entry(account: &str) -> keyring_core::Entry {
        let store: std::sync::Arc<keyring_core::CredentialStore> =
            keyring_core::mock::Store::new().expect("mock store");
        keyring_core::Entry::new_in_store(&store, KEYRING_SERVICE, account).expect("entry")
    }

    fn fail_next(entry: &keyring_core::Entry, err: keyring_core::Error) {
        let mock: &keyring_core::mock::Cred = entry.as_any().downcast_ref().expect("a mock");
        mock.set_error(err);
    }

    fn platform() -> keyring_core::Error {
        keyring_core::Error::PlatformFailure("mock".into())
    }

    /// A platform failure while DELETING an entry the keyring holds is a
    /// refusal, not "was not there": the key stays, and saying it was
    /// forgotten is what a revocation cannot afford. Without an entry, the
    /// same failure still reads as "was not there".
    #[test]
    fn a_failed_delete_of_a_held_key_is_not_was_not_there() {
        let held = mock_entry("held");
        held.set_password("s3cret").expect("set");
        fail_next(&held, platform());
        assert!(keyring_delete_in(&held).is_err(), "the key is still there");
        assert!(
            keyring_delete_in(&held).expect("deleted"),
            "and then it goes"
        );

        let absent = mock_entry("absent");
        fail_next(&absent, platform());
        assert!(!keyring_delete_in(&absent).expect("nothing to delete"));
    }

    /// A probe that could not ASK says nothing: when the delete and the
    /// probe both fail (the bus dropped), the answer is a refusal, never
    /// "was not there".
    #[test]
    fn a_probe_that_fails_too_is_not_absence() {
        let probe_fails = || -> keyring_core::Result<()> { Err(platform()) };
        assert!(delete_failed(&platform(), probe_fails).is_err());
        assert!(store_failed(&platform(), probe_fails).is_err());
        let locked = keyring_core::Error::NoStorageAccess("mock".into());
        assert!(store_failed(&locked, probe_fails).is_err());
    }

    /// A keyring that cannot take the key falls back to the file only if
    /// it answers that it does not hold the entry; one holding an older
    /// key, locked or failing, refuses, or that key would shadow the file.
    #[test]
    fn a_keyring_that_holds_an_older_key_refuses_the_store() {
        let empty = mock_entry("locked-empty");
        fail_next(&empty, keyring_core::Error::NoStorageAccess("mock".into()));
        assert!(
            !keyring_store_in(&empty, "new").expect("falls back"),
            "locked and empty (no `default` collection, headless): the file"
        );

        let gone = mock_entry("no-keyring");
        fail_next(&gone, platform());
        assert!(!keyring_store_in(&gone, "new").expect("falls back"));

        for err in [
            platform(),
            keyring_core::Error::NoStorageAccess("mock".into()),
        ] {
            let older = mock_entry("older");
            older.set_password("old").expect("set");
            fail_next(&older, err);
            assert!(
                keyring_store_in(&older, "new").is_err(),
                "the old one would win"
            );
            assert!(keyring_store_in(&older, "new").expect("stored"));
        }
    }

    #[test]
    fn env_key_sanitizes() {
        assert_eq!(env_key("trabajo"), "NORTE_SECRET_TRABAJO");
        assert_eq!(env_key("mi-server.1"), "NORTE_SECRET_MI_SERVER_1");
    }

    /// #325: what was remembered in the session beats EVERYTHING, the env var
    /// included. It goes first because it is the most recent —the human just
    /// typed it— and because otherwise, a variable stuck at a stale value
    /// would leave the dialog with no effect: it would be asked on every
    /// navigation and the answer would never be used.
    #[tokio::test]
    async fn what_is_remembered_in_the_session_wins_over_the_env_var() {
        let dir = tempfile::tempdir().expect("tmp");
        let r = SecretResolver::new(dir.path());

        // Nothing remembered and no source: no secret.
        assert!(
            r.resolve("sesion-test", "sftp://h")
                .await
                .expect("resolve")
                .is_none(),
            "no sources means no secret"
        );

        r.remember_for_session("sesion-test", Secret::new("typed".into()));
        let s = r
            .resolve("sesion-test", "sftp://h")
            .await
            .expect("resolve")
            .expect("the session one");
        assert_eq!(s.expose(), "typed");
    }

    /// #325 + #320: remembering the EMPTY string does not pass it along as a
    /// secret, nor does it fall through to the next rung. The dialog does
    /// not produce it (Enter with the field empty delivers nothing), but the
    /// resolver is public and cannot rely on that: an empty value getting
    /// through would reproduce exactly the ambient-credential leak that #320
    /// closed.
    #[tokio::test]
    async fn remembering_empty_is_an_error_and_does_not_pass_as_a_secret() {
        let dir = tempfile::tempdir().expect("tmp");
        let r = SecretResolver::new(dir.path());
        r.remember_for_session("vacio-test", Secret::new(String::new()));
        let err = r
            .resolve("vacio-test", "sftp://h")
            .await
            .expect_err("a remembered empty value is an error");
        assert!(
            matches!(
                err,
                ConnectError::SecretEmpty {
                    origin: SecretOrigin::Session,
                    ..
                }
            ),
            "and it says which rung it came from: {err:?}"
        );
    }

    #[test]
    fn secret_debug_no_filters() {
        let s = Secret::new("hunter2".into());
        assert_eq!(format!("{s:?}"), "Secret(***)");
        assert!(!format!("{s:?}").contains("hunter2"));
        assert_eq!(s.expose(), "hunter2");
    }

    /// Round-trip of the `age` store: save and resolve with the passphrase
    /// from the `secrets.key` file (without touching the global env, which
    /// is unsafe in 2024).
    #[tokio::test]
    async fn age_store_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        write_key_file(dir.path(), "test-passphrase");
        let r = SecretResolver::new(dir.path());
        // Unique name → neither the keyring nor an env var intercept it.
        let conn = "conn-age-roundtrip-xyz";
        assert!(r.resolve(conn, "sftp://x@y:22").await.unwrap().is_none());
        r.store_in_age(conn, &Secret::new("s3cr3t".into()))
            .await
            .unwrap();
        let got = r.resolve(conn, "sftp://x@y:22").await.unwrap();
        assert_eq!(got.expect("present").expose(), "s3cr3t");
        // The file on disk is ENCRYPTED (does not contain the secret in the
        // clear).
        let raw = std::fs::read(dir.path().join(SECRETS_FILE)).unwrap();
        assert!(
            !raw.windows(6).any(|w| w == b"s3cr3t"),
            "plaintext secret on disk"
        );
    }

    /// `secrets.age` is written 0600 (not world-readable).
    #[cfg(unix)]
    #[tokio::test]
    async fn secrets_age_es_0600() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        write_key_file(dir.path(), "pass");
        let r = SecretResolver::new(dir.path());
        r.store_in_age("c", &Secret::new("v".into())).await.unwrap();
        let md = std::fs::metadata(dir.path().join(SECRETS_FILE)).unwrap();
        assert_eq!(md.permissions().mode() & 0o777, 0o600);
    }

    #[tokio::test]
    async fn age_without_passphrase_is_an_error_if_the_file_exists() {
        let dir = tempfile::tempdir().unwrap();
        // File present but no passphrase (neither env nor secrets.key).
        std::fs::write(dir.path().join(SECRETS_FILE), b"whatever").unwrap();
        let r = SecretResolver::new(dir.path());
        assert!(
            r.resolve("conn-sin-pass-xyz", "sftp://x@y:22")
                .await
                .is_err()
        );
    }

    /// #320: a secret that resolves to the EMPTY string is an ERROR, not a
    /// secret. Without this the empty value reaches `s3.rs` intact, opendal
    /// DISCARDS it (`secret_access_key`: `if !v.is_empty()`), the
    /// `StaticCredentialProvider` does not get registered and the connection
    /// ends up authenticating with the ambient chain (profile, SSO, IMDS) —
    /// an identity nobody asked for, silently.
    ///
    /// Seeded through the `age` store because it is the only rung a test can
    /// plant without touching the global environment (unsafe in the 2024
    /// edition), and through `age_store` rather than `store_in_age` because
    /// the public path also rejects the empty value: the fixture goes in
    /// underneath, on purpose.
    #[tokio::test]
    async fn an_empty_secret_is_an_error_and_does_not_pass_as_a_secret() {
        let dir = tempfile::tempdir().unwrap();
        write_key_file(dir.path(), "test-passphrase");
        let r = SecretResolver::new(dir.path());
        let conn = "conn-vacia-xyz";
        age_store(dir.path(), conn, "").expect("seed the fixture");
        let e = r
            .resolve(conn, "s3://un-bucket")
            .await
            .expect_err("an empty secret cannot resolve as valid");
        assert!(
            matches!(
                &e,
                ConnectError::SecretEmpty { conn: c, origin: SecretOrigin::AgeFile } if c == conn
            ),
            "unexpected error (name or origin): {e:?}"
        );
    }

    /// The WRITE path rejects the same thing the read path does: without
    /// this you could persist, into an encrypted file —not editable by
    /// hand—, an entry that makes the connection fail forever, and the error
    /// would show up far from where the mistake was made.
    #[tokio::test]
    async fn store_in_age_rejects_the_empty_one() {
        let dir = tempfile::tempdir().unwrap();
        write_key_file(dir.path(), "test-passphrase");
        let r = SecretResolver::new(dir.path());
        let e = r
            .store_in_age("c", &Secret::new(String::new()))
            .await
            .expect_err("saving an empty secret cannot succeed");
        assert!(matches!(e, ConnectError::SecretEmpty { .. }), "{e:?}");
        assert!(
            !dir.path().join(SECRETS_FILE).exists(),
            "the rejection must not leave a written file"
        );
    }

    /// Settings → AI stores a pasted key. Without a keyring (headless, or
    /// this test) it lands in `secrets.age` and says so.
    #[tokio::test]
    async fn store_without_keyring_goes_to_age_and_resolves() {
        let dir = tempfile::tempdir().unwrap();
        write_key_file(dir.path(), "test-passphrase");
        let r = SecretResolver::without_keyring(dir.path());
        let account = "ai:store-age-xyz";
        let at = r.store(account, &Secret::new("k".into())).await.unwrap();
        assert_eq!(at, SecretOrigin::AgeFile);
        let got = r.resolve(account, account).await.unwrap();
        assert_eq!(got.expect("stored").expose(), "k");
    }

    /// A blank paste is not a key (#320): nothing is written anywhere.
    #[tokio::test]
    async fn store_refuses_blank() {
        let dir = tempfile::tempdir().unwrap();
        write_key_file(dir.path(), "test-passphrase");
        let r = SecretResolver::without_keyring(dir.path());
        let e = r
            .store("ai:blank", &Secret::new("  \n".into()))
            .await
            .expect_err("a blank key cannot be stored");
        assert!(matches!(e, ConnectError::SecretEmpty { .. }), "{e:?}");
        assert!(!dir.path().join(SECRETS_FILE).exists());
    }

    #[tokio::test]
    async fn forget_removes_from_age() {
        let dir = tempfile::tempdir().unwrap();
        write_key_file(dir.path(), "test-passphrase");
        let r = SecretResolver::without_keyring(dir.path());
        r.store("ai:a", &Secret::new("ka".into())).await.unwrap();
        r.store("ai:b", &Secret::new("kb".into())).await.unwrap();
        assert!(r.forget("ai:a").await.unwrap());
        assert!(r.resolve("ai:a", "ai:a").await.unwrap().is_none());
        assert_eq!(
            r.resolve("ai:b", "ai:b").await.unwrap().unwrap().expose(),
            "kb",
            "the sibling survives"
        );
        assert!(!r.forget("ai:a").await.unwrap(), "already gone");
    }

    /// No keyring and no passphrase: the store says what is missing instead
    /// of inventing a passphrase next to the file it protects.
    #[tokio::test]
    async fn store_without_keyring_or_passphrase_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let r = SecretResolver::without_keyring(dir.path());
        let e = r
            .store("ai:nowhere", &Secret::new("k".into()))
            .await
            .expect_err("nowhere to store it");
        assert!(matches!(e, ConnectError::SecretStore(_)), "{e:?}");
        assert!(!dir.path().join(SECRETS_KEY_FILE).exists());
    }

    /// The empty-value error names the ORIGIN (env/keyring/age): it is the
    /// only thing that says WHERE the gap is. And a secret made only of
    /// spaces is NOT rejected: that one does reach the server and dies with
    /// an actionable 403, so treating it as empty would only add a false
    /// positive.
    #[test]
    fn an_empty_secret_names_the_source_and_spaces_pass() {
        for (origin, expected) in [
            (SecretOrigin::Env, "environment variable"),
            (SecretOrigin::Keyring, "keyring"),
            (SecretOrigin::AgeFile, "secrets.age"),
        ] {
            let e = non_empty(Secret::new(String::new()), "demo", origin)
                .expect_err("empty string = error");
            let msg = e.to_string();
            assert!(msg.contains("demo"), "missing the connection's name: {msg}");
            assert!(
                msg.contains(expected),
                "origin {origin:?} said wrong: {msg}"
            );
        }
        assert_eq!(
            non_empty(Secret::new(" ".into()), "demo", SecretOrigin::Env)
                .expect("spaces are not empty")
                .expose(),
            " "
        );
    }

    /// Writes `secrets.key` with 0600 on Unix (avoids the permissions
    /// warning).
    fn write_key_file(dir: &Path, pass: &str) {
        let path = dir.join(SECRETS_KEY_FILE);
        std::fs::write(&path, pass).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
    }
}

/// Keyring entry for the journal's anchor key (M3-5, ADR 0025).
const ANCHOR_KEY_ACCOUNT: &str = "journal-anchor";

/// HMAC key for the journal's anchors: reads it from the keyring and, if it
/// does not exist, generates 32 bytes from the OS and saves them
/// (get-or-create, hex). UNLIKE connection secrets, here the keyring is NOT
/// best-effort: without it there are no anchors (the key never touches plain
/// disk — rule 10). Overridable with env `NORTE_ANCHOR_KEY` (64 hex chars)
/// for headless/CI, same env → keyring order as connection secrets —
/// **WATCH OUT**: in env mode the guarantee against same-uid is ZERO (the
/// threat model's attacker reads `/proc/<pid>/environ`, and passing it
/// inline leaves it in the shell's history); use it only where the keyring
/// does not exist and the environment is controlled. Get-or-create race: the
/// first two CONCURRENT anchorings can generate different keys
/// (last-writer wins and the other ends up `BadMac`); after `set_password`
/// it RE-READS and returns what was persisted, which bounds it to the
/// keyring's own window. The error messages are STATIC (same criterion as
/// [`crate::ConnectError::SecretStore`]); the detail goes through
/// `tracing::debug` (the keyring's error does not contain the key).
///
/// # Errors
/// Keyring unavailable/no backend, unreadable entry, or OS entropy.
pub fn journal_anchor_key() -> Result<[u8; 32], crate::ConnectError> {
    use crate::ConnectError::SecretStore;
    // Env first (same order as connection secrets, ADR 0015 C): essential in
    // headless/CI where no Secret Service answers. 64 hex chars.
    if let Ok(hexed) = std::env::var("NORTE_ANCHOR_KEY") {
        let hexed = zeroize::Zeroizing::new(hexed);
        return decode_anchor_key(&hexed)
            .ok_or(SecretStore("NORTE_ANCHOR_KEY invalid (64 hex chars)"));
    }
    let entry = keyring_entry(ANCHOR_KEY_ACCOUNT).map_err(|e| {
        tracing::debug!(error = %e, "keyring: could not open the anchor entry");
        SecretStore("keyring unavailable for the anchor key")
    })?;
    match entry.get_password().map(zeroize::Zeroizing::new) {
        Ok(hexed) => {
            decode_anchor_key(&hexed).ok_or(SecretStore("anchor key corrupted in the keyring"))
        }
        Err(keyring_core::Error::NoEntry) => {
            // A new anchor breaks the journal's tamper evidence: look once
            // more for an entry with no `target`, which `keyring` 3 also
            // found and the store no longer does (ADR 0205).
            if let Some(hexed) = untargeted_anchor() {
                return decode_anchor_key(&hexed)
                    .ok_or(SecretStore("anchor key corrupted in the keyring"));
            }
            let mut key = zeroize::Zeroizing::new([0u8; 32]);
            getrandom::fill(key.as_mut()).map_err(|e| {
                tracing::debug!(error = %e, "getrandom failed");
                SecretStore("no OS entropy for the anchor key")
            })?;
            let hexed = zeroize::Zeroizing::new(key.iter().fold(String::new(), |mut acc, b| {
                use std::fmt::Write as _;
                let _ = write!(acc, "{b:02x}");
                acc
            }));
            entry.set_password(&hexed).map_err(|e| {
                tracing::debug!(error = %e, "keyring: could not save the anchor key");
                SecretStore("keyring unavailable to save the anchor key")
            })?;
            // RE-READ: if another process won the get-or-create race, return
            // the PERSISTED key, not the local loser.
            let persisted = zeroize::Zeroizing::new(entry.get_password().map_err(|e| {
                tracing::debug!(error = %e, "keyring: re-read after saving failed");
                SecretStore("keyring unavailable for the anchor key")
            })?);
            decode_anchor_key(&persisted).ok_or(SecretStore("anchor key corrupted in the keyring"))
        }
        Err(e) => {
            tracing::debug!(error = %e, "keyring: could not read the anchor key");
            Err(SecretStore("keyring unavailable for the anchor key"))
        }
    }
}

/// The anchor saved without a `target` attribute (keyring v1, or by hand
/// with `secret-tool`), if there is exactly one. Linux only: the other
/// stores never had a `target`.
fn untargeted_anchor() -> Option<zeroize::Zeroizing<String>> {
    #[cfg(target_os = "linux")]
    {
        let store: std::sync::Arc<keyring_core::CredentialStore> =
            zbus_secret_service_keyring_store::Store::new().ok()?;
        let entry =
            keyring_core::Entry::new_in_store(&store, KEYRING_SERVICE, ANCHOR_KEY_ACCOUNT).ok()?;
        entry.get_password().ok().map(zeroize::Zeroizing::new)
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// Decodes the 64-char hex key; `None` if the length or hex is wrong.
fn decode_anchor_key(hexed: &str) -> Option<[u8; 32]> {
    let bytes = hexed.as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let mut key = [0u8; 32];
    for (i, chunk) in bytes.chunks_exact(2).enumerate() {
        let hi = char::from(chunk[0]).to_digit(16)?;
        let lo = char::from(chunk[1]).to_digit(16)?;
        key[i] = u8::try_from(hi * 16 + lo).ok()?;
    }
    Some(key)
}

#[cfg(test)]
mod anchor_key_tests {
    use super::decode_anchor_key;

    #[test]
    fn decode_round_trip_and_rejections() {
        let key = [0xABu8; 32];
        let hexed: String = key.iter().fold(String::new(), |mut acc, b| {
            use std::fmt::Write as _;
            let _ = write!(acc, "{b:02x}");
            acc
        });
        assert_eq!(decode_anchor_key(&hexed), Some(key));
        assert_eq!(decode_anchor_key("short"), None);
        assert_eq!(decode_anchor_key(&"zz".repeat(32)), None);
    }
}

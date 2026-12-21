//! The standing "always" grants for file content (ADR 0200). A grant is
//! keyed on the skill's name AND the hash of its file, the provider and a
//! root: an edited skill, another provider or a wider folder asks again.
//! It lives in the user's STATE (not `norte.toml`: nobody writes it by
//! hand), as JSON, written atomically.
//!
//! Synchronous `std::fs` over the daemon's own state file; async callers
//! go through `spawn_blocking`, as `ai_skills::load` does.

use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use norte_proto::VPath;
use norte_proto::methods::AiConsentInfo;
use serde::{Deserialize, Serialize};

/// The file's name inside the state directory.
pub const CONSENT_FILE: &str = "ai-consent.json";

/// What a grant is for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsentKey {
    /// The skill's `name`.
    pub skill: String,
    /// The hash of the skill's whole file ([`crate::ai_skills::Skill::hash`]).
    pub skill_hash: String,
    /// The provider's name in `[ai.providers]`.
    pub provider: String,
    /// The folder it covers, with what is below it.
    pub root: VPath,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Grant {
    #[serde(flatten)]
    key: ConsentKey,
    granted_ms: i64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    grants: Vec<Grant>,
}

/// The grants, as loaded from and written to one file.
#[derive(Debug)]
pub struct ConsentStore {
    /// `None`: kept in memory only (an engine with no state directory).
    path: Option<PathBuf>,
    grants: Vec<Grant>,
    /// The right to write `path`, held while the store lives
    /// ([`Self::open_locked`]).
    _lock: Option<std::fs::File>,
}

impl ConsentStore {
    /// No grants, and none written anywhere.
    #[must_use]
    pub fn in_memory() -> Self {
        Self {
            path: None,
            grants: Vec::new(),
            _lock: None,
        }
    }

    /// [`Self::open`], for the ONE process that may write `path`: the
    /// first to take `<path>.lock`, daemon or embedded frontend. Another
    /// one gets an empty store in memory — every read asks, and its
    /// "always" lasts until it exits — because a copy that wrote back would
    /// undo the writer's revokes, and one that read but never re-read
    /// would keep covering a revoked grant.
    ///
    /// # Errors
    /// Creating the directory or the lock file.
    pub fn open_locked(path: PathBuf) -> io::Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut name = path.clone().into_os_string();
        name.push(".lock");
        let mut opts = std::fs::OpenOptions::new();
        // Never truncated: see `ui_session::disk::lock`.
        opts.write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            opts.mode(0o600);
        }
        let handle = opts.open(PathBuf::from(name))?;
        match handle.try_lock() {
            Ok(()) => Ok(Self {
                _lock: Some(handle),
                ..Self::open(path)
            }),
            Err(std::fs::TryLockError::WouldBlock) => {
                tracing::info!("ai consent: another norte holds the grants; asking every time");
                Ok(Self::in_memory())
            }
            Err(std::fs::TryLockError::Error(e)) => Err(e),
        }
    }

    /// This store writes its grants to disk.
    #[must_use]
    pub fn persists(&self) -> bool {
        self.path.is_some()
    }

    /// The grants in `path`. A missing file is no grant; a broken one is
    /// no grant either, with a warning: forgetting a consent asks again,
    /// which is safe, and failing would leave the assistant unusable.
    #[must_use]
    pub fn open(path: PathBuf) -> Self {
        let grants = match std::fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<File>(&bytes) {
                Ok(f) => f.grants,
                Err(e) => {
                    tracing::warn!(error = %e, "ai consent file is broken; starting empty");
                    Vec::new()
                }
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => {
                tracing::warn!(error = %e, "ai consent file unreadable; starting empty");
                Vec::new()
            }
        };
        Self {
            path: Some(path),
            grants,
            _lock: None,
        }
    }

    /// A grant for this skill version and provider covers `file`.
    #[must_use]
    pub fn covers(&self, skill: &str, skill_hash: &str, provider: &str, file: &VPath) -> bool {
        self.grants.iter().any(|g| {
            g.key.skill == skill
                && g.key.skill_hash == skill_hash
                && g.key.provider == provider
                && crate::policy::is_under(&g.key.root, file)
        })
    }

    /// Records `key`, replacing a grant for the same skill, provider and
    /// root.
    ///
    /// # Errors
    /// Writing the file.
    pub fn grant(&mut self, key: ConsentKey, now_ms: i64) -> io::Result<()> {
        self.grants
            .retain(|g| !same(&g.key, &key.skill, &key.provider, &key.root));
        self.grants.push(Grant {
            key,
            granted_ms: now_ms,
        });
        self.save()
    }

    /// Forgets the grant for this skill, provider and root; `false` when
    /// there was none.
    ///
    /// # Errors
    /// Writing the file.
    pub fn revoke(&mut self, skill: &str, provider: &str, root: &VPath) -> io::Result<bool> {
        let before = self.grants.clone();
        self.grants.retain(|g| !same(&g.key, skill, provider, root));
        if self.grants.len() == before.len() {
            return Ok(false);
        }
        // Not saved, not forgotten: a retry must find it again, or it
        // reads "nothing to remove" while the file keeps it for the next
        // start.
        self.save().inspect_err(|_| self.grants = before)?;
        Ok(true)
    }

    /// The grants that still cover something: those whose skill exists
    /// with the hash it had, by `current_hash(name)`. Oldest first.
    pub fn list(&self, current_hash: impl Fn(&str) -> Option<String>) -> Vec<AiConsentInfo> {
        self.grants
            .iter()
            .filter(|g| current_hash(&g.key.skill).as_deref() == Some(g.key.skill_hash.as_str()))
            .map(|g| AiConsentInfo {
                skill: g.key.skill.clone(),
                provider: g.key.provider.clone(),
                root: g.key.root.clone(),
                granted_ms: g.granted_ms,
                kind: norte_proto::methods::AiConsentKind::Content,
                program: String::new(),
            })
            .collect()
    }

    /// Temp file in the same directory, then rename: a crash never leaves
    /// half a file.
    fn save(&self) -> io::Result<()> {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let Some(path) = &self.path else {
            return Ok(());
        };
        let body = serde_json::to_vec_pretty(&File {
            grants: self.grants.clone(),
        })
        .map_err(io::Error::other)?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension(format!(
            "json.{}.{}.tmp",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        // A new file, never one planted at that name, and the owner's
        // only: it lists the folders the reader let go.
        let mut open = std::fs::OpenOptions::new();
        open.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
        io::Write::write_all(&mut open.open(&tmp)?, &body).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })?;
        std::fs::rename(&tmp, path).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
    }
}

fn same(k: &ConsentKey, skill: &str, provider: &str, root: &VPath) -> bool {
    k.skill == skill && k.provider == provider && &k.root == root
}

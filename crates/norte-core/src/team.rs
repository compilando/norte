//! Equipping an engine: the pieces that EVERY norte engine carries, whether
//! it's the daemon's or one embedded in a frontend.
//!
//! It used to live copied in four places —the daemon's startup, the embedded
//! TUI, the embedded CLI and `norte ai rename`—, and the AI part in all four
//! (rule 7). The copies had already diverged: one stayed quiet about what
//! another warned about, and each decided on its own what happened if
//! `[ai]` failed to load. It's decided once, here.
//!
//! Like [`crate::daemon::compose()`], this COMPOSES and does not speak:
//! whatever needs to be known comes back as [`Notice`], and whoever equips
//! paints it, on their own channel (stderr in the CLI, the log in the TUI,
//! which has the screen taken).
//!
//! What is NOT here, and why: the journal and the policy (the daemon
//! installs them with the engine, embedded decides them via
//! `embedded::engine_in`), the index (consumes the engine, `with_index`),
//! the spool (only whoever syncs), and the `[archive]` limits (the daemon
//! requires them, a frontend degrades them: see
//! [`crate::archive_config::apply`]).

use std::path::Path;
use std::sync::Arc;

use norte_vfs::Provider;

use crate::Engine;

/// Something whoever starts up should know, and that does NOT prevent
/// starting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// `n` orphaned sync plans were swept.
    SpoolsSweeps(usize),
    /// The sweep took some and others refused to be deleted.
    SpoolsAMedias {
        /// Swept.
        removed: usize,
        /// The ones that resisted.
        failed: usize,
        /// Where.
        dir: std::path::PathBuf,
    },
    /// The sweep could not even start.
    UnsweptSpools {
        /// Where.
        dir: std::path::PathBuf,
        /// Why.
        error: String,
    },
    /// No search index: `index.*` will answer `Unsupported`.
    NoIndex(String),
    /// The rename AI provider is not available.
    IaNoAvailable(String),
    /// What the embeddings provider's installation said.
    IaEmbeddings(String),
    /// `[ai]` is not valid.
    IaInvalid(String),
    /// `[ai]` could not be read.
    IaNoCargo(String),
    /// `[archive]` could not be read: continuing with the default limits.
    ArchiveInvalid(String),
}

/// The text for a LOG, untranslated: whoever paints it for a person (the
/// CLI) uses their own Fluent catalog.
impl std::fmt::Display for Notice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SpoolsSweeps(n) => write!(f, "swept {n} orphaned sync plans"),
            Self::SpoolsAMedias {
                removed,
                failed,
                dir,
            } => write!(
                f,
                "swept {removed} orphaned sync plans and {failed} refused to be deleted in {}",
                dir.display()
            ),
            Self::UnsweptSpools { dir, error } => {
                write!(f, "could not sweep {}: {error}", dir.display())
            }
            Self::NoIndex(e) => write!(f, "index not available: {e}"),
            Self::IaNoAvailable(e) => write!(f, "AI provider not available: {e}"),
            Self::IaEmbeddings(w) => f.write_str(w),
            Self::IaInvalid(e) => write!(f, "[ai] invalid: {e}"),
            Self::IaNoCargo(e) => write!(f, "loading [ai] failed: {e}"),
            Self::ArchiveInvalid(e) => write!(f, "[archive] could not be read: {e}"),
        }
    }
}

/// What ended up set, plus what has to be said.
#[derive(Debug, Default)]
pub struct Equipped {
    /// What did not prevent equipping but has to be reported.
    pub notices: Vec<Notice>,
    /// Whether a RENAME AI provider ended up installed. Whoever requires it
    /// (`norte ai rename`) checks this; unconfigured is not a warning,
    /// because AI is opt-in.
    pub ia_renamed: bool,
}

/// Which AI providers to install. Each one resolves ITS OWN secret (keyring,
/// maybe with a system dialog), so only what will actually be used gets
/// installed: `norte ai rename` has no reason to unlock the embeddings key.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Ia {
    /// The rename one (`rename_provider`).
    pub renamed: bool,
    /// The embeddings one (`embed_provider`).
    pub embeddings: bool,
}

impl Ia {
    /// Nothing: `[ai]` isn't even read.
    pub const NOTHING: Self = Self {
        renamed: false,
        embeddings: false,
    };
    /// Both: a long-lived engine (the daemon, the TUI) serves everything.
    pub const ALL: Self = Self {
        renamed: true,
        embeddings: true,
    };
}

/// Equips `engine` with the local provider, the remote connection connector,
/// and the `[ai]` providers `ia` asks for.
///
/// `config_dir` is where the connections and the providers' secrets come
/// from. `[ai]` itself is read from the user's standard layers. AI is
/// opt-in and NEVER fails here: whatever could not be installed is an
/// [`Notice`].
#[tracing::instrument(skip_all, fields(renamed = ia.renamed, embeddings = ia.embeddings))]
pub async fn equipar(engine: &Engine, config_dir: &Path, ia: Ia) -> Equipped {
    let mut done = Equipped::default();
    engine.register_provider(
        Arc::new(norte_vfs_local::LocalProvider::os_root()) as Arc<dyn Provider>
    );
    engine.set_connector(Arc::new(crate::connect::ConnectionManager::new(
        config_dir.to_path_buf(),
    )));
    if ia == Ia::NOTHING {
        return done;
    }
    let layers = norte_config::standard_layers_no_project();
    done.notices
        .extend(equip_ai(engine, config_dir, layers, ia).await);
    done.ia_renamed = ia.renamed && engine.ai_rename_provider().is_some();
    done
}

/// Where an engine's `[ai]` comes from: kept by [`equip_ai`] so
/// [`reload_ai`] can do the same again after Settings writes the file.
#[derive(Debug, Clone)]
pub struct AiSource {
    config_dir: std::path::PathBuf,
    layers: norte_config::Layers,
    ia: Ia,
}

impl AiSource {
    /// Where the providers' keys resolve from.
    pub(crate) fn config_dir(&self) -> &Path {
        &self.config_dir
    }
}

/// Loads `[ai]` from `layers` and installs what `ia` asks for, replacing
/// whatever was installed. Secrets resolve from `config_dir`.
///
/// A file that does not load changes NOTHING installed: the notice says
/// why, and what was working keeps working. A provider that loads but does
/// not build is a notice and is left uninstalled.
#[tracing::instrument(skip_all, fields(chat = ia.renamed, embeddings = ia.embeddings))]
pub async fn equip_ai(
    engine: &Engine,
    config_dir: &Path,
    layers: norte_config::Layers,
    ia: Ia,
) -> Vec<Notice> {
    equip_ai_unless_reloaded(engine, config_dir, layers, ia, None).await
}

/// [`equip_ai`], but with `since` = an [`Engine::ai_epoch`] it installs
/// nothing if an `ai.reload` came after it: the daemon's deferred equip read
/// the file before that reload did, and installing it would undo it.
pub(crate) async fn equip_ai_unless_reloaded(
    engine: &Engine,
    config_dir: &Path,
    layers: norte_config::Layers,
    ia: Ia,
    since: Option<u64>,
) -> Vec<Notice> {
    let mut notices = Vec::new();
    engine.set_ai_source(AiSource {
        config_dir: config_dir.to_path_buf(),
        layers: layers.clone(),
        ia,
    });
    let config = match crate::blocking::spawn_blocking(move || {
        crate::ai::AiConfig::load_from(&layers)
    })
    .await
    {
        Ok(Ok(config)) => config,
        Ok(Err(e)) => return vec![Notice::IaInvalid(e.to_string())],
        Err(e) => return vec![Notice::IaNoCargo(e.to_string())],
    };
    let mut chat = None;
    let mut rename = None;
    if ia.renamed {
        if let Some(pcfg) = config.chat_provider_config().cloned() {
            match crate::ai::resolve_and_build(&pcfg, config_dir.to_path_buf()).await {
                Ok(p) => chat = Some(p),
                Err(e) => notices.push(Notice::IaNoAvailable(e)),
            }
        }
        // Rename and organize keep the provider the reader named for them
        // (ADR 0194): the same one as chat only when both resolve to it.
        let chat_name = config.chat_provider_config().map(|p| p.name.clone());
        match config.rename_provider_config().cloned() {
            Some(pcfg) if Some(&pcfg.name) == chat_name.as_ref() => rename.clone_from(&chat),
            Some(pcfg) => match crate::ai::resolve_and_build(&pcfg, config_dir.to_path_buf()).await
            {
                Ok(p) => rename = Some(p),
                Err(e) => notices.push(Notice::IaNoAvailable(e)),
            },
            None => {}
        }
    }
    let mut embed = None;
    if ia.embeddings {
        if let Some(pcfg) = config.embed_provider_config().cloned() {
            match crate::ai::resolve_and_build(&pcfg, config_dir.to_path_buf()).await {
                Ok(p) => embed = Some(p),
                Err(e) => notices.push(Notice::IaEmbeddings(format!(
                    "warning: embeddings provider unavailable ({e}); \
                     index.embed/search_semantic will return Unsupported"
                ))),
            }
        } else if config.embed_provider.is_some() {
            notices.push(Notice::IaEmbeddings(
                "warning: embed_provider names a provider that does not exist in \
                 [ai.providers]; index.embed/search_semantic will return Unsupported"
                    .to_owned(),
            ));
        }
    }
    if since.is_some_and(|epoch| epoch != engine.ai_epoch()) {
        tracing::info!("[ai] reloaded meanwhile: the startup equip steps aside");
        return notices;
    }
    engine.replace_ai(chat, rename, embed, config);
    notices
}

/// [`equip_ai`] again, from where the engine was last equipped: what
/// `ai.reload` runs after Settings → AI writes `norte.toml`.
pub async fn reload_ai(engine: &Engine) -> Vec<Notice> {
    // After the daemon's own equip; and if that one outlived the wait, the
    // epoch tells it to step aside instead of undoing this reload.
    engine.ai_settled().await;
    engine.bump_ai_epoch();
    let Some(src) = engine.ai_source() else {
        return vec![Notice::IaInvalid(
            "this engine was started without AI; restart it to load [ai]".to_owned(),
        )];
    };
    equip_ai(engine, &src.config_dir, src.layers, src.ia).await
}

/// Opens `config_dir`'s search index and sets it on `engine`; if it doesn't
/// open, returns the engine without it plus the [`Notice`].
pub async fn with_index(engine: Engine, config_dir: &Path, warnings: &mut Vec<Notice>) -> Engine {
    match crate::Index::open(&config_dir.join("index.db")).await {
        Ok(idx) => engine.with_index(Arc::new(idx)),
        Err(e) => {
            warnings.push(Notice::NoIndex(e.to_string()));
            engine
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Ia, Notice, equipar, with_index};

    /// Without AI, `[ai]` isn't touched: no warning, no provider. That's
    /// what a `norte ls` costs, and it has to be nothing.
    #[tokio::test]
    async fn no_ai_means_no_warnings_and_no_provider() {
        let dir = tempfile::tempdir().expect("tempdir");
        let engine = crate::Engine::new();
        let done = equipar(&engine, dir.path(), Ia::NOTHING).await;
        assert!(done.notices.is_empty());
        assert!(!done.ia_renamed);
    }

    fn user_layer(dir: &std::path::Path) -> norte_config::Layers {
        norte_config::Layers {
            dirs: vec![(dir.to_path_buf(), norte_config::Layer::User)],
        }
    }

    const ONE_OLLAMA: &str = "[ai]\nenabled = true\nchat_provider = \"p\"\n\n\
        [ai.providers.p]\nkind = \"ollama\"\nmodel = \"m\"\n";

    /// Settings → AI writes `norte.toml` and asks for a reload; a file that
    /// no longer parses must not take away what was working.
    #[tokio::test]
    async fn reload_over_a_broken_file_keeps_what_was_installed() {
        norte_connect::disable_keyring();
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("norte.toml"), ONE_OLLAMA).expect("write");
        let engine = crate::Engine::new();
        let first = super::equip_ai(&engine, dir.path(), user_layer(dir.path()), Ia::ALL).await;
        assert!(first.is_empty(), "{first:?}");
        assert_eq!(engine.ai_parts().expect("installed").0.id(), "ollama");

        std::fs::write(dir.path().join("norte.toml"), "[ai\n").expect("break it");
        let again = super::reload_ai(&engine).await;
        assert!(
            matches!(again.as_slice(), [Notice::IaInvalid(_)]),
            "{again:?}"
        );
        let (provider, config) = engine.ai_parts().expect("still installed");
        assert_eq!(provider.id(), "ollama");
        assert!(config.enabled, "the config that worked stays");
    }

    /// The daemon's deferred equip read the file BEFORE a reload did: when
    /// it finishes after it, it steps aside instead of undoing the reload.
    #[tokio::test]
    async fn the_startup_equip_steps_aside_for_a_later_reload() {
        norte_connect::disable_keyring();
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("norte.toml"), ONE_OLLAMA).expect("write");
        let engine = crate::Engine::new();
        let started = engine.ai_epoch();
        engine.bump_ai_epoch();
        super::equip_ai_unless_reloaded(
            &engine,
            dir.path(),
            user_layer(dir.path()),
            Ia::ALL,
            Some(started),
        )
        .await;
        assert!(engine.ai_parts().is_none(), "installed over the reload");
        super::equip_ai_unless_reloaded(
            &engine,
            dir.path(),
            user_layer(dir.path()),
            Ia::ALL,
            Some(engine.ai_epoch()),
        )
        .await;
        assert!(engine.ai_parts().is_some(), "with no reload it installs");
    }

    /// Removing the last provider in Settings uninstalls it on reload: a
    /// provider the file no longer names must not keep answering.
    #[tokio::test]
    async fn reload_without_a_provider_uninstalls_it() {
        norte_connect::disable_keyring();
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("norte.toml"), ONE_OLLAMA).expect("write");
        let engine = crate::Engine::new();
        super::equip_ai(&engine, dir.path(), user_layer(dir.path()), Ia::ALL).await;
        std::fs::write(dir.path().join("norte.toml"), "[ai]\nenabled = true\n").expect("write");
        let notices = super::reload_ai(&engine).await;
        assert!(notices.is_empty(), "{notices:?}");
        assert!(engine.ai_parts().is_none());
    }

    /// Rename and organize send file NAMES to the provider the reader named
    /// for that (`rename_provider`), never to the chat one: a local model
    /// chosen to rename must not be swapped for a cloud assistant (ADR 0194).
    #[tokio::test]
    async fn rename_keeps_its_own_provider_beside_chat() {
        norte_connect::disable_keyring();
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            dir.path().join("norte.toml"),
            "[ai]\nenabled = true\nrename_provider = \"seer\"\nchat_provider = \"talker\"\n\n\
             [ai.providers.seer]\nkind = \"ollama\"\nmodel = \"llava\"\nvision = true\n\n\
             [ai.providers.talker]\nkind = \"ollama\"\nmodel = \"m\"\n",
        )
        .expect("write");
        let engine = crate::Engine::new();
        let notices = super::equip_ai(&engine, dir.path(), user_layer(dir.path()), Ia::ALL).await;
        assert!(notices.is_empty(), "{notices:?}");
        let vision = norte_ai::AiCaps::VISION;
        let chat = engine.ai_parts().expect("chat installed").0;
        assert!(!chat.capabilities().contains(vision), "chat is `talker`");
        let rename = engine.ai_rename_provider().expect("rename installed");
        assert!(rename.capabilities().contains(vision), "rename is `seer`");
    }

    /// A reload before anything was equipped has nothing to reload from.
    #[tokio::test]
    async fn reload_before_equipping_says_so() {
        let engine = crate::Engine::new();
        assert!(matches!(
            super::reload_ai(&engine).await.as_slice(),
            [Notice::IaInvalid(_)]
        ));
    }

    /// An index that fails to open does not prevent continuing: the engine
    /// and the warning come back.
    #[tokio::test]
    async fn an_index_that_fails_to_open_is_a_warning() {
        let dir = tempfile::tempdir().expect("tempdir");
        // A DIRECTORY where the file should go: it cannot be opened.
        std::fs::create_dir(dir.path().join("index.db")).expect("mkdir");
        let mut warnings = Vec::new();
        let _engine = with_index(crate::Engine::new(), dir.path(), &mut warnings).await;
        assert!(
            matches!(warnings.as_slice(), [Notice::NoIndex(_)]),
            "{warnings:?}"
        );
    }
}

//! [`Backend`](super::Backend)'s Settings → AI area (1.1.0, ADR 0194): the
//! same five calls in process and over the socket. In process the caller IS
//! the human at the screen, so there is no `human_only` to pass; the checks
//! on names, keys and specs are the daemon's own.

use norte_proto::Error;
use norte_proto::methods::{
    AiKeyOrigin, AiProviderSpec, AiProviderTestParams, AiProviderTestResult, AiStatusResult,
};

use super::Backend;
use crate::Engine;

/// A refused param, as a remote client receives an `INVALID_PARAMS`.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the shape `map_err` hands it; it is only logged"
)]
fn invalid(why: String) -> Error {
    tracing::debug!(why = %why, "AI settings: refused params");
    Error::Internal { panic: false }
}

pub(super) fn config_dir(engine: &Engine) -> std::path::PathBuf {
    crate::ai_settings::config_dir_for(engine, crate::connect::config_dir)
}

impl Backend {
    /// `ai.status`: `[ai]` as loaded, with where each key lives — never
    /// the key.
    ///
    /// # Errors
    /// `Unsupported` from a daemon that does not serve it.
    pub async fn ai_status(&self) -> Result<AiStatusResult, Error> {
        match self {
            Self::Embedded(engine) => {
                Ok(crate::ai_settings::status(engine, &config_dir(engine)).await)
            }
            Self::Remote(r) => r.ai_status().await,
        }
    }

    /// `ai.provider_test`: reach `spec` with `key` (not stored) or the stored
    /// one, and list its models. Dropping the future withdraws the test.
    ///
    /// # Errors
    /// A spec no provider can be built from.
    pub async fn ai_provider_test(
        &self,
        spec: AiProviderSpec,
        key: Option<String>,
    ) -> Result<AiProviderTestResult, Error> {
        match self {
            Self::Embedded(engine) => {
                crate::ai_settings::check_spec(&spec).map_err(invalid)?;
                let key = key
                    .as_deref()
                    .map(crate::ai_settings::check_key)
                    .transpose()
                    .map_err(invalid)?;
                let cfg = engine.ai_config_snapshot();
                let loaded = cfg.providers.iter().find(|l| l.name == spec.name);
                crate::ai_settings::provider_test(
                    &spec,
                    key,
                    loaded,
                    &config_dir(engine),
                    crate::ai_settings::TEST_TIMEOUT,
                )
                .await
                .map_err(invalid)
            }
            Self::Remote(r) => {
                r.ai_provider_test(&AiProviderTestParams {
                    provider: spec,
                    key,
                })
                .await
            }
        }
    }

    /// `ai.secret_set`: store provider `name`'s key.
    ///
    /// # Errors
    /// A bad name or a blank key; no store that can hold it.
    pub async fn ai_secret_set(&self, name: &str, key: &str) -> Result<AiKeyOrigin, Error> {
        match self {
            Self::Embedded(engine) => {
                crate::ai_settings::check_name(name).map_err(invalid)?;
                let key = crate::ai_settings::check_key(key).map_err(invalid)?;
                crate::ai_settings::secret_set(&config_dir(engine), name, &key)
                    .await
                    .map_err(Error::from)
            }
            Self::Remote(r) => r.ai_secret_set(name, key).await,
        }
    }

    /// `ai.secret_forget`: remove provider `name`'s stored key; whether
    /// there was one.
    ///
    /// # Errors
    /// A bad name; a store that refused.
    pub async fn ai_secret_forget(&self, name: &str) -> Result<bool, Error> {
        match self {
            Self::Embedded(engine) => {
                crate::ai_settings::check_name(name).map_err(invalid)?;
                crate::ai_settings::secret_forget(&config_dir(engine), name)
                    .await
                    .map_err(Error::from)
            }
            Self::Remote(r) => r.ai_secret_forget(name).await,
        }
    }

    /// `ai.reload`: re-read `[ai]`; the sentences say what did not install.
    ///
    /// # Errors
    /// `Unsupported` from a daemon that does not serve it.
    pub async fn ai_reload(&self) -> Result<Vec<String>, Error> {
        match self {
            Self::Embedded(engine) => Ok(crate::team::reload_ai(engine)
                .await
                .iter()
                .map(ToString::to_string)
                .collect()),
            Self::Remote(r) => r.ai_reload().await,
        }
    }
}

//! Settings → AI over the wire (1.1.0, ADR 0194): what `ai.status`,
//! `ai.provider_test`, `ai.secret_set`, `ai.secret_forget` and `ai.reload`
//! do. The daemon checks who is asking and the params' shape; this decides.
//!
//! Keys come in and never go out: the status says where a key lives, the
//! test answers with a category, and nothing here logs a key or a value
//! that could contain one.

use std::path::Path;
use std::time::Duration;

use norte_ai::AiCaps;
use norte_connect::{Secret, SecretOrigin, SecretResolver};
use norte_proto::methods::{
    AI_PROVIDER_FIELD_MAX_BYTES, AI_SECRET_MAX_BYTES, AiKeyOrigin, AiModel, AiProviderSpec,
    AiProviderStatus, AiProviderTestResult, AiStatusResult, AiTestReason, ai_provider_name_ok,
};

use crate::Engine;
use crate::ai::AiProviderConfig;

/// How long `ai.provider_test` waits for a provider to list its models.
pub const TEST_TIMEOUT: Duration = Duration::from_secs(10);

/// Where AI keys resolve and are stored: the directory `[ai]` was equipped
/// from, else `fallback()` (the daemon's or the process's config root).
pub(crate) fn config_dir_for(
    engine: &Engine,
    fallback: impl FnOnce() -> std::path::PathBuf,
) -> std::path::PathBuf {
    engine
        .ai_source()
        .map_or_else(fallback, |s| s.config_dir().to_path_buf())
}

/// The keyring account (and `secrets.age` entry) of provider `name`.
fn account(name: &str) -> String {
    format!("ai:{name}")
}

/// Refuses a provider name the config table, the keyring account and the
/// environment variable cannot all hold.
///
/// # Errors
/// What is wrong, for `INVALID_PARAMS`.
pub fn check_name(name: &str) -> Result<(), String> {
    if ai_provider_name_ok(name) {
        Ok(())
    } else {
        Err("a provider name is 1 to 32 of a-z, 0-9, '_' and '-'".to_owned())
    }
}

/// The key as it is stored: trimmed, never blank, bounded.
///
/// # Errors
/// What is wrong, for `INVALID_PARAMS` — never the key itself.
pub fn check_key(key: &str) -> Result<Secret, String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("the key is blank".to_owned());
    }
    if key.len() > AI_SECRET_MAX_BYTES {
        return Err(format!("a key is at most {AI_SECRET_MAX_BYTES} bytes"));
    }
    Ok(Secret::new(key.to_owned()))
}

/// The spec's name and field sizes.
///
/// # Errors
/// What is wrong, for `INVALID_PARAMS`.
pub fn check_spec(spec: &AiProviderSpec) -> Result<(), String> {
    check_name(&spec.name)?;
    let long = [Some(&spec.kind), Some(&spec.model), spec.base_url.as_ref()]
        .into_iter()
        .flatten()
        .any(|f| f.len() > AI_PROVIDER_FIELD_MAX_BYTES);
    if long {
        return Err(format!(
            "kind, model and base_url are at most {AI_PROVIDER_FIELD_MAX_BYTES} bytes"
        ));
    }
    Ok(())
}

/// `[ai]` as the engine has it loaded, with where each key lives.
#[tracing::instrument(skip_all)]
pub async fn status(engine: &Engine, config_dir: &Path) -> AiStatusResult {
    engine.ai_settled().await;
    let cfg = engine.ai_config_snapshot();
    let resolver = SecretResolver::new(config_dir);
    let mut providers = Vec::with_capacity(cfg.providers.len());
    for p in &cfg.providers {
        let acc = account(&p.name);
        let key = match resolver.resolve_with_origin(&acc, &acc).await {
            Ok(Some((_, origin))) => key_origin(origin),
            Ok(None) => AiKeyOrigin::Missing,
            Err(_) => AiKeyOrigin::Unreadable,
        };
        let (is_local, caps) = crate::ai::build_provider(p, None)
            .map_or((false, AiCaps::empty()), |b| {
                (b.is_local(), b.capabilities())
            });
        providers.push(AiProviderStatus {
            name: p.name.clone(),
            kind: p.kind.clone(),
            model: p.model.clone(),
            base_url: p.base_url.clone(),
            is_local,
            reads_documents: caps.contains(AiCaps::DOCUMENTS),
            reads_images: caps.contains(AiCaps::VISION),
            key,
        });
    }
    let name = |p: Option<&AiProviderConfig>| p.map(|p| p.name.clone());
    AiStatusResult {
        enabled: cfg.enabled,
        local_only: cfg.local_only,
        chat: name(cfg.chat_provider_config()),
        documents: name(cfg.document_provider_config()),
        embed: name(cfg.embed_provider_config()),
        max_output_tokens: cfg.max_output_tokens,
        providers,
    }
}

/// Reaches `spec` and lists its models, with `key` (already checked by
/// [`check_key`]) or, absent, the stored key of `spec.name`. Nothing is
/// stored. Bounded by `timeout`.
///
/// The stored key goes only where it already goes: when `loaded` — the
/// provider of that name as `[ai]` has it — has the spec's kind and base
/// URL. A spec that points elsewhere is tested with no key at all, so the
/// call cannot be used to send a stored key to an endpoint of the caller's
/// choosing; a cloud endpoint then answers `auth`, and Settings asks for the
/// key again.
///
/// # Errors
/// A spec no provider can be built from (unknown kind, `openai-compat`
/// with no base URL), for `INVALID_PARAMS`.
#[tracing::instrument(skip_all)]
pub async fn provider_test(
    spec: &AiProviderSpec,
    key: Option<Secret>,
    loaded: Option<&AiProviderConfig>,
    config_dir: &Path,
    timeout: Duration,
) -> Result<AiProviderTestResult, String> {
    let cfg = AiProviderConfig {
        name: spec.name.clone(),
        kind: spec.kind.clone(),
        model: spec.model.clone(),
        base_url: spec.base_url.clone(),
        caps: norte_ai::CapsOverride {
            documents: spec.documents,
            vision: spec.vision,
        },
    };
    let same_endpoint = loaded
        .is_some_and(|l| l.name == spec.name && l.kind == spec.kind && l.base_url == spec.base_url);
    let key = if key.is_some() || !same_endpoint {
        key
    } else {
        let acc = account(&spec.name);
        // A stored key that cannot be read is not "no key": sending nothing
        // would test a different thing than what was asked.
        let Ok(stored) = SecretResolver::new(config_dir).resolve(&acc, &acc).await else {
            return Ok(AiProviderTestResult::Failed {
                reason: AiTestReason::KeyUnreadable,
            });
        };
        stored
    };
    let provider = crate::ai::build_provider(&cfg, key)?;
    let reason = match tokio::time::timeout(timeout, provider.list_models()).await {
        Err(_) => AiTestReason::Timeout,
        Ok(Err(e)) => test_reason(&e),
        Ok(Ok(models)) => {
            let caps = provider.capabilities();
            return Ok(AiProviderTestResult::Ok {
                models: models.into_iter().map(|m| AiModel { id: m.id }).collect(),
                reads_documents: caps.contains(AiCaps::DOCUMENTS),
                reads_images: caps.contains(AiCaps::VISION),
                is_local: provider.is_local(),
            });
        }
    };
    Ok(AiProviderTestResult::Failed { reason })
}

/// Stores `key` (checked by [`check_key`]) for provider `name`.
///
/// # Errors
/// No keyring and no `secrets.age` passphrase, or a store that failed.
#[tracing::instrument(skip_all, fields(name = %name))]
pub async fn secret_set(
    config_dir: &Path,
    name: &str,
    key: &Secret,
) -> Result<AiKeyOrigin, norte_connect::ConnectError> {
    let origin = SecretResolver::new(config_dir)
        .store(&account(name), key)
        .await?;
    Ok(key_origin(origin))
}

/// Removes provider `name`'s stored key; whether there was one.
///
/// # Errors
/// A `secrets.age` that exists and cannot be rewritten.
#[tracing::instrument(skip_all, fields(name = %name))]
pub async fn secret_forget(
    config_dir: &Path,
    name: &str,
) -> Result<bool, norte_connect::ConnectError> {
    SecretResolver::new(config_dir).forget(&account(name)).await
}

fn key_origin(o: SecretOrigin) -> AiKeyOrigin {
    match o {
        SecretOrigin::Env => AiKeyOrigin::Env,
        SecretOrigin::Keyring => AiKeyOrigin::Keyring,
        SecretOrigin::AgeFile => AiKeyOrigin::Age,
        // Only connections remember a typed secret for the session; an
        // `ai:` account never does, and `Unknown` is receive-only.
        SecretOrigin::Session => AiKeyOrigin::Missing,
    }
}

/// The closed category of a failed test. Another status and any `AiError`
/// added later read as `other`; `unknown` is receive-only.
fn test_reason(e: &norte_ai::AiError) -> AiTestReason {
    use norte_ai::AiError as A;
    match e {
        A::Auth => AiTestReason::Auth,
        A::Transport(_) => AiTestReason::Network,
        A::Http { status: 404, .. } => AiTestReason::NotFound,
        A::Protocol(_) => AiTestReason::Protocol,
        A::RateLimited { .. } => AiTestReason::RateLimited,
        _ => AiTestReason::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RF 3: a provider that accepts the connection and never answers is
    /// `timeout`, and the test returns when the timeout says, not when the
    /// provider decides.
    #[tokio::test]
    async fn a_provider_that_never_answers_is_timeout() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let base = format!("http://{}", listener.local_addr().expect("addr"));
        // Accepts and holds the socket open, saying nothing.
        let _hold = tokio::spawn(async move {
            let (sock, _) = listener.accept().await.expect("accept");
            std::future::pending::<()>().await;
            drop(sock);
        });
        let spec = AiProviderSpec {
            name: "lan".into(),
            kind: "openai-compat".into(),
            model: "m".into(),
            base_url: Some(base),
            documents: None,
            vision: None,
        };
        let dir = tempfile::tempdir().expect("tempdir");
        let started = std::time::Instant::now();
        let r = provider_test(
            &spec,
            Some(Secret::new("sk".into())),
            None,
            dir.path(),
            Duration::from_millis(300),
        )
        .await
        .expect("builds");
        assert_eq!(
            r,
            AiProviderTestResult::Failed {
                reason: AiTestReason::Timeout
            }
        );
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_404_is_not_found_a_429_rate_limited_and_a_500_other() {
        use norte_ai::AiError as A;
        assert_eq!(
            test_reason(&A::Http {
                status: 404,
                detail: None
            }),
            AiTestReason::NotFound
        );
        assert_eq!(
            test_reason(&A::RateLimited { retry_after: None }),
            AiTestReason::RateLimited
        );
        assert_eq!(
            test_reason(&A::Http {
                status: 500,
                detail: None
            }),
            AiTestReason::Other
        );
    }

    #[test]
    fn a_key_is_trimmed_and_never_blank() {
        assert_eq!(check_key(" sk-1\n").expect("ok").expose(), "sk-1");
        assert!(check_key(" \t\n").is_err());
        assert!(check_key(&"k".repeat(AI_SECRET_MAX_BYTES + 1)).is_err());
    }

    /// An unknown kind is the caller's mistake, said before anything is
    /// reached.
    #[tokio::test]
    async fn an_unknown_kind_is_an_error_not_a_failed_test() {
        norte_connect::disable_keyring();
        let dir = tempfile::tempdir().expect("tempdir");
        let spec = AiProviderSpec {
            name: "x".into(),
            kind: "telepathy".into(),
            model: "m".into(),
            base_url: None,
            documents: None,
            vision: None,
        };
        assert!(
            provider_test(&spec, None, None, dir.path(), TEST_TIMEOUT)
                .await
                .is_err()
        );
    }
}

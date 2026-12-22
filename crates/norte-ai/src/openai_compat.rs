//! OpenAI-compatible provider (ADR 0031): `/v1/chat/completions` (SSE) and
//! `/v1/embeddings`. Covers `OpenAI`, llama.cpp server, vLLM, Groq… The api
//! key is INJECTED as a [`norte_connect::Secret`] (zeroizing, redacted
//! `Debug`) and is never logged (rule 10).

use async_trait::async_trait;
use norte_connect::Secret;
use serde_json::{Value, json};

use crate::http::{self, WireEvent};
use crate::provider::{
    AiCaps, AiError, AiProvider, AttachLimits, ChatRequest, ChatRole, ChatStream, ModelInfo,
};

/// Generic client for an OpenAI-compatible API.
///
/// - `capabilities()` = `STREAMING | EMBEDDINGS | JSON_OUTPUT` (plus
///   documents and vision for models known to read them).
/// - `is_local()` = only a KEYLESS server on loopback (ADR 0197): a server
///   on this machine that asks for a key is usually a gateway to the cloud
///   (`LiteLLM`, a tunnel), so it does not pass `local_only`.
/// - With no secret, a remote server gets [`AiError::Auth`] before anything
///   is sent; a loopback one is called with no `Authorization`.
///
/// # Examples
/// ```
/// use norte_ai::AiProvider as _;
/// use norte_ai::openai_compat::OpenAiCompatProvider;
/// use norte_connect::Secret;
///
/// let local = OpenAiCompatProvider::new(
///     "http://localhost:8080".to_string(),
///     "qwen".to_string(),
///     None,
/// );
/// assert_eq!(local.id(), "openai-compat");
/// assert!(local.is_local());
/// let gateway = OpenAiCompatProvider::new(
///     "http://localhost:4000".to_string(),
///     "gpt-4o".to_string(),
///     Some(Secret::new("sk-litellm".to_string())),
/// );
/// assert!(!gateway.is_local());
/// ```
#[derive(Debug, Clone)]
pub struct OpenAiCompatProvider {
    base_url: String,
    model: String,
    credential: Credential,
    /// `openai-compat`, or `vertex` when the bearer comes from `gcloud`.
    id: &'static str,
    client: reqwest::Client,
}

/// Where the bearer comes from. The derived Debug is safe: `Secret`
/// redacts its content (rule 10).
#[derive(Debug, Clone)]
enum Credential {
    /// An API key the core injected (`None`: there is none).
    Key(Option<Secret>),
    /// A Google access token from `gcloud auth print-access-token` (Vertex
    /// AI): it expires in an hour, so it is minted on demand and reused
    /// while fresh — there is no key to store.
    Gcloud {
        program: std::path::PathBuf,
        cache: std::sync::Arc<std::sync::Mutex<Option<(Secret, std::time::Instant)>>>,
    },
}

/// How long a minted access token is reused. Short on purpose: `gcloud`
/// prints ITS cached token, which may have minutes left, and an account
/// switch or a revoke must not be ignored for long. Asking `gcloud` again is
/// cheap — it answers from its own cache.
const TOKEN_REUSE: std::time::Duration = std::time::Duration::from_mins(5);
/// `gcloud` answers in well under a second when logged in; one asking for
/// a browser login never answers, and a Test must not wait on it.
const GCLOUD_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

impl OpenAiCompatProvider {
    /// Builds the provider. `base_url` is MANDATORY (there is no reasonable
    /// default: `https://api.openai.com`, `http://localhost:8080`…); the
    /// secret arrives INJECTED by the core.
    #[must_use]
    pub fn new(base_url: String, model: String, secret: Option<Secret>) -> Self {
        Self::with(base_url, model, Credential::Key(secret), "openai-compat")
    }

    /// Vertex AI's OpenAI-compatible endpoint
    /// (`…/v1/projects/<p>/locations/<l>/endpoints/openapi`), authenticated
    /// with the access token `gcloud auth print-access-token` prints:
    /// `NORTE_GCLOUD` names the program, `gcloud` on the PATH otherwise.
    #[must_use]
    pub fn vertex(base_url: String, model: String) -> Self {
        let program = std::env::var_os("NORTE_GCLOUD")
            .filter(|p| !p.is_empty())
            .map_or_else(
                || std::path::PathBuf::from("gcloud"),
                std::path::PathBuf::from,
            );
        Self::vertex_with_gcloud(base_url, model, program)
    }

    /// [`Self::vertex`] with the `gcloud` program given.
    #[must_use]
    pub fn vertex_with_gcloud(
        base_url: String,
        model: String,
        program: std::path::PathBuf,
    ) -> Self {
        let credential = Credential::Gcloud {
            program,
            cache: std::sync::Arc::default(),
        };
        Self::with(base_url, model, credential, "vertex")
    }

    fn with(mut base_url: String, model: String, credential: Credential, id: &'static str) -> Self {
        // Normalized IN PLACE (consuming the received String).
        while base_url.ends_with('/') {
            base_url.pop();
        }
        Self {
            base_url,
            model,
            credential,
            id,
            client: crate::http::client(),
        }
    }

    /// The API root the endpoints hang from: the base itself when it already
    /// names a version (`/v1`, `/v1beta/openai`, `/api/v1`), otherwise the
    /// base plus `/v1` — what every saved `openai-compat` base expects.
    pub(crate) fn api_root(&self) -> String {
        let versioned = reqwest::Url::parse(&self.base_url).is_ok_and(|u| {
            u.path_segments().into_iter().flatten().any(|s| {
                s.strip_prefix('v')
                    .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
            })
        });
        if versioned {
            self.base_url.clone()
        } else {
            format!("{}/v1", self.base_url)
        }
    }

    /// `req` with its bearer: the key, a fresh `gcloud` token, or — only
    /// for a server on THIS machine — none at all. Otherwise
    /// [`AiError::Auth`] (fail-closed: with no credential nothing leaves).
    async fn authed(
        &self,
        req: reqwest::RequestBuilder,
    ) -> Result<reqwest::RequestBuilder, AiError> {
        match self.bearer().await {
            Ok(secret) => Ok(req.bearer_auth(secret.expose())),
            Err(AiError::Auth)
                if matches!(self.credential, Credential::Key(None))
                    && is_loopback(&self.base_url) =>
            {
                Ok(req)
            }
            Err(e) => Err(e),
        }
    }

    /// The bearer, or [`AiError::Auth`] if there is none.
    async fn bearer(&self) -> Result<Secret, AiError> {
        match &self.credential {
            Credential::Key(key) => key.clone().ok_or(AiError::Auth),
            Credential::Gcloud { program, cache } => {
                if let Some((token, at)) = cache.lock().ok().and_then(|c| c.clone())
                    && at.elapsed() < TOKEN_REUSE
                {
                    return Ok(token);
                }
                let token = mint_token(program).await?;
                if let Ok(mut c) = cache.lock() {
                    *c = Some((token.clone(), std::time::Instant::now()));
                }
                Ok(token)
            }
        }
    }

    /// A chat request. Separate from `chat` so it can be repeated without
    /// the contract when the server rejects it.
    async fn send(&self, req: &ChatRequest) -> Result<reqwest::Response, AiError> {
        let body = self.build_body(req)?;
        let post = self
            .client
            .post(format!("{}/chat/completions", self.api_root()));
        let resp = self
            .authed(post)
            .await?
            .json(&body)
            .send()
            .await
            .map_err(|e| http::transport(&e))?;
        http::check_status(resp).await
    }

    /// `/v1/chat/completions` body: `req.system` is prepended as a message
    /// with role `system` (the `OpenAI` dialect accepts it inline).
    fn build_body(&self, req: &ChatRequest) -> Result<Value, AiError> {
        http::validate_turns(req)?;
        let mut messages = Vec::new();
        if let Some(s) = &req.system {
            messages.push(json!({"role": "system", "content": s}));
        }
        for m in &req.messages {
            let role = match m.role {
                ChatRole::System => "system",
                ChatRole::User => "user",
                ChatRole::Assistant => "assistant",
            };
            if m.attachments.is_empty() {
                messages.push(json!({"role": role, "content": m.content}));
                continue;
            }
            let mut content: Vec<Value> = m
                .attachments
                .iter()
                .map(|a| {
                    let url = format!("data:{};base64,{}", a.mime, a.base64());
                    if a.is_document() {
                        json!({"type": "file", "file": {"filename": a.name, "file_data": url}})
                    } else {
                        json!({"type": "image_url", "image_url": {"url": url}})
                    }
                })
                .collect();
            content.push(json!({"type": "text", "text": m.content}));
            messages.push(json!({"role": role, "content": content}));
        }
        let mut body = json!({
            "model": self.model,
            "stream": true,
            "messages": messages,
        });
        if let Some(n) = req.max_tokens {
            // OpenAI's own API: its current models (GPT-5 on, the o-series)
            // refuse `max_tokens` with a 400 and take only
            // `max_completion_tokens`, which every model there accepts. The
            // other compatible servers keep the name they all understand.
            let field = if is_official(&self.base_url) {
                "max_completion_tokens"
            } else {
                "max_tokens"
            };
            body[field] = json!(n);
        }
        // The typed-output contract, in THIS API's mechanism: it is not
        // `output_config` like Anthropic's, it is `response_format`, and
        // here the contract's name does travel because the field requires
        // it.
        //
        // `strict: true` is what turns the schema into a contract instead of
        // a suggestion. A compatible server that does not understand it
        // still answers with text: that is why local validation is not
        // optional.
        if let Some(contract) = &req.json_schema {
            body["response_format"] = json!({
                "type": "json_schema",
                "json_schema": {
                    "name": contract.name,
                    "schema": contract.schema,
                    "strict": true,
                }
            });
        }
        Ok(body)
    }
}

/// `true` only for `OpenAI`'s own API, by HOST: a look-alike host or a
/// local server is not known well enough to declare what its models read.
fn is_official(base_url: &str) -> bool {
    reqwest::Url::parse(base_url)
        .ok()
        .and_then(|u| {
            u.host_str()
                .map(|h| h.eq_ignore_ascii_case("api.openai.com"))
        })
        .unwrap_or(false)
}

/// A server on THIS machine: `localhost` or a loopback address. Only there
/// may a request go out without a key — nothing leaves the machine.
fn is_loopback(base_url: &str) -> bool {
    reqwest::Url::parse(base_url).ok().is_some_and(|u| {
        u.host_str().is_some_and(|h| {
            h.eq_ignore_ascii_case("localhost")
                || h.trim_start_matches('[')
                    .trim_end_matches(']')
                    .parse::<std::net::IpAddr>()
                    .is_ok_and(|ip| ip.is_loopback())
        })
    })
}

/// Whether `base` is Vertex AI's own host over TLS —
/// `https://aiplatform.googleapis.com` or a regional
/// `https://<region>-aiplatform.googleapis.com`, with no user info. The only
/// places a Vertex access token may go: it is the user's whole Google Cloud
/// identity for an hour (ADR 0197).
///
/// ```
/// use norte_ai::openai_compat::is_vertex_endpoint;
/// assert!(is_vertex_endpoint("https://us-central1-aiplatform.googleapis.com/v1/x"));
/// assert!(!is_vertex_endpoint("http://aiplatform.googleapis.com/v1/x"));
/// assert!(!is_vertex_endpoint("https://evil.example/v1/x"));
/// ```
#[must_use]
pub fn is_vertex_endpoint(base: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(base) else {
        return false;
    };
    let host = u.host_str().unwrap_or_default().to_ascii_lowercase();
    let region_ok = |r: &str| {
        !r.is_empty()
            && r.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    };
    u.scheme() == "https"
        && u.username().is_empty()
        && u.password().is_none()
        && (host == "aiplatform.googleapis.com"
            || host
                .strip_suffix("-aiplatform.googleapis.com")
                .is_some_and(region_ok))
}

/// Google's endpoints (Gemini on AI Studio, Vertex AI): every current
/// Gemini model reads PDFs and images.
fn is_google_gemini(base_url: &str, model: &str) -> bool {
    let google = reqwest::Url::parse(base_url).ok().is_some_and(|u| {
        u.host_str().is_some_and(|h| {
            let h = h.to_ascii_lowercase();
            h == "generativelanguage.googleapis.com" || h.ends_with("aiplatform.googleapis.com")
        })
    });
    google && model.contains("gemini")
}

/// `gcloud auth print-access-token`: no shell, no stdin, bounded. Any
/// failure — not installed, not logged in, a login prompt — is `Auth`.
async fn mint_token(program: &std::path::Path) -> Result<Secret, AiError> {
    let run = tokio::process::Command::new(program)
        .args(["auth", "print-access-token"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .output();
    let out = match tokio::time::timeout(GCLOUD_TIMEOUT, run).await {
        Ok(Ok(out)) if out.status.success() => out,
        _ => return Err(AiError::Auth),
    };
    // The raw stdout is wiped on drop; only the `Secret` keeps a copy.
    let raw = zeroize::Zeroizing::new(out.stdout);
    let token = std::str::from_utf8(&raw).map_err(|_| AiError::Auth)?.trim();
    if token.is_empty() {
        return Err(AiError::Auth);
    }
    Ok(Secret::new(token.to_owned()))
}

/// The `OpenAI` families that take PDFs and images: GPT-4o, 4.1, 5 and the
/// o-series. GPT-3.5 and the first GPT-4 take neither.
fn reads_files(model: &str) -> bool {
    ["gpt-4o", "gpt-4.1", "gpt-5", "o1", "o3", "o4"]
        .iter()
        .any(|f| model.starts_with(f))
}

/// Interprets ONE SSE line from `/v1/chat/completions`: the delta is
/// `.choices[0].delta.content` (content-less chunks — role, tool calls,
/// usage — are skipped); `data: [DONE]` ends it; `.error` →
/// [`AiError::Protocol`].
fn parse_line(line: &str) -> Result<WireEvent, AiError> {
    let Some(payload) = http::sse_data(line) else {
        return Ok(WireEvent::Skip);
    };
    if payload.trim() == "[DONE]" {
        return Ok(WireEvent::Stop);
    }
    let v: Value = serde_json::from_str(payload)
        .map_err(|e| AiError::Protocol(format!("invalid SSE data: {e}")))?;
    if let Some(err) = v.get("error") {
        let msg = err
            .pointer("/message")
            .and_then(Value::as_str)
            .map_or_else(|| err.to_string(), ToString::to_string);
        return Err(AiError::Protocol(msg));
    }
    match v
        .pointer("/choices/0/delta/content")
        .and_then(Value::as_str)
    {
        Some(t) if !t.is_empty() => Ok(WireEvent::Delta(t.to_string())),
        _ => Ok(WireEvent::Skip),
    }
}

/// `/v1/embeddings` response.
#[derive(serde::Deserialize)]
struct EmbeddingsResponse {
    data: Vec<EmbeddingItem>,
}

/// One vector from `/v1/embeddings`'s response (in input order).
#[derive(serde::Deserialize)]
struct EmbeddingItem {
    embedding: Vec<f32>,
}

#[async_trait]
impl AiProvider for OpenAiCompatProvider {
    fn id(&self) -> &'static str {
        self.id
    }

    fn capabilities(&self) -> AiCaps {
        let caps = AiCaps::STREAMING | AiCaps::EMBEDDINGS | AiCaps::JSON_OUTPUT;
        if (is_official(&self.base_url) && reads_files(&self.model))
            || is_google_gemini(&self.base_url, &self.model)
        {
            caps | AiCaps::DOCUMENTS | AiCaps::VISION
        } else {
            caps
        }
    }

    /// Gemini (ai.google.dev/gemini-api/docs/image-understanding): PNG, JPEG,
    /// WebP, HEIC/HEIF — no GIF — and 20 MB a whole inline request, so 15
    /// MiB of file once base64 grows it. `OpenAI`
    /// (platform.openai.com/docs/guides/images-vision): PNG, JPEG, WebP and
    /// still GIF, 20 MB an image; 32 MB of file input. Any other
    /// compatible service: the common ground.
    fn attach_limits(&self) -> AttachLimits {
        if is_google_gemini(&self.base_url, &self.model) {
            AttachLimits {
                image_mimes: &["image/png", "image/jpeg", "image/webp"],
                image_max: 15 * 1024 * 1024,
                pdf_max: 15 * 1024 * 1024,
            }
        } else if is_official(&self.base_url) {
            AttachLimits {
                image_max: 20 * 1024 * 1024,
                ..AttachLimits::default()
            }
        } else {
            AttachLimits::default()
        }
    }

    fn is_local(&self) -> bool {
        // A KEYLESS server on loopback (LM Studio, llama.cpp): nothing leaves
        // the machine. One that asks for a key is usually a gateway that
        // forwards to the cloud, so it is not local (ADR 0197).
        matches!(self.credential, Credential::Key(None)) && is_loopback(&self.base_url)
    }

    #[tracing::instrument(level = "debug", skip_all, fields(provider = "openai-compat"))]
    async fn chat(&self, req: ChatRequest) -> Result<ChatStream, AiError> {
        let resp = match self.send(&req).await {
            Ok(r) => r,
            // "OpenAI-compatible" is a name, not a guarantee: on the other
            // side there are servers that do not know `response_format` or
            // that reject `strict`, and answer 400. Without this, enabling
            // typed output turned a working feature into an opaque error.
            //
            // ONE retry, and only with a contract and only on a 400 —the
            // "your request is no good to me" status—: a 500 is not retried
            // without a contract because it says nothing about the
            // contract, and retrying blindly is spending the reader's quota
            // to fail again.
            Err(AiError::Http { status: 400, .. }) if req.json_schema.is_some() => {
                tracing::info!(
                    provider = "openai-compat",
                    "the server rejected typed output; retrying without the contract"
                );
                let mut without_contract = req.clone();
                without_contract.json_schema = None;
                self.send(&without_contract).await?
            }
            Err(e) => return Err(e),
        };
        // The returned stream owns the body: dropping it aborts the HTTP
        // request (rule 3, drop-based cancellation).
        Ok(http::delta_stream(resp, parse_line))
    }

    #[tracing::instrument(level = "debug", skip_all, fields(provider = "openai-compat"))]
    async fn embed(&self, inputs: &[String]) -> Result<Vec<Vec<f32>>, AiError> {
        let body = json!({ "model": self.model, "input": inputs });
        let post = self.client.post(format!("{}/embeddings", self.api_root()));
        let resp = self
            .authed(post)
            .await?
            .json(&body)
            .send()
            .await
            .map_err(|e| http::transport(&e))?;
        let resp = http::check_status(resp).await?;
        let raw = resp.bytes().await.map_err(|e| http::transport(&e))?;
        let parsed: EmbeddingsResponse = serde_json::from_slice(&raw)
            .map_err(|e| AiError::Protocol(format!("invalid /v1/embeddings response: {e}")))?;
        Ok(parsed.data.into_iter().map(|d| d.embedding).collect())
    }

    /// `GET /v1/models`: what this key can use (Settings → AI → Test).
    async fn list_models(&self) -> Result<Vec<ModelInfo>, AiError> {
        let get = self.client.get(format!("{}/models", self.api_root()));
        let req = self.authed(get).await?;
        http::model_ids(req, "data", "id").await
    }
}

#[cfg(test)]
mod tests {
    use futures::StreamExt;

    use super::*;
    use crate::http::testutil::{response, serve_once, serve_seq};
    use crate::provider::ChatMessage;

    /// `chat()` must fail at setup time (`ChatStream` is not `Debug`, so
    /// `unwrap_err` does not apply).
    async fn chat_err(p: &OpenAiCompatProvider, req: ChatRequest) -> AiError {
        match p.chat(req).await {
            Ok(_) => panic!("expected a setup error"),
            Err(e) => e,
        }
    }

    fn provider(base_url: &str, secret: Option<&str>) -> OpenAiCompatProvider {
        OpenAiCompatProvider::new(
            base_url.to_string(),
            "gpt-test".to_string(),
            secret.map(|s| Secret::new(s.to_string())),
        )
    }

    /// Happy SSE: chunks with no `content` (initial role, usage) are
    /// skipped, `data: [DONE]` ends it, and the request carries the bearer
    /// and the system.
    #[tokio::test]
    async fn chat_concatenates_skipping_content_less_chunks() {
        let body = [
            r#"data: {"choices":[{"delta":{"role":"assistant"}}]}"#,
            "",
            r#"data: {"choices":[{"delta":{"content":"He"}}]}"#,
            "",
            r#"data: {"choices":[{"delta":{"content":"llo"}}]}"#,
            "",
            r#"data: {"choices":[{"delta":{},"finish_reason":"stop"}]}"#,
            "",
            "data: [DONE]",
            "",
        ]
        .join("\n");
        let srv = serve_once(response(200, "OK", &[], &body)).await;
        let p = provider(&srv.base_url, Some("sk-oa-1"));
        let mut req = ChatRequest::new(vec![ChatMessage::user("hello")]);
        req.system = Some("dry tone".to_string());
        let stream = p.chat(req).await.unwrap();
        let parts: Vec<String> = stream.map(Result::unwrap).collect().await;
        assert_eq!(parts.concat(), "Hello");

        let raw = srv.request().await;
        assert!(raw.contains("POST /v1/chat/completions"), "{raw}");
        assert!(raw.contains("authorization: Bearer sk-oa-1"), "{raw}");
        assert!(
            raw.contains(r#"{"content":"dry tone","role":"system"}"#),
            "{raw}"
        );
        // With no contract, none is invented.
        assert!(!raw.contains("response_format"), "{raw}");
    }

    /// **The contract travels in `response_format`, with its name and
    /// `strict`.**
    ///
    /// This path is UNCONDITIONAL —there is no model list that would hold
    /// against an arbitrary server— which is why its fixture matters more
    /// than Anthropic's: it is the one that points at other people's
    /// machines.
    #[tokio::test]
    async fn the_contract_travels_in_response_format() {
        let body = ["data: [DONE]", ""].join("\n");
        let srv = serve_once(response(200, "OK", &[], &body)).await;
        let p = provider(&srv.base_url, Some("sk-oa-1"));
        let mut req = ChatRequest::new(vec![ChatMessage::user("hello")]);
        req.json_schema = Some(crate::provider::JsonContract::new(
            "norte_rename_plan",
            json!({"type": "object", "additionalProperties": false}),
        ));
        let stream = p.chat(req).await.unwrap();
        let _: Vec<_> = stream.collect().await;

        let raw = srv.request().await;
        assert!(raw.contains(r#""response_format""#), "{raw}");
        assert!(raw.contains(r#""type":"json_schema""#), "{raw}");
        // The name travels: this mechanism requires it, unlike Anthropic's.
        assert!(raw.contains(r#""name":"norte_rename_plan""#), "{raw}");
        // And `strict`, which is what turns it into a contract rather than a
        // suggestion.
        assert!(raw.contains(r#""strict":true"#), "{raw}");
    }

    /// **A server that rejects the contract with 400 does not break the
    /// feature.**
    ///
    /// "OpenAI-compatible" is a name, not a guarantee: on the other side
    /// there could be a server that does not know `response_format`.
    /// Without this retry, enabling typed output turned a rename that
    /// worked into an opaque error — and ADR 0088 acknowledged it without
    /// fixing it.
    #[tokio::test]
    async fn a_400_on_the_contract_retries_without_it() {
        let ok = ["data: [DONE]", ""].join("\n");
        let srv = serve_seq(vec![
            response(
                400,
                "Bad Request",
                &[],
                r#"{"error":"unknown response_format"}"#,
            ),
            response(200, "OK", &[], &ok),
        ])
        .await;
        let p = provider(&srv.base_url, Some("sk-oa-1"));
        let mut req = ChatRequest::new(vec![ChatMessage::user("hello")]);
        req.json_schema = Some(crate::provider::JsonContract::new("plan", json!({})));

        let stream = p.chat(req).await.expect("the retry pulls through");
        let _: Vec<_> = stream.collect().await;

        let reqs = srv.requests().await;
        assert_eq!(reqs.len(), 2, "one rejection, one retry");
        assert!(reqs[0].contains("response_format"), "{}", reqs[0]);
        // And the second goes WITHOUT the contract: repeating the same thing
        // would be spending the reader's quota to fail again.
        assert!(!reqs[1].contains("response_format"), "{}", reqs[1]);
    }

    /// But a 500 is NOT retried without the contract: it says nothing about
    /// the contract.
    #[tokio::test]
    async fn a_500_is_not_retried() {
        let srv = serve_seq(vec![response(500, "Server Error", &[], "boom")]).await;
        let p = provider(&srv.base_url, Some("sk-oa-1"));
        let mut req = ChatRequest::new(vec![ChatMessage::user("hello")]);
        req.json_schema = Some(crate::provider::JsonContract::new("plan", json!({})));

        assert!(matches!(
            chat_err(&p, req).await,
            AiError::Http { status: 500, .. }
        ));
        assert_eq!(srv.requests().await.len(), 1, "a single round trip");
    }

    /// `/v1/embeddings`: extracts the vectors in order.
    #[tokio::test]
    async fn embed_extracts_in_order() {
        let body = r#"{"object":"list","data":[{"index":0,"embedding":[0.5]},{"index":1,"embedding":[1.5,2.5]}]}"#;
        let srv = serve_once(response(200, "OK", &[], body)).await;
        let p = provider(&srv.base_url, Some("sk"));
        let vecs = p
            .embed(&["one".to_string(), "two".to_string()])
            .await
            .unwrap();
        assert_eq!(vecs, vec![vec![0.5], vec![1.5, 2.5]]);
    }

    #[tokio::test]
    async fn a_401_is_auth() {
        let srv = serve_once(response(401, "Unauthorized", &[], "{}")).await;
        let p = provider(&srv.base_url, Some("sk-bad"));
        let err = chat_err(&p, ChatRequest::new(vec![ChatMessage::user("x")])).await;
        assert!(matches!(err, AiError::Auth), "{err:?}");
    }

    /// With no secret, nothing gets sent to a REMOTE server: immediate
    /// `Auth` in chat AND embed (a local one is the exception, above).
    #[tokio::test]
    async fn no_secret_is_auth() {
        let p = provider("https://api.example.com", None);
        let err = chat_err(&p, ChatRequest::new(vec![ChatMessage::user("x")])).await;
        assert!(matches!(err, AiError::Auth), "{err:?}");
        let err = p.embed(&["x".to_string()]).await.unwrap_err();
        assert!(matches!(err, AiError::Auth), "{err:?}");
    }

    /// A `data:` line with an `error` field is `Protocol` with the message.
    #[tokio::test]
    async fn data_with_error_is_protocol() {
        let body = [
            r#"data: {"choices":[{"delta":{"content":"a"}}]}"#,
            "",
            r#"data: {"error":{"message":"context length exceeded","type":"invalid_request_error"}}"#,
            "",
        ]
        .join("\n");
        let srv = serve_once(response(200, "OK", &[], &body)).await;
        let p = provider(&srv.base_url, Some("sk"));
        let mut stream = p
            .chat(ChatRequest::new(vec![ChatMessage::user("x")]))
            .await
            .unwrap();
        assert_eq!(stream.next().await.unwrap().unwrap(), "a");
        let err = stream.next().await.unwrap().unwrap_err();
        assert!(
            matches!(&err, AiError::Protocol(m) if m.contains("context length")),
            "{err:?}"
        );
        assert!(stream.next().await.is_none());
    }

    /// The provider's Debug never leaks the api key (rule 10).
    #[test]
    fn debug_redacts_the_secret() {
        let p = provider("http://x", Some("sk-super-secret"));
        let dbg = format!("{p:?}");
        assert!(!dbg.contains("sk-super-secret"), "{dbg}");
    }

    /// Only `OpenAI`'s own API is known well enough to declare by model; any
    /// other "compatible" server says what it reads through config.
    #[test]
    fn the_official_api_declares_by_model() {
        let caps = |base: &str, m: &str| {
            OpenAiCompatProvider::new(base.into(), m.into(), None).capabilities()
        };
        let both = AiCaps::DOCUMENTS | AiCaps::VISION;
        assert!(caps("https://api.openai.com", "gpt-4o").contains(both));
        assert!(caps("https://api.openai.com/", "gpt-4.1-mini").contains(both));
        assert!(!caps("https://api.openai.com", "gpt-3.5-turbo").intersects(both));
        assert!(!caps("http://localhost:8080", "gpt-4o").intersects(both));
        assert!(!caps("https://api.openai.com.evil.example", "gpt-4o").intersects(both));
    }

    #[tokio::test]
    async fn list_models_reads_the_catalogue() {
        let body = r#"{"object":"list","data":[{"id":"gpt-4o","object":"model"},{"id":"gpt-4.1","object":"model"}]}"#;
        let srv = serve_once(response(200, "OK", &[], body)).await;
        let p = provider(&srv.base_url, Some("sk-key"));
        let ids: Vec<String> = p
            .list_models()
            .await
            .unwrap()
            .into_iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(ids, ["gpt-4.1", "gpt-4o"]);
        let raw = srv.request().await;
        assert!(raw.starts_with("GET /v1/models"), "{raw}");
        assert!(
            raw.to_ascii_lowercase()
                .contains("authorization: bearer sk-key"),
            "{raw}"
        );
    }

    #[tokio::test]
    async fn list_models_maps_401_to_auth() {
        let srv = serve_once(response(401, "Unauthorized", &[], "{}")).await;
        let p = provider(&srv.base_url, Some("bad"));
        assert!(matches!(p.list_models().await.unwrap_err(), AiError::Auth));
    }

    /// A base that already names its API version (Gemini's
    /// `/v1beta/openai`, `OpenRouter`'s `/api/v1`) is the API root; one
    /// without (`https://api.openai.com`, as saved until now) gets `/v1`.
    #[test]
    fn the_api_root_appends_v1_only_without_a_version() {
        let root = |b: &str| provider(b, None).api_root();
        assert_eq!(root("https://api.openai.com"), "https://api.openai.com/v1");
        assert_eq!(
            root("https://generativelanguage.googleapis.com/v1beta/openai/"),
            "https://generativelanguage.googleapis.com/v1beta/openai"
        );
        assert_eq!(
            root("https://openrouter.ai/api/v1"),
            "https://openrouter.ai/api/v1"
        );
        assert_eq!(
            root("https://api.groq.com/openai/v1"),
            "https://api.groq.com/openai/v1"
        );
        // A word that merely starts with `v` is not a version.
        assert_eq!(root("http://host/vault"), "http://host/vault/v1");
    }

    #[tokio::test]
    async fn a_versioned_base_is_called_as_is() {
        let srv = serve_once(response(200, "OK", &[], r#"{"data":[]}"#)).await;
        let p = provider(&format!("{}/v1beta/openai", srv.base_url), Some("k"));
        p.list_models().await.unwrap();
        let raw = srv.request().await;
        assert!(raw.starts_with("GET /v1beta/openai/models"), "{raw}");
    }

    /// Vertex AI: no stored key — the bearer is a Google access token from
    /// `gcloud auth print-access-token`, fetched once and reused.
    #[cfg(unix)]
    #[tokio::test]
    async fn vertex_sends_the_gcloud_token_and_caches_it() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("gcloud");
        let count = dir.path().join("calls");
        std::fs::write(
            &fake,
            format!(
                "#!/bin/sh\necho x >> '{}'\n[ \"$1 $2\" = 'auth print-access-token' ] && echo ya29.fake-token\n",
                count.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let srv = serve_seq(vec![
            response(200, "OK", &[], r#"{"data":[]}"#),
            response(200, "OK", &[], r#"{"data":[]}"#),
        ])
        .await;
        let p = OpenAiCompatProvider::vertex_with_gcloud(
            format!(
                "{}/v1/projects/p/locations/global/endpoints/openapi",
                srv.base_url
            ),
            "google/gemini-2.5-flash".to_string(),
            fake,
        );
        assert_eq!(p.id(), "vertex");
        p.list_models().await.unwrap();
        p.list_models().await.unwrap();
        let raw = srv.requests().await.remove(0);
        assert!(
            raw.starts_with("GET /v1/projects/p/locations/global/endpoints/openapi/models"),
            "{raw}"
        );
        assert!(
            raw.to_ascii_lowercase()
                .contains("authorization: bearer ya29.fake-token"),
            "{raw}"
        );
        let calls = std::fs::read_to_string(&count).unwrap();
        assert_eq!(
            calls.lines().count(),
            1,
            "the token is reused, not re-minted"
        );
    }

    /// A server on this machine (LM Studio, llama.cpp, vLLM) needs no key:
    /// without one it is called with no `Authorization` at all. A remote
    /// one without a key is still refused before anything is sent.
    #[tokio::test]
    async fn a_local_server_is_called_without_a_key() {
        let srv = serve_once(response(200, "OK", &[], r#"{"data":[{"id":"qwen"}]}"#)).await;
        let p = provider(&format!("{}/v1", srv.base_url), None);
        let ids: Vec<String> = p
            .list_models()
            .await
            .unwrap()
            .into_iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(ids, ["qwen"]);
        let raw = srv.request().await;
        assert!(!raw.to_ascii_lowercase().contains("authorization"), "{raw}");
        let remote = provider("https://api.example.com/v1", None);
        assert!(matches!(
            remote.list_models().await.unwrap_err(),
            AiError::Auth
        ));
    }

    /// A refusal keeps the provider's own explanation (`OpenAI`'s
    /// `error.message`), with anything shaped like a key redacted.
    #[tokio::test]
    async fn a_refusal_keeps_what_the_provider_said() {
        let body = r#"{"error":{"message":"Unsupported parameter: 'max_tokens' is not supported with this model. Use 'max_completion_tokens' instead. (key sk-proj-AbC123xyz)","type":"invalid_request_error"}}"#;
        let srv = serve_once(response(400, "Bad Request", &[], body)).await;
        let p = provider(&srv.base_url, Some("k"));
        let AiError::Http { status, detail } = p.list_models().await.unwrap_err() else {
            panic!("an http error")
        };
        assert_eq!(status, 400);
        let detail = detail.expect("the provider's words");
        assert!(detail.contains("max_completion_tokens"), "{detail}");
        assert!(
            !detail.contains("AbC123"),
            "a key never travels on: {detail}"
        );
    }

    /// `OpenAI`'s own API takes `max_completion_tokens`: its current models
    /// refuse `max_tokens` with a 400. Other compatible servers keep the
    /// name they all understand.
    #[test]
    fn the_output_cap_is_named_per_server() {
        let mut req = ChatRequest::new(vec![ChatMessage::user("x")]);
        req.max_tokens = Some(64);
        let official = provider("https://api.openai.com", Some("k"))
            .build_body(&req)
            .unwrap();
        assert_eq!(official["max_completion_tokens"], 64);
        assert!(official.get("max_tokens").is_none(), "{official}");
        let other = provider("https://openrouter.ai/api/v1", Some("k"))
            .build_body(&req)
            .unwrap();
        assert_eq!(other["max_tokens"], 64);
    }

    /// A server on loopback is local — `local_only` lets it through, as it
    /// should: nothing leaves the machine. Anything else is not.
    #[test]
    fn only_a_loopback_server_is_local() {
        assert!(provider("http://127.0.0.1:1234/v1", None).is_local());
        assert!(provider("http://localhost:8080", None).is_local());
        assert!(provider("http://[::1]:8000", None).is_local());
        assert!(!provider("https://api.openai.com", None).is_local());
        assert!(!provider("http://192.168.1.10:8000", None).is_local());
        // A loopback server that wants a key is usually a cloud gateway.
        assert!(!provider("http://127.0.0.1:4000", Some("sk-gw")).is_local());
    }

    /// No `gcloud`, or not logged in: `auth`, with nothing sent.
    #[tokio::test]
    async fn vertex_without_gcloud_is_auth() {
        let p = OpenAiCompatProvider::vertex_with_gcloud(
            "http://127.0.0.1:9/v1/projects/p/locations/global/endpoints/openapi".to_string(),
            "m".to_string(),
            std::path::PathBuf::from("/nonexistent/gcloud"),
        );
        assert!(matches!(p.list_models().await.unwrap_err(), AiError::Auth));
    }
}

#[cfg(test)]
mod attachment_tests {
    use bytes::Bytes;
    use serde_json::json;

    use super::OpenAiCompatProvider;
    use crate::provider::{Attachment, ChatMessage, ChatRequest};

    fn body(attachments: Vec<Attachment>) -> serde_json::Value {
        let p = OpenAiCompatProvider::new("http://127.0.0.1:1".into(), "gpt-test".into(), None);
        let req = ChatRequest::new(vec![ChatMessage::user_with("léelo", attachments)]);
        p.build_body(&req).expect("builds")
    }

    #[test]
    fn openai_sends_a_pdf_as_a_file_part() {
        let b = body(vec![Attachment::new(
            "application/pdf",
            "a.pdf",
            Bytes::from_static(b"%PDF-1.7"),
        )]);
        assert_eq!(
            b["messages"][0]["content"],
            json!([
                {"type": "file", "file": {"filename": "a.pdf", "file_data": "data:application/pdf;base64,JVBERi0xLjc="}},
                {"type": "text", "text": "léelo"}
            ])
        );
    }

    #[test]
    fn openai_sends_an_image_url() {
        let b = body(vec![Attachment::new(
            "image/png",
            "f.png",
            Bytes::from_static(b"png!"),
        )]);
        assert_eq!(
            b["messages"][0]["content"][0],
            json!({"type": "image_url", "image_url": {"url": "data:image/png;base64,cG5nIQ=="}})
        );
    }
}

//! HTTP helpers shared by the providers (ADR 0031): HTTP status → [`AiError`]
//! mapping, and the line stream (SSE/NDJSON) built over reqwest's body. Each
//! provider contributes ONLY the parser for one line; the buffering, the
//! `\n` splitting and the termination live here.

use std::collections::VecDeque;

use bytes::Bytes;
use futures::StreamExt;
use futures::stream::BoxStream;

use crate::provider::{AiError, ChatRequest, ChatRole, ChatStream};

/// Cap on ONE wire (SSE/NDJSON) line. A chat delta never comes close;
/// exceeding it = hostile or broken server → [`AiError::Protocol`] (ADR
/// 0031: hostile cases are cut off typed, never accumulated without limit).
const MAX_LINE_BYTES: usize = 1024 * 1024;

/// The longest provider explanation kept, in characters — the protocol's
/// `PROVIDER_MESSAGE_MAX` (this crate does not depend on the protocol).
pub(crate) const DETAIL_MAX: usize = 300;

/// Result of interpreting ONE wire line.
pub(crate) enum WireEvent {
    /// Text delta to deliver to the consumer.
    Delta(String),
    /// Uninteresting line (ping, `event:`, keep-alive, content-less chunk).
    Skip,
    /// Clean end of the response (`message_stop`, `[DONE]`, `done: true`).
    Stop,
}

/// Maps the status of a response ALREADY received: 401/403 →
/// [`AiError::Auth`], 429 → [`AiError::RateLimited`] (with `retry-after` in
/// seconds if it came), any other non-2xx → [`AiError::Http`]. A 2xx passes
/// through untouched.
///
/// The other non-2xx keep the provider's own explanation: a 400 for a
/// parameter the model refuses says WHICH parameter, and "http error: 400"
/// alone left the reader guessing (2026-12-20).
pub(crate) async fn check_status(resp: reqwest::Response) -> Result<reqwest::Response, AiError> {
    let status = resp.status();
    if status.is_success() {
        return Ok(resp);
    }
    Err(match status.as_u16() {
        401 | 403 => AiError::Auth,
        429 => AiError::RateLimited {
            retry_after: resp
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.trim().parse::<u64>().ok()),
        },
        s => AiError::Http {
            status: s,
            detail: error_detail(resp).await,
        },
    })
}

/// What a refusing provider said, from its JSON body: `error.message`
/// (`OpenAI`, Anthropic, Gemini, Groq…), a bare `error` string (Ollama) or a
/// top-level `message`. Read bounded; never the raw body.
async fn error_detail(mut resp: reqwest::Response) -> Option<String> {
    const MAX_BODY: usize = 16 * 1024;
    let mut body = Vec::new();
    while let Ok(Some(chunk)) = resp.chunk().await {
        body.extend_from_slice(&chunk);
        if body.len() >= MAX_BODY {
            break;
        }
    }
    let v: serde_json::Value = serde_json::from_slice(&body).ok()?;
    let v = v.get(0).unwrap_or(&v); // Gemini wraps some errors in an array
    let msg = v
        .pointer("/error/message")
        .or_else(|| v.get("error"))
        .or_else(|| v.get("message"))
        .and_then(serde_json::Value::as_str)?;
    let clean = sanitize_provider_text(msg, DETAIL_MAX);
    (!clean.is_empty()).then_some(clean)
}

/// A provider's explanation made safe to show and to log: control and
/// format characters (bidi overrides, zero-width) removed, whitespace
/// collapsed, any word holding a key- or token-shaped run redacted (some
/// providers echo a fragment of the key they refused), bounded to `max`
/// characters.
///
/// ```
/// let out = norte_ai::sanitize_provider_text("bad api_key=sk-abc123", 300);
/// assert_eq!(out, "bad [redacted]");
/// ```
#[must_use]
pub fn sanitize_provider_text(msg: &str, max: usize) -> String {
    const SECRET_PREFIXES: [&str; 9] = [
        "sk-", "ya29.", "AIza", "xai-", "gsk_", "hf_", "pplx-", "csk-", "eyJ",
    ];
    let holds_secret = |w: &str| {
        w.char_indices().any(|(i, _)| {
            let at_boundary = w[..i]
                .chars()
                .next_back()
                .is_none_or(|c| !c.is_alphanumeric());
            at_boundary && SECRET_PREFIXES.iter().any(|p| w[i..].starts_with(p))
        })
    };
    let words: Vec<String> = msg
        .chars()
        .filter(|c| !is_format_char(*c))
        .collect::<String>()
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .map(|w| {
            if holds_secret(w) {
                "[redacted]".to_owned()
            } else {
                w.to_owned()
            }
        })
        .collect();
    let joined = words.join(" ");
    if joined.chars().count() > max {
        let cut: String = joined.chars().take(max.saturating_sub(1)).collect();
        format!("{cut}…")
    } else {
        joined
    }
}

/// Unicode format characters (category Cf) that change how text reads
/// without being seen: bidi embeddings/overrides/isolates, zero-width
/// marks, the soft hyphen and the BOM.
fn is_format_char(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{061C}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

/// The HTTP client every provider uses (#388): a host that swallows packets
/// must end in a transport error, not hang. A read timeout and not a total
/// one, because a chat streams for as long as it takes; it is generous
/// because a local server can take minutes to load a model before its
/// first byte.
pub(crate) fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(10))
        .read_timeout(std::time::Duration::from_mins(5))
        .build()
        // Only fails if the TLS stack cannot initialize; with rustls
        // compiled in statically that is a build invariant.
        .expect("the HTTP client builds")
}

/// Sends a model-catalogue request and returns the ids found at
/// `list[].field` (`data[].id`, `models[].name`), sorted and deduplicated.
pub(crate) async fn model_ids(
    req: reqwest::RequestBuilder,
    list: &str,
    field: &str,
) -> Result<Vec<crate::provider::ModelInfo>, AiError> {
    let resp = req.send().await.map_err(|e| transport(&e))?;
    let raw = check_status(resp)
        .await?
        .bytes()
        .await
        .map_err(|e| transport(&e))?;
    let v: serde_json::Value = serde_json::from_slice(&raw)
        .map_err(|e| AiError::Protocol(format!("invalid model list: {e}")))?;
    let items = v
        .get(list)
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| AiError::Protocol(format!("model list with no `{list}`")))?;
    let mut ids: Vec<String> = items
        .iter()
        .filter_map(|m| m.get(field).and_then(serde_json::Value::as_str))
        .map(str::to_owned)
        .collect();
    ids.sort();
    ids.dedup();
    Ok(ids
        .into_iter()
        .map(|id| crate::provider::ModelInfo {
            id,
            context_window: None,
        })
        .collect())
}

/// Transport error (connection, DNS, TLS, timeout). `reqwest::Error`'s
/// `Display` does not include headers: the api key is never leaked through
/// here (rule 10).
pub(crate) fn transport(e: &reqwest::Error) -> AiError {
    AiError::Transport(e.to_string())
}

/// The payload of an SSE `data: ...` line (without the prefix nor the
/// optional space); `None` if the line is not a data line (`event:`,
/// comment, empty).
pub(crate) fn sse_data(line: &str) -> Option<&str> {
    line.strip_prefix("data:").map(str::trim_start)
}

/// Validates [`ChatRequest`]'s contract: at least one non-system turn exists
/// and the first one is `user` (all three providers require it; it is cut
/// off here, typed, before touching the network).
pub(crate) fn validate_turns(req: &ChatRequest) -> Result<(), AiError> {
    match req.messages.iter().find(|m| m.role != ChatRole::System) {
        Some(m) if m.role == ChatRole::User => Ok(()),
        _ => Err(AiError::Protocol(
            "the conversation's first turn must be `user`".into(),
        )),
    }
}

/// State of the line stream: owns reqwest's body (dropping the returned
/// stream drops the body → reqwest aborts the HTTP request; rule 3,
/// drop-based cancellation).
struct LineState<F> {
    body: BoxStream<'static, reqwest::Result<Bytes>>,
    buf: Vec<u8>,
    ready: VecDeque<String>,
    eof: bool,
    stopped: bool,
    parse: F,
}

/// Stream of deltas over `resp`'s body: buffers bytes, splits on `\n`
/// (trimming ALL trailing `\r`s), and passes each complete line through
/// `parse`. An `Err` from the parser or the transport ENDS the stream after
/// being emitted; [`WireEvent::Stop`] ends it without emitting anything
/// else. The remaining bytes at EOF (a final line with no `\n`) also go
/// through the parser.
pub(crate) fn delta_stream<F>(resp: reqwest::Response, parse: F) -> ChatStream
where
    F: FnMut(&str) -> Result<WireEvent, AiError> + Send + 'static,
{
    let state = LineState {
        body: resp.bytes_stream().boxed(),
        buf: Vec::new(),
        ready: VecDeque::new(),
        eof: false,
        stopped: false,
        parse,
    };
    futures::stream::unfold(state, |mut st| async move {
        loop {
            if st.stopped {
                return None;
            }
            if let Some(line) = st.ready.pop_front() {
                match (st.parse)(&line) {
                    Ok(WireEvent::Skip) => {}
                    Ok(WireEvent::Delta(t)) => return Some((Ok(t), st)),
                    Ok(WireEvent::Stop) => return None,
                    Err(e) => {
                        st.stopped = true;
                        return Some((Err(e), st));
                    }
                }
            } else if st.eof {
                return None;
            } else {
                match st.body.next().await {
                    None => {
                        st.eof = true;
                        // Flush the remainder: a final line with no `\n`
                        // (NDJSON with no terminal newline, truncated SSE)
                        // also gets interpreted — a hostile truncation ends
                        // in Protocol in the parser, not in silence.
                        if !st.buf.is_empty() {
                            let tail = std::mem::take(&mut st.buf);
                            match into_line(tail) {
                                Ok(line) => st.ready.push_back(line),
                                Err(e) => {
                                    st.stopped = true;
                                    return Some((Err(e), st));
                                }
                            }
                        }
                    }
                    Some(Err(e)) => {
                        st.stopped = true;
                        return Some((Err(transport(&e)), st));
                    }
                    Some(Ok(chunk)) => {
                        st.buf.extend_from_slice(&chunk);
                        if let Err(e) = drain_lines(&mut st.buf, &mut st.ready) {
                            st.stopped = true;
                            return Some((Err(e), st));
                        }
                    }
                }
            }
        }
    })
    .boxed()
}

/// Extracts every COMPLETE line (ending in `\n`) from `buf` into `ready`.
/// Watches the line cap against the unfinished leftover.
fn drain_lines(buf: &mut Vec<u8>, ready: &mut VecDeque<String>) -> Result<(), AiError> {
    while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
        let mut line: Vec<u8> = buf.drain(..=pos).collect();
        line.pop(); // the `\n`
        ready.push_back(into_line(line)?);
    }
    if buf.len() > MAX_LINE_BYTES {
        return Err(AiError::Protocol("stream line too long (>1 MiB)".into()));
    }
    Ok(())
}

/// A line of bytes → `String`, trimming ALL trailing `\r`s (some servers
/// emit `\r\r\n`). SSE/NDJSON are UTF-8 by contract: invalid bytes = broken
/// server → [`AiError::Protocol`], never silent lossy conversion.
fn into_line(mut line: Vec<u8>) -> Result<String, AiError> {
    while line.last() == Some(&b'\r') {
        line.pop();
    }
    String::from_utf8(line).map_err(|_| AiError::Protocol("stream line is not UTF-8".into()))
}

#[cfg(test)]
pub(crate) mod testutil {
    //! A hand-rolled HTTP/1.1 fake server over `tokio::net::TcpListener`
    //! (ADR 0031: no new dev-deps, no network in the tests) + tests of the
    //! line buffering itself.

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    /// A ONE-request fake server: reads it whole, answers with the raw
    /// `response` and closes. The captured request is recovered with
    /// [`FakeHttp::request`].
    pub(crate) struct FakeHttp {
        pub(crate) base_url: String,
        handle: tokio::task::JoinHandle<String>,
    }

    impl FakeHttp {
        /// The raw request the server received (request line + headers +
        /// body). Consume it AFTER the response has been drained.
        pub(crate) async fn request(self) -> String {
            self.handle.await.unwrap()
        }
    }

    /// Starts the fake server on `127.0.0.1:0` and returns its base URL.
    pub(crate) async fn serve_once(response: Vec<u8>) -> FakeHttp {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let req = read_request(&mut sock).await;
            sock.write_all(&response).await.unwrap();
            sock.flush().await.unwrap();
            sock.shutdown().await.ok();
            req
        });
        FakeHttp {
            base_url: format!("http://{addr}"),
            handle,
        }
    }

    /// A MULTI-request fake server: answers the nth response to the nth
    /// request, and returns every request in order.
    ///
    /// Needed to test a RETRY, which by definition is two round trips: the
    /// one the server rejects and the one it accepts. With `serve_once` only
    /// the first can be seen, so the `OpenAI`-compatible provider's typed-
    /// output fallback could not be checked.
    pub(crate) struct FakeHttpN {
        pub(crate) base_url: String,
        handle: tokio::task::JoinHandle<Vec<String>>,
    }

    impl FakeHttpN {
        /// The raw requests, in order. Consume them AFTER the responses have
        /// been drained.
        pub(crate) async fn requests(self) -> Vec<String> {
            self.handle.await.unwrap()
        }
    }

    /// Starts a fake server that serves `responses.len()` requests.
    pub(crate) async fn serve_seq(responses: Vec<Vec<u8>>) -> FakeHttpN {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let mut reqs = Vec::new();
            for response in responses {
                let (mut sock, _) = listener.accept().await.unwrap();
                reqs.push(read_request(&mut sock).await);
                sock.write_all(&response).await.unwrap();
                sock.flush().await.unwrap();
                sock.shutdown().await.ok();
            }
            reqs
        });
        FakeHttpN {
            base_url: format!("http://{addr}"),
            handle,
        }
    }

    /// Builds a raw HTTP/1.1 response with a correct `content-length` and
    /// `connection: close` (one request per connection).
    pub(crate) fn response(
        status: u16,
        reason: &str,
        headers: &[(&str, &str)],
        body: &str,
    ) -> Vec<u8> {
        use std::fmt::Write as _;
        let mut out = format!("HTTP/1.1 {status} {reason}\r\n");
        for (k, v) in headers {
            let _ = write!(out, "{k}: {v}\r\n");
        }
        let _ = write!(out, "content-length: {}\r\n", body.len());
        out.push_str("connection: close\r\n\r\n");
        out.push_str(body);
        out.into_bytes()
    }

    /// Reads a complete request: headers up to `\r\n\r\n` plus
    /// `content-length` bytes of body.
    async fn read_request(sock: &mut TcpStream) -> String {
        let mut buf = Vec::new();
        let mut tmp = [0u8; 4096];
        loop {
            let n = sock.read(&mut tmp).await.unwrap();
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&tmp[..n]);
            if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&buf[..end]).to_ascii_lowercase();
                let clen: usize = head
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length:"))
                    .and_then(|v| v.trim().parse().ok())
                    .unwrap_or(0);
                if buf.len() >= end + 4 + clen {
                    break;
                }
            }
        }
        String::from_utf8_lossy(&buf).into_owned()
    }

    // ---- line-buffering tests (via a real GET to the fake) ----

    use futures::StreamExt;

    use super::{MAX_LINE_BYTES, WireEvent, check_status, delta_stream, sanitize_provider_text};
    use crate::provider::AiError;

    /// A key echoed inside a word (`api_key=sk-…`, `"key":"AIza…"`) is
    /// redacted too, and so are the other providers' shapes.
    #[test]
    fn a_key_is_redacted_wherever_it_sits_in_a_word() {
        for (raw, secret) in [
            ("bad api_key=sk-proj-Secret1", "Secret1"),
            (r#"got "key":"AIzaSecret2""#, "Secret2"),
            ("token gsk_Secret3 refused", "Secret3"),
            ("hf_Secret4", "Secret4"),
            ("pplx-Secret5", "Secret5"),
            ("Bearer eyJhbGciSecret6", "Secret6"),
            ("ya29.Secret7", "Secret7"),
        ] {
            let out = sanitize_provider_text(raw, 300);
            assert!(!out.contains(secret), "{raw} -. {out}");
            assert!(out.contains("[redacted]"), "{raw} -. {out}");
        }
        assert_eq!(
            sanitize_provider_text("Unsupported parameter: 'max_tokens'", 300),
            "Unsupported parameter: 'max_tokens'",
            "ordinary words survive"
        );
    }

    /// Bidi overrides and zero-width characters go: they would make the
    /// text read differently from what it says.
    #[test]
    fn format_characters_are_stripped() {
        let out = sanitize_provider_text("abc\u{202E}def\u{200B}ghi\u{2066}", 300);
        assert_eq!(out, "abcdefghi");
    }

    /// Bounded, with an ellipsis that keeps it within the bound.
    #[test]
    fn the_text_is_bounded() {
        let out = sanitize_provider_text(&"x".repeat(1000), 300);
        assert_eq!(out.chars().count(), 300);
        assert!(out.ends_with('…'));
    }

    /// Every line is a delta; the tail with no final `\n` is also delivered
    /// and trailing `\r`s (even doubled) are trimmed.
    #[tokio::test]
    async fn lines_with_a_tail_with_no_newline_and_double_cr() {
        let srv = serve_once(response(200, "OK", &[], "a\r\r\nb\nc")).await;
        let resp = reqwest::get(format!("{}/x", srv.base_url)).await.unwrap();
        let s = delta_stream(check_status(resp).await.unwrap(), |l| {
            Ok(WireEvent::Delta(l.to_string()))
        });
        let got: Vec<String> = s.map(Result::unwrap).collect().await;
        assert_eq!(got, ["a", "b", "c"]);
    }

    /// A giant line with no `\n` (hostile server) cuts the stream off with
    /// `Protocol`, it does not accumulate without limit.
    #[tokio::test]
    async fn a_giant_line_is_protocol() {
        let huge = "x".repeat(MAX_LINE_BYTES + 1);
        let srv = serve_once(response(200, "OK", &[], &huge)).await;
        let resp = reqwest::get(format!("{}/x", srv.base_url)).await.unwrap();
        let mut s = delta_stream(check_status(resp).await.unwrap(), |_| Ok(WireEvent::Skip));
        let item = s.next().await.unwrap();
        assert!(matches!(item, Err(AiError::Protocol(_))), "{item:?}");
        assert!(s.next().await.is_none(), "the stream ends after the Err");
    }

    /// A `Stop` from the parser ends the stream even if lines remain after it.
    #[tokio::test]
    async fn stop_ends_the_stream() {
        let srv = serve_once(response(200, "OK", &[], "one\nSTOP\nignored\n")).await;
        let resp = reqwest::get(format!("{}/x", srv.base_url)).await.unwrap();
        let s = delta_stream(check_status(resp).await.unwrap(), |l| {
            if l == "STOP" {
                Ok(WireEvent::Stop)
            } else {
                Ok(WireEvent::Delta(l.to_string()))
            }
        });
        let got: Vec<String> = s.map(Result::unwrap).collect().await;
        assert_eq!(got, ["one"]);
    }
}

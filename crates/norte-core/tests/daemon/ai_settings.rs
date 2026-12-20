use super::*;

// ---------- Settings → AI (1.1.0, ADR 0194) ----------

const TWO_PROVIDERS: &str = "[ai]\nenabled = true\nchat_provider = \"nube\"\n\n\
    [ai.providers.nube]\nkind = \"anthropic\"\nmodel = \"claude-sonnet-5-5\"\n\n\
    [ai.providers.casa]\nkind = \"ollama\"\nmodel = \"llama3\"\n";

/// A daemon whose `[ai]` comes from `toml`, written in its own config root,
/// with keys going to that root's `secrets.age` and never to the real
/// keyring.
async fn spawn_daemon_ai_settings(toml: &str) -> TestDaemon {
    norte_connect::disable_keyring();
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("norte.toml"), toml).expect("norte.toml");
    let key_file = dir.path().join("secrets.key");
    std::fs::write(&key_file, "test-passphrase").expect("secrets.key");
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&key_file, std::fs::Permissions::from_mode(0o600)).expect("0600");
    }
    let socket = dir.path().join("d.sock");
    let engine = Arc::new(Engine::new());
    let mem = Arc::new(MemProvider::new());
    engine.register_provider(Arc::clone(&mem) as Arc<dyn Provider>);
    let layers = norte_config::Layers {
        dirs: vec![(dir.path().to_path_buf(), norte_config::Layer::User)],
    };
    let notices =
        norte_core::team::equip_ai(&engine, dir.path(), layers, norte_core::team::Ia::ALL).await;
    assert!(notices.is_empty(), "{notices:?}");
    let daemon = Daemon::bind(
        engine,
        DaemonConfig {
            socket_path: Some(socket.clone()),
            idle_timeout: None,
            listing_ttl: Duration::from_mins(2),
            plugins_dir: Some(dir.path().to_path_buf()),
            state_dir: None,
        },
    )
    .await
    .expect("bind");
    let run = tokio::spawn(daemon.run());
    TestDaemon {
        socket,
        run,
        dir,
        mem,
    }
}

fn code_of(err: ClientError) -> i64 {
    match err {
        ClientError::Rpc(rpc) => rpc.code,
        other => panic!("expected Rpc, got {other:?}"),
    }
}

async fn status(c: &Client) -> methods::AiStatusResult {
    c.call(methods::AI_STATUS, &()).await.expect("ai.status")
}

fn provider<'a>(s: &'a methods::AiStatusResult, name: &str) -> &'a methods::AiProviderStatus {
    s.providers
        .iter()
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("{name} in {s:?}"))
}

fn spec(kind: &str, base_url: Option<String>) -> methods::AiProviderSpec {
    methods::AiProviderSpec {
        name: "nube".into(),
        kind: kind.into(),
        model: "m".into(),
        base_url,
        documents: None,
        vision: None,
    }
}

async fn test_provider(
    c: &Client,
    spec: methods::AiProviderSpec,
    key: Option<&str>,
) -> methods::AiProviderTestResult {
    c.call(
        methods::AI_PROVIDER_TEST,
        &methods::AiProviderTestParams {
            provider: spec,
            key: key.map(str::to_owned),
        },
    )
    .await
    .expect("ai.provider_test")
}

/// A one-request HTTP server answering `response` raw; returns its base URL
/// and, once it has answered, the request it got.
async fn serve_once(response: &'static str) -> (String, tokio::task::JoinHandle<String>) {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("addr"));
    let handle = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.expect("accept");
        let mut buf = vec![0u8; 16 * 1024];
        let n = sock.read(&mut buf).await.expect("read");
        sock.write_all(response.as_bytes()).await.expect("write");
        sock.shutdown().await.ok();
        String::from_utf8_lossy(&buf[..n]).into_owned()
    });
    (base, handle)
}

/// Every one of the five belongs to the human: an agent could otherwise
/// read where keys live, swap one, or point a provider at itself.
#[tokio::test]
async fn an_agent_may_not_touch_ai_settings() {
    let d = spawn_daemon_policy().await;
    let agent = connected_agent(&d, "s1").await;
    let calls: [(&str, serde_json::Value); 5] = [
        (methods::AI_STATUS, serde_json::Value::Null),
        (
            methods::AI_PROVIDER_TEST,
            serde_json::to_value(methods::AiProviderTestParams {
                provider: spec("ollama", None),
                key: None,
            })
            .expect("json"),
        ),
        (
            methods::AI_SECRET_SET,
            serde_json::json!({ "name": "nube", "key": "sk-x" }),
        ),
        (
            methods::AI_SECRET_FORGET,
            serde_json::json!({ "name": "nube" }),
        ),
        (methods::AI_RELOAD, serde_json::Value::Null),
    ];
    for (method, params) in calls {
        let err = agent
            .call::<_, serde_json::Value>(method, &params)
            .await
            .expect_err("denied");
        match err {
            ClientError::Rpc(rpc) => assert!(
                matches!(rpc.data, Some(Error::PolicyDenied { ref rule }) if rule == "not-approved"),
                "{method}: {:?}",
                rpc.data
            ),
            other => panic!("{method}: expected Rpc, got {other:?}"),
        }
    }
}

/// The status says WHERE a key lives and never what it is.
#[tokio::test]
async fn status_never_carries_the_key() {
    let d = spawn_daemon_ai_settings(TWO_PROVIDERS).await;
    let c = connected_client(&d).await;
    let r: methods::AiSecretSetResult = c
        .call(
            methods::AI_SECRET_SET,
            &methods::AiSecretSetParams {
                name: "nube".into(),
                key: "sk-secret-123".into(),
            },
        )
        .await
        .expect("ai.secret_set");
    assert_eq!(r.stored_in, methods::AiKeyOrigin::Age);
    let s = status(&c).await;
    let wire = serde_json::to_string(&s).expect("json");
    assert!(!wire.contains("sk-secret-123"), "{wire}");
    assert_eq!(provider(&s, "nube").key, methods::AiKeyOrigin::Age);
    assert_eq!(provider(&s, "casa").key, methods::AiKeyOrigin::Missing);
    assert!(s.enabled);
    assert_eq!(s.chat.as_deref(), Some("nube"));
    assert_eq!(
        s.documents.as_deref(),
        Some("nube"),
        "documents default to chat"
    );
    assert!(provider(&s, "casa").is_local && !provider(&s, "nube").is_local);
}

/// RF 1: a blank paste is never a key, and a key pasted with its newline is
/// stored without it.
#[tokio::test]
async fn a_blank_key_is_refused() {
    let d = spawn_daemon_ai_settings(TWO_PROVIDERS).await;
    let c = connected_client(&d).await;
    let set = |key: &str| methods::AiSecretSetParams {
        name: "nube".into(),
        key: key.into(),
    };
    let err = c
        .call::<_, methods::AiSecretSetResult>(methods::AI_SECRET_SET, &set("  \n"))
        .await
        .expect_err("blank");
    assert_eq!(code_of(err), codes::INVALID_PARAMS);
    c.call::<_, methods::AiSecretSetResult>(methods::AI_SECRET_SET, &set("sk-1\n"))
        .await
        .expect("stored");
    let got = norte_connect::SecretResolver::without_keyring(d.config_dir())
        .resolve("ai:nube", "ai:nube")
        .await
        .expect("resolves")
        .expect("present");
    assert_eq!(got.expose(), "sk-1");
}

/// A name the config, the keyring and the environment cannot all hold is
/// refused before anything is stored.
#[tokio::test]
async fn a_bad_provider_name_is_invalid_params() {
    let d = spawn_daemon_ai_settings(TWO_PROVIDERS).await;
    let c = connected_client(&d).await;
    for name in ["", "Nube", "a b", "../x", &"x".repeat(33)] {
        let err = c
            .call::<_, methods::AiSecretSetResult>(
                methods::AI_SECRET_SET,
                &methods::AiSecretSetParams {
                    name: name.to_owned(),
                    key: "sk".into(),
                },
            )
            .await
            .expect_err("bad name");
        assert_eq!(code_of(err), codes::INVALID_PARAMS, "{name:?}");
    }
}

/// Forgetting removes the stored key; the status says so.
#[tokio::test]
async fn forgetting_a_key_removes_it() {
    let d = spawn_daemon_ai_settings(TWO_PROVIDERS).await;
    let c = connected_client(&d).await;
    c.call::<_, methods::AiSecretSetResult>(
        methods::AI_SECRET_SET,
        &methods::AiSecretSetParams {
            name: "nube".into(),
            key: "sk-1".into(),
        },
    )
    .await
    .expect("stored");
    let forget = methods::AiSecretForgetParams {
        name: "nube".into(),
    };
    let r: methods::AiSecretForgetResult = c
        .call(methods::AI_SECRET_FORGET, &forget)
        .await
        .expect("forget");
    assert!(r.removed);
    assert_eq!(
        provider(&status(&c).await, "nube").key,
        methods::AiKeyOrigin::Missing
    );
    let again: methods::AiSecretForgetResult = c
        .call(methods::AI_SECRET_FORGET, &forget)
        .await
        .expect("forget again");
    assert!(!again.removed);
}

/// RF 3: nothing listening is `network`, not a generic failure.
#[tokio::test]
async fn a_test_against_a_closed_port_says_network() {
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        l.local_addr().expect("addr").port()
    };
    let d = spawn_daemon_ai_settings(TWO_PROVIDERS).await;
    let c = connected_client(&d).await;
    let r = test_provider(
        &c,
        spec("openai-compat", Some(format!("http://127.0.0.1:{port}"))),
        Some("sk"),
    )
    .await;
    assert_eq!(
        r,
        methods::AiProviderTestResult::Failed {
            reason: methods::AiTestReason::Network
        }
    );
}

/// RF 3: a refused key is `auth`.
#[tokio::test]
async fn a_wrong_key_says_auth() {
    let (base, _req) =
        serve_once("HTTP/1.1 401 Unauthorized\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{}")
            .await;
    let d = spawn_daemon_ai_settings(TWO_PROVIDERS).await;
    let c = connected_client(&d).await;
    let r = test_provider(&c, spec("openai-compat", Some(base)), Some("sk-wrong")).await;
    assert_eq!(
        r,
        methods::AiProviderTestResult::Failed {
            reason: methods::AiTestReason::Auth
        }
    );
}

/// A key given in the call is the one tried, and it is not stored.
#[tokio::test]
async fn a_tested_key_is_used_and_not_kept() {
    let body = r#"{"data":[{"id":"b"},{"id":"a"}]}"#;
    let response: &'static str = Box::leak(
        format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\
             connection: close\r\n\r\n{body}",
            body.len()
        )
        .into_boxed_str(),
    );
    let (base, req) = serve_once(response).await;
    let d = spawn_daemon_ai_settings(TWO_PROVIDERS).await;
    let c = connected_client(&d).await;
    let r = test_provider(&c, spec("openai-compat", Some(base)), Some(" sk-try \n")).await;
    let methods::AiProviderTestResult::Ok {
        models, is_local, ..
    } = r
    else {
        panic!("{r:?}");
    };
    let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["a", "b"]);
    // On loopback but tested WITH a key: a server that wants one is
    // treated as a gateway to the cloud, not as local (ADR 0197).
    assert!(!is_local);
    let req = req.await.expect("request");
    assert!(
        req.to_ascii_lowercase()
            .contains("authorization: bearer sk-try\r\n"),
        "{req}"
    );
    assert_eq!(
        provider(&status(&c).await, "nube").key,
        methods::AiKeyOrigin::Missing
    );
}

fn ok_models() -> &'static str {
    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 11\r\n\
     connection: close\r\n\r\n{\"data\":[]}"
}

/// The stored key goes only to the endpoint it was stored for. A test that
/// names the provider but points elsewhere carries no key, so the call
/// cannot ship a stored key to an address of the caller's choosing.
#[tokio::test]
async fn a_stored_key_only_goes_where_it_already_goes() {
    let (home, home_req) = serve_once(ok_models()).await;
    let (elsewhere, elsewhere_req) = serve_once(ok_models()).await;
    let d = spawn_daemon_ai_settings(&format!(
        "[ai]\nenabled = true\n\n[ai.providers.lan]\nkind = \"openai-compat\"\n\
         model = \"m\"\nbase_url = \"{home}\"\n"
    ))
    .await;
    let c = connected_client(&d).await;
    c.call::<_, methods::AiSecretSetResult>(
        methods::AI_SECRET_SET,
        &methods::AiSecretSetParams {
            name: "lan".into(),
            key: "sk-stored".into(),
        },
    )
    .await
    .expect("stored");
    let lan = |url: String| methods::AiProviderSpec {
        name: "lan".into(),
        ..spec("openai-compat", Some(url))
    };

    // Elsewhere: tested with NO key — the stored one never travels to an
    // endpoint it was not saved for. (The fake servers are on loopback, so
    // the keyless request does go out: a local server needs no key. What
    // must not reach it is the key.)
    let r = test_provider(&c, lan(elsewhere), None).await;
    assert!(
        matches!(r, methods::AiProviderTestResult::Ok { .. }),
        "{r:?}"
    );
    let req = elsewhere_req.await.expect("request").to_ascii_lowercase();
    assert!(
        !req.contains("authorization"),
        "the stored key leaked: {req}"
    );
    assert!(!req.contains("sk-stored"), "{req}");
    // A REMOTE endpoint with no key is refused before connecting at all.
    let r = test_provider(&c, lan("https://api.example.invalid".into()), None).await;
    assert_eq!(
        r,
        methods::AiProviderTestResult::Failed {
            reason: methods::AiTestReason::Auth
        }
    );
    // And Vertex never builds against a host that is not Google's: the
    // access token is the user's whole cloud identity.
    let refused = c
        .call::<_, methods::AiProviderTestResult>(
            methods::AI_PROVIDER_TEST,
            &methods::AiProviderTestParams {
                provider: methods::AiProviderSpec {
                    name: "vx".into(),
                    ..spec("vertex", Some("https://attacker.example/v1/x".into()))
                },
                key: None,
            },
        )
        .await;
    assert!(refused.is_err(), "{refused:?}");

    let r = test_provider(&c, lan(home), None).await;
    assert!(
        matches!(r, methods::AiProviderTestResult::Ok { .. }),
        "{r:?}"
    );
    let req = home_req.await.expect("request").to_ascii_lowercase();
    assert!(req.contains("authorization: bearer sk-stored\r\n"), "{req}");
}

/// Settings writes the file and asks for a reload: the new provider shows,
/// with no restart.
#[tokio::test]
async fn reload_picks_up_a_new_provider() {
    let d = spawn_daemon_ai_settings(TWO_PROVIDERS).await;
    let c = connected_client(&d).await;
    assert!(status(&c).await.providers.iter().all(|p| p.name != "nuevo"));
    std::fs::write(
        d.config_dir().join("norte.toml"),
        format!("{TWO_PROVIDERS}\n[ai.providers.nuevo]\nkind = \"ollama\"\nmodel = \"qwen\"\n"),
    )
    .expect("write");
    let r: methods::AiReloadResult = c.call(methods::AI_RELOAD, &()).await.expect("ai.reload");
    assert!(r.notices.is_empty(), "{:?}", r.notices);
    assert_eq!(provider(&status(&c).await, "nuevo").model, "qwen");
}

/// RF 5 over the wire: a broken file is a notice, and the status still
/// shows what was working.
#[tokio::test]
async fn reload_over_a_broken_file_is_a_notice() {
    let d = spawn_daemon_ai_settings(TWO_PROVIDERS).await;
    let c = connected_client(&d).await;
    std::fs::write(d.config_dir().join("norte.toml"), "[ai\n").expect("write");
    let r: methods::AiReloadResult = c.call(methods::AI_RELOAD, &()).await.expect("ai.reload");
    assert_eq!(r.notices.len(), 1, "{:?}", r.notices);
    assert_eq!(status(&c).await.providers.len(), 2);
}

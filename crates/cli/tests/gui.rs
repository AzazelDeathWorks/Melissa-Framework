use melissa_cli::gui::{self, GuiServer};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

async fn raw_http(port: u16, raw: &str) -> (u16, String, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connect loopback");
    stream.write_all(raw.as_bytes()).await.expect("write");
    stream.flush().await.expect("flush");
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).await.expect("read");
    let text = String::from_utf8_lossy(&buf).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    (status, head.to_owned(), body.to_owned())
}

async fn api_json(
    server: &GuiServer,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> (u16, Value) {
    let payload = body.map(|b| b.to_string()).unwrap_or_default();
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\nX-Melissa-Token: {tok}\r\nContent-Type: application/json\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n{payload}",
        port = server.port,
        tok = server.token,
        len = payload.len()
    );
    let (status, _head, body_str) = raw_http(server.port, &req).await;
    let parsed = serde_json::from_str(&body_str).unwrap_or(json!({ "raw": body_str }));
    (status, parsed)
}

async fn spawn_mock_openai() -> (u16, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut buf = vec![0u8; 65536];
                let Ok(n) = stream.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let first = req.lines().next().unwrap_or("");
                if first.contains("/models") {
                    let body = json!({
                        "object": "list",
                        "data": [
                            { "id": "mock-coder-v1", "object": "model", "context_length": 65536 }
                        ]
                    })
                    .to_string();
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                    return;
                }
                // Chat completions SSE stream
                let sse = concat!(
                    "data: {\"id\":\"chatcmpl-1\",\"object\":\"chat.completion.chunk\",\"model\":\"mock-coder-v1\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"Merhaba \"}}]}\n\n",
                    "data: {\"id\":\"chatcmpl-1\",\"object\":\"chat.completion.chunk\",\"model\":\"mock-coder-v1\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"Melissa GUI!\"}}]}\n\n",
                    "data: {\"id\":\"chatcmpl-1\",\"object\":\"chat.completion.chunk\",\"model\":\"mock-coder-v1\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":42,\"completion_tokens\":8,\"total_tokens\":50}}\n\n",
                    "data: [DONE]\n\n"
                );
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    sse.len(),
                    sse
                );
                let _ = stream.write_all(resp.as_bytes()).await;
            });
        }
    });
    (port, handle)
}

#[tokio::test]
async fn gui_security_host_origin_token_and_path_traversal() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let workspace = dir.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::write(workspace.join("hello.rs"), "fn main() {}\n").unwrap();

    #[cfg(unix)]
    {
        let outside = dir.path().join("secret_outside.txt");
        std::fs::write(&outside, "DO_NOT_READ").unwrap();
        std::os::unix::fs::symlink(&outside, workspace.join("escape_link.txt")).unwrap();
    }

    let server = gui::start_server(&home, Some(&workspace), 0)
        .await
        .expect("start gui server");

    // 1. Evil Host rejected (DNS rebinding protection)
    let (status, _, _) = raw_http(
        server.port,
        "GET /api/bootstrap HTTP/1.1\r\nHost: evil.example.com\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert_eq!(status, 403, "evil Host must be rejected with 403");

    // 2. Evil Origin rejected (CSRF protection)
    let (status, _, _) = raw_http(
        server.port,
        &format!(
            "GET /api/bootstrap HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nOrigin: https://evil.example.com\r\nX-Melissa-Token: {}\r\nConnection: close\r\n\r\n",
            server.port, server.token
        ),
    )
    .await;
    assert_eq!(
        status, 403,
        "cross-origin request must be rejected with 403"
    );

    // 3. Missing / wrong token rejected with 401
    let (status, _, _) = raw_http(
        server.port,
        &format!(
            "GET /api/bootstrap HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n",
            server.port
        ),
    )
    .await;
    assert_eq!(status, 401, "missing token must be rejected with 401");

    let (status, _, _) = raw_http(
        server.port,
        &format!(
            "GET /api/bootstrap HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nX-Melissa-Token: wrong-token\r\nConnection: close\r\n\r\n",
            server.port
        ),
    )
    .await;
    assert_eq!(status, 401, "wrong token must be rejected with 401");

    // 4. Static assets served with security headers
    let (status, head, body) = raw_http(
        server.port,
        &format!(
            "GET / HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n",
            server.port
        ),
    )
    .await;
    assert_eq!(status, 200);
    assert!(head.contains("X-Content-Type-Options: nosniff"));
    assert!(head.contains("Content-Security-Policy:"));
    assert!(body.contains("Melissa"));

    // 5. Workspace traversal rejected
    let (status, _) = api_json(&server, "GET", "/api/workspace/tree?path=..", None).await;
    assert_eq!(status, 400);
    let (status, _) = api_json(
        &server,
        "GET",
        "/api/workspace/file?path=../secret_outside.txt",
        None,
    )
    .await;
    assert_eq!(status, 400);

    // 6. Symlink omitted from tree and rejected on read
    let (status, tree) = api_json(&server, "GET", "/api/workspace/tree", None).await;
    assert_eq!(status, 200);
    let entries = tree["data"]["entries"].as_array().unwrap();
    assert!(entries.iter().any(|e| e["name"] == "hello.rs"));
    assert!(!entries.iter().any(|e| e["name"] == "escape_link.txt"));

    #[cfg(unix)]
    {
        let (status, _) = api_json(
            &server,
            "GET",
            "/api/workspace/file?path=escape_link.txt",
            None,
        )
        .await;
        assert_ne!(
            status, 200,
            "symlink outside workspace must not be readable"
        );
    }

    // Invalid partial selections must not turn into a whole-receipt undo.
    for hunks in [
        json!(null),
        json!({}),
        json!({"a":[]}),
        json!({"a":[-1]}),
        json!({"a":["1"]}),
    ] {
        let (status, _) = api_json(
            &server,
            "POST",
            "/api/undo/preview",
            Some(json!({"task_id":"test","receipt_id":"receipt","hunks":hunks})),
        )
        .await;
        assert_eq!(status, 400);
    }
    // 7. Normal file readable
    let (status, file) = api_json(&server, "GET", "/api/workspace/file?path=hello.rs", None).await;
    assert_eq!(status, 200);
    assert_eq!(file["data"]["content"], "fn main() {}\n");

    server.shutdown().await;
}

#[tokio::test]
async fn gui_end_to_end_provider_chat_streaming_plan_queue_and_redaction() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let workspace = dir.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::write(workspace.join("README.md"), "# Demo\n").unwrap();

    let (mock_port, mock_handle) = spawn_mock_openai().await;
    let server = gui::start_server(&home, Some(&workspace), 0)
        .await
        .expect("start gui server");

    // 1. Save provider with stored secret credential
    let secret_key = "test-placeholder-not-a-secret";
    let (status, saved) = api_json(
        &server,
        "POST",
        "/api/settings/provider/save",
        Some(json!({
            "provider_id": "mock-openai",
            "protocol": "openai_chat_completions",
            "base_url": format!("http://127.0.0.1:{mock_port}/v1"),
            "credential_mode": "stored",
            "api_key": secret_key,
            "model": "mock-coder-v1",
            "context_tokens": 65536,
            "max_output_tokens": 4096,
            "json_object": true,
            "api_consent": true
        })),
    )
    .await;
    assert_eq!(status, 200, "save provider failed: {saved}");

    // 2. Verify secret never appears in bootstrap or status
    let (status, boot) = api_json(&server, "GET", "/api/bootstrap", None).await;
    assert_eq!(status, 200);
    let boot_str = boot.to_string();
    assert!(
        !boot_str.contains(secret_key),
        "API key must NEVER leak to GUI bootstrap!"
    );
    assert_eq!(boot["data"]["settings"]["credential"]["mode"], "stored");
    assert_eq!(boot["data"]["preferences"]["api_consent"], true);

    // 3. Probe & fetch models from mock server
    let (status, probe) = api_json(
        &server,
        "POST",
        "/api/settings/provider/probe",
        Some(json!({})),
    )
    .await;
    assert_eq!(status, 200, "probe failed: {probe}");
    assert_eq!(probe["data"]["reachable"], true);

    let (status, models) = api_json(
        &server,
        "POST",
        "/api/settings/provider/models",
        Some(json!({ "index": 0 })),
    )
    .await;
    assert_eq!(status, 200, "models failed: {models}");
    assert_eq!(models["data"]["models"][0]["id"], "mock-coder-v1");

    // 4. Toggle Plan mode & back
    let (status, _) = api_json(
        &server,
        "POST",
        "/api/chat/mode",
        Some(json!({ "plan": true })),
    )
    .await;
    assert_eq!(status, 200);
    let (_, boot) = api_json(&server, "GET", "/api/bootstrap", None).await;
    assert_eq!(boot["data"]["active_conversation"]["plan"], true);
    let (status, _) = api_json(
        &server,
        "POST",
        "/api/chat/mode",
        Some(json!({ "plan": false })),
    )
    .await;
    assert_eq!(status, 200);

    // 5. Queue add & clear
    let (status, q) = api_json(
        &server,
        "POST",
        "/api/chat/queue/add",
        Some(json!({ "text": "sıradaki iş" })),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(q["data"]["queue"].as_array().unwrap().len(), 1);
    let (status, q) = api_json(&server, "POST", "/api/chat/queue/clear", Some(json!({}))).await;
    assert_eq!(status, 200);
    assert!(q["data"]["queue"].as_array().unwrap().is_empty());

    // 6. Send real chat message -> streams from mock server -> finishes and persists
    let (status, sent) = api_json(
        &server,
        "POST",
        "/api/chat/send",
        Some(json!({ "text": "Selam Melissa" })),
    )
    .await;
    assert_eq!(status, 200, "chat send failed: {sent}");

    let mut reply = String::new();
    for _ in 0..40 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let (_, b) = api_json(&server, "GET", "/api/bootstrap", None).await;
        if b["data"]["active_job"].is_null() {
            if let Some(msgs) = b["data"]["active_conversation"]["messages"].as_array() {
                if let Some(last) = msgs.iter().rev().find(|m| m["role"] == "assistant") {
                    reply = last["text"].as_str().unwrap_or("").to_owned();
                    break;
                }
            }
        }
    }
    assert_eq!(reply, "Merhaba Melissa GUI!");

    // 7. Draft persistence & new/resume conversation
    let (_, boot_before) = api_json(&server, "GET", "/api/bootstrap", None).await;
    let first_conv_id = boot_before["data"]["active_conversation"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (status, _) = api_json(
        &server,
        "POST",
        "/api/chat/draft",
        Some(json!({ "draft": "taslak metin" })),
    )
    .await;
    assert_eq!(status, 200);

    let (status, _) = api_json(&server, "POST", "/api/chat/new", Some(json!({}))).await;
    assert_eq!(status, 200);
    // A delayed write, queue or send from the old tab must never affect the new chat.
    for path in ["/api/chat/draft", "/api/chat/queue/add", "/api/chat/send"] {
        let stale = json!({"conversation_id":first_conv_id,"draft":"geç yazı","text":"eski istek"});
        let (status, _) = api_json(&server, "POST", path, Some(stale)).await;
        assert_eq!(status, 409, "{path}");
    }
    let (_, fresh) = api_json(&server, "GET", "/api/bootstrap", None).await;
    assert_eq!(fresh["data"]["active_conversation"]["draft"], "");
    let (status, _) = api_json(
        &server,
        "POST",
        "/api/chat/resume",
        Some(json!({ "id": first_conv_id })),
    )
    .await;
    assert_eq!(status, 200);
    let (_, boot_resumed) = api_json(&server, "GET", "/api/bootstrap", None).await;
    assert_eq!(
        boot_resumed["data"]["active_conversation"]["draft"],
        "taslak metin"
    );

    // 8. Graceful shutdown via API
    let (status, _) = api_json(&server, "POST", "/api/shutdown", Some(json!({}))).await;
    assert_eq!(status, 200);
    let _ = tokio::time::timeout(Duration::from_secs(3), server.shutdown()).await;
    mock_handle.abort();
}

/// K01 checks both public entry points against the same physical task store.
/// No network provider, browser-local task generator or prefilled fixture.
#[tokio::test]
async fn cli_task_round_trips_through_gui_and_survives_restart() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("melissa state");
    let workspace = dir.path().join("Türkçe proje");
    std::fs::create_dir_all(&workspace).unwrap();
    let source = workspace.join("tarih.txt");
    std::fs::write(&source, "Aralık").unwrap();
    let server = gui::start_server(&home, Some(&workspace), 0).await.unwrap();
    let cli = |args: &[&str]| -> Value {
        let result = std::process::Command::new(env!("CARGO_BIN_EXE_melissa"))
            .arg("--home")
            .arg(&home)
            .arg("--json")
            .args(args)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        serde_json::from_slice(&result.stdout).unwrap()
    };
    let new = cli(&[
        "task",
        "new",
        "--workspace",
        workspace.to_str().unwrap(),
        "--goal",
        "Tarih filtresini incele",
        "--profile",
        "melissa.code.implementer",
    ]);
    let id = new["task_id"].as_str().unwrap();
    let canonical = cli(&["task", "show", id]);
    assert!(canonical["approval"]["pending"].as_bool().unwrap());
    let check = |detail: Value| {
        for field in [
            "task_id",
            "goal",
            "workspace",
            "state",
            "version",
            "model_budget",
            "source_digest",
            "approval",
        ] {
            assert_eq!(
                detail["data"]["task"][field], canonical[field],
                "field {field}"
            );
        }
    };
    for round in 0..2 {
        let (status, list) = api_json(&server, "GET", "/api/tasks", None).await;
        assert_eq!(status, 200);
        let rows = list["data"]["tasks"].as_array().unwrap();
        assert_eq!(rows.len(), 1, "round {round}");
        assert_eq!(rows[0]["task_id"], id);
        let (status, detail) =
            api_json(&server, "GET", &format!("/api/tasks/detail?id={id}"), None).await;
        assert_eq!(status, 200);
        check(detail);
    }
    server.shutdown().await;
    let server = gui::start_server(&home, Some(&workspace), 0).await.unwrap();
    let (_, detail) = api_json(&server, "GET", &format!("/api/tasks/detail?id={id}"), None).await;
    check(detail);
    assert_eq!(std::fs::read_to_string(source).unwrap(), "Aralık");
    server.shutdown().await;
}

#[tokio::test]
async fn fusion_is_explicit_persistent_and_bound_to_the_reviewed_pair() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("fusion");
    let server = gui::start_server(&home, None, 0).await.unwrap();
    let mut configs = vec![];
    for name in ["worker", "planner"] {
        // Loopback configuration only. Saving and pinning do not probe or bill a model.
        let payload = json!({"provider_id":name,"model":name,"credential_mode":"none",
            "protocol":"openai_chat_completions","base_url":"http://127.0.0.1:39901/v1",
            "context_tokens":32000,"max_output_tokens":4096});
        let (status, response) = api_json(
            &server,
            "POST",
            "/api/settings/provider/save",
            Some(payload),
        )
        .await;
        assert_eq!(status, 200, "{response}");
        configs.push(response["data"]["config_id"].clone());
    }
    for action in ["select", "remove", "models", "probe"] {
        let route = format!("/api/settings/provider/{action}");
        let stale = json!({"index":0,"config_id":configs[1]});
        assert_eq!(api_json(&server, "POST", &route, Some(stale)).await.0, 409);
    }
    let route = "/api/settings/fusion";
    let pair = json!({"planner":configs[1],"worker":configs[0],"confirmed":true});
    for bad in [
        json!({"planner":configs[1],"worker":configs[0]}),
        json!({"planner":configs[1],"worker":configs[1],"confirmed":true}),
        json!({"planner":"stale","worker":configs[0],"confirmed":true}),
        json!({"planner":configs[1],"worker":"stale","confirmed":true}),
    ] {
        let (status, _) = api_json(&server, "POST", route, Some(bad)).await;
        assert_ne!(status, 200);
    }
    let (status, reply) = api_json(&server, "POST", route, Some(pair.clone())).await;
    assert_eq!(status, 200, "{reply}");
    assert_eq!(reply["data"]["model"], "planner");
    assert_eq!(reply["data"]["fusion_worker"]["model"], "worker");
    assert_ne!(reply["data"]["config_id"], configs[1]);
    assert_ne!(api_json(&server, "POST", route, Some(pair)).await.0, 200);
    server.shutdown().await;
    let server = gui::start_server(&home, None, 0).await.unwrap();
    let (_, boot) = api_json(&server, "GET", "/api/bootstrap", None).await;
    let active = &boot["data"]["settings"];
    assert_eq!(active["fusion_worker"]["model"], "worker");
    assert!(
        !boot["data"]["preferences"]["api_consent"]
            .as_bool()
            .unwrap()
    );
    let remove = "/api/settings/provider/remove";
    assert_ne!(
        api_json(&server, "POST", remove, Some(json!({"index":0})))
            .await
            .0,
        200
    );
    let (status, reply) = api_json(
        &server,
        "POST",
        route,
        Some(json!({
        "planner":active["config_id"],"worker":null,"confirmed":true})),
    )
    .await;
    assert_eq!(status, 200, "{reply}");
    assert!(reply["data"]["fusion_worker"].is_null());
    assert_eq!(reply["data"]["config_id"], configs[1]);
    assert_eq!(
        api_json(&server, "POST", remove, Some(json!({"index":1})))
            .await
            .0,
        200
    );
    let (_, boot) = api_json(&server, "GET", "/api/bootstrap", None).await;
    assert!(
        boot["data"]["settings"].is_null(),
        "no silent fallback after deletion"
    );
    assert_eq!(boot["data"]["providers"].as_array().unwrap().len(), 1);
    server.shutdown().await;
}

#[tokio::test]
async fn project_search_binds_lines_to_current_visible_source_and_evicts_old_content() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("proje");
    let other = dir.path().join("başka");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    let docs = root.join("guide.md");
    std::fs::write(&docs, "# README\nTARİH filtresi 2.1\n").unwrap();
    std::fs::write(root.join("source.rs"), "fn load_date_filter() {}\n").unwrap();
    std::fs::write(root.join(".env"), "SECRET=hidden-needle").unwrap();
    std::fs::write(root.join("blob.bin"), b"hidden-needle\0").unwrap();
    let server = gui::start_server(&dir.path().join("home"), Some(&root), 0)
        .await
        .unwrap();
    let search = |q: &str| {
        api_json(
            &server,
            "POST",
            "/api/workspace/search",
            Some(json!({"query":q})),
        )
    };
    let (status, first) = search("tarih 2.1").await;
    assert_eq!(status, 200, "{first}");
    let data = &first["data"];
    assert_eq!(data["indexed_files"], 2);
    assert_eq!(data["hits"].as_array().unwrap().len(), 1);
    let hit = &data["hits"][0];
    assert_eq!(hit["path"], "guide.md");
    assert_eq!(hit["line"], 2);
    let link = format!(
        "/api/workspace/file?path=guide.md&line=2&digest={}",
        hit["digest"].as_str().unwrap()
    );
    let (status, page) = api_json(&server, "GET", &link, None).await;
    assert_eq!(status, 200);
    assert_eq!(page["data"]["context"]["lines"][1], "TARİH filtresi 2.1");
    let (_, symbol) = search("LOAD_DATE_FILTER").await;
    assert_eq!(symbol["data"]["hits"][0]["path"], "source.rs");
    assert_eq!(symbol["data"]["reindexed_files"], 0);
    let (_, hidden) = search("hidden-needle").await;
    assert_eq!(hidden["data"]["hits"], json!([]));
    let (_, tree) = api_json(&server, "GET", "/api/workspace/tree", None).await;
    assert!(!tree.to_string().contains(".env"));
    assert_eq!(search("   ").await.0, 400);
    assert_eq!(search(&"x".repeat(257)).await.0, 400);
    std::fs::write(&docs, "Düzeltildi\n").unwrap();
    assert_eq!(api_json(&server, "GET", &link, None).await.0, 409);
    assert_eq!(search("TARİH").await.1["data"]["hits"], json!([]));
    assert_eq!(search("düzeltildi").await.1["data"]["hits"][0]["line"], 1);
    std::fs::remove_file(&docs).unwrap();
    assert_eq!(search("düzeltildi").await.1["data"]["hits"], json!([]));
    std::fs::write(
        root.join("large.txt"),
        format!("{}ş\nSon satır\n", "a".repeat(256 * 1024 - 1)),
    )
    .unwrap();
    let (_, large) = api_json(&server, "GET", "/api/workspace/file?path=large.txt", None).await;
    assert_eq!(large["data"]["binary"], false);
    assert_eq!(large["data"]["truncated"], true);
    let (_, late) = api_json(
        &server,
        "GET",
        "/api/workspace/file?path=large.txt&line=2",
        None,
    )
    .await;
    assert_eq!(late["data"]["context"]["lines"][1], "Son satır");
    let (status, _) = api_json(
        &server,
        "POST",
        "/api/workspace/select",
        Some(json!({"path":other})),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(
        search("load_date_filter").await.1["data"]["hits"],
        json!([])
    );
    server.shutdown().await;
}

/// Reconnect and delivery regressions on the real loopback host. This covers
/// only the local control plane. It does not exercise phones or other devices.
#[tokio::test]
async fn local_recovery_replays_1000_events_across_twenty_host_restarts() {
    use melissa_cli::app::App;
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let workspace = dir.path().join("project");
    std::fs::create_dir_all(&workspace).unwrap();
    let source = workspace.join("notes.txt");
    std::fs::write(&source, "kullanıcı değişikliği\n").unwrap();
    let mut server = gui::start_server(&home, Some(&workspace), 0).await.unwrap();
    let mut configs = vec![];
    for name in ["first", "second"] {
        let (status, result) = api_json(
            &server,
            "POST",
            "/api/settings/provider/save",
            Some(
                json!({"provider_id":name, "model":name, "credential_mode":"none",
                "protocol":"openai_chat_completions","base_url":"http://127.0.0.1:39901/v1",
                "context_tokens":32000,"max_output_tokens":4096}),
            ),
        )
        .await;
        assert_eq!(status, 200);
        configs.push(result["data"]["config_id"].clone());
    }
    let app = App::open(&home).unwrap();
    let mut events = 0;
    for cycle in 0..20 {
        let task = app
            .create(
                &workspace,
                &format!("İnceleme {cycle}"),
                "melissa.code.implementer",
                vec![],
            )
            .unwrap();
        let id = task["task_id"].as_str().unwrap();
        let (_, boot) = api_json(&server, "GET", "/api/bootstrap", None).await;
        let old = boot["data"]["active_conversation"]["id"].as_str().unwrap();
        assert_eq!(
            api_json(&server, "POST", "/api/chat/new", Some(json!({})))
                .await
                .0,
            200
        );

        // Send a full cancellation then deliberately discard the response.
        // Wait for the committed state before restarting the server.
        let payload = json!({"task_id":id}).to_string();
        let request = format!(
            "POST /api/execution/cancel HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\nX-Melissa-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n{payload}",
            port = server.port,
            token = server.token,
            len = payload.len()
        );
        let mut link = TcpStream::connect(("127.0.0.1", server.port))
            .await
            .unwrap();
        link.write_all(request.as_bytes()).await.unwrap();
        link.shutdown().await.unwrap();
        drop(link);
        let canonical = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                tokio::time::sleep(Duration::from_millis(10)).await;
                if let Ok(record) = app.show(id)
                    && record["state"] == "cancelled"
                {
                    break record;
                }
            }
        })
        .await
        .unwrap();
        let old_token = server.token.clone();
        server.shutdown().await;
        server = gui::start_server(&home, Some(&workspace), 0).await.unwrap();
        assert!(
            server.token != old_token,
            "a restart must rotate the session"
        );
        for round in 0..10 {
            let (status, result) = api_json(
                &server,
                "POST",
                "/api/execution/cancel",
                Some(json!({"task_id":id})),
            )
            .await;
            assert_eq!(status, 200);
            assert_eq!(result["data"]["already_cancelled"], true);
            events += 1;
            assert!(matches!(
                app.approve(
                    id,
                    task["approval"]["request_id"].as_str().unwrap(),
                    task["approval"]["digest"].as_str().unwrap()
                ),
                Err(melissa_cli::Error::Conflict(_))
            ));
            events += 1;
            let path =
                ["/api/chat/send", "/api/chat/draft", "/api/chat/queue/add"][(cycle + round) % 3];
            let delayed = json!({"conversation_id":old,"draft":"eski","text":"geç"});
            assert_eq!(api_json(&server, "POST", path, Some(delayed)).await.0, 409);
            events += 1;
            let action = if round % 2 == 0 { "select" } else { "remove" };
            let stale = json!({"index":0,"config_id":configs[1]});
            assert_eq!(
                api_json(
                    &server,
                    "POST",
                    &format!("/api/settings/provider/{action}"),
                    Some(stale)
                )
                .await
                .0,
                409
            );
            events += 1;
            let (status, result) =
                api_json(&server, "GET", &format!("/api/tasks/detail?id={id}"), None).await;
            assert_eq!(status, 200);
            let actual = &result["data"]["task"];
            for key in [
                "state",
                "task_id",
                "version",
                "model_budget",
                "source_digest",
            ] {
                assert_eq!(actual[key], canonical[key], "cycle {cycle}, field {key}");
            }
            events += 1;
        }
        let (_, boot) = api_json(&server, "GET", "/api/bootstrap", None).await;
        let data = &boot["data"];
        assert_eq!(data["settings"]["config_id"], configs[1]);
        assert_eq!(data["providers"].as_array().unwrap().len(), 2);
        assert_eq!(data["active_conversation"]["draft"], "");
        assert_eq!(data["queue"], json!([]));
        assert_eq!(data["tasks"]["tasks"].as_array().unwrap().len(), cycle + 1);
        assert_eq!(
            std::fs::read_to_string(&source).unwrap(),
            "kullanıcı değişikliği\n"
        );
    }
    assert_eq!(events, 1000);
    server.shutdown().await;
}

#[tokio::test]
async fn selecting_projects_keeps_each_draft_local_and_rejects_invalid_explicit_paths() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let first = dir.path().join("first");
    let second = dir.path().join("second");
    for root in [&first, &second] {
        std::fs::create_dir_all(root).unwrap();
    }
    let server = gui::start_server(&home, Some(&first), 0).await.unwrap();
    let (status, _) = api_json(
        &server,
        "POST",
        "/api/settings/provider/save",
        Some(json!({
            "provider_id":"local","model":"test","credential_mode":"none",
            "protocol":"openai_chat_completions","base_url":"http://127.0.0.1:39901/v1",
            "context_tokens":32000,"max_output_tokens":4096
        })),
    )
    .await;
    assert_eq!(status, 200);
    let (_, boot) = api_json(&server, "GET", "/api/bootstrap", None).await;
    let first_id = &boot["data"]["active_conversation"]["id"];
    let (status, _) = api_json(
        &server,
        "POST",
        "/api/chat/draft",
        Some(json!({"conversation_id":first_id,"draft":"ilk proje için"})),
    )
    .await;
    assert_eq!(status, 200);
    for root in [&second, &first] {
        let (status, _) = api_json(
            &server,
            "POST",
            "/api/workspace/select",
            Some(json!({"path":root})),
        )
        .await;
        assert_eq!(status, 200);
        let (_, boot) = api_json(&server, "GET", "/api/bootstrap", None).await;
        let conv = &boot["data"]["active_conversation"];
        assert_eq!(conv["workspace"], json!(root));
        if root == &second {
            assert_ne!(&conv["id"], first_id);
            assert_eq!(conv["draft"], "");
        } else {
            assert_eq!(&conv["id"], first_id);
            assert_eq!(conv["draft"], "ilk proje için");
        }
    }
    server.shutdown().await;
    assert!(
        gui::start_server(&home, Some(&dir.path().join("missing")), 0)
            .await
            .is_err()
    );
    assert!(gui::start_server(&home, Some(&home), 0).await.is_err());
}

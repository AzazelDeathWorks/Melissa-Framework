//! Codex/Antigravity-style local desktop GUI backed by Melissa's real host engine.
//! Serves a self-contained workbench on 127.0.0.1 with per-session token auth and SSE streaming.
pub(crate) mod api;
pub(crate) mod http;
pub(crate) mod search;

use crate::{
    Error, Result,
    app::{App, absolute},
    console::{self, chat::Conversation, settings},
};
use serde::Serialize;
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::{
    net::TcpListener,
    sync::{Mutex, broadcast, watch},
};

#[derive(Clone, Debug, Serialize)]
pub(crate) struct LiveTool {
    pub id: String,
    pub name: String,
    pub state: String,
    pub detail: String,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct NoticeEntry {
    pub id: u64,
    pub level: String,
    pub text: String,
    pub timestamp_ms: u64,
}

pub(crate) struct ActiveJob {
    pub kind: &'static str, // "chat" | "execution"
    pub session_id: String,
    pub task_id: Option<String>,
    pub cancel: Arc<AtomicBool>,
    pub live_text: String,
    pub live_tools: Vec<LiveTool>,
    pub started_ms: u64,
}

pub(crate) struct GuiState {
    pub home: PathBuf,
    pub workspace: Option<PathBuf>,
    search: Arc<std::sync::Mutex<search::Index>>,
    library: Arc<std::sync::Mutex<crate::library::Cache>>,
    library_cancel: watch::Sender<()>,
    pub conversation: Option<Conversation>,
    pub active_job: Option<ActiveJob>,
    pub active_job_handle: Option<tokio::task::JoinHandle<()>>,
    pub notices: Vec<NoticeEntry>,
    pub next_notice_id: u64,
}

impl GuiState {
    pub fn push_notice(&mut self, level: &str, text: impl Into<String>) {
        self.next_notice_id += 1;
        let ts = crate::app::now().unwrap_or(0);
        self.notices.push(NoticeEntry {
            id: self.next_notice_id,
            level: level.into(),
            text: text.into(),
            timestamp_ms: ts,
        });
        if self.notices.len() > 80 {
            let drain = self.notices.len() - 80;
            self.notices.drain(..drain);
        }
    }
}

pub(crate) struct SharedGui {
    pub state: Mutex<GuiState>,
    pub agent_wake: tokio::sync::Notify,
    pub baseline: crate::process_measurement::Sample,
    pub token: String,
    pub port: u16,
    pub events: broadcast::Sender<http::SseEvent>,
    pub shutdown: watch::Sender<bool>,
}

impl SharedGui {
    pub fn emit(&self, event: &'static str, payload: serde_json::Value) {
        let _ = self.events.send(http::SseEvent {
            event,
            data: payload.to_string(),
        });
    }
}

pub struct GuiServer {
    pub port: u16,
    pub token: String,
    pub url: String,
    shutdown: watch::Sender<bool>,
    handle: tokio::task::JoinHandle<()>,
}

impl GuiServer {
    pub async fn shutdown(self) {
        let _ = self.shutdown.send(true);
        let _ = self.handle.await;
    }
}

fn generate_token() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| Error::Io)?;
    let mut out = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    Ok(out)
}

fn initial_workspace(app: &App, requested: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = requested {
        // A misspelled explicit path must never open the previous project.
        let abs = absolute(p).ok()?;
        return (abs.is_dir() && console::suitable_project(app, &abs)).then_some(abs);
    }
    if let Ok(prefs) = settings::read(app) {
        if let Some(last) = prefs.last_project {
            if last.is_dir() && console::suitable_project(app, &last) {
                return Some(last);
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        if cwd.is_dir() && console::suitable_project(app, &cwd) {
            return Some(cwd);
        }
    }
    None
}

fn initial_conversation(app: &App, workspace: Option<&Path>) -> Option<Conversation> {
    if let Ok(list) = console::chat::list(app, workspace) {
        if let Some(latest) = list
            .into_iter()
            .find(|c| c.workspace.as_deref() == workspace)
        {
            return Some(latest);
        }
    }
    if let Ok(s) = app.settings() {
        if let Ok(mut c) = Conversation::new_in(workspace, &s) {
            let _ = c.save(app);
            return Some(c);
        }
    }
    None
}

pub async fn start_server(home: &Path, workspace: Option<&Path>, port: u16) -> Result<GuiServer> {
    let home = absolute(home)?;
    let app = console::open_app(&home)?;
    let requested = workspace;
    let workspace = initial_workspace(&app, requested);
    if requested.is_some() && workspace.is_none() {
        return Err(Error::Usage(
            "Seçilen proje klasörü açılamadı. Klasör yolunu kontrol et.",
        ));
    }
    let conversation = initial_conversation(&app, workspace.as_deref());
    let token = generate_token()?;

    let listener = TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|_| Error::Io)?;
    let bound_port = listener.local_addr().map_err(|_| Error::Io)?.port();
    let (events, _) = broadcast::channel(512);
    let (shutdown, mut shutdown_rx) = watch::channel(false);

    let shared = Arc::new(SharedGui {
        agent_wake: tokio::sync::Notify::new(),
        baseline: crate::process_measurement::sample(),
        state: Mutex::new(GuiState {
            home: home.clone(),
            workspace,
            search: Arc::default(),
            library: Arc::default(),
            library_cancel: watch::channel(()).0,
            conversation,
            active_job: None,
            active_job_handle: None,
            notices: Vec::new(),
            next_notice_id: 0,
        }),
        token: token.clone(),
        port: bound_port,
        events,
        shutdown: shutdown.clone(),
    });

    let clock = tokio::spawn(agent_clock(shared.clone(), shutdown.subscribe()));
    let shared_loop = shared.clone();
    let handle = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
                accepted = listener.accept() => {
                    let Ok((mut stream, _addr)) = accepted else {
                        continue;
                    };
                    let ctx = shared_loop.clone();
                    tokio::spawn(async move {
                        let req = match http::read_request(&mut stream).await {
                            Ok(Some(r)) => r,
                            Ok(None) => return,
                            Err(resp) => {
                                http::write_response(&mut stream, resp).await;
                                return;
                            }
                        };
                        if let Err(resp) = http::validate_host_and_origin(&req, ctx.port) {
                            http::write_response(&mut stream, resp).await;
                            return;
                        }
                        if req.method == "GET" && req.path == "/api/events" {
                            if let Err(resp) = http::validate_token(&req, &ctx.token, true) {
                                http::write_response(&mut stream, resp).await;
                                return;
                            }
                            let rx = ctx.events.subscribe();
                            let sd = ctx.shutdown.subscribe();
                            http::serve_sse(&mut stream, rx, sd).await;
                            return;
                        }
                        let resp = api::handle(ctx, req).await;
                        http::write_response(&mut stream, resp).await;
                    });
                }
            }
        }
        let _ = clock.await;
        let job_handle = {
            let mut guard = shared_loop.state.lock().await;
            if let Some(job) = &guard.active_job {
                job.cancel.store(true, Ordering::Release);
                if let Some(task_id) = &job.task_id {
                    if let Ok(app) = console::open_app(&guard.home) {
                        let _ = app.request_control(task_id, "pause");
                    }
                }
            }
            guard.active_job_handle.take()
        };
        if let Some(handle) = job_handle {
            let _ = tokio::time::timeout(std::time::Duration::from_secs(10), handle).await;
        }
    });

    let url = format!("http://127.0.0.1:{bound_port}/#token={token}");
    Ok(GuiServer {
        port: bound_port,
        token,
        url,
        shutdown,
        handle,
    })
}

pub async fn run(
    home: &Path,
    workspace: Option<&Path>,
    port: Option<u16>,
    open_browser: bool,
) -> Result {
    let server = start_server(home, workspace, port.unwrap_or(0)).await?;
    println!("Melissa GUI hazır: {}", server.url);
    println!("Durdurmak için Ctrl+C veya arayüzden Çıkış kullan.");
    let _launch_file = if open_browser {
        launch_browser(home, &server.url)
    } else {
        None
    };
    let mut shutdown_rx = server.shutdown.subscribe();
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {
            let _ = server.shutdown.send(true);
        }
        _ = async {
            loop {
                if shutdown_rx.changed().await.is_err() || *shutdown_rx.borrow() {
                    break;
                }
            }
        } => {}
    }
    let _ = server.handle.await;
    Ok(())
}

struct LaunchFileGuard(PathBuf);

impl Drop for LaunchFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn create_private_launcher(home: &Path, url: &str) -> Option<LaunchFileGuard> {
    let dir = home.join("gui-launch");
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        let mut b = std::fs::DirBuilder::new();
        b.recursive(true).mode(0o700);
        b.create(&dir).ok()?;
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(&dir).ok()?;
    }
    let id = generate_token().ok()?;
    let path = dir.join(format!("open-{}.html", &id[..16]));
    let html = format!(
        r#"<!doctype html><meta charset="utf-8"><script>location.replace({});</script>"#,
        serde_json::to_string(url).ok()?
    );
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&path)
            .ok()?;
        f.write_all(html.as_bytes()).ok()?;
    }
    #[cfg(windows)]
    {
        write_owner_only_windows(&path, html.as_bytes())?;
    }
    #[cfg(not(any(unix, windows)))]
    {
        std::fs::write(&path, html.as_bytes()).ok()?;
    }
    let cleanup = path.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(15)).await;
        let _ = std::fs::remove_file(cleanup);
    });
    Some(LaunchFileGuard(path))
}

#[cfg(windows)]
fn write_owner_only_windows(path: &Path, data: &[u8]) -> Option<()> {
    use std::io::Write;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::FromRawHandle;
    use std::ptr;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
    };
    use windows_sys::Win32::Security::{
        GetTokenInformation, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CREATE_NEW, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_WRITE,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token = ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let mut len = 0u32;
        GetTokenInformation(token, TokenUser, ptr::null_mut(), 0, &mut len);
        if len == 0 {
            CloseHandle(token);
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        let ok = GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), len, &mut len);
        CloseHandle(token);
        if ok == 0 {
            return None;
        }
        let user = &*buf.as_ptr().cast::<TOKEN_USER>();
        let mut sid_ptr = ptr::null_mut();
        if ConvertSidToStringSidW(user.User.Sid, &mut sid_ptr) == 0 {
            return None;
        }
        let mut n = 0usize;
        while *sid_ptr.add(n) != 0 {
            n += 1;
        }
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(sid_ptr, n));
        LocalFree(sid_ptr.cast());

        let sddl: Vec<u16> = format!("D:P(A;;GA;;;{sid})")
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let mut descriptor = ptr::null_mut();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            1,
            &mut descriptor,
            ptr::null_mut(),
        ) == 0
        {
            return None;
        }
        let attributes = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        let wide_path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let handle = CreateFileW(
            wide_path.as_ptr(),
            FILE_GENERIC_WRITE,
            0,
            &attributes,
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL,
            ptr::null_mut(),
        );
        LocalFree(descriptor);
        if handle == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut file = std::fs::File::from_raw_handle(handle as *mut std::ffi::c_void);
        file.write_all(data).ok()?;
        Some(())
    }
}

fn launch_browser(home: &Path, url: &str) -> Option<LaunchFileGuard> {
    let guard = create_private_launcher(home, url)?;
    let target = url::Url::from_file_path(&guard.0)
        .map(|u| u.to_string())
        .ok()?;
    #[cfg(target_os = "linux")]
    {
        let app_arg = format!("--app={target}");
        for browser in [
            "google-chrome",
            "chromium",
            "chromium-browser",
            "microsoft-edge",
            "brave-browser",
        ] {
            if std::process::Command::new(browser)
                .arg(&app_arg)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .is_ok()
            {
                return Some(guard);
            }
        }
        let _ = std::process::Command::new("xdg-open")
            .arg(&target)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open")
            .arg(&target)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", &target])
            .creation_flags(0x08000000)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
    Some(guard)
}

pub(crate) fn sanitize_settings(s: &crate::settings::Settings) -> serde_json::Value {
    let credential_kind = match &s.credential {
        crate::settings::Credential::Environment { name } => json!({ "mode": "env", "env": name }),
        crate::settings::Credential::File { path } => json!({ "mode": "file", "path": path }),
        crate::settings::Credential::Stored { id, .. } => json!({ "mode": "stored", "id": id }),
        crate::settings::Credential::None => json!({ "mode": "none" }),
    };
    let protocol = match s.protocol {
        melissa_model_gateway::Protocol::OpenAiChatCompletions => "openai_chat_completions",
        melissa_model_gateway::Protocol::OpenAiResponses => "openai_responses",
        melissa_model_gateway::Protocol::AnthropicMessages => "anthropic_messages",
    };
    let worker = s
        .approved_models()
        .find(|(id, _)| *id != "cli-selected")
        .map(|(_, w)| json!({"provider_id":w.provider_id,"model":w.model,"endpoint":w.endpoint}));
    json!({
        "config_id": s.digest().ok(),
        "fusion_worker": worker,
        "provider_id": s.provider_id,
        "model": s.model,
        "protocol": protocol,
        "endpoint": s.endpoint,
        "context_tokens": s.context_tokens,
        "max_output_tokens": s.max_output_tokens,
        "json_object": s.json_object,
        "native_json_schema": s.native_json_schema,
        "vision": s.capabilities.vision,
        "credential": credential_kind,
        "rate_card": {
            "input_micro_usd_per_1m": s.rate_card.input_micro_usd_per_million,
            "output_micro_usd_per_1m": s.rate_card.output_micro_usd_per_million,
            "source": format!("{:?}", s.rate_card.source),
        }
    })
}

async fn agent_clock(ctx: Arc<SharedGui>, mut shutdown: watch::Receiver<bool>) {
    use std::time::Duration;
    while !*shutdown.borrow() {
        let (home, root) = {
            let state = ctx.state.lock().await;
            (state.home.clone(), state.workspace.clone())
        };
        let delay = if let Some(root) = root {
            match crate::agents::tick(&home, &root).await {
                Ok((delay, changed)) => {
                    if changed {
                        ctx.emit("agents_changed", json!({}));
                    }
                    delay
                }
                Err(Error::Conflict(_)) => 1000,
                Err(_) => 60000,
            }
        } else {
            60000
        };
        tokio::select! {
            _=shutdown.changed()=>break,
            _=ctx.agent_wake.notified()=>(),
            _=tokio::time::sleep(Duration::from_millis(delay))=>(),
        }
    }
}

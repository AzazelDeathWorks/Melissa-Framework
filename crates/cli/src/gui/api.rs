//! Host-side REST API handlers for the Melissa desktop GUI.
//! Every action delegates to Melissa's real host engine without weakening authorization or accounting.
use super::{
    ActiveJob, LiveTool, SharedGui,
    http::{Request, Response, validate_token},
    sanitize_settings,
};
use crate::{
    Error, Result,
    app::{App, absolute, safe_path},
    console::{self, chat::Conversation, configure, execution, settings, status},
    settings::{Credential, Settings},
};
use melissa_model_gateway::{
    Message, Protocol,
    routing::{Capabilities, PriceSource, RateCard},
};
use melissa_repository::Repository;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use zeroize::Zeroizing;

const INDEX_HTML: &str = include_str!("assets/index.html");
const STYLE_CSS: &str = include_str!("assets/style.css");
const APP_JS: &str = include_str!("assets/app.js");

pub(crate) async fn handle(ctx: Arc<SharedGui>, req: Request) -> Response {
    if req.method == "GET" {
        match req.path.as_str() {
            "/" | "/index.html" => return Response::html(INDEX_HTML.as_bytes().to_vec()),
            "/assets/style.css" => {
                return Response::static_asset(
                    "text/css; charset=utf-8",
                    STYLE_CSS.as_bytes().to_vec(),
                );
            }
            "/assets/app.js" => {
                return Response::static_asset(
                    "application/javascript; charset=utf-8",
                    APP_JS.as_bytes().to_vec(),
                );
            }
            _ => {}
        }
    }

    if !req.path.starts_with("/api/") {
        return Response::error(404, "usage", "Sayfa bulunamadı.");
    }
    if let Err(resp) = validate_token(&req, &ctx.token, false) {
        return resp;
    }

    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/api/bootstrap") => bootstrap(ctx).await,
        ("GET", "/api/status") => get_status(ctx).await,
        ("POST", "/api/agents") => agents(ctx, req).await,
        ("POST", "/api/library") => library(ctx, req).await,
        ("POST", "/api/library/release") => {
            let cache = {
                let guard = ctx.state.lock().await;
                guard.library_cancel.send_replace(());
                guard.library.clone()
            };
            let released = tokio::task::spawn_blocking(move || {
                if let Ok(mut index) = cache.lock() {
                    index.clear();
                    true
                } else {
                    false
                }
            })
            .await
            .unwrap_or(false);
            Response::ok(json!({"released":released}))
        }
        ("POST", "/api/chat/send") => chat_send(ctx, req).await,
        ("POST", "/api/chat/stop") => chat_stop(ctx).await,
        ("POST", "/api/chat/mode") => chat_mode(ctx, req).await,
        ("POST", "/api/chat/draft") => chat_draft(ctx, req).await,
        ("POST", "/api/chat/new") => chat_new(ctx, req).await,
        ("POST", "/api/chat/resume") => chat_resume(ctx, req).await,
        ("POST", "/api/chat/queue/add") => queue_add(ctx, req).await,
        ("POST", "/api/chat/queue/remove") => queue_remove(ctx, req).await,
        ("POST", "/api/chat/queue/clear") => queue_clear(ctx).await,
        ("POST", "/api/execution/prepare") => execution_prepare(ctx, req).await,
        ("POST", "/api/execution/approve") => execution_approve(ctx, req).await,
        ("POST", "/api/execution/resume") => execution_resume(ctx, req).await,
        ("POST", "/api/execution/cancel") => execution_cancel(ctx, req).await,
        ("POST", "/api/execution/answer") => execution_answer(ctx, req).await,
        ("POST", "/api/execution/steer") => execution_steer(ctx, req).await,
        ("POST", "/api/execution/scope/approve") => execution_scope_approve(ctx, req).await,
        ("POST", "/api/stage/preview") => stage_review(ctx, req, false).await,
        ("POST", "/api/stage/commit") => stage_review(ctx, req, true).await,
        ("GET", "/api/diff") => get_diff(ctx, req).await,
        ("GET", "/api/undo/changes") => undo_changes(ctx, req).await,
        ("POST", "/api/undo/preview") => undo_preview(ctx, req).await,
        ("POST", "/api/undo/apply") => undo_apply(ctx, req).await,
        ("POST", "/api/workspace/select") => workspace_select(ctx, req).await,
        ("POST", "/api/workspace/search") => workspace_search(ctx, req).await,
        ("GET", "/api/workspace/tree") => workspace_tree(ctx, req).await,
        ("GET", "/api/workspace/file") => workspace_file(ctx, req).await,
        ("GET", "/api/workspace/doctor") => workspace_doctor(ctx).await,
        ("POST", "/api/settings/consent") => settings_consent(ctx, req).await,
        ("POST", "/api/settings/provider/save") => provider_save(ctx, req).await,
        ("POST", "/api/settings/fusion") => configure_fusion(ctx, req).await,
        ("POST", "/api/settings/provider/select") => provider_select(ctx, req).await,
        ("POST", "/api/settings/provider/remove") => provider_remove(ctx, req).await,
        ("POST", "/api/settings/provider/models") => provider_models(ctx, req).await,
        ("POST", "/api/settings/provider/probe") => provider_probe(ctx, req).await,
        ("GET", "/api/tasks") => get_tasks(ctx).await,
        ("GET", "/api/tasks/detail") => get_task_detail(ctx, req).await,
        ("POST", "/api/shutdown") => {
            let _ = ctx.shutdown.send(true);
            Response::ok(json!({ "shutting_down": true }))
        }
        _ => Response::error(404, "usage", "Bilinmeyen API uç noktası."),
    }
}

fn serialize_message(msg: &Message, index: usize) -> Value {
    match msg {
        Message::User { text } => json!({
            "index": index,
            "role": "user",
            "text": text,
            "images": 0,
        }),
        Message::UserImages { text, images } => json!({
            "index": index,
            "role": "user",
            "text": text,
            "images": images.len(),
        }),
        Message::Assistant { response } => {
            let tool_calls: Vec<Value> = response
                .calls
                .iter()
                .map(|c| {
                    json!({
                        "id": c.id,
                        "name": c.name,
                        "arguments": c.arguments,
                    })
                })
                .collect();
            json!({
                "index": index,
                "role": "assistant",
                "text": response.text,
                "tool_calls": tool_calls,
                "stop_reason": format!("{:?}", response.stop),
                "usage": {
                    "input_tokens": response.usage.input_tokens,
                    "output_tokens": response.usage.output_tokens,
                    "cached_input_tokens": response.usage.cached_input_tokens,
                }
            })
        }
        Message::ToolResult {
            call_id,
            content,
            is_error,
        } => json!({
            "index": index,
            "role": "tool",
            "call_id": call_id,
            "content": content,
            "is_error": is_error,
        }),
        Message::ToolImages {
            call_id,
            content,
            is_error,
            images,
        } => json!({
            "index": index,
            "role": "tool",
            "call_id": call_id,
            "content": content,
            "is_error": is_error,
            "images": images.len(),
        }),
    }
}

fn serialize_conversation(c: &Conversation) -> Value {
    let messages: Vec<Value> = c
        .messages
        .iter()
        .enumerate()
        .map(|(i, m)| serialize_message(m, i))
        .collect();
    json!({
        "id": c.id,
        "workspace": c.workspace,
        "title": c.title,
        "model": c.model,
        "provider_id": c.provider_id,
        "endpoint": c.endpoint,
        "plan": c.plan,
        "proposal": c.proposal,
        "draft": c.draft,
        "input_tokens": c.input_tokens,
        "output_tokens": c.output_tokens,
        "cost_micro_usd": c.cost_micro_usd,
        "pending": c.pending,
        "last_task": c.last_task,
        "updated_ms": c.updated_ms,
        "revision": c.revision,
        "summary": c.summary,
        "summary_through": c.summary_through,
        "last_context": c.last_context,
        "messages": messages,
    })
}

fn serialize_conversation_summary(c: &Conversation) -> Value {
    json!({
        "id": c.id,
        "workspace": c.workspace,
        "title": c.title,
        "model": c.model,
        "provider_id": c.provider_id,
        "plan": c.plan,
        "pending": c.pending.is_some(),
        "has_proposal": c.proposal.is_some(),
        "last_task": c.last_task,
        "message_count": c.messages.len(),
        "updated_ms": c.updated_ms,
    })
}

fn pending_interaction(app: &App, task_id: Option<&str>) -> Value {
    let Some(task) = task_id else {
        return Value::Null;
    };
    let Ok(view) = app.conversation_view(task) else {
        return Value::Null;
    };
    let brief = &view["brief"];
    let questions: Vec<Value> = brief["questions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|q| q["answer"].is_null())
        .cloned()
        .collect();
    let pending_scope = brief
        .get("pending_scope")
        .filter(|v| !v.is_null())
        .cloned()
        .unwrap_or(Value::Null);
    if questions.is_empty() && pending_scope.is_null() {
        return Value::Null;
    }
    json!({
        "task_id": task,
        "questions": questions,
        "pending_scope": pending_scope,
    })
}

async fn bootstrap(ctx: Arc<SharedGui>) -> Response {
    let guard = ctx.state.lock().await;
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    let prefs = settings::read(&app).unwrap_or_default();
    let active_settings = app.settings().ok();
    let providers: Vec<Value> = settings::providers(&app)
        .unwrap_or_default()
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let mut v = sanitize_settings(s);
            v["index"] = json!(i);
            v["active"] =
                json!(active_settings.as_ref().is_some_and(|cur| {
                    cur.provider_id == s.provider_id && cur.model == s.model
                }));
            v
        })
        .collect();
    let presets: Vec<Value> = settings::PRESETS
        .iter()
        .map(|p| {
            let protocol = match p.protocol {
                Protocol::OpenAiChatCompletions => "openai_chat_completions",
                Protocol::OpenAiResponses => "openai_responses",
                Protocol::AnthropicMessages => "anthropic_messages",
            };
            json!({
                "label": p.label,
                "id": p.id,
                "protocol": protocol,
                "base": p.base,
                "env": p.env,
            })
        })
        .collect();
    let conversations: Vec<Value> = console::chat::list(&app, None)
        .unwrap_or_default()
        .iter()
        .map(serialize_conversation_summary)
        .collect();

    let queue_key = guard
        .conversation
        .as_ref()
        .map(|c| c.id.clone())
        .unwrap_or_default();
    let queue = prefs.queues.get(&queue_key).cloned().unwrap_or_default();
    let resources = crate::process_measurement::Measurement::observe(&ctx.baseline);
    let status_text = status::report(
        active_settings.as_ref(),
        guard.conversation.as_ref(),
        guard.active_job.is_some(),
        guard.conversation.as_ref().is_some_and(|c| c.plan),
        queue.len(),
        &resources,
    );
    let active_job = guard.active_job.as_ref().map(|j| {
        json!({
            "kind": j.kind,
            "session_id": j.session_id,
            "task_id": j.task_id,
            "live_text": j.live_text,
            "live_tools": j.live_tools,
            "started_ms": j.started_ms,
        })
    });
    let active_task_id = guard
        .active_job
        .as_ref()
        .and_then(|j| j.task_id.as_deref())
        .or_else(|| {
            guard
                .conversation
                .as_ref()
                .and_then(|c| c.last_task.as_deref())
        });
    let pending = pending_interaction(&app, active_task_id);
    let tasks = app
        .list()
        .unwrap_or_else(|_| json!({ "unavailable": true }));
    let commands: Vec<Value> = console::commands::COMMANDS
        .iter()
        .map(|(name, desc)| json!({ "name": name, "description": desc }))
        .collect();

    Response::ok(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "home": guard.home,
        "workspace": guard.workspace,
        "settings": active_settings.as_ref().map(sanitize_settings),
        "providers": providers,
        "presets": presets,
        "preferences": {
            "api_consent": prefs.api_consent,
            "spending_micro_usd": prefs.spending_micro_usd,
            "last_project": prefs.last_project,
        },
        "conversations": conversations,
        "active_conversation": guard.conversation.as_ref().map(serialize_conversation),
        "queue": queue,
        "active_job": active_job,
        "pending_interaction": pending,
        "notices": guard.notices,
        "tasks": tasks,
        "commands": commands,
        "resources": {
            "scope": crate::process_measurement::SCOPE,
            "sample": {
                "rss_bytes": resources.latest.working_set_bytes,
                "peak_rss_bytes": resources.latest.process_lifetime_peak_working_set_bytes,
                "cpu_ms": resources.latest.cpu_time_us.map(|us| us as f64 / 1000.0),
                "raw": resources,
            },
            "report": status_text,
        }
    }))
}

async fn get_status(ctx: Arc<SharedGui>) -> Response {
    let guard = ctx.state.lock().await;
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    let active_settings = app.settings().ok();
    let prefs = settings::read(&app).unwrap_or_default();
    let queue_len = guard
        .conversation
        .as_ref()
        .and_then(|c| prefs.queues.get(&c.id))
        .map(|q| q.len())
        .unwrap_or(0);
    let resources = crate::process_measurement::Measurement::observe(&ctx.baseline);
    let report = status::report(
        active_settings.as_ref(),
        guard.conversation.as_ref(),
        guard.active_job.is_some(),
        guard.conversation.as_ref().is_some_and(|c| c.plan),
        queue_len,
        &resources,
    );
    Response::ok(json!({
        "scope": crate::process_measurement::SCOPE,
        "sample": {
            "rss_bytes": resources.latest.working_set_bytes,
            "peak_rss_bytes": resources.latest.process_lifetime_peak_working_set_bytes,
            "cpu_ms": resources.latest.cpu_time_us.map(|us| us as f64 / 1000.0),
            "raw": resources,
        },
        "report": report,
        "last_context": guard.conversation.as_ref().and_then(|c| c.last_context.clone()),
        "active": guard.active_job.is_some(),
        "queued": queue_len,
    }))
}

// Existing CLI-facing clients may omit the field. Studio always sends the
// conversation id it rendered, including an explicit null before the first chat.
fn stale_conversation(body: &Value, current: Option<&Conversation>) -> bool {
    body.get("conversation_id").is_some_and(|id| match current {
        Some(conv) => id.as_str() != Some(conv.id.as_str()),
        None => !id.is_null(),
    })
}

async fn chat_send(ctx: Arc<SharedGui>, req: Request) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let text = body["text"].as_str().unwrap_or("").trim().to_owned();
    if text.is_empty() {
        return Response::error(400, "usage", "Mesaj boş olamaz.");
    }
    let requested_plan = body.get("plan").and_then(|v| v.as_bool());

    let mut guard = ctx.state.lock().await;
    if stale_conversation(&body, guard.conversation.as_ref()) {
        return Response::error(
            409,
            "conflict",
            "Konuşma değişti. Açık konuşmayı kontrol et.",
        );
    }
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };

    if let Some(job) = &guard.active_job {
        if let Some(task_id) = &job.task_id {
            let pending = pending_interaction(&app, Some(task_id));
            if let Some(q_id) = pending["questions"]
                .as_array()
                .and_then(|arr| arr.first())
                .and_then(|q| q["id"].as_str())
            {
                if let Err(e) = app.answer_question(task_id, q_id, &text) {
                    return Response::from_cli_error(e);
                }
                guard.push_notice("info", "Bekleyen soruya yanıt iletildi.");
                drop(guard);
                ctx.emit("state_changed", json!({ "reason": "question_answered" }));
                return Response::ok(json!({ "action": "answered_question" }));
            }
            if let Err(e) = app.steer(task_id, &text) {
                return Response::from_cli_error(e);
            }
            guard.push_notice("info", "Çalışan göreve yeni yönlendirme iletildi.");
            drop(guard);
            ctx.emit("state_changed", json!({ "reason": "steered" }));
            return Response::ok(json!({ "action": "steered" }));
        }
        // Chat job is active: queue the message!
        if let Some(conv) = &guard.conversation {
            let mut prefs = settings::read(&app).unwrap_or_default();
            prefs.queues.entry(conv.id.clone()).or_default().push(text);
            if let Err(e) = settings::write(&app, &prefs) {
                return Response::from_cli_error(e);
            }
            guard.push_notice(
                "info",
                "Mesaj sıraya alındı; aktif yanıt bitince gönderilecek.",
            );
            drop(guard);
            ctx.emit("state_changed", json!({ "reason": "queued" }));
            return Response::ok(json!({ "action": "queued" }));
        }
        return Response::error(409, "conflict", "Etkin bir konuşma işi zaten çalışıyor.");
    }

    let current_settings = match app.settings() {
        Ok(s) => s,
        Err(_) => {
            return Response::error(
                503,
                "unavailable",
                "Önce Ayarlar içinden bir sağlayıcı ve model yapılandır.",
            );
        }
    };
    let prefs = settings::read(&app).unwrap_or_default();
    if !prefs.api_consent {
        return Response::error(
            403,
            "denied",
            "API kullanımı için önce Ayarlar'dan API onayını etkinleştir.",
        );
    }

    if guard.conversation.is_none() {
        let mut c = match Conversation::new_in(guard.workspace.as_deref(), &current_settings) {
            Ok(c) => c,
            Err(e) => return Response::from_cli_error(e),
        };
        if let Err(e) = c.save(&app) {
            return Response::from_cli_error(e);
        }
        guard.conversation = Some(c);
    }
    let conv = guard.conversation.as_mut().unwrap();
    if conv.pending.is_some() {
        return Response::error(
            409,
            "reconciliation_required",
            "Önceki model çağrısının sonucu belirsiz; kaydı incele veya yeni konuşma aç. Otomatik tekrar yapılmadı.",
        );
    }
    let plan = requested_plan.unwrap_or(conv.plan);
    conv.draft.clear();
    let prepared = match conv.prepare_turn(&app, plan) {
        Ok(c) => c,
        Err(e) => return Response::from_cli_error(e),
    };
    let session_id = prepared.id.clone();
    let home = guard.home.clone();
    spawn_chat_turn(ctx.clone(), &mut guard, home, prepared, text);
    drop(guard);
    ctx.emit(
        "state_changed",
        json!({ "reason": "chat_started", "session_id": session_id }),
    );
    Response::ok(json!({ "action": "started", "session_id": session_id }))
}

fn spawn_chat_turn(
    ctx: Arc<SharedGui>,
    guard: &mut super::GuiState,
    home: PathBuf,
    conv: Conversation,
    text: String,
) {
    spawn_chat_turn_inner(ctx, guard, home, conv, text, false);
}

fn spawn_chat_turn_inner(
    ctx: Arc<SharedGui>,
    guard: &mut super::GuiState,
    home: PathBuf,
    conv: Conversation,
    text: String,
    from_queue: bool,
) {
    let cancel = Arc::new(AtomicBool::new(false));
    let session_id = conv.id.clone();
    let pre_turn_messages = conv.messages.len();
    let pre_turn_tokens = (conv.input_tokens, conv.output_tokens);
    guard.active_job = Some(ActiveJob {
        kind: "chat",
        session_id: session_id.clone(),
        task_id: None,
        cancel: cancel.clone(),
        live_text: String::new(),
        live_tools: Vec::new(),
        started_ms: crate::app::now().unwrap_or(0),
    });

    let ctx_delta = ctx.clone();
    let observer: melissa_model_gateway::visible_stream::Observer = Arc::new(move |d| {
        let ctx_inner = ctx_delta.clone();
        let chunk = d.text.clone();
        tokio::spawn(async move {
            let mut g = ctx_inner.state.lock().await;
            if let Some(job) = g.active_job.as_mut() {
                job.live_text.push_str(&chunk);
            }
        });
        ctx_delta.emit("delta", json!({ "text": d.text }));
    });

    let ctx_notice = ctx.clone();
    let notice = Arc::new(move |update: console::chat::Update| match update {
        console::chat::Update::Text(s) => {
            ctx_notice.emit("message", json!({ "text": s }));
        }
        console::chat::Update::ToolState {
            id,
            name,
            state,
            detail,
        } => {
            let entry = LiveTool {
                id: id.clone(),
                name: name.clone(),
                state: state.clone(),
                detail: detail.clone(),
            };
            let ctx_inner = ctx_notice.clone();
            tokio::spawn(async move {
                let mut g = ctx_inner.state.lock().await;
                if let Some(job) = g.active_job.as_mut() {
                    if let Some(existing) = job.live_tools.iter_mut().find(|t| t.id == entry.id) {
                        *existing = entry;
                    } else {
                        job.live_tools.push(entry);
                    }
                }
            });
            ctx_notice.emit(
                "tool",
                json!({ "id": id, "name": name, "state": state, "detail": detail }),
            );
        }
    });

    let ctx_done = ctx.clone();
    let handle = tokio::spawn(async move {
        let outcome = melissa_model_gateway::visible_stream::observe(observer, async {
            let app = console::open_app(&home)?;
            console::chat::turn(&app, conv, &text, cancel, notice).await
        })
        .await;

        let mut g = ctx_done.state.lock().await;
        g.active_job = None;
        let in_flight_draft = g
            .conversation
            .as_ref()
            .filter(|c| c.id == session_id)
            .map(|c| c.draft.clone())
            .filter(|d| !d.is_empty());
        let mut next_queued: Option<(PathBuf, Conversation, String)> = None;
        match outcome {
            Ok(mut updated) => {
                let id = updated.id.clone();
                let preserved = in_flight_draft.or_else(|| {
                    console::open_app(&home)
                        .ok()
                        .and_then(|app| settings::read(&app).ok())
                        .and_then(|p| p.drafts.get(&id).cloned())
                });
                if let Some(draft) = preserved {
                    if !draft.is_empty() && updated.draft != draft {
                        updated.draft = draft;
                        if let Ok(app) = console::open_app(&home) {
                            let _ = updated.save(&app);
                        }
                    }
                }
                let can_drain = !*ctx_done.shutdown.borrow()
                    && updated.pending.is_none()
                    && updated.proposal.is_none();
                g.conversation = Some(updated);
                if can_drain {
                    if let Ok(app) = console::open_app(&home) {
                        if let Ok(mut prefs) = settings::read(&app) {
                            if let Some(next_text) =
                                prefs.queues.get(&id).and_then(|q| q.first()).cloned()
                            {
                                if let Some(c) = g.conversation.as_mut() {
                                    let plan = c.plan;
                                    if let Ok(prep) = c.prepare_turn(&app, plan) {
                                        if let Some(q) = prefs.queues.get_mut(&id) {
                                            if !q.is_empty() {
                                                q.remove(0);
                                            }
                                            if q.is_empty() {
                                                prefs.queues.remove(&id);
                                            }
                                        }
                                        let _ = settings::write(&app, &prefs);
                                        next_queued = Some((home.clone(), prep, next_text));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Err(e) => {
                // Reload conversation from disk so any pending/reconciliation marker is visible.
                // Never auto-requeue failed items (avoids repeat provider charges and queue head-of-line blocking).
                // If a queued message was rejected before any provider call, restore it into the draft when empty.
                if let Ok(app) = console::open_app(&home) {
                    if let Ok(mut reloaded) = console::chat::load(&app, &session_id) {
                        let mut dirty = false;
                        if let Some(draft) = in_flight_draft {
                            if reloaded.draft != draft {
                                reloaded.draft = draft;
                                dirty = true;
                            }
                        }
                        let rejected_before_provider = from_queue
                            && reloaded.messages.len() == pre_turn_messages
                            && (reloaded.input_tokens, reloaded.output_tokens) == pre_turn_tokens
                            && reloaded.pending.is_none();
                        let mut restored_to_draft = false;
                        if rejected_before_provider && reloaded.draft.trim().is_empty() {
                            reloaded.draft = text.clone();
                            dirty = true;
                            restored_to_draft = true;
                        }
                        if dirty {
                            let _ = reloaded.save(&app);
                        }
                        g.conversation = Some(reloaded);
                        if rejected_before_provider && !restored_to_draft {
                            g.push_notice(
                                "error",
                                format!("Sıradaki mesaj reddedildi ({e}): {text}"),
                            );
                        } else {
                            g.push_notice("error", e.to_string());
                        }
                    } else {
                        g.push_notice("error", e.to_string());
                    }
                } else {
                    g.push_notice("error", e.to_string());
                }
            }
        }
        if let Some((h, prep, next_text)) = next_queued {
            spawn_chat_turn_inner(ctx_done.clone(), &mut g, h, prep, next_text, true);
        }
        drop(g);
        ctx_done.emit("state_changed", json!({ "reason": "chat_finished" }));
    });
    guard.active_job_handle = Some(handle);
}

async fn chat_stop(ctx: Arc<SharedGui>) -> Response {
    let mut guard = ctx.state.lock().await;
    let Some(job) = &guard.active_job else {
        return Response::ok(json!({ "stopped": false }));
    };
    job.cancel.store(true, Ordering::Release);
    if let Some(task_id) = &job.task_id {
        if let Ok(app) = console::open_app(&guard.home) {
            if let Err(e) = app.request_control(task_id, "pause") {
                return Response::from_cli_error(e);
            }
        }
    }
    guard.push_notice(
        "warn",
        "Durdurma isteği gönderildi; çalışan adımın güvenli durması bekleniyor.",
    );
    drop(guard);
    ctx.emit("state_changed", json!({ "reason": "stop_requested" }));
    Response::ok(json!({ "stopped": true }))
}

async fn chat_mode(ctx: Arc<SharedGui>, req: Request) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let plan = body["plan"].as_bool().unwrap_or(false);
    let mut guard = ctx.state.lock().await;
    if guard.active_job.is_some() {
        return Response::error(409, "conflict", "Etkin iş çalışırken mod değiştirilemez.");
    }
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    if let Some(conv) = guard.conversation.as_mut() {
        conv.plan = plan;
        if let Err(e) = conv.save(&app) {
            return Response::from_cli_error(e);
        }
    }
    drop(guard);
    ctx.emit(
        "state_changed",
        json!({ "reason": "mode_changed", "plan": plan }),
    );
    Response::ok(json!({ "plan": plan }))
}

async fn chat_draft(ctx: Arc<SharedGui>, req: Request) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let Some(draft) = body["draft"].as_str().map(str::to_owned) else {
        return Response::error(400, "usage", "Taslak metni gerekli.");
    };
    let mut guard = ctx.state.lock().await;
    if stale_conversation(&body, guard.conversation.as_ref()) {
        return Response::error(
            409,
            "conflict",
            "Konuşma değişti. Açık konuşmayı kontrol et.",
        );
    }
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    let idle = guard.active_job.is_none();
    let Some(conv) = guard.conversation.as_mut() else {
        return Response::error(409, "conflict", "Açık konuşma yok.");
    };
    let mut prefs = match settings::read(&app) {
        Ok(prefs) => prefs,
        Err(e) => return Response::from_cli_error(e),
    };
    if draft.is_empty() {
        prefs.drafts.remove(&conv.id);
    } else {
        prefs.drafts.insert(conv.id.clone(), draft.clone());
    }
    let previous = std::mem::replace(&mut conv.draft, draft);
    if idle && let Err(e) = conv.save(&app) {
        conv.draft = previous;
        return Response::from_cli_error(e);
    }
    if let Err(e) = settings::write(&app, &prefs) {
        return Response::from_cli_error(e);
    }
    Response::ok(json!({ "saved": true }))
}

async fn chat_new(ctx: Arc<SharedGui>, req: Request) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let mut guard = ctx.state.lock().await;
    if guard.active_job.is_some() {
        return Response::error(409, "conflict", "Etkin iş bitmeden yeni konuşma açılamaz.");
    }
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    let s = match app.settings() {
        Ok(s) => s,
        Err(_) => {
            return Response::error(
                503,
                "unavailable",
                "Yeni konuşma için önce Ayarlar'dan bir sağlayıcı ve model seç.",
            );
        }
    };
    let ws = body["workspace"]
        .as_str()
        .map(PathBuf::from)
        .or_else(|| guard.workspace.clone());
    let mut conv = match Conversation::new_in(ws.as_deref(), &s) {
        Ok(c) => c,
        Err(e) => return Response::from_cli_error(e),
    };
    if let Err(e) = conv.save(&app) {
        return Response::from_cli_error(e);
    }
    let id = conv.id.clone();
    guard.conversation = Some(conv);
    guard.notices.clear();
    drop(guard);
    ctx.emit(
        "state_changed",
        json!({ "reason": "new_conversation", "id": id }),
    );
    Response::ok(json!({ "id": id }))
}

async fn chat_resume(ctx: Arc<SharedGui>, req: Request) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let Some(id) = body["id"].as_str() else {
        return Response::error(400, "usage", "Konuşma kimliği gerekli.");
    };
    let mut guard = ctx.state.lock().await;
    if guard.active_job.is_some() {
        return Response::error(
            409,
            "conflict",
            "Etkin iş çalışırken konuşma değiştirilemez.",
        );
    }
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    let loaded = match console::chat::load(&app, id) {
        Ok(c) => c,
        Err(e) => return Response::from_cli_error(e),
    };
    if let Some(ws) = &loaded.workspace
        && (!ws.is_dir() || !console::suitable_project(&app, ws))
    {
        return Response::error(
            409,
            "conflict",
            "Konuşmanın çalışma klasörü artık erişilebilir değil.",
        );
    }
    if loaded.workspace != guard.workspace {
        guard.search = Arc::default();
        guard.library_cancel.send_replace(());
        guard.library = Arc::default();
        guard.workspace = loaded.workspace.clone();
    }
    guard.conversation = Some(loaded);
    guard.notices.clear();
    drop(guard);
    ctx.emit("state_changed", json!({ "reason": "resumed", "id": id }));
    Response::ok(json!({ "id": id }))
}

async fn queue_add(ctx: Arc<SharedGui>, req: Request) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let text = body["text"].as_str().unwrap_or("").trim().to_owned();
    if text.is_empty() {
        return Response::error(400, "usage", "Sıraya eklenecek mesaj boş olamaz.");
    }
    let guard = ctx.state.lock().await;
    if stale_conversation(&body, guard.conversation.as_ref()) {
        return Response::error(
            409,
            "conflict",
            "Konuşma değişti. Açık konuşmayı kontrol et.",
        );
    }
    let Some(conv) = &guard.conversation else {
        return Response::error(400, "usage", "Etkin konuşma yok.");
    };
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    let mut prefs = settings::read(&app).unwrap_or_default();
    prefs.queues.entry(conv.id.clone()).or_default().push(text);
    if let Err(e) = settings::write(&app, &prefs) {
        return Response::from_cli_error(e);
    }
    let queue = prefs.queues.get(&conv.id).cloned().unwrap_or_default();
    drop(guard);
    ctx.emit("state_changed", json!({ "reason": "queue_updated" }));
    Response::ok(json!({ "queue": queue }))
}

async fn queue_remove(ctx: Arc<SharedGui>, req: Request) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let Some(index) = body["index"].as_u64().map(|n| n as usize) else {
        return Response::error(400, "usage", "Geçerli sıra dizini gerekli.");
    };
    let guard = ctx.state.lock().await;
    let Some(conv) = &guard.conversation else {
        return Response::error(400, "usage", "Etkin konuşma yok.");
    };
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    let mut prefs = settings::read(&app).unwrap_or_default();
    let mut removed = None;
    if let Some(q) = prefs.queues.get_mut(&conv.id) {
        if index < q.len() {
            removed = Some(q.remove(index));
        }
        if q.is_empty() {
            prefs.queues.remove(&conv.id);
        }
    }
    if let Err(e) = settings::write(&app, &prefs) {
        return Response::from_cli_error(e);
    }
    let queue = prefs.queues.get(&conv.id).cloned().unwrap_or_default();
    drop(guard);
    ctx.emit("state_changed", json!({ "reason": "queue_updated" }));
    Response::ok(json!({ "removed": removed, "queue": queue }))
}

async fn queue_clear(ctx: Arc<SharedGui>) -> Response {
    let guard = ctx.state.lock().await;
    let Some(conv) = &guard.conversation else {
        return Response::ok(json!({ "queue": [] }));
    };
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    let mut prefs = settings::read(&app).unwrap_or_default();
    prefs.queues.remove(&conv.id);
    if let Err(e) = settings::write(&app, &prefs) {
        return Response::from_cli_error(e);
    }
    drop(guard);
    ctx.emit("state_changed", json!({ "reason": "queue_updated" }));
    Response::ok(json!({ "queue": [] }))
}

// Keep a single review for the same user intent, even after the browser
// closes. The engine still validates the live source and execution contract.
fn review_binding(app: &App, conv: &Conversation, task_id: &str) -> Result<String> {
    let proposal = conv
        .proposal
        .as_ref()
        .ok_or(Error::Conflict("Çalışma önerisi artık geçerli değil."))?;
    Ok(crate::digest(&crate::app::bytes(&(
        "melissa.studio-review/v1",
        &conv.id,
        conv.workspace()?,
        task_id,
        proposal,
        app.settings()?.digest()?,
        settings::read(app)?.spending_micro_usd,
        conv.cost_micro_usd,
    ))?))
}

fn check_review(app: &App, conv: &Conversation, task_id: &str) -> Result {
    if conv.plan
        || conv.pending.is_some()
        || conv.last_task.as_deref() != Some(task_id)
        || conv.pending_review.as_deref() != Some(review_binding(app, conv, task_id)?.as_str())
    {
        return Err(Error::Conflict(
            "Görev, bütçe veya öneri değişti. Kapsamı tekrar incele.",
        ));
    }
    Ok(())
}

fn prepare_once(
    app: &App,
    conv: &mut Conversation,
    create: impl FnOnce(&App, &Conversation) -> Result<Value>,
) -> Result<Value> {
    conv.edit_current(app, |current| {
        if let Some(id) = current.last_task.as_deref() {
            let task = app.show(id)?;
            if task["approval"]["pending"] == true {
                check_review(app, current, id)?;
                return Ok(task);
            }
        }
        let task = create(app, current)?;
        let id = task["task_id"].as_str().ok_or(Error::Store)?;
        current.pending_review = Some(review_binding(app, current, id)?);
        current.last_task = Some(id.to_owned());
        Ok(task)
    })
}

async fn execution_prepare(ctx: Arc<SharedGui>, req: Request) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let mut guard = ctx.state.lock().await;
    if stale_conversation(&body, guard.conversation.as_ref()) {
        return Response::error(409, "conflict", "Konuşma değişti. Öneriyi tekrar aç.");
    }
    if guard.active_job.is_some() {
        return Response::error(
            409,
            "conflict",
            "Etkin iş çalışırken uygulama hazırlanamaz.",
        );
    }
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    let Some(conv) = guard.conversation.as_mut() else {
        return Response::error(400, "usage", "Önce bir konuşma başlat.");
    };
    if conv.plan {
        return Response::error(
            403,
            "denied",
            "Plan modunda uygulama başlatılmaz. Normal sohbete dönüp tekrar dene.",
        );
    }
    if let Err(e) = conv.account_native(&app) {
        return Response::from_cli_error(e);
    }
    let proposal = match conv.proposal.clone() {
        Some(p) => p,
        None => {
            return Response::error(400, "usage", "Önce konuşmada çalışma önerisini hazırla.");
        }
    };
    let ws = match conv.workspace() {
        Ok(p) => p.to_path_buf(),
        Err(e) => return Response::from_cli_error(e),
    };
    let repo = match Repository::open(&ws, Default::default(), vec![]) {
        Ok(r) => r,
        Err(e) => return Response::from_cli_error(e.into()),
    };
    let source = match repo.snapshot(&AtomicBool::new(false)) {
        Ok(s) => s,
        Err(e) => return Response::from_cli_error(e.into()),
    };
    if source.digest != proposal.source_digest {
        return Response::error(
            409,
            "conflict",
            "Planın ardından proje değişmiş. İsteği yeniden değerlendir; eski kapsam uygulanmadı.",
        );
    }
    let model = match app.settings() {
        Ok(m) => m,
        Err(e) => return Response::from_cli_error(e),
    };
    if !(model.json_object || model.native_json_schema) {
        return Response::error(
            503,
            "unavailable",
            "Sohbet hazır; kod çalışması için sağlayıcının JSON yeteneğini Ayarlar'dan etkinleştir.",
        );
    }
    if model.rate_card.source == PriceSource::Unknown {
        return Response::error(
            503,
            "unavailable",
            "Model fiyatı bilinmiyor. Ayarlar içindeki fiyat bilgisini doldur; maliyet sıfır sayılmadı.",
        );
    }
    let environment = match app.project_environment(&ws) {
        Ok(e) => e,
        Err(e) => return Response::from_cli_error(e),
    };
    let discovery = match crate::project::discovery::discover(&repo) {
        Ok(d) => d,
        Err(e) => return Response::from_cli_error(e),
    };
    let checks = if proposal.checks.is_empty() {
        None
    } else {
        Some(proposal.checks.clone())
    };
    let contract = match discovery.contract_with_checks(environment.clone(), checks) {
        Ok(c) => c,
        Err(e) => return Response::from_cli_error(e),
    };
    let doctor = match app.project_doctor(&ws, environment) {
        Ok(d) => d,
        Err(e) => return Response::from_cli_error(e),
    };
    if doctor["ready_for_scope_review"] != true {
        return Response::error(
            503,
            "unavailable",
            "Proje ortamı hazır değil; Çalışma Alanı / Doctor panelini kontrol et.",
        );
    }
    if conv.pending.is_some() {
        return Response::error(409, "conflict", "Önce sonucu belirsiz işlemi kontrol et.");
    }
    let value = match prepare_once(&app, conv, execution::create_task) {
        Ok(v) => v,
        Err(e) => return Response::from_cli_error(e),
    };
    let task_id = match value["task_id"].as_str() {
        Some(id) => id.to_owned(),
        None => return Response::error(500, "store_integrity", "Görev kimliği oluşturulamadı."),
    };
    let conversation_id = conv.id.clone();
    let progress = app.progress(&task_id).unwrap_or(Value::Null);
    let checks_view: Vec<Value> = contract
        .checks
        .iter()
        .map(|(id, cmd)| {
            json!({
                "id": id,
                "executable": cmd.executable,
                "argv": cmd.argv,
                "cwd": cmd.cwd,
            })
        })
        .collect();
    drop(guard);
    ctx.emit(
        "state_changed",
        json!({ "reason": "execution_prepared", "task_id": task_id }),
    );
    Response::ok(json!({
        "task_id": task_id,
        "conversation_id": conversation_id,
        "workspace": ws,
        "separate_copy": value["separate_copy"],
        "approved_models": value["execution_plan"]["approved_models"],
        "approval": value["approval"],
        "summary": proposal.summary,
        "goal": proposal.goal,
        "paths": proposal.paths,
        "checks": checks_view,
        "progress": progress,
    }))
}

async fn execution_approve(ctx: Arc<SharedGui>, req: Request) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let (Some(task_id), Some(request_id), Some(digest)) = (
        body["task_id"].as_str(),
        body["request_id"].as_str(),
        body["digest"].as_str(),
    ) else {
        return Response::error(400, "usage", "task_id, request_id ve digest gerekli.");
    };
    let mut guard = ctx.state.lock().await;
    if guard.active_job.is_some() {
        return Response::error(409, "conflict", "Etkin iş zaten çalışıyor.");
    }
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    if !settings::read(&app).unwrap_or_default().api_consent {
        return Response::error(
            403,
            "denied",
            "API kullanım onayı kapalı; görev başlatılamadı.",
        );
    }
    if stale_conversation(&body, guard.conversation.as_ref()) {
        return Response::error(409, "conflict", "Konuşma değişti. Kapsamı tekrar aç.");
    }
    let Some(conv) = guard.conversation.as_mut() else {
        return Response::error(409, "conflict", "Etkin konuşma bulunamadı.");
    };
    if let Err(e) = conv.edit_current(&app, |current| {
        check_review(&app, current, task_id)?;
        app.approve(task_id, request_id, digest)?;
        current.pending_review = None;
        current.proposal = None;
        Ok(())
    }) {
        return Response::from_cli_error(e);
    }
    let session_id = conv.id.clone();
    let home = guard.home.clone();
    spawn_execution(
        ctx.clone(),
        &mut guard,
        home,
        session_id,
        task_id.to_owned(),
        false,
    );
    drop(guard);
    ctx.emit(
        "state_changed",
        json!({ "reason": "execution_started", "task_id": task_id }),
    );
    Response::ok(json!({ "task_id": task_id, "started": true }))
}

async fn execution_resume(ctx: Arc<SharedGui>, req: Request) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let Some(task_id) = body["task_id"].as_str() else {
        return Response::error(400, "usage", "task_id gerekli.");
    };
    let mut guard = ctx.state.lock().await;
    if guard.active_job.is_some() {
        return Response::error(409, "conflict", "Etkin iş zaten çalışıyor.");
    }
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    if !settings::read(&app).unwrap_or_default().api_consent {
        return Response::error(
            403,
            "denied",
            "API kullanım onayı kapalı; görev devam ettirilemedi.",
        );
    }
    let Some(conv) = &guard.conversation else {
        return Response::error(400, "usage", "Etkin konuşma bulunamadı.");
    };
    let session_id = conv.id.clone();
    let home = guard.home.clone();
    spawn_execution(
        ctx.clone(),
        &mut guard,
        home,
        session_id,
        task_id.to_owned(),
        true,
    );
    drop(guard);
    ctx.emit(
        "state_changed",
        json!({ "reason": "execution_resumed", "task_id": task_id }),
    );
    Response::ok(json!({ "task_id": task_id, "resumed": true }))
}

fn spawn_execution(
    ctx: Arc<SharedGui>,
    guard: &mut super::GuiState,
    home: PathBuf,
    session_id: String,
    task_id: String,
    resume: bool,
) {
    let cancel = Arc::new(AtomicBool::new(false));
    guard.active_job = Some(ActiveJob {
        kind: "execution",
        session_id: session_id.clone(),
        task_id: Some(task_id.clone()),
        cancel: cancel.clone(),
        live_text: String::new(),
        live_tools: Vec::new(),
        started_ms: crate::app::now().unwrap_or(0),
    });

    let ctx_delta = ctx.clone();
    let observer: melissa_model_gateway::visible_stream::Observer = Arc::new(move |d| {
        let ctx_inner = ctx_delta.clone();
        let chunk = d.text.clone();
        tokio::spawn(async move {
            let mut g = ctx_inner.state.lock().await;
            if let Some(job) = g.active_job.as_mut() {
                job.live_text.push_str(&chunk);
            }
        });
        ctx_delta.emit("agent_delta", json!({ "text": d.text }));
    });

    let ctx_tools = ctx.clone();
    let tool_observer: melissa_model_gateway::visible_stream::ToolObserver = Arc::new(move |ev| {
        let entry = LiveTool {
            id: ev.id.clone(),
            name: ev.name.clone(),
            state: ev.state.clone(),
            detail: ev.state.clone(),
        };
        let ctx_inner = ctx_tools.clone();
        tokio::spawn(async move {
            let mut g = ctx_inner.state.lock().await;
            if let Some(job) = g.active_job.as_mut() {
                if let Some(existing) = job.live_tools.iter_mut().find(|t| t.id == entry.id) {
                    *existing = entry;
                } else {
                    job.live_tools.push(entry);
                }
            }
        });
        ctx_tools.emit(
            "tool",
            json!({ "id": ev.id, "name": ev.name, "state": ev.state, "detail": ev.state }),
        );
    });

    let poll_cancel = Arc::new(AtomicBool::new(false));
    let poll_stop = poll_cancel.clone();
    let ctx_poll = ctx.clone();
    let poll_home = home.clone();
    let poll_task = task_id.clone();
    tokio::spawn(async move {
        let mut last_snapshot = String::new();
        while !poll_stop.load(Ordering::Acquire) {
            tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
            if poll_stop.load(Ordering::Acquire) {
                break;
            }
            if let Ok(app) = console::open_app(&poll_home) {
                let p = pending_interaction(&app, Some(&poll_task)).to_string();
                if p != last_snapshot {
                    last_snapshot = p;
                    ctx_poll.emit("state_changed", json!({ "reason": "pending_interaction" }));
                }
            }
        }
    });

    let ctx_done = ctx.clone();
    let handle = tokio::spawn(async move {
        let outcome = melissa_model_gateway::visible_stream::observe(observer, async {
            let app = console::open_app(&home)?;
            if !settings::read(&app).unwrap_or_default().api_consent {
                return Err(Error::Denied(
                    "API kullanım onayı kapalı; görev başlatılamadı.",
                ));
            }
            let root = console::chat::load(&app, &session_id)?;
            let _lock = console::chat::session_lock(&app, &root)?;
            if root.last_task.as_deref() != Some(task_id.as_str()) {
                return Err(Error::Conflict(
                    "Konuşmanın etkin görevi değişti; eski iş otomatik başlatılmadı.",
                ));
            }
            melissa_model_gateway::visible_stream::observe_tools(
                tool_observer,
                app.run_task(&task_id, resume),
            )
            .await
        })
        .await;

        poll_cancel.store(true, Ordering::Release);
        let mut g = ctx_done.state.lock().await;
        g.active_job = None;
        let mut next_queued: Option<(PathBuf, Conversation, String)> = None;
        match outcome {
            Ok(result) => {
                if let Ok(app) = console::open_app(&home) {
                    if let Some(conv) = g.conversation.as_mut() {
                        let _ = conv.account_native(&app);
                        let _ = conv.save(&app);
                    }
                    let state = result["state"].as_str().unwrap_or("tamamlandı");
                    g.push_notice("success", format!("Görev ({task_id}) bitti: {state}"));
                    let shutting_down = *ctx_done.shutdown.borrow();
                    if !shutting_down
                        && settings::read(&app).unwrap_or_default().api_consent
                        && g.conversation.as_ref().is_some_and(|c| {
                            c.id == session_id && c.pending.is_none() && c.proposal.is_none()
                        })
                    {
                        if let Ok(mut prefs) = settings::read(&app) {
                            if let Some(next_text) = prefs
                                .queues
                                .get(&session_id)
                                .and_then(|q| q.first())
                                .cloned()
                            {
                                if let Some(c) = g.conversation.as_mut() {
                                    let plan = c.plan;
                                    if let Ok(prep) = c.prepare_turn(&app, plan) {
                                        if let Some(q) = prefs.queues.get_mut(&session_id) {
                                            if !q.is_empty() {
                                                q.remove(0);
                                            }
                                            if q.is_empty() {
                                                prefs.queues.remove(&session_id);
                                            }
                                        }
                                        let _ = settings::write(&app, &prefs);
                                        next_queued = Some((home.clone(), prep, next_text));
                                    }
                                }
                            }
                        }
                    }
                } else {
                    let state = result["state"].as_str().unwrap_or("tamamlandı");
                    g.push_notice("success", format!("Görev ({task_id}) bitti: {state}"));
                }
            }
            Err(e) => {
                g.push_notice("error", format!("Görev ({task_id}) durdu: {e}"));
            }
        }
        if let Some((h, prep, next_text)) = next_queued {
            spawn_chat_turn_inner(ctx_done.clone(), &mut g, h, prep, next_text, true);
        }
        drop(g);
        ctx_done.emit(
            "state_changed",
            json!({ "reason": "execution_finished", "task_id": task_id }),
        );
    });
    guard.active_job_handle = Some(handle);
}

async fn execution_cancel(ctx: Arc<SharedGui>, req: Request) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let Some(task_id) = body["task_id"].as_str() else {
        return Response::error(400, "usage", "task_id gerekli.");
    };
    let guard = ctx.state.lock().await;
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    match app.cancel(task_id) {
        Ok(v) => {
            drop(guard);
            ctx.emit(
                "state_changed",
                json!({ "reason": "task_cancelled", "task_id": task_id }),
            );
            Response::ok(v)
        }
        Err(e) => Response::from_cli_error(e),
    }
}

async fn execution_answer(ctx: Arc<SharedGui>, req: Request) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let (Some(task_id), Some(question_id), Some(answer)) = (
        body["task_id"].as_str(),
        body["question_id"].as_str(),
        body["answer"].as_str(),
    ) else {
        return Response::error(400, "usage", "task_id, question_id ve answer gerekli.");
    };
    let guard = ctx.state.lock().await;
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    match app.answer_question(task_id, question_id, answer) {
        Ok(v) => {
            drop(guard);
            ctx.emit("state_changed", json!({ "reason": "question_answered" }));
            Response::ok(v)
        }
        Err(e) => Response::from_cli_error(e),
    }
}

async fn execution_steer(ctx: Arc<SharedGui>, req: Request) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let (Some(task_id), Some(text)) = (body["task_id"].as_str(), body["text"].as_str()) else {
        return Response::error(400, "usage", "task_id ve text gerekli.");
    };
    let guard = ctx.state.lock().await;
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    match app.steer(task_id, text) {
        Ok(v) => {
            drop(guard);
            ctx.emit("state_changed", json!({ "reason": "steered" }));
            Response::ok(v)
        }
        Err(e) => Response::from_cli_error(e),
    }
}

async fn execution_scope_approve(ctx: Arc<SharedGui>, req: Request) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let (Some(task_id), Some(digest)) = (body["task_id"].as_str(), body["digest"].as_str()) else {
        return Response::error(400, "usage", "task_id ve digest gerekli.");
    };
    let guard = ctx.state.lock().await;
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    match app.approve_scope(task_id, digest) {
        Ok(v) => {
            drop(guard);
            ctx.emit(
                "state_changed",
                json!({ "reason": "scope_approved", "task_id": task_id }),
            );
            Response::ok(v)
        }
        Err(e) => Response::from_cli_error(e),
    }
}

async fn stage_review(ctx: Arc<SharedGui>, req: Request, commit: bool) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let guard = ctx.state.lock().await;
    let result = (|| -> Result<Value> {
        let app = console::open_app(&guard.home)?;
        let conv = guard
            .conversation
            .as_ref()
            .ok_or(Error::Conflict("Önce konuşmayı aç."))?;
        let task = body["task_id"]
            .as_str()
            .ok_or(Error::Usage("Görev kimliği gerekli."))?;
        let op = body["operation"]
            .as_str()
            .ok_or(Error::Usage("İşlem gerekli."))?;
        if guard.active_job.is_some()
            || conv.plan
            || conv.pending.is_some()
            || (conv.pending_review.is_some() && op != "cleanup")
            || body["conversation_id"] != conv.id
            || conv.last_task.as_deref() != Some(task)
            || guard.workspace.as_deref() != Some(conv.workspace()?)
        {
            return Err(Error::Conflict(
                "Görev veya etkin konuşma değişti. Yeniden incele.",
            ));
        }
        let _lock = conv.lock_current(&app)?;
        let expected = if commit {
            Some(
                body["review_digest"]
                    .as_str()
                    .ok_or(Error::Usage("İnceleme özeti gerekli."))?,
            )
        } else {
            None
        };
        app.stage_request(task, op, expected, Some(conv.workspace()?))
    })();
    drop(guard);
    match result {
        Ok(value) => {
            if commit {
                ctx.emit("state_changed", json!({"reason":"stage_committed"}));
            }
            Response::ok(value)
        }
        Err(err) => Response::from_cli_error(err),
    }
}
async fn get_diff(ctx: Arc<SharedGui>, req: Request) -> Response {
    let guard = ctx.state.lock().await;
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    let task_id = req.query_param("task_id").map(String::from).or_else(|| {
        guard
            .conversation
            .as_ref()
            .and_then(|c| c.last_task.clone())
    });

    let stage = task_id
        .as_deref()
        .and_then(|id| app.stage_status(id).ok())
        .filter(|value| !value.is_null());
    let task_diff = if stage.is_none() {
        task_id.as_deref().and_then(|id| app.diff(id).ok())
    } else {
        None
    };

    let mut git_diff = None;
    let mut git_status = None;
    if let Some(ws) = &guard.workspace {
        let dot_git = ws.join(".git");
        let git_ok = std::fs::symlink_metadata(&dot_git)
            .map(|m| !m.file_type().is_symlink())
            .unwrap_or(false);
        if git_ok {
            let hardened_git = |extra: &[&str]| {
                let mut cmd = std::process::Command::new("git");
                cmd.args([
                    "--no-pager",
                    "-c",
                    "core.fsmonitor=false",
                    "-c",
                    "core.untrackedCache=false",
                    "-c",
                    "core.pager=cat",
                    "-c",
                    "diff.external=",
                    "-c",
                    "diff.textconv=",
                    "-c",
                    "core.hooksPath=",
                    "-c",
                    "core.sshCommand=false",
                    "-c",
                    "core.askPass=false",
                    "-c",
                    "credential.helper=",
                    "-c",
                    "safe.bareRepository=explicit",
                ])
                .args(extra)
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", "")
                .env("GIT_TERMINAL_PROMPT", "0")
                .current_dir(ws)
                .output()
            };
            if let Ok(out) = hardened_git(&["status", "--short"]) {
                if out.status.success() {
                    git_status = Some(String::from_utf8_lossy(&out.stdout).into_owned());
                }
            }
            if let Ok(out) = hardened_git(&["diff", "--no-ext-diff", "--no-textconv", "--no-color"])
            {
                if out.status.success() {
                    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
                    if text.len() > 256 * 1024 {
                        text.truncate(text.floor_char_boundary(256 * 1024));
                        text.push_str(
                            "
... [çıktı 256 KiB ile sınırlandı]
",
                        );
                    }
                    git_diff = Some(text);
                }
            }
        }
    }

    Response::ok(json!({
        "task_id": task_id,
        "task_diff": task_diff,
        "stage": stage,
        "workspace_git_status": git_status,
        "workspace_git_diff": git_diff,
    }))
}

async fn undo_changes(ctx: Arc<SharedGui>, req: Request) -> Response {
    let guard = ctx.state.lock().await;
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    let task_id = req.query_param("task_id").map(String::from).or_else(|| {
        guard
            .conversation
            .as_ref()
            .and_then(|c| c.last_task.clone())
    });
    let Some(id) = task_id else {
        return Response::ok(json!({ "task_id": null, "receipts": [] }));
    };
    if app.stage_status(&id).is_ok_and(|s| !s.is_null()) {
        return Response::ok(json!({"task_id":id,"receipts":[]}));
    }
    match crate::continuity::undo::changes(&app, &id) {
        Ok(v) => Response::ok(v),
        Err(e) => Response::from_cli_error(e),
    }
}

fn parse_undo_request(body: &Value) -> Result<crate::continuity::undo::Request> {
    let receipt_id = body["receipt_id"]
        .as_str()
        .ok_or(Error::Usage("receipt_id gerekli."))?
        .to_owned();
    // Omitting hunks explicitly means "the whole receipt". Never widen a
    // malformed or empty partial selection to that meaning.
    let hunks = match body.get("hunks") {
        None => BTreeMap::new(),
        Some(value) => {
            let selection =
                serde_json::from_value::<BTreeMap<String, BTreeSet<usize>>>(value.clone())
                    .map_err(|_| Error::Usage("Geçersiz geri alma seçimi."))?;
            if selection.is_empty() || selection.iter().any(|(p, h)| p.is_empty() || h.is_empty()) {
                return Err(Error::Usage("Boş geri alma seçimi."));
            }
            selection
        }
    };
    Ok(crate::continuity::undo::Request {
        turn_request: None,
        receipts: vec![crate::continuity::undo::Pick { receipt_id, hunks }],
    })
}

async fn undo_preview(ctx: Arc<SharedGui>, req: Request) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let guard = ctx.state.lock().await;
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    let Some(task_id) = body["task_id"].as_str().map(String::from).or_else(|| {
        guard
            .conversation
            .as_ref()
            .and_then(|c| c.last_task.clone())
    }) else {
        return Response::error(400, "usage", "task_id gerekli.");
    };
    let selection = match parse_undo_request(&body) {
        Ok(r) => r,
        Err(e) => return Response::from_cli_error(e),
    };
    match app.undo_preview(&task_id, selection) {
        Ok(v) => Response::ok(v),
        Err(e) => Response::from_cli_error(e),
    }
}

async fn undo_apply(ctx: Arc<SharedGui>, req: Request) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let Some(digest) = body["digest"].as_str() else {
        return Response::error(400, "usage", "Onay özeti (digest) gerekli.");
    };
    let guard = ctx.state.lock().await;
    if guard.active_job.is_some() {
        return Response::error(409, "conflict", "Etkin iş çalışırken geri alma yapılamaz.");
    }
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    let Some(task_id) = body["task_id"].as_str().map(String::from).or_else(|| {
        guard
            .conversation
            .as_ref()
            .and_then(|c| c.last_task.clone())
    }) else {
        return Response::error(400, "usage", "task_id gerekli.");
    };
    let selection = match parse_undo_request(&body) {
        Ok(r) => r,
        Err(e) => return Response::from_cli_error(e),
    };
    match app.undo(&task_id, selection, digest) {
        Ok(v) => {
            drop(guard);
            ctx.emit("state_changed", json!({ "reason": "undo_applied" }));
            Response::ok(v)
        }
        Err(e) => Response::from_cli_error(e),
    }
}

async fn workspace_select(ctx: Arc<SharedGui>, req: Request) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let Some(raw) = body["path"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Response::error(400, "usage", "Geçerli bir klasör yolu gerekli.");
    };
    let mut guard = ctx.state.lock().await;
    if guard.active_job.is_some() {
        return Response::error(
            409,
            "conflict",
            "Etkin iş çalışırken çalışma klasörü değiştirilemez.",
        );
    }
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    let abs = match absolute(Path::new(raw)) {
        Ok(p) => p,
        Err(e) => return Response::from_cli_error(e),
    };
    if !abs.is_dir() {
        return Response::error(400, "usage", "Belirtilen yol mevcut bir klasör değil.");
    }
    if !console::suitable_project(&app, &abs) {
        return Response::error(
            403,
            "denied",
            "Bu klasör çalışma alanı olarak seçilemez (Melissa ana dizini veya geçersiz konum).",
        );
    }
    let mut prefs = match settings::read(&app) {
        Ok(prefs) => prefs,
        Err(e) => return Response::from_cli_error(e),
    };
    prefs.last_project = Some(abs.clone());
    if let Err(e) = settings::write(&app, &prefs) {
        return Response::from_cli_error(e);
    }
    if guard.workspace.as_deref() != Some(abs.as_path()) {
        // A conversation and its drafts belong to the original project.
        guard.search = Arc::default();
        guard.library_cancel.send_replace(());
        guard.library = Arc::default();
        guard.notices.clear();
        guard.conversation = super::initial_conversation(&app, Some(&abs));
        guard.workspace = Some(abs.clone());
    }
    drop(guard);
    ctx.agent_wake.notify_one();
    ctx.emit("state_changed", json!({ "reason": "workspace_changed" }));
    Response::ok(json!({ "workspace": abs }))
}

async fn workspace_search(ctx: Arc<SharedGui>, req: Request) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let Some(query) = body["query"].as_str().map(str::to_owned) else {
        return Response::error(400, "usage", "Arama metni gerekli.");
    };
    let (workspace, search) = {
        let guard = ctx.state.lock().await;
        let Some(ws) = guard.workspace.clone() else {
            return Response::error(400, "usage", "Önce çalışma klasörünü seç.");
        };
        (ws, guard.search.clone())
    };
    if body
        .get("workspace")
        .is_some_and(|w| w != &json!(workspace))
    {
        return Response::error(409, "conflict", "Proje değişti. Aramayı yenile.");
    }
    // Never hold the GUI state lock over a filesystem scan.
    let worker = search.clone();
    let transient = body
        .get("transient")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let result = tokio::task::spawn_blocking(move || {
        if transient {
            return super::search::transient(&workspace, &query);
        }
        worker
            .try_lock()
            .map_err(|_| Error::Unavailable("Önceki arama henüz tamamlanmadı."))?
            .search(&workspace, &query)
    })
    .await;
    if !Arc::ptr_eq(&ctx.state.lock().await.search, &search) {
        return Response::error(409, "conflict", "Proje değişti. Aramayı yenile.");
    }
    match result {
        Ok(Ok(data)) => Response::ok(data),
        Ok(Err(e)) => Response::from_cli_error(e),
        Err(_) => Response::error(500, "error", "Dizin oluşturulamadı."),
    }
}

async fn workspace_tree(ctx: Arc<SharedGui>, req: Request) -> Response {
    let guard = ctx.state.lock().await;
    let Some(ws) = guard.workspace.clone() else {
        return Response::ok(json!({ "workspace": null, "path": "", "entries": [] }));
    };
    let rel = req.query_param("path").unwrap_or("").trim_matches('/');
    if rel.contains("..") || rel.starts_with('/') || rel.contains('\\') {
        return Response::error(400, "usage", "Geçersiz göreli yol.");
    }
    let repo = match Repository::open(&ws, Default::default(), vec![]) {
        Ok(r) => r,
        Err(e) => return Response::from_cli_error(e.into()),
    };
    if !rel.is_empty() && !repo.source_visibility().allows(rel) {
        return Response::error(403, "denied", "Klasör proje görünümünün dışında.");
    }
    let target = if rel.is_empty() {
        ws.clone()
    } else {
        ws.join(rel)
    };
    if safe_path(&target).is_err() || !target.is_dir() {
        return Response::error(400, "usage", "Klasör okunamadı.");
    }
    let mut entries = Vec::new();
    let Ok(rd) = fs::read_dir(&target) else {
        return Response::error(500, "io", "Klasör listelenemedi.");
    };
    for item in rd.flatten() {
        let name = item.file_name().to_string_lossy().into_owned();
        if name == ".git" || name == "target" || name == "node_modules" {
            continue;
        }
        let Ok(ft) = item.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        let item_rel = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        if !repo.source_visibility().allows(&item_rel) {
            continue;
        }
        let size = item.metadata().ok().map(|m| m.len()).unwrap_or(0);
        entries.push(json!({
            "name": name,
            "path": item_rel,
            "kind": if ft.is_dir() { "dir" } else { "file" },
            "size": size,
        }));
    }
    entries.sort_by(|a, b| {
        let ka = if a["kind"] == "dir" { 0 } else { 1 };
        let kb = if b["kind"] == "dir" { 0 } else { 1 };
        ka.cmp(&kb)
            .then_with(|| a["name"].as_str().cmp(&b["name"].as_str()))
    });
    if entries.len() > 300 {
        entries.truncate(300);
    }
    Response::ok(json!({
        "workspace": ws,
        "path": rel,
        "entries": entries,
    }))
}

async fn workspace_file(ctx: Arc<SharedGui>, req: Request) -> Response {
    let guard = ctx.state.lock().await;
    let Some(ws) = guard.workspace.clone() else {
        return Response::error(400, "usage", "Önce bir çalışma klasörü seç.");
    };
    if req
        .query_param("workspace")
        .is_some_and(|expected| Some(expected) != ws.to_str())
    {
        return Response::error(409, "conflict", "Proje değişti. Aramayı yenile.");
    }
    let Some(rel) = req.query_param("path").filter(|s| !s.is_empty()) else {
        return Response::error(400, "usage", "Dosya yolu gerekli.");
    };
    if rel.contains("..") || rel.starts_with('/') || rel.contains('\\') {
        return Response::error(400, "usage", "Geçersiz göreli yol.");
    }
    let repo = match Repository::open(&ws, Default::default(), vec![]) {
        Ok(r) => r,
        Err(e) => return Response::from_cli_error(e.into()),
    };
    let (version, bytes) = match repo.read(rel) {
        Ok(v) => v,
        Err(e) => return Response::from_cli_error(e.into()),
    };
    if req
        .query_param("digest")
        .is_some_and(|d| d != version.digest)
    {
        return Response::error(409, "conflict", "Dosya değişti. Aramayı yenile.");
    }
    let truncated = bytes.len() > 256 * 1024;
    let text = match std::str::from_utf8(&bytes) {
        Ok(s) if !bytes.contains(&0) => s,
        _ => {
            return Response::ok(json!({
                "path": rel,
                "binary": true,
                "size": bytes.len(),
                "digest": version.digest,
                "content": null,
            }));
        }
    };
    if let Some(raw_line) = req.query_param("line") {
        let Some(line) = raw_line
            .parse::<usize>()
            .ok()
            .filter(|n| *n > 0 && *n <= text.len())
        else {
            return Response::error(400, "usage", "Geçerli satır numarası gerekli.");
        };
        let context = match super::search::context(text, line) {
            Ok(value) => value,
            Err(e) => return Response::from_cli_error(e),
        };
        return Response::ok(json!({"path":rel, "digest":version.digest, "context":context}));
    }
    let text = &text[..text.floor_char_boundary(text.len().min(256 * 1024))];
    Response::ok(json!({
        "path": rel,
        "binary": false,
        "truncated": truncated,
        "size": bytes.len(),
        "digest": version.digest,
        "content": text,
    }))
}

async fn workspace_doctor(ctx: Arc<SharedGui>) -> Response {
    let guard = ctx.state.lock().await;
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    let host_doctor = crate::views::doctor().unwrap_or(Value::Null);
    let project_doctor = guard.workspace.as_deref().and_then(|ws| {
        let env = app.project_environment(ws).ok()?;
        app.project_doctor(ws, env).ok()
    });
    Response::ok(json!({
        "host": host_doctor,
        "project": project_doctor,
    }))
}

async fn settings_consent(ctx: Arc<SharedGui>, req: Request) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let mut guard = ctx.state.lock().await;
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    let mut prefs = settings::read(&app).unwrap_or_default();
    if let Some(consent) = body.get("api_consent").and_then(|v| v.as_bool()) {
        prefs.api_consent = consent;
    }
    if let Some(spending) = body.get("spending_usd") {
        if spending.is_null() || spending.as_str().is_some_and(|s| s.trim().is_empty()) {
            prefs.spending_micro_usd = None;
        } else if let Some(s) = spending.as_str() {
            match configure::money(s) {
                Ok(m) => prefs.spending_micro_usd = Some(m),
                Err(e) => return Response::from_cli_error(e),
            }
        }
    }
    if let Err(e) = settings::write(&app, &prefs) {
        return Response::from_cli_error(e);
    }
    if !prefs.api_consent {
        guard.library_cancel.send_replace(());
        guard.library = Arc::default();
    }
    drop(guard);
    ctx.emit("state_changed", json!({ "reason": "preferences_updated" }));
    Response::ok(json!({
        "api_consent": prefs.api_consent,
        "spending_micro_usd": prefs.spending_micro_usd,
    }))
}

fn parse_protocol(s: &str) -> Result<Protocol> {
    match s {
        "openai_chat_completions" => Ok(Protocol::OpenAiChatCompletions),
        "openai_responses" => Ok(Protocol::OpenAiResponses),
        "anthropic_messages" => Ok(Protocol::AnthropicMessages),
        _ => Err(Error::Usage("Desteklenmeyen API protokolü.")),
    }
}

fn checked_provider(app: &App, index: usize, body: &Value) -> Result<Settings> {
    let selected = settings::providers(app)?
        .into_iter()
        .nth(index)
        .ok_or(Error::Conflict(
            "Sağlayıcı listesi değişti. Ayarları yenile.",
        ))?;
    if let Some(expected) = body.get("config_id")
        && expected.as_str() != Some(selected.digest()?.as_str())
    {
        return Err(Error::Conflict("Sağlayıcı ayarı değişti. Ayarları yenile."));
    }
    Ok(selected)
}

async fn provider_save(ctx: Arc<SharedGui>, req: Request) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let mut guard = ctx.state.lock().await;
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    if guard.active_job.is_some() {
        return Response::error(409, "conflict", "Etkin iş çalışırken model değiştirilemez.");
    }
    let provider_id = body["provider_id"].as_str().unwrap_or("").trim().to_owned();
    let model = body["model"].as_str().unwrap_or("").trim().to_owned();
    let base_url = body["base_url"].as_str().unwrap_or("").trim();
    let protocol_str = body["protocol"]
        .as_str()
        .unwrap_or("openai_chat_completions");
    if provider_id.is_empty() || model.is_empty() || base_url.is_empty() {
        return Response::error(
            400,
            "usage",
            "Sağlayıcı adı, Base URL ve model kimliği gerekli.",
        );
    }
    let protocol = match parse_protocol(protocol_str) {
        Ok(p) => p,
        Err(e) => return Response::from_cli_error(e),
    };
    let endpoint = match settings::endpoint(base_url, protocol) {
        Ok(ep) => ep,
        Err(e) => return Response::from_cli_error(e),
    };
    let cred_mode = body["credential_mode"].as_str().unwrap_or("stored");
    let existing = match body["edit_index"].as_u64() {
        Some(idx) => match checked_provider(&app, idx as usize, &body) {
            Ok(existing) => Some(existing),
            Err(e) => return Response::from_cli_error(e),
        },
        None => None,
    };

    // Selecting a different model on the same connection may reuse its key,
    // but must not carry over pricing, tokenizer or Fusion consent.
    if cred_mode == "keep"
        && !existing.as_ref().is_some_and(|old| {
            old.provider_id == provider_id && old.endpoint == endpoint && old.protocol == protocol
        })
    {
        return Response::error(
            400,
            "usage",
            "Bağlantı değişti. Kimlik bilgisini yeniden seç.",
        );
    }
    let credential = match cred_mode {
        "stored" => {
            let key = body["api_key"].as_str().unwrap_or("").trim();
            if let Err(e) = settings::validate_key_input(key) {
                return Response::from_cli_error(e);
            }
            match settings::save_key(&app, Zeroizing::new(key.to_owned())) {
                Ok(c) => c,
                Err(e) => return Response::from_cli_error(e),
            }
        }
        "env" => {
            let name = body["env_name"].as_str().unwrap_or("").trim();
            if name.is_empty() {
                return Response::error(400, "usage", "Ortam değişkeni adı gerekli.");
            }
            Credential::Environment {
                name: name.to_owned(),
            }
        }
        "file" => {
            let path = body["key_file"].as_str().unwrap_or("").trim();
            if path.is_empty() {
                return Response::error(400, "usage", "Anahtar dosya yolu gerekli.");
            }
            Credential::File {
                path: PathBuf::from(path),
            }
        }
        "none" => Credential::None,
        "keep" => match existing.as_ref() {
            Some(ex) => ex.credential.clone(),
            None => {
                return Response::error(
                    400,
                    "usage",
                    "Korunacak mevcut kimlik bilgisi bulunamadı.",
                );
            }
        },
        _ => return Response::error(400, "usage", "Geçersiz kimlik bilgisi modu."),
    };

    let existing = existing.filter(|old| {
        old.provider_id == provider_id
            && old.endpoint == endpoint
            && old.protocol == protocol
            && old.model == model
    });
    let context_tokens = body["context_tokens"]
        .as_u64()
        .filter(|n| *n > 0)
        .unwrap_or(128_000);
    let max_output_tokens = body["max_output_tokens"]
        .as_u64()
        .filter(|n| *n > 0)
        .unwrap_or(8_192);
    let json_object = body["json_object"].as_bool().unwrap_or(true);
    let native_json_schema = body["native_json_schema"].as_bool().unwrap_or(false);
    let vision = body["vision"].as_bool().unwrap_or(false);

    let input_price = body["input_usd_per_1m"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(configure::money)
        .transpose();
    let output_price = body["output_usd_per_1m"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(configure::money)
        .transpose();
    let (input_price, output_price) = match (input_price, output_price) {
        (Ok(i), Ok(o)) => (i, o),
        (Err(e), _) | (_, Err(e)) => return Response::from_cli_error(e),
    };
    let same_model = existing.as_ref().is_some_and(|e| {
        e.provider_id == provider_id && e.endpoint == endpoint && e.model == model
    });
    let rate_card = match (input_price, output_price) {
        (Some(input_micro_usd_per_million), Some(output_micro_usd_per_million)) => RateCard {
            input_micro_usd_per_million,
            output_micro_usd_per_million,
            cached_input_micro_usd_per_million: None,
            cache_creation_micro_usd_per_million: None,
            source: PriceSource::OperatorDeclared { note: "gui".into() },
        },
        _ if same_model => existing
            .as_ref()
            .map(|e| e.rate_card.clone())
            .unwrap_or(RateCard {
                input_micro_usd_per_million: 0,
                output_micro_usd_per_million: 0,
                cached_input_micro_usd_per_million: None,
                cache_creation_micro_usd_per_million: None,
                source: PriceSource::Unknown,
            }),
        _ => RateCard {
            input_micro_usd_per_million: 0,
            output_micro_usd_per_million: 0,
            cached_input_micro_usd_per_million: None,
            cache_creation_micro_usd_per_million: None,
            source: PriceSource::Unknown,
        },
    };

    let new_settings = Settings {
        schema_version: "melissa.cli-settings/v1".into(),
        provider_id,
        endpoint,
        protocol,
        model,
        credential,
        context_tokens,
        max_output_tokens,
        request_timeout_ms: existing
            .as_ref()
            .map(|e| e.request_timeout_ms)
            .unwrap_or(1_800_000),
        local_tokenizer: existing.as_ref().and_then(|e| e.local_tokenizer.clone()),
        capabilities: Capabilities {
            tool_calling: true,
            structured_output: json_object || native_json_schema,
            streaming: true,
            vision,
        },
        json_object,
        native_json_schema,
        single_attempt: existing.as_ref().map(|e| e.single_attempt).unwrap_or(false),
        prompt_cache: existing
            .as_ref()
            .map(|e| e.prompt_cache.clone())
            .unwrap_or_default(),
        rate_card,
        fusion_worker: existing.as_ref().and_then(|s| s.fusion_worker.clone()),
        model_pool: existing
            .as_ref()
            .map(|e| e.model_pool.clone())
            .unwrap_or_default(),
        measurements: existing
            .as_ref()
            .map(|e| e.measurements.clone())
            .unwrap_or_default(),
        tool_profile: existing
            .as_ref()
            .map(|e| e.tool_profile.clone())
            .unwrap_or_default(),
        lab_variant: existing.as_ref().map(|e| e.lab_variant).unwrap_or_default(),
    };
    if let Err(e) = settings::save_provider(&app, new_settings.clone()) {
        return Response::from_cli_error(e);
    }
    // Auto-enable API consent if user explicitly checked it during setup.
    if body["api_consent"].as_bool() == Some(true) {
        let mut prefs = settings::read(&app).unwrap_or_default();
        if !prefs.api_consent {
            prefs.api_consent = true;
            let _ = settings::write(&app, &prefs);
        }
    }
    // Create an initial conversation if none exists yet.
    if guard.conversation.is_none() {
        if let Ok(mut c) = Conversation::new_in(guard.workspace.as_deref(), &new_settings) {
            let _ = c.save(&app);
            guard.conversation = Some(c);
        }
    } else if let Some(c) = guard.conversation.as_mut() {
        if c.messages.is_empty() && c.pending.is_none() {
            let _ = c.rebind(&new_settings);
            let _ = c.save(&app);
        }
    }
    drop(guard);
    ctx.emit("state_changed", json!({ "reason": "provider_saved" }));
    Response::ok(sanitize_settings(&new_settings))
}

/// The current user-selected model owns chat, planning and review. The GUI
/// sends opaque configuration digests, never nested model definitions or keys.
async fn configure_fusion(ctx: Arc<SharedGui>, req: Request) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let guard = ctx.state.lock().await;
    if guard.active_job.is_some()
        || guard
            .conversation
            .as_ref()
            .is_some_and(|c| c.pending.is_some())
    {
        return Response::error(
            409,
            "conflict",
            "Devam eden veya sonucu belirsiz bir iş var.",
        );
    }
    let apply = || -> Result<Value> {
        let app = console::open_app(&guard.home)?;
        let mut planner = app.settings()?;
        if body["confirmed"] != true || body["planner"].as_str() != Some(planner.digest()?.as_str())
        {
            return Err(Error::Conflict("Güncel planlayan modeli açıkça onayla."));
        }
        planner.model_pool.retain(|entry| !entry.temporary_worker);
        match body.get("worker") {
            Some(Value::Null) => {
                planner.fusion_worker = None;
            }
            Some(Value::String(digest)) => {
                let mut worker = settings::providers(&app)?
                    .into_iter()
                    .find(|p| p.digest().is_ok_and(|d| d == *digest))
                    .ok_or(Error::Conflict("Uygulayıcı değişti. Ayarları yenile."))?;
                if planner.provider_id == worker.provider_id && planner.model == worker.model {
                    return Err(Error::Usage("Fusion için iki farklı model seç."));
                }
                worker.model_pool.clear();
                worker.fusion_worker = None;
                let existing = planner.model_pool.iter().find(|item| {
                    item.settings.provider_id == worker.provider_id
                        && item.settings.model == worker.model
                });
                let id = if let Some(existing) = existing {
                    if existing.settings.digest()? != worker.digest()? {
                        return Err(Error::Conflict(
                            "Aynı modelin farklı bir kayıtlı ayarı var.",
                        ));
                    }
                    existing.id.clone()
                } else {
                    let id = (0..=planner.model_pool.len())
                        .map(|n| format!("studio-fusion-worker-{n}"))
                        .find(|id| !planner.model_pool.iter().any(|item| item.id == *id))
                        .ok_or(Error::Conflict("Uygulayıcı kimliği ayrılamadı."))?;
                    planner.model_pool.push(crate::settings::PoolModel {
                        temporary_worker: true,
                        id: id.clone(),
                        settings: worker,
                    });
                    id
                };
                planner.fusion_worker = Some(id);
            }
            _ => return Err(Error::Usage("Uygulayıcı seçimi eksik.")),
        }
        planner.validate()?;
        app.save_settings(&planner)?;
        Ok(sanitize_settings(&planner))
    };
    let result = apply();
    drop(guard);
    match result {
        Ok(value) => {
            ctx.emit("state_changed", json!({"reason":"fusion_changed"}));
            Response::ok(value)
        }
        Err(e) => Response::from_cli_error(e),
    }
}

async fn provider_select(ctx: Arc<SharedGui>, req: Request) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let Some(index) = body["index"].as_u64().map(|n| n as usize) else {
        return Response::error(400, "usage", "Sağlayıcı dizini gerekli.");
    };
    let confirm_cross_provider = body["confirm_cross_provider"].as_bool().unwrap_or(false);
    let mut guard = ctx.state.lock().await;
    if guard.active_job.is_some() {
        return Response::error(409, "conflict", "Etkin iş çalışırken model değiştirilemez.");
    }
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    let selected = match checked_provider(&app, index, &body) {
        Ok(selected) => selected,
        Err(e) => return Response::from_cli_error(e),
    };

    if let Some(conv) = guard.conversation.as_mut() {
        let cross_provider = !conv.messages.is_empty()
            && (conv.endpoint != selected.endpoint || conv.provider_id != selected.provider_id);
        if cross_provider && !confirm_cross_provider {
            return Response::json(
                409,
                &json!({
                    "ok": false,
                    "kind": "confirm_cross_provider",
                    "error": "Konuşmanın görünür içeriği seçtiğin yeni sağlayıcıya gönderilsin mi?",
                }),
            );
        }
        if let Err(e) = conv.rebind(&selected) {
            return Response::from_cli_error(e);
        }
        if let Err(e) = conv.save(&app) {
            return Response::from_cli_error(e);
        }
    }
    if let Err(e) = settings::save_provider(&app, selected.clone()) {
        return Response::from_cli_error(e);
    }
    drop(guard);
    ctx.emit("state_changed", json!({ "reason": "provider_selected" }));
    Response::ok(sanitize_settings(&selected))
}

async fn provider_remove(ctx: Arc<SharedGui>, req: Request) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let Some(index) = body["index"].as_u64().map(|n| n as usize) else {
        return Response::error(400, "usage", "Sağlayıcı dizini gerekli.");
    };
    let guard = ctx.state.lock().await;
    if guard.active_job.is_some() {
        return Response::error(409, "conflict", "Etkin iş çalışırken sağlayıcı silinemez.");
    }
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    if let Err(e) = checked_provider(&app, index, &body) {
        return Response::from_cli_error(e);
    }
    if let Err(e) = settings::remove_provider(&app, index) {
        return Response::from_cli_error(e);
    }
    drop(guard);
    ctx.emit("state_changed", json!({ "reason": "provider_removed" }));
    Response::ok(json!({ "removed": true }))
}

async fn provider_models(ctx: Arc<SharedGui>, req: Request) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let guard = ctx.state.lock().await;
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    let target = if let Some(idx) = body["index"].as_u64().map(|n| n as usize) {
        checked_provider(&app, idx, &body)
    } else {
        app.settings()
    };
    drop(guard);
    let target = match target {
        Ok(s) => s,
        Err(e) => return Response::from_cli_error(e),
    };
    match configure::models(&target).await {
        Ok(list) => Response::ok(json!({ "models": list })),
        Err(e) => Response::from_cli_error(e),
    }
}

async fn provider_probe(ctx: Arc<SharedGui>, req: Request) -> Response {
    let body = match req.json_body() {
        Ok(v) => v,
        Err(r) => return r,
    };
    let guard = ctx.state.lock().await;
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    let target = if let Some(idx) = body["index"].as_u64().map(|n| n as usize) {
        checked_provider(&app, idx, &body)
    } else {
        app.settings()
    };
    drop(guard);
    let target = match target {
        Ok(s) => s,
        Err(e) => return Response::from_cli_error(e),
    };
    match configure::probe_endpoint(&target).await {
        Ok((reachable, status, message)) => Response::ok(json!({
            "reachable": reachable,
            "http_status": status,
            "message": message,
        })),
        Err(e) => Response::from_cli_error(e),
    }
}

async fn get_tasks(ctx: Arc<SharedGui>) -> Response {
    let guard = ctx.state.lock().await;
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    match app.list() {
        Ok(v) => Response::ok(v),
        Err(e) => Response::from_cli_error(e),
    }
}

async fn get_task_detail(ctx: Arc<SharedGui>, req: Request) -> Response {
    let Some(id) = req.query_param("id").filter(|s| !s.is_empty()) else {
        return Response::error(400, "usage", "Görev kimliği gerekli.");
    };
    let guard = ctx.state.lock().await;
    let app = match console::open_app(&guard.home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    let show = match app.show(id) {
        Ok(v) => v,
        Err(e) => return Response::from_cli_error(e),
    };
    let progress = app.progress(id).unwrap_or(Value::Null);
    let events = app.events(id).unwrap_or(Value::Null);
    Response::ok(json!({
        "task": show,
        "progress": progress,
        "events": events,
    }))
}

async fn agents(ctx: Arc<SharedGui>, req: Request) -> Response {
    let request = match crate::agents::parse(&req.body) {
        Ok(r) => r,
        Err(e) => return Response::from_cli_error(e),
    };
    let changed = matches!(request, crate::agents::Request::Change { .. });
    let (home, root, identity) = {
        let state = ctx.state.lock().await;
        let Some(root) = state.workspace.clone() else {
            return Response::error(400, "usage", "Önce bir proje aç.");
        };
        (state.home.clone(), root, state.search.clone())
    };
    let app = match App::open(&home) {
        Ok(a) => a,
        Err(e) => return Response::from_cli_error(e),
    };
    let result = crate::agents::handle(&app, &root, request).await;
    if !Arc::ptr_eq(&ctx.state.lock().await.search, &identity) {
        return Response::error(409, "conflict", "Proje değişti. Ajanları yeniden aç.");
    }
    match result {
        Ok(view) => {
            if changed {
                ctx.agent_wake.notify_one();
                ctx.emit("agents_changed", json!({}));
            }
            Response::ok(view)
        }
        Err(e) => Response::from_cli_error(e),
    }
}

async fn library(ctx: Arc<SharedGui>, req: Request) -> Response {
    use crate::library::{self, Operation, Request as Command};
    let command = match library::parse(&req.body) {
        Ok(command) => command,
        Err(e) => return Response::from_cli_error(e),
    };
    let changed = matches!(
        command,
        Command::Use {
            operation: Operation::Remove { .. }
                | Operation::Import { .. }
                | Operation::Fetch { .. }
                | Operation::Answer { .. },
            ..
        }
    );
    let inference = matches!(
        &command,
        Command::Use {
            operation: Operation::Hybrid { .. } | Operation::Answer { .. },
            ..
        }
    );
    let (home, root, cache, mut cancelled) = {
        let state = ctx.state.lock().await;
        let Some(root) = state.workspace.clone() else {
            return Response::error(400, "usage", "Önce bir proje aç.");
        };
        (
            state.home.clone(),
            root,
            state.library.clone(),
            state.library_cancel.subscribe(),
        )
    };
    let mut shutdown = ctx.shutdown.subscribe();
    let result = tokio::select! {
        biased;
        _=cancelled.changed(), if inference => return Response::error(409,"conflict","Yerel model işlemi durduruldu."),
        _=shutdown.changed(), if inference => return Response::error(409,"conflict","Studio kapatılıyor."),
        result=library::handle(home, root.clone(), cache.clone(), command)=>result,
    };
    if changed {
        ctx.emit("library_changed", json!({}));
    }
    if !Arc::ptr_eq(&ctx.state.lock().await.library, &cache) {
        return Response::error(409, "conflict", "Arşiv kapandı veya proje değişti.");
    }
    match result {
        Ok(mut value) => {
            value["workspace"] = json!(root);
            Response::ok(value)
        }
        Err(e) => Response::from_cli_error(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::chat::Proposal;

    #[test]
    fn browser_review_reopens_one_task_and_rejects_stale_tabs_and_changed_scope() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.txt"), "ilk sürüm").unwrap();
        let app = console::open_app(&dir.path().join("home")).unwrap();
        let mut settings: Settings = serde_json::from_slice(include_bytes!(
            "../../../../examples/cli/settings.template.json"
        ))
        .unwrap();
        settings.context_tokens = 32_000;
        settings.max_output_tokens = 4096;
        settings.model = "review-test".into();
        settings.endpoint = "http://127.0.0.1:39901/v1/responses".into();
        settings.credential = Credential::None;
        settings.rate_card.source = PriceSource::Unknown;
        app.save_settings(&settings).unwrap();
        let mut conv = Conversation::new(&root, &settings).unwrap();
        conv.proposal = Some(Proposal {
            goal: "Kaynağı incele".to_owned(),
            paths: vec!["a.txt".to_owned()],
            source_digest: Repository::open(&root, Default::default(), vec![])
                .unwrap()
                .snapshot(&AtomicBool::new(false))
                .unwrap()
                .digest,
            summary: "İlk plan".to_owned(),
            checks: Default::default(),
        });
        conv.save(&app).unwrap();
        let mut stale = conv.clone();
        let first = prepare_once(&app, &mut conv, |app, c| {
            app.create(
                c.workspace()?,
                "Kaynağı incele",
                "melissa.code.implementer",
                vec![],
            )
        })
        .unwrap();
        let id = first["task_id"].as_str().unwrap();
        let never = |_: &App, _: &Conversation| -> Result<Value> { panic!("duplicate task") };
        assert!(prepare_once(&app, &mut stale, never).is_err());
        let mut restored = console::chat::load(&app, &conv.id).unwrap();
        let second = prepare_once(&app, &mut restored, never).unwrap();
        assert_eq!(first["approval"], second["approval"]);
        assert_eq!(app.list().unwrap()["tasks"].as_array().unwrap().len(), 1);
        check_review(&app, &restored, id).unwrap();
        let mut wrong = restored.clone();
        wrong.id = "other-conversation".into();
        assert!(check_review(&app, &wrong, id).is_err());
        assert!(check_review(&app, &restored, "other-task").is_err());
        wrong = restored.clone();
        wrong.cost_micro_usd = Some(100);
        assert!(check_review(&app, &wrong, id).is_err());
        restored
            .proposal
            .as_mut()
            .unwrap()
            .paths
            .push("b.txt".into());
        assert!(check_review(&app, &restored, id).is_err());
        assert!(prepare_once(&app, &mut restored, never).is_err());
        assert_eq!(app.show(id).unwrap()["approval"]["pending"], true);
        assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), "ilk sürüm");
    }
}

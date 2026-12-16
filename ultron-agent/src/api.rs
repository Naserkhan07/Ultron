//! The HTTP routes the web console calls.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Path, Query, Request, State},
    http::{HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use serde_json::{Value, json};
use tower_http::services::{ServeDir, ServeFile};

use crate::{App, chat, context, mcp_api, provider_api, skill_api, providers::ModelSlot, store::Chat};

pub(crate) type AppState = State<Arc<App>>;

pub(crate) fn fail(status: StatusCode, detail: &str) -> Response {
    (status, Json(json!({"detail": detail}))).into_response()
}

fn not_found() -> Response {
    fail(StatusCode::NOT_FOUND, "Not found")
}

fn running(app: &App, id: &str) -> bool {
    app.runs.lock().unwrap().contains_key(id)
}

/// This server holds API keys and can spend money, so refuse requests that
/// come from other websites open in the same browser (including DNS rebinding).
async fn local_only(request: Request, next: Next) -> Response {
    let is_local = |authority: &str| {
        let host = authority.rsplit_once(':').map_or(authority, |(h, port)| {
            if port.bytes().all(|b| b.is_ascii_digit()) { h } else { authority }
        });
        matches!(host, "127.0.0.1" | "localhost" | "[::1]")
    };
    let headers = request.headers();
    let host_ok = headers.get(header::HOST).and_then(|h| h.to_str().ok()).is_some_and(is_local);
    let origin_ok = headers.get(header::ORIGIN).is_none_or(|o| {
        o.to_str()
            .ok()
            .and_then(|o| o.strip_prefix("http://"))
            .is_some_and(is_local)
    });
    if host_ok && origin_ok {
        next.run(request).await
    } else {
        fail(StatusCode::FORBIDDEN, "Only local requests are allowed")
    }
}

async fn send_chat(State(app): AppState, Json(body): Json<Value>) -> Response {
    let session_id = body["session_id"].as_str().unwrap_or("default");
    let user_id = body["user_id"].as_str().unwrap_or("default");
    let channel = body["channel"].as_str().unwrap_or("console");
    let input = &body["input"].as_array().and_then(|i| i.last()).cloned().unwrap_or_default();
    let text = context::message_text(input);

    if body["reconnect"] == true {
        let id = {
            let store = app.store.lock().unwrap();
            store.chats.iter().find(|c| c.id == session_id || c.session_id == session_id).map(|c| c.id.clone())
        };
        let run = id.and_then(|id| app.runs.lock().unwrap().get(&id).cloned());
        return match run {
            Some(run) => run.subscribe(true),
            None => ([(header::CONTENT_TYPE, "text/event-stream")], "").into_response(),
        };
    }
    let mut attachments = app.media.attachments(&input["content"]);
    for part in attachments.iter_mut().filter(|a| a["type"] == "audio") {
        let (speech, path) = (app.speech.clone(), part["data"].as_str().unwrap_or_default().to_string());
        let heard = tokio::task::spawn_blocking(move || speech.listen(std::path::Path::new(&path))).await;
        if let Ok(Ok(text)) = heard {
            part["transcript"] = json!(text);
        }
    }
    if text.trim().is_empty() && attachments.is_empty() {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "The message is empty");
    }
    let pending: Option<ModelSlot> =
        serde_json::from_value(body["request_context"]["session_model"].clone()).ok();
    let (chat_id, slot) = {
        let mut store = app.store.lock().unwrap();
        let id = store.find_or_create(session_id, user_id, channel, &text);
        let chat = store.get_mut(&id).expect("chat was just found");
        if chat.model.is_none() {
            chat.model = pending.filter(|m| app.providers.check(m).is_ok());
        }
        let slot = chat.model.clone().or_else(|| app.providers.active());
        store.save();
        (id, slot)
    };
    let Some(slot) = slot else {
        return fail(StatusCode::CONFLICT, "No model is selected. Pick one in the model menu first.");
    };
    let turn = chat::Turn {
        chat_id,
        session_id: session_id.into(),
        text,
        attachments,
        client_metadata: input["metadata"].clone(),
        isolated: false,
        unattended: false,
    };
    match chat::start(app, turn, slot) {
        Some(run) => run.subscribe(false),
        None => fail(StatusCode::CONFLICT, "This chat is still answering"),
    }
}

async fn stop_chat(State(app): AppState, Query(q): Query<std::collections::HashMap<String, String>>) -> Json<Value> {
    let run = q.get("chat_id").and_then(|id| app.runs.lock().unwrap().get(id).cloned());
    if let Some(run) = &run {
        run.stop();
    }
    Json(json!({"stopped": run.is_some()}))
}

async fn list_chats(State(app): AppState) -> Json<Value> {
    let store = app.store.lock().unwrap();
    let mut chats: Vec<&Chat> = store.chats.iter().collect();
    chats.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    Json(chats.iter().map(|c| c.spec(running(&app, &c.id))).collect())
}

async fn create_chat(State(app): AppState, Json(body): Json<Value>) -> Json<Value> {
    let text = |key: &str, default: &str| body[key].as_str().unwrap_or(default).to_string();
    let mut store = app.store.lock().unwrap();
    let id = store.find_or_create(
        &text("session_id", "default"),
        &text("user_id", "default"),
        &text("channel", "console"),
        &text("name", ""),
    );
    store.save();
    let chat = store.get_mut(&id).expect("chat was just created");
    Json(chat.spec(false))
}

fn with_chat(app: &App, id: &str, f: impl FnOnce(&Chat) -> Value) -> Response {
    let store = app.store.lock().unwrap();
    match store.chats.iter().find(|c| c.id == id || c.session_id == id) {
        Some(chat) => Json(f(chat)).into_response(),
        None => not_found(),
    }
}

async fn resolve_chat(State(app): AppState, Query(q): Query<std::collections::HashMap<String, String>>) -> Response {
    let id = q.get("chat_id").map(String::as_str).unwrap_or_default();
    with_chat(&app, id, |c| json!({"agent_id": "default", "chat": c.spec(running(&app, &c.id))}))
}

async fn get_chat(State(app): AppState, Path(id): Path<String>) -> Response {
    with_chat(&app, &id, |c| {
        json!({"messages": c.messages, "status": if running(&app, &c.id) { "running" } else { "idle" }, "has_more": false})
    })
}

/// The turns that follow the one containing `id` (a server or client message id).
fn turns_after<'a>(messages: &'a [Value], id: &str) -> &'a [Value] {
    let Some(at) = messages.iter().position(|m| m["id"] == id || m["metadata"]["client_message_id"] == id) else {
        return &[];
    };
    let next = messages[at + 1..].iter().position(|m| m["role"] == "user");
    next.map_or(&[], |offset| &messages[at + 1 + offset..])
}

async fn chat_messages(
    State(app): AppState,
    Path(id): Path<String>,
    Query(q): Query<std::collections::HashMap<String, String>>,
) -> Response {
    with_chat(&app, &id, |c| {
        // The first request returns the whole chat, so there is never anything older.
        let messages: &[Value] = match q.get("after_message_id") {
            Some(after) => turns_after(&c.messages, after),
            None if q.contains_key("before") || q.contains_key("before_message_id") => &[],
            None => &c.messages,
        };
        json!({"has_more": false, "next_before": null, "snapshot": c.updated_at, "migration_pending": false,
               "steer": {"active_turn_id": null, "needs_sync": false, "receipts_by_turn": {}},
               "turn_fork_capabilities": {}, "messages": messages,
               "status": if running(&app, &c.id) { "running" } else { "idle" }})
    })
}

async fn chat_status(State(app): AppState, Path(id): Path<String>) -> Json<Value> {
    Json(json!({"status": if running(&app, &id) { "running" } else { "idle" }}))
}

async fn update_chat(State(app): AppState, Path(id): Path<String>, Json(body): Json<Value>) -> Response {
    let busy = running(&app, &id);
    let mut store = app.store.lock().unwrap();
    let Some(chat) = store.get_mut(&id) else { return not_found() };
    if let Some(name) = body["name"].as_str() {
        chat.name = name.into();
    }
    if let Some(pinned) = body["pinned"].as_bool() {
        chat.pinned = pinned;
    }
    if let Some(archived) = body["archived"].as_bool() {
        chat.archived = archived;
    }
    let spec = chat.spec(busy);
    store.save();
    Json(spec).into_response()
}

/// Drop a message and what follows it, for editing it or asking again.
async fn rewind_chat(State(app): AppState, Path(id): Path<String>, Json(body): Json<Value>) -> Response {
    if running(&app, &id) {
        return fail(StatusCode::CONFLICT, "This chat is still answering");
    }
    let mut store = app.store.lock().unwrap();
    let Some(chat) = store.get_mut(&id) else { return not_found() };
    if !chat.rewind(body["message_id"].as_str().unwrap_or_default()) {
        return not_found();
    }
    store.save();
    Json(json!({"success": true})).into_response()
}

fn remove_chats(app: &App, ids: &[&str]) {
    for run in ids.iter().filter_map(|id| app.runs.lock().unwrap().get(*id).cloned()) {
        run.stop();
    }
    let mut store = app.store.lock().unwrap();
    store.chats.retain(|c| !ids.contains(&c.id.as_str()));
    store.save();
}

async fn delete_chat(State(app): AppState, Path(id): Path<String>) -> Json<Value> {
    remove_chats(&app, &[&id]);
    Json(json!({"success": true, "chat_id": id}))
}

async fn delete_chats(State(app): AppState, Json(ids): Json<Vec<String>>) -> Json<Value> {
    remove_chats(&app, &ids.iter().map(String::as_str).collect::<Vec<_>>());
    Json(json!({"success": true}))
}

async fn push_messages(State(app): AppState, Query(q): Query<std::collections::HashMap<String, String>>) -> Json<Value> {
    let pending = app.approvals.list(q.get("session_id").map(String::as_str));
    Json(json!({"messages": [], "pending_approvals": pending, "notification_events": []}))
}

async fn approvals_list(State(app): AppState, Query(q): Query<std::collections::HashMap<String, String>>) -> Json<Value> {
    let pending = app.approvals.list(q.get("session_id").map(String::as_str));
    Json(json!({"count": pending.len(), "pending_approvals": pending}))
}

/// Every approval is for this one call only; "remember" scopes are not ported.
async fn answer_approval(app: Arc<App>, body: Value, approved: bool) -> Response {
    let request_id = body["request_id"].as_str().unwrap_or_default();
    let session_id = body["session_id"].as_str().unwrap_or_default();
    match app.approvals.answer(request_id, session_id, approved) {
        Some(tool) => Json(json!({"success": true, "message": if approved { "Approved" } else { "Denied" },
            "tool_name": tool, "request_id": request_id}))
        .into_response(),
        None => fail(StatusCode::NOT_FOUND, "This approval request is no longer waiting"),
    }
}

async fn approve(State(app): AppState, Json(body): Json<Value>) -> Response {
    answer_approval(app, body, true).await
}

async fn deny(State(app): AppState, Json(body): Json<Value>) -> Response {
    answer_approval(app, body, false).await
}

fn active_view(app: &App) -> Value {
    let slot = app.providers.active();
    json!({"active_llm": slot, "default_models": {"chat": slot, "decision": null}, "effective_max_input_length": 131072})
}

async fn get_active(State(app): AppState) -> Json<Value> {
    Json(active_view(&app))
}

async fn set_active(State(app): AppState, Json(slot): Json<ModelSlot>) -> Response {
    match app.providers.set_active(&slot) {
        Ok(()) => Json(active_view(&app)).into_response(),
        Err(e) => fail(StatusCode::BAD_REQUEST, &e.to_string()),
    }
}

async fn list_models(State(app): AppState) -> Json<Value> {
    Json(json!(app.providers.list()))
}

/// The console reads a chat's current model from this "thinking" view.
/// Reasoning-effort controls are not ported.
fn model_view(app: &App, chosen: Option<ModelSlot>) -> Value {
    let source = if chosen.is_some() { "session" } else { "global" };
    let slot = chosen.or_else(|| app.providers.active());
    if let Some(slot) = &slot {
        app.warm(slot);
    }
    let provider = slot.as_ref().map(|s| s.provider_id.as_str());
    let model = slot.as_ref().map(|s| s.model.as_str());
    json!({
        "decision_model_configured": false, "model_source": source,
        "model": model, "model_name": model, "provider_id": provider,
        "model_key": format!("{}:{}", provider.unwrap_or_default(), model.unwrap_or_default()),
        "effective_max_input_length": 131072,
        "control": {"kind": "unknown", "efforts": [], "supports_off": false, "budget_min": null,
                    "budget_max": null, "budget_default": null, "wire": "native"},
        "value": {"level": "inherit", "budget_tokens": null},
        "effective": {"level": "inherit", "budget_tokens": null},
        "source": "model", "reason": null,
    })
}

async fn thinking_default(State(app): AppState, Query(q): Query<std::collections::HashMap<String, String>>) -> Json<Value> {
    let chosen = q.get("provider_id").zip(q.get("model"))
        .map(|(p, m)| ModelSlot { provider_id: p.clone(), model: m.clone() });
    Json(model_view(&app, chosen))
}

async fn chat_thinking(State(app): AppState, Path(id): Path<String>) -> Response {
    let chosen = {
        let mut store = app.store.lock().unwrap();
        match store.get_mut(&id) {
            Some(chat) => chat.model.clone(),
            None => return not_found(),
        }
    };
    Json(model_view(&app, chosen)).into_response()
}

async fn set_chat_model(State(app): AppState, Path(id): Path<String>, Json(slot): Json<Option<ModelSlot>>) -> Response {
    if let Some(Err(e)) = slot.as_ref().map(|s| app.providers.check(s)) {
        return fail(StatusCode::BAD_REQUEST, &e.to_string());
    }
    {
        let mut store = app.store.lock().unwrap();
        let Some(chat) = store.get_mut(&id) else { return not_found() };
        chat.model = slot.clone();
        store.save();
    }
    Json(model_view(&app, slot)).into_response()
}

async fn list_tools(State(app): AppState) -> Json<Value> {
    Json(crate::toolbox::view(&app))
}

async fn thinking_view(State(app): AppState) -> Json<Value> {
    Json(app.thinking.view())
}

async fn set_thinking(State(app): AppState, Json(body): Json<Value>) -> Response {
    let (feature, on) = (body["feature"].as_bool(), body["on"].as_bool());
    if feature.is_none() && on.is_none() {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "feature or on must be true or false");
    }
    match app.thinking.set(feature, on) {
        Ok(()) => Json(app.thinking.view()).into_response(),
        Err(e) => fail(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

async fn switch_tool(State(app): AppState, Path(name): Path<String>, Json(body): Json<Value>) -> Response {
    let Some(on) = body["enabled"].as_bool() else {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "enabled must be true or false");
    };
    if !crate::toolbox::all(&app).iter().any(|d| crate::toolbox::name(d) == name) {
        return not_found();
    }
    match app.toolbox.set(&name, on) {
        Ok(()) => Json(crate::toolbox::view(&app)).into_response(),
        Err(e) => fail(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

/// Answers for console features that are not ported: enough to render the UI.
fn stubs(app: &App) -> Router<Arc<App>> {
    let workspace = app.tools.workspace.display().to_string();
    let agent = json!({
        "id": "default", "name": "Default Agent", "description": "Ultron (Rust)",
        "workspace_dir": workspace, "enabled": true, "pinned": true, "startup_status": "running",
        "backend": "qwenpaw", "backend_capabilities": {"workspace_ui": false}, "backend_status": "available",
        "active_model": null, "available_in_chat": true,
    });
    let fixed = [
        ("/version", json!({"version": concat!(env!("CARGO_PKG_VERSION"), "-rust")})),
        ("/auth/status", json!({"enabled": false, "has_users": false})),
        ("/config/theme", json!({})),
        ("/settings/language", json!({"language": "en"})),
        ("/settings/upload-limit", json!({"upload_max_size_mb": null})),
        ("/agents", json!({"agents": [agent]})),
        ("/agents/backends", json!({"backends": [{"id": "qwenpaw", "label": "QwenPaw", "plugin_id": null,
            "status": "available", "capabilities": {}, "config_fields": []}]})),
        ("/chats/groups", json!([{"id": "default", "name": "Uncategorized", "order": 0, "kind": "default",
            "source": "chat", "pinned": false}])),
        ("/profile/avatars", json!({"selected": null, "history": []})),
        ("/remote-access/platform", json!({"status": "not_connected", "logged_in": false, "transport_status": "stopped"})),
        ("/console/inbox/events", json!({"events": [], "total": 0, "unread_count": 0, "community_scope": null})),
        ("/coding-mode", json!({"enabled": false, "agent_id": "default"})),
        ("/workspace/project-directory", json!({"path": workspace, "name": "default", "is_workspace_default": true,
            "workspace_dir": workspace, "exists": true})),
        ("/workspace/project-directory/dirs", json!({"project_dirs": [], "source": "workspace_fallback",
            "workspace_dir": workspace, "workspace_exists": true})),
        ("/workspace/running-config", serde_json::from_str(include_str!("../assets/running_config.json"))
            .expect("valid running config")),
        ("/loops", json!([{"id": "default", "name": "default", "slash_command": "",
            "description": "Plain chat.", "source": "builtin"}])),
        ("/loops/status", json!({"state": "idle", "mode": null})),
        ("/chats/{id}/steer", json!({"turn_id": null, "needs_sync": false, "can_steer": false,
            "reason": "no_active_turn", "receipts": []})),
        ("/chats/{id}/user-messages", json!({"has_more": false, "next_before": null, "migration_pending": false,
            "items": [], "total": 0})),
        ("/chats/{id}/project-dir", json!({"project_dir": workspace, "source": "workspace_fallback",
            "agent_project_dir": null, "exists": true})),
        ("/chats/{id}/project-dirs", json!({"project_dirs": [], "source": "workspace_fallback",
            "agent_project_dir": null})),
        ("/tool-calls/{session}", json!({"items": [], "total": 0})),
    ];
    fixed.into_iter().fold(Router::new(), |router, (path, body)| {
        router.route(path, get(move || std::future::ready(Json(body.clone()))))
    })
}

pub fn router(app: Arc<App>, console_dir: &std::path::Path) -> Router {
    let api = stubs(&app)
        .route("/console/chat", post(send_chat))
        .route("/console/push-messages", get(push_messages))
        .route("/approval/list", get(approvals_list))
        .route("/approval/approve", post(approve))
        .route("/approval/deny", post(deny))
        .route("/console/chat/stop", post(stop_chat))
        .route("/chats", get(list_chats).post(create_chat))
        .route("/chats/resolve", get(resolve_chat))
        .route("/chats/thinking-default", get(thinking_default))
        .route("/chats/batch-delete", post(delete_chats))
        .route("/chats/{id}", get(get_chat).put(update_chat).delete(delete_chat))
        .route("/chats/{id}/messages", get(chat_messages))
        .route("/chats/{id}/rewind", post(rewind_chat))
        .route("/chats/{id}/status", get(chat_status))
        .route("/chats/{id}/thinking", get(chat_thinking))
        .route("/chats/{id}/model", put(set_chat_model))
        .route("/tools", get(list_tools))
        .route("/board", get(|State(app): AppState, Query(q): Query<std::collections::HashMap<String, String>>| async move {
            Json(app.board.view(q.get("known").and_then(|v| v.parse().ok()).unwrap_or(0)))
        }))
        .route("/thinking", get(thinking_view).put(set_thinking))
        .route("/tools/{name}", put(switch_tool))
        .route("/models", get(list_models))
        .route("/models/active", put(set_active).get(get_active))
        .merge(provider_api::routes())
        .merge(skill_api::routes())
        .merge(mcp_api::routes())
        .merge(crate::media::routes())
        .merge(crate::speech::routes())
        .merge(crate::cron_api::routes())
        .route("/config/user-timezone", get(|| async {
            Json(json!({"timezone": iana_time_zone::get_timezone().unwrap_or_else(|_| "UTC".into())}))
        }))
        .fallback(|| async { fail(StatusCode::NOT_FOUND, "Not available in the Rust version yet") });

    let index = ServeFile::new(console_dir.join("index.html"));
    let files = ServeDir::new(console_dir)
        .precompressed_br()
        .precompressed_gzip()
        .fallback(index);

    Router::new()
        .nest("/api", api)
        .fallback_service(files)
        .layer(middleware::from_fn(local_only))
        .layer(middleware::from_fn(check_for_update))
        .with_state(app)
}

/// Make the window ask for the page each time, so an update shows at once.
/// An unchanged file is answered with a short "not modified".
async fn check_for_update(request: Request, next: Next) -> Response {
    let mut reply = next.run(request).await;
    reply.headers_mut().entry(header::CACHE_CONTROL).or_insert(HeaderValue::from_static("no-cache"));
    reply
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_only_later_turns() {
        let message = |id: &str, role: &str| json!({"id": id, "role": role, "metadata": {"client_message_id": format!("c-{id}")}});
        let chat = [message("u1", "user"), message("a1", "assistant"), message("u2", "user"), message("a2", "assistant")];
        assert_eq!(turns_after(&chat, "u1").len(), 2);
        assert_eq!(turns_after(&chat, "c-u1")[0]["id"], "u2");
        assert!(turns_after(&chat, "a2").is_empty());
        assert!(turns_after(&chat, "unknown").is_empty());
    }
}

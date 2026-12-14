//! The MCP page: add, change and remove servers, and choose their tools.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Path, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, patch},
};
use serde_json::{Value, json};

use crate::{
    App,
    api::{AppState, fail},
};

const HIDDEN: &str = "********";
const FIELDS: [&str; 9] = ["name", "description", "enabled", "transport", "url", "command", "args", "cwd", "http_timeout"];

/// A server as the console sees it. Header and environment values are masked.
fn view(key: &str, server: &Value) -> Value {
    let masked = |name: &str| -> Value {
        let map: serde_json::Map<String, Value> = server[name].as_object().into_iter().flatten()
            .map(|(k, v)| (k.clone(), json!(if v == "" { "" } else { HIDDEN })))
            .collect();
        json!(map)
    };
    let text = |name: &str| server[name].as_str().unwrap_or_default();
    json!({
        "key": key, "name": text("name"), "description": text("description"),
        "enabled": server["enabled"] != false,
        "transport": server["transport"].as_str().unwrap_or("stdio"),
        "url": text("url"), "headers": masked("headers"), "command": text("command"),
        "args": server["args"].as_array().cloned().unwrap_or_default(), "env": masked("env"), "cwd": text("cwd"),
        "http_timeout": server["http_timeout"], "tools": server["tools"], "oauth_status": null,
        "access_summary": {"default_effect": "ask", "overrides_count": 0},
    })
}

/// Copy the form's fields onto a server, encrypting header and environment
/// values. A value still showing the mask keeps what was there.
fn apply(app: &App, server: &mut Value, body: &Value) -> Result<(), Response> {
    for field in FIELDS {
        if !body[field].is_null() {
            server[field] = body[field].clone();
        }
    }
    for name in ["headers", "env"] {
        let Some(given) = body[name].as_object() else { continue };
        let mut saved = serde_json::Map::new();
        for (key, value) in given {
            let value = value.as_str().unwrap_or_default();
            let stored = if value == HIDDEN {
                server[name][key].clone()
            } else {
                json!(app.providers.encrypt(value).map_err(|(status, detail)| fail(status, &detail))?)
            };
            saved.insert(key.clone(), stored);
        }
        server[name] = Value::Object(saved);
    }
    Ok(())
}

fn find(app: &App, key: &str) -> Result<Value, Response> {
    app.mcp.servers().remove(key).ok_or_else(|| fail(StatusCode::NOT_FOUND, "MCP server not found"))
}

fn store(app: &App, key: &str, server: Value) -> Result<Response, Response> {
    let shown = view(key, &server);
    app.mcp.save(key, Some(server)).map_err(|e| fail(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?;
    Ok(Json(shown).into_response())
}

async fn list(State(app): AppState) -> Json<Value> {
    Json(app.mcp.servers().iter().map(|(k, s)| view(k, s)).collect())
}

async fn one(State(app): AppState, Path(key): Path<String>) -> Result<Response, Response> {
    Ok(Json(view(&key, &find(&app, &key)?)).into_response())
}

async fn create(State(app): AppState, Json(body): Json<Value>) -> Result<Response, Response> {
    let key = body["client_key"].as_str().unwrap_or_default().trim().to_string();
    if key.is_empty() || app.mcp.servers().contains_key(&key) {
        return Err(fail(StatusCode::BAD_REQUEST, "A new, non-empty key is required"));
    }
    let mut server = json!({"enabled": true});
    apply(&app, &mut server, &body["client"])?;
    let mut response = store(&app, &key, server)?;
    *response.status_mut() = StatusCode::CREATED;
    Ok(response)
}

async fn update(State(app): AppState, Path(key): Path<String>, Json(body): Json<Value>) -> Result<Response, Response> {
    let mut server = find(&app, &key)?;
    apply(&app, &mut server, &body)?;
    store(&app, &key, server)
}

async fn toggle(State(app): AppState, Path(key): Path<String>) -> Result<Response, Response> {
    let mut server = find(&app, &key)?;
    server["enabled"] = json!(server["enabled"] == false);
    store(&app, &key, server)
}

async fn remove(State(app): AppState, Path(key): Path<String>) -> Result<Response, Response> {
    find(&app, &key)?;
    app.mcp.save(&key, None).map_err(|e| fail(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?;
    Ok(Json(json!({"message": format!("MCP client '{key}' deleted successfully")})).into_response())
}

async fn tool_list(app: &App, key: &str) -> Result<Response, Response> {
    let server = find(app, key)?;
    if server["enabled"] == false {
        return Err(fail(StatusCode::SERVICE_UNAVAILABLE, "Turn the server on to see its tools"));
    }
    let tools = app.mcp.tools(key, &server, &app.providers).await
        .map_err(|why| fail(StatusCode::BAD_GATEWAY, &why))?;
    let chosen = server["tools"].as_array();
    let tools: Vec<Value> = tools.iter().map(|tool| json!({
        "name": tool["name"], "description": tool["description"].as_str().unwrap_or_default(),
        "enabled": chosen.is_none_or(|list| list.contains(&tool["name"])),
        "input_schema": tool["inputSchema"],
    })).collect();
    Ok(Json(tools).into_response())
}

async fn tools(State(app): AppState, Path(key): Path<String>) -> Result<Response, Response> {
    tool_list(&app, &key).await
}

async fn choose_tools(State(app): AppState, Path(key): Path<String>, Json(body): Json<Value>) -> Result<Response, Response> {
    let mut server = find(&app, &key)?;
    server["tools"] = body["tools"].clone();
    store(&app, &key, server)?;
    tool_list(&app, &key).await
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/mcp", get(list).post(create))
        // QwenPaw ships MCP as a plugin; the page is read only unless it is "active".
        .route("/mcp-plugin", get(|| async {
            Json(json!({"id": "qwenpaw-mcp", "installed": true, "enabled": true, "available": true,
                        "status": "active", "diagnostics": []}))
        }))
        // The console unlocks the page's editing controls through a plugin script.
        .route("/frontend_plugin", get(|| async {
            Json(json!([{"id": "qwenpaw-mcp", "name": "MCP", "version": "1.0.0", "plugin_type": "general",
                         "enabled": true, "status": "active", "frontend_entry": "frontend/dist/index.js"},
                        {"id": "ultron-speech", "name": "Voice", "version": "1.0.0", "plugin_type": "general",
                         "enabled": true, "status": "active", "frontend_entry": "frontend/dist/index.js"}]))
        }))
        .route("/frontend_plugin/qwenpaw-mcp/files/frontend/dist/index.js", get(|| async {
            ([(header::CONTENT_TYPE, "text/javascript")], include_str!("../assets/mcp_page.js"))
        }))
        .route("/frontend_plugin/ultron-speech/files/frontend/dist/index.js", get(|| async {
            ([(header::CONTENT_TYPE, "text/javascript")], include_str!("../assets/speech.js"))
        }))
        .route("/mcp/access-principals", get(|| async { Json(json!([])) }))
        .route("/mcp/toggle/{key}", patch(toggle))
        .route("/mcp/tools/{key}", get(tools).put(choose_tools))
        // Every MCP call asks for approval, so there are no rules to edit yet.
        .route("/mcp/policy/{key}", get(|| async {
            Json(json!({"default_effect": "ask", "client_overrides": [], "tool_defaults": [], "tool_overrides": []}))
        }))
        .route("/mcp/{key}", get(one).put(update).delete(remove))
}

//! The model settings page: keys and addresses, custom providers, models,
//! connection tests and model discovery.

use std::{collections::HashMap, sync::Arc, time::Duration};

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, Query},
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{delete, get, post, put},
};
use serde_json::{Value, json};

use crate::{
    App,
    api::{AppState, fail},
    providers::{ModelSlot, Rejected},
};

type Reply = Result<Response, Response>;

fn refuse((status, detail): Rejected) -> Response {
    fail(status, &detail)
}

fn bad(detail: impl Into<String>) -> Rejected {
    (StatusCode::BAD_REQUEST, detail.into())
}

fn ok(value: Value) -> Reply {
    Ok(Json(value).into_response())
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn list_mut<'a>(provider: &'a mut Value, key: &str) -> &'a mut Vec<Value> {
    if !provider[key].is_array() {
        provider[key] = json!([]);
    }
    provider[key].as_array_mut().expect("just made an array")
}

fn find_model<'a>(provider: &'a Value, keys: &[&str], id: &str) -> Option<&'a Value> {
    keys.iter().filter_map(|key| provider[*key].as_array()).flatten().find(|m| m["id"] == id)
}

/// The fields the settings forms may change, applied to a provider.
fn apply(app: &App, provider: &mut Value, body: &Value) -> Result<(), Rejected> {
    let custom = provider["is_custom"] == true;
    if let Some(key) = body["api_key"].as_str().map(str::trim) {
        // The mask means "unchanged".
        if key != "******" {
            provider["api_key"] = json!(app.providers.encrypt(key)?);
        }
    }
    if let Some(url) = body["base_url"].as_str()
        && provider["freeze_url"] != true
    {
        provider["base_url"] = json!(url.trim());
    }
    if let Some(name) = body["name"].as_str().map(str::trim)
        && custom
        && !name.is_empty()
    {
        provider["name"] = json!(name);
    }
    if let Some(protocol) = body["chat_model"].as_str()
        && custom
    {
        provider["chat_model"] = json!(protocol);
    }
    for key in ["generate_kwargs", "custom_headers"] {
        if body[key].is_object() {
            provider[key] = body[key].clone();
        }
    }
    if let Some(enabled) = body["enabled"].as_bool() {
        provider["enabled"] = json!(enabled);
    }
    Ok(())
}

async fn configure(State(app): AppState, Path(id): Path<String>, Json(body): Json<Value>) -> Reply {
    app.providers.update(&id, |p| apply(&app, p, &body)).map_err(refuse)?;
    ok(app.providers.view(&id).map_err(refuse)?)
}

async fn create(State(app): AppState, Json(body): Json<Value>) -> Reply {
    let mut provider: Value =
        serde_json::from_str(include_str!("../assets/provider_template.json")).expect("valid provider template");
    provider["id"] = body["id"].clone();
    provider["name"] = body["name"].clone();
    provider["api_key_prefix"] = json!(body["api_key_prefix"].as_str().unwrap_or_default());
    provider["extra_models"] = body["models"].as_array().map_or_else(|| json!([]), |m| json!(m));
    let settings = json!({"api_key": body["api_key"], "base_url": body["default_base_url"],
        "chat_model": body["chat_model"]});
    apply(&app, &mut provider, &settings).map_err(refuse)?;
    let id = app.providers.create(provider).map_err(refuse)?;
    let view = app.providers.view(&id).map_err(refuse)?;
    Ok((StatusCode::CREATED, Json(view)).into_response())
}

async fn remove(State(app): AppState, Path(id): Path<String>) -> Reply {
    app.providers.delete(&id).map_err(refuse)?;
    ok(json!(app.providers.list()))
}

/// The saved provider with any values typed into the form but not yet saved.
fn draft(app: &App, id: &str, body: &[u8]) -> Result<Value, Rejected> {
    let mut provider = app.providers.stored(id)?.as_ref().clone();
    let typed: Value = serde_json::from_slice(body).unwrap_or_default();
    if let Some(key) = typed["api_key"].as_str().filter(|k| !k.is_empty() && *k != "******") {
        provider["api_key"] = json!(key);
    }
    for key in ["base_url", "chat_model"] {
        if typed[key].as_str().is_some_and(|v| !v.is_empty()) {
            provider[key] = typed[key].clone();
        }
    }
    if typed["custom_headers"].is_object() {
        provider["custom_headers"] = typed["custom_headers"].clone();
    }
    Ok(provider)
}

/// The provider's model list, or why it could not be had.
async fn fetch_models(app: &App, provider: &Value) -> Result<Vec<Value>, String> {
    let endpoint = app.providers.endpoint_of(provider).map_err(|e| e.to_string())?;
    let response = endpoint.models(&app.http).timeout(Duration::from_secs(30)).send().await
        .map_err(|e| format!("cannot reach {}: {}", endpoint.base, e.without_url()))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("the provider returned {status}"));
    }
    let body: Value = response.json().await.map_err(|_| "the reply was not a model list".to_string())?;
    Ok(endpoint.protocol.model_list(&body).ok_or("the reply was not a model list")?)
}

fn test_result(success: bool, message: String) -> Value {
    json!({"success": success, "message": message, "status": null, "http_status": null,
           "retryable": null, "checked_at": null, "verification": null})
}

async fn test(State(app): AppState, Path(id): Path<String>, body: Bytes) -> Reply {
    let provider = draft(&app, &id, &body).map_err(refuse)?;
    ok(match fetch_models(&app, &provider).await {
        Ok(_) => test_result(true, "Connection successful".into()),
        Err(e) => test_result(false, format!("Connection failed: {e}")),
    })
}

/// One very short request, so this can cost a few tokens.
async fn test_model(State(app): AppState, Path(id): Path<String>, Json(body): Json<Value>) -> Reply {
    app.providers.stored(&id).map_err(refuse)?;
    let slot = ModelSlot { provider_id: id, model: body["model_id"].as_str().unwrap_or_default().into() };
    let request = json!({"model": slot.model, "max_tokens": 16, "messages": [{"role": "user", "content": "Hi"}]});
    let outcome = match app.providers.endpoint_for(&slot) {
        Ok(endpoint) => match endpoint.chat(&app.http, request).timeout(Duration::from_secs(60)).send().await {
            Ok(response) if response.status().is_success() => Ok(()),
            Ok(response) => Err(format!("the provider returned {}", response.status())),
            Err(e) => Err(e.without_url().to_string()),
        },
        Err(e) => Err(e.to_string()),
    };
    let mut result = match &outcome {
        Ok(()) => test_result(true, "Model connection successful".into()),
        Err(e) => test_result(false, format!("Model connection failed: {e}")),
    };
    result["status"] = json!(if outcome.is_ok() { "available" } else { "unavailable" });
    result["checked_at"] = json!(now());
    result["verification"] = json!("live");
    ok(result)
}

/// A catalog entry for a model the provider reported.
fn discovered(listed: &Value) -> Option<Value> {
    let id = listed["id"].as_str()?;
    let mut model = json!({"id": id, "name": listed["name"].as_str().unwrap_or(id), "source": "discovered",
        "discovered_at": now(), "is_free": id.ends_with(":free") || id.ends_with("-free")});
    if let Some(window) = listed["context_length"].as_u64().filter(|n| *n >= 1000) {
        model["max_input_length"] = json!(window);
    }
    if let Some(limit) = listed["max_output_length"].as_u64().filter(|n| *n > 0) {
        model["max_output_length"] = json!(limit);
    }
    Some(model)
}

async fn discover(
    State(app): AppState,
    Path(id): Path<String>,
    Query(q): Query<HashMap<String, String>>,
    body: Bytes,
) -> Reply {
    let save = q.get("save").is_none_or(|v| v != "false");
    let provider = draft(&app, &id, &body).map_err(refuse)?;
    let typed: Value = serde_json::from_slice(&body).unwrap_or_default();
    if save && typed.is_object() {
        app.providers.update(&id, |p| apply(&app, p, &typed)).map_err(refuse)?;
    }
    let listed = match fetch_models(&app, &provider).await {
        Ok(listed) => listed,
        Err(e) => {
            return ok(json!({"success": false, "models": [], "message": e, "discovered_count": 0,
                "last_synced_at": null, "used_static_fallback": false, "error_kind": "request_failed"}));
        }
    };
    // Keep what is already known about a model that is listed again.
    let models: Vec<Value> = listed
        .iter()
        .filter_map(discovered)
        .map(|new| {
            let known = find_model(&provider, &["discovered_models"], new["id"].as_str().unwrap_or_default());
            known.cloned().unwrap_or(new)
        })
        .collect();
    let time = now();
    if save {
        app.providers.update(&id, |p| {
            p["discovered_models"] = json!(models);
            p["models_last_synced_at"] = json!(time);
            p["models_last_sync_error"] = json!("");
            Ok(())
        }).map_err(refuse)?;
    }
    ok(json!({"success": true, "discovered_count": models.len(), "models": models, "message": "",
        "last_synced_at": time, "used_static_fallback": false, "error_kind": null}))
}

/// One page of every model known for a provider.
async fn pool(State(app): AppState, Path(id): Path<String>, Query(q): Query<HashMap<String, String>>) -> Reply {
    let provider = app.providers.stored(&id).map_err(refuse)?;
    let text = |key: &str| q.get(key).map(String::as_str).unwrap_or_default();
    let number = |key: &str, default: usize| q.get(key).and_then(|v| v.parse().ok()).unwrap_or(default);

    let mut seen = std::collections::HashSet::new();
    let mut all: Vec<(bool, &Value)> = Vec::new();
    for (key, selected) in [("extra_models", true), ("models", true), ("discovered_models", false)] {
        for model in provider[key].as_array().into_iter().flatten() {
            if model["id"].as_str().is_some_and(|id| seen.insert(id)) {
                all.push((selected, model));
            }
        }
    }
    let selected_count = all.iter().filter(|(selected, _)| *selected).count();
    let candidate_count = all.len() - selected_count;
    let search = text("search").to_lowercase();
    all.retain(|(selected, model)| {
        let tab = match text("tab") {
            "selected" => *selected,
            "candidates" => !*selected,
            _ => true,
        };
        let found = search.is_empty()
            || ["id", "name"].iter().any(|k| model[*k].as_str().is_some_and(|v| v.to_lowercase().contains(&search)));
        let billing = match text("billing") {
            "free" => model["is_free"] == true,
            "paid" | "pro" => model["billing"] == text("billing"),
            "unknown" => model["billing"].as_str().is_none_or(|b| b == "unknown") && model["is_free"] != true,
            _ => true,
        };
        let has = |capability: &str| model[format!("supports_{capability}")] == true;
        let capability = match text("capability") {
            name @ ("image" | "audio" | "video" | "tool_calling") => has(name),
            _ => true,
        };
        tab && found && billing && capability
            && (text("multimodal") != "true" || has("multimodal"))
            && (text("tools") != "true" || has("tool_calling"))
    });
    let (offset, limit) = (number("offset", 0), number("limit", 30).clamp(1, 100));
    let total = all.len();
    let template: Value = serde_json::from_str(include_str!("../assets/model_template.json")).expect("valid model");
    let models: Vec<Value> = all.into_iter().skip(offset).take(limit)
        .map(|(_, model)| {
            let mut full = template.clone();
            for (key, value) in model.as_object().into_iter().flatten() {
                full[key] = value.clone();
            }
            full
        })
        .collect();
    ok(json!({"models": models, "total": total, "selected_count": selected_count,
        "candidate_count": candidate_count, "families": [], "offset": offset, "limit": limit}))
}

fn in_use(app: &App, provider_id: &str, model: &str) -> Result<(), Rejected> {
    match app.providers.active() {
        Some(slot) if slot.provider_id == provider_id && slot.model == model => {
            Err(bad("Choose another default model first"))
        }
        _ => Ok(()),
    }
}

/// Move a model into the list offered in chats.
fn select(provider: &mut Value, model: Value) {
    if find_model(provider, &["models", "extra_models"], model["id"].as_str().unwrap_or_default()).is_none() {
        let mut model = model;
        model["source"] = json!("user");
        list_mut(provider, "extra_models").push(model);
    }
}

/// Take a model out of chats, leaving it in the catalog.
fn deselect(provider: &mut Value, id: &str) {
    let Some(model) = find_model(provider, &["extra_models"], id).cloned() else { return };
    list_mut(provider, "extra_models").retain(|m| m["id"] != id);
    if find_model(provider, &["discovered_models"], id).is_none() {
        list_mut(provider, "discovered_models").push(model);
    }
}

async fn update_pool(
    State(app): AppState,
    Path((id, model)): Path<(String, String)>,
    Json(body): Json<Value>,
) -> Reply {
    app.providers.update(&id, |p| {
        let known = find_model(p, &["extra_models", "models", "discovered_models"], &model).cloned();
        let known = known.ok_or_else(|| bad(format!("Model '{model}' not found")))?;
        match body["selected"].as_bool() {
            Some(true) => select(p, known),
            Some(false) => {
                in_use(&app, &id, &model)?;
                deselect(p, &model);
            }
            None => {}
        }
        if body["seen"] == true {
            let seen = list_mut(p, "seen_model_ids");
            if !seen.iter().any(|v| v == model.as_str()) {
                seen.push(json!(model));
            }
        }
        Ok(())
    }).map_err(refuse)?;
    ok(app.providers.view(&id).map_err(refuse)?)
}

async fn select_all(State(app): AppState, Path(id): Path<String>, Json(body): Json<Value>) -> Reply {
    app.providers.update(&id, |p| {
        if body["selected"] == true {
            for model in p["discovered_models"].as_array().cloned().unwrap_or_default() {
                select(p, model);
            }
        } else {
            let chosen: Vec<String> = p["extra_models"].as_array().into_iter().flatten()
                .filter_map(|m| m["id"].as_str().map(String::from)).collect();
            for model in &chosen {
                in_use(&app, &id, model)?;
                deselect(p, model);
            }
        }
        Ok(())
    }).map_err(refuse)?;
    ok(app.providers.view(&id).map_err(refuse)?)
}

async fn add_model(State(app): AppState, Path(id): Path<String>, Json(mut body): Json<Value>) -> Reply {
    let model = body["id"].as_str().unwrap_or_default().trim().to_string();
    app.providers.update(&id, |p| {
        if model.is_empty() {
            return Err(bad("A model ID is required"));
        }
        if find_model(p, &["models", "extra_models"], &model).is_some() {
            return Err((StatusCode::CONFLICT, format!("Model '{model}' already exists")));
        }
        body["id"] = json!(model);
        let mut new = find_model(p, &["discovered_models"], &model).cloned().unwrap_or_else(|| json!({}));
        for (key, value) in body.as_object().into_iter().flatten() {
            if !value.is_null() {
                new[key] = value.clone();
            }
        }
        select(p, new);
        Ok(())
    }).map_err(refuse)?;
    let view = app.providers.view(&id).map_err(refuse)?;
    Ok((StatusCode::CREATED, Json(view)).into_response())
}

/// Only models added here or in QwenPaw can be removed, not built-in ones.
async fn remove_model(State(app): AppState, Path((id, model)): Path<(String, String)>) -> Reply {
    app.providers.update(&id, |p| {
        if find_model(p, &["extra_models"], &model).is_none() {
            return Err(bad(format!("Model '{model}' cannot be removed")));
        }
        in_use(&app, &id, &model)?;
        list_mut(p, "extra_models").retain(|m| m["id"] != model.as_str());
        Ok(())
    }).map_err(refuse)?;
    ok(app.providers.view(&id).map_err(refuse)?)
}

async fn configure_model(
    State(app): AppState,
    Path((id, model)): Path<(String, String)>,
    Json(body): Json<Value>,
) -> Reply {
    app.providers.update(&id, |p| {
        for key in ["extra_models", "models"] {
            let Some(entry) = p[key].as_array_mut().into_iter().flatten().find(|m| m["id"] == model.as_str()) else {
                continue;
            };
            for field in ["supports_image", "supports_video", "supports_audio", "supports_tool_calling",
                          "max_input_length", "generate_kwargs", "name"] {
                if !body[field].is_null() {
                    entry[field] = body[field].clone();
                }
            }
            if !body["max_input_length"].is_null() {
                entry["max_input_length_configured"] = json!(true);
                entry["effective_max_input_length"] = body["max_input_length"].clone();
            }
            return Ok(());
        }
        Err((StatusCode::NOT_FOUND, format!("Model '{model}' not found")))
    }).map_err(refuse)?;
    ok(app.providers.view(&id).map_err(refuse)?)
}

/// What is known about a model ID, including ones not added yet.
async fn model_info(State(app): AppState, Path(id): Path<String>, Query(q): Query<HashMap<String, String>>) -> Reply {
    let provider = app.providers.stored(&id).map_err(refuse)?;
    let model = q.get("model_id").map(String::as_str).unwrap_or_default();
    if let Some(info) = app.providers.model_info(&id, model) {
        return ok(info);
    }
    let mut info: Value =
        serde_json::from_str(include_str!("../assets/model_template.json")).expect("valid model template");
    info["id"] = json!(model);
    info["name"] = json!(model);
    for (key, value) in find_model(&provider, &["discovered_models"], model).and_then(Value::as_object).into_iter().flatten() {
        info[key] = value.clone();
    }
    ok(info)
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/models/custom-providers", post(create))
        .route("/models/custom-providers/{id}", delete(remove))
        .route("/models/model-templates", get(|| async { Json(json!([])) }))
        .route("/models/{id}/config", put(configure))
        .route("/models/{id}/test", post(test))
        .route("/models/{id}/discover", post(discover))
        .route("/models/{id}/pool", get(pool))
        .route("/models/{id}/pool/selection", put(select_all))
        .route("/models/{id}/model-info", get(model_info))
        .route("/models/{id}/models", post(add_model))
        .route("/models/{id}/models/test", post(test_model))
        .route("/models/{id}/models/{model}", delete(remove_model))
        .route("/models/{id}/models/{model}/pool", put(update_pool))
        .route("/models/{id}/models/{model}/config", put(configure_model))
}

//! The Skills page: list skills, read one, turn them on and off.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde_json::{Value, json};

use crate::{
    App,
    api::{AppState, fail},
    skills::Skill,
};

fn spec(skill: &Skill) -> Value {
    json!({"name": skill.name, "description": skill.description,
           "source": if skill.mine { "customized" } else { "builtin" },
           "enabled": skill.enabled, "channels": ["all"], "preload": false, "tags": []})
}

async fn list(State(app): AppState) -> Json<Value> {
    Json(app.skills.list().iter().map(spec).collect())
}

async fn detail(State(app): AppState, Path(name): Path<String>) -> Response {
    let Some(skill) = app.skills.list().into_iter().find(|s| s.name == name) else {
        return fail(StatusCode::NOT_FOUND, "Skill not found");
    };
    let mut body = spec(&skill);
    body["content"] = json!(std::fs::read_to_string(skill.folder.join("SKILL.md")).unwrap_or_default());
    body["config"] = json!({});
    Json(body).into_response()
}

fn set(app: &App, names: &[String], enabled: bool) -> Response {
    match app.skills.set(names, enabled) {
        Ok(()) => {
            let results: serde_json::Map<String, Value> =
                names.iter().map(|n| (n.clone(), json!({"success": true}))).collect();
            Json(json!({"success": true, "results": results})).into_response()
        }
        Err(e) => fail(StatusCode::NOT_FOUND, &e.to_string()),
    }
}

async fn enable(State(app): AppState, Path(name): Path<String>) -> Response {
    set(&app, &[name], true)
}

async fn disable(State(app): AppState, Path(name): Path<String>) -> Response {
    set(&app, &[name], false)
}

async fn enable_many(State(app): AppState, Json(names): Json<Vec<String>>) -> Response {
    set(&app, &names, true)
}

async fn disable_many(State(app): AppState, Json(names): Json<Vec<String>>) -> Response {
    set(&app, &names, false)
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/skills", get(list))
        .route("/skills/refresh", post(list))
        .route("/skills/pool", get(|| async { Json(json!([])) }))
        .route("/skills/workspaces", get(|| async { Json(json!([])) }))
        .route("/skills/batch-enable", post(enable_many))
        .route("/skills/batch-disable", post(disable_many))
        .route("/skills/{name}", get(detail))
        .route("/skills/{name}/enable", post(enable))
        .route("/skills/{name}/disable", post(disable))
}

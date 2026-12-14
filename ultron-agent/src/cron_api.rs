//! The Scheduled Tasks page.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::Path,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde_json::{Value, json};

use crate::{
    App,
    api::{AppState, fail},
    cron,
};

type Reply = Result<Response, Response>;

fn ok(value: Value) -> Reply {
    Ok(Json(value).into_response())
}

fn missing() -> Response {
    fail(StatusCode::NOT_FOUND, "job not found")
}

fn find(app: &App, id: &str) -> Result<Value, Response> {
    app.cron.job(id).ok_or_else(missing)
}

fn store(app: &App, id: &str, job: Value) -> Reply {
    let mut job = cron::prepare(job).map_err(|e| fail(StatusCode::UNPROCESSABLE_ENTITY, &e))?;
    job["id"] = json!(id);
    app.cron.put(id, job.clone()).map_err(|e| fail(StatusCode::INTERNAL_SERVER_ERROR, &e))?;
    ok(job)
}

async fn list(state: AppState) -> Reply {
    ok(json!(state.0.cron.jobs()))
}

async fn create(state: AppState, Json(job): Json<Value>) -> Reply {
    store(&state.0, &uuid::Uuid::new_v4().to_string(), job)
}

async fn one(state: AppState, Path(id): Path<String>) -> Reply {
    let job = find(&state.0, &id)?;
    let status = state.0.cron.state(&job);
    ok(json!({"spec": job, "state": status}))
}

async fn replace(state: AppState, Path(id): Path<String>, Json(job): Json<Value>) -> Reply {
    find(&state.0, &id)?;
    if job["id"].as_str().is_some_and(|given| !given.is_empty() && given != id) {
        return Err(fail(StatusCode::BAD_REQUEST, "job_id mismatch"));
    }
    store(&state.0, &id, job)
}

async fn remove(state: AppState, Path(id): Path<String>) -> Reply {
    find(&state.0, &id)?;
    state.0.cron.delete(&id).map_err(|e| fail(StatusCode::INTERNAL_SERVER_ERROR, &e))?;
    ok(json!({"deleted": true}))
}

fn enable(app: &App, id: &str, enabled: bool) -> Reply {
    let mut job = find(app, id)?;
    job["enabled"] = json!(enabled);
    store(app, id, job)?;
    ok(if enabled { json!({"resumed": true}) } else { json!({"paused": true}) })
}

async fn pause(state: AppState, Path(id): Path<String>) -> Reply {
    enable(&state.0, &id, false)
}

async fn resume(state: AppState, Path(id): Path<String>) -> Reply {
    enable(&state.0, &id, true)
}

async fn run_now(state: AppState, Path(id): Path<String>) -> Reply {
    let job = find(&state.0, &id)?;
    let job = cron::prepare(job).map_err(|e| fail(StatusCode::UNPROCESSABLE_ENTITY, &e))?;
    cron::run(state.0.clone(), job, "manual");
    ok(json!({"started": true}))
}

async fn job_state(state: AppState, Path(id): Path<String>) -> Reply {
    let job = find(&state.0, &id)?;
    ok(state.0.cron.state(&job))
}

async fn history(state: AppState, Path(id): Path<String>) -> Reply {
    find(&state.0, &id)?;
    ok(json!(state.0.cron.history(&id)))
}

/// Chats a task can be sent to.
async fn targets(state: AppState) -> Reply {
    let store = state.0.store.lock().unwrap();
    let mut seen = std::collections::HashSet::new();
    let items: Vec<Value> = store.chats.iter()
        .filter(|c| c.channel == "console" && c.source != "cron")
        .filter(|c| seen.insert((c.user_id.clone(), c.session_id.clone())))
        .map(|c| json!({"channel": c.channel, "user_id": c.user_id, "session_id": c.session_id}))
        .collect();
    ok(json!({"channels": ["console"], "items": items}))
}

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/cron/jobs", get(list).post(create))
        .route("/cron/jobs/{id}", get(one).put(replace).delete(remove))
        .route("/cron/jobs/{id}/pause", post(pause))
        .route("/cron/jobs/{id}/resume", post(resume))
        .route("/cron/jobs/{id}/run", post(run_now))
        .route("/cron/jobs/{id}/state", get(job_state))
        .route("/cron/jobs/{id}/history", get(history))
        .route("/cron/dispatch-targets", get(targets))
}

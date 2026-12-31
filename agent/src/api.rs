//! All data routes require a token. Only the optional static console is public.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post};
use serde::Serialize;
use serde_json::{Value, json};
use std::time::Duration;

use crate::config::Token;
use crate::docker::{Action, Container, Containers, Failure, Job};
use crate::history::{Columns, WINDOW_SECS};
use crate::sampler::{Metrics, Sample, unix_now};
use crate::storage::Storage;
use crate::traffic::Report;

#[derive(Clone)]
pub struct AppState {
    pub web: bool,
    pub workspace: Option<Arc<crate::library::Workspace>>,
    pub token: Arc<Token>,
    pub services: Arc<Value>,
    pub metrics: Arc<Mutex<Metrics>>,
    pub storage: Arc<Mutex<Storage>>,
    pub containers: Arc<Containers>,
}

#[derive(Serialize)]
struct Live {
    sample: Sample,
    info: Info,
}

#[derive(Serialize)]
struct Info {
    host: String,
    kernel: String,
    uptime: u64,
    load: [f64; 3],
    cores: usize,
    containers: Vec<Container>,
    #[serde(skip_serializing_if = "Option::is_none")]
    manage: Option<[&'static str; 1]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    web: Option<bool>,
}

pub fn router(state: AppState) -> Router {
    let mut routes = crate::workspace_api::routes()
        .route("/metrics/live", get(live))
        .route("/metrics/history", get(history))
        .route("/metrics/traffic", get(traffic))
        .route("/storage.json", get(storage))
        .route("/api/services", get(services));
    if state.containers.managed() {
        routes = routes.route("/api/containers/{id}/{action}", post(manage));
    }
    let web = state.web;
    let routes = routes
        .fallback(async || error(StatusCode::NOT_FOUND, "not found"))
        .method_not_allowed_fallback(async || {
            error(StatusCode::METHOD_NOT_ALLOWED, "method not allowed")
        })
        .layer(middleware::from_fn_with_state(state.clone(), guard))
        .with_state(state);
    // Only the opt-in static shell is public; it embeds no responses or credentials.
    if web { routes.merge(crate::web::routes()) } else { routes }
}

async fn guard(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let mut response = if authorized(request.headers(), &state.token) {
        next.run(request).await
    } else {
        let mut response = error(StatusCode::UNAUTHORIZED, "unauthorized");
        response.headers_mut().insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        response
    };
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn authorized(headers: &HeaderMap, token: &Token) -> bool {
    let mut values = headers.get_all(header::AUTHORIZATION).iter();
    let (Some(value), None) = (values.next(), values.next()) else {
        return false;
    };
    match value.as_bytes().split_at_checked(7) {
        Some((scheme, rest)) => scheme.eq_ignore_ascii_case(b"Bearer ") && token.matches(rest),
        None => false,
    }
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

async fn live(State(state): State<AppState>) -> Json<Live> {
    let containers = state.containers.snapshot();
    let (sample, info) = {
        let metrics = state.metrics.lock().unwrap();
        (metrics.sample.clone(), metrics.info.clone())
    };
    Json(Live {
        info: Info {
            host: info.host,
            kernel: info.kernel,
            uptime: info.uptime,
            load: info.load,
            cores: sample.cores.len(),
            containers,
            web: state.web.then_some(true),
            manage: state.containers.managed().then_some(["containers"]),
        },
        sample,
    })
}

async fn manage(
    State(state): State<AppState>,
    Path((id, verb)): Path<(String, String)>,
    body: axum::body::Bytes,
) -> Response {
    let action = match verb.as_str() {
        "start" => Action::Start,
        "stop" => Action::Stop,
        "restart" => Action::Restart,
        _ => return error(StatusCode::NOT_FOUND, "not found"),
    };
    if !body.is_empty() {
        return error(StatusCode::BAD_REQUEST, "expected an empty request");
    }
    match state.containers.launch(id, action) {
        Ok(job) => wait_for_action(job, Duration::from_secs(30)).await,
        Err(failure) => action_error(failure),
    }
}

async fn wait_for_action(job: Job, wait: Duration) -> Response {
    match tokio::time::timeout(wait, job).await {
        Err(_) => (StatusCode::ACCEPTED, Json(json!({"pending": true}))).into_response(),
        Ok(Ok(Ok(row))) => Json(json!({"container": row})).into_response(),
        Ok(Ok(Err(failure))) => action_error(failure),
        Ok(Err(_)) => action_error(Failure::Docker("action interrupted".into())),
    }
}

fn action_error(failure: Failure) -> Response {
    match failure {
        Failure::NotFound => error(StatusCode::NOT_FOUND, "not found"),
        Failure::Busy => error(StatusCode::CONFLICT, "another action is running"),
        Failure::AutoRemove => error(StatusCode::UNPROCESSABLE_ENTITY, "auto-remove container"),
        Failure::Docker(detail) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": "docker failed", "detail": detail})),
        )
            .into_response(),
    }
}

async fn history(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<Columns>, Response> {
    let range = parse_range(query.get("range").map(String::as_str)).ok_or_else(|| {
        error(StatusCode::BAD_REQUEST, "range must be a positive number of seconds")
    })?;
    let metrics = state.metrics.lock().unwrap();
    Ok(Json(metrics.history.columns(unix_now(), range, metrics.sample.mem_total)))
}

/// Defaults to one hour; longer ranges are shortened to one hour.
fn parse_range(raw: Option<&str>) -> Option<u64> {
    match raw {
        None => Some(WINDOW_SECS),
        Some(raw) => raw.parse().ok().filter(|r| *r > 0).map(|r: u64| r.min(WINDOW_SECS)),
    }
}

async fn traffic(State(state): State<AppState>) -> Json<Report> {
    Json(state.metrics.lock().unwrap().traffic.report())
}

async fn storage(State(state): State<AppState>) -> Json<Storage> {
    Json(state.storage.lock().unwrap().clone())
}

async fn services(State(state): State<AppState>) -> Json<Value> {
    Json(Value::clone(&state.services))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_rules() {
        assert_eq!(parse_range(None), Some(3600));
        assert_eq!(parse_range(Some("60")), Some(60));
        assert_eq!(parse_range(Some("86400")), Some(3600));
        for bad in ["", "0", "-5", "1.5", "abc", "99999999999999999999999"] {
            assert_eq!(parse_range(Some(bad)), None);
        }
    }

    #[tokio::test]
    async fn slow_actions_return_accepted_and_continue() {
        let (finish, waiting) = tokio::sync::oneshot::channel();
        let (done, completed) = tokio::sync::oneshot::channel();
        let job = tokio::spawn(async move {
            waiting.await.unwrap();
            done.send(()).unwrap();
            Ok(None)
        });
        let response = wait_for_action(job, Duration::from_millis(1)).await;
        assert_eq!(response.status(), StatusCode::ACCEPTED);
        let body = axum::body::to_bytes(response.into_body(), 100).await.unwrap();
        assert_eq!(body, r#"{"pending":true}"#);
        finish.send(()).unwrap();
        tokio::time::timeout(Duration::from_secs(1), completed).await.unwrap().unwrap();
    }
}

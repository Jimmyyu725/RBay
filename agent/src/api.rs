//! Read-only HTTP routes. Every response, including 404, requires the token.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::get;
use serde::Serialize;
use serde_json::{Value, json};

use crate::config::Token;
use crate::docker::Container;
use crate::history::{Columns, WINDOW_SECS};
use crate::sampler::{Metrics, Sample, unix_now};
use crate::storage::Storage;
use crate::traffic::Report;

#[derive(Clone)]
pub struct AppState {
    pub token: Arc<Token>,
    pub services: Arc<Value>,
    pub metrics: Arc<Mutex<Metrics>>,
    pub storage: Arc<Mutex<Storage>>,
    pub containers: Arc<Mutex<Vec<Container>>>,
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
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/metrics/live", get(live))
        .route("/metrics/history", get(history))
        .route("/metrics/traffic", get(traffic))
        .route("/storage.json", get(storage))
        .route("/api/services", get(services))
        .fallback(async || error(StatusCode::NOT_FOUND, "not found"))
        .method_not_allowed_fallback(async || {
            error(StatusCode::METHOD_NOT_ALLOWED, "method not allowed")
        })
        .layer(middleware::from_fn_with_state(state.clone(), guard))
        .with_state(state)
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
    let containers = state.containers.lock().unwrap().clone();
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
        },
        sample,
    })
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
}

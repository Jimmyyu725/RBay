//! Pool selection and authorization are resolved exactly once per request.
//! Member access is an allowlist: new routes are owner-only by default.
use crate::api::AppState;
use crate::library::{Failure, Result, Workspace};
use crate::site::{Access, Edit, Identity};
use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, Request, State},
    http::header,
    routing::get,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Clone)]
pub struct Selection(pub Option<Arc<Workspace>>);
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/session", get(session))
        .route("/api/admin/access", get(admin).post(edit))
        .layer(DefaultBodyLimit::max(8192))
}

pub fn identify(s: &AppState, req: &Request) -> Option<Identity> {
    let mut it = req.headers().get_all(header::AUTHORIZATION).iter();
    let (Some(value), None) = (it.next(), it.next()) else { return None };
    let (scheme, key) = value.as_bytes().split_at_checked(7)?;
    if !scheme.eq_ignore_ascii_case(b"Bearer ") {
        return None;
    }
    if s.token.matches(key) { Some(Identity::Owner) } else { s.site.as_ref()?.authenticate(key) }
}

pub fn authorize(s: &AppState, req: &mut Request, identity: Identity) -> Result<()> {
    let path = req.uri().path();
    let mut fields = req.headers().get_all("x-rbay-pool").iter();
    let key = fields.next().map(|v| v.to_str().map_err(|_| Failure::Invalid)).transpose()?;
    if fields.next().is_some() {
        return Err(Failure::Invalid);
    }
    let workspace = if let Some(id) = key {
        let rights = identity.access(id);
        if rights == Access::None {
            return Err(Failure::Forbidden);
        }
        let pool = s.site.as_ref().and_then(|site| site.pools.get(id)).ok_or(Failure::Missing)?;
        Some(pool.workspace.clone())
    } else {
        s.workspace.clone()
    };
    if !identity.owner() {
        let access = key.map(|id| identity.access(id)).unwrap_or(Access::None);
        let allowed = match (req.method().as_str(), path) {
            ("GET", "/api/session") => true,
            ("GET", "/api/files" | "/api/files/download" | "/api/files/trash") => {
                access != Access::None
            }
            (
                "POST",
                "/api/files/upload" | "/api/files/folder" | "/api/files/move" | "/api/files/trash"
                | "/api/files/restore",
            ) => access == Access::Write,
            _ => false,
        };
        if !allowed {
            return Err(Failure::Forbidden);
        }
    }
    if s.site.is_some()
        && key.is_none()
        && (path == "/api/files"
            || path.starts_with("/api/files/")
            || path == "/api/storage/policy")
    {
        return Err(Failure::Invalid);
    }
    req.extensions_mut().insert(identity);
    req.extensions_mut().insert(Selection(workspace));
    Ok(())
}

async fn session(
    State(s): State<AppState>,
    Extension(identity): Extension<Identity>,
) -> Result<Json<Value>> {
    let Some(site) = s.site else {
        return Ok(Json(
            json!({"version":env!("CARGO_PKG_VERSION"),"admin":true,"name":"admin","site":false,"pools":[]}),
        ));
    };
    tokio::task::spawn_blocking(move || site.session(&identity).map(Json))
        .await
        .map_err(|_| Failure::Io)?
}
async fn admin(State(s): State<AppState>) -> Result<Json<Value>> {
    let site = s.site.ok_or(Failure::Missing)?;
    tokio::task::spawn_blocking(move || site.admin().map(Json)).await.map_err(|_| Failure::Io)?
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    revision: u64,
    edit: Edit,
}
async fn edit(State(s): State<AppState>, Json(change): Json<Change>) -> Result<Json<Value>> {
    let site = s.site.ok_or(Failure::Missing)?;
    tokio::task::spawn_blocking(move || site.edit(change.revision, change.edit).map(Json))
        .await
        .map_err(|_| Failure::Io)?
}

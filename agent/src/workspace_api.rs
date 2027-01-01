//! All workspace routes are behind the same Bearer guard as /metrics/live.
use crate::site_api::Selection;
use crate::{
    api::AppState,
    library::{Failure, MAX_UPLOAD, Policy, Result},
};
use axum::{
    Extension, Json, Router,
    body::Body,
    extract::{DefaultBodyLimit, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use futures_util::{StreamExt, stream};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncWriteExt},
    time::timeout,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/storage", get(storage))
        .route("/api/storage/policy", put(policy))
        .route("/api/files", get(list))
        .route("/api/files/download", get(download))
        .route("/api/files/upload", post(upload))
        .route("/api/files/folder", post(folder))
        .route("/api/files/move", post(rename))
        .route("/api/files/trash", get(recycled).post(trash))
        .route("/api/files/restore", post(restore))
        .layer(DefaultBodyLimit::max(16 * 1024))
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        use Failure::*;
        let (code, message) = match self {
            Missing => (404, "missing"),
            Invalid => (400, "invalid_path_or_input"),
            Forbidden => (403, "access_denied"),
            Conflict => (409, "already_exists"),
            Busy => (409, "write_busy"),
            Stale => (409, "stale_revision"),
            NoSpace => (507, "reserved_space"),
            TooLarge => (413, "limit_exceeded"),
            Io => (500, "filesystem_error"),
        };
        (StatusCode::from_u16(code).unwrap(), Json(json!({"error":message}))).into_response()
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Location {
    path: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Move {
    from: String,
    to: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Restore {
    id: String,
}

async fn worker<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(f).await.map_err(|_| Failure::Io)?
}

async fn storage(
    State(s): State<AppState>,
    Extension(selection): Extension<Selection>,
) -> Result<Json<Value>> {
    let disks = s.storage.lock().unwrap().clone();
    worker(move || {
        let workspace = selection.0.map(|w| w.summary()).transpose()?;
        Ok(Json(json!({
            "checked": disks.checked,
            "root": disks.root,
            "volumes": disks.volumes,
            "workspace": workspace
        })))
    })
    .await
}
async fn policy(
    Extension(selection): Extension<Selection>,
    Json(policy): Json<Policy>,
) -> Result<Json<crate::library::Summary>> {
    let ws = selection.0.ok_or(Failure::Missing)?;
    worker(move || ws.set_policy(policy).map(Json)).await
}
async fn list(
    Extension(selection): Extension<Selection>,
    Query(loc): Query<Location>,
) -> Result<Json<Value>> {
    let ws = selection.0.ok_or(Failure::Missing)?;
    worker(move || Ok(Json(json!({"path":loc.path,"entries":ws.list(&loc.path)?})))).await
}
async fn folder(
    Extension(selection): Extension<Selection>,
    Json(loc): Json<Location>,
) -> Result<StatusCode> {
    let ws = selection.0.ok_or(Failure::Missing)?;
    worker(move || ws.mkdir(&loc.path)).await?;
    Ok(StatusCode::CREATED)
}
async fn rename(
    Extension(selection): Extension<Selection>,
    Json(paths): Json<Move>,
) -> Result<StatusCode> {
    let ws = selection.0.ok_or(Failure::Missing)?;
    worker(move || ws.rename(&paths.from, &paths.to)).await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn recycled(
    Extension(selection): Extension<Selection>,
) -> Result<Json<Vec<crate::library::Recycled>>> {
    let ws = selection.0.ok_or(Failure::Missing)?;
    worker(move || ws.recycled().map(Json)).await
}
async fn trash(
    Extension(selection): Extension<Selection>,
    Json(loc): Json<Location>,
) -> Result<Json<crate::library::Recycled>> {
    let ws = selection.0.ok_or(Failure::Missing)?;
    worker(move || ws.recycle(&loc.path).map(Json)).await
}
async fn restore(
    Extension(selection): Extension<Selection>,
    Json(item): Json<Restore>,
) -> Result<StatusCode> {
    let ws = selection.0.ok_or(Failure::Missing)?;
    worker(move || ws.restore(&item.id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn upload(
    Extension(selection): Extension<Selection>,
    Query(loc): Query<Location>,
    headers: HeaderMap,
    body: Body,
) -> Result<StatusCode> {
    let ws = selection.0.ok_or(Failure::Missing)?;
    let length = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|n| n.to_str().ok()?.parse::<u64>().ok())
        .ok_or(Failure::Invalid)?;
    if length > MAX_UPLOAD {
        return Err(Failure::TooLarge);
    }
    let target = ws.clone();
    let (pending, file) = worker(move || target.upload(&loc.path, length)).await?;
    let mut writer = File::from_std(file);
    let mut bytes = body.into_data_stream();
    let mut left = length;
    timeout(Duration::from_secs(1800), async {
        while let Some(next) =
            timeout(Duration::from_secs(30), bytes.next()).await.map_err(|_| Failure::Invalid)?
        {
            let chunk = next.map_err(|_| Failure::Invalid)?;
            left = left.checked_sub(chunk.len() as u64).ok_or(Failure::TooLarge)?;
            writer.write_all(&chunk).await?;
        }
        if left != 0 {
            return Err(Failure::Invalid);
        }
        writer.flush().await?;
        writer.sync_all().await?;
        Ok(())
    })
    .await
    .map_err(|_| Failure::Invalid)??;
    drop(writer);
    worker(move || pending.finish(&ws)).await?;
    Ok(StatusCode::CREATED)
}

async fn download(
    Extension(selection): Extension<Selection>,
    Query(loc): Query<Location>,
) -> Result<Response> {
    let ws = selection.0.ok_or(Failure::Missing)?;
    let (file, len) = worker(move || {
        let f = ws.download(&loc.path)?;
        let len = f.metadata()?.len();
        Ok((File::from_std(f), len))
    })
    .await?;
    let data = stream::try_unfold(file.take(len), |mut input| async move {
        let mut buf = vec![0; 64 * 1024];
        let read = input.read(&mut buf).await?;
        buf.truncate(read);
        Ok::<_, std::io::Error>((read != 0).then_some((buf, input)))
    });
    Ok(Response::builder()
        .status(200)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(header::CONTENT_LENGTH, len)
        .header(header::CONTENT_DISPOSITION, "attachment")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CONTENT_SECURITY_POLICY, "default-src 'none'; sandbox")
        .body(Body::from_stream(data))
        .unwrap())
}

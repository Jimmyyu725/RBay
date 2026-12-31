//! A fixed, self-contained shell. Never inject settings, token, or host data into HTML.
use axum::{
    Router,
    http::header,
    response::{IntoResponse, Redirect, Response},
    routing::get,
};
const POLICY: &str = "default-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'; connect-src 'self'; img-src 'self'; style-src 'self'; script-src 'self'";
fn asset(kind: &'static str, body: &'static str) -> Response {
    (
        [
            (header::CONTENT_TYPE, kind),
            (header::CACHE_CONTROL, "no-store"),
            (header::CONTENT_SECURITY_POLICY, POLICY),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::REFERRER_POLICY, "no-referrer"),
            (header::X_FRAME_OPTIONS, "DENY"),
        ],
        body,
    )
        .into_response()
}
pub fn routes() -> Router {
    Router::new()
        .route("/", get(|| async { Redirect::temporary("./console/") }))
        .route("/console", get(|| async { Redirect::temporary("./console/") }))
        .route(
            "/console/",
            get(|| async { asset("text/html; charset=utf-8", include_str!("../web/index.html")) }),
        )
        .route(
            "/console/ui.css",
            get(|| async { asset("text/css; charset=utf-8", include_str!("../web/ui.css")) }),
        )
        .route(
            "/console/ui.js",
            get(|| async { asset("text/javascript; charset=utf-8", include_str!("../web/ui.js")) }),
        )
        .route(
            "/console/device.svg",
            get(|| async { asset("image/svg+xml", include_str!("../../assets/device.svg")) }),
        )
        .route(
            "/console/mark.svg",
            get(|| async { asset("image/svg+xml", include_str!("../../assets/mark.svg")) }),
        )
        .route(
            "/console/locales.json",
            get(|| async {
                asset(
                    "application/json; charset=utf-8",
                    include_str!(concat!(env!("OUT_DIR"), "/locales.json")),
                )
            }),
        )
}

//! Streamable-HTTP transport (stateless JSON responses), bound to 127.0.0.1 only.
//! Requests with a foreign browser `Origin` are refused (DNS-rebinding protection).

use super::{handle_payload, Host};
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use serde_json::{json, Value};
use std::sync::Arc;
use tokio::sync::oneshot;

pub struct ServerHandle {
    pub port: u16,
    stop: Option<oneshot::Sender<()>>,
}

impl ServerHandle {
    pub fn stop(mut self) {
        if let Some(s) = self.stop.take() {
            let _ = s.send(());
        }
    }
}

type Shared = Arc<dyn Host>;

fn origin_allowed(headers: &HeaderMap) -> bool {
    match headers.get("origin").and_then(|v| v.to_str().ok()) {
        None => true,
        Some(o) => {
            let o = o.to_lowercase();
            ["http://127.0.0.1", "http://localhost", "https://127.0.0.1", "https://localhost", "tauri://localhost", "http://tauri.localhost"]
                .iter()
                .any(|p| o == *p || o.starts_with(&format!("{p}:")))
        }
    }
}

async fn post_mcp(State(host): State<Shared>, headers: HeaderMap, body: Bytes) -> Response {
    if !origin_allowed(&headers) {
        return (StatusCode::FORBIDDEN, "origin not allowed").into_response();
    }
    let payload: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => {
            let err = json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("parse error: {e}")}});
            return (StatusCode::BAD_REQUEST, axum::Json(err)).into_response();
        }
    };
    let client = headers.get("user-agent").and_then(|v| v.to_str().ok()).map(|s| s.chars().take(60).collect::<String>());
    let host2 = host.clone();
    // Tool calls do blocking filesystem/git work: keep them off the async workers.
    let result = tokio::task::spawn_blocking(move || handle_payload(host2.as_ref(), &payload, "http", client.as_deref())).await.ok().flatten();
    match result {
        Some(v) => axum::Json(v).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}

async fn get_mcp() -> Response {
    // No server-initiated stream: this server only answers requests.
    (StatusCode::METHOD_NOT_ALLOWED, [("allow", "POST")], "").into_response()
}

async fn health() -> impl IntoResponse {
    axum::Json(json!({"name": super::SERVER_NAME, "status": "ok", "mcp": "/mcp"}))
}

/// Bind and serve. Fails if the port is taken.
pub async fn start(host: Shared, port: u16) -> anyhow::Result<ServerHandle> {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await.map_err(|e| anyhow::anyhow!("port {port} is not available: {e}"))?;
    let port = listener.local_addr()?.port();
    let app = Router::new()
        .route("/mcp", post(post_mcp).get(get_mcp).delete(|| async { StatusCode::OK }))
        .route("/", get(health))
        .with_state(host);
    let (tx, rx) = oneshot::channel::<()>();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app)
            .with_graceful_shutdown(async move {
                let _ = rx.await;
            })
            .await;
    });
    Ok(ServerHandle { port, stop: Some(tx) })
}

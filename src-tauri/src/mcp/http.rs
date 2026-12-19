//! Streamable-HTTP transport (stateless JSON responses), bound to 127.0.0.1 only.
//! Requests with a foreign browser `Origin` are refused (DNS-rebinding protection), and every
//! request must carry the owner's access token (`Authorization: Bearer <token>`).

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

#[derive(Clone)]
struct Server {
    host: Shared,
    token: Arc<str>,
    /// Session id (`Mcp-Session-Id`, given at `initialize`) → what the client called itself, so
    /// that every later call can be put down to its agent in the log.
    sessions: Arc<std::sync::Mutex<Sessions>>,
}

/// The most sessions remembered; past it the one used longest ago is forgotten (its later calls
/// are then logged under its User-Agent).
const MAX_SESSIONS: usize = 256;

/// Session id → client name, with the time each was last used (a counter, not a clock). When the
/// table is full only the session used longest ago goes: clearing the whole table, as before, put
/// the calls of every agent still at work under its User-Agent at once.
#[derive(Default)]
struct Sessions {
    map: std::collections::HashMap<String, (String, u64)>,
    tick: u64,
}

impl Sessions {
    fn insert(&mut self, id: String, client: String) {
        if self.map.len() >= MAX_SESSIONS && !self.map.contains_key(&id) {
            if let Some(oldest) = self.map.iter().min_by_key(|(_, (_, used))| *used).map(|(k, _)| k.clone()) {
                self.map.remove(&oldest);
            }
        }
        self.tick += 1;
        self.map.insert(id, (client, self.tick));
    }

    fn get(&mut self, id: &str) -> Option<String> {
        self.tick += 1;
        let tick = self.tick;
        self.map.get_mut(id).map(|(client, used)| {
            *used = tick;
            client.clone()
        })
    }
}

fn new_session_id() -> String {
    let mut bytes = [0u8; 16];
    if getrandom::fill(&mut bytes).is_err() {
        // Without random bytes from the system the time still keeps sessions apart.
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        bytes.copy_from_slice(&t.to_le_bytes());
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// True when the request carries the access token. The comparison takes the same time for a
/// right and a wrong token of any length: both sides are hashed first and every byte is compared.
fn authorized(headers: &HeaderMap, token: &str) -> bool {
    use sha2::{Digest, Sha256};
    if token.is_empty() {
        return false;
    }
    let sent = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .map(|(_, t)| t.trim())
        .unwrap_or("");
    let a = Sha256::digest(sent.as_bytes());
    let b = Sha256::digest(token.as_bytes());
    a.iter().zip(b.iter()).fold(0u8, |diff, (x, y)| diff | (x ^ y)) == 0
}

fn unauthorized() -> Response {
    let err = json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32001, "message": "access token missing or wrong: send the header `Authorization: Bearer <token>` with the token shown on the Agents page of GH Finishline Tracker"}});
    (StatusCode::UNAUTHORIZED, [("www-authenticate", "Bearer")], axum::Json(err)).into_response()
}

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

async fn post_mcp(State(server): State<Server>, headers: HeaderMap, body: Bytes) -> Response {
    if !origin_allowed(&headers) {
        return (StatusCode::FORBIDDEN, "origin not allowed").into_response();
    }
    if !authorized(&headers, &server.token) {
        return unauthorized();
    }
    let host = server.host;
    let payload: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => {
            let err = json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("parse error: {e}")}});
            return (StatusCode::BAD_REQUEST, axum::Json(err)).into_response();
        }
    };
    let user_agent = headers.get("user-agent").and_then(|v| v.to_str().ok()).map(|s| s.chars().take(60).collect::<String>());
    // The agent is known by the `clientInfo` it sent at `initialize`; later calls carry the
    // session id given then. Without one, the User-Agent is all there is.
    let mut new_session = None;
    let client = match crate::agent_log::client_of_initialize(&payload) {
        Some(c) => {
            let id = new_session_id();
            server.sessions.lock().unwrap_or_else(|e| e.into_inner()).insert(id.clone(), c.clone());
            new_session = Some(id);
            Some(c)
        }
        None => headers
            .get("mcp-session-id")
            .and_then(|v| v.to_str().ok())
            .and_then(|id| server.sessions.lock().unwrap_or_else(|e| e.into_inner()).get(id))
            .or(user_agent),
    };
    let host2 = host.clone();
    // Tool calls do blocking filesystem/git work: keep them off the async workers.
    let transport = if headers.get(VIA_HEADER).and_then(|v| v.to_str().ok()) == Some("cli") { "cli-app" } else { "http" };
    let result = tokio::task::spawn_blocking(move || handle_payload(host2.as_ref(), &payload, transport, client.as_deref())).await.ok().flatten();
    let mut res = match result {
        Some(v) => axum::Json(v).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    };
    if let Some(id) = new_session.and_then(|id| axum::http::HeaderValue::from_str(&id).ok()) {
        res.headers_mut().insert("mcp-session-id", id);
    }
    res
}

async fn get_mcp() -> Response {
    // No server-initiated stream: this server only answers requests.
    (StatusCode::METHOD_NOT_ALLOWED, [("allow", "POST")], "").into_response()
}

/// Answered without the token: the command line asks it before it sends the token anywhere
/// (`cli::through_app`). `workspace` is a fingerprint of the open workspace (`workspace_fingerprint`),
/// not its path, so a program that is not ours learns nothing from it.
async fn health(State(server): State<Server>) -> impl IntoResponse {
    let workspace = server.host.context().ok().map(|c| workspace_fingerprint(&c.ws.root));
    axum::Json(json!({"name": super::SERVER_NAME, "status": "ok", "mcp": "/mcp", "workspace": workspace}))
}

/// The same workspace folder gives the same text in the app and in the command line.
pub fn workspace_fingerprint(root: &std::path::Path) -> String {
    use sha2::{Digest, Sha256};
    let key = crate::fsutil::display(root).to_lowercase();
    Sha256::digest(key.as_bytes()).iter().take(16).map(|b| format!("{b:02x}")).collect()
}

/// Header the command line sends when it runs a command through the program: the call is then
/// logged with the transport `cli-app`.
pub const VIA_HEADER: &str = "x-finishline-via";

/// Bind and serve. Fails if the port is taken. `token` is the access token every request must carry;
/// with an empty one the server refuses everything.
pub async fn start(host: Shared, port: u16, token: String) -> anyhow::Result<ServerHandle> {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await.map_err(|e| anyhow::anyhow!("port {port} is not available: {e}"))?;
    let port = listener.local_addr()?.port();
    let app = Router::new()
        .route("/mcp", post(post_mcp).get(get_mcp).delete(|| async { StatusCode::OK }))
        .route("/", get(health))
        .with_state(Server { host, token: token.into(), sessions: Default::default() });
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

#[cfg(test)]
mod tests {
    use super::*;

    struct NoHost;
    impl Host for NoHost {
        fn context(&self) -> anyhow::Result<super::super::tools::Ctx> {
            anyhow::bail!("no workspace in this test")
        }
        fn record(&self, _activity: super::super::Activity) {}
        fn workspace_changed(&self) {}
    }

    fn with_auth(value: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert("authorization", value.parse().unwrap());
        h
    }

    #[test]
    fn only_the_right_bearer_token_is_accepted() {
        assert!(authorized(&with_auth("Bearer secret-1"), "secret-1"));
        assert!(authorized(&with_auth("bearer secret-1"), "secret-1"));
        assert!(!authorized(&with_auth("Bearer secret-2"), "secret-1"));
        assert!(!authorized(&with_auth("Bearer secret-1x"), "secret-1"));
        assert!(!authorized(&with_auth("Bearer"), "secret-1"));
        assert!(!authorized(&with_auth("Basic secret-1"), "secret-1"));
        assert!(!authorized(&with_auth("secret-1"), "secret-1"));
        assert!(!authorized(&HeaderMap::new(), "secret-1"));
    }

    #[test]
    fn a_full_session_table_forgets_only_the_oldest() {
        let mut t = Sessions::default();
        for i in 0..MAX_SESSIONS {
            t.insert(format!("s{i}"), format!("agent-{i}"));
        }
        // The first session is still at work: it is used again and so is not the oldest any more.
        assert_eq!(t.get("s0").as_deref(), Some("agent-0"));
        for i in MAX_SESSIONS..MAX_SESSIONS + 10 {
            t.insert(format!("s{i}"), format!("agent-{i}"));
        }
        assert_eq!(t.map.len(), MAX_SESSIONS);
        assert_eq!(t.get("s0").as_deref(), Some("agent-0"));
        assert!(t.get("s1").is_none() && t.get("s10").is_none());
        assert_eq!(t.get("s11").as_deref(), Some("agent-11"));
        for i in MAX_SESSIONS..MAX_SESSIONS + 10 {
            assert_eq!(t.get(&format!("s{i}")), Some(format!("agent-{i}")));
        }
    }

    #[test]
    fn a_server_without_a_token_accepts_nothing() {
        assert!(!authorized(&with_auth("Bearer "), ""));
        assert!(!authorized(&HeaderMap::new(), ""));
    }

    /// Status of `POST /mcp` with the given `Authorization` header, over a real connection.
    fn post(port: u16, auth: Option<&str>) -> u16 {
        let mut req = ureq::post(&format!("http://127.0.0.1:{port}/mcp")).set("content-type", "application/json");
        if let Some(a) = auth {
            req = req.set("authorization", a);
        }
        match req.send_string(r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#) {
            Ok(r) => r.status(),
            Err(ureq::Error::Status(code, _)) => code,
            Err(e) => panic!("request failed: {e}"),
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn requests_without_the_token_are_refused() {
        let server = start(Arc::new(NoHost), 0, "right-token".into()).await.unwrap();
        let port = server.port;
        let (none, wrong, right) = tokio::task::spawn_blocking(move || (post(port, None), post(port, Some("Bearer wrong-token")), post(port, Some("Bearer right-token"))))
            .await
            .unwrap();
        server.stop();
        assert_eq!(none, 401);
        assert_eq!(wrong, 401);
        assert_eq!(right, 200);
    }
}

//! Model Context Protocol server (JSON-RPC 2.0).
//!
//! Two transports share one handler:
//! * Streamable HTTP on `http://127.0.0.1:<port>/mcp` while the app runs (the copyable address);
//! * STDIO via `finishline.exe --mcp-stdio`, which works without the app window.

pub mod http;
pub mod stdio;
pub mod tools;

use serde::Serialize;
use serde_json::{json, Value};

pub const SERVER_NAME: &str = "finishline";
const PROTOCOL_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "GH Finishline Tracker is the owner's local developer workspace: projects, tasks, subscriptions, docs and reports stored as Markdown files. \
Start with get_workspace_info (rules + readable repositories), then list_projects. \
Project repositories are READ-ONLY: inspect them only with the repository tools (status, commits, files, search, TODO markers); never try to modify them. \
Record your work with create_task / update_task / update_project (append_log) / create_report. \
In reports, separate confirmed findings (cite the files you read) from hypotheses and recommendations.";

/// Environment variable that switches MCP off for one run of the program: `FINISHLINE_MCP=off`.
/// For a second copy started next to the one agents work with (a test build, a recording): it
/// then opens no port and serves no STDIO client, whatever its settings say.
pub const SWITCH_ENV: &str = "FINISHLINE_MCP";

/// What the owner is told when MCP was switched off by `SWITCH_ENV`.
pub const SWITCHED_OFF: &str = "MCP is switched off for this run by the FINISHLINE_MCP environment variable. Start the program without it to use MCP.";

pub fn switched_off() -> bool {
    std::env::var(SWITCH_ENV).map(|v| is_off(&v)).unwrap_or(false)
}

fn is_off(value: &str) -> bool {
    matches!(value.trim().to_ascii_lowercase().as_str(), "off" | "0" | "false" | "no")
}

/// One tool call, shown live in the app's Agents screen.
#[derive(Debug, Clone, Serialize)]
pub struct Activity {
    pub time: String,
    pub tool: String,
    pub ok: bool,
    pub write: bool,
    pub summary: String,
    pub transport: String,
    pub client: Option<String>,
    /// The agent by name ("Claude", "Codex", …), see `agent_log::agent_name`.
    pub agent: String,
}

/// Where tool calls get their context and report what they did.
pub trait Host: Send + Sync {
    fn context(&self) -> anyhow::Result<tools::Ctx>;
    fn record(&self, activity: Activity);
    fn workspace_changed(&self);
}

fn rpc_error(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn summarize(args: &Value) -> String {
    let mut parts = Vec::new();
    if let Some(m) = args.as_object() {
        for k in ["id", "project", "title", "name", "query", "pattern", "path", "status", "priority"] {
            if let Some(v) = m.get(k).and_then(Value::as_str) {
                let short: String = v.chars().take(60).collect();
                parts.push(format!("{k}={short}"));
            }
        }
    }
    parts.join("  ")
}

/// Handle one JSON-RPC message. Returns `None` for notifications.
pub fn handle(host: &dyn Host, msg: &Value, transport: &str, client: Option<&str>) -> Option<Value> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or(json!({}));
    let Some(id) = id else {
        // Notifications (initialized, cancelled, …) need no answer.
        return None;
    };
    let result = match method {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or(PROTOCOL_VERSIONS[0]);
            let version = if PROTOCOL_VERSIONS.contains(&asked) { asked } else { PROTOCOL_VERSIONS[0] };
            json!({
                "protocolVersion": version,
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": SERVER_NAME, "title": "GH Finishline Tracker", "version": env!("CARGO_PKG_VERSION")},
                "instructions": INSTRUCTIONS,
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools::definitions()}),
        "resources/list" => json!({"resources": []}),
        "prompts/list" => json!({"prompts": []}),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("").to_string();
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            let write = tools::is_write(&name);
            // The claims an agent takes carry its name (`claim_task`).
            let ctx = host.context().map(|mut c| {
                c.agent = Some(crate::agent_log::agent_name(client));
                c
            });
            let outcome = match &ctx {
                Ok(ctx) => tools::call(ctx, &name, &args),
                Err(e) => Err(anyhow::anyhow!("{e}")),
            };
            let (ok, text, structured) = match outcome {
                Ok(v) => (true, serde_json::to_string_pretty(&v).unwrap_or_default(), Some(v)),
                Err(e) => (false, format!("Error: {e}"), None),
            };
            let agent = crate::agent_log::agent_name(client);
            // The day's log in the workspace: who called what, and what it changed.
            if let Ok(ctx) = &ctx {
                let (claim, label) = crate::agent_log::claim_of(&ctx.ws, &name, &args, structured.as_ref());
                let entry = crate::agent_log::Entry {
                    time: crate::fsutil::now_iso(),
                    agent: agent.clone(),
                    client: client.map(str::to_string),
                    transport: transport.to_string(),
                    tool: name.clone(),
                    ok,
                    write,
                    args: crate::agent_log::short_args(&args),
                    changes: match (&structured, ok && write) {
                        (Some(v), true) => crate::agent_log::describe(&name, &args, v),
                        _ => Vec::new(),
                    },
                    error: (!ok).then(|| text.trim_start_matches("Error: ").chars().take(500).collect()),
                    claim,
                    label,
                };
                if let Err(e) = crate::agent_log::append(&ctx.ws.root, &entry) {
                    eprintln!("[finishline-mcp] the agent log could not be written: {e}");
                }
            }
            host.record(Activity {
                time: crate::fsutil::now_iso(),
                tool: name.clone(),
                ok,
                write,
                summary: if ok { summarize(&args) } else { text.chars().take(200).collect() },
                transport: transport.to_string(),
                client: client.map(str::to_string),
                agent,
            });
            if ok && write {
                host.workspace_changed();
            }
            let mut res = json!({"content": [{"type": "text", "text": text}], "isError": !ok});
            if let Some(Value::Object(o)) = structured {
                res["structuredContent"] = Value::Object(o);
            }
            res
        }
        _ => return Some(rpc_error(&id, -32601, &format!("method not found: {method}"))),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

/// Handle a single message or a batch array.
pub fn handle_payload(host: &dyn Host, payload: &Value, transport: &str, client: Option<&str>) -> Option<Value> {
    match payload {
        Value::Array(items) => {
            let out: Vec<Value> = items.iter().filter_map(|m| handle(host, m, transport, client)).collect();
            (!out.is_empty()).then(|| Value::Array(out))
        }
        other => handle(host, other, transport, client),
    }
}

#[cfg(test)]
mod switch_tests {
    use super::is_off;

    #[test]
    fn only_a_clear_no_switches_mcp_off() {
        for v in ["off", "OFF", " 0 ", "false", "no"] {
            assert!(is_off(v), "{v}");
        }
        for v in ["", "on", "1", "true", "anything"] {
            assert!(!is_off(v), "{v}");
        }
    }
}

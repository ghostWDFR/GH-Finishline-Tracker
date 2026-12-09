//! STDIO transport: newline-delimited JSON-RPC on stdin/stdout. Logs go to stderr only.
//! Started with `finishline.exe --mcp-stdio [--workspace <path>]`; reads the same portable
//! settings as the app (workspace path + repositories approved for agent access).

use super::tools::Ctx;
use super::{handle_payload, Activity, Host};
use anyhow::Result;
use std::io::{BufRead, Write};

struct StdioHost {
    workspace_override: Option<String>,
}

impl Host for StdioHost {
    fn context(&self) -> Result<Ctx> {
        // Re-read settings every call so approvals made in the app apply immediately.
        crate::cli::context(self.workspace_override.as_deref())
    }
    fn record(&self, a: Activity) {
        eprintln!("[finishline-mcp] {} {} {}", a.tool, if a.ok { "ok" } else { "error" }, a.summary);
    }
    fn workspace_changed(&self) {}
}

pub fn run(workspace_override: Option<String>) -> Result<()> {
    if super::switched_off() {
        anyhow::bail!(super::SWITCHED_OFF);
    }
    let host = StdioHost { workspace_override };
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    eprintln!("[finishline-mcp] stdio server ready");
    // One client per STDIO server: the one that named itself at `initialize`.
    let mut client: Option<String> = None;
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<serde_json::Value>(&line) {
            Ok(v) => {
                if let Some(c) = crate::agent_log::client_of_initialize(&v) {
                    client = Some(c);
                }
                handle_payload(&host, &v, "stdio", client.as_deref())
            }
            Err(e) => Some(serde_json::json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("parse error: {e}")}})),
        };
        if let Some(r) = reply {
            let mut s = serde_json::to_string(&r)?;
            s.push('\n');
            stdout.write_all(s.as_bytes())?;
            stdout.flush()?;
        }
    }
    Ok(())
}

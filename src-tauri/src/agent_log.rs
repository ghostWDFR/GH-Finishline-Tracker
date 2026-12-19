//! Daily log of what agents did, kept in the workspace: `Logs/Agents/<YYYY-MM-DD>.jsonl`, one
//! JSON object per line and one file per day (local time). Every MCP tool call and every `--cli`
//! command is written there: which agent called it, which tool with which arguments, and for a
//! call that changes files, what changed in the workspace.
//!
//! The files are not records: the workspace scan reads only `.md` files, and the file watcher
//! ignores them. A line is added with one append of the whole line, never by rewriting the file,
//! so the lines already written are never touched and two processes (the app and a STDIO server)
//! can write to the same day.

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Folder of the logs, relative to the workspace root.
pub const DIR: &str = "Logs/Agents";

/// How many days the log overview lists.
const MAX_DAYS: usize = 120;
/// Longest text kept from one argument; the rest is cut off.
const MAX_ARG: usize = 300;

/// One tool call.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    /// Local time, `YYYY-MM-DDTHH:MM:SS`.
    pub time: String,
    /// The agent by name: "Claude", "Codex", "Cursor", … (see `agent_name`).
    pub agent: String,
    /// What the client called itself (`clientInfo` of MCP `initialize`, or its User-Agent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<String>,
    /// `http`, `stdio` or `cli`.
    pub transport: String,
    pub tool: String,
    pub ok: bool,
    /// The tool changes files of the workspace.
    pub write: bool,
    /// The arguments, long texts shortened.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub args: Map<String, Value>,
    /// What changed in the workspace, one line per change.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The claim key the call was made with (`claim_task`), so the calls of one piece of work can
    /// be followed, also when several subagents share one connection and one name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claim: Option<String>,
    /// The label given to that claim (e.g. `backend-1`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// The claim key and label of a call: the key it passed (or the one `claim_task` gave), and the
/// label of that claim as the task's file holds it. Both empty for a call without a claim.
pub fn claim_of(ws: &crate::workspace::Workspace, tool: &str, args: &Value, result: Option<&Value>) -> (Option<String>, Option<String>) {
    let text = |v: Option<&Value>| v.and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let gives = matches!(tool, "claim_task" | "next_task");
    let key = text(args.get("claim")).or_else(|| if gives { text(result.and_then(|r| r.get("claim"))) } else { None });
    let Some(key) = key else { return (None, None) };
    let label = if gives {
        text(args.get("label"))
    } else {
        None
    }
    .or_else(|| {
        let task = ws.find(args.get("id").or_else(|| result?.get("claimed"))?.as_str()?).ok()?;
        (task.str("claim") == Some(key.as_str())).then(|| task.str("claim_label").map(str::to_string)).flatten()
    });
    (Some(key), label)
}

/// One day in the overview.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Day {
    pub date: String,
    pub calls: usize,
    pub writes: usize,
    pub errors: usize,
    pub agents: Vec<String>,
}

/// The agent's name from what the client called itself. Unknown clients keep their own name.
pub fn agent_name(client: Option<&str>) -> String {
    let Some(raw) = client.map(str::trim).filter(|s| !s.is_empty()) else {
        return "Unknown agent".into();
    };
    let low = raw.to_lowercase();
    const KNOWN: &[(&str, &str)] = &[
        ("claude", "Claude"),
        ("codex", "Codex"),
        ("cursor", "Cursor"),
        ("gemini", "Gemini"),
        ("copilot", "GitHub Copilot"),
        ("windsurf", "Windsurf"),
        ("cline", "Cline"),
        ("roo", "Roo Code"),
        ("opencode", "OpenCode"),
        ("goose", "Goose"),
        ("zed", "Zed"),
        ("continue", "Continue"),
        ("visual studio code", "VS Code"),
        ("vscode", "VS Code"),
    ];
    for (needle, name) in KNOWN {
        if low.contains(needle) {
            return (*name).into();
        }
    }
    // "some-client 1.2.3" → "some-client".
    raw.split_whitespace().next().unwrap_or(raw).to_string()
}

/// What a client called itself in an MCP `initialize` message (a single message or a batch):
/// `clientInfo.name`, with its version when it gave one.
pub fn client_of_initialize(payload: &Value) -> Option<String> {
    let one = |m: &Value| -> Option<String> {
        if m.get("method").and_then(Value::as_str) != Some("initialize") {
            return None;
        }
        let info = m.get("params")?.get("clientInfo")?;
        let name = info.get("name").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())?;
        let name: String = name.chars().take(60).collect();
        Some(match info.get("version").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
            Some(v) => format!("{name} {}", v.chars().take(20).collect::<String>()),
            None => name,
        })
    };
    match payload {
        Value::Array(items) => items.iter().find_map(one),
        other => one(other),
    }
}

/// The arguments as they are written to the log: long texts are cut, the body of a record is
/// counted, not copied.
pub fn short_args(args: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    let Some(m) = args.as_object() else { return out };
    for (k, v) in m {
        let v = match v {
            Value::String(s) if k == "body" => Value::String(format!("({} characters)", s.chars().count())),
            Value::String(s) => Value::String(cut(s, MAX_ARG)),
            Value::Array(_) | Value::Object(_) => {
                let text = v.to_string();
                if text.chars().count() > MAX_ARG {
                    Value::String(cut(&text, MAX_ARG))
                } else {
                    v.clone()
                }
            }
            other => other.clone(),
        };
        out.insert(k.clone(), v);
    }
    out
}

fn cut(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max).collect::<String>())
    }
}

/// `task "Fix the build" (t-123), Projects/X/Tasks/Fix the build.md`
fn record(v: &Value) -> String {
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("");
    let mut out = format!("{} \"{}\" ({})", s("type"), s("title"), s("id"));
    if !s("path").is_empty() {
        out.push_str(&format!(", {}", s("path")));
    }
    out
}

/// What a successful call changed in the workspace, in words.
pub fn describe(tool: &str, args: &Value, result: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let arg = |k: &str| args.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    if let Some(r) = result.get("created") {
        out.push(format!("Created {}", record(r)));
    }
    if let Some(r) = result.get("updated") {
        let fields: Vec<String> = args
            .as_object()
            .map(|m| m.keys().filter(|k| !matches!(k.as_str(), "id" | "expected_version")).map(|k| if k == "body" { "text".to_string() } else { k.clone() }).collect())
            .unwrap_or_default();
        if fields.is_empty() {
            out.push(format!("Changed {}", record(r)));
        } else {
            out.push(format!("Changed {} of {}", fields.join(", "), record(r)));
        }
    }
    if let Some(r) = result.get("moved") {
        let to = r.get("project").and_then(Value::as_str).unwrap_or("global tasks");
        out.push(format!("Moved {} to {}", record(r), to));
    }
    if let Some(id) = result.get("claimed").and_then(Value::as_str) {
        let by = result.get("claimed_by").and_then(Value::as_str).unwrap_or("an agent");
        let until = result.get("claim_until").and_then(Value::as_str).unwrap_or("").replace('T', " ");
        out.push(format!("Claimed {id} for {by} until {until}"));
    }
    if let Some(id) = result.get("released").and_then(Value::as_str) {
        out.push(format!("Released {id}"));
    }
    if let Some(r) = result.get("archived") {
        out.push(format!("Archived {}", record(r)));
    }
    if let Some(r) = result.get("restored") {
        out.push(format!("Restored {}", record(r)));
    }
    if let Some(id) = result.get("deleted").and_then(Value::as_str) {
        let to = result.get("moved_to").and_then(Value::as_str).unwrap_or("Archive/Deleted");
        out.push(format!("Deleted {id} (the file was moved to {to})"));
        if let Some(n) = result.get("released_tasks").and_then(Value::as_array).map(Vec::len).filter(|n| *n > 0) {
            out.push(format!("{n} task(s) left the group and stay outside groups"));
        }
    }
    if let Some(id) = result.get("group_deleted").and_then(|g| g.get("id")).and_then(Value::as_str) {
        out.push(format!("Deleted the group {id}: its last open task left it"));
    }
    if tool == "move_task_group" {
        let n = result.get("moved_tasks").and_then(Value::as_u64).unwrap_or(0);
        out.push(format!("Moved group {} from {} to {} ({n} task(s))", arg("id"), arg("from"), arg("to")));
    }
    if let (Some(p), Some(repo)) = (result.get("project"), result.get("repository").and_then(Value::as_str)) {
        if tool == "rename_repository" {
            let name = result.get("name").and_then(Value::as_str).unwrap_or("");
            out.push(format!("Named repository {repo} \"{name}\" in {}", record(p)));
        } else {
            out.push(format!("Linked repository {repo} to {}", record(p)));
        }
    }
    if out.is_empty() {
        out.push(cut(&result.to_string(), MAX_ARG));
    }
    out
}

fn dir(root: &Path) -> PathBuf {
    root.join(DIR)
}

/// A date as a log file name, refused unless it is a real `YYYY-MM-DD` date.
fn day_file(root: &Path, date: &str) -> Result<PathBuf> {
    if date.len() != 10 || chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_err() {
        bail!("\"{date}\" is not a date; use YYYY-MM-DD");
    }
    Ok(dir(root).join(format!("{date}.jsonl")))
}

/// Adds one entry to the file of its day.
pub fn append(root: &Path, entry: &Entry) -> Result<()> {
    let date = entry.time.get(..10).unwrap_or("");
    let path = day_file(root, date)?;
    std::fs::create_dir_all(path.parent().unwrap_or(root))?;
    let mut line = serde_json::to_string(entry)?;
    line.push('\n');
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&path)?;
    f.write_all(line.as_bytes())?;
    Ok(())
}

/// The entries of one day, oldest first. A day without a file has none; a damaged line is skipped.
pub fn read_day(root: &Path, date: &str) -> Result<Vec<Entry>> {
    let path = day_file(root, date)?;
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    Ok(text.lines().filter(|l| !l.trim().is_empty()).filter_map(|l| serde_json::from_str(l).ok()).collect())
}

/// The days that have a log, newest first, with what happened on each.
pub fn days(root: &Path) -> Result<Vec<Day>> {
    let Ok(read) = std::fs::read_dir(dir(root)) else { return Ok(Vec::new()) };
    let mut dates: Vec<String> = read
        .flatten()
        .filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".jsonl")).map(str::to_string))
        .filter(|d| day_file(root, d).is_ok())
        .collect();
    dates.sort_unstable_by(|a, b| b.cmp(a));
    dates.truncate(MAX_DAYS);
    let mut out = Vec::new();
    for date in dates {
        let entries = read_day(root, &date)?;
        let mut agents: Vec<String> = Vec::new();
        for e in &entries {
            if !agents.contains(&e.agent) {
                agents.push(e.agent.clone());
            }
        }
        out.push(Day {
            calls: entries.len(),
            writes: entries.iter().filter(|e| e.write && e.ok).count(),
            errors: entries.iter().filter(|e| !e.ok).count(),
            agents,
            date,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn entry(time: &str, agent: &str, tool: &str, ok: bool, write: bool) -> Entry {
        Entry { time: time.into(), agent: agent.into(), client: None, transport: "http".into(), tool: tool.into(), ok, write, args: Map::new(), changes: Vec::new(), error: None, claim: None, label: None }
    }

    #[test]
    fn calls_with_a_claim_carry_its_key_and_label() {
        let d = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let ws = crate::workspace::Workspace::open(d.path()).unwrap();
        ws.initialize("T").unwrap();
        let id = ws.create("task", serde_json::json!({"title": "Work"}).as_object().unwrap().clone(), "").unwrap().id;
        let c = ws.claim_task(&id, "Claude", Some("backend-1"), None).unwrap();
        let given = serde_json::json!({"claim": c.key});
        assert_eq!(claim_of(&ws, "claim_task", &serde_json::json!({"id": id, "label": "backend-1"}), Some(&given)), (Some(c.key.clone()), Some("backend-1".into())));
        assert_eq!(claim_of(&ws, "update_task", &serde_json::json!({"id": id, "claim": c.key}), None), (Some(c.key.clone()), Some("backend-1".into())));
        assert_eq!(claim_of(&ws, "update_task", &serde_json::json!({"id": id, "claim": "c-other"}), None), (Some("c-other".into()), None));
        assert_eq!(claim_of(&ws, "update_task", &serde_json::json!({"id": id}), None), (None, None));
    }

    #[test]
    fn agents_are_named() {
        assert_eq!(agent_name(Some("claude-code 2.1.0")), "Claude");
        assert_eq!(agent_name(Some("codex-mcp-client 0.40")), "Codex");
        assert_eq!(agent_name(Some("cursor-vscode")), "Cursor");
        assert_eq!(agent_name(Some("Visual Studio Code 1.99")), "VS Code");
        assert_eq!(agent_name(Some("my-bot 1.0")), "my-bot");
        assert_eq!(agent_name(None), "Unknown agent");
        assert_eq!(agent_name(Some("  ")), "Unknown agent");
    }

    #[test]
    fn the_client_comes_from_initialize() {
        let init = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"clientInfo": {"name": "claude-code", "version": "2.1.0"}}});
        assert_eq!(client_of_initialize(&init).as_deref(), Some("claude-code 2.1.0"));
        assert_eq!(client_of_initialize(&json!([{"method": "ping"}, init])).as_deref(), Some("claude-code 2.1.0"));
        assert_eq!(client_of_initialize(&json!({"method": "tools/call", "params": {}})), None);
    }

    #[test]
    fn long_arguments_are_shortened() {
        let a = short_args(&json!({"title": "x".repeat(400), "body": "hello", "limit": 3}));
        assert_eq!(a["title"].as_str().unwrap().chars().count(), MAX_ARG + 1);
        assert_eq!(a["body"], "(5 characters)");
        assert_eq!(a["limit"], 3);
    }

    #[test]
    fn changes_are_described() {
        let r = json!({"id": "t-1", "type": "task", "title": "Fix it", "path": "Tasks/Global/Fix it.md"});
        let c = describe("create_task", &json!({"title": "Fix it"}), &json!({"created": r}));
        assert_eq!(c, ["Created task \"Fix it\" (t-1), Tasks/Global/Fix it.md"]);
        let c = describe("update_task", &json!({"id": "t-1", "status": "done", "body": "x"}), &json!({"updated": r}));
        assert_eq!(c, ["Changed status, text of task \"Fix it\" (t-1), Tasks/Global/Fix it.md"]);
        let c = describe("delete_task_group", &json!({"id": "g-1"}), &json!({"deleted": "g-1", "moved_to": "Archive/Deleted/g.md", "released_tasks": ["t-1"]}));
        assert_eq!(c.len(), 2);
    }

    #[test]
    fn days_are_written_and_read_back() {
        let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let root = tmp.path();
        append(root, &entry("2026-12-08T10:00:00", "Claude", "list_tasks", true, false)).unwrap();
        append(root, &entry("2026-12-09T09:00:00", "Claude", "create_task", true, true)).unwrap();
        append(root, &entry("2026-12-09T09:01:00", "Codex", "update_task", false, true)).unwrap();
        let day = read_day(root, "2026-12-09").unwrap();
        assert_eq!(day.len(), 2);
        assert_eq!(day[0].tool, "create_task");
        let all = days(root).unwrap();
        assert_eq!(all.iter().map(|d| d.date.as_str()).collect::<Vec<_>>(), ["2026-12-09", "2026-12-08"]);
        assert_eq!((all[0].calls, all[0].writes, all[0].errors), (2, 1, 1));
        assert_eq!(all[0].agents, ["Claude", "Codex"]);
        assert!(read_day(root, "2026-12-07").unwrap().is_empty());
    }

    #[test]
    fn only_dates_name_a_log_file() {
        let root = Path::new(".");
        assert!(read_day(root, "../secrets").is_err());
        assert!(read_day(root, "2026-13-40").is_err());
    }
}

//! Command-line mode: `<exe> --cli <command> [options]`.
//!
//! Every MCP tool is a command with the same name, the same options and the same result, so
//! scripts and pipelines can use the workspace without an MCP client:
//!
//! ```text
//! finishline --cli create_task --title "Fix export" --project my-game --priority high
//! finishline --cli list_tasks --status todo
//! finishline --cli help create_task
//! ```
//!
//! Nothing is implemented here twice: commands are looked up in `mcp::tools::definitions()` and
//! run through `mcp::tools::call`, so a new tool is a new command automatically. The result is
//! printed as JSON on stdout; an error goes to stderr as `{"error": "..."}` with exit code 1
//! (2 for a mistake in the command line itself).

use crate::mcp::tools::{self, norm_repo, Ctx};
use crate::settings;
use crate::workspace::Workspace;
use anyhow::{anyhow, Result};
use serde_json::{json, Map, Value};
use std::io::Read;
use std::sync::Arc;

/// Workspace and repository approvals from the portable settings next to the executable —
/// the same ones the app uses. `workspace_override` replaces the last opened workspace.
pub fn context(workspace_override: Option<&str>) -> Result<Ctx> {
    let s = settings::load();
    let path = workspace_override
        .map(str::to_string)
        .or(s.workspace.clone())
        .ok_or_else(|| anyhow!("no workspace configured: pass --workspace <folder>, or open the app once and choose a workspace folder"))?;
    let ws = Workspace::open(std::path::Path::new(&path))?;
    Ok(Ctx { ws: Arc::new(ws), approved_repos: s.approved_repos.iter().map(|r| norm_repo(r)).collect() })
}

/// A mistake in the command line (exit code 2), as opposed to a failed command (exit code 1).
#[derive(Debug)]
struct Usage(String);

impl std::fmt::Display for Usage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Usage {}

fn usage<T>(msg: impl Into<String>) -> Result<T> {
    Err(Usage(msg.into()).into())
}

fn find_tool(name: &str) -> Result<Value> {
    let wanted = name.replace('-', "_").to_lowercase();
    let defs = tools::definitions();
    if let Some(d) = defs.iter().find(|d| d["name"] == wanted.as_str()) {
        return Ok(d.clone());
    }
    let close: Vec<&str> = defs
        .iter()
        .filter_map(|d| d["name"].as_str())
        .filter(|n| n.contains(wanted.as_str()) || wanted.split('_').filter(|w| w.len() > 2).any(|w| n.contains(w)))
        .take(8)
        .collect();
    let hint = if close.is_empty() { String::new() } else { format!(" Did you mean: {}?", close.join(", ")) };
    usage(format!("unknown command `{name}`.{hint} Run `--cli help` to see all commands."))
}

fn props(def: &Value) -> Map<String, Value> {
    def["inputSchema"]["properties"].as_object().cloned().unwrap_or_default()
}

fn required(def: &Value) -> Vec<String> {
    def["inputSchema"]["required"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

/// Turn one option's text into the JSON value its tool expects.
fn typed(key: &str, schema: &Value, text: &str) -> Result<Value> {
    // `null` removes a field on update tools.
    if text == "null" {
        return Ok(Value::Null);
    }
    match schema["type"].as_str().unwrap_or("string") {
        "number" | "integer" => text
            .trim()
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .and_then(|n| if n.fract() == 0.0 && n.abs() < 9e15 { Some(json!(n as i64)) } else { serde_json::Number::from_f64(n).map(Value::Number) })
            .ok_or_else(|| Usage(format!("--{key} must be a number, got `{text}`")).into()),
        "boolean" => match text.trim().to_lowercase().as_str() {
            "true" | "yes" | "1" => Ok(json!(true)),
            "false" | "no" | "0" => Ok(json!(false)),
            _ => usage(format!("--{key} must be true or false, got `{text}`")),
        },
        "array" => {
            let t = text.trim();
            if t.starts_with('[') {
                serde_json::from_str(t).map_err(|e| Usage(format!("--{key} is not a valid JSON list: {e}")).into())
            } else {
                Ok(Value::Array(t.split(',').map(str::trim).filter(|s| !s.is_empty()).map(|s| json!(s)).collect()))
            }
        }
        "object" => serde_json::from_str(text.trim()).map_err(|e| Usage(format!("--{key} is not valid JSON: {e}")).into()),
        _ => Ok(json!(text)),
    }
}

/// The value of an option: after `=`, or the next token.
fn take(tokens: &[String], i: &mut usize, inline: &Option<String>, raw_key: &str, what: &str) -> Result<String> {
    if let Some(v) = inline {
        return Ok(v.clone());
    }
    let v = tokens.get(*i).cloned().ok_or_else(|| Usage(format!("--{raw_key} needs {what}")))?;
    *i += 1;
    Ok(v)
}

/// Build a tool's arguments from command-line tokens.
///
/// `--key value` or `--key=value` (dashes and underscores in keys are the same); a boolean
/// option may stand alone; values without a `--key` fill the required options in order;
/// `--json <object|->` supplies arguments as JSON (`-` reads stdin) and `--body-file <path>`
/// reads the Markdown body from a file. Explicit options win over `--json`.
fn build_args(def: &Value, tokens: &[String]) -> Result<Value> {
    let name = def["name"].as_str().unwrap_or("");
    let props = props(def);
    let required = required(def);
    let mut base = Map::new();
    let mut out = Map::new();
    let mut positional: Vec<String> = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let tok = &tokens[i];
        i += 1;
        let Some(flag) = tok.strip_prefix("--") else {
            positional.push(tok.clone());
            continue;
        };
        let (raw_key, inline) = match flag.split_once('=') {
            Some((k, v)) => (k, Some(v.to_string())),
            None => (flag, None),
        };
        let key = raw_key.replace('-', "_");
        match key.as_str() {
            "json" => {
                let mut text = take(tokens, &mut i, &inline, raw_key, "a JSON object, or - to read it from standard input")?;
                if text == "-" {
                    text.clear();
                    std::io::stdin().read_to_string(&mut text)?;
                }
                match serde_json::from_str::<Value>(&text) {
                    Ok(Value::Object(m)) => base.extend(m),
                    Ok(_) => return usage("--json must be a JSON object, e.g. {\"title\": \"...\"}"),
                    Err(e) => return usage(format!("--json is not valid JSON: {e}")),
                }
            }
            "body_file" => {
                let path = take(tokens, &mut i, &inline, raw_key, "a file path")?;
                let text = std::fs::read_to_string(&path).map_err(|e| Usage(format!("cannot read --body-file `{path}`: {e}")))?;
                out.insert("body".into(), json!(text));
            }
            _ => {
                let Some(schema) = props.get(&key) else {
                    let known: Vec<String> = props.keys().map(|k| format!("--{k}")).collect();
                    return usage(format!(
                        "`{name}` has no option --{raw_key}. Options: {}. Other fields can be passed with --json.",
                        if known.is_empty() { "none".to_string() } else { known.join(", ") }
                    ));
                };
                let is_bool = schema["type"] == "boolean";
                let next_is_value = tokens.get(i).map(|t| !t.starts_with("--")).unwrap_or(false);
                let value = if is_bool && inline.is_none() && !next_is_value { json!(true) } else { typed(&key, schema, &take(tokens, &mut i, &inline, raw_key, "a value")?)? };
                out.insert(key, value);
            }
        }
    }
    // Bare values fill the required options that were not named, in their declared order
    // (they are explicit, so they also win over --json).
    let unnamed: Vec<String> = required.iter().filter(|k| !out.contains_key(*k)).cloned().collect();
    let mut free = unnamed.iter();
    for value in positional {
        let Some(key) = free.next() else {
            return usage(format!("unexpected value `{value}`. Name it with an option, e.g. --title \"{value}\"."));
        };
        out.insert(key.clone(), typed(key, &props[key], &value)?);
    }
    base.extend(out);
    if let Some(missing) = required.iter().find(|k| !base.contains_key(*k)) {
        let what = props.get(missing).and_then(|p| p["description"].as_str()).unwrap_or("");
        return usage(format!("`{name}` needs --{missing}{}", if what.is_empty() { String::new() } else { format!(" ({what})") }));
    }
    Ok(Value::Object(base))
}

fn help_all() -> String {
    let mut s = String::from(
        "GH Finishline Tracker — command line\n\n\
         Usage:  <exe> --cli <command> [options] [--workspace <folder>] [--compact]\n\
         \x20       <exe> --cli help <command>     options of one command\n\
         \x20       <exe> --cli list               all commands as JSON\n\n\
         Options are written --name value. Values without a name fill the required options in\n\
         order. --json '{...}' passes options as JSON (--json - reads standard input);\n\
         --body-file <path> reads the Markdown body from a file; the value null removes a field.\n\
         The result is JSON on standard output. Exit code: 0 ok, 1 the command failed, 2 the\n\
         command line is wrong. Without --workspace the last workspace opened in the app is used.\n\n\
         Commands (* changes files):\n",
    );
    for d in tools::definitions() {
        let name = d["name"].as_str().unwrap_or("");
        let mark = if tools::is_write(name) { "*" } else { " " };
        s.push_str(&format!("  {mark} {name:<28} {}\n", d["title"].as_str().unwrap_or("")));
    }
    s
}

fn help_tool(def: &Value) -> String {
    let name = def["name"].as_str().unwrap_or("");
    let required = required(def);
    let mut s = format!("{name} — {}\n\n{}\n", def["title"].as_str().unwrap_or(""), def["description"].as_str().unwrap_or(""));
    let props = props(def);
    if props.is_empty() {
        s.push_str("\nNo options.\n");
        return s;
    }
    s.push_str("\nOptions:\n");
    // Required options first, in the order bare values fill them.
    let mut keys: Vec<&String> = required.iter().filter(|k| props.contains_key(*k)).collect();
    keys.extend(props.keys().filter(|k| !required.contains(k)));
    for k in keys {
        let p = &props[k];
        let mut kind = p["type"].as_str().unwrap_or("string").to_string();
        if let Some(values) = p["enum"].as_array() {
            kind = values.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" | ");
        } else if kind == "array" {
            kind = "list: a,b,c".into();
        }
        let req = if required.contains(k) { "  (required)" } else { "" };
        s.push_str(&format!("  --{k} <{kind}>{req}\n"));
        if let Some(d) = p["description"].as_str().filter(|d| !d.is_empty()) {
            s.push_str(&format!("      {d}\n"));
        }
    }
    s
}

/// What a command line produced: text for humans (help) or a JSON result.
enum Output {
    Text(String),
    Json(Value),
}

/// Run one command line (the tokens after `--cli`, with global options already removed).
fn execute(tokens: &[String], workspace: Option<&str>) -> Result<Output> {
    let Some(command) = tokens.first().map(|c| c.to_lowercase()) else {
        return Ok(Output::Text(help_all()));
    };
    match command.as_str() {
        "help" | "--help" | "-h" => match tokens.get(1) {
            Some(tool) => Ok(Output::Text(help_tool(&find_tool(tool)?))),
            None => Ok(Output::Text(help_all())),
        },
        "list" | "tools" => Ok(Output::Json(Value::Array(
            tools::definitions()
                .iter()
                .map(|d| {
                    let name = d["name"].as_str().unwrap_or("");
                    json!({"command": name, "title": d["title"], "description": d["description"], "changes_files": tools::is_write(name), "options": d["inputSchema"]["properties"], "required": d["inputSchema"]["required"]})
                })
                .collect(),
        ))),
        _ => {
            let def = find_tool(&command)?;
            if tokens[1..].iter().any(|t| t == "--help" || t == "-h") {
                return Ok(Output::Text(help_tool(&def)));
            }
            let args = build_args(&def, &tokens[1..])?;
            let ctx = context(workspace)?;
            let name = def["name"].as_str().unwrap_or("");
            let outcome = tools::call(&ctx, name, &args);
            log_call(&ctx, name, &args, &outcome);
            Ok(Output::Json(outcome?))
        }
    }
}

/// Entry point. `args` are the tokens after `--cli`. Returns the process exit code.
/// Who runs the command: `FINISHLINE_AGENT` when it is set, else an agent recognised by the
/// variables it sets for the commands it runs; `None` for a person at a terminal.
fn cli_client() -> Option<String> {
    if let Some(v) = std::env::var("FINISHLINE_AGENT").ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()) {
        return Some(v);
    }
    if std::env::var_os("CLAUDECODE").is_some() {
        return Some("claude-code".into());
    }
    if std::env::vars_os().any(|(k, _)| k.to_string_lossy().starts_with("CODEX_")) {
        return Some("codex".into());
    }
    None
}

/// A command is written to the day's agent log like an MCP call (`agent_log.rs`).
fn log_call(ctx: &tools::Ctx, name: &str, args: &Value, outcome: &Result<Value>) {
    let client = cli_client();
    let write = tools::is_write(name);
    let entry = crate::agent_log::Entry {
        time: crate::fsutil::now_iso(),
        agent: if client.is_some() { crate::agent_log::agent_name(client.as_deref()) } else { "Command line".into() },
        client,
        transport: "cli".into(),
        tool: name.to_string(),
        ok: outcome.is_ok(),
        write,
        args: crate::agent_log::short_args(args),
        changes: match outcome {
            Ok(v) if write => crate::agent_log::describe(name, args, v),
            _ => Vec::new(),
        },
        error: outcome.as_ref().err().map(|e| e.to_string().chars().take(500).collect()),
    };
    if let Err(e) = crate::agent_log::append(&ctx.ws.root, &entry) {
        eprintln!("the agent log could not be written: {e}");
    }
}

pub fn run(args: &[String]) -> i32 {
    let mut tokens: Vec<String> = Vec::new();
    let mut workspace: Option<String> = None;
    let mut compact = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--workspace" => {
                workspace = args.get(i + 1).cloned();
                i += 1;
            }
            a if a.starts_with("--workspace=") => workspace = Some(a["--workspace=".len()..].to_string()),
            "--compact" => compact = true,
            _ => tokens.push(args[i].clone()),
        }
        i += 1;
    }
    let mut out = console::Out::new();
    match execute(&tokens, workspace.as_deref()) {
        Ok(Output::Text(t)) => {
            out.stdout(&t);
            0
        }
        Ok(Output::Json(v)) => {
            let text = if compact { serde_json::to_string(&v) } else { serde_json::to_string_pretty(&v) };
            out.stdout(&text.unwrap_or_else(|_| "null".into()));
            0
        }
        Err(e) => {
            out.stderr(&json!({"error": e.to_string()}).to_string());
            if e.downcast_ref::<Usage>().is_some() {
                2
            } else {
                1
            }
        }
    }
}

/// Where output goes. The release exe is a windowed program, so it has no console of its own:
/// output redirected to a pipe or file works as usual, and when started from a terminal the
/// program attaches to that terminal and writes there.
mod console {
    use std::io::Write;

    #[cfg(windows)]
    mod sys {
        #[link(name = "kernel32")]
        extern "system" {
            fn AttachConsole(process_id: u32) -> i32;
            fn GetStdHandle(std_handle: u32) -> isize;
        }
        const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
        pub const STDOUT: u32 = -11i32 as u32;
        pub const STDERR: u32 = -12i32 as u32;

        pub fn has(handle: u32) -> bool {
            // SAFETY: plain Win32 call without pointers.
            let h = unsafe { GetStdHandle(handle) };
            h != 0 && h != -1
        }
        pub fn attach() -> Option<std::fs::File> {
            // SAFETY: plain Win32 call without pointers; failure is reported by the return value.
            if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } == 0 {
                return None;
            }
            std::fs::OpenOptions::new().write(true).open("CONOUT$").ok()
        }
    }

    pub struct Out {
        #[cfg(windows)]
        terminal: Option<std::fs::File>,
        #[cfg(windows)]
        out_ok: bool,
        #[cfg(windows)]
        err_ok: bool,
    }

    impl Out {
        #[cfg(windows)]
        pub fn new() -> Self {
            let (out_ok, err_ok) = (sys::has(sys::STDOUT), sys::has(sys::STDERR));
            let mut terminal = if out_ok && err_ok { None } else { sys::attach() };
            // The shell has already printed its prompt; start on a fresh line.
            if let Some(t) = terminal.as_mut() {
                let _ = t.write_all(b"\n");
            }
            Self { terminal, out_ok, err_ok }
        }
        #[cfg(not(windows))]
        pub fn new() -> Self {
            Self {}
        }

        #[cfg(windows)]
        fn write(&mut self, direct: bool, to_err: bool, text: &str) {
            let line = format!("{}\n", text.trim_end_matches('\n'));
            if direct {
                let _ = if to_err { std::io::stderr().write_all(line.as_bytes()) } else { std::io::stdout().write_all(line.as_bytes()) };
            } else if let Some(t) = self.terminal.as_mut() {
                let _ = t.write_all(line.as_bytes());
            }
        }

        #[cfg(windows)]
        pub fn stdout(&mut self, text: &str) {
            self.write(self.out_ok, false, text);
            let _ = std::io::stdout().flush();
        }
        #[cfg(windows)]
        pub fn stderr(&mut self, text: &str) {
            self.write(self.err_ok, true, text);
        }

        #[cfg(not(windows))]
        pub fn stdout(&mut self, text: &str) {
            let _ = writeln!(std::io::stdout(), "{}", text.trim_end_matches('\n'));
        }
        #[cfg(not(windows))]
        pub fn stderr(&mut self, text: &str) {
            let _ = writeln!(std::io::stderr(), "{}", text.trim_end_matches('\n'));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toks(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn options_are_typed_from_the_tool_schema() {
        let def = find_tool("create-task").unwrap();
        let a = build_args(&def, &toks(&["--title", "Fix export", "--priority=high", "--tags", "bug, ui", "--due", "2026-01-02"])).unwrap();
        assert_eq!(a["title"], "Fix export");
        assert_eq!(a["priority"], "high");
        assert_eq!(a["tags"], json!(["bug", "ui"]));
        // A bare value fills the first required option.
        let a = build_args(&def, &toks(&["Fix export", "--project", "p"])).unwrap();
        assert_eq!(a["title"], "Fix export");
        // Numbers, booleans (with and without a value), null, and --json with overrides.
        let def = find_tool("create_income").unwrap();
        let a = build_args(&def, &toks(&["Salary", "1500.5", "--json", r#"{"currency":"EUR","amount":1}"#])).unwrap();
        assert_eq!(a["amount"], 1500.5);
        assert_eq!(a["currency"], "EUR");
        let def = find_tool("list_tasks").unwrap();
        let a = build_args(&def, &toks(&["--overdue", "--include-archived", "false", "--status", "todo"])).unwrap();
        assert_eq!(a["overdue"], true);
        assert_eq!(a["include_archived"], false);
        let def = find_tool("update_task").unwrap();
        assert!(build_args(&def, &toks(&["task-1", "--due", "null"])).unwrap()["due"].is_null());
    }

    #[test]
    fn mistakes_are_explained() {
        let is_usage = |e: anyhow::Error| e.downcast_ref::<Usage>().map(|u| u.0.clone()).expect("usage error");
        assert!(is_usage(find_tool("make_coffee").unwrap_err()).contains("unknown command"));
        assert!(is_usage(find_tool("task").unwrap_err()).contains("create_task"));
        let def = find_tool("create_task").unwrap();
        assert!(is_usage(build_args(&def, &toks(&[])).unwrap_err()).contains("needs --title"));
        assert!(is_usage(build_args(&def, &toks(&["T", "--colour", "red"])).unwrap_err()).contains("no option --colour"));
        assert!(is_usage(build_args(&def, &toks(&["T", "extra"])).unwrap_err()).contains("unexpected value"));
        let def = find_tool("create_income").unwrap();
        assert!(is_usage(build_args(&def, &toks(&["Salary", "a lot"])).unwrap_err()).contains("must be a number"));
    }

    #[test]
    fn runs_tools_against_a_workspace() {
        let d = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        Workspace::open(d.path()).unwrap().initialize("T").unwrap();
        let ws = d.path().to_string_lossy().to_string();
        let run = |t: &[&str]| match execute(&toks(t), Some(&ws)).unwrap() {
            Output::Json(v) => v,
            Output::Text(t) => json!(t),
        };
        let created = run(&["create_task", "--title", "From the command line", "--priority", "high"]);
        let id = created["created"]["id"].as_str().unwrap().to_string();
        assert_eq!(run(&["list_tasks", "--priority", "high"])["tasks"].as_array().unwrap().len(), 1);
        run(&["update_task", &id, "--status", "done"]);
        assert_eq!(run(&["get_task", &id])["fields"]["status"], "done");
        // A failing command is a plain error, not a usage error.
        let err = execute(&toks(&["get_task", "nope"]), Some(&ws)).err().unwrap();
        assert!(err.downcast_ref::<Usage>().is_none());
        // Help lists every tool.
        let Output::Text(help) = execute(&toks(&["help"]), None).unwrap() else { panic!() };
        assert!(tools::definitions().iter().all(|d| help.contains(d["name"].as_str().unwrap())));
        let Output::Text(help) = execute(&toks(&["help", "create_task"]), None).unwrap() else { panic!() };
        assert!(help.contains("--title") && help.contains("(required)"));
    }
}

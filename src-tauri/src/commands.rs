//! Tauri commands: the UI's only way to touch files. Errors are returned as strings.

use crate::state::{AppState, EV_CHANGED};
use crate::workspace::{Record, Snapshot, Workspace};
use crate::{finance, fsutil, git, importer, repo, schema};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

type S<'a> = State<'a, Arc<AppState>>;
type R<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

#[tauri::command]
pub fn app_info(state: S) -> Value {
    let s = state.settings.read().clone();
    json!({
        "settings": s,
        "data_dir": fsutil::display(&crate::settings::data_dir()),
        "workspace_open": state.workspace.read().is_some(),
        "mcp": state.mcp_info(),
        "version": env!("CARGO_PKG_VERSION"),
    })
}

#[tauri::command(async)]
pub fn inspect_folder(path: String) -> Value {
    let p = PathBuf::from(&path);
    let exists = p.is_dir();
    let is_ws = Workspace::is_initialized(&p);
    let entries = std::fs::read_dir(&p).map(|r| r.count()).unwrap_or(0);
    let looks_obsidian = p.join("Tracking/Projects").is_dir() || (p.join(".obsidian").is_dir() && p.join("Projects").is_dir());
    json!({"exists": exists, "is_workspace": is_ws, "empty": entries == 0, "looks_like_obsidian_tracker": looks_obsidian})
}

#[tauri::command(async)]
pub fn open_workspace(state: S, path: String, create: bool, name: Option<String>) -> R<Snapshot> {
    let p = PathBuf::from(&path);
    if create {
        std::fs::create_dir_all(&p).map_err(err)?;
    }
    if !Workspace::is_initialized(&p) && !create {
        return Err("this folder is not a workspace yet".into());
    }
    let ws = state.inner().open_workspace(&p).map_err(err)?;
    if create || !Workspace::is_initialized(&p) {
        let n = name.unwrap_or_else(|| p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or("Workspace".into()));
        ws.initialize(&n).map_err(err)?;
    }
    Ok(ws.scan())
}

#[tauri::command(async)]
pub fn close_workspace(state: S) -> R<()> {
    *state.workspace.write() = None;
    state.settings.write().workspace = None;
    state.save_settings().map_err(err)
}

#[tauri::command(async)]
pub fn snapshot(state: S) -> R<Snapshot> {
    Ok(state.ws().map_err(err)?.scan())
}

#[tauri::command]
pub fn get_schema() -> Value {
    schema::reference()
}

#[tauri::command(async)]
pub fn create_record(state: S, kind: String, fields: Map<String, Value>, body: Option<String>) -> R<Record> {
    let ws = state.ws().map_err(err)?;
    let r = ws.create(&kind, fields, body.as_deref().unwrap_or("")).map_err(err)?;
    // A new project starts with the tasks of the project template, when there is one.
    if kind == "project" {
        ws.apply_project_template(&r.id).map_err(err)?;
    }
    state.sync_statuses(false);
    Ok(r)
}

/// Packs the open workspace into `dest` (.zip). Returns how many files went in.
#[tauri::command]
pub async fn export_workspace(state: S<'_>, dest: String) -> R<usize> {
    let ws = state.ws().map_err(err)?;
    tauri::async_runtime::spawn_blocking(move || crate::transfer::export(&ws, Path::new(&dest)).map_err(err)).await.map_err(err)?
}

/// What importing `archive` into `folder` would do; writes nothing.
#[tauri::command]
pub async fn import_plan(archive: String, folder: String) -> R<crate::transfer::Plan> {
    tauri::async_runtime::spawn_blocking(move || crate::transfer::plan(Path::new(&archive), Path::new(&folder)).map_err(err)).await.map_err(err)?
}

/// Imports the archive as planned, then opens the workspace that was written.
#[tauri::command]
pub async fn import_apply(state: S<'_>, archive: String, folder: String, replace_newer: bool) -> R<crate::transfer::Imported> {
    let f = folder.clone();
    let done = tauri::async_runtime::spawn_blocking(move || crate::transfer::apply(Path::new(&archive), Path::new(&f), replace_newer).map_err(err)).await.map_err(err)??;
    state.inner().open_workspace(Path::new(&done.folder)).map_err(err)?;
    state.emit(EV_CHANGED, json!({"paths": [], "source": "external"}));
    Ok(done)
}

/// The project template (`_Templates/Project tasks.md`): where it is, whether it exists and the
/// tasks a new project gets from it.
#[tauri::command(async)]
pub fn template_info(state: S) -> R<Value> {
    let ws = state.ws().map_err(err)?;
    let path = ws.root.join(crate::workspace::TEMPLATE_FILE);
    let tasks: Vec<Value> = ws.template_tasks().into_iter().map(Value::Object).collect();
    Ok(json!({"file": crate::workspace::TEMPLATE_FILE, "path": fsutil::display(&path), "exists": path.is_file(), "tasks": tasks}))
}

/// Writes a project template with an example, unless one exists.
#[tauri::command(async)]
pub fn template_create(state: S) -> R<Value> {
    let ws = state.ws().map_err(err)?;
    let path = ws.root.join(crate::workspace::TEMPLATE_FILE);
    if !path.is_file() {
        std::fs::create_dir_all(path.parent().unwrap_or(&ws.root)).map_err(err)?;
        let text = "# Project tasks\n\nEvery new project starts with these tasks. One list item is one task: its title, then\n`!priority` (critical, high, medium, low, someday) and `#tags` if you like. Other lines are notes.\n\n- Write down what done means for this project !high\n- Set up the repository #setup\n- Plan the first milestone\n";
        ws.write_file(&path, text.as_bytes()).map_err(err)?;
    }
    template_info(state)
}

#[tauri::command(async)]
pub fn update_record(state: S, id: String, changes: Map<String, Value>, body: Option<String>, base_hash: Option<String>) -> R<Record> {
    let r = state.ws().map_err(err)?.update(&id, changes, body.as_deref(), base_hash.as_deref()).map_err(err)?;
    // The owner's own change: remembered without a notice.
    state.sync_statuses(false);
    Ok(r)
}

#[tauri::command(async)]
pub fn move_task(state: S, id: String, project: Option<String>) -> R<Record> {
    let p = project.filter(|s| !s.is_empty());
    state.ws().map_err(err)?.move_task(&id, p.as_deref()).map_err(err)
}

/// Move a group's folder to another board column, with the tasks it holds there.
#[tauri::command(async)]
pub fn move_group(state: S, id: String, from: String, to: String) -> R<Vec<String>> {
    let moved = state.ws().map_err(err)?.move_group(&id, &from, &to).map_err(err)?;
    state.sync_statuses(false);
    Ok(moved)
}

#[tauri::command(async)]
pub fn delete_record(state: S, id: String) -> R<String> {
    state.ws().map_err(err)?.delete(&id).map_err(err)
}

#[tauri::command(async)]
pub fn repair_workspace(state: S) -> R<Vec<String>> {
    state.ws().map_err(err)?.repair().map_err(err)
}

#[tauri::command(async)]
pub fn update_workspace_config(state: S, changes: Map<String, Value>) -> R<()> {
    state.ws().map_err(err)?.update_config(changes).map_err(err)
}

#[tauri::command(async)]
pub fn search(state: S, query: String) -> R<Vec<Value>> {
    Ok(state.ws().map_err(err)?.search(&query, None, 40))
}

#[tauri::command(async)]
pub fn subscription_summary(state: S) -> R<Value> {
    let snap = state.ws().map_err(err)?.scan();
    Ok(finance::summary(&snap.records, &snap.config))
}

/// What was paid for subscriptions between two dates (YYYY-MM-DD, inclusive).
#[tauri::command(async)]
pub fn subscription_spending(state: S, from: String, to: String) -> R<Value> {
    let (from, to) = finance::parse_range(&from, &to).map_err(err)?;
    let snap = state.ws().map_err(err)?.scan();
    Ok(finance::spend_between(&snap.records, &snap.config, from, to))
}

/// Money received between two dates (YYYY-MM-DD, inclusive).
#[tauri::command(async)]
pub fn income_summary(state: S, from: String, to: String) -> R<Value> {
    let (from, to) = finance::parse_range(&from, &to).map_err(err)?;
    let snap = state.ws().map_err(err)?.scan();
    Ok(finance::income_between(&snap.records, &snap.config, from, to))
}

/// One-off payments made between two dates (YYYY-MM-DD, inclusive).
#[tauri::command(async)]
pub fn expense_summary(state: S, from: String, to: String) -> R<Value> {
    let (from, to) = finance::parse_range(&from, &to).map_err(err)?;
    let snap = state.ws().map_err(err)?.scan();
    Ok(finance::expenses_between(&snap.records, &snap.config, from, to))
}

// ---------------------------------------------------------------- repositories (owner UI)

/// Give a linked repository its own display name (an empty name removes it).
#[tauri::command(async)]
pub fn rename_repository(state: S, project: String, path: String, name: Option<String>) -> R<Record> {
    state.ws().map_err(err)?.rename_repository(&project, &path, name.as_deref()).map_err(err)
}

/// Commits of a repository that say they close an open task ("closes <id>", see `git::closed_ids`):
/// the newest commit per task. The owner decides whether to close it (read-only).
#[tauri::command]
pub async fn repo_task_refs(state: S<'_>, path: String) -> R<Vec<Value>> {
    let ws = state.ws().map_err(err)?;
    tauri::async_runtime::spawn_blocking(move || {
        let snap = ws.scan();
        let open: std::collections::HashSet<&str> = snap.records.iter().filter(|r| r.kind == "task" && !matches!(r.str("status"), Some("done" | "archived"))).map(|r| r.id.as_str()).collect();
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for m in git::commit_messages(Path::new(&path), 200)? {
            for id in git::closed_ids(&m.text, &open) {
                if seen.insert(id.to_string()) {
                    out.push(json!({"task": id, "hash": m.hash, "short": &m.hash[..m.hash.len().min(8)], "date": m.date, "subject": m.subject}));
                }
            }
        }
        Ok::<_, anyhow::Error>(out)
    })
    .await
    .map_err(err)?
    .map_err(err)
}

/// TODO / FIXME / HACK markers of a repository, for the owner to turn into tasks (read-only).
#[tauri::command]
pub async fn repo_todo_markers(path: String) -> R<Value> {
    tauri::async_runtime::spawn_blocking(move || crate::repo::todo_markers(Path::new(&path), 300).map_err(err)).await.map_err(err)?
}

#[tauri::command]
pub async fn repo_status(path: String) -> R<Value> {
    tauri::async_runtime::spawn_blocking(move || git::status(Path::new(&path)).map_err(err)).await.map_err(err)?
}

/// Live comparison with the remote via `git ls-remote` (read-only, network, time-limited).
#[tauri::command]
pub async fn repo_remote_check(path: String) -> R<Value> {
    tauri::async_runtime::spawn_blocking(move || git::remote_check(Path::new(&path)).map_err(err)).await.map_err(err)?
}

#[tauri::command]
pub async fn repo_commits(path: String, limit: Option<usize>) -> R<Vec<Value>> {
    tauri::async_runtime::spawn_blocking(move || git::recent_commits(Path::new(&path), limit.unwrap_or(30), None).map_err(err))
        .await
        .map_err(err)?
}

/// Commits per day since a date, for the activity heatmap (read-only).
#[tauri::command]
pub async fn repo_activity(path: String, since: String) -> R<Value> {
    tauri::async_runtime::spawn_blocking(move || git::commit_days(Path::new(&path), &since).map_err(err)).await.map_err(err)?
}

#[tauri::command]
pub async fn repo_docs(path: String) -> R<Vec<String>> {
    tauri::async_runtime::spawn_blocking(move || repo::doc_files(Path::new(&path)).map_err(err)).await.map_err(err)?
}

#[tauri::command(async)]
pub fn repo_read_doc(path: String, rel: String) -> R<String> {
    let p = repo::resolve(Path::new(&path), &rel).map_err(err)?;
    let bytes = std::fs::read(&p).map_err(err)?;
    if bytes.len() > 2 * 1024 * 1024 {
        return Err("file is too large to preview".into());
    }
    Ok(String::from_utf8_lossy(&bytes).to_string())
}

#[tauri::command(async)]
pub fn set_repo_access(state: S, path: String, allowed: bool) -> R<Vec<String>> {
    let n = crate::mcp::tools::norm_repo(&path);
    {
        let mut s = state.settings.write();
        s.approved_repos.retain(|r| crate::mcp::tools::norm_repo(r) != n);
        if allowed {
            s.approved_repos.push(path.trim().replace('\\', "/"));
        }
    }
    state.save_settings().map_err(err)?;
    Ok(state.settings.read().approved_repos.clone())
}

#[tauri::command(async)]
pub fn path_info(path: String) -> Value {
    let p = Path::new(&path);
    json!({"exists": p.is_dir(), "is_repo": p.is_dir() && git::is_repo(p)})
}

// ---------------------------------------------------------------- workspace git sync

#[tauri::command]
pub async fn ws_git(state: S<'_>, action: String, message: Option<String>, url: Option<String>) -> R<Value> {
    let ws = state.ws().map_err(err)?;
    let root = ws.root.clone();
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let out = match action.as_str() {
            "status" => return git::status(&root).map_err(err),
            "log" => return git::recent_commits(&root, 30, None).map(|v| json!(v)).map_err(err),
            "init" => git::ws_init(&root),
            "commit" => git::ws_commit_all(&root, message.as_deref().unwrap_or("")),
            "pull" => git::ws_pull(&root),
            "push" => git::ws_push(&root),
            "remote" => git::ws_set_remote(&root, url.as_deref().unwrap_or("")),
            _ => return Err(format!("unknown action {action}")),
        };
        if matches!(action.as_str(), "pull" | "init") {
            st.emit(EV_CHANGED, json!({"paths": [], "source": "git"}));
        }
        out.map(|s| json!({"output": s})).map_err(err)
    })
    .await
    .map_err(err)?
}

// ---------------------------------------------------------------- MCP + settings

#[tauri::command]
pub fn mcp_activity(state: S) -> Value {
    json!(state.activity.lock().iter().cloned().collect::<Vec<_>>())
}

/// The days of the workspace's agent log, newest first (`agent_log.rs`).
#[tauri::command(async)]
pub fn agent_log_days(state: S) -> R<Vec<crate::agent_log::Day>> {
    crate::agent_log::days(&state.ws().map_err(err)?.root).map_err(err)
}

/// The agent log of one day (`YYYY-MM-DD`), oldest call first.
#[tauri::command(async)]
pub fn agent_log_day(state: S, date: String) -> R<Vec<crate::agent_log::Entry>> {
    crate::agent_log::read_day(&state.ws().map_err(err)?.root, &date).map_err(err)
}

#[tauri::command]
pub async fn mcp_configure(state: S<'_>, enabled: bool, port: u16) -> R<Value> {
    {
        let mut s = state.settings.write();
        s.mcp_enabled = enabled;
        s.mcp_port = port.max(1024);
    }
    state.save_settings().map_err(err)?;
    state.inner().restart_mcp().await;
    Ok(state.mcp_info())
}

/// Replaces the access token of the MCP HTTP server. Clients that use the old one are refused.
#[tauri::command]
pub async fn mcp_new_token(state: S<'_>) -> R<Value> {
    let token = crate::settings::new_mcp_token().map_err(err)?;
    state.settings.write().mcp_token = token;
    state.save_settings().map_err(err)?;
    state.inner().restart_mcp().await;
    Ok(state.mcp_info())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn save_preferences(app: AppHandle, state: S, theme: Option<String>, language: Option<String>, editor_command: Option<String>, tasks_view: Option<String>, spending_chart: Option<String>, sidebar_collapsed: Option<bool>, hidden_columns: Option<Vec<String>>) -> R<()> {
    {
        let mut s = state.settings.write();
        if let Some(v) = hidden_columns {
            if let Some(bad) = v.iter().find(|c| !crate::schema::TASK_STATUSES.contains(&c.as_str())) {
                return Err(format!("Unknown task column \"{bad}\". Use one of: {}.", crate::schema::TASK_STATUSES.join(", ")));
            }
            // The choice belongs to the open workspace; other workspaces keep their own.
            let Some(ws) = s.workspace.clone() else {
                return Err("open a workspace first".into());
            };
            s.hidden_columns.insert(ws, v);
        }
        if let Some(v) = sidebar_collapsed {
            s.sidebar_collapsed = v;
        }
        if let Some(v) = spending_chart {
            if !matches!(v.as_str(), "bars" | "line") {
                return Err(format!("Unknown chart style \"{v}\". Use bars or line."));
            }
            s.spending_chart = v;
        }
        if let Some(v) = tasks_view {
            if !matches!(v.as_str(), "board" | "list" | "calendar") {
                return Err(format!("Unknown tasks view \"{v}\". Use board, list or calendar."));
            }
            s.tasks_view = v;
        }
        if let Some(t) = theme {
            s.theme = t;
        }
        if let Some(l) = language.clone() {
            if !crate::i18n::LANGUAGES.contains(&l.as_str()) {
                return Err(format!("Unknown language \"{l}\". Use one of: {}.", crate::i18n::LANGUAGES.join(", ")));
            }
            s.language = l;
        }
        if let Some(e) = editor_command {
            s.editor_command = e;
        }
    }
    if language.is_some() && crate::tray::active(&app) {
        // The tray menu is built once, so it is built again with the new texts.
        crate::tray::apply(&app, false)?;
        crate::tray::apply(&app, true)?;
    }
    state.save_settings().map_err(err)
}

/// The "if - then" rules of the workspace (`Rules.md`): every known rule with whether it is on,
/// and the entries of the file that name no known rule.
#[tauri::command(async)]
pub fn rules_get(state: S) -> R<Value> {
    let ws = state.ws().map_err(err)?;
    let (rules, unknown) = crate::rules::read(&ws);
    Ok(json!({"rules": rules, "unknown": unknown, "file": crate::rules::FILE}))
}

/// Switches a rule on or off, and runs the rules at once so a rule switched on acts now.
#[tauri::command]
pub async fn rules_set(state: S<'_>, when: String, then: String, on: bool) -> R<Value> {
    let ws = state.ws().map_err(err)?;
    crate::rules::set(&ws, &when, &then, on).map_err(err)?;
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || st.run_rules()).await.map_err(err)?;
    let (rules, unknown) = crate::rules::read(&ws);
    Ok(json!({"rules": rules, "unknown": unknown, "file": crate::rules::FILE}))
}

/// Chooses the hotkey of the quick entry window; an empty one switches it off. A hotkey that
/// cannot be used is refused and the one before stays.
#[tauri::command]
pub fn set_quick_entry(app: AppHandle, state: S, shortcut: String) -> R<crate::settings::Settings> {
    let before = state.settings.read().quick_entry_shortcut.clone();
    if let Err(e) = crate::quick::apply(&app, &shortcut) {
        let _ = crate::quick::apply(&app, &before);
        return Err(err(e));
    }
    state.settings.write().quick_entry_shortcut = shortcut.trim().to_string();
    state.save_settings().map_err(err)?;
    Ok(state.settings.read().clone())
}

#[tauri::command]
pub fn quick_entry_hide(app: AppHandle) -> R<()> {
    crate::quick::hide(&app).map_err(err)
}

/// The quick entry window made a task: the main window reads the workspace again.
#[tauri::command]
pub fn quick_entry_added(state: S, path: String) {
    state.emit(EV_CHANGED, json!({"paths": [path], "source": "ui"}));
}

/// What the program does while its window is closed or in the background. Only the fields
/// that are passed change.
#[derive(Debug, Default, serde::Deserialize)]
pub struct Background {
    pub close_to_tray: Option<bool>,
    pub notify_tasks: Option<bool>,
    pub notify_payments: Option<bool>,
    pub notify_payment_days: Option<u32>,
    pub notify_reports: Option<bool>,
    pub notify_review: Option<bool>,
}

/// Saves the tray and notice choices and applies them at once. Returns the new settings.
#[tauri::command]
pub fn set_background(app: AppHandle, state: S, options: Background) -> R<crate::settings::Settings> {
    if let Some(days) = options.notify_payment_days {
        let max = crate::settings::MAX_PAYMENT_NOTICE_DAYS;
        if days > max {
            return Err(format!("A payment can be announced at most {max} days ahead."));
        }
    }
    // First the tray icon: when the system has none, the setting stays off.
    if let Some(on) = options.close_to_tray {
        crate::tray::apply(&app, on)?;
    }
    {
        let mut s = state.settings.write();
        s.close_to_tray = options.close_to_tray.unwrap_or(s.close_to_tray);
        s.notify_tasks = options.notify_tasks.unwrap_or(s.notify_tasks);
        s.notify_payments = options.notify_payments.unwrap_or(s.notify_payments);
        s.notify_payment_days = options.notify_payment_days.unwrap_or(s.notify_payment_days);
        s.notify_reports = options.notify_reports.unwrap_or(s.notify_reports);
        s.notify_review = options.notify_review.unwrap_or(s.notify_review);
    }
    state.save_settings().map_err(err)?;
    Ok(state.settings.read().clone())
}

/// Turns the notices of one project of the open workspace off or on. Other workspaces keep their own.
#[tauri::command]
pub fn set_project_muted(state: S, project: String, muted: bool) -> R<crate::settings::Settings> {
    {
        let mut s = state.settings.write();
        let Some(ws) = s.workspace.clone() else { return Err("open a workspace first".into()) };
        let list = s.muted_projects.entry(ws.clone()).or_default();
        list.retain(|p| p != &project);
        if muted {
            list.push(project);
        }
        if list.is_empty() {
            s.muted_projects.remove(&ws);
        }
    }
    state.save_settings().map_err(err)?;
    Ok(state.settings.read().clone())
}

/// Notices on screen now, oldest first. Read by the notice window.
#[tauri::command]
pub fn notices(state: S) -> Vec<crate::notice::Notice> {
    state.notices.list()
}

/// Removes a notice: it was closed, or its time on screen ran out.
#[tauri::command]
pub fn notice_dismiss(app: AppHandle, state: S, id: u64) {
    state.notices.dismiss(&app, id);
}

/// A notice was clicked: bring the main window to the front and open the section it is about.
#[tauri::command]
pub fn notice_open(app: AppHandle, state: S, id: u64) {
    let Some(notice) = state.notices.dismiss(&app, id) else { return };
    crate::tray::show_main(&app);
    if let Some(view) = notice.view {
        let _ = app.emit_to("main", crate::notice::EV_OPEN, view);
    }
}

#[tauri::command(async)]
pub fn open_in_editor(state: S, path: String) -> R<()> {
    let editor = state.settings.read().editor_command.clone();
    let (program, args) = editor_invocation(&editor, &path, cfg!(windows));
    spawn_detached(&program, &args, None).map_err(|e| format!("{e}. Check the editor command in Settings."))
}

#[tauri::command(async)]
pub fn open_terminal(path: String) -> R<()> {
    let os = std::env::consts::OS;
    let preferred = std::env::var("TERMINAL").ok();
    // Outside Windows the terminal is started inside the folder, which every terminal honours.
    let cwd = if os == "windows" { None } else { Some(path.as_str()) };
    for (program, args) in terminal_candidates(&path, os, preferred.as_deref()) {
        if spawn_detached(&program, &args, cwd).is_ok() {
            return Ok(());
        }
    }
    Err("No terminal program was found. Set the TERMINAL environment variable to your terminal's command.".into())
}

/// Program and arguments that open `path` in the editor from Settings.
fn editor_invocation(editor: &str, path: &str, windows: bool) -> (String, Vec<String>) {
    if windows {
        // Through cmd, so that .cmd shims such as `code` are found.
        return ("cmd".into(), vec!["/C".into(), editor.into(), path.into()]);
    }
    // The command may carry its own options, e.g. `code -n`.
    let mut parts = editor.split_whitespace().map(str::to_string);
    let program = parts.next().unwrap_or_else(|| "xdg-open".into());
    let mut args: Vec<String> = parts.collect();
    args.push(path.into());
    (program, args)
}

/// Terminal programs to try, in order. `os` is `std::env::consts::OS`; `preferred` is the
/// user's own choice (the TERMINAL environment variable) and is tried first outside Windows.
fn terminal_candidates(path: &str, os: &str, preferred: Option<&str>) -> Vec<(String, Vec<String>)> {
    let one = |program: &str, args: &[&str]| (program.to_string(), args.iter().map(|a| a.to_string()).collect::<Vec<_>>());
    match os {
        "windows" => vec![one("wt", &["-d", path]), one("cmd", &["/C", "start", "", "/D", path, "cmd"])],
        "macos" => vec![one("open", &["-a", "Terminal", path])],
        _ => {
            let mut list = Vec::new();
            if let Some(p) = preferred.map(str::trim).filter(|p| !p.is_empty()) {
                let mut parts = p.split_whitespace();
                if let Some(program) = parts.next() {
                    list.push(one(program, &parts.collect::<Vec<_>>()));
                }
            }
            for program in ["x-terminal-emulator", "gnome-terminal", "konsole", "xfce4-terminal", "kitty", "alacritty", "wezterm", "foot", "xterm"] {
                list.push(one(program, &[]));
            }
            list
        }
    }
}

fn spawn_detached(cmd: &str, args: &[String], cwd: Option<&str>) -> R<()> {
    let mut c = std::process::Command::new(cmd);
    c.args(args);
    if let Some(dir) = cwd {
        c.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let mut child = c.spawn().map_err(|e| format!("could not start `{cmd}`: {e}"))?;
    // Collect the exit status in the background, so a finished child does not linger.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[tauri::command(async)]
pub fn import_obsidian(state: S, source: String, share_repos: bool) -> R<importer::ImportResult> {
    let ws = state.ws().map_err(err)?;
    let res = importer::import_obsidian(&ws, Path::new(&source)).map_err(err)?;
    if share_repos && !res.repositories.is_empty() {
        let mut s = state.settings.write();
        for r in &res.repositories {
            let n = crate::mcp::tools::norm_repo(r);
            if !s.approved_repos.iter().any(|x| crate::mcp::tools::norm_repo(x) == n) {
                s.approved_repos.push(r.replace('\\', "/"));
            }
        }
    }
    state.save_settings().map_err(err)?;
    state.emit(EV_CHANGED, json!({"paths": [], "source": "import"}));
    Ok(res)
}

/// Money pages that can be blurred as a whole in anonymous mode.
const ANONYMOUS_SECTIONS: &[&str] = &["subscriptions", "income", "expenses"];

/// Anonymous mode: switch it on/off, mark a project as hidden, or choose whether a money page
/// (`section`) is hidden in the open workspace. Returns the new settings.
#[tauri::command]
pub fn set_anonymous(state: S, enabled: Option<bool>, project: Option<String>, section: Option<String>, hidden: Option<bool>) -> R<crate::settings::Settings> {
    if let Some(s) = &section {
        if !ANONYMOUS_SECTIONS.contains(&s.as_str()) {
            return Err(format!("`{s}` cannot be hidden as a whole; use one of: {}", ANONYMOUS_SECTIONS.join(", ")));
        }
    }
    {
        let mut s = state.settings.write();
        if let Some(e) = enabled {
            s.anonymous_mode = e;
        }
        if let (Some(p), Some(h)) = (project, hidden) {
            s.anonymous_projects.retain(|x| x != &p);
            if h {
                s.anonymous_projects.push(p);
            }
        }
        if let (Some(sec), Some(h)) = (section, hidden) {
            // The choice belongs to the open workspace; other workspaces keep their own.
            let Some(ws) = s.workspace.clone() else {
                return Err("open a workspace first".into());
            };
            let shown = s.anonymous_shown.entry(ws.clone()).or_default();
            shown.retain(|x| x != &sec);
            if !h {
                shown.push(sec);
            }
            if shown.is_empty() {
                s.anonymous_shown.remove(&ws);
            }
        }
    }
    state.save_settings().map_err(err)?;
    Ok(state.settings.read().clone())
}

#[cfg(test)]
mod launch_tests {
    use super::{editor_invocation, terminal_candidates};

    #[test]
    fn editor_goes_through_cmd_on_windows() {
        let (program, args) = editor_invocation("code", "C:/w/a.md", true);
        assert_eq!(program, "cmd");
        assert_eq!(args, ["/C", "code", "C:/w/a.md"]);
    }

    #[test]
    fn editor_runs_directly_elsewhere_and_keeps_its_options() {
        let (program, args) = editor_invocation("code -n", "/w/my file.md", false);
        assert_eq!(program, "code");
        assert_eq!(args, ["-n", "/w/my file.md"]);
        let (fallback, args) = editor_invocation("  ", "/w/a.md", false);
        assert_eq!(fallback, "xdg-open");
        assert_eq!(args, ["/w/a.md"]);
    }

    #[test]
    fn terminals_per_system() {
        let win = terminal_candidates("C:/w", "windows", Some("ignored"));
        assert_eq!(win[0].0, "wt");
        assert_eq!(win[1].0, "cmd");
        let mac = terminal_candidates("/w", "macos", None);
        assert_eq!(mac, [("open".to_string(), vec!["-a".to_string(), "Terminal".to_string(), "/w".to_string()])]);
        let linux = terminal_candidates("/w", "linux", Some("kitty --single-instance"));
        assert_eq!(linux[0], ("kitty".to_string(), vec!["--single-instance".to_string()]));
        assert_eq!(linux[1].0, "x-terminal-emulator");
        assert_eq!(linux.last().unwrap().0, "xterm");
        assert_eq!(terminal_candidates("/w", "linux", Some(" "))[0].0, "x-terminal-emulator");
    }
}

// ---------------------------------------------------------------- updates

/// Update errors keep their cause: "Cannot write to <folder>: access denied".
fn update_err(e: anyhow::Error) -> String {
    format!("{e:#}")
}

/// Asks GitHub for the latest release. Runs only when the owner presses the button.
#[tauri::command]
pub async fn check_update() -> R<crate::update::Release> {
    tauri::async_runtime::spawn_blocking(crate::update::check).await.map_err(err)?.map_err(update_err)
}

/// Downloads the release found by the last check into the `download` folder next to the
/// program and reports progress as `update://progress` events.
#[tauri::command]
pub async fn download_update(app: tauri::AppHandle) -> R<()> {
    use tauri::Emitter;
    tauri::async_runtime::spawn_blocking(move || {
        let mut last = std::time::Instant::now();
        crate::update::download_found(|done, total| {
            if done == total || last.elapsed().as_millis() >= 100 {
                last = std::time::Instant::now();
                let _ = app.emit("update://progress", json!({"done": done, "total": total}));
            }
        })
    })
    .await
    .map_err(err)?
    .map_err(update_err)
}

/// Replaces the program file with the downloaded version and restarts the app.
#[tauri::command]
pub fn install_update(app: tauri::AppHandle) -> R<()> {
    crate::update::install().map_err(update_err)?;
    app.exit(0);
    Ok(())
}

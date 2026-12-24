//! Process-wide app state shared by Tauri commands, the file watcher and the MCP server.

use crate::mcp::{self, tools::norm_repo, Activity, Host};
use crate::notice::Notices;
use crate::reminders;
use crate::i18n::Lang;
use crate::settings::{self, Settings};
use crate::workspace::Workspace;
use anyhow::{anyhow, Result};
use notify::event::{AccessKind, AccessMode, EventKind, MetadataKind, ModifyKind};
use notify::{RecursiveMode, Watcher as _};
use parking_lot::{Mutex, RwLock};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

pub const EV_CHANGED: &str = "workspace://changed";
pub const EV_ACTIVITY: &str = "mcp://activity";

type Watcher = notify::RecommendedWatcher;

/// Changes are passed on once the folder has been quiet this long…
const WATCH_QUIET: Duration = Duration::from_millis(250);
/// …or after this long at most, so a stream of changes does not hold them back for ever.
const WATCH_LONGEST: Duration = Duration::from_secs(1);

/// Whether a file system event can mean that a file changed. Reading a file is not a change: on
/// Linux the watcher hears every open and close, and the scan that follows a change opens every
/// record, so counting reads would make the program scan the workspace again and again.
fn is_change(kind: &EventKind) -> bool {
    match kind {
        // Closing a file that was written to ends a change.
        EventKind::Access(AccessKind::Close(AccessMode::Write)) => true,
        EventKind::Access(_) => false,
        EventKind::Modify(ModifyKind::Metadata(MetadataKind::AccessTime)) => false,
        _ => true,
    }
}

pub struct AppState {
    pub settings: RwLock<Settings>,
    pub workspace: RwLock<Option<Arc<Workspace>>>,
    pub activity: Mutex<VecDeque<Activity>>,
    pub app: OnceLock<AppHandle>,
    pub mcp: Mutex<Option<mcp::http::ServerHandle>>,
    pub mcp_error: Mutex<Option<String>>,
    pub notices: Notices,
    watcher: Mutex<Option<Watcher>>,
    /// The status of every task as last seen, to tell when one moves into Review (`sync_statuses`).
    statuses: Mutex<std::collections::HashMap<String, String>>,
}

impl AppState {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            settings: RwLock::new(settings::load()),
            workspace: RwLock::new(None),
            activity: Mutex::new(VecDeque::new()),
            app: OnceLock::new(),
            mcp: Mutex::new(None),
            mcp_error: Mutex::new(None),
            notices: Notices::default(),
            watcher: Mutex::new(None),
            statuses: Mutex::new(Default::default()),
        })
    }

    pub fn ws(&self) -> Result<Arc<Workspace>> {
        self.workspace.read().clone().ok_or_else(|| anyhow!("no workspace is open"))
    }

    pub fn emit(&self, event: &str, payload: Value) {
        if let Some(app) = self.app.get() {
            let _ = app.emit(event, payload);
        }
    }

    pub fn save_settings(&self) -> Result<()> {
        settings::save(&self.settings.read())
    }

    /// Open a workspace, remember it and start watching it.
    pub fn open_workspace(self: &Arc<Self>, path: &Path) -> Result<Arc<Workspace>> {
        let ws = Arc::new(Workspace::open(path)?);
        // Every workspace the program opens gets its permanent id (export and import need it).
        if Workspace::is_initialized(&ws.root) {
            if let Err(e) = ws.ensure_id() {
                eprintln!("could not give the workspace an id: {e}");
            }
        }
        let root = crate::fsutil::display(&ws.root);
        {
            let mut s = self.settings.write();
            s.workspace = Some(root.clone());
            s.recent_workspaces.retain(|r| !r.eq_ignore_ascii_case(&root));
            s.recent_workspaces.insert(0, root);
            s.recent_workspaces.truncate(8);
        }
        self.save_settings()?;
        *self.workspace.write() = Some(ws.clone());
        self.statuses.lock().clear();
        // What is in Review now was there before: remembered without a notice.
        self.sync_statuses(false);
        self.watch(ws.clone());
        Ok(ws)
    }

    fn watch(self: &Arc<Self>, ws: Arc<Workspace>) {
        *self.watcher.lock() = None;
        let (tx, rx) = mpsc::channel::<PathBuf>();
        let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            let Ok(ev) = res else { return };
            if is_change(&ev.kind) {
                for p in ev.paths {
                    let _ = tx.send(p);
                }
            }
        });
        let mut watcher = match watcher {
            Ok(w) => w,
            Err(e) => return eprintln!("watcher failed: {e}"),
        };
        if let Err(e) = watcher.watch(&ws.root, RecursiveMode::Recursive) {
            eprintln!("watch failed: {e}");
        }
        // The thread ends when the watcher is dropped: that closes the channel.
        let me = Arc::downgrade(self);
        std::thread::spawn(move || {
            while let Ok(first) = rx.recv() {
                let mut batch = vec![first];
                let start = Instant::now();
                let mut closed = false;
                while start.elapsed() < WATCH_LONGEST {
                    match rx.recv_timeout(WATCH_QUIET) {
                        Ok(p) => batch.push(p),
                        Err(RecvTimeoutError::Timeout) => break,
                        Err(RecvTimeoutError::Disconnected) => {
                            closed = true;
                            break;
                        }
                    }
                }
                let Some(state) = me.upgrade() else { return };
                state.changed_on_disk(&ws, batch);
                if closed {
                    return;
                }
            }
        });
        *self.watcher.lock() = Some(watcher);
    }

    /// Files of the workspace changed by another program: the window reloads, and a task moved
    /// into Review gets a notice.
    fn changed_on_disk(&self, ws: &Workspace, batch: Vec<PathBuf>) {
        // The workspace was closed meanwhile.
        if !self.workspace.read().as_ref().is_some_and(|open| open.root == ws.root) {
            return;
        }
        let mut paths: Vec<String> = Vec::new();
        for p in &batch {
            let s = p.to_string_lossy();
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if s.contains("\\.git\\") || s.contains("/.git/") || name.starts_with(crate::fsutil::TMP_PREFIX) {
                continue;
            }
            let relevant = name.to_lowercase().ends_with(".md") || p.extension().is_none();
            if !relevant || ws.was_self_write(p) {
                continue;
            }
            paths.push(crate::fsutil::display(p.strip_prefix(&ws.root).unwrap_or(p)));
        }
        if !paths.is_empty() {
            paths.sort();
            paths.dedup();
            self.emit(EV_CHANGED, json!({"paths": paths, "source": "external"}));
            self.sync_statuses(true);
        }
    }

    /// Shows a notice in the corner of the screen; a click on it opens `view` in the main window.
    pub fn notify(&self, title: String, text: String, view: Option<&str>) {
        self.notify_to(title, text, view.map(str::to_string));
    }

    /// `view` may name one record too: `tasks:<id>` opens that task.
    pub fn notify_to(&self, title: String, text: String, view: Option<String>) {
        if let Some(app) = self.app.get() {
            self.notices.push(app, title, text, view);
        }
    }

    /// Projects of the open workspace whose notices the owner turned off.
    pub fn muted_projects(&self) -> std::collections::HashSet<String> {
        let s = self.settings.read();
        s.workspace.as_ref().and_then(|w| s.muted_projects.get(w)).map(|l| l.iter().cloned().collect()).unwrap_or_default()
    }

    /// Reads the statuses of all tasks and remembers them. With `notify`, a task that was in
    /// another status before and is in Review now gets a notice (an agent or another program moved
    /// it); without, the change is only remembered (the owner did it here, the workspace was
    /// opened). A task seen for the first time never gives a notice: nothing moved it.
    pub fn sync_statuses(&self, notify: bool) {
        let Ok(ws) = self.ws() else { return };
        let snap = ws.scan();
        let mut moved = {
            let mut seen = self.statuses.lock();
            let (moved, next) = moved_into_review(&seen, &snap.records);
            *seen = next;
            moved
        };
        let (on, lang, private) = {
            let s = self.settings.read();
            (s.notify_review, Lang::of(&s.language), s.anonymous_mode)
        };
        if !notify || !on || moved.is_empty() || self.window_in_front() {
            return;
        }
        let muted = self.muted_projects();
        moved.retain(|t| t.project.as_ref().map(|p| !muted.contains(p)).unwrap_or(true));
        let Some(first) = moved.first() else { return };
        let project = |t: &crate::workspace::Record| t.project.as_ref().and_then(|p| snap.records.iter().find(|r| r.kind == "project" && &r.id == p)).map(|p| p.title());
        let text = if private {
            lang.review_text(moved.len(), None)
        } else if moved.len() == 1 {
            match project(first) {
                Some(p) => format!("{} · {p}", first.title()),
                None => first.title(),
            }
        } else {
            lang.review_text(moved.len(), Some(&moved.iter().map(|t| t.title()).collect::<Vec<_>>().join(", ")))
        };
        // One task: the notice opens it. Several: the board.
        let view = if moved.len() == 1 { format!("tasks:{}", first.id) } else { "tasks".to_string() };
        self.notify_to(lang.review_title().into(), text, Some(view));
    }

    /// Runs the "if - then" rules the owner switched on (`rules.rs`), writes what they changed to
    /// the agent log under the name "Rules", and redraws the window with the usual motion.
    pub fn run_rules(&self) {
        let Ok(ws) = self.ws() else { return };
        let done = match crate::rules::run(&ws, &crate::fsutil::today()) {
            Ok(d) => d,
            Err(e) => return eprintln!("rules: {e}"),
        };
        if done.is_empty() {
            return;
        }
        for a in &done {
            let mut args = serde_json::Map::new();
            args.insert("id".into(), json!(a.id));
            let entry = crate::agent_log::Entry {
                time: crate::fsutil::now_iso(),
                agent: "Rules".into(),
                client: None,
                transport: "rules".into(),
                tool: a.rule.clone(),
                ok: true,
                write: true,
                args,
                changes: vec![a.change.clone()],
                error: None,
                claim: None,
                label: None,
            };
            if let Err(e) = crate::agent_log::append(&ws.root, &entry) {
                eprintln!("the agent log could not be written: {e}");
            }
        }
        self.emit(EV_CHANGED, json!({"paths": [], "source": "agent"}));
        let raised: Vec<_> = done.iter().filter(|a| a.rule == "raise_priority").collect();
        if !raised.is_empty() {
            let (lang, private) = {
                let s = self.settings.read();
                (Lang::of(&s.language), s.anonymous_mode)
            };
            let names = raised.iter().map(|a| a.title.as_str()).collect::<Vec<_>>().join(", ");
            self.notify(lang.raised_title().into(), lang.raised_text(raised.len(), (!private).then_some(names.as_str())), Some("tasks"));
        }
    }

    /// Shows the reminders of today that were not shown yet (see `reminders.rs`).
    pub fn check_reminders(&self) {
        let options = {
            let s = self.settings.read();
            reminders::Options { tasks: s.notify_tasks, payments: s.notify_payments, payment_days: i64::from(s.notify_payment_days), private: s.anonymous_mode, lang: Lang::of(&s.language) }
        };
        if !options.tasks && !options.payments {
            return;
        }
        let Ok(ws) = self.ws() else { return };
        let today = chrono::Local::now().date_naive();
        // Records of projects whose notices are off are not looked at.
        let muted = self.muted_projects();
        let records: Vec<_> = ws.scan().records.into_iter().filter(|r| r.project.as_ref().map(|p| !muted.contains(p)).unwrap_or(true)).collect();
        let found = reminders::due(&records, today, &options);
        let fresh: Vec<reminders::Reminder> = {
            let mut s = self.settings.write();
            s.reminders_shown.retain(|key| reminders::still_relevant(key, today));
            let fresh: Vec<_> = found.into_iter().filter(|r| !s.reminders_shown.contains(&r.key)).collect();
            s.reminders_shown.extend(fresh.iter().map(|r| r.key.clone()));
            fresh
        };
        if fresh.is_empty() {
            return;
        }
        if let Err(e) = self.save_settings() {
            eprintln!("could not remember the shown reminders: {e}");
        }
        for r in fresh {
            self.notify(r.title, r.text, Some(r.view));
        }
    }

    /// Is the main window in front? What happens there needs no notice.
    fn window_in_front(&self) -> bool {
        self.app.get().and_then(|app| app.get_webview_window("main")).and_then(|w| w.is_focused().ok()).unwrap_or(false)
    }

    pub fn mcp_info(&self) -> Value {
        let s = self.settings.read();
        let running = self.mcp.lock().as_ref().map(|h| h.port);
        json!({
            "enabled": s.mcp_enabled,
            "running": running.is_some(),
            "port": running.unwrap_or(s.mcp_port),
            "url": format!("http://127.0.0.1:{}/mcp", running.unwrap_or(s.mcp_port)),
            "token": s.mcp_token,
            "error": self.mcp_error.lock().clone(),
            "exe": std::env::current_exe().map(|p| crate::fsutil::display(&p)).unwrap_or_default(),
        })
    }

    pub async fn restart_mcp(self: &Arc<Self>) {
        if let Some(h) = self.mcp.lock().take() {
            h.stop();
        }
        tokio::time::sleep(Duration::from_millis(80)).await;
        let (enabled, port, mut token) = {
            let s = self.settings.read();
            (s.mcp_enabled, s.mcp_port, s.mcp_token.clone())
        };
        *self.mcp_error.lock() = None;
        if !enabled {
            return;
        }
        if mcp::switched_off() {
            *self.mcp_error.lock() = Some(mcp::SWITCHED_OFF.into());
            return;
        }
        // The server never runs without a token: the first start creates one.
        if token.is_empty() {
            let made = settings::new_mcp_token().and_then(|t| {
                self.settings.write().mcp_token = t.clone();
                self.save_settings().map(|_| t)
            });
            match made {
                Ok(t) => token = t,
                Err(e) => {
                    *self.mcp_error.lock() = Some(e.to_string());
                    return;
                }
            }
        }
        let host: Arc<dyn Host> = Arc::new(StateHost(Arc::downgrade(self)));
        match mcp::http::start(host, port, token).await {
            Ok(h) => *self.mcp.lock() = Some(h),
            Err(e) => *self.mcp_error.lock() = Some(e.to_string()),
        }
    }
}

/// MCP host backed by the running app.
struct StateHost(std::sync::Weak<AppState>);

impl Host for StateHost {
    fn context(&self) -> Result<mcp::tools::Ctx> {
        let st = self.0.upgrade().ok_or_else(|| anyhow!("app is shutting down"))?;
        let ws = st.ws().map_err(|_| anyhow!("no workspace is open in GH Finishline Tracker"))?;
        let approved = st.settings.read().approved_repos.iter().map(|r| norm_repo(r)).collect();
        Ok(mcp::tools::Ctx { ws, approved_repos: approved, agent: None })
    }

    fn record(&self, a: Activity) {
        if let Some(st) = self.0.upgrade() {
            let payload = serde_json::to_value(&a).unwrap_or(Value::Null);
            let muted_report = st.muted_projects().iter().any(|p| a.summary.split("  ").any(|part| part == format!("project={p}")));
            if a.ok && a.tool == "create_report" && st.settings.read().notify_reports && !muted_report && !st.window_in_front() {
                let lang = Lang::of(&st.settings.read().language);
                st.notify(lang.new_report().into(), lang.report_written(a.client.as_deref()), Some("reports"));
            }
            {
                let mut log = st.activity.lock();
                log.push_front(a);
                log.truncate(300);
            }
            st.emit(EV_ACTIVITY, payload);
        }
    }

    fn workspace_changed(&self) {
        if let Some(st) = self.0.upgrade() {
            st.emit(EV_CHANGED, json!({"paths": [], "source": "agent"}));
            st.sync_statuses(true);
        }
    }
}

/// Tasks that are in Review now and were in another status in `seen`, and the statuses to remember
/// next. With nothing seen yet (a workspace just opened) nothing has moved; a task seen for the
/// first time has not moved either.
fn moved_into_review<'a>(seen: &std::collections::HashMap<String, String>, records: &'a [crate::workspace::Record]) -> (Vec<&'a crate::workspace::Record>, std::collections::HashMap<String, String>) {
    let mut moved = Vec::new();
    let mut next = std::collections::HashMap::new();
    for t in records.iter().filter(|r| r.kind == "task") {
        let now = t.str("status").unwrap_or("todo").to_string();
        if !seen.is_empty() && now == "review" && seen.get(&t.id).is_some_and(|before| before != "review") {
            moved.push(t);
        }
        next.insert(t.id.clone(), now);
    }
    (moved, next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_move_into_review_counts() {
        let d = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let ws = Workspace::open(d.path()).unwrap();
        ws.initialize("T").unwrap();
        let o = |v: Value| v.as_object().unwrap().clone();
        let a = ws.create("task", o(json!({"title": "A"})), "").unwrap().id;
        let b = ws.create("task", o(json!({"title": "B", "status": "review"})), "").unwrap().id;
        // Opened: what is in Review already gives no notice.
        let first = ws.scan();
        let (moved, seen) = moved_into_review(&Default::default(), &first.records);
        assert!(moved.is_empty());
        ws.update(&a, o(json!({"status": "review"})), None, None).unwrap();
        let c = ws.create("task", o(json!({"title": "C", "status": "review"})), "").unwrap().id;
        let snap = ws.scan();
        let (moved, seen) = moved_into_review(&seen, &snap.records);
        assert_eq!(moved.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), vec![a.as_str()], "{b} stayed, {c} is new");
        // A reload with nothing changed: no second notice.
        let snap = ws.scan();
        assert!(moved_into_review(&seen, &snap.records).0.is_empty());
    }

    #[test]
    fn reading_a_file_is_not_a_change() {
        use notify::event::{CreateKind, DataChange, RemoveKind, RenameMode};
        assert!(!is_change(&EventKind::Access(AccessKind::Open(AccessMode::Any))));
        assert!(!is_change(&EventKind::Access(AccessKind::Close(AccessMode::Read))));
        assert!(!is_change(&EventKind::Modify(ModifyKind::Metadata(MetadataKind::AccessTime))));
        assert!(is_change(&EventKind::Access(AccessKind::Close(AccessMode::Write))));
        assert!(is_change(&EventKind::Create(CreateKind::File)));
        assert!(is_change(&EventKind::Modify(ModifyKind::Data(DataChange::Any))));
        assert!(is_change(&EventKind::Modify(ModifyKind::Name(RenameMode::Both))));
        assert!(is_change(&EventKind::Remove(RemoveKind::File)));
        assert!(is_change(&EventKind::Any));
    }
}

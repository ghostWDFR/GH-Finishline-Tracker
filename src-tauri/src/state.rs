//! Process-wide app state shared by Tauri commands, the file watcher and the MCP server.

use crate::mcp::{self, tools::norm_repo, Activity, Host};
use crate::notice::Notices;
use crate::reminders;
use crate::i18n::Lang;
use crate::settings::{self, Settings};
use crate::workspace::Workspace;
use anyhow::{anyhow, Result};
use notify_debouncer_mini::{new_debouncer, notify::RecursiveMode, DebounceEventResult, Debouncer};
use parking_lot::{Mutex, RwLock};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

pub const EV_CHANGED: &str = "workspace://changed";
pub const EV_ACTIVITY: &str = "mcp://activity";

type Watcher = Debouncer<notify_debouncer_mini::notify::RecommendedWatcher>;

pub struct AppState {
    pub settings: RwLock<Settings>,
    pub workspace: RwLock<Option<Arc<Workspace>>>,
    pub activity: Mutex<VecDeque<Activity>>,
    pub app: OnceLock<AppHandle>,
    pub mcp: Mutex<Option<mcp::http::ServerHandle>>,
    pub mcp_error: Mutex<Option<String>>,
    pub notices: Notices,
    watcher: Mutex<Option<Watcher>>,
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
        self.watch(ws.clone());
        Ok(ws)
    }

    fn watch(self: &Arc<Self>, ws: Arc<Workspace>) {
        *self.watcher.lock() = None;
        let me = Arc::downgrade(self);
        let ws2 = ws.clone();
        let deb = new_debouncer(Duration::from_millis(250), move |res: DebounceEventResult| {
            let Some(state) = me.upgrade() else { return };
            let Ok(events) = res else { return };
            let mut paths: Vec<String> = Vec::new();
            for ev in events {
                let p = &ev.path;
                let s = p.to_string_lossy();
                let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                if s.contains("\\.git\\") || s.contains("/.git/") || name.starts_with(crate::fsutil::TMP_PREFIX) {
                    continue;
                }
                let relevant = name.to_lowercase().ends_with(".md") || p.extension().is_none();
                if !relevant || ws2.was_self_write(p) {
                    continue;
                }
                paths.push(crate::fsutil::display(p.strip_prefix(&ws2.root).unwrap_or(p)));
            }
            if !paths.is_empty() {
                paths.sort();
                paths.dedup();
                state.emit(EV_CHANGED, json!({"paths": paths, "source": "external"}));
            }
        });
        match deb {
            Ok(mut d) => {
                if let Err(e) = d.watcher().watch(&ws.root, RecursiveMode::Recursive) {
                    eprintln!("watch failed: {e}");
                }
                *self.watcher.lock() = Some(d);
            }
            Err(e) => eprintln!("watcher failed: {e}"),
        }
    }

    /// Shows a notice in the corner of the screen; a click on it opens `view` in the main window.
    pub fn notify(&self, title: String, text: String, view: Option<&str>) {
        if let Some(app) = self.app.get() {
            self.notices.push(app, title, text, view.map(str::to_string));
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
        let found = reminders::due(&ws.scan().records, today, &options);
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
        Ok(mcp::tools::Ctx { ws, approved_repos: approved })
    }

    fn record(&self, a: Activity) {
        if let Some(st) = self.0.upgrade() {
            let payload = serde_json::to_value(&a).unwrap_or(Value::Null);
            if a.ok && a.tool == "create_report" && st.settings.read().notify_reports && !st.window_in_front() {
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
        }
    }
}

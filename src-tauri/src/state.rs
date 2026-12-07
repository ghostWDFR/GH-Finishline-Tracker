//! Process-wide app state shared by Tauri commands, the file watcher and the MCP server.

use crate::mcp::{self, tools::norm_repo, Activity, Host};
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
use tauri::{AppHandle, Emitter};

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

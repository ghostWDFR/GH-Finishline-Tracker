//! Portable application settings.
//!
//! The app never writes to the system drive's AppData. The only thing next to the executable
//! is a `gh-finishline-data` folder with `settings.json`; moving the exe moves its settings with
//! it. Only machine-local preferences live here; all user content lives in the workspace folder.
//!
//! Versions before 1.1 drew the interface in a webview and kept its throw-away data in a hidden
//! `.webview` folder inside `gh-finishline-data`; a folder they left behind is removed at start.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const DEFAULT_MCP_PORT: u16 = 7419;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Absolute path of the active workspace folder.
    pub workspace: Option<String>,
    /// Recently opened workspaces, newest first.
    pub recent_workspaces: Vec<String>,
    /// Port of the local MCP HTTP endpoint (bound to 127.0.0.1 only).
    pub mcp_port: u16,
    /// Whether the MCP HTTP endpoint starts with the app. Off until the owner starts the server.
    pub mcp_enabled: bool,
    /// Access token of the MCP HTTP endpoint: a request without it is refused. Empty until the
    /// server is started for the first time. Kept here, outside the workspace, so it is never
    /// synced or shown to an agent.
    pub mcp_token: String,
    /// UI theme preset id, e.g. "dark", "light", "midnight" (the list is in `ui/theme.rs`).
    pub theme: String,
    /// Language of the interface: one of `i18n::LANGUAGES`.
    pub language: String,
    /// Command used to open a repository in an editor, e.g. "code".
    pub editor_command: String,
    /// Repository folders the owner allowed agents to READ through MCP. Kept here (outside the
    /// workspace) so that editing a Markdown file can never grant an agent access.
    pub approved_repos: Vec<String>,
    /// Anonymous (screen-sharing) mode: when on, projects listed below are blurred everywhere in the UI.
    pub anonymous_mode: bool,
    /// Project ids hidden while anonymous mode is on.
    pub anonymous_projects: Vec<String>,
    /// Per workspace (the key is its folder, as in `workspace`): the money pages (`subscriptions`,
    /// `income`, `expenses`) the owner chose to keep readable in anonymous mode. They are blurred
    /// by default, so only the exceptions are kept: a workspace that is not listed, or a settings
    /// file from an older version, hides them all.
    pub anonymous_shown: std::collections::BTreeMap<String, Vec<String>>,
    /// Last view of the Tasks page: "board" | "list" | "calendar".
    pub tasks_view: String,
    /// Chart style of the subscription spending panel: "bars" | "line".
    pub spending_chart: String,
    /// The sidebar is folded away; its tab on the left edge brings it back.
    pub sidebar_collapsed: bool,
    /// Per workspace (the key is its folder, as in `workspace`): task statuses whose columns are
    /// not drawn on the Tasks page; their tasks stay as they are. A workspace that is not listed
    /// hides only Archived.
    pub hidden_columns: std::collections::BTreeMap<String, Vec<String>>,
    /// Closing the window keeps the program running, with an icon in the system tray. Off until
    /// the owner switches it on: a program that stays after its window is closed must be asked for.
    pub close_to_tray: bool,
    /// Notices in the corner of the screen (see `notice.rs`): tasks that are due or overdue.
    pub notify_tasks: bool,
    /// Notices about subscription payments that are close.
    pub notify_payments: bool,
    /// How many days ahead a payment is announced; it is announced once more on its day.
    pub notify_payment_days: u32,
    /// A notice when an agent wrote a report while the window was not in front.
    pub notify_reports: bool,
    /// A notice when a task moves into Review, from an agent or another program (`state.rs`).
    pub notify_review: bool,
    /// Per workspace (the key is its folder, as in `workspace`): projects whose notices are off.
    /// Nothing else about them changes; agents work on them as before.
    pub muted_projects: std::collections::BTreeMap<String, Vec<String>>,
    /// Global hotkey of the quick entry window (`quick.rs`), e.g. `Ctrl+Alt+Space`. Empty: off,
    /// as it is until the owner chooses one: listening to keys outside the window must be asked for.
    pub quick_entry_shortcut: String,
    /// Reminders that were already shown (`reminders::Reminder::key`), so each appears once.
    pub reminders_shown: Vec<String>,
}

/// The longest time ahead a payment can be announced.
pub const MAX_PAYMENT_NOTICE_DAYS: u32 = 14;

impl Default for Settings {
    fn default() -> Self {
        Self {
            workspace: None,
            recent_workspaces: Vec::new(),
            mcp_port: DEFAULT_MCP_PORT,
            mcp_enabled: false,
            mcp_token: String::new(),
            theme: "dark".into(),
            language: "en".into(),
            editor_command: "code".into(),
            approved_repos: Vec::new(),
            anonymous_mode: false,
            anonymous_projects: Vec::new(),
            anonymous_shown: Default::default(),
            tasks_view: "board".into(),
            spending_chart: "bars".into(),
            sidebar_collapsed: false,
            hidden_columns: Default::default(),
            close_to_tray: false,
            notify_tasks: true,
            notify_payments: true,
            notify_payment_days: 1,
            quick_entry_shortcut: String::new(),
            notify_review: true,
            muted_projects: Default::default(),
            notify_reports: true,
            reminders_shown: Vec::new(),
        }
    }
}

/// Name of the folder next to the executable that holds `settings.json`.
pub const DATA_DIR_NAME: &str = "gh-finishline-data";
/// Folder name used by v0.1.0; migrated on first start.
const LEGACY_DATA_DIR_NAME: &str = "finishline-data";
/// Hidden webview folder of versions before 1.1, inside the data folder.
const WEBVIEW_DIR_NAME: &str = ".webview";

/// The program as the owner sees it: the file, and on macOS the `.app` folder it lies in.
pub fn program() -> std::io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    Ok(if cfg!(target_os = "macos") { app_of(&exe).unwrap_or(exe) } else { exe })
}

/// `X.app` of `X.app/Contents/MacOS/program`.
fn app_of(exe: &Path) -> Option<PathBuf> {
    let inside = exe.parent().filter(|p| p.ends_with("Contents/MacOS"))?;
    inside.parent()?.parent().filter(|p| p.extension().is_some_and(|e| e == "app")).map(Path::to_path_buf)
}

/// macOS starts a downloaded program that was never moved from a temporary read-only folder.
/// Settings cannot be kept there.
#[cfg(target_os = "macos")]
pub fn is_translocated() -> bool {
    std::env::current_exe().is_ok_and(|p| p.to_string_lossy().contains("/AppTranslocation/"))
}

fn exe_dir() -> PathBuf {
    let exe = program().unwrap_or_else(|_| PathBuf::from("."));
    exe.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."))
}

/// Folder next to the program that holds the settings.
pub fn data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("FINISHLINE_DATA_DIR") {
        return PathBuf::from(custom);
    }
    exe_dir().join(DATA_DIR_NAME)
}

/// Removes the webview folder a version before 1.1 may have left.
pub fn remove_webview_dir() {
    let _ = std::fs::remove_dir_all(data_dir().join(WEBVIEW_DIR_NAME));
}

/// Moves settings from the old `finishline-data` folder next to the exe and removes the old
/// WebView cache there. Does nothing when a custom data folder is set.
pub fn migrate_legacy() {
    if std::env::var_os("FINISHLINE_DATA_DIR").is_some() {
        return;
    }
    let base = exe_dir();
    migrate_legacy_in(&base.join(LEGACY_DATA_DIR_NAME), &base.join(DATA_DIR_NAME));
}

fn migrate_legacy_in(old: &Path, new: &Path) {
    if !old.is_dir() {
        return;
    }
    let old_settings = old.join("settings.json");
    let new_settings = new.join("settings.json");
    if old_settings.is_file() && !new_settings.exists() {
        if std::fs::create_dir_all(new).is_err() || std::fs::copy(&old_settings, &new_settings).is_err() {
            return; // keep the old folder untouched if the copy failed
        }
    }
    let _ = std::fs::remove_dir_all(old.join("webview"));
    if new_settings.is_file() {
        let _ = std::fs::remove_file(&old_settings);
    }
    // Only removes the folder when nothing else (user files) is left in it.
    let _ = std::fs::remove_dir(old);
}

/// A new access token for the MCP HTTP endpoint: 32 random bytes from the system, as hex.
pub fn new_mcp_token() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("the system gave no random bytes for the access token: {e}"))?;
    Ok(hex::encode(bytes))
}

pub fn settings_path() -> PathBuf {
    data_dir().join("settings.json")
}

pub fn load() -> Settings {
    std::fs::read_to_string(settings_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(settings: &Settings) -> Result<()> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir)?;
    let json = serde_json::to_string_pretty(settings)?;
    crate::fsutil::atomic_write(&settings_path(), json.as_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_macos_the_program_is_the_app_folder() {
        assert_eq!(app_of(Path::new("/Applications/GH.app/Contents/MacOS/gh")), Some(PathBuf::from("/Applications/GH.app")));
        assert_eq!(app_of(Path::new("/home/me/tools/gh")), None);
    }

    #[test]
    fn migrates_legacy_folder() {
        let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let old = tmp.path().join(LEGACY_DATA_DIR_NAME);
        let new = tmp.path().join(DATA_DIR_NAME);
        std::fs::create_dir_all(old.join("webview/EBWebView")).unwrap();
        std::fs::write(old.join("webview/EBWebView/LOG"), "x").unwrap();
        std::fs::write(old.join("settings.json"), r#"{"theme":"light"}"#).unwrap();

        migrate_legacy_in(&old, &new);

        assert!(!old.exists());
        assert_eq!(std::fs::read_to_string(new.join("settings.json")).unwrap(), r#"{"theme":"light"}"#);
    }

    #[test]
    fn migration_keeps_newer_settings_and_user_files() {
        let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let old = tmp.path().join(LEGACY_DATA_DIR_NAME);
        let new = tmp.path().join(DATA_DIR_NAME);
        std::fs::create_dir_all(old.join("webview")).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(old.join("settings.json"), "old").unwrap();
        std::fs::write(old.join("notes.txt"), "mine").unwrap();
        std::fs::write(new.join("settings.json"), "new").unwrap();

        migrate_legacy_in(&old, &new);

        assert_eq!(std::fs::read_to_string(new.join("settings.json")).unwrap(), "new");
        assert!(old.join("notes.txt").is_file());
        assert!(!old.join("webview").exists());
        assert!(!old.join("settings.json").exists());
    }

    #[test]
    fn mcp_http_is_off_and_has_no_token_until_started() {
        let s = Settings::default();
        assert!(!s.mcp_enabled);
        assert!(s.mcp_token.is_empty());
        // A settings file written before the token existed keeps the owner's choice.
        let old: Settings = serde_json::from_str(r#"{"mcp_enabled":true}"#).unwrap();
        assert!(old.mcp_enabled);
        assert!(old.mcp_token.is_empty());
    }

    #[test]
    fn mcp_tokens_are_long_and_differ() {
        let a = new_mcp_token().unwrap();
        let b = new_mcp_token().unwrap();
        assert_eq!(a.len(), 64);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }

    #[test]
    fn the_program_does_not_stay_in_the_tray_unless_asked() {
        let s: Settings = serde_json::from_str(r#"{"theme":"light"}"#).unwrap();
        assert!(!s.close_to_tray);
        assert!(s.notify_tasks && s.notify_payments && s.notify_reports);
        assert_eq!(s.notify_payment_days, 1);
    }

    #[test]
    fn old_settings_without_tasks_view_load() {
        let s: Settings = serde_json::from_str(r#"{"theme":"light"}"#).unwrap();
        assert_eq!(s.tasks_view, "board");
        assert_eq!(s.language, "en");
        assert!(!s.sidebar_collapsed);
        assert!(s.hidden_columns.is_empty());
    }
}

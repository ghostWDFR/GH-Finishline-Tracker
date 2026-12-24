//! GH Finishline Tracker — filesystem-first developer workspace.

pub mod agent_log;
pub mod agent_rules;
pub mod cli;
pub mod commands;
pub mod finance;
pub mod frontmatter;
pub mod fsutil;
pub mod git;
pub mod i18n;
pub mod importer;
pub mod mcp;
pub mod notice;
pub mod quick;
pub mod rules;
pub mod transfer;
pub mod reminders;
pub mod repo;
pub mod schema;
pub mod settings;
pub mod state;
pub mod tray;
pub mod update;
#[cfg(target_os = "linux")]
pub mod vblank;
pub mod workspace;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

/// Reminders are looked for shortly after the start, when the window has settled, and then at
/// this interval, so a day that begins while the program runs is noticed too.
const REMINDERS_AFTER_START: Duration = Duration::from_secs(10);
const REMINDERS_EVERY: Duration = Duration::from_secs(60 * 60);
/// How often the "if - then" rules look at the workspace (`rules.rs`).
const RULES_EVERY: Duration = Duration::from_secs(5 * 60);

pub fn run_app() {
    // WebKitGTK draws through DMA-BUF by default. In virtual machines without 3D acceleration and
    // with some graphics drivers that path fails, and the window stays blank or the program quits
    // at start. The plain path works everywhere and is fast enough for this interface. A value the
    // user set in the environment is kept.
    #[cfg(target_os = "linux")]
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
    // Before the state loads settings: pick up settings from the v0.1.0 data folder.
    settings::migrate_legacy();
    // Leftovers of an installed update: the previous program file and the downloaded archive.
    update::cleanup();
    let state = state::AppState::new();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(quick::plugin())
        .manage(state.clone())
        .setup(move |app| {
            let _ = state.app.set(app.handle().clone());
            // WebView2 needs a user-data folder on disk. Keep it out of AppData on the system
            // drive and out of sight: a hidden, private-mode folder that is deleted on exit.
            let webview_dir = settings::prepare_webview_dir()?;
            WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("GH Finishline Tracker")
                .inner_size(1440.0, 900.0)
                .min_inner_size(1080.0, 680.0)
                .decorations(false)
                .shadow(true)
                .center()
                .visible(true)
                .data_directory(webview_dir)
                .incognito(true)
                .build()?;
            // Reopen the last workspace.
            let last = state.settings.read().workspace.clone();
            if let Some(p) = last {
                let p = PathBuf::from(p);
                if workspace::Workspace::is_initialized(&p) {
                    if let Err(e) = state.open_workspace(&p) {
                        eprintln!("could not reopen workspace: {e}");
                    }
                }
            }
            let st = state.clone();
            tauri::async_runtime::spawn(async move { st.restart_mcp().await });
            let hotkey = state.settings.read().quick_entry_shortcut.clone();
            if let Err(e) = quick::apply(app.handle(), &hotkey) {
                eprintln!("{e}");
            }
            if state.settings.read().close_to_tray {
                // Without a tray the window simply closes as before.
                if let Err(e) = tray::apply(app.handle(), true) {
                    eprintln!("{e}");
                }
            }
            // The rules the owner switched on run soon after the start and then every few minutes.
            let st = state.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(REMINDERS_AFTER_START).await;
                loop {
                    let st = st.clone();
                    let _ = tauri::async_runtime::spawn_blocking(move || st.run_rules()).await;
                    tokio::time::sleep(RULES_EVERY).await;
                }
            });
            let st = state.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(REMINDERS_AFTER_START).await;
                loop {
                    let st = st.clone();
                    // The check reads the whole workspace from disk.
                    let _ = tauri::async_runtime::spawn_blocking(move || st.check_reminders()).await;
                    tokio::time::sleep(REMINDERS_EVERY).await;
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            let app = window.app_handle();
            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    let to_tray = app.state::<Arc<state::AppState>>().settings.read().close_to_tray;
                    if to_tray && tray::active(app) {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
                // The notice window must not keep the program alive after the main one is gone.
                WindowEvent::Destroyed => app.exit(0),
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::inspect_folder,
            commands::open_workspace,
            commands::close_workspace,
            commands::snapshot,
            commands::get_schema,
            commands::create_record,
            commands::update_record,
            commands::move_task,
            commands::move_group,
            commands::delete_record,
            commands::repair_workspace,
            commands::update_workspace_config,
            commands::search,
            commands::subscription_summary,
            commands::subscription_spending,
            commands::income_summary,
            commands::expense_summary,
            commands::rename_repository,
            commands::repo_status,
            commands::repo_commits,
            commands::repo_task_refs,
            commands::repo_todo_markers,
            commands::repo_activity,
            commands::repo_remote_check,
            commands::repo_docs,
            commands::repo_read_doc,
            commands::set_repo_access,
            commands::path_info,
            commands::ws_git,
            commands::mcp_activity,
            commands::agent_log_days,
            commands::agent_log_day,
            commands::mcp_configure,
            commands::mcp_new_token,
            commands::save_preferences,
            commands::set_background,
            commands::notices,
            commands::set_quick_entry,
            commands::set_project_muted,
            commands::template_info,
            commands::export_workspace,
            commands::import_plan,
            commands::import_apply,
            commands::template_create,
            commands::rules_get,
            commands::rules_set,
            commands::quick_entry_hide,
            commands::quick_entry_added,
            commands::notice_dismiss,
            commands::notice_open,
            commands::open_in_editor,
            commands::open_terminal,
            commands::import_obsidian,
            commands::set_anonymous,
            commands::check_update,
            commands::download_update,
            commands::install_update,
        ])
        .build(tauri::generate_context!())
        .expect("error while building GH Finishline Tracker")
        .run(|_app, event| {
            if let tauri::RunEvent::Exit = event {
                settings::cleanup_webview_dir();
                // After the webview folder is gone, so the new version does not lose its own.
                update::relaunch_if_updated();
            }
        });
}

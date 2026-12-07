//! GH Finishline Tracker — filesystem-first developer workspace.

pub mod agent_rules;
pub mod cli;
pub mod commands;
pub mod finance;
pub mod frontmatter;
pub mod fsutil;
pub mod git;
pub mod importer;
pub mod mcp;
pub mod repo;
pub mod schema;
pub mod settings;
pub mod state;
pub mod update;
pub mod workspace;

use std::path::PathBuf;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

pub fn run_app() {
    // Before the state loads settings: pick up settings from the v0.1.0 data folder.
    settings::migrate_legacy();
    // Leftovers of an installed update: the previous program file and the downloaded archive.
    update::cleanup();
    let state = state::AppState::new();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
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
            let _ = app.get_webview_window("main");
            Ok(())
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
            commands::repo_activity,
            commands::repo_remote_check,
            commands::repo_docs,
            commands::repo_read_doc,
            commands::set_repo_access,
            commands::path_info,
            commands::ws_git,
            commands::mcp_activity,
            commands::mcp_configure,
            commands::mcp_new_token,
            commands::save_preferences,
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

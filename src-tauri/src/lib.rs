//! GH Finishline Tracker — filesystem-first developer workspace.

pub mod agent_log;
pub mod agent_rules;
pub mod cli;
pub mod commands;
pub mod finance;
pub mod frontmatter;
pub mod desk;
pub mod fsutil;
pub mod git;
pub mod i18n;
pub mod icon;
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
pub mod ui;
#[cfg(windows)]
pub mod win_loop;
pub mod workspace;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// Reminders are looked for shortly after the start, when the window has settled, and then at
/// this interval, so a day that begins while the program runs is noticed too.
const REMINDERS_AFTER_START: Duration = Duration::from_secs(10);
const REMINDERS_EVERY: Duration = Duration::from_secs(60 * 60);
/// How often the "if - then" rules look at the workspace (`rules.rs`).
const RULES_EVERY: Duration = Duration::from_secs(5 * 60);

pub fn run_app() {
    #[cfg(target_os = "macos")]
    if settings::is_translocated() {
        rfd::MessageDialog::new()
            .set_title("GH Finishline Tracker")
            .set_description("macOS started the program from a temporary folder, where it cannot keep its settings. Move \"GH Finishline Tracker\" to another folder in Finder, such as Applications or your home folder, and open it there.")
            .show();
        return;
    }
    // Before the state loads settings: pick up settings from the v0.1.0 data folder.
    settings::migrate_legacy();
    settings::remove_webview_dir();
    // Leftovers of an installed update: the previous program file and the downloaded archive.
    update::cleanup();
    let state = state::AppState::new();
    // Reopen the last workspace.
    let last = state.settings.read().workspace.clone().map(PathBuf::from);
    if let Some(p) = last.filter(|p| workspace::Workspace::is_initialized(p)) {
        if let Err(e) = state.open_workspace(&p) {
            eprintln!("could not reopen workspace: {e}");
        }
    }
    let st = state.clone();
    state.rt.spawn(async move { st.restart_mcp().await });
    let hotkey = state.settings.read().quick_entry_shortcut.clone();
    if let Err(e) = quick::apply(&state, &hotkey) {
        eprintln!("{e}");
    }
    if state.settings.read().close_to_tray {
        // Without a tray the window simply closes as before.
        if let Err(e) = tray::apply(&state, true) {
            eprintln!("{e}");
        }
    }
    // The rules the owner switched on run soon after the start and then every few minutes.
    every(&state, RULES_EVERY, |st| st.run_rules());
    // The check reads the whole workspace from disk.
    every(&state, REMINDERS_EVERY, |st| st.check_reminders());

    ui::run(&state);

    let _ = tray::apply(&state, false);
    update::relaunch_if_updated();
}

/// Runs `work` shortly after the start and then at this interval, away from the windows.
fn every(state: &Arc<state::AppState>, interval: Duration, work: fn(&state::AppState)) {
    let st = state.clone();
    state.rt.spawn(async move {
        tokio::time::sleep(REMINDERS_AFTER_START).await;
        loop {
            let st = st.clone();
            let _ = tokio::task::spawn_blocking(move || work(&st)).await;
            tokio::time::sleep(interval).await;
        }
    });
}

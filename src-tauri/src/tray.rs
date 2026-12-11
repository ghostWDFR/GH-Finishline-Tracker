//! The system tray icon. It exists only while "Keep running in the tray" is on in Settings:
//! closing the window then hides it, and the icon brings it back.

use crate::i18n::Lang;
use tauri::menu::MenuBuilder;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

const ID: &str = "main";
/// Sent to the main window by the "New task" item of the tray menu.
pub const EV_NEW_TASK: &str = "tray://new-task";

/// Shows the main window again and gives it the focus.
pub fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Is the tray icon there? Without it a hidden window could not be brought back.
pub fn active(app: &AppHandle) -> bool {
    app.tray_by_id(ID).is_some()
}

/// Adds or removes the tray icon. Fails with a message for the owner when the system has no tray.
pub fn apply(app: &AppHandle, on: bool) -> Result<(), String> {
    if !on {
        app.remove_tray_by_id(ID);
        return Ok(());
    }
    if active(app) {
        return Ok(());
    }
    // On Linux the tray library is loaded when the icon is created, and a system without it
    // makes that code panic instead of returning an error.
    let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| build(app)));
    match built {
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) => Err(format!("The tray icon could not be created: {e}")),
        Err(_) => Err("This system has no tray the program can use. On Linux, install libayatana-appindicator3.".into()),
    }
}

fn build(app: &AppHandle) -> tauri::Result<()> {
    let lang = app.try_state::<std::sync::Arc<crate::state::AppState>>().map(|s| Lang::of(&s.settings.read().language)).unwrap_or(Lang::En);
    let menu = MenuBuilder::new(app).text("open", lang.tray_open()).text("new-task", lang.tray_new_task()).separator().text("quit", lang.tray_quit()).build()?;
    let mut tray = TrayIconBuilder::with_id(ID)
        .tooltip("GH Finishline Tracker")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_main(app),
            "new-task" => {
                show_main(app);
                let _ = app.emit_to("main", EV_NEW_TASK, ());
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

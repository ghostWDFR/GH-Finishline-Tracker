//! Quick entry: a one-line window on top of everything, opened by a global hotkey that the owner
//! chooses in Settings ("fix the export !high @my-game tomorrow"). Off until a hotkey is chosen:
//! a program that listens to keys while it is not in front must be asked for.
//!
//! The window is made on the first press and then only hidden and shown again, so it appears at
//! once. It uses the same private webview folder as the main window (never the user profile).

use anyhow::{anyhow, Result};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

/// Label of the quick entry window.
pub const WINDOW: &str = "quick";
/// Sent to the window each time it is shown: it clears the line and takes the focus.
pub const EV_SHOW: &str = "quick://show";
/// Size of the window in points. `QuickEntryWindow.tsx` fills it.
const WIDTH: f64 = 620.0;
const HEIGHT: f64 = 124.0;

/// The plugin, with what a press of the hotkey does.
pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                if let Err(e) = toggle(app) {
                    eprintln!("quick entry: {e}");
                }
            }
        })
        .build()
}

/// Listens to `shortcut` from now on, instead of the hotkey before; an empty one listens to none.
/// A hotkey the system or another program already holds is refused with a message that says so.
pub fn apply(app: &AppHandle, shortcut: &str) -> Result<()> {
    let keys = app.global_shortcut();
    keys.unregister_all().map_err(|e| anyhow!("{e}"))?;
    let shortcut = shortcut.trim();
    if shortcut.is_empty() {
        return Ok(());
    }
    keys.register(shortcut).map_err(|e| anyhow!("the hotkey {shortcut} cannot be used: {e}. Another program may already use it; choose another one."))
}

/// Shows the window in the middle of the screen, or hides it when it is in front already.
pub fn toggle(app: &AppHandle) -> Result<()> {
    if let Some(w) = app.get_webview_window(WINDOW) {
        if w.is_visible()? && w.is_focused()? {
            w.hide()?;
            return Ok(());
        }
        w.center()?;
        w.show()?;
        w.set_focus()?;
        w.emit(EV_SHOW, ())?;
        return Ok(());
    }
    WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App("index.html".into()))
        .title("GH Finishline Tracker")
        .inner_size(WIDTH, HEIGHT)
        .center()
        .decorations(false)
        .resizable(false)
        .shadow(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(true)
        .data_directory(crate::settings::webview_dir())
        .incognito(true)
        .build()?;
    Ok(())
}

/// Hides the window (Escape, a task added, the window left).
pub fn hide(app: &AppHandle) -> Result<()> {
    if let Some(w) = app.get_webview_window(WINDOW) {
        w.hide()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use tauri_plugin_global_shortcut::Shortcut;

    /// Settings record a hotkey with the browser's key codes (`KeyboardEvent.code`).
    #[test]
    fn hotkeys_recorded_in_settings_are_understood() {
        for keys in ["Ctrl+Alt+Space", "Ctrl+Alt+KeyQ", "Ctrl+Shift+Digit1", "Alt+Super+F5", "Ctrl+Backquote", "Ctrl+Alt+Comma"] {
            assert!(keys.parse::<Shortcut>().is_ok(), "{keys}");
        }
    }
}

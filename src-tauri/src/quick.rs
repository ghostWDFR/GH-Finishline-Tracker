//! Quick entry: a one-line window on top of everything, opened by a global hotkey that the owner
//! chooses in Settings ("fix the export !high @my-game tomorrow"). Off until a hotkey is chosen:
//! a program that listens to keys while it is not in front must be asked for.
//!
//! This module holds the hotkey; the window is `ui::quick`.

use crate::desk::Desk;
use crate::state::AppState;
use anyhow::{anyhow, Result};
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::cell::RefCell;
use std::sync::Arc;

thread_local! {
    /// The manager and the hotkey it holds. Lives on one thread (see `on_thread`).
    static KEYS: RefCell<Option<(GlobalHotKeyManager, Option<HotKey>)>> = const { RefCell::new(None) };
}

/// Listens to `shortcut` from now on, instead of the hotkey before; an empty one listens to none.
/// A hotkey the system or another program already holds is refused with a message that says so.
pub fn apply(state: &Arc<AppState>, shortcut: &str) -> Result<()> {
    let shortcut = shortcut.trim().to_string();
    let desk = state.desk.clone();
    on_thread(move || listen(desk, &shortcut))
}

fn listen(desk: Arc<Desk>, shortcut: &str) -> Result<()> {
    KEYS.with(|keys| {
        let mut keys = keys.borrow_mut();
        if keys.is_none() {
            if shortcut.is_empty() {
                return Ok(());
            }
            let manager = GlobalHotKeyManager::new().map_err(|e| anyhow!("this system gives the program no global hotkeys: {e}"))?;
            GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
                if e.state() == HotKeyState::Pressed {
                    desk.quick_entry();
                }
            }));
            *keys = Some((manager, None));
        }
        let Some((manager, held)) = keys.as_mut() else { return Ok(()) };
        if let Some(old) = held.take() {
            manager.unregister(old).map_err(|e| anyhow!("{e}"))?;
        }
        if shortcut.is_empty() {
            return Ok(());
        }
        let refuse = |e: String| anyhow!("the hotkey {shortcut} cannot be used: {e}. Another program may already use it; choose another one.");
        let key: HotKey = shortcut.parse().map_err(|e| refuse(format!("{e}")))?;
        manager.register(key).map_err(|e| refuse(e.to_string()))?;
        *held = Some(key);
        Ok(())
    })
}

/// The manager must stay on the thread that made it; on Windows that thread needs a message loop.
#[cfg(windows)]
fn on_thread(f: impl FnOnce() -> Result<()> + Send + 'static) -> Result<()> {
    crate::win_loop::run(f)
}

/// macOS takes hotkeys only from the main thread, the one that draws the windows.
#[cfg(target_os = "macos")]
fn on_thread(f: impl FnOnce() -> Result<()> + Send + 'static) -> Result<()> {
    if objc2::MainThreadMarker::new().is_some() {
        return f();
    }
    let (tx, rx) = std::sync::mpsc::channel();
    dispatch2::DispatchQueue::main().exec_async(move || drop(tx.send(f())));
    rx.recv().unwrap_or_else(|_| Err(anyhow!("the hotkeys have stopped working; restart the program")))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn on_thread(f: impl FnOnce() -> Result<()> + Send + 'static) -> Result<()> {
    use std::sync::mpsc::{channel, Sender};
    use std::sync::OnceLock;
    type Job = Box<dyn FnOnce() + Send>;
    static THREAD: OnceLock<parking_lot::Mutex<Sender<Job>>> = OnceLock::new();
    let jobs = THREAD.get_or_init(|| {
        let (tx, rx) = channel::<Job>();
        std::thread::spawn(move || rx.into_iter().for_each(|job| job()));
        parking_lot::Mutex::new(tx)
    });
    let (tx, rx) = channel();
    let _ = jobs.lock().send(Box::new(move || drop(tx.send(f()))));
    rx.recv().unwrap_or_else(|_| Err(anyhow!("the hotkeys have stopped working; restart the program")))
}

#[cfg(test)]
mod tests {
    use global_hotkey::hotkey::HotKey;

    /// Settings record a hotkey with the names of `KeyboardEvent.code`.
    #[test]
    fn hotkeys_recorded_in_settings_are_understood() {
        for keys in ["Ctrl+Alt+Space", "Ctrl+Alt+KeyQ", "Ctrl+Shift+Digit1", "Alt+Super+F5", "Ctrl+Backquote", "Ctrl+Alt+Comma"] {
            assert!(keys.parse::<HotKey>().is_ok(), "{keys}");
        }
    }
}

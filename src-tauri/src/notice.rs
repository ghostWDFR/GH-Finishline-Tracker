//! Notices: short messages in a small window in the corner of the screen, shown while the main
//! window is hidden or in the background.
//!
//! The window is drawn by the app itself. System notifications need the program to be registered
//! in the system (a shortcut or a registry entry), and a portable program leaves no such traces.
//! The window never takes the keyboard focus, so it does not interrupt typing in another program.

use parking_lot::Mutex;
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindowBuilder};

/// Label of the notice window.
pub const WINDOW: &str = "notice";
/// Sent to the notice window when the list of notices changed.
pub const EV_CHANGED: &str = "notice://changed";
/// Sent to the main window when a notice was clicked; the payload is the section to open.
pub const EV_OPEN: &str = "notice://open";

/// Notices on screen at once; an older one gives way to a new one.
const MAX: usize = 4;
/// Size of the window in points. `NoticeWindow.tsx` draws rows of the same height.
const WIDTH: f64 = 360.0;
const ROW: f64 = 72.0;
/// Distance from the edges of the screen's work area.
const MARGIN: f64 = 16.0;

#[derive(Debug, Clone, Serialize)]
pub struct Notice {
    pub id: u64,
    pub title: String,
    pub text: String,
    /// App section a click opens, e.g. `tasks`.
    pub view: Option<String>,
}

#[derive(Default)]
pub struct Notices {
    list: Mutex<Vec<Notice>>,
    next_id: AtomicU64,
    /// One change of the window at a time: two notices in a row must not create two windows.
    window: Mutex<()>,
}

impl Notices {
    pub fn list(&self) -> Vec<Notice> {
        self.list.lock().clone()
    }

    pub fn push(&self, app: &AppHandle, title: String, text: String, view: Option<String>) {
        {
            let mut list = self.list.lock();
            let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
            list.push(Notice { id, title, text, view });
            let extra = list.len().saturating_sub(MAX);
            list.drain(..extra);
        }
        self.refresh(app);
    }

    /// Removes a notice and returns it, if it was still there.
    pub fn dismiss(&self, app: &AppHandle, id: u64) -> Option<Notice> {
        let removed = {
            let mut list = self.list.lock();
            list.iter().position(|n| n.id == id).map(|i| list.remove(i))
        };
        if removed.is_some() {
            self.refresh(app);
        }
        removed
    }

    /// Brings the window in line with the list: opens it, resizes it, or closes it when the list
    /// is empty. Runs on its own thread, because a window cannot be created from a command.
    fn refresh(&self, app: &AppHandle) {
        let app = app.clone();
        std::thread::spawn(move || {
            let Some(state) = app.try_state::<std::sync::Arc<crate::state::AppState>>() else {
                return;
            };
            let _one_at_a_time = state.notices.window.lock();
            let count = state.notices.list.lock().len();
            if let Err(e) = show(&app, count) {
                eprintln!("could not show the notice window: {e}");
            }
        });
    }
}

fn show(app: &AppHandle, count: usize) -> tauri::Result<()> {
    let open = app.get_webview_window(WINDOW);
    if count == 0 {
        return open.map(|w| w.close()).unwrap_or(Ok(()));
    }
    let height = ROW * count as f64;
    // Bottom right corner of the main screen, above the taskbar.
    let (x, y) = match app.primary_monitor()? {
        Some(screen) => {
            let scale = screen.scale_factor();
            let area = screen.work_area();
            let right = (area.position.x as f64 + area.size.width as f64) / scale;
            let bottom = (area.position.y as f64 + area.size.height as f64) / scale;
            (right - WIDTH - MARGIN, bottom - height - MARGIN)
        }
        None => (MARGIN, MARGIN),
    };
    if let Some(window) = open {
        window.set_size(LogicalSize::new(WIDTH, height))?;
        window.set_position(LogicalPosition::new(x, y))?;
        return window.emit(EV_CHANGED, ());
    }
    WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App("index.html".into()))
        .title("GH Finishline Tracker")
        .inner_size(WIDTH, height)
        .position(x, y)
        .decorations(false)
        .resizable(false)
        .shadow(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        // The same private data folder as the main window: a webview without one would create
        // its own in the user profile.
        .data_directory(crate::settings::webview_dir())
        .incognito(true)
        .build()?;
    Ok(())
}

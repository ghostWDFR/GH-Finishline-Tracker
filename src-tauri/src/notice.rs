//! Notices: short messages in the corner of the screen, shown while the main window is closed or
//! in the background.
//!
//! On Linux they go to the notification service of the desktop (`org.freedesktop.Notifications`):
//! a program there cannot choose where its window stands, and the service needs no registration.
//! Elsewhere the program draws them in a small window of its own (`ui::notices`): system
//! notifications need it to be registered in the system (a shortcut or a registry entry), and a
//! portable program leaves no such traces. That window never takes the keyboard focus.

use crate::desk::{Desk, UiEvent};
use parking_lot::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// Notices on screen at once; an older one gives way to a new one.
#[cfg(not(target_os = "linux"))]
const MAX: usize = 4;

#[derive(Debug, Clone)]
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
}

impl Notices {
    pub fn list(&self) -> Vec<Notice> {
        self.list.lock().clone()
    }

    pub fn push(&self, desk: &std::sync::Arc<Desk>, title: String, text: String, view: Option<String>) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let notice = Notice { id, title, text, view };
        #[cfg(target_os = "linux")]
        let desk = desk.clone();
        #[cfg(target_os = "linux")]
        std::thread::spawn(move || {
            if let Err(e) = system(&notice, &desk) {
                eprintln!("could not show a notice: {e}");
            }
        });
        #[cfg(not(target_os = "linux"))]
        {
            let mut list = self.list.lock();
            list.push(notice);
            let extra = list.len().saturating_sub(MAX);
            list.drain(..extra);
            drop(list);
            desk.notices_changed();
        }
    }

    /// Removes a notice and returns it, if it was still there.
    pub fn dismiss(&self, id: u64) -> Option<Notice> {
        let mut list = self.list.lock();
        list.iter().position(|n| n.id == id).map(|i| list.remove(i))
    }
}

/// A notice was clicked: bring the main window to the front and open the section it is about.
pub fn open(desk: &Desk, notice: &Notice) {
    if let Some(view) = &notice.view {
        desk.emit(UiEvent::Open(view.clone()));
    }
    desk.show_main();
}

/// Hands the notice to the desktop and waits until it is clicked or gone.
#[cfg(target_os = "linux")]
fn system(notice: &Notice, desk: &Desk) -> anyhow::Result<()> {
    use notify_rust::Notification;
    /// How long the notice stays. The service may keep it in its history afterwards.
    const SHOWN_MS: i32 = 12_000;
    let mut n = Notification::new();
    n.appname("GH Finishline Tracker").summary(&notice.title).body(&escape(&notice.text)).timeout(SHOWN_MS).action("default", "Open");
    // The service reads the icon from a file; it lies with the settings, next to the program.
    if let Some(icon) = crate::icon::file() {
        n.icon(&icon.to_string_lossy());
    }
    n.show()?.wait_for_action(|action| {
        if action == "default" {
            open(desk, notice);
        }
    });
    Ok(())
}

/// The body of a desktop notification may carry simple markup, so the signs of markup are escaped.
#[cfg(target_os = "linux")]
fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

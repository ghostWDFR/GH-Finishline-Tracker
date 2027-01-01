//! The link between the core and the windows.
//!
//! The core never touches a window: it says what it wants (`show_main`, `quick_entry`, a notice)
//! and what happened (`emit`), and the thread that owns the windows acts on it. That thread runs
//! one window session at a time (`ui::run`). While the program lives in the tray there is no
//! session and no window at all: nothing is drawn and nothing of the interface stays in memory.

use crate::mcp::Activity;
use parking_lot::{Condvar, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};

/// What the main window is told.
#[derive(Debug, Clone)]
pub enum UiEvent {
    /// Files of the workspace changed; the text says who did it: "ui", "agent", "external", "git", "import".
    Changed(&'static str),
    /// An agent made a call.
    Activity(Activity),
    /// "New task" in the tray menu.
    NewTask,
    /// A notice was clicked: open this section (`tasks`, or `tasks:<id>` for one task).
    Open(String),
}

/// What the thread of the windows is asked for.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Wanted {
    pub main: bool,
    pub quick: bool,
    pub notices: bool,
    pub quit: bool,
}

#[derive(Default)]
struct Inner {
    wanted: Wanted,
    events: Vec<UiEvent>,
    /// The running session, so that it draws when something happens.
    session: Option<egui::Context>,
    main_open: bool,
}

#[derive(Default)]
pub struct Desk {
    inner: Mutex<Inner>,
    changed: Condvar,
    in_front: AtomicBool,
}

impl Desk {
    fn ask(&self, f: impl FnOnce(&mut Inner)) {
        let session = {
            let mut i = self.inner.lock();
            f(&mut i);
            i.session.clone()
        };
        self.changed.notify_all();
        // Outside the lock: waking the window may run its code.
        if let Some(ctx) = session {
            ctx.request_repaint();
        }
    }

    pub fn emit(&self, event: UiEvent) {
        self.ask(|i| {
            // A window that is not open reads everything anew when it opens; only what it is asked
            // to do is kept for it.
            if i.main_open || matches!(event, UiEvent::NewTask | UiEvent::Open(_)) {
                i.events.push(event);
            }
        });
    }

    /// Brings the main window to the front, opening it when there is none.
    pub fn show_main(&self) {
        self.ask(|i| i.wanted.main = true);
    }

    /// Opens the quick entry line, or puts it away when it is open.
    pub fn quick_entry(&self) {
        self.ask(|i| i.wanted.quick = true);
    }

    /// The list of notices changed (only where the program draws them itself).
    pub fn notices_changed(&self) {
        self.ask(|i| i.wanted.notices = true);
    }

    pub fn quit(&self) {
        self.ask(|i| i.wanted.quit = true);
    }

    pub fn in_front(&self) -> bool {
        self.in_front.load(Ordering::Relaxed)
    }

    pub fn set_in_front(&self, yes: bool) {
        self.in_front.store(yes, Ordering::Relaxed);
    }

    // ------------------------------------------------------------ the side of the windows

    pub fn session(&self, ctx: Option<egui::Context>, main_open: bool) {
        let mut i = self.inner.lock();
        i.session = ctx;
        i.main_open = main_open;
        if !main_open {
            self.in_front.store(false, Ordering::Relaxed);
        }
    }

    /// Takes what was asked since the last call.
    pub fn take_wanted(&self) -> Wanted {
        std::mem::take(&mut self.inner.lock().wanted)
    }

    pub fn take_events(&self) -> Vec<UiEvent> {
        std::mem::take(&mut self.inner.lock().events)
    }

    /// Sleeps until something is asked for.
    pub fn wait(&self) -> Wanted {
        let mut i = self.inner.lock();
        while i.wanted == Wanted::default() {
            self.changed.wait(&mut i);
        }
        std::mem::take(&mut i.wanted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closed_window_keeps_only_what_it_is_asked_to_do() {
        let d = Desk::default();
        d.emit(UiEvent::Changed("agent"));
        d.emit(UiEvent::Open("tasks:a".into()));
        let kept = d.take_events();
        assert_eq!(kept.len(), 1);
        assert!(matches!(&kept[0], UiEvent::Open(v) if v == "tasks:a"));
        d.show_main();
        assert!(d.wait().main);
        assert_eq!(d.take_wanted(), Wanted::default());
    }
}

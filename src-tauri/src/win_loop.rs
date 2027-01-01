//! Windows: a thread with its own message loop for the tray icon and the global hotkey.
//!
//! Both get their messages on the thread that made them, and they must work while the program
//! has no window and so no event loop of its own.

use std::sync::mpsc::{channel, Sender};
use std::sync::OnceLock;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{DispatchMessageW, GetMessageW, PeekMessageW, PostThreadMessageW, TranslateMessage, MSG, PM_NOREMOVE, WM_APP};

type Job = Box<dyn FnOnce() + Send>;

struct Loop {
    jobs: Sender<Job>,
    thread: u32,
}

fn start() -> Loop {
    let (jobs, rx) = channel::<Job>();
    let (id_tx, id_rx) = channel();
    std::thread::spawn(move || unsafe {
        let mut msg: MSG = std::mem::zeroed();
        // Makes the message queue, so that nothing posted from now on is lost.
        PeekMessageW(&mut msg, std::ptr::null_mut(), WM_APP, WM_APP, PM_NOREMOVE);
        let _ = id_tx.send(GetCurrentThreadId());
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if msg.hwnd.is_null() && msg.message == WM_APP {
                while let Ok(job) = rx.try_recv() {
                    job();
                }
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
    Loop { jobs, thread: id_rx.recv().unwrap_or(0) }
}

/// Runs `f` on the thread of the loop and waits for its answer.
pub fn run<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    static LOOP: OnceLock<parking_lot::Mutex<Loop>> = OnceLock::new();
    let (tx, rx) = channel();
    {
        let l = LOOP.get_or_init(|| parking_lot::Mutex::new(start())).lock();
        let _ = l.jobs.send(Box::new(move || drop(tx.send(f()))));
        unsafe { PostThreadMessageW(l.thread, WM_APP, 0, 0) };
    }
    rx.recv().expect("the message loop has ended")
}

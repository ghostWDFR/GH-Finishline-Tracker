//! The system tray icon. It exists only while "Keep running in the tray" is on in Settings:
//! closing the window then keeps the program running, and the icon brings the window back.
//!
//! Linux speaks the StatusNotifierItem protocol directly (`ksni`), so no GTK is needed.

use crate::i18n::Lang;
use crate::state::AppState;
use parking_lot::Mutex;
use std::sync::Arc;

static TRAY: Mutex<Option<system::Handle>> = Mutex::new(None);

/// Is the tray icon there? Without it a closed window could not be brought back.
pub fn active() -> bool {
    TRAY.lock().is_some()
}

/// Adds or removes the tray icon. Fails with a message for the owner when the system has no tray.
pub fn apply(state: &Arc<AppState>, on: bool) -> Result<(), String> {
    let mut tray = TRAY.lock();
    if !on {
        if let Some(t) = tray.take() {
            system::remove(t);
        }
        return Ok(());
    }
    if tray.is_none() {
        let lang = Lang::of(&state.settings.read().language);
        *tray = Some(system::add(state.desk.clone(), lang)?);
    }
    Ok(())
}

#[cfg(target_os = "linux")]
mod system {
    use super::Lang;
    use crate::desk::{Desk, UiEvent};
    use ksni::blocking::TrayMethods;
    use ksni::menu::StandardItem;
    use ksni::MenuItem;
    use std::sync::Arc;

    pub type Handle = ksni::blocking::Handle<Tray>;

    pub struct Tray {
        desk: Arc<Desk>,
        lang: Lang,
        icon: Vec<ksni::Icon>,
    }

    impl ksni::Tray for Tray {
        fn id(&self) -> String {
            "gh-finishline-tracker".into()
        }
        fn title(&self) -> String {
            "GH Finishline Tracker".into()
        }
        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            self.icon.clone()
        }
        fn tool_tip(&self) -> ksni::ToolTip {
            ksni::ToolTip { title: "GH Finishline Tracker".into(), ..Default::default() }
        }
        fn activate(&mut self, _x: i32, _y: i32) {
            self.desk.show_main();
        }
        fn menu(&self) -> Vec<MenuItem<Self>> {
            vec![
                StandardItem { label: self.lang.tray_open().into(), activate: Box::new(|t: &mut Self| t.desk.show_main()), ..Default::default() }.into(),
                StandardItem {
                    label: self.lang.tray_new_task().into(),
                    activate: Box::new(|t: &mut Self| {
                        t.desk.emit(UiEvent::NewTask);
                        t.desk.show_main();
                    }),
                    ..Default::default()
                }
                .into(),
                MenuItem::Separator,
                StandardItem { label: self.lang.tray_quit().into(), activate: Box::new(|t: &mut Self| t.desk.quit()), ..Default::default() }.into(),
            ]
        }
    }

    pub fn add(desk: Arc<Desk>, lang: Lang) -> Result<Handle, String> {
        let icon = [22, 44, 64]
            .map(|size| {
                let i = crate::icon::rgba(size);
                // The protocol wants ARGB.
                let data = i.rgba.chunks(4).flat_map(|p| [p[3], p[0], p[1], p[2]]).collect();
                ksni::Icon { width: i.width as i32, height: i.height as i32, data }
            })
            .to_vec();
        Tray { desk, lang, icon }.spawn().map_err(|e| format!("This desktop has no tray the program can use: {e}. On GNOME, install the AppIndicator extension."))
    }

    pub fn remove(t: Handle) {
        t.shutdown().wait();
    }
}

#[cfg(windows)]
mod system {
    use super::Lang;
    use crate::desk::{Desk, UiEvent};
    use std::sync::Arc;
    use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

    /// The icon belongs to the thread of `win_loop`, which hands out its messages.
    pub struct Handle;

    thread_local! {
        static ICON: std::cell::RefCell<Option<TrayIcon>> = const { std::cell::RefCell::new(None) };
    }

    pub fn add(desk: Arc<Desk>, lang: Lang) -> Result<Handle, String> {
        crate::win_loop::run(move || build(desk, lang).map(|t| ICON.with(|i| *i.borrow_mut() = Some(t))))
            .map_err(|e| format!("The tray icon could not be created: {e}"))?;
        Ok(Handle)
    }

    pub fn remove(_: Handle) {
        crate::win_loop::run(|| ICON.with(|i| *i.borrow_mut() = None));
    }

    fn build(desk: Arc<Desk>, lang: Lang) -> anyhow::Result<TrayIcon> {
        let menu = Menu::new();
        menu.append(&MenuItem::with_id("open", lang.tray_open(), true, None))?;
        menu.append(&MenuItem::with_id("new-task", lang.tray_new_task(), true, None))?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&MenuItem::with_id("quit", lang.tray_quit(), true, None))?;
        let on_menu = desk.clone();
        MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
            let MenuId(id) = e.id();
            match id.as_str() {
                "open" => on_menu.show_main(),
                "new-task" => {
                    on_menu.emit(UiEvent::NewTask);
                    on_menu.show_main();
                }
                "quit" => on_menu.quit(),
                _ => {}
            }
        }));
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                desk.show_main();
            }
        }));
        let i = crate::icon::rgba(32);
        Ok(TrayIconBuilder::new()
            .with_tooltip("GH Finishline Tracker")
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_icon(Icon::from_rgba(i.rgba, i.width, i.height)?)
            .build()?)
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod system {
    use super::Lang;
    use crate::desk::Desk;
    use std::sync::Arc;

    pub struct Handle;

    pub fn add(_: Arc<Desk>, _: Lang) -> Result<Handle, String> {
        Err("The tray is not supported on this system yet.".into())
    }

    pub fn remove(_: Handle) {}
}

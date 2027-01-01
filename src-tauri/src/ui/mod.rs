//! The windows of the program.
//!
//! `run` owns the main thread. It opens a session with the main window; when the window is closed
//! while "Keep running in the tray" is on, the session ends with everything it holds and the
//! thread sleeps until a window is wanted again. A session draws only when something happens.

mod chart;
mod date;
mod focus;
mod heatmap;
pub mod icons;
pub mod kit;
mod markdown;
mod meta;
mod money;
mod motion;
#[cfg(not(target_os = "linux"))]
mod notices;
mod palette;
#[cfg(feature = "probe")]
mod probe;
mod quick;
mod quick_parse;
mod shell;
mod store;
mod task_panel;
mod theme;
mod tilt;
#[cfg(target_os = "linux")]
mod wayland_icon;
mod tr;
mod update;
mod views;

use crate::desk::Wanted;
use crate::state::AppState;
use egui::{vec2, Event, FontData, FontDefinitions, FontFamily, FontTweak, Id, Key, Modifiers, Pos2, Rect, UiBuilder, ViewportBuilder, ViewportCommand, ViewportId};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use store::{NewTask, Store};

/// The name of the program's windows for the desktop.
const APP_ID: &str = "gh-finishline-tracker";

/// Something worked out from the records, kept until its key changes.
pub struct Memo<T> {
    key: u64,
    value: Option<Rc<T>>,
}

impl<T> Default for Memo<T> {
    fn default() -> Self {
        Self { key: 0, value: None }
    }
}

impl<T> Memo<T> {
    pub fn get(&mut self, key: impl std::hash::Hash, work: impl FnOnce() -> T) -> Rc<T> {
        let key = egui::util::hash(key);
        match &self.value {
            Some(v) if self.key == key => v.clone(),
            _ => {
                let v = Rc::new(work());
                (self.key, self.value) = (key, Some(v.clone()));
                v
            }
        }
    }
}

/// Runs the windows until the program is to end.
pub fn run(state: &Arc<AppState>) {
    motion::set_still(motion::system_still());
    let mut want = Wanted { main: true, ..Default::default() };
    #[cfg(feature = "probe")]
    if std::env::var_os("FINISHLINE_PROBE_QUICK").is_some() {
        want = Wanted { quick: true, ..Default::default() };
    }
    while !want.quit {
        let quit = Rc::new(Cell::new(false));
        if let Err(e) = session(state, want, quit.clone()) {
            eprintln!("could not open a window: {e}");
            if want.main {
                return;
            }
        }
        state.desk.session(None, false);
        if quit.get() || !(state.settings.read().close_to_tray && crate::tray::active()) {
            return;
        }
        want = state.desk.wait();
    }
}

fn session(state: &Arc<AppState>, want: Wanted, quit: Rc<Cell<bool>>) -> eframe::Result {
    let base = ViewportBuilder::default().with_title("GH Finishline Tracker").with_app_id(APP_ID).with_icon(crate::icon::rgba(128)).with_decorations(false);
    let viewport = if want.main {
        base.with_inner_size([1440.0, 900.0]).with_min_inner_size([1080.0, 680.0])
    } else if want.quick {
        quick_window(base)
    } else {
        notice_window(base)
    };
    let options = eframe::NativeOptions { viewport, centered: want.main || want.quick, run_and_return: true, persist_window: false, multisampling: 0, ..Default::default() };
    let st = state.clone();
    eframe::run_native(
        APP_ID,
        options,
        Box::new(move |cc| {
            fonts(&cc.egui_ctx);
            #[cfg(target_os = "linux")]
            if let Some(Err(e)) = cc.winit_window().map(|w| wayland_icon::set(w)) {
                eprintln!("the desktop takes no window icon from the program: {e}");
            }
            st.desk.session(Some(cc.egui_ctx.clone()), want.main);
            Ok(Box::new(App::new(st, cc.egui_ctx.clone(), want, quit)))
        }),
    )
}

fn quick_window(b: ViewportBuilder) -> ViewportBuilder {
    b.with_inner_size(quick::SIZE).with_resizable(false).with_always_on_top().with_taskbar(false).with_transparent(true)
}

fn notice_window(b: ViewportBuilder) -> ViewportBuilder {
    b.with_inner_size([360.0, 72.0]).with_resizable(false).with_always_on_top().with_taskbar(false).with_active(false)
}

fn fonts(ctx: &egui::Context) {
    let mut f = FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8], tweak: FontTweak| {
        f.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes).tweak(tweak)));
    };
    add("ui", include_bytes!("../../assets/fonts/instrumentsans.ttf"), FontTweak::default());
    add("display", include_bytes!("../../assets/fonts/bricolagegrotesque.ttf"), FontTweak::default());
    add("mono", include_bytes!("../../assets/fonts/jetbrainsmono.ttf"), FontTweak::default());
    // The two faces above have no Cyrillic letters; these are close to them in shape.
    add("cyrillic", include_bytes!("../../assets/fonts/onest.ttf"), FontTweak { scale: 0.97, ..Default::default() });
    let rest = f.families[&FontFamily::Proportional].clone();
    let with = |first: &[&str]| first.iter().map(|s| s.to_string()).chain(rest.clone()).collect::<Vec<_>>();
    f.families.insert(FontFamily::Proportional, with(&["ui", "cyrillic"]));
    f.families.insert(FontFamily::Name(kit::DISPLAY.into()), with(&["display", "cyrillic"]));
    f.families.insert(FontFamily::Monospace, with(&["mono", "cyrillic"]));
    ctx.set_fonts(f);
}

struct Main {
    store: Store,
    shell: shell::Shell,
    palette: palette::Palette,
    views: views::Views,
    page_shown: f32,
}

struct App {
    core: Arc<AppState>,
    main: Option<Box<Main>>,
    quick: Option<quick::Quick>,
    /// The quick entry line is the only window of this session.
    quick_alone: bool,
    #[cfg(not(target_os = "linux"))]
    notices: notices::Notices,
    quit: Rc<Cell<bool>>,
    typing: bool,
    #[cfg(feature = "probe")]
    probe: Option<probe::Probe>,
}

impl App {
    fn new(core: Arc<AppState>, ctx: egui::Context, want: Wanted, quit: Rc<Cell<bool>>) -> Self {
        {
            let s = core.settings.read();
            tr::apply(&s.language);
            theme::apply(&ctx, &s.theme);
        }
        let main = want.main.then(|| {
            Box::new(Main { store: Store::new(core.clone(), ctx.clone()), shell: Default::default(), palette: Default::default(), views: Default::default(), page_shown: 1.0 })
        });
        Self {
            quick: want.quick.then(|| quick::Quick::new(&core)),
            quick_alone: !want.main,
            main,
            #[cfg(not(target_os = "linux"))]
            notices: Default::default(),
            core,
            quit,
            typing: false,
            #[cfg(feature = "probe")]
            probe: probe::Probe::start(),
        }
    }

    /// What was asked for since the last frame.
    fn wanted(&mut self, ctx: &egui::Context) {
        let w = self.core.desk.take_wanted();
        if w.quit {
            self.quit.set(true);
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
        }
        if w.main {
            if self.main.is_some() {
                ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Focus);
            } else {
                // This session is only the small window: the main one needs a session of its own.
                self.core.desk.session(None, false);
                self.core.desk.show_main();
                ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
            }
        }
        if w.quick {
            self.quick = if self.quick.is_some() { None } else { Some(quick::Quick::new(&self.core)) };
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        if self.main.is_some() {
            theme::c().bg.to_normalized_gamma_f32()
        } else {
            [0.0; 4]
        }
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        #[cfg(feature = "probe")]
        if let Some(p) = &mut self.probe {
            p.input(_ctx, input);
            if std::mem::take(&mut p.quick) {
                self.core.desk.quick_entry();
            }
        }
        // Tab shows or hides the sidebar instead of walking over the buttons. In text fields and
        // dialogs it still moves between the fields.
        if let Some(m) = &mut self.main {
            if !self.typing && m.store.open() && !m.store.palette && m.store.new_task.is_none() {
                let before = input.events.len();
                let mut hit = false;
                input.events.retain(|e| match e {
                    Event::Key { key: Key::Tab, pressed, modifiers: Modifiers { alt: false, ctrl: false, shift: false, .. }, .. } => {
                        hit |= *pressed;
                        false
                    }
                    _ => true,
                });
                if before != input.events.len() && hit {
                    m.store.toggle_sidebar();
                }
            }
        }
    }

    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.wanted(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        #[cfg(feature = "probe")]
        if let Some(p) = &mut self.probe {
            p.work(ui.ctx(), _frame.info().cpu_usage);
        }
        let ctx = ui.ctx().clone();
        if let Some(m) = &mut self.main {
            m.show(ui);
            self.typing = ctx.text_edit_focused() || egui::Popup::is_any_open(&ctx) || ctx.memory(|m| m.top_modal_layer().is_some());
            self.core.desk.set_in_front(ctx.input(|i| i.focused));
            if self.quick.is_some() {
                let mut open = true;
                let b = quick_window(ViewportBuilder::default().with_title("GH Finishline Tracker").with_app_id(APP_ID).with_decorations(false));
                ctx.show_viewport_immediate(ViewportId::from_hash_of("quick"), b, |ui, _| {
                    open = self.quick.as_mut().is_some_and(|q| q.show(ui, &self.core)) && !ui.input(|i| i.viewport().close_requested());
                });
                if !open {
                    self.quick = None;
                }
            }
        } else if self.quick_alone && self.quick.is_some() {
            if !self.quick.as_mut().is_some_and(|q| q.show(ui, &self.core)) {
                self.quick = None;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        } else if cfg!(target_os = "linux") {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        #[cfg(not(target_os = "linux"))]
        self.notices.show(ui, &self.core, self.main.is_none());
    }
}

/// A key with Ctrl (on macOS also with Command), in any keyboard layout: on a Cyrillic layout Ctrl+K types another letter, but
/// it is the same key of the keyboard.
pub fn ctrl(ctx: &egui::Context, want: Key) -> bool {
    ctx.input_mut(|i| {
        let hit = |e: &Event| matches!(e, Event::Key { key, physical_key, pressed: true, modifiers, .. } if (modifiers.command || modifiers.ctrl) && !modifiers.alt && !modifiers.shift && (*key == want || *physical_key == Some(want)));
        let found = i.events.iter().any(hit);
        if found {
            i.events.retain(|e| !hit(e));
        }
        found
    })
}

impl Main {
    fn show(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let s = &mut self.store;
        s.update();
        keys(&ctx, s);
        let all = ui.max_rect();
        edges(ui, all);

        let bar = Rect::from_min_size(all.min, vec2(all.width(), 40.0));
        let mut page = Rect::from_min_max(Pos2::new(all.left(), bar.bottom()), all.max);
        if s.open() {
            page = self.shell.side_bar(ui, s, page);
        }
        let mut body = ui.new_child(UiBuilder::new().id_salt(("page", s.route.view, &s.route.id)).max_rect(page));
        body.set_clip_rect(page);
        // A new page comes in with a short fade. The old one is gone at once: nothing waits.
        self.page_shown = motion::entrance(&ctx, Id::unique(("page-in", s.route.view, &s.route.id, s.open())), 0.18);
        if self.page_shown < 1.0 {
            body.set_opacity(0.25 + 0.75 * self.page_shown);
        }
        self.views.sidebar = self.shell.sidebar;
        self.views.page(&mut body, s);
        let mut top = ui.new_child(UiBuilder::new().id_salt("title").max_rect(bar));
        self.shell.title_bar(&mut top, s);
        if s.open() {
            self.views.over(&ctx, s);
            self.palette.show(&ctx, s);
        }
        shell::toasts(&ctx, s);
    }
}

/// The hotkeys that work everywhere.
fn keys(ctx: &egui::Context, s: &mut Store) {
    if !s.open() {
        return;
    }
    if ctrl(ctx, Key::K) {
        s.palette = !s.palette;
    }
    if ctrl(ctx, Key::N) {
        s.new_task = Some(NewTask::default());
    }
    const DIGITS: [Key; 10] = [Key::Num0, Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
    for (i, key) in DIGITS.into_iter().enumerate() {
        // Each section keeps its own number; a section hidden from the sidebar does not answer.
        if let Some(n) = shell::NAV.iter().find(|n| n.key as usize == '0' as usize + i) {
            if !s.section_off(n.id) && ctrl(ctx, key) {
                s.go(n.view);
            }
        }
    }
    if !ctx.text_edit_focused() && !s.palette && s.new_task.is_none() && ctx.memory(|m| m.top_modal_layer().is_none()) {
        let slash = ctx.input_mut(|i| {
            let hit = |e: &Event| matches!(e, Event::Key { key, physical_key, pressed: true, modifiers: Modifiers { alt: false, ctrl: false, .. }, .. } if *key == Key::Slash || *physical_key == Some(Key::Slash));
            let found = i.events.iter().any(hit);
            if found {
                // The sign itself must not land in the field that opens.
                i.events.retain(|e| !hit(e) && !matches!(e, Event::Text(_)));
            }
            found
        });
        s.palette |= slash;
    }
}

/// The window has no frame of the system, so its edges are made here.
fn edges(ui: &egui::Ui, all: Rect) {
    use egui::{CursorIcon as C, ResizeDirection as D};
    if ui.input(|i| i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false)) {
        return;
    }
    let Some(p) = ui.input(|i| i.pointer.latest_pos()) else { return };
    const W: f32 = 6.0;
    let (l, r, t, b) = (p.x < all.left() + W, p.x > all.right() - W, p.y < all.top() + W, p.y > all.bottom() - W);
    let (dir, cursor) = match (l, r, t, b) {
        (true, _, true, _) => (D::NorthWest, C::ResizeNorthWest),
        (_, true, true, _) => (D::NorthEast, C::ResizeNorthEast),
        (true, _, _, true) => (D::SouthWest, C::ResizeSouthWest),
        (_, true, _, true) => (D::SouthEast, C::ResizeSouthEast),
        (true, ..) => (D::West, C::ResizeWest),
        (_, true, ..) => (D::East, C::ResizeEast),
        (_, _, true, _) => (D::North, C::ResizeNorth),
        (_, _, _, true) => (D::South, C::ResizeSouth),
        _ => return,
    };
    if ui.input(|i| i.pointer.any_down()) && !ui.input(|i| i.pointer.primary_pressed()) {
        return;
    }
    // A layer of its own above the page, so the press is not taken by what lies under the edge.
    let id = Id::unique("window-edge");
    egui::Area::new(id).order(egui::Order::Debug).fixed_pos(p - vec2(4.0, 4.0)).constrain(false).fade_in(false).show(ui.ctx(), |ui| {
        let (_, r) = ui.allocate_exact_size(vec2(8.0, 8.0), egui::Sense::click_and_drag());
        ui.set_cursor_icon(cursor);
        if r.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_pressed()) {
            ui.send_viewport_cmd(ViewportCommand::BeginResize(dir));
        }
    });
}


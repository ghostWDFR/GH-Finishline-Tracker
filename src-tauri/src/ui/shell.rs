//! The frame of the window: title bar, sidebar, messages at the foot.

use super::icons::{self, Icon};
use super::kit::*;
use super::meta;
use super::store::{Kind, NewTask, Rec, Store, View};
use super::theme::{self, c, fade, mix};
use super::tr::{plural, plural_of, tr, trf, LANGUAGES};
use super::update::Update;
use super::{motion, Memo};
use egui::{vec2, Align2, Color32, CornerRadius, Id, Order, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, ViewportCommand};

/// A section of the sidebar: its name in `hidden_sections`, its page, its English name (show it
/// with `nav_label`), its icon and the digit of its hotkey.
pub struct Nav {
    pub id: &'static str,
    pub view: View,
    pub icon: Icon,
    pub key: char,
}

pub const NAV: [Nav; 10] = [
    Nav { id: "dashboard", view: View::Dashboard, icon: icons::LAYOUT_DASHBOARD, key: '1' },
    Nav { id: "tasks", view: View::Tasks, icon: icons::LIST_TODO, key: '2' },
    Nav { id: "projects", view: View::Projects, icon: icons::FOLDER_KANBAN, key: '3' },
    Nav { id: "repositories", view: View::Repositories, icon: icons::GIT_BRANCH, key: '4' },
    Nav { id: "subscriptions", view: View::Subscriptions, icon: icons::CREDIT_CARD, key: '5' },
    Nav { id: "income", view: View::Income, icon: icons::WALLET, key: '6' },
    Nav { id: "expenses", view: View::Expenses, icon: icons::RECEIPT, key: '7' },
    Nav { id: "docs", view: View::Docs, icon: icons::BOOK_OPEN, key: '8' },
    Nav { id: "reports", view: View::Reports, icon: icons::FILE_TEXT, key: '9' },
    Nav { id: "agents", view: View::Agents, icon: icons::BOT, key: '0' },
];

pub fn nav_label(view: View) -> &'static str {
    match view {
        View::Dashboard => tr("Dashboard"),
        View::Tasks => tr("Tasks"),
        View::Projects | View::Project => tr("Projects"),
        View::Repositories => tr("Repositories"),
        View::Subscriptions => tr("Subscriptions"),
        View::Income => tr("Income"),
        View::Expenses => tr("Expenses"),
        View::Docs => tr("Documentation"),
        View::Reports => tr("Reports"),
        View::Agents => tr("Agents"),
        View::Support => tr("Support the project"),
        View::Settings => tr("Settings"),
    }
}

/// The name of a theme, translated.
pub fn theme_label(t: &theme::Theme) -> &'static str {
    tr(t.label)
}

pub fn logo_at(ui: &Ui, rect: Rect) {
    let (p, k) = (c(), rect.width() / 24.0);
    let paint = ui.painter();
    for (y, w, color) in [(5.0, 15.0, p.accent), (10.5, 11.0, p.p1), (16.0, 7.0, p.p3)] {
        paint.rect_filled(Rect::from_min_size(rect.min + vec2(2.0, y) * k, vec2(w, 3.0) * k), 1.5 * k, color);
    }
    for i in 0..10 {
        let at = vec2(if i % 2 == 0 { 19.0 } else { 20.6 }, 4.0 + 1.6 * i as f32);
        paint.rect_filled(Rect::from_min_size(rect.min + at * k, Vec2::splat(1.6 * k)), 0, p.text);
    }
}

#[derive(Default)]
pub struct Shell {
    ask_anon_off: bool,
    pub update: Update,
    /// Where the archive and delete areas of the task board are drawn while a card is dragged.
    pub sidebar: Option<Rect>,
    side: Memo<Side>,
}

/// What the sidebar counts.
#[derive(Default)]
struct Side {
    open: usize,
    late: usize,
    live: Vec<Rec>,
}

impl Shell {
    pub fn title_bar(&mut self, ui: &mut Ui, s: &mut Store) {
        let p = c();
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 0, p.panel);
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, p.line_soft));
        let bar = ui.interact(rect, Id::unique("title-bar"), Sense::click_and_drag());
        if bar.double_clicked() {
            let max = ui.input(|i| i.viewport().maximized.unwrap_or(false));
            ui.send_viewport_cmd(ViewportCommand::Maximized(!max));
        } else if bar.drag_started_by(egui::PointerButton::Primary) {
            ui.send_viewport_cmd(ViewportCommand::StartDrag);
        }

        // From the right: the buttons of the window, then the switches.
        let mut right = ui.new_child(UiBuilder::new().id_salt("right").max_rect(rect).layout(egui::Layout::right_to_left(egui::Align::Center)));
        {
            let ui = &mut right;
            ui.spacing_mut().item_spacing.x = 0.0;
            let win = |ui: &mut Ui, icon: Icon, size: f32, close: bool| {
                let (rect, r) = ui.allocate_exact_size(vec2(44.0, 39.0), Sense::click());
                let ink = if r.hovered() {
                    ui.painter().rect_filled(rect, 0, if close { Color32::from_rgb(0xe8, 0x11, 0x23) } else { p.hover });
                    if close { Color32::WHITE } else { p.text }
                } else {
                    p.muted
                };
                icon_at(ui.painter(), icon, Rect::from_center_size(rect.center(), Vec2::splat(size)), ink);
                r.clicked()
            };
            if win(ui, icons::X, 16.0, true) {
                ui.send_viewport_cmd(ViewportCommand::Close);
            }
            if win(ui, icons::SQUARE, 12.0, false) {
                let max = ui.input(|i| i.viewport().maximized.unwrap_or(false));
                ui.send_viewport_cmd(ViewportCommand::Maximized(!max));
            }
            if win(ui, icons::MINUS, 15.0, false) {
                ui.send_viewport_cmd(ViewportCommand::Minimized(true));
            }
            ui.add_space(4.0);
            let (sep, _) = ui.allocate_exact_size(vec2(1.0, 16.0), Sense::hover());
            ui.painter().rect_filled(sep, 0, p.line);
            ui.add_space(4.0);
            self.language(ui, s);
            let now = theme::find(&s.settings.theme);
            let next = theme::next(now.id);
            let tip = trf("Theme: {label}. Click for {next}", &[("label", &theme_label(now)), ("next", &theme_label(next))]);
            if icon_btn_of(ui, if now.palette.dark { icons::MOON } else { icons::SUN }, 32.0, 15.0, p.muted, tip).clicked() {
                s.set_theme(next.id);
            }
            ui.add_space(4.0);
            self.update.button(ui, s);
            ui.add_space(4.0);
            if s.sync_shown() {
                ui.add_space(6.0);
                ui.add(t(tr("Synced from disk")).size(12.0).muted());
                ui.add_space(6.0);
                dot_live(ui, p.ok);
                ui.add_space(8.0);
            }
            if s.open() {
                self.anon_toggle(ui, s);
            }
        }
        let edge = right.min_rect().left();

        // The name on the left.
        let logo = Rect::from_center_size(Pos2::new(rect.left() + 21.0, rect.center().y), Vec2::splat(18.0));
        logo_at(ui, logo);
        let name = h("GH Finishline Tracker", 13.0).paint(ui, Pos2::new(logo.right() + 10.0, rect.center().y), Align2::LEFT_CENTER, 250.0);

        // The search in the middle, moved aside when the switches need the room.
        let wide = 380.0f32.min((edge - name.right() - 60.0).max(160.0));
        let x = (rect.center().x - wide / 2.0).min(edge - wide - 12.0).max(name.right() + 20.0);
        let find = Rect::from_min_size(Pos2::new(x, rect.center().y - 14.0), vec2(wide, 28.0));
        if let Some(snap) = &s.snap {
            let room = find.left() - name.right() - 18.0;
            if room > 24.0 {
                t(format!("/ {}", snap.name)).size(12.0).faint().paint(ui, Pos2::new(name.right() + 9.0, rect.center().y + 0.5), Align2::LEFT_CENTER, room);
            }
            let r = ui.interact(find, Id::unique("find"), Sense::click());
            let ink = if r.hovered() { p.muted } else { p.faint };
            ui.painter().rect(find, 8, p.bg, Stroke::new(1.0, if r.hovered() { p.faint } else { p.line }), StrokeKind::Inside);
            icon_at(ui.painter(), icons::SEARCH, Rect::from_center_size(Pos2::new(find.left() + 17.0, find.center().y), Vec2::splat(14.0)), ink);
            let mut keys = ui.new_child(UiBuilder::new().id_salt("keys").max_rect(find.shrink2(vec2(6.0, 0.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
            keys.spacing_mut().item_spacing.x = 4.0;
            kbd(&mut keys, "K");
            kbd(&mut keys, "Ctrl");
            let end = keys.min_rect().left() - 6.0;
            t(tr("Search or run a command")).color(ink).paint(ui, Pos2::new(find.left() + 30.0, find.center().y), Align2::LEFT_CENTER, end - find.left() - 30.0);
            if r.clicked() {
                s.palette = true;
            }
        }
        self.windows(ui.ctx(), s);
    }

    fn language(&mut self, ui: &mut Ui, s: &mut Store) {
        let p = c();
        let code = s.settings.language.clone();
        let (rect, r) = ui.allocate_exact_size(vec2(48.0, 32.0), Sense::click());
        let ink = if r.hovered() { p.text } else { p.muted };
        if r.hovered() {
            ui.painter().rect_filled(rect, 6, p.hover);
        }
        icon_at(ui.painter(), icons::LANGUAGES, Rect::from_center_size(rect.left_center() + vec2(15.0, 0.0), Vec2::splat(15.0)), ink);
        t(code.to_uppercase()).size(11.0).w(600.0).color(ink).paint(ui, rect.left_center() + vec2(26.0, 0.0), Align2::LEFT_CENTER, 30.0);
        let options: Vec<Opt> = LANGUAGES.iter().map(|(id, name)| opt(*id, *name)).collect();
        let picked = pick(&r, &code, &options);
        let name = LANGUAGES.iter().find(|l| l.0 == code).map_or("English", |l| l.1);
        r.tip(trf("Language: {language}", &[("language", &name)]));
        if let Some(id) = picked {
            s.set_language(&id);
        }
    }

    /// The switch of anonymous (screen-sharing) mode. Turning it off asks first.
    fn anon_toggle(&mut self, ui: &mut Ui, s: &mut Store) {
        let p = c();
        let on = s.settings.anonymous_mode;
        let count = s.settings.anonymous_projects.len();
        let text = t(tr("Anonymous")).size(12.0).w(500.0);
        let wide = 10.0 + 14.0 + 8.0 + text.width(ui) + 8.0 + 28.0 + 5.0;
        let (rect, r) = ui.allocate_exact_size(vec2(wide, 28.0), Sense::click());
        let ink = if on { p.violet } else if r.hovered() { p.text } else { p.muted };
        ui.painter().rect(rect, 14, if on { fade(p.violet, 0.14) } else { Color32::TRANSPARENT }, Stroke::new(1.0, if on { fade(p.violet, 0.5) } else { p.line }), StrokeKind::Inside);
        icon_at(ui.painter(), if on { icons::EYE_OFF } else { icons::EYE }, Rect::from_center_size(rect.left_center() + vec2(17.0, 0.0), Vec2::splat(14.0)), ink);
        text.color(ink).paint(ui, rect.left_center() + vec2(32.0, 0.0), Align2::LEFT_CENTER, f32::INFINITY);
        let sw = Rect::from_min_size(Pos2::new(rect.right() - 33.0, rect.center().y - 8.0), vec2(28.0, 16.0));
        switch_at(ui, sw, r.id, on, p.violet);
        let r = r.tip(if on { trf("Anonymous mode: {count} hidden", &[("count", &plural(count, "project"))]) } else { tr("Anonymous mode is off").to_string() });
        if r.clicked() {
            if on {
                self.ask_anon_off = true;
            } else {
                s.set_anonymous(Some(true), None, None, None);
                if count == 0 {
                    s.info(tr("Anonymous mode is on. Choose which projects to hide on a project's page or in Settings."));
                }
            }
        }
        ui.add_space(4.0);
    }

    fn windows(&mut self, ctx: &egui::Context, s: &mut Store) {
        self.update.window(ctx, s);
        if self.ask_anon_off {
            let count = s.settings.anonymous_projects.len();
            let (mut keep, mut off) = (false, false);
            let open = modal(ctx, "anon-off", tr("Turn off anonymous mode?"), 440.0, |ui| {
                let what = if count > 0 {
                    plural_of(count, "hidden project becomes readable on screen: names, tasks, repositories, documents and reports.", "hidden projects become readable on screen: names, tasks, repositories, documents and reports.")
                } else {
                    tr("No projects are hidden right now, but projects you mark later will be visible.").to_string()
                };
                ui.add(t(format!("{what} {}", tr("Make sure you are not sharing or recording your screen."))).muted().wrap());
                foot(ui, |ui| {
                    off = btn(tr("Turn off")).danger().clicked(ui);
                    keep = btn(tr("Keep hidden")).primary().clicked(ui);
                });
            });
            if off {
                s.set_anonymous(Some(false), None, None, None);
            }
            self.ask_anon_off = open && !keep && !off;
        }
    }

    /// Draws the sidebar at the left of `area` and returns what is left for the page.
    pub fn side_bar(&mut self, ui: &mut Ui, s: &mut Store, area: Rect) -> Rect {
        let p = c();
        let shut = s.settings.sidebar_collapsed;
        let k = motion::glide(ui.ctx(), Id::unique("sidebar-width"), if shut { 0.0 } else { 232.0 }, 0.26);
        let seen = Rect::from_min_size(area.min, vec2(k, area.height()));
        self.sidebar = (k > 200.0).then_some(seen);
        if k > 0.5 {
            let rect = Rect::from_min_size(Pos2::new(seen.right() - 232.0, area.top()), vec2(232.0, area.height()));
            let mut ui = ui.new_child(UiBuilder::new().id_salt("sidebar").max_rect(rect));
            ui.set_clip_rect(seen);
            ui.painter().rect_filled(rect, 0, p.panel);
            ui.painter().vline(rect.right() - 0.5, rect.y_range(), Stroke::new(1.0, p.line_soft));
            if shut {
                ui.disable();
            }
            self.side_content(&mut ui, s, rect);
        }

        // The tab on the edge: folds the sidebar away or brings it back.
        let tab = Rect::from_min_size(Pos2::new(seen.right(), area.center().y - 24.0), vec2(14.0, 48.0));
        let layer = egui::Area::new(Id::unique("sidebar-tab")).order(Order::Background).fixed_pos(tab.min).constrain(false).fade_in(false);
        layer.show(ui.ctx(), |ui| {
            let (rect, r) = ui.allocate_exact_size(tab.size(), Sense::click());
            let rect = if r.hovered() { Rect::from_min_size(rect.min, vec2(16.0, 48.0)) } else { rect };
            ui.painter().rect(rect.with_min_x(rect.left() - 1.0), CornerRadius { nw: 0, sw: 0, ne: 6, se: 6 }, p.panel, Stroke::new(1.0, p.line_soft), StrokeKind::Inside);
            icon_at(ui.painter(), if shut { icons::CHEVRON_RIGHT } else { icons::CHEVRON_LEFT }, Rect::from_center_size(rect.center(), Vec2::splat(12.0)), if r.hovered() { p.text } else { p.faint });
            if r.tip(if shut { tr("Show the sidebar (Tab)") } else { tr("Hide the sidebar (Tab)") }).clicked() {
                s.toggle_sidebar();
            }
        });
        area.with_min_x(seen.right())
    }

    fn side_content(&mut self, ui: &mut Ui, s: &mut Store, rect: Rect) {
        let p = c();
        let snap = s.snap();
        let side = self.side.get((snap.rev, meta::today()), || {
            let mut out = Side::default();
            for t in snap.of("task").filter(|t| meta::is_open(t)) {
                out.open += 1;
                out.late += usize::from(meta::is_overdue(t));
            }
            out.live = snap.of("project").filter(|p| matches!(meta::or(meta::text(p, "status"), "active"), "active" | "blocked" | "idea")).cloned().collect();
            meta::sort_projects(&mut out.live);
            out.live.truncate(9);
            out
        });

        // New task.
        let b = Rect::from_min_size(rect.min + vec2(12.0, 12.0), vec2(208.0, 34.0));
        let r = ui.interact(b, Id::unique("side-new"), Sense::click());
        ui.painter().rect_filled(if r.is_pointer_button_down_on() { b.shrink(1.0) } else { b }, 8, if r.hovered() { mix(Color32::WHITE, 0.12, p.accent) } else { p.accent });
        icon_at(ui.painter(), icons::PLUS, Rect::from_center_size(b.left_center() + vec2(20.0, 0.0), Vec2::splat(17.0)), p.accent_ink);
        t(tr("New task")).w(600.0).color(p.accent_ink).paint(ui, b.left_center() + vec2(36.0, 0.0), Align2::LEFT_CENTER, 110.0);
        t("Ctrl N").size(11.0).w(500.0).color(fade(p.accent_ink, 0.6)).paint(ui, b.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, 60.0);
        if r.clicked() {
            s.new_task = Some(NewTask::default());
        }

        // The sections. The mark of the open one glides between them.
        let mut y = b.bottom() + 12.0;
        let route = s.route.clone();
        let mut mark = None;
        for n in NAV.iter() {
            let k = motion::toggle(ui.ctx(), Id::unique(("nav-in", n.id)), !s.section_off(n.id), 0.22);
            if k <= 0.01 {
                continue;
            }
            let line = Rect::from_min_size(Pos2::new(rect.left() + 8.0, y), vec2(215.0, 32.0 * k));
            y += 33.0 * k;
            let on = route.view == n.view || (n.view == View::Projects && route.view == View::Project && !side.live.iter().any(|x| Some(&x.id) == route.id.as_ref()));
            if on {
                mark = Some(line);
            }
            let r = ui.interact(line, Id::unique(("nav", n.id)), Sense::click());
            if r.clicked() {
                s.go(n.view);
            }
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, nav_label(n.view)));
        }
        let projects_top = y + 20.0;
        let foot = rect.bottom() - 82.0;
        let first = projects_top + 24.0;
        for (i, x) in side.live.iter().enumerate() {
            if route.view == View::Project && route.id.as_deref() == Some(&x.id) {
                mark = Some(Rect::from_min_size(Pos2::new(rect.left() + 8.0, first + i as f32 * 31.0), vec2(215.0, 30.0)));
            }
        }
        if let Some(m) = mark {
            let top = motion::glide(ui.ctx(), Id::unique("nav-mark"), m.top() - rect.top(), 0.24) + rect.top();
            let m = Rect::from_min_size(Pos2::new(m.left(), top), m.size());
            if m.top() < foot {
                ui.painter().rect(m, 8, p.raised, Stroke::new(1.0, p.line), StrokeKind::Inside);
            }
        }
        let mut y = b.bottom() + 12.0;
        for n in NAV.iter() {
            let k = motion::toggle(ui.ctx(), Id::unique(("nav-in", n.id)), !s.section_off(n.id), 0.22);
            if k <= 0.01 {
                continue;
            }
            let line = Rect::from_min_size(Pos2::new(rect.left() + 8.0, y), vec2(215.0, 32.0 * k));
            y += 33.0 * k;
            let on = mark.is_some_and(|m| m.top() == line.top());
            let over = ui.rect_contains_pointer(line);
            if over && !on {
                ui.painter().rect_filled(line, 8, fade(p.hover, 0.6));
            }
            let ink = fade(if on || over { p.text } else { p.muted }, k);
            icon_at(ui.painter(), n.icon, Rect::from_center_size(line.left_center() + vec2(18.0, 0.0), Vec2::splat(16.0)), ink);
            let mut room = 150.0;
            match n.view {
                View::Tasks if side.open > 0 => {
                    let (text, color) = if side.late > 0 { (trf("{overdue} late", &[("overdue", &side.late)]), p.p1) } else { (side.open.to_string(), p.faint) };
                    let r = t(text).size(12.0).color(fade(color, k)).paint(ui, line.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, 110.0);
                    room = r.left() - line.left() - 42.0;
                }
                View::Agents => {
                    let at = line.right_center() - vec2(14.0, 0.0);
                    let busy = s.activity.front().and_then(|a| chrono::NaiveDateTime::parse_from_str(a.time.get(..19).unwrap_or(""), "%Y-%m-%dT%H:%M:%S").ok()).is_some_and(|t| (chrono::Local::now().naive_local() - t).num_seconds() < 60);
                    let color = fade(if s.mcp_running() { p.ok } else { p.faint }, k);
                    let mut d = ui.new_child(UiBuilder::new().id_salt("agents-dot").max_rect(Rect::from_center_size(at, Vec2::splat(8.0))));
                    if busy {
                        dot_live(&mut d, color);
                    } else {
                        dot(&mut d, color);
                    }
                }
                _ => {}
            }
            t(nav_label(n.view)).color(ink).paint(ui, line.left_center() + vec2(36.0, 0.0), Align2::LEFT_CENTER, room);
        }

        // Projects in play.
        t(tr("Projects in play")).size(12.0).w(500.0).faint().paint(ui, Pos2::new(rect.left() + 20.0, projects_top + 8.0), Align2::LEFT_CENTER, 190.0);
        let list = Rect::from_min_max(Pos2::new(rect.left() + 8.0, first), Pos2::new(rect.right() - 9.0, foot - 4.0));
        if side.live.is_empty() {
            t(tr("Active projects appear here.")).size(12.0).faint().paint(ui, list.min + vec2(12.0, 8.0), Align2::LEFT_TOP, 190.0);
        }
        let mut inner = ui.new_child(UiBuilder::new().id_salt("live").max_rect(list));
        inner.set_clip_rect(list.expand(1.0).intersect(ui.clip_rect()));
        for (i, x) in side.live.iter().enumerate() {
            let line = Rect::from_min_size(Pos2::new(list.left(), first + i as f32 * 31.0), vec2(215.0, 30.0));
            if line.bottom() > foot {
                break;
            }
            let on = route.view == View::Project && route.id.as_deref() == Some(&x.id);
            let r = inner.interact(line, Id::unique(("live", &x.id)), Sense::click());
            if r.hovered() && !on {
                inner.painter().rect_filled(line, 8, fade(p.hover, 0.6));
            }
            let ink = if on || r.hovered() { p.text } else { p.muted };
            let prio = meta::text(x, "priority");
            inner.painter().rect_filled(Rect::from_center_size(line.left_center() + vec2(12.0, 0.0), vec2(4.0, 12.0)), 2, meta::priority_color(prio));
            t(prio).size(11.0).faint().paint(&inner, line.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, 30.0);
            t(x.title()).color(ink).hide(s.hidden(Some(&x.id))).paint(&inner, line.left_center() + vec2(24.0, 0.0), Align2::LEFT_CENTER, 158.0);
            if r.clicked() {
                s.go_to(View::Project, Some(x.id.clone()));
            }
        }

        // Support and settings at the foot.
        ui.painter().hline(rect.x_range(), foot, Stroke::new(1.0, p.line_soft));
        for (i, (view, icon)) in [(View::Support, icons::HEART), (View::Settings, icons::SETTINGS)].into_iter().enumerate() {
            let line = Rect::from_min_size(Pos2::new(rect.left() + 8.0, foot + 8.0 + i as f32 * 33.0), vec2(215.0, 32.0));
            let on = route.view == view;
            let r = ui.interact(line, Id::unique(("foot", i)), Sense::click());
            if on || r.hovered() {
                ui.painter().rect_filled(line, 8, if on { p.raised } else { fade(p.hover, 0.6) });
            }
            let ink = if on || r.hovered() { p.text } else { p.muted };
            let heart = view == View::Support && (on || r.hovered());
            icon_at(ui.painter(), icon, Rect::from_center_size(line.left_center() + vec2(18.0, 0.0), Vec2::splat(16.0)), if heart { p.p1 } else { ink });
            t(nav_label(view)).color(ink).paint(ui, line.left_center() + vec2(36.0, 0.0), Align2::LEFT_CENTER, 170.0);
            if r.clicked() {
                s.go(view);
            }
        }
    }
}

/// Short messages at the foot of the window.
pub fn toasts(ctx: &egui::Context, s: &Store) {
    if s.toasts.is_empty() {
        return;
    }
    let p = c();
    egui::Area::new(Id::unique("toasts")).order(Order::Tooltip).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -20.0)).fade_in(false).interactable(true).show(ctx, |ui| {
        ui.vertical_centered(|ui| {
            for x in &s.toasts {
                let k = motion::entrance(ctx, Id::unique(("toast", x.id)), 0.25);
                let text = t(&x.text).wrap().select();
                let g = text.galley(ui, 500.0);
                let size = g.size() + vec2(54.0, 20.0);
                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                let rect = rect.translate(vec2(0.0, 16.0 * (1.0 - k)));
                ui.painter().add(p.shadow_pop().as_shape(rect, CornerRadius::same(12)));
                ui.painter().rect(rect, 12, p.surface, Stroke::new(1.0, p.line), StrokeKind::Inside);
                let (icon, color) = match x.kind {
                    Kind::Error => (icons::CIRCLE_ALERT, p.p1),
                    Kind::Ok => (icons::CIRCLE_CHECK, p.ok),
                    Kind::Info => (icons::INFO, p.p3),
                };
                icon_at(ui.painter(), icon, Rect::from_min_size(rect.min + vec2(14.0, 11.5), Vec2::splat(16.0)), color);
                let mut inner = ui.new_child(UiBuilder::new().id_salt(x.id).max_rect(Rect::from_min_size(rect.min + vec2(40.0, 10.0), g.size() + vec2(1.0, 0.0))));
                inner.add(text);
            }
        });
    });
}

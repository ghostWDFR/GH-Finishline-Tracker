//! Settings: the workspace, the look, notices, what the program does by itself, and about it.

#[path = "licenses.rs"]
mod licenses;
#[path = "transfer.rs"]
pub mod transfer;

use super::super::icons::{self, Icon};
use super::super::kit::*;
use super::super::meta;
use super::super::motion;
use super::super::shell::{nav_label, theme_label, NAV};
use super::super::store::{Load, Rec, Res, Slot, Store, View};
use super::super::theme::{c, fade, find, mix, THEMES};
use super::super::tr::{parts, plural, tr, trf, Part, LANGUAGES};
use super::super::Memo;
use super::support::{AUTHOR, AUTHOR_URL, REPO_URL};
use crate::commands::{self, Background, Preferences};
use crate::settings::MAX_PAYMENT_NOTICE_DAYS;
use crate::state::AppState;
use egui::text::{LayoutJob, TextWrapping};
use egui::{pos2, vec2, Align, Align2, Color32, CursorIcon, Event, Frame, Id, Key, Layout, Margin, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, ViewportId};
use licenses::Licenses;
use parking_lot::Mutex;
use serde_json::{json, Map, Value};
use std::cell::Cell;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use transfer::{Export, FolderDialog, Import};

// ---------------------------------------------------------------- what several pages use

/// Runs a change of the program's own settings or files in the background; an error is shown.
pub fn act<T: Send + 'static>(s: &Store, work: impl FnOnce(&Arc<AppState>) -> Res<T> + Send + 'static, done: impl FnOnce(&mut Store, T) + Send + 'static) {
    s.run(work, |s, out| {
        s.refresh_info();
        match out {
            Ok(v) => done(s, v),
            Err(e) => s.error(e),
        }
    });
}

/// Tells a page how a change it asked for ended.
#[derive(Clone, Default)]
pub struct Flag(Arc<AtomicU8>);

impl Flag {
    pub fn start(&self) -> Self {
        self.0.store(1, Ordering::Relaxed);
        self.clone()
    }
    pub fn end(&self, ok: bool) {
        self.0.store(if ok { 2 } else { 0 }, Ordering::Relaxed);
    }
    pub fn busy(&self) -> bool {
        self.0.load(Ordering::Relaxed) == 1
    }
    /// True once after it ended well.
    pub fn done(&self) -> bool {
        self.0.compare_exchange(2, 0, Ordering::Relaxed, Ordering::Relaxed).is_ok()
    }
}

/// The name of a field with a word about it.
pub fn label_hint(ui: &mut Ui, name: &str, hint: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        label(ui, name);
        ui.add(t(hint).size(12.0).faint());
    });
}

/// A panel with an icon before its name.
pub fn named<R>(ui: &mut Ui, mark: Option<Icon>, name: &str, actions: impl FnOnce(&mut Ui), add: impl FnOnce(&mut Ui) -> R) -> R {
    panel(ui, 20.0, |ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 12.0);
        row_ends(
            ui,
            26.0,
            |ui| {
                if let Some(i) = mark {
                    icon(ui, i, 14.0, c().muted);
                }
                ui.add(t(name).w(600.0));
            },
            actions,
        );
        add(ui)
    })
    .inner
}

pub fn note(ui: &mut Ui, text: impl Into<String>) {
    ui.add(t(text).size(12.0).faint().wrap());
}

/// Things side by side, all in the middle of a line this tall.
pub fn in_line<R>(ui: &mut Ui, tall: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.allocate_ui_with_layout(vec2(ui.available_width(), tall), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_height(tall);
        add(ui)
    })
    .inner
}

/// A line with a tick box that answers clicks over its whole width. `true` when it is clicked.
pub struct Tick {
    on: bool,
    text: T,
    sub: Option<T>,
    mark: Option<Icon>,
    color: Color32,
}

pub fn tick(on: bool, text: T) -> Tick {
    Tick { on, text, sub: None, mark: None, color: c().accent }
}

impl Tick {
    fn sub(mut self, v: T) -> Self {
        self.sub = Some(v.wrap());
        self
    }
    fn icon(mut self, v: Icon) -> Self {
        self.mark = Some(v);
        self
    }
    fn color(mut self, v: Color32) -> Self {
        self.color = v;
        self
    }
    pub fn clicked(self, ui: &mut Ui) -> bool {
        let lead = 36.0 + if self.mark.is_some() { 24.0 } else { 0.0 };
        let wide = ui.available_width() - lead - 8.0;
        let text = self.text.galley(ui, wide);
        let sub = self.sub.as_ref().map(|t| t.galley(ui, wide));
        let tall = (text.size().y + sub.as_ref().map_or(0.0, |g| g.size().y) + 12.0).max(30.0);
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), tall), Sense::click());
        if ui.is_rect_visible(rect) {
            if r.hovered() {
                ui.painter().rect_filled(rect, 8, c().hover);
            }
            focus_ring(ui, &r, rect, 8);
            // The box stands at the first line of the text.
            let top = if sub.is_some() || text.rows.len() > 1 { rect.top() + 6.0 } else { rect.center().y - text.size().y / 2.0 };
            let first = top + text.rows.first().map_or(0.0, |r| r.height()) / 2.0;
            let b = Rect::from_center_size(pos2(rect.left() + 16.0, first), Vec2::splat(16.0));
            let line = if self.on { self.color } else if r.hovered() { c().muted } else { mix(c().muted, 0.4, c().line) };
            ui.painter().rect(b, 5, if self.on { self.color } else { c().bg }, Stroke::new(1.5, line), StrokeKind::Inside);
            if self.on {
                icon_at(ui.painter(), icons::CHECK, b.shrink(1.5), c().accent_ink);
            }
            if let Some(i) = self.mark {
                icon_at(ui.painter(), i, Rect::from_center_size(pos2(rect.left() + 44.0, first), Vec2::splat(16.0)), c().muted);
            }
            let x = rect.left() + lead;
            let at = self.text.paint(ui, pos2(x, top), Align2::LEFT_TOP, wide);
            if let Some(t) = self.sub {
                t.paint(ui, pos2(x, at.bottom()), Align2::LEFT_TOP, wide);
            }
        }
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, self.on, text.text()));
        r.clicked()
    }
}

/// A paragraph with one text in it that acts as a button: `parts` is the translated text, and the
/// place `{link}` in it holds `link`.
fn with_link(ui: &mut Ui, parts: Vec<Part>, style: T, link: &str, tip: &str) -> bool {
    let accent = style.clone().color(c().accent);
    let mut job = LayoutJob { wrap: TextWrapping { max_width: ui.available_width(), ..Default::default() }, ..Default::default() };
    let (mut from, mut to, mut at) = (0, 0, 0);
    for p in parts {
        let (text, look) = match p {
            Part::Text(s) => (s, &style),
            Part::Var(_) => (link, &accent),
        };
        let n = text.chars().count();
        if matches!(p, Part::Var(_)) {
            (from, to) = (at, at + n);
        }
        at += n;
        job.append(text, 0.0, egui::TextFormat { line_height: Some(20.0), ..look.format() });
    }
    let g = ui.ctx().fonts_mut(|f| f.layout_job(job));
    let (rect, _) = ui.allocate_exact_size(g.size(), Sense::hover());
    ui.painter().galley(rect.min, g.clone(), c().text);
    // The link can go over the end of a line: every piece of it answers.
    let (mut first, mut clicked) = (0, false);
    let mut pieces = Vec::new();
    for row in &g.rows {
        let n = row.glyphs.len();
        let (a, b) = (from.max(first), to.min(first + n));
        if a < b {
            let (l, r) = (&row.glyphs[a - first], &row.glyphs[b - 1 - first]);
            let min = rect.min + row.pos.to_vec2();
            pieces.push(Rect::from_min_max(min + vec2(l.pos.x, 0.0), min + vec2(r.pos.x + r.advance_width, row.height())));
        }
        first += n + usize::from(row.ends_with_newline);
    }
    let id = ui.next_auto_id().with(link);
    let all: Vec<_> = pieces.iter().enumerate().map(|(i, p)| ui.interact(*p, id.with(i), Sense::click())).collect();
    let hot = all.iter().any(|r| r.hovered());
    for (r, p) in all.into_iter().zip(pieces) {
        if hot {
            ui.painter().hline(p.x_range(), p.bottom() - 3.0, Stroke::new(1.0, c().accent));
        }
        clicked |= r.on_hover_cursor(CursorIcon::PointingHand).tip(tip).clicked();
    }
    clicked
}

// ---------------------------------------------------------------- the page

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Workspace,
    Appearance,
    Notices,
    Automation,
    About,
}

const TABS: [(Tab, Icon); 5] = [(Tab::Workspace, icons::FOLDER_OPEN), (Tab::Appearance, icons::PALETTE), (Tab::Notices, icons::BELL), (Tab::Automation, icons::WORKFLOW), (Tab::About, icons::INFO)];

fn tab_label(t: Tab) -> &'static str {
    match t {
        Tab::Workspace => tr("Workspace"),
        Tab::Appearance => tr("Appearance"),
        Tab::Notices => tr("Notices"),
        Tab::Automation => tr("Automation"),
        Tab::About => tr("About"),
    }
}

#[derive(Default)]
pub struct Settings {
    /// The tab open last; Settings opens on it again while the program runs.
    tab: Tab,
    repairing: Flag,
    git: GitSync,
    export: Export,
    import: Import,
    obsidian: Obsidian,
    template: Load<Value>,
    rules: Load<Value>,
    keys: Recorder,
    licenses: Licenses,
    /// Files with a problem: path and what is wrong.
    bad: Memo<Vec<(String, String)>>,
    /// Projects by name.
    projects: Memo<Vec<Rec>>,
}

impl Settings {
    pub fn show(&mut self, ui: &mut Ui, s: &mut Store) {
        page_head(ui, t(tr("Settings")), "", |_| {});
        let area = ui.available_rect_before_wrap();
        let menu = Rect::from_min_size(area.min + vec2(32.0, 0.0), vec2(192.0, area.height()));
        self.menu(&mut ui.new_child(UiBuilder::new().id_salt("menu").max_rect(menu).layout(Layout::top_down(Align::LEFT))));
        // Only the panels of the open tab scroll; the menu stays in place.
        let body = Rect::from_min_max(pos2(menu.right() + 24.0, area.top()), area.max);
        let mut ui = ui.new_child(UiBuilder::new().id_salt("tab").max_rect(body).layout(Layout::top_down(Align::LEFT)));
        ui.set_clip_rect(body.expand2(vec2(12.0, 0.0)).intersect(ui.clip_rect()));
        let shown = motion::entrance(ui.ctx(), Id::unique(("settings-tab", self.tab as u8)), 0.18);
        ui.set_opacity(0.25 + 0.75 * shown);
        scroll(&mut ui, self.tab as u8, |ui| {
            Frame::new().inner_margin(Margin { left: 0, right: 32, top: 0, bottom: 32 }).show(ui, |ui| {
                ui.set_width(ui.available_width().min(1100.0));
                ui.spacing_mut().item_spacing = vec2(16.0, 20.0);
                if ui.available_width() >= 880.0 {
                    cols(ui, 2, 20.0, |ui, i| {
                        ui.spacing_mut().item_spacing.y = 20.0;
                        self.column(ui, s, i)
                    });
                } else {
                    self.column(ui, s, 0);
                    self.column(ui, s, 1);
                }
            });
        });
        self.licenses.show(&ui, s);
    }

    /// The menu of the settings pages, drawn like the main sidebar.
    fn menu(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 1.0;
        let top = ui.cursor().top();
        let now = TABS.iter().position(|(t, _)| *t == self.tab).unwrap_or(0);
        let y = motion::glide(ui.ctx(), Id::unique("settings-menu"), now as f32 * 33.0, 0.2);
        let at = Rect::from_min_size(pos2(ui.cursor().left(), top + y), vec2(192.0, 32.0));
        ui.painter().rect(at, 8, c().raised, Stroke::new(1.0, c().line), StrokeKind::Inside);
        for (tab, mark) in TABS {
            let active = tab == self.tab;
            let (rect, r) = ui.allocate_exact_size(vec2(192.0, 32.0), Sense::click());
            if r.hovered() && !active {
                ui.painter().rect_filled(rect, 8, fade(c().hover, 0.6));
            }
            focus_ring(ui, &r, rect, 8);
            let color = if active || r.hovered() { c().text } else { c().muted };
            icon_at(ui.painter(), mark, Rect::from_center_size(pos2(rect.left() + 18.0, rect.center().y), Vec2::splat(15.0)), color);
            t(tab_label(tab)).color(color).paint(ui, pos2(rect.left() + 36.0, rect.center().y), Align2::LEFT_CENTER, rect.width() - 44.0);
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, active, tab_label(tab)));
            if r.clicked() {
                self.tab = tab;
            }
        }
    }

    /// The two columns of a tab stack their panels independently, so a short panel does not leave
    /// a gap under itself the height of its taller neighbour.
    fn column(&mut self, ui: &mut Ui, s: &mut Store, i: usize) {
        match (self.tab, i) {
            (Tab::Workspace, 0) => {
                self.workspace(ui, s);
                self.git.panel(ui, s);
            }
            (Tab::Workspace, _) => {
                self.transfer(ui, s);
                named(ui, None, tr("Import from Obsidian"), |_| {}, |ui| self.obsidian.show(ui, s));
            }
            (Tab::Appearance, 0) => self.appearance(ui, s),
            (Tab::Appearance, _) => {
                sidebar(ui, s);
                self.anonymous(ui, s);
            }
            (Tab::Notices, 0) => self.background(ui, s),
            (Tab::Notices, _) => self.keys.panel(ui, s),
            (Tab::Automation, 0) => self.rules(ui, s),
            (Tab::Automation, _) => self.template(ui, s),
            (Tab::About, 0) => self.about(ui, s),
            (Tab::About, _) => {}
        }
    }

    fn by_name(&mut self, s: &Store) -> std::rc::Rc<Vec<Rec>> {
        let snap = s.snap();
        self.projects.get(snap.rev, || {
            let mut list = snap.list("project");
            list.sort_by_cached_key(|p| p.title().to_lowercase());
            list
        })
    }

    // ------------------------------------------------------------ workspace

    fn workspace(&mut self, ui: &mut Ui, s: &mut Store) {
        let snap = s.snap();
        named(ui, None, tr("Workspace"), |_| {}, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            label(ui, tr("Folder"));
            let show = btn(tr("Show")).icon(icons::FOLDER_OPEN);
            row_ends(ui, 34.0, |ui| read_only(ui, &snap.root), |ui| {
                if show.clicked(ui) {
                    s.open_path(&snap.root);
                }
            });
            note(ui, tr("All your data lives here as Markdown. You can edit, copy or back it up with any tool."));
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                if btn(tr("Switch workspace")).clicked(ui) {
                    s.close_workspace();
                }
                if btn(tr("Repair missing ids")).icon(icons::WRENCH).busy(self.repairing.busy()).clicked(ui) {
                    let flag = self.repairing.start();
                    s.write(commands::repair_workspace, move |s, changed| {
                        flag.end(false);
                        match changed {
                            Some(list) if list.is_empty() => s.ok(tr("Nothing to repair — every record has an id")),
                            Some(list) => s.ok(trf("Assigned ids in {count}", &[("count", &plural(list.len(), "file"))])),
                            None => {}
                        }
                    });
                }
            });
            if !snap.issues.is_empty() {
                ui.add_space(8.0);
                Frame::new().fill(c().bg).stroke(Stroke::new(1.0, c().line)).corner_radius(8).inner_margin(12).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for i in snap.issues.iter().take(8) {
                        ui.add(t(i).size(12.0).color(c().orange).wrap());
                    }
                });
            }
            let bad = self.bad.get(snap.rev, || snap.records.iter().filter_map(|r| r.issues.first().map(|i| (r.path.clone(), i.clone()))).take(12).collect());
            if !bad.is_empty() {
                ui.add_space(8.0);
                label(ui, tr("Files that need attention"));
                for (path, what) in bad.iter() {
                    let wide = ui.available_width();
                    row_ends(ui, 18.0, |ui| { ui.add(t(path).size(12.0).mono().muted()); }, |ui| {
                        ui.set_max_width(wide * 0.6);
                        ui.add(t(what).size(12.0).color(c().orange));
                    });
                }
            }
        });
    }

    /// One archive with the whole workspace, out and back in, without opening its folder.
    fn transfer(&mut self, ui: &mut Ui, s: &mut Store) {
        named(ui, Some(icons::ARCHIVE), tr("Export and import"), |_| {}, |ui| {
            ui.add(t(tr("One archive with the whole workspace, to move it to another computer or keep a copy. The program's own settings, the access token and the repositories open to agents are not in it.")).muted().wrap());
            ui.horizontal_wrapped(|ui| {
                self.export.button(ui, s);
                self.import.button(ui, s);
            });
        });
    }

    // ------------------------------------------------------------ appearance

    fn appearance(&mut self, ui: &mut Ui, s: &mut Store) {
        named(ui, None, tr("Appearance & tools"), |_| {}, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            label(ui, tr("Theme"));
            let now = find(&s.settings.theme).id;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for th in &THEMES {
                    let active = th.id == now;
                    let text = t(theme_label(th));
                    let (rect, r) = ui.allocate_exact_size(vec2(text.width(ui) + 44.0, 32.0), Sense::click());
                    let (fill, line) = if active { (c().raised, c().accent) } else if r.hovered() { (c().hover, c().line) } else { (Color32::TRANSPARENT, c().line) };
                    ui.painter().rect(rect, 8, fill, Stroke::new(1.0, line), StrokeKind::Inside);
                    focus_ring(ui, &r, rect, 8);
                    // The swatch takes its colours from the theme itself.
                    let mid = pos2(rect.left() + 17.0, rect.center().y);
                    for (from, color) in [(0.25, th.palette.bg), (0.75, th.palette.accent)] {
                        let half: Vec<Pos2> = (0..=16).map(|i| mid + Vec2::angled((from + 0.5 * i as f32 / 16.0) * std::f32::consts::TAU) * 8.0).collect();
                        ui.painter().add(egui::Shape::convex_polygon(half, color, Stroke::NONE));
                    }
                    ui.painter().circle_stroke(mid, 8.5, Stroke::new(1.0, c().line));
                    text.color(if active || r.hovered() { c().text } else { c().muted }).paint(ui, pos2(rect.left() + 32.0, rect.center().y), Align2::LEFT_CENTER, f32::INFINITY);
                    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, active, theme_label(th)));
                    if r.clicked() && !active {
                        s.set_theme(th.id);
                    }
                }
            });
            ui.add_space(8.0);
            label(ui, tr("Language"));
            let list: Vec<Opt> = LANGUAGES.iter().map(|(id, name)| opt(*id, *name)).collect();
            let lang = LANGUAGES.iter().find(|(id, _)| *id == s.settings.language).unwrap_or(&LANGUAGES[0]).0;
            if let Some(id) = select(ui, ui.available_width(), lang, &list) {
                s.set_language(&id);
            }
            ui.add_space(8.0);
            label_hint(ui, tr("Editor command"), tr("used by “Open in editor”"));
            if let Some(v) = inline(ui, Id::unique("editor-command"), &s.settings.editor_command, |text| field(text, "code")) {
                s.prefer(Preferences { editor_command: Some(meta::or(v.trim(), "code").to_string()), ..Default::default() });
                s.ok(tr("Editor command saved"));
            }
            ui.add_space(8.0);
            label(ui, tr("App data"));
            read_only(ui, &crate::fsutil::display(&crate::settings::data_dir()));
            note(ui, trf("Settings live in this folder next to the program, not in your user profile. Version {version}.", &[("version", &env!("CARGO_PKG_VERSION"))]));
        });
    }

    fn anonymous(&mut self, ui: &mut Ui, s: &mut Store) {
        let list = self.by_name(s);
        named(ui, Some(icons::EYE_OFF), tr("Anonymous mode"), |_| {}, |ui| {
            ui.add(t(tr("For streams, screenshots and screen sharing. While the mode is on (switch in the title bar), everything that belongs to the projects checked below is blurred: names, tasks, repositories, documents, reports and related subscriptions. The Subscriptions, Income and Expenses pages are blurred as a whole; each has a switch at its top if you want it to stay readable.")).muted().wrap());
            let on = s.settings.anonymous_mode;
            ui.add(t(if on { tr("Anonymous mode is on.") } else { tr("Anonymous mode is off.") }).size(12.0).color(if on { c().violet } else { c().faint }).wrap());
            if list.is_empty() {
                ui.add(t(tr("No projects yet.")).faint());
            }
            egui::ScrollArea::vertical().id_salt("anonymous").min_scrolled_height(256.0).max_height(256.0).auto_shrink([false, true]).show(ui, |ui| {
                rows(ui, list.len(), 32.0, |ui, i, _| {
                    let p = &list[i];
                    let marked = s.marked(&p.id);
                    if tick(marked, t(p.title()).hide(s.hidden(Some(&p.id)))).color(c().violet).clicked(ui) {
                        s.set_anonymous(None, Some(p.id.clone()), None, Some(!marked));
                    }
                });
            });
        });
    }

    // ------------------------------------------------------------ notices

    /// What the program does while its window is closed or behind other windows.
    fn background(&mut self, ui: &mut Ui, s: &mut Store) {
        let projects = self.by_name(s);
        named(ui, Some(icons::BELL), tr("Tray and notices"), |_| {}, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let now = s.settings.clone();
            let save = |s: &Store, b: Background| act(s, move |core| commands::set_background(core, b), |_, _| {});
            let hint = |v: &str| t(v).size(12.0).faint();
            if tick(now.close_to_tray, t(tr("Keep running in the tray"))).sub(hint(tr("Closing the window hides it. The tray icon opens it again; its menu has Quit."))).clicked(ui) {
                save(s, Background { close_to_tray: Some(!now.close_to_tray), ..Default::default() });
            }
            ui.add_space(8.0);
            label_hint(ui, tr("Notices"), tr("a small window in the corner of the screen"));
            if tick(now.notify_tasks, t(tr("Tasks due today and overdue"))).sub(hint(tr("Once a day, for all tasks together."))).clicked(ui) {
                save(s, Background { notify_tasks: Some(!now.notify_tasks), ..Default::default() });
            }
            if tick(now.notify_payments, t(tr("Subscription payments"))).sub(hint(tr("Ahead of the payment, and again on its day."))).clicked(ui) {
                save(s, Background { notify_payments: Some(!now.notify_payments), ..Default::default() });
            }
            if now.notify_payments {
                in_line(ui, 36.0, |ui| {
                    ui.add_space(28.0);
                    ui.add(t(tr("Announce a payment")).muted());
                    let list: Vec<Opt> = (0..=MAX_PAYMENT_NOTICE_DAYS)
                        .map(|d| opt(d.to_string(), if d == 0 { tr("on its day only").to_string() } else { trf("{count} ahead", &[("count", &plural(d as usize, "day"))]) }))
                        .collect();
                    if let Some(v) = select(ui, ui.available_width().min(190.0), &now.notify_payment_days.to_string(), &list) {
                        save(s, Background { notify_payment_days: v.parse().ok(), ..Default::default() });
                    }
                });
                ui.add_space(4.0);
            }
            if tick(now.notify_reports, t(tr("Reports from agents"))).sub(hint(tr("When an agent writes a report while this window is not in front."))).clicked(ui) {
                save(s, Background { notify_reports: Some(!now.notify_reports), ..Default::default() });
            }
            if tick(now.notify_review, t(tr("Tasks ready for review"))).sub(hint(tr("When an agent or another program moves a task into Review while this window is not in front."))).clicked(ui) {
                save(s, Background { notify_review: Some(!now.notify_review), ..Default::default() });
            }
            if !projects.is_empty() {
                ui.add_space(8.0);
                label_hint(ui, tr("Notices from projects"), tr("in this workspace"));
                let empty = Vec::new();
                let muted = now.muted_projects.get(now.workspace.as_deref().unwrap_or("")).unwrap_or(&empty);
                grid_of(ui, projects.len(), 2, 30.0, 0.0, &mut |ui, i| {
                    let p = &projects[i];
                    let off = muted.contains(&p.id);
                    let name = t(p.title()).hide(s.hidden(Some(&p.id)));
                    if tick(!off, if off { name.faint() } else { name }).clicked(ui) {
                        let id = p.id.clone();
                        act(s, move |core| commands::set_project_muted(core, id, !off), |_, _| {});
                    }
                });
            }
            ui.add_space(8.0);
            note(ui, tr("Notices appear only while the program runs, so they work best together with the tray. In anonymous mode they say how many, never what."));
        });
    }

    // ------------------------------------------------------------ automation

    /// "If - then" rules: changes the program makes by itself. Kept in the workspace (Rules.md),
    /// so they belong to the workspace, not to this computer; all are off until switched on here.
    fn rules(&mut self, ui: &mut Ui, s: &mut Store) {
        let snap = s.snap();
        // Read again when records change: the file can be edited outside.
        let info = match self.rules.get(s, &format!("{} {}", snap.root, snap.rev), commands::rules_get) {
            Some(Ok(v)) => v.clone(),
            _ => return,
        };
        named(ui, Some(icons::WORKFLOW), tr("Rules"), |_| {}, |ui| {
            for r in info["rules"].as_array().into_iter().flatten() {
                let word = |k: &str| r[k].as_str().unwrap_or("").to_string();
                let (when, then, on) = (word("when"), word("then"), r["on"].as_bool().unwrap_or(false));
                let text = match then.as_str() {
                    "close_milestone" => tr("When every task of a milestone is done, set the milestone to done").to_string(),
                    "raise_priority" => tr("When a task is past its due date, raise its priority one step, once, and say so").to_string(),
                    _ => word("text"),
                };
                if tick(on, t(text).wrap()).sub(t(format!("{when} → {then}")).size(11.0).mono().faint()).clicked(ui) {
                    s.write(move |core| commands::rules_set(core, when, then, !on), |_, _| {});
                    self.rules.refresh();
                }
            }
            for u in info["unknown"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                ui.add(t(u).size(12.0).color(c().orange).wrap());
            }
            let file = t(info["file"].as_str().unwrap_or("")).size(12.0).mono().faint();
            rich(ui, "Stored in {file} in the workspace. The program checks them every few minutes; every change they make is in the agent log under Rules.", t("").size(12.0).faint(), &[("file", file)]);
        });
    }

    /// The tasks every new project starts with: `_Templates/Project tasks.md` in the workspace.
    fn template(&mut self, ui: &mut Ui, s: &mut Store) {
        let snap = s.snap();
        let info = match self.template.get(s, &snap.root, commands::template_info) {
            Some(Ok(v)) => v.clone(),
            _ => return,
        };
        let exists = info["exists"].as_bool().unwrap_or(false);
        let tasks = info["tasks"].as_array().cloned().unwrap_or_default();
        named(ui, Some(icons::LIST_CHECKS), tr("New project tasks"), |_| {}, |ui| {
            ui.add(t(tr("Every new project starts with the tasks of this template, made by you or by an agent. One list item of the file is one task.")).muted().wrap());
            if !exists {
                ui.add(t(tr("There is no template: new projects start empty.")).faint().wrap());
            } else if tasks.is_empty() {
                ui.add(t(tr("The template has no tasks yet: new projects start empty.")).faint().wrap());
            } else {
                rows(ui, tasks.len(), 22.0, |ui, i, rect| {
                    let task = &tasks[i];
                    let color = meta::priority_color(task["priority"].as_str().unwrap_or("medium"));
                    ui.painter().circle_filled(pos2(rect.left() + 3.0, rect.center().y), 3.0, color);
                    ui.add_space(6.0);
                    ui.add(t(task["title"].as_str().unwrap_or("")));
                    for g in task["tags"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                        ui.add(t(format!("#{g}")).size(12.0).faint());
                    }
                });
            }
            ui.horizontal_wrapped(|ui| {
                if exists {
                    if btn(tr("Edit the template")).small().ghost().clicked(ui) {
                        let path = info["path"].as_str().unwrap_or("").to_string();
                        act(s, move |core| commands::open_in_editor(core, path), |_, _| {});
                    }
                } else if btn(tr("Create the template")).small().ghost().clicked(ui) {
                    self.template.refresh();
                    let _ = self.template.get(s, &snap.root, commands::template_create);
                }
                if btn(tr("Refresh")).small().ghost().busy(self.template.loading()).clicked(ui) {
                    self.template.refresh();
                }
                ui.add(t(info["file"].as_str().unwrap_or("")).size(11.0).mono().faint());
            });
        });
    }

    // ------------------------------------------------------------ about

    /// Who made the program, its links and terms.
    fn about(&mut self, ui: &mut Ui, s: &mut Store) {
        named(ui, Some(icons::INFO), tr("About"), |_| {}, |ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 10.0);
            ui.add(h(format!("GH Finishline Tracker {}", env!("CARGO_PKG_VERSION")), 14.0));
            ui.horizontal(|ui| {
                ui.add(t(tr("Made by")).muted());
                if link(ui, t(AUTHOR).color(c().accent)).tip(AUTHOR_URL).clicked() {
                    s.open_link(AUTHOR_URL);
                }
            });
            let muted = t("").muted();
            if with_link(ui, parts("New versions and source code: {link}. Links open in your browser."), muted.clone(), REPO_URL.trim_start_matches("https://"), REPO_URL) {
                s.open_link(REPO_URL);
            }
            if with_link(ui, parts("The program is provided as is, without warranty of any kind, as far as the law allows. Keep backups of your workspace. {link} shows the full terms and the licenses of the components the program includes."), muted, tr("Licenses"), "") {
                self.licenses.open = true;
            }
            note(ui, trf("© 2026 {author}. All rights reserved.", &[("author", &AUTHOR)]));
        });
    }
}

/// A value in the frame of a field that cannot be changed.
fn read_only(ui: &mut Ui, text: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
    ui.painter().rect(rect, 8, c().bg, Stroke::new(1.0, c().line), StrokeKind::Inside);
    let mut inner = ui.new_child(UiBuilder::new().max_rect(rect.shrink2(vec2(10.0, 0.0))).layout(Layout::left_to_right(Align::Center)));
    inner.add(t(text).size(12.0).mono().select());
}

/// Which sections the sidebar shows. Saved in workspace.md, so every workspace has its own set.
fn sidebar(ui: &mut Ui, s: &mut Store) {
    named(ui, None, tr("Sidebar"), |_| {}, |ui| {
        ui.add(t(tr("Untick the sections you do not use in this workspace. A hidden section keeps its records and its files, and agents can still work with them; you can bring it back here at any time.")).muted().wrap());
        let list: Vec<_> = NAV.iter().filter(|n| n.view != View::Dashboard).collect();
        let off = list.iter().filter(|n| s.section_off(n.id)).count();
        grid_of(ui, list.len(), 2, 32.0, 2.0, &mut |ui, i| {
            let n = list[i];
            let hidden = s.section_off(n.id);
            let name = t(nav_label(n.view));
            if tick(!hidden, if hidden { name.faint() } else { name }).icon(n.icon).clicked(ui) {
                let next: Vec<&str> = NAV.iter().map(|x| x.id).filter(|id| if *id == n.id { !hidden } else { s.section_off(id) }).collect();
                // An empty list is removed from the file.
                let value = if next.is_empty() { Value::Null } else { json!(next) };
                let changes = Map::from_iter([("hidden_sections".to_string(), value)]);
                s.write(move |core| commands::update_workspace_config(core, changes), |_, _| {});
            }
        });
        note(ui, if off > 0 { trf("{n} hidden. Their Ctrl+number shortcuts are off; the other sections keep their numbers.", &[("n", &off)]) } else { tr("Every section is shown.").to_string() });
    });
}

// ---------------------------------------------------------------- the workspace in Git

#[derive(Default)]
struct GitSync {
    /// The state and the newest commits.
    state: Load<(Value, Vec<Value>)>,
    job: Slot<(&'static str, Res<Value>)>,
    busy: Option<&'static str>,
    message: String,
    remote: String,
    out: String,
}

impl GitSync {
    fn run(&mut self, s: &Store, action: &'static str, message: Option<String>, url: Option<String>) {
        self.busy = Some(action);
        self.job.run(s, move |core| (action, commands::ws_git(core, action, message, url)));
    }

    fn panel(&mut self, ui: &mut Ui, s: &mut Store) {
        if let Some((action, out)) = self.job.take() {
            self.busy = None;
            self.state.refresh();
            match out {
                Ok(v) => {
                    self.out = meta::or(v["output"].as_str().unwrap_or("").trim(), tr("Done.")).to_string();
                    s.ok(trf("git {action} finished", &[("action", &action)]));
                    if action == "commit" {
                        self.message.clear();
                    }
                }
                Err(e) => {
                    self.out = e;
                    s.error(trf("git {action} failed — see the output below", &[("action", &action)]));
                }
            }
        }
        let snap = s.snap();
        let now = self.state.get(s, &format!("{} {}", snap.root, snap.rev), |core| {
            let st = commands::ws_git(core, "status", None, None)?;
            // A repository without a commit has no log.
            let log = if st["is_repo"] == true { commands::ws_git(core, "log", None, None).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default() } else { Vec::new() };
            Ok((st, log.into_iter().take(5).collect()))
        });
        let now = now.cloned();
        named(ui, Some(icons::GIT_BRANCH), tr("Sync with Git"), |_| {}, |ui| {
            match &now {
                None => {
                    spinner(ui, 16.0);
                }
                Some(Err(e)) => {
                    ui.add(t(e).size(12.0).color(c().p1).wrap());
                }
                Some(Ok((st, _))) if st["is_repo"] != true => {
                    ui.add(t(tr("The workspace is not a Git repository. Initialize one to keep history and sync through GitHub, GitLab or any Git remote.")).muted().wrap());
                    if btn(tr("Initialize Git")).primary().busy(self.busy.is_some()).clicked(ui) {
                        self.run(s, "init", None, None);
                    }
                }
                Some(Ok((st, log))) => self.repo(ui, s, st, log),
            }
            if !self.out.is_empty() {
                Frame::new().fill(c().bg).corner_radius(8).inner_margin(12).show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("git-out").min_scrolled_height(136.0).max_height(136.0).auto_shrink([false, true]).show(ui, |ui| ui.add(t(&self.out).size(11.0).mono().muted().wrap().select()));
                });
            }
        });
    }

    fn repo(&mut self, ui: &mut Ui, s: &mut Store, st: &Value, log: &[Value]) {
        let text = |k: &str| st[k].as_str().unwrap_or("");
        let num = |k: &str| st[k].as_u64().unwrap_or(0) as usize;
        let idle = self.busy.is_none();
        ui.horizontal_wrapped(|ui| {
            if !text("branch").is_empty() {
                chip(ui, text("branch"), c().p3);
            }
            ui.add(t(plural(st["changes"].as_array().map_or(0, Vec::len), "changed file")).muted());
            if !text("upstream").is_empty() {
                ui.add(t(format!("· ↑{} ↓{} {}", num("ahead"), num("behind"), text("upstream"))).muted());
            }
            if num("conflicts") > 0 {
                chip(ui, plural(num("conflicts"), "conflict"), c().p1);
            }
        });
        if num("conflicts") > 0 {
            Frame::new().fill(fade(c().p1, 0.1)).corner_radius(8).inner_margin(12).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(t(tr("Some files have merge conflicts. Open them in your editor, keep the right lines, remove the <<<<<<< / >>>>>>> markers, then commit. The app refreshes automatically.")).size(12.0).color(c().p1).wrap());
            });
        }
        let ready = idle && !self.message.trim().is_empty();
        let commit = Cell::new(false);
        row_ends(
            ui,
            34.0,
            |ui| {
                let r = field(&mut self.message, tr("Commit message")).show(ui);
                commit.set(commit.get() || ready && entered(ui, &r));
            },
            |ui| commit.set(btn(tr("Commit all")).primary().enabled(ready).busy(self.busy == Some("commit")).clicked(ui)),
        );
        if commit.get() {
            self.run(s, "commit", Some(self.message.clone()), None);
        }
        let linked = idle && !text("remote").is_empty();
        ui.horizontal(|ui| {
            if btn(tr("Pull")).enabled(linked).busy(self.busy == Some("pull")).clicked(ui) {
                self.run(s, "pull", None, None);
            }
            if btn(tr("Push")).enabled(linked).busy(self.busy == Some("push")).clicked(ui) {
                self.run(s, "push", None, None);
            }
        });
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            label_hint(ui, tr("Remote URL"), meta::or(text("remote"), tr("no remote")));
            let ready = idle && !self.remote.trim().is_empty();
            let set = Cell::new(false);
            row_ends(
                ui,
                34.0,
                |ui| {
                    let r = field(&mut self.remote, "git@github.com:me/workspace.git").mono().size(12.0).show(ui);
                    set.set(set.get() || ready && entered(ui, &r));
                },
                |ui| set.set(btn(tr("Set")).enabled(ready).busy(self.busy == Some("remote")).clicked(ui)),
            );
            if set.get() {
                self.run(s, "remote", None, Some(self.remote.trim().to_string()));
            }
        });
        if !log.is_empty() {
            rows(ui, log.len(), 20.0, |ui, i, rect| {
                let v = |k: &str| log[i][k].as_str().unwrap_or("");
                row_ends(
                    ui,
                    rect.height(),
                    |ui| {
                        ui.add(t(v("short")).size(12.0).mono().faint());
                        ui.add(t(v("subject")).size(12.0));
                    },
                    |ui| {
                        ui.add(t(meta::rel_day(v("date"))).size(12.0).faint());
                    },
                );
            });
        }
    }
}

/// Was Enter pressed in this field?
pub fn entered(ui: &Ui, r: &egui::Response) -> bool {
    r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}

// ---------------------------------------------------------------- import from Obsidian

#[derive(Default)]
struct Obsidian {
    source: String,
    /// Read access for agents is never given by default: the owner ticks it.
    share: bool,
    dialog: FolderDialog,
    job: Slot<Res<crate::importer::ImportResult>>,
    result: String,
}

impl Obsidian {
    fn show(&mut self, ui: &mut Ui, s: &mut Store) {
        if let Some(path) = self.dialog.taken() {
            self.source = path;
        }
        match self.job.take() {
            Some(Ok(r)) => {
                s.refresh_info();
                let projects = plural(r.projects.len(), "project");
                self.result = trf("Imported {projects} and {reports}.", &[("projects", &projects), ("reports", &plural(r.reports.len(), "report"))]);
                if !r.skipped.is_empty() {
                    self.result += &format!(" {}", trf("Skipped: {names}.", &[("names", &r.skipped.join(", "))]));
                }
                s.ok(trf("Imported {projects}", &[("projects", &projects)]));
            }
            Some(Err(e)) => s.error(e),
            None => {}
        }
        ui.add(t(tr("Bring in project pages and reports from an Obsidian vault that has a Projects folder. The vault itself is only read.")).muted().wrap());
        row_ends(
            ui,
            34.0,
            |ui| {
                field(&mut self.source, tr("Path to the Obsidian vault")).mono().size(12.0).show(ui);
            },
            |ui| {
                if btn(tr("Browse")).icon(icons::FOLDER_OPEN).clicked(ui) {
                    self.dialog.ask(s, tr("Choose the Obsidian tracker folder"));
                }
            },
        );
        if tick(self.share, t(tr("Let agents read the imported repositories (read-only)")).size(12.0).muted().wrap()).clicked(ui) {
            self.share = !self.share;
        }
        if btn(tr("Import")).primary().icon(icons::IMPORT).enabled(!self.source.trim().is_empty()).busy(self.job.busy()).clicked(ui) {
            let (from, share) = (self.source.trim().to_string(), self.share);
            self.job.run(s, move |core| commands::import_obsidian(core, from, share));
        }
        if !self.result.is_empty() {
            ui.add(t(&self.result).color(c().ok).wrap());
        }
    }
}

// ---------------------------------------------------------------- the hotkey of quick entry

/// Quick entry: a one-line window on top of everything, opened by a global hotkey even while this
/// window is behind others. Off until the owner switches it on.
///
/// While recording, the next key pressed with Ctrl, Alt, Shift or Win becomes the hotkey. Keys are
/// taken before the rest of the window sees them, or Ctrl+K would open the search instead.
#[derive(Default)]
struct Recorder {
    state: Arc<Mutex<Recording>>,
    hooked: bool,
}

#[derive(Default)]
struct Recording {
    on: bool,
    /// The frame this page was drawn in last: once it is left, recording is over.
    seen: u64,
    got: Option<String>,
}

impl Recorder {
    fn hook(&mut self, ctx: &egui::Context) {
        if std::mem::replace(&mut self.hooked, true) {
            return;
        }
        let state = self.state.clone();
        ctx.on_begin_pass(
            "hotkey",
            Arc::new(move |ui: &mut Ui| {
                let mut st = state.lock();
                if !st.on || ui.ctx().viewport_id() != ViewportId::ROOT {
                    return;
                }
                if st.seen + 2 < ui.ctx().cumulative_frame_nr() {
                    st.on = false;
                    return;
                }
                let (got, cancel) = ui.input_mut(take_keys);
                if cancel || got.is_some() {
                    st.on = false;
                }
                st.got = got.or(st.got.take());
            }),
        );
    }

    fn panel(&mut self, ui: &mut Ui, s: &mut Store) {
        self.hook(ui.ctx());
        let (recording, got) = {
            let mut st = self.state.lock();
            st.seen = ui.ctx().cumulative_frame_nr();
            (st.on, st.got.take())
        };
        let save = |s: &Store, keys: String| {
            let said = (!keys.is_empty()).then(|| trf("Quick entry: press {keys}", &[("keys", &key_label(&keys))]));
            act(
                s,
                move |core| commands::set_quick_entry(core, keys),
                |s, _| {
                    if let Some(text) = said {
                        s.ok(text);
                    }
                },
            );
        };
        if let Some(keys) = got {
            save(s, keys);
        }
        let current = s.settings.quick_entry_shortcut.clone();
        let record = |on: bool| self.state.lock().on = on;
        named(ui, Some(icons::KEYBOARD), tr("Quick entry"), |_| {}, |ui| {
            // No hotkey is chosen for the owner: switching it on waits for the keys to press.
            let on = !current.is_empty() || recording;
            let hint = t(tr("A one-line window opens on top of every program, even while this window is behind others.")).size(12.0).faint();
            if tick(on, t(tr("Add a task from anywhere with a hotkey")).wrap()).sub(hint).clicked(ui) {
                record(!on);
                if on && !current.is_empty() {
                    save(s, String::new());
                }
            }
            if on {
                in_line(ui, 28.0, |ui| {
                    ui.add_space(28.0);
                    ui.add(t(tr("Hotkey")).muted());
                    let keys = t(if recording { tr("Press the keys…").to_string() } else { key_label(&current) }).size(12.0).mono();
                    let (rect, _) = ui.allocate_exact_size(vec2(keys.width(ui) + 16.0, 24.0), Sense::hover());
                    ui.painter().rect(rect, 6, c().raised, Stroke::new(1.0, if recording { c().accent } else { c().line }), StrokeKind::Inside);
                    keys.paint(ui, rect.center(), Align2::CENTER_CENTER, f32::INFINITY);
                    if btn(if recording { tr("Cancel") } else { tr("Change") }).small().ghost().clicked(ui) {
                        record(!recording);
                    }
                });
            }
            if recording {
                note(ui, tr("Press the combination you want, with Ctrl, Alt, Shift or Win. Escape cancels."));
            }
            note(ui, tr("In the line: !high sets the priority, @name the project, #word a tag, and today, tomorrow, a weekday or a date the due date. Enter adds the task to To do."));
        });
    }
}

/// Takes every key out of the input: the hotkey pressed, and whether Escape was.
fn take_keys(i: &mut egui::InputState) -> (Option<String>, bool) {
    let win = i.key_down(Key::SuperLeft) || i.key_down(Key::SuperRight);
    let now = i.modifiers;
    let (mut got, mut cancel) = (None, false);
    i.events.retain(|e| {
        let (key, m) = match e {
            Event::Key { pressed: false, .. } | Event::Text(_) => return false,
            Event::Key { key, physical_key, modifiers, .. } => (physical_key.unwrap_or(*key), *modifiers),
            // These three come as what they usually do, not as keys.
            Event::Copy => (Key::C, now),
            Event::Cut => (Key::X, now),
            Event::Paste(_) => (Key::V, now),
            _ => return true,
        };
        cancel |= key == Key::Escape;
        let mut keys: Vec<&str> = [(m.ctrl, "Ctrl"), (m.alt, "Alt"), (m.shift, "Shift"), (win || m.mac_cmd, "Super")].into_iter().filter(|(on, _)| *on).map(|(_, n)| n).collect();
        if let (false, Some(code)) = (keys.is_empty(), code(key)) {
            keys.push(&code);
            got = Some(keys.join("+"));
        }
        false
    });
    (if cancel { None } else { got }, cancel)
}

/// The place of a key on the keyboard by the names of `KeyboardEvent.code`, as the core reads a
/// hotkey. `None` for a modifier and for keys that cannot be a hotkey.
fn code(key: Key) -> Option<String> {
    let name = key.name();
    Some(match key {
        Key::OpenBracket | Key::OpenCurlyBracket => "BracketLeft".into(),
        Key::CloseBracket | Key::CloseCurlyBracket => "BracketRight".into(),
        Key::Backtick => "Backquote".into(),
        Key::Backslash | Key::Pipe => "Backslash".into(),
        Key::Slash | Key::Questionmark => "Slash".into(),
        Key::Equals | Key::Plus => "Equal".into(),
        Key::Semicolon | Key::Colon => "Semicolon".into(),
        Key::Minus => "Minus".into(),
        Key::Quote => "Quote".into(),
        Key::Comma => "Comma".into(),
        Key::Period => "Period".into(),
        Key::Exclamationmark => "Digit1".into(),
        Key::ArrowUp => "ArrowUp".into(),
        Key::ArrowDown => "ArrowDown".into(),
        Key::ArrowLeft => "ArrowLeft".into(),
        Key::ArrowRight => "ArrowRight".into(),
        Key::Space | Key::Enter | Key::Tab | Key::Backspace | Key::Insert | Key::Delete | Key::Home | Key::End | Key::PageUp | Key::PageDown => format!("{key:?}"),
        _ if (Key::Num0..=Key::Num9).contains(&key) => format!("Digit{name}"),
        _ if (Key::A..=Key::Z).contains(&key) => format!("Key{name}"),
        _ if (Key::F1..=Key::F24).contains(&key) => name.into(),
        _ => return None,
    })
}

/// A hotkey as the core reads it (`Ctrl+Alt+KeyQ`) in the words of a keyboard (`Ctrl + Alt + Q`).
fn key_label(keys: &str) -> String {
    let short = |k: &str| -> String {
        let cut = k.strip_prefix("Key").or_else(|| k.strip_prefix("Digit")).filter(|r| r.len() == 1);
        cut.unwrap_or(k).to_string()
    };
    keys.split('+').map(short).collect::<Vec<_>>().join(" + ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every key the page can record is one the core can listen to.
    #[test]
    fn recorded_hotkeys_are_understood() {
        let mut n = 0;
        for key in Key::ALL {
            if let Some(code) = code(*key) {
                n += 1;
                assert!(format!("Ctrl+Alt+{code}").parse::<global_hotkey::hotkey::HotKey>().is_ok(), "{key:?} {code}");
            }
        }
        assert!(n > 80, "{n}");
        assert_eq!(code(Key::ControlLeft), None);
        assert_eq!(key_label("Ctrl+Alt+KeyQ"), "Ctrl + Alt + Q");
        assert_eq!(key_label("Super+Digit1"), "Super + 1");
        assert_eq!(key_label("Ctrl+F5"), "Ctrl + F5");
    }
}

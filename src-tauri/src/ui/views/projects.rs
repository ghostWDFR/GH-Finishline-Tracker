//! The list of projects and the page of one project.

use super::super::icons;
use super::super::kit::*;
use super::super::meta::{self, num, or, text};
use super::super::motion;
use super::super::store::{fields, Rec, Slot, Store, View};
use super::super::theme::{c, fade};
use super::super::tr::{plural, tr, trf};
use super::super::{markdown, Memo};
use super::dashboard::badge_at;
use super::docs::DocList;
use super::reports::ReportList;
use super::repositories::{self, Cards, Repo};
use super::tasks::Tasks;
use crate::commands;
use egui::{pos2, vec2, Align, Align2, Color32, CursorIcon, Id, Key, Layout, Margin, Mesh, Modifiers, Rect, Response, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2};
use parking_lot::Mutex;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
enum Filter {
    #[default]
    Play,
    Done,
    All,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
enum Tab {
    #[default]
    Overview,
    Tasks,
    Repository,
    Docs,
    Reports,
}

/// What the "New project" window holds.
#[derive(Default)]
struct NewProject {
    name: String,
    category: String,
    priority: String,
    repo: String,
    /// Read access for agents is never given by default: the owner ticks it.
    share: bool,
    folder: Slot<Option<PathBuf>>,
}

#[derive(Default)]
pub struct Projects {
    filter: Filter,
    shown: Memo<Vec<Rec>>,
    open_of: Memo<HashMap<String, usize>>,
    new: Option<NewProject>,
    /// The project whose page is open, and the frame it was last drawn in.
    page: (String, u64),
    tab: Tab,
    tasks: Tasks,
    docs: DocList,
    reports: ReportList,
    repos: ProjectRepos,
    editor: BodyEditor,
    /// The progress while its marker is dragged.
    progress: Option<i64>,
}

fn finished(p: &Rec) -> bool {
    matches!(text(p, "status"), "done" | "archived" | "abandoned")
}

fn at(x: f32, y: f32, side: f32) -> Rect {
    Rect::from_center_size(pos2(x, y), Vec2::splat(side))
}

/// The name of a field with a word about it at the right end.
pub fn label_hint(ui: &mut Ui, text: &str, hint: impl Into<String>) {
    let hint = hint.into();
    row_ends(ui, 16.0, |ui| label(ui, text), |ui| { ui.add(t(hint).size(11.0).faint()); });
}

// ---------------------------------------------------------------- list

const ROW: f32 = 62.0;

/// The left edges and widths of the seven columns.
fn columns(rect: Rect) -> [(f32, f32); 7] {
    // In a narrow window the names of the projects get the room first.
    let small = rect.width() < 960.0;
    let (gap, fixed) = if small { (10.0, [96.0, 72.0, 112.0, 76.0, 52.0]) } else { (16.0, [110.0, 100.0, 110.0, 80.0, 70.0]) };
    let room = rect.width() - 40.0 - 6.0 * gap - fixed.iter().sum::<f32>();
    let bar = (room * 1.3 / 3.5).max(if small { 96.0 } else { 150.0 });
    let mut x = rect.left() + 20.0;
    [(room - bar).max(80.0), fixed[0], bar, fixed[1], fixed[2], fixed[3], fixed[4]].map(|w| {
        let out = (x, w);
        x += w + gap;
        out
    })
}

impl Projects {
    pub fn show(&mut self, ui: &mut Ui, s: &mut Store) {
        let snap = s.snap();
        let filter = self.filter;
        let shown = self.shown.get((snap.rev, filter), || {
            let mut list: Vec<Rec> = snap
                .of("project")
                .filter(|p| match filter {
                    Filter::Play => !finished(p),
                    Filter::Done => finished(p),
                    Filter::All => true,
                })
                .cloned()
                .collect();
            meta::sort_projects(&mut list);
            list
        });
        let open_of = self.open_of(s);
        let (create, mut to) = (std::cell::Cell::new(false), None);
        page(
            ui,
            tr("Projects"),
            tr("Sorted by priority, then by finish score — the projects closest to a valuable finish come first."),
            |ui| {
                if btn(tr("New project")).icon(icons::PLUS).primary().clicked(ui) {
                    create.set(true);
                }
                let all = [(Filter::Play, tr("In play").into(), None), (Filter::Done, tr("Finished").into(), None), (Filter::All, tr("All").into(), None)];
                if let Some(v) = segmented(ui, "filter", filter, &all, false) {
                    to = Some(v);
                }
            },
            |ui| {
                if shown.is_empty() {
                    let title = if snap.of("project").next().is_some() { tr("Nothing in this view") } else { tr("No projects yet") };
                    empty(ui, Some(icons::FOLDER_KANBAN), title, tr("A project is a folder with a project.md file. Link its local Git repository to track commits and let agents analyze it."));
                    ui.vertical_centered(|ui| {
                        if btn(tr("Create a project")).primary().clicked(ui) {
                            create.set(true);
                        }
                    });
                    return;
                }
                panel(ui, 0.0, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
                    let names = [tr("Project"), tr("Status"), tr("Progress"), tr("Effort left"), tr("Complexity"), tr("Value"), tr("Score")];
                    for (i, ((x, w), name)) in columns(head).into_iter().zip(names).enumerate() {
                        let (x, side) = if i == 6 { (x + w, Align2::RIGHT_CENTER) } else { (x, Align2::LEFT_CENTER) };
                        t(name).size(12.0).w(500.0).muted().paint(ui, pos2(x, head.center().y), side, w);
                    }
                    ui.painter().hline(head.x_range(), head.bottom() - 0.5, Stroke::new(1.0, c().line));
                    let last = shown.len() - 1;
                    rows(ui, shown.len(), ROW, |ui, i, rect| project_row(ui, s, &shown[i], rect, open_of.get(&shown[i].id).copied().unwrap_or(0), i == last));
                });
            },
        );
        if let Some(v) = to {
            self.filter = v;
        }
        if create.get() {
            self.new = Some(NewProject { priority: "P3".into(), ..Default::default() });
        }
        self.new_project(ui.ctx(), s);
    }

    /// Open tasks of every project.
    fn open_of(&mut self, s: &Store) -> std::rc::Rc<HashMap<String, usize>> {
        let snap = s.snap();
        self.open_of.get(snap.rev, || {
            let mut out = HashMap::new();
            for p in snap.of("task").filter(|t| meta::is_open(t)).filter_map(|t| t.project.clone()) {
                *out.entry(p).or_default() += 1;
            }
            out
        })
    }

    fn new_project(&mut self, ctx: &egui::Context, s: &mut Store) {
        let Some(w) = &mut self.new else { return };
        if let Some(Some(dir)) = w.folder.take() {
            w.repo = dir.to_string_lossy().into_owned();
            if w.name.is_empty() {
                w.name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            }
        }
        let (mut go, mut no) = (false, false);
        let open = modal(ctx, "new-project", tr("New project"), 540.0, |ui| {
            let enter = |ui: &Ui, r: &Response| r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            labeled(ui, tr("Name"), |ui| {
                let r = field(&mut w.name, tr("Project name")).show(ui);
                focus_once(ui, &r);
                go |= enter(ui, &r);
            });
            cols(ui, 2, 12.0, |ui, i| {
                if i == 0 {
                    labeled(ui, tr("Category"), |ui| {
                        let r = field(&mut w.category, tr("game, tool, plugin…")).show(ui);
                        go |= enter(ui, &r);
                    });
                } else {
                    labeled(ui, tr("Priority"), |ui| {
                        let wide = ui.available_width();
                        if let Some(v) = select(ui, wide, &w.priority, &priorities()) {
                            w.priority = v;
                        }
                    });
                }
            });
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                label_hint(ui, tr("Local repository"), tr("optional"));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let b = btn(tr("Browse")).icon(icons::FOLDER_OPEN).busy(w.folder.busy());
                    let wide = ui.available_width() - b.width(ui) - 8.0;
                    let r = field(&mut w.repo, tr("Path to the project folder")).mono().size(12.0).width(wide).show(ui);
                    go |= enter(ui, &r);
                    if b.clicked(ui) {
                        let title = tr("Choose the project's repository folder");
                        w.folder.run(s, move |_| rfd::FileDialog::new().set_title(title).pick_folder());
                    }
                });
                if !w.repo.is_empty() {
                    ui.add_space(2.0);
                    if check_line(ui, w.share, t(tr("Let agents read this repository (read-only). The workspace never copies or changes your source code.")).size(12.0).muted().wrap()) {
                        w.share = !w.share;
                    }
                }
            });
            foot(ui, |ui| {
                go |= btn(tr("Create project")).primary().enabled(!w.name.trim().is_empty()).clicked(ui);
                no = btn(tr("Cancel")).ghost().clicked(ui);
            });
        });
        if go && !w.name.trim().is_empty() {
            let category = w.category.trim();
            let repo = w.repo.trim().replace('\\', "/");
            let f = fields([
                ("name", json!(w.name.trim())),
                ("category", if category.is_empty() { Value::Null } else { json!(category) }),
                ("priority", json!(w.priority)),
                ("repositories", if repo.is_empty() { Value::Null } else { json!([repo]) }),
            ]);
            let share = w.share && !repo.is_empty();
            s.create("project", f, None, move |s, r| {
                let Some(r) = r else { return };
                if share {
                    s.run(move |core| commands::set_repo_access(core, repo, true), |s, r| {
                        if let Err(e) = r {
                            s.error(e);
                        }
                        s.refresh_info();
                    });
                }
                s.ok(trf("Project {title} created", &[("title", &r.title())]));
                let id = r.id.clone();
                // It is there before the files are read anew.
                s.edit_now(|all| all.push(Arc::new(r.clone())));
                s.go_to(View::Project, Some(id));
            });
            no = true;
        }
        if no || !open {
            self.new = None;
        }
    }
}

fn priorities() -> Vec<Opt> {
    meta::PROJECT_PRIORITIES.iter().map(|p| opt(*p, format!("{p} — {}", meta::project_priority_label(p))).color(meta::priority_color(p))).collect()
}

fn project_row(ui: &mut Ui, s: &mut Store, x: &Rec, rect: Rect, open: usize, last: bool) {
    let p = c();
    let id = Id::unique(("project-row", &x.id));
    let r = ui.interact(rect, id, Sense::click());
    if r.hovered() {
        let low = if last { 15 } else { 0 };
        ui.painter().rect_filled(rect, egui::CornerRadius { sw: low, se: low, ..Default::default() }, fade(p.hover, 0.6));
    }
    if !last {
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, p.line_soft));
    }
    focus_ring(ui, &r, rect.shrink(3.0), 8);
    s.outline(ui, &x.id, rect, 8);
    if r.clicked() {
        s.go_to(View::Project, Some(x.id.clone()));
    }
    let y = rect.center().y;
    let col = columns(rect);
    let prio = or(text(x, "priority"), "P3");
    let status = or(text(x, "status"), "active");
    anon(ui, s.hidden(Some(&x.id)), |ui| {
        let (left, wide) = col[0];
        badge_at(ui, Rect::from_min_size(pos2(left, y - 8.5), vec2(24.0, 17.0)), prio);
        t(x.title()).size(15.0).w(600.0).display().paint(ui, pos2(left + 36.0, y - 9.5), Align2::LEFT_CENTER, wide - 36.0);
        let stage = text(x, "stage");
        let under = [text(x, "category").to_string(), if stage.is_empty() { String::new() } else { meta::stage_label(stage) }, if open > 0 { plural(open, "open task") } else { String::new() }];
        let under = under.into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
        t(or(&under, "—")).size(12.0).muted().paint(ui, pos2(left + 36.0, y + 10.5), Align2::LEFT_CENTER, wide - 36.0);

        let mut mark = ui.new_child(UiBuilder::new().id_salt("status").max_rect(Rect::from_min_size(pos2(col[1].0, y - 11.0), vec2(col[1].1, 22.0))));
        chip(&mut mark, meta::status_label(status), meta::status_color(status));

        let done = num(x, "progress").unwrap_or(0.0);
        let (left, wide) = col[2];
        bar_at(ui, Rect::from_min_size(pos2(left, y - 3.0), vec2(wide - 44.0, 6.0)), id.with("bar"), done as f32, meta::priority_color(prio));
        t(format!("{done}%")).size(12.0).muted().paint(ui, pos2(left + wide, y), Align2::RIGHT_CENTER, 40.0);

        let effort = match text(x, "remaining_effort") {
            "" => "?",
            "unknown" => tr("unknown"),
            v => v,
        };
        t(effort).paint(ui, pos2(col[3].0, y), Align2::LEFT_CENTER, col[3].1);
        let cx = or(text(x, "complexity"), "unknown");
        ui.painter().circle_filled(pos2(col[4].0 + 3.0, y), 3.0, meta::complexity_color(cx));
        t(meta::complexity_label(cx)).paint(ui, pos2(col[4].0 + 12.0, y), Align2::LEFT_CENTER, col[4].1 - 12.0);
        let value = num(x, "value").unwrap_or(3.0) as i64;
        for n in 0..5 {
            star(ui, at(col[5].0 + 6.5 + n as f32 * 15.0, y, 13.0), n < value);
        }
        t(format!("{:.2}", meta::finish_score(x))).w(600.0).paint(ui, pos2(col[6].0 + col[6].1, y), Align2::RIGHT_CENTER, col[6].1);
    });
}

/// A star: filled when it counts.
fn star(ui: &Ui, rect: Rect, on: bool) {
    let p = c();
    let color = if on { p.accent } else { p.line };
    if on {
        let mut m = Mesh::default();
        m.colored_vertex(rect.center(), color);
        let points = icons::STAR.0[0].1;
        for [x, y] in points {
            m.colored_vertex(rect.min + vec2(*x, *y) * rect.width() / 24.0, color);
        }
        let n = points.len() as u32;
        for i in 0..n {
            m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
        }
        ui.painter().add(m);
    }
    icon_at(ui.painter(), icons::STAR, rect, color);
}

/// Five stars to click. The chosen number, when one is clicked.
fn stars(ui: &mut Ui, id: Id, value: i64) -> Option<i64> {
    let (area, _) = ui.allocate_exact_size(vec2(5.0 * 19.0, 34.0), Sense::hover());
    let cell = |n: i64| Rect::from_min_size(area.min + vec2(n as f32 * 19.0, 0.0), vec2(19.0, area.height()));
    let all: Vec<Response> = (0..5).map(|n| ui.interact(cell(n), id.with(n), Sense::click()).on_hover_cursor(CursorIcon::PointingHand)).collect();
    let over = all.iter().position(|r| r.hovered()).map(|i| i as i64 + 1);
    for (n, r) in all.iter().enumerate() {
        let k = motion::toggle(ui.ctx(), r.id, r.hovered(), 0.12);
        star(ui, Rect::from_center_size(r.rect.center(), Vec2::splat(14.0 * (1.0 + 0.25 * k))), (n as i64) < over.unwrap_or(value));
        focus_ring(ui, r, r.rect.shrink2(vec2(0.0, 7.0)), 4);
    }
    all.iter().position(|r| r.clicked()).map(|i| i as i64 + 1)
}

// ---------------------------------------------------------------- one project

impl Projects {
    /// The page of one project (`s.route.id`). `sidebar` goes to the task board inside.
    pub fn show_project(&mut self, ui: &mut Ui, s: &mut Store, sidebar: Option<Rect>) {
        let id = s.route.id.clone().unwrap_or_default();
        let frame = ui.ctx().cumulative_frame_nr();
        if self.page.0 != id || self.page.1 + 1 < frame {
            self.tab = Tab::Overview;
            self.progress = None;
            if self.page.0 != id {
                self.docs = DocList::default();
                self.reports = ReportList::default();
                self.repos = ProjectRepos::default();
            }
        }
        self.page = (id.clone(), frame);
        let Some(p) = s.get(&id) else {
            empty(ui, None, tr("Project not found"), tr("It may have been renamed or removed on disk."));
            ui.vertical_centered(|ui| {
                if btn(tr("Back to projects")).clicked(ui) {
                    s.go(View::Projects);
                }
            });
            return;
        };
        let open = self.open_of(s).get(&id).copied().unwrap_or(0);
        let hide = s.hidden(Some(&id));
        egui::Frame::new().inner_margin(Margin { left: 32, right: 32, top: 20, bottom: 0 }).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            if back(ui) {
                s.go(View::Projects);
            }
            head(ui, s, &p, hide);
            ui.add_space(8.0);
            self.tabs(ui, &p, open);
        });
        let k = motion::entrance(ui.ctx(), Id::unique(("project-tab", &id, self.tab)), 0.2);
        ui.multiply_opacity(k);
        let pad = Margin { left: 32, right: 32, top: 24, bottom: 24 };
        match self.tab {
            Tab::Overview => scroll(ui, ("overview", &id), |ui| {
                egui::Frame::new().inner_margin(pad).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    anon(ui, hide, |ui| self.overview(ui, s, &p))
                });
            }),
            Tab::Tasks => {
                self.tasks.sidebar = sidebar;
                egui::Frame::new().inner_margin(Margin { bottom: 0, ..pad }).show(ui, |ui| self.tasks.show(ui, s, Some(&id)));
            }
            Tab::Repository => scroll(ui, ("repos", &id), |ui| {
                egui::Frame::new().inner_margin(pad).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    self.repos.show(ui, s, &p)
                });
            }),
            Tab::Docs => drop(egui::Frame::new().inner_margin(pad).show(ui, |ui| self.docs.show(ui, s, Some(&id)))),
            Tab::Reports => drop(egui::Frame::new().inner_margin(pad).show(ui, |ui| self.reports.show(ui, s, Some(&id)))),
        }
    }

    fn tabs(&mut self, ui: &mut Ui, p: &Rec, open: usize) {
        let all = [
            (Tab::Overview, tr("Overview"), 0),
            (Tab::Tasks, tr("Tasks"), open),
            (Tab::Repository, tr("Repository"), meta::project_repos(p).len()),
            (Tab::Docs, tr("Documentation"), 0),
            (Tab::Reports, tr("Reports"), 0),
        ];
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
        ui.painter().hline(area.x_range(), area.bottom() - 0.5, Stroke::new(1.0, c().line));
        let id = Id::unique("project-tabs");
        let mut x = area.left();
        for (tab, name, count) in all {
            let name = t(name);
            let count = (count > 0).then(|| t(count.to_string()).size(12.0).faint());
            let w = name.width(ui) + 24.0 + count.as_ref().map_or(0.0, |n| n.width(ui) + 6.0);
            let rect = Rect::from_min_size(pos2(x, area.top()), vec2(w, area.height()));
            let r = ui.interact(rect, id.with(tab), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            let on = self.tab == tab;
            let y = rect.center().y - 3.0;
            let end = name.color(if on || r.hovered() { c().text } else { c().muted }).paint(ui, pos2(x + 12.0, y), Align2::LEFT_CENTER, f32::INFINITY).right();
            if let Some(n) = count {
                n.paint(ui, pos2(end + 6.0, y), Align2::LEFT_CENTER, f32::INFINITY);
            }
            focus_ring(ui, &r, rect.shrink2(vec2(2.0, 4.0)), 6);
            if r.clicked() {
                self.tab = tab;
            }
            if on {
                let left = motion::glide(ui.ctx(), id.with("x"), x + 4.0 - area.left(), 0.25) + area.left();
                let wide = motion::glide(ui.ctx(), id.with("w"), w - 8.0, 0.25);
                ui.painter().rect_filled(Rect::from_min_size(pos2(left, area.bottom() - 2.0), vec2(wide, 2.0)), 1, c().accent);
            }
            x += w + 4.0;
        }
    }

    fn overview(&mut self, ui: &mut Ui, s: &mut Store, p: &Rec) {
        ui.spacing_mut().item_spacing = vec2(24.0, 20.0);
        if ui.ctx().content_rect().width() > 1200.0 {
            let w = ui.available_width() - 424.0;
            cols_of(ui, &[400.0, w], 24.0, |ui, i| {
                if i == 0 {
                    self.facts(ui, s, p);
                } else {
                    self.editor.show(ui, s, p);
                }
            });
        } else {
            self.facts(ui, s, p);
            self.editor.show(ui, s, p);
        }
    }

    fn facts(&mut self, ui: &mut Ui, s: &mut Store, p: &Rec) {
        ui.spacing_mut().item_spacing.y = 20.0;
        panel(ui, 20.0, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 16.0);
            self.slider(ui, s, p);
            for pair in [0, 2] {
                cols(ui, 2, 12.0, |ui, i| {
                    let wide = ui.available_width();
                    let set = |s: &mut Store, key: &str, v: Option<String>| {
                        if let Some(v) = v {
                            s.set(&p.id, key, json!(v));
                        }
                    };
                    match pair + i {
                        0 => labeled(ui, tr("Stage"), |ui| {
                            let all: Vec<Opt> = meta::STAGES.iter().map(|x| opt(*x, meta::stage_label(x))).collect();
                            set(s, "stage", select(ui, wide, text(p, "stage"), &all));
                        }),
                        1 => labeled(ui, tr("Value to you"), |ui| {
                            if let Some(n) = stars(ui, Id::unique(("value", &p.id)), num(p, "value").unwrap_or(3.0) as i64) {
                                s.set(&p.id, "value", json!(n));
                            }
                        }),
                        2 => labeled(ui, tr("Effort left"), |ui| {
                            let all: Vec<Opt> = meta::EFFORTS.iter().map(|x| if *x == "unknown" { opt(*x, tr("unknown")) } else { opt(*x, *x).hint(meta::effort_label(x)) }).collect();
                            set(s, "remaining_effort", select(ui, wide, or(text(p, "remaining_effort"), "unknown"), &all));
                        }),
                        _ => labeled(ui, tr("Complexity"), |ui| {
                            let all: Vec<Opt> = meta::COMPLEXITIES.iter().map(|x| opt(*x, meta::complexity_label(x)).color(meta::complexity_color(x))).collect();
                            set(s, "complexity", select(ui, wide, or(text(p, "complexity"), "unknown"), &all));
                        }),
                    }
                });
            }
        });
        panel(ui, 20.0, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 14.0);
            let long = [
                ("finish_line", tr("Finish line"), tr("What “done” means, in one sentence")),
                ("next_milestone", tr("Next milestone"), ""),
                ("next_action", tr("Next action"), tr("The single most useful next step")),
                ("blockers", tr("Blockers"), tr("Nothing blocking")),
                ("revenue_path", tr("Revenue path"), tr("How it earns money")),
            ];
            for (key, name, hint) in long {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    if key == "blockers" && !text(p, key).is_empty() {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            icon(ui, icons::TRIANGLE_ALERT, 12.0, c().p1);
                            ui.add(t(name).size(12.0).w(500.0).color(c().p1));
                        });
                    } else {
                        label(ui, name);
                    }
                    commit(ui, s, p, key, hint, true);
                });
            }
            cols(ui, 2, 12.0, |ui, i| {
                let (key, name) = if i == 0 { ("category", tr("Category")) } else { ("engine", tr("Engine / stack")) };
                labeled(ui, name, |ui| commit(ui, s, p, key, "", false));
            });
            let seen = text(p, "last_reviewed");
            let seen = if seen.is_empty() { tr("never").to_string() } else { meta::num_date(seen) };
            ui.add(t(trf("Last reviewed by an agent: {date}", &[("date", &seen)])).size(12.0).faint().wrap());
        });
    }

    /// The progress, written when the marker is let go.
    fn slider(&mut self, ui: &mut Ui, s: &mut Store, p: &Rec) {
        let now = num(p, "progress").unwrap_or(0.0).clamp(0.0, 100.0);
        let color = meta::priority_color(or(text(p, "priority"), "P3"));
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            let shown = self.progress.map_or(now, |v| v as f64);
            label_hint(ui, tr("Progress"), trf("{shown}% toward the finish line", &[("shown", &shown)]));
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
            let id = Id::unique(("progress", &p.id));
            let r = ui.interact(rect, id, Sense::click_and_drag()).on_hover_cursor(CursorIcon::PointingHand);
            if let Some(q) = r.interact_pointer_pos() {
                self.progress = Some((((q.x - rect.left()) / rect.width()).clamp(0.0, 1.0) * 20.0).round() as i64 * 5);
                r.request_focus();
            }
            if r.has_focus() {
                // The arrows move the marker here, not the focus.
                ui.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() }));
                let step = ui.input(|i| {
                    let n = |k| i.num_presses(k) as f64;
                    n(Key::ArrowRight) + n(Key::ArrowUp) - n(Key::ArrowLeft) - n(Key::ArrowDown)
                });
                if step != 0.0 {
                    let to = (((now / 5.0).round() + step) * 5.0).clamp(0.0, 100.0);
                    if to != now {
                        s.set(&p.id, "progress", json!(to as i64));
                    }
                }
            }
            if r.drag_stopped() || r.clicked() {
                if let Some(v) = self.progress.take().filter(|v| *v as f64 != now) {
                    s.set(&p.id, "progress", json!(v));
                }
            }
            let k = motion::glide(ui.ctx(), id.with("k"), shown as f32 / 100.0, 0.2);
            let (x, y) = (rect.left() + rect.width() * k, rect.center().y);
            let road = Rect::from_min_max(pos2(rect.left(), y - 3.0), pos2(rect.right(), y + 3.0));
            ui.painter().rect_filled(road, 3, c().track);
            ui.painter().rect_filled(Rect::from_min_max(road.min, pos2(x, road.bottom())), 3, color);
            ui.painter().circle(pos2(x, y), 7.0, c().surface, Stroke::new(2.0, color));
            focus_ring(ui, &r, at(x, y, 20.0), 10);
        });
    }
}

/// A field of a project, written when it is left.
fn commit(ui: &mut Ui, s: &mut Store, p: &Rec, key: &str, hint: &str, long: bool) {
    let id = Id::unique(("fact", &p.id, key));
    let new = inline(ui, id, text(p, key), |v| {
        let f = field(v, hint);
        if long {
            f.wraps()
        } else {
            f
        }
    });
    if let Some(v) = new {
        let v = v.trim();
        s.set(&p.id, key, if v.is_empty() { Value::Null } else { json!(v) });
    }
}

fn back(ui: &mut Ui) -> bool {
    let text = t(tr("Projects")).size(12.0);
    let (rect, r) = ui.allocate_exact_size(vec2(text.width(ui) + 19.0, 18.0), Sense::click());
    let color = if r.hovered() { c().text } else { c().muted };
    icon_at(ui.painter(), icons::ARROW_LEFT, at(rect.left() + 6.5, rect.center().y, 13.0), color);
    text.color(color).paint(ui, rect.left_center() + vec2(19.0, 0.0), Align2::LEFT_CENTER, f32::INFINITY);
    focus_ring(ui, &r, rect.expand(2.0), 4);
    r.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// The name of the project, its state, and on the right its score.
fn head(ui: &mut Ui, s: &mut Store, p: &Rec, hide: bool) {
    let prio = or(text(p, "priority"), "P3");
    let status = or(text(p, "status"), "active");
    let area = ui.available_rect_before_wrap();
    let mut right = ui.new_child(UiBuilder::new().id_salt("score").max_rect(Rect::from_min_size(area.min, vec2(area.width(), 48.0))).layout(Layout::right_to_left(Align::Min)));
    right.spacing_mut().item_spacing.x = 16.0;
    let score = h(format!("{:.2}", meta::finish_score(p)), 24.0).hide(hide);
    let word = t(tr("finish score")).size(12.0).muted().hide(hide);
    let (rect, _) = right.allocate_exact_size(vec2(score.width(ui).max(word.width(ui)), 46.0), Sense::hover());
    score.paint(ui, rect.right_top() + vec2(0.0, 12.0), Align2::RIGHT_CENTER, f32::INFINITY);
    word.paint(ui, rect.right_top() + vec2(0.0, 36.0), Align2::RIGHT_CENTER, f32::INFINITY);
    hide_switch(&mut right, s, &p.id);

    let edge = right.min_rect().left() - 16.0;
    let mut left = ui.new_child(UiBuilder::new().id_salt("name").max_rect(Rect::from_min_max(area.min, pos2(edge, area.bottom()))).layout(Layout::top_down(Align::LEFT)));
    anon(&mut left, hide, |ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        ui.add(h(p.title(), 24.0));
        ui.horizontal_wrapped(|ui| {
            let press = |r: Response| r.interact(Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            let r = press(chip(ui, meta::status_label(status), meta::status_color(status)));
            if let Some(v) = pick_with(&r, status, || meta::PROJECT_STATUSES.iter().map(|x| opt(*x, meta::status_label(x)).color(meta::status_color(x))).collect()) {
                s.set(&p.id, "status", json!(v));
            }
            let r = press(chip(ui, format!("{prio} · {}", meta::project_priority_label(prio)), meta::priority_color(prio)));
            if let Some(v) = pick_with(&r, prio, priorities) {
                s.set(&p.id, "priority", json!(v));
            }
            for key in ["category", "engine"] {
                if !text(p, key).is_empty() {
                    chip(ui, text(p, key), c().muted);
                }
            }
            ui.add(t(&p.path).size(12.0).mono().faint().select());
        });
    });
    let tall = left.min_rect().height().max(48.0);
    ui.allocate_exact_size(vec2(area.width(), tall), Sense::hover());
}

/// Is this project unreadable while anonymous mode is on? Kept for every project.
fn hide_switch(ui: &mut Ui, s: &mut Store, id: &str) {
    let p = c();
    let on = s.marked(id);
    let text = t(if on { tr("Hidden in anonymous mode") } else { tr("Hide in anonymous mode") }).size(12.0).w(500.0);
    let (rect, r) = ui.allocate_exact_size(vec2(text.width(ui) + 46.0, 32.0), Sense::click());
    let color = if on { p.violet } else if r.hovered() { p.text } else { p.muted };
    let (fill, line) = if on { (fade(p.violet, 0.12), fade(p.violet, 0.45)) } else { (Color32::TRANSPARENT, p.line) };
    ui.painter().rect(rect, 8, fill, Stroke::new(1.0, line), StrokeKind::Inside);
    icon_at(ui.painter(), if on { icons::EYE_OFF } else { icons::EYE }, at(rect.left() + 19.0, rect.center().y, 14.0), color);
    text.color(color).paint(ui, rect.left_center() + vec2(34.0, 0.0), Align2::LEFT_CENTER, f32::INFINITY);
    focus_ring(ui, &r, rect, 8);
    if r.clicked() {
        s.set_anonymous(None, Some(id.to_string()), None, Some(!on));
    }
    r.tip(match (on, s.settings.anonymous_mode) {
        (true, true) => tr("Hidden now — anonymous mode is on"),
        (true, false) => tr("Will be hidden when anonymous mode is on"),
        _ => tr("Shown in anonymous mode"),
    });
}

// ---------------------------------------------------------------- notes

struct Draft {
    text: String,
    /// The state of the file the text was taken from: a change made meanwhile is not overwritten.
    base: String,
}

/// The Markdown body of a record: read, and edited with a save that notices changes from outside.
/// A text that is not saved yet stays while another page is open.
#[derive(Default)]
pub struct BodyEditor {
    drafts: HashMap<String, Draft>,
    /// Records whose text was written.
    saved: Arc<Mutex<Vec<String>>>,
}

impl BodyEditor {
    pub fn show(&mut self, ui: &mut Ui, s: &mut Store, r: &Rec) {
        for id in std::mem::take(&mut *self.saved.lock()) {
            self.drafts.remove(&id);
        }
        let editing = self.drafts.contains_key(&r.id);
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        let (mut edit, mut save, mut drop_it, mut key) = (false, false, false, false);
        panel_named(
            ui,
            tr("Notes"),
            |ui| {
                if editing {
                    save = btn(tr("Save notes")).small().primary().clicked(ui);
                    drop_it = btn(tr("Discard")).small().ghost().clicked(ui);
                } else {
                    edit = btn(tr("Edit Markdown")).small().clicked(ui);
                }
            },
            |ui| {
                ui.add_space(8.0);
                match self.drafts.get_mut(&r.id) {
                    Some(d) => {
                        let tall = (ui.ctx().content_rect().height() - 300.0).max(560.0);
                        let f = field(&mut d.text, "").mono().size(12.5).rows((tall / 20.0) as usize).max_height(tall).id(Id::unique(("body", &r.id))).show(ui);
                        focus_once(ui, &f);
                        key = f.has_focus() && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S));
                    }
                    None if r.body.trim().is_empty() => drop(ui.add(t(tr("No notes yet.")).muted())),
                    None => markdown::show(ui, &r.body),
                }
            },
        );
        if edit {
            self.drafts.insert(r.id.clone(), Draft { text: r.body.clone(), base: r.hash.clone() });
        }
        if drop_it {
            self.drafts.remove(&r.id);
        }
        if let (true, Some(d)) = (save || key, self.drafts.get(&r.id)) {
            let (id, body, base, saved) = (r.id.clone(), d.text.clone(), d.base.clone(), self.saved.clone());
            s.write(
                move |core| commands::update_record(core, id, Map::new(), Some(body), Some(base)),
                move |s, out| {
                    // After an error the text stays in the editor.
                    let Some(new) = out else { return };
                    saved.lock().push(new.id.clone());
                    s.edit_now(|all| {
                        if let Some(r) = all.iter_mut().find(|r| r.id == new.id) {
                            let r = Arc::make_mut(r);
                            (r.body, r.hash, r.mtime) = (new.body.clone(), new.hash.clone(), new.mtime);
                        }
                    });
                    s.ok(tr("Saved"));
                },
            );
        }
    }
}

// ---------------------------------------------------------------- repositories

#[derive(Default)]
struct ProjectRepos {
    cards: Cards,
    list: Memo<Vec<Repo>>,
    folder: Slot<Option<PathBuf>>,
}

impl ProjectRepos {
    fn show(&mut self, ui: &mut Ui, s: &mut Store, p: &Rec) {
        if let Some(Some(dir)) = self.folder.take() {
            let path = dir.to_string_lossy().replace('\\', "/");
            let mut list: Vec<String> = meta::project_repos(p).into_iter().map(String::from).collect();
            if !list.iter().any(|r| meta::norm_repo(r) == meta::norm_repo(&path)) {
                list.push(path);
                // Linking gives agents nothing: the switch on the card does.
                s.set(&p.id, "repositories", json!(list));
            }
        }
        let snap = s.snap();
        let repos = self.list.get((snap.rev, &p.id), || Repo::list(std::iter::once(p), &snap));
        ui.spacing_mut().item_spacing.y = 16.0;
        let add = if repos.is_empty() {
            empty(ui, Some(icons::FOLDER_OPEN), tr("No repository linked"), tr("The workspace only stores the path. Your source code stays where it is and is never modified."));
            ui.vertical_centered(|ui| btn(tr("Link a local repository")).primary().busy(self.folder.busy()).clicked(ui)).inner
        } else {
            if let Some(i) = self.cards.show(ui, s, &repos, true, true) {
                repositories::unlink(s, &p.id, &repos[i].path);
            }
            btn(tr("Link another repository")).icon(icons::PLUS).busy(self.folder.busy()).clicked(ui)
        };
        if add {
            let title = tr("Choose a repository folder");
            self.folder.run(s, move |_| rfd::FileDialog::new().set_title(title).pick_folder());
        }
    }
}

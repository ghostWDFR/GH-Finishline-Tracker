//! The start page: one thing to do today, how far every project is from its finish line, the work
//! that moves it, and on the right money, repositories and agents.

use super::super::focus::{self, Focus};
use super::super::icons;
use super::super::kit::*;
use super::super::meta::{self, any_text, num, or, text};
use super::super::motion;
use super::super::store::{Load, NewTask, Rec, Snap, Store, View};
use super::super::theme::{c, fade, mix};
use super::super::tr::{capital, lang, plural, tr, trf, Lang};
use super::super::Memo;
use crate::commands;
use chrono::{Datelike, NaiveDate};
use egui::{pos2, vec2, Align, Align2, Color32, Frame, Id, Layout, Margin, Mesh, Rect, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, Vec2};
use serde_json::Value;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// What the page shows of the records.
struct Data {
    focus: Option<Focus>,
    in_play: Vec<Rec>,
    /// Open tasks of every project.
    open_of: HashMap<String, usize>,
    /// Projects with priority P1 and P2, and how many there may be.
    wip: [(usize, i64); 2],
    heading: String,
    work: Vec<Rec>,
    reports: Vec<Rec>,
    /// Project, its repository.
    repos: Vec<(Rec, String)>,
}

fn work_out(snap: &Snap) -> Data {
    let today = meta::today();
    let (mut open, mut late, mut due, mut blocked) = (0, 0, 0, 0);
    let mut open_of: HashMap<String, usize> = HashMap::new();
    for t in snap.of("task").filter(|t| meta::is_open(t)) {
        open += 1;
        late += usize::from(meta::is_overdue(t));
        due += usize::from(meta::day(text(t, "due")) == Some(today));
        blocked += usize::from(text(t, "status") == "blocked");
        if let Some(p) = &t.project {
            *open_of.entry(p.clone()).or_default() += 1;
        }
    }
    let mut said = Vec::new();
    if due > 0 {
        said.push(trf("{n} due today", &[("n", &due)]));
    }
    if late > 0 {
        said.push(trf("{n} overdue", &[("n", &late)]));
    }
    if blocked > 0 {
        said.push(trf("{n} blocked", &[("n", &blocked)]));
    }
    let heading = if !said.is_empty() {
        capital(&said.join(", "))
    } else if open > 0 {
        trf("{count}, nothing urgent", &[("count", &plural(open, "open task"))])
    } else {
        tr("A clean slate").to_string()
    };
    // Paused projects stay visible but stand after the ones that are being worked on.
    let mut in_play: Vec<Rec> = snap.of("project").filter(|p| !matches!(text(p, "status"), "done" | "archived" | "abandoned")).cloned().collect();
    meta::sort_projects(&mut in_play);
    in_play.sort_by_key(|p| text(p, "status") == "paused");
    let of = |x: &str| in_play.iter().filter(|p| text(p, "priority") == x).count();
    let limit = |x: &str, other| snap.config.get("wip_limits").and_then(|l| l.get(x)).and_then(Value::as_i64).unwrap_or(other);
    let mut reports: Vec<Rec> = snap.of("report").filter(|r| text(r, "status") != "archived").cloned().collect();
    reports.sort_by(|a, b| (text(b, "created"), b.mtime).cmp(&(text(a, "created"), a.mtime)));
    reports.truncate(4);
    let mut work = focus::rank_work(snap);
    work.truncate(9);
    Data {
        focus: focus::pick(snap),
        wip: [(of("P1"), limit("P1", 1)), (of("P2"), limit("P2", 2))],
        repos: in_play.iter().flat_map(|p| meta::project_repos(p).into_iter().map(|r| (p.clone(), r.to_string()))).take(8).collect(),
        open_of,
        heading,
        work,
        reports,
        in_play,
    }
}

struct Pulse {
    status: Load<Value>,
    at: Instant,
}

#[derive(Default)]
pub struct Dashboard {
    data: Memo<Data>,
    costs: Load<Value>,
    /// Git status by repository path, read again after a minute.
    pulse: HashMap<String, Pulse>,
}

/// Names of a day in full, with a small letter where the language writes one.
fn long_date(d: NaiveDate) -> String {
    const DAYS: [[&str; 7]; 5] = [
        ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"],
        ["понедельник", "вторник", "среда", "четверг", "пятница", "суббота", "воскресенье"],
        ["Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag", "Sonntag"],
        ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"],
        ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"],
    ];
    const MONTHS: [[&str; 12]; 5] = [
        ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
        ["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"],
        ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"],
        ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"],
        ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"],
    ];
    let l = lang() as usize;
    let (w, m, n) = (DAYS[l][d.weekday().num_days_from_monday() as usize], MONTHS[l][d.month0() as usize], d.day());
    match lang() {
        Lang::En => format!("{w}, {m} {n}"),
        Lang::Ru => format!("{w}, {n} {m}"),
        Lang::De => format!("{w}, {n}. {m}"),
        Lang::Fr => format!("{w} {n} {m}"),
        Lang::Es => format!("{w}, {n} de {m}"),
    }
}

/// The priority of a project on a tint of its colour.
pub fn badge(ui: &mut Ui, prio: &str) {
    let text = t(prio).size(10.5).w(700.0);
    let wide = text.width(ui) + 8.0;
    let (rect, r) = ui.allocate_exact_size(vec2(wide, 17.0), Sense::hover());
    badge_at(ui, rect, prio);
    r.tip(meta::project_priority_label(prio));
}

pub fn badge_at(ui: &Ui, rect: Rect, prio: &str) {
    let color = meta::priority_color(prio);
    ui.painter().rect_filled(rect, 4, fade(color, 0.15));
    t(prio).size(10.5).w(700.0).color(color).paint(ui, rect.center(), Align2::CENTER_CENTER, f32::INFINITY);
}

/// A box with its name and, on the right, a way to the page it is about. True when that is clicked.
fn card(ui: &mut Ui, name: &str, action: &str, add: impl FnOnce(&mut Ui)) -> bool {
    let mut go = false;
    panel(ui, 0.0, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        Frame::new().inner_margin(Margin { left: 20, right: 20, top: 14, bottom: 6 }).show(ui, |ui| {
            row_ends(ui, 22.0, |ui| { ui.add(t(name).w(600.0)); }, |ui| go = link(ui, t(action).size(12.0).muted()).clicked());
        });
        add(ui);
    });
    go
}

fn pad(ui: &mut Ui, x: i8, bottom: i8, add: impl FnOnce(&mut Ui)) {
    Frame::new().inner_margin(Margin { left: x, right: x, top: 0, bottom }).show(ui, add);
}

/// A date in a narrow column: the words on top ("2 days ago"), the numbers under them.
fn day_at(ui: &Ui, right: f32, y: f32, date: &str, color: Color32) {
    t(meta::rel_words(date)).size(12.0).color(color).paint(ui, pos2(right, y - 7.5), Align2::RIGHT_CENTER, 92.0);
    t(meta::num_date(date)).size(11.0).faint().paint(ui, pos2(right, y + 7.5), Align2::RIGHT_CENTER, 92.0);
}
const DAY: f32 = 92.0;

/// A line that answers a click, `tall` points high.
fn line_btn(ui: &mut Ui, tall: f32) -> (Rect, egui::Response) {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), tall), Sense::click());
    if r.hovered() {
        ui.painter().rect_filled(rect, 8, c().hover);
    }
    focus_ring(ui, &r, rect, 8);
    (rect, r)
}

fn bar_mark(ui: &mut Ui, rect: Rect, prio: &str, id: Id) {
    ui.painter().rect_filled(rect, 2, meta::priority_color(prio));
    ui.interact(rect.expand(3.0), id, Sense::hover()).tip(meta::priority_label(prio));
}

fn square(x: f32, y: f32, side: f32) -> Rect {
    Rect::from_center_size(pos2(x, y), Vec2::splat(side))
}

/// The title of a task as a small button.
fn task_link(ui: &mut Ui, s: &mut Store, task: &Rec) {
    let text = t(task.title()).size(12.0);
    let wide = (text.width(ui) + 12.0).min(ui.max_rect().width()).min(340.0);
    let (rect, r) = ui.allocate_exact_size(vec2(wide, 20.0), Sense::click());
    ui.painter().rect_filled(rect, 4, c().raised);
    text.color(if r.hovered() { c().accent } else { c().text }).paint(ui, rect.left_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER, wide - 10.0);
    focus_ring(ui, &r, rect, 4);
    if r.clicked() {
        s.editing = Some(task.id.clone());
    }
}

/// A text that is a button: accent under the pointer.
fn title_btn(ui: &mut Ui, text: T, width: f32) -> bool {
    let g = text.galley(ui, width);
    let (rect, r) = ui.allocate_exact_size(g.size(), Sense::click());
    text.color(if r.hovered() { c().accent } else { c().text }).paint(ui, rect.min, Align2::LEFT_TOP, width);
    focus_ring(ui, &r, rect, 4);
    r.clicked()
}

fn wrapped(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
        add(ui);
    });
}

impl Dashboard {
    pub fn show(&mut self, ui: &mut Ui, s: &mut Store) {
        let snap = s.snap();
        let today = meta::today();
        let d = self.data.get((snap.rev, today), || work_out(&snap));
        scroll(ui, "dashboard", |ui| {
            Frame::new().inner_margin(Margin { left: 32, right: 32, top: 26, bottom: 36 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add(t(meta::with_num(&capital(&long_date(today)), today)).muted());
                ui.add(h(&d.heading, 28.0));
                ui.add_space(18.0);
                let side = 360.0;
                if ui.ctx().content_rect().width() > 1280.0 {
                    let w = ui.available_width() - side - 20.0;
                    cols_of(ui, &[w, side], 20.0, |ui, i| self.column(ui, s, &d, &snap, i == 0, i == 1));
                } else {
                    self.column(ui, s, &d, &snap, true, true);
                }
            });
        });
    }

    fn column(&mut self, ui: &mut Ui, s: &mut Store, d: &Data, snap: &Snap, main: bool, side: bool) {
        ui.spacing_mut().item_spacing.y = 20.0;
        if main {
            today_card(ui, s, d);
            lanes(ui, s, d);
            work(ui, s, d, snap);
        }
        if side {
            self.money(ui, s, snap);
            self.repos(ui, s, d);
            agents(ui, s, d);
        }
    }

    fn money(&mut self, ui: &mut Ui, s: &mut Store, snap: &Snap) {
        let Some(Ok(v)) = self.costs.get(s, &snap.rev.to_string(), |core| commands::subscription_summary(core)) else { return };
        let p = c();
        let sum = |v: &Value| Some((v.get("monthly")?.as_f64()?, v.get("yearly")?.as_f64()?, v.get("currency")?.as_str()?.to_string()));
        let parts: Vec<_> = v["by_currency"].as_array().into_iter().flatten().filter_map(sum).collect();
        let total = sum(&v["total"]);
        let go = card(ui, tr("Recurring costs"), tr("Subscriptions"), |ui| {
            pad(ui, 20, 16, |ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                anon(ui, s.section_hidden("subscriptions"), |ui| {
                    match total.as_ref().or(parts.first()) {
                        Some((month, year, cur)) => {
                            ui.horizontal(|ui| {
                                let sum = ui.add(h(meta::money(*month, cur), 40.0).line(44.0)).rect;
                                t(tr("per month")).muted().paint(ui, pos2(sum.right() + 8.0, sum.bottom() - 15.0), Align2::LEFT_CENTER, ui.max_rect().right() - sum.right() - 8.0);
                            });
                            ui.add(t(trf("{money} per year · {n} active", &[("money", &meta::money(*year, cur)), ("n", &v["active_count"].as_u64().unwrap_or(0))])).muted().wrap());
                            if total.is_none() && parts.len() > 1 {
                                let sums = parts[1..].iter().map(|x| meta::money(x.0, &x.2)).collect::<Vec<_>>().join(", ");
                                ui.add_space(4.0);
                                ui.add(t(trf("Also {sums} / month — add exchange rates to combine.", &[("sums", &sums)])).size(12.0).color(p.orange).wrap());
                            }
                        }
                        None => {
                            ui.add(t(tr("No active subscriptions yet.")).muted().wrap());
                        }
                    }
                    let soon: Vec<_> = v["upcoming"].as_array().into_iter().flatten().take(4).collect();
                    if !soon.is_empty() {
                        ui.add_space(10.0);
                    }
                    for u in soon {
                        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
                        let y = rect.center().y;
                        let color = if u["days"].as_i64().unwrap_or(99) <= 3 { p.orange } else { p.faint };
                        icon_at(ui.painter(), icons::CALENDAR_CLOCK, square(rect.left() + 7.0, y, 14.0), color);
                        day_at(ui, rect.right(), y, u["date"].as_str().unwrap_or(""), color);
                        let price = meta::money(u["price"].as_f64().unwrap_or(0.0), u["currency"].as_str().unwrap_or(""));
                        let r = t(price).muted().paint(ui, pos2(rect.right() - DAY - 8.0, y), Align2::RIGHT_CENTER, 110.0);
                        t(u["name"].as_str().unwrap_or("")).paint(ui, pos2(rect.left() + 22.0, y), Align2::LEFT_CENTER, r.left() - rect.left() - 30.0);
                    }
                });
            });
        });
        if go {
            s.go(View::Subscriptions);
        }
    }

    fn repos(&mut self, ui: &mut Ui, s: &mut Store, d: &Data) {
        let p = c();
        let go = card(ui, tr("Repository pulse"), tr("Repositories"), |ui| {
            if d.repos.is_empty() {
                pad(ui, 20, 18, |ui| { ui.add(t(tr("Link a local repository to a project to see its commits here.")).muted().wrap()); });
                return;
            }
            pad(ui, 8, 8, |ui| {
                for (project, path) in &d.repos {
                    let pulse = self.pulse.entry(path.clone()).or_insert_with(|| Pulse { status: Load::default(), at: Instant::now() });
                    if pulse.at.elapsed() > Duration::from_secs(60) {
                        pulse.at = Instant::now();
                        pulse.status.refresh();
                    }
                    let at = path.clone();
                    let v = pulse.status.get(s, path, move |_| commands::repo_status(at)).and_then(|v| v.as_ref().ok());
                    let (rect, r) = line_btn(ui, 48.0);
                    let get = |k: &str| v.and_then(|v| v[k].as_str()).filter(|x| !x.is_empty());
                    let last = get("last_commit_date").or_else(|| get("last_activity"));
                    let stale = last.and_then(meta::day).is_some_and(|x| (meta::today() - x).num_days() > 30);
                    let y = rect.center().y;
                    let hide = s.hidden(Some(&project.id));
                    icon_at(ui.painter(), icons::GIT_COMMIT_HORIZONTAL, square(rect.left() + 19.5, y, 15.0), if stale { p.orange } else { p.faint });
                    anon(ui, hide, |ui| {
                        match last {
                            Some(x) => day_at(ui, rect.right() - 12.0, y, x, if stale { p.orange } else { p.muted }),
                            None => drop(t("—").size(12.0).muted().paint(ui, pos2(rect.right() - 12.0, y), Align2::RIGHT_CENTER, DAY)),
                        }
                        // A small bar: commits in the last 30 days.
                        let n = v.and_then(|v| v["commits_30d"].as_u64()).unwrap_or(0);
                        let end = rect.right() - 12.0 - DAY - 8.0;
                        let left = t(n.to_string()).size(11.0).faint().paint(ui, pos2(end, y), Align2::RIGHT_CENTER, 40.0).left() - 6.0;
                        let w = ((n as f32).sqrt() * 6.0).round().min(40.0);
                        ui.painter().rect_filled(Rect::from_min_size(pos2(left - w, y - 2.0), vec2(w, 4.0)), 2, fade(p.ok, 0.7));
                        let spark = Rect::from_min_max(pos2(end - 62.0, rect.top()), pos2(end, rect.bottom()));
                        ui.interact(spark, r.id.with("spark"), Sense::hover()).tip(trf("{count} in 30 days", &[("count", &plural(n as usize, "commit"))]));
                        let x = rect.left() + 39.0;
                        let room = (left - w - 8.0).max(x + 40.0) - x;
                        t(meta::repo_label(project, path)).paint(ui, pos2(x, y - 9.0), Align2::LEFT_CENTER, room);
                        let under = match v {
                            Some(v) if v["exists"] == false => tr("folder not found"),
                            Some(v) => v["last_commit"]["subject"].as_str().unwrap_or(""),
                            None => "",
                        };
                        t(under).size(12.0).faint().paint(ui, pos2(x, y + 9.0), Align2::LEFT_CENTER, room);
                    });
                    if r.clicked() {
                        s.go_to(View::Project, Some(project.id.clone()));
                    }
                }
            });
        });
        if go {
            s.go(View::Repositories);
        }
    }
}

// ---------------------------------------------------------------- today

/// One active project, its finish line and one task that can be done now, opened from here. A
/// blocker is shown with the step that clears it, and the task with the blocks it clears.
fn today_card(ui: &mut Ui, s: &mut Store, d: &Data) {
    let p = c();
    panel(ui, 0.0, |ui| {
        Frame::new().inner_margin(Margin::symmetric(24, 20)).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
            let hide = d.focus.as_ref().is_some_and(|f| s.hidden(Some(&f.project.id)));
            anon(ui, hide, |ui| {
                ui.horizontal(|ui| {
                    icon(ui, icons::TARGET, 14.0, p.accent);
                    ui.add(t(tr("What to do today")).size(12.0).w(600.0).color(p.accent));
                });
                ui.add_space(2.0);
                match &d.focus {
                    Some(f) => focus_body(ui, s, f),
                    None => drop(ui.add(t(tr("No project is active. Set the status of one project to Active, and it appears here with one task to do.")).muted().wrap())),
                }
            });
        });
    });
}

fn focus_body(ui: &mut Ui, s: &mut Store, f: &Focus) {
    let p = c();
    let project = &f.project;
    let prio = or(text(project, "priority"), "P3");
    let done = num(project, "progress").unwrap_or(0.0).clamp(0.0, 100.0);
    row_ends(
        ui,
        28.0,
        |ui| {
            badge(ui, prio);
            let room = ui.available_width();
            if title_btn(ui, h(project.title(), 20.0), room) {
                s.go_to(View::Project, Some(project.id.clone()));
            }
        },
        |ui| {
            ui.add(t(trf("{n}% done", &[("n", &done)])).size(12.0).muted());
        },
    );
    ui.horizontal_top(|ui| {
        let (at, _) = ui.allocate_exact_size(vec2(14.0, 20.0), Sense::hover());
        icon_at(ui.painter(), icons::FLAG, square(at.center().x, at.center().y, 14.0), p.muted);
        ui.add(t(or(text(project, "finish_line"), tr("No finish line yet. Open the project and write what done means."))).muted().wrap());
    });
    ui.add_space(12.0);

    let next = text(project, "next_action");
    match &f.task {
        Some(task) => {
            Frame::new().fill(p.raised).stroke(Stroke::new(1.0, p.line)).corner_radius(12).inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let prio = or(text(task, "priority"), "medium");
                row_ends(
                    ui,
                    40.0,
                    |ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
                        bar_mark(ui, Rect::from_min_size(rect.min + vec2(0.0, 2.0), vec2(4.0, 36.0)), prio, ui.scope_id().with("bar"));
                        let x = rect.left() + 16.0;
                        t(task.title()).size(15.0).w(500.0).paint(ui, pos2(x, rect.top() + 11.0), Align2::LEFT_CENTER, rect.right() - x);
                        let (mut x, y) = (x, rect.top() + 30.0);
                        let due = text(task, "due");
                        let mut line = vec![(meta::status_label(meta::task_status(task)), p.muted)];
                        if !due.is_empty() {
                            line.push((trf("due {day}", &[("day", &meta::rel_day(due))]), if meta::is_overdue(task) { p.p1 } else { p.muted }));
                        }
                        line.push((any_text(task, "estimate"), p.muted));
                        for (s, color) in line.into_iter().filter(|x| !x.0.is_empty()) {
                            x = t(s).size(12.0).color(color).paint(ui, pos2(x, y), Align2::LEFT_CENTER, (rect.right() - x).max(0.0)).right() + 8.0;
                        }
                    },
                    |ui| {
                        if btn(tr("Open task")).primary().clicked(ui) {
                            s.editing = Some(task.id.clone());
                        }
                    },
                );
                if !f.clears.is_empty() {
                    ui.add_space(4.0);
                    line(ui);
                    ui.add_space(4.0);
                    wrapped(ui, |ui| {
                        icon(ui, icons::CORNER_DOWN_RIGHT, 13.0, p.ok);
                        ui.add(t(tr("Finishing it clears the block on")).size(12.0).muted());
                        for x in f.clears.iter().take(3) {
                            task_link(ui, s, x);
                        }
                        if f.clears.len() > 3 {
                            ui.add(t(trf("and {n} more", &[("n", &(f.clears.len() - 3))])).size(12.0).muted());
                        }
                    });
                }
            });
        }
        None => {
            let out = Frame::new().inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                row_ends(
                    ui,
                    40.0,
                    |ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.add(t(tr("No task of this project can be done right now.")));
                            let under = if next.is_empty() { tr("Add the next small step as a task.").to_string() } else { trf("Next action: {next}", &[("next", &next)]) };
                            ui.add(t(under).size(12.0).muted());
                        });
                    },
                    |ui| {
                        if btn(tr("Add a task")).icon(icons::PLUS).clicked(ui) {
                            s.new_task = Some(NewTask { project: Some(project.id.clone()), status: Some("todo".into()), group: None });
                        }
                    },
                );
            });
            let b = out.response.rect.shrink(0.5);
            let dash = Stroke::new(1.0, p.line);
            let round = [b.left_top(), b.right_top(), b.right_bottom(), b.left_bottom(), b.left_top()];
            ui.painter().extend(Shape::dashed_line(&round, dash, 4.0, 3.0));
        }
    }

    if f.blockers.is_empty() {
        return;
    }
    ui.add_space(12.0);
    ui.add(t(tr("In the way")).size(12.0).w(500.0).muted());
    ui.add_space(2.0);
    for (i, b) in f.blockers.iter().take(4).enumerate() {
        ui.push_id(i, |ui| {
            let (at, _) = ui.allocate_exact_size(vec2(ui.available_width(), 0.0), Sense::hover());
            icon_at(ui.painter(), icons::TRIANGLE_ALERT, square(at.left() + 7.0, at.top() + 12.0, 14.0), p.p1);
            Frame::new().inner_margin(Margin { left: 22, bottom: 4, ..Default::default() }).show(ui, |ui| {
                match &b.task {
                    Some(x) => {
                        let room = ui.available_width();
                        if title_btn(ui, t(x.title()), room) {
                            s.editing = Some(x.id.clone());
                        }
                    }
                    None => drop(ui.add(t(&b.text).wrap())),
                }
                wrapped(ui, |ui| {
                    icon(ui, icons::CORNER_DOWN_RIGHT, 13.0, p.muted);
                    let say = |ui: &mut Ui, x: String| drop(ui.add(t(x).size(12.0).muted()));
                    if !b.cleared_by.is_empty() {
                        say(ui, tr("Cleared by").into());
                        for x in b.cleared_by.iter().take(3) {
                            task_link(ui, s, x);
                        }
                    } else if b.task.is_some() {
                        say(ui, tr("Nothing says what clears it. Open the task and add the tasks it depends on.").into());
                    } else if !next.is_empty() {
                        say(ui, trf("Next action: {next}", &[("next", &next)]));
                    } else {
                        say(ui, tr("No next action is set for the project.").into());
                    }
                });
            });
        });
    }
    if f.blockers.len() > 4 {
        ui.add(t(trf("and {n} more", &[("n", &(f.blockers.len() - 4))])).size(12.0).faint());
    }
}

// ---------------------------------------------------------------- finish lanes

const LANE: f32 = 58.0;
const NAME: f32 = 248.0;
const RIGHT: f32 = 196.0;

fn lanes(ui: &mut Ui, s: &mut Store, d: &Data) {
    let p = c();
    panel(ui, 0.0, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        Frame::new().inner_margin(Margin { left: 24, right: 24, top: 18, bottom: 0 }).show(ui, |ui| {
            let over = d.wip.iter().any(|(n, max)| *n as i64 > *max);
            let color = if over { p.p1 } else { p.muted };
            row_ends(
                ui,
                28.0,
                |ui| { ui.add(h(tr("Distance to the finish line"), 20.0)); },
                |ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    for (i, (n, max)) in d.wip.iter().enumerate().rev() {
                        ui.add(t(format!("P{} {n}/{max}", i + 1)).size(12.0).color(color));
                    }
                    if over {
                        icon(ui, icons::TRIANGLE_ALERT, 14.0, color);
                    }
                },
            );
            ui.add_space(2.0);
            ui.add(t(tr("Each lane is a project. The marker is its progress toward the defined finish line.")).muted().wrap());
        });
        if d.in_play.is_empty() {
            empty(ui, None, tr("No projects in play"), tr("Add a project and set its progress, effort and finish line to see how close it is to done."));
            ui.vertical_centered(|ui| {
                if link(ui, t(tr("Create a project")).color(p.accent)).clicked() {
                    s.go(View::Projects);
                }
            });
            ui.add_space(40.0);
            return;
        }
        ui.add_space(16.0);
        let top = ui.cursor().min;
        let tall = d.in_play.len() as f32 * LANE + 12.0;
        let track = egui::Rangef::new(top.x + 24.0 + NAME, top.x + ui.available_width() - 24.0 - RIGHT);
        for q in [25, 50, 75] {
            let x = track.min + track.span() * q as f32 / 100.0;
            ui.painter().extend(Shape::dashed_line(&[pos2(x, top.y + 8.0), pos2(x, top.y + tall)], Stroke::new(1.0, p.line_soft), 4.0, 3.0));
            t(q.to_string()).size(10.0).faint().paint(ui, pos2(x, top.y), Align2::CENTER_CENTER, 30.0);
        }
        rows(ui, d.in_play.len(), LANE, |ui, i, rect| lane(ui, s, &d.in_play[i], rect, track, d.open_of.get(&d.in_play[i].id).copied().unwrap_or(0)));
        ui.add_space(12.0);
    });
}

fn lane(ui: &mut Ui, s: &mut Store, x: &Rec, rect: Rect, track: egui::Rangef, open: usize) {
    let p = c();
    let id = Id::unique(("lane", &x.id));
    let r = ui.interact(rect, id, Sense::click());
    if r.hovered() {
        ui.painter().rect_filled(rect, 0, fade(p.hover, 0.5));
    }
    if r.clicked() {
        s.go_to(View::Project, Some(x.id.clone()));
    }
    let prio = or(text(x, "priority"), "P3");
    let status = or(text(x, "status"), "active");
    let color = meta::priority_color(prio);
    if status == "paused" || prio == "P4" {
        ui.multiply_opacity(0.55);
    }
    let hide = s.hidden(Some(&x.id));
    let y = rect.center().y;
    anon(ui, hide, |ui| {
        // The name and the next step.
        let left = Rect::from_min_max(pos2(rect.left() + 24.0, y - 20.0), pos2(rect.left() + 24.0 + NAME - 20.0, y + 2.0));
        let mut name = ui.new_child(UiBuilder::new().id_salt("name").max_rect(left).layout(Layout::left_to_right(Align::Center)));
        badge(&mut name, prio);
        let blockers = text(x, "blockers");
        let stuck = status == "blocked" || !blockers.is_empty();
        let mut extra = 0.0;
        let state = t(meta::status_label(status)).size(12.0).faint();
        if status != "active" {
            extra += state.width(ui) + 8.0;
        }
        let mark = t(tr("blocker")).size(10.5).color(p.p1);
        if stuck {
            extra += mark.width(ui) + 15.0 + 8.0;
        }
        let room = (name.available_width() - extra).max(40.0);
        name.allocate_ui_with_layout(vec2(room, 20.0), Layout::left_to_right(Align::Center), |ui| ui.add(h(x.title(), 15.0)));
        if status != "active" {
            name.add(state);
        }
        if stuck {
            let b = name
                .scope(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    icon(ui, icons::TRIANGLE_ALERT, 11.0, p.p1);
                    ui.add(mark);
                })
                .response;
            if !hide {
                b.tip(or(blockers, tr("Blocked")));
            }
        }
        let next = text(x, "next_action");
        let line = if next.is_empty() { t(tr("No next action set")).faint() } else { t(next).muted() };
        let at = Rect::from_min_max(pos2(left.left(), y + 3.0), pos2(left.right(), y + 21.0));
        line.size(12.0).paint(ui, at.left_center(), Align2::LEFT_CENTER, at.width());
        if !hide && !next.is_empty() {
            ui.interact(at, id.with("next"), Sense::hover()).tip(next);
        }

        // The track, the finish flag and the marker over both. A paused lane is drawn faint, so
        // nothing goes through the marker: it would be seen in it.
        let done = num(x, "progress").unwrap_or(0.0).clamp(0.0, 100.0);
        let k = motion::glide_from(ui.ctx(), id.with("k"), 0.0, done as f32, 0.9) / 100.0;
        let at = track.min + track.span() * k;
        let number = t(done.to_string()).size(10.5).w(700.0).color(color);
        let grow = 1.0 + 0.1 * motion::toggle(ui.ctx(), id.with("over"), r.hovered(), 0.12);
        let pill = Rect::from_center_size(pos2(at, y), vec2((number.width(ui) + 16.0).max(36.0), 20.0) * grow);
        let road = Rect::from_min_max(pos2(track.min, y - 1.5), pos2(track.max, y + 1.5));
        if pill.right() < road.right() {
            ui.painter().rect_filled(road.with_min_x(pill.right().max(road.left())), 2, p.track);
        }
        if pill.left() > road.left() {
            let run = road.with_max_x(pill.left());
            let (from, to) = (fade(color, 0.1), mix(color, run.width() / (at - track.min), p.surface));
            let mut fill = Mesh::default();
            for (q, color) in [(run.left_top(), from), (run.right_top(), to), (run.right_bottom(), to), (run.left_bottom(), from)] {
                fill.colored_vertex(q, color);
            }
            fill.add_triangle(0, 1, 2);
            fill.add_triangle(0, 2, 3);
            ui.painter().add(fill);
        }
        checker(ui.painter(), Rect::from_min_size(pos2(track.max - 6.0, y - 12.0), vec2(6.0, 24.0)), 3.0);
        ui.painter().rect(pill, pill.height() / 2.0, p.surface, Stroke::new(2.0, color), StrokeKind::Inside);
        number.paint(ui, pill.center(), Align2::CENTER_CENTER, f32::INFINITY);

        // The score, what is left and how hard it is.
        let end = rect.right() - 24.0;
        let score = end - 116.0;
        t(format!("{:.2}", meta::finish_score(x))).size(15.0).w(600.0).paint(ui, pos2(score, y - 8.0), Align2::RIGHT_CENTER, 70.0);
        t(tr("score")).size(12.0).faint().paint(ui, pos2(score, y + 10.0), Align2::RIGHT_CENTER, 70.0);
        ui.interact(Rect::from_min_max(pos2(score - 44.0, y - 20.0), pos2(score, y + 20.0)), id.with("score"), Sense::hover()).tip(tr("finish_score: higher = closer to a valuable finish"));
        let effort = or(text(x, "remaining_effort"), "unknown");
        let effort = if effort == "unknown" { tr("effort ?").to_string() } else { meta::effort_label(effort) };
        t(effort).size(12.0).paint(ui, pos2(end, y - 9.0), Align2::RIGHT_CENTER, 90.0);
        let cx = or(text(x, "complexity"), "unknown");
        let word = if cx == "unknown" { tr("complexity ?").to_string() } else { meta::complexity_label(cx) };
        let w = t(word).size(12.0).faint().paint(ui, pos2(end, y + 9.0), Align2::RIGHT_CENTER, 92.0);
        ui.painter().circle_filled(pos2(w.left() - 7.0, y + 9.0), 3.0, meta::complexity_color(cx));
        ui.interact(Rect::from_min_max(pos2(end - 88.0, y - 20.0), pos2(end, y + 20.0)), id.with("effort"), Sense::hover()).tip(if open > 0 { plural(open, "open task") } else { tr("No open tasks").to_string() });
    });
    focus_ring(ui, &r, rect.shrink(3.0), 8);
}

// ---------------------------------------------------------------- priority work

fn work(ui: &mut Ui, s: &mut Store, d: &Data, snap: &Snap) {
    let p = c();
    let go = card(ui, tr("Work that moves the finish line"), tr("All tasks"), |ui| {
        if d.work.is_empty() {
            pad(ui, 20, 18, |ui| { ui.add(t(tr("No open tasks. Add one with Ctrl N.")).muted().wrap()); });
            return;
        }
        pad(ui, 8, 8, |ui| {
            for x in &d.work {
                let (rect, r) = line_btn(ui, 40.0);
                s.outline(ui, &x.id, rect, 8);
                let y = rect.center().y;
                let hide = s.hidden(x.project.as_deref());
                anon(ui, hide, |ui| {
                    bar_mark(ui, Rect::from_center_size(pos2(rect.left() + 14.0, y), vec2(4.0, 16.0)), or(text(x, "priority"), "medium"), r.id.with("bar"));
                    let mut right = rect.right() - 12.0;
                    let due = text(x, "due");
                    if !due.is_empty() {
                        day_at(ui, right, y, due, if meta::is_overdue(x) { p.p1 } else { p.faint });
                        right -= DAY + 12.0;
                    }
                    if let Some(project) = x.project.as_deref().and_then(|p| snap.get(p)) {
                        right = t(project.title()).size(12.0).muted().paint(ui, pos2(right, y), Align2::RIGHT_CENTER, 140.0).left() - 12.0;
                    }
                    let status = text(x, "status");
                    let mark = match status {
                        "blocked" => Some((tr("Blocked"), p.p1)),
                        _ if focus::is_blocked(x, snap) => Some((tr("Waiting"), p.p1)),
                        "in_progress" => Some((tr("In progress"), p.accent)),
                        _ => None,
                    };
                    let mut chip_left = |text: &str, color: Color32| {
                        let text = t(text).size(12.0).w(500.0).color(color);
                        let w = text.width(ui) + 12.0;
                        let at = Rect::from_min_size(pos2(right - w, y - 11.0), vec2(w, 22.0));
                        ui.painter().rect_filled(at, 6, fade(color, 0.14));
                        text.paint(ui, at.center(), Align2::CENTER_CENTER, f32::INFINITY);
                        right -= w + 12.0;
                    };
                    if let Some((text, color)) = mark {
                        chip_left(text, color);
                        // In progress and waiting for another task: both are said.
                        if status == "in_progress" && color == p.p1 {
                            chip_left(tr("In progress"), p.accent);
                        }
                    }
                    t(x.title()).paint(ui, pos2(rect.left() + 28.0, y), Align2::LEFT_CENTER, right - rect.left() - 28.0);
                });
                if r.clicked() {
                    s.go(View::Tasks);
                    s.editing = Some(x.id.clone());
                }
            }
        });
    });
    if go {
        s.go(View::Tasks);
    }
}

// ---------------------------------------------------------------- agents

fn agents(ui: &mut Ui, s: &mut Store, d: &Data) {
    let p = c();
    let writes: Vec<_> = s.activity.iter().filter(|a| a.write && a.ok).take(3).cloned().collect();
    let go = card(ui, tr("From your agents"), tr("Reports"), |ui| {
        if d.reports.is_empty() && writes.is_empty() {
            pad(ui, 20, 18, |ui| {
                let r = rich(ui, "Connect Claude Code or Codex in {link}. Their reports and changes show up here.", t("").muted(), &[("link", t(tr("Agents")).color(p.accent))]);
                if r.interact(Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    s.go(View::Agents);
                }
            });
            return;
        }
        pad(ui, 8, 8, |ui| {
            for x in &d.reports {
                let (rect, r) = line_btn(ui, 48.0);
                s.outline(ui, &x.id, rect, 8);
                let y = rect.center().y;
                let hide = s.hidden(x.project.as_deref());
                icon_at(ui.painter(), icons::SPARKLES, square(rect.left() + 19.5, y - 9.0, 15.0), p.violet);
                icon_at(ui.painter(), icons::ARROW_UP_RIGHT, square(rect.right() - 19.0, y - 9.0, 14.0), p.faint);
                let at = rect.left() + 39.0;
                t(x.title()).hide(hide).paint(ui, pos2(at, y - 9.0), Align2::LEFT_CENTER, rect.right() - 34.0 - at);
                let created = text(x, "created");
                let under = format!("{} · {}", or(text(x, "author"), "agent"), meta::rel_day(created));
                t(under).size(12.0).faint().hide(hide).paint(ui, pos2(at, y + 9.0), Align2::LEFT_CENTER, rect.right() - 12.0 - at);
                if r.clicked() {
                    s.go_to(View::Reports, Some(x.id.clone()));
                }
            }
            for a in &writes {
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
                let y = rect.center().y;
                let hide = s.activity_hidden(a);
                icon_at(ui.painter(), icons::BOT, square(rect.left() + 19.0, y, 14.0), p.faint);
                let tool = t(&a.tool).size(12.0).hide(hide).paint(ui, pos2(rect.left() + 38.0, y), Align2::LEFT_CENTER, 150.0);
                let sum = t(&a.summary).size(12.0).muted().hide(hide).paint(ui, pos2(tool.right() + 5.0, y), Align2::LEFT_CENTER, rect.right() - 32.0 - tool.right());
                ui.painter().circle_filled(pos2(sum.right() + 16.0, y), 4.0, p.ok);
            }
        });
    });
    if go {
        s.go(View::Reports);
    }
}

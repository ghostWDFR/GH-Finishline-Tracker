//! The tasks as a table. Only the rows on screen are drawn.

use super::super::super::kit::*;
use super::super::super::store::{NewTask, Rec, Store};
use super::super::super::theme::{c, fade};
use super::super::super::tr::{tr, trf};
use super::super::super::{icons, meta, Memo};
use super::card::{draw_folder, Folder};
use super::{by, is_in_place, toggle_folder, GroupForm, Shown, LIST_PLACE};
use egui::{pos2, vec2, Align2, Id, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2};
use serde_json::json;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Hash, Default)]
enum Sort {
    #[default]
    Priority,
    Due,
    Status,
    Title,
    Updated,
}

enum Row {
    Folder(Rec, usize, bool),
    Task(Rec, bool),
}

#[derive(Default)]
pub struct List {
    sort: Sort,
    /// Rows and where each of them begins; the last number is the end of the list.
    rows: Memo<(Vec<Row>, Vec<f32>)>,
}

const ROW: f32 = 41.0;
const FOLDER: f32 = 48.0;
const HEAD: f32 = 36.0;

fn rows(shown: &Shown, sort: Sort) -> (Vec<Row>, Vec<f32>) {
    let status = |t: &Rec| meta::TASK_STATUSES.iter().position(|x| *x == meta::task_status(t)).unwrap_or(99);
    let mut list = shown.tasks.clone();
    match sort {
        Sort::Priority => list.sort_by_key(|t| (meta::task_rank(t), status(t))),
        Sort::Due => list.sort_by(|a, b| meta::or(meta::text(a, "due"), "9999").cmp(meta::or(meta::text(b, "due"), "9999"))),
        Sort::Status => list.sort_by_key(|t| (status(t), meta::task_rank(t))),
        Sort::Title => list.sort_by_cached_key(|t| t.title().to_lowercase()),
        Sort::Updated => list.sort_by_key(|t| std::cmp::Reverse(t.mtime)),
    }
    let mut groups: HashMap<String, Vec<Rec>> = by(&list, |t| shown.group_of(t));
    let mut out = Vec::new();
    for g in &shown.folders {
        let inside = groups.remove(&g.id).unwrap_or_default();
        let open = is_in_place(g, LIST_PLACE);
        out.push(Row::Folder(g.clone(), inside.len(), open));
        if open {
            out.extend(inside.into_iter().map(|t| Row::Task(t, true)));
        }
    }
    out.extend(groups.remove("").unwrap_or_default().into_iter().map(|t| Row::Task(t, false)));
    let mut y = 0.0;
    let mut tops: Vec<f32> = out
        .iter()
        .map(|r| {
            let top = y;
            y += if matches!(r, Row::Folder(..)) { FOLDER } else { ROW };
            top
        })
        .collect();
    tops.push(y);
    (out, tops)
}

impl List {
    pub fn show(&mut self, ui: &mut Ui, s: &mut Store, shown: &Shown, key: u64, projects: bool, form: &mut Option<GroupForm>) {
        let p = c();
        let sort = self.sort;
        let data = self.rows.get((key, sort), || rows(shown, sort));
        let area = ui.available_rect_before_wrap();
        ui.painter().rect(area, 16, p.surface, Stroke::new(1.0, p.line), StrokeKind::Inside);
        // The columns from the right; the title takes what is left.
        let widths = [132.0, 156.0, 120.0, 140.0, if projects { 170.0 } else { 0.0 }];
        let mut x = [0.0; 6];
        let mut right = area.right() - 12.0;
        for (i, w) in widths.iter().enumerate() {
            right -= w;
            x[i] = right;
        }
        let (changed, due, prio, status, project) = (x[0], x[1], x[2], x[3], x[4]);
        let title_x = area.left() + 24.0;
        let y = area.top() + HEAD / 2.0;
        for (k, name, at) in [(Some(Sort::Title), tr("Task"), title_x), (None, if projects { tr("Project") } else { "" }, project), (Some(Sort::Status), tr("Status"), status), (Some(Sort::Priority), tr("Priority"), prio), (Some(Sort::Due), tr("Due"), due), (Some(Sort::Updated), tr("Changed"), changed)] {
            let on = k == Some(sort);
            let text = t(if on { format!("{name} ↓") } else { name.to_string() }).size(12.0).w(500.0);
            let rect = Rect::from_min_size(pos2(at, area.top()), vec2(text.width(ui) + 4.0, HEAD));
            let hot = k.is_some_and(|k| {
                let r = ui.interact(rect, Id::unique(("sort", k as u8)), Sense::click());
                if r.clicked() {
                    self.sort = k;
                }
                focus_ring(ui, &r, rect.shrink2(vec2(0.0, 7.0)), 4);
                r.hovered()
            });
            text.color(if on || hot { p.text } else { p.muted }).paint(ui, pos2(at, y), Align2::LEFT_CENTER, rect.width() + 10.0);
        }
        ui.painter().hline(area.x_range(), area.top() + HEAD, Stroke::new(1.0, p.line));

        let body = Rect::from_min_max(pos2(area.left() + 1.0, area.top() + HEAD + 1.0), area.max - vec2(1.0, 2.0));
        let mut inner = ui.new_child(UiBuilder::new().id_salt("rows").max_rect(body));
        let (rows, tops) = &*data;
        egui::ScrollArea::vertical().id_salt("task-list").auto_shrink([false, false]).show_viewport(&mut inner, |ui, view| {
            ui.set_height(*tops.last().unwrap_or(&0.0));
            ui.set_width(body.width());
            let top = ui.max_rect().top();
            let first = tops.partition_point(|y| *y <= view.top()).saturating_sub(1);
            for (i, row) in rows.iter().enumerate().skip(first) {
                if tops[i] > view.bottom() {
                    break;
                }
                let rect = Rect::from_min_max(pos2(body.left(), top + tops[i]), pos2(body.right(), top + tops[i + 1]));
                ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, p.line_soft));
                match row {
                    Row::Folder(g, count, open) => {
                        let f = Folder { group: g, count: *count, open: *open, target: false, hidden: s.hidden(g.project.as_deref()) };
                        let hit = draw_folder(ui, &f, rect.shrink2(vec2(8.0, 6.0)), Id::unique(("list-folder", &g.id)), true);
                        s.outline(ui, &g.id, rect.shrink2(vec2(8.0, 6.0)), 12);
                        if hit.edit {
                            *form = Some(GroupForm { id: Some(g.id.clone()), column: None });
                        } else if hit.add {
                            s.new_task = Some(NewTask { project: g.project.clone(), status: None, group: Some(g.id.clone()) });
                        } else if hit.toggle {
                            toggle_folder(s, g, LIST_PLACE);
                        }
                    }
                    Row::Task(task, inside) => {
                        let hidden = s.hidden(task.project.as_deref());
                        let over = ui.rect_contains_pointer(rect);
                        if over {
                            ui.painter().rect_filled(rect, 0, fade(p.hover, 0.6));
                        }
                        let mut ui = ui.new_child(UiBuilder::new().id_salt(&task.id).max_rect(rect));
                        let ui = &mut ui;
                        let prio_now = meta::or(meta::text(task, "priority"), "medium");
                        let status_now = meta::task_status(task);
                        ui.painter().rect_filled(Rect::from_min_size(rect.left_center() + vec2(8.0, -10.0), vec2(3.0, 20.0)), 2, meta::priority_color(prio_now));

                        // The title with what belongs to it, in one line.
                        let end = if projects { project } else { status } - 12.0;
                        let mut x = title_x + if *inside { 24.0 } else { 0.0 };
                        let cy = rect.center().y;
                        if let Some(i) = icons::task(meta::text(task, "icon")) {
                            icon_at(ui.painter(), i, Rect::from_center_size(pos2(x + 7.5, cy), Vec2::splat(15.0)), p.muted);
                            x += 21.0;
                        }
                        if let Some(color) = meta::task_color(meta::text(task, "color")) {
                            ui.painter().circle_filled(pos2(x + 4.0, cy), 4.0, color);
                            x += 16.0;
                        }
                        let claim = meta::claim_of(task).map(|(by, until)| trf("{agent} until {time}", &[("agent", &by), ("time", &until)]));
                        let claim_w = claim.as_ref().map_or(0.0, |w| (t(w).size(11.0).width(ui) + 50.0).min(220.0));
                        let done = status_now == "done";
                        let title = t(task.title()).strike(done);
                        let w = title.width(ui).min((end - x - claim_w).max(40.0));
                        let hit = Rect::from_min_size(pos2(x, rect.top()), vec2(w, rect.height()));
                        let r = ui.interact(hit, Id::unique(("list-title", &task.id)), Sense::click());
                        title.color(if r.hovered() { p.accent } else if done { p.muted } else { p.text }).hide(hidden).paint(ui, pos2(x, cy), Align2::LEFT_CENTER, w + 1.0);
                        focus_ring(ui, &r, hit.shrink2(vec2(0.0, 9.0)), 4);
                        if r.clicked() {
                            s.editing = Some(task.id.clone());
                        }
                        x += w + 8.0;
                        let tags = meta::list(task, "tags");
                        if !tags.is_empty() && end - claim_w - x > 30.0 {
                            let tags = tags.iter().map(|x| format!("#{x}")).collect::<Vec<_>>().join(" ");
                            x = t(tags).size(12.0).faint().hide(hidden).paint(ui, pos2(x, cy), Align2::LEFT_CENTER, end - claim_w - x).right() + 8.0;
                        }
                        if let Some(words) = claim {
                            claim_badge(ui, s, task, words, Rect::from_min_size(pos2(x, cy - 11.0), vec2(claim_w - 8.0, 22.0)));
                        }
                        if projects {
                            let name = task.project.as_deref().map_or_else(|| tr("Global").to_string(), |p| s.snap().project_title(p));
                            t(name).size(12.0).muted().hide(hidden).paint(ui, pos2(project, cy), Align2::LEFT_CENTER, widths[4] - 12.0);
                        }
                        let chip_at = |ui: &mut Ui, x: f32, w: f32, text: String, color, salt: &str| {
                            let mut c = ui.new_child(UiBuilder::new().id_salt(salt).max_rect(Rect::from_min_size(pos2(x, cy - 11.0), vec2(w - 12.0, 22.0))));
                            let r = chip(&mut c, text, color);
                            ui.interact(r.rect, Id::unique((salt, &task.id)), Sense::click())
                        };
                        let r = chip_at(ui, status, widths[3], meta::status_label(status_now), meta::status_color(status_now), "list-status");
                        if let Some(v) = pick_with(&r, status_now, || meta::TASK_STATUSES.iter().map(|x| opt(*x, meta::status_label(x)).color(meta::status_color(x))).collect()) {
                            s.set(&task.id, "status", json!(v));
                        }
                        let r = chip_at(ui, prio, widths[2], meta::priority_label(prio_now), meta::priority_color(prio_now), "list-priority");
                        if let Some(v) = pick_with(&r, prio_now, || meta::TASK_PRIORITIES.iter().map(|x| opt(*x, meta::priority_label(x)).color(meta::priority_color(x))).collect()) {
                            s.set(&task.id, "priority", json!(v));
                        }
                        let d = meta::text(task, "due");
                        let text = if d.is_empty() { "—".to_string() } else { meta::rel_day(d) };
                        t(text).size(12.0).color(if meta::is_overdue(task) { p.p1 } else { p.muted }).hide(hidden).paint(ui, pos2(due, cy), Align2::LEFT_CENTER, widths[1] - 8.0);
                        let day = meta::day_of_ms(task.mtime as i64);
                        t(meta::with_num(&meta::month_day(day), day)).size(12.0).faint().hide(hidden).paint(ui, pos2(changed, cy), Align2::LEFT_CENTER, widths[0] - 4.0);
                        s.outline(ui, &task.id, rect, 4);
                    }
                }
            }
        });
    }
}

/// "agent until 14:20" with a cross that releases the task.
pub fn claim_badge(ui: &mut Ui, s: &mut Store, task: &Rec, words: String, rect: Rect) {
    let p = c();
    let hidden = s.hidden(task.project.as_deref());
    ui.painter().rect_filled(rect, 6, fade(p.accent, 0.14));
    icon_at(ui.painter(), icons::BOT, Rect::from_center_size(rect.left_center() + vec2(11.5, 0.0), Vec2::splat(11.0)), p.accent);
    t(&words).size(11.0).color(p.accent).hide(hidden).paint(ui, rect.left_center() + vec2(20.0, 0.0), Align2::LEFT_CENTER, rect.width() - 42.0);
    if icon_btn_at(ui, Rect::from_center_size(rect.right_center() - vec2(11.0, 0.0), Vec2::splat(18.0)), Id::unique(("badge-release", &task.id)), icons::X, 10.0, tr("Release the task: other agents can take it")).clicked() {
        s.release_claim(task);
    }
}

//! The tasks: as a board, a list or a calendar.

mod board;
mod calendar;
mod card;
mod group;
mod list;

use super::super::heatmap::{self, bump, DayCounts};
use super::super::kit::*;
use super::super::meta;
use super::super::motion;
use super::super::store::{NewTask, Rec, Snap, Store};
use super::super::theme::c;
use super::super::tr::{plural, tr};
use super::super::{icons, Memo};
use crate::commands::Preferences;
use egui::{pos2, vec2, Align2, Id, Rect, Sense, Ui, UiBuilder, Vec2, Widget};
use group::{GroupEditor, GroupForm};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

/// The place of a group's folder in the list; on the board the place is the column.
const LIST_PLACE: &str = "list";

/// Each column of the board and the list have a folder of their own for a group, and each is
/// opened by itself. Which are open is in the group's file (`open`), so a folder stays as it was
/// left: after a restart, and on another computer the workspace is synced to.
fn is_in_place(group: &Rec, place: &str) -> bool {
    meta::list(group, "open").contains(&place)
}

/// Opens a closed folder and closes an open one. A group with no open folder has no `open` field.
fn toggle_folder(s: &mut Store, group: &Rec, place: &str) {
    let mut next: Vec<&str> = meta::list(group, "open").into_iter().filter(|p| *p != place).collect();
    if !is_in_place(group, place) {
        next.push(place);
    }
    s.set(&group.id, "open", if next.is_empty() { Value::Null } else { json!(next) });
}

/// What is on screen after the filter.
#[derive(Default)]
struct Shown {
    tasks: Vec<Rec>,
    folders: Vec<Rec>,
    groups: HashSet<String>,
    claimed: usize,
    all: usize,
}

impl Shown {
    /// The group a task is kept in, or "". A task that names a group that no longer exists is
    /// outside groups.
    fn group_of(&self, t: &Rec) -> String {
        group_in(&self.groups, t)
    }
}

fn group_in(groups: &HashSet<String>, t: &Rec) -> String {
    let g = meta::text(t, "group");
    if groups.contains(g) { g.to_string() } else { String::new() }
}

#[derive(Default)]
pub struct Tasks {
    /// The sidebar, while it is shown: the board draws its drop areas there.
    pub sidebar: Option<Rect>,
    /// "all", "global" or the id of a project.
    project: String,
    priority: String,
    query: String,
    only_claimed: bool,
    shown: Memo<Shown>,
    days: Memo<(DayCounts, DayCounts)>,
    plan: Memo<board::Plan>,
    board: board::Board,
    list: list::List,
    calendar: calendar::Calendar,
    form: Option<GroupForm>,
    editor: GroupEditor,
}

impl Tasks {
    /// `project`: shown inside the page of this project, without a heading of its own.
    pub fn show(&mut self, ui: &mut Ui, s: &mut Store, project: Option<&str>) {
        let snap = s.snap();
        if let Some(p) = project {
            self.project = p.to_string();
        } else if self.project.is_empty() || (self.project != "all" && self.project != "global" && snap.get(&self.project).is_none()) {
            self.project = "all".into();
        }
        if self.priority.is_empty() {
            self.priority = "all".into();
        }
        let scope = (!matches!(self.project.as_str(), "all" | "global")).then(|| self.project.clone());
        let pad = if project.is_some() { 0.0 } else { 32.0 };
        if project.is_none() {
            page_head(ui, t(tr("Tasks")), tr("Every card is a Markdown file. Changes here are written straight to disk."), |ui| {
                if btn(tr("New task")).primary().icon(icons::PLUS).clicked(ui) {
                    s.new_task = Some(NewTask { project: scope.clone(), ..Default::default() });
                }
            });
        }
        // Inside a page that scrolls there is no end of the room: the board takes most of a window.
        let mut area = ui.available_rect_before_wrap();
        if !area.height().is_finite() || area.height() < 420.0 {
            area.set_height((ui.ctx().content_rect().height() * 0.72).max(460.0));
        }
        ui.allocate_rect(area, Sense::hover());
        area = Rect::from_min_max(area.min + vec2(pad, 0.0), area.max - vec2(pad, if pad > 0.0 { 24.0 } else { 0.0 }));
        let mut ui = ui.new_child(UiBuilder::new().id_salt("tasks").max_rect(area));
        let ui = &mut ui;
        ui.spacing_mut().item_spacing = Vec2::splat(8.0);

        let hidden = hidden_columns(s);
        let key = (snap.rev, meta::today(), &self.project, &self.priority, self.query.trim(), self.only_claimed, &hidden);
        let shown = self.shown.get(key, || filter(&snap, &self.project, &self.priority, self.query.trim(), self.only_claimed, &hidden));
        // The language and the day are in the texts of the cards, so also in their heights.
        let plan_key = egui::util::hash((key, super::super::tr::lang() as u8));

        self.toolbar(ui, s, &snap, &shown, &hidden, project.is_some());
        ui.add_space(8.0);
        if shown.all > 0 {
            self.heatmaps(ui, &snap);
            ui.add_space(8.0);
        }

        let mode = match s.settings.tasks_view.as_str() {
            "list" => "list",
            "calendar" => "calendar",
            _ => "board",
        };
        let k = motion::entrance(ui.ctx(), Id::unique(("tasks-mode", mode)), 0.22);
        let rest = ui.available_rect_before_wrap();
        let rest = Rect::from_min_max(rest.min, pos2(rest.right(), area.bottom()));
        let mut body = ui.new_child(UiBuilder::new().id_salt(mode).max_rect(rest.translate(vec2(0.0, 6.0 * (1.0 - k)))));
        body.set_opacity(k);
        let ui = &mut body;
        if shown.all == 0 {
            empty(ui, None, tr("No tasks yet"), tr("Tasks are Markdown files in each project's Tasks folder, or in Tasks/Global."));
            ui.vertical_centered(|ui| {
                if btn(tr("Create the first task")).primary().clicked(ui) {
                    s.new_task = Some(NewTask { project: scope.clone(), ..Default::default() });
                }
            });
        } else if mode == "list" {
            self.list.show(ui, s, &shown, plan_key, project.is_none(), &mut self.form);
        } else if mode == "calendar" {
            self.calendar.show(ui, s, &shown, plan_key);
        } else {
            let columns: Vec<&'static str> = meta::TASK_STATUSES.iter().copied().filter(|c| !hidden.iter().any(|h| h == c)).collect();
            let plan = self.plan.get(plan_key, || board::arrange(&snap, &shown.tasks, &columns, &shown.folders, |t| shown.group_of(t)));
            self.board.show(ui, s, plan, plan_key, project.is_none(), self.sidebar, &mut self.form);
        }
        self.editor.show(ui.ctx(), s, &mut self.form, scope);
    }

    fn toolbar(&mut self, ui: &mut Ui, s: &mut Store, snap: &Snap, shown: &Shown, hidden: &[String], embedded: bool) {
        let wide = ui.available_width();
        ui.horizontal_wrapped(|ui| {
            ui.set_width(wide);
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            let mode = match s.settings.tasks_view.as_str() {
                "list" => "list",
                "calendar" => "calendar",
                _ => "board",
            };
            let modes = [("board", tr("Board").to_string(), Some(icons::COLUMNS_3)), ("list", tr("List").to_string(), Some(icons::LIST)), ("calendar", tr("Calendar").to_string(), Some(icons::CALENDAR_DAYS))];
            if let Some(m) = segmented(ui, "mode", mode, &modes, false) {
                s.prefer(Preferences { tasks_view: Some(m.into()), ..Default::default() });
            }
            let (rect, _) = ui.allocate_exact_size(vec2(224.0, 34.0), Sense::hover());
            {
                let mut f = ui.new_child(UiBuilder::new().id_salt("filter").max_rect(rect));
                field(&mut self.query, tr("Filter by title, tag, id")).id(Id::unique("task-filter")).width(rect.width()).lead(20).show(&mut f);
                icon_at(f.painter(), icons::SEARCH, Rect::from_center_size(rect.left_center() + vec2(17.0, 0.0), Vec2::splat(14.0)), c().faint);
                if !self.query.is_empty() && icon_btn_at(&mut f, Rect::from_center_size(rect.right_center() - vec2(16.0, 0.0), Vec2::splat(22.0)), Id::unique("task-filter-x"), icons::X, 13.0, tr("Clear")).clicked() {
                    self.query.clear();
                }
            }
            if !embedded {
                let mut options = vec![opt("all", tr("All projects")), opt("global", tr("Global tasks"))];
                options.extend(snap.of("project").map(|p| opt(&p.id, p.title()).hide(s.hidden(Some(&p.id)))));
                if let Some(v) = select(ui, 192.0, &self.project, &options) {
                    self.project = v;
                }
            }
            let mut options = vec![opt("all", tr("Any priority"))];
            options.extend(meta::TASK_PRIORITIES.iter().map(|p| opt(*p, meta::priority_label(p)).color(meta::priority_color(p))));
            if let Some(v) = select(ui, 160.0, &self.priority, &options) {
                self.priority = v;
            }
            self.columns_menu(ui, s, hidden);
            if (shown.claimed > 0 || self.only_claimed) && btn(format!("{}  {}", tr("Taken by agents"), shown.claimed)).ghost().small().on(self.only_claimed).icon(icons::BOT).tip(tr("Show only tasks an agent is working on")).clicked(ui) {
                self.only_claimed = !self.only_claimed;
            }
            let count = t(plural(shown.tasks.len(), "task")).size(12.0).faint();
            let w = count.width(ui);
            let room = ui.available_rect_before_wrap();
            if room.width() > w + 4.0 {
                count.paint(ui, pos2(room.right(), room.top() + 17.0), Align2::RIGHT_CENTER, w + 2.0);
            }
        });
    }

    /// Which columns are drawn. Switching one off hides it and its tasks on this page; the tasks
    /// themselves do not change.
    fn columns_menu(&self, ui: &mut Ui, s: &mut Store, hidden: &[String]) {
        let all = meta::TASK_STATUSES;
        let shown = all.len() - hidden.len();
        let name = if hidden.is_empty() { tr("Columns").to_string() } else { format!("{}  {shown}/{}", tr("Columns"), all.len()) };
        let r = btn(name).ghost().small().icon(icons::EYE).ui(ui);
        let next = popover(&r, 240.0, |ui| {
            let mut next: Option<Vec<String>> = None;
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.add(t(tr("Shown columns. Hidden tasks are not changed.")).size(12.0).faint().wrap());
            });
            ui.add_space(4.0);
            for status in all {
                let on = !hidden.iter().any(|h| h == status);
                let last = on && shown == 1;
                let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), if last { Sense::hover() } else { Sense::click() });
                if r.hovered() && !last {
                    ui.painter().rect_filled(rect, 8, c().hover);
                }
                let mut line = ui.new_child(UiBuilder::new().id_salt(status).max_rect(rect));
                if last {
                    line.set_opacity(0.6);
                }
                line.painter().circle_filled(rect.left_center() + vec2(14.0, 0.0), 4.0, meta::status_color(status));
                t(meta::status_label(status)).color(if on { c().text } else { c().muted }).paint(&line, rect.left_center() + vec2(28.0, 0.0), Align2::LEFT_CENTER, rect.width() - 80.0);
                switch_at(&line, Rect::from_center_size(rect.right_center() - vec2(26.0, 0.0), vec2(32.0, 18.0)), r.id.with("s"), on, c().accent);
                let r = if last { r.tip(tr("At least one column stays shown")) } else { r };
                if r.clicked() {
                    next = Some(if on { all.iter().filter(|c| **c == status || hidden.iter().any(|h| h == *c)).map(|c| c.to_string()).collect() } else { hidden.iter().filter(|h| *h != status).cloned().collect() });
                }
            }
            if !hidden.is_empty() {
                ui.add_space(4.0);
                line(ui);
                ui.add_space(4.0);
                if btn(tr("Show all columns")).ghost().small().full().clicked(ui) {
                    next = Some(Vec::new());
                }
            }
            next
        });
        if let Some(next) = next.flatten() {
            s.prefer(Preferences { hidden_columns: Some(next), ..Default::default() });
        }
    }

    /// The pace of work. Follows the project only, not the search.
    fn heatmaps(&mut self, ui: &mut Ui, snap: &Snap) {
        let days = self.days.get((snap.rev, &self.project), || {
            let (mut added, mut closed) = (DayCounts::new(), DayCounts::new());
            for t in snap.of("task").filter(|t| in_scope(t, &self.project)) {
                bump(&mut added, meta::text(t, "created"), 1);
                // Tasks closed before the program recorded `completed` fall back to their last change.
                match meta::text(t, "status") {
                    "done" => bump(&mut closed, meta::or(meta::text(t, "completed"), meta::text(t, "updated")), 1),
                    "archived" => bump(&mut closed, meta::text(t, "completed"), 1),
                    _ => {}
                }
            }
            (added, closed)
        });
        let (ok, accent) = (c().ok, c().accent);
        let ids = [format!("tasks-added{}", self.project), format!("tasks-closed{}", self.project)];
        let one = |ui: &mut Ui, i: usize| {
            if i == 0 {
                heatmap::show(ui, &ids[0], tr("Tasks added"), &days.0, "task", tr("No tasks"), accent, false)
            } else {
                heatmap::show(ui, &ids[1], tr("Tasks closed"), &days.1, "task", tr("No tasks"), ok, false)
            }
        };
        if ids.iter().any(|i| heatmap::is_open(ui.ctx(), i)) {
            one(ui, 0);
            one(ui, 1);
        } else {
            cols(ui, 2, 12.0, one);
        }
    }
}

fn hidden_columns(s: &Store) -> Vec<String> {
    let ws = s.settings.workspace.as_deref().unwrap_or("");
    s.settings.hidden_columns.get(ws).cloned().unwrap_or_else(|| vec!["archived".into()])
}

fn in_scope(r: &Rec, project: &str) -> bool {
    match project {
        "all" => true,
        "global" => r.project.is_none(),
        p => r.project.as_deref() == Some(p),
    }
}

fn filter(snap: &Snap, project: &str, priority: &str, query: &str, only_claimed: bool, hidden: &[String]) -> Shown {
    let q = query.to_lowercase();
    let mut out = Shown { groups: snap.of("group").map(|g| g.id.clone()).collect(), ..Default::default() };
    let mut filled = HashSet::new();
    for t in snap.of("task") {
        out.all += 1;
        let claimed = meta::claim_of(t).is_some();
        out.claimed += claimed as usize;
        if meta::text(t, "status") != "archived" {
            filled.insert(group_in(&out.groups, t));
        }
        let fits = !hidden.iter().any(|h| h == meta::task_status(t))
            && in_scope(t, project)
            && (priority == "all" || meta::text(t, "priority") == priority)
            && (!only_claimed || claimed)
            && (q.is_empty() || t.title().to_lowercase().contains(&q) || t.id.contains(&q) || meta::list(t, "tags").iter().any(|x| x.to_lowercase().contains(&q)));
        if fits {
            out.tasks.push(t.clone());
        }
    }
    // Folders on screen: every group with a task in the current filter, and groups that have no
    // task yet, so that something can be put into them. An empty folder is not shown while a
    // search or a priority filter is on: there it would only be noise.
    let shown: HashSet<String> = out.tasks.iter().map(|t| out.group_of(t)).collect();
    let narrowed = priority != "all" || !q.is_empty() || only_claimed;
    out.folders = snap.of("group").filter(|g| shown.contains(&g.id) || (!filled.contains(&g.id) && !narrowed && in_scope(g, project))).cloned().collect();
    out.folders.sort_by_cached_key(|g| g.title().to_lowercase());
    out
}

/// Tasks by the value of `key`.
fn by<K: std::hash::Hash + Eq>(tasks: &[Rec], key: impl Fn(&Rec) -> K) -> HashMap<K, Vec<Rec>> {
    let mut out: HashMap<K, Vec<Rec>> = HashMap::new();
    for t in tasks {
        out.entry(key(t)).or_default().push(t.clone());
    }
    out
}


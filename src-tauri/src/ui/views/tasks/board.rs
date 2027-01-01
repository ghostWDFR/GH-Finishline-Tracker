//! The board: a column for every status, cards that are dragged between them, folders of groups.
//!
//! However many tasks there are, a frame costs only what is on screen. What stands in a column and
//! in which order is worked out when the records or the filter change. Of every card the height is
//! kept; text is laid out only for the cards that can be seen.

use super::super::super::icons;
use super::super::super::kit::*;
use super::super::super::meta;
use super::super::super::motion;
use super::super::super::store::{fields, Fields, NewTask, Rec, Store};
use super::super::super::theme::{c, fade, mix};
use super::super::super::tilt::{mark, turn, Pose, Swing};
use super::super::super::tr::{plural, tr, trf};
use super::card::{between, draw_card, draw_folder, plan, About, Folder, Look};
use super::{is_in_place, GroupForm};
use crate::commands;
use egui::{pos2, vec2, Align2, Id, LayerId, Order, PointerButton, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// How long the held card must stay over another column before that column makes room for it.
/// A card that is only carried across a column on its way further does not touch it.
const HOP: f64 = 0.14;
/// A folder without a single task waits in the column it was made in (`column` of the group).
/// A group made elsewhere (in the list, by an agent) names none, and waits in this one.
const EMPTY_FOLDER_COLUMN: &str = "todo";
const COLUMN_MIN: f32 = 168.0;
const GAP: f32 = 10.0;
const HEAD: f32 = 42.0;
const FOLDER: f32 = 36.0;
/// Space below every card and folder.
const SLOT: f32 = 8.0;
/// A card in an open folder stands to the right of a line that runs down from the folder.
const INDENT: f32 = 14.0;
const SLIDE: f32 = 0.24;
/// A dropped card flies to its place; it lies flat a little before it arrives.
const DROP: f32 = 0.26;
const SETTLE: f32 = 0.2;
const DROP_CURVE: [f32; 4] = [0.2, 0.9, 0.3, 1.0];
/// Cards that an agent moves set off one after another.
const STAGGER: f64 = 0.07;
const FLY_CURVE: [f32; 4] = [0.45, 0.0, 0.2, 1.0];
const ENTER: f32 = 0.34;
const LEAVE: f32 = 0.3;
const COME_CURVE: [f32; 4] = [0.3, 0.7, 0.2, 1.0];
/// With more moving cards than this (a sync, an import) a change is shown without flights.
const MAX_FLIGHTS: usize = 24;
/// New cards measured in one frame. The others have an estimated height until their turn comes.
const MEASURE: usize = 250;

#[derive(Clone)]
enum Item {
    Folder { group: Rec, count: usize, open: bool },
    /// `area`: the group whose folder it stands in, or "" for a plain card.
    Card { task: Rec, area: String },
}

#[derive(Default)]
struct Column {
    status: &'static str,
    count: usize,
    items: Vec<Item>,
}

/// What stands where, as the files say.
#[derive(Default)]
pub struct Plan {
    columns: Vec<Column>,
    waits: HashMap<String, Vec<String>>,
    /// Every task of the columns, also of closed folders.
    shown: HashSet<String>,
}

fn order_of(t: &Rec) -> Option<f64> {
    t.fm.get("order").and_then(Value::as_f64)
}

fn sort_column(list: &mut [Rec]) {
    list.sort_by(|a, b| match (order_of(a), order_of(b)) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => meta::task_rank(a).cmp(&meta::task_rank(b)).then_with(|| meta::text(a, "created").cmp(meta::text(b, "created"))),
    });
}

/// `groups`: the folders on screen; `group_of`: the group a task is kept in, or "".
pub fn arrange(snap: &super::super::super::store::Snap, tasks: &[Rec], columns: &[&'static str], folders: &[Rec], group_of: impl Fn(&Rec) -> String) -> Plan {
    let mut by_col: HashMap<&str, Vec<Rec>> = HashMap::new();
    let mut filled = HashSet::new();
    let mut waits = HashMap::new();
    for t in tasks {
        by_col.entry(meta::task_status(t)).or_default().push(t.clone());
        filled.insert(group_of(t));
        if t.fm.contains_key("depends_on") {
            let open = super::super::super::focus::waiting_on(t, snap);
            if !open.is_empty() {
                waits.insert(t.id.clone(), open.iter().map(|d| d.title()).collect());
            }
        }
    }
    // An empty folder waits in its own column; if that one is switched off, in "To do" or the first shown.
    let fallback = if columns.contains(&EMPTY_FOLDER_COLUMN) { EMPTY_FOLDER_COLUMN } else { columns.first().copied().unwrap_or("") };
    let columns = columns
        .iter()
        .map(|status| {
            let mut list = by_col.remove(status).unwrap_or_default();
            sort_column(&mut list);
            let count = list.len();
            let mut groups: HashMap<String, Vec<Rec>> = HashMap::new();
            for t in &list {
                let g = group_of(t);
                if !g.is_empty() {
                    groups.entry(g).or_default().push(t.clone());
                }
            }
            let mut items = Vec::new();
            let mut foldered = HashSet::new();
            for g in folders {
                let inside = groups.remove(&g.id).unwrap_or_default();
                let home = meta::text(g, "column");
                let home = if columns.contains(&home) { home } else { fallback };
                // One card of a group is drawn as an ordinary card, so it is not hidden behind a
                // folder with a single thing in it. A group with no task keeps its empty folder.
                if inside.len() > 1 || (inside.is_empty() && *status == home && !filled.contains(&g.id)) {
                    foldered.insert(g.id.clone());
                    let open = is_in_place(g, status);
                    items.push(Item::Folder { group: g.clone(), count: inside.len(), open });
                    if open {
                        items.extend(inside.into_iter().map(|task| Item::Card { task, area: g.id.clone() }));
                    }
                }
            }
            items.extend(list.into_iter().filter(|t| !foldered.contains(&group_of(t))).map(|task| Item::Card { task, area: String::new() }));
            Column { status, count, items }
        })
        .collect();
    Plan { columns, waits, shown: tasks.iter().map(|t| t.id.clone()).collect() }
}

/// Where a held card would go.
#[derive(Clone, PartialEq, Debug)]
enum Place {
    /// Among the cards of an area of a column, before the card with this number (the held card is not counted).
    Slot { col: usize, area: String, at: usize },
    /// Into a folder, at its end.
    Folder { col: usize, group: String },
    Archive,
    Delete,
}

impl Place {
    fn col(&self) -> Option<usize> {
        match self {
            Place::Slot { col, .. } | Place::Folder { col, .. } => Some(*col),
            _ => None,
        }
    }
}

enum What {
    Card { task: Rec, about: About, keep_group: String, own_group: String },
    Folder { group: Rec, count: usize, col: usize },
}

struct Held {
    what: What,
    size: Vec2,
    /// From the pointer to the corner of the card.
    grab: Vec2,
    from: Place,
    /// Where the board has made room.
    gap: Place,
    /// What the pointer is over, and since when.
    over: Place,
    since: f64,
    swing: Swing,
}

/// A card in the air: on its way to its place after a drop, or moved by an agent.
struct Flight {
    task: Rec,
    about: About,
    from: Rect,
    /// Where it lands when its place cannot be seen: the edge of the column.
    edge: Rect,
    /// Where it is now.
    at: Rect,
    /// It sets off from a place that cannot be seen.
    unseen: bool,
    /// From the hand, with the swing it had: it lands flat. Otherwise it is carried in an arc.
    dropped: Option<Swing>,
    start: f64,
    secs: f32,
}

struct Seen {
    rect: Rect,
    task: Rec,
    col: usize,
    frame: u64,
}

#[derive(Default)]
pub struct Board {
    plan: Rc<Plan>,
    plan_rev: u64,
    heights: HashMap<u64, f32>,
    /// The heights of the items of each column, until the plan or the width changes.
    talls: HashMap<usize, (u64, Rc<Vec<f32>>)>,
    /// Where each card on screen was drawn in the last frame.
    seen: HashMap<String, Seen>,
    /// Cards on their way inside a column: the place they came from and when they set off.
    slides: HashMap<String, (f32, f32, f64)>,
    flights: HashMap<String, Flight>,
    fades: Vec<(Rec, Rect, f64)>,
    /// New cards of agents, and when each starts to grow in.
    enters: HashMap<String, f64>,
    held: Option<Held>,
    deleting: Option<Rec>,
}

enum Do {
    Open(String),
    Release(Rec),
    Toggle(Rec, &'static str),
    AddTo(Rec, &'static str),
    Edit(Rec),
}

impl Board {

    pub fn show(&mut self, ui: &mut Ui, s: &mut Store, next: Rc<Plan>, rev: u64, projects: bool, sidebar: Option<Rect>, form: &mut Option<GroupForm>) {
        let now = ui.input(|i| i.time);
        // The board follows the files, but not while something is held: what changed meanwhile is
        // drawn when the drag ends.
        let changed = rev != self.plan_rev && self.held.is_none();
        let before = self.plan.clone();
        if changed {
            self.plan = next;
            self.plan_rev = rev;
        }
        let plan = self.plan.clone();
        if plan.columns.is_empty() {
            return;
        }
        s.dragging = self.held.is_some();

        let area = ui.available_rect_before_wrap();
        let n = plan.columns.len() as f32;
        let wide = ((area.width() - GAP * (n - 1.0)) / n).max(COLUMN_MIN);
        let total = wide * n + GAP * (n - 1.0);
        let mut todo = Vec::new();
        let mut budget = MEASURE;
        egui::ScrollArea::horizontal().id_salt("board").auto_shrink([false, false]).show(ui, |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(total, area.height() - 2.0), Sense::hover());
            let cols: Vec<Rect> = (0..plan.columns.len()).map(|i| Rect::from_min_size(rect.min + vec2(i as f32 * (wide + GAP), 0.0), vec2(wide, rect.height()))).collect();
            if changed {
                self.depart(ui, s, &before, &plan, &cols, projects, now);
            }
            self.track(ui, &cols, sidebar, now);
            for (i, col) in plan.columns.iter().enumerate() {
                self.column(ui, s, i, col, cols[i], &plan, projects, now, &mut budget, &mut todo, form);
            }
        });
        if budget == 0 {
            ui.request_repaint();
        }
        self.agent_motion(ui, s, now, changed);
        self.zones(ui, sidebar);
        self.in_the_air(ui, s, now);
        let frame = ui.ctx().cumulative_frame_nr();
        self.seen.retain(|_, v| v.frame == frame);
        self.slides.retain(|_, v| now - v.2 < SLIDE as f64 * 2.0);
        self.enters.retain(|_, at| now - *at < 1.0);

        for d in todo {
            match d {
                Do::Open(id) => s.editing = Some(id),
                Do::Release(t) => s.release_claim(&t),
                Do::Toggle(g, place) => super::toggle_folder(s, &g, place),
                Do::AddTo(g, status) => s.new_task = Some(NewTask { project: g.project.clone(), status: Some(status.to_string()), group: Some(g.id.clone()) }),
                Do::Edit(g) => *form = Some(GroupForm { id: Some(g.id.clone()), ..Default::default() }),
            }
        }
        if self.held.is_some() {
            ui.set_cursor_icon(egui::CursorIcon::Grabbing);
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.let_go(ui, now, None);
            } else if ui.input(|i| i.pointer.button_released(PointerButton::Primary) || !i.pointer.primary_down()) {
                self.drop_it(ui, s, &plan, now);
            }
        }
        self.ask(ui.ctx(), s, now);
    }

    fn about(&self, s: &Store, plan: &Plan, t: &Rec, projects: bool) -> About {
        About {
            project: if projects { t.project.as_ref().and_then(|p| s.snap.as_ref().and_then(|x| x.get(p)).map(|p| p.title())) } else { None },
            waits: plan.waits.get(&t.id).cloned().unwrap_or_default(),
        }
    }

    /// The height of a card. Measured once for a text, a width, a language and a day.
    fn tall(&mut self, ui: &Ui, s: &Store, all: &Plan, t: &Rec, width: f32, projects: bool, budget: &mut usize) -> f32 {
        let key = egui::util::hash((&t.id, &t.hash, t.fm.get("title").and_then(Value::as_str), meta::text(t, "due"), meta::text(t, "status") == "done", meta::text(t, "claim"), width.to_bits(), super::super::super::tr::lang() as u8, all.waits.get(&t.id).map(Vec::len), projects));
        if let Some(h) = self.heights.get(&key) {
            return *h;
        }
        if *budget == 0 {
            let lines = (t.title().chars().count() as f32 * 7.0 / (width - 24.0)).ceil().max(1.0);
            return 46.0 + lines * 18.0;
        }
        *budget -= 1;
        if self.heights.len() > 40_000 {
            self.heights.clear();
        }
        let tall = plan(ui, t, &self.about(s, all, t, projects), width).tall;
        self.heights.insert(key, tall);
        tall
    }

    fn talls(&mut self, ui: &Ui, s: &Store, all: &Plan, i: usize, width: f32, projects: bool, budget: &mut usize) -> Rc<Vec<f32>> {
        let key = egui::util::hash((self.plan_rev, width.to_bits(), projects));
        if let Some((k, list)) = self.talls.get(&i) {
            if *k == key {
                return list.clone();
            }
        }
        let list: Vec<f32> = all.columns[i]
            .items
            .iter()
            .map(|item| match item {
                Item::Folder { .. } => FOLDER,
                Item::Card { task, area } => self.tall(ui, s, all, task, width - if area.is_empty() { 0.0 } else { INDENT }, projects, budget),
            })
            .collect();
        let list = Rc::new(list);
        // Not every card was measured yet: the rest follows in the next frames.
        self.talls.insert(i, (if *budget == 0 { 0 } else { key }, list.clone()));
        list
    }

    #[allow(clippy::too_many_arguments)]
    fn column(&mut self, ui: &mut Ui, s: &mut Store, i: usize, col: &Column, rect: Rect, all: &Plan, projects: bool, now: f64, budget: &mut usize, todo: &mut Vec<Do>, form: &mut Option<GroupForm>) {
        let p = c();
        if !ui.is_rect_visible(rect) {
            return;
        }
        let lit = motion::toggle(ui.ctx(), Id::unique(("col-lit", i)), self.held.as_ref().is_some_and(|h| h.over.col() == Some(i)), 0.15);
        ui.painter().rect(rect, 16, mix(p.accent, 0.05 * lit, p.panel), Stroke::new(1.0, mix(p.accent, 0.5 * lit, p.line_soft)), StrokeKind::Inside);
        // The head: name, count, and the plus that asks what to add.
        let y = rect.top() + 24.0;
        ui.painter().circle_filled(pos2(rect.left() + 18.0, y), 4.0, meta::status_color(col.status));
        let name = meta::status_label(col.status);
        let count = t(col.count.to_string()).size(12.0).faint();
        let cw = count.width(ui);
        let r = t(&name).w(600.0).paint(ui, pos2(rect.left() + 30.0, y), Align2::LEFT_CENTER, rect.width() - 30.0 - 46.0 - cw);
        count.paint(ui, pos2(r.right() + 8.0, y), Align2::LEFT_CENTER, 60.0);
        let plus = icon_btn_at(ui, Rect::from_center_size(pos2(rect.right() - 22.0, y), Vec2::splat(24.0)), Id::unique(("col-add", i)), icons::PLUS, 14.0, trf("Add to {status}", &[("status", &name)]));
        match pick_with(&plus, "", || vec![opt("task", tr("New task")).icon(icons::PLUS), opt("group", tr("New group")).icon(icons::FOLDER_ADD)]).as_deref() {
            Some("group") => *form = Some(GroupForm { id: None, column: Some(col.status.to_string()) }),
            Some(_) => s.new_task = Some(NewTask { status: Some(col.status.to_string()), ..Default::default() }),
            None => {}
        }

        // The list. Positions first: cheap for any number of cards.
        let list = Rect::from_min_max(rect.min + vec2(8.0, HEAD), rect.max - vec2(8.0, 2.0));
        let width = list.width();
        let mut ys = Vec::with_capacity(col.items.len() + 1);
        let mut gap_at = None;
        let mut y = 4.0;
        let (held_id, gap) = match &self.held {
            Some(Held { what: What::Card { task, .. }, gap, .. }) => (Some(task.id.clone()), Some(gap.clone())),
            _ => (None, None),
        };
        let gap_tall = self.held.as_ref().map_or(0.0, |h| h.size.y) + SLOT;
        let gap = match gap {
            Some(Place::Slot { col, area, at }) if col == i => Some((area, at)),
            _ => None,
        };
        let mut peers = 0;
        let mut area_now: Option<String> = None;
        let talls = self.talls(ui, s, all, i, width, projects, budget);
        for (k, item) in col.items.iter().enumerate() {
            match item {
                Item::Folder { group, open, .. } => {
                    // The gap at the end of the folder above.
                    if let (Some((a, at)), Some(now)) = (&gap, &area_now) {
                        if a == now && gap_at.is_none() && *at >= peers && !a.is_empty() {
                            gap_at = Some(y);
                            y += gap_tall;
                        }
                    }
                    ys.push(y);
                    y += FOLDER + SLOT;
                    peers = 0;
                    area_now = open.then(|| group.id.clone());
                }
                Item::Card { task, area } => {
                    if area_now.as_deref() != Some(area) {
                        if let (Some((a, _)), Some(now)) = (&gap, &area_now) {
                            if a == now && gap_at.is_none() {
                                gap_at = Some(y);
                                y += gap_tall;
                            }
                        }
                        area_now = Some(area.clone());
                        peers = 0;
                    }
                    if Some(&task.id) == held_id.as_ref() {
                        ys.push(f32::NAN);
                        continue;
                    }
                    if gap.as_ref().is_some_and(|(a, at)| a == area && *at == peers) && gap_at.is_none() {
                        gap_at = Some(y);
                        y += gap_tall;
                    }
                    ys.push(y);
                    y += talls[k] + SLOT;
                    peers += 1;
                }
            }
        }
        if gap.is_some() && gap_at.is_none() {
            gap_at = Some(y);
            y += gap_tall;
        }
        let total = y + 8.0;

        // A card held near the edge of a long list moves it.
        let mut push = 0.0;
        if let Some(h) = &self.held {
            if h.over.col() == Some(i) {
                if let Some(at) = ui.input(|i| i.pointer.latest_pos()) {
                    let near = |d: f32| ((48.0 - d) / 48.0).clamp(0.0, 1.0) * 900.0 * ui.input(|i| i.stable_dt).min(0.05);
                    push = near(list.bottom() - at.y) - near(at.y - list.top());
                }
            }
        }

        let mut inner = ui.new_child(UiBuilder::new().id_salt(("column", i)).max_rect(list));
        let scroll = egui::ScrollArea::vertical().id_salt(("column", col.status)).auto_shrink([false, false]).scroll_source(egui::containers::scroll_area::ScrollSource::SCROLL_BAR | egui::containers::scroll_area::ScrollSource::MOUSE_WHEEL);
        let frame = ui.ctx().cumulative_frame_nr();
        scroll.show_viewport(&mut inner, |ui, view| {
            ui.set_height(total);
            ui.set_width(width);
            let top = ui.max_rect().top();
            if push != 0.0 {
                ui.scroll_with_delta_animation(vec2(0.0, -push), egui::style::ScrollAnimation::none());
                ui.request_repaint();
            }
            if let Some(y) = gap_at {
                // The card itself, faint, shows where it would land.
                let indent = gap.as_ref().map_or(0.0, |(a, _)| if a.is_empty() { 0.0 } else { INDENT });
                let r = Rect::from_min_size(pos2(list.left() + indent, top + y), vec2(width - indent, gap_tall - SLOT));
                if let Some(Held { what: What::Card { task, about, .. }, .. }) = &self.held {
                    let plan = plan(ui, task, about, r.width());
                    let mut ui = ui.new_child(UiBuilder::new().id_salt("gap").max_rect(r));
                    ui.set_opacity(0.3);
                    draw_card(&mut ui, s, task, about, &plan, r, Look::default());
                }
            }
            // The first item that can be seen; a few more for those on their way.
            let margin = 60.0;
            let first = ys.partition_point(|y| y.is_nan() || *y < view.top() - 400.0);
            for (k, item) in col.items.iter().enumerate().skip(first.saturating_sub(1)) {
                let y = ys[k];
                if y.is_nan() {
                    continue;
                }
                if y > view.bottom() + margin {
                    break;
                }
                match item {
                    Item::Folder { group, count, open } => {
                        let y = self.slide(ui, &format!("{}/{}", col.status, group.id), y, now, frame);
                        let r = Rect::from_min_size(pos2(list.left(), top + y), vec2(width, FOLDER));
                        if !ui.is_rect_visible(r) {
                            continue;
                        }
                        let target = self.held.as_ref().is_some_and(|h| matches!((&h.what, &h.over), (What::Card { .. }, Place::Folder { col, group: g }) if *col == i && *g == group.id));
                        let mine = self.held.as_ref().is_some_and(|h| matches!(&h.what, What::Folder { group: g, col, .. } if *col == i && g.id == group.id));
                        let mut ui = ui.new_child(UiBuilder::new().id_salt(("folder", k)).max_rect(r));
                        if mine {
                            ui.set_opacity(0.3);
                        }
                        let f = Folder { group, count: *count, open: *open, target, hidden: s.hidden(group.project.as_deref()) };
                        let hit = draw_folder(&mut ui, &f, r, Id::unique(("folder", col.status, &group.id)), true);
                        if hit.edit {
                            todo.push(Do::Edit(group.clone()));
                        } else if hit.add {
                            todo.push(Do::AddTo(group.clone(), col.status));
                        } else if hit.toggle {
                            todo.push(Do::Toggle(group.clone(), col.status));
                        } else if hit.drag && self.held.is_none() {
                            let at = ui.input(|i| i.pointer.press_origin()).unwrap_or(r.center());
                            let from = Place::Folder { col: i, group: group.id.clone() };
                            self.held = Some(Held { what: What::Folder { group: group.clone(), count: *count, col: i }, size: r.size(), grab: r.min - at, from: from.clone(), gap: from.clone(), over: from, since: now, swing: Swing::default() });
                        }
                    }
                    Item::Card { task, area } => {
                        let indent = if area.is_empty() { 0.0 } else { INDENT };
                        let w = width - indent;
                        let about = self.about(s, all, task, projects);
                        let y2 = self.slide(ui, &task.id, y, now, frame);
                        let probe = Rect::from_min_size(pos2(list.left() + indent, top + y2), vec2(w, 40.0));
                        if probe.top() > ui.clip_rect().bottom() {
                            continue;
                        }
                        let tall = talls[k];
                        let r = Rect::from_min_size(probe.min, vec2(w, tall));
                        if !ui.is_rect_visible(r) {
                            continue;
                        }
                        if indent > 0.0 {
                            ui.painter().vline(list.left() + 6.0, r.top() - SLOT..=r.bottom() + 1.0, Stroke::new(1.0, c().line));
                        }
                        self.seen.insert(task.id.clone(), Seen { rect: r, task: task.clone(), col: i, frame });
                        if self.flights.contains_key(&task.id) {
                            continue;
                        }
                        let plan = plan(ui, task, &about, w);
                        let id = Id::unique(("card", &task.id));
                        let hit = ui.interact(r, id, Sense::click_and_drag());
                        let mut ui = ui.new_child(UiBuilder::new().id_salt(("card", k)).max_rect(r));
                        let mut flash = s.flash(&task.id);
                        let layer = ui.layer_id();
                        let from = mark(ui.ctx(), layer);
                        let grown = self.enters.get(&task.id).map(|at| ((now - at) as f32) / ENTER);
                        if let Some(k) = grown {
                            if k < 1.0 {
                                ui.set_opacity(motion::curve(COME_CURVE, k));
                                ui.request_repaint();
                                flash = 0.0;
                            } else {
                                // In its place: now it is outlined.
                                self.enters.remove(&task.id);
                                s.touched.insert(task.id.clone(), now);
                            }
                        }
                        let over = self.held.is_none() && ui.rect_contains_pointer(r);
                        if draw_card(&mut ui, s, task, &about, &plan, r, Look { lift: 0.0, hovered: over, flash, live: self.held.is_none() }) {
                            todo.push(Do::Release(task.clone()));
                        } else if hit.clicked() {
                            todo.push(Do::Open(task.id.clone()));
                        } else if hit.drag_started_by(PointerButton::Primary) && self.held.is_none() {
                            let at = ui.input(|i| i.pointer.press_origin()).unwrap_or(r.center());
                            let own = meta::text(task, "group").to_string();
                            let peers = col.items.iter().filter(|x| matches!(x, Item::Card { area: a, .. } if a == area)).position(|x| matches!(x, Item::Card { task: t, .. } if t.id == task.id)).unwrap_or(0);
                            let from = Place::Slot { col: i, area: area.clone(), at: peers };
                            // A card drawn as a plain card keeps its own group among plain cards;
                            // one taken out of a folder leaves its group there.
                            let keep_group = if area.is_empty() { own.clone() } else { String::new() };
                            self.held = Some(Held { what: What::Card { task: task.clone(), about: about.clone(), keep_group, own_group: own }, size: r.size(), grab: r.min - at, from: from.clone(), gap: from.clone(), over: from, since: now, swing: Swing::default() });
                            ui.request_repaint();
                        }
                        if let Some(k) = grown.filter(|k| *k < 1.0) {
                            let k = 1.0 - motion::curve(COME_CURVE, k);
                            turn(ui.ctx(), layer, from, Pose { shift: vec2(0.0, -8.0 * k), ..Pose::flat(r.center(), 1.0 - 0.14 * k) });
                        }
                    }
                }
            }
            // For `track` in the next frame: where the pointer is among the items.
            self.lists_set(i, list, top, &ys, gap_at, gap_tall, total);
        });
    }

    /// Glides an item to its place in the column. New items stand where they belong at once.
    fn slide(&mut self, ui: &Ui, id: &str, y: f32, now: f64, _frame: u64) -> f32 {
        let key = id.to_string();
        let store = Id::unique(("slide", &key));
        let last: Option<(f32, u64)> = ui.data(|d| d.get_temp(store));
        let frame = ui.ctx().cumulative_frame_nr();
        ui.data_mut(|d| d.insert_temp(store, (y, frame)));
        if motion::still() {
            return y;
        }
        if let Some((old, at)) = last {
            if at + 2 >= frame && (old - y).abs() > 0.5 {
                let from = self.slides.get(&key).map_or(old, |(from, to, start)| from + (to - from) * motion::out(((now - start) as f32) / SLIDE));
                self.slides.insert(key.clone(), (from, y, now));
            } else if at + 2 < frame {
                self.slides.remove(&key);
            }
        }
        match self.slides.get(&key) {
            Some((from, to, start)) if now - start < SLIDE as f64 => {
                ui.request_repaint();
                from + (to - from) * motion::out(((now - start) as f32) / SLIDE)
            }
            _ => y,
        }
    }

    // ------------------------------------------------------------ holding

    /// Works out what the pointer is over, and lets the board make room there.
    fn track(&mut self, ui: &Ui, cols: &[Rect], sidebar: Option<Rect>, now: f64) {
        let Some(at) = ui.input(|i| i.pointer.latest_pos()) else { return };
        let lists = LISTS.with(|l| l.borrow().clone());
        let plan = self.plan.clone();
        let Some(h) = &mut self.held else { return };
        let card = matches!(h.what, What::Card { .. });
        let held_id = match &h.what {
            What::Card { task, .. } => task.id.clone(),
            What::Folder { .. } => String::new(),
        };
        let mut over = h.over.clone();
        if let (Some(z), true) = (sidebar.filter(|z| z.contains(at)), card) {
            over = if at.y < z.center().y { Place::Archive } else { Place::Delete };
        } else if let Some(i) = cols.iter().position(|r| r.expand2(vec2(GAP / 2.0, 0.0)).x_range().contains(at.x)).filter(|i| cols[*i].y_range().expand(60.0).contains(at.y)) {
            // Between the targets (the gaps, the strip beside the sidebar) the last one stays.
            if !card {
                over = Place::Folder { col: i, group: String::new() };
            } else if let Some(l) = lists.iter().find(|l| l.col == i) {
                over = place_in(&plan.columns[i], i, l, at.y - l.top, &held_id, &h.gap);
            } else {
                over = Place::Slot { col: i, area: String::new(), at: usize::MAX };
            }
        } else if matches!(over, Place::Archive | Place::Delete) {
            // A drop area counts only while the pointer is on it.
            over = h.gap.clone();
        }
        if over != h.over {
            if over.col() != h.over.col() {
                h.since = now;
            }
            h.over = over;
        }
        // A folder takes the card as it is: the board does not make room for it.
        if matches!(h.over, Place::Archive | Place::Delete) {
            h.gap = h.from.clone();
        }
        if let Place::Slot { col, .. } = &h.over {
            let same = h.gap.col() == Some(*col);
            if same || now - h.since >= HOP {
                h.gap = h.over.clone();
            } else {
                ui.request_repaint();
            }
        }
    }

    fn lists_set(&self, col: usize, rect: Rect, top: f32, ys: &[f32], gap: Option<f32>, gap_tall: f32, total: f32) {
        if self.held.is_none() {
            return;
        }
        LISTS.with(|l| {
            let mut l = l.borrow_mut();
            l.retain(|x| x.col != col);
            l.push(List { col, rect, top, ys: ys.to_vec(), gap, gap_tall, total });
        });
    }

    /// The hand opens: the card flies to `to`, or back to where it came from.
    fn let_go(&mut self, ui: &Ui, now: f64, seen_at: Option<Pos2>) {
        LISTS.with(|l| l.borrow_mut().clear());
        let Some(h) = self.held.take() else { return };
        if let What::Card { task, about, .. } = h.what {
            let at = seen_at.or_else(|| ui.input(|i| i.pointer.latest_pos())).unwrap_or_default() + h.grab;
            if !motion::still() {
                let from = Rect::from_min_size(at, h.size);
                let about = About { waits: Vec::new(), ..about };
                self.flights.insert(task.id.clone(), Flight { task, about, from, edge: from, at: from, unseen: false, dropped: Some(h.swing), start: now, secs: DROP });
            }
        }
        ui.request_repaint();
    }

    fn drop_it(&mut self, ui: &Ui, s: &mut Store, plan: &Plan, now: f64) {
        let Some(h) = &self.held else { return };
        let over = h.over.clone();
        let from = h.from.clone();
        match &h.what {
            What::Folder { group, col, .. } => {
                let (group, col) = (group.clone(), *col);
                self.held = None;
                LISTS.with(|l| l.borrow_mut().clear());
                if let Some(to) = over.col().filter(|to| *to != col) {
                    move_folder(s, &group, plan.columns[col].status, plan.columns[to].status);
                }
            }
            What::Card { task, keep_group, own_group, .. } => {
                let (task, keep, own) = (task.clone(), keep_group.clone(), own_group.clone());
                self.let_go(ui, now, None);
                match over {
                    // Deleting asks first; the card waits in its column until the answer.
                    Place::Delete => self.deleting = Some(task),
                    Place::Archive => {
                        self.flights.remove(&task.id);
                        leave_board(s, &task, false);
                    }
                    Place::Folder { col, group } => {
                        let status = plan.columns[col].status;
                        let mut changes = Fields::new();
                        if own != group {
                            changes.insert("group".into(), json!(group));
                        }
                        if meta::task_status(&task) != status {
                            changes.insert("status".into(), json!(status));
                        }
                        if changes.is_empty() {
                            return;
                        }
                        // Among cards that were never sorted by hand, this one is sorted like them.
                        let last = s.snap().of("task").filter(|t| t.id != task.id && meta::task_status(t) == status && meta::text(t, "group") == group).filter_map(order_of).fold(None, |m: Option<f64>, o| Some(m.map_or(o, |m| m.max(o))));
                        changes.insert("order".into(), last.map_or(Value::Null, |o| json!(o + 10.0)));
                        write(s, vec![(task.id.clone(), changes)], &task, status);
                    }
                    Place::Slot { col, ref area, at } => {
                        if over == from {
                            return;
                        }
                        let status = plan.columns[col].status;
                        let mut peers: Vec<Rec> = plan.columns[col].items.iter().filter_map(|x| matches!(x, Item::Card { area: a, .. } if a == area).then(|| match x { Item::Card { task, .. } => task.clone(), _ => unreachable!() })).filter(|t| t.id != task.id).collect();
                        let at = at.min(peers.len());
                        peers.insert(at, task.clone());
                        let group = if area.is_empty() { keep } else { area.clone() };
                        let mut moved = Fields::new();
                        if meta::task_status(&task) != status {
                            moved.insert("status".into(), json!(status));
                        }
                        if group != own {
                            moved.insert("group".into(), if group.is_empty() { Value::Null } else { json!(group) });
                        }
                        let writes = renumber(&peers, at, moved);
                        write(s, writes, &task, status);
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------ over the board

    /// Cards that an agent or another program moved set off for their new columns; new ones grow in.
    #[allow(clippy::too_many_arguments)]
    fn depart(&mut self, ui: &Ui, s: &Store, old: &Plan, new: &Plan, cols: &[Rect], projects: bool, now: f64) {
        let frame = ui.ctx().cumulative_frame_nr();
        let same = old.columns.iter().map(|c| c.status).eq(new.columns.iter().map(|c| c.status));
        // The board was not on the screen a moment ago: there is nothing to move from.
        if s.touched.is_empty() || motion::still() || !same || !self.seen.values().any(|v| v.frame + 1 == frame) {
            return;
        }
        let places = |plan: &Plan| -> HashMap<String, (usize, usize, Rec)> {
            let cards = plan.columns.iter().enumerate().flat_map(|(c, col)| col.items.iter().enumerate().map(move |(i, x)| (c, i, x)));
            cards.filter_map(|(c, i, x)| matches!(x, Item::Card { task, .. } if s.touched.contains_key(&task.id)).then(|| (c, i, x))).map(|(c, i, x)| match x { Item::Card { task, .. } => (task.id.clone(), (c, i, task.clone())), _ => unreachable!() }).collect()
        };
        let (was, is) = (places(old), places(new));
        let mut moves: Vec<_> = is.iter().filter_map(|(id, to)| was.get(id).filter(|from| from.0 != to.0).map(|from| (id, from, to))).collect();
        let mut fresh: Vec<_> = is.iter().filter(|(id, _)| !old.shown.contains(*id)).collect();
        if moves.len() + fresh.len() > MAX_FLIGHTS {
            return;
        }
        moves.sort_by_key(|(_, from, _)| (from.0, from.1));
        fresh.sort_by_key(|(_, to)| (to.0, to.1));
        // A card scrolled out of its column starts or lands at the edge of the column.
        let edge = |plan: &Plan, col: usize, i: usize, tall: f32| {
            let first = plan.columns[col].items.iter().position(|x| matches!(x, Item::Card { task, .. } if self.seen.get(&task.id).is_some_and(|v| v.col == col)));
            let list = Rect::from_min_max(cols[col].min + vec2(8.0, HEAD), cols[col].max - vec2(8.0, 2.0));
            let top = if first.is_some_and(|f| i < f) { list.top() } else { list.bottom() - tall };
            Rect::from_min_size(pos2(list.left(), top), vec2(list.width(), tall))
        };
        let mut off = Vec::new();
        for (n, (id, from, to)) in moves.iter().enumerate() {
            let seen = self.flights.get(*id).map(|f| f.at).or_else(|| self.seen.get(*id).map(|v| v.rect));
            let start = seen.unwrap_or_else(|| edge(old, from.0, from.1, 80.0));
            let end = edge(new, to.0, to.1, start.height());
            let far = (end.min - start.min).length();
            let about = self.about(s, new, &to.2, projects);
            off.push((id.to_string(), Flight { task: to.2.clone(), about, from: start, edge: end, at: start, unseen: seen.is_none(), dropped: None, start: now + n as f64 * STAGGER, secs: (0.42 + far * 0.00035).min(0.76) }));
        }
        let n = moves.len();
        self.enters.extend(fresh.iter().enumerate().map(|(i, (id, _))| (id.to_string(), now + (n + i) as f64 * STAGGER)));
        self.flights.extend(off);
        ui.request_repaint();
    }

    /// A card that an agent or another program took off the board fades where it was.
    fn agent_motion(&mut self, ui: &Ui, s: &mut Store, now: f64, changed: bool) {
        if !changed || motion::still() {
            return;
        }
        let frame = ui.ctx().cumulative_frame_nr();
        let snap = s.snap();
        let gone: Vec<(Rec, Rect)> = self
            .seen
            .values()
            .filter(|v| v.frame + 1 == frame && snap.get(&v.task.id).is_none_or(|t| !self.plan.shown.contains(&t.id) && s.touched.contains_key(&t.id)))
            .map(|v| (v.task.clone(), v.rect))
            .collect();
        if gone.len() <= MAX_FLIGHTS {
            self.fades.extend(gone.into_iter().map(|(t, r)| (t, r, now)));
        }
        ui.request_repaint();
    }

    fn in_the_air(&mut self, ui: &mut Ui, s: &mut Store, now: f64) {
        let layer = air_layer();
        let mut air = ui.new_child(UiBuilder::new().id_salt("air").layer_id(layer).max_rect(ui.ctx().content_rect()));
        air.set_clip_rect(ui.ctx().content_rect());
        self.fades.retain(|(_, _, at)| now - at < LEAVE as f64);
        for (t, rect, at) in &self.fades {
            let k = motion::curve(COME_CURVE, ((now - at) as f32) / LEAVE);
            let from = mark(air.ctx(), layer);
            let mut ui = air.new_child(UiBuilder::new().id_salt(("fade", &t.id)).max_rect(*rect));
            ui.set_opacity(1.0 - k);
            let about = About::default();
            let plan = plan(&ui, t, &about, rect.width());
            draw_card(&mut ui, s, t, &about, &plan, *rect, Look::default());
            turn(air.ctx(), layer, from, Pose::flat(rect.center(), 1.0 - 0.12 * k));
            air.request_repaint();
        }
        let frame = air.ctx().cumulative_frame_nr();
        let mut landed: Vec<(String, bool)> = Vec::new();
        for (id, f) in &mut self.flights {
            let k = (((now - f.start) as f32) / f.secs).clamp(0.0, 1.0);
            // Its place as it is now: a neighbour may have moved meanwhile.
            let seen = self.seen.get(id).filter(|v| v.frame == frame);
            // The column draws the card from the next frame on: in this one it is still drawn here.
            let shown = self.plan.shown.contains(id);
            if k >= 1.0 || !shown {
                landed.push((id.clone(), shown && f.dropped.is_none() && seen.is_some()));
            }
            if !shown {
                continue;
            }
            let to = seen.map_or(f.edge, |v| v.rect);
            let t = seen.map_or(&f.task, |v| &v.task).clone();
            let from = mark(air.ctx(), layer);
            let mut ui = air.new_child(UiBuilder::new().id_salt(("fly", &id)).max_rect(to));
            let pose;
            if let Some(swing) = &mut f.dropped {
                swing.step(Pos2::ZERO, now, false);
                let lift = swing.lift() * (1.0 - motion::curve(DROP_CURVE, k * f.secs / SETTLE));
                f.at = Rect::from_min_size(between(f.from.min, to.min, motion::curve(DROP_CURVE, k)), to.size());
                let plan = plan(&ui, &t, &f.about, f.at.width());
                draw_card(&mut ui, s, &t, &f.about, &plan, f.at, Look { lift: lift.clamp(0.0, 1.0), ..Default::default() });
                pose = swing.pose(f.at.center_top(), lift);
            } else {
                // Lifted, carried across the page in a shallow arc and put down.
                let e = motion::curve(FLY_CURVE, k);
                let up = 1.0 - (2.0 * e - 1.0).abs();
                f.at = Rect::from_min_size(between(f.from.min, to.min, e) - vec2(0.0, 16.0 * up), to.size());
                let hidden = if e < 0.5 { f.unseen } else { seen.is_none() };
                ui.set_opacity(if hidden { up } else { 1.0 });
                let accent = c().accent;
                let radius = egui::CornerRadius::same(12);
                let glow = egui::Shadow { offset: [0, (14.0 * up) as i8], blur: (36.0 * up) as u8, spread: 0, color: fade(accent, 0.45 * up) };
                ui.painter().add(glow.as_shape(f.at, radius));
                let plan = plan(&ui, &t, &f.about, f.at.width());
                draw_card(&mut ui, s, &t, &f.about, &plan, f.at, Look { flash: (2.0 * e).min(1.0), ..Default::default() });
                let side = to.left() - f.from.left();
                let lean = if side.abs() < 1.0 { 0.0 } else { 2.5 * side.signum() };
                pose = Pose { lean: lean * up, ..Pose::flat(f.at.center(), 1.0 + 0.06 * up) };
            }
            turn(air.ctx(), layer, from, pose);
            air.request_repaint();
        }
        for (id, outline) in landed {
            self.flights.remove(&id);
            if outline {
                s.touched.insert(id, now);
            }
            air.request_repaint();
        }
        if let (Some(h), Some(at)) = (&mut self.held, ui.input(|i| i.pointer.latest_pos())) {
            let rect = Rect::from_min_size(at + h.grab, h.size);
            if h.swing.step(at, now, true) {
                air.request_repaint();
            }
            let lift = h.swing.lift();
            match &h.what {
                What::Card { task, about, .. } => {
                    let from = mark(air.ctx(), layer);
                    let about = About { waits: Vec::new(), ..about.clone() };
                    let plan = plan(&air, task, &about, h.size.x);
                    draw_card(&mut air, s, task, &about, &plan, rect, Look { lift: lift.clamp(0.0, 1.0), ..Default::default() });
                    turn(air.ctx(), layer, from, h.swing.pose(rect.center_top(), lift));
                }
                What::Folder { group, count, .. } => {
                    air.painter().add(c().shadow_pop().as_shape(rect, egui::CornerRadius::same(12)));
                    draw_folder(&mut air, &Folder { group, count: *count, open: false, target: true, hidden: s.hidden(group.project.as_deref()) }, rect, Id::unique("held-folder"), false);
                }
            }
        }
    }

    /// The archive and delete areas over the sidebar while a card is held.
    fn zones(&mut self, ui: &mut Ui, sidebar: Option<Rect>) {
        let on = matches!(self.held, Some(Held { what: What::Card { .. }, .. }));
        let k = motion::toggle(ui.ctx(), Id::unique("drop-zones"), on, 0.15);
        let Some(rect) = sidebar.filter(|_| k > 0.0) else { return };
        let p = c();
        let layer = air_layer();
        let mut z = ui.new_child(UiBuilder::new().id_salt("zones").layer_id(layer).max_rect(rect));
        z.set_clip_rect(rect);
        z.set_opacity(k);
        z.painter().rect_filled(rect.with_max_x(rect.right() - 1.0), 0, p.panel);
        let inner = rect.shrink(8.0);
        let half = (inner.height() - 8.0) / 2.0;
        let over = self.held.as_ref().map(|h| h.over.clone());
        for (i, (icon, name, hint, color, place)) in [
            (icons::ARCHIVE, tr("Archive"), tr("Drop here to archive the task"), p.muted, Place::Archive),
            (icons::TRASH_2, tr("Delete"), tr("Drop here to delete — you will be asked to confirm"), p.p1, Place::Delete),
        ]
        .into_iter()
        .enumerate()
        {
            let r = Rect::from_min_size(inner.min + vec2(0.0, i as f32 * (half + 8.0)), vec2(inner.width(), half));
            let on = over.as_ref() == Some(&place);
            let r = if on { r.shrink(3.0) } else { r };
            z.painter().rect_filled(r, 16, mix(color, if on { 0.22 } else { 0.08 }, p.panel));
            dashed(&z, r.shrink(1.0), fade(color, if on { 0.9 } else { 0.45 }));
            icon_at(z.painter(), icon, Rect::from_center_size(r.center() - vec2(0.0, 24.0), Vec2::splat(20.0)), color);
            t(name).w(600.0).color(color).paint(&z, r.center(), Align2::CENTER_CENTER, r.width() - 20.0);
            let g = t(hint).size(12.0).color(fade(color, 0.8)).wrap().center().galley(&z, r.width() - 32.0);
            z.painter().galley(pos2(r.center().x, r.center().y + 14.0), g, color);
        }
    }

    fn ask(&mut self, ctx: &egui::Context, s: &mut Store, _now: f64) {
        let Some(t0) = self.deleting.clone() else { return };
        let mut answer = None;
        let open = modal(ctx, "delete-card", tr("Delete this task?"), 440.0, |ui| {
            let name = t(t0.title()).hide(s.hidden(t0.project.as_deref()));
            rich(ui, "{title} moves to {folder}, so you can restore it from there.", t("").muted(), &[("title", name), ("folder", t("Archive/Deleted/").mono())]);
            foot(ui, |ui| {
                if btn(tr("Delete task")).danger().clicked(ui) || space(ui) {
                    answer = Some(true);
                }
                if btn(tr("Keep task")).ghost().clicked(ui) {
                    answer = Some(false);
                }
                space_hint(ui, true);
            });
        });
        if answer.is_some() || !open {
            self.deleting = None;
        }
        if answer == Some(true) {
            leave_board(s, &t0, true);
        }
    }
}

/// Above the page, below the dialogs.
pub fn air_layer() -> LayerId {
    LayerId::new(Order::Middle, Id::unique("cards-in-air"))
}

/// Where the items of a column were drawn, for the pointer that holds a card.
#[derive(Clone)]
struct List {
    col: usize,
    rect: Rect,
    /// The top of the scrolled content on screen.
    top: f32,
    ys: Vec<f32>,
    gap: Option<f32>,
    gap_tall: f32,
    total: f32,
}

thread_local! {
    static LISTS: std::cell::RefCell<Vec<List>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The place under the pointer at `y` of the content of a column. A neighbour gives way when the
/// pointer has passed its middle; the gap itself stays where it is, so nothing jumps back and forth.
fn place_in(col: &Column, i: usize, l: &List, y: f32, held: &str, gap: &Place) -> Place {
    let y = y.clamp(l.rect.top() - l.top, l.rect.bottom() - l.top);
    if let (Some(g), Place::Slot { col: c, .. }) = (l.gap, gap) {
        if *c == i && y >= g && y < g + l.gap_tall {
            return gap.clone();
        }
    }
    let mut peers: HashMap<&str, usize> = HashMap::new();
    let mut last: Option<(&str, usize)> = None;
    for (k, item) in col.items.iter().enumerate() {
        let top = l.ys.get(k).copied().unwrap_or(f32::NAN);
        if top.is_nan() {
            continue;
        }
        let bottom = (k + 1..l.ys.len()).map(|n| l.ys[n]).find(|y| !y.is_nan()).unwrap_or(l.total - 8.0);
        // The gap may lie between this item and the next one.
        let bottom = l.gap.filter(|g| *g > top && *g < bottom).unwrap_or(bottom);
        match item {
            Item::Folder { group, .. } => {
                if y < top + FOLDER + SLOT && y >= top {
                    return Place::Folder { col: i, group: group.id.clone() };
                }
                last = Some((&group.id, 0));
            }
            Item::Card { task, area } => {
                if task.id == held {
                    continue;
                }
                let n = peers.entry(area).or_default();
                if y < bottom {
                    let at = if y < (top + bottom) / 2.0 { *n } else { *n + 1 };
                    return Place::Slot { col: i, area: area.clone(), at };
                }
                *n += 1;
                last = Some((area, *n));
            }
        }
    }
    // Below everything: at the end of the plain cards.
    let _ = last;
    Place::Slot { col: i, area: String::new(), at: peers.get("").copied().unwrap_or(0) }
}

fn dashed(ui: &Ui, r: Rect, color: egui::Color32) {
    let mut path = Vec::new();
    for (corner, from) in [(r.right_top() + vec2(-15.0, 15.0), -90.0f32), (r.right_bottom() - vec2(15.0, 15.0), 0.0), (r.left_bottom() + vec2(15.0, -15.0), 90.0), (r.left_top() + vec2(15.0, 15.0), 180.0)] {
        path.extend((0..=6).map(|i| corner + Vec2::angled((from + i as f32 * 15.0).to_radians()) * 15.0));
    }
    path.push(path[0]);
    ui.painter().extend(egui::Shape::dashed_line(&path, Stroke::new(2.0, color), 7.0, 5.0));
}

/// The changes that put the card at `at` among `peers` (it stands there already). Cards without a
/// place of their own are sorted after those with one, so only the cards above need a number.
fn renumber(peers: &[Rec], at: usize, mut moved: Fields) -> Vec<(String, Fields)> {
    let mut out = Vec::new();
    let next = peers.get(at + 1).and_then(order_of);
    let mut last: Option<f64> = None;
    for t in &peers[..at] {
        last = Some(match order_of(t) {
            Some(o) => o,
            None => {
                let o = last.map_or(10.0, |l| l + 10.0);
                out.push((t.id.clone(), fields([("order", json!(o))])));
                o
            }
        });
    }
    let order = match (last, next) {
        (Some(a), Some(b)) => (a + b) / 2.0,
        (Some(a), None) => a + 10.0,
        (None, Some(b)) => b - 10.0,
        (None, None) => 10.0,
    };
    moved.insert("order".into(), json!(order));
    out.push((peers[at].id.clone(), moved));
    out
}

/// Draws the changes at once, so every card stays where it was dropped, then writes the files.
fn write(s: &mut Store, writes: Vec<(String, Fields)>, moved: &Rec, to: &str) {
    let map: HashMap<&str, &Fields> = writes.iter().map(|(id, f)| (id.as_str(), f)).collect();
    s.edit_now(|records| {
        for r in records.iter_mut() {
            if let Some(f) = map.get(r.id.as_str()) {
                let r = std::sync::Arc::make_mut(r);
                for (k, v) in f.iter() {
                    if v.is_null() {
                        r.fm.remove(k);
                    } else {
                        r.fm.insert(k.clone(), v.clone());
                    }
                }
            }
        }
    });
    let done = to == "done" && meta::text(moved, "status") != "done";
    let title = moved.title();
    s.write(
        move |core| writes.into_iter().try_for_each(|(id, f)| commands::update_record(core, id, f, None, None).map(drop)),
        move |s, ok| {
            if ok.is_some() && done {
                s.ok(trf("Done: {title}", &[("title", &title)]));
            }
        },
    );
}

/// Archives or deletes a card: off the board at once, then in the files.
fn leave_board(s: &mut Store, t: &Rec, remove: bool) {
    let (id, name) = (t.id.clone(), t.title());
    s.edit_now(|records| {
        if remove {
            records.retain(|r| r.id != id);
        } else if let Some(r) = records.iter_mut().find(|r| r.id == id) {
            std::sync::Arc::make_mut(r).fm.insert("status".into(), json!("archived"));
        }
    });
    let id = t.id.clone();
    s.write(
        move |core| {
            if remove {
                commands::delete_record(core, id).map(drop)
            } else {
                commands::update_record(core, id, fields([("status", json!("archived"))]), None, None).map(drop)
            }
        },
        move |s, ok| {
            if ok.is_some() {
                s.ok(if remove { trf("Deleted: {name} — moved to Archive/Deleted", &[("name", &name)]) } else { trf("Archived: {name}", &[("name", &name)]) });
            }
        },
    );
}

/// A folder dropped on another column: its cards of the old column take the new column's status.
fn move_folder(s: &mut Store, group: &Rec, from: &'static str, to: &'static str) {
    let gid = group.id.clone();
    let mut count = 0;
    s.edit_now(|records| {
        for r in records.iter_mut().filter(|r| r.kind == "task" && meta::text(r, "group") == gid && meta::task_status(r) == from) {
            std::sync::Arc::make_mut(r).fm.insert("status".into(), json!(to));
            count += 1;
        }
        if let Some(r) = records.iter_mut().find(|r| r.id == gid) {
            let r = std::sync::Arc::make_mut(r);
            if count == 0 {
                r.fm.insert("column".into(), json!(to));
            }
            let open: Vec<String> = meta::list(r, "open").into_iter().map(str::to_string).collect();
            if open.iter().any(|p| p == from) {
                let next: Vec<String> = open.into_iter().filter(|p| p != from && p != to).chain([to.to_string()]).collect();
                r.fm.insert("open".into(), json!(next));
            }
        }
    });
    s.write(
        move |core| commands::move_group(core, gid, from.into(), to.into()),
        move |s, ok| {
            if ok.is_some() && count > 0 {
                s.ok(trf("Moved to {status}: {count}", &[("status", &meta::status_label(to)), ("count", &plural(count, "task"))]));
            }
        },
    );
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::Record;
    use std::sync::Arc;

    fn task(id: &str, fm: Value) -> Rec {
        Arc::new(Record { id: id.into(), kind: "task".into(), path: String::new(), fm: fm.as_object().unwrap().clone(), body: String::new(), hash: String::new(), mtime: 0, project: None, computed: Default::default(), issues: vec![] })
    }

    fn names(c: &Column) -> Vec<String> {
        c.items
            .iter()
            .map(|i| match i {
                Item::Folder { group, count, open } => format!("[{} {count} {open}]", group.id),
                Item::Card { task, area } => format!("{area}/{}", task.id),
            })
            .collect()
    }

    #[test]
    fn folders_come_first_and_a_single_card_has_none() {
        let snap = Default::default();
        let tasks = [
            task("a", json!({"status": "todo", "group": "g", "order": 20})),
            task("b", json!({"status": "todo", "group": "g", "order": 10})),
            task("c", json!({"status": "todo", "priority": "low"})),
            task("d", json!({"status": "done", "group": "g"})),
            task("e", json!({"priority": "high"})),
        ];
        let groups = [task("g", json!({"open": ["todo"]})), task("empty", json!({}))];
        let p = arrange(&snap, &tasks, &["todo", "done"], &groups, |t| meta::text(t, "group").to_string());
        assert_eq!(names(&p.columns[0]), ["[g 2 true]", "g/b", "g/a", "[empty 0 false]", "/e", "/c"]);
        assert_eq!(names(&p.columns[1]), ["/d"]);
    }

    #[test]
    fn a_dropped_card_gets_a_place_between_its_neighbours() {
        let t = |id: &str, o: Option<i32>| task(id, o.map_or(json!({}), |o| json!({"order": o})));
        let at = |peers: &[Rec], i| renumber(peers, i, Fields::new()).into_iter().map(|(id, f)| (id, f["order"].as_f64().unwrap())).collect::<Vec<_>>();
        assert_eq!(at(&[t("a", Some(10)), t("x", None), t("b", Some(20))], 1), [("x".into(), 15.0)]);
        assert_eq!(at(&[t("x", None), t("b", Some(20))], 0), [("x".into(), 10.0)]);
        // Cards below that were never sorted by hand stay below without a change of their files.
        assert_eq!(at(&[t("a", None), t("x", Some(5)), t("b", None)], 1), [("a".into(), 10.0), ("x".into(), 20.0)]);
        assert_eq!(at(&[t("x", None), t("b", None)], 0), [("x".into(), 10.0)]);
    }
}

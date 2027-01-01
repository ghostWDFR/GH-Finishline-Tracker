//! A month of due dates. A task is moved to another day by dragging it there.

use super::super::super::kit::*;
use super::super::super::store::{Rec, Store};
use super::super::super::theme::{c, fade, mix};
use super::super::super::tr::{tr, trf};
use super::super::super::{icons, meta, motion, Memo};
use super::board::air_layer;
use super::{by, Shown};
use chrono::{Datelike, Days, NaiveDate};
use egui::{pos2, vec2, Align2, Color32, Id, PointerButton, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2};
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Default)]
struct Days42 {
    by_day: HashMap<String, Vec<Rec>>,
    free: Vec<Rec>,
}

#[derive(Default)]
pub struct Calendar {
    /// The first day of the month shown.
    at: Option<NaiveDate>,
    /// Which way the month was changed, and how often: it slides in from there.
    turn: (f32, u32),
    data: Memo<Days42>,
    held: Option<Rec>,
}

const LINE: f32 = 21.0;
const SIDE: f32 = 256.0;

impl Calendar {
    pub fn show(&mut self, ui: &mut Ui, s: &mut Store, shown: &Shown, key: u64) {
        let p = c();
        let today = meta::today();
        let data = self.data.get(key, || {
            let mut by_day = by(&shown.tasks, |t| meta::text(t, "due").chars().take(10).collect::<String>());
            by_day.remove("");
            for v in by_day.values_mut() {
                v.sort_by_key(|t| meta::task_rank(t));
            }
            let free = shown.tasks.iter().filter(|t| meta::text(t, "due").is_empty() && !matches!(meta::text(t, "status"), "done" | "archived")).cloned().collect();
            Days42 { by_day, free }
        });
        let at = self.at.unwrap_or_else(|| meta::add_months(today, 0));
        let area = ui.available_rect_before_wrap();
        let left = Rect::from_min_max(area.min, pos2(area.right() - SIDE - 16.0, area.bottom()));
        let side = Rect::from_min_max(pos2(area.right() - SIDE, area.top()), area.max);
        ui.painter().rect(left, 16, p.surface, Stroke::new(1.0, p.line), StrokeKind::Inside);

        let mut go = None;
        let mut head = ui.new_child(UiBuilder::new().id_salt("head").max_rect(Rect::from_min_size(left.min + vec2(16.0, 10.0), vec2(left.width() - 32.0, 32.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        {
            let ui = &mut head;
            ui.spacing_mut().item_spacing.x = 8.0;
            let (r, _) = ui.allocate_exact_size(vec2(184.0, 32.0), Sense::hover());
            h(meta::month_year(at), 15.0).paint(ui, r.left_center(), Align2::LEFT_CENTER, r.width());
            if icon_btn(ui, icons::CHEVRON_LEFT, tr("Previous month")).clicked() {
                go = Some((-1.0, meta::add_months(at, -1)));
            }
            if icon_btn(ui, icons::CHEVRON_RIGHT, tr("Next month")).clicked() {
                go = Some((1.0, meta::add_months(at, 1)));
            }
            if btn(tr("Today")).ghost().small().clicked(ui) {
                go = Some((0.0, meta::add_months(today, 0)));
            }
            let room = ui.available_rect_before_wrap();
            t(tr("Drag a task onto a day to set its due date")).size(12.0).faint().paint(ui, room.right_center(), Align2::RIGHT_CENTER, room.width());
        }
        let names = left.top() + 52.0;
        ui.painter().hline(left.x_range(), names, Stroke::new(1.0, p.line));
        ui.painter().hline(left.x_range(), names + 27.0, Stroke::new(1.0, p.line));
        let wide = left.width() / 7.0;
        for i in 0..7 {
            t(meta::weekday(i)).size(12.0).faint().paint(ui, pos2(left.left() + i as f32 * wide + 8.0, names + 13.5), Align2::LEFT_CENTER, wide - 12.0);
        }

        let pointer = ui.input(|i| i.pointer.latest_pos());
        let grid = Rect::from_min_max(pos2(left.left() + 1.0, names + 28.0), left.max - vec2(1.0, 1.0));
        let tall = grid.height() / 6.0;
        let k = if self.turn.1 == 0 { 1.0 } else { motion::entrance(ui.ctx(), Id::unique(("month", self.turn.1)), 0.28) };
        let first = at - Days::new(at.weekday().num_days_from_monday() as u64);
        let mut over: Option<Option<String>> = None;
        let mut days = ui.new_child(UiBuilder::new().id_salt("days").max_rect(grid));
        days.set_clip_rect(grid.intersect(ui.clip_rect()));
        days.set_opacity(k);
        for i in 0..42usize {
            let d = first + Days::new(i as u64);
            let day = meta::iso(d);
            let (col, row) = ((i % 7) as f32, (i / 7) as f32);
            let cell = Rect::from_min_size(grid.min + vec2(col * wide, row * tall), vec2(wide, tall));
            let outside = d.month() != at.month();
            if outside {
                days.painter().rect_filled(cell, 0, fade(p.bg, 0.4));
            }
            if self.held.is_some() && pointer.is_some_and(|q| cell.contains(q)) {
                days.painter().rect_filled(cell, 0, fade(p.accent, 0.12));
                over = Some(Some(day.clone()));
            }
            if col < 6.0 {
                days.painter().vline(cell.right(), cell.y_range(), Stroke::new(1.0, p.line_soft));
            }
            if row < 5.0 {
                days.painter().hline(cell.x_range(), cell.bottom(), Stroke::new(1.0, p.line_soft));
            }
            let cell = cell.translate(vec2(self.turn.0 * 60.0 * (1.0 - k), 0.0));
            let mut ui = days.new_child(UiBuilder::new().id_salt(i).max_rect(cell));
            ui.set_clip_rect(cell.intersect(days.clip_rect()));
            let num = cell.min + vec2(15.0, 15.0);
            let now = d == today;
            if now {
                ui.painter().circle_filled(num, 11.0, p.accent);
            }
            let ink = if now { p.accent_ink } else if outside { p.faint } else if d < today { p.muted } else { p.text };
            t(d.day().to_string()).size(12.0).w(if now { 600.0 } else { 400.0 }).color(ink).paint(&ui, num, Align2::CENTER_CENTER, 30.0);
            let Some(list) = data.by_day.get(&day) else { continue };
            // As many as the cell has room for, at most four; the rest is a number.
            let room = (((cell.height() - 30.0 - 14.0) / LINE).floor().max(1.0) as usize).min(4);
            for (n, task) in list.iter().take(room).enumerate() {
                let r = Rect::from_min_size(cell.min + vec2(4.0, 28.0 + n as f32 * LINE), vec2(cell.width() - 8.0, LINE - 1.0));
                self.task(&mut ui, s, task, r);
            }
            if list.len() > room {
                t(trf("+{n} more", &[("n", &(list.len() - room))])).size(11.0).faint().paint(&ui, cell.min + vec2(8.0, 28.0 + room as f32 * LINE), Align2::LEFT_TOP, cell.width() - 12.0);
            }
        }

        // Tasks without a day. Dropping one here takes its day away.
        let on = self.held.is_some() && pointer.is_some_and(|q| side.contains(q));
        if on {
            over = Some(None);
        }
        ui.painter().rect(side, 16, p.panel, Stroke::new(1.0, if on { p.accent } else { p.line_soft }), StrokeKind::Inside);
        let name = t(tr("No due date")).w(600.0).paint(ui, side.min + vec2(14.0, 20.0), Align2::LEFT_CENTER, 180.0);
        t(data.free.len().to_string()).size(12.0).faint().paint(ui, pos2(name.right() + 6.0, name.center().y), Align2::LEFT_CENTER, 60.0);
        let body = Rect::from_min_max(side.min + vec2(8.0, 36.0), side.max - vec2(8.0, 8.0));
        let mut free = ui.new_child(UiBuilder::new().id_salt("free").max_rect(body));
        scroll(&mut free, "no-day", |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            rows(ui, data.free.len(), LINE + 1.0, |ui, i, rect| self.task(ui, s, &data.free[i], rect.shrink2(vec2(0.0, 0.5))));
        });

        if let Some((way, to)) = go {
            self.at = Some(to);
            self.turn = (way, self.turn.1 + 1);
        }
        if let (Some(task), Some(q)) = (self.held.clone(), pointer) {
            ui.set_cursor_icon(egui::CursorIcon::Grabbing);
            let name = t(task.title()).size(12.0).hide(s.hidden(task.project.as_deref()));
            let w = name.width(ui).min(240.0);
            let rect = Rect::from_min_size(q + vec2(-12.0, -12.0), vec2(w + 16.0, 24.0));
            let mut air = ui.new_child(UiBuilder::new().id_salt("air").layer_id(air_layer()).max_rect(rect));
            air.set_clip_rect(ui.ctx().content_rect());
            air.painter().add(p.shadow_pop().as_shape(rect, egui::CornerRadius::same(6)));
            air.painter().rect(rect, 6, p.surface, Stroke::new(1.0, p.accent), StrokeKind::Inside);
            name.paint(&air, rect.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, w + 1.0);
            let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if escape || ui.input(|i| !i.pointer.primary_down()) {
                self.held = None;
                let was: String = meta::text(&task, "due").chars().take(10).collect();
                match over.filter(|_| !escape) {
                    Some(Some(day)) if day != was => s.set(&task.id, "due", json!(day)),
                    Some(None) if !was.is_empty() => s.set(&task.id, "due", Value::Null),
                    _ => {}
                }
            }
        }
    }

    fn task(&mut self, ui: &mut Ui, s: &mut Store, task: &Rec, rect: Rect) {
        if !ui.is_rect_visible(rect) {
            return;
        }
        let p = c();
        let r = ui.interact(rect, Id::unique(("cal", &task.id)), Sense::click_and_drag());
        if r.hovered() && self.held.is_none() {
            ui.painter().rect_filled(rect, 6, p.hover);
        }
        let done = matches!(meta::text(task, "status"), "done" | "archived");
        let mut ink = if meta::is_overdue(task) { p.p1 } else if done { p.faint } else { p.text };
        let mut mark = meta::priority_color(meta::or(meta::text(task, "priority"), "medium"));
        if self.held.as_ref().is_some_and(|h| h.id == task.id) {
            (ink, mark) = (faded(ink), faded(mark));
        }
        let mut x = rect.left() + 9.0;
        ui.painter().circle_filled(pos2(x, rect.center().y), 3.0, mark);
        x += 9.0;
        if let Some(i) = icons::task(meta::text(task, "icon")) {
            icon_at(ui.painter(), i, Rect::from_center_size(pos2(x + 6.0, rect.center().y), Vec2::splat(12.0)), ink);
            x += 18.0;
        }
        t(task.title()).size(11.5).strike(done).color(ink).hide(s.hidden(task.project.as_deref())).paint(ui, pos2(x, rect.center().y), Align2::LEFT_CENTER, rect.right() - 6.0 - x);
        focus_ring(ui, &r, rect.shrink(2.0), 4);
        s.outline(ui, &task.id, rect, 6);
        if r.clicked() {
            s.editing = Some(task.id.clone());
        } else if r.drag_started_by(PointerButton::Primary) {
            self.held = Some(task.clone());
        }
    }
}

fn faded(color: Color32) -> Color32 {
    mix(color, 0.3, c().surface)
}

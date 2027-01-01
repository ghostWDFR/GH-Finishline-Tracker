//! Choosing a day or a month. The list of the system is never used: it speaks the language of
//! the system, not the one chosen here.

use super::kit::{self, icon_at, icon_btn, t, Tip};
use super::motion;
use super::theme::{c, fade, mix};
use super::tr::tr;
use super::{icons, meta};
use chrono::{Datelike, Days, NaiveDate};
use egui::{pos2, vec2, Align2, Id, Popup, PopupCloseBehavior, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

const WIDE: f32 = 244.0;

pub struct DateField<'a> {
    value: &'a str,
    width: f32,
    month: bool,
    min: &'a str,
    max: &'a str,
    clear: bool,
    hint: &'a str,
}

/// A field with a day (`YYYY-MM-DD`, or "" for none) that opens a calendar.
pub fn date_field(value: &str) -> DateField<'_> {
    DateField { value, width: 200.0, month: false, min: "", max: "", clear: false, hint: "" }
}

/// The page of the calendar that is open.
#[derive(Clone, Copy)]
struct Leaf {
    /// The first day of the month shown.
    at: NaiveDate,
    /// The twelve months of a year instead of the days of a month.
    months: bool,
    frame: u64,
}

fn month_of(d: NaiveDate) -> String {
    d.format("%Y-%m").to_string()
}

/// A `YYYY-MM-DD` or `YYYY-MM` value as a day.
fn read(v: &str) -> Option<NaiveDate> {
    if v.len() == 7 {
        meta::day(&format!("{v}-01"))
    } else {
        meta::day(v)
    }
}

/// The first `len` characters of a limit, which is never anything but digits and dashes.
fn head(v: &str, len: usize) -> &str {
    v.get(..len).unwrap_or(v)
}

impl<'a> DateField<'a> {
    pub fn width(mut self, v: f32) -> Self {
        self.width = v;
        self
    }
    /// Chooses a month (`YYYY-MM`) instead of a day.
    pub fn month(mut self) -> Self {
        self.month = true;
        self
    }
    pub fn min(mut self, v: &'a str) -> Self {
        self.min = v;
        self
    }
    pub fn max(mut self, v: &'a str) -> Self {
        self.max = v;
        self
    }
    /// Has a button that empties the field.
    pub fn clearable(mut self) -> Self {
        self.clear = true;
        self
    }
    pub fn hint(mut self, v: &'a str) -> Self {
        self.hint = v;
        self
    }

    fn day_ok(&self, v: &str) -> bool {
        (self.min.is_empty() || v >= self.min) && (self.max.is_empty() || v <= self.max)
    }

    /// Among days the months are only a way to get there, so limits are compared by month.
    fn month_ok(&self, v: &str) -> bool {
        (self.min.is_empty() || v >= head(self.min, 7)) && (self.max.is_empty() || v <= head(self.max, 7))
    }

    /// `Some(date)` when another one is chosen, `Some("")` when it is emptied.
    pub fn show(self, ui: &mut Ui) -> Option<String> {
        let p = c();
        let (rect, r) = ui.allocate_exact_size(vec2(self.width, 34.0), Sense::click());
        if ui.is_rect_visible(rect) {
            let line = if r.has_focus() || Popup::is_id_open(ui.ctx(), Popup::default_response_id(&r)) {
                p.accent
            } else if r.hovered() {
                mix(p.muted, 0.5, p.line)
            } else {
                p.line
            };
            ui.painter().rect(rect, 8, p.bg, Stroke::new(1.0, line), StrokeKind::Inside);
            let text = match read(self.value) {
                Some(d) if self.month => t(meta::month_year(d)),
                Some(d) => t(meta::with_num(&meta::month_day_year(d), d)),
                None if !self.hint.is_empty() => t(self.hint).faint(),
                None => t(if self.month { tr("Choose a month") } else { tr("Choose a date") }).faint(),
            };
            text.paint(ui, pos2(rect.left() + 10.0, rect.center().y), Align2::LEFT_CENTER, rect.width() - 42.0);
            icon_at(ui.painter(), icons::CALENDAR_DAYS, Rect::from_center_size(pos2(rect.right() - 17.0, rect.center().y), Vec2::splat(14.0)), p.muted);
        }
        let id = r.id.with("leaf");
        Popup::from_toggle_button_response(&r)
            .frame(kit::pop_frame().inner_margin(12))
            .gap(6.0)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(WIDE);
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let picked = self.calendar(ui, id);
                if picked.is_some() {
                    ui.close();
                }
                picked
            })
            .and_then(|r| r.inner)
            .filter(|v| v != self.value)
    }

    fn calendar(&self, ui: &mut Ui, id: Id) -> Option<String> {
        let today = meta::today();
        let frame = ui.ctx().cumulative_frame_nr();
        // Opened anew it shows the chosen date again.
        let mut leaf = ui.data(|d| d.get_temp::<Leaf>(id)).filter(|l| l.frame + 1 >= frame).unwrap_or_else(|| {
            let day = read(self.value).or_else(|| read(self.max).filter(|m| *m < today)).unwrap_or(today);
            Leaf { at: meta::add_months(day, 0), months: self.month, frame }
        });
        leaf.frame = frame;
        let mut picked = None;
        self.top(ui, &mut leaf);
        ui.add_space(8.0);
        if leaf.months {
            self.months(ui, &mut leaf, today, &mut picked);
        } else {
            self.days(ui, &leaf, today, &mut picked);
        }
        ui.add_space(8.0);
        kit::line(ui);
        ui.add_space(8.0);
        let mut empty = false;
        kit::row_ends(
            ui,
            26.0,
            |ui| {
                let (text, v, ok) = if self.month { (tr("This month"), month_of(today), self.month_ok(&month_of(today))) } else { (tr("Today"), meta::iso(today), self.day_ok(&meta::iso(today))) };
                if foot_btn(ui, None, text, ok) {
                    picked = Some(v);
                }
            },
            |ui| {
                if self.clear && !self.value.is_empty() && foot_btn(ui, Some(icons::X), tr("Clear"), true) {
                    empty = true;
                }
            },
        );
        if empty {
            picked = Some(String::new());
        }
        ui.data_mut(|d| d.insert_temp(id, leaf));
        picked
    }

    fn top(&self, ui: &mut Ui, leaf: &mut Leaf) {
        let step = if leaf.months { 12 } else { 1 };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if icon_btn(ui, icons::CHEVRON_LEFT, if leaf.months { tr("Previous year") } else { tr("Previous month") }).clicked() {
                leaf.at = meta::add_months(leaf.at, -step);
            }
            let months = leaf.months;
            let (rect, r) = ui.allocate_exact_size(vec2(WIDE - 64.0, 28.0), if months { Sense::hover() } else { Sense::click() });
            if !months {
                ui.painter().rect_filled(rect, 6, fade(c().hover, motion::toggle(ui.ctx(), r.id.with("h"), r.hovered(), 0.12)));
                kit::focus_ring(ui, &r, rect, 6);
            }
            let text = if months { leaf.at.year().to_string() } else { meta::month_year(leaf.at) };
            t(text).w(500.0).paint(ui, rect.center(), Align2::CENTER_CENTER, rect.width() - 8.0);
            if !months && r.tip(tr("Choose a month")).clicked() {
                leaf.months = true;
            }
            if icon_btn(ui, icons::CHEVRON_RIGHT, if months { tr("Next year") } else { tr("Next month") }).clicked() {
                leaf.at = meta::add_months(leaf.at, step);
            }
        });
    }

    fn days(&self, ui: &mut Ui, leaf: &Leaf, today: NaiveDate, picked: &mut Option<String>) {
        let first = leaf.at - Days::new(leaf.at.weekday().num_days_from_monday() as u64);
        let wide = WIDE / 7.0;
        let (area, _) = ui.allocate_exact_size(vec2(WIDE, 24.0 + 6.0 * 33.0 - 1.0), Sense::hover());
        for i in 0..7 {
            let name: String = meta::weekday(i).chars().take(2).collect();
            t(name).size(11.0).faint().paint(ui, area.min + vec2((i as f32 + 0.5) * wide, 11.0), Align2::CENTER_CENTER, wide);
        }
        for i in 0..42usize {
            let d = first + Days::new(i as u64);
            let v = meta::iso(d);
            let rect = Rect::from_min_size(area.min + vec2((i % 7) as f32 * wide + 0.5, 24.0 + (i / 7) as f32 * 33.0), vec2(wide - 1.0, 32.0));
            let look = Cell { chosen: v == self.value, now: d == today, ok: self.day_ok(&v), dim: d.month() != leaf.at.month(), size: 12.0 };
            if look.clicked(ui, rect, i, &d.day().to_string()) {
                *picked = Some(v);
            }
        }
    }

    fn months(&self, ui: &mut Ui, leaf: &mut Leaf, today: NaiveDate, picked: &mut Option<String>) {
        let wide = (WIDE - 8.0) / 3.0;
        let (area, _) = ui.allocate_exact_size(vec2(WIDE, 4.0 * 44.0 - 4.0), Sense::hover());
        for m in 0..12usize {
            let Some(d) = NaiveDate::from_ymd_opt(leaf.at.year(), m as u32 + 1, 1) else { continue };
            let v = month_of(d);
            let rect = Rect::from_min_size(area.min + vec2((m % 3) as f32 * (wide + 4.0), (m / 3) as f32 * 44.0), vec2(wide, 40.0));
            let look = Cell { chosen: v == head(self.value, 7), now: v == month_of(today), ok: self.month_ok(&v), dim: false, size: 13.0 };
            if look.clicked(ui, rect, 100 + m, meta::month_short(m)) {
                if self.month {
                    *picked = Some(v);
                } else {
                    (leaf.at, leaf.months) = (d, false);
                }
            }
        }
    }
}

/// A day or a month of the calendar.
struct Cell {
    chosen: bool,
    now: bool,
    ok: bool,
    dim: bool,
    size: f32,
}

impl Cell {
    fn clicked(&self, ui: &mut Ui, rect: Rect, id: usize, text: &str) -> bool {
        let p = c();
        let r = ui.interact(rect, ui.scope_id().with(("cell", id)), if self.ok { Sense::click() } else { Sense::hover() });
        if self.chosen {
            ui.painter().rect_filled(rect, 6, fade(p.accent, if self.ok { 1.0 } else { 0.3 }));
        } else {
            if self.ok && r.hovered() {
                ui.painter().rect_filled(rect, 6, p.hover);
            }
            if self.now {
                ui.painter().rect_stroke(rect, 6, Stroke::new(1.0, p.line), StrokeKind::Inside);
            }
        }
        kit::focus_ring(ui, &r, rect.shrink(2.0), 4);
        let ink = if self.chosen { p.accent_ink } else if self.dim { p.faint } else { p.text };
        t(text).size(self.size).w(if self.chosen { 600.0 } else { 400.0 }).color(if self.ok { ink } else { fade(ink, 0.3) }).paint(ui, rect.center(), Align2::CENTER_CENTER, rect.width());
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, self.ok, self.chosen, text));
        r.clicked()
    }
}

fn foot_btn(ui: &mut Ui, mark: Option<icons::Icon>, text: &str, ok: bool) -> bool {
    let p = c();
    let lead = if mark.is_some() { 16.0 } else { 0.0 };
    let label = t(text).size(12.0);
    let (rect, r) = ui.allocate_exact_size(vec2(label.width(ui) + 16.0 + lead, 26.0), if ok { Sense::click() } else { Sense::hover() });
    let k = motion::toggle(ui.ctx(), r.id.with("h"), ok && r.hovered(), 0.12);
    ui.painter().rect_filled(rect, 6, fade(p.hover, k));
    kit::focus_ring(ui, &r, rect, 6);
    let ink = fade(mix(p.text, k, p.muted), if ok { 1.0 } else { 0.3 });
    if let Some(i) = mark {
        icon_at(ui.painter(), i, Rect::from_center_size(pos2(rect.left() + 14.0, rect.center().y), Vec2::splat(12.0)), ink);
    }
    label.color(ink).paint(ui, pos2(rect.left() + 8.0 + lead, rect.center().y), Align2::LEFT_CENTER, f32::INFINITY);
    r.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_of_days_and_months() {
        let f = date_field("2027-01-15").min("2027-01-10").max("2027-02-05");
        assert!(f.day_ok("2027-01-10") && f.day_ok("2027-02-05"));
        assert!(!f.day_ok("2027-01-09") && !f.day_ok("2027-02-06"));
        assert!(f.month_ok("2027-01") && f.month_ok("2027-02") && !f.month_ok("2026-12") && !f.month_ok("2027-03"));
        assert_eq!(read("2027-03"), read("2027-03-01"));
        assert_eq!(read(""), None);
    }
}

//! Money over time: the period a page reports, its chart by month, and its bars by category.

use super::date::date_field;
use super::kit::{self, t, Tip};
use super::store::Store;
use super::theme::{c, fade};
use super::tr::{capital, tr, trf};
use super::{icons, meta};
use crate::commands::Preferences;
use chrono::{Datelike, NaiveDate};
use egui::{pos2, vec2, Align2, Color32, CornerRadius, Id, Mesh, Pos2, Rect, Sense, Shape, Stroke, Ui};

// ---------------------------------------------------------------- period

#[derive(Clone, Copy, PartialEq, Default)]
enum Preset {
    #[default]
    Year12,
    ThisYear,
    All,
    Custom,
}

/// A period of whole months. Until the months are chosen by hand it follows the calendar.
#[derive(Default)]
pub struct Period {
    preset: Preset,
    from: String,
    to: String,
}

fn ym(d: NaiveDate) -> String {
    d.format("%Y-%m").to_string()
}

fn first(m: &str) -> Option<NaiveDate> {
    meta::day(&format!("{m}-01"))
}

/// "March 2026" for a `YYYY-MM` value.
pub fn month_long(m: &str) -> String {
    first(m).map(meta::month_year).unwrap_or_else(|| m.to_string())
}

fn month_name(m: &str) -> String {
    first(m).map(|d| capital(meta::month_short(d.month0() as usize))).unwrap_or_default()
}

impl Period {
    /// Works out the months of the chosen preset. `earliest` (`YYYY-MM`) is where "All time" starts.
    pub fn follow(&mut self, earliest: &str) {
        let today = meta::today();
        let now = ym(today);
        let from = match self.preset {
            Preset::Custom => return,
            Preset::Year12 => ym(meta::add_months(today, -11)),
            Preset::ThisYear => format!("{}-01", today.year()),
            Preset::All => earliest.min(now.as_str()).to_string(),
        };
        (self.from, self.to) = (from, now);
    }

    /// First and last day, or nothing while the first month is later than the last one.
    pub fn range(&self) -> Option<(String, String)> {
        let (from, to) = (first(&self.from)?, first(&self.to)?);
        let last = meta::add_months(to, 1).pred_opt()?;
        (from <= to).then(|| (meta::iso(from), meta::iso(last)))
    }

    pub fn presets(&mut self, ui: &mut Ui) {
        let options = [
            (Preset::Year12, tr("Last 12 months").to_string(), None),
            (Preset::ThisYear, tr("This year").to_string(), None),
            (Preset::All, tr("All time").to_string(), None),
            (Preset::Custom, tr("Custom").to_string(), None),
        ];
        if let Some(p) = kit::segmented(ui, "period", self.preset, &options, true) {
            self.preset = p;
        }
    }

    /// The fields "From" and "To", side by side.
    pub fn fields(&mut self, ui: &mut Ui) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let from = ui.push_id("from", |ui| kit::labeled(ui, tr("From"), |ui| date_field(&self.from).month().width(176.0).max(&self.to).show(ui))).inner;
            let to = ui.push_id("to", |ui| kit::labeled(ui, tr("To"), |ui| date_field(&self.to).month().width(176.0).min(&self.from).show(ui))).inner;
            if let Some(v) = from {
                (self.from, self.preset) = (v, Preset::Custom);
            }
            if let Some(v) = to {
                (self.to, self.preset) = (v, Preset::Custom);
            }
        });
    }
}

// ---------------------------------------------------------------- chart

/// Bars or a line: one choice for the whole program.
pub fn style_switch(ui: &mut Ui, s: &mut Store) {
    let now = if s.settings.spending_chart == "line" { "line" } else { "bars" };
    let options = [("bars", String::new(), Some(icons::CHART_COLUMN)), ("line", String::new(), Some(icons::CHART_LINE))];
    let picked = ui.scope(|ui| kit::segmented(ui, "chart", now, &options, true));
    // Without words on them, the two halves are named by tooltips.
    let rect = picked.response.rect;
    let (left, right) = rect.split_left_right_at_fraction(0.5);
    for (half, text) in [(left, tr("Bars")), (right, tr("Line"))] {
        ui.interact(half, ui.scope_id().with(("chart-name", text)), Sense::hover()).tip(text);
    }
    if let Some(v) = picked.inner {
        s.prefer(Preferences { spending_chart: Some(v.to_string()), ..Default::default() });
    }
}

/// One month: `amount` is settled money, `planned` is money still to come (drawn dashed).
pub struct Month {
    /// `YYYY-MM`.
    pub month: String,
    pub amount: f64,
    pub planned: f64,
}

const TALL: f32 = 128.0;

/// Money per month as bars or as a line, with the names of the months underneath. `hidden`:
/// anonymous mode keeps the amounts of the tooltips to itself.
pub fn months(ui: &mut Ui, s: &Store, list: &[Month], cur: &str, color: Color32, hidden: bool) {
    if list.is_empty() {
        return;
    }
    let max = list.iter().map(|m| m.amount + m.planned).fold(1.0, f64::max);
    let line = s.settings.spending_chart == "line";
    let room = ui.available_width();
    egui::ScrollArea::horizontal().id_salt("months").auto_shrink([false, true]).show(ui, |ui| {
        let (area, _) = ui.allocate_exact_size(vec2(room.max(list.len() as f32 * 22.0), TALL + 20.0), Sense::hover());
        let plot = Rect::from_min_size(area.min, vec2(area.width(), TALL));
        // Columns with a gap of 6 between them.
        let step = (plot.width() + 6.0) / list.len() as f32;
        let column = |i: usize| Rect::from_min_size(pos2(plot.left() + i as f32 * step, plot.top()), vec2(step - 6.0, TALL));
        let clip = ui.clip_rect();
        let on_screen = |r: Rect| r.right() + step >= clip.left() && r.left() - step <= clip.right();
        if line {
            draw_line(ui, list, max, plot, &column, color);
        }
        for (i, m) in list.iter().enumerate() {
            let rect = column(i);
            if !on_screen(rect) {
                continue;
            }
            let r = ui.interact(rect.expand2(vec2(3.0, 0.0)), ui.scope_id().with(("month", i)), Sense::hover());
            if line {
                let at = pos2(rect.center().x, height(m, max, plot));
                let k = if r.hovered() { 1.5 } else { 1.0 };
                if m.planned > 0.0 {
                    ui.painter().circle(at, 3.0 * k, c().surface, Stroke::new(2.0 * k, color));
                } else {
                    ui.painter().circle_filled(at, 4.0 * k, color);
                }
            } else {
                draw_bar(ui, m, max, rect, color);
            }
            if r.contains_pointer() && !hidden {
                let coming = if m.planned > 0.0 { format!(" + {}", trf("{money} to come", &[("money", &meta::money(m.planned, cur))])) } else { String::new() };
                r.tip(format!("{}: {}{coming}", month_long(&m.month), meta::money(m.amount, cur)));
            }
        }
        names(ui, list, &column, step);
    });
}

/// Names of the months; when there are many, only of each January and the first one.
fn names(ui: &Ui, list: &[Month], column: &dyn Fn(usize) -> Rect, step: f32) {
    let many = list.len() > 14;
    let year = |i: usize| i == 0 || list[i].month.ends_with("-01");
    for i in 0..list.len() {
        let m = &list[i].month;
        let text = if year(i) { format!("{} {}", month_name(m), m.get(2..4).unwrap_or_default()) } else { month_name(m) };
        let rect = column(i);
        let text = t(text).size(11.0).faint();
        if !many {
            text.paint(ui, pos2(rect.center().x, rect.bottom() + 5.0), Align2::CENTER_TOP, rect.width() + 4.0);
        } else if year(i) {
            // It goes on under the columns without a name, but never into the next name.
            let next = (i + 1..list.len()).find(|j| year(*j)).unwrap_or(list.len());
            let room = (next - i) as f32 * step - 6.0;
            if room >= text.width(ui) {
                text.paint(ui, pos2(rect.left(), rect.bottom() + 5.0), Align2::LEFT_TOP, room + 1.0);
            }
        }
    }
}

fn draw_bar(ui: &Ui, m: &Month, max: f64, rect: Rect, color: Color32) {
    let p = ui.painter();
    let round = CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 };
    let tall = ((m.amount / max) as f32 * TALL).max(if m.amount > 0.0 { 2.0 } else { 0.0 });
    let solid = Rect::from_min_max(pos2(rect.left(), rect.bottom() - tall), rect.max);
    if tall > 0.0 {
        p.rect_filled(solid, if m.planned > 0.0 { CornerRadius::ZERO } else { round }, color);
    }
    if m.planned > 0.0 {
        let top = (solid.top() - (m.planned / max) as f32 * TALL).max(rect.top());
        let r = Rect::from_min_max(pos2(rect.left() + 0.5, top + 0.5), pos2(rect.right() - 0.5, solid.top()));
        p.extend(Shape::dashed_line(&[r.left_bottom(), r.left_top(), r.right_top(), r.right_bottom()], Stroke::new(1.0, color), 3.0, 3.0));
    }
}

/// Where the point of a month is: there is room for the dots above and below.
fn height(m: &Month, max: f64, plot: Rect) -> f32 {
    plot.top() + plot.height() * (0.94 - ((m.amount + m.planned) / max) as f32 * 0.88)
}

/// The stretch that still contains money to come is dashed, like the dashed part of the bars.
fn draw_line(ui: &Ui, list: &[Month], max: f64, plot: Rect, column: &dyn Fn(usize) -> Rect, color: Color32) {
    let points: Vec<Pos2> = list.iter().enumerate().map(|(i, m)| pos2(column(i).center().x, height(m, max, plot))).collect();
    let solid = list.iter().position(|m| m.planned > 0.0).unwrap_or(list.len());
    let mut under = Mesh::default();
    for p in &points[..solid] {
        let i = under.vertices.len() as u32;
        under.colored_vertex(*p, fade(color, 0.14));
        under.colored_vertex(pos2(p.x, plot.bottom()), fade(color, 0.14));
        if i > 0 {
            under.add_triangle(i - 2, i - 1, i);
            under.add_triangle(i - 1, i, i + 1);
        }
    }
    let p = ui.painter();
    p.add(Shape::mesh(under));
    if solid > 1 {
        p.add(Shape::line(points[..solid].to_vec(), Stroke::new(2.0, color)));
    }
    if solid < list.len() && list.len() > 1 {
        p.extend(Shape::dashed_line(&points[solid.saturating_sub(1)..], Stroke::new(2.0, color), 4.0, 4.0));
    }
}

// ---------------------------------------------------------------- shares

/// A name, an amount and a bar that shows its share of the largest one.
pub struct Share {
    pub name: String,
    pub money: String,
    pub size: f64,
}

/// Bars in the order given, the largest first, each in the next colour of the palette.
pub fn shares(ui: &mut Ui, id: Id, list: &[Share], palette: &[Color32], tall: f32, hidden: bool) {
    let max = list.iter().map(|s| s.size).fold(1.0, f64::max);
    for (i, s) in list.iter().enumerate() {
        if i > 0 {
            ui.add_space(9.0);
        }
        ends(ui, t(&s.name).hide(hidden), t(&s.money).muted().hide(hidden));
        ui.add_space(5.0);
        let wide = ui.available_width();
        kit::bar(ui, id.with(&s.name).with(i), (s.size / max * 100.0) as f32, palette[i % palette.len()], wide, tall);
    }
}

/// A text at the left end of a line and another, which keeps its width, at the right end.
pub fn ends(ui: &mut Ui, left: kit::T, right: kit::T) {
    kit::row_ends(ui, 20.0, |ui| drop(ui.add(left)), |ui| drop(ui.add(right)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_period_is_whole_months() {
        let p = Period { preset: Preset::Custom, from: "2026-11".into(), to: "2027-02".into() };
        assert_eq!(p.range(), Some(("2026-11-01".into(), "2027-02-28".into())));
        let p = Period { preset: Preset::Custom, from: "2027-03".into(), to: "2027-02".into() };
        assert_eq!(p.range(), None);
        let mut p = Period::default();
        p.follow("2020-05");
        let (from, to) = p.range().unwrap();
        assert!((meta::day(&to).unwrap() - meta::day(&from).unwrap()).num_days() > 360);
        p.preset = Preset::All;
        p.follow("2020-05");
        assert_eq!(p.range().unwrap().0, "2020-05-01");
        p.follow("2999-01");
        assert_eq!(p.from, ym(meta::today()));
    }
}

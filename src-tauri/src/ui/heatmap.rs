//! How much was done on each day: the last 30 days in one row, and a whole year (weeks as
//! columns, Monday on top) when it is opened.

use super::icons;
use super::kit::*;
use super::meta::{day, month_day_year, month_short, today, weekday, with_num};
use super::motion;
use super::theme::{c, fade, mix};
use super::tr::{plural, tr, trf};
use chrono::{Datelike, Days, NaiveDate};
use egui::{pos2, vec2, Align2, Color32, CornerRadius, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::collections::HashMap;

pub type DayCounts = HashMap<NaiveDate, u32>;

/// Counts a day written as `YYYY-MM-DD…`; anything else is not counted.
pub fn bump(counts: &mut DayCounts, date: &str, n: u32) {
    if let Some(d) = day(date) {
        *counts.entry(d).or_default() += n;
    }
}

const MIX: [f32; 5] = [0.0, 0.28, 0.5, 0.74, 1.0];
const GAP: f32 = 3.0;

/// Four steps relative to the busiest day on screen; 0 is a day with nothing.
fn level(count: u32, max: u32) -> usize {
    if count == 0 || max == 0 {
        0
    } else {
        (count * 4).div_ceil(max) as usize
    }
}

#[derive(Clone, Copy)]
struct State {
    open: bool,
    year: i32,
}

fn state_id(id: &str) -> Id {
    Id::unique(("heatmap", id))
}

/// Is the year shown? It needs the whole width of the page then.
pub fn is_open(ctx: &egui::Context, id: &str) -> bool {
    ctx.data(|d| d.get_temp::<State>(state_id(id))).is_some_and(|s| s.open)
}

/// `noun`: the English noun of what is counted ("task"); `none`: what a day without any says.
#[allow(clippy::too_many_arguments)]
pub fn show(ui: &mut Ui, id: &str, title: &str, counts: &DayCounts, noun: &'static str, none: &str, color: Color32, loading: bool) {
    let p = c();
    let id = state_id(id);
    let now = today();
    let mut st = ui.data(|d| d.get_temp::<State>(id)).unwrap_or(State { open: false, year: now.year() });
    let count = |d: NaiveDate| counts.get(&d).copied().unwrap_or(0);

    let wide = ui.available_width();
    let cells = (wide - 40.0).clamp(60.0, 620.0);
    let cell = (cells - 29.0 * GAP) / 30.0;
    let head_tall = if st.open { 46.0 } else { 14.0 + 20.0 + 12.0 + cell + 14.0 };

    let year = st.open.then(|| year_days(st.year));
    let weeks = year.as_ref().map_or(53, |y| y.0);
    let year_wide = (wide - 40.0).clamp(60.0, 980.0);
    let small = (year_wide - (weeks - 1) as f32 * GAP) / weeks as f32;
    let year_tall = if st.open { 40.0 + 7.0 * small + 6.0 * GAP + 24.0 + 16.0 } else { 0.0 };

    let (area, _) = ui.allocate_exact_size(vec2(wide, head_tall + year_tall), Sense::hover());
    if !ui.is_rect_visible(area) {
        return;
    }
    let head = Rect::from_min_size(area.min, vec2(wide, head_tall));
    let r = ui.interact(head, id.with("head"), Sense::click());
    let paint = ui.painter();
    paint.add(p.shadow().as_shape(area, CornerRadius::same(16)));
    paint.rect(area, 16, p.surface, Stroke::new(1.0, p.line), StrokeKind::Inside);
    if r.hovered() {
        let corner = if st.open { CornerRadius { nw: 15, ne: 15, sw: 0, se: 0 } } else { CornerRadius::same(15) };
        paint.rect_filled(head.shrink(1.0), corner, fade(p.hover, 0.4));
    }
    focus_ring(ui, &r, head, 16);

    let y = head.top() + 24.0;
    let name = t(title).w(600.0).paint(ui, pos2(head.left() + 20.0, y), Align2::LEFT_CENTER, wide * 0.45);
    let days30: Vec<NaiveDate> = (0..30).rev().map(|i| now - Days::new(i)).collect();
    let total: u32 = days30.iter().map(|d| count(*d)).sum();
    let said = if loading { tr("Loading…").to_string() } else { trf("{count} in the last 30 days", &[("count", &plural(total as usize, noun))]) };
    t(said).size(12.0).muted().paint(ui, pos2(name.right() + 12.0, y), Align2::LEFT_CENTER, head.right() - 48.0 - name.right() - 12.0);
    let turn = motion::toggle(ui.ctx(), id.with("turn"), st.open, 0.2) * std::f32::consts::PI;
    icon_turned(ui.painter(), icons::CHEVRON_DOWN, Rect::from_center_size(pos2(head.right() - 27.0, y), Vec2::splat(15.0)), p.faint, turn);

    let pointer = ui.ctx().pointer_hover_pos();
    let mut over_cell = false;
    let mut draw = |ui: &Ui, at: Rect, d: NaiveDate, max: u32, dim: bool| {
        let n = count(d);
        let fill = mix(color, MIX[level(n, max)], p.raised);
        ui.painter().rect_filled(at, 3, if dim { fade(fill, 0.35) } else { fill });
        // Only the cell under the pointer needs an answer.
        if pointer.is_some_and(|q| at.expand(GAP / 2.0).contains(q)) {
            over_cell = true;
            let what = if n == 0 { none.to_string() } else { plural(n as usize, noun) };
            let named = format!("{}, {}", weekday(d.weekday().num_days_from_monday() as usize), month_day_year(d));
            ui.interact(at.expand(GAP / 2.0), id.with(("cell", d)), Sense::hover()).tip(format!("{what} · {}", with_num(&named, d)));
        }
    };

    if !st.open {
        let max = days30.iter().map(|d| count(*d)).max().unwrap_or(0);
        for (i, d) in days30.iter().enumerate() {
            let at = Rect::from_min_size(pos2(head.left() + 20.0 + i as f32 * (cell + GAP), head.top() + 46.0), Vec2::splat(cell));
            draw(ui, at, *d, max, false);
        }
    }
    if let Some((_, days)) = year {
        let max = days.iter().map(|(d, ..)| count(*d)).max().unwrap_or(0);
        let total: u32 = days.iter().map(|(d, ..)| count(*d)).sum();
        let first = counts.iter().filter(|(_, n)| **n > 0).map(|(d, _)| d.year()).min().unwrap_or(now.year()).min(now.year());

        let y = head.bottom() + 12.0;
        let step = |ui: &mut Ui, x: f32, name: &str, icon, on: bool, tip: &str| {
            let at = Rect::from_center_size(pos2(x, y), Vec2::splat(28.0));
            if on {
                icon_btn_at(ui, at, id.with(name), icon, 15.0, tip).clicked()
            } else {
                icon_at(ui.painter(), icon, at.shrink(6.5), fade(p.muted, 0.3));
                false
            }
        };
        let left = head.left() + 20.0;
        if step(ui, left + 14.0, "prev", icons::CHEVRON_LEFT, st.year > first, tr("Previous year")) {
            st.year -= 1;
        }
        if step(ui, left + 84.0, "next", icons::CHEVRON_RIGHT, st.year < now.year(), tr("Next year")) {
            st.year += 1;
        }
        let shown = days[0].0.year();
        t(shown.to_string()).w(500.0).paint(ui, pos2(left + 49.0, y), Align2::CENTER_CENTER, 60.0);
        t(trf("{count} in {year}", &[("count", &plural(total as usize, noun)), ("year", &shown)])).size(12.0).muted().paint(ui, pos2(left + 108.0, y), Align2::LEFT_CENTER, 300.0);
        // The scale: less to more.
        let mut x = t(tr("More")).size(11.0).faint().paint(ui, pos2(head.right() - 20.0, y), Align2::RIGHT_CENTER, 90.0).left() - 4.0;
        for m in MIX.iter().rev() {
            ui.painter().rect_filled(Rect::from_min_size(Pos2::new(x - 10.0, y - 5.0), Vec2::splat(10.0)), 3, mix(color, *m, p.raised));
            x -= 14.0;
        }
        t(tr("Less")).size(11.0).faint().paint(ui, pos2(x, y), Align2::RIGHT_CENTER, 90.0);

        let top = head.bottom() + 40.0;
        let foot = top + 7.0 * small + 6.0 * GAP + 6.0;
        for (d, week, row) in &days {
            let at = Rect::from_min_size(pos2(left + *week as f32 * (small + GAP), top + *row as f32 * (small + GAP)), Vec2::splat(small));
            draw(ui, at, *d, max, *d > now);
            if d.day() == 1 {
                t(month_short(d.month0() as usize)).size(11.0).faint().paint(ui, pos2(at.left(), foot), Align2::LEFT_TOP, 60.0);
            }
        }
    }

    if r.clicked() {
        st.open = !st.open;
    }
    if !over_cell {
        r.tip(if st.open { tr("Show the last 30 days") } else { tr("Show the whole year") });
    }
    ui.data_mut(|d| d.insert_temp(id, st));
}

/// The days of a year with their column (the week) and row (the day of the week), and how many
/// columns there are.
fn year_days(year: i32) -> (usize, Vec<(NaiveDate, usize, usize)>) {
    let first = NaiveDate::from_ymd_opt(year, 1, 1).unwrap_or_else(today);
    let skip = first.weekday().num_days_from_monday() as usize;
    let days: Vec<_> = first.iter_days().take_while(|d| d.year() == year).enumerate().map(|(i, d)| (d, (i + skip) / 7, (i + skip) % 7)).collect();
    (days.last().map_or(1, |d| d.1 + 1), days)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_year_starts_on_its_own_weekday() {
        let (weeks, days) = year_days(2027);
        // January 1st 2027 is a Friday.
        assert_eq!((days[0].1, days[0].2), (0, 4));
        assert_eq!((weeks, days.len()), (53, 365));
    }

    #[test]
    fn steps_follow_the_busiest_day() {
        assert_eq!([level(0, 9), level(1, 9), level(5, 9), level(9, 9), level(1, 1)], [0, 1, 3, 4, 4]);
    }
}

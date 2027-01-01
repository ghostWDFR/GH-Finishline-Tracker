//! What the pages about money share: their summary, the switch of anonymous mode, and small
//! parts of their windows.

use super::chart::{Month, Share};
use super::kit::{self, btn, field, t, Tip};
use super::meta;
use super::motion;
use super::store::{Res, Store};
use super::theme::{c, fade, mix};
use super::tr::{tr, trf};
use super::icons;
use egui::{pos2, vec2, Align2, Key, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};
use serde_json::Value;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

// ---------------------------------------------------------------- summaries

pub struct Sum {
    pub amount: f64,
    pub planned: f64,
    pub cur: String,
}

pub struct Cat {
    pub name: String,
    size: f64,
    parts: Vec<(f64, String)>,
}

pub struct SubRow {
    pub name: String,
    pub cur: String,
    pub category: String,
    pub spent: f64,
    pub planned: f64,
    pub payments: usize,
    pub first: String,
    pub last: String,
    pub estimated: bool,
}

/// Money of a period as the pages draw it.
pub struct Sheet {
    /// The combined total when rates allow it, otherwise the largest currency.
    pub main: Option<Sum>,
    /// Several currencies and no rate to add them up.
    pub apart: bool,
    currencies: Vec<(f64, String)>,
    pub missing: String,
    pub months: Vec<Month>,
    pub cats: Vec<Cat>,
    pub entries: usize,
    pub undated: String,
    pub subs: Vec<SubRow>,
    pub unknown: Vec<(String, String)>,
}

pub fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().to_string()
}

fn sum(v: &Value, key: &str) -> Sum {
    Sum { amount: v[key].as_f64().unwrap_or(0.0), planned: v["planned"].as_f64().unwrap_or(0.0), cur: text(v, "currency") }
}

pub fn array<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v[key].as_array().map(Vec::as_slice).unwrap_or(&[])
}

impl Sheet {
    /// `key`: the field of an amount ("amount", or "spent" for subscriptions).
    pub fn of(v: &Value, key: &str) -> Self {
        let sums = |v: &Value, list: &str| array(v, list).iter().map(|a| sum(a, key)).collect::<Vec<_>>();
        let total = |v: &Value| v["total"].is_object().then(|| sum(&v["total"], key));
        let all = sums(v, "by_currency");
        let apart = total(v).is_none() && all.len() > 1;
        let currencies = all.iter().map(|s| (s.amount, s.cur.clone())).collect();
        let whole = total(v).is_some();
        let main = total(v).or_else(|| all.into_iter().reduce(|a, b| if b.amount + b.planned > a.amount + a.planned { b } else { a }));
        let cur = main.as_ref().map(|m| m.cur.clone()).unwrap_or_default();
        let months = array(v, "by_month")
            .iter()
            .map(|m| {
                let s = if whole { total(m) } else { sums(m, "amounts").into_iter().find(|s| s.cur == cur) };
                Month { month: text(m, "month"), amount: s.as_ref().map_or(0.0, |s| s.amount), planned: s.as_ref().map_or(0.0, |s| s.planned) }
            })
            .collect();
        let mut cats: Vec<Cat> = array(v, "by_category")
            .iter()
            .map(|m| {
                let parts = total(m).map(|s| vec![s]).unwrap_or_else(|| sums(m, "amounts"));
                Cat { name: text(m, "category"), size: parts.iter().map(|s| s.amount).sum(), parts: parts.into_iter().map(|s| (s.amount, s.cur)).collect() }
            })
            .collect();
        cats.sort_by(|a, b| b.size.total_cmp(&a.size));
        Self {
            main,
            apart,
            currencies,
            missing: array(v, "missing_rates").iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "),
            months,
            cats,
            entries: v["entries"].as_u64().unwrap_or(0) as usize,
            undated: array(v, "undated").iter().filter_map(|u| u["title"].as_str()).collect::<Vec<_>>().join(", "),
            subs: array(v, "by_subscription")
                .iter()
                .map(|s| SubRow {
                    name: text(s, "name"),
                    cur: text(s, "currency"),
                    category: text(s, "category"),
                    spent: s["spent"].as_f64().unwrap_or(0.0),
                    planned: s["planned"].as_f64().unwrap_or(0.0),
                    payments: s["payments"].as_u64().unwrap_or(0) as usize,
                    first: text(s, "first"),
                    last: text(s, "last"),
                    estimated: s["start_estimated"] == true,
                })
                .collect(),
            unknown: array(v, "unknown_start").iter().map(|u| (text(u, "id"), text(u, "name"))).collect(),
        }
    }

    pub fn cur(&self) -> &str {
        self.main.as_ref().map_or("USD", |m| &m.cur)
    }

    /// "$20 + €15"
    pub fn sums(&self) -> String {
        joined(&self.currencies)
    }

    pub fn shares(&self) -> Vec<Share> {
        self.cats.iter().map(|c| Share { name: c.name.clone(), money: joined(&c.parts), size: c.size }).collect()
    }
}

fn joined(list: &[(f64, String)]) -> String {
    list.iter().map(|(v, cur)| meta::money(*v, cur)).collect::<Vec<_>>().join(" + ")
}

/// What is wrong with the period, or with reading it.
pub fn trouble<T>(range: bool, got: Option<&Res<T>>) -> Option<String> {
    if !range {
        return Some(tr("The first month is later than the last one. Swap them.").to_string());
    }
    got.and_then(|r| r.as_ref().err().cloned())
}

// ---------------------------------------------------------------- parts of the pages

/// A figure with its name above and a note below, at the right end of `rect`. Returns its left
/// edge, where the next one ends.
pub fn figure(ui: &Ui, rect: Rect, name: &str, value: kit::T, note: &str, hidden: bool) -> f32 {
    let (x, wide) = (rect.right(), rect.width());
    let a = t(name).size(12.0).muted().paint(ui, pos2(x, rect.top()), Align2::RIGHT_TOP, wide);
    let b = value.size(20.0).w(600.0).display().hide(hidden).paint(ui, pos2(x, rect.top() + 17.0), Align2::RIGHT_TOP, wide);
    let d = if note.is_empty() { a } else { t(note).size(12.0).faint().hide(hidden).paint(ui, pos2(x, rect.top() + 43.0), Align2::RIGHT_TOP, wide) };
    a.left().min(b.left()).min(d.left())
}

/// A button centred in the room there is, under what an empty page says.
pub fn centred(ui: &mut Ui, text: &str) -> bool {
    ui.vertical_centered(|ui| btn(text).primary().clicked(ui)).inner
}

/// The switch in the heading of a money page: is the page hidden in anonymous mode? To show it
/// has to be confirmed.
pub fn anon_switch(ui: &mut Ui, s: &mut Store, section: &'static str, name: &str) {
    let p = c();
    let marked = s.section_marked(section);
    let on = s.settings.anonymous_mode;
    let text = t(if marked { tr("Hidden in anonymous mode") } else { tr("Hide in anonymous mode") }).size(12.0).w(500.0);
    let (rect, r) = ui.allocate_exact_size(vec2(text.width(ui) + 42.0, 32.0), Sense::click());
    let k = motion::toggle(ui.ctx(), r.id.with("h"), r.hovered(), 0.12);
    let (fill, edge, ink) = if marked { (fade(p.violet, 0.12 + 0.06 * k), mix(p.violet, 0.45, p.line), p.violet) } else { (fade(p.hover, k), p.line, mix(p.text, k, p.muted)) };
    ui.painter().rect(rect, 8, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
    kit::focus_ring(ui, &r, rect, 8);
    kit::icon_at(ui.painter(), if marked { icons::EYE_OFF } else { icons::EYE }, Rect::from_center_size(pos2(rect.left() + 19.0, rect.center().y), Vec2::splat(14.0)), ink);
    text.color(ink).paint(ui, pos2(rect.left() + 31.0, rect.center().y), Align2::LEFT_CENTER, f32::INFINITY);
    let asked = r.id.with("ask");
    let r = r.tip(match (marked, on) {
        (true, true) => tr("Hidden now — anonymous mode is on"),
        (true, false) => tr("Will be hidden when anonymous mode is on"),
        _ => tr("Shown in anonymous mode"),
    });
    if r.clicked() {
        if marked {
            ui.data_mut(|d| d.insert_temp(asked, true));
        } else {
            s.set_anonymous(None, None, Some(section.to_string()), Some(true));
        }
    }
    if !ui.data(|d| d.get_temp::<bool>(asked).unwrap_or(false)) {
        return;
    }
    let mut answer = None;
    let open = kit::modal(ui.ctx(), "show-section", &trf("Show {label} in anonymous mode?", &[("label", &name)]), 520.0, |ui| {
        let what = if on {
            trf("Anonymous mode is on: every amount on the {label} page becomes readable on screen right away.", &[("label", &name)])
        } else {
            trf("The {label} page will stay readable when you switch anonymous mode on.", &[("label", &name)])
        };
        ui.add(t(format!("{what} {}", tr("Make sure you are not sharing or recording your screen."))).muted().wrap());
        kit::foot(ui, |ui| {
            if btn(trf("Show {label}", &[("label", &name)])).danger().clicked(ui) {
                answer = Some(true);
            }
            if btn(tr("Keep hidden")).primary().clicked(ui) {
                answer = Some(false);
            }
        });
    });
    if answer == Some(true) {
        s.set_anonymous(None, None, Some(section.to_string()), Some(false));
    }
    if answer.is_some() || !open {
        ui.data_mut(|d| d.remove::<bool>(asked));
    }
}

// ---------------------------------------------------------------- parts of the windows

/// The name of a field with a note at the right end of the line, and the field under it.
pub fn hinted<R>(ui: &mut Ui, name: &str, hint: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        let name = t(name).size(12.0).w(500.0).muted();
        let tall = name.galley(ui, f32::INFINITY).size().y;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), tall), Sense::hover());
        let used = name.paint(ui, rect.left_center(), Align2::LEFT_CENTER, rect.width());
        if !hint.is_empty() {
            t(hint).size(11.0).faint().paint(ui, rect.right_center(), Align2::RIGHT_CENTER, rect.right() - used.right() - 8.0);
        }
        add(ui)
    })
    .inner
}

/// Was Enter pressed in this field? It saves the window, as its main button does.
pub fn entered(ui: &Ui, r: &Response) -> bool {
    r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}

/// A field for a number: a comma is read as a point.
pub fn number_field(ui: &mut Ui, text: &mut String, hint: &str) -> Response {
    let r = field(text, hint).show(ui);
    if text.contains(',') {
        *text = text.replace(',', ".");
    }
    r
}

/// A field for the three letters of a currency.
pub fn code_field(ui: &mut Ui, text: &mut String, hint: &str) -> Response {
    let r = field(text, hint).show(ui);
    if r.changed() {
        *text = text.to_uppercase().chars().take(3).collect();
    }
    r
}

/// A number typed by hand; nothing when it is not one.
pub fn typed(text: &str) -> Option<f64> {
    text.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

pub fn plain(v: Option<f64>) -> String {
    v.map(|v| v.to_string()).unwrap_or_default()
}

/// The project a record belongs to, or none.
pub fn project_select(ui: &mut Ui, s: &Store, value: &str) -> Option<String> {
    let wide = ui.available_width();
    let mut options = vec![kit::opt("", tr("Not tied to a project"))];
    options.extend(s.snap().of("project").map(|p| kit::opt(&p.id, p.title()).hide(s.hidden(Some(&p.id)))));
    kit::select(ui, wide, value, &options)
}

/// How the saving of a window goes: it stays open until the file is written.
#[derive(Clone, Default)]
pub struct Saving(Arc<AtomicU8>);

impl Saving {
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
    /// It is saved: the window can go.
    pub fn done(&self) -> bool {
        self.0.load(Ordering::Relaxed) == 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn currencies_are_never_mixed() {
        let v = json!({
            "total": null, "missing_rates": ["EUR"],
            "by_currency": [{"currency": "EUR", "spent": 10.0, "planned": 0.0}, {"currency": "USD", "spent": 5.0, "planned": 20.0}],
            "by_month": [{"month": "2027-01", "total": null, "amounts": [{"currency": "EUR", "spent": 10.0, "planned": 0.0}, {"currency": "USD", "spent": 5.0, "planned": 20.0}]}],
            "by_category": [{"category": "A", "total": null, "amounts": [{"currency": "EUR", "spent": 10.0, "planned": 0.0}]}],
        });
        let s = Sheet::of(&v, "spent");
        assert!(s.apart);
        assert_eq!(s.cur(), "USD");
        assert_eq!((s.months[0].amount, s.months[0].planned), (5.0, 20.0));
        assert_eq!(s.missing, "EUR");
    }

    #[test]
    fn numbers_typed_by_hand() {
        assert_eq!(typed(" 12.5 "), Some(12.5));
        assert_eq!(typed("inf"), None);
        assert_eq!(typed(""), None);
        assert_eq!(plain(Some(20.0)), "20");
    }
}

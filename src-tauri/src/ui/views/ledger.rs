//! Income (money received) and expenses (one-off payments made): one page with different words.

use super::super::chart::{self, Period};
use super::super::date::date_field;
use super::super::icons::{self, Icon};
use super::super::kit::{self, btn, field, opt, t};
use super::super::meta::{self, text};
use super::super::money::{self, entered, Saving, Sheet};
use super::super::store::{fields, Fields, Load, Rec, Store};
use super::super::theme::c;
use super::super::tr::{plural_of, tr, trf};
use super::super::Memo;
use crate::commands;
use egui::{pos2, vec2, Align2, Color32, Id, Rect, Sense, Ui, UiBuilder, Vec2};
use serde_json::{json, Value};

/// What differs between the two pages.
struct Words {
    /// The name of the page in the settings of anonymous mode.
    section: &'static str,
    /// The field with the day of an entry, and the one with the other side.
    date: &'static str,
    party: &'static str,
    icon: Icon,
    palette: [Color32; 6],
    title: &'static str,
    subtitle: &'static str,
    add: &'static str,
    empty_title: &'static str,
    empty_body: &'static str,
    panel: &'static str,
    total: &'static str,
    nothing: &'static str,
    undated: &'static str,
    what: &'static str,
    what_hint: &'static str,
    party_name: &'static str,
    party_hint: &'static str,
    day: &'static str,
    category_hint: &'static str,
    project: &'static str,
    saved: &'static str,
    deleted: &'static str,
    amount_hint: &'static str,
}

fn words(kind: &str) -> Words {
    let p = c();
    if kind == "income" {
        Words {
            section: "income",
            date: "received",
            party: "payer",
            icon: icons::WALLET,
            palette: [p.ok, p.accent, p.p3, p.violet, p.orange, p.muted],
            title: tr("Income"),
            subtitle: tr("Salary and other money you received. Each entry is a Markdown file in Income/."),
            add: tr("Add income"),
            empty_title: tr("No income recorded"),
            empty_body: tr("Record each payment you receive — salary, client invoices, sales — with its amount and date."),
            panel: tr("Received"),
            total: tr("Received in this period"),
            nothing: tr("Nothing was received in this period."),
            undated: tr("Open the entry and set the day it was received."),
            what: tr("What it was"),
            what_hint: tr("Salary"),
            party_name: tr("Paid by"),
            party_hint: tr("Company or client"),
            day: tr("Received on"),
            category_hint: tr("Salary, Freelance…"),
            project: tr("Earned by project"),
            saved: tr("Income entry saved"),
            deleted: tr("Income entry deleted — moved to Archive/Deleted"),
            amount_hint: "1500",
        }
    } else {
        Words {
            section: "expenses",
            date: "paid",
            party: "payee",
            icon: icons::RECEIPT,
            palette: [p.orange, p.p1, p.violet, p.p3, p.accent, p.muted],
            title: tr("Expenses"),
            subtitle: tr("One-off purchases and bills. Each entry is a Markdown file in Expenses/. Payments that repeat belong in Subscriptions."),
            add: tr("Add expense"),
            empty_title: tr("No expenses recorded"),
            empty_body: tr("Record each one-off payment — hardware, a contractor's invoice, a store fee — with its amount and date."),
            panel: tr("Spent"),
            total: tr("Spent in this period"),
            nothing: tr("Nothing was spent in this period."),
            undated: tr("Open the entry and set the day it was paid."),
            what: tr("What it was"),
            what_hint: tr("Graphics tablet"),
            party_name: tr("Paid to"),
            party_hint: tr("Shop or contractor"),
            day: tr("Paid on"),
            category_hint: tr("Hardware, Services…"),
            project: tr("Spent on project"),
            saved: tr("Expense entry saved"),
            deleted: tr("Expense entry deleted — moved to Archive/Deleted"),
            amount_hint: "250",
        }
    }
}

/// Suggestions only: a category is free text.
fn categories(kind: &str) -> Vec<&'static str> {
    if kind == "income" {
        vec![tr("Salary"), tr("Freelance"), tr("Sales"), tr("Royalties"), tr("Refund"), tr("Gift"), tr("Other")]
    } else {
        vec![tr("Hardware"), tr("Software"), tr("Services"), tr("Contractors"), tr("Marketing"), tr("Fees"), tr("Taxes"), tr("Travel"), tr("Other")]
    }
}

fn months_with(kind: &str, n: usize) -> String {
    if kind == "income" {
        plural_of(n, "month with income", "months with income")
    } else {
        plural_of(n, "month with expenses", "months with expenses")
    }
}

fn day_of<'a>(r: &'a Rec, key: &str) -> &'a str {
    let v = text(r, key);
    v.get(..10).unwrap_or(v)
}

/// A line of the list: the name of a month, or an entry.
enum Line {
    Month(String),
    Entry(Rec),
}

const MONTH: f32 = 34.0;
const ENTRY: f32 = 54.0;

#[derive(Default)]
struct Lines {
    list: Vec<Line>,
    /// Where each line starts, and where the last one ends.
    at: Vec<f32>,
    entries: usize,
}

/// Entries of a period under the names of their months, the newest first; undated ones are last.
fn lines(mut entries: Vec<Rec>, key: &str, range: Option<&(String, String)>) -> Lines {
    entries.retain(|r| {
        let d = day_of(r, key);
        d.is_empty() || range.is_none_or(|(from, to)| d >= from.as_str() && d <= to.as_str())
    });
    entries.sort_by(|a, b| day_of(b, key).cmp(day_of(a, key)).then(b.mtime.cmp(&a.mtime)));
    let mut out = Lines { entries: entries.len(), at: vec![0.0], ..Default::default() };
    let (mut y, mut last) = (0.0, None);
    for r in entries {
        let d = day_of(&r, key);
        let month = d.get(..7).unwrap_or(d).to_string();
        if last.as_ref() != Some(&month) {
            last = Some(month.clone());
            out.list.push(Line::Month(month));
            y += MONTH;
            out.at.push(y);
        }
        out.list.push(Line::Entry(r));
        y += ENTRY;
        out.at.push(y);
    }
    out
}

#[derive(Default)]
pub struct Ledger {
    period: Period,
    earliest: Memo<String>,
    sheet: Load<Sheet>,
    lines: Memo<Lines>,
    form: Option<Form>,
}

impl Ledger {
    /// `kind`: "income" or "expense".
    pub fn show(&mut self, ui: &mut Ui, s: &mut Store, kind: &'static str) {
        let w = words(kind);
        let snap = s.snap();
        let today = meta::today();
        let hidden = s.section_hidden(w.section);
        let none = snap.of(kind).next().is_none();
        let earliest = self.earliest.get((snap.rev, today), || {
            let first = snap.of(kind).map(|r| day_of(r, w.date)).filter(|d| meta::day(d).is_some()).min();
            first.map(|d| d[..7].to_string()).unwrap_or_else(|| today.format("%Y-01").to_string())
        });
        self.period.follow(&earliest);
        let range = self.period.range();
        let mut trouble = None;
        if !none {
            let got = range.clone().and_then(|(from, to)| {
                let key = format!("{}|{today}|{from}|{to}", snap.rev);
                self.sheet.get(s, &key, move |core| {
                    let v = if kind == "income" { commands::income_summary(core, from, to) } else { commands::expense_summary(core, from, to) }?;
                    Ok(Sheet::of(&v, "amount"))
                })
            });
            trouble = money::trouble(range.is_some(), got);
        }
        let shown = self.lines.get((snap.rev, &range), || lines(snap.list(kind), w.date, range.as_ref()));

        let mut open = None;
        let (period, sheet) = (&mut self.period, self.sheet.ok());
        let cell = std::cell::RefCell::new(s);
        let adding = std::cell::Cell::new(false);
        kit::page(
            ui,
            w.title,
            w.subtitle,
            |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if btn(w.add).primary().icon(icons::PLUS).clicked(ui) {
                    adding.set(true);
                }
                money::anon_switch(ui, &mut cell.borrow_mut(), w.section, w.title);
            },
            |ui| {
                if none {
                    kit::empty(ui, Some(w.icon), w.empty_title, w.empty_body);
                    if money::centred(ui, tr("Add your first entry")) {
                        adding.set(true);
                    }
                    return;
                }
                ui.spacing_mut().item_spacing.y = 0.0;
                let period = std::cell::RefCell::new(period);
                kit::panel_named(
                    ui,
                    w.panel,
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        period.borrow_mut().presets(ui);
                        chart::style_switch(ui, &mut cell.borrow_mut());
                    },
                    |ui| summary(ui, &cell.borrow(), kind, &w, &mut period.borrow_mut(), sheet, trouble.as_deref(), hidden),
                );
                ui.add_space(20.0);
                kit::panel(ui, 0.0, |ui| {
                    egui::Frame::new().inner_margin(egui::Margin { left: 20, right: 20, top: 16, bottom: 0 }).show(ui, |ui| {
                        let count = trf("{count} in this period", &[("count", &plural_of(shown.entries, "entry", "entries"))]);
                        kit::row_ends(ui, 24.0, |ui| drop(ui.add(t(tr("Entries")).w(600.0))), |ui| drop(ui.add(t(count).size(12.0).faint())));
                    });
                    if shown.entries == 0 {
                        egui::Frame::new().inner_margin(20).show(ui, |ui| ui.add(t(w.nothing).muted()));
                    }
                    if let Some(r) = list(ui, &cell.borrow(), &shown, &w, hidden) {
                        open = Some(r);
                    }
                    ui.add_space(8.0);
                });
            },
        );
        let s = cell.into_inner();
        if adding.get() {
            self.form = Some(Form::new(s, kind, &w, None));
        } else if open.is_some() {
            self.form = Some(Form::new(s, kind, &w, open));
        }
        if let Some(mut f) = self.form.take() {
            if f.show(ui.ctx(), s, kind, &w) {
                self.form = Some(f);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn summary(ui: &mut Ui, s: &Store, kind: &str, w: &Words, period: &mut Period, sheet: Option<&Sheet>, trouble: Option<&str>, hidden: bool) {
    ui.add_space(14.0);
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 60.0), Sense::hover());
    let mut left = ui.new_child(UiBuilder::new().id_salt("fields").max_rect(area.translate(vec2(0.0, 2.0))));
    period.fields(&mut left);
    let room = Rect::from_min_max(pos2(left.min_rect().right() + 16.0, area.top()), area.max);
    let main = sheet.and_then(|d| d.main.as_ref());
    let sum = main.map_or("—".to_string(), |m| meta::money(m.amount, &m.cur));
    let x = money::figure(ui, room, w.total, t(sum), &plural_of(sheet.map_or(0, |d| d.entries), "entry", "entries"), hidden);
    let count = sheet.map_or(0, |d| d.months.len());
    let with = sheet.map_or(0, |d| d.months.iter().filter(|m| m.amount > 0.0).count());
    let average = main.filter(|_| count > 0).map_or("—".to_string(), |m| meta::money(m.amount / count as f64, &m.cur));
    let note = trf("{n} of {count}", &[("n", &with), ("count", &months_with(kind, count))]);
    money::figure(ui, room.with_max_x(x - 32.0), tr("Average per month"), t(average).muted(), &note, hidden);

    if let Some(e) = trouble {
        ui.add_space(14.0);
        ui.add(t(e).color(c().p1).wrap());
    }
    let Some(d) = sheet else {
        ui.add_space(16.0 + 148.0);
        return;
    };
    if d.apart {
        ui.add_space(14.0);
        let text = trf(
            "{sums} — add an exchange rate for {rates} (Subscriptions → Exchange rates) to see one total. The chart shows {currency} only.",
            &[("sums", &d.sums()), ("rates", &d.missing), ("currency", &d.cur())],
        );
        ui.add(t(text).size(12.0).color(c().orange).wrap().hide(hidden));
    }
    ui.add_space(16.0);
    chart::months(ui, s, &d.months, d.cur(), w.palette[0], hidden);
    if d.cats.len() > 1 {
        ui.add_space(16.0);
        ui.add(t(tr("By category")).size(12.0).w(500.0).muted());
        ui.add_space(6.0);
        chart::shares(ui, Id::unique(("shares", w.section)), &d.shares(), &w.palette, 6.0, hidden);
    }
    if !d.undated.is_empty() {
        ui.add_space(14.0);
        let text = format!("{} {}", trf("Not counted — no date: {titles}.", &[("titles", &d.undated)]), w.undated);
        ui.add(t(text).size(12.0).color(c().orange).wrap().hide(hidden));
    }
}

/// The entries; only the lines on screen are drawn. Returns the one that was clicked.
fn list(ui: &mut Ui, s: &Store, l: &Lines, w: &Words, hidden: bool) -> Option<Rec> {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), *l.at.last().unwrap_or(&0.0)), Sense::hover());
    let area = area.shrink2(vec2(8.0, 0.0));
    let clip = ui.clip_rect();
    let from = l.at.partition_point(|y| area.top() + y < clip.top()).saturating_sub(1);
    let mut open = None;
    for (i, line) in l.list.iter().enumerate().skip(from) {
        let top = area.top() + l.at[i];
        if top > clip.bottom() {
            break;
        }
        match line {
            Line::Month(m) => {
                let name = if m.is_empty() { tr("No date").to_string() } else { chart::month_long(m) };
                t(name).size(12.0).w(500.0).faint().paint(ui, pos2(area.left() + 12.0, top + 21.0), Align2::LEFT_CENTER, area.width() - 24.0);
            }
            Line::Entry(r) => {
                let rect = Rect::from_min_size(pos2(area.left(), top), vec2(area.width(), ENTRY));
                let resp = ui.interact(rect, ui.scope_id().with(("entry", &r.id)), Sense::click());
                if resp.hovered() {
                    ui.painter().rect_filled(rect, 8, c().hover);
                }
                kit::focus_ring(ui, &resp, rect.shrink(2.0), 8);
                s.outline(ui, &r.id, rect, 8);
                let row = rect.shrink2(vec2(12.0, 0.0));
                let d = day_of(r, w.date);
                let day = if d.is_empty() { "—".to_string() } else { meta::short_date(d) };
                t(day).size(12.0).muted().hide(hidden).paint(ui, row.left_center(), Align2::LEFT_CENTER, 168.0);
                let sum = meta::num(r, "amount").map_or("—".to_string(), |v| meta::money(v, meta::or(text(r, "currency"), "USD")));
                let right = t(sum).hide(hidden).paint(ui, row.right_center(), Align2::RIGHT_CENTER, 180.0).left();
                let x = row.left() + 184.0;
                let wide = right - 16.0 - x;
                t(r.title()).w(500.0).hide(hidden).paint(ui, pos2(x, row.center().y - 9.0), Align2::LEFT_CENTER, wide);
                let note = [text(r, "category"), text(r, w.party)].into_iter().filter(|v| !v.is_empty()).collect::<Vec<_>>().join(" · ");
                t(if note.is_empty() { "—" } else { &note }).size(12.0).muted().hide(hidden).paint(ui, pos2(x, row.center().y + 10.0), Align2::LEFT_CENTER, wide);
                if resp.clicked() {
                    open = Some(r.clone());
                }
            }
        }
    }
    open
}

// ---------------------------------------------------------------- the window of an entry

struct Form {
    rec: Option<Rec>,
    title: String,
    amount: String,
    currency: String,
    day: String,
    category: String,
    party: String,
    project: String,
    base: String,
    ask: bool,
    saving: Saving,
}

impl Form {
    fn new(s: &Store, kind: &str, w: &Words, rec: Option<Rec>) -> Self {
        let snap = s.snap();
        let base = snap.config.get("base_currency").and_then(Value::as_str).unwrap_or("USD").to_string();
        let get = |key: &str| rec.as_ref().map(|r| text(r, key).to_string()).unwrap_or_default();
        // A new entry starts with the currency of the latest one: it rarely changes.
        let last = || snap.of(kind).max_by(|a, b| day_of(a, w.date).cmp(day_of(b, w.date))).map(|r| text(r, "currency").to_string()).unwrap_or_default();
        let mut currency = get("currency");
        for other in [last(), base.clone()] {
            if currency.is_empty() {
                currency = other;
            }
        }
        Self {
            title: get("title"),
            amount: money::plain(rec.as_ref().and_then(|r| meta::num(r, "amount"))),
            currency,
            day: rec.as_ref().map_or_else(|| meta::iso(meta::today()), |r| day_of(r, w.date).to_string()),
            category: get("category"),
            party: get(w.party),
            project: rec.as_ref().and_then(|r| r.project.clone()).unwrap_or_default(),
            base,
            ask: false,
            saving: Saving::default(),
            rec,
        }
    }

    fn amount(&self) -> Option<f64> {
        money::typed(&self.amount).filter(|v| *v >= 0.0)
    }

    fn valid(&self) -> bool {
        !self.title.trim().is_empty() && self.amount().is_some() && !self.day.is_empty()
    }

    fn fields(&self, w: &Words) -> Fields {
        let some = |v: &str| if v.trim().is_empty() { Value::Null } else { json!(v.trim()) };
        fields([
            ("title", json!(self.title.trim())),
            ("amount", json!(self.amount())),
            ("currency", json!(meta::or(self.currency.trim(), &self.base).to_uppercase())),
            (w.date, json!(self.day)),
            ("category", some(&self.category)),
            (w.party, some(&self.party)),
            ("project", some(&self.project)),
        ])
    }

    fn save(&self, s: &mut Store, kind: &str, w: &Words) {
        let saving = self.saving.start();
        match &self.rec {
            None => s.create(kind, self.fields(w), None, move |s, r| {
                if let Some(r) = &r {
                    s.ok(trf("Added {title}", &[("title", &r.title())]));
                }
                saving.end(r.is_some());
            }),
            Some(r) => {
                let saved = w.saved;
                s.patch_then(&r.id, self.fields(w), None, move |s, r| {
                    if r.is_some() {
                        s.ok(saved);
                    }
                    saving.end(r.is_some());
                })
            }
        }
    }

    /// The same payment once more, dated today: for a salary and other entries that repeat.
    fn again(&self, s: &mut Store, kind: &str, w: &Words) {
        let saving = self.saving.start();
        let today = meta::iso(meta::today());
        let mut f = self.fields(w);
        f.insert(w.date.into(), json!(today));
        s.create(kind, f, None, move |s, r| {
            if let Some(r) = &r {
                s.ok(trf("Added {title} for {date}", &[("title", &r.title()), ("date", &meta::short_date(&today))]));
            }
            saving.end(r.is_some());
        });
    }

    fn remove(&self, s: &mut Store, w: &Words) {
        let Some(r) = &self.rec else { return };
        let (saving, deleted) = (self.saving.start(), w.deleted);
        s.delete(&r.id, move |s, ok| {
            if ok {
                s.ok(deleted);
            }
            saving.end(ok);
        });
    }

    /// Returns false when it is closed.
    fn show(&mut self, ctx: &egui::Context, s: &mut Store, kind: &str, w: &Words) -> bool {
        if self.saving.done() {
            return false;
        }
        let busy = self.saving.busy();
        let title = if self.rec.is_none() { w.add.to_string() } else { trf("Edit {title}", &[("title", &self.title)]) };
        let (mut save, mut again, mut close) = (false, false, false);
        let open = kit::modal(ctx, "entry", &title, 640.0, |ui| {
            kit::cols(ui, 2, 12.0, |ui, i| {
                if i == 0 {
                    let r = kit::labeled(ui, w.what, |ui| field(&mut self.title, w.what_hint).show(ui));
                    kit::focus_once(ui, &r);
                    save |= entered(ui, &r);
                } else {
                    let r = money::hinted(ui, w.party_name, tr("optional"), |ui| field(&mut self.party, w.party_hint).show(ui));
                    save |= entered(ui, &r);
                }
            });
            let side = (ui.available_width() - 124.0) / 2.0;
            kit::cols_of(ui, &[side, 100.0, side], 12.0, |ui, i| match i {
                0 => {
                    let r = kit::labeled(ui, tr("Amount"), |ui| money::number_field(ui, &mut self.amount, w.amount_hint));
                    save |= entered(ui, &r);
                }
                1 => {
                    let r = kit::labeled(ui, tr("Currency"), |ui| money::code_field(ui, &mut self.currency, ""));
                    save |= entered(ui, &r);
                }
                _ => {
                    if let Some(v) = kit::labeled(ui, w.day, |ui| date_field(&self.day).width(ui.available_width()).show(ui)) {
                        self.day = v;
                    }
                }
            });
            kit::cols(ui, 2, 12.0, |ui, i| {
                if i == 0 {
                    let r = money::hinted(ui, tr("Category"), tr("optional"), |ui| suggested(ui, &mut self.category, w.category_hint, &categories(kind)));
                    save |= entered(ui, &r);
                } else {
                    let picked = money::hinted(ui, w.project, tr("optional"), |ui| money::project_select(ui, s, &self.project));
                    if let Some(v) = picked {
                        self.project = v;
                    }
                }
            });
            if !self.amount.is_empty() && self.amount().is_none() {
                ui.add(t(tr("The amount must be a number, 0 or more.")).size(12.0).color(c().p1));
            }
            let valid = self.valid() && !busy;
            let has = self.rec.is_some();
            let mut ask = false;
            kit::row_ends(
                ui,
                34.0,
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if has {
                        ask = btn(tr("Delete")).danger().icon(icons::TRASH_2).enabled(!busy).clicked(ui);
                        again = btn(tr("Add again today")).ghost().icon(icons::COPY_PLUS).enabled(valid).tip(tr("Create the same entry dated today")).clicked(ui);
                    }
                },
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    save |= btn(if has { tr("Save changes") } else { w.add }).primary().enabled(self.valid()).busy(busy).clicked(ui);
                    close = btn(tr("Cancel")).ghost().clicked(ui);
                },
            );
            self.ask |= ask;
            save &= valid;
            again &= valid;
        });
        if save {
            self.save(s, kind, w);
        } else if again {
            self.again(s, kind, w);
        }
        if self.ask {
            let mut answer = None;
            let open = kit::modal(ctx, "entry-delete", tr("Delete this entry?"), 520.0, |ui| {
                kit::rich(ui, "{title} moves to {folder}, so you can restore it from there.", t("").muted(), &[("title", t(&self.title)), ("folder", t("Archive/Deleted/").mono())]);
                kit::foot(ui, |ui| {
                    if btn(tr("Delete entry")).danger().clicked(ui) || kit::space(ui) {
                        answer = Some(true);
                    }
                    if btn(tr("Keep entry")).ghost().clicked(ui) {
                        answer = Some(false);
                    }
                    kit::space_hint(ui, true);
                });
            });
            if answer == Some(true) {
                self.remove(s, w);
            }
            self.ask = open && answer.is_none();
            return true;
        }
        open && !close
    }
}

/// A field of free text with a list of suggestions at its right end.
fn suggested(ui: &mut Ui, value: &mut String, hint: &str, list: &[&'static str]) -> egui::Response {
    let r = field(value, hint).show(ui);
    let at = Rect::from_center_size(pos2(r.rect.right() - 17.0, r.rect.center().y), Vec2::splat(24.0));
    ui.painter().rect_filled(at, 4, c().bg);
    let mut b = kit::icon_btn_at(ui, at, r.id.with("list"), icons::CHEVRON_DOWN, 14.0, "");
    (b.rect, b.interact_rect) = (r.rect, r.rect);
    let options: Vec<_> = list.iter().map(|v| opt(*v, *v)).collect();
    if let Some(v) = kit::pick(&b, value, &options) {
        *value = v;
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::Record;
    use std::sync::Arc;

    fn entry(id: &str, day: &str) -> Rec {
        let mut r = Record {
            id: id.into(),
            kind: "income".into(),
            path: String::new(),
            fm: Default::default(),
            body: String::new(),
            hash: String::new(),
            mtime: 0,
            project: None,
            computed: Default::default(),
            issues: Vec::new(),
        };
        if !day.is_empty() {
            r.fm.insert("received".into(), json!(day));
        }
        Arc::new(r)
    }

    #[test]
    fn entries_stand_under_their_months() {
        let list = vec![entry("a", "2026-11-02"), entry("b", ""), entry("c", "2026-12-30"), entry("d", "2026-12-01"), entry("e", "2020-01-01")];
        let l = lines(list, "received", Some(&("2026-11-01".into(), "2026-12-31".into())));
        let names: Vec<String> = l
            .list
            .iter()
            .map(|l| match l {
                Line::Month(m) => format!("[{m}]"),
                Line::Entry(r) => r.id.clone(),
            })
            .collect();
        assert_eq!(names, ["[2026-12]", "c", "d", "[2026-11]", "a", "[]", "b"]);
        assert_eq!(l.at.len(), l.list.len() + 1);
        assert_eq!(*l.at.last().unwrap(), 3.0 * MONTH + 4.0 * ENTRY);
    }
}

//! Recurring payments: what they cost a month, what was paid in a period, what comes next.

use super::super::chart::{self, Period, Share};
use super::super::date::date_field;
use super::super::icons;
use super::super::kit::{self, btn, field, h, icon_btn, opt, t};
use super::super::meta::{self, text};
use super::super::money::{self, array, entered, Saving, Sheet};
use super::super::store::{fields, Fields, Load, Rec, Store};
use super::super::theme::c;
use super::super::tr::{plural, tr, trf};
use super::super::Memo;
use crate::commands;
use crate::workspace::Record;
use egui::{pos2, vec2, Align, Align2, Color32, Frame, Id, Layout, Margin, Rect, Sense, Stroke, Ui, UiBuilder};
use serde_json::{json, Map, Value};
use std::cell::{Cell, RefCell};

const ROW: f32 = 58.0;
/// Between the boxes of the page.
const GAP: f32 = 20.0;

fn palette() -> [Color32; 7] {
    let p = c();
    [p.accent, p.p3, p.ok, p.violet, p.orange, p.p1, p.muted]
}

/// What all subscriptions cost, as the page draws it.
struct Costs {
    /// Per month, per year, and their currency.
    main: Option<(f64, f64, String)>,
    base: String,
    active: u64,
    missing: String,
    /// Category, cost per month and its currency: categories of several currencies have a line for
    /// each.
    categories: Vec<(String, f64, String)>,
    upcoming: Vec<Next>,
}

struct Next {
    id: String,
    name: String,
    date: String,
    days: i64,
    price: f64,
    cur: String,
}

fn costs(v: &Value) -> Costs {
    let n = |v: &Value, key: &str| v[key].as_f64().unwrap_or(0.0);
    let total = &v["total"];
    let first = if total.is_object() { Some(total) } else { array(v, "by_currency").first() };
    let mut categories: Vec<_> = array(v, "by_category").iter().flat_map(|k| array(k, "amounts").iter().map(move |a| (money::text(k, "category"), n(a, "monthly"), money::text(a, "currency")))).collect();
    categories.sort_by(|a, b| b.1.total_cmp(&a.1));
    Costs {
        main: first.map(|m| (n(m, "monthly"), n(m, "yearly"), money::text(m, "currency"))),
        base: total["currency"].as_str().or(v["base_currency"].as_str()).unwrap_or("USD").to_string(),
        active: v["active_count"].as_u64().unwrap_or(0),
        missing: array(v, "missing_rates").iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "),
        categories,
        upcoming: array(v, "upcoming")
            .iter()
            .map(|u| Next { id: money::text(u, "id"), name: money::text(u, "name"), date: money::text(u, "date"), days: u["days"].as_i64().unwrap_or(0), price: n(u, "price"), cur: money::text(u, "currency") })
            .collect(),
    }
}

fn status(r: &Record) -> &str {
    meta::or(text(r, "status"), "active")
}

fn currency(r: &Record) -> &str {
    meta::or(text(r, "currency"), "USD")
}

fn computed<'a>(r: &'a Record, key: &str) -> &'a str {
    r.computed.get(key).and_then(Value::as_str).unwrap_or("")
}

fn computed_num(r: &Record, key: &str) -> Option<f64> {
    r.computed.get(key).and_then(Value::as_f64)
}

fn yes(r: &Record, key: &str) -> bool {
    r.computed.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn day10<'a>(r: &'a Record, key: &str) -> &'a str {
    let v = text(r, key);
    v.get(..10).unwrap_or(v)
}

/// Is a subscription used by a project that anonymous mode hides?
fn sub_hidden(s: &Store, r: &Record) -> bool {
    meta::list(r, "projects").iter().any(|p| s.hidden(Some(p)))
}

/// "since Mar 2025 · $240 paid": when it ran and what it has cost so far.
fn lifetime(r: &Record) -> String {
    let start = computed(r, "started");
    if start.is_empty() {
        return tr("start date unknown").to_string();
    }
    let (date, end) = (meta::short_date(start), day10(r, "cancelled_on"));
    let span = if meta::day(end).is_some_and(|d| d <= meta::today()) {
        format!("{date} – {}", meta::short_date(end))
    } else if yes(r, "start_estimated") {
        trf("since about {date}", &[("date", &date)])
    } else {
        trf("since {date}", &[("date", &date)])
    };
    match computed_num(r, "paid_total").filter(|v| *v != 0.0) {
        Some(paid) => trf("{span} · {money} paid", &[("span", &span), ("money", &meta::money(paid, currency(r)))]),
        None => span,
    }
}

#[derive(Default)]
pub struct Subscriptions {
    all: bool,
    period: Period,
    earliest: Memo<String>,
    shown: Memo<Vec<Rec>>,
    costs: Load<Costs>,
    sheet: Load<Sheet>,
    form: Option<Form>,
    rates: Option<Rates>,
}

enum Open {
    New,
    Edit(Rec),
    Rates,
}

impl Subscriptions {
    pub fn show(&mut self, ui: &mut Ui, s: &mut Store) {
        let snap = s.snap();
        let today = meta::today();
        let none = snap.of("subscription").next().is_none();
        let hidden = s.section_hidden("subscriptions");
        let earliest = self.earliest.get((snap.rev, today), || {
            let first = snap.of("subscription").map(|r| computed(r, "started")).filter(|d| meta::day(d).is_some()).min();
            first.map(|d| d[..7].to_string()).unwrap_or_else(|| today.format("%Y-01").to_string())
        });
        self.period.follow(&earliest);
        let range = self.period.range();
        let mut trouble = None;
        if !none {
            self.costs.get(s, &format!("{}|{today}", snap.rev), |core| commands::subscription_summary(core).map(|v| costs(&v)));
            let got = range.clone().and_then(|(from, to)| {
                let key = format!("{}|{today}|{from}|{to}", snap.rev);
                self.sheet.get(s, &key, move |core| commands::subscription_spending(core, from, to).map(|v| Sheet::of(&v, "spent")))
            });
            trouble = money::trouble(range.is_some(), got);
        }
        let all = self.all;
        let shown = self.shown.get((snap.rev, all), || {
            let mut list: Vec<Rec> = snap.of("subscription").filter(|r| all || status(r) == "active").cloned().collect();
            list.sort_by_key(|r| r.computed.get("days_until").and_then(Value::as_i64).unwrap_or(9999));
            list
        });

        let open: Cell<Option<Open>> = Cell::new(None);
        let store = RefCell::new(s);
        let period = RefCell::new(&mut self.period);
        let (costs, sheet, all) = (self.costs.ok(), self.sheet.ok(), &mut self.all);
        kit::page(
            ui,
            tr("Subscriptions"),
            tr("Recurring tools and services. Costs in different currencies are only combined with your own exchange rates."),
            |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if btn(tr("Add subscription")).primary().icon(icons::PLUS).clicked(ui) {
                    open.set(Some(Open::New));
                }
                if btn(tr("Exchange rates")).clicked(ui) {
                    open.set(Some(Open::Rates));
                }
                money::anon_switch(ui, &mut store.borrow_mut(), "subscriptions", tr("Subscriptions"));
            },
            |ui| {
                if none {
                    kit::empty(ui, Some(icons::CREDIT_CARD), tr("No subscriptions tracked"), tr("Each subscription is a Markdown file in Subscriptions/. Track price, billing period and next payment date."));
                    if money::centred(ui, tr("Add your first subscription")) {
                        open.set(Some(Open::New));
                    }
                    return;
                }
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut left = |ui: &mut Ui| {
                    figures(ui, costs, hidden);
                    ui.add_space(GAP);
                    kit::panel_named(
                        ui,
                        tr("Spending"),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            period.borrow_mut().presets(ui);
                            chart::style_switch(ui, &mut store.borrow_mut());
                        },
                        |ui| spending(ui, &mut store.borrow_mut(), &mut period.borrow_mut(), sheet, trouble.as_deref(), hidden),
                    );
                    ui.add_space(GAP);
                    kit::panel(ui, 0.0, |ui| {
                        Frame::new().inner_margin(Margin { left: 20, right: 20, top: 16, bottom: 8 }).show(ui, |ui| {
                            kit::row_ends(ui, 30.0, |ui| drop(ui.add(t(tr("All subscriptions")).w(600.0))), |ui| {
                                if let Some(v) = kit::segmented(ui, "filter", *all, &[(false, tr("Active##several").to_string(), None), (true, tr("All").to_string(), None)], true) {
                                    *all = v;
                                }
                            });
                        });
                        kit::rows(ui, shown.len(), ROW, |ui, i, rect| {
                            if row(ui, &store.borrow(), &shown[i], rect, hidden) {
                                open.set(Some(Open::Edit(shown[i].clone())));
                            }
                        });
                        ui.add_space(8.0);
                    });
                };
                let right = |ui: &mut Ui| {
                    if let Some(k) = costs {
                        by_category(ui, k, hidden);
                        if !k.upcoming.is_empty() {
                            ui.add_space(GAP);
                            upcoming(ui, &store.borrow(), k, hidden);
                        }
                    }
                };
                if ui.ctx().content_rect().width() <= 1200.0 {
                    left(ui);
                    ui.add_space(GAP);
                    right(ui);
                } else {
                    let wide = ui.available_width();
                    kit::cols_of(ui, &[wide - 360.0, 340.0], GAP, |ui, i| if i == 0 { left(ui) } else { right(ui) });
                }
            },
        );
        let s = store.into_inner();
        match open.into_inner() {
            Some(Open::New) => self.form = Some(Form::new(None)),
            Some(Open::Edit(r)) => self.form = Some(Form::new(Some(r))),
            Some(Open::Rates) => self.rates = Some(Rates::new(&snap.config)),
            None => {}
        }
        if let Some(mut f) = self.form.take() {
            if f.show(ui.ctx(), s) {
                self.form = Some(f);
            }
        }
        if let Some(mut r) = self.rates.take() {
            if r.show(ui.ctx(), s) {
                self.rates = Some(r);
            }
        }
    }
}

// ---------------------------------------------------------------- the page

fn figures(ui: &mut Ui, k: Option<&Costs>, hidden: bool) {
    let main = k.and_then(|k| k.main.as_ref());
    let sum = |v: Option<f64>| v.map_or("—".to_string(), |v| meta::money(v, main.map_or("USD", |m| &m.2)));
    let missing = k.map_or("", |k| &k.missing);
    let note = if missing.is_empty() { trf("Totals in {base}", &[("base", &k.map_or("USD", |k| &k.base))]) } else { trf("No rate for {rates}", &[("rates", &missing)]) };
    let list = [
        (tr("Per month"), sum(main.map(|m| m.0)), String::new()),
        (tr("Per year"), sum(main.map(|m| m.1)), String::new()),
        (tr("Active##several"), k.map_or(0, |k| k.active).to_string(), note),
    ];
    kit::grid_of(ui, 3, 3, 92.0, 16.0, &mut |ui, i| {
        let rect = ui.max_rect();
        ui.painter().add(c().shadow().as_shape(rect, 16));
        ui.painter().rect(rect, 16, c().surface, Stroke::new(1.0, c().line), egui::StrokeKind::Inside);
        let (name, value, note) = &list[i];
        let (x, wide) = (rect.left() + 20.0, rect.width() - 40.0);
        t(*name).size(12.0).muted().paint(ui, pos2(x, rect.top() + 15.0), Align2::LEFT_TOP, wide);
        h(value, 20.0).hide(hidden).paint(ui, pos2(x, rect.top() + 33.0), Align2::LEFT_TOP, wide);
        t(note).size(12.0).color(if missing.is_empty() { c().faint } else { c().orange }).hide(hidden).paint(ui, pos2(x, rect.top() + 61.0), Align2::LEFT_TOP, wide);
    });
}

fn row(ui: &mut Ui, s: &Store, r: &Rec, rect: Rect, hidden: bool) -> bool {
    let rect = rect.shrink2(vec2(8.0, 0.0));
    let resp = ui.interact(rect, ui.scope_id().with(("sub", &r.id)), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 8, c().hover);
    }
    kit::focus_ring(ui, &resp, rect.shrink(2.0), 8);
    s.outline(ui, &r.id, rect, 8);
    let st = status(r);
    let hide = hidden || sub_hidden(s, r);
    if st != "active" {
        ui.multiply_opacity(0.55);
    }
    let inner = rect.shrink2(vec2(12.0, 0.0));
    let (y, up, down) = (inner.center().y, inner.center().y - 9.0, inner.center().y + 10.0);
    // From the right: the next payment, the cost of a month, the price.
    let (due_right, due_wide) = (inner.right(), 164.0);
    let month_right = due_right - due_wide - 12.0;
    let price_right = month_right - 112.0;
    let wide = price_right - 104.0 - inner.left();
    t(r.title()).w(500.0).hide(hide).paint(ui, pos2(inner.left(), up), Align2::LEFT_CENTER, wide);
    let life = lifetime(r);
    let note = [text(r, "provider"), text(r, "category"), &life].into_iter().filter(|v| !v.is_empty()).collect::<Vec<_>>().join(" · ");
    t(note).size(12.0).muted().hide(hide).paint(ui, pos2(inner.left(), down), Align2::LEFT_CENTER, wide);
    let price = meta::num(r, "price").map_or("—".to_string(), |v| meta::money(v, currency(r)));
    t(price).hide(hide).paint(ui, pos2(price_right, up), Align2::RIGHT_CENTER, 96.0);
    t(meta::billing_label(meta::or(text(r, "billing_period"), "monthly"))).size(12.0).faint().hide(hide).paint(ui, pos2(price_right, down), Align2::RIGHT_CENTER, 96.0);
    let monthly = computed_num(r, "monthly").map_or("—".to_string(), |v| trf("{money}/mo", &[("money", &meta::money(v, currency(r)))]));
    t(monthly).muted().hide(hide).paint(ui, pos2(month_right, y), Align2::RIGHT_CENTER, 104.0);
    if st != "active" {
        let label = t(meta::status_label(st)).size(12.0).w(500.0).hide(hide);
        let chip = label.width(ui) + 12.0;
        let at = Rect::from_min_size(pos2(due_right - chip, y - 11.0), vec2(chip + 1.0, 22.0));
        kit::chip_of(&mut ui.new_child(UiBuilder::new().id_salt("chip").max_rect(at)), None, label, meta::status_color(st));
    } else if let Some(days) = computed_num(r, "days_until") {
        let stale = yes(r, "next_payment_stale");
        let text = t(meta::rel_day(computed(r, "next_due"))).size(12.0).color(if days <= 3.0 { c().orange } else { c().muted }).hide(hide);
        text.paint(ui, pos2(due_right, if stale { up } else { y }), Align2::RIGHT_CENTER, due_wide);
        if stale {
            t(tr("date rolled forward")).size(11.0).faint().hide(hide).paint(ui, pos2(due_right, down), Align2::RIGHT_CENTER, due_wide);
        }
    } else {
        t(tr("no date")).size(12.0).faint().hide(hide).paint(ui, pos2(due_right, y), Align2::RIGHT_CENTER, due_wide);
    }
    resp.clicked()
}

/// What was actually paid in the chosen period: the sum, its months, and every subscription.
fn spending(ui: &mut Ui, s: &mut Store, period: &mut Period, sheet: Option<&Sheet>, trouble: Option<&str>, hidden: bool) {
    ui.add_space(14.0);
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 60.0), Sense::hover());
    let mut left = ui.new_child(UiBuilder::new().id_salt("fields").max_rect(area.translate(vec2(0.0, 2.0))));
    period.fields(&mut left);
    let room = Rect::from_min_max(pos2(left.min_rect().right() + 16.0, area.top()), area.max);
    let main = sheet.and_then(|d| d.main.as_ref());
    let sum = main.map_or("—".to_string(), |m| meta::money(m.amount, &m.cur));
    let coming = main.filter(|m| m.planned != 0.0).map(|m| trf("+ {money} still to come", &[("money", &meta::money(m.planned, &m.cur))])).unwrap_or_default();
    money::figure(ui, room, tr("Spent in this period"), t(sum), &coming, hidden);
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
        let text = trf("{sums} — add an exchange rate for {rates} to see one total. The chart shows {currency} only.", &[("sums", &d.sums()), ("rates", &d.missing), ("currency", &d.cur())]);
        ui.add(t(text).size(12.0).color(c().orange).wrap().hide(hidden));
    }
    ui.add_space(16.0);
    chart::months(ui, s, &d.months, d.cur(), c().accent, hidden);
    ui.add_space(12.0);
    if d.subs.is_empty() {
        ui.add(t(tr("No payments in this period.")).muted());
    }
    kit::rows(ui, d.subs.len(), 52.0, |ui, i, rect| {
        let r = &d.subs[i];
        ui.painter().hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, c().line_soft));
        let (up, down) = (rect.center().y - 9.0, rect.center().y + 10.0);
        let sum = t(meta::money(r.spent, &r.cur)).hide(hidden);
        sum.paint(ui, pos2(rect.right(), up), Align2::RIGHT_CENTER, 120.0);
        if r.planned > 0.0 {
            t(format!("+ {}", meta::money(r.planned, &r.cur))).size(12.0).faint().hide(hidden).paint(ui, pos2(rect.right(), down), Align2::RIGHT_CENTER, 120.0);
        }
        t(plural(r.payments, "payment")).size(12.0).muted().hide(hidden).paint(ui, pos2(rect.right() - 136.0, up), Align2::RIGHT_CENTER, 110.0);
        let wide = rect.width() - 262.0;
        t(&r.name).hide(hidden).paint(ui, pos2(rect.left(), up), Align2::LEFT_CENTER, wide);
        let days = match (r.first.as_str(), r.last.as_str()) {
            ("", _) | (_, "") => String::new(),
            (a, b) if a == b => meta::short_date(a),
            (a, b) => format!("{} – {}", meta::short_date(a), meta::short_date(b)),
        };
        let guess = if r.estimated { tr("start date estimated") } else { "" };
        let note = [r.category.as_str(), &days, guess].into_iter().filter(|v| !v.is_empty()).collect::<Vec<_>>().join(" · ");
        t(note).size(12.0).faint().hide(hidden).paint(ui, pos2(rect.left(), down), Align2::LEFT_CENTER, wide);
    });
    if d.cats.len() > 1 {
        ui.add_space(12.0);
        ui.add(t(tr("By category")).size(12.0).w(500.0).muted());
        ui.add_space(6.0);
        chart::shares(ui, Id::unique("spent-shares"), &d.shares(), &palette(), 6.0, hidden);
    }
    if !d.unknown.is_empty() {
        ui.add_space(16.0);
        Frame::new().stroke(Stroke::new(1.0, c().line_soft)).corner_radius(12).inner_margin(12).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(t(tr("Not counted — the start date is unknown. Set it to include these subscriptions:")).size(12.0).color(c().orange).wrap());
            ui.add_space(8.0);
            let today = meta::iso(meta::today());
            kit::rows(ui, d.unknown.len(), 42.0, |ui, i, rect| {
                let (id, name) = &d.unknown[i];
                t(name).hide(hidden).paint(ui, rect.left_center(), Align2::LEFT_CENTER, rect.width() - 212.0);
                let at = Rect::from_min_size(pos2(rect.right() - 200.0, rect.top() + 4.0), vec2(200.0, 34.0));
                let picked = date_field("").width(200.0).hint(tr("Set start date")).max(&today).show(&mut ui.new_child(UiBuilder::new().id_salt(id).max_rect(at)));
                if let Some(v) = picked.filter(|v| !v.is_empty()) {
                    let name = name.clone();
                    s.patch_then(id, fields([("started", json!(v))]), None, move |s, r| {
                        if r.is_some() {
                            s.ok(trf("{name} starts {date}", &[("name", &name), ("date", &meta::short_date(&v))]));
                        }
                    });
                }
            });
        });
    }
}

fn by_category(ui: &mut Ui, k: &Costs, hidden: bool) {
    kit::panel_named(ui, tr("Monthly by category"), |_| {}, |ui| {
        ui.add_space(8.0);
        let list: Vec<Share> = k.categories.iter().map(|(name, v, cur)| Share { name: name.clone(), money: meta::money(*v, cur), size: *v }).collect();
        chart::shares(ui, Id::unique("monthly-shares"), &list, &palette(), 8.0, hidden);
    });
}

fn upcoming(ui: &mut Ui, s: &Store, k: &Costs, hidden: bool) {
    kit::panel_named(ui, tr("Next 31 days"), |_| {}, |ui| {
        ui.add_space(8.0);
        let snap = s.snap();
        kit::rows(ui, k.upcoming.len(), 52.0, |ui, i, rect| {
            let u = &k.upcoming[i];
            let hide = hidden || snap.get(&u.id).is_some_and(|r| sub_hidden(s, r));
            let x = rect.left() + 4.0;
            ui.painter().vline(x, rect.y_range(), Stroke::new(1.0, c().line));
            ui.painter().circle(pos2(x, rect.top() + 12.0), 4.0, if u.days <= 3 { c().orange } else { c().faint }, Stroke::new(2.0, c().surface));
            let left = x + 16.0;
            let edge = t(meta::money(u.price, &u.cur)).hide(hide).paint(ui, pos2(rect.right(), rect.top() + 12.0), Align2::RIGHT_CENTER, 130.0).left();
            t(&u.name).hide(hide).paint(ui, pos2(left, rect.top() + 12.0), Align2::LEFT_CENTER, edge - 12.0 - left);
            // The day in words, how far it is, and the day in numbers; a far day is named only once.
            let far = meta::rel_day(&u.date);
            let words = meta::day(&u.date).map(meta::month_day).filter(|d| !far.starts_with(d.as_str())).map_or(far.clone(), |d| format!("{d} · {far}"));
            t(words).size(12.0).faint().hide(hide).paint(ui, pos2(left, rect.top() + 31.0), Align2::LEFT_CENTER, rect.right() - left);
        });
    });
}

// ---------------------------------------------------------------- the window of a subscription

#[derive(Clone, PartialEq)]
struct Pause {
    from: String,
    to: String,
}

fn pauses_of(r: &Record) -> Vec<Pause> {
    let day = |v: &Value, key: &str| v[key].as_str().map(|d| d.get(..10).unwrap_or(d).to_string()).unwrap_or_default();
    r.fm.get("pauses").and_then(Value::as_array).map(|l| l.iter().map(|p| Pause { from: day(p, "from"), to: day(p, "to") }).collect()).unwrap_or_default()
}

/// As they are written: periods without a first day are left out.
fn pauses_json(list: &[Pause]) -> Vec<Value> {
    list.iter().filter(|p| !p.from.is_empty()).map(|p| if p.to.is_empty() { json!({"from": p.from}) } else { json!({"from": p.from, "to": p.to}) }).collect()
}

struct Form {
    rec: Option<Rec>,
    name: String,
    provider: String,
    price: String,
    currency: String,
    billing: String,
    interval: String,
    next: String,
    started: String,
    cancelled: String,
    status: String,
    category: String,
    project: String,
    pauses: Vec<Pause>,
    saving: Saving,
}

impl Form {
    fn new(rec: Option<Rec>) -> Self {
        let get = |key: &str| rec.as_ref().map(|r| text(r, key).to_string()).unwrap_or_default();
        let day = |key: &str| rec.as_ref().map(|r| day10(r, key).to_string()).unwrap_or_default();
        let or = |v: String, other: &str| if v.is_empty() { other.to_string() } else { v };
        Self {
            name: get("name"),
            provider: get("provider"),
            price: money::plain(rec.as_ref().and_then(|r| meta::num(r, "price"))),
            currency: or(get("currency"), "USD"),
            billing: or(get("billing_period"), "monthly"),
            interval: rec.as_ref().map(|r| meta::any_text(r, "billing_interval_days")).unwrap_or_default(),
            next: day("next_payment"),
            // A new subscription starts today; another one keeps whatever its file says.
            started: if rec.is_some() { day("started") } else { meta::iso(meta::today()) },
            cancelled: day("cancelled_on"),
            status: or(get("status"), "active"),
            category: get("category"),
            project: rec.as_ref().and_then(|r| meta::list(r, "projects").first().map(|p| p.to_string())).unwrap_or_default(),
            pauses: rec.as_ref().map(|r| pauses_of(r)).unwrap_or_default(),
            saving: Saving::default(),
            rec,
        }
    }

    fn valid(&self) -> bool {
        !self.name.trim().is_empty() && money::typed(&self.price).is_some()
    }

    fn fields(&self) -> Fields {
        let some = |v: &str| if v.trim().is_empty() { Value::Null } else { json!(v.trim()) };
        let interval = money::typed(&self.interval).filter(|_| self.billing == "custom");
        let mut f = fields([
            ("name", json!(self.name.trim())),
            ("provider", some(&self.provider)),
            ("price", json!(money::typed(&self.price))),
            ("currency", json!(meta::or(self.currency.trim(), "USD").to_uppercase())),
            ("billing_period", json!(self.billing)),
            ("billing_interval_days", json!(interval)),
            ("next_payment", some(&self.next)),
            ("status", json!(self.status)),
            ("category", some(&self.category)),
            ("projects", if self.project.is_empty() { Value::Null } else { json!([self.project]) }),
        ]);
        // Dates are written only when they were changed here: otherwise the program keeps them
        // itself (cancelling stamps the day, starting again removes it, pausing opens a period).
        let old = |key: &str| self.rec.as_ref().map(|r| day10(r, key)).unwrap_or("");
        for (key, now) in [("started", &self.started), ("cancelled_on", &self.cancelled)] {
            if now != old(key) {
                f.insert(key.into(), some(now));
            }
        }
        let kept = pauses_json(&self.pauses);
        if kept != self.rec.as_ref().map(|r| pauses_json(&pauses_of(r))).unwrap_or_default() {
            f.insert("pauses".into(), if kept.is_empty() { Value::Null } else { json!(kept) });
        }
        f
    }

    fn save(&self, s: &mut Store) {
        let saving = self.saving.start();
        match &self.rec {
            None => s.create("subscription", self.fields(), None, move |s, r| {
                if let Some(r) = &r {
                    s.ok(trf("Added {title}", &[("title", &r.title())]));
                }
                saving.end(r.is_some());
            }),
            // The program adds to the price history when the price changes.
            Some(r) => s.patch_then(&r.id, self.fields(), None, move |s, r| {
                if r.is_some() {
                    s.ok(tr("Subscription saved"));
                }
                saving.end(r.is_some());
            }),
        }
    }

    /// Returns false when it is closed.
    fn show(&mut self, ctx: &egui::Context, s: &mut Store) -> bool {
        if self.saving.done() {
            return false;
        }
        let busy = self.saving.busy();
        let new = self.rec.is_none();
        let title = if new { tr("Add subscription").to_string() } else { trf("Edit {title}", &[("title", &self.name)]) };
        let (mut save, mut close, mut delete) = (false, false, false);
        let open = kit::modal(ctx, "subscription", &title, 560.0, |ui| {
            save = self.first_lines(ui);
            self.dates(ui);
            if let Some(v) = money::hinted(ui, tr("Used by project"), tr("optional"), |ui| money::project_select(ui, s, &self.project)) {
                self.project = v;
            }
            self.history(ui);
            kit::row_ends(
                ui,
                34.0,
                |ui| delete = !new && btn(tr("Delete")).danger().icon(icons::TRASH_2).enabled(!busy).clicked(ui),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    save |= btn(if new { tr("Add subscription") } else { tr("Save changes") }).primary().enabled(self.valid()).busy(busy).clicked(ui);
                    close = btn(tr("Cancel")).ghost().clicked(ui);
                },
            );
        });
        if save && self.valid() && !busy {
            self.save(s);
        }
        if let (true, Some(r)) = (delete, &self.rec) {
            let saving = self.saving.start();
            s.delete(&r.id, move |s, ok| {
                if ok {
                    s.ok(tr("Subscription moved to Archive/Deleted"));
                }
                saving.end(ok);
            });
        }
        open && !close
    }

    /// Name, price, billing and status. Returns true when Enter was pressed in a field.
    fn first_lines(&mut self, ui: &mut Ui) -> bool {
        let mut enter = false;
        kit::cols(ui, 2, 12.0, |ui, i| {
            let r = if i == 0 {
                let r = kit::labeled(ui, tr("Name"), |ui| field(&mut self.name, tr("Service name")).show(ui));
                kit::focus_once(ui, &r);
                r
            } else {
                kit::labeled(ui, tr("Provider"), |ui| field(&mut self.provider, tr("Company")).show(ui))
            };
            enter |= entered(ui, &r);
        });
        let side = (ui.available_width() - 124.0) / 2.0;
        kit::cols_of(ui, &[side, 100.0, side], 12.0, |ui, i| match i {
            0 => {
                let r = kit::labeled(ui, tr("Price"), |ui| money::number_field(ui, &mut self.price, "20"));
                enter |= entered(ui, &r);
            }
            1 => {
                let r = kit::labeled(ui, tr("Currency"), |ui| money::code_field(ui, &mut self.currency, ""));
                enter |= entered(ui, &r);
            }
            _ => {
                let options: Vec<_> = meta::BILLING.iter().map(|b| opt(*b, meta::billing_label(b))).collect();
                if let Some(v) = kit::labeled(ui, tr("Billing"), |ui| kit::select(ui, ui.available_width(), &self.billing, &options)) {
                    self.billing = v;
                }
            }
        });
        if self.billing == "custom" {
            let r = kit::labeled(ui, tr("Every N days"), |ui| money::number_field(ui, &mut self.interval, ""));
            enter |= entered(ui, &r);
        }
        kit::cols(ui, 3, 12.0, |ui, i| match i {
            0 => {
                if let Some(v) = kit::labeled(ui, tr("Next payment"), |ui| date_field(&self.next).clearable().width(ui.available_width()).show(ui)) {
                    self.next = v;
                }
            }
            1 => {
                let r = kit::labeled(ui, tr("Category"), |ui| field(&mut self.category, tr("AI, Hosting…")).show(ui));
                enter |= entered(ui, &r);
            }
            _ => {
                let options: Vec<_> = meta::SUB_STATUSES.iter().map(|v| opt(*v, meta::status_label(v)).color(meta::status_color(v))).collect();
                if let Some(v) = kit::labeled(ui, tr("Status"), |ui| kit::select(ui, ui.available_width(), &self.status, &options)) {
                    self.status = v;
                }
            }
        });
        enter
    }

    fn dates(&mut self, ui: &mut Ui) {
        kit::cols(ui, 2, 12.0, |ui, i| {
            if i == 0 {
                let hint = if self.rec.is_some() && self.started.is_empty() { tr("needed for spending reports") } else { "" };
                let picked = money::hinted(ui, tr("Start date"), hint, |ui| date_field(&self.started).clearable().max(&self.cancelled).width(ui.available_width()).show(ui));
                if let Some(v) = picked {
                    self.started = v;
                }
            } else {
                let hint = if self.status == "cancelled" && self.cancelled.is_empty() { tr("today if left empty") } else { tr("optional") };
                let picked = money::hinted(ui, tr("Cancellation date"), hint, |ui| date_field(&self.cancelled).clearable().min(&self.started).width(ui.available_width()).show(ui));
                if let Some(v) = picked {
                    self.cancelled = v;
                }
            }
        });
        money::hinted(ui, tr("Paused periods"), tr("no payments are counted inside these periods"), |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            let wide = (ui.available_width() - 28.0 - 16.0) / 2.0;
            let mut gone = None;
            for (i, p) in self.pauses.iter_mut().enumerate() {
                ui.push_id(("pause", i), |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let from = date_field(&p.from).hint(tr("From")).max(&p.to).width(wide).show(ui);
                        let to = date_field(&p.to).clearable().hint(tr("Still paused")).min(&p.from).width(wide).show(ui);
                        p.from = from.unwrap_or_else(|| p.from.clone());
                        p.to = to.unwrap_or_else(|| p.to.clone());
                        if icon_btn(ui, icons::X, tr("Remove this period")).clicked() {
                            gone = Some(i);
                        }
                    });
                });
            }
            if let Some(i) = gone {
                self.pauses.remove(i);
            }
            if btn(tr("Add a paused period")).small().ghost().icon(icons::PLUS).clicked(ui) {
                self.pauses.push(Pause { from: String::new(), to: String::new() });
            }
        });
    }

    fn history(&self, ui: &mut Ui) {
        let Some(list) = self.rec.as_ref().and_then(|r| r.fm.get("price_history")).and_then(Value::as_array).filter(|l| !l.is_empty()) else { return };
        let plain = |v: &Value| v.as_f64().map(|v| v.to_string()).unwrap_or_else(|| "?".into());
        let lines: Vec<String> = list.iter().map(|e| format!("{}: {} → {}", e["date"].as_str().unwrap_or("?"), plain(&e["previous"]), plain(&e["price"]))).collect();
        ui.add(t(format!("{} {}", tr("Price history:"), lines.join(" · "))).size(12.0).muted().wrap());
    }
}

// ---------------------------------------------------------------- exchange rates

/// A rate without the noise of floating point: 33.97 rather than 33.969999999.
fn tidy(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return "0".into();
    }
    let decimals = (7 - v.abs().log10().floor() as i32).clamp(0, 20) as usize;
    let text = format!("{v:.decimals$}");
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text }
}

#[derive(Default)]
struct RateRow {
    cur: String,
    rate: String,
    /// The text and the exact value read from the file. A line left as it was is written back
    /// exactly, so rounding never looks like a change of the rate.
    was: Option<(String, f64)>,
}

/// Rates are typed the way they are usually quoted, "1 USD = 33.97 THB", and stored as the value
/// of one unit of that currency in the base currency (1 / 33.97).
struct Rates {
    base: String,
    shown: String,
    rows: Vec<RateRow>,
    history: Vec<Value>,
    history_edited: bool,
    saving: Saving,
}

impl Rates {
    fn new(config: &Fields) -> Self {
        let code = |key: &str| config.get(key).and_then(Value::as_str).map(|v| v.trim().to_uppercase()).filter(|v| !v.is_empty());
        let base = code("base_currency").unwrap_or_else(|| "USD".into());
        let mut rows: Vec<RateRow> = config
            .get("exchange_rates")
            .and_then(Value::as_object)
            .map(|m| {
                m.iter()
                    .map(|(cur, v)| {
                        let v = v.as_f64().unwrap_or(0.0);
                        let text = if v > 0.0 { tidy(1.0 / v) } else { String::new() };
                        RateRow { cur: cur.clone(), rate: text.clone(), was: Some((text, v)) }
                    })
                    .collect()
            })
            .unwrap_or_default();
        rows.push(RateRow::default());
        Self {
            shown: code("display_currency").unwrap_or_else(|| base.clone()),
            base,
            rows,
            history: config.get("exchange_rate_history").and_then(Value::as_array).cloned().unwrap_or_default(),
            history_edited: false,
            saving: Saving::default(),
        }
    }

    fn base(&self) -> String {
        meta::or(self.base.trim(), "USD").to_uppercase()
    }

    /// Currency and its value in the base currency, for every line that is complete.
    fn valid(&self) -> Vec<(String, f64)> {
        let base = self.base();
        self.rows
            .iter()
            .filter_map(|r| {
                let (cur, n) = (r.cur.trim().to_uppercase(), money::typed(&r.rate).filter(|n| *n > 0.0)?);
                let value = match &r.was {
                    Some((text, v)) if *text == r.rate && *v > 0.0 => *v,
                    _ => 1.0 / n,
                };
                (!cur.is_empty() && cur != base).then_some((cur, value))
            })
            .collect()
    }

    fn save(&self, s: &mut Store, shown: &str) {
        let base = self.base();
        let rates: Map<String, Value> = self.valid().into_iter().map(|(k, v)| (k, json!(v))).collect();
        let mut changes = fields([("base_currency", json!(base)), ("exchange_rates", Value::Object(rates)), ("display_currency", if shown == base { Value::Null } else { json!(shown) })]);
        // Written only when an entry was removed here: otherwise the program keeps it itself.
        if self.history_edited {
            changes.insert("exchange_rate_history".into(), if self.history.is_empty() { Value::Null } else { json!(self.history) });
        }
        let (saving, shown) = (self.saving.start(), shown.to_string());
        s.write(
            move |core| commands::update_workspace_config(core, changes),
            move |s, r| {
                if r.is_some() {
                    s.ok(trf("Exchange rates saved — totals are shown in {shown}", &[("shown", &shown)]));
                }
                saving.end(r.is_some());
            },
        );
    }

    fn show(&mut self, ctx: &egui::Context, s: &mut Store) -> bool {
        if self.saving.done() {
            return false;
        }
        let busy = self.saving.busy();
        let (mut save, mut close) = (false, false);
        let mut shown = String::new();
        let open = kit::modal(ctx, "rates", tr("Exchange rates"), 460.0, |ui| {
            ui.add(t(tr("Rates you type here work offline. They are used to add up subscriptions in different currencies and to show totals in the currency you choose below.")).muted().wrap());
            let base = self.base();
            let mut choices = vec![base.clone()];
            for (cur, _) in self.valid() {
                if !choices.contains(&cur) {
                    choices.push(cur);
                }
            }
            shown = if choices.contains(&self.shown) { self.shown.clone() } else { base.clone() };
            kit::cols(ui, 2, 12.0, |ui, i| {
                if i == 0 {
                    kit::labeled(ui, tr("Base currency"), |ui| money::code_field(ui, &mut self.base, ""));
                } else {
                    let options: Vec<_> = choices.iter().map(|v| opt(v, v)).collect();
                    if let Some(v) = kit::labeled(ui, tr("Show totals in"), |ui| kit::select(ui, ui.available_width(), &shown, &options)) {
                        self.shown = v;
                    }
                }
            });
            kit::labeled(ui, tr("Rates"), |ui| self.lines(ui, &base));
            if !self.history.is_empty() {
                money::hinted(ui, tr("Earlier rates"), tr("payments before each date use the earlier rate"), |ui| self.earlier(ui, &base));
            }
            kit::foot(ui, |ui| {
                save = btn(tr("Save rates")).primary().busy(busy).clicked(ui);
                close = btn(tr("Cancel")).ghost().clicked(ui);
            });
        });
        if save {
            self.save(s, &shown);
        }
        open && !close
    }

    fn lines(&mut self, ui: &mut Ui, base: &str) {
        ui.spacing_mut().item_spacing.y = 8.0;
        let last = self.rows.len() - 1;
        let mut more = false;
        for (i, r) in self.rows.iter_mut().enumerate() {
            ui.push_id(("rate", i), |ui| {
                let line = vec2(ui.available_width(), 34.0);
                ui.allocate_ui_with_layout(line, Layout::left_to_right(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.add(t(format!("1 {base} =")).muted());
                    let wide = ui.available_width() - 98.0;
                    ui.allocate_ui(vec2(wide, 34.0), |ui| money::number_field(ui, &mut r.rate, "33.97"));
                    let changed = ui.allocate_ui(vec2(90.0, 34.0), |ui| money::code_field(ui, &mut r.cur, "EUR")).inner.changed();
                    more |= i == last && changed && !r.cur.is_empty();
                });
                let code = r.cur.trim().to_uppercase();
                if code == base {
                    ui.add(t(tr("This is the base currency — it needs no rate.")).size(11.0).color(c().orange));
                } else if let (false, Some(n)) = (code.is_empty(), money::typed(&r.rate).filter(|n| *n > 0.0)) {
                    ui.add(t(format!("1 {code} = {} {base}", tidy(1.0 / n))).size(11.0).faint());
                }
            });
        }
        if more {
            self.rows.push(RateRow::default());
        }
    }

    fn earlier(&mut self, ui: &mut Ui, base: &str) {
        ui.spacing_mut().item_spacing.y = 4.0;
        let mut gone = None;
        for (i, e) in self.history.iter().enumerate() {
            let before = e["previous"].as_f64().filter(|v| *v > 0.0).map_or("?".to_string(), |v| tidy(1.0 / v));
            let rate = format!("1 {base} = {before} {}", e["currency"].as_str().unwrap_or("?"));
            let text = trf("Before {date}: {rate}", &[("date", &meta::short_date(e["date"].as_str().unwrap_or_default())), ("rate", &rate)]);
            kit::row_ends(ui, 24.0, |ui| drop(ui.add(t(text).size(12.0).muted())), |ui| {
                if ui.push_id(i, |ui| kit::icon_btn_of(ui, icons::X, 24.0, 13.0, c().muted, tr("Forget this earlier rate"))).inner.clicked() {
                    gone = Some(i);
                }
            });
        }
        if let Some(i) = gone {
            self.history.remove(i);
            self.history_edited = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_have_no_noise() {
        assert_eq!(tidy(1.0 / (1.0 / 33.97)), "33.97");
        assert_eq!(tidy(1.0 / 1.1), "0.90909091");
        assert_eq!(tidy(1500000.0), "1500000");
        assert_eq!(tidy(0.01), "0.01");
    }

    #[test]
    fn a_rate_left_alone_is_written_back_exactly() {
        let exact = 0.029437739;
        let config = json!({"base_currency": "usd", "exchange_rates": {"THB": exact, "EUR": 1.1}}).as_object().unwrap().clone();
        let mut r = Rates::new(&config);
        assert_eq!(r.base(), "USD");
        assert!(r.valid().contains(&("THB".into(), exact)));
        r.rows.iter_mut().find(|r| r.cur == "EUR").unwrap().rate = "0.5".into();
        assert!(r.valid().contains(&("EUR".into(), 2.0)));
    }

    #[test]
    fn unfinished_pauses_are_left_out() {
        let p = |a: &str, b: &str| Pause { from: a.into(), to: b.into() };
        assert_eq!(pauses_json(&[p("2026-01-01", ""), p("", "2026-02-01"), p("2026-03-01", "2026-04-01")]), vec![json!({"from": "2026-01-01"}), json!({"from": "2026-03-01", "to": "2026-04-01"})]);
    }
}

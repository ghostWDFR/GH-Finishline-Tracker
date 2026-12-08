//! Subscription, income and expense math. Amounts in different currencies are never added together unless the
//! workspace defines an explicit exchange rate (`exchange_rates` in workspace.md).

use crate::workspace::Record;
use chrono::{Datelike, Duration, NaiveDate};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// Monthly-equivalent factor for a billing period.
pub fn monthly_factor(period: &str, interval_days: Option<f64>) -> Option<f64> {
    Some(match period {
        "weekly" => 52.0 / 12.0,
        "monthly" => 1.0,
        "quarterly" => 1.0 / 3.0,
        "yearly" => 1.0 / 12.0,
        "custom" => {
            let d = interval_days.filter(|d| *d > 0.0)?;
            365.0 / 12.0 / d
        }
        _ => return None,
    })
}

fn add_period(d: NaiveDate, period: &str, interval_days: Option<f64>) -> Option<NaiveDate> {
    let months = |n: u32| d.checked_add_months(chrono::Months::new(n));
    match period {
        "weekly" => Some(d + Duration::days(7)),
        "monthly" => months(1),
        "quarterly" => months(3),
        "yearly" => months(12),
        "custom" => interval_days.filter(|x| *x >= 1.0).map(|x| d + Duration::days(x as i64)),
        _ => None,
    }
}

fn round2(x: f64) -> f64 {
    let v = (x * 100.0).round() / 100.0;
    // An empty sum is -0.0 in Rust; never show "-0".
    if v == 0.0 {
        0.0
    } else {
        v
    }
}

fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.get(..10).unwrap_or(s), "%Y-%m-%d").ok()
}

fn fmt_date(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

fn field_date(r: &Record, key: &str) -> Option<NaiveDate> {
    r.str(key).and_then(parse_date)
}

/// The `k`-th billing date counted from `anchor` (k may be negative). Month-based periods are
/// always stepped from the anchor, so a subscription billed on the 31st does not drift.
fn step(anchor: NaiveDate, period: &str, interval_days: Option<f64>, k: i64) -> Option<NaiveDate> {
    let months = |n: i64| {
        let m = chrono::Months::new(n.unsigned_abs() as u32);
        if n >= 0 {
            anchor.checked_add_months(m)
        } else {
            anchor.checked_sub_months(m)
        }
    };
    match period {
        "weekly" => anchor.checked_add_signed(Duration::days(7 * k)),
        "monthly" => months(k),
        "quarterly" => months(3 * k),
        "yearly" => months(12 * k),
        "custom" => interval_days.filter(|x| *x >= 1.0).and_then(|x| anchor.checked_add_signed(Duration::days(x as i64 * k))),
        _ => None,
    }
}

/// When the subscription began: `started`, else the oldest `price_history` date (an estimate —
/// it existed at least since then). `None` = unknown; never guessed.
pub fn effective_start(r: &Record) -> Option<(NaiveDate, bool)> {
    if let Some(d) = field_date(r, "started") {
        return Some((d, false));
    }
    r.fm.get("price_history")
        .and_then(Value::as_array)
        .and_then(|h| h.iter().filter_map(|e| e.get("date").and_then(Value::as_str).and_then(parse_date)).min())
        .map(|d| (d, true))
}

/// Price that was charged on `day`: the current price, unless a later entry in `price_history`
/// says what it was before that change.
fn price_on(r: &Record, day: NaiveDate) -> f64 {
    let current = r.fm.get("price").and_then(Value::as_f64).unwrap_or(0.0);
    let mut changes: Vec<(NaiveDate, Option<f64>)> = r
        .fm
        .get("price_history")
        .and_then(Value::as_array)
        .map(|h| {
            h.iter()
                .filter_map(|e| Some((e.get("date").and_then(Value::as_str).and_then(parse_date)?, e.get("previous").and_then(Value::as_f64))))
                .collect()
        })
        .unwrap_or_default();
    changes.sort_by_key(|c| c.0);
    // The first change after `day` knows the price that was valid on `day`.
    changes.into_iter().find(|(d, _)| *d > day).and_then(|(_, prev)| prev).unwrap_or(current)
}

/// Paused periods as `[from, to)`; an open pause has no end.
fn pauses(r: &Record) -> Vec<(NaiveDate, Option<NaiveDate>)> {
    r.fm.get("pauses")
        .and_then(Value::as_array)
        .map(|p| {
            p.iter()
                .filter_map(|e| {
                    let from = e.get("from").and_then(Value::as_str).and_then(parse_date)?;
                    Some((from, e.get("to").and_then(Value::as_str).and_then(parse_date)))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Every payment `(date, amount)` of one subscription between `from` and `to` (inclusive).
///
/// Whole payments on their billing dates, no pro-rating, so the sum matches a bank statement.
/// Billing dates repeat from `next_payment` when it is set, otherwise from the start date.
/// Signing up is a payment too: when `started` is set and the billing dates do not fall on it
/// (the billing day moved, or a month was shorter), the start date itself counts as a payment.
/// Nothing is charged before the start, on or after `cancelled_on`, or inside a pause.
/// `None` when the start date is unknown or the billing period cannot be stepped.
pub fn payments(r: &Record, from: NaiveDate, to: NaiveDate) -> Option<Vec<(NaiveDate, f64)>> {
    let (start, estimated) = effective_start(r)?;
    let period = r.str("billing_period").unwrap_or("monthly");
    let interval = r.fm.get("billing_interval_days").and_then(Value::as_f64);
    let anchor = field_date(r, "next_payment").unwrap_or(start);
    step(anchor, period, interval, 1)?;
    let lo = from.max(start);
    let hi = match field_date(r, "cancelled_on") {
        Some(c) => to.min(c.pred_opt()?),
        None => to,
    };
    let mut out = Vec::new();
    if lo > hi {
        return Some(out);
    }
    // Find the first billing date on or after `lo`, then walk forward.
    const GUARD: i64 = 40_000;
    let mut k: i64 = 0;
    while k > -GUARD && step(anchor, period, interval, k - 1).map(|d| d >= lo).unwrap_or(false) {
        k -= 1;
    }
    while k < GUARD && step(anchor, period, interval, k).map(|d| d < lo).unwrap_or(false) {
        k += 1;
    }
    let paused = pauses(r);
    let is_paused = |d: NaiveDate| paused.iter().any(|(a, b)| d >= *a && b.map(|b| d < b).unwrap_or(true));
    // `k` now points at the first billing date on or after the start of the range. If the whole
    // schedule misses the (known) start date, the sign-up payment is added when it is in range.
    let first_billing = {
        let mut j = k;
        while j > -GUARD && step(anchor, period, interval, j - 1).map(|d| d >= start).unwrap_or(false) {
            j -= 1;
        }
        step(anchor, period, interval, j)
    };
    if !estimated && first_billing != Some(start) && start >= lo && start <= hi && !is_paused(start) {
        out.push((start, price_on(r, start)));
    }
    let mut n = 0;
    while let Some(d) = step(anchor, period, interval, k) {
        if d > hi || n >= GUARD {
            break;
        }
        if !is_paused(d) {
            out.push((d, price_on(r, d)));
        }
        k += 1;
        n += 1;
    }
    Some(out)
}

/// Parse and check a reporting period given as two `YYYY-MM-DD` dates.
pub fn parse_range(from: &str, to: &str) -> anyhow::Result<(NaiveDate, NaiveDate)> {
    let parse = |name: &str, s: &str| parse_date(s.trim()).ok_or_else(|| anyhow::anyhow!("`{name}` must be a date in YYYY-MM-DD format"));
    let (f, t) = (parse("from", from)?, parse("to", to)?);
    if t < f {
        anyhow::bail!("`to` ({t}) is earlier than `from` ({f}). Swap the dates.");
    }
    if (t - f).num_days() > 366 * 60 {
        anyhow::bail!("the period is longer than 60 years; choose a shorter one");
    }
    Ok((f, t))
}

/// How amounts are combined into one total. `exchange_rates` in workspace.md say how many units
/// of `base_currency` one unit of another currency is worth. Totals are shown in
/// `display_currency` when it is the base or has a rate, otherwise in the base currency.
struct Rates {
    base: String,
    display: String,
    rates: BTreeMap<String, f64>,
    /// Per currency: dates on which its rate changed, with the rate that was valid before.
    history: BTreeMap<String, Vec<(NaiveDate, Option<f64>)>>,
}

impl Rates {
    fn of(config: &Map<String, Value>) -> Self {
        let base = config.get("base_currency").and_then(Value::as_str).unwrap_or("USD").trim().to_uppercase();
        let rates: BTreeMap<String, f64> = config
            .get("exchange_rates")
            .and_then(Value::as_object)
            .map(|m| m.iter().filter_map(|(k, v)| v.as_f64().filter(|f| *f > 0.0).map(|f| (k.trim().to_uppercase(), f))).collect())
            .unwrap_or_default();
        let display = config
            .get("display_currency")
            .and_then(Value::as_str)
            .map(|d| d.trim().to_uppercase())
            .filter(|d| *d == base || rates.contains_key(d))
            .unwrap_or_else(|| base.clone());
        let mut history: BTreeMap<String, Vec<(NaiveDate, Option<f64>)>> = BTreeMap::new();
        for e in config.get("exchange_rate_history").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]) {
            let (Some(cur), Some(date)) = (e.get("currency").and_then(Value::as_str), e.get("date").and_then(Value::as_str).and_then(parse_date)) else {
                continue;
            };
            history.entry(cur.trim().to_uppercase()).or_default().push((date, e.get("previous").and_then(Value::as_f64).filter(|f| *f > 0.0)));
        }
        for changes in history.values_mut() {
            changes.sort_by_key(|c| c.0);
        }
        Self { base, display, rates, history }
    }

    /// Value of one unit of `cur` in the base currency on `day`: today's rate, unless a later
    /// entry in `exchange_rate_history` says what it was before that change.
    fn to_base_on(&self, cur: &str, day: NaiveDate) -> Option<f64> {
        let current = self.to_base(cur)?;
        let before = self.history.get(cur).and_then(|h| h.iter().find(|(d, _)| *d > day)).and_then(|(_, prev)| *prev);
        Some(before.unwrap_or(current))
    }

    /// `amount` of `cur` paid on `day`, in the display currency at the rates of that day.
    fn convert_on(&self, cur: &str, amount: f64, day: NaiveDate) -> Option<f64> {
        Some(amount * self.to_base_on(cur, day)? / self.to_base_on(&self.display, day)?)
    }

    fn to_base(&self, cur: &str) -> Option<f64> {
        if cur == self.base {
            Some(1.0)
        } else {
            self.rates.get(cur).copied()
        }
    }

    /// `amount` of `cur` expressed in the display currency; `None` without a rate for `cur`.
    fn convert(&self, cur: &str, amount: f64) -> Option<f64> {
        Some(amount * self.to_base(cur)? / self.to_base(&self.display)?)
    }
}

/// What was actually paid for subscriptions between two dates (inclusive), by currency,
/// subscription, category and month. Payments dated after today are reported as `planned`,
/// not `spent`. Currencies are combined only through the workspace exchange rates.
pub fn spend_between(records: &[Record], config: &Map<String, Value>, from: NaiveDate, to: NaiveDate) -> Value {
    let today = chrono::Local::now().date_naive();
    let fx = Rates::of(config);
    /// Money in its own currency plus the same money converted at the rate of each payment day.
    #[derive(Default, Clone, Copy)]
    struct Sum {
        spent: f64,
        planned: f64,
        conv_spent: f64,
        conv_planned: f64,
        count: usize,
    }
    let mut by_currency: BTreeMap<String, Sum> = BTreeMap::new();
    let mut by_category: BTreeMap<String, BTreeMap<String, Sum>> = BTreeMap::new();
    let mut by_month: BTreeMap<String, BTreeMap<String, Sum>> = BTreeMap::new();
    let mut by_sub: Vec<Value> = Vec::new();
    let mut unknown_start: Vec<Value> = Vec::new();
    let mut missing: Vec<String> = Vec::new();
    // Every month of the range is listed, also the ones without payments.
    let mut m = NaiveDate::from_ymd_opt(from.year(), from.month(), 1);
    let mut guard = 0;
    while let Some(d) = m {
        if d > to || guard > 1200 {
            break;
        }
        by_month.entry(format!("{}-{:02}", d.year(), d.month())).or_default();
        m = d.checked_add_months(chrono::Months::new(1));
        guard += 1;
    }
    for r in records.iter().filter(|r| r.kind == "subscription") {
        let Some(list) = payments(r, from, to) else {
            // A subscription that cannot be placed in time is reported, not guessed.
            unknown_start.push(json!({"id": r.id, "name": r.title(), "status": r.str("status").unwrap_or("active")}));
            continue;
        };
        if list.is_empty() {
            continue;
        }
        let cur = r.str("currency").unwrap_or("USD").to_uppercase();
        let cat = r.str("category").filter(|s| !s.is_empty()).unwrap_or("Uncategorized").to_string();
        if fx.to_base(&cur).is_none() && !missing.contains(&cur) {
            missing.push(cur.clone());
        }
        let mut own = Sum::default();
        for (d, amount) in &list {
            let conv = fx.convert_on(&cur, *amount, *d).unwrap_or(0.0);
            let month = format!("{}-{:02}", d.year(), d.month());
            let planned = *d > today;
            let add = |t: &mut Sum| {
                t.count += 1;
                if planned {
                    t.planned += amount;
                    t.conv_planned += conv;
                } else {
                    t.spent += amount;
                    t.conv_spent += conv;
                }
            };
            add(&mut own);
            add(by_currency.entry(cur.clone()).or_default());
            add(by_category.entry(cat.clone()).or_default().entry(cur.clone()).or_default());
            add(by_month.entry(month).or_default().entry(cur.clone()).or_default());
        }
        let start = effective_start(r);
        by_sub.push(json!({
            "id": r.id, "name": r.title(), "currency": cur, "category": cat,
            "spent": round2(own.spent), "planned": round2(own.planned), "payments": list.len(),
            "first": list.first().map(|p| fmt_date(p.0)), "last": list.last().map(|p| fmt_date(p.0)),
            "started": start.map(|s| fmt_date(s.0)), "start_estimated": start.map(|s| s.1).unwrap_or(false),
            "cancelled_on": r.str("cancelled_on"),
        }));
    }
    by_sub.sort_by(|a, b| b["spent"].as_f64().partial_cmp(&a["spent"].as_f64()).unwrap_or(std::cmp::Ordering::Equal));
    missing.sort();
    // One combined figure in the display currency, or null when a currency has no rate.
    let combined = |parts: &BTreeMap<String, Sum>| -> Value {
        if parts.keys().any(|c| fx.to_base(c).is_none()) {
            return Value::Null;
        }
        let spent: f64 = parts.values().map(|v| v.conv_spent).sum();
        let planned: f64 = parts.values().map(|v| v.conv_planned).sum();
        json!({"spent": round2(spent), "planned": round2(planned), "currency": fx.display})
    };
    let amounts = |parts: &BTreeMap<String, Sum>| -> Vec<Value> {
        parts.iter().map(|(c, v)| json!({"currency": c, "spent": round2(v.spent), "planned": round2(v.planned)})).collect()
    };
    json!({
        "from": fmt_date(from), "to": fmt_date(to), "today": fmt_date(today), "base_currency": fx.base, "display_currency": fx.display,
        "by_currency": by_currency.iter().map(|(c, v)| json!({"currency": c, "spent": round2(v.spent), "planned": round2(v.planned), "payments": v.count})).collect::<Vec<_>>(),
        "total": combined(&by_currency),
        "missing_rates": missing,
        "by_subscription": by_sub,
        "by_category": by_category.iter().map(|(cat, m)| json!({"category": cat, "amounts": amounts(m), "total": combined(m)})).collect::<Vec<_>>(),
        "by_month": by_month.iter().map(|(month, m)| json!({"month": month, "amounts": amounts(m), "total": combined(m)})).collect::<Vec<_>>(),
        "unknown_start": unknown_start,
        "rules": "Whole payments on their billing dates (no pro-rating), at the price valid on each date; the start date counts as a payment when billing dates do not fall on it; nothing before `started`, on/after `cancelled_on` or inside `pauses`. `planned` = dated after today. Combined totals convert each payment at the exchange rate valid on its date (`exchange_rate_history`).",
    })
}

/// Money received between two dates (inclusive): per currency, category, source and month.
/// Each entry is converted at the exchange rate valid on the day it was received.
pub fn income_between(records: &[Record], config: &Map<String, Value>, from: NaiveDate, to: NaiveDate) -> Value {
    entries_between(records, config, "income", "received", from, to)
}

/// One-off payments made between two dates (inclusive), in the same shape as `income_between`.
/// Each entry is converted at the exchange rate valid on the day it was paid. Subscriptions are
/// not part of it: their payments come from `spend_between`.
pub fn expenses_between(records: &[Record], config: &Map<String, Value>, from: NaiveDate, to: NaiveDate) -> Value {
    entries_between(records, config, "expense", "paid", from, to)
}

/// Dated money entries of one record type (`income` by `received`, `expense` by `paid`), summed
/// per currency, category, title and month.
fn entries_between(records: &[Record], config: &Map<String, Value>, kind: &str, date_key: &str, from: NaiveDate, to: NaiveDate) -> Value {
    let fx = Rates::of(config);
    // currency -> (amount, converted amount, entries)
    type Sums = BTreeMap<String, (f64, f64, usize)>;
    let mut by_currency: Sums = BTreeMap::new();
    let mut by_category: BTreeMap<String, Sums> = BTreeMap::new();
    let mut by_source: BTreeMap<String, Sums> = BTreeMap::new();
    let mut by_month: BTreeMap<String, Sums> = BTreeMap::new();
    let mut missing: Vec<String> = Vec::new();
    let mut undated: Vec<Value> = Vec::new();
    let mut count = 0;
    let mut m = NaiveDate::from_ymd_opt(from.year(), from.month(), 1);
    let mut guard = 0;
    while let Some(d) = m {
        if d > to || guard > 1200 {
            break;
        }
        by_month.entry(format!("{}-{:02}", d.year(), d.month())).or_default();
        m = d.checked_add_months(chrono::Months::new(1));
        guard += 1;
    }
    for r in records.iter().filter(|r| r.kind == kind) {
        let Some(day) = field_date(r, date_key) else {
            // Without a date the entry cannot be placed in any period; say so instead of guessing.
            undated.push(json!({"id": r.id, "title": r.title()}));
            continue;
        };
        if day < from || day > to {
            continue;
        }
        let amount = r.fm.get("amount").and_then(Value::as_f64).unwrap_or(0.0);
        let cur = r.str("currency").unwrap_or("USD").to_uppercase();
        let conv = fx.convert_on(&cur, amount, day);
        if conv.is_none() && !missing.contains(&cur) {
            missing.push(cur.clone());
        }
        let conv = conv.unwrap_or(0.0);
        let cat = r.str("category").filter(|s| !s.is_empty()).unwrap_or("Uncategorized").to_string();
        let add = |t: &mut Sums| {
            let e = t.entry(cur.clone()).or_insert((0.0, 0.0, 0));
            e.0 += amount;
            e.1 += conv;
            e.2 += 1;
        };
        add(&mut by_currency);
        add(by_category.entry(cat).or_default());
        add(by_source.entry(r.title()).or_default());
        add(by_month.entry(format!("{}-{:02}", day.year(), day.month())).or_default());
        count += 1;
    }
    missing.sort();
    let combined = |parts: &Sums| -> Value {
        if parts.keys().any(|c| fx.to_base(c).is_none()) {
            return Value::Null;
        }
        json!({"amount": round2(parts.values().map(|v| v.1).sum()), "currency": fx.display})
    };
    let amounts = |parts: &Sums| -> Vec<Value> { parts.iter().map(|(c, v)| json!({"currency": c, "amount": round2(v.0), "entries": v.2})).collect() };
    let group = |name: &str, m: &BTreeMap<String, Sums>| -> Vec<Value> {
        m.iter().map(|(k, parts)| json!({name: k, "amounts": amounts(parts), "total": combined(parts), "entries": parts.values().map(|v| v.2).sum::<usize>()})).collect()
    };
    json!({
        "from": fmt_date(from), "to": fmt_date(to), "base_currency": fx.base, "display_currency": fx.display,
        "entries": count,
        "by_currency": amounts(&by_currency),
        "total": combined(&by_currency),
        "missing_rates": missing,
        "by_category": group("category", &by_category),
        "by_source": group("source", &by_source),
        "by_month": group("month", &by_month),
        "undated": undated,
    })
}

/// Is the subscription being paid for today? Status must be active and today must lie between
/// the start and the cancellation date. Records without dates behave exactly as before.
pub fn is_current(r: &Record, today: NaiveDate) -> bool {
    r.str("status").unwrap_or("active") == "active"
        && field_date(r, "started").map(|s| s <= today).unwrap_or(true)
        && field_date(r, "cancelled_on").map(|c| c > today).unwrap_or(true)
}

/// Add derived money fields to subscription records.
pub fn annotate(records: &mut [Record], _config: &Map<String, Value>) {
    let today = chrono::Local::now().date_naive();
    for r in records.iter_mut().filter(|r| r.kind == "subscription") {
        let price = r.fm.get("price").and_then(Value::as_f64).unwrap_or(0.0);
        let period = r.str("billing_period").unwrap_or("monthly").to_string();
        let interval = r.fm.get("billing_interval_days").and_then(Value::as_f64);
        if let Some(f) = monthly_factor(&period, interval) {
            r.computed.insert("monthly".into(), json!(round2(price * f)));
            r.computed.insert("yearly".into(), json!(round2(price * f * 12.0)));
        } else {
            r.issues.push("cannot compute cost: custom period needs `billing_interval_days`".into());
        }
        let next = r.str("next_payment").and_then(|s| NaiveDate::parse_from_str(&s[..s.len().min(10)], "%Y-%m-%d").ok());
        if let Some(mut d) = next {
            // A payment date in the past is rolled forward for display; the file is not changed.
            let stale = d < today;
            let mut guard = 0;
            while d < today && guard < 1000 {
                match add_period(d, &period, interval) {
                    Some(n) => d = n,
                    None => break,
                }
                guard += 1;
            }
            r.computed.insert("next_due".into(), json!(d.format("%Y-%m-%d").to_string()));
            r.computed.insert("days_until".into(), json!((d - today).num_days()));
            if stale {
                r.computed.insert("next_payment_stale".into(), json!(true));
            }
        }
        // Lifetime: when it began, whether it is being paid for now, and what it has cost so far.
        if let Some((start, estimated)) = effective_start(r) {
            r.computed.insert("started".into(), json!(fmt_date(start)));
            if estimated {
                r.computed.insert("start_estimated".into(), json!(true));
            }
            if let Some(list) = payments(r, start, today) {
                r.computed.insert("paid_total".into(), json!(round2(list.iter().map(|p| p.1).sum())));
                r.computed.insert("paid_count".into(), json!(list.len()));
            }
        }
        r.computed.insert("current".into(), json!(is_current(r, today)));
    }
}

/// Totals for subscriptions being paid for now: per currency, per category, converted total if rates allow.
pub fn summary(records: &[Record], config: &Map<String, Value>) -> Value {
    let fx = Rates::of(config);
    let now = chrono::Local::now().date_naive();
    let mut by_currency: BTreeMap<String, (f64, f64, usize)> = BTreeMap::new();
    let mut by_category: BTreeMap<String, BTreeMap<String, f64>> = BTreeMap::new();
    let mut converted_monthly = 0.0;
    let mut unconverted: Vec<String> = Vec::new();
    let mut upcoming: Vec<Value> = Vec::new();
    let mut active_count = 0;
    for r in records.iter().filter(|r| r.kind == "subscription") {
        // Not active, already cancelled, or not started yet: not part of "what I pay now".
        if !is_current(r, now) {
            continue;
        }
        active_count += 1;
        let cur = r.str("currency").unwrap_or("USD").to_uppercase();
        let monthly = r.computed.get("monthly").and_then(Value::as_f64).unwrap_or(0.0);
        let e = by_currency.entry(cur.clone()).or_insert((0.0, 0.0, 0));
        e.0 += monthly;
        e.1 += monthly * 12.0;
        e.2 += 1;
        let cat = r.str("category").filter(|s| !s.is_empty()).unwrap_or("Uncategorized").to_string();
        *by_category.entry(cat).or_default().entry(cur.clone()).or_insert(0.0) += monthly;
        if let Some(v) = fx.convert(&cur, monthly) {
            converted_monthly += v;
        } else if !unconverted.contains(&cur) {
            unconverted.push(cur.clone());
        }
        if let Some(days) = r.computed.get("days_until").and_then(Value::as_i64) {
            if days <= 31 {
                upcoming.push(json!({
                    "id": r.id, "name": r.title(), "date": r.computed.get("next_due"), "days": days,
                    "price": r.fm.get("price"), "currency": cur,
                }));
            }
        }
    }
    upcoming.sort_by_key(|v| v["days"].as_i64().unwrap_or(0));
    let currencies: Vec<Value> = by_currency
        .iter()
        .map(|(c, (m, y, n))| json!({"currency": c, "monthly": round2(*m), "yearly": round2(*y), "count": n}))
        .collect();
    let categories: Vec<Value> = by_category
        .iter()
        .map(|(cat, m)| json!({"category": cat, "amounts": m.iter().map(|(c, v)| json!({"currency": c, "monthly": round2(*v)})).collect::<Vec<_>>()}))
        .collect();
    let today = chrono::Local::now().date_naive();
    json!({
        "base_currency": fx.base,
        "display_currency": fx.display,
        "rated_currencies": fx.rates.keys().collect::<Vec<_>>(),
        "active_count": active_count,
        "by_currency": currencies,
        "by_category": categories,
        "total": if unconverted.is_empty() {
            json!({"monthly": round2(converted_monthly), "yearly": round2(converted_monthly * 12.0), "currency": fx.display})
        } else { Value::Null },
        "missing_rates": unconverted,
        "upcoming": upcoming,
        "month": format!("{}-{:02}", today.year(), today.month()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sub(price: f64, cur: &str, period: &str, next: &str) -> Record {
        let fm = json!({"type": "subscription", "name": "S", "price": price, "currency": cur, "billing_period": period, "next_payment": next, "status": "active"});
        Record {
            id: format!("sub-{cur}-{period}"),
            kind: "subscription".into(),
            path: String::new(),
            fm: fm.as_object().unwrap().clone(),
            body: String::new(),
            hash: String::new(),
            mtime: 0,
            project: None,
            computed: Map::new(),
            issues: vec![],
        }
    }

    #[test]
    fn periods_and_currencies() {
        let mut rs = vec![sub(120.0, "USD", "yearly", "2099-01-01"), sub(10.0, "USD", "monthly", "2099-01-01"), sub(9.0, "EUR", "monthly", "2099-01-01")];
        annotate(&mut rs, &Map::new());
        assert_eq!(rs[0].computed["monthly"], 10.0);
        let s = summary(&rs, &Map::new());
        assert_eq!(s["by_currency"][1]["currency"], "USD");
        assert_eq!(s["by_currency"][1]["monthly"], 20.0);
        // EUR has no rate -> no mixed total
        assert!(s["total"].is_null());
        assert_eq!(s["missing_rates"][0], "EUR");
        let cfg = json!({"base_currency": "USD", "exchange_rates": {"EUR": 1.1}}).as_object().unwrap().clone();
        let s = summary(&rs, &cfg);
        assert_eq!(s["total"]["monthly"], 29.9);
    }

    fn with(mut r: Record, extra: Value) -> Record {
        for (k, v) in extra.as_object().unwrap() {
            r.fm.insert(k.clone(), v.clone());
        }
        r
    }

    fn d(s: &str) -> NaiveDate {
        parse_date(s).unwrap()
    }

    fn total(r: &Record, from: &str, to: &str) -> (usize, f64) {
        let p = payments(r, d(from), d(to)).unwrap();
        (p.len(), p.iter().map(|x| x.1).sum())
    }

    #[test]
    fn records_without_dates_behave_as_before() {
        // A subscription from an older workspace: no started / cancelled_on / pauses.
        let mut rs = vec![sub(10.0, "USD", "monthly", "2099-01-01")];
        annotate(&mut rs, &Map::new());
        assert_eq!(rs[0].computed["monthly"], 10.0);
        assert_eq!(rs[0].computed["current"], true);
        assert!(rs[0].computed.get("started").is_none());
        let s = summary(&rs, &Map::new());
        assert_eq!(s["active_count"], 1);
        assert_eq!(s["by_currency"][0]["monthly"], 10.0);
        // Its past spending is unknown and is reported as such instead of being guessed.
        assert!(payments(&rs[0], d("2020-01-01"), d("2020-12-31")).is_none());
        let sp = spend_between(&rs, &Map::new(), d("2020-01-01"), d("2020-12-31"));
        assert_eq!(sp["unknown_start"][0]["id"], rs[0].id);
        assert_eq!(sp["by_currency"].as_array().unwrap().len(), 0);
        assert_eq!(sp["total"]["spent"].to_string(), "0.0"); // not "-0.0"
    }

    #[test]
    fn spending_respects_start_and_cancellation() {
        let r = with(sub(10.0, "USD", "monthly", "2021-03-15"), json!({"started": "2021-03-15", "cancelled_on": "2021-08-15"}));
        // Range starts before the start: payments Mar..Jul 15 (Aug 15 is the cancellation day).
        assert_eq!(total(&r, "2021-01-01", "2021-12-31"), (5, 50.0));
        // Range ends before the cancellation.
        assert_eq!(total(&r, "2021-04-01", "2021-05-31"), (2, 20.0));
        // Range entirely outside.
        assert_eq!(total(&r, "2022-01-01", "2022-12-31"), (0, 0.0));
        // The anchor is next_payment even when it lies far in the future or the past.
        let r = with(sub(10.0, "USD", "monthly", "2030-06-20"), json!({"started": "2021-01-01"}));
        let p = payments(&r, d("2021-01-01"), d("2021-03-31")).unwrap();
        // Billing on the 20th; the sign-up day (Jan 1) is a payment of its own.
        assert_eq!(p.iter().map(|x| fmt_date(x.0)).collect::<Vec<_>>(), vec!["2021-01-01", "2021-01-20", "2021-02-20", "2021-03-20"]);
    }

    #[test]
    fn spending_uses_the_price_of_each_date_and_skips_pauses() {
        let r = with(
            sub(15.0, "USD", "monthly", "2021-01-10"),
            json!({"started": "2021-01-10", "price_history": [{"date": "2021-03-01", "price": 15.0, "previous": 10.0}]}),
        );
        // Jan, Feb at 10; Mar, Apr at 15.
        assert_eq!(total(&r, "2021-01-01", "2021-04-30"), (4, 50.0));
        let r = with(r, json!({"pauses": [{"from": "2021-02-01", "to": "2021-03-20"}, {"from": "2021-06-01"}]}));
        // Feb and Mar skipped; Apr, May paid; open pause from June on.
        assert_eq!(total(&r, "2021-01-01", "2021-12-31"), (3, 40.0));
    }

    #[test]
    fn spending_periods_and_estimated_start() {
        // Yearly billing: a range without the billing date has no payment.
        let y = with(sub(120.0, "USD", "yearly", "2021-05-05"), json!({"started": "2019-05-05"}));
        assert_eq!(total(&y, "2021-06-01", "2022-04-30"), (0, 0.0));
        assert_eq!(total(&y, "2019-01-01", "2021-12-31"), (3, 360.0));
        // Custom interval in days.
        let c = with(sub(3.0, "USD", "custom", "2021-01-01"), json!({"started": "2021-01-01", "billing_interval_days": 10}));
        assert_eq!(total(&c, "2021-01-01", "2021-01-31"), (4, 12.0));
        // Billed on the 31st: no drift after short months.
        let m = with(sub(1.0, "USD", "monthly", "2021-01-31"), json!({"started": "2021-01-31"}));
        let p = payments(&m, d("2021-01-01"), d("2021-04-30")).unwrap();
        assert_eq!(p.iter().map(|x| fmt_date(x.0)).collect::<Vec<_>>(), vec!["2021-01-31", "2021-02-28", "2021-03-31", "2021-04-30"]);
        // No `started`: the oldest price change is used and flagged as an estimate.
        let e = with(sub(2.0, "USD", "monthly", "2021-01-01"), json!({"price_history": [{"date": "2021-02-01", "price": 2.0, "previous": 1.0}]}));
        assert_eq!(effective_start(&e), Some((d("2021-02-01"), true)));
    }

    #[test]
    fn spending_totals_by_currency_month_and_rates() {
        let rs = vec![
            with(sub(10.0, "USD", "monthly", "2021-01-05"), json!({"started": "2021-01-05", "category": "AI"})),
            with(sub(9.0, "EUR", "monthly", "2021-01-07"), json!({"started": "2021-02-07"})),
        ];
        let s = spend_between(&rs, &Map::new(), d("2021-01-01"), d("2021-03-31"));
        assert_eq!(s["by_currency"][1]["spent"], 30.0);
        assert_eq!(s["by_currency"][0]["spent"], 18.0);
        assert!(s["total"].is_null());
        assert_eq!(s["missing_rates"][0], "EUR");
        assert_eq!(s["by_month"].as_array().unwrap().len(), 3);
        assert_eq!(s["by_month"][0]["amounts"].as_array().unwrap().len(), 1);
        let cfg = json!({"base_currency": "USD", "exchange_rates": {"EUR": 2.0}}).as_object().unwrap().clone();
        let s = spend_between(&rs, &cfg, d("2021-01-01"), d("2021-03-31"));
        assert_eq!(s["total"]["spent"], 66.0);
        assert_eq!(s["by_month"][1]["total"]["spent"], 28.0);
        // A future range is planned, not spent.
        let f = vec![with(sub(10.0, "USD", "monthly", "2090-01-05"), json!({"started": "2090-01-05"}))];
        let s = spend_between(&f, &Map::new(), d("2090-01-01"), d("2090-02-28"));
        assert_eq!(s["by_currency"][0]["spent"], 0.0);
        assert_eq!(s["by_currency"][0]["planned"], 20.0);
    }

    #[test]
    fn totals_can_be_shown_in_another_currency() {
        let mut rs = vec![sub(100.0, "USD", "monthly", "2099-01-01")];
        annotate(&mut rs, &Map::new());
        // 1 THB = 0.025 USD, i.e. 1 USD = 40 THB.
        let cfg = json!({"base_currency": "USD", "exchange_rates": {"THB": 0.025}, "display_currency": "THB"}).as_object().unwrap().clone();
        let s = summary(&rs, &cfg);
        assert_eq!(s["total"]["currency"], "THB");
        assert_eq!(s["total"]["monthly"], 4000.0);
        // A display currency without a rate falls back to the base currency.
        let cfg = json!({"base_currency": "USD", "display_currency": "JPY"}).as_object().unwrap().clone();
        let s = summary(&rs, &cfg);
        assert_eq!(s["total"]["currency"], "USD");
        assert_eq!(s["total"]["monthly"], 100.0);
    }

    #[test]
    fn start_date_counts_as_a_payment_when_billing_moved() {
        // Started on the 31st; after February the billing day became the 28th.
        let r = with(sub(10.0, "USD", "monthly", "2021-03-28"), json!({"started": "2021-01-31"}));
        let p = payments(&r, d("2021-01-01"), d("2021-03-31")).unwrap();
        assert_eq!(p.iter().map(|x| fmt_date(x.0)).collect::<Vec<_>>(), vec!["2021-01-31", "2021-02-28", "2021-03-28"]);
        // Aligned schedule: no extra payment.
        let r = with(sub(10.0, "USD", "monthly", "2021-03-31"), json!({"started": "2021-01-31"}));
        assert_eq!(total(&r, "2021-01-01", "2021-03-31"), (3, 30.0));
        // An estimated start (from price history) is not a known sign-up day.
        let e = with(sub(2.0, "USD", "monthly", "2021-03-20"), json!({"price_history": [{"date": "2021-02-01", "price": 2.0, "previous": 2.0}]}));
        let p = payments(&e, d("2021-01-01"), d("2021-03-31")).unwrap();
        assert_eq!(p.iter().map(|x| fmt_date(x.0)).collect::<Vec<_>>(), vec!["2021-02-20", "2021-03-20"]);
    }

    #[test]
    fn old_payments_use_the_rate_of_their_day() {
        let rs = vec![with(sub(100.0, "EUR", "monthly", "2021-01-10"), json!({"started": "2021-01-10"}))];
        // 1 EUR was 1.2 USD until 2021-02-20, then 1.1.
        let cfg = json!({
            "base_currency": "USD", "exchange_rates": {"EUR": 1.1},
            "exchange_rate_history": [{"date": "2021-02-20", "currency": "EUR", "rate": 1.1, "previous": 1.2}],
        });
        let s = spend_between(&rs, cfg.as_object().unwrap(), d("2021-01-01"), d("2021-03-31"));
        // Jan 10 and Feb 10 at 1.2, Mar 10 at 1.1.
        assert_eq!(s["total"]["spent"], 350.0);
        assert_eq!(s["by_month"][0]["total"]["spent"], 120.0);
        assert_eq!(s["by_month"][2]["total"]["spent"], 110.0);
        assert_eq!(s["by_category"][0]["total"]["spent"], 350.0);
        assert_eq!(s["by_currency"][0]["spent"], 300.0);
    }

    fn income(title: &str, amount: f64, cur: &str, received: &str, category: &str) -> Record {
        let mut r = sub(0.0, cur, "monthly", "2099-01-01");
        r.kind = "income".into();
        r.id = format!("income-{received}-{title}");
        r.fm = json!({"type": "income", "title": title, "amount": amount, "currency": cur, "received": received, "category": category}).as_object().unwrap().clone();
        r
    }

    #[test]
    fn income_for_a_period() {
        let mut undated = income("Gift", 5.0, "USD", "2021-01-01", "Other");
        undated.fm.remove("received");
        let rs = vec![
            income("Salary", 1000.0, "USD", "2021-01-05", "Salary"),
            income("Salary", 1000.0, "USD", "2021-02-05", "Salary"),
            income("Invoice", 200.0, "EUR", "2021-02-20", "Freelance"),
            income("Salary", 1000.0, "USD", "2021-04-05", "Salary"), // outside the range
            undated,
            sub(10.0, "USD", "monthly", "2021-01-05"), // not income
        ];
        let s = income_between(&rs, &Map::new(), d("2021-01-01"), d("2021-03-31"));
        assert_eq!(s["entries"], 3);
        assert!(s["total"].is_null());
        assert_eq!(s["missing_rates"][0], "EUR");
        assert_eq!(s["by_month"].as_array().unwrap().len(), 3);
        assert_eq!(s["undated"][0]["title"], "Gift");
        let cfg = json!({"base_currency": "USD", "exchange_rates": {"EUR": 1.5}}).as_object().unwrap().clone();
        let s = income_between(&rs, &cfg, d("2021-01-01"), d("2021-03-31"));
        assert_eq!(s["total"]["amount"], 2300.0);
        assert_eq!(s["by_month"][1]["total"]["amount"], 1300.0);
        assert_eq!(s["by_month"][2]["total"]["amount"], 0.0);
        assert_eq!(s["by_source"][1]["source"], "Salary");
        assert_eq!(s["by_source"][1]["entries"], 2);
        assert_eq!(s["by_category"][0]["category"], "Freelance");
    }

    #[test]
    fn expenses_for_a_period() {
        let expense = |title: &str, amount: f64, cur: &str, paid: &str, category: &str| {
            let mut r = income(title, amount, cur, paid, category);
            r.kind = "expense".into();
            r.id = format!("expense-{paid}-{title}");
            r.fm.remove("received");
            r.fm.insert("type".into(), json!("expense"));
            r.fm.insert("paid".into(), json!(paid));
            r
        };
        let mut undated = expense("Cable", 5.0, "USD", "2021-01-01", "Hardware");
        undated.fm.remove("paid");
        let rs = vec![
            expense("Laptop", 1200.0, "USD", "2021-01-15", "Hardware"),
            expense("Icons", 40.0, "EUR", "2021-02-03", "Assets"),
            expense("Monitor", 300.0, "USD", "2021-02-20", "Hardware"),
            expense("Desk", 250.0, "USD", "2021-05-01", "Hardware"), // outside the range
            undated,
            income("Salary", 1000.0, "USD", "2021-01-05", "Salary"), // not an expense
            with(sub(10.0, "USD", "monthly", "2021-01-05"), json!({"started": "2021-01-05"})), // counted by spend_between
        ];
        let s = expenses_between(&rs, &Map::new(), d("2021-01-01"), d("2021-03-31"));
        assert_eq!(s["entries"], 3);
        assert!(s["total"].is_null());
        assert_eq!(s["missing_rates"][0], "EUR");
        assert_eq!(s["undated"][0]["title"], "Cable");
        let cfg = json!({"base_currency": "USD", "exchange_rates": {"EUR": 1.5}}).as_object().unwrap().clone();
        let s = expenses_between(&rs, &cfg, d("2021-01-01"), d("2021-03-31"));
        assert_eq!(s["total"]["amount"], 1560.0);
        assert_eq!(s["by_month"][1]["total"]["amount"], 360.0);
        assert_eq!(s["by_category"][1]["category"], "Hardware");
        assert_eq!(s["by_category"][1]["total"]["amount"], 1500.0);
        // Income is untouched by expenses.
        assert_eq!(income_between(&rs, &cfg, d("2021-01-01"), d("2021-03-31"))["total"]["amount"], 1000.0);
    }

    #[test]
    fn current_summary_respects_dates() {
        let mut rs = vec![
            with(sub(10.0, "USD", "monthly", "2099-01-01"), json!({"cancelled_on": "2020-01-01"})),
            with(sub(20.0, "USD", "monthly", "2099-01-01"), json!({"started": "2090-01-01"})),
            with(sub(30.0, "USD", "monthly", "2099-01-01"), json!({"started": "2020-01-01", "cancelled_on": "2090-01-01"})),
        ];
        rs[1].id = "b".into();
        rs[2].id = "c".into();
        annotate(&mut rs, &Map::new());
        let s = summary(&rs, &Map::new());
        assert_eq!(s["active_count"], 1);
        assert_eq!(s["by_currency"][0]["monthly"], 30.0);
        assert!(rs[2].computed["paid_total"].as_f64().unwrap() > 0.0);
    }

    #[test]
    fn rolls_past_dates_forward() {
        let mut rs = vec![sub(5.0, "USD", "monthly", "2020-01-15")];
        annotate(&mut rs, &Map::new());
        assert_eq!(rs[0].computed["next_payment_stale"], true);
        let d = rs[0].computed["days_until"].as_i64().unwrap();
        assert!((0..=31).contains(&d));
    }
}

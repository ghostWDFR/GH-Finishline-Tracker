//! Reminders: what the owner should hear about today. Tasks that are due or overdue, and
//! subscription payments that are close.
//!
//! This module only decides what is worth saying. It reads records and returns texts; showing
//! them (`notice.rs`) and remembering which were already shown (`state.rs`) happen elsewhere.

use crate::finance;
use crate::workspace::Record;
use chrono::NaiveDate;

/// What the owner chose in Settings.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub tasks: bool,
    pub payments: bool,
    /// A payment is announced this many days ahead, and once more on its day.
    pub payment_days: i64,
    /// Anonymous mode is on: say how many, never what. The screen may be shared.
    pub private: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Reminder {
    /// Names the reminder and its day, so that it is shown once (see `still_relevant`).
    pub key: String,
    pub title: String,
    pub text: String,
    /// The app section a click on the reminder opens.
    pub view: &'static str,
}

fn date(r: &Record, field: &str) -> Option<NaiveDate> {
    let s = r.str(field)?;
    NaiveDate::parse_from_str(s.get(..10).unwrap_or(s), "%Y-%m-%d").ok()
}

fn count(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// Everything worth a reminder on `today`, in the order it should be shown.
pub fn due(records: &[Record], today: NaiveDate, opt: &Options) -> Vec<Reminder> {
    let mut out = Vec::new();
    if opt.tasks {
        out.extend(tasks(records, today, opt.private));
    }
    if opt.payments {
        out.extend(payments(records, today, opt));
    }
    out
}

/// One reminder a day for all tasks together: a card for every task would bury the screen.
fn tasks(records: &[Record], today: NaiveDate, private: bool) -> Option<Reminder> {
    let open: Vec<(&Record, NaiveDate)> = records
        .iter()
        .filter(|r| r.kind == "task" && !matches!(r.str("status"), Some("done" | "archived")))
        .filter_map(|r| date(r, "due").map(|d| (r, d)))
        .collect();
    let now: Vec<&Record> = open.iter().filter(|(_, d)| *d == today).map(|(r, _)| *r).collect();
    let late = open.iter().filter(|(_, d)| *d < today).count();
    if now.is_empty() && late == 0 {
        return None;
    }
    let mut parts = Vec::new();
    match now.as_slice() {
        [] => {}
        [only] if !private => parts.push(only.title()),
        list => parts.push(format!("{} due today", count(list.len(), "task"))),
    }
    if late > 0 {
        parts.push(if now.is_empty() { format!("{} overdue", count(late, "task")) } else { format!("{late} overdue") });
    }
    Some(Reminder {
        key: format!("tasks:{today}"),
        title: if now.is_empty() { "Overdue tasks".into() } else { "Due today".into() },
        text: parts.join(" · "),
        view: "tasks",
    })
}

fn payments(records: &[Record], today: NaiveDate, opt: &Options) -> Vec<Reminder> {
    let mut found: Vec<(i64, Reminder)> = Vec::new();
    for r in records.iter().filter(|r| r.kind == "subscription" && finance::is_current(r, today)) {
        let Some(day) = r.computed.get("next_due").and_then(|v| v.as_str()).and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()) else {
            continue;
        };
        let days = (day - today).num_days();
        if !(0..=opt.payment_days.max(0)).contains(&days) {
            continue;
        }
        let title = match days {
            0 => "Payment today".to_string(),
            1 => "Payment tomorrow".to_string(),
            n => format!("Payment in {n} days"),
        };
        let text = if opt.private {
            "A subscription payment is coming up.".to_string()
        } else {
            let price = r.fm.get("price").map(|p| p.to_string()).unwrap_or_default();
            format!("{} — {price} {}", r.title(), r.str("currency").unwrap_or("USD").to_uppercase())
        };
        // The day itself has its own key: a payment announced ahead is announced again when it is due.
        let key = format!("payment:{}:{day}{}", r.id, if days == 0 { ":today" } else { "" });
        found.push((days, Reminder { key, title, text, view: "subscriptions" }));
    }
    found.sort_by_key(|(days, _)| *days);
    found.into_iter().map(|(_, r)| r).collect()
}

/// Can the reminder with this key still come up? Keys of past days are forgotten, so the list
/// of shown reminders stays short.
pub fn still_relevant(key: &str, today: NaiveDate) -> bool {
    key.split(':').filter_map(|part| NaiveDate::parse_from_str(part, "%Y-%m-%d").ok()).any(|d| d >= today)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn rec(kind: &str, id: &str, fm: Value, computed: Value) -> Record {
        Record {
            id: id.into(),
            kind: kind.into(),
            path: String::new(),
            fm: fm.as_object().unwrap().clone(),
            body: String::new(),
            hash: String::new(),
            mtime: 0,
            project: None,
            computed: computed.as_object().unwrap().clone(),
            issues: Vec::new(),
        }
    }

    fn task(id: &str, title: &str, status: &str, due: &str) -> Record {
        rec("task", id, json!({"title": title, "status": status, "due": due}), json!({}))
    }

    fn day(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    const ALL: Options = Options { tasks: true, payments: true, payment_days: 2, private: false };

    #[test]
    fn tasks_come_as_one_reminder_a_day() {
        let today = day("2026-03-10");
        let one = [task("a", "Ship the build", "todo", "2026-03-10"), task("b", "Closed", "done", "2026-03-10"), task("c", "Later", "todo", "2026-03-12")];
        let r = due(&one, today, &ALL);
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].key.as_str(), r[0].title.as_str(), r[0].text.as_str(), r[0].view), ("tasks:2026-03-10", "Due today", "Ship the build", "tasks"));

        let many = [task("a", "A", "todo", "2026-03-10"), task("b", "B", "in_progress", "2026-03-10"), task("c", "C", "blocked", "2026-03-01")];
        assert_eq!(due(&many, today, &ALL)[0].text, "2 tasks due today · 1 overdue");

        let late = [task("c", "C", "todo", "2026-03-01")];
        let r = due(&late, today, &ALL);
        assert_eq!((r[0].title.as_str(), r[0].text.as_str()), ("Overdue tasks", "1 task overdue"));

        assert!(due(&[task("d", "D", "archived", "2026-03-01")], today, &ALL).is_empty());
        assert!(due(&one, today, &Options { tasks: false, ..ALL }).is_empty());
    }

    #[test]
    fn payments_are_announced_ahead_and_on_the_day() {
        let sub = |next: &str| rec("subscription", "sub-x", json!({"name": "Hosting", "price": 12.5, "currency": "eur", "status": "active"}), json!({"next_due": next}));
        let today = day("2026-03-10");
        let ahead = due(&[sub("2026-03-12")], today, &ALL);
        assert_eq!((ahead[0].key.as_str(), ahead[0].title.as_str(), ahead[0].text.as_str()), ("payment:sub-x:2026-03-12", "Payment in 2 days", "Hosting — 12.5 EUR"));
        assert_eq!(due(&[sub("2026-03-11")], today, &ALL)[0].title, "Payment tomorrow");
        let now = due(&[sub("2026-03-10")], today, &ALL);
        assert_eq!((now[0].key.as_str(), now[0].title.as_str(), now[0].view), ("payment:sub-x:2026-03-10:today", "Payment today", "subscriptions"));
        // Too far ahead, switched off, or a subscription that is not paid for any more.
        assert!(due(&[sub("2026-03-13")], today, &ALL).is_empty());
        assert!(due(&[sub("2026-03-10")], today, &Options { payments: false, ..ALL }).is_empty());
        let mut paused = sub("2026-03-10");
        paused.fm.insert("status".into(), json!("paused"));
        assert!(due(&[paused], today, &ALL).is_empty());
    }

    #[test]
    fn anonymous_mode_gives_no_names() {
        let today = day("2026-03-10");
        let records = [
            task("a", "Secret plan", "todo", "2026-03-10"),
            rec("subscription", "sub-x", json!({"name": "Secret tool", "price": 9, "status": "active"}), json!({"next_due": "2026-03-10"})),
        ];
        let r = due(&records, today, &Options { private: true, ..ALL });
        assert_eq!(r[0].text, "1 task due today");
        assert_eq!(r[1].text, "A subscription payment is coming up.");
        assert!(r.iter().all(|x| !x.text.contains("Secret")));
    }

    #[test]
    fn keys_of_past_days_are_forgotten() {
        let today = day("2026-03-10");
        assert!(still_relevant("tasks:2026-03-10", today));
        assert!(!still_relevant("tasks:2026-03-09", today));
        assert!(still_relevant("payment:sub-x:2026-03-12", today));
        assert!(!still_relevant("payment:sub-x:2026-03-09:today", today));
        assert!(!still_relevant("something else", today));
    }
}

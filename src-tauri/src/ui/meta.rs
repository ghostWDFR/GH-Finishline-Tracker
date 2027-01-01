//! What records look like on screen: names and colours of statuses, dates and money in the
//! language of the interface.

use super::theme::{c, mix};
use super::tr::{capital, lang, noun, tr, Lang};
use crate::workspace::Record;
use chrono::{Datelike, Local, NaiveDate};
use egui::Color32;
use serde_json::Value;

pub const TASK_STATUSES: [&str; 7] = ["backlog", "todo", "in_progress", "blocked", "review", "done", "archived"];
pub const TASK_PRIORITIES: [&str; 5] = ["critical", "high", "medium", "low", "someday"];
pub const PROJECT_STATUSES: [&str; 7] = ["idea", "active", "paused", "blocked", "done", "abandoned", "archived"];
pub const PROJECT_PRIORITIES: [&str; 4] = ["P1", "P2", "P3", "P4"];
pub const STAGES: [&str; 7] = ["concept", "prototype", "vertical-slice", "alpha", "beta", "release-candidate", "released"];
pub const EFFORTS: [&str; 5] = ["S", "M", "L", "XL", "unknown"];
pub const COMPLEXITIES: [&str; 5] = ["low", "medium", "high", "very-high", "unknown"];
pub const SUB_STATUSES: [&str; 4] = ["active", "paused", "cancelled", "archived"];
pub const BILLING: [&str; 5] = ["weekly", "monthly", "quarterly", "yearly", "custom"];
/// Preset colours of a task card (`color` in the task file); fixed by the schema.
pub const TASK_COLORS: [&str; 7] = ["red", "orange", "yellow", "green", "blue", "violet", "gray"];
/// Preset icons of a task (`icon` in the task file); fixed by the schema, drawn by `icons::task`.
pub const TASK_ICONS: [&str; 24] = [
    "bug", "fix", "feature", "idea", "code", "test", "docs", "design", "art", "audio", "video", "data", "build", "release", "research", "review", "security", "speed", "money", "chat", "question", "star",
    "flag", "web",
];
pub const TASK_REPEATS: [&str; 4] = ["daily", "weekly", "monthly", "yearly"];
/// Fields of an agent's claim on a task (`claim_task`); the owner's Release clears them all.
pub const CLAIM_FIELDS: [&str; 5] = ["claimed_by", "claim_label", "claimed_at", "claim_until", "claim"];

/// A value of a file with no name here (written by hand or by another program) is shown as it is.
fn known(value: &str, text: Option<&'static str>) -> String {
    text.map(str::to_string).unwrap_or_else(|| value.to_string())
}

pub fn status_label(s: &str) -> String {
    known(
        s,
        Some(match s {
            "backlog" => tr("Backlog"),
            "todo" => tr("To do"),
            "in_progress" => tr("In progress"),
            "blocked" => tr("Blocked"),
            "review" => tr("Review"),
            "done" => tr("Done"),
            "archived" => tr("Archived"),
            "idea" => tr("Idea"),
            "active" => tr("Active"),
            "paused" => tr("Paused"),
            "abandoned" => tr("Abandoned"),
            "cancelled" => tr("Cancelled"),
            "planned" => tr("Planned"),
            "dropped" => tr("Dropped"),
            _ => return s.to_string(),
        }),
    )
}

pub fn status_color(s: &str) -> Color32 {
    let p = c();
    match s {
        "todo" | "paused" => p.muted,
        "in_progress" => p.accent,
        "blocked" => p.p1,
        "review" | "idea" => p.violet,
        "done" | "active" => p.ok,
        _ => p.faint,
    }
}

pub fn priority_label(s: &str) -> String {
    known(
        s,
        match s {
            "critical" => Some(tr("Critical")),
            "high" => Some(tr("High")),
            "medium" => Some(tr("Medium")),
            "low" => Some(tr("Low")),
            "someday" => Some(tr("Someday")),
            _ => None,
        },
    )
}

/// Colours of task priorities and of project priorities (P1 to P4).
pub fn priority_color(s: &str) -> Color32 {
    let p = c();
    match s {
        "critical" | "P1" => p.p1,
        "high" => p.orange,
        "medium" | "P3" => p.p3,
        "low" => p.muted,
        "P2" => p.accent,
        "P4" => p.p4,
        _ => p.faint,
    }
}

pub fn project_priority_label(s: &str) -> String {
    known(
        s,
        match s {
            "P1" => Some(tr("Focus now")),
            "P2" => Some(tr("Next")),
            "P3" => Some(tr("Later")),
            "P4" => Some(tr("Parked")),
            _ => None,
        },
    )
}

pub fn effort_label(s: &str) -> String {
    known(
        s,
        match s {
            "S" => Some(tr("≤ 1 week")),
            "M" => Some(tr("1–4 weeks")),
            "L" => Some(tr("1–3 months")),
            "XL" => Some(tr("3+ months")),
            "unknown" => Some(tr("Unknown")),
            _ => None,
        },
    )
}

pub fn complexity_label(s: &str) -> String {
    known(
        s,
        match s {
            "low" => Some(tr("low")),
            "medium" => Some(tr("medium")),
            "high" => Some(tr("high")),
            "very-high" => Some(tr("very-high")),
            "unknown" => Some(tr("unknown")),
            _ => None,
        },
    )
}

pub fn complexity_color(s: &str) -> Color32 {
    let p = c();
    match s {
        "low" => p.ok,
        "medium" => p.accent,
        "high" => p.orange,
        "very-high" => p.p1,
        _ => p.faint,
    }
}

pub fn stage_label(s: &str) -> String {
    known(
        s,
        match s {
            "concept" => Some(tr("concept")),
            "prototype" => Some(tr("prototype")),
            "vertical-slice" => Some(tr("vertical-slice")),
            "alpha" => Some(tr("alpha")),
            "beta" => Some(tr("beta")),
            "release-candidate" => Some(tr("release-candidate")),
            "released" => Some(tr("released")),
            _ => None,
        },
    )
}

pub fn billing_label(s: &str) -> String {
    known(
        s,
        match s {
            "weekly" => Some(tr("weekly")),
            "monthly" => Some(tr("monthly")),
            "quarterly" => Some(tr("quarterly")),
            "yearly" => Some(tr("yearly")),
            "custom" => Some(tr("custom")),
            _ => None,
        },
    )
}

/// Names of the record types.
pub fn type_label(s: &str) -> String {
    known(
        s,
        match s {
            "project" => Some(tr("project")),
            "task" => Some(tr("task")),
            "group" => Some(tr("group")),
            "subscription" => Some(tr("subscription")),
            "income" => Some(tr("income")),
            "expense" => Some(tr("expense")),
            "milestone" => Some(tr("milestone")),
            "report" => Some(tr("report")),
            "doc" => Some(tr("doc")),
            "note" => Some(tr("note")),
            _ => None,
        },
    )
}

pub fn repeat_label(s: &str) -> Option<&'static str> {
    Some(match s {
        "daily" => tr("Every day"),
        "weekly" => tr("Every week"),
        "monthly" => tr("Every month"),
        "yearly" => tr("Every year"),
        _ => return None,
    })
}

/// A preset colour by its name; each is a colour of the current theme, so a card stays readable.
pub fn task_color(s: &str) -> Option<Color32> {
    let p = c();
    Some(match s {
        "red" => p.p1,
        "orange" => p.orange,
        "yellow" => p.accent,
        "green" => p.ok,
        "blue" => p.p3,
        "violet" => p.violet,
        "gray" => p.p4,
        _ => return None,
    })
}

pub fn task_color_label(s: &str) -> &'static str {
    match s {
        "red" => tr("Red"),
        "orange" => tr("Orange"),
        "yellow" => tr("Yellow"),
        "green" => tr("Green"),
        "blue" => tr("Blue"),
        "violet" => tr("Violet"),
        _ => tr("Gray"),
    }
}

pub fn task_icon_label(s: &str) -> &'static str {
    match s {
        "bug" => tr("Bug"),
        "fix" => tr("Fix"),
        "feature" => tr("Feature"),
        "idea" => tr("Idea"),
        "code" => tr("Code"),
        "test" => tr("Test"),
        "docs" => tr("Docs"),
        "design" => tr("Design"),
        "art" => tr("Art"),
        "audio" => tr("Audio"),
        "video" => tr("Video"),
        "data" => tr("Data"),
        "build" => tr("Build"),
        "release" => tr("Release"),
        "research" => tr("Research"),
        "review" => tr("Review"),
        "security" => tr("Security"),
        "speed" => tr("Speed"),
        "money" => tr("Money"),
        "chat" => tr("Discussion"),
        "question" => tr("Question"),
        "star" => tr("Important"),
        "flag" => tr("Milestone"),
        _ => tr("Web"),
    }
}

/// Background and border of a painted task card: the colour mixed into the card's own surface.
pub fn card_paint(t: &Record) -> Option<(Color32, Color32)> {
    let color = task_color(text(t, "color"))?;
    Some((mix(color, 0.17, c().surface), mix(color, 0.42, c().line)))
}

// ---------------------------------------------------------------- fields

/// A text field of a record, "" when it is not there.
pub fn text<'a>(r: &'a Record, key: &str) -> &'a str {
    r.str(key).unwrap_or("")
}

/// Any simple field as text (a number too), "" when it is not there.
pub fn any_text(r: &Record, key: &str) -> String {
    match r.fm.get(key) {
        Some(Value::String(s)) => s.clone(),
        None | Some(Value::Null) => String::new(),
        Some(v) => v.to_string(),
    }
}

pub fn num(r: &Record, key: &str) -> Option<f64> {
    match r.fm.get(key)? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

pub fn list<'a>(r: &'a Record, key: &str) -> Vec<&'a str> {
    r.fm.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default()
}

pub fn or<'a>(s: &'a str, other: &'a str) -> &'a str {
    if s.is_empty() {
        other
    } else {
        s
    }
}

pub fn task_status(t: &Record) -> &str {
    or(text(t, "status"), "todo")
}

pub fn is_open(t: &Record) -> bool {
    !matches!(text(t, "status"), "done" | "archived")
}

pub fn is_overdue(t: &Record) -> bool {
    let due = text(t, "due");
    is_open(t) && day(due).is_some_and(|d| d < today())
}

pub fn task_rank(t: &Record) -> usize {
    TASK_PRIORITIES.iter().position(|p| *p == text(t, "priority")).unwrap_or(9)
}

pub fn finish_score(p: &Record) -> f64 {
    p.computed.get("finish_score").and_then(Value::as_f64).unwrap_or(0.0)
}

/// By priority, then the closest to the finish line.
pub fn sort_projects<R: AsRef<Record>>(list: &mut [R]) {
    list.sort_by(|a, b| {
        let (a, b) = (a.as_ref(), b.as_ref());
        or(text(a, "priority"), "P9").cmp(or(text(b, "priority"), "P9")).then(finish_score(b).total_cmp(&finish_score(a)))
    });
}

pub fn project_repos(p: &Record) -> Vec<&str> {
    p.computed.get("repositories").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default()
}

pub fn norm_repo(p: &str) -> String {
    p.trim().replace('\\', "/").trim_end_matches('/').to_lowercase()
}

/// What a linked repository is called on screen: the name the owner gave it, otherwise the
/// project's name, or the folder's name when the project has several. Worked out by the core
/// (`repository_labels`), so the program and agents always see the same name.
pub fn repo_label(p: &Record, path: &str) -> String {
    let want = norm_repo(path);
    p.computed
        .get("repository_labels")
        .and_then(Value::as_object)
        .and_then(|m| m.iter().find(|(k, _)| norm_repo(k) == want))
        .and_then(|(_, v)| v.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| p.title())
}

/// The name the owner gave to a repository, or "" when it is shown by a fallback name.
pub fn repo_custom_name(p: &Record, path: &str) -> String {
    let want = norm_repo(path);
    p.fm.get("repository_names").and_then(Value::as_object).and_then(|m| m.iter().find(|(k, _)| norm_repo(k) == want)).and_then(|(_, v)| v.as_str()).unwrap_or("").trim().to_string()
}

/// `repository_names` of a project without the entry for `path`; null when nothing is left.
pub fn repo_names_without(p: &Record, path: &str) -> Value {
    let want = norm_repo(path);
    let rest: serde_json::Map<String, Value> =
        p.fm.get("repository_names").and_then(Value::as_object).map(|m| m.iter().filter(|(k, _)| norm_repo(k) != want).map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
    if rest.is_empty() {
        Value::Null
    } else {
        Value::Object(rest)
    }
}

/// The agent working on a task and until when, while its claim runs. A claim whose end has passed
/// is free (the agent stopped or crashed) and is not shown.
pub fn claim_of(t: &Record) -> Option<(String, String)> {
    let until = text(t, "claim_until");
    if text(t, "claim").is_empty() || until.is_empty() || until <= crate::fsutil::now_iso().as_str() {
        return None;
    }
    let clock = until.get(11..16).unwrap_or(until);
    let time = if day(until) == Some(today()) { clock.to_string() } else { format!("{} {clock}", num_date(until)) };
    Some((or(text(t, "claimed_by"), "Agent").to_string(), time))
}

// ---------------------------------------------------------------- dates

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

/// The day of a date or time written as `YYYY-MM-DD…`.
pub fn day(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s.get(..10)?, "%Y-%m-%d").ok()
}

pub fn iso(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

/// The day of a file time (`Record::mtime`).
pub fn day_of_ms(ms: i64) -> NaiveDate {
    chrono::DateTime::from_timestamp_millis(ms).map(|t| t.with_timezone(&Local).date_naive()).unwrap_or_else(today)
}

pub fn add_months(d: NaiveDate, n: i32) -> NaiveDate {
    let m = d.year() * 12 + d.month0() as i32 + n;
    NaiveDate::from_ymd_opt(m.div_euclid(12), m.rem_euclid(12) as u32 + 1, 1).unwrap_or(d)
}

const MONTHS: [[&str; 12]; 5] = [
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
    ["январь", "февраль", "март", "апрель", "май", "июнь", "июль", "август", "сентябрь", "октябрь", "ноябрь", "декабрь"],
    ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"],
    ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"],
    ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"],
];
const MONTHS_SHORT: [[&str; 12]; 5] = [
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
    ["янв.", "февр.", "мар.", "апр.", "мая", "июн.", "июл.", "авг.", "сент.", "окт.", "нояб.", "дек."],
    ["Jan.", "Feb.", "März", "Apr.", "Mai", "Juni", "Juli", "Aug.", "Sept.", "Okt.", "Nov.", "Dez."],
    ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."],
    ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic"],
];
const WEEKDAYS: [[&str; 7]; 5] = [
    ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
    ["пн", "вт", "ср", "чт", "пт", "сб", "вс"],
    ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"],
    ["lun.", "mar.", "mer.", "jeu.", "ven.", "sam.", "dim."],
    ["lun", "mar", "mié", "jue", "vie", "sáb", "dom"],
];

/// "Mon" … "Sun", Monday first.
pub fn weekday(i: usize) -> &'static str {
    WEEKDAYS[lang() as usize][i % 7]
}

/// "Jan" for 0 … "Dec" for 11.
pub fn month_short(m0: usize) -> &'static str {
    match (lang(), m0 % 12) {
        (Lang::Ru, 4) => "май",
        (l, m) => MONTHS_SHORT[l as usize][m],
    }
}

/// "January 2027", with a capital letter in every language.
pub fn month_year(d: NaiveDate) -> String {
    let m = capital(MONTHS[lang() as usize][d.month0() as usize]);
    match lang() {
        Lang::Es => format!("{m} de {}", d.year()),
        Lang::Ru => format!("{m} {} г.", d.year()),
        _ => format!("{m} {}", d.year()),
    }
}

/// "Jan 5", "5 янв."
pub fn month_day(d: NaiveDate) -> String {
    let m = MONTHS_SHORT[lang() as usize][d.month0() as usize];
    match lang() {
        Lang::En => format!("{m} {}", d.day()),
        Lang::De => format!("{}. {m}", d.day()),
        _ => format!("{} {m}", d.day()),
    }
}

/// "Jan 5, 2027", "5 янв. 2027 г."
pub fn month_day_year(d: NaiveDate) -> String {
    match lang() {
        Lang::En => format!("{}, {}", month_day(d), d.year()),
        Lang::Ru => format!("{} {} г.", month_day(d), d.year()),
        _ => format!("{} {}", month_day(d), d.year()),
    }
}

/// The exact day in numbers, DD.MM.YYYY, whatever the language. Every date the interface writes in
/// words or as "in 3 days" carries it too, so the day, month and year can always be read directly.
pub fn num_date(s: &str) -> String {
    day(s).map(num_day).unwrap_or_else(|| s.to_string())
}

pub fn num_day(d: NaiveDate) -> String {
    d.format("%d.%m.%Y").to_string()
}

/// A date in words with its numbers after it: "tomorrow · 20.12.2026".
pub fn with_num(words: &str, d: NaiveDate) -> String {
    format!("{words} · {}", num_day(d))
}

/// "yesterday", "in 5 days", "3 days ago"; a date two weeks ahead and later is named.
pub fn rel_words(s: &str) -> String {
    let Some(d) = day(s) else { return s.to_string() };
    let n = (d - today()).num_days();
    if n >= 14 {
        return month_day(d);
    }
    let l = lang() as usize;
    match n {
        0 => ["today", "сегодня", "heute", "aujourd’hui", "hoy"][l].into(),
        1 => ["tomorrow", "завтра", "morgen", "demain", "mañana"][l].into(),
        -1 => ["yesterday", "вчера", "gestern", "hier", "ayer"][l].into(),
        2 if l > 0 => ["", "послезавтра", "übermorgen", "après-demain", "pasado mañana"][l].into(),
        -2 if l > 0 => ["", "позавчера", "vorgestern", "avant-hier", "anteayer"][l].into(),
        _ => {
            let k = n.abs();
            let days = noun(k, "day");
            match (lang(), n > 0) {
                (Lang::En, true) => format!("in {k} {days}"),
                (Lang::En, false) => format!("{k} {days} ago"),
                (Lang::Ru, true) => format!("через {k} {days}"),
                (Lang::Ru, false) => format!("{k} {days} назад"),
                (Lang::De, true) => format!("in {k} Tagen"),
                (Lang::De, false) => format!("vor {k} Tagen"),
                (Lang::Fr, true) => format!("dans {k} {days}"),
                (Lang::Fr, false) => format!("il y a {k} {days}"),
                (Lang::Es, true) => format!("dentro de {k} {days}"),
                (Lang::Es, false) => format!("hace {k} {days}"),
            }
        }
    }
}

/// "tomorrow · 20.12.2026", "" for no date.
pub fn rel_day(s: &str) -> String {
    day(s).map(|d| with_num(&rel_words(s), d)).unwrap_or_else(|| s.to_string())
}

/// "Jan 5 · 05.01.2027", with the year in words when it is not this one.
pub fn short_date(s: &str) -> String {
    day(s).map(|d| with_num(&if d.year() == today().year() { month_day(d) } else { month_day_year(d) }, d)).unwrap_or_else(|| s.to_string())
}

// ---------------------------------------------------------------- numbers

/// A number as the language writes it: 1,234.5 or 1 234,5.
pub fn number(v: f64, decimals: usize) -> String {
    let (group, point) = match lang() {
        Lang::En => (",", "."),
        Lang::Ru => ("\u{a0}", ","),
        Lang::De | Lang::Es => (".", ","),
        Lang::Fr => ("\u{202f}", ","),
    };
    let text = format!("{:.decimals$}", v.abs());
    let (whole, rest) = text.split_once('.').unwrap_or((&text, ""));
    let mut out = String::new();
    // Spanish writes four digits without a separator.
    let grouped = !(lang() == Lang::Es && whole.len() <= 4);
    for (i, ch) in whole.chars().enumerate() {
        if grouped && i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push_str(group);
        }
        out.push(ch);
    }
    if !rest.is_empty() {
        out.push_str(point);
        out.push_str(rest);
    }
    if v < 0.0 && out.chars().any(|c| c.is_ascii_digit() && c != '0') {
        out.insert(0, '-');
    }
    out
}

/// An amount with its currency: "$12.50", "12,50 €".
pub fn money(amount: f64, currency: &str) -> String {
    let code = currency.to_uppercase();
    let sign = match code.as_str() {
        "USD" => "$",
        "EUR" => "€",
        "GBP" => "£",
        "RUB" => "₽",
        "UAH" => "₴",
        "KZT" => "₸",
        "JPY" => "¥",
        "CNY" => "CN¥",
        "INR" => "₹",
        "KRW" => "₩",
        "TRY" => "₺",
        "PLN" => "zł",
        "BRL" => "R$",
        "CAD" => "CA$",
        "AUD" => "A$",
        other => other,
    };
    let cents = (amount * 100.0).round() / 100.0;
    let text = number(cents, if cents.fract() == 0.0 { 0 } else { 2 });
    if lang() != Lang::En || sign == "zł" {
        return format!("{text}\u{a0}{sign}");
    }
    let space = if sign.chars().all(|c| c.is_ascii_alphabetic()) { "\u{a0}" } else { "" };
    match text.strip_prefix('-') {
        Some(t) => format!("-{sign}{space}{t}"),
        None => format!("{sign}{space}{text}"),
    }
}

#[cfg(test)]
mod tests {
    use super::super::tr::apply;
    use super::*;

    #[test]
    fn money_in_every_language() {
        apply("en");
        assert_eq!(money(1234.5, "USD"), "$1,234.50");
        assert_eq!(money(-20.0, "EUR"), "-€20");
        assert_eq!(money(5.0, "CHF"), "CHF\u{a0}5");
        apply("ru");
        assert_eq!(money(1234567.0, "RUB"), "1\u{a0}234\u{a0}567\u{a0}₽");
        apply("es");
        assert_eq!(money(1234.5, "EUR"), "1234,50\u{a0}€");
        apply("en");
    }

    #[test]
    fn dates_in_words_carry_their_numbers() {
        apply("en");
        let t = today();
        assert_eq!(rel_day(&iso(t)), format!("today · {}", num_day(t)));
        assert_eq!(rel_words(&iso(t + chrono::Days::new(5))), "in 5 days");
        assert_eq!(rel_words(&iso(t - chrono::Days::new(3))), "3 days ago");
        apply("ru");
        assert_eq!(rel_words(&iso(t + chrono::Days::new(5))), "через 5 дней");
        assert_eq!(rel_words(&iso(t - chrono::Days::new(1))), "вчера");
        apply("en");
        assert_eq!(rel_day(""), "");
        assert_eq!(add_months(NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(), 2), NaiveDate::from_ymd_opt(2027, 2, 1).unwrap());
    }
}

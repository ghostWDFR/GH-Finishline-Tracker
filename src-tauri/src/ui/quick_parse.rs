//! One line of the quick entry window, read into a task: "fix the export !high @my-game tomorrow #ui".
//!
//! - `!word` sets the priority: any start of critical, high, medium, low, someday (`!h`, `!crit`).
//! - `@word` sets the project: its id, or the start of its name written without spaces (`@my-ga`).
//! - `#word` adds a tag.
//! - A due date: `today`, `tomorrow`, a weekday (`fri`, `friday`: the next one), `2026-12-24`, or
//!   `24.12` (this year, or the next when the day has passed). Russian words work too.
//! - Everything else is the title.

use super::meta::{iso, or, text, TASK_PRIORITIES};
use super::store::Rec;
use chrono::{Datelike, Days, NaiveDate};

#[derive(Default)]
pub struct QuickTask {
    pub title: String,
    pub priority: Option<&'static str>,
    pub project: Option<Rec>,
    /// `@word` that names no project: shown, so a typo is not saved as a global task unnoticed.
    pub unknown_project: Option<String>,
    pub tags: Vec<String>,
    pub due: Option<String>,
}

/// A name without spaces, signs and case, so `@mygame` and `@my-game` both find "My Game".
fn slug(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Days from Monday.
fn weekday(w: &str) -> Option<u32> {
    Some(match w {
        "mon" | "monday" | "пн" | "понедельник" => 0,
        "tue" | "tuesday" | "вт" | "вторник" => 1,
        "wed" | "wednesday" | "ср" | "среда" => 2,
        "thu" | "thursday" | "чт" | "четверг" => 3,
        "fri" | "friday" | "пт" | "пятница" => 4,
        "sat" | "saturday" | "сб" | "суббота" => 5,
        "sun" | "sunday" | "вс" | "воскресенье" => 6,
        _ => return None,
    })
}

/// A word that is a due date, as YYYY-MM-DD.
fn due_of(word: &str, today: NaiveDate) -> Option<String> {
    let w = word.to_lowercase();
    match w.as_str() {
        "today" | "сегодня" => return Some(iso(today)),
        "tomorrow" | "завтра" => return Some(iso(today + Days::new(1))),
        _ => {}
    }
    if let Some(d) = weekday(&w) {
        let ahead = (d + 7 - today.weekday().num_days_from_monday()) % 7;
        return Some(iso(today + Days::new(if ahead == 0 { 7 } else { ahead as u64 })));
    }
    if w.len() == 10 {
        if let Ok(d) = NaiveDate::parse_from_str(&w, "%Y-%m-%d") {
            return Some(iso(d));
        }
    }
    let (d, m) = w.split_once('.')?;
    if d.len() > 2 || m.len() > 2 {
        return None;
    }
    let (d, m) = (d.parse().ok()?, m.parse().ok()?);
    let date = NaiveDate::from_ymd_opt(today.year(), m, d)?;
    if date < today {
        return NaiveDate::from_ymd_opt(today.year() + 1, m, d).map(iso);
    }
    Some(iso(date))
}

/// Projects a `@word` can mean, the best first: the exact id, the exact name, then the ones whose
/// id or name starts with it, then the ones whose name contains it. An empty word lists them all.
pub fn project_matches(word: &str, projects: &[Rec]) -> Vec<Rec> {
    let w = word.to_lowercase();
    let s = slug(word);
    let score = |p: &Rec| {
        let name = slug(&p.title());
        let id = p.id.to_lowercase();
        Some(match () {
            _ if w.is_empty() => 4,
            _ if id == w => 0,
            _ if name == s => 1,
            _ if name.starts_with(&s) || id.starts_with(&w) => 2,
            _ if !s.is_empty() && name.contains(&s) => 3,
            _ => return None,
        })
    };
    let mut found: Vec<(i32, Rec)> = projects.iter().filter_map(|p| score(p).map(|k| (k, p.clone()))).collect();
    found.sort_by_key(|(k, _)| *k);
    found.into_iter().map(|(_, p)| p).collect()
}

pub fn parse(line: &str, projects: &[Rec], today: NaiveDate) -> QuickTask {
    let mut out = QuickTask::default();
    let mut words = Vec::new();
    for word in line.split_whitespace() {
        let mut ch = word.chars();
        let (sign, rest) = (ch.next(), ch.as_str());
        if !rest.is_empty() {
            match sign {
                Some('!') => {
                    if let Some(p) = TASK_PRIORITIES.iter().find(|x| x.starts_with(&rest.to_lowercase())) {
                        out.priority = Some(p);
                        continue;
                    }
                }
                Some('@') => {
                    out.project = project_matches(rest, projects).into_iter().next().or(out.project);
                    let known = out.project.as_ref().is_some_and(|_| !project_matches(rest, projects).is_empty());
                    out.unknown_project = (!known).then(|| rest.to_string());
                    continue;
                }
                Some('#') => {
                    if !out.tags.iter().any(|t| t == rest) {
                        out.tags.push(rest.to_string());
                    }
                    continue;
                }
                _ => {}
            }
        }
        match due_of(word, today) {
            Some(d) => out.due = Some(d),
            None => words.push(word),
        }
    }
    out.title = words.join(" ");
    out
}

/// Active projects first: they are the ones a quick task is most likely for.
pub fn quick_projects(mut projects: Vec<Rec>) -> Vec<Rec> {
    projects.sort_by_key(|p| or(text(p, "status"), "active") != "active");
    projects
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn project(id: &str, title: &str) -> Rec {
        let fm = serde_json::json!({"title": title}).as_object().unwrap().clone();
        Arc::new(crate::workspace::Record { id: id.into(), kind: "project".into(), path: String::new(), fm, body: String::new(), hash: String::new(), mtime: 0, project: None, computed: Default::default(), issues: vec![] })
    }

    #[test]
    fn a_line_becomes_a_task() {
        let list = [project("my-game", "My Game"), project("site", "Web site")];
        // A Saturday.
        let day = NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
        let t = parse("fix the export !hi @myga завтра #ui #ui", &list, day);
        assert_eq!(t.title, "fix the export");
        assert_eq!(t.priority, Some("high"));
        assert_eq!(t.project.unwrap().id, "my-game");
        assert_eq!(t.due.as_deref(), Some("2027-01-03"));
        assert_eq!(t.tags, ["ui"]);
        assert_eq!(parse("a @nope", &list, day).unknown_project.as_deref(), Some("nope"));
        assert_eq!(parse("a fri", &list, day).due.as_deref(), Some("2027-01-08"));
        assert_eq!(parse("a sat", &list, day).due.as_deref(), Some("2027-01-09"));
        assert_eq!(parse("a 1.1", &list, day).due.as_deref(), Some("2028-01-01"));
        assert_eq!(parse("version 1.13", &list, day).title, "version 1.13");
    }
}

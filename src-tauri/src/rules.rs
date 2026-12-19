//! "If - then" rules: changes the program makes by itself when something happens in the
//! workspace. They are kept in one Markdown file in the workspace, `Rules.md`, so they travel with
//! it, can be read and edited like any other file, and are off until the owner switches one on:
//!
//! ```yaml
//! ---
//! type: rules
//! rules:
//!   - when: all_milestone_tasks_done
//!     then: close_milestone
//!   - when: task_overdue
//!     then: raise_priority
//! ---
//! ```
//!
//! Only the pairs in `KNOWN` do something; any other entry is reported, never guessed at. Every
//! change goes through `Workspace::update` (the write lock, unknown fields kept), and the program
//! writes it to the agent log under the name "Rules".

use crate::frontmatter as fm;
use crate::workspace::{Record, Workspace};
use anyhow::Result;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

/// The file of the rules, in the workspace root.
pub const FILE: &str = "Rules.md";

/// The rules the program knows: (when, then, what it does in words).
pub const KNOWN: &[(&str, &str, &str)] = &[
    ("all_milestone_tasks_done", "close_milestone", "When every task of a milestone is done, the milestone is set to done."),
    ("task_overdue", "raise_priority", "When a task is past its due date, its priority goes one step up, once, with a notice."),
];

/// Task field that remembers the day a rule raised the priority, so it is raised only once.
pub const RAISED_FIELD: &str = "priority_raised";

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RuleState {
    pub when: String,
    pub then: String,
    pub on: bool,
    pub text: String,
}

/// The rules of `Rules.md`: every known rule with whether it is on, and the entries that name no
/// known rule.
pub fn read(ws: &Workspace) -> (Vec<RuleState>, Vec<String>) {
    let text = std::fs::read_to_string(ws.root.join(FILE)).unwrap_or_default();
    let entries: Vec<(String, String)> = fm::split(&text)
        .yaml
        .and_then(|y| fm::parse_yaml(y).ok())
        .and_then(|m| m.get("rules").and_then(Value::as_array).cloned())
        .unwrap_or_default()
        .iter()
        .map(|r| (r.get("when").and_then(Value::as_str).unwrap_or("").to_string(), r.get("then").and_then(Value::as_str).unwrap_or("").to_string()))
        .collect();
    let rules = KNOWN
        .iter()
        .map(|(w, t, text)| RuleState { when: (*w).into(), then: (*t).into(), on: entries.iter().any(|(a, b)| a == w && b == t), text: (*text).into() })
        .collect();
    let unknown = entries
        .iter()
        .filter(|(a, b)| !KNOWN.iter().any(|(w, t, _)| w == a && t == b))
        .map(|(a, b)| format!("unknown rule: when `{a}` then `{b}`; known rules: {}", KNOWN.iter().map(|(w, t, _)| format!("{w} → {t}")).collect::<Vec<_>>().join(", ")))
        .collect();
    (rules, unknown)
}

/// Switches one known rule on or off. Only the `rules` key of the file is written: the rest of
/// it (other keys, the owner's text) stays as it is. The file is made when it does not exist.
pub fn set(ws: &Workspace, when: &str, then: &str, on: bool) -> Result<()> {
    if !KNOWN.iter().any(|(w, t, _)| *w == when && *t == then) {
        anyhow::bail!("unknown rule: when `{when}` then `{then}`");
    }
    let path = ws.root.join(FILE);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        "---\ntype: rules\n---\n\n# Rules\n\nChanges GH Finishline Tracker makes by itself. Switch them on and off in Settings → Rules,\nor edit the list above: each entry is a `when` and a `then`.\n".to_string()
    });
    let mut list: Vec<Value> = fm::split(&text)
        .yaml
        .and_then(|y| fm::parse_yaml(y).ok())
        .and_then(|m| m.get("rules").and_then(Value::as_array).cloned())
        .unwrap_or_default();
    list.retain(|r| !(r.get("when").and_then(Value::as_str) == Some(when) && r.get("then").and_then(Value::as_str) == Some(then)));
    if on {
        list.push(json!({"when": when, "then": then}));
    }
    let mut ch = Map::new();
    ch.insert("rules".into(), if list.is_empty() { Value::Null } else { Value::Array(list) });
    ws.write_file(&path, fm::patch(&text, &ch, None)?.as_bytes())
}

/// One change a rule made.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Applied {
    pub rule: String,
    pub id: String,
    pub title: String,
    /// What changed, in words, for the agent log.
    pub change: String,
}

/// Runs the rules that are on, once. Returns what they changed.
pub fn run(ws: &Workspace, today: &str) -> Result<Vec<Applied>> {
    let (rules, _) = read(ws);
    let on = |then: &str| rules.iter().any(|r| r.then == then && r.on);
    let mut out = Vec::new();
    if !on("close_milestone") && !on("raise_priority") {
        return Ok(out);
    }
    let snap = ws.scan();
    if on("close_milestone") {
        let mut tasks: HashMap<&str, Vec<&Record>> = HashMap::new();
        for t in snap.records.iter().filter(|r| r.kind == "task") {
            if let Some(m) = t.str("milestone") {
                tasks.entry(m).or_default().push(t);
            }
        }
        for m in snap.records.iter().filter(|r| r.kind == "milestone" && !matches!(r.str("status"), Some("done" | "dropped"))) {
            let Some(list) = tasks.get(m.id.as_str()) else { continue };
            let live: Vec<_> = list.iter().filter(|t| t.str("status") != Some("archived")).collect();
            if !live.is_empty() && live.iter().all(|t| t.str("status") == Some("done")) {
                let mut ch = Map::new();
                ch.insert("status".into(), json!("done"));
                ws.update(&m.id, ch, None, None)?;
                out.push(Applied { rule: "close_milestone".into(), id: m.id.clone(), title: m.title(), change: format!("Closed milestone \"{}\" ({}): all {} of its tasks are done", m.title(), m.id, live.len()) });
            }
        }
    }
    if on("raise_priority") {
        const UP: &[(&str, &str)] = &[("someday", "low"), ("low", "medium"), ("medium", "high"), ("high", "critical")];
        for t in snap.records.iter().filter(|r| r.kind == "task") {
            let open = !matches!(t.str("status"), Some("done" | "archived" | "backlog"));
            let late = t.str("due").map(|d| &d[..d.len().min(10)] < today).unwrap_or(false);
            if !open || !late || t.fm.contains_key(RAISED_FIELD) {
                continue;
            }
            let now = t.str("priority").unwrap_or("medium");
            let Some((_, next)) = UP.iter().find(|(from, _)| *from == now) else { continue };
            let mut ch = Map::new();
            ch.insert("priority".into(), json!(next));
            ch.insert(RAISED_FIELD.into(), json!(today));
            ws.update(&t.id, ch, None, None)?;
            out.push(Applied { rule: "raise_priority".into(), id: t.id.clone(), title: t.title(), change: format!("Raised the priority of \"{}\" ({}) from {now} to {next}: it is past its due date", t.title(), t.id) });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn rules_are_off_until_switched_on_and_act_once() {
        let d = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let ws = Workspace::open(d.path()).unwrap();
        ws.initialize("T").unwrap();
        let p = ws.create("project", obj(json!({"name": "Game"})), "").unwrap().id;
        let m = ws.create("milestone", obj(json!({"title": "Alpha", "project": p})), "").unwrap().id;
        let a = ws.create("task", obj(json!({"title": "A", "project": p, "milestone": m})), "").unwrap().id;
        let late = ws.create("task", obj(json!({"title": "Late", "due": "2026-01-01"})), "").unwrap().id;
        ws.update(&a, obj(json!({"status": "done"})), None, None).unwrap();
        assert!(run(&ws, "2026-06-01").unwrap().is_empty(), "no rule is on by default");

        set(&ws, "all_milestone_tasks_done", "close_milestone", true).unwrap();
        set(&ws, "task_overdue", "raise_priority", true).unwrap();
        assert!(read(&ws).0.iter().all(|r| r.on));
        let done = run(&ws, "2026-06-01").unwrap();
        assert_eq!(done.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), vec![m.as_str(), late.as_str()]);
        assert_eq!(ws.find(&m).unwrap().str("status"), Some("done"));
        assert_eq!(ws.find(&late).unwrap().str("priority"), Some("high"));
        // Once: the second run changes nothing.
        assert!(run(&ws, "2026-06-02").unwrap().is_empty());
        // Off again: the file keeps its text, the rule is gone from the list.
        set(&ws, "task_overdue", "raise_priority", false).unwrap();
        let text = std::fs::read_to_string(d.path().join(FILE)).unwrap();
        assert!(text.contains("# Rules") && !text.contains("raise_priority"));
        // The rules file is not a record of the workspace.
        assert!(ws.scan().records.iter().all(|r| !r.path.ends_with(FILE)));
    }

    #[test]
    fn unknown_rules_are_reported_not_run() {
        let d = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let ws = Workspace::open(d.path()).unwrap();
        ws.initialize("T").unwrap();
        std::fs::write(d.path().join(FILE), "---\nrules:\n  - when: task_overdue\n    then: delete_task\n---\n").unwrap();
        let (rules, unknown) = read(&ws);
        assert!(rules.iter().all(|r| !r.on));
        assert_eq!(unknown.len(), 1);
        assert!(set(&ws, "task_overdue", "delete_task", true).is_err());
    }
}

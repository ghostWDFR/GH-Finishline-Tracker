//! What can be worked on now, and what stands in the way.
//!
//! A task is blocked when its status says so or when a task it depends on is still open. A blocked
//! task never ranks above one that can be done, however late it is: being late does not make it
//! doable. Tasks of a project that is paused or finished are left out of the ranking altogether.

use super::meta::{day, is_open, is_overdue, list, or, sort_projects, task_rank, text, today, PROJECT_PRIORITIES};
use super::store::{Rec, Snap};
use crate::workspace::Record;
use std::collections::HashMap;

pub fn is_parked(p: Option<&Rec>) -> bool {
    p.is_some_and(|p| matches!(text(p, "status"), "paused" | "done" | "abandoned" | "archived"))
}

/// Open tasks this task waits for (`depends_on`).
pub fn waiting_on(t: &Record, snap: &Snap) -> Vec<Rec> {
    list(t, "depends_on").into_iter().filter(|id| *id != t.id).filter_map(|id| snap.get(id)).filter(|d| d.kind == "task" && is_open(d)).cloned().collect()
}

pub fn is_blocked(t: &Record, snap: &Snap) -> bool {
    text(t, "status") == "blocked" || list(t, "depends_on").into_iter().any(|id| id != t.id && snap.get(id).is_some_and(|d| d.kind == "task" && is_open(d)))
}

/// For every task, the open tasks that wait for it: finishing it moves them forward.
fn waiting(snap: &Snap) -> HashMap<&str, Vec<&Rec>> {
    let mut out: HashMap<&str, Vec<&Rec>> = HashMap::new();
    for t in snap.of("task").filter(|t| is_open(t)) {
        for id in list(t, "depends_on") {
            if id != t.id {
                out.entry(id).or_default().push(t);
            }
        }
    }
    out
}

fn project_rank(p: Option<&Rec>) -> i32 {
    p.and_then(|p| PROJECT_PRIORITIES.iter().position(|x| *x == text(p, "priority"))).map_or(5, |i| i as i32 + 1)
}

/// Open tasks in the order they are worth doing: tasks that can be done first, blocked ones after
/// them. Backlog tasks and tasks of parked projects are not listed.
pub fn rank_work(snap: &Snap) -> Vec<Rec> {
    let project = |t: &Rec| t.project.as_deref().and_then(|p| snap.get(p));
    let mut out: Vec<(i32, Rec)> = snap
        .of("task")
        .filter(|t| is_open(t) && text(t, "status") != "backlog" && !is_parked(project(t)))
        .map(|t| {
            let base = task_rank(t) as i32 * 2 + project_rank(project(t));
            let score = if is_blocked(t, snap) { 1000 + base } else { base - if is_overdue(t) { 10 } else { 0 } - if text(t, "status") == "in_progress" { 2 } else { 0 } };
            (score, t.clone())
        })
        .collect();
    out.sort_by_key(|(s, _)| *s);
    out.into_iter().map(|(_, t)| t).collect()
}

pub struct Blocker {
    /// The blocked task; absent for the project's own `blockers` text.
    pub task: Option<Rec>,
    /// What is in the way, in words.
    pub text: String,
    /// The open tasks that clear it. Empty when nobody wrote down what clears it.
    pub cleared_by: Vec<Rec>,
}

pub struct Focus {
    pub project: Rec,
    /// The one task to do; absent when the project has no task that can be done.
    pub task: Option<Rec>,
    /// Blocked tasks that move once `task` is done.
    pub clears: Vec<Rec>,
    pub blockers: Vec<Blocker>,
}

/// One active project and one task in it that can be done today. The project is the first active
/// one (by priority, then finish score) that has such a task; without any, the first active one.
pub fn pick(snap: &Snap) -> Option<Focus> {
    let mut active: Vec<Rec> = snap.of("project").filter(|p| or(text(p, "status"), "active") == "active").cloned().collect();
    sort_projects(&mut active);
    let waits = waiting(snap);
    let doable = |p: &Rec| {
        snap.of("task")
            .filter(|t| t.project.as_deref() == Some(&p.id) && is_open(t) && text(t, "status") != "backlog" && !is_blocked(t, snap))
            .min_by_key(|t| {
                task_rank(t) as i32 * 2
                    - if text(t, "status") == "in_progress" { 4 } else { 0 }
                    - if is_overdue(t) { 3 } else { 0 }
                    - if day(text(t, "due")) == Some(today()) { 2 } else { 0 }
                    - if waits.contains_key(t.id.as_str()) { 2 } else { 0 }
            })
            .cloned()
    };
    let (project, task) = active.iter().find_map(|p| doable(p).map(|t| (p.clone(), Some(t)))).or_else(|| active.first().map(|p| (p.clone(), None)))?;
    let mut stuck: Vec<Rec> = snap.of("task").filter(|t| t.project.as_deref() == Some(&project.id) && is_open(t) && is_blocked(t, snap)).cloned().collect();
    stuck.sort_by_key(|t| task_rank(t));
    let mut blockers: Vec<Blocker> = stuck.into_iter().map(|t| Blocker { cleared_by: waiting_on(&t, snap), task: Some(t), text: String::new() }).collect();
    let own = text(&project, "blockers");
    if !own.is_empty() {
        blockers.insert(0, Blocker { task: None, text: own.to_string(), cleared_by: Vec::new() });
    }
    let clears = task.as_ref().and_then(|t| waits.get(t.id.as_str())).map(|l| l.iter().map(|t| (*t).clone()).collect()).unwrap_or_default();
    Some(Focus { project, task, clears, blockers })
}

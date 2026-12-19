//! Record schemas: the single definition of record types, fields and allowed values.
//! Used by the UI (via `get_schema`), the MCP server (validation + tool descriptions) and docs.

use serde_json::{json, Value};

pub const SCHEMA_VERSION: u32 = 1;

pub const PROJECT_STATUSES: &[&str] = &["idea", "active", "paused", "blocked", "done", "abandoned", "archived"];
pub const PROJECT_PRIORITIES: &[&str] = &["P1", "P2", "P3", "P4"];
pub const PROJECT_STAGES: &[&str] =
    &["concept", "prototype", "vertical-slice", "alpha", "beta", "release-candidate", "released"];
pub const EFFORTS: &[&str] = &["S", "M", "L", "XL", "unknown"];
pub const COMPLEXITIES: &[&str] = &["low", "medium", "high", "very-high", "unknown"];

pub const TASK_STATUSES: &[&str] = &["backlog", "todo", "in_progress", "blocked", "review", "done", "archived"];
pub const TASK_PRIORITIES: &[&str] = &["critical", "high", "medium", "low", "someday"];
/// Preset colours a task card can be painted with. The app maps each name to a colour of the
/// current theme; a task without `color` has the default card.
pub const TASK_COLORS: &[&str] = &["red", "orange", "yellow", "green", "blue", "violet", "gray"];
/// Preset icons a task can carry. The app maps each name to a drawing; a task without `icon`
/// shows none. The names say what kind of work the task is, so they also read well in the file.
pub const TASK_ICONS: &[&str] = &[
    "bug", "fix", "feature", "idea", "code", "test", "docs", "design", "art", "audio", "video", "data", "build", "release", "research",
    "review", "security", "speed", "money", "chat", "question", "star", "flag", "web",
];
/// A group has a folder in every board column that holds its tasks, and one in the list view.
/// `open` of the group names the folders that are open: column names, and this word for the list.
pub const GROUP_LIST_PLACE: &str = "list";
/// Longest display name a linked repository can have.
pub const REPOSITORY_NAME_MAX: usize = 60;

pub const SUB_STATUSES: &[&str] = &["active", "paused", "cancelled", "archived"];
pub const BILLING_PERIODS: &[&str] = &["weekly", "monthly", "quarterly", "yearly", "custom"];

/// How often a recurring task comes back (`repeat`): its next copy is made when it is closed.
pub const TASK_REPEATS: &[&str] = &["daily", "weekly", "monthly", "yearly"];
pub const MILESTONE_STATUSES: &[&str] = &["planned", "active", "done", "dropped"];
pub const REPORT_KINDS: &[&str] = &["review", "analysis", "priority-review", "tech-debt", "docs-gap", "summary", "other"];

pub const RECORD_TYPES: &[&str] = &["project", "task", "group", "subscription", "income", "expense", "milestone", "report", "doc", "note"];

/// Project fields an agent may NOT change through MCP: repository paths decide what agents
/// can read, so only the owner may set them in the app.
pub const AGENT_PROTECTED_PROJECT_FIELDS: &[&str] = &["repositories", "repository", "repository_names", "path", "id", "type"];

pub fn allowed(kind: &str, field: &str) -> Option<&'static [&'static str]> {
    Some(match (kind, field) {
        ("project", "status") => PROJECT_STATUSES,
        ("project", "priority") => PROJECT_PRIORITIES,
        ("project", "stage") => PROJECT_STAGES,
        ("project", "remaining_effort") => EFFORTS,
        ("project", "complexity") => COMPLEXITIES,
        ("task", "status") => TASK_STATUSES,
        ("task", "priority") => TASK_PRIORITIES,
        ("task", "color") | ("group", "color") => TASK_COLORS,
        ("task", "icon") => TASK_ICONS,
        ("task", "repeat") => TASK_REPEATS,
        ("group", "column") => TASK_STATUSES,
        ("subscription", "status") => SUB_STATUSES,
        ("subscription", "billing_period") => BILLING_PERIODS,
        ("milestone", "status") => MILESTONE_STATUSES,
        ("report", "kind") => REPORT_KINDS,
        _ => return None,
    })
}

/// Validate one field value. Returns a human-readable problem, if any.
pub fn check_field(kind: &str, field: &str, value: &Value) -> Option<String> {
    if value.is_null() {
        return None;
    }
    if let Some(list) = allowed(kind, field) {
        match value.as_str() {
            Some(s) if list.contains(&s) => {}
            _ => return Some(format!("`{field}` must be one of: {}", list.join(", "))),
        }
    }
    let is_date_field = matches!(
        field,
        "created" | "updated" | "completed" | "received" | "due" | "next_payment" | "started" | "cancelled_on" | "last_activity" | "last_reviewed" | "target_date"
    );
    // `paid` is a date only on expenses: other records may use the word for something else.
    if is_date_field || (kind == "expense" && field == "paid") {
        let ok = value.as_str().map(|s| chrono::NaiveDate::parse_from_str(&s[..s.len().min(10)], "%Y-%m-%d").is_ok()).unwrap_or(false);
        if !ok {
            return Some(format!("`{field}` must be a date in YYYY-MM-DD format"));
        }
    }
    match field {
        "progress" => {
            let ok = value.as_f64().map(|n| (0.0..=100.0).contains(&n)).unwrap_or(false);
            if !ok {
                return Some("`progress` must be a number 0–100".into());
            }
        }
        "value" if kind == "project" => {
            let ok = value.as_f64().map(|n| (1.0..=5.0).contains(&n)).unwrap_or(false);
            if !ok {
                return Some("`value` must be a number 1–5".into());
            }
        }
        "amount" if kind == "income" => {
            let ok = value.as_f64().map(|n| n >= 0.0).unwrap_or(false);
            if !ok {
                return Some("`amount` must be a number, 0 or more (use a separate entry for a refund you paid back)".into());
            }
        }
        "amount" if kind == "expense" => {
            let ok = value.as_f64().map(|n| n >= 0.0).unwrap_or(false);
            if !ok {
                return Some("`amount` must be a number, 0 or more (record a refund you received as income)".into());
            }
        }
        "price" => {
            if !value.is_number() {
                return Some("`price` must be a number".into());
            }
        }
        "open" if kind == "group" => {
            let known = |v: &Value| v.as_str().map(|s| s == GROUP_LIST_PLACE || TASK_STATUSES.contains(&s)).unwrap_or(false);
            if !value.as_array().map(|list| list.iter().all(known)).unwrap_or(false) {
                return Some(format!("`open` must be a list of: {}, {GROUP_LIST_PLACE}", TASK_STATUSES.join(", ")));
            }
        }
        "group" if kind == "task" => {
            if !value.is_string() {
                return Some("`group` must be the id of a task group".into());
            }
        }
        "tags" | "depends_on" | "projects" => {
            if !value.is_array() {
                return Some(format!("`{field}` must be a list"));
            }
        }
        _ => {}
    }
    None
}

/// Machine-readable schema reference (served to the UI and to agents).
pub fn reference() -> Value {
    json!({
        "schema_version": SCHEMA_VERSION,
        "conventions": {
            "dates": "YYYY-MM-DD",
            "ids": "Stable, unique within the workspace. Never change an id; relationships use ids.",
            "unknown_fields": "Preserved on every edit. You may add your own fields.",
            "body": "Markdown after the frontmatter is free-form and never discarded."
        },
        "types": {
            "project": {
                "file": "Projects/<Name>/project.md",
                "required": ["id", "type", "name"],
                "fields": {
                    "name": "display name",
                    "status": PROJECT_STATUSES,
                    "priority": {"values": PROJECT_PRIORITIES, "meaning": "P1 focus now (max 1), P2 next (max 2), P3 later, P4 parked"},
                    "stage": PROJECT_STAGES,
                    "progress": "integer 0–100, % toward the defined finish line",
                    "remaining_effort": {"values": EFFORTS, "meaning": "S ≤1 week, M 1–4 weeks, L 1–3 months, XL >3 months"},
                    "complexity": {"values": COMPLEXITIES, "meaning": "difficulty/uncertainty of the REMAINING work"},
                    "value": "1–5, how much finishing matters to the owner (owner sets; agents only suggest)",
                    "category": "free text: game, tool, plugin, app, website, …",
                    "engine": "free text: Godot, Unity, Unreal, none, …",
                    "finish_line": "one sentence: what done means",
                    "next_milestone": "short text",
                    "next_action": "the single most useful next concrete step",
                    "blockers": "short text",
                    "revenue_path": "how the project earns money",
                    "repositories": "list of absolute local paths (owner-managed; read-only for agents)",
                    "repository_names": "map path -> display name of a linked repository (optional). Set with the rename_repository tool or in the app; a repository without a name is shown by its project name, or by its folder name when the project has several.",
                    "created": "date", "target_date": "date", "last_reviewed": "date", "tags": "list"
                },
                "computed": {
                    "finish_score": "value × (progress/100 + 0.2) / (effort_weeks × complexity_factor); effort S1 M3 L8 XL16 unknown16; complexity low0.8 medium1 high1.3 very-high1.6 unknown1.6"
                }
            },
            "task": {
                "file": "Projects/<Name>/Tasks/<Title>.md or Tasks/Global/<Title>.md",
                "required": ["id", "type", "title", "status"],
                "fields": {
                    "title": "text", "project": "project id or empty for global tasks",
                    "status": TASK_STATUSES, "priority": TASK_PRIORITIES,
                    "color": {"values": TASK_COLORS, "meaning": "optional colour of the task card, chosen by the owner; it carries no status or priority"},
                    "icon": {"values": TASK_ICONS, "meaning": "optional icon that shows what kind of work the task is"},
                    "group": "id of the task group (folder) the task is kept in; optional",
                    "repeat": {"values": TASK_REPEATS, "meaning": "a recurring task: when it is set to done, its next copy is made in To do with the due date one period later (after today); `repeated_as` on the closed one names the copy"},
                    "milestone": "id of the milestone the task belongs to; optional. With the rule all_milestone_tasks_done → close_milestone (Rules.md) the milestone is closed when all its tasks are done",
                    "priority_raised": "date a rule raised the priority of the overdue task (Rules.md); set by the program",
                    "created": "date", "updated": "date", "due": "date", "tags": "list",
                    "completed": "date the task was closed; set automatically when status becomes done, removed when it is reopened",
                    "estimate": "free text, e.g. 2h, 3d", "depends_on": "list of task ids",
                    "order": "number, sort order inside a status column",
                    "claimed_by": "agent working on the task (claim_task); with claimed_at, claim_until and the key `claim`. Set only by claim_task / release_task; a claim after claim_until is free; removed when the task becomes done or archived",
                    "refs": "list of related branches, commits, issues, PRs or file paths"
                }
            },
            "group": {
                "file": "Projects/<Name>/Tasks/Groups/<Title>.md or Tasks/Groups/<Title>.md",
                "required": ["id", "type", "title"],
                "fields": {
                    "title": "name of the folder",
                    "project": "project id the group was made for (optional). Tasks of any project can be kept in any group.",
                    "color": {"values": TASK_COLORS, "meaning": "optional colour of the folder"},
                    "column": {"values": TASK_STATUSES, "meaning": "board column the folder waits in while the group has no task; optional, `todo` when absent"},
                    "open": "list of the places where the group's folder is open in the app: board columns (task statuses) and `list` for the list view. Display only: the owner's click sets it.",
                    "created": "date",
                    "note": "A group is a folder for tasks on the board and in the list: a task joins it with its `group` field. Deleting a group keeps its tasks and removes their `group`."
                }
            },
            "subscription": {
                "file": "Subscriptions/<Name>.md",
                "required": ["id", "type", "name", "price", "currency", "billing_period"],
                "fields": {
                    "name": "text", "provider": "text", "price": "number", "currency": "ISO code, e.g. USD",
                    "billing_period": BILLING_PERIODS, "billing_interval_days": "number, only for custom",
                    "next_payment": "date", "status": SUB_STATUSES, "category": "text",
                    "projects": "list of project ids",
                    "started": "date the subscription began; without it past spending cannot be computed",
                    "cancelled_on": "date it ended (no payment on or after it); set automatically when status becomes cancelled",
                    "pauses": "list of {from, to} paused periods (to missing = still paused); maintained automatically from status changes",
                    "price_history": "list of {date, price, previous}; appended automatically when price changes"
                }
            },
            "income": {
                "file": "Income/YYYY-MM-DD <Title>.md",
                "required": ["id", "type", "title", "amount", "currency", "received"],
                "fields": {
                    "title": "what it was, e.g. Salary, Client invoice",
                    "amount": "number, money received", "currency": "ISO code, e.g. USD",
                    "received": "date the money arrived",
                    "category": "text, e.g. Salary, Freelance, Sales, Other",
                    "payer": "who paid (optional)", "project": "project id it was earned by (optional)"
                }
            },
            "expense": {
                "file": "Expenses/YYYY-MM-DD <Title>.md",
                "required": ["id", "type", "title", "amount", "currency", "paid"],
                "fields": {
                    "title": "what was bought or paid for, e.g. Graphics tablet, Contractor invoice",
                    "amount": "number, money spent", "currency": "ISO code, e.g. USD",
                    "paid": "date the money left",
                    "category": "text, e.g. Hardware, Software, Services, Fees, Other",
                    "payee": "who was paid (optional)", "project": "project id it was spent on (optional)",
                    "note": "one-off payments only: a repeating payment is a subscription"
                }
            },
            "milestone": {
                "file": "Projects/<Name>/Milestones/<Title>.md",
                "fields": {"title": "text", "project": "project id", "status": MILESTONE_STATUSES, "due": "date"}
            },
            "report": {
                "file": "Projects/<Name>/Reports/YYYY-MM-DD <Title>.md or Reports/YYYY-MM-DD <Title>.md",
                "fields": {
                    "title": "text", "project": "project id (optional)", "kind": REPORT_KINDS,
                    "created": "date", "author": "who wrote it, e.g. claude-code, codex, owner",
                    "status": "optional; `archived` when the owner moved the report to the archive",
                    "body_rules": "Separate sections for Confirmed findings (cite files read), Hypotheses, and Recommendations."
                }
            },
            "doc": {"file": "Projects/<Name>/Documentation/**/*.md", "fields": {"title": "optional"}},
            "note": {"file": "Notes/**/*.md", "fields": {}}
        },
        "workspace": {
            "file": "workspace.md",
            "fields": {
                "name": "workspace name",
                "base_currency": "currency used for totals, e.g. USD",
                "exchange_rates": "map CURRENCY -> how many base_currency units one unit is worth, e.g. {EUR: 1.08}",
                "wip_limits": "{P1: 1, P2: 2}",
                "hidden_sections": "list of app sections the owner hid from the sidebar: tasks, projects, repositories, subscriptions, income, expenses, docs, reports, agents. Display only: the records stay and agents can still use them."
            }
        }
    })
}

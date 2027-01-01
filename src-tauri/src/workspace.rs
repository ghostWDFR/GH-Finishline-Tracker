//! The workspace: a folder of Markdown records that is the single source of truth.
//!
//! Every read scans files; every write goes through `Workspace::write_*`, which checks for
//! conflicting external edits (content hash), writes atomically and preserves unknown data.

use crate::frontmatter as fm;
use crate::fsutil::{self, atomic_write, hash_bytes};
use crate::schema;
use anyhow::{anyhow, bail, Context, Result};
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const MAX_BODY_BYTES: u64 = 512 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct Record {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    /// Path relative to the workspace root, forward slashes.
    pub path: String,
    pub fm: Map<String, Value>,
    pub body: String,
    pub hash: String,
    /// Modification time, milliseconds since epoch.
    pub mtime: i64,
    /// Owning project id (frontmatter `project`, or the project folder the file lives in).
    pub project: Option<String>,
    /// Derived values (finish_score, repositories, monthly cost …). Never written to disk.
    pub computed: Map<String, Value>,
    /// Validation problems found in this file.
    pub issues: Vec<String>,
}

impl Record {
    pub fn str(&self, key: &str) -> Option<&str> {
        self.fm.get(key).and_then(Value::as_str)
    }
    pub fn title(&self) -> String {
        self.str("title").or_else(|| self.str("name")).map(str::to_string).unwrap_or_else(|| {
            Path::new(&self.path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
        })
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    pub root: String,
    pub name: String,
    pub config: Map<String, Value>,
    pub records: Vec<Record>,
    /// Workspace-level problems: duplicate ids, unreadable files …
    pub issues: Vec<String>,
    pub scanned_at: String,
}

/// A record kept in memory with the time of change and the size of its file.
struct ReadFile {
    stamp: (std::time::SystemTime, u64),
    record: Record,
}

pub struct Workspace {
    pub root: PathBuf,
    write_lock: Mutex<()>,
    recent_writes: Mutex<HashMap<PathBuf, Instant>>,
    /// Records as they were last read, by file (`read_unchanged`).
    read_files: Mutex<HashMap<PathBuf, ReadFile>>,
}

/// The lock file of the workspace (see `Workspace::write_guard`). Its name starts with the prefix
/// of the program's temporary files, so the scan, the file watcher and `.gitignore` skip it.
pub const LOCK_FILE: &str = ".~fl-write.lock";

/// Dropped at the end of the change: the file is closed (which unlocks it), then the mutex is released.
struct WriteGuard<'a> {
    _file: std::fs::File,
    _process: parking_lot::MutexGuard<'a, ()>,
}

pub const DIRS: &[&str] = &["Projects", "Tasks/Global", "Subscriptions", "Income", "Expenses", "Notes", "Reports", "Archive"];

impl Workspace {
    pub fn open(root: &Path) -> Result<Self> {
        let root = fsutil::canonical(root).with_context(|| format!("workspace folder not found: {}", root.display()))?;
        if !root.is_dir() {
            bail!("not a folder: {}", root.display());
        }
        Ok(Self { root, write_lock: Mutex::new(()), recent_writes: Mutex::new(HashMap::new()), read_files: Mutex::new(HashMap::new()) })
    }

    /// Held for the whole read → change → write of one change. The mutex keeps the threads of
    /// this process in line; the lock file keeps other processes out (the app, `--cli` calls and
    /// `--mcp-stdio` servers of several agents at once). Without it two processes could give two
    /// new records the same id, or one could write over a change the other made a moment before.
    /// The system releases the file lock when its process ends, so a killed process blocks nothing.
    fn write_guard(&self) -> Result<WriteGuard<'_>> {
        let process = self.write_lock.lock();
        let path = self.root.join(LOCK_FILE);
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .with_context(|| format!("cannot open the write lock {}", path.display()))?;
        file.lock().with_context(|| format!("cannot take the write lock {}", path.display()))?;
        Ok(WriteGuard { _file: file, _process: process })
    }

    /// Is this folder already a workspace (has workspace.md)?
    pub fn is_initialized(root: &Path) -> bool {
        root.join("workspace.md").is_file()
    }

    /// Create the default layout. Existing files are never overwritten.
    pub fn initialize(&self, name: &str) -> Result<Vec<String>> {
        let mut created = Vec::new();
        for d in DIRS {
            let p = self.root.join(d);
            if !p.exists() {
                std::fs::create_dir_all(&p)?;
                created.push(format!("{d}/"));
            }
        }
        let files: Vec<(&str, String)> = vec![
            ("workspace.md", workspace_md(name)),
            ("AGENTS.md", crate::agent_rules::workspace_agents_md()),
            ("CLAUDE.md", crate::agent_rules::workspace_claude_md()),
            (".gitignore", ".DS_Store\nThumbs.db\n.~fl-*\n*.tmp\n.obsidian/workspace*.json\n".to_string()),
        ];
        for (f, content) in files {
            let p = self.root.join(f);
            if !p.exists() {
                self.write_raw(&p, content.as_bytes())?;
                created.push(f.to_string());
            }
        }
        Ok(created)
    }

    fn rel(&self, p: &Path) -> String {
        let s = p.strip_prefix(&self.root).unwrap_or(p);
        fsutil::display(s)
    }

    pub fn abs(&self, rel: &str) -> Result<PathBuf> {
        Ok(self.root.join(fsutil::clean_relative(rel)?))
    }

    /// Paths this process wrote within the last moment; the watcher skips them.
    pub fn was_self_write(&self, p: &Path) -> bool {
        let mut map = self.recent_writes.lock();
        map.retain(|_, t| t.elapsed() < Duration::from_millis(1500));
        let key = fsutil::strip_verbatim(p);
        map.contains_key(&key)
    }

    /// Writes a file of the workspace that is not a record (`Rules.md`), under the write lock.
    pub fn write_file(&self, path: &Path, bytes: &[u8]) -> Result<()> {
        let _g = self.write_guard()?;
        self.write_raw(path, bytes)
    }

    fn write_raw(&self, path: &Path, bytes: &[u8]) -> Result<()> {
        self.recent_writes.lock().insert(fsutil::strip_verbatim(path), Instant::now());
        self.read_files.lock().remove(path);
        atomic_write(path, bytes)
    }

    // ---------------------------------------------------------------- reading

    pub fn config(&self) -> Map<String, Value> {
        std::fs::read_to_string(self.root.join("workspace.md"))
            .ok()
            .and_then(|c| fm::split(&c).yaml.and_then(|y| fm::parse_yaml(y).ok()))
            .unwrap_or_default()
    }

    pub fn scan(&self) -> Snapshot {
        let mut records = Vec::new();
        let mut issues = Vec::new();
        let mut seen_files: HashSet<PathBuf> = HashSet::new();
        let walker = walkdir::WalkDir::new(&self.root).follow_links(false).into_iter().filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            if e.depth() == 0 {
                return true;
            }
            !(name.starts_with('.') || name == "node_modules" || name == "_Templates" || name == crate::transfer::BACKUPS)
        });
        for entry in walker.flatten() {
            if !entry.file_type().is_file() {
                continue;
            }
            let p = entry.path();
            let name = entry.file_name().to_string_lossy();
            if !name.to_lowercase().ends_with(".md") || name.starts_with(fsutil::TMP_PREFIX) {
                continue;
            }
            if entry.depth() == 1 && matches!(name.as_ref(), "workspace.md" | "AGENTS.md" | "CLAUDE.md" | "README.md" | crate::rules::FILE) {
                continue;
            }
            // Deleted records are kept on disk for recovery only; they are no longer records.
            if self.rel(p).starts_with("Archive/Deleted/") {
                continue;
            }
            seen_files.insert(p.to_path_buf());
            match self.read_unchanged(p, &entry) {
                Ok(r) => records.push(r),
                Err(e) => issues.push(format!("{}: {e}", self.rel(p))),
            }
        }
        self.read_files.lock().retain(|p, _| seen_files.contains(p));
        // Resolve project ownership by folder.
        let mut folder_to_project: HashMap<String, String> = HashMap::new();
        for r in &records {
            if r.kind == "project" {
                if let Some(folder) = Path::new(&r.path).parent() {
                    folder_to_project.insert(fsutil::display(folder), r.id.clone());
                }
            }
        }
        for r in records.iter_mut() {
            if r.kind == "project" {
                continue;
            }
            if let Some(p) = r.str("project").filter(|s| !s.is_empty()) {
                r.project = Some(p.to_string());
            } else {
                let mut cur = Path::new(&r.path).parent();
                while let Some(dir) = cur {
                    if let Some(pid) = folder_to_project.get(&fsutil::display(dir)) {
                        r.project = Some(pid.clone());
                        break;
                    }
                    cur = dir.parent();
                }
            }
        }
        // Duplicate ids.
        let mut seen: HashMap<String, String> = HashMap::new();
        for r in &records {
            if let Some(prev) = seen.insert(r.id.clone(), r.path.clone()) {
                issues.push(format!("duplicate id `{}` in {} and {}", r.id, prev, r.path));
            }
        }
        let config = self.config();
        let name = config
            .get("name")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| self.root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
        crate::finance::annotate(&mut records, &config);
        records.sort_by(|a, b| a.path.cmp(&b.path));
        Snapshot { root: fsutil::display(&self.root), name, config, records, issues, scanned_at: fsutil::now_iso() }
    }

    /// The record of a file, read again only when the file is not the one read before (time of
    /// change and size). A scan follows every change, so without this a workspace with thousands
    /// of tasks was read and parsed whole for one moved card.
    fn read_unchanged(&self, p: &Path, entry: &walkdir::DirEntry) -> Result<Record> {
        let stamp = entry.metadata().ok().and_then(|m| Some((m.modified().ok()?, m.len())));
        if let (Some(stamp), Some(kept)) = (stamp, self.read_files.lock().get(p)) {
            if kept.stamp == stamp {
                return Ok(kept.record.clone());
            }
        }
        let record = self.read_record(p)?;
        // A file changed a moment ago can change again without a new time on a coarse clock: it
        // is kept only once it has rested.
        if let Some(stamp) = stamp.filter(|(t, _)| t.elapsed().is_ok_and(|age| age > Duration::from_secs(2))) {
            self.read_files.lock().insert(p.to_path_buf(), ReadFile { stamp, record: record.clone() });
        }
        Ok(record)
    }

    pub fn read_record(&self, p: &Path) -> Result<Record> {
        let meta = std::fs::metadata(p)?;
        let bytes = std::fs::read(p)?;
        let hash = hash_bytes(&bytes);
        let content = String::from_utf8_lossy(&bytes).to_string();
        let sp = fm::split(&content);
        let mut issues = Vec::new();
        let fmap = match sp.yaml.map(fm::parse_yaml) {
            Some(Ok(m)) => m,
            Some(Err(e)) => {
                issues.push(e.to_string());
                Map::new()
            }
            None => Map::new(),
        };
        let rel = self.rel(p);
        let kind = fmap.get("type").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| infer_kind(&rel));
        let id = match fmap.get("id") {
            Some(Value::String(s)) if !s.is_empty() => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            _ => {
                if matches!(kind.as_str(), "project" | "task" | "group" | "subscription" | "income" | "expense" | "milestone" | "report") {
                    issues.push("missing `id` — run Repair to assign one".into());
                }
                format!("path:{rel}")
            }
        };
        for (k, v) in &fmap {
            if let Some(problem) = schema::check_field(&kind, k, v) {
                issues.push(problem);
            }
        }
        let mut body = sp.body.to_string();
        if meta.len() > MAX_BODY_BYTES {
            body = body.chars().take(MAX_BODY_BYTES as usize / 2).collect();
            issues.push("file is large; body truncated in the app view".into());
        }
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let mut computed = Map::new();
        if kind == "project" {
            let repos = project_repositories(&fmap);
            let title = fmap.get("name").or_else(|| fmap.get("title")).and_then(Value::as_str).unwrap_or_default().to_string();
            // What each repository is called on screen: its own name, or a fallback.
            let labels: Map<String, Value> = repos.iter().map(|r| (r.clone(), json!(repository_label(&fmap, r, &title)))).collect();
            computed.insert("repositories".into(), json!(repos));
            computed.insert("repository_labels".into(), Value::Object(labels));
            computed.insert("finish_score".into(), json!(finish_score(&fmap)));
        }
        Ok(Record { id, kind, path: rel, fm: fmap, body, hash, mtime, project: None, computed, issues })
    }

    pub fn find(&self, id: &str) -> Result<Record> {
        let snap = self.scan();
        snap.records.into_iter().find(|r| r.id == id).ok_or_else(|| anyhow!("no record with id `{id}`"))
    }

    // ---------------------------------------------------------------- writing

    /// Create a new record file. Returns the created record.
    pub fn create(&self, kind: &str, mut fields: Map<String, Value>, body: &str) -> Result<Record> {
        if !schema::RECORD_TYPES.contains(&kind) {
            bail!("unknown record type `{kind}`");
        }
        let _g = self.write_guard()?;
        let snap = self.scan();
        let today = fsutil::today();
        for (k, v) in &fields {
            if let Some(p) = schema::check_field(kind, k, v) {
                bail!(p);
            }
        }
        let title_key = if matches!(kind, "project" | "subscription") { "name" } else { "title" };
        let title = fields
            .get(title_key)
            .or_else(|| fields.get("title"))
            .or_else(|| fields.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow!("`{title_key}` is required"))?
            .to_string();

        let project_id = fields.get("project").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
        let project = match &project_id {
            Some(pid) => Some(
                snap.records
                    .iter()
                    .find(|r| r.kind == "project" && &r.id == pid)
                    .ok_or_else(|| anyhow!("no project with id `{pid}`"))?
                    .clone(),
            ),
            None => None,
        };
        let project_dir = project.as_ref().map(|p| self.root.join(Path::new(&p.path).parent().unwrap_or(Path::new(""))));
        let ids: HashSet<&str> = snap.records.iter().map(|r| r.id.as_str()).collect();
        if kind == "task" {
            check_group(&snap, fields.get("group"))?;
            check_depends(&snap, None, fields.get("depends_on"))?;
            check_milestone(&snap, fields.get("milestone"))?;
        }

        let (dir, stem, id) = match kind {
            "project" => {
                let stem = fsutil::safe_file_stem(&title);
                let dir = self.root.join("Projects").join(&stem);
                if dir.join("project.md").exists() {
                    bail!("a project folder `Projects/{stem}` already exists");
                }
                let id = unique_id(&ids, &fsutil::slug(&title));
                (dir, "project".to_string(), id)
            }
            "task" => {
                let dir = match &project_dir {
                    Some(d) => d.join("Tasks"),
                    None => self.root.join("Tasks").join("Global"),
                };
                let prefix = match &project {
                    Some(p) => format!("task-{}", p.id),
                    None => "task-g".into(),
                };
                let n = snap
                    .records
                    .iter()
                    .filter_map(|r| r.id.strip_prefix(&format!("{prefix}-")).and_then(|s| s.parse::<u32>().ok()))
                    .max()
                    .unwrap_or(0)
                    + 1;
                (dir, fsutil::safe_file_stem(&title), unique_id(&ids, &format!("{prefix}-{n:03}")))
            }
            "group" => {
                // Next to the tasks it was made for; tasks of other projects can join it as well.
                let dir = match &project_dir {
                    Some(d) => d.join("Tasks").join("Groups"),
                    None => self.root.join("Tasks").join("Groups"),
                };
                (dir, fsutil::safe_file_stem(&title), unique_id(&ids, &format!("group-{}", fsutil::slug(&title))))
            }
            "subscription" => {
                let dir = self.root.join("Subscriptions");
                (dir, fsutil::safe_file_stem(&title), unique_id(&ids, &format!("sub-{}", fsutil::slug(&title))))
            }
            "income" => {
                // One file per receipt, named by the day the money arrived.
                let day = fields
                    .get("received")
                    .and_then(Value::as_str)
                    .map(|s| s.get(..10).unwrap_or(s).to_string())
                    .unwrap_or_else(|| today.clone());
                let stem = fsutil::safe_file_stem(&format!("{day} {title}"));
                (self.root.join("Income"), stem, unique_id(&ids, &format!("income-{}-{}", day.replace('-', ""), fsutil::slug(&title))))
            }
            "expense" => {
                // One file per payment, named by the day the money left.
                let day = fields
                    .get("paid")
                    .and_then(Value::as_str)
                    .map(|s| s.get(..10).unwrap_or(s).to_string())
                    .unwrap_or_else(|| today.clone());
                let stem = fsutil::safe_file_stem(&format!("{day} {title}"));
                (self.root.join("Expenses"), stem, unique_id(&ids, &format!("expense-{}-{}", day.replace('-', ""), fsutil::slug(&title))))
            }
            "milestone" => {
                let dir = project_dir.as_ref().map(|d| d.join("Milestones")).ok_or_else(|| anyhow!("a milestone needs a `project`"))?;
                let pid = project.as_ref().map(|p| p.id.clone()).unwrap_or_default();
                (dir, fsutil::safe_file_stem(&title), unique_id(&ids, &format!("ms-{pid}-{}", fsutil::slug(&title))))
            }
            "report" => {
                let dir = match &project_dir {
                    Some(d) => d.join("Reports"),
                    None => self.root.join("Reports"),
                };
                let stem = fsutil::safe_file_stem(&format!("{today} {title}"));
                (dir, stem, unique_id(&ids, &format!("report-{}-{}", today.replace('-', ""), fsutil::slug(&title))))
            }
            "doc" => {
                let dir = match &project_dir {
                    Some(d) => d.join("Documentation"),
                    None => self.root.join("Notes"),
                };
                (dir, fsutil::safe_file_stem(&title), unique_id(&ids, &format!("doc-{}", fsutil::slug(&title))))
            }
            _ => {
                let dir = self.root.join("Notes");
                (dir, fsutil::safe_file_stem(&title), unique_id(&ids, &format!("note-{}", fsutil::slug(&title))))
            }
        };

        // Ordered frontmatter: identity first, then the caller's fields, then defaults.
        let mut out = Map::new();
        out.insert("id".into(), json!(id));
        out.insert("type".into(), json!(kind));
        out.insert(title_key.into(), json!(title));
        fields.remove("id");
        fields.remove("type");
        fields.remove(title_key);
        let defaults: Vec<(&str, Value)> = match kind {
            "project" => vec![
                ("status", json!("active")),
                ("priority", json!("P3")),
                ("stage", json!("concept")),
                ("progress", json!(0)),
                ("remaining_effort", json!("unknown")),
                ("complexity", json!("unknown")),
                ("value", json!(3)),
                ("created", json!(today)),
            ],
            "task" => vec![("status", json!("todo")), ("priority", json!("medium")), ("created", json!(today))],
            "subscription" => vec![("status", json!("active")), ("currency", json!("USD")), ("billing_period", json!("monthly"))],
            "income" => vec![("currency", json!("USD")), ("received", json!(today))],
            "expense" => vec![("currency", json!("USD")), ("paid", json!(today))],
            "milestone" => vec![("status", json!("planned"))],
            "report" => vec![("kind", json!("analysis")), ("created", json!(today))],
            _ => vec![("created", json!(today))],
        };
        for (k, v) in fields {
            if !v.is_null() {
                out.insert(k, v);
            }
        }
        for (k, v) in defaults {
            out.entry(k.to_string()).or_insert(v);
        }
        if kind == "task" && out.get("status").and_then(Value::as_str) == Some("done") {
            out.entry("completed".to_string()).or_insert(json!(today));
        }
        if kind == "subscription" {
            if out.get("status").and_then(Value::as_str) == Some("cancelled") {
                out.entry("cancelled_on".to_string()).or_insert(json!(today));
            }
            let date = |k: &str| out.get(k).and_then(Value::as_str).map(str::to_string);
            check_subscription_dates(date("started"), date("cancelled_on"))?;
            check_pauses(out.get("pauses"))?;
        }
        if kind == "project" {
            out.remove("project");
        }
        let body = if body.trim().is_empty() { default_body(kind, &title) } else { body.to_string() };
        let content = fm::compose(&out, &body)?;
        let path = fsutil::unique_path(&dir, &stem, "md");
        self.write_raw(&path, content.as_bytes())?;
        if kind == "project" {
            for sub in ["Tasks", "Documentation", "Milestones", "Reports"] {
                std::fs::create_dir_all(dir.join(sub))?;
            }
        }
        let mut rec = self.read_record(&path)?;
        if kind != "project" {
            rec.project = project_id;
        }
        Ok(rec)
    }

    /// Update a record's frontmatter (`null` removes a key) and optionally its body.
    /// `base_hash` must match the file on disk, otherwise the edit is refused as a conflict.
    pub fn update(&self, id: &str, changes: Map<String, Value>, body: Option<&str>, base_hash: Option<&str>) -> Result<Record> {
        self.update_checked(id, changes, body, base_hash, |_, _| Ok(()))
    }

    /// Like `update`, but `check` first sees the record as it is on disk, under the write lock, and
    /// may refuse the change or add to it. Used by the claims of agents (`claim_check`): the check
    /// and the write are one step, so no other process can take the task in between.
    pub fn update_checked(&self, id: &str, mut changes: Map<String, Value>, body: Option<&str>, base_hash: Option<&str>, check: impl FnOnce(&Record, &mut Map<String, Value>) -> Result<()>) -> Result<Record> {
        let _g = self.write_guard()?;
        let snap = self.scan();
        let rec = snap.records.iter().find(|r| r.id == id).ok_or_else(|| anyhow!("no record with id `{id}`"))?.clone();
        check(&rec, &mut changes)?;
        if rec.kind == "task" {
            check_group(&snap, changes.get("group"))?;
            check_depends(&snap, Some(id), changes.get("depends_on"))?;
            check_milestone(&snap, changes.get("milestone"))?;
        }
        let path = self.abs(&rec.path)?;
        let current = std::fs::read(&path)?;
        let current_hash = hash_bytes(&current);
        if let Some(b) = base_hash {
            if b != current_hash {
                bail!("conflict: `{}` was changed on disk since it was read. Reload it and apply the change again.", rec.path);
            }
        }
        for (k, v) in &changes {
            if k == "id" && v.as_str() != Some(id) {
                bail!("`id` cannot be changed");
            }
            if let Some(p) = schema::check_field(&rec.kind, k, v) {
                bail!(p);
            }
        }
        let mut changes = changes;
        if rec.kind == "task" && !changes.is_empty() {
            changes.insert("updated".into(), json!(fsutil::today()));
            // Keep the close date: stamped when the task becomes done, dropped when it is reopened.
            // Archiving keeps whatever was there. An explicit `completed` in the change wins.
            if let (Some(new), false) = (changes.get("status").and_then(Value::as_str).map(str::to_string), changes.contains_key("completed")) {
                let was_done = rec.str("status") == Some("done");
                let has_date = rec.fm.contains_key("completed");
                if new == "done" && !(was_done && has_date) {
                    changes.insert("completed".into(), json!(fsutil::today()));
                } else if !matches!(new.as_str(), "done" | "archived") && has_date {
                    changes.insert("completed".into(), Value::Null);
                }
                // A finished task is no one's work any more: its claim goes.
                if matches!(new.as_str(), "done" | "archived") {
                    for k in CLAIM_FIELDS {
                        if rec.fm.contains_key(*k) {
                            changes.insert((*k).into(), Value::Null);
                        }
                    }
                }
            }
        }
        if rec.kind == "subscription" && !changes.is_empty() {
            subscription_rules(&rec, &mut changes)?;
        }
        // A recurring task closed now: its next copy is made once the lock is let go (below).
        let closed_now = rec.kind == "task" && changes.get("status").and_then(Value::as_str) == Some("done") && rec.str("status") != Some("done") && !rec.fm.contains_key("repeated_as");
        let text = String::from_utf8_lossy(&current);
        let new = fm::patch(&text, &changes, body)?;
        if new.as_bytes() != current.as_slice() {
            self.write_raw(&path, new.as_bytes())?;
        }
        let updated = self.read_record(&path).map(|mut r| {
            r.project = rec.project.clone();
            r
        })?;
        drop(_g);
        if closed_now && updated.str("repeat").is_some() {
            self.repeat_next(&updated)?;
            return self.find(&updated.id);
        }
        Ok(updated)
    }

    /// The next copy of a recurring task that was just closed: the same title, project,
    /// priority, tags, icon, colour, group, estimate, description and `repeat`, in To do, due one
    /// period after the closed one's due date (or today), moved on until it is after today. The
    /// closed task gets `repeated_as`, so closing it again after a reopen makes no second copy.
    fn repeat_next(&self, done: &Record) -> Result<Record> {
        let today = chrono::Local::now().date_naive();
        let every = done.str("repeat").unwrap_or("weekly");
        let step = |d: chrono::NaiveDate| -> chrono::NaiveDate {
            match every {
                "daily" => d + chrono::Days::new(1),
                "monthly" => d.checked_add_months(chrono::Months::new(1)).unwrap_or(d + chrono::Days::new(30)),
                "yearly" => d.checked_add_months(chrono::Months::new(12)).unwrap_or(d + chrono::Days::new(365)),
                _ => d + chrono::Days::new(7),
            }
        };
        let base = done.str("due").and_then(|d| chrono::NaiveDate::parse_from_str(d.get(..10).unwrap_or(d), "%Y-%m-%d").ok()).unwrap_or(today);
        let mut next = step(base);
        while next <= today {
            next = step(next);
        }
        let mut f = Map::new();
        for k in ["title", "priority", "tags", "icon", "color", "estimate", "repeat"] {
            if let Some(v) = done.fm.get(k) {
                f.insert(k.into(), v.clone());
            }
        }
        if let Some(p) = &done.project {
            f.insert("project".into(), json!(p));
        }
        let snap = self.scan();
        if let Some(g) = done.str("group").filter(|g| snap.records.iter().any(|r| r.kind == "group" && r.id == *g)) {
            f.insert("group".into(), json!(g));
        }
        f.insert("status".into(), json!("todo"));
        f.insert("due".into(), json!(next.format("%Y-%m-%d").to_string()));
        let copy = self.create("task", f, &done.body)?;
        let mut mark = Map::new();
        mark.insert("repeated_as".into(), json!(copy.id));
        self.update(&done.id, mark, None, None)?;
        Ok(copy)
    }

    /// Tasks of the project template (`TEMPLATE_FILE`) for a new project; nothing when the file
    /// does not exist. Each list item of the file is a task: `- Write the README !high #docs`.
    pub fn template_tasks(&self) -> Vec<Map<String, Value>> {
        let Ok(text) = std::fs::read_to_string(self.root.join(TEMPLATE_FILE)) else { return Vec::new() };
        let body = fm::split(&text).body.to_string();
        body.lines().filter_map(template_line).collect()
    }

    /// Makes the tasks of the project template for a project that was just created.
    pub fn apply_project_template(&self, project: &str) -> Result<Vec<Record>> {
        let mut out = Vec::new();
        for mut f in self.template_tasks() {
            f.insert("project".into(), json!(project));
            out.push(self.create("task", f, "")?);
        }
        Ok(out)
    }

    /// Move a task to another project (or to global tasks with `None`). The id stays the same.
    pub fn move_task(&self, id: &str, project: Option<&str>) -> Result<Record> {
        self.move_task_checked(id, project, |_, _| Ok(()))
    }

    /// `move_task` with a check of the record under the write lock (see `update_checked`).
    pub fn move_task_checked(&self, id: &str, project: Option<&str>, check: impl FnOnce(&Record, &mut Map<String, Value>) -> Result<()>) -> Result<Record> {
        let rec = self.find(id)?;
        if rec.kind != "task" {
            bail!("`{id}` is not a task");
        }
        let snap = self.scan();
        let target_dir = match project {
            Some(pid) => {
                let p = snap
                    .records
                    .iter()
                    .find(|r| r.kind == "project" && r.id == pid)
                    .ok_or_else(|| anyhow!("no project with id `{pid}`"))?;
                self.root.join(Path::new(&p.path).parent().unwrap_or(Path::new(""))).join("Tasks")
            }
            None => self.root.join("Tasks").join("Global"),
        };
        let mut ch = Map::new();
        ch.insert("project".into(), project.map(|p| json!(p)).unwrap_or(Value::Null));
        let updated = self.update_checked(id, ch, None, None, check)?;
        let _g = self.write_guard()?;
        let from = self.abs(&updated.path)?;
        let stem = from.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "task".into());
        std::fs::create_dir_all(&target_dir)?;
        if from.parent() == Some(target_dir.as_path()) {
            return Ok(updated);
        }
        let to = fsutil::unique_path(&target_dir, &stem, "md");
        self.recent_writes.lock().insert(fsutil::strip_verbatim(&to), Instant::now());
        self.recent_writes.lock().insert(fsutil::strip_verbatim(&from), Instant::now());
        std::fs::rename(&from, &to)?;
        self.read_record(&to)
    }

    /// Move a group's folder from one board column to another: every task of the group that
    /// stands in `from` gets the status `to`. A folder that was open stays open in its new column,
    /// and a group without tasks only changes the column its empty folder waits in.
    /// Returns the ids of the tasks that changed.
    pub fn move_group(&self, id: &str, from: &str, to: &str) -> Result<Vec<String>> {
        for status in [from, to] {
            if !schema::TASK_STATUSES.contains(&status) {
                bail!("`{status}` is not a board column; use one of: {}", schema::TASK_STATUSES.join(", "));
            }
        }
        let snap = self.scan();
        let group = snap.records.iter().find(|r| r.kind == "group" && r.id == id).ok_or_else(|| anyhow!("no task group with id `{id}`"))?;
        if from == to {
            return Ok(Vec::new());
        }
        let members: Vec<&Record> = snap.records.iter().filter(|r| r.kind == "task" && r.str("group") == Some(id)).collect();
        let moving: Vec<String> = members.iter().filter(|t| t.str("status").unwrap_or("todo") == from).map(|t| t.id.clone()).collect();
        for task in &moving {
            let mut ch = Map::new();
            ch.insert("status".into(), json!(to));
            self.update(task, ch, None, None)?;
        }
        let mut ch = Map::new();
        if members.is_empty() {
            ch.insert("column".into(), json!(to));
        }
        if let Some(open) = group.fm.get("open").and_then(Value::as_array) {
            if open.iter().any(|p| p.as_str() == Some(from)) {
                let mut next: Vec<Value> = open.iter().filter(|p| p.as_str() != Some(from) && p.as_str() != Some(to)).cloned().collect();
                next.push(json!(to));
                ch.insert("open".into(), Value::Array(next));
            }
        }
        if !ch.is_empty() {
            self.update(id, ch, None, None)?;
        }
        Ok(moving)
    }

    /// Claim a task for one agent's work (`claim_task`). Without `key` the task must be free (never
    /// claimed, or its claim ran out) and gets a new key; with the key of its running claim the
    /// claim is extended. Refused while another claim runs, and for a task that is done or archived.
    pub fn claim_task(&self, id: &str, agent: &str, label: Option<&str>, key: Option<&str>) -> Result<Claim> {
        let _g = self.write_guard()?;
        let rec = self.find(id)?;
        self.claim_locked(&rec, agent, label, key, Map::new())
    }

    /// The claim itself; the caller holds the write lock. `extra` is written in the same step.
    fn claim_locked(&self, rec: &Record, agent: &str, label: Option<&str>, key: Option<&str>, extra: Map<String, Value>) -> Result<Claim> {
        let id = rec.id.as_str();
        let label = label.map(str::trim).filter(|l| !l.is_empty()).map(|l| l.chars().take(40).collect::<String>());
        let by = match &label {
            Some(l) => format!("{agent} ({l})"),
            None => agent.to_string(),
        };
        let by = by.as_str();
        if rec.kind != "task" {
            bail!("`{id}` is not a task; only tasks can be claimed");
        }
        if matches!(rec.str("status"), Some("done" | "archived")) {
            bail!("task `{id}` is {}: there is nothing left to claim", rec.str("status").unwrap_or_default());
        }
        let now = fsutil::now_iso();
        let running = active_claim(rec, &now);
        let key = match (running, key) {
            (Some(c), Some(k)) if c.key == k => c.key.to_string(),
            (Some(c), _) => bail!("{}", c.refusal(id)),
            (None, _) => new_claim_key(),
        };
        let until = claim_until();
        let mut ch = extra;
        if running.is_none() {
            ch.insert("claimed_by".into(), json!(by));
            ch.insert("claimed_at".into(), json!(now));
            ch.insert("claim".into(), json!(key));
            ch.insert("claim_label".into(), label.as_ref().map(|l| json!(l)).unwrap_or(Value::Null));
        }
        ch.insert("claim_until".into(), json!(until));
        let path = self.abs(&rec.path)?;
        let text = std::fs::read_to_string(&path)?;
        self.write_raw(&path, fm::patch(&text, &ch, None)?.as_bytes())?;
        let by = if running.is_some() { rec.str("claimed_by").unwrap_or(by).to_string() } else { by.to_string() };
        Ok(Claim { key, by, until })
    }

    /// The agents' queue (`next_task`): the task most worth doing that is free, takes it for the
    /// agent and sets it in progress, all in one step under the write lock, so agents asking at
    /// the same time never get the same task. Ready means: in To do, no running claim, and every
    /// task in its `depends_on` done or archived. Order: priority, due date (none last), the order
    /// on the board, then the oldest. `None` when nothing is ready.
    pub fn next_task(&self, agent: &str, label: Option<&str>, project: Option<&str>, tag: Option<&str>) -> Result<Option<(Record, Claim)>> {
        let _g = self.write_guard()?;
        let snap = self.scan();
        let now = fsutil::now_iso();
        let tasks: HashMap<&str, &Record> = snap.records.iter().filter(|r| r.kind == "task").map(|r| (r.id.as_str(), r)).collect();
        let finished = |id: &str| tasks.get(id).map(|t| matches!(t.str("status"), Some("done" | "archived"))).unwrap_or(true);
        // Tasks of a project that is paused or finished are not offered (as on the dashboard).
        let parked: HashSet<&str> = snap.records.iter().filter(|r| r.kind == "project" && matches!(r.str("status"), Some("paused" | "done" | "abandoned" | "archived"))).map(|r| r.id.as_str()).collect();
        let rank = |r: &Record| schema::TASK_PRIORITIES.iter().position(|p| Some(*p) == r.str("priority")).unwrap_or(2);
        let mut ready: Vec<&Record> = tasks
            .values()
            .copied()
            .filter(|r| r.str("status").unwrap_or("todo") == "todo")
            .filter(|r| active_claim(r, &now).is_none())
            .filter(|r| r.project.as_deref().map(|p| !parked.contains(p)).unwrap_or(true))
            .filter(|r| r.fm.get("depends_on").and_then(Value::as_array).map(|d| d.iter().filter_map(Value::as_str).all(|id| finished(id))).unwrap_or(true))
            .filter(|r| match project {
                Some("global") => r.project.is_none(),
                Some(p) => r.project.as_deref() == Some(p),
                None => true,
            })
            .filter(|r| tag.map(|t| r.fm.get("tags").and_then(Value::as_array).map(|v| v.iter().any(|x| x.as_str() == Some(t))).unwrap_or(false)).unwrap_or(true))
            .collect();
        let order = |r: &Record| r.fm.get("order").and_then(Value::as_f64).unwrap_or(f64::MAX);
        ready.sort_by(|a, b| {
            rank(a)
                .cmp(&rank(b))
                .then_with(|| a.str("due").unwrap_or("9999").cmp(b.str("due").unwrap_or("9999")))
                .then_with(|| order(a).partial_cmp(&order(b)).unwrap_or(std::cmp::Ordering::Equal))
                .then_with(|| a.str("created").unwrap_or("").cmp(b.str("created").unwrap_or("")))
                .then_with(|| a.id.cmp(&b.id))
        });
        let Some(pick) = ready.first().map(|r| (*r).clone()) else { return Ok(None) };
        let mut extra = Map::new();
        extra.insert("status".into(), json!("in_progress"));
        extra.insert("updated".into(), json!(fsutil::today()));
        let claim = self.claim_locked(&pick, agent, label, None, extra)?;
        let rec = self.read_record(&self.abs(&pick.path)?).map(|mut r| {
            r.project = pick.project.clone();
            r
        })?;
        Ok(Some((rec, claim)))
    }

    /// Let a claim go (`release_task`). Needs the key while the claim runs; a claim that ran out
    /// can be cleared by anyone. Returns false when the task was not claimed.
    pub fn release_task(&self, id: &str, key: Option<&str>) -> Result<bool> {
        let _g = self.write_guard()?;
        let rec = self.find(id)?;
        if rec.kind != "task" {
            bail!("`{id}` is not a task");
        }
        if let Some(c) = active_claim(&rec, &fsutil::now_iso()) {
            if key != Some(c.key) {
                bail!("{}", c.refusal(id));
            }
        }
        if !CLAIM_FIELDS.iter().any(|k| rec.fm.contains_key(*k)) {
            return Ok(false);
        }
        let ch: Map<String, Value> = CLAIM_FIELDS.iter().map(|k| ((*k).to_string(), Value::Null)).collect();
        let path = self.abs(&rec.path)?;
        let text = std::fs::read_to_string(&path)?;
        self.write_raw(&path, fm::patch(&text, &ch, None)?.as_bytes())?;
        Ok(true)
    }

    /// Deletes a group that has no open task left (archived tasks do not count: the board shows
    /// such a group as an empty folder). Returns where its file went, or `None` when the group
    /// still holds a task or no longer exists.
    pub fn delete_group_if_empty(&self, id: &str) -> Result<Option<String>> {
        let snap = self.scan();
        if !snap.records.iter().any(|r| r.kind == "group" && r.id == id) {
            return Ok(None);
        }
        if snap.records.iter().any(|r| r.kind == "task" && r.str("group") == Some(id) && r.str("status") != Some("archived")) {
            return Ok(None);
        }
        self.delete(id).map(Some)
    }

    /// Recoverable delete: the file is moved to `Archive/Deleted/` and keeps its content.
    pub fn delete(&self, id: &str) -> Result<String> {
        let rec = self.find(id)?;
        if rec.kind == "project" {
            bail!("projects are archived, not deleted: set status to `archived`");
        }
        if rec.kind == "group" {
            // The tasks stay: they only leave the folder.
            let members: Vec<String> = self.scan().records.into_iter().filter(|r| r.kind == "task" && r.str("group") == Some(id)).map(|r| r.id).collect();
            for task in members {
                let mut ch = Map::new();
                ch.insert("group".into(), Value::Null);
                self.update(&task, ch, None, None)?;
            }
        }
        let _g = self.write_guard()?;
        let from = self.abs(&rec.path)?;
        let dir = self.root.join("Archive").join("Deleted");
        std::fs::create_dir_all(&dir)?;
        let stem = from.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let to = fsutil::unique_path(&dir, &stem, "md");
        self.recent_writes.lock().insert(fsutil::strip_verbatim(&from), Instant::now());
        std::fs::rename(&from, &to)?;
        Ok(self.rel(&to))
    }

    /// Assign ids/types to records that lack them. Returns changed paths.
    pub fn repair(&self) -> Result<Vec<String>> {
        let snap = self.scan();
        let mut ids: HashSet<String> = snap.records.iter().map(|r| r.id.clone()).collect();
        let mut changed = Vec::new();
        let _g = self.write_guard()?;
        for r in &snap.records {
            if !r.id.starts_with("path:") || !r.issues.iter().all(|i| !i.contains("invalid YAML")) {
                continue;
            }
            let base = match r.kind.as_str() {
                "project" => fsutil::slug(&r.title()),
                "task" => format!("task-{}", fsutil::slug(&r.title())),
                "subscription" => format!("sub-{}", fsutil::slug(&r.title())),
                k => format!("{k}-{}", fsutil::slug(&r.title())),
            };
            let id = unique_id(&ids.iter().map(String::as_str).collect(), &base);
            ids.insert(id.clone());
            let path = self.abs(&r.path)?;
            let text = std::fs::read_to_string(&path)?;
            let mut ch = Map::new();
            ch.insert("id".into(), json!(id));
            if !r.fm.contains_key("type") {
                ch.insert("type".into(), json!(r.kind));
            }
            let new = fm::patch(&text, &ch, None)?;
            self.write_raw(&path, new.as_bytes())?;
            changed.push(r.path.clone());
        }
        Ok(changed)
    }

    /// The permanent id of the workspace (`workspace_id` in `workspace.md`), written the first time
    /// it is missing (workspaces made before it existed). Export and import tell "the same
    /// workspace" from "another one" by it; the name is not enough.
    pub fn ensure_id(&self) -> Result<String> {
        if let Some(id) = self.config().get("workspace_id").and_then(Value::as_str).filter(|s| !s.is_empty()) {
            return Ok(id.to_string());
        }
        let id = new_workspace_id();
        let mut ch = Map::new();
        ch.insert("workspace_id".into(), json!(id));
        self.update_config(ch)?;
        Ok(id)
    }

    /// Write `workspace.md` config keys (e.g. exchange rates).
    pub fn update_config(&self, changes: Map<String, Value>) -> Result<()> {
        let _g = self.write_guard()?;
        let p = self.root.join("workspace.md");
        let text = std::fs::read_to_string(&p).unwrap_or_else(|_| workspace_md("Workspace"));
        let mut changes = changes;
        // Remember the old rate when one changes, so past payments keep the rate of their day.
        if let (Some(new_rates), false) = (changes.get("exchange_rates").and_then(Value::as_object).cloned(), changes.contains_key("exchange_rate_history")) {
            let current = self.config();
            let old_rates = current.get("exchange_rates").and_then(Value::as_object).cloned().unwrap_or_default();
            let mut history = current.get("exchange_rate_history").and_then(Value::as_array).cloned().unwrap_or_default();
            let today = fsutil::today();
            let mut touched = false;
            for (cur, new) in &new_rates {
                let (Some(old), Some(new)) = (old_rates.get(cur).and_then(Value::as_f64), new.as_f64()) else {
                    continue;
                };
                if old <= 0.0 || new <= 0.0 {
                    continue;
                }
                let ratio = new / old;
                // Not a change (rounding noise), or not a market move but a correction of a wrong
                // entry (a typo, or a rate typed the wrong way round): nothing to remember.
                if (ratio - 1.0).abs() < 1e-6 || !(1.0 / RATE_JUMP..=RATE_JUMP).contains(&ratio) {
                    continue;
                }
                let same_day = history.iter().position(|e| e.get("currency").and_then(Value::as_str) == Some(cur.as_str()) && e.get("date").and_then(Value::as_str) == Some(today.as_str()));
                match same_day {
                    // Edited again on the same day: still one change, from the rate valid before today.
                    Some(i) => {
                        if let Some(obj) = history[i].as_object_mut() {
                            obj.insert("rate".into(), json!(new));
                        }
                    }
                    None => history.push(json!({"date": today, "currency": cur, "rate": new, "previous": old})),
                }
                touched = true;
            }
            if touched {
                changes.insert("exchange_rate_history".into(), Value::Array(history));
            }
        }
        let new = fm::patch(&text, &changes, None)?;
        self.write_raw(&p, new.as_bytes())
    }

    /// Simple case-insensitive search over titles, metadata and bodies.
    pub fn search(&self, query: &str, kinds: Option<&[String]>, limit: usize) -> Vec<Value> {
        let q = query.to_lowercase();
        let terms: Vec<&str> = q.split_whitespace().collect();
        if terms.is_empty() {
            return Vec::new();
        }
        let snap = self.scan();
        let mut hits: Vec<(i32, Value)> = Vec::new();
        for r in &snap.records {
            if let Some(k) = kinds {
                if !k.iter().any(|x| x == &r.kind) {
                    continue;
                }
            }
            let title = r.title().to_lowercase();
            let meta = serde_json::to_string(&r.fm).unwrap_or_default().to_lowercase();
            let body = r.body.to_lowercase();
            let mut score = 0;
            let mut all = true;
            for t in &terms {
                let mut s = 0;
                if title.contains(t) {
                    s += 10;
                }
                if meta.contains(t) {
                    s += 3;
                }
                if body.contains(t) {
                    s += 1;
                }
                if s == 0 {
                    all = false;
                    break;
                }
                score += s;
            }
            if !all {
                continue;
            }
            let snippet = body
                .find(terms[0])
                .map(|i| {
                    let start = r.body.char_indices().map(|(b, _)| b).filter(|b| *b <= i.saturating_sub(60)).last().unwrap_or(0);
                    r.body[start..].chars().take(160).collect::<String>().replace('\n', " ")
                })
                .unwrap_or_default();
            hits.push((
                score,
                json!({"id": r.id, "type": r.kind, "title": r.title(), "path": r.path, "project": r.project, "snippet": snippet}),
            ));
        }
        hits.sort_by(|a, b| b.0.cmp(&a.0));
        hits.into_iter().take(limit).map(|(_, v)| v).collect()
    }

    /// Give a linked repository its own display name, or remove it with `None` / an empty name.
    /// Only the name changes: the path, the project it belongs to and agent access stay as they are.
    pub fn rename_repository(&self, project: &str, path: &str, name: Option<&str>) -> Result<Record> {
        let snap = self.scan();
        let p = snap
            .records
            .iter()
            .find(|r| r.kind == "project" && r.id == project)
            .ok_or_else(|| anyhow!("project `{project}` not found"))?;
        let key = repo_key(path);
        let stored = project_repositories(&p.fm)
            .into_iter()
            .find(|r| repo_key(r) == key)
            .ok_or_else(|| anyhow!("`{path}` is not linked to project `{project}`"))?;
        let name = name.map(str::trim).filter(|n| !n.is_empty());
        if let Some(n) = name {
            if n.chars().count() > schema::REPOSITORY_NAME_MAX {
                bail!("the name is longer than {} characters; choose a shorter one", schema::REPOSITORY_NAME_MAX);
            }
            if n.chars().any(char::is_control) {
                bail!("the name must be one line of plain text");
            }
        }
        // Names of repositories that are no longer linked are dropped on the way.
        let linked: Vec<String> = project_repositories(&p.fm);
        let mut names: Map<String, Value> = p
            .fm
            .get("repository_names")
            .and_then(Value::as_object)
            .map(|m| m.iter().filter(|(k, _)| repo_key(k) != key && linked.iter().any(|r| repo_key(r) == repo_key(k))).map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default();
        if let Some(n) = name {
            names.insert(stored, json!(n));
        }
        let mut ch = Map::new();
        ch.insert("repository_names".into(), if names.is_empty() { Value::Null } else { Value::Object(names) });
        self.update(&p.id, ch, None, Some(&p.hash))
    }

    /// Link a local folder (usually a Git repository) to a project: to `project` when given,
    /// otherwise to a new project named `new_name` (default: the folder name). Only the path is
    /// recorded; nothing in the folder is read or changed. Linking never grants agent access —
    /// that is the owner's separate approval in the app.
    pub fn link_repository(&self, path: &str, project: Option<&str>, new_name: Option<&str>) -> Result<(Record, String)> {
        let stored = normalize_repo_path(path)?;
        let dir = Path::new(&stored);
        if !dir.is_dir() {
            bail!("folder does not exist: {stored}");
        }
        if let (Ok(d), Ok(root)) = (dir.canonicalize(), self.root.canonicalize()) {
            if d.starts_with(&root) || root.starts_with(&d) {
                bail!("the workspace folder (or a folder that contains it) cannot be linked as a repository");
            }
        }
        let key = stored.to_lowercase();
        let snap = self.scan();
        if let Some(owner) = snap.records.iter().filter(|r| r.kind == "project").find(|p| {
            project_repositories(&p.fm).iter().any(|r| r.replace('\\', "/").trim_end_matches('/').to_lowercase() == key)
        }) {
            bail!("`{stored}` is already linked to project `{}` ({})", owner.id, owner.title());
        }
        let rec = match project {
            Some(id) => {
                let p = snap
                    .records
                    .iter()
                    .find(|r| r.kind == "project" && r.id == id)
                    .ok_or_else(|| anyhow!("project `{id}` not found"))?;
                let mut list: Vec<Value> = p.fm.get("repositories").and_then(Value::as_array).cloned().unwrap_or_default();
                list.push(json!(stored));
                let mut ch = Map::new();
                ch.insert("repositories".into(), Value::Array(list));
                self.update(&p.id, ch, None, Some(&p.hash))?
            }
            None => {
                let folder = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let name = new_name.map(str::trim).filter(|n| !n.is_empty()).unwrap_or(folder.as_str()).to_string();
                if name.is_empty() {
                    bail!("pass a project name: the folder has no name to use");
                }
                let mut f = Map::new();
                f.insert("name".into(), json!(name));
                f.insert("repositories".into(), json!([stored]));
                self.create("project", f, "")?
            }
        };
        Ok((rec, stored))
    }
}

/// How long a claim lasts after it is taken or last used.
pub const CLAIM_MINUTES: i64 = 30;
/// The fields of a claim in a task's frontmatter.
pub const CLAIM_FIELDS: &[&str] = &["claimed_by", "claim_label", "claimed_at", "claim_until", "claim"];

/// A claim that was taken or extended.
#[derive(Debug, Clone, Serialize)]
pub struct Claim {
    pub key: String,
    pub by: String,
    pub until: String,
}

/// A claim that still runs, as it stands in the task's file.
#[derive(Debug, Clone, Copy)]
pub struct ActiveClaim<'a> {
    pub key: &'a str,
    pub by: &'a str,
    pub until: &'a str,
}

impl ActiveClaim<'_> {
    /// What an agent without the key is told.
    pub fn refusal(&self, id: &str) -> String {
        format!("task `{id}` is claimed by {} until {}. Take another task, or pass the claim key if this is your work.", self.by, self.until.replace('T', " "))
    }
}

/// The claim of a task that still runs at `now` (local time, `YYYY-MM-DDTHH:MM:SS`): one with a
/// key and an end later than now. A claim that ran out is free, so a crashed agent blocks nothing.
pub fn active_claim<'a>(rec: &'a Record, now: &str) -> Option<ActiveClaim<'a>> {
    let key = rec.str("claim").filter(|k| !k.is_empty())?;
    let until = rec.str("claim_until")?;
    (until > now).then(|| ActiveClaim { key, by: rec.str("claimed_by").unwrap_or("an agent"), until })
}

/// The end of a claim taken or used now.
pub fn claim_until() -> String {
    (chrono::Local::now() + chrono::Duration::minutes(CLAIM_MINUTES)).format("%Y-%m-%dT%H:%M:%S").to_string()
}

fn new_claim_key() -> String {
    let mut bytes = [0u8; 4];
    if getrandom::fill(&mut bytes).is_err() {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
        bytes = t.to_le_bytes();
    }
    format!("c-{}", bytes.iter().map(|b| format!("{b:02x}")).collect::<String>())
}

/// A task's `milestone` names a milestone that exists (`null` takes it out).
fn check_milestone(snap: &Snapshot, m: Option<&Value>) -> Result<()> {
    let Some(id) = m.and_then(Value::as_str) else { return Ok(()) };
    if snap.records.iter().any(|r| r.kind == "milestone" && r.id == id) {
        return Ok(());
    }
    bail!("no milestone with id `{id}`")
}

/// The file of the tasks every new project starts with (in the workspace, not a record).
pub const TEMPLATE_FILE: &str = "_Templates/Project tasks.md";

/// One list item of the project template as task fields: the title, `!priority` (any start of
/// one: `!h`) and `#tags`. Lines that are not list items are notes and make no task.
fn template_line(line: &str) -> Option<Map<String, Value>> {
    let t = line.trim_start();
    let rest = t.strip_prefix("- ").or_else(|| t.strip_prefix("* "))?;
    let rest = rest.trim_start_matches("[ ] ").trim_start_matches("[x] ").trim_start_matches("[X] ");
    let mut f = Map::new();
    let mut words = Vec::new();
    let mut tags = Vec::new();
    for w in rest.split_whitespace() {
        if let Some(p) = w.strip_prefix('!').and_then(|x| (!x.is_empty()).then(|| schema::TASK_PRIORITIES.iter().find(|p| p.starts_with(&x.to_lowercase()))).flatten()) {
            f.insert("priority".into(), json!(p));
        } else if let Some(tag) = w.strip_prefix('#').filter(|x| !x.is_empty()) {
            tags.push(json!(tag));
        } else {
            words.push(w);
        }
    }
    let title = words.join(" ");
    if title.is_empty() {
        return None;
    }
    f.insert("title".into(), json!(title));
    if !tags.is_empty() {
        f.insert("tags".into(), Value::Array(tags));
    }
    Some(f)
}

/// `depends_on` lists tasks that exist, and not the task itself. Only checked when it is written.
fn check_depends(snap: &Snapshot, own: Option<&str>, deps: Option<&Value>) -> Result<()> {
    let Some(list) = deps.and_then(Value::as_array) else {
        return Ok(());
    };
    for d in list {
        let Some(id) = d.as_str() else { bail!("`depends_on` must be a list of task ids") };
        if Some(id) == own {
            bail!("a task cannot depend on itself");
        }
        if !snap.records.iter().any(|r| r.kind == "task" && r.id == id) {
            bail!("`depends_on` names `{id}`, but there is no task with that id");
        }
    }
    Ok(())
}

/// A task's `group` must name a group that exists (`null` takes the task out of its group).
fn check_group(snap: &Snapshot, group: Option<&Value>) -> Result<()> {
    let Some(id) = group.and_then(Value::as_str) else {
        return Ok(());
    };
    if snap.records.iter().any(|r| r.kind == "group" && r.id == id) {
        return Ok(());
    }
    bail!("no task group with id `{id}`. Create the group first, or pass null to keep the task outside groups.")
}

/// The same folder written in different ways (slashes, case, trailing slash) is one repository.
fn repo_key(p: &str) -> String {
    p.trim().replace('\\', "/").trim_end_matches('/').to_lowercase()
}

/// The display name the owner gave to a linked repository (`repository_names` in project.md).
pub fn repository_name(f: &Map<String, Value>, path: &str) -> Option<String> {
    let key = repo_key(path);
    f.get("repository_names")
        .and_then(Value::as_object)?
        .iter()
        .find(|(k, _)| repo_key(k) == key)
        .and_then(|(_, v)| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// What a linked repository is called on screen: its own name when it has one; otherwise the
/// project's name, or the folder's name when the project has several repositories (so they can
/// be told apart).
pub fn repository_label(f: &Map<String, Value>, path: &str, project_title: &str) -> String {
    if let Some(name) = repository_name(f, path) {
        return name;
    }
    let folder = path.replace('\\', "/").trim_end_matches('/').rsplit('/').next().unwrap_or_default().to_string();
    if project_repositories(f).len() > 1 && !folder.is_empty() {
        folder
    } else {
        project_title.to_string()
    }
}

/// A saved exchange rate that differs from the stored one by more than this factor is treated as
/// the correction of a mistake, not as a rate that really applied before.
const RATE_JUMP: f64 = 3.0;

/// Paused periods must have a start date and must not end before they start.
fn check_pauses(pauses: Option<&Value>) -> Result<()> {
    let Some(v) = pauses.filter(|v| !v.is_null()) else {
        return Ok(());
    };
    let list = v.as_array().ok_or_else(|| anyhow!("`pauses` must be a list of {{from, to}} periods"))?;
    let valid = |s: &str| chrono::NaiveDate::parse_from_str(s.get(..10).unwrap_or(s), "%Y-%m-%d").is_ok();
    for p in list {
        let from = p.get("from").and_then(Value::as_str).filter(|s| valid(s)).ok_or_else(|| anyhow!("every paused period needs a `from` date in YYYY-MM-DD format"))?;
        if let Some(to) = p.get("to").filter(|t| !t.is_null()) {
            let to = to.as_str().filter(|s| valid(s)).ok_or_else(|| anyhow!("the `to` date of a paused period must be in YYYY-MM-DD format"))?;
            if to.get(..10).unwrap_or(to) < from.get(..10).unwrap_or(from) {
                bail!("a paused period ends ({to}) before it starts ({from}). Swap the dates.");
            }
        }
    }
    Ok(())
}

fn check_subscription_dates(started: Option<String>, cancelled_on: Option<String>) -> Result<()> {
    if let (Some(s), Some(c)) = (started, cancelled_on) {
        let (s, c) = (s.get(..10).unwrap_or(&s).to_string(), c.get(..10).unwrap_or(&c).to_string());
        if c < s {
            bail!("`cancelled_on` ({c}) is earlier than `started` ({s}). Set the cancellation date on or after the start date, or correct the start date.");
        }
    }
    Ok(())
}

/// Bookkeeping that keeps a subscription's history usable for spending reports. It only adds to
/// the change being saved; fields the caller sets explicitly always win.
/// - a new price is appended to `price_history` with the previous price;
/// - status `cancelled` stamps `cancelled_on`; back to `active` removes it;
/// - status `paused` opens a `{from}` entry in `pauses`; leaving `paused` closes it with `to`.
fn subscription_rules(rec: &Record, changes: &mut Map<String, Value>) -> Result<()> {
    let today = fsutil::today();
    if let (Some(new), false) = (changes.get("price").and_then(Value::as_f64), changes.contains_key("price_history")) {
        if let Some(old) = rec.fm.get("price").and_then(Value::as_f64) {
            if (old - new).abs() > f64::EPSILON {
                let mut hist = rec.fm.get("price_history").and_then(Value::as_array).cloned().unwrap_or_default();
                hist.push(json!({"date": today, "price": new, "previous": old}));
                changes.insert("price_history".into(), Value::Array(hist));
            }
        }
    }
    let old_status = rec.str("status").unwrap_or("active").to_string();
    if let Some(new) = changes.get("status").and_then(Value::as_str).map(str::to_string).filter(|n| *n != old_status) {
        if !changes.contains_key("cancelled_on") {
            if new == "cancelled" && !rec.fm.contains_key("cancelled_on") {
                changes.insert("cancelled_on".into(), json!(today));
            } else if new == "active" && rec.fm.contains_key("cancelled_on") {
                changes.insert("cancelled_on".into(), Value::Null);
            }
        }
        if !changes.contains_key("pauses") {
            let mut list = rec.fm.get("pauses").and_then(Value::as_array).cloned().unwrap_or_default();
            let open = list.iter().position(|p| p.get("from").is_some() && p.get("to").map(Value::is_null).unwrap_or(true));
            if new == "paused" && open.is_none() {
                list.push(json!({"from": today}));
                changes.insert("pauses".into(), Value::Array(list));
            } else if new != "paused" {
                if let Some(i) = open {
                    if let Some(obj) = list[i].as_object_mut() {
                        obj.insert("to".into(), json!(today));
                    }
                    changes.insert("pauses".into(), Value::Array(list));
                }
            }
        }
    }
    check_pauses(changes.get("pauses"))?;
    // Validate the dates as they will be after this change.
    let after = |k: &str| match changes.get(k) {
        Some(v) => v.as_str().map(str::to_string),
        None => rec.str(k).map(str::to_string),
    };
    check_subscription_dates(after("started"), after("cancelled_on"))
}

/// Clean a user/agent-supplied folder path for storage: strips quotes (Explorer's "Copy as
/// path"), uses forward slashes, drops trailing slashes. The path must be absolute.
pub fn normalize_repo_path(path: &str) -> Result<String> {
    let p = path.trim().trim_matches(|c| c == '"' || c == '\'').trim();
    let mut s = p.replace('\\', "/");
    while s.len() > 1 && s.ends_with('/') && !s.ends_with(":/") {
        s.pop();
    }
    if s.is_empty() || !Path::new(&s).is_absolute() {
        bail!("use an absolute folder path, e.g. D:/Projects/my-app");
    }
    Ok(s)
}

fn unique_id(ids: &HashSet<&str>, base: &str) -> String {
    if !ids.contains(base) {
        return base.to_string();
    }
    (2..).map(|n| format!("{base}-{n}")).find(|c| !ids.contains(c.as_str())).unwrap()
}

/// Infer the record type from where a file lives when it has no `type` field.
pub fn infer_kind(rel: &str) -> String {
    let lower = rel.to_lowercase();
    let parts: Vec<&str> = lower.split('/').collect();
    let file = parts.last().copied().unwrap_or("");
    if file == "project.md" && parts.len() >= 3 && parts[0] == "projects" {
        return "project".into();
    }
    let has = |d: &str| parts[..parts.len().saturating_sub(1)].contains(&d);
    if has("tasks") {
        "task"
    } else if has("subscriptions") {
        "subscription"
    } else if has("income") {
        "income"
    } else if has("expenses") {
        "expense"
    } else if has("milestones") {
        "milestone"
    } else if has("reports") {
        "report"
    } else if has("documentation") || has("docs") {
        "doc"
    } else {
        "note"
    }
    .into()
}

/// All repository paths a project references: `repositories` (list), `repository`, `path`.
pub fn project_repositories(f: &Map<String, Value>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |s: &str| {
        let s = s.trim();
        if !s.is_empty() && !out.iter().any(|x| x.eq_ignore_ascii_case(s)) {
            out.push(s.to_string());
        }
    };
    if let Some(list) = f.get("repositories").and_then(Value::as_array) {
        for v in list {
            if let Some(s) = v.as_str() {
                push(s);
            } else if let Some(s) = v.get("path").and_then(Value::as_str) {
                push(s);
            }
        }
    }
    for key in ["repository", "path"] {
        if let Some(s) = f.get(key).and_then(Value::as_str) {
            push(s);
        }
    }
    out
}

/// Ranking score that favours projects closest to done (see schema reference).
pub fn finish_score(f: &Map<String, Value>) -> f64 {
    let value = f.get("value").and_then(Value::as_f64).unwrap_or(3.0);
    let progress = f.get("progress").and_then(Value::as_f64).unwrap_or(0.0);
    let effort = match f.get("remaining_effort").and_then(Value::as_str).unwrap_or("unknown") {
        "S" => 1.0,
        "M" => 3.0,
        "L" => 8.0,
        _ => 16.0,
    };
    let cf = match f.get("complexity").and_then(Value::as_str).unwrap_or("unknown") {
        "low" => 0.8,
        "medium" => 1.0,
        "high" => 1.3,
        _ => 1.6,
    };
    let s = value * (progress / 100.0 + 0.2) / (effort * cf);
    (s * 100.0).round() / 100.0
}

/// A random id for a workspace: 16 hex digits.
fn new_workspace_id() -> String {
    let mut b = [0u8; 8];
    if getrandom::fill(&mut b).is_err() {
        b = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0).to_le_bytes();
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn workspace_md(name: &str) -> String {
    format!(
        "---\nid: workspace\ntype: workspace\nname: {}\nworkspace_id: {}\nschema_version: {}\nbase_currency: USD\nexchange_rates: {{}}\nwip_limits:\n  P1: 1\n  P2: 2\ncreated: {}\n---\n\n# {}\n\nThis folder is a GH Finishline Tracker workspace. Every record is a Markdown file with YAML frontmatter.\nYou can edit any file in a text editor; the app picks up changes automatically.\n\nAgent rules: see `AGENTS.md`.\n",
        serde_json::to_string(name).unwrap_or_default(),
        new_workspace_id(),
        schema::SCHEMA_VERSION,
        fsutil::today(),
        name
    )
}

fn default_body(kind: &str, title: &str) -> String {
    match kind {
        "project" => format!(
            "# {title}\n\n## Summary\n\nWhat the project is, in 2–3 sentences.\n\n## Finish line\n\nWhat \"done\" means. Keep it concrete and reachable.\n\n## Current state\n\n## Blockers & risks\n\n## Documentation gaps\n\n## Log\n\n<!-- Newest first. Format: ### YYYY-MM-DD — who — what changed (cite files read) -->\n"
        ),
        "task" => "## Description\n\n## Acceptance criteria\n\n- [ ] \n".to_string(),
        "subscription" => "## Usage\n\n## Notes\n".to_string(),
        "report" => "## Confirmed findings\n\n## Hypotheses\n\n## Recommendations\n".to_string(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ws() -> (tempfile::TempDir, Workspace) {
        let d = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let w = Workspace::open(d.path()).unwrap();
        w.initialize("Test").unwrap();
        (d, w)
    }

    fn obj(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn a_scan_sees_every_change_of_a_file_it_has_kept() {
        let d = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let ws = Workspace::open(d.path()).unwrap();
        ws.initialize("T").unwrap();
        let rec = ws.create("task", json!({"title": "One"}).as_object().unwrap().clone(), "").unwrap();
        let file = d.path().join(&rec.path);
        let old = std::time::SystemTime::now() - Duration::from_secs(60);
        let age = |t| std::fs::File::options().write(true).open(&file).unwrap().set_modified(t).unwrap();
        age(old);
        ws.scan();
        assert_eq!(ws.read_files.lock().len(), 1, "a file at rest is kept");
        // Another program writes the same number of bytes.
        let text = std::fs::read_to_string(&file).unwrap().replace("One", "Two");
        std::fs::write(&file, text).unwrap();
        assert_eq!(ws.find(&rec.id).unwrap().title(), "Two");
        age(old + Duration::from_secs(1));
        assert_eq!(ws.find(&rec.id).unwrap().title(), "Two");
        // The program itself writes, then the file is gone.
        ws.update(&rec.id, json!({"title": "Three"}).as_object().unwrap().clone(), None, None).unwrap();
        assert_eq!(ws.find(&rec.id).unwrap().title(), "Three");
        std::fs::remove_file(&file).unwrap();
        assert!(ws.find(&rec.id).is_err());
        assert!(ws.read_files.lock().is_empty());
    }

    #[test]
    fn link_repository_to_new_and_existing_project() {
        let (d, w) = ws();
        let repo = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let other = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let rp = repo.path().to_string_lossy().to_string();

        let (p, stored) = w.link_repository(&format!("\"{rp}\\\""), None, Some("Linked App")).unwrap();
        assert_eq!(p.id, "linked-app");
        assert!(!stored.contains('\\') && !stored.ends_with('/'));
        assert_eq!(project_repositories(&p.fm), vec![stored.clone()]);

        // Same folder again (different spelling) is refused.
        let err = w.link_repository(&format!("{rp}/"), Some("linked-app"), None).unwrap_err();
        assert!(err.to_string().contains("already linked"));

        // Second folder appended, existing entries and body preserved.
        let (p, _) = w.link_repository(&other.path().to_string_lossy(), Some("linked-app"), None).unwrap();
        assert_eq!(project_repositories(&p.fm).len(), 2);

        assert!(w.link_repository("relative/path", None, Some("X")).is_err());
        assert!(w.link_repository(&d.path().join("Projects").to_string_lossy(), None, Some("X")).is_err());
        assert!(w.link_repository(&rp, Some("missing"), None).is_err());
    }

    #[test]
    fn repositories_can_have_their_own_names() {
        let (_d, w) = ws();
        let a = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let b = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
        let (p, first) = w.link_repository(&a.path().to_string_lossy(), None, Some("App")).unwrap();
        // One repository without a name is called like its project.
        assert_eq!(p.computed["repository_labels"][&first], "App");
        let (p, second) = w.link_repository(&b.path().to_string_lossy(), Some("app"), None).unwrap();
        // Several without names: each is called like its folder, so they differ.
        let folder = |s: &str| s.rsplit('/').next().unwrap().to_string();
        assert_eq!(p.computed["repository_labels"][&first], folder(&first).as_str());
        assert_eq!(p.computed["repository_labels"][&second], folder(&second).as_str());

        // Naming one leaves the other, the paths and the body alone. The path may be spelled differently.
        let p = w.rename_repository("app", &format!("{}\\", first.replace('/', "\\").to_uppercase()), Some("  Dev  ")).unwrap();
        assert_eq!(p.computed["repository_labels"][&first], "Dev");
        assert_eq!(p.computed["repository_labels"][&second], folder(&second).as_str());
        assert_eq!(project_repositories(&p.fm), vec![first.clone(), second.clone()]);
        assert_eq!(repository_name(&p.fm, &first).as_deref(), Some("Dev"));
        assert!(p.body.contains("## Finish line"));
        let p = w.rename_repository("app", &second, Some("Public")).unwrap();
        assert_eq!(p.fm["repository_names"].as_object().unwrap().len(), 2);

        // An empty name removes it; the last one removes the field.
        let p = w.rename_repository("app", &first, Some(" ")).unwrap();
        assert_eq!(p.computed["repository_labels"][&first], folder(&first).as_str());
        let p = w.rename_repository("app", &second, None).unwrap();
        assert!(p.fm.get("repository_names").is_none());

        // Refused: a folder that is not linked, an unknown project, a name that is too long or has line breaks.
        assert!(w.rename_repository("app", "D:/not/linked", Some("X")).is_err());
        assert!(w.rename_repository("missing", &first, Some("X")).is_err());
        assert!(w.rename_repository("app", &first, Some(&"x".repeat(61))).is_err());
        assert!(w.rename_repository("app", &first, Some("two\nlines")).is_err());
    }

    #[test]
    fn task_card_colors() {
        let (_d, w) = ws();
        let t = w.create("task", obj(json!({"title": "T", "color": "blue"})), "").unwrap();
        assert_eq!(t.str("color"), Some("blue"));
        // Moving between columns keeps the colour; null removes it; unknown names are refused.
        let t = w.update(&t.id, obj(json!({"status": "in_progress"})), None, None).unwrap();
        assert_eq!(t.str("color"), Some("blue"));
        assert_eq!(t.str("status"), Some("in_progress"));
        let t = w.update(&t.id, obj(json!({"color": "green"})), None, None).unwrap();
        assert_eq!((t.str("color"), t.str("status"), t.str("priority")), (Some("green"), Some("in_progress"), Some("medium")));
        assert!(w.update(&t.id, obj(json!({"color": "#ff0000"})), None, None).is_err());
        let t = w.update(&t.id, obj(json!({"color": null})), None, None).unwrap();
        assert!(t.fm.get("color").is_none());
    }

    #[test]
    fn task_icons() {
        let (_d, w) = ws();
        let t = w.create("task", obj(json!({"title": "T", "icon": "bug"})), "").unwrap();
        assert_eq!(t.str("icon"), Some("bug"));
        assert!(w.update(&t.id, obj(json!({"icon": "unicorn"})), None, None).is_err());
        let t = w.update(&t.id, obj(json!({"icon": null})), None, None).unwrap();
        assert!(t.fm.get("icon").is_none());
    }

    #[test]
    fn task_groups() {
        let (_d, w) = ws();
        w.create("project", obj(json!({"name": "A"})), "").unwrap();
        let global = w.create("group", obj(json!({"title": "Release prep", "color": "green"})), "").unwrap();
        assert_eq!((global.id.as_str(), global.path.as_str()), ("group-release-prep", "Tasks/Groups/Release prep.md"));
        let own = w.create("group", obj(json!({"title": "Polish", "project": "a"})), "").unwrap();
        assert_eq!(own.path, "Projects/A/Tasks/Groups/Polish.md");
        assert_eq!(own.project.as_deref(), Some("a"));
        // A group file lies in a Tasks folder, but it is not a task.
        assert_eq!(w.scan().records.iter().filter(|r| r.kind == "task").count(), 0);

        // A task joins a group that exists, of its own project or not.
        let t = w.create("task", obj(json!({"title": "T", "project": "a", "group": global.id})), "").unwrap();
        assert_eq!(t.str("group"), Some("group-release-prep"));
        let t = w.update(&t.id, obj(json!({"group": own.id})), None, None).unwrap();
        assert_eq!(t.str("group"), Some("group-polish"));
        assert!(w.update(&t.id, obj(json!({"group": "group-missing"})), None, None).is_err());
        assert!(w.create("task", obj(json!({"title": "U", "group": "group-missing"})), "").is_err());
        assert!(w.update(&t.id, obj(json!({"group": 7})), None, None).is_err());

        // Which of the group's folders are open is kept in its file: one per board column, one for the list.
        let opened = w.update(&global.id, obj(json!({"open": ["todo", "list"]})), None, None).unwrap();
        assert_eq!(opened.fm.get("open"), Some(&json!(["todo", "list"])));
        assert_eq!(opened.str("color"), Some("green"));
        let closed = w.update(&global.id, obj(json!({"open": null})), None, None).unwrap();
        assert!(closed.fm.get("open").is_none());
        assert!(w.update(&global.id, obj(json!({"open": true})), None, None).is_err());
        assert!(w.update(&global.id, obj(json!({"open": ["somewhere"]})), None, None).is_err());
        // The column an empty folder waits in.
        let made = w.create("group", obj(json!({"title": "In review", "column": "review"})), "").unwrap();
        assert_eq!(made.str("column"), Some("review"));
        assert!(w.create("group", obj(json!({"title": "Nowhere", "column": "shelf"})), "").is_err());

        // Moving a folder to another column moves the tasks it holds there, and nothing else.
        let in_todo = w.create("task", obj(json!({"title": "Stays", "group": global.id})), "").unwrap();
        let in_review = w.create("task", obj(json!({"title": "Goes", "group": global.id, "status": "review"})), "").unwrap();
        let loose = w.create("task", obj(json!({"title": "Loose", "status": "review"})), "").unwrap();
        w.update(&global.id, obj(json!({"open": ["review", "list"]})), None, None).unwrap();
        assert_eq!(w.move_group(&global.id, "review", "done").unwrap(), vec![in_review.id.clone()]);
        let snap = w.scan();
        let rec = |id: &str| snap.records.iter().find(|r| r.id == id).unwrap().clone();
        assert_eq!(rec(&in_review.id).str("status"), Some("done"));
        assert!(rec(&in_review.id).fm.contains_key("completed"));
        assert_eq!(rec(&in_todo.id).str("status"), Some("todo"));
        assert_eq!(rec(&loose.id).str("status"), Some("review"));
        // The folder was open in the column it left, so it is open where it went.
        assert_eq!(rec(&global.id).fm.get("open"), Some(&json!(["list", "done"])));
        assert!(rec(&global.id).fm.get("column").is_none());
        // An empty folder has nothing to move but itself.
        assert!(w.move_group(&made.id, "review", "blocked").unwrap().is_empty());
        assert_eq!(w.scan().records.iter().find(|r| r.id == made.id).unwrap().str("column"), Some("blocked"));
        assert!(w.move_group(&global.id, "todo", "shelf").is_err());
        assert!(w.move_group("group-missing", "todo", "done").is_err());
        for id in [&in_todo.id, &in_review.id, &loose.id] {
            w.delete(id).unwrap();
        }

        // Deleting a group keeps its tasks and takes them out of it.
        let other = w.create("task", obj(json!({"title": "Other", "group": global.id})), "").unwrap();
        w.delete(&own.id).unwrap();
        let snap = w.scan();
        let task = |id: &str| snap.records.iter().find(|r| r.id == id).unwrap();
        assert!(task(&t.id).fm.get("group").is_none());
        assert_eq!(task(&other.id).str("group"), Some("group-release-prep"));
        assert!(snap.records.iter().all(|r| r.id != own.id));
    }

    #[test]
    fn income_entries() {
        let (_d, w) = ws();
        let r = w.create("income", obj(json!({"title": "Salary", "amount": 1500, "currency": "USD", "received": "2026-03-05", "category": "Salary"})), "").unwrap();
        assert_eq!(r.kind, "income");
        assert_eq!(r.path, "Income/2026-03-05 Salary.md");
        assert_eq!(r.id, "income-20260305-salary");
        // The same thing next month is a new file with its own id.
        let r2 = w.create("income", obj(json!({"title": "Salary", "amount": 1500, "received": "2026-04-05"})), "").unwrap();
        assert_ne!(r2.id, r.id);
        assert_eq!(r2.str("currency"), Some("USD"));
        // Validation: amount must be a non-negative number, received a date.
        assert!(w.create("income", obj(json!({"title": "X", "amount": "a lot"})), "").is_err());
        assert!(w.update(&r.id, obj(json!({"amount": -5})), None, None).is_err());
        assert!(w.update(&r.id, obj(json!({"received": "yesterday"})), None, None).is_err());
        // A file dropped into Income/ without a type is still read as income.
        assert_eq!(infer_kind("Income/2026-01-01 Gift.md"), "income");
    }

    #[test]
    fn expense_entries() {
        let (_d, w) = ws();
        let r = w.create("expense", obj(json!({"title": "Graphics tablet", "amount": 320, "currency": "EUR", "paid": "2026-03-05", "category": "Hardware", "payee": "Shop"})), "").unwrap();
        assert_eq!(r.kind, "expense");
        assert_eq!(r.path, "Expenses/2026-03-05 Graphics tablet.md");
        assert_eq!(r.id, "expense-20260305-graphics-tablet");
        // Defaults: today and USD. The folder exists in a new workspace.
        let r2 = w.create("expense", obj(json!({"title": "Domain", "amount": 12})), "").unwrap();
        assert_eq!(r2.str("currency"), Some("USD"));
        assert_eq!(r2.str("paid"), Some(fsutil::today().as_str()));
        assert!(w.root.join("Expenses").is_dir());
        // Validation: amount must be a non-negative number, paid a date.
        assert!(w.create("expense", obj(json!({"title": "X", "amount": "a lot"})), "").is_err());
        assert!(w.update(&r.id, obj(json!({"amount": -5})), None, None).is_err());
        assert!(w.update(&r.id, obj(json!({"paid": "yesterday"})), None, None).is_err());
        // `paid` means a date only on expenses: other records keep their own meaning of the word.
        let t = w.create("task", obj(json!({"title": "T", "paid": true})), "").unwrap();
        assert!(t.issues.is_empty(), "{:?}", t.issues);
        // A file dropped into Expenses/ without a type is still read as an expense.
        assert_eq!(infer_kind("Expenses/2026-01-01 Coffee.md"), "expense");
        let snap = w.scan();
        assert!(snap.issues.is_empty(), "{:?}", snap.issues);
    }

    #[test]
    fn subscription_history_is_kept() {
        let (_d, w) = ws();
        let today = fsutil::today();
        let s = w.create("subscription", obj(json!({"name": "S", "price": 10, "currency": "USD", "billing_period": "monthly", "started": "2021-01-01"})), "").unwrap();
        // Nothing is invented at creation.
        assert!(s.fm.get("cancelled_on").is_none() && s.fm.get("pauses").is_none());
        // Price change -> history with the previous price.
        let s2 = w.update(&s.id, obj(json!({"price": 12})), None, None).unwrap();
        assert_eq!(s2.fm["price_history"][0]["previous"], 10.0);
        assert_eq!(s2.fm["price_history"][0]["date"], today.as_str());
        // Pause opens a period, resuming closes it.
        let p = w.update(&s.id, obj(json!({"status": "paused"})), None, None).unwrap();
        assert_eq!(p.fm["pauses"][0]["from"], today.as_str());
        assert!(p.fm["pauses"][0].get("to").is_none());
        let a = w.update(&s.id, obj(json!({"status": "active"})), None, None).unwrap();
        assert_eq!(a.fm["pauses"][0]["to"], today.as_str());
        // Cancelling stamps the date, reactivating removes it, an explicit date wins.
        let c = w.update(&s.id, obj(json!({"status": "cancelled"})), None, None).unwrap();
        assert_eq!(c.str("cancelled_on"), Some(today.as_str()));
        let a = w.update(&s.id, obj(json!({"status": "active"})), None, None).unwrap();
        assert!(a.fm.get("cancelled_on").is_none());
        let c = w.update(&s.id, obj(json!({"status": "cancelled", "cancelled_on": "2022-05-05"})), None, None).unwrap();
        assert_eq!(c.str("cancelled_on"), Some("2022-05-05"));
        // Cancellation before the start is refused with a fix in the message.
        let err = w.update(&s.id, obj(json!({"cancelled_on": "2020-01-01"})), None, None).unwrap_err();
        assert!(err.to_string().contains("earlier than `started`"));
        assert!(w.create("subscription", obj(json!({"name": "Bad", "price": 1, "started": "2022-01-01", "cancelled_on": "2021-01-01"})), "").is_err());
        // Paused periods can be set by hand, but must make sense.
        let p = w.update(&s.id, obj(json!({"pauses": [{"from": "2021-03-01", "to": "2021-04-01"}]})), None, None).unwrap();
        assert_eq!(p.fm["pauses"].as_array().unwrap().len(), 1);
        assert!(w.update(&s.id, obj(json!({"pauses": [{"from": "2021-04-01", "to": "2021-03-01"}]})), None, None).is_err());
        assert!(w.update(&s.id, obj(json!({"pauses": [{"to": "2021-03-01"}]})), None, None).is_err());
    }

    #[test]
    fn rate_changes_are_remembered() {
        let (_d, w) = ws();
        w.update_config(obj(json!({"base_currency": "USD", "exchange_rates": {"EUR": 1.2}}))).unwrap();
        // A first rate has no "before".
        assert!(w.config().get("exchange_rate_history").is_none());
        w.update_config(obj(json!({"exchange_rates": {"EUR": 1.1, "THB": 0.03}}))).unwrap();
        let c = w.config();
        let h = c["exchange_rate_history"].as_array().unwrap();
        assert_eq!(h.len(), 1);
        assert_eq!(h[0]["currency"], "EUR");
        assert_eq!(h[0]["previous"], 1.2);
        assert_eq!(c["exchange_rates"]["THB"], 0.03);
        // Saving the same rates again (even with rounding noise) adds nothing.
        w.update_config(obj(json!({"exchange_rates": {"EUR": 1.1000000001, "THB": 0.03}}))).unwrap();
        assert_eq!(w.config()["exchange_rate_history"].as_array().unwrap().len(), 1);
        // A second edit on the same day stays one change from the original rate.
        w.update_config(obj(json!({"exchange_rates": {"EUR": 1.15, "THB": 0.03}}))).unwrap();
        let c = w.config();
        let h = c["exchange_rate_history"].as_array().unwrap();
        assert_eq!(h.len(), 1);
        assert_eq!(h[0]["previous"], 1.2);
        assert_eq!(h[0]["rate"], 1.15);
        // A rate typed the wrong way round and then fixed is a correction, not history.
        w.update_config(obj(json!({"exchange_rates": {"EUR": 1.15, "THB": 33.97}}))).unwrap();
        w.update_config(obj(json!({"exchange_rates": {"EUR": 1.15, "THB": 0.0294}}))).unwrap();
        let c = w.config();
        assert!(c["exchange_rate_history"].as_array().unwrap().iter().all(|e| e["currency"] != "THB"));
    }

    #[test]
    fn task_close_date_follows_status() {
        let (_d, w) = ws();
        let t = w.create("task", obj(json!({"title": "T"})), "").unwrap();
        assert!(t.fm.get("completed").is_none());
        let done = w.update(&t.id, obj(json!({"status": "done"})), None, None).unwrap();
        assert_eq!(done.str("completed"), Some(fsutil::today().as_str()));
        // Archiving a closed task keeps the date; reopening removes it.
        let arch = w.update(&t.id, obj(json!({"status": "archived"})), None, None).unwrap();
        assert!(arch.fm.contains_key("completed"));
        let open = w.update(&t.id, obj(json!({"status": "todo"})), None, None).unwrap();
        assert!(open.fm.get("completed").is_none());
        // An explicit date wins, and a task created as done gets one.
        let set = w.update(&t.id, obj(json!({"status": "done", "completed": "2026-01-02"})), None, None).unwrap();
        assert_eq!(set.str("completed"), Some("2026-01-02"));
        let born = w.create("task", obj(json!({"title": "Born done", "status": "done"})), "").unwrap();
        assert!(born.fm.contains_key("completed"));
    }

    #[test]
    fn create_project_and_tasks() {
        let (_d, w) = ws();
        let p = w.create("project", obj(json!({"name": "Space Shooter"})), "").unwrap();
        assert_eq!(p.id, "space-shooter");
        assert_eq!(p.path, "Projects/Space Shooter/project.md");
        let t1 = w.create("task", obj(json!({"title": "Fix export", "project": "space-shooter"})), "").unwrap();
        let t2 = w.create("task", obj(json!({"title": "Fix export", "project": "space-shooter"})), "").unwrap();
        assert_eq!(t1.id, "task-space-shooter-001");
        assert_eq!(t2.id, "task-space-shooter-002");
        assert_eq!(t2.path, "Projects/Space Shooter/Tasks/Fix export (2).md");
        let g = w.create("task", obj(json!({"title": "Global"})), "").unwrap();
        assert_eq!(g.id, "task-g-001");
        let snap = w.scan();
        let t = snap.records.iter().find(|r| r.id == "task-space-shooter-001").unwrap();
        assert_eq!(t.project.as_deref(), Some("space-shooter"));
        assert!(snap.issues.is_empty(), "{:?}", snap.issues);
    }

    #[test]
    fn update_detects_conflicts_and_preserves_body() {
        let (_d, w) = ws();
        w.create("project", obj(json!({"name": "A"})), "").unwrap();
        let t = w.create("task", obj(json!({"title": "T", "project": "a", "custom": 1})), "Body text\n").unwrap();
        let u = w.update(&t.id, obj(json!({"status": "done"})), None, Some(&t.hash)).unwrap();
        assert_eq!(u.fm["status"], "done");
        assert_eq!(u.fm["custom"], 1);
        assert!(u.body.contains("Body text"));
        // stale hash -> conflict
        let err = w.update(&t.id, obj(json!({"status": "todo"})), None, Some(&t.hash)).unwrap_err();
        assert!(err.to_string().contains("conflict"));
        // invalid value rejected
        assert!(w.update(&t.id, obj(json!({"status": "nope"})), None, None).is_err());
    }

    #[test]
    fn move_and_delete_task() {
        let (_d, w) = ws();
        w.create("project", obj(json!({"name": "A"})), "").unwrap();
        w.create("project", obj(json!({"name": "B"})), "").unwrap();
        let t = w.create("task", obj(json!({"title": "T", "project": "a"})), "").unwrap();
        let m = w.move_task(&t.id, Some("b")).unwrap();
        assert_eq!(m.path, "Projects/B/Tasks/T.md");
        assert_eq!(m.id, t.id);
        let g = w.move_task(&t.id, None).unwrap();
        assert_eq!(g.path, "Tasks/Global/T.md");
        assert!(g.fm.get("project").is_none());
        let to = w.delete(&t.id).unwrap();
        assert_eq!(to, "Archive/Deleted/T.md");
        // The file is kept for recovery but is no longer a record.
        assert!(w.root.join("Archive/Deleted/T.md").is_file());
        assert!(w.scan().records.iter().all(|r| r.id != t.id));
    }

    #[test]
    fn infer_and_repair() {
        let (d, w) = ws();
        std::fs::create_dir_all(d.path().join("Projects/X/Tasks")).unwrap();
        std::fs::write(d.path().join("Projects/X/project.md"), "---\nname: X\n---\n").unwrap();
        std::fs::write(d.path().join("Projects/X/Tasks/a.md"), "---\ntitle: A\n---\nkeep\n").unwrap();
        let snap = w.scan();
        assert!(snap.records.iter().any(|r| r.kind == "task" && r.id.starts_with("path:")));
        let changed = w.repair().unwrap();
        assert_eq!(changed.len(), 2);
        let snap = w.scan();
        let t = snap.records.iter().find(|r| r.kind == "task").unwrap();
        assert_eq!(t.project.as_deref(), Some("x"));
        assert!(t.body.contains("keep"));
    }

    /// Separate `Workspace` values on one folder share no mutex, like separate processes: only the
    /// lock file keeps their writes apart.
    #[test]
    fn writers_in_parallel_lose_nothing() {
        let (d, _w) = ws();
        let root = d.path().to_path_buf();
        let ids: Vec<String> = std::thread::scope(|sc| {
            let hands: Vec<_> = (0..6)
                .map(|_| {
                    let root = root.clone();
                    sc.spawn(move || {
                        let w = Workspace::open(&root).unwrap();
                        (0..5).map(|_| w.create("task", obj(json!({"title": "Same title"})), "").unwrap().id).collect::<Vec<_>>()
                    })
                })
                .collect();
            hands.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        let unique: HashSet<&String> = ids.iter().collect();
        assert_eq!((ids.len(), unique.len()), (30, 30), "duplicate ids: {ids:?}");

        let target = ids[0].clone();
        std::thread::scope(|sc| {
            for i in 0..6 {
                let (root, target) = (root.clone(), target.clone());
                sc.spawn(move || {
                    let w = Workspace::open(&root).unwrap();
                    for j in 0..3 {
                        w.update(&target, obj(json!({format!("note_{i}_{j}"): "kept"})), None, None).unwrap();
                    }
                });
            }
        });
        let w = Workspace::open(&root).unwrap();
        let snap = w.scan();
        let rec = snap.records.iter().find(|r| r.id == target).unwrap();
        for i in 0..6 {
            for j in 0..3 {
                assert_eq!(rec.str(&format!("note_{i}_{j}")), Some("kept"), "lost change note_{i}_{j}");
            }
        }
        // The lock file is there, but it is not a record and not a problem of the workspace.
        assert!(root.join(LOCK_FILE).is_file());
        assert_eq!(snap.records.iter().filter(|r| r.kind == "task").count(), 30);
        assert!(snap.issues.is_empty(), "{:?}", snap.issues);
    }

    /// Two agents in two processes claim one task at once: exactly one gets it.
    #[test]
    fn a_race_of_claims_has_one_winner() {
        let (d, w) = ws();
        let id = w.create("task", obj(json!({"title": "Contested"})), "").unwrap().id;
        let root = d.path().to_path_buf();
        let results: Vec<bool> = std::thread::scope(|sc| {
            let hands: Vec<_> = (0..6)
                .map(|i| {
                    let (root, id) = (root.clone(), id.clone());
                    sc.spawn(move || Workspace::open(&root).unwrap().claim_task(&id, &format!("agent-{i}"), None, None).is_ok())
                })
                .collect();
            hands.into_iter().map(|h| h.join().unwrap()).collect()
        });
        assert_eq!(results.iter().filter(|ok| **ok).count(), 1, "{results:?}");
    }

    #[test]
    fn claims_run_out_and_end_with_the_task() {
        let (_d, w) = ws();
        let id = w.create("task", obj(json!({"title": "Work"})), "").unwrap().id;
        let c = w.claim_task(&id, "Claude", None, None).unwrap();
        assert!(c.key.starts_with("c-"));
        let err = w.claim_task(&id, "Codex", None, None).unwrap_err().to_string();
        assert!(err.contains("claimed by Claude"), "{err}");
        // The same key extends the claim and keeps it.
        assert_eq!(w.claim_task(&id, "Claude", None, Some(&c.key)).unwrap().key, c.key);
        assert!(w.release_task(&id, Some("c-wrong")).is_err());
        // A claim that ran out is free for anyone.
        w.update(&id, obj(json!({"claim_until": "2000-01-01T00:00:00"})), None, None).unwrap();
        let next = w.claim_task(&id, "Codex", None, None).unwrap();
        assert_ne!(next.key, c.key);
        assert_eq!(next.by, "Codex");
        // Done: the claim goes by itself, and a done task cannot be claimed.
        w.update(&id, obj(json!({"status": "done"})), None, None).unwrap();
        let rec = w.find(&id).unwrap();
        assert!(CLAIM_FIELDS.iter().all(|k| !rec.fm.contains_key(*k)), "{:?}", rec.fm);
        assert!(w.claim_task(&id, "Claude", None, None).is_err());
        assert!(!w.release_task(&id, None).unwrap());
    }

    #[test]
    fn the_queue_gives_ready_tasks_in_order() {
        let (_d, w) = ws();
        let t = |title: &str, extra: Value| {
            let mut f = obj(json!({"title": title}));
            f.extend(obj(extra));
            w.create("task", f, "").unwrap().id
        };
        let low = t("Low", json!({"priority": "low"}));
        let first = t("High, due soon", json!({"priority": "high", "due": "2026-01-01"}));
        let later = t("High, due later", json!({"priority": "high", "due": "2026-02-01"}));
        let waits = t("Critical but waiting", json!({"priority": "critical", "depends_on": [low]}));
        let _backlog = t("Backlog", json!({"priority": "critical", "status": "backlog"}));
        let taken = t("Critical, taken", json!({"priority": "critical"}));
        w.claim_task(&taken, "Other", None, None).unwrap();

        let (rec, c) = w.next_task("Claude", Some("a"), None, None).unwrap().unwrap();
        assert_eq!(rec.id, first);
        assert_eq!((rec.str("status"), rec.str("claimed_by")), (Some("in_progress"), Some("Claude (a)")));
        assert_eq!(rec.str("claim"), Some(c.key.as_str()));
        assert_eq!(w.next_task("Claude", None, None, None).unwrap().unwrap().0.id, later);
        assert_eq!(w.next_task("Claude", None, None, None).unwrap().unwrap().0.id, low);
        // Its dependency is in progress now, not done: the waiting task is still not given.
        assert!(w.next_task("Claude", None, None, None).unwrap().is_none());
        w.update(&low, obj(json!({"status": "done"})), None, None).unwrap();
        assert_eq!(w.next_task("Claude", None, None, None).unwrap().unwrap().0.id, waits);
    }

    #[test]
    fn agents_asking_at_once_get_different_tasks() {
        let (d, w) = ws();
        for i in 0..4 {
            w.create("task", obj(json!({"title": format!("Job {i}")})), "").unwrap();
        }
        let root = d.path().to_path_buf();
        let got: Vec<Option<String>> = std::thread::scope(|sc| {
            let hands: Vec<_> = (0..6)
                .map(|i| {
                    let root = root.clone();
                    sc.spawn(move || Workspace::open(&root).unwrap().next_task(&format!("agent-{i}"), None, None, None).unwrap().map(|(r, _)| r.id))
                })
                .collect();
            hands.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let given: Vec<&String> = got.iter().flatten().collect();
        let unique: HashSet<&&String> = given.iter().collect();
        assert_eq!((given.len(), unique.len()), (4, 4), "{got:?}");
    }

    #[test]
    fn a_closed_recurring_task_comes_back_once() {
        let (_d, w) = ws();
        let id = w.create("task", obj(json!({"title": "Weekly review", "repeat": "weekly", "due": "2020-01-06", "priority": "high", "tags": ["review"]})), "Look at the board.\n").unwrap().id;
        assert!(w.update(&id, obj(json!({"repeat": "hourly"})), None, None).is_err());
        let closed = w.update(&id, obj(json!({"status": "done"})), None, None).unwrap();
        let next_id = closed.str("repeated_as").unwrap().to_string();
        let next = w.find(&next_id).unwrap();
        assert_eq!((next.str("title"), next.str("status"), next.str("priority"), next.str("repeat")), (Some("Weekly review"), Some("todo"), Some("high"), Some("weekly")));
        assert!(next.body.contains("Look at the board."));
        // The next due date is a Monday after today, a whole number of weeks after the first.
        let due = chrono::NaiveDate::parse_from_str(next.str("due").unwrap(), "%Y-%m-%d").unwrap();
        assert!(due > chrono::Local::now().date_naive());
        assert_eq!((due - chrono::NaiveDate::from_ymd_opt(2020, 1, 6).unwrap()).num_days() % 7, 0);
        // Reopened and closed again: no second copy.
        w.update(&id, obj(json!({"status": "todo"})), None, None).unwrap();
        w.update(&id, obj(json!({"status": "done"})), None, None).unwrap();
        assert_eq!(w.scan().records.iter().filter(|r| r.str("title") == Some("Weekly review")).count(), 2);
    }

    #[test]
    fn a_new_project_gets_the_template_tasks() {
        let (d, w) = ws();
        std::fs::create_dir_all(d.path().join("_Templates")).unwrap();
        std::fs::write(d.path().join(TEMPLATE_FILE), "# Project tasks\nA note, not a task.\n\n- Write the README !h #docs\n- [ ] Set up CI\n").unwrap();
        let p = w.create("project", obj(json!({"name": "Fresh"})), "").unwrap().id;
        let made = w.apply_project_template(&p).unwrap();
        assert_eq!(made.iter().map(|t| t.title()).collect::<Vec<_>>(), vec!["Write the README", "Set up CI"]);
        assert_eq!((made[0].str("priority"), made[0].project.as_deref()), (Some("high"), Some(p.as_str())));
        // The template itself is not a record.
        assert!(w.scan().records.iter().all(|r| !r.path.starts_with("_Templates")));
    }

    #[test]
    fn score() {
        let f = obj(json!({"value": 5, "progress": 75, "remaining_effort": "S", "complexity": "medium"}));
        assert_eq!(finish_score(&f), 4.75);
    }
}

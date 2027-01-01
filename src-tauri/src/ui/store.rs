//! What the window knows: the records of the workspace, the settings, and what is open.
//!
//! Nothing slow runs on the thread that draws. Reading and writing files, Git and the network run
//! in the background (`run`, `write`), and their result comes back to the next frame.

use super::meta;
use super::tr;
use super::theme;
use crate::commands::{self, Preferences};
use crate::desk::UiEvent;
use crate::mcp::Activity;
use crate::settings::Settings;
use crate::state::AppState;
use crate::workspace::{Record, Snapshot};
use parking_lot::Mutex;
use serde_json::{Map, Value};
use std::collections::{HashMap, VecDeque};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub type Rec = Arc<Record>;
pub type Fields = Map<String, Value>;
pub type Res<T> = Result<T, String>;

/// Fields of a record from pairs: `fields([("status", json!("done"))])`.
/// How long a changed record stays outlined, in seconds.
const FLASH: f64 = 1.6;

pub fn fields<const N: usize>(pairs: [(&str, Value); N]) -> Fields {
    pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum View {
    Dashboard,
    Tasks,
    Projects,
    Project,
    Repositories,
    Subscriptions,
    Income,
    Expenses,
    Docs,
    Reports,
    Agents,
    Support,
    Settings,
}

impl View {
    pub fn of(name: &str) -> Option<Self> {
        Some(match name {
            "dashboard" => Self::Dashboard,
            "tasks" => Self::Tasks,
            "projects" => Self::Projects,
            "project" => Self::Project,
            "repositories" => Self::Repositories,
            "subscriptions" => Self::Subscriptions,
            "income" => Self::Income,
            "expenses" => Self::Expenses,
            "docs" => Self::Docs,
            "reports" => Self::Reports,
            "agents" => Self::Agents,
            "support" => Self::Support,
            "settings" => Self::Settings,
            _ => return None,
        })
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Route {
    pub view: View,
    pub id: Option<String>,
}

/// The records of the open workspace. Records whose files did not change stay the same objects
/// from one reading to the next.
#[derive(Default)]
pub struct Snap {
    pub root: String,
    pub name: String,
    pub config: Fields,
    pub issues: Vec<String>,
    pub records: Vec<Rec>,
    index: HashMap<String, usize>,
    kinds: HashMap<String, Vec<usize>>,
    /// Changes whenever anything above does: what a view works out is kept until then.
    pub rev: u64,
}

impl Snap {
    fn build(s: Snapshot, before: &HashMap<String, Rec>, rev: u64) -> Self {
        let records = s
            .records
            .into_iter()
            .map(|r| match before.get(&r.id) {
                Some(old) if old.hash == r.hash && old.path == r.path && old.mtime == r.mtime && old.computed == r.computed && old.issues == r.issues => old.clone(),
                _ => Arc::new(r),
            })
            .collect();
        let mut out = Self { root: s.root, name: s.name, config: s.config, issues: s.issues, records, rev, ..Default::default() };
        out.sort_out();
        out
    }

    fn sort_out(&mut self) {
        self.index = self.records.iter().enumerate().map(|(i, r)| (r.id.clone(), i)).collect();
        self.kinds.clear();
        for (i, r) in self.records.iter().enumerate() {
            self.kinds.entry(r.kind.clone()).or_default().push(i);
        }
    }

    pub fn get(&self, id: &str) -> Option<&Rec> {
        self.index.get(id).map(|i| &self.records[*i])
    }

    /// Records of one type: "project", "task", "group", "subscription", "income", "expense", …
    pub fn of(&self, kind: &str) -> impl Iterator<Item = &Rec> {
        self.kinds.get(kind).into_iter().flatten().map(|i| &self.records[*i])
    }

    pub fn list(&self, kind: &str) -> Vec<Rec> {
        self.of(kind).cloned().collect()
    }

    /// The title of a project, or its id when there is no such project.
    pub fn project_title(&self, id: &str) -> String {
        self.get(id).map(|p| p.title()).unwrap_or_else(|| id.to_string())
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Ok,
    Error,
    Info,
}

pub struct Toast {
    pub id: u64,
    pub kind: Kind,
    pub text: String,
    pub until: Instant,
}

/// What the "New task" window starts with.
#[derive(Clone, Default, Debug)]
pub struct NewTask {
    pub project: Option<String>,
    pub status: Option<String>,
    pub group: Option<String>,
}

type Done = Box<dyn FnOnce(&mut Store) + Send>;
type Job = Box<dyn FnOnce() + Send>;

/// Passes work to other threads and its results back.
#[derive(Clone)]
pub struct Jobs {
    ctx: egui::Context,
    done: Arc<Mutex<Vec<Done>>>,
    writer: mpsc::Sender<Job>,
}

impl Jobs {
    fn new(ctx: egui::Context) -> Self {
        let (writer, work) = mpsc::channel::<Job>();
        // One thread for all writes: they reach the files in the order they were made.
        std::thread::spawn(move || {
            while let Ok(job) = work.recv() {
                job();
            }
        });
        Self { ctx, done: Arc::default(), writer }
    }

    pub fn back(&self, f: impl FnOnce(&mut Store) + Send + 'static) {
        self.done.lock().push(Box::new(f));
        self.ctx.request_repaint();
    }
}

/// The result of one piece of background work, for the view that asked for it.
pub struct Slot<T>(Arc<Mutex<(Option<T>, bool)>>);

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self(Arc::new(Mutex::new((None, false))))
    }
}

impl<T: Send + 'static> Slot<T> {
    pub fn take(&self) -> Option<T> {
        self.0.lock().0.take()
    }
    pub fn busy(&self) -> bool {
        self.0.lock().1
    }
    /// Runs `work` in the background; its result is there for `take` when it ends.
    pub fn run(&self, s: &Store, work: impl FnOnce(&Arc<AppState>) -> T + Send + 'static) {
        let (slot, core, ctx) = (self.0.clone(), s.core.clone(), s.ctx.clone());
        slot.lock().1 = true;
        std::thread::spawn(move || {
            let out = work(&core);
            *slot.lock() = (Some(out), false);
            ctx.request_repaint();
        });
    }
}

/// Something read in the background and kept until its key changes. The old value stays while the
/// new one is read, so a page does not blink.
pub struct Load<T> {
    key: Option<String>,
    value: Option<Res<T>>,
    slot: Slot<(String, Res<T>)>,
}

impl<T> Default for Load<T> {
    fn default() -> Self {
        Self { key: None, value: None, slot: Slot::default() }
    }
}

impl<T: Send + 'static> Load<T> {
    pub fn get(&mut self, s: &Store, key: &str, work: impl FnOnce(&Arc<AppState>) -> Res<T> + Send + 'static) -> Option<&Res<T>> {
        if self.key.as_deref() != Some(key) {
            self.key = Some(key.to_string());
            let k = key.to_string();
            // A new slot: a slower answer to an older question is dropped.
            self.slot = Slot::default();
            self.slot.run(s, move |core| (k, work(core)));
        }
        if let Some((k, v)) = self.slot.take() {
            if self.key.as_deref() == Some(&k) {
                self.value = Some(v);
            }
        }
        self.value.as_ref()
    }
    pub fn loading(&self) -> bool {
        self.slot.busy()
    }
    /// Reads again at the next `get`.
    pub fn refresh(&mut self) {
        self.key = None;
    }
    /// Forgets the value too.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn ok(&self) -> Option<&T> {
        self.value.as_ref().and_then(|v| v.as_ref().ok())
    }
}

pub struct Store {
    pub core: Arc<AppState>,
    pub ctx: egui::Context,
    pub jobs: Jobs,
    pub snap: Option<Arc<Snap>>,
    pub settings: Settings,
    pub mcp: Value,
    pub activity: VecDeque<Activity>,
    pub route: Route,
    pub toasts: Vec<Toast>,
    pub palette: bool,
    pub new_task: Option<NewTask>,
    /// The task open in the side panel.
    pub editing: Option<String>,
    pub last_external: Option<Instant>,
    /// Records an agent or another program changed a moment ago, and when: they are outlined.
    pub touched: HashMap<String, f64>,
    /// A card is being dragged: a change from outside waits until it is dropped.
    pub dragging: bool,
    known: HashMap<String, Rec>,
    rev: u64,
    reload_at: Option<Instant>,
    reload_run: u64,
    writing: usize,
    reload_wanted: bool,
    external: bool,
    toast_id: u64,
}

impl Store {
    pub fn new(core: Arc<AppState>, ctx: egui::Context) -> Self {
        let settings = core.settings.read().clone();
        let activity = core.activity.lock().clone();
        let mut s = Self {
            jobs: Jobs::new(ctx.clone()),
            snap: None,
            mcp: core.mcp_info(),
            activity,
            settings,
            core,
            ctx,
            route: Route { view: View::Dashboard, id: None },
            toasts: Vec::new(),
            palette: false,
            new_task: None,
            editing: None,
            last_external: None,
            touched: HashMap::new(),
            dragging: false,
            known: HashMap::new(),
            rev: 1,
            reload_at: None,
            reload_run: 0,
            writing: 0,
            reload_wanted: false,
            external: false,
            toast_id: 0,
        };
        tr::apply(&s.settings.language);
        theme::apply(&s.ctx, &s.settings.theme);
        if s.core.workspace.read().is_some() {
            // Read before the first frame: the window opens with its content.
            match commands::snapshot(&s.core) {
                Ok(snap) => s.show(snap),
                Err(e) => s.error(e),
            }
        }
        s
    }

    pub fn open(&self) -> bool {
        self.snap.is_some()
    }

    /// The records; empty when no workspace is open.
    pub fn snap(&self) -> Arc<Snap> {
        self.snap.clone().unwrap_or_default()
    }

    pub fn get(&self, id: &str) -> Option<Rec> {
        self.snap.as_ref().and_then(|s| s.get(id).cloned())
    }

    // ------------------------------------------------------------ every frame

    /// Takes in what happened since the last frame.
    pub fn update(&mut self) {
        let done = std::mem::take(&mut *self.jobs.done.lock());
        for f in done {
            f(self);
        }
        for e in self.core.desk.take_events() {
            match e {
                UiEvent::Changed(by) => {
                    if by != "ui" {
                        self.last_external = Some(Instant::now());
                    }
                    self.external |= matches!(by, "agent" | "external");
                    self.reload_soon();
                }
                UiEvent::Activity(a) => {
                    self.activity.push_front(a);
                    self.activity.truncate(300);
                }
                UiEvent::NewTask => {
                    if self.open() {
                        self.new_task = Some(NewTask::default());
                    }
                }
                UiEvent::Open(to) => {
                    let (view, id) = to.split_once(':').map(|(v, i)| (v, Some(i.to_string()))).unwrap_or((&to, None));
                    if let (Some(view), true) = (View::of(view), self.open()) {
                        self.go(view);
                        if id.is_some() {
                            self.editing = id;
                        }
                    }
                }
            }
        }
        let now = Instant::now();
        if let Some(at) = self.reload_at {
            if now >= at {
                self.reload_at = None;
                self.reload();
            } else {
                self.ctx.request_repaint_after(at - now);
            }
        }
        self.toasts.retain(|t| t.until > now);
        if let Some(t) = self.toasts.iter().map(|t| t.until).min() {
            self.ctx.request_repaint_after(t - now);
        }
    }

    // ------------------------------------------------------------ reading

    /// Several changes in a row are read once.
    fn reload_soon(&mut self) {
        let at = Instant::now() + Duration::from_millis(120);
        self.reload_at = Some(at);
        self.ctx.request_repaint_after(Duration::from_millis(120));
    }

    pub fn reload(&mut self) {
        // A snapshot read during a write would undo the change already drawn on screen.
        if self.writing > 0 {
            self.reload_wanted = true;
            return;
        }
        self.reload_run += 1;
        let (run, core, jobs) = (self.reload_run, self.core.clone(), self.jobs.clone());
        std::thread::spawn(move || {
            let snap = commands::snapshot(&core);
            jobs.back(move |s| {
                if run != s.reload_run {
                    return;
                }
                if s.writing > 0 {
                    s.reload_wanted = true;
                    return;
                }
                match snap {
                    Ok(snap) => s.show(snap),
                    Err(e) if s.open() => s.error(e),
                    Err(_) => {}
                }
            });
        });
    }

    /// Makes this the content of the window.
    pub fn show(&mut self, raw: Snapshot) {
        let next = Snap::build(raw, &self.known, self.rev + 1);
        self.known = next.records.iter().map(|r| (r.id.clone(), r.clone())).collect();
        let external = std::mem::take(&mut self.external);
        if let Some(before) = &self.snap {
            let same = before.root == next.root
                && before.name == next.name
                && before.config == next.config
                && before.issues == next.issues
                && before.records.len() == next.records.len()
                && before.records.iter().zip(&next.records).all(|(a, b)| Arc::ptr_eq(a, b));
            if same {
                return;
            }
            if external && before.root == next.root {
                let now = self.ctx.input(|i| i.time);
                self.touched.retain(|_, at| now - *at < FLASH);
                self.touched.extend(next.records.iter().filter(|r| before.get(&r.id).map(|o| &o.hash) != Some(&r.hash)).map(|r| (r.id.clone(), now)));
            }
        }
        self.rev += 1;
        self.snap = Some(Arc::new(next));
    }

    /// Opens a workspace; `done` runs when it is on screen or could not be opened.
    pub fn open_workspace(&mut self, path: String, create: bool, name: Option<String>, done: impl FnOnce(&mut Store, bool) + Send + 'static) {
        let (core, jobs) = (self.core.clone(), self.jobs.clone());
        std::thread::spawn(move || {
            let snap = commands::open_workspace(&core, path, create, name);
            jobs.back(move |s| {
                let ok = match snap {
                    Ok(snap) => {
                        s.known.clear();
                        s.snap = None;
                        s.editing = None;
                        s.route = Route { view: View::Dashboard, id: None };
                        s.show(snap);
                        true
                    }
                    Err(e) => {
                        s.error(e);
                        false
                    }
                };
                s.refresh_info();
                done(s, ok);
            });
        });
    }

    pub fn close_workspace(&mut self) {
        if let Err(e) = commands::close_workspace(&self.core) {
            self.error(e);
        }
        self.snap = None;
        self.known.clear();
        self.editing = None;
        self.refresh_info();
    }

    /// Takes the settings and the state of the MCP server anew.
    pub fn refresh_info(&mut self) {
        self.settings = self.core.settings.read().clone();
        self.mcp = self.core.mcp_info();
    }

    // ------------------------------------------------------------ work in the background

    /// Runs `work` in the background and `done` with its result on the thread that draws.
    pub fn run<T: Send + 'static>(&self, work: impl FnOnce(&Arc<AppState>) -> T + Send + 'static, done: impl FnOnce(&mut Store, T) + Send + 'static) {
        let (core, jobs) = (self.core.clone(), self.jobs.clone());
        std::thread::spawn(move || {
            let out = work(&core);
            jobs.back(move |s| done(s, out));
        });
    }

    /// Like `run` for a change of workspace files: writes keep their order, and the window reads
    /// the files anew after the last of them. An error is shown.
    pub fn write<T: Send + 'static>(&mut self, work: impl FnOnce(&Arc<AppState>) -> Res<T> + Send + 'static, done: impl FnOnce(&mut Store, Option<T>) + Send + 'static) {
        self.writing += 1;
        let (core, jobs) = (self.core.clone(), self.jobs.clone());
        let job: Job = Box::new(move || {
            let out = work(&core);
            jobs.back(move |s| {
                s.writing -= 1;
                let out = match out {
                    Ok(v) => Some(v),
                    Err(e) => {
                        s.error(e);
                        None
                    }
                };
                done(s, out);
                if s.writing == 0 {
                    s.reload_wanted = false;
                    s.reload();
                }
            });
        });
        let _ = self.jobs.writer.send(job);
    }

    /// Draws changed records at once, before they are written. The reading that follows every
    /// write puts back what could not be written.
    pub fn edit_now(&mut self, mut change: impl FnMut(&mut Vec<Rec>)) {
        let Some(snap) = &self.snap else { return };
        self.rev += 1;
        let mut next = Snap {
            root: snap.root.clone(),
            name: snap.name.clone(),
            config: snap.config.clone(),
            issues: snap.issues.clone(),
            records: snap.records.clone(),
            rev: self.rev,
            ..Default::default()
        };
        change(&mut next.records);
        next.sort_out();
        self.snap = Some(Arc::new(next));
    }

    /// Draws new values of fields of one record; null removes a field.
    pub fn set_now(&mut self, id: &str, changes: &Fields, body: Option<&str>) {
        self.edit_now(|records| {
            if let Some(r) = records.iter_mut().find(|r| r.id == id) {
                let r = Arc::make_mut(r);
                for (k, v) in changes {
                    if v.is_null() {
                        r.fm.remove(k);
                    } else {
                        r.fm.insert(k.clone(), v.clone());
                    }
                }
                if let Some(b) = body {
                    r.body = b.to_string();
                }
            }
        });
    }

    /// Changes fields of a record: drawn at once, then written.
    pub fn patch(&mut self, id: &str, changes: Fields) {
        self.patch_then(id, changes, None, |_, _| {});
    }

    pub fn patch_then(&mut self, id: &str, changes: Fields, body: Option<String>, done: impl FnOnce(&mut Store, Option<Record>) + Send + 'static) {
        self.set_now(id, &changes, body.as_deref());
        let id = id.to_string();
        self.write(move |core| commands::update_record(core, id, changes, body, None), done);
    }

    /// Changes one field: `s.set(&t.id, "status", json!("done"))`. Null removes it.
    pub fn set(&mut self, id: &str, key: &str, value: Value) {
        self.patch(id, fields([(key, value)]));
    }

    pub fn create(&mut self, kind: &str, fields: Fields, body: Option<String>, done: impl FnOnce(&mut Store, Option<Record>) + Send + 'static) {
        let kind = kind.to_string();
        self.write(move |core| commands::create_record(core, kind, fields, body), done);
    }

    pub fn delete(&mut self, id: &str, done: impl FnOnce(&mut Store, bool) + Send + 'static) {
        let id = id.to_string();
        self.write(move |core| commands::delete_record(core, id), |s, out| done(s, out.is_some()));
    }

    // ------------------------------------------------------------ the window

    pub fn go(&mut self, view: View) {
        self.go_to(view, None);
    }

    pub fn go_to(&mut self, view: View, id: Option<String>) {
        if view != View::Tasks {
            self.editing = None;
        }
        self.route = Route { view, id };
        self.ctx.request_repaint();
    }

    pub fn toast(&mut self, text: impl Into<String>, kind: Kind) {
        self.toast_id += 1;
        let stay = Duration::from_millis(if kind == Kind::Error { 7000 } else { 3200 });
        self.toasts.push(Toast { id: self.toast_id, kind, text: text.into(), until: Instant::now() + stay });
        self.ctx.request_repaint();
    }
    pub fn ok(&mut self, text: impl Into<String>) {
        self.toast(text, Kind::Ok);
    }
    pub fn info(&mut self, text: impl Into<String>) {
        self.toast(text, Kind::Info);
    }
    pub fn error(&mut self, text: impl Into<String>) {
        self.toast(text, Kind::Error);
    }

    /// Opens a page in the browser.
    pub fn open_link(&self, url: &str) {
        self.ctx.open_url(egui::OpenUrl::new_tab(url));
    }

    /// Opens a file or folder in the program the system has for it.
    pub fn open_path(&mut self, path: &str) {
        let program = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        match std::process::Command::new(program).arg(path).spawn() {
            // Waited for, so no finished process is left behind.
            Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
            Err(e) => self.error(format!("{program}: {e}")),
        }
    }

    /// Remembers a choice of the interface.
    pub fn prefer(&mut self, p: Preferences) {
        match commands::save_preferences(&self.core, p) {
            Ok(()) => self.settings = self.core.settings.read().clone(),
            Err(e) => self.error(e),
        }
    }

    pub fn set_theme(&mut self, id: &str) {
        theme::apply(&self.ctx, id);
        self.prefer(Preferences { theme: Some(id.to_string()), ..Default::default() });
    }

    pub fn set_language(&mut self, id: &str) {
        tr::apply(id);
        // Derived texts (sorted names, groups) are worked out again.
        self.rev += 1;
        self.edit_now(|_| {});
        self.prefer(Preferences { language: Some(id.to_string()), ..Default::default() });
    }

    pub fn toggle_sidebar(&mut self) {
        let now = !self.settings.sidebar_collapsed;
        self.prefer(Preferences { sidebar_collapsed: Some(now), ..Default::default() });
    }

    // ------------------------------------------------------------ anonymous mode

    pub fn set_anonymous(&mut self, enabled: Option<bool>, project: Option<String>, section: Option<String>, hidden: Option<bool>) {
        match commands::set_anonymous(&self.core, enabled, project, section, hidden) {
            Ok(s) => self.settings = s,
            Err(e) => self.error(e),
        }
    }

    /// Is this project marked as hidden in anonymous mode (on or not)?
    pub fn marked(&self, project: &str) -> bool {
        self.settings.anonymous_projects.iter().any(|p| p == project)
    }

    /// Is everything of this project unreadable on screen now?
    pub fn hidden(&self, project: Option<&str>) -> bool {
        self.settings.anonymous_mode && project.is_some_and(|p| self.marked(p))
    }

    pub fn rec_hidden(&self, r: &Record) -> bool {
        self.hidden(if r.kind == "project" { Some(&r.id) } else { r.project.as_deref() })
    }

    /// Is this money page ("subscriptions", "income", "expenses") hidden in anonymous mode?
    pub fn section_marked(&self, section: &str) -> bool {
        let ws = self.settings.workspace.as_deref().unwrap_or("");
        !self.settings.anonymous_shown.get(ws).is_some_and(|l| l.iter().any(|x| x == section))
    }

    pub fn section_hidden(&self, section: &str) -> bool {
        self.settings.anonymous_mode && self.section_marked(section)
    }

    /// Agent activity lines mention ids like `project=my-game` or `id=task-my-game-001`.
    pub fn activity_hidden(&self, a: &Activity) -> bool {
        self.settings.anonymous_mode && self.settings.anonymous_projects.iter().any(|id| a.summary.contains(&format!("={id}")) || a.summary.contains(&format!("-{id}-")))
    }

    /// A line of the agent log: hidden when it names a hidden project's id.
    pub fn log_hidden(&self, text: &str) -> bool {
        self.settings.anonymous_mode && self.settings.anonymous_projects.iter().any(|id| text.contains(id.as_str()))
    }

    // ------------------------------------------------------------ sections

    /// Sections the owner hid from the sidebar: `hidden_sections` in workspace.md.
    pub fn section_off(&self, name: &str) -> bool {
        name != "dashboard" && self.snap.as_ref().and_then(|s| s.config.get("hidden_sections")).and_then(Value::as_array).is_some_and(|l| l.iter().any(|v| v.as_str() == Some(name)))
    }

    pub fn mcp_running(&self) -> bool {
        self.mcp.get("running").and_then(Value::as_bool).unwrap_or(false)
    }

    /// Frees a task an agent claimed. The owner is never locked out by a claim: the agent that
    /// held it is refused on its next change and takes another task.
    pub fn release_claim(&mut self, t: &Record) {
        let title = t.title();
        let changes = meta::CLAIM_FIELDS.iter().map(|k| (k.to_string(), Value::Null)).collect();
        self.patch_then(&t.id, changes, None, move |s, ok| {
            if ok.is_some() {
                s.ok(super::tr::trf("Released: {title}", &[("title", &title)]));
            }
        });
    }

    /// How strong the outline of a record that was changed from outside is now, 0 to 1.
    pub fn flash(&self, id: &str) -> f32 {
        let Some(at) = self.touched.get(id) else { return 0.0 };
        let age = self.ctx.input(|i| i.time) - at;
        if age >= FLASH {
            return 0.0;
        }
        self.ctx.request_repaint();
        1.0 - ((age as f32 - 0.5) / (FLASH as f32 - 0.5)).clamp(0.0, 1.0)
    }

    /// Outlines what shows a record while `flash` says so.
    pub fn outline(&self, ui: &egui::Ui, id: &str, rect: egui::Rect, radius: u8) {
        let k = self.flash(id);
        if k > 0.0 && ui.is_rect_visible(rect) {
            ui.painter().rect_stroke(rect.shrink(1.0), radius, egui::Stroke::new(2.0, theme::fade(theme::c().accent, k)), egui::StrokeKind::Inside);
        }
    }

    pub fn sync_shown(&self) -> bool {
        let fresh = Duration::from_secs(4);
        match self.last_external {
            Some(t) if t.elapsed() < fresh => {
                self.ctx.request_repaint_after(fresh - t.elapsed());
                true
            }
            _ => false,
        }
    }
}

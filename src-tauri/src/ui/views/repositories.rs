//! Repositories linked to projects: their state in Git, and which of them agents may read.
//! Everything here only reads a repository.

use super::super::heatmap::{self, DayCounts};
use super::super::icons;
use super::super::kit::*;
use super::super::meta;
use super::super::store::{fields, Load, Rec, Res, Slot, Snap, Store, View};
use super::super::theme::{c, fade};
use super::super::tr::{noun, plural, plural_of, tr, trf};
use super::super::Memo;
use super::settings::transfer::FolderDialog;
use super::settings::{act, entered, in_line, label_hint, tick, Flag};
use super::welcome::clean_path;
use crate::commands;
use crate::workspace::Record;
use chrono::Datelike;
use egui::{pos2, vec2, Align, Align2, Color32, Frame, Key, Layout, Margin, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// A linked repository as a card shows it.
pub struct Repo {
    pub path: String,
    /// The project this card is listed under, and its name.
    pub project: String,
    pub project_name: String,
    /// The repository's own name when the owner gave it one; otherwise a fallback from the core.
    pub label: String,
    pub custom: String,
    /// Every project that has this folder: when one of them is hidden, the card is unreadable.
    owners: Vec<String>,
}

impl Repo {
    /// The repositories of these projects, in their order.
    pub fn list<'a>(projects: impl Iterator<Item = &'a Rec>, snap: &Snap) -> Vec<Repo> {
        let mut owners: HashMap<String, Vec<String>> = HashMap::new();
        for p in snap.of("project") {
            for r in meta::project_repos(p) {
                owners.entry(meta::norm_repo(r)).or_default().push(p.id.clone());
            }
        }
        let one = |p: &Rec, r: &str| {
            let owners = owners.get(&meta::norm_repo(r)).cloned().unwrap_or_default();
            // A folder of several projects has one name: that of the first.
            let first = owners.first().and_then(|id| snap.get(id)).unwrap_or(p);
            Repo { path: r.to_string(), project: p.id.clone(), project_name: p.title(), label: meta::repo_label(first, r), custom: meta::repo_custom_name(first, r), owners }
        };
        projects.flat_map(|p| meta::project_repos(p).into_iter().map(|r| one(p, r)).collect::<Vec<_>>()).collect()
    }

    fn hidden(&self, s: &Store) -> bool {
        self.owners.iter().any(|p| s.hidden(Some(p)))
    }
}

/// Removes a repository path from a project (all three accepted fields).
pub fn unlink(s: &mut Store, project: &str, path: &str) {
    let Some(p) = s.get(project) else { return };
    let want = meta::norm_repo(path);
    let rest: Vec<String> = written(&p).into_iter().filter(|x| meta::norm_repo(x) != want).collect();
    let mut changes = fields([("repositories", if rest.is_empty() { Value::Null } else { json!(rest) })]);
    // Its display name goes with it.
    if p.fm.contains_key("repository_names") {
        changes.insert("repository_names".into(), meta::repo_names_without(&p, path));
    }
    for key in ["repository", "path"] {
        if meta::norm_repo(meta::text(&p, key)) == want {
            changes.insert(key.into(), Value::Null);
        }
    }
    s.patch(project, changes);
}

fn written(p: &Record) -> Vec<String> {
    meta::list(p, "repositories").into_iter().map(str::to_string).collect()
}

#[derive(Default)]
pub struct Repositories {
    list: Memo<Vec<Repo>>,
    days: Load<DayCounts>,
    days_at: Option<Instant>,
    cards: Cards,
    add: Option<Add>,
}

impl Repositories {
    pub fn show(&mut self, ui: &mut Ui, s: &mut Store) {
        let area = ui.available_rect_before_wrap();
        let snap = s.snap();
        let list = self.list.get(snap.rev, || Repo::list(snap.of("project"), &snap));
        // A folder dropped anywhere on this page is added.
        let (over, dropped) = ui.input(|i| (!i.raw.hovered_files.is_empty(), i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).find(|p| !p.as_os_str().is_empty())));
        if let Some(p) = dropped {
            self.add = Some(Add::new(crate::fsutil::display(&p)));
        }
        let shared = self.cards.shared(s, &list);
        let sub = if list.is_empty() {
            tr("Local folders and Git repositories linked to your projects.").to_string()
        } else {
            trf("{items} linked · {shared} readable by agents. Agents can only read — never write, build or run.", &[("items", &list.len()), ("shared", &shared)])
        };
        let mut add = false;
        page(
            ui,
            tr("Repositories"),
            &sub,
            |ui| add = btn(tr("Add repository")).primary().icon(icons::PLUS).clicked(ui),
            |ui| {
                ui.spacing_mut().item_spacing.y = 12.0;
                if list.is_empty() {
                    empty(ui, Some(icons::GIT_BRANCH), tr("No repositories linked"), if takes_drops() { tr("Paste a folder path, browse for it, or drop a folder from Explorer onto this window.") } else { tr("Paste a folder path or browse for it.") });
                    let side = (ui.available_width() - btn(tr("Add a repository")).width(ui)) / 2.0;
                    ui.horizontal(|ui| {
                        ui.add_space(side.max(0.0));
                        if btn(tr("Add a repository")).primary().clicked(ui) {
                            self.add = Some(Add::new(String::new()));
                        }
                    });
                    return;
                }
                self.activity(ui, s, &list);
                if let Some(i) = self.cards.show(ui, s, &list, true, false) {
                    unlink(s, &list[i].project, &list[i].path);
                }
            },
        );
        if add {
            self.add = Some(Add::new(String::new()));
        }
        if over {
            let at = area.shrink(16.0);
            ui.painter().rect(at, 24, fade(c().bg, 0.94), Stroke::NONE, StrokeKind::Inside);
            ui.painter().rect(at, 24, fade(c().accent, 0.08), Stroke::new(2.0, c().accent), StrokeKind::Inside);
            let mid = at.center();
            icon_at(ui.painter(), icons::FOLDER_PLUS, Rect::from_center_size(mid - vec2(0.0, 36.0), Vec2::splat(28.0)), c().accent);
            h(tr("Drop the folder to add it"), 20.0).paint(ui, mid, Align2::CENTER_CENTER, at.width() - 40.0);
            t(tr("Git history is shown when the folder is a Git repository.")).muted().paint(ui, mid + vec2(0.0, 26.0), Align2::CENTER_CENTER, at.width() - 40.0);
        }
        if self.add.as_mut().is_some_and(|a| !a.show(ui, s)) {
            self.add = None;
        }
    }

    /// Commits per day across every linked repository (read-only `git log`).
    fn activity(&mut self, ui: &mut Ui, s: &Store, list: &Rc<Vec<Repo>>) {
        // Commits made meanwhile are counted when the page is opened again after a while.
        if self.cards.entered && self.days_at.is_some_and(|t| t.elapsed() > Duration::from_secs(300)) {
            self.days.refresh();
        }
        // Five calendar years are enough to step back through.
        let since = format!("{}-01-01", meta::today().year() - 4);
        // One entry per folder, whatever its spelling.
        let mut seen = HashSet::new();
        let paths: Vec<String> = list.iter().filter(|r| seen.insert(meta::norm_repo(&r.path))).map(|r| r.path.clone()).collect();
        let key = egui::util::hash((&paths, &since)).to_string();
        self.days.get(s, &key, move |_| Ok(count(paths, since)));
        let none = DayCounts::new();
        let counts = self.days.ok().unwrap_or(&none);
        heatmap::show(ui, "commits", tr("Commit activity"), counts, "commit", tr("No commits"), c().ok, self.days.loading());
        if self.days_at.is_none() || (self.cards.entered && self.days.loading()) {
            self.days_at = Some(Instant::now());
        }
    }
}

/// Four repositories are read at a time; folders without Git are skipped.
fn count(paths: Vec<String>, since: String) -> DayCounts {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let sum = parking_lot::Mutex::new(DayCounts::new());
    std::thread::scope(|scope| {
        for _ in 0..4.min(paths.len()) {
            scope.spawn(|| {
                while let Some(p) = paths.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let Ok(Value::Object(days)) = commands::repo_activity(p.clone(), since.clone()) else { continue };
                    let mut sum = sum.lock();
                    for (day, n) in days {
                        heatmap::bump(&mut sum, &day, n.as_u64().unwrap_or(0) as u32);
                    }
                }
            });
        }
    });
    sum.into_inner()
}

// ---------------------------------------------------------------- cards

/// Cards of repositories, one under another. Git is asked only about the cards on screen.
#[derive(Default)]
pub struct Cards {
    all: HashMap<String, Card>,
    /// Folders agents may read, as `norm_repo` writes them.
    approved: Memo<HashSet<String>>,
    /// The tasks still open, as the key of what is looked for in commit messages.
    open_tasks: Memo<u64>,
    frame: u64,
    /// The page was just opened.
    entered: bool,
    entered_at: Option<Instant>,
}

#[derive(Default)]
struct Card {
    tall: f32,
    status: Load<Value>,
    remote: Load<Value>,
    read_at: Option<Instant>,
    remote_at: Option<Instant>,
    open: Option<bool>,
    commits: Load<Vec<Value>>,
    refs: Load<Vec<Value>>,
    markers: Option<Rc<Value>>,
    looking: Slot<Res<Value>>,
    /// The task of every marker, where there is one.
    known: Memo<Vec<Option<Rec>>>,
    renaming: Option<String>,
}

impl Cards {
    /// How many of these repositories agents may read.
    fn shared(&mut self, s: &Store, list: &[Repo]) -> usize {
        let approved = self.approved(s);
        list.iter().filter(|r| approved.contains(&meta::norm_repo(&r.path))).count()
    }

    fn approved(&mut self, s: &Store) -> Rc<HashSet<String>> {
        let list = &s.settings.approved_repos;
        self.approved.get(list, || list.iter().map(|r| meta::norm_repo(r)).collect())
    }

    /// `expanded`: cards open with their history. Returns the card whose "Unlink" was pressed.
    pub fn show(&mut self, ui: &mut Ui, s: &mut Store, list: &[Repo], unlinks: bool, expanded: bool) -> Option<usize> {
        let now = ui.ctx().cumulative_frame_nr();
        self.entered = self.frame + 1 < now || self.entered_at.is_none();
        self.frame = now;
        if self.entered {
            self.entered_at = Some(Instant::now());
        }
        let entered = self.entered_at.unwrap_or_else(Instant::now);
        let approved = self.approved(s);
        let snap = s.snap();
        let open_tasks = *self.open_tasks.get(snap.rev, || egui::util::hash(snap.of("task").filter(|t| meta::is_open(t)).map(|t| t.id.as_str()).collect::<Vec<_>>()));
        let mut out = None;
        for (i, r) in list.iter().enumerate() {
            let card = self.all.entry(format!("{}\n{}", r.project, r.path)).or_default();
            let guess = if card.tall > 0.0 { card.tall } else { 170.0 };
            let at = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), guess));
            if !ui.is_rect_visible(at) {
                ui.allocate_exact_size(at.size(), Sense::hover());
                continue;
            }
            // What was read long before the page was opened is read again.
            let old = |t: Option<Instant>, secs| t.is_some_and(|t| t + Duration::from_secs(secs) < entered);
            if old(card.read_at, 60) {
                card.status.refresh();
                card.read_at = None;
            }
            if old(card.remote_at, 300) {
                card.remote.refresh();
                card.remote_at = None;
            }
            let shared = approved.contains(&meta::norm_repo(&r.path));
            let open = card.open.unwrap_or(expanded);
            let unlink = ui.push_id(("repo", &r.project, &r.path), |ui| {
                let out = panel(ui, 0.0, |ui| card.show(ui, s, r, shared, unlinks, open, open_tasks));
                card.tall = out.response.rect.height();
                out.inner
            });
            if unlink.inner {
                out = Some(i);
            }
        }
        out
    }
}

impl Card {
    #[allow(clippy::too_many_arguments)]
    fn show(&mut self, ui: &mut Ui, s: &mut Store, r: &Repo, shared: bool, unlinks: bool, open: bool, open_tasks: u64) -> bool {
        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
        let hide = r.hidden(s);
        let path = r.path.clone();
        let status = self.status.get(s, &r.path, move |_| commands::repo_status(path)).map(|v| v.as_ref().cloned().unwrap_or(Value::Null));
        self.read_at.get_or_insert_with(Instant::now);
        let git = status.as_ref().is_some_and(|v| v["is_repo"] == true);
        let mut unlink = false;
        Frame::new().inner_margin(20).show(ui, |ui| {
            let said = if shared { tr("Agents: read-only") } else { tr("Hidden from agents") };
            let side = (t(said).size(12.0).width(ui) + 20.0 + 10.0 + 36.0 + 2.0).max(5.0 * 28.0 + 8.0);
            let middle = ui.available_width() - 36.0 - side - 32.0;
            cols_of(ui, &[36.0, middle, side], 16.0, |ui, i| match i {
                0 => {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                    ui.painter().rect(rect, 12, c().raised, Stroke::new(1.0, c().line), StrokeKind::Inside);
                    icon_at(ui.painter(), icons::GIT_BRANCH, Rect::from_center_size(rect.center(), Vec2::splat(17.0)), c().muted);
                }
                1 => self.about(ui, s, r, hide, status.as_ref()),
                _ => {
                    ui.spacing_mut().item_spacing = vec2(6.0, 12.0);
                    row_ends(ui, 20.0, |_| {}, |ui| {
                        if switch(ui, shared) {
                            let path = r.path.clone();
                            act(s, move |core| commands::set_repo_access(core, path, !shared), move |s, _| {
                                s.ok(if shared { tr("Agents can no longer read this repository") } else { tr("Agents can now read this repository (read-only)") })
                            });
                        }
                        ui.add_space(4.0);
                        let color = if shared { c().ok } else { c().muted };
                        ui.add(t(said).size(12.0).color(color));
                        icon(ui, if shared { icons::SHIELD_CHECK } else { icons::SHIELD_OFF }, 14.0, color);
                    });
                    row_ends(ui, 28.0, |_| {}, |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if unlinks {
                            unlink = icon_btn(ui, icons::UNLINK, tr("Unlink from project")).clicked();
                        }
                        if icon_btn(ui, icons::FOLDER_OPEN, tr("Show in Explorer")).clicked() {
                            s.open_path(&r.path);
                        }
                        if icon_btn(ui, icons::SQUARE_TERMINAL, tr("Open terminal")).clicked() {
                            let path = r.path.clone();
                            act(s, move |_| commands::open_terminal(path), |_, _| {});
                        }
                        if icon_btn(ui, icons::CODE_XML, tr("Open in editor")).clicked() {
                            let path = r.path.clone();
                            act(s, move |core| commands::open_in_editor(core, path), |_, _| {});
                        }
                        if self.status.loading() && status.is_some() {
                            ui.allocate_ui_with_layout(Vec2::splat(28.0), Layout::centered_and_justified(egui::Direction::TopDown), |ui| spinner(ui, 15.0));
                        } else if icon_btn(ui, icons::REFRESH_CW, tr("Refresh")).clicked() {
                            self.status.refresh();
                            self.remote.refresh();
                            (self.read_at, self.remote_at) = (None, None);
                        }
                    });
                }
            });
        });
        let Some(status) = status.filter(|_| git) else { return unlink };
        line(ui);
        let (rect, more) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
        let text = if open { tr("Hide history") } else { tr("Show recent commits and changes") };
        t(text).size(12.0).color(if more.hovered() { c().text } else { c().muted }).paint(ui, pos2(rect.left() + 20.0, rect.center().y), Align2::LEFT_CENTER, rect.width() - 40.0);
        focus_ring(ui, &more, rect.shrink(4.0), 6);
        more.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
        if more.clicked() {
            self.open = Some(!open);
        }
        if open {
            Frame::new().inner_margin(Margin { left: 20, right: 20, top: 4, bottom: 20 }).show(ui, |ui| {
                cols_of(ui, &[1.6, 1.0], 24.0, |ui, i| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                    if i == 0 {
                        self.commits(ui, s, r, hide, &status);
                    } else {
                        changes(ui, hide, &status);
                        self.closed(ui, s, r, hide, &status, open_tasks);
                    }
                });
                ui.add_space(20.0);
                self.markers(ui, s, r, hide);
            });
        }
        unlink
    }

    /// The name of the repository, its place, and its state in Git.
    fn about(&mut self, ui: &mut Ui, s: &mut Store, r: &Repo, hide: bool, status: Option<&Value>) {
        ui.spacing_mut().item_spacing = vec2(8.0, 3.0);
        let none = Value::Null;
        let st = status.unwrap_or(&none);
        let word = |k: &str| st[k].as_str().unwrap_or("");
        let num = |k: &str| st[k].as_u64().unwrap_or(0) as usize;
        let wide = ui.available_width();
        in_line(ui, 26.0, |ui| {
            if let Some(draft) = &mut self.renaming {
                let f = field(draft, r.project_name.as_str()).display().w(600.0).size(15.0).width(224.0_f32.min(wide)).show(ui);
                focus_once(ui, &f);
                if let Some((end, _)) = draft.char_indices().nth(60) {
                    draft.truncate(end);
                }
                if f.lost_focus() {
                    let draft = self.renaming.take().unwrap_or_default().trim().to_string();
                    if draft != r.custom && !ui.input(|i| i.key_pressed(Key::Escape)) {
                        let (owner, path, name) = (r.owners.first().cloned().unwrap_or_else(|| r.project.clone()), r.path.clone(), draft.clone());
                        s.write(
                            move |core| commands::rename_repository(core, owner, path, Some(name)),
                            move |s, out| {
                                if out.is_some() {
                                    s.ok(if draft.is_empty() { tr("Custom name removed").to_string() } else { trf("Repository renamed to {draft}", &[("draft", &draft)]) });
                                }
                            },
                        );
                    }
                }
            } else {
                let name = h(&r.label, 16.0).hide(hide);
                let clicked = ui
                    .scope(|ui| {
                        ui.set_max_width(wide * 0.55);
                        // A link draws its text itself, so a hidden name is drawn as plain text.
                        if hide {
                            ui.add(name).interact(Sense::click()).clicked()
                        } else {
                            link(ui, name.color(c().text)).clicked()
                        }
                    })
                    .inner;
                if clicked {
                    s.go_to(View::Project, Some(r.project.clone()));
                }
                if !hide {
                    let tip = if r.custom.is_empty() { tr("Give this repository its own name") } else { tr("Rename repository") };
                    if icon_btn_of(ui, icons::PENCIL, 24.0, 13.0, c().muted, tip).clicked() {
                        self.renaming = Some(r.custom.clone());
                    }
                }
                if r.label != r.project_name {
                    ui.add(t(trf("in {projectName}", &[("projectName", &r.project_name)])).size(12.0).muted().hide(hide));
                }
            }
            let mark = |ui: &mut Ui, text: String, color: Color32| {
                if ui.available_width() > 30.0 {
                    chip_of(ui, None, t(text).size(12.0).w(500.0).hide(hide), color);
                }
            };
            if st["is_repo"] == true && !word("branch").is_empty() {
                mark(ui, word("branch").into(), c().p3);
            }
            if st["exists"] == false {
                mark(ui, tr("Folder not found").into(), c().p1);
            }
            if st["exists"] == true && st["is_repo"] != true {
                mark(ui, tr("Not a Git repository").into(), c().muted);
            }
            if num("conflicts") > 0 {
                mark(ui, plural(num("conflicts"), "conflict"), c().p1);
            }
        });
        let path = t(&r.path).size(12.0).mono().faint();
        ui.add(if hide { path.hide(true) } else { path.select() });
        if status.is_none() {
            ui.add_space(8.0);
            in_line(ui, 20.0, |ui| {
                spinner(ui, 14.0);
                ui.add(t(tr("Reading git history…")).size(12.0).muted());
            });
            return;
        }
        if st["is_repo"] != true {
            if st["exists"] == true {
                ui.add_space(8.0);
                let day = if word("last_activity").is_empty() { tr("unknown").to_string() } else { meta::rel_day(word("last_activity")) };
                ui.add(t(trf("Last file change {day}", &[("day", &day)])).size(12.0).muted().hide(hide));
            }
            return;
        }
        ui.add_space(9.0);
        let last = meta::or(word("last_commit_date"), word("last_activity")).to_string();
        let idle = meta::day(&last).is_some_and(|d| (meta::today() - d).num_days() > 30);
        let changes = st["changes"].as_array().map_or(0, Vec::len);
        let n = if wide >= 520.0 { 5 } else { 3 };
        let sync = self.sync(s, r, st, changes);
        let (month, total) = (num("commits_30d"), num("commits_total"));
        let facts = [
            // The words and the numbers of the date go on two lines: the column is narrow.
            Fact::new(tr("Last commit"), if last.is_empty() { "—".into() } else { meta::rel_words(&last) }, meta::num_date(&last)).warn(idle),
            Fact::new(tr("Last 30 days"), month.to_string(), noun(month as i64, "commit")),
            Fact::new(
                tr("All time"),
                total.to_string(),
                if word("first_commit_date").is_empty() { noun(total as i64, "commit") } else { trf("since {date}", &[("date", &meta::num_date(word("first_commit_date")))]) },
            ),
            Fact::new(tr("Uncommitted"), changes.to_string(), noun(changes as i64, "file")).warn(changes > 0),
            sync,
        ];
        for group in facts.chunks(n) {
            cols(ui, n, 16.0, |ui, i| {
                if let Some(f) = group.get(i) {
                    f.show(ui, hide);
                }
            });
            ui.add_space(6.0);
        }
        if let Some(subject) = st["last_commit"]["subject"].as_str() {
            in_line(ui, 20.0, |ui| {
                icon(ui, icons::GIT_COMMIT_HORIZONTAL, 14.0, c().faint);
                let author = t(format!("— {}", st["last_commit"]["author"].as_str().unwrap_or(""))).size(12.0).faint().hide(hide);
                let side = author.width(ui).min(wide * 0.35);
                ui.scope(|ui| {
                    ui.set_max_width((ui.available_width() - side - 10.0).max(40.0));
                    ui.add(t(subject).muted().hide(hide));
                });
                ui.add(author);
            });
        }
    }

    /// Honest sync state. Uncommitted work always means "not synced"; commits are compared with
    /// the remote's current state (live `git ls-remote`), falling back to the last fetch when
    /// offline.
    fn sync(&mut self, s: &Store, r: &Repo, st: &Value, dirty: usize) -> Fact {
        let word = |k: &str| st[k].as_str().unwrap_or("");
        if word("remote").is_empty() && word("upstream").is_empty() {
            return Fact::new(tr("Sync"), tr("No remote").into(), tr("local repository only").into());
        }
        let path = r.path.clone();
        let out = self.remote.get(s, &r.path, move |_| commands::repo_remote_check(path)).cloned();
        self.remote_at.get_or_insert_with(Instant::now);
        let checking = self.remote.loading();
        let (remote, error) = match out {
            Some(Ok(v)) => (Some(v), None),
            Some(Err(e)) => (None, Some(e)),
            None => (None, None),
        };
        let (value, sub, warn) = match &remote {
            Some(v) => {
                let (a, b) = (v["ahead"].as_u64().unwrap_or(0) as usize, v["behind"].as_u64().unwrap_or(0) as usize);
                match v["state"].as_str().unwrap_or("") {
                    "in_sync" => (tr("In sync"), tr("commits match the remote").to_string(), false),
                    "ahead" => (tr("Not pushed"), plural_of(a, "commit not pushed", "commits not pushed"), true),
                    "behind" => (tr("Behind remote"), plural_of(b, "commit to pull", "commits to pull"), true),
                    "diverged" => (tr("Diverged"), trf("diverged: {a} to push, {b} to pull", &[("a", &a), ("b", &b)]), true),
                    "remote_has_new_commits" => (tr("Behind remote"), tr("remote has new commits").to_string(), true),
                    _ => (tr("Not on remote"), tr("branch not on the remote").to_string(), true),
                }
            }
            None => {
                let (a, b) = (st["ahead"].as_u64().unwrap_or(0), st["behind"].as_u64().unwrap_or(0));
                let sub = if checking {
                    tr("checking the remote…").to_string()
                } else if a + b > 0 {
                    trf("↑{a} ↓{b} as of last fetch", &[("a", &a), ("b", &b)])
                } else if error.is_some() {
                    tr("remote unreachable — last fetch: no difference").to_string()
                } else {
                    tr("as of last fetch: no difference").to_string()
                };
                (if checking { tr("Checking…") } else { tr("Unknown") }, sub, a + b > 0)
            }
        };
        let value = if dirty > 0 { trf("{dirty} uncommitted", &[("dirty", &dirty)]) } else { value.to_string() };
        let place = remote.as_ref().map(|v| format!("{}/{}", v["remote"].as_str().unwrap_or(""), v["branch"].as_str().unwrap_or("")));
        let name = trf("Sync with {remote}", &[("remote", &place.as_deref().unwrap_or(meta::or(word("upstream"), "remote")))]);
        let sub = if checking && remote.is_some() { tr("re-checking…").to_string() } else { sub };
        let good = dirty == 0 && remote.as_ref().is_some_and(|v| v["state"] == "in_sync");
        Fact { name, value, sub, warn: dirty > 0 || warn, sub_warn: warn, good, tip: error.or(place).unwrap_or_default() }
    }

    fn commits(&mut self, ui: &mut Ui, s: &Store, r: &Repo, hide: bool, st: &Value) {
        ui.add(t(tr("Recent commits")).size(12.0).w(500.0).muted());
        ui.add_space(4.0);
        let path = r.path.clone();
        // Read again when a new commit appears.
        let head = st["last_commit"]["hash"].as_str().unwrap_or("").to_string();
        let Some(list) = self.commits.get(s, &format!("{head} {}", r.path), move |_| commands::repo_commits(path, Some(15))) else {
            spinner(ui, 16.0);
            return;
        };
        let none = Vec::new();
        let list = list.as_ref().unwrap_or(&none);
        rows(ui, list.len(), 42.0, |ui, i, rect| {
            let v = |k: &str| list[i][k].as_str().unwrap_or("");
            let x = rect.left() + 4.0;
            ui.painter().vline(x, rect.y_range(), Stroke::new(1.0, c().line));
            ui.painter().circle(pos2(x, rect.top() + 12.0), 4.0, c().faint, Stroke::new(2.0, c().surface));
            let (left, wide) = (rect.left() + 20.0, rect.width() - 20.0);
            let text = t(v("subject")).hide(hide);
            let whole = text.galley(ui, wide).elided;
            text.paint(ui, pos2(left, rect.top() + 11.0), Align2::LEFT_CENTER, wide);
            if whole && !hide {
                ui.interact(rect, ui.scope_id().with("tip"), Sense::hover()).tip(v("subject"));
            }
            let hash = t(v("short")).size(12.0).mono().faint().hide(hide).paint(ui, pos2(left, rect.top() + 29.0), Align2::LEFT_CENTER, wide);
            let rest = format!("· {} · {}", v("author"), meta::rel_day(v("date")));
            t(rest).size(12.0).faint().hide(hide).paint(ui, pos2(hash.right() + 5.0, rect.top() + 29.0), Align2::LEFT_CENTER, rect.right() - hash.right() - 5.0);
        });
    }

    /// Commits that say they close an open task ("closes task-…"). The repository is only read:
    /// the owner closes the task here with one click; nothing is closed without it.
    fn closed(&mut self, ui: &mut Ui, s: &mut Store, r: &Repo, hide: bool, st: &Value, open_tasks: u64) {
        let path = r.path.clone();
        let head = st["last_commit"]["hash"].as_str().unwrap_or("");
        let refs = match self.refs.get(s, &format!("{open_tasks} {head} {}", r.path), move |core| commands::repo_task_refs(core, path)) {
            Some(Ok(v)) => v.clone(),
            _ => return,
        };
        let shown: Vec<(Rec, &Value)> = refs.iter().filter_map(|v| s.get(v["task"].as_str()?).filter(|t| t.kind == "task" && meta::is_open(t)).map(|t| (t, v))).collect();
        if shown.is_empty() {
            return;
        }
        ui.add_space(16.0);
        ui.add(t(tr("Commits that close tasks")).size(12.0).w(500.0).muted());
        ui.add_space(4.0);
        for (task, v) in shown {
            let hide = hide || s.rec_hidden(&task);
            let word = |k: &str| v[k].as_str().unwrap_or("");
            Frame::new().fill(fade(c().bg, 0.4)).stroke(Stroke::new(1.0, c().line_soft)).corner_radius(8).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
                let (mut edit, mut close) = (false, false);
                row_ends(
                    ui,
                    36.0,
                    |ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            let title = t(task.title()).hide(hide);
                            edit = if hide { ui.add(title).interact(Sense::click()).clicked() } else { link(ui, title.color(c().text)).clicked() };
                            ui.add(t(format!("{} · {} · {}", word("short"), word("subject"), meta::rel_day(word("date")))).size(12.0).faint().hide(hide));
                        });
                    },
                    |ui| close = btn(tr("Close task")).small().ghost().clicked(ui),
                );
                if edit {
                    s.editing = Some(task.id.clone());
                }
                if close {
                    let title = task.title();
                    s.patch_then(&task.id, fields([("status", json!("done"))]), None, move |s, out| {
                        if out.is_some() {
                            s.ok(trf("Done: {title}", &[("title", &title)]));
                        }
                    });
                }
            });
        }
    }

    /// TODO / FIXME / HACK markers of the repository, found on request; each becomes a task of the
    /// project in the backlog with one click. A marker whose task already exists says so.
    fn markers(&mut self, ui: &mut Ui, s: &mut Store, r: &Repo, hide: bool) {
        match self.looking.take() {
            Some(Ok(v)) => self.markers = Some(Rc::new(v)),
            Some(Err(e)) => s.error(e),
            None => {}
        }
        let found = self.markers.clone();
        let none = Vec::new();
        let list = found.as_ref().and_then(|v| v["matches"].as_array()).unwrap_or(&none);
        row_ends(
            ui,
            28.0,
            |ui| {
                ui.add(t(tr("TODO markers")).size(12.0).w(500.0).muted());
                if let Some(v) = &found {
                    ui.add(t(format!("{}{}", list.len(), if v["truncated"] == true { "+" } else { "" })).size(12.0).faint());
                }
            },
            |ui| {
                let text = if found.is_some() { tr("Search again") } else { tr("Find TODO markers") };
                if btn(text).small().ghost().icon(icons::SEARCH).busy(self.looking.busy()).clicked(ui) {
                    let path = r.path.clone();
                    self.looking.run(s, move |_| commands::repo_todo_markers(path));
                }
            },
        );
        let Some(found) = found.as_ref() else { return };
        ui.add_space(6.0);
        if list.is_empty() {
            ui.add(t(tr("No TODO, FIXME or HACK markers found.")).faint());
            return;
        }
        let project = r.owners.first().unwrap_or(&r.project);
        let snap = s.snap();
        let known = self.known.get((snap.rev, Rc::as_ptr(found) as usize, project), || {
            let (mut by_ref, mut by_title) = (HashMap::new(), HashMap::new());
            for t in snap.of("task").filter(|t| t.project.as_ref() == Some(project)) {
                for r in meta::list(t, "refs") {
                    by_ref.entry(r).or_insert(t);
                }
                by_title.entry(t.title().to_lowercase()).or_insert(t);
            }
            list.iter().map(|m| by_ref.get(place(m).as_str()).or_else(|| by_title.get(&marker_title(text_of(m)).to_lowercase())).map(|t| (*t).clone())).collect()
        });
        egui::ScrollArea::vertical().id_salt("markers").min_scrolled_height(288.0).max_height(288.0).auto_shrink([false, true]).show(ui, |ui| {
            rows(ui, list.len(), 44.0, |ui, i, rect| {
                let m = &list[i];
                if ui.rect_contains_pointer(rect) {
                    ui.painter().rect_filled(rect, 8, fade(c().hover, 0.4));
                }
                let inner = rect.shrink2(vec2(8.0, 0.0));
                let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::LEFT)));
                let title = marker_title(text_of(m));
                let mut create = false;
                row_ends(
                    &mut ui,
                    rect.height(),
                    |ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.add_space(4.0);
                            ui.add(t(&title).hide(hide));
                            ui.add(t(place(m)).size(11.0).mono().faint().hide(hide));
                        });
                    },
                    |ui| match &known[i] {
                        Some(task) => {
                            let r = ui.add(t(tr("Task exists")).size(12.0).faint());
                            if !hide {
                                r.tip(task.title());
                            }
                        }
                        None => create = btn(tr("Create task")).small().ghost().icon(icons::PLUS).clicked(ui),
                    },
                );
                if create {
                    let at = place(m);
                    let body = format!("\nFound in `{at}`:\n\n```\n{}\n```\n", text_of(m).trim());
                    let task = fields([("title", json!(title)), ("project", json!(project)), ("status", json!("backlog")), ("tags", json!(["todo"])), ("refs", json!([at]))]);
                    s.create("task", task, Some(body), |s, out| {
                        if let Some(t) = out {
                            s.ok(trf("Created {id}", &[("id", &t.id)]));
                        }
                    });
                }
            });
        });
    }
}

fn changes(ui: &mut Ui, hide: bool, st: &Value) {
    ui.add(t(tr("Uncommitted changes")).size(12.0).w(500.0).muted());
    ui.add_space(4.0);
    let none = Vec::new();
    let list = st["changes"].as_array().unwrap_or(&none);
    if list.is_empty() {
        ui.add(t(tr("Working tree is clean.")).faint());
    }
    rows(ui, list.len().min(40), 20.0, |ui, i, rect| {
        let code = list[i]["code"].as_str().unwrap_or("");
        let color = if code.contains('?') { c().ok } else if code.contains('D') { c().p1 } else { c().accent };
        t(code.trim()).size(12.0).mono().color(color).paint(ui, rect.left_center(), Align2::LEFT_CENTER, 24.0);
        ui.add_space(20.0);
        ui.add(t(list[i]["path"].as_str().unwrap_or("")).size(12.0).mono().muted().hide(hide));
    });
}

/// A number about a repository: its name, the value, and a word about it.
#[derive(Default)]
struct Fact {
    name: String,
    value: String,
    sub: String,
    warn: bool,
    sub_warn: bool,
    good: bool,
    tip: String,
}

impl Fact {
    fn new(name: &str, value: String, sub: String) -> Self {
        Self { name: name.into(), value, sub, ..Default::default() }
    }
    fn warn(mut self, v: bool) -> Self {
        self.warn = v;
        self
    }
    fn show(&self, ui: &mut Ui, hide: bool) {
        ui.spacing_mut().item_spacing.y = 1.0;
        let color = if self.warn { c().orange } else if self.good { c().ok } else { c().text };
        ui.add(t(&self.name).size(12.0).faint().hide(hide));
        ui.add(t(&self.value).size(15.0).w(600.0).color(color).hide(hide));
        ui.add(t(&self.sub).size(11.0).color(if self.sub_warn { c().orange } else { c().faint }).hide(hide));
        if !hide && !self.tip.is_empty() {
            let at = ui.min_rect();
            ui.interact(at, ui.scope_id().with("tip"), Sense::hover()).tip(&self.tip);
        }
    }
}

fn text_of(m: &Value) -> &str {
    m["text"].as_str().unwrap_or("")
}

fn place(m: &Value) -> String {
    format!("{}:{}", m["path"].as_str().unwrap_or(""), m["line"])
}

/// What a marker line says, without the comment sign and the marker word: the title of its task.
fn marker_title(text: &str) -> String {
    static WORD: OnceLock<[regex::Regex; 2]> = OnceLock::new();
    let [word, end] = WORD.get_or_init(|| {
        [r"(?i)^.*?\b(TODO|FIXME|HACK|XXX|BUG)\b\s*(\([^)]*\))?\s*[:\-–]?\s*", r"\s*(\*/|-->)\s*$"].map(|r| regex::Regex::new(r).expect("a broken pattern"))
    });
    let cut = word.replace(text, "");
    let cut = end.replace(&cut, "").trim().to_string();
    let base = if cut.is_empty() { text.trim().to_string() } else { cut };
    if base.chars().count() > 120 {
        format!("{}…", base.chars().take(117).collect::<String>())
    } else {
        base
    }
}

// ---------------------------------------------------------------- adding one

const NEW: &str = "__new";

/// Can a folder be dropped onto the window? The window library does not hear of it on Wayland.
fn takes_drops() -> bool {
    !(cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some())
}

/// Paste, browse or drop a folder path and link it to an existing or new project.
struct Add {
    path: String,
    project: String,
    name: String,
    /// Read access for agents is never given by default: the owner ticks it.
    share: bool,
    info: Load<Value>,
    dialog: FolderDialog,
    saving: Flag,
    /// The folder a project was suggested for.
    suggested: String,
}

impl Add {
    fn new(path: String) -> Self {
        Self { path, project: NEW.into(), name: String::new(), share: false, info: Load::default(), dialog: FolderDialog::default(), saving: Flag::default(), suggested: String::new() }
    }

    fn show(&mut self, ui: &Ui, s: &mut Store) -> bool {
        if self.saving.done() {
            return false;
        }
        if let Some(p) = self.dialog.taken() {
            self.path = p;
        }
        let path = clean_path(&self.path);
        let folder = path.rsplit(['/', '\\']).next().unwrap_or("").to_string();
        let snap = s.snap();
        // Suggests the project whose name matches the folder.
        if !folder.is_empty() && self.suggested != folder {
            self.suggested = folder.clone();
            if let Some(p) = snap.of("project").find(|p| p.title().to_lowercase() == folder.to_lowercase()) {
                self.project = p.id.clone();
            }
        }
        let want = meta::norm_repo(&path);
        let already = if path.is_empty() { None } else { snap.of("project").find(|p| meta::project_repos(p).iter().any(|r| meta::norm_repo(r) == want)).cloned() };
        let at = path.clone();
        let info = if path.is_empty() { None } else { self.info.get(s, &path, |_| Ok(commands::path_info(at))).and_then(|r| r.as_ref().ok()).cloned() };
        let checking = !path.is_empty() && self.info.loading();
        let (exists, git) = info.map_or((false, false), |v| (v["exists"] == true, v["is_repo"] == true));
        let new = self.project == NEW;
        let name = meta::or(self.name.trim(), &folder).to_string();
        let busy = self.saving.busy();
        let ready = !path.is_empty() && !checking && exists && already.is_none() && (!new || !name.is_empty()) && !busy;
        let (mut save, mut keep) = (false, true);
        let open = modal(ui.ctx(), "add-repository", tr("Add repository"), 560.0, |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                label_hint(ui, tr("Folder path"), if takes_drops() { tr("paste, browse or drop a folder") } else { tr("paste or browse") });
                row_ends(
                    ui,
                    34.0,
                    |ui| {
                        let r = field(&mut self.path, tr("Path to the project folder")).mono().size(12.0).show(ui);
                        focus_once(ui, &r);
                        save |= entered(ui, &r);
                    },
                    |ui| {
                        if btn(tr("Browse")).icon(icons::FOLDER_OPEN).clicked(ui) {
                            self.dialog.ask(s, tr("Choose a repository folder"));
                        }
                    },
                );
                in_line(ui, 20.0, |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let small = |v: &str| t(v).size(12.0);
                    if path.is_empty() {
                        ui.add(small(tr("The folder is only linked — nothing is copied or changed.")).faint());
                    } else if checking {
                        spinner(ui, 12.0);
                    } else if let Some(p) = &already {
                        // The name of a hidden project is not told.
                        let title = if s.rec_hidden(p) { "•••".to_string() } else { p.title() };
                        ui.add(small(&trf("Already linked to {title}.", &[("title", &title)])).color(c().orange));
                    } else if !exists {
                        ui.add(small(tr("Folder not found. Check the path.")).color(c().p1));
                    } else if git {
                        icon(ui, icons::GIT_BRANCH, 13.0, c().ok);
                        ui.add(small(tr("Git repository — commits and history will be shown.")).color(c().ok));
                    } else {
                        ui.add(small(tr("Folder without Git — it is added, but no commit data is shown.")).muted());
                    }
                });
            });
            cols(ui, 2, 12.0, |ui, i| match i {
                0 => labeled(ui, tr("Project"), |ui| {
                    let mut list = vec![opt(NEW, tr("New project"))];
                    list.extend(snap.of("project").map(|p| opt(&p.id, p.title()).hide(s.rec_hidden(p))));
                    if let Some(v) = select(ui, ui.available_width(), &self.project, &list) {
                        self.project = v;
                    }
                }),
                _ if new => labeled(ui, tr("Project name"), |ui| {
                    let r = field(&mut self.name, meta::or(&folder, tr("My project"))).show(ui);
                    save |= entered(ui, &r);
                }),
                _ => {}
            });
            if tick(self.share, t(tr("Let agents read this folder (read-only)")).size(12.0).muted().wrap()).clicked(ui) {
                self.share = !self.share;
            }
            foot(ui, |ui| {
                save |= btn(tr("Add repository")).primary().enabled(ready).busy(busy).clicked(ui);
                keep = !btn(tr("Cancel")).ghost().enabled(!busy).clicked(ui);
            });
        });
        if save && ready {
            self.save(s, path.replace('\\', "/"), name, git);
        }
        (open && keep) || busy
    }

    fn save(&self, s: &mut Store, path: String, name: String, git: bool) {
        let (flag, share, stored) = (self.saving.start(), self.share, path.clone());
        let done = move |s: &mut Store, out: Option<Record>| {
            flag.end(out.is_some());
            if out.is_none() {
                return;
            }
            s.ok(if git { tr("Repository added") } else { tr("Folder added — it has no Git history, so only file activity is shown") });
            if share {
                act(s, move |core| commands::set_repo_access(core, stored, true), |_, _| {});
            }
        };
        if self.project == NEW {
            s.create("project", fields([("name", json!(name)), ("repositories", json!([path]))]), None, done);
        } else if let Some(p) = s.get(&self.project) {
            let mut list = written(&p);
            list.push(path);
            s.patch_then(&p.id, fields([("repositories", json!(list))]), None, done);
        } else {
            self.saving.end(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::marker_title;

    #[test]
    fn markers_become_titles() {
        assert_eq!(marker_title("  // TODO(max): fix the export"), "fix the export");
        assert_eq!(marker_title("/* FIXME - slow */"), "slow");
        assert_eq!(marker_title("# TODO"), "# TODO");
        assert_eq!(marker_title(&format!("// HACK {}", "a".repeat(200))).chars().count(), 118);
    }
}

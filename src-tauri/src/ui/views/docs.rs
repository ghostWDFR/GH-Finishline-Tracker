//! Documents: notes of the workspace, which are edited here, and the Markdown files of linked
//! repositories, which are only read.

use super::super::icons;
use super::super::kit::*;
use super::super::meta;
use super::super::motion;
use super::super::store::{fields, Load, Rec, Store};
use super::super::theme::c;
use super::super::tr::tr;
use super::super::{markdown, Memo};
use super::projects::{label_hint, BodyEditor};
use crate::commands;
use egui::{pos2, vec2, Align, Align2, CornerRadius, Id, Key, Layout, Margin, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2};
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;

/// The list on the left in its box, and the room for what is open on the right. Together they
/// take all the room left.
pub fn halves(ui: &mut Ui) -> (Ui, Ui) {
    let area = ui.available_rect_before_wrap();
    ui.allocate_rect(area, Sense::hover());
    let side = Rect::from_min_size(area.min, vec2(320.0f32.min(area.width() * 0.4), area.height()));
    ui.painter().rect(side, 16, c().surface, Stroke::new(1.0, c().line), StrokeKind::Inside);
    let side = side.shrink(1.0);
    let mut left = ui.new_child(UiBuilder::new().id_salt("list").max_rect(side).layout(Layout::top_down(Align::LEFT)));
    left.set_clip_rect(side.intersect(ui.clip_rect()));
    left.spacing_mut().item_spacing.y = 0.0;
    let rest = Rect::from_min_max(pos2(side.right() + 20.0, area.top()), area.max);
    let right = ui.new_child(UiBuilder::new().id_salt("open").max_rect(rest).layout(Layout::top_down(Align::LEFT)));
    (left, right)
}

/// One line of such a list. True when it is clicked.
pub fn list_line(ui: &Ui, rect: Rect, id: Id, on: bool) -> bool {
    let r = ui.interact(rect, id, Sense::click());
    if on || r.hovered() {
        ui.painter().rect_filled(rect, 8, if on { c().raised } else { c().hover });
    }
    focus_ring(ui, &r, rect, 8);
    r.clicked()
}

#[derive(Default)]
pub struct Docs {
    list: DocList,
}

impl Docs {
    pub fn show(&mut self, ui: &mut Ui, s: &mut Store) {
        if let Some(id) = s.route.id.take() {
            self.list.sel = Sel::Ws(id);
        }
        page_head(ui, t(tr("Documentation")), tr("Workspace notes and docs, plus Markdown files in your linked repositories (read-only)."), |_| {});
        egui::Frame::new().inner_margin(Margin { left: 32, right: 32, top: 0, bottom: 24 }).show(ui, |ui| self.list.show(ui, s, None));
    }
}

#[derive(Default, Clone, PartialEq, Hash, Debug)]
enum Sel {
    #[default]
    None,
    Ws(String),
    Repo {
        repo: String,
        rel: String,
    },
}

/// A line of the list.
enum Line {
    Head,
    NoDocs,
    Doc(Rec),
    Repo(usize),
    Wait,
    File(usize, String),
}

impl Line {
    fn tall(&self) -> f32 {
        match self {
            Line::Head | Line::NoDocs => 26.0,
            Line::Doc(_) => 32.0,
            Line::Repo(_) => 38.0,
            Line::Wait => 24.0,
            Line::File(..) => 27.0,
        }
    }
}

/// The most files of one repository in the list.
const FILES: usize = 200;

struct NewDoc {
    title: String,
    project: String,
}

#[derive(Default)]
pub struct DocList {
    /// The project chosen in the list; empty for all.
    project: String,
    q: String,
    sel: Sel,
    repos: Memo<Vec<(Rec, String)>>,
    options: Memo<Vec<Opt>>,
    named: Memo<Vec<Opt>>,
    lines: Memo<Vec<Line>>,
    files: HashMap<String, Load<Arc<Vec<String>>>>,
    text: Load<String>,
    editor: BodyEditor,
    new: Option<NewDoc>,
    /// The id of a document that was just created.
    made: Arc<Mutex<Option<String>>>,
    frame: u64,
}

impl DocList {
    /// Takes all the room left. `only`: the project whose page this is.
    pub fn show(&mut self, ui: &mut Ui, s: &mut Store, only: Option<&str>) {
        // Back on this page: the folders may have changed meanwhile.
        let frame = ui.ctx().cumulative_frame_nr();
        if self.frame + 1 < frame {
            self.files.values_mut().for_each(Load::refresh);
            self.text.refresh();
        }
        self.frame = frame;
        if let Some(id) = self.made.lock().take() {
            self.sel = Sel::Ws(id);
        }
        let snap = s.snap();
        let project = only.unwrap_or(&self.project).to_string();
        let repos = self.repos.get((snap.rev, &project), || {
            snap.of("project").filter(|p| project.is_empty() || p.id == project).flat_map(|p| meta::project_repos(p).into_iter().map(|r| (p.clone(), r.to_string()))).collect()
        });
        let found: Vec<usize> = repos.iter().map(|(_, r)| self.files.get(r).and_then(Load::ok).map_or(0, |f| Arc::as_ptr(f) as usize)).collect();
        let lines = self.lines.get((snap.rev, &project, &self.q, &found), || {
            let q = self.q.to_lowercase();
            let mut docs: Vec<Rec> = ["doc", "note", "milestone"]
                .iter()
                .flat_map(|k| snap.of(k))
                .filter(|r| project.is_empty() || r.project.as_deref() == Some(&project))
                .filter(|r| q.is_empty() || r.title().to_lowercase().contains(&q) || r.body.to_lowercase().contains(&q))
                .cloned()
                .collect();
            docs.sort_by_key(|r| std::cmp::Reverse(r.mtime));
            let mut out = vec![Line::Head];
            if docs.is_empty() {
                out.push(Line::NoDocs);
            }
            out.extend(docs.into_iter().map(Line::Doc));
            for (i, (_, r)) in repos.iter().enumerate() {
                out.push(Line::Repo(i));
                match self.files.get(r).and_then(Load::ok) {
                    None => out.push(Line::Wait),
                    Some(files) => out.extend(files.iter().filter(|f| q.is_empty() || f.to_lowercase().contains(&q)).take(FILES).map(|f| Line::File(i, f.clone()))),
                }
            }
            out
        });
        let anonymous = s.settings.anonymous_mode;
        let options = self.options.get((snap.rev, anonymous, super::super::tr::lang() as u8), || {
            let mut out = vec![opt("", tr("All projects"))];
            out.extend(snap.of("project").map(|p| opt(&p.id, p.title()).hide(s.hidden(Some(&p.id)))));
            out
        });

        let (mut left, mut right) = halves(ui);
        egui::Frame::new().inner_margin(12.0).show(&mut left, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            filter(ui, &mut self.q);
            ui.horizontal(|ui| {
                let b = btn(tr("New")).icon(icons::PLUS);
                if only.is_none() {
                    let w = ui.available_width() - b.width(ui) - 8.0;
                    if let Some(v) = select(ui, w, &self.project, &options) {
                        self.project = v;
                    }
                }
                if b.clicked(ui) {
                    self.new = Some(NewDoc { title: String::new(), project: project.clone() });
                }
            });
        });
        let edge = left.cursor().top();
        left.painter().hline(left.max_rect().x_range(), edge, Stroke::new(1.0, c().line_soft));
        scroll(&mut left, "docs", |ui| {
            egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
                let tall: f32 = lines.iter().map(Line::tall).sum();
                let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), tall), Sense::hover());
                let clip = ui.clip_rect();
                let mut top = area.top();
                for l in lines.iter() {
                    let rect = Rect::from_min_size(pos2(area.left(), top), vec2(area.width(), l.tall()));
                    top = rect.bottom();
                    if rect.bottom() >= clip.top() && rect.top() <= clip.bottom() {
                        self.line(ui, s, l, rect, &repos);
                    }
                }
            });
        });

        let hide = match &self.sel {
            Sel::None => false,
            Sel::Ws(id) => s.get(id).is_some_and(|r| s.rec_hidden(&r)),
            Sel::Repo { repo, .. } => repos.iter().any(|(p, r)| r == repo && s.hidden(Some(&p.id))),
        };
        right.multiply_opacity(motion::entrance(ui.ctx(), Id::unique(("doc-in", &self.sel)), 0.18));
        let sel = self.sel.clone();
        scroll(&mut right, ("doc", &sel), |ui| {
            anon(ui, hide, |ui| match &sel {
                Sel::None => empty(ui, Some(icons::BOOK_OPEN), tr("Pick a document"), tr("Repository docs are shown read-only. Workspace docs can be edited here or in any text editor.")),
                Sel::Ws(id) => match s.get(id) {
                    None => empty(ui, None, tr("Document not found"), ""),
                    Some(d) => {
                        row_ends(ui, 28.0, |ui| { ui.add(h(d.title(), 18.0)); }, |ui| {
                            let wide = ui.available_width() * 0.5;
                            ui.scope(|ui| {
                                ui.set_max_width(wide);
                                ui.add(t(&d.path).size(12.0).mono().faint().select())
                            });
                        });
                        ui.add_space(12.0);
                        self.editor.show(ui, s, &d);
                    }
                },
                Sel::Repo { repo, rel } => self.repo_doc(ui, s, repo, rel),
            });
        });
        self.new_doc(ui.ctx(), s, &options);
    }

    fn line(&mut self, ui: &mut Ui, s: &mut Store, l: &Line, rect: Rect, repos: &[(Rec, String)]) {
        let p = c();
        let (x, y) = (rect.left() + 8.0, rect.center().y);
        let square = |x: f32, y: f32, side: f32| Rect::from_center_size(pos2(x, y), Vec2::splat(side));
        match l {
            Line::Head => drop(t(tr("Workspace")).size(12.0).w(500.0).faint().paint(ui, pos2(x, y), Align2::LEFT_CENTER, rect.width() - 16.0)),
            Line::NoDocs => drop(t(tr("No workspace docs yet.")).size(12.0).faint().paint(ui, pos2(x, y), Align2::LEFT_CENTER, rect.width() - 16.0)),
            Line::Doc(d) => {
                let on = matches!(&self.sel, Sel::Ws(id) if *id == d.id);
                if list_line(ui, rect, Id::unique(("doc", ui.scope_id(), &d.id)), on) {
                    self.sel = Sel::Ws(d.id.clone());
                }
                let over = on || ui.rect_contains_pointer(rect);
                icon_at(ui.painter(), icons::FILE_TEXT, square(x + 7.0, y, 14.0), p.faint);
                let when = meta::rel_words(&meta::iso(meta::day_of_ms(d.mtime)));
                let right = t(when).size(11.0).faint().paint(ui, pos2(rect.right() - 8.0, y), Align2::RIGHT_CENTER, 110.0).left() - 8.0;
                t(d.title()).color(if over { p.text } else { p.muted }).hide(s.hidden(d.project.as_deref())).paint(ui, pos2(x + 22.0, y), Align2::LEFT_CENTER, right - x - 22.0);
            }
            Line::Repo(i) => {
                let (project, path) = &repos[*i];
                // Read when its place in the list is first seen.
                let at = path.clone();
                self.files.entry(path.clone()).or_default().get(s, path, move |_| Ok(Arc::new(commands::repo_docs(at).unwrap_or_default())));
                let y = rect.bottom() - 13.0;
                icon_at(ui.painter(), icons::FOLDER_GIT_2, square(x + 6.0, y, 12.0), p.faint);
                let note = t(tr("· read-only")).size(12.0).faint();
                let room = rect.width() - 34.0 - note.width(ui) - 4.0;
                let end = t(meta::repo_label(project, path)).size(12.0).w(500.0).faint().hide(s.hidden(Some(&project.id))).paint(ui, pos2(x + 18.0, y), Align2::LEFT_CENTER, room).right();
                note.paint(ui, pos2(end + 4.0, y), Align2::LEFT_CENTER, f32::INFINITY);
            }
            Line::Wait => {
                let mut spin = ui.new_child(UiBuilder::new().id_salt(("wait", rect.top() as i32)).max_rect(square(x + 6.0, y, 12.0)));
                spinner(&mut spin, 12.0);
            }
            Line::File(i, f) => {
                let (project, path) = &repos[*i];
                let on = matches!(&self.sel, Sel::Repo { repo, rel } if repo == path && rel == f);
                if list_line(ui, rect, Id::unique(("file", ui.scope_id(), &project.id, path, f)), on) {
                    self.sel = Sel::Repo { repo: path.clone(), rel: f.clone() };
                }
                let over = on || ui.rect_contains_pointer(rect);
                icon_at(ui.painter(), icons::BOOK_OPEN, square(x + 6.5, y, 13.0), p.faint);
                t(f).size(11.5).mono().color(if over { p.text } else { p.muted }).hide(s.hidden(Some(&project.id))).paint(ui, pos2(x + 21.0, y), Align2::LEFT_CENTER, rect.width() - 37.0);
            }
        }
    }

    fn repo_doc(&mut self, ui: &mut Ui, s: &mut Store, repo: &str, rel: &str) {
        let p = c();
        let key = format!("{repo}\n{rel}");
        let (r, f) = (repo.to_string(), rel.to_string());
        let text = self.text.get(s, &key, move |_| commands::repo_read_doc(r, f).map(without_front)).cloned();
        // While another file is read, the text of the one before it is not shown.
        let text = if self.text.loading() { None } else { text };
        let shared = s.settings.approved_repos.iter().any(|a| meta::norm_repo(a) == meta::norm_repo(repo));
        panel(ui, 24.0, |ui| {
            row_ends(
                ui,
                30.0,
                |ui| { ui.add(t(rel).size(12.0).mono().muted().select()); },
                |ui| {
                    if icon_btn(ui, icons::EXTERNAL_LINK, tr("Open in editor")).clicked() {
                        let path = format!("{repo}/{rel}");
                        s.run(move |core| commands::open_in_editor(core, path), |s, r| {
                            if let Err(e) = r {
                                s.error(e);
                            }
                        });
                    }
                    ui.add(if shared { t(tr("Agents can read this")).size(12.0).color(p.ok) } else { t(tr("Hidden from agents")).size(12.0).faint() });
                },
            );
            ui.add_space(4.0);
            line(ui);
            ui.add_space(12.0);
            match text {
                None => drop(spinner(ui, 14.0)),
                Some(Err(e)) => drop(ui.add(t(e).color(p.p1).wrap())),
                Some(Ok(text)) if rel.to_lowercase().ends_with(".txt") => plain(ui, &text),
                Some(Ok(text)) => markdown::show(ui, &text),
            }
        });
    }

    fn new_doc(&mut self, ctx: &egui::Context, s: &mut Store, options: &[Opt]) {
        let Some(w) = &mut self.new else { return };
        // No project makes a note.
        let named = self.named.get((options.len(), s.snap().rev), || std::iter::once(opt("", tr("No project (note)"))).chain(options.iter().skip(1).cloned()).collect());
        let (mut go, mut no) = (false, false);
        let open = modal(ctx, "new-doc", tr("New document"), 460.0, |ui| {
            labeled(ui, tr("Title"), |ui| {
                let r = field(&mut w.title, tr("Document title")).show(ui);
                focus_once(ui, &r);
                go |= r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            });
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                label_hint(ui, tr("Project"), if w.project.is_empty() { tr("Saved in Notes/") } else { tr("Saved in the project's Documentation folder") });
                let wide = ui.available_width();
                if let Some(v) = select(ui, wide, &w.project, &named) {
                    w.project = v;
                }
            });
            foot(ui, |ui| {
                go |= btn(tr("Create document")).primary().enabled(!w.title.trim().is_empty()).clicked(ui);
                no = btn(tr("Cancel")).ghost().clicked(ui);
            });
        });
        let title = w.title.trim().to_string();
        if go && !title.is_empty() {
            let (kind, project) = if w.project.is_empty() { ("note", Value::Null) } else { ("doc", json!(w.project)) };
            let made = self.made.clone();
            let body = format!("# {title}\n\n");
            s.create(kind, fields([("title", json!(title)), ("project", project)]), Some(body), move |s, r| {
                if let Some(r) = r {
                    *made.lock() = Some(r.id.clone());
                    // It is there before the files are read anew.
                    s.edit_now(|all| all.push(Arc::new(r.clone())));
                }
            });
            no = true;
        }
        if no || !open {
            self.new = None;
        }
    }
}

/// A field with a magnifying glass.
fn filter(ui: &mut Ui, q: &mut String) {
    let wide = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(wide, 32.0), Sense::hover());
    let id = Id::unique(("doc-filter", ui.scope_id()));
    let on = ui.memory(|m| m.has_focus(id));
    let p = c();
    ui.painter().rect(rect, CornerRadius::same(8), p.bg, Stroke::new(1.0, if on { p.accent } else { p.line }), StrokeKind::Inside);
    icon_at(ui.painter(), icons::SEARCH, Rect::from_center_size(pos2(rect.left() + 17.0, rect.center().y), Vec2::splat(14.0)), p.faint);
    let inner = Rect::from_min_max(pos2(rect.left() + 32.0, rect.top() + 7.0), rect.max - vec2(8.0, 0.0));
    let mut f = ui.new_child(UiBuilder::new().id_salt("filter").max_rect(inner));
    field(q, tr("Filter documents")).id(id).bare().show(&mut f);
}

/// The text of a file without the block of fields at its top.
fn without_front(text: String) -> String {
    let text = text.replace("\r\n", "\n");
    match text.strip_prefix("---").and_then(|r| r.find("\n---\n").map(|i| r[i + 5..].to_string())) {
        Some(rest) => rest,
        None => text,
    }
}

/// A plain text, in parts, of which only those on screen are laid out.
fn plain(ui: &mut Ui, text: &str) {
    ui.spacing_mut().item_spacing.y = 0.0;
    let wide = ui.available_width();
    let mut rest = text;
    let mut n = 0;
    while !rest.is_empty() {
        let end = rest.match_indices('\n').nth(39).map_or(rest.len(), |(i, _)| i + 1);
        let (part, next) = rest.split_at(end);
        rest = next;
        let id = Id::unique(("plain", egui::util::hash(part), n, wide as i32));
        n += 1;
        if let Some(tall) = ui.data(|d| d.get_temp::<f32>(id)) {
            let rect = Rect::from_min_size(ui.cursor().min, vec2(wide, tall));
            if !ui.is_rect_visible(rect) {
                ui.allocate_exact_size(rect.size(), Sense::hover());
                continue;
            }
        }
        let tall = ui.add(t(part.strip_suffix('\n').unwrap_or(part)).wrap().select()).rect.height();
        ui.data_mut(|d| d.insert_temp(id, tall));
    }
}

#[cfg(test)]
mod tests {
    use super::without_front;

    #[test]
    fn fields_at_the_top_are_left_out() {
        assert_eq!(without_front("---\na: 1\n---\n# T\n".into()), "# T\n");
        assert_eq!(without_front("# T\n\n---\n\nx".into()), "# T\n\n---\n\nx");
        assert_eq!(without_front("---\r\na: 1\r\n---\r\nx".into()), "x");
    }
}

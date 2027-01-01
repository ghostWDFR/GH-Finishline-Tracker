//! The side panel of a task and the window for a new one.

use super::date::date_field;
use super::kit::*;
use super::meta;
use super::store::{fields, NewTask, Rec, Store, View};
use super::theme::{c, fade, mix};
use super::tr::{tr, trf};
use super::{icons, markdown, motion};
use crate::commands;
use egui::{pos2, vec2, Align, Align2, Color32, Id, Key, Layout, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2};
use serde_json::{json, Value};

/// The side panel: fields are saved as they are changed, the text when it is asked for.
#[derive(Default)]
pub struct TaskPanel {
    /// The task drawn: it stays while the panel slides out.
    id: String,
    writing: Option<Draft>,
    deleting: bool,
}

struct Draft {
    text: String,
    /// The file as it was when the writing began.
    hash: String,
    /// Shown as it will look, still not saved.
    preview: bool,
    /// Handed over to be written; the writing ends when the file says the same.
    saving: bool,
}

impl Draft {
    fn of(r: &Rec) -> Self {
        Self { text: r.body.clone(), hash: r.hash.clone(), preview: false, saving: false }
    }
}

const NAMES: f32 = 132.0;

fn or_null(v: impl Into<String>) -> Value {
    let v = v.into();
    if v.is_empty() { Value::Null } else { json!(v) }
}

impl TaskPanel {
    pub fn show(&mut self, ctx: &egui::Context, s: &mut Store) {
        let now = s.editing.as_deref().and_then(|id| s.get(id)).filter(|r| r.kind == "task");
        if let Some(r) = &now {
            if r.id != self.id {
                *self = Self { id: r.id.clone(), ..Default::default() };
            }
        }
        let k = motion::toggle(ctx, Id::unique("task-panel"), now.is_some(), 0.22);
        if k <= 0.0 {
            if now.is_none() {
                self.id.clear();
                self.writing = None;
            }
            return;
        }
        // While it slides out after a deletion there is nothing left to draw in it.
        let rec = s.get(&self.id);
        let open = drawer(ctx, k, 580.0, |ui| {
            if let Some(r) = &rec {
                self.body(ui, s, r);
            }
        });
        let busy = ctx.text_edit_focused() || self.deleting || egui::Popup::is_any_open(ctx);
        // Text that is not saved is not lost by a click beside the panel.
        let unsaved = self.writing.as_ref().is_some_and(|w| rec.as_ref().is_some_and(|r| r.body != w.text));
        if now.is_some() && ((!open && !unsaved) || (!busy && ctx.input(|i| i.key_pressed(Key::Escape)) && !unsaved)) {
            s.editing = None;
        }
        if let (true, Some(r)) = (self.deleting, rec) {
            self.ask(ctx, s, &r);
        }
    }

    fn ask(&mut self, ctx: &egui::Context, s: &mut Store, r: &Rec) {
        let mut answer = None;
        let open = modal(ctx, "delete-task", tr("Delete this task?"), 420.0, |ui| {
            rich(ui, "The file moves to {folder}, so you can restore it from there.", t("").muted(), &[("folder", t("Archive/Deleted/").mono())]);
            foot(ui, |ui| {
                if btn(tr("Delete task")).danger().clicked(ui) || space(ui) {
                    answer = Some(true);
                }
                if btn(tr("Keep task")).ghost().clicked(ui) {
                    answer = Some(false);
                }
                space_hint(ui, true);
            });
        });
        if answer.is_some() || !open {
            self.deleting = false;
        }
        if answer == Some(true) {
            s.delete(&r.id, |s, ok| {
                if ok {
                    s.editing = None;
                    s.ok(tr("Task deleted — moved to Archive/Deleted"));
                }
            });
        }
    }

    fn body(&mut self, ui: &mut Ui, s: &mut Store, r: &Rec) {
        let hide = s.hidden(r.project.as_deref());
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::hover());
        ui.painter().hline(bar.x_range(), bar.bottom(), Stroke::new(1.0, c().line));
        let mut top = ui.new_child(UiBuilder::new().id_salt("bar").max_rect(bar.shrink2(vec2(16.0, 9.0))));
        row_ends(
            &mut top,
            30.0,
            |ui| {
                ui.add(t(&r.id).size(12.0).mono().faint().hide(hide).select());
            },
            |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if icon_btn(ui, icons::X, tr("Close")).clicked() {
                    // Written text is saved on the way out. When the file changed meanwhile the
                    // panel stays: its warning says what to do.
                    let unsaved = self.writing.as_ref().filter(|w| w.text != r.body && !w.saving).map(|w| (w.text.clone(), w.hash.clone()));
                    let refused = unsaved.as_ref().is_some_and(|(_, hash)| *hash != r.hash);
                    if !refused {
                        if let Some((text, hash)) = unsaved {
                            self.save(s, r, text, hash);
                        }
                        s.editing = None;
                    }
                }
                if icon_btn(ui, icons::TRASH_2, tr("Delete")).clicked() {
                    self.deleting = true;
                }
                if icon_btn(ui, icons::ARCHIVE, tr("Archive")).clicked() {
                    s.patch_then(&r.id, fields([("status", json!("archived"))]), None, |s, done| {
                        if done.is_some() {
                            s.ok(tr("Task archived"));
                        }
                    });
                }
                if icon_btn(ui, icons::EXTERNAL_LINK, tr("Open file in editor")).clicked() {
                    let path = format!("{}/{}", s.snap().root, r.path);
                    s.run(move |core| commands::open_in_editor(core, path), |s, out| {
                        if let Err(e) = out {
                            s.error(e);
                        }
                    });
                }
            },
        );
        scroll(ui, ("task", &r.id), |ui| {
            egui::Frame::new().inner_margin(egui::Margin { left: 24, right: 24, top: 18, bottom: 32 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = vec2(8.0, 10.0);
                // Hidden in anonymous mode: nothing here can be read, and nothing is typed blindly.
                anon(ui, hide, |ui| self.content(ui, s, r));
            });
        });
    }

    fn content(&mut self, ui: &mut Ui, s: &mut Store, r: &Rec) {
        let id = Id::unique(("task-panel", &r.id));
        if let Some(v) = inline(ui, id.with("title"), &r.title(), |v| field(v, "").bare().wraps().size(20.0).w(600.0).display()) {
            let v = v.split_whitespace().collect::<Vec<_>>().join(" ");
            if !v.is_empty() {
                s.set(&r.id, "title", json!(v));
            }
        }
        if let Some((by, until)) = meta::claim_of(r) {
            notice(ui, c().accent, icons::BOT, &trf("{agent} works on this task until {time}. Your edits are not blocked.", &[("agent", &by), ("time", &until)]), |ui| {
                if btn(tr("Release the task")).ghost().small().tip(tr("Release the task: other agents can take it")).clicked(ui) {
                    s.release_claim(r);
                }
            });
        }
        ui.add_space(2.0);
        self.fields(ui, s, r, id);
        if !r.issues.is_empty() {
            ui.add_space(4.0);
            notice(ui, c().orange, icons::TRIANGLE_ALERT, &r.issues.join("\n"), |_| {});
        }
        ui.add_space(10.0);
        self.text(ui, s, r, id);
        ui.add_space(10.0);
        ui.add(t(&r.path).size(12.0).mono().faint().wrap().select());
        let mut dates = trf("Created {date}", &[("date", &meta::or(meta::text(r, "created"), "—"))]);
        if !meta::text(r, "updated").is_empty() {
            dates = format!("{dates} · {}", trf("updated {date}", &[("date", &meta::text(r, "updated"))]));
        }
        ui.add(t(dates).size(12.0).faint().wrap());
    }

    fn fields(&mut self, ui: &mut Ui, s: &mut Store, r: &Rec, id: Id) {
        let snap = s.snap();
        let wide = 224.0;
        named(ui, icons::GAUGE, tr("Status"), |ui| {
            let now = meta::task_status(r);
            let all: Vec<Opt> = meta::TASK_STATUSES.iter().map(|x| opt(*x, meta::status_label(x)).color(meta::status_color(x))).collect();
            if let Some(v) = select(ui, wide, now, &all) {
                s.set(&r.id, "status", json!(v));
            }
        });
        named(ui, icons::HASH, tr("Priority"), |ui| {
            let now = meta::or(meta::text(r, "priority"), "medium");
            for x in meta::TASK_PRIORITIES {
                if pill(ui, &meta::priority_label(x), meta::priority_color(x), x == now) && x != now {
                    s.set(&r.id, "priority", json!(x));
                }
            }
        });
        named(ui, icons::PALETTE, tr("Card color"), |ui| {
            let mut v = Some(meta::text(r, "color")).filter(|x| meta::task_color(x).is_some()).unwrap_or("").to_string();
            if colors(ui, &mut v, tr("Default card"), meta::task_color) {
                s.set(&r.id, "color", or_null(v));
            }
        });
        named(ui, icons::SHAPES, tr("Icon"), |ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let now = Some(meta::text(r, "icon")).filter(|x| icons::task(x).is_some()).unwrap_or("");
            for name in std::iter::once("").chain(meta::TASK_ICONS) {
                let (rect, b) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
                let (on, p) = (name == now, c());
                let hot = on || b.hovered();
                ui.painter().rect(rect, 8, if on && !name.is_empty() { p.raised } else if b.hovered() { p.hover } else { Color32::TRANSPARENT }, Stroke::new(1.0, if !on { Color32::TRANSPARENT } else if name.is_empty() { p.text } else { p.accent }), StrokeKind::Inside);
                let (icon, size) = icons::task(name).map_or((icons::BAN, 13.0), |i| (i, 16.0));
                icon_at(ui.painter(), icon, Rect::from_center_size(rect.center(), Vec2::splat(size)), if hot { p.text } else { p.muted });
                focus_ring(ui, &b, rect, 8);
                if b.tip(if name.is_empty() { tr("No icon") } else { meta::task_icon_label(name) }).clicked() && !on {
                    s.set(&r.id, "icon", or_null(name));
                }
            }
        });
        if snap.of("group").next().is_some() {
            named(ui, icons::FOLDER_CLOSED, tr("Group"), |ui| {
                let now = Some(meta::text(r, "group")).filter(|g| snap.get(g).is_some_and(|g| g.kind == "group")).unwrap_or("");
                let mut all: Vec<Opt> = snap.of("group").map(|g| opt(&g.id, if s.hidden(g.project.as_deref()) { tr("Hidden group").to_string() } else { g.title() })).collect();
                all.sort_by_cached_key(|o| o.label.to_lowercase());
                all.insert(0, opt("", tr("No group")));
                if let Some(v) = select(ui, wide, now, &all) {
                    s.set(&r.id, "group", or_null(v));
                }
            });
        }
        named(ui, icons::FOLDER_KANBAN, tr("Project"), |ui| {
            let mut all = vec![opt("", tr("No project (global)"))];
            all.extend(snap.of("project").map(|p| opt(&p.id, p.title()).hide(s.hidden(Some(&p.id)))));
            if let Some(v) = select(ui, wide, r.project.as_deref().unwrap_or(""), &all) {
                let (id, global) = (r.id.clone(), v.is_empty());
                s.write(
                    move |core| commands::move_task(core, id, (!v.is_empty()).then_some(v)),
                    move |s, ok| {
                        if ok.is_some() {
                            s.ok(if global { tr("Task moved to global tasks") } else { tr("Task moved") });
                        }
                    },
                );
            }
        });
        named(ui, icons::CALENDAR_DAYS, tr("Due"), |ui| {
            let due = meta::text(r, "due");
            let day: String = due.chars().take(10).collect();
            if let Some(v) = date_field(&day).width(wide).clearable().show(ui) {
                s.set(&r.id, "due", or_null(v));
            }
            if due.is_empty() {
                if btn(tr("Today")).ghost().small().clicked(ui) {
                    s.set(&r.id, "due", json!(meta::iso(meta::today())));
                }
            } else {
                ui.add(t(meta::rel_day(due)).size(12.0).color(if meta::is_overdue(r) { c().p1 } else { c().muted }));
            }
        });
        named(ui, icons::TAG, tr("Tags"), |ui| {
            if let Some(v) = inline(ui, id.with("tags"), &meta::list(r, "tags").join(", "), |v| field(v, tr("bug, ui"))) {
                let tags: Vec<&str> = v.split(',').map(str::trim).filter(|x| !x.is_empty()).collect();
                s.set(&r.id, "tags", if tags.is_empty() { Value::Null } else { json!(tags) });
            }
        });
        named(ui, icons::FILE_CODE_2, tr("Estimate"), |ui| {
            if let Some(v) = inline(ui, id.with("estimate"), &meta::any_text(r, "estimate"), |v| field(v, tr("2h, 3d")).width(176.0)) {
                s.set(&r.id, "estimate", or_null(v.trim()));
            }
        });
        named(ui, icons::REPEAT_2, tr("Repeat"), |ui| {
            let now = Some(meta::text(r, "repeat")).filter(|x| meta::repeat_label(x).is_some()).unwrap_or("");
            let mut all = vec![opt("", tr("Does not repeat"))];
            all.extend(meta::TASK_REPEATS.iter().map(|x| opt(*x, meta::repeat_label(x).unwrap_or(x))));
            if let Some(v) = select(ui, wide, now, &all) {
                s.set(&r.id, "repeat", or_null(v));
            }
        });
        // Milestones of the task's project; the task's own stays listed even when it is closed.
        let own = meta::text(r, "milestone");
        let mut all: Vec<Opt> = snap.of("milestone").filter(|m| m.project == r.project && (!matches!(meta::text(m, "status"), "done" | "dropped") || m.id == own)).map(|m| opt(&m.id, m.title())).collect();
        if !all.is_empty() {
            named(ui, icons::FLAG, tr("Milestone"), |ui| {
                let now = if all.iter().any(|o| o.value == own) { own } else { "" };
                all.insert(0, opt("", tr("No milestone")));
                if let Some(v) = select(ui, wide, now, &all) {
                    s.set(&r.id, "milestone", or_null(v));
                }
            });
        }
        named(ui, icons::HOURGLASS, tr("Depends on"), |ui| depends(ui, s, r));
    }

    fn text(&mut self, ui: &mut Ui, s: &mut Store, r: &Rec, id: Id) {
        if self.writing.as_ref().is_some_and(|w| w.saving && w.hash != r.hash && w.text.trim_end() == r.body.trim_end()) {
            self.writing = None;
        }
        let edit = self.writing.as_ref().is_some_and(|w| !w.preview);
        let mut to = None;
        row_ends(
            ui,
            30.0,
            |ui| label(ui, tr("Description")),
            |ui| to = segmented(ui, "text-mode", edit, &[(false, tr("Preview").to_string(), None), (true, tr("Markdown").to_string(), None)], true),
        );
        match (to, &mut self.writing) {
            (Some(true), None) => self.writing = Some(Draft::of(r)),
            (Some(false), Some(w)) if w.text == r.body => self.writing = None,
            (Some(edit), Some(w)) => w.preview = !edit,
            _ => {}
        }
        let Some(w) = &mut self.writing else {
            if r.body.trim().is_empty() {
                let (rect, b) = ui.allocate_exact_size(vec2(ui.available_width(), 66.0), Sense::click());
                ui.painter().rect_stroke(rect, 12, Stroke::new(1.0, c().line), StrokeKind::Inside);
                let ink = if b.hovered() { c().muted } else { c().faint };
                t(tr("Add a description, acceptance criteria or notes")).color(ink).paint(ui, rect.center(), Align2::CENTER_CENTER, rect.width() - 20.0);
                if b.clicked() {
                    self.writing = Some(Draft::of(r));
                }
            } else {
                let rect = read(ui, &r.body);
                if ui.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary)) && ui.rect_contains_pointer(rect) {
                    self.writing = Some(Draft::of(r));
                }
            }
            return;
        };
        if w.hash != r.hash && r.body != w.text {
            notice(ui, c().orange, icons::TRIANGLE_ALERT, tr("This file changed on disk while you were editing. Saving will be refused; copy your text, then reload."), |_| {});
        }
        if w.preview {
            read(ui, &w.text);
        } else {
            let f = field(&mut w.text, "").id(id.with("body")).rows(16).max_height(560.0).mono().size(12.5).show(ui);
            focus_once(ui, &f);
        }
        let dirty = w.text != r.body;
        let (mut save, mut discard) = (super::ctrl(ui.ctx(), Key::S), false);
        row_ends(
            ui,
            30.0,
            |ui| {
                ui.add(t(tr("Ctrl S to save")).size(12.0).faint());
            },
            |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                save |= btn(tr("Save description")).primary().small().enabled(dirty).clicked(ui);
                discard = btn(tr("Discard")).ghost().small().clicked(ui);
            },
        );
        if discard || (save && !dirty) {
            self.writing = None;
        } else if save {
            w.saving = true;
            let (text, hash) = (w.text.clone(), w.hash.clone());
            self.save(s, r, text, hash);
        }
    }

    fn save(&mut self, s: &mut Store, r: &Rec, text: String, hash: String) {
        let id = r.id.clone();
        s.write(move |core| commands::update_record(core, id, Default::default(), Some(text), Some(hash)), |s, ok| {
            if ok.is_some() {
                s.ok(tr("Description saved"));
            }
        });
    }
}

/// The text of the task as it reads.
fn read(ui: &mut Ui, text: &str) -> Rect {
    let p = c();
    let frame = egui::Frame::new().fill(fade(p.bg, 0.4)).stroke(Stroke::new(1.0, p.line_soft)).corner_radius(12).inner_margin(egui::Margin::symmetric(16, 12));
    let out = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        markdown::show(ui, text);
    });
    out.response.rect
}

/// A line of the panel: an icon and a name on the left, the field on the right.
fn named(ui: &mut Ui, icon: icons::Icon, name: &str, add: impl FnOnce(&mut Ui)) {
    let p = c();
    let area = ui.available_rect_before_wrap();
    let right = Rect::from_min_max(pos2(area.left() + NAMES, area.top()), pos2(area.right(), area.top() + 26.0));
    let mut f = ui.new_child(UiBuilder::new().id_salt(("field", name)).max_rect(right).layout(Layout::left_to_right(Align::Center).with_main_wrap(true)));
    f.set_width(right.width());
    f.spacing_mut().item_spacing = vec2(6.0, 6.0);
    add(&mut f);
    let tall = f.min_rect().height().max(26.0);
    let line = if tall > 50.0 { 14.0 } else { tall / 2.0 };
    icon_at(ui.painter(), icon, Rect::from_center_size(area.min + vec2(7.0, line), Vec2::splat(14.0)), p.muted);
    t(name).muted().paint(ui, area.min + vec2(22.0, line), Align2::LEFT_CENTER, NAMES - 30.0);
    ui.allocate_exact_size(vec2(area.width(), tall), Sense::hover());
}

/// A choice with a dot of its colour.
fn pill(ui: &mut Ui, text: &str, color: Color32, on: bool) -> bool {
    let p = c();
    let text = t(text).size(12.0).w(500.0);
    let (rect, r) = ui.allocate_exact_size(vec2(text.width(ui) + 30.0, 26.0), Sense::click());
    let hover = motion::toggle(ui.ctx(), r.id.with("h"), r.hovered(), 0.12);
    ui.painter().rect(rect, 7, if on { p.raised } else { fade(p.hover, hover) }, Stroke::new(1.0, if on { mix(p.accent, 0.6, p.line) } else { p.line_soft }), StrokeKind::Inside);
    ui.painter().circle_filled(rect.left_center() + vec2(12.0, 0.0), 3.0, color);
    text.color(if on || r.hovered() { p.text } else { p.muted }).paint(ui, rect.left_center() + vec2(21.0, 0.0), Align2::LEFT_CENTER, rect.width());
    focus_ring(ui, &r, rect, 7);
    r.clicked()
}

/// A tinted line that says something about the task, with a button at its end.
fn notice(ui: &mut Ui, color: Color32, icon: icons::Icon, text: &str, action: impl FnOnce(&mut Ui)) {
    let area = ui.available_rect_before_wrap();
    let end = Rect::from_min_size(pos2(area.right() - 130.0, area.top()), vec2(122.0, 28.0));
    let back = ui.painter().add(egui::Shape::Noop);
    let g = t(text).muted().wrap().galley(ui, area.width() - 36.0 - 12.0 - 110.0);
    let tall = (g.size().y + 18.0).max(40.0);
    let (rect, _) = ui.allocate_exact_size(vec2(area.width(), tall), Sense::hover());
    ui.painter().set(back, egui::epaint::RectShape::new(rect, 12, fade(color, 0.08), Stroke::new(1.0, fade(color, 0.35)), StrokeKind::Inside));
    icon_at(ui.painter(), icon, Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), Vec2::splat(15.0)), color);
    ui.painter().galley(pos2(rect.left() + 36.0, rect.center().y - g.size().y / 2.0), g, color);
    let mut button = ui.new_child(UiBuilder::new().id_salt("button").max_rect(Rect::from_min_max(pos2(end.left(), rect.top()), pos2(rect.right() - 8.0, rect.bottom()))).layout(Layout::right_to_left(Align::Center)));
    action(&mut button);
}

/// The tasks this one waits for (`depends_on`): each opens on a click and can be taken out.
/// Under them, the open tasks that wait for this one.
fn depends(ui: &mut Ui, s: &mut Store, r: &Rec) {
    let snap = s.snap();
    let ids: Vec<String> = meta::list(r, "depends_on").into_iter().map(str::to_string).collect();
    let mut next: Option<Vec<String>> = None;
    for id in &ids {
        if chip_of_task(ui, s, snap.get(id), id, true) {
            next = Some(ids.iter().filter(|d| *d != id).cloned().collect());
        }
    }
    let add = t(tr("Add a task to wait for")).size(12.0);
    let (rect, b) = ui.allocate_exact_size(vec2(add.width(ui) + 18.0, 26.0), Sense::click());
    ui.painter().rect_stroke(rect, 8, Stroke::new(1.0, if b.hovered() { c().faint } else { c().line }), StrokeKind::Inside);
    add.color(if b.hovered() { c().text } else { c().muted }).paint(ui, rect.center(), Align2::CENTER_CENTER, rect.width());
    let choices = || {
        let mut all: Vec<&Rec> = snap.of("task").filter(|x| x.id != r.id && meta::is_open(x) && !ids.contains(&x.id)).collect();
        all.sort_by_cached_key(|x| (x.project != r.project, x.title().to_lowercase()));
        all.into_iter().map(|x| opt(&x.id, if s.hidden(x.project.as_deref()) { tr("Hidden task").to_string() } else { x.title() })).collect()
    };
    if let Some(v) = pick_with(&b, "", choices) {
        next = Some(ids.iter().cloned().chain([v]).collect());
    }
    let mine: Vec<&Rec> = snap.of("task").filter(|x| x.id != r.id && x.fm.contains_key("depends_on") && meta::is_open(x) && meta::list(x, "depends_on").contains(&r.id.as_str())).collect();
    if !mine.is_empty() {
        ui.end_row();
        ui.add(t(tr("Waiting for this task:")).size(12.0).faint());
        for x in mine {
            chip_of_task(ui, s, Some(x), &x.id, false);
        }
    }
    if let Some(next) = next {
        s.set(&r.id, "depends_on", if next.is_empty() { Value::Null } else { json!(next) });
    }
}

/// Returns true when its cross is clicked.
fn chip_of_task(ui: &mut Ui, s: &mut Store, x: Option<&Rec>, id: &str, cross: bool) -> bool {
    let p = c();
    let status = x.map_or("todo", |x| meta::task_status(x));
    let closed = matches!(status, "done" | "archived");
    let text = t(x.map_or_else(|| id.to_string(), |x| x.title())).size(12.0).strike(closed).hide(x.is_some_and(|x| s.hidden(x.project.as_deref())));
    let end = if cross { 24.0 } else { 9.0 };
    let w = text.width(ui).min(ui.max_rect().width() - 24.0 - end);
    let (rect, _) = ui.allocate_exact_size(vec2(w + 21.0 + end, 26.0), Sense::hover());
    ui.painter().rect(rect, 8, p.raised, Stroke::new(1.0, p.line_soft), StrokeKind::Inside);
    ui.painter().circle_filled(rect.left_center() + vec2(11.0, 0.0), 3.0, meta::status_color(status));
    let r = ui.interact(rect.with_max_x(rect.right() - end), Id::unique(("dep", id, cross)), Sense::click());
    text.color(if r.hovered() { p.accent } else if closed { p.muted } else { p.text }).paint(ui, rect.left_center() + vec2(20.0, 0.0), Align2::LEFT_CENTER, w + 1.0);
    let r = r.tip(if x.is_some() { meta::status_label(status) } else { tr("No task with this id").to_string() });
    if r.clicked() && x.is_some() {
        s.editing = Some(id.to_string());
    }
    cross && icon_btn_at(ui, Rect::from_center_size(rect.right_center() - vec2(13.0, 0.0), Vec2::splat(18.0)), Id::unique(("dep-x", id)), icons::X, 11.0, tr("Remove this dependency")).clicked()
}

/// A row of colours to choose from; "" is none.
pub fn colors(ui: &mut Ui, value: &mut String, none: &str, of: fn(&str) -> Option<Color32>) -> bool {
    let mut changed = false;
    for name in std::iter::once("").chain(meta::TASK_COLORS) {
        let (rect, r) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
        let (on, p) = (value == name, c());
        match of(name) {
            None => {
                ui.painter().circle_stroke(rect.center(), 11.5, Stroke::new(1.0, if on { p.text } else { p.line }));
                icon_at(ui.painter(), icons::BAN, Rect::from_center_size(rect.center(), Vec2::splat(13.0)), if on || r.hovered() { p.text } else { p.faint });
            }
            Some(color) => {
                ui.painter().circle_filled(rect.center(), if on { 9.0 } else { 10.0 + motion::toggle(ui.ctx(), r.id.with("h"), r.hovered(), 0.12) }, color);
                if on {
                    ui.painter().circle_stroke(rect.center(), 11.0, Stroke::new(2.0, p.text));
                }
            }
        }
        focus_ring(ui, &r, rect, 12);
        if r.tip(if name.is_empty() { none } else { meta::task_color_label(name) }).clicked() && !on {
            *value = name.to_string();
            changed = true;
        }
    }
    changed
}

/// The window for a new task (Ctrl+N).
#[derive(Default)]
pub struct NewTaskWindow {
    open: bool,
    title: String,
    project: String,
    priority: String,
    due: String,
    another: bool,
}

impl NewTaskWindow {
    pub fn show(&mut self, ctx: &egui::Context, s: &mut Store) {
        let Some(want) = s.new_task.clone() else {
            self.open = false;
            return;
        };
        if !self.open {
            let here = (s.route.view == View::Project).then(|| s.route.id.clone()).flatten();
            *self = Self { open: true, project: want.project.clone().or(here).unwrap_or_default(), priority: "medium".into(), another: self.another, ..Default::default() };
        }
        let snap = s.snap();
        let group = want.group.as_deref().and_then(|g| snap.get(g)).cloned();
        let (mut create, mut close) = (false, false);
        let open = modal(ctx, "new-task", "", 560.0, |ui| {
            let id = Id::unique("new-task-title");
            let enter = ui.memory(|m| m.has_focus(id)) && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
            let r = field(&mut self.title, tr("What needs to be done?")).id(id).bare().wraps().size(20.0).w(600.0).display().show(ui);
            focus_once(ui, &r);
            create |= enter;
            ui.add_space(4.0);
            cols(ui, 3, 12.0, |ui, i| match i {
                0 => labeled(ui, tr("Project"), |ui| {
                    let mut all = vec![opt("", tr("Global"))];
                    all.extend(snap.of("project").map(|p| opt(&p.id, p.title()).hide(s.hidden(Some(&p.id)))));
                    if let Some(v) = select(ui, ui.available_width(), &self.project, &all) {
                        self.project = v;
                    }
                }),
                1 => labeled(ui, tr("Priority"), |ui| {
                    let all: Vec<Opt> = meta::TASK_PRIORITIES.iter().map(|x| opt(*x, meta::priority_label(x)).color(meta::priority_color(x))).collect();
                    if let Some(v) = select(ui, ui.available_width(), &self.priority, &all) {
                        self.priority = v;
                    }
                }),
                _ => labeled(ui, tr("Due"), |ui| {
                    if let Some(v) = date_field(&self.due).width(ui.available_width()).clearable().show(ui) {
                        self.due = v;
                    }
                }),
            });
            row_ends(
                ui,
                34.0,
                |ui| {
                    if check_line(ui, self.another, t(tr("Create another")).size(12.0).muted()) {
                        self.another = !self.another;
                    }
                },
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    create |= btn(tr("Create task")).primary().enabled(!self.title.trim().is_empty()).clicked(ui);
                    close = btn(tr("Cancel")).ghost().clicked(ui);
                },
            );
            if want.status.is_some() || group.is_some() {
                ui.horizontal_wrapped(|ui| {
                    if let Some(x) = &want.status {
                        chip(ui, trf("Will be added to {status}", &[("status", &meta::status_label(x))]), meta::status_color(x));
                    }
                    if let Some(g) = &group {
                        chip_of(ui, None, t(trf("In the group {title}", &[("title", &g.title())])).size(12.0).w(500.0).hide(s.hidden(g.project.as_deref())), c().muted);
                    }
                });
            }
        });
        if create && !self.title.trim().is_empty() {
            self.create(s, &want);
        } else if close || !open {
            s.new_task = None;
        }
    }

    fn create(&mut self, s: &mut Store, want: &NewTask) {
        let title = std::mem::take(&mut self.title).split_whitespace().collect::<Vec<_>>().join(" ");
        let f = fields([
            ("title", json!(title)),
            ("project", or_null(self.project.as_str())),
            ("priority", json!(self.priority)),
            ("status", json!(want.status.as_deref().unwrap_or("todo"))),
            ("group", or_null(want.group.as_deref().unwrap_or(""))),
            ("due", or_null(self.due.as_str())),
        ]);
        s.create("task", f, None, |s, made| {
            if let Some(r) = made {
                s.ok(trf("Created {id}", &[("id", &r.id)]));
            }
        });
        if !self.another {
            s.new_task = None;
        }
    }
}

//! First run: create a new workspace folder, or open one this program created before.

use super::super::icons::{self, Icon};
use super::super::kit::*;
use super::super::motion;
use super::super::shell::logo_at;
use super::super::store::{Load, Slot, Store};
use super::super::theme::{c, fade, mix};
use super::super::tr::tr;
use super::settings::transfer::{folder, path_box, FolderDialog, Import};
use super::settings::{entered, in_line, label_hint, Flag};
use crate::commands;
use egui::{pos2, vec2, Align, Align2, Color32, Frame, Id, Layout, Margin, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2};
use serde_json::Value;

#[derive(Default)]
pub struct Welcome {
    /// A folder the owner chose, and whether it is a workspace.
    chosen: Slot<Option<(String, bool)>>,
    opening: Flag,
    /// The chosen folder, when it is not a workspace.
    other: Option<String>,
    create: Option<Create>,
    import: Import,
    /// How tall the card is, to keep it in the middle.
    tall: f32,
}

impl Welcome {
    pub fn show(&mut self, ui: &mut Ui, s: &mut Store) {
        if let Some(Some((path, ready))) = self.chosen.take() {
            if ready {
                self.enter(s, path, false, None, "");
            } else {
                self.other = Some(path);
            }
        }
        if self.opening.done() {
            (self.other, self.create) = (None, None);
        }
        let area = ui.available_rect_before_wrap();
        lanes(ui, area);

        let k = motion::entrance(ui.ctx(), Id::unique("welcome"), 0.5);
        let wide = 520.0;
        let top = ((area.height() - self.tall) / 2.0).max(16.0);
        let mut ui = ui.new_child(UiBuilder::new().id_salt("welcome").max_rect(area).layout(Layout::top_down(Align::LEFT)));
        ui.set_opacity(k);
        let tall = scroll(&mut ui, "welcome", |ui| {
            ui.add_space(top + 12.0 * (1.0 - k));
            let left = ((ui.available_width() - wide) / 2.0).max(0.0);
            let rect = Rect::from_min_size(ui.cursor().min + vec2(left, 0.0), vec2(wide, f32::INFINITY));
            let mut card = ui.new_child(UiBuilder::new().id_salt("card").max_rect(rect).layout(Layout::top_down(Align::LEFT)));
            let out = Frame::new().fill(fade(c().surface, 0.96)).stroke(Stroke::new(1.0, c().line)).corner_radius(24).shadow(c().shadow_pop()).inner_margin(36).show(&mut card, |ui| {
                ui.set_width(ui.available_width());
                self.card(ui, s);
            });
            let tall = out.response.rect.height();
            ui.allocate_space(vec2(1.0, tall + 16.0));
            tall
        });
        if (tall - self.tall).abs() > 0.5 {
            self.tall = tall;
            ui.ctx().request_repaint();
        }
        self.windows(&ui, s);
    }

    fn card(&mut self, ui: &mut Ui, s: &mut Store) {
        ui.spacing_mut().item_spacing = vec2(12.0, 0.0);
        let busy = self.opening.busy() || self.chosen.busy();
        let (logo, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
        logo_at(ui, logo);
        ui.add_space(18.0);
        ui.add(h(tr("Get your projects over the line."), 36.0).line(40.0).wrap());
        ui.add_space(10.0);
        ui.add(t(tr("GH Finishline Tracker keeps projects, tasks and subscriptions as plain Markdown files in a folder you choose. Edit them here, in any editor, or let your AI agents do it.")).size(14.5).muted().wrap());
        ui.add_space(24.0);
        let new = (icons::FOLDER_PLUS, tr("Create workspace"), tr("Make a new folder for your projects, tasks and subscriptions"));
        let old = (icons::FOLDER_OPEN, tr("Open existing"), tr("A workspace folder you created earlier"));
        // Both are as tall as the one with the longer text.
        let each = (ui.available_width() - 12.0) / 2.0;
        let need = |(_, title, hint): (Icon, &str, &str)| t(title).w(600.0).line(18.0).wrap().galley(ui, each - 58.0).size().y + t(hint).size(12.0).wrap().galley(ui, each - 32.0).size().y;
        let tall = need(new).max(need(old)) + 42.0;
        cols(ui, 2, 12.0, |ui, i| {
            let (mark, title, hint) = if i == 0 { new } else { old };
            if choice(ui, mark, title, hint, tall, i == 0, busy, busy && i == 1) {
                if i == 0 {
                    self.create = Some(Create { name: "Dev Workspace".into(), ..Default::default() });
                } else {
                    self.ask(s);
                }
            }
        });
        ui.add_space(12.0);
        // The button is centred by the width of its text.
        let side = (ui.available_width() - btn(tr("Import a workspace")).small().icon(icons::UPLOAD).width(ui)) / 2.0;
        ui.horizontal(|ui| {
            ui.add_space((side - 12.0).max(0.0));
            self.import.button(ui, s);
        });
        let recent = s.settings.recent_workspaces.clone();
        if !recent.is_empty() {
            ui.add_space(20.0);
            in_line(ui, 16.0, |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                icon(ui, icons::HISTORY, 12.0, c().faint);
                ui.add(t(tr("Recent")).size(12.0).faint());
            });
            ui.add_space(6.0);
            for path in &recent {
                let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
                if r.hovered() {
                    ui.painter().rect_filled(rect, 8, c().hover);
                }
                focus_ring(ui, &r, rect, 8);
                t(path).size(12.0).mono().color(if r.hovered() { c().text } else { c().muted }).paint(ui, pos2(rect.left() + 8.0, rect.center().y), Align2::LEFT_CENTER, rect.width() - 16.0);
                if r.clicked() && !busy {
                    self.look(s, path.clone());
                }
            }
        }
        ui.add_space(20.0);
        ui.add(t(tr("The workspace is where everything is stored as Markdown files. You choose it once; the app reopens it on every start. Your code repositories stay where they are — the workspace only links to them.")).size(12.0).faint().wrap());
    }

    fn windows(&mut self, ui: &Ui, s: &mut Store) {
        if let Some(mut w) = self.create.take() {
            match w.show(ui, s, self.opening.busy()) {
                Next::Stay => self.create = Some(w),
                Next::Close => {}
                Next::Open(path) => self.look(s, path),
                Next::Create(path, name) => {
                    self.create = Some(w);
                    self.enter(s, path, true, Some(name), tr("Workspace created"));
                }
            }
        }
        let Some(path) = self.other.clone() else { return };
        let busy = self.opening.busy();
        let open = modal(ui.ctx(), "not-workspace", tr("This folder is not a workspace"), 480.0, |ui| {
            path_box(ui, &path);
            rich(
                ui,
                "A workspace has a {file} file. You can turn this folder into one — the app adds its files and folders and leaves everything already there untouched — or choose another folder.",
                t("").muted(),
                &[("file", t("workspace.md").mono())],
            );
            foot(ui, |ui| {
                if btn(tr("Make it a workspace")).primary().busy(busy).clicked(ui) {
                    let name = path.split('/').rfind(|p| !p.is_empty()).unwrap_or("Workspace").to_string();
                    self.enter(s, path.clone(), true, Some(name), tr("Workspace created in that folder — existing files were left untouched"));
                }
                if btn(tr("Choose another folder")).ghost().enabled(!busy).clicked(ui) {
                    self.other = None;
                    self.ask(s);
                }
            });
        });
        if !open && !busy {
            self.other = None;
        }
    }

    /// "Open existing": only real workspaces open directly; anything else is explained.
    fn ask(&self, s: &Store) {
        let title = tr("Open a workspace folder");
        self.chosen.run(s, move |_| folder(title).map(seen));
    }

    fn look(&self, s: &Store, path: String) {
        self.chosen.run(s, move |_| Some(seen(path)));
    }

    fn enter(&self, s: &mut Store, path: String, create: bool, name: Option<String>, said: &'static str) {
        let flag = self.opening.start();
        s.open_workspace(path, create, name, move |s, ok| {
            flag.end(ok);
            if ok && !said.is_empty() {
                s.ok(said);
            }
        });
    }
}

fn seen(path: String) -> (String, bool) {
    let ready = commands::inspect_folder(path.clone())["is_workspace"] == true;
    (path, ready)
}

/// Lanes drifting toward the finish line: the one orchestrated moment on first run.
fn lanes(ui: &Ui, area: Rect) {
    let p = c();
    let end = area.left() + area.width() * 0.88;
    for (i, (y, part, color)) in [(0.18, 0.78, p.accent), (0.3, 0.54, p.p1), (0.42, 0.91, p.p3), (0.58, 0.36, p.ok), (0.7, 0.66, p.violet), (0.82, 0.47, p.orange)].into_iter().enumerate() {
        let y = area.top() + area.height() * y;
        ui.painter().hline(area.left()..=end, y, Stroke::new(1.0, fade(p.line_soft, 0.6)));
        let k = motion::glide_from(ui.ctx(), Id::unique(("lane", i)), 0.0, part, 1.0 + i as f32 * 0.12);
        ui.painter().rect_filled(Rect::from_min_max(pos2(area.left(), y - 1.5), pos2(area.left() + (end - area.left()) * k, y + 1.5)), 2, fade(color, 0.6));
    }
    checker(ui.painter(), Rect::from_min_max(pos2(end, area.top() + area.height() * 0.14), pos2(end + 8.0, area.top() + area.height() * 0.86)), 4.0);
}

#[allow(clippy::too_many_arguments)]
fn choice(ui: &mut Ui, mark: Icon, title: &str, hint: &str, tall: f32, primary: bool, off: bool, turning: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), tall), if off { Sense::hover() } else { Sense::click() });
    let over = motion::toggle(ui.ctx(), r.id.with("h"), r.hovered() && !off, 0.15);
    let (fill, line, ink, soft) = if primary {
        (mix(Color32::WHITE, over * 0.12, c().accent), Color32::TRANSPARENT, c().accent_ink, fade(c().accent_ink, 0.75))
    } else {
        (mix(c().hover, over, c().surface), mix(c().faint, over, c().line), c().text, c().muted)
    };
    let dim = if off { 0.5 } else { 1.0 };
    ui.painter().rect(rect, 12, fade(fill, dim), Stroke::new(1.0, line), StrokeKind::Inside);
    focus_ring(ui, &r, rect, 12);
    let at = Rect::from_min_size(rect.min + Vec2::splat(16.0), Vec2::splat(18.0));
    if turning {
        spinner(&mut ui.new_child(UiBuilder::new().max_rect(at)), 18.0);
    } else {
        icon_at(ui.painter(), mark, at, fade(ink, dim));
    }
    let name = t(title).w(600.0).line(18.0).wrap().color(fade(ink, dim)).paint(ui, pos2(at.right() + 8.0, at.top()), Align2::LEFT_TOP, rect.width() - 58.0);
    t(hint).size(12.0).color(fade(soft, dim)).wrap().paint(ui, pos2(at.left(), name.bottom() + 8.0), Align2::LEFT_TOP, rect.width() - 32.0);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, !off, title));
    r.clicked()
}

/// What the window asks for.
enum Next {
    Stay,
    Close,
    Open(String),
    Create(String, String),
}

/// Choose where to create the workspace and name it.
#[derive(Default)]
struct Create {
    location: String,
    name: String,
    dialog: FolderDialog,
    place: Load<Value>,
    target: Load<Value>,
}

impl Create {
    fn show(&mut self, ui: &Ui, s: &Store, busy: bool) -> Next {
        if let Some(path) = self.dialog.taken() {
            self.location = path;
        }
        // What cannot be in the name of a folder becomes a space.
        let clean: String = self.name.chars().map(|c| if r#"<>:"/\|?*"#.contains(c) { ' ' } else { c }).collect();
        let name = clean.split_whitespace().collect::<Vec<_>>().join(" ").trim_end_matches(['.', ' ']).to_string();
        let place = clean_path(&self.location);
        let root = self.location.trim().starts_with('/') && place.is_empty();
        let path = if (place.is_empty() && !root) || name.is_empty() { String::new() } else { format!("{place}{}{name}", std::path::MAIN_SEPARATOR) };
        let place = if root { "/".to_string() } else { place };
        let (at, to) = (place.clone(), path.clone());
        let exists = (!place.is_empty()).then(|| self.place.get(s, &place, |_| Ok(commands::path_info(at)))).flatten().and_then(|r| r.as_ref().ok()).map(|v| v["exists"] == true);
        let target = (!path.is_empty()).then(|| self.target.get(s, &path, |_| Ok(commands::inspect_folder(to)))).flatten().and_then(|r| r.as_ref().ok()).cloned().unwrap_or_default();
        let known = !self.place.loading() && !self.target.loading();
        let ready = !path.is_empty() && exists == Some(true) && known && target["is_workspace"] != true && !busy;
        let mut next = Next::Stay;
        let open = modal(ui.ctx(), "create-workspace", tr("Create a workspace"), 560.0, |ui| {
            let mut enter = false;
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                label_hint(ui, tr("Where"), tr("a new folder is created inside it"));
                row_ends(
                    ui,
                    34.0,
                    |ui| {
                        let r = field(&mut self.location, tr("Folder to create the workspace in")).mono().size(12.0).show(ui);
                        focus_once(ui, &r);
                        enter |= entered(ui, &r);
                    },
                    |ui| {
                        if btn(tr("Browse")).icon(icons::FOLDER_OPEN).clicked(ui) {
                            self.dialog.ask(s, tr("Where to create the workspace"));
                        }
                    },
                );
                if exists == Some(false) && known {
                    ui.add(t(tr("This folder does not exist.")).size(12.0).color(c().p1));
                }
            });
            labeled(ui, tr("Workspace name"), |ui| {
                let r = field(&mut self.name, "").show(ui);
                enter |= entered(ui, &r);
            });
            if !path.is_empty() {
                Frame::new().fill(c().bg).corner_radius(8).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.add(t(tr("Will be created at")).size(12.0).faint());
                    ui.add(t(&path).size(12.0).mono().wrap().select());
                    if target["is_workspace"] == true {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            ui.add(t(tr("A workspace already exists here.")).size(12.0).color(c().orange));
                            if link(ui, t(tr("Open it instead")).size(12.0).color(c().orange).underline()).clicked() {
                                next = Next::Open(path.clone());
                            }
                        });
                    } else if target["exists"] == true && target["empty"] != true {
                        ui.add(t(tr("This folder already has files; they stay untouched.")).size(12.0).muted().wrap());
                    }
                });
            }
            foot(ui, |ui| {
                if btn(tr("Create workspace")).primary().enabled(ready).busy(busy).clicked(ui) || (enter && ready) {
                    next = Next::Create(path.clone(), name.clone());
                }
                if btn(tr("Cancel")).ghost().enabled(!busy).clicked(ui) {
                    next = Next::Close;
                }
            });
        });
        if !open && !busy && matches!(next, Next::Stay) {
            next = Next::Close;
        }
        next
    }
}

/// A path as it was pasted: without the quotes some file managers put around it, and without a
/// slash at its end.
pub fn clean_path(text: &str) -> String {
    text.trim().trim_matches(['"', '\'']).trim_end_matches(['/', '\\']).to_string()
}

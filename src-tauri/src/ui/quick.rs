//! The quick entry window: one line on top of everything, opened by the owner's global hotkey.
//! What the line says is shown under it as it is typed; Enter adds the task to To do, Escape or a
//! click elsewhere closes the window.

use super::kit::*;
use super::meta::{priority_color, priority_label, rel_day, today};
use super::quick_parse::{self, QuickTask};
use super::store::{fields, Rec};
use super::theme::{c, fade};
use super::tr::{tr, trf};
use super::icons;
use crate::commands;
use crate::state::AppState;
use egui::{vec2, Align2, Color32, Key, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use serde_json::json;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const SIZE: Vec2 = vec2(680.0, 104.0);
/// How many projects are offered at once under the line.
const MAX_OFFERS: usize = 5;

pub struct Quick {
    line: String,
    projects: Vec<Rec>,
    no_workspace: bool,
    error: String,
    added: Option<(String, Instant)>,
    lit: usize,
    caret: Option<usize>,
    was_in_front: bool,
}

/// The `@word` the caret stands in: where it starts and ends, and what is typed after `@`.
fn at_word(line: &str, caret: usize) -> Option<(usize, usize, String)> {
    let caret = caret.min(line.len());
    let start = line[..caret].rfind(' ').map_or(0, |i| i + 1);
    let end = line[caret..].find(' ').map_or(line.len(), |i| caret + i);
    line[start..end].strip_prefix('@').map(|w| (start, end, w.to_string()))
}

impl Quick {
    pub fn new(core: &Arc<AppState>) -> Self {
        let snap = commands::snapshot(core);
        let no_workspace = snap.is_err();
        let projects = snap.map(|s| s.records.into_iter().filter(|r| r.kind == "project").map(Arc::new).collect()).unwrap_or_default();
        Self { line: String::new(), projects: quick_parse::quick_projects(projects), no_workspace, error: String::new(), added: None, lit: 0, caret: None, was_in_front: false }
    }

    /// Returns false when the window is to be closed.
    pub fn show(&mut self, ui: &mut Ui, core: &Arc<AppState>) -> bool {
        let p = c();
        let rect = ui.max_rect();
        ui.painter().rect(rect, 12, p.surface, Stroke::new(1.0, p.line), StrokeKind::Inside);
        let drag = ui.interact(rect, ui.scope_id().with("drag"), Sense::drag());
        if drag.drag_started() {
            ui.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        // A click on another window puts the line away, like a menu.
        let front = ui.input(|i| i.viewport().focused).unwrap_or(true);
        if self.was_in_front && !front {
            return false;
        }
        self.was_in_front |= front;
        if let Some((_, at)) = &self.added {
            if at.elapsed() > Duration::from_millis(650) {
                return false;
            }
            ui.request_repaint_after(Duration::from_millis(100));
        }

        let id = ui.scope_id().with("line");
        let caret = self.caret.unwrap_or(self.line.len());
        let at = at_word(&self.line, caret);
        let offers: Vec<Rec> = at.as_ref().map(|(_, _, w)| quick_parse::project_matches(w, &self.projects).into_iter().take(MAX_OFFERS).collect()).unwrap_or_default();
        self.lit = self.lit.min(offers.len().saturating_sub(1));
        let (mut pick, mut add) = (None, false);
        // Before the field, which has its own use for these keys.
        ui.input_mut(|i| {
            let none = egui::Modifiers::NONE;
            let tab = i.consume_key(none, Key::Tab);
            if !offers.is_empty() {
                if tab {
                    pick = Some(self.lit);
                }
                if i.consume_key(none, Key::ArrowDown) {
                    self.lit = (self.lit + 1) % offers.len();
                }
                if i.consume_key(none, Key::ArrowUp) {
                    self.lit = (self.lit + offers.len() - 1) % offers.len();
                }
            }
            add = i.consume_key(none, Key::Enter);
        });
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            return false;
        }

        let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(16.0, 14.0))));
        let ui = &mut inner;
        ui.spacing_mut().item_spacing = vec2(12.0, 10.0);
        ui.horizontal(|ui| {
            let (mark, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
            let (fill, ink, icon) = if self.added.is_some() { (fade(p.ok, 0.18), p.ok, icons::CHECK) } else { (p.raised, p.muted, icons::PLUS) };
            ui.painter().rect_filled(mark, 8, fill);
            icon_at(ui.painter(), icon, Rect::from_center_size(mark.center(), Vec2::splat(16.0)), ink);
            let hint = if self.no_workspace { tr("Open a workspace in GH Finishline Tracker first") } else { tr("Fix the export !high @project tomorrow #tag") };
            ui.add_enabled_ui(!self.no_workspace, |ui| {
                let before = self.line.clone();
                let r = field(&mut self.line, hint).bare().display().size(20.0).id(id).show(ui);
                if !r.has_focus() {
                    r.request_focus();
                }
                if self.line != before {
                    self.lit = 0;
                    self.error.clear();
                    self.added = None;
                }
            });
        });
        self.caret = egui::TextEdit::load_state(ui.ctx(), id).and_then(|s| s.cursor.char_range()).map(|r| self.line.char_indices().nth(r.primary.index.0).map_or(self.line.len(), |(i, _)| i));

        ui.allocate_ui_with_layout(vec2(ui.available_width(), 24.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.add_space(40.0);
            let mut hint = None;
            if let Some((title, _)) = &self.added {
                ui.add(t(trf("Added to To do: {title}", &[("title", title)])).size(12.0).color(p.ok));
            } else if !self.error.is_empty() {
                ui.add(t(&self.error).size(12.0).color(p.p1));
            } else if !offers.is_empty() {
                for (i, o) in offers.iter().enumerate() {
                    let on = i == self.lit;
                    let text = t(o.title()).size(12.0);
                    let wide = text.width(ui).min(150.0) + 30.0;
                    let (r, hit) = ui.allocate_exact_size(vec2(wide, 22.0), Sense::click());
                    let ink = if on || hit.hovered() { p.text } else { p.muted };
                    ui.painter().rect_filled(r, 6, if on { fade(p.accent, 0.2) } else { p.raised });
                    icon_at(ui.painter(), icons::FOLDER_KANBAN, Rect::from_center_size(r.left_center() + vec2(12.0, 0.0), Vec2::splat(12.0)), ink);
                    text.color(ink).paint(ui, r.left_center() + vec2(22.0, 0.0), Align2::LEFT_CENTER, wide - 28.0);
                    if hit.clicked() {
                        pick = Some(i);
                    }
                }
                hint = Some(tr("Tab picks · ↑↓ choose"));
            } else if let Some((_, _, w)) = &at {
                ui.add(t(trf("No project @{name}", &[("name", w)])).size(12.0).color(p.orange));
            } else {
                let task = quick_parse::parse(&self.line, &self.projects, today());
                let mut tag = |icon: Option<icons::Icon>, text: String, ink: Color32, dot: Option<Color32>| {
                    let text = t(text).size(12.0).color(ink);
                    let lead = if icon.is_some() || dot.is_some() { 16.0 } else { 0.0 };
                    let wide = text.width(ui) + 12.0 + lead;
                    let (r, _) = ui.allocate_exact_size(vec2(wide, 22.0), Sense::hover());
                    ui.painter().rect_filled(r, 6, p.raised);
                    if let Some(i) = icon {
                        icon_at(ui.painter(), i, Rect::from_center_size(r.left_center() + vec2(12.0, 0.0), Vec2::splat(12.0)), p.muted);
                    }
                    if let Some(d) = dot {
                        ui.painter().circle_filled(r.left_center() + vec2(11.0, 0.0), 3.0, d);
                    }
                    text.paint(ui, r.left_center() + vec2(6.0 + lead, 0.0), Align2::LEFT_CENTER, f32::INFINITY);
                };
                if let Some(x) = task.priority {
                    tag(None, priority_label(x), p.text, Some(priority_color(x)));
                }
                if let Some(x) = &task.project {
                    tag(Some(icons::FOLDER_KANBAN), x.title(), p.text, None);
                }
                if let Some(x) = &task.unknown_project {
                    tag(None, trf("No project @{name}", &[("name", x)]), p.orange, None);
                }
                if let Some(x) = &task.due {
                    tag(Some(icons::CALENDAR_DAYS), rel_day(x), p.text, None);
                }
                for x in &task.tags {
                    tag(Some(icons::HASH), x.clone(), p.muted, None);
                }
                hint = Some(tr("Enter adds · Esc closes"));
                if add {
                    self.add(core, task);
                }
            }
            if let Some(hint) = hint {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.add(t(hint).size(12.0).faint()));
            }
        });

        if let (Some(i), Some((start, end, _))) = (pick, at) {
            if let Some(o) = offers.get(i) {
                // The id goes into the line: it has no spaces and never changes.
                let before = format!("{}@{} ", &self.line[..start], o.id);
                let rest = self.line[end..].strip_prefix(' ').unwrap_or(&self.line[end..]).to_string();
                let pos = before.chars().count();
                self.line = before + &rest;
                self.lit = 0;
                let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
                state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(pos))));
                egui::TextEdit::store_state(ui.ctx(), id, state);
                ui.request_repaint();
            }
        }
        true
    }

    fn add(&mut self, core: &Arc<AppState>, task: QuickTask) {
        let title = task.title.trim().to_string();
        if title.is_empty() || self.no_workspace {
            return;
        }
        let f = fields([
            ("title", json!(title)),
            ("status", json!("todo")),
            ("priority", json!(task.priority.unwrap_or("medium"))),
            ("project", json!(task.project.as_ref().map(|p| &p.id))),
            ("due", json!(task.due)),
            ("tags", if task.tags.is_empty() { json!(null) } else { json!(task.tags) }),
        ]);
        match commands::create_record(core, "task".into(), f, None) {
            Ok(rec) => {
                core.emit(crate::desk::UiEvent::Changed("ui"));
                self.added = Some((rec.title(), Instant::now()));
                self.line.clear();
            }
            Err(e) => self.error = e,
        }
    }
}

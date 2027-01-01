//! Ctrl+K: find a record or run a command.

use super::icons::{self, Icon};
use super::kit::*;
use super::meta;
use super::shell::{nav_label, theme_label, NAV};
use super::store::{NewTask, Slot, Store, View};
use super::theme::{self, c};
use super::tr::{tr, trf};
use super::motion;
use crate::commands;
use egui::{vec2, Align2, Color32, Frame, Id, Key, Modifiers, Rect, Sense, Stroke, Ui, Vec2};
use serde_json::Value;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Palette {
    open: bool,
    text: String,
    at: usize,
    /// The list follows the keyboard, not a pointer that only rests over it.
    follow: bool,
    hits: Vec<Value>,
    found: Slot<(String, Vec<Value>)>,
    search_at: Option<Instant>,
    searched: String,
}

enum Act {
    Open { id: String, kind: String },
    NewTask,
    Theme(&'static str),
    Go(View),
}

struct Row {
    icon: Icon,
    title: String,
    sub: String,
    right: String,
    key: String,
    dot: Option<Color32>,
    hidden: bool,
    act: Act,
}

fn kind_icon(kind: &str) -> Icon {
    match kind {
        "project" => icons::FOLDER_KANBAN,
        "task" => icons::LIST_TODO,
        "subscription" => icons::CREDIT_CARD,
        _ => icons::FILE_TEXT,
    }
}

impl Palette {
    pub fn show(&mut self, ctx: &egui::Context, s: &mut Store) {
        if !s.palette {
            if self.open {
                *self = Self::default();
            }
            return;
        }
        self.open = true;
        self.search(ctx, s);
        let groups = self.rows(s);
        let count: usize = groups.iter().map(|g| g.1.len()).sum();
        self.at = self.at.min(count.saturating_sub(1));
        let mut run = false;
        ctx.input_mut(|i| {
            if count > 0 && i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                self.at = (self.at + 1) % count;
                self.follow = true;
            }
            if count > 0 && i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                self.at = (self.at + count - 1) % count;
                self.follow = true;
            }
            run = i.consume_key(Modifiers::NONE, Key::Enter);
        });

        let p = c();
        let view = ctx.content_rect();
        let id = Id::unique("palette");
        let k = motion::entrance(ctx, id.with("in"), 0.16);
        let area = egui::Modal::default_area(id).anchor(Align2::CENTER_TOP, vec2(0.0, view.height() * 0.14 - 8.0 * (1.0 - k)));
        let frame = Frame::new().fill(p.surface).stroke(Stroke::new(1.0, p.line)).corner_radius(16).shadow(p.shadow_pop());
        let out = egui::Modal::new(id).area(area).frame(frame).backdrop_color(p.scrim()).show(ctx, |ui| {
            ui.set_width(640.0f32.min(view.width() - 40.0));
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::hover());
            icon_at(ui.painter(), icons::SEARCH, Rect::from_center_size(head.left_center() + vec2(25.0, 0.0), Vec2::splat(17.0)), p.muted);
            let mut esc = ui.new_child(egui::UiBuilder::new().id_salt("esc").max_rect(head.shrink2(vec2(14.0, 0.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
            kbd(&mut esc, "Esc");
            let mut line = ui.new_child(egui::UiBuilder::new().id_salt("line").max_rect(Rect::from_min_max(head.min + vec2(46.0, 14.0), head.max - vec2(60.0, 10.0))));
            let before = self.text.clone();
            let r = field(&mut self.text, tr("Find a project, task, doc — or type a command")).bare().size(16.0).id(id.with("text")).show(&mut line);
            if !r.has_focus() {
                r.request_focus();
            }
            if self.text != before {
                self.at = 0;
                self.follow = true;
                self.search_at = Some(Instant::now() + Duration::from_millis(90));
                ui.request_repaint_after(Duration::from_millis(90));
            }
            ui.painter().hline(head.x_range(), head.bottom(), Stroke::new(1.0, p.line));
            egui::ScrollArea::vertical().max_height(view.height() * 0.52).auto_shrink([false, true]).show(ui, |ui| {
                Frame::new().inner_margin(8).show(ui, |ui| {
                    if count == 0 {
                        ui.add_space(28.0);
                        ui.add(t(trf("Nothing matches “{q}”.", &[("q", &self.text.trim())])).muted().center());
                        ui.add_space(28.0);
                    }
                    let mut i = 0;
                    for (name, list) in &groups {
                        if list.is_empty() {
                            continue;
                        }
                        let (g, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
                        t(*name).size(12.0).faint().paint(ui, g.left_center() + vec2(10.0, 2.0), Align2::LEFT_CENTER, 300.0);
                        for row in list {
                            run |= self.row(ui, row, i);
                            i += 1;
                        }
                    }
                });
            });
        });
        self.follow = false;
        if out.should_close() {
            s.palette = false;
        } else if run {
            if let Some(row) = groups.into_iter().flat_map(|g| g.1).nth(self.at) {
                s.palette = false;
                self.act(s, row.act);
            }
        }
    }

    /// Draws a line; true when it is clicked (it is the chosen one then).
    fn row(&mut self, ui: &mut Ui, row: &Row, i: usize) -> bool {
        let p = c();
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
        if r.hovered() && ui.input(|i| i.pointer.delta() != Vec2::ZERO) {
            self.at = i;
        }
        let on = self.at == i;
        if on && self.follow {
            r.scroll_to_me(None);
        }
        if !ui.is_rect_visible(rect) {
            return false;
        }
        if on {
            ui.painter().rect_filled(rect, 8, p.hover);
            icon_at(ui.painter(), icons::CORNER_DOWN_LEFT, Rect::from_center_size(rect.right_center() - vec2(17.0, 0.0), Vec2::splat(13.0)), p.faint);
        }
        icon_at(ui.painter(), row.icon, Rect::from_center_size(rect.left_center() + vec2(18.0, 0.0), Vec2::splat(15.0)), p.muted);
        let mut right = rect.right() - 36.0;
        if !row.key.is_empty() {
            let mut k = ui.new_child(egui::UiBuilder::new().id_salt(("key", i)).max_rect(rect.with_max_x(right)).layout(egui::Layout::right_to_left(egui::Align::Center)));
            right = kbd(&mut k, &row.key).rect.left() - 10.0;
        }
        if !row.right.is_empty() {
            right = t(&row.right).size(12.0).faint().paint(ui, rect.right_center() - vec2(36.0, 0.0), Align2::RIGHT_CENTER, 140.0).left() - 10.0;
        }
        if let Some(d) = row.dot {
            ui.painter().circle_filled(egui::pos2(right - 2.0, rect.center().y), 4.0, d);
            right -= 16.0;
        }
        let x = rect.left() + 38.0;
        let y = if row.sub.is_empty() { rect.center().y } else { rect.center().y - 8.0 };
        t(&row.title).hide(row.hidden).paint(ui, egui::pos2(x, y), Align2::LEFT_CENTER, right - x);
        if !row.sub.is_empty() {
            t(&row.sub).size(12.0).faint().hide(row.hidden).paint(ui, egui::pos2(x, rect.center().y + 9.0), Align2::LEFT_CENTER, right - x);
        }
        if r.clicked() {
            self.at = i;
        }
        r.clicked()
    }

    /// The full text of the files is searched a moment after the last letter.
    fn search(&mut self, ctx: &egui::Context, s: &Store) {
        if let Some((text, hits)) = self.found.take() {
            if text == self.text {
                self.hits = hits;
            }
        }
        if self.text.trim().chars().count() < 2 {
            self.hits.clear();
            self.search_at = None;
            self.searched.clear();
            return;
        }
        if let Some(at) = self.search_at {
            if Instant::now() < at {
                ctx.request_repaint_after(at - Instant::now());
            } else if !self.found.busy() && self.searched != self.text {
                self.search_at = None;
                self.searched = self.text.clone();
                let text = self.text.clone();
                self.found.run(s, move |core| {
                    let hits = commands::search(core, text.clone()).unwrap_or_default();
                    (text, hits)
                });
            }
        }
    }

    fn rows(&self, s: &Store) -> Vec<(&'static str, Vec<Row>)> {
        let snap = s.snap();
        let q = self.text.to_lowercase();
        let quick: Vec<_> = if q.is_empty() {
            snap.of("project").take(6).collect()
        } else {
            snap.records.iter().filter(|r| matches!(r.kind.as_str(), "project" | "task" | "subscription") && r.title().to_lowercase().contains(&q)).take(8).collect()
        };
        let records = quick
            .iter()
            .map(|r| {
                let status = meta::text(r, "status");
                Row {
                    icon: kind_icon(&r.kind),
                    title: r.title(),
                    sub: String::new(),
                    right: meta::type_label(&r.kind),
                    key: String::new(),
                    dot: (!status.is_empty()).then(|| meta::status_color(status)),
                    hidden: s.rec_hidden(r),
                    act: Act::Open { id: r.id.clone(), kind: r.kind.clone() },
                }
            })
            .collect();
        let hits = self
            .hits
            .iter()
            .filter(|h| !quick.iter().any(|r| h["id"].as_str() == Some(&r.id)))
            .take(10)
            .map(|h| {
                let get = |k: &str| h[k].as_str().unwrap_or("").to_string();
                let (id, kind) = (get("id"), get("type"));
                let owner = if kind == "project" { Some(id.as_str()) } else { h["project"].as_str() };
                Row { icon: kind_icon(&kind), title: get("title"), sub: get("snippet"), right: meta::type_label(&kind), key: String::new(), dot: None, hidden: s.hidden(owner), act: Act::Open { id: id.clone(), kind: kind.clone() } }
            })
            .collect();
        let mut actions = Vec::new();
        if q.is_empty() {
            let row = |icon, title, key: String, act| Row { icon, title, sub: String::new(), right: String::new(), key, dot: None, hidden: false, act };
            actions.push(row(icons::PLUS, tr("New task").to_string(), "Ctrl N".into(), Act::NewTask));
            let next = theme::next(&s.settings.theme);
            actions.push(row(icons::MOON, trf("Switch theme to {label}", &[("label", &theme_label(next))]), String::new(), Act::Theme(next.id)));
            for n in NAV.iter().filter(|n| !s.section_off(n.id)) {
                actions.push(row(n.icon, trf("Go to {label}", &[("label", &nav_label(n.view))]), format!("Ctrl {}", n.key), Act::Go(n.view)));
            }
        }
        vec![(if q.is_empty() { tr("Jump to project") } else { tr("Records") }, records), (tr("Full-text matches"), hits), (tr("Actions"), actions)]
    }

    fn act(&mut self, s: &mut Store, act: Act) {
        match act {
            Act::NewTask => s.new_task = Some(NewTask::default()),
            Act::Theme(id) => s.set_theme(id),
            Act::Go(v) => s.go(v),
            Act::Open { id, kind } => match kind.as_str() {
                "project" => s.go_to(View::Project, Some(id)),
                "task" => {
                    s.go(View::Tasks);
                    s.editing = Some(id);
                }
                "subscription" => s.go(View::Subscriptions),
                "income" => s.go(View::Income),
                "expense" => s.go(View::Expenses),
                "report" => s.go_to(View::Reports, Some(id)),
                _ => s.go_to(View::Docs, Some(id)),
            },
        }
    }
}

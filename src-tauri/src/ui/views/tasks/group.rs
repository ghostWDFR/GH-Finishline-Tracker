//! The window that creates a task group, or renames, recolours and deletes one.

use super::super::super::kit::*;
use super::super::super::store::{fields, Store};
use super::super::super::tr::{tr, trf};
use super::super::super::meta;
use super::super::super::task_panel::colors;
use crate::commands;
use egui::Id;
use serde_json::{json, Value};

/// What the window was opened for.
#[derive(Clone, Default)]
pub struct GroupForm {
    /// The group to change; a new one without it.
    pub id: Option<String>,
    /// The column in which the empty folder of a new group waits.
    pub column: Option<String>,
}

#[derive(Default)]
pub struct GroupEditor {
    open: bool,
    name: String,
    color: String,
}

impl GroupEditor {
    pub fn show(&mut self, ctx: &egui::Context, s: &mut Store, form: &mut Option<GroupForm>, project: Option<String>) {
        let Some(f) = form.clone() else {
            self.open = false;
            return;
        };
        let group = f.id.as_deref().and_then(|id| s.get(id));
        if !self.open {
            self.open = true;
            self.name = group.as_ref().map(|g| g.title()).unwrap_or_default();
            self.color = group.as_ref().map(|g| meta::text(g, "color")).filter(|c| meta::task_color(c).is_some()).unwrap_or("").to_string();
        }
        let (mut save, mut remove, mut close) = (false, false, false);
        let stay = modal(ctx, "group", if f.id.is_some() { tr("Edit group") } else { tr("New group") }, 440.0, |ui| {
            labeled(ui, tr("Name"), |ui| {
                let r = field(&mut self.name, tr("Release checklist")).id(Id::unique("group-name")).show(ui);
                focus_once(ui, &r);
                save |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            });
            labeled(ui, tr("Folder color"), |ui| ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                colors(ui, &mut self.color, tr("Default folder"), meta::task_color)
            }));
            if group.is_some() {
                ui.add(t(tr("Deleting a group keeps its tasks: they only leave the folder.")).size(12.0).faint().wrap());
            }
            row_ends(
                ui,
                34.0,
                |ui| {
                    if group.is_some() {
                        remove = btn(tr("Delete group")).danger().clicked(ui);
                    }
                },
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    save |= btn(if group.is_some() { tr("Save group") } else { tr("Create group") }).primary().enabled(!self.name.trim().is_empty()).clicked(ui);
                    close = btn(tr("Cancel")).ghost().clicked(ui);
                },
            );
        });
        let text = self.name.trim().to_string();
        let color = if self.color.is_empty() { Value::Null } else { json!(self.color) };
        if save && !text.is_empty() {
            match group {
                Some(g) => s.patch(&g.id, fields([("title", json!(text)), ("color", color)])),
                None => s.create("group", fields([("title", json!(text)), ("project", json!(project)), ("color", color), ("column", json!(f.column))]), None, move |s, made| {
                    if made.is_some() {
                        s.ok(trf("Group created: {text}", &[("text", &text)]));
                    }
                }),
            }
            *form = None;
        } else if remove {
            let id = f.id.unwrap_or_default();
            s.write(
                move |core| commands::delete_record(core, id),
                |s, ok| {
                    if ok.is_some() {
                        s.ok(tr("Group deleted. Its tasks are still on the board."));
                    }
                },
            );
            *form = None;
        } else if close || !stay {
            *form = None;
        }
    }
}

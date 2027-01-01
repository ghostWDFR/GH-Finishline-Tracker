//! Export and import of a whole workspace (`crate::transfer`), and the file dialogs of the pages.

use super::super::super::icons;
use super::super::super::kit::*;
use super::super::super::meta;
use super::super::super::store::{Res, Slot, Store};
use super::super::super::theme::{c, fade};
use super::super::super::tr::{plural, tr, trf};
use crate::commands;
use crate::fsutil::display;
use crate::transfer::{Imported, Plan};
use egui::{Frame, Margin, Sense, Stroke, Ui};

/// A system dialog to choose a folder. It waits for the owner on a thread of its own; the answer
/// is there for `taken` when the dialog closes.
#[derive(Default)]
pub struct FolderDialog(Slot<Option<String>>);

impl FolderDialog {
    pub fn ask(&self, s: &Store, title: &str) {
        if !self.0.busy() {
            let title = title.to_string();
            self.0.run(s, move |_| folder(&title));
        }
    }
    pub fn taken(&self) -> Option<String> {
        self.0.take().flatten()
    }
}

/// Waits for the owner: never call it on the thread that draws.
pub fn folder(title: &str) -> Option<String> {
    rfd::FileDialog::new().set_title(title).pick_folder().map(|p| display(&p))
}

/// Packs the open workspace into one archive the owner chooses where to save.
#[derive(Default)]
pub struct Export {
    /// `None`: the dialog was closed without a choice.
    job: Slot<Option<(String, Res<usize>)>>,
}

impl Export {
    pub fn button(&mut self, ui: &mut Ui, s: &mut Store) {
        if let Some(Some((file, out))) = self.job.take() {
            match out {
                Ok(n) => s.ok(trf("Exported {count} to {file}", &[("count", &plural(n, "file")), ("file", &file)])),
                Err(e) => s.error(e),
            }
        }
        if btn(tr("Export the workspace")).small().ghost().icon(icons::DOWNLOAD).busy(self.job.busy()).clicked(ui) {
            let name: String = s.snap().name.chars().filter(|c| !r#"\/:*?"<>|"#.contains(*c)).collect();
            let name = format!("{} {}.zip", meta::or(name.trim(), "Workspace"), meta::iso(meta::today()));
            let title = tr("Export the workspace");
            self.job.run(s, move |core| {
                let mut to = rfd::FileDialog::new().set_title(title).set_file_name(name).add_filter("Zip", &["zip"]).save_file()?;
                if to.extension().is_none() {
                    to.set_extension("zip");
                }
                let file = display(&to);
                let out = commands::export_workspace(core, file.clone());
                Some((file, out))
            });
        }
    }
}

/// Import: choose the archive, then the folder; the core says what would happen there before
/// anything is written (`transfer.rs`), and the owner decides.
#[derive(Default)]
pub struct Import {
    look: Slot<Option<(String, Res<Plan>)>>,
    apply: Slot<Res<Imported>>,
    archive: String,
    plan: Option<Plan>,
    replace_newer: bool,
    /// Which of the lists of files are open.
    lists: [bool; 3],
}

impl Import {
    pub fn button(&mut self, ui: &mut Ui, s: &mut Store) {
        if let Some(Some((archive, plan))) = self.look.take() {
            match plan {
                Ok(p) => {
                    (self.archive, self.plan, self.replace_newer, self.lists) = (archive, Some(p), false, [false; 3]);
                }
                Err(e) => s.error(e),
            }
        }
        match self.apply.take() {
            Some(Ok(done)) => {
                self.plan = None;
                s.open_workspace(done.folder, false, None, move |s, ok| {
                    let count = plural(done.written, "file");
                    match done.backup {
                        _ if !ok => {}
                        Some(folder) => s.ok(trf("Imported: {count}. The replaced files were copied to {folder} first.", &[("count", &count), ("folder", &folder)])),
                        None => s.ok(trf("Imported: {count}", &[("count", &count)])),
                    }
                });
            }
            Some(Err(e)) => s.error(e),
            None => {}
        }
        if btn(tr("Import a workspace")).small().ghost().icon(icons::UPLOAD).clicked(ui) && !self.look.busy() {
            let (title, then) = (tr("Choose a workspace archive"), tr("Where the workspace goes"));
            self.look.run(s, move |_| {
                let zip = display(&rfd::FileDialog::new().set_title(title).add_filter("Zip", &["zip"]).pick_file()?);
                let to = folder(then)?;
                Some((zip.clone(), commands::import_plan(zip, to)))
            });
        }
        self.window(ui, s);
    }

    fn window(&mut self, ui: &Ui, s: &mut Store) {
        let Some(plan) = self.plan.clone() else { return };
        let busy = self.apply.busy();
        let folder_now = match &plan {
            Plan::Create { folder, .. } | Plan::Update { folder, .. } | Plan::OtherWorkspace { folder, .. } | Plan::OtherFiles { folder, .. } => folder.clone(),
        };
        let open = modal(ui.ctx(), "import", tr("Import a workspace"), 540.0, |ui| {
            path_box(ui, &folder_now);
            let name = |n: &str| t(n).w(600.0);
            let mut ready = None;
            match &plan {
                Plan::Create { name: n, files, .. } => {
                    rich(ui, "The workspace {name} will be created in this folder: {count}.", t("").muted(), &[("name", name(n)), ("count", t(plural(*files, "file")).muted())]);
                    ready = Some(tr("Create the workspace"));
                }
                Plan::Update { name: n, added, changed, newer_on_disk, .. } => {
                    rich(ui, "This folder holds the same workspace, {name}. The import updates it; files that are not in the archive stay as they are, and every file it replaces is copied first.", t("").muted(), &[("name", name(n))]);
                    files(ui, &mut self.lists[0], tr("Added"), added);
                    files(ui, &mut self.lists[1], tr("Changed"), changed);
                    if !newer_on_disk.is_empty() {
                        Frame::new().stroke(Stroke::new(1.0, fade(c().orange, 0.4))).corner_radius(8).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 6.0;
                            files(ui, &mut self.lists[2], tr("Newer here than in the archive"), newer_on_disk);
                            if check_line(ui, self.replace_newer, t(tr("Replace them with the older files from the archive too"))) {
                                self.replace_newer = !self.replace_newer;
                            }
                        });
                    }
                    if added.is_empty() && changed.is_empty() && newer_on_disk.is_empty() {
                        ui.add(t(tr("Nothing to update: every file is the same.")).faint().wrap());
                    }
                    ready = (!added.is_empty() || !changed.is_empty() || self.replace_newer).then(|| tr("Update the workspace"));
                }
                Plan::OtherWorkspace { name: n, .. } => {
                    rich(ui, "Another workspace, {name}, is in this folder. It is not written over: choose another folder.", t("").muted(), &[("name", name(n))]);
                }
                Plan::OtherFiles { suggested, .. } => {
                    rich(ui, "This folder holds other files; they are not touched. The workspace can go into a new folder inside it: {folder}", t("").muted(), &[("folder", t(suggested).size(12.0).mono())]);
                }
            }
            foot(ui, |ui| {
                if let Some(text) = ready {
                    if btn(text).primary().busy(busy).clicked(ui) {
                        let (zip, to, newer) = (self.archive.clone(), folder_now.clone(), self.replace_newer);
                        self.apply.run(s, move |core| commands::import_apply(core, zip, to, newer));
                    }
                }
                if let Plan::OtherFiles { suggested, .. } = &plan {
                    if btn(tr("Use the new folder")).primary().clicked(ui) {
                        let (zip, to) = (self.archive.clone(), suggested.clone());
                        self.look.run(s, move |_| Some((zip.clone(), commands::import_plan(zip, to))));
                    }
                }
                if btn(tr("Choose another folder")).ghost().enabled(!busy).clicked(ui) && !self.look.busy() {
                    let (zip, title) = (self.archive.clone(), tr("Where the workspace goes"));
                    self.look.run(s, move |_| folder(title).map(|to| (zip.clone(), commands::import_plan(zip, to))));
                }
            });
        });
        // While the files are being written the window stays: its answer is still to come.
        if !open && !busy {
            self.plan = None;
        }
    }
}

/// A path that is only shown; it can be selected and copied.
pub fn path_box(ui: &mut Ui, path: &str) {
    Frame::new().fill(c().bg).corner_radius(8).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.add(t(path).size(12.0).mono().select());
    });
}

/// How many files there are; their names open with a click.
fn files(ui: &mut Ui, open: &mut bool, title: &str, list: &[String]) {
    if list.is_empty() {
        return;
    }
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
        let line = ui.horizontal(|ui| {
            icon(ui, if *open { icons::CHEVRON_DOWN } else { icons::CHEVRON_RIGHT }, 14.0, c().muted);
            ui.add(t(format!("{title}:")).muted());
            ui.add(t(list.len().to_string()));
        });
        if line.response.interact(Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            *open = !*open;
        }
        if *open {
            egui::ScrollArea::vertical().id_salt(title).min_scrolled_height(160.0).max_height(160.0).auto_shrink([false, true]).show(ui, |ui| {
                rows(ui, list.len(), 18.0, |ui, i, _| {
                    ui.add_space(20.0);
                    ui.add(t(&list[i]).size(11.0).mono().faint());
                });
            });
        }
    });
}

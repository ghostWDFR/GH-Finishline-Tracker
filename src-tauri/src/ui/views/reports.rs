//! Reports of agents and of the owner: the list with its archive, and the report that is open.

use super::super::icons;
use super::super::kit::*;
use super::super::meta::{self, or, text};
use super::super::motion;
use super::super::store::{fields, Rec, Store};
use super::super::theme::c;
use super::super::tr::{tr, trf};
use super::super::{markdown, Memo};
use super::docs::{halves, list_line};
use egui::{pos2, vec2, Align2, Id, Margin, Rect, Ui, Vec2};
use serde_json::{json, Value};

#[derive(Default)]
pub struct Reports {
    list: ReportList,
}

impl Reports {
    pub fn show(&mut self, ui: &mut Ui, s: &mut Store) {
        if let Some(id) = s.route.id.take() {
            self.list.open(s, id);
        }
        page_head(ui, t(tr("Reports")), tr("Analyses written by your agents or by you. Findings, hypotheses and recommendations stay separate."), |_| {});
        egui::Frame::new().inner_margin(Margin { left: 32, right: 32, top: 0, bottom: 24 }).show(ui, |ui| self.list.show(ui, s, None));
    }
}

fn archived(r: &Rec) -> bool {
    text(r, "status") == "archived"
}

#[derive(Default)]
struct Lists {
    active: Vec<Rec>,
    archive: Vec<Rec>,
}

#[derive(Default)]
pub struct ReportList {
    lists: Memo<Lists>,
    /// The archive is shown.
    old: bool,
    sel: Option<String>,
    deleting: Option<Rec>,
}

impl ReportList {
    /// Shows this report; the archive is opened when it lives there.
    fn open(&mut self, s: &Store, id: String) {
        self.old = s.get(&id).is_some_and(|r| archived(&r));
        self.sel = Some(id);
    }

    /// Takes all the room left.
    pub fn show(&mut self, ui: &mut Ui, s: &mut Store, project: Option<&str>) {
        let snap = s.snap();
        let lists = self.lists.get((snap.rev, project), || {
            let mut all: Vec<Rec> = snap.of("report").filter(|r| project.is_none() || r.project.as_deref() == project).cloned().collect();
            all.sort_by(|a, b| (text(b, "created"), b.mtime).cmp(&(text(a, "created"), a.mtime)));
            let (archive, active) = all.into_iter().partition(archived);
            Lists { active, archive }
        });
        if lists.active.is_empty() && lists.archive.is_empty() {
            return empty(ui, Some(icons::SPARKLES), tr("No reports yet"), tr("Ask an agent connected through the Agents page to review a project — it saves its report here with create_report."));
        }
        let list = if self.old { &lists.archive } else { &lists.active };
        let current = list.iter().find(|r| Some(&r.id) == self.sel.as_ref()).or(list.first()).cloned();
        let (mut left, mut right) = halves(ui);

        egui::Frame::new().inner_margin(8.0).show(&mut left, |ui| {
            let tabs = [
                (false, trf("Reports · {n}", &[("n", &lists.active.len())]), Some(icons::FILE_TEXT)),
                (true, trf("Archive · {n}", &[("n", &lists.archive.len())]), Some(icons::ARCHIVE)),
            ];
            let wide = ui.available_width();
            if let Some(old) = segmented_of(ui, "box", self.old, &tabs, true, Some(wide)) {
                self.old = old;
                self.sel = None;
            }
        });
        let edge = left.cursor().top();
        left.painter().hline(left.max_rect().x_range(), edge, egui::Stroke::new(1.0, c().line));
        scroll(&mut left, ("reports", self.old), |ui| {
            egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if list.is_empty() {
                    ui.add_space(16.0);
                    let said = if self.old { tr("The archive is empty. Archive a report to keep it out of the way without deleting it.") } else { tr("No active reports. Older ones are in the archive.") };
                    ui.add(t(said).muted().wrap().center());
                    return;
                }
                rows(ui, list.len(), 54.0, |ui, i, rect| {
                    let r = &list[i];
                    s.outline(ui, &r.id, rect, 8);
                    let id = Id::unique(("report", project, &r.id));
                    if list_line(ui, rect, id, current.as_ref().is_some_and(|x| x.id == r.id)) {
                        self.sel = Some(r.id.clone());
                    }
                    let hide = s.hidden(r.project.as_deref());
                    let author = text(r, "author");
                    let agent = !matches!(author, "" | "owner" | "me" | "imported");
                    let (mark, color) = if agent { (icons::SPARKLES, c().violet) } else { (icons::FILE_TEXT, c().faint) };
                    let y = rect.center().y;
                    icon_at(ui.painter(), mark, Rect::from_center_size(pos2(rect.left() + 19.5, y - 9.0), Vec2::splat(15.0)), color);
                    let (x, room) = (rect.left() + 37.0, rect.width() - 49.0);
                    t(r.title()).w(500.0).hide(hide).paint(ui, pos2(x, y - 9.0), Align2::LEFT_CENTER, room);
                    let created = text(r, "created");
                    let under = [
                        r.project.as_deref().and_then(|p| snap.get(p)).map(|p| p.title()).unwrap_or_default(),
                        author.to_string(),
                        if created.is_empty() { String::new() } else { meta::rel_day(created) },
                    ];
                    let under = under.into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
                    t(under).size(12.0).faint().hide(hide).paint(ui, pos2(x, y + 9.0), Align2::LEFT_CENTER, room);
                });
            });
        });

        // The report to show once the open one leaves the list, so the reader stays in place.
        let next = current.as_ref().and_then(|r| {
            let i = list.iter().position(|x| x.id == r.id)?;
            list.get(i + 1).or_else(|| list.get(i.checked_sub(1)?)).map(|x| x.id.clone())
        });
        if let Some(r) = &current {
            right.multiply_opacity(motion::entrance(ui.ctx(), Id::unique(("report-in", &r.id)), 0.2));
            let hide = s.hidden(r.project.as_deref());
            scroll(&mut right, ("report", &r.id), |ui| {
                panel(ui, 28.0, |ui| {
                    anon(ui, hide, |ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        row_ends(
                            ui,
                            28.0,
                            |ui| {
                                let old = archived(r);
                                let b = if old { btn(tr("Restore")).icon(icons::ARCHIVE_RESTORE) } else { btn(tr("Archive")).icon(icons::ARCHIVE) };
                                if b.small().clicked(ui) {
                                    self.sel = next.clone();
                                    let to = if old { Value::Null } else { json!("archived") };
                                    s.patch_then(&r.id, fields([("status", to)]), None, move |s, done| {
                                        if done.is_some() {
                                            s.ok(if old { tr("Report restored") } else { tr("Report archived") });
                                        }
                                    });
                                }
                                if btn(tr("Delete")).icon(icons::TRASH_2).small().danger().clicked(ui) {
                                    self.deleting = Some(r.clone());
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.add(t(&r.path).size(12.0).mono().faint().select()));
                            },
                            |_| {},
                        );
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.add(h(r.title(), 18.0).wrap());
                            let (kind, author) = (text(r, "kind"), text(r, "author"));
                            if !kind.is_empty() {
                                chip(ui, kind, c().violet);
                            }
                            if !author.is_empty() {
                                chip(ui, author, c().muted);
                            }
                            if archived(r) {
                                chip(ui, tr("archived"), c().muted);
                            }
                        });
                        ui.add_space(8.0);
                        markdown::show(ui, or(&r.body, " "));
                    });
                });
            });
        }

        if let Some(r) = self.deleting.clone() {
            let (mut yes, mut no) = (false, false);
            let hide = s.hidden(r.project.as_deref());
            let open = modal(ui.ctx(), "delete-report", tr("Delete this report?"), 420.0, |ui| {
                rich(ui, "{title} moves to {folder}, so you can restore it from there.", t("").muted().wrap(), &[("title", t(r.title()).hide(hide)), ("folder", t("Archive/Deleted/").mono())]);
                foot(ui, |ui| {
                    yes = btn(tr("Delete report")).danger().clicked(ui);
                    no = btn(tr("Keep report")).ghost().clicked(ui);
                });
            });
            if yes {
                self.sel = next;
                s.delete(&r.id, |s, ok| {
                    if ok {
                        s.ok(tr("Report deleted — moved to Archive/Deleted"));
                    }
                });
            }
            if yes || no || !open {
                self.deleting = None;
            }
        }
    }
}

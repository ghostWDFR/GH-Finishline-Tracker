//! The license of the program and the licenses of everything it includes.

use super::super::super::icons;
use super::super::super::kit::*;
use super::super::super::store::Store;
use super::super::super::theme::{c, mix};
use super::super::super::tr::{tr, trf};
use super::super::super::Memo;
use egui::{vec2, Align, Align2, Frame, Id, Key, Layout, Margin, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder};
use serde::Deserialize;
use std::sync::OnceLock;

const APP: &str = "GH Finishline Tracker";
const APP_LICENSE: &str = include_str!("../../../../LICENSE");
const ROW: f32 = 42.0;

/// One third-party component, as written by `Scripts/licenses.mjs`.
#[derive(Deserialize)]
struct Component {
    kind: String,
    name: String,
    version: String,
    license: String,
    url: String,
    authors: Vec<String>,
    /// Numbers of the license texts in `texts`.
    texts: Vec<usize>,
}

#[derive(Deserialize, Default)]
struct ThirdParty {
    packages: Vec<Component>,
    texts: Vec<String>,
}

/// Read when the window is opened for the first time.
fn third_party() -> &'static ThirdParty {
    static DATA: OnceLock<ThirdParty> = OnceLock::new();
    DATA.get_or_init(|| serde_json::from_str(include_str!("../../../assets/third-party-licenses.json")).unwrap_or_default())
}

#[derive(Default)]
pub struct Licenses {
    pub open: bool,
    query: String,
    /// Position in `packages`; `None` shows the license of the program itself.
    selected: Option<usize>,
    shown: Memo<Vec<usize>>,
    text: Memo<String>,
}

impl Licenses {
    pub fn show(&mut self, ui: &Ui, s: &Store) {
        if !self.open {
            return;
        }
        let ctx = ui.ctx().clone();
        let view = ctx.content_rect().height();
        let tall = (view * 0.66).max(420.0).min(view * 0.88 - 130.0);
        self.open = modal(&ctx, "licenses", tr("Licenses"), 920.0, |ui| {
            let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), tall), Sense::hover());
            let left = Rect::from_min_size(area.min, vec2(300.0, tall));
            let right = Rect::from_min_max(Pos2::new(left.right() + 12.0, area.top()), area.max);
            self.list(&mut ui.new_child(UiBuilder::new().id_salt("list").max_rect(left).layout(Layout::top_down(Align::LEFT))));
            self.page(&mut ui.new_child(UiBuilder::new().id_salt("text").max_rect(right).layout(Layout::top_down(Align::LEFT))), s, right);
        });
    }

    fn list(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 8.0;
        let r = field(&mut self.query, tr("Find a component or a license")).show(ui);
        if r.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
            self.query.clear();
        }
        let data = third_party();
        let shown = self.shown.get(&self.query, || {
            let low = self.query.to_lowercase();
            let words: Vec<&str> = low.split_whitespace().collect();
            (0..data.packages.len()).filter(|i| words.iter().all(|w| data.packages[*i].name.to_lowercase().contains(w) || data.packages[*i].license.to_lowercase().contains(w))).collect()
        });
        let area = ui.available_rect_before_wrap();
        ui.painter().rect(area, 8, c().bg, Stroke::new(1.0, c().line), StrokeKind::Inside);
        let mut ui = ui.new_child(UiBuilder::new().max_rect(area.shrink(5.0)).layout(Layout::top_down(Align::LEFT)));
        scroll(&mut ui, ("licenses", &self.query), |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            rows(ui, 1, ROW, |ui, _, rect| {
                if row(ui, rect, self.selected.is_none(), APP, "", tr("This program")) {
                    self.selected = None;
                }
            });
            let (n, all) = (shown.len(), data.packages.len());
            let said = if n == all { trf("Included components: {n}", &[("n", &n)]) } else { trf("Included components: {n} of {total}", &[("n", &n), ("total", &all)]) };
            Frame::new().inner_margin(Margin { left: 10, right: 10, top: 12, bottom: 4 }).show(ui, |ui| ui.add(t(said).size(11.0).w(500.0).faint()));
            rows(ui, n, ROW, |ui, i, rect| {
                let p = &data.packages[shown[i]];
                if row(ui, rect, self.selected == Some(shown[i]), &p.name, &p.version, &p.license) {
                    self.selected = Some(shown[i]);
                }
            });
            if n == 0 {
                Frame::new().inner_margin(Margin::symmetric(10, 8)).show(ui, |ui| ui.add(t(tr("Nothing matches. Clear the search to see every component.")).size(12.0).faint().wrap()));
            }
        });
    }

    fn page(&mut self, ui: &mut Ui, s: &Store, area: Rect) {
        let data = third_party();
        let item = self.selected.and_then(|i| data.packages.get(i));
        ui.painter().rect(area, 8, c().bg, Stroke::new(1.0, c().line), StrokeKind::Inside);
        ui.spacing_mut().item_spacing.y = 0.0;
        Frame::new().inner_margin(Margin { left: 16, right: 16, top: 9, bottom: 9 }).show(ui, |ui| {
            row_ends(
                ui,
                38.0,
                |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 1.0);
                        ui.horizontal(|ui| {
                            ui.add(t(item.map_or(APP, |p| &p.name)).w(500.0));
                            ui.add(t(item.map_or(env!("CARGO_PKG_VERSION"), |p| &p.version)).faint());
                        });
                        let about = match item {
                            Some(p) if p.authors.is_empty() => format!("{} · {}", p.kind, p.license),
                            Some(p) => format!("{} · {} · {}", p.kind, p.license, p.authors.join(", ")),
                            None => tr("Source-available license").to_string(),
                        };
                        ui.add(t(about).size(12.0).muted());
                    });
                },
                |ui| {
                    if let Some(p) = item {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if link(ui, t(tr("Source")).size(12.0).color(c().accent)).tip(&p.url).clicked() {
                            s.open_link(&p.url);
                        }
                        icon(ui, icons::EXTERNAL_LINK, 13.0, c().accent);
                    }
                },
            );
        });
        line(ui);
        let text = self.text.get((self.selected, tr("Source")), || match item {
            None => APP_LICENSE.to_string(),
            Some(p) if p.texts.is_empty() => trf("This component does not include a license file. It is licensed under: {license}.", &[("license", &p.license)]),
            Some(p) => p.texts.iter().filter_map(|n| data.texts.get(*n)).map(String::as_str).collect::<Vec<_>>().join("\n\n────────────────────────────────────────\n\n"),
        });
        // A place of its own for every component: its text starts at the top.
        egui::ScrollArea::vertical().id_salt(("license", self.selected)).auto_shrink([false, false]).max_height(ui.available_height() - 1.0).show(ui, |ui| {
            Frame::new().inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| ui.add(t(text.as_str()).size(12.0).mono().muted().wrap().select()));
        });
    }
}

fn row(ui: &mut Ui, rect: Rect, active: bool, title: &str, version: &str, note: &str) -> bool {
    let r = ui.interact(rect, Id::unique(("license-row", title, version)), Sense::click());
    if active {
        ui.painter().rect_filled(rect, 6, c().raised);
    } else if r.hovered() {
        ui.painter().rect_filled(rect, 6, mix(c().hover, 0.6, c().bg));
    }
    focus_ring(ui, &r, rect, 6);
    let (x, right) = (rect.left() + 10.0, rect.right() - 10.0);
    let tail = if version.is_empty() { 0.0 } else { t(version).size(12.0).width(ui) + 6.0 };
    let at = t(title).color(if active { c().text } else { c().muted }).paint(ui, Pos2::new(x, rect.top() + 5.0), Align2::LEFT_TOP, right - x - tail);
    if !version.is_empty() {
        t(version).size(12.0).faint().paint(ui, Pos2::new(at.right() + 6.0, at.center().y), Align2::LEFT_CENTER, right - at.right());
    }
    t(note).size(11.0).faint().paint(ui, Pos2::new(x, rect.bottom() - 5.0), Align2::LEFT_BOTTOM, right - x);
    r.clicked()
}

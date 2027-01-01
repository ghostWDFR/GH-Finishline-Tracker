//! The button of the title bar for updates. Grey while there is nothing to do; green when a new
//! version can be downloaded, while it downloads and when it waits for a restart. Nothing here
//! runs on its own: every step starts with a click.

use super::icons;
use super::kit::*;
use super::store::{Res, Slot, Store};
use super::theme::{c, fade};
use super::tr::{tr, trf};
use crate::commands;
use crate::update::Release;
use egui::{vec2, Align2, Color32, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

#[derive(Default, PartialEq, Clone, Copy)]
enum Phase {
    #[default]
    Idle,
    Checking,
    Available,
    Downloading,
    Ready,
}

#[derive(Default)]
pub struct Update {
    phase: Phase,
    release: Option<Release>,
    /// Downloaded part, in thousandths.
    progress: Arc<AtomicU32>,
    asking: bool,
    check: Slot<Res<Release>>,
    load: Slot<Res<()>>,
}

impl Update {
    fn latest(&self) -> String {
        self.release.as_ref().map(|r| r.latest.clone()).unwrap_or_default()
    }

    fn arrived(&mut self, s: &mut Store) {
        match self.check.take() {
            Some(Ok(r)) => {
                if r.available {
                    self.phase = Phase::Available;
                    s.info(trf("Version {latest} is available. You have {current}.", &[("latest", &r.latest), ("current", &r.current)]));
                } else {
                    self.phase = Phase::Idle;
                    s.ok(trf("You have the latest version, {current}.", &[("current", &r.current)]));
                }
                self.release = Some(r);
            }
            Some(Err(e)) => {
                self.phase = Phase::Idle;
                s.error(e);
            }
            None => {}
        }
        match self.load.take() {
            Some(Ok(())) => {
                self.phase = Phase::Ready;
                self.asking = true;
            }
            Some(Err(e)) => {
                self.phase = Phase::Available;
                s.error(e);
            }
            None => {}
        }
    }

    pub fn start_check(&mut self, s: &Store) {
        if self.phase == Phase::Idle {
            self.phase = Phase::Checking;
            self.check.run(s, |_| commands::check_update());
        }
    }

    pub fn checking(&self) -> bool {
        self.phase == Phase::Checking
    }

    fn download(&mut self, s: &mut Store) {
        let Some(r) = &self.release else { return };
        if r.asset.is_none() {
            s.info(trf("Version {latest} has no ready build for this system. The release page opens in your browser.", &[("latest", &r.latest)]));
            s.open_link(&r.page_url);
            return;
        }
        self.phase = Phase::Downloading;
        self.progress.store(0, Ordering::Relaxed);
        let (progress, ctx) = (self.progress.clone(), s.ctx.clone());
        self.load.run(s, move |_| {
            commands::download_update(|done, total| {
                let now = (done.min(total) * 1000).checked_div(total).unwrap_or(0) as u32;
                if progress.swap(now, Ordering::Relaxed) / 5 != now / 5 {
                    ctx.request_repaint();
                }
            })
        });
    }

    pub fn button(&mut self, ui: &mut Ui, s: &mut Store) {
        self.arrived(s);
        let latest = self.latest();
        match self.phase {
            Phase::Idle | Phase::Checking => {
                let checking = self.checking();
                if checking {
                    let (rect, r) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                    let turn = if super::motion::still() { 0.0 } else { (ui.input(|i| i.time) * 5.0) as f32 };
                    icon_turned(ui.painter(), icons::REFRESH_CW, Rect::from_center_size(rect.center(), Vec2::splat(15.0)), c().muted, turn);
                    ui.request_repaint();
                    r.tip(tr("Checking for updates…"));
                } else if icon_btn_of(ui, icons::REFRESH_CW, 32.0, 15.0, c().muted, tr("Check for updates")).clicked() {
                    self.start_check(s);
                }
            }
            Phase::Available => {
                let size = self.release.as_ref().and_then(|r| r.asset.as_ref()).map(|a| a.size);
                let tip = match size {
                    Some(b) if b > 0 => format!("{} ({:.1} MB)", trf("Download version {latest}", &[("latest", &latest)]), b as f64 / 1_048_576.0),
                    Some(_) => trf("Download version {latest}", &[("latest", &latest)]),
                    None => trf("Open the page of version {latest}", &[("latest", &latest)]),
                };
                if pill(ui, icons::DOWNLOAD, trf("Update to {latest}", &[("latest", &latest)]), None).tip(tip).clicked() {
                    self.download(s);
                }
            }
            Phase::Downloading => {
                let k = self.progress.load(Ordering::Relaxed) as f32 / 1000.0;
                pill(ui, icons::DOWNLOAD, trf("Downloading {percent}%", &[("percent", &((k * 100.0).round() as u32))]), Some(k));
            }
            Phase::Ready => {
                if pill(ui, icons::ROTATE_CW, tr("Restart to update").to_string(), None).tip(trf("Version {latest} is downloaded", &[("latest", &latest)])).clicked() {
                    self.asking = true;
                }
            }
        }
    }

    pub fn window(&mut self, ctx: &egui::Context, s: &mut Store) {
        if !self.asking {
            return;
        }
        let latest = self.latest();
        let (mut now, mut later) = (false, false);
        let open = modal(ctx, "update", &trf("Restart to finish updating to {latest}?", &[("latest", &latest)]), 440.0, |ui| {
            ui.add(t(trf("The new version is downloaded. The program closes and opens again as version {latest}. Your workspace files and settings stay as they are.", &[("latest", &latest)])).muted().wrap());
            foot(ui, |ui| {
                now = btn(tr("Restart now")).primary().clicked(ui);
                later = btn(tr("Later")).clicked(ui);
            });
        });
        self.asking = open && !later && !now;
        if now {
            if let Err(e) = commands::install_update(&s.core) {
                s.error(e);
            }
        }
    }
}

fn pill(ui: &mut Ui, icon: icons::Icon, text: String, part: Option<f32>) -> egui::Response {
    let ok = c().ok;
    let text = t(text).size(12.0).w(500.0).color(ok);
    let (rect, r) = ui.allocate_exact_size(vec2(text.width(ui) + 40.0, 28.0), Sense::click());
    ui.painter().rect_filled(rect, 14, fade(ok, if r.hovered() && part.is_none() { 0.28 } else { 0.16 }));
    if let Some(k) = part {
        let clip = ui.painter().with_clip_rect(Rect::from_min_size(rect.min, vec2(rect.width() * k, rect.height())).intersect(ui.clip_rect()));
        clip.rect_filled(rect, 14, fade(ok, 0.3));
    }
    ui.painter().rect(rect, 14, Color32::TRANSPARENT, Stroke::new(1.0, fade(ok, 0.55)), StrokeKind::Inside);
    icon_at(ui.painter(), icon, Rect::from_center_size(rect.left_center() + vec2(18.0, 0.0), Vec2::splat(14.0)), ok);
    text.paint(ui, rect.left_center() + vec2(30.0, 0.0), Align2::LEFT_CENTER, f32::INFINITY);
    r
}

//! Support the project: where it lives and how to help it. Reached from the button above Settings.

use super::super::icons::{self, Icon};
use super::super::kit::*;
use super::super::store::Store;
use super::super::theme::{c, fade};
use super::super::tr::tr;
use egui::{vec2, Align2, Color32, Pos2, Rect, Sense, Ui, Vec2};

/// Addresses the program opens in the browser.
pub const AUTHOR: &str = "ghostWDFR";
pub const AUTHOR_URL: &str = "https://github.com/ghostWDFR";
pub const REPO_URL: &str = "https://github.com/ghostWDFR/GH-Finishline-Tracker";
/// The project's page on itch.io, where it can be supported with a donation.
pub const DONATE_URL: &str = "https://ghostwdfr.itch.io/gh-finishline-tracker";

#[derive(Default)]
pub struct Support {
    /// How tall the texts of the two cards are: side by side, both are as tall as the taller one.
    tall: [f32; 2],
}

impl Support {
    pub fn show(&mut self, ui: &mut Ui, s: &mut Store) {
        page(ui, tr("Support the project"), tr("GH Finishline Tracker is free. Here is where it lives and how you can help it grow."), |_| {}, |ui| {
            ui.set_max_width(ui.available_width().min(1100.0));
            let wide = ui.available_width() >= 860.0;
            let least = if wide { self.tall[0].max(self.tall[1]) } else { 0.0 };
            let mut one = |ui: &mut Ui, i: usize| {
                self.tall[i] = match i {
                    0 => card(
                        ui,
                        icons::HEART,
                        c().p1,
                        tr("Donate on itch.io"),
                        DONATE_URL,
                        [
                            tr("If the program helps you, you can support its development with a donation of any size on the project's itch.io page."),
                            tr("A donation is a thank-you. It does not unlock anything: the program works the same with or without it."),
                        ],
                        least,
                        |ui| {
                            if btn(tr("Open the itch.io page")).primary().icon(icons::HEART).clicked(ui) {
                                s.open_link(DONATE_URL);
                            }
                        },
                    ),
                    _ => card(
                        ui,
                        icons::GIT_BRANCH,
                        c().accent,
                        tr("Repository on GitHub"),
                        REPO_URL,
                        [
                            tr("The repository holds the source code, new versions and the list of known problems. Report a bug or suggest a feature there."),
                            tr("A star on GitHub costs nothing and helps other people find the project."),
                        ],
                        least,
                        |ui| {
                            if btn(tr("Open the repository")).icon(icons::EXTERNAL_LINK).clicked(ui) {
                                s.open_link(REPO_URL);
                            }
                            if btn(tr("Report a problem")).icon(icons::BUG).clicked(ui) {
                                s.open_link(&format!("{REPO_URL}/issues"));
                            }
                        },
                    ),
                };
            };
            if wide {
                cols(ui, 2, 20.0, one);
            } else {
                one(ui, 0);
                one(ui, 1);
            }
            ui.add(t(tr("Links open in your browser.")).size(12.0).faint());
        });
    }
}

/// Returns how tall its texts are.
#[allow(clippy::too_many_arguments)]
fn card(ui: &mut Ui, mark: Icon, color: Color32, title: &str, url: &str, texts: [&str; 2], least: f32, actions: impl FnOnce(&mut Ui)) -> f32 {
    panel(ui, 20.0, |ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
        let at = Rect::from_min_size(row.min, Vec2::splat(36.0));
        ui.painter().rect_filled(at, 12, fade(color, 0.14));
        icon_at(ui.painter(), mark, Rect::from_center_size(at.center(), Vec2::splat(18.0)), color);
        let (x, wide) = (at.right() + 12.0, row.right() - at.right() - 12.0);
        t(title).w(600.0).paint(ui, Pos2::new(x, row.top()), Align2::LEFT_TOP, wide);
        t(url.trim_start_matches("https://")).size(12.0).mono().faint().paint(ui, Pos2::new(x, row.bottom()), Align2::LEFT_BOTTOM, wide);
        ui.add_space(8.0);
        let top = ui.cursor().top();
        for text in texts {
            ui.add(t(text).muted().wrap());
        }
        let tall = ui.cursor().top() - top;
        ui.add_space((least - tall).max(0.0) + 8.0);
        ui.horizontal_wrapped(actions);
        tall
    })
    .inner
}

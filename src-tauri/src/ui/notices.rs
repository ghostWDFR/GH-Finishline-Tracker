//! Notices on systems where the program draws them itself: a small window in the corner of the
//! screen that never takes the keyboard.

use super::icons;
use super::kit::*;
use super::shell::logo_at;
use super::theme::{c, fade};
use crate::state::AppState;
use egui::{vec2, Align2, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, ViewportBuilder, ViewportCommand, ViewportId};
use std::collections::HashMap;
use std::sync::Arc;

/// How long a notice stays when nobody touches it, in seconds.
const SHOWN: f32 = 12.0;
const ROW: f32 = 72.0;
const WIDE: f32 = 360.0;

#[derive(Default)]
pub struct Notices {
    /// Seconds each notice was on screen without the pointer over it.
    age: HashMap<u64, f32>,
}

impl Notices {
    /// `alone`: the window of the session is the notice window itself.
    pub fn show(&mut self, ui: &mut Ui, core: &Arc<AppState>, alone: bool) {
        let list = core.notices.list();
        if list.is_empty() {
            self.age.clear();
            if alone {
                ui.send_viewport_cmd(ViewportCommand::Close);
            }
            return;
        }
        let size = vec2(WIDE, ROW * list.len() as f32);
        let place = |ui: &Ui| ui.input(|i| i.viewport().monitor_size).map(|m| Pos2::new(m.x - size.x - 16.0, m.y - size.y - 64.0));
        if alone {
            ui.send_viewport_cmd(ViewportCommand::InnerSize(size));
            if let Some(at) = place(ui) {
                ui.send_viewport_cmd(ViewportCommand::OuterPosition(at));
            }
            self.rows(ui, core);
        } else {
            let mut b = ViewportBuilder::default().with_title("GH Finishline Tracker").with_decorations(false).with_resizable(false).with_always_on_top().with_taskbar(false).with_active(false).with_inner_size(size);
            if let Some(at) = place(ui) {
                b = b.with_position(at);
            }
            ui.ctx().show_viewport_immediate(ViewportId::from_hash_of("notices"), b, |ui, _| self.rows(ui, core));
        }
    }

    fn rows(&mut self, ui: &mut Ui, core: &Arc<AppState>) {
        let p = c();
        let all = ui.max_rect();
        ui.painter().rect(all, 0, p.surface, Stroke::new(1.0, p.line), StrokeKind::Inside);
        let step = ui.input(|i| i.unstable_dt).min(1.0);
        for (i, n) in core.notices.list().iter().enumerate() {
            let rect = Rect::from_min_size(all.min + vec2(0.0, ROW * i as f32), vec2(all.width(), ROW));
            let r = ui.interact(rect, ui.scope_id().with(n.id), Sense::click());
            if r.contains_pointer() {
                ui.painter().rect_filled(rect.shrink(1.0), 0, p.hover);
            } else {
                // The time runs only while the pointer is away: a notice cannot vanish while it is read.
                let age = self.age.entry(n.id).or_insert(0.0);
                *age += step;
                if *age > SHOWN {
                    core.notices.dismiss(n.id);
                }
            }
            if i > 0 {
                ui.painter().hline(rect.x_range(), rect.top(), Stroke::new(1.0, p.line_soft));
            }
            logo_at(ui, Rect::from_center_size(rect.left_center() + vec2(26.0, 0.0), Vec2::splat(20.0)));
            let room = rect.width() - 48.0 - 44.0;
            t(&n.title).w(600.0).paint(ui, rect.left_center() + vec2(48.0, -9.0), Align2::LEFT_CENTER, room);
            t(&n.text).size(12.0).muted().paint(ui, rect.left_center() + vec2(48.0, 10.0), Align2::LEFT_CENTER, room);
            let x = Rect::from_center_size(rect.right_center() - vec2(24.0, 0.0), Vec2::splat(24.0));
            let close = ui.interact(x, ui.scope_id().with((n.id, "close")), Sense::click());
            if close.hovered() {
                ui.painter().rect_filled(x, 6, p.raised);
            }
            icon_at(ui.painter(), icons::X, x.shrink(5.0), if close.hovered() { p.text } else { fade(p.faint, 1.0) });
            if close.clicked() {
                core.notices.dismiss(n.id);
            } else if r.clicked() {
                core.notices.dismiss(n.id);
                crate::notice::open(&core.desk, n);
            }
        }
        ui.request_repaint_after(std::time::Duration::from_millis(500));
    }
}

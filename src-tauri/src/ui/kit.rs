//! The building blocks of every page: text, icons, buttons, fields, lists to choose from, windows.

use super::icons::{self, Icon};
use super::motion;
use super::theme::{c, fade, mix};
use super::tr::{tr, Part};
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{
    emath::GuiRounding as _, vec2, Align, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Galley, Id, Key, Layout, Margin, Order, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, TextEdit, Ui,
    UiBuilder, Vec2, Widget,
};
use std::sync::Arc;

pub const DISPLAY: &str = "display";

// ---------------------------------------------------------------- text

#[derive(Clone, Copy, PartialEq)]
enum Face {
    Ui,
    Display,
    Mono,
}

/// A piece of text. As a widget it takes one line and ends with "…" when there is no room;
/// `wrap` lets it go on to the next lines.
#[derive(Clone)]
pub struct T {
    text: String,
    size: f32,
    weight: f32,
    color: Option<Color32>,
    face: Face,
    strike: bool,
    underline: bool,
    rows: usize,
    line: Option<f32>,
    hidden: bool,
    select: bool,
    align: Align,
}

/// Text of 13 points in the colour of the theme.
pub fn t(text: impl Into<String>) -> T {
    T { text: text.into(), size: 13.0, weight: 400.0, color: None, face: Face::Ui, strike: false, underline: false, rows: 1, line: None, hidden: false, select: false, align: Align::LEFT }
}

/// A heading in the display face.
pub fn h(text: impl Into<String>, size: f32) -> T {
    t(text).size(size).w(600.0).display()
}

impl T {
    pub fn size(mut self, v: f32) -> Self {
        self.size = v;
        self
    }
    /// Weight: 400 regular, 500 medium, 600 semibold.
    pub fn w(mut self, v: f32) -> Self {
        self.weight = v;
        self
    }
    pub fn color(mut self, v: Color32) -> Self {
        self.color = Some(v);
        self
    }
    pub fn muted(self) -> Self {
        self.color(c().muted)
    }
    pub fn faint(self) -> Self {
        self.color(c().faint)
    }
    pub fn display(mut self) -> Self {
        self.face = Face::Display;
        self
    }
    pub fn mono(mut self) -> Self {
        self.face = Face::Mono;
        self
    }
    pub fn strike(mut self, v: bool) -> Self {
        self.strike = v;
        self
    }
    pub fn underline(mut self) -> Self {
        self.underline = true;
        self
    }
    /// As many lines as the text needs.
    pub fn wrap(self) -> Self {
        self.rows(usize::MAX)
    }
    /// At most this many lines, then "…".
    pub fn rows(mut self, v: usize) -> Self {
        self.rows = v;
        self
    }
    pub fn line(mut self, v: f32) -> Self {
        self.line = Some(v);
        self
    }
    pub fn center(mut self) -> Self {
        self.align = Align::Center;
        self
    }
    /// Unreadable: anonymous mode hides it.
    pub fn hide(mut self, v: bool) -> Self {
        self.hidden = v;
        self
    }
    /// The text can be selected and copied.
    pub fn select(mut self) -> Self {
        self.select = true;
        self
    }

    pub fn font(&self) -> FontId {
        FontId::new(
            self.size,
            match self.face {
                Face::Ui => FontFamily::Proportional,
                Face::Display => FontFamily::Name(DISPLAY.into()),
                Face::Mono => FontFamily::Monospace,
            },
        )
    }

    pub fn format(&self) -> TextFormat {
        let color = self.color.unwrap_or(c().text);
        let line = Stroke::new(1.0, color);
        TextFormat {
            font_id: self.font(),
            color,
            coords: coords(self.weight),
            strikethrough: if self.strike { line } else { Stroke::NONE },
            underline: if self.underline { line } else { Stroke::NONE },
            line_height: self.line.or((self.rows > 1).then_some((self.size * 1.5).round())),
            extra_letter_spacing: if self.face == Face::Display { -0.015 * self.size } else { 0.0 },
            valign: Align::Center,
            ..Default::default()
        }
    }

    pub fn job(&self, width: f32) -> LayoutJob {
        let mut job = LayoutJob::single_section(self.text.clone(), self.format());
        job.wrap = TextWrapping { max_width: width, max_rows: self.rows, break_anywhere: self.rows == 1, overflow_character: Some('…') };
        job.break_on_newline = self.rows > 1;
        job.halign = self.align;
        job
    }

    pub fn galley(&self, ui: &Ui, width: f32) -> Arc<Galley> {
        ui.ctx().fonts_mut(|f| f.layout_job(self.job(width)))
    }

    pub fn width(&self, ui: &Ui) -> f32 {
        self.galley(ui, f32::INFINITY).size().x
    }

    /// Draws it at a place, without taking room in the layout. Returns where it is.
    pub fn paint(&self, ui: &Ui, pos: Pos2, anchor: Align2, width: f32) -> Rect {
        let g = self.galley(ui, width);
        let rect = anchor.anchor_size(pos, g.size());
        draw(ui.painter(), rect.min, &g, self.color.unwrap_or(c().text), self.hidden);
        rect
    }
}

pub fn coords(weight: f32) -> egui::epaint::text::VariationCoords {
    egui::epaint::text::VariationCoords::new([(b"wght", weight)])
}

/// Draws laid out text, or a bar in the place of every word when it is hidden.
pub fn draw(p: &Painter, pos: Pos2, g: &Arc<Galley>, color: Color32, hidden: bool) {
    if hidden {
        for shape in veil(pos, g, color) {
            p.add(shape);
        }
    } else {
        p.galley(pos, g.clone(), color);
    }
}

/// Rounded bars that stand for the words of a text. Anonymous mode draws them in its place, so
/// what is on screen holds nothing of the text but the length of its words.
fn veil(pos: Pos2, g: &Galley, color: Color32) -> Vec<Shape> {
    let mut out = Vec::new();
    for row in &g.rows {
        let base = pos + row.pos.to_vec2();
        let tall = row.height();
        let mut word: Option<(f32, f32)> = None;
        let mut flush = |w: &mut Option<(f32, f32)>| {
            if let Some((a, b)) = w.take() {
                let r = Rect::from_min_max(base + vec2(a, tall * 0.24), base + vec2(b, tall * 0.8));
                out.push(Shape::rect_filled(r, tall * 0.2, fade(color, 0.28)));
            }
        };
        for glyph in &row.glyphs {
            if glyph.chr.is_whitespace() {
                flush(&mut word);
            } else {
                let (a, b) = (glyph.pos.x, glyph.pos.x + glyph.advance_width);
                word = Some(word.map_or((a, b), |w| (w.0.min(a), w.1.max(b))));
            }
        }
        flush(&mut word);
    }
    out
}

thread_local! {
    /// What is drawn now is unreadable: the tooltip of a text that is cut off must not show it.
    static COVERED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Everything drawn inside becomes unreadable while `hidden`.
pub fn anon<R>(ui: &mut Ui, hidden: bool, add: impl FnOnce(&mut Ui) -> R) -> R {
    if !hidden {
        return add(ui);
    }
    let layer = ui.layer_id();
    let from = ui.ctx().graphics_mut(|g| g.entry(layer).next_idx());
    let before = COVERED.replace(true);
    let out = add(ui);
    COVERED.set(before);
    let fallback = c().text;
    ui.ctx().graphics_mut(|g| {
        let list = g.entry(layer);
        let mut i = from;
        while i != list.next_idx() {
            list.mutate_shape(i, |s| cover(&mut s.shape, fallback));
            i.0 += 1;
        }
    });
    out
}

fn cover(s: &mut Shape, fallback: Color32) {
    match s {
        Shape::Text(t) => {
            let color = t.override_text_color.or_else(|| t.galley.job.sections.first().map(|s| s.format.color)).filter(|c| *c != Color32::PLACEHOLDER).unwrap_or(fallback);
            *s = Shape::Vec(veil(t.pos, &t.galley, color));
        }
        Shape::Vec(list) => list.iter_mut().for_each(|s| cover(s, fallback)),
        _ => {}
    }
}

impl Widget for T {
    fn ui(self, ui: &mut Ui) -> Response {
        let g = self.galley(ui, ui.available_width());
        let (mut size, mut shift) = (g.size(), 0.0);
        if self.align == Align::Center {
            // Centred text is laid out around zero.
            size.x = ui.available_width();
            shift = size.x / 2.0;
        }
        let selecting = self.select && !self.hidden;
        let (rect, mut r) = ui.allocate_exact_size(size, if selecting { Sense::click_and_drag() } else { Sense::hover() });
        if ui.is_rect_visible(rect) {
            let color = self.color.unwrap_or(c().text);
            let pos = rect.min + vec2(shift, 0.0);
            if selecting {
                egui::text_selection::LabelSelectionState::label_text_selection(ui, &r, pos, g.clone(), color, Stroke::NONE);
                if r.hovered() {
                    r = r.on_hover_cursor(CursorIcon::Text);
                }
            } else {
                draw(ui.painter(), pos, &g, color, self.hidden);
            }
        }
        if g.elided && !self.hidden && !COVERED.get() {
            let text = self.text;
            r = r.tip(text);
        }
        r
    }
}

/// A sentence with other texts in the place of its `{names}`, as one wrapped paragraph:
/// `rich(ui, "Press {key} to delete", t("").muted(), &[("key", t("Space").mono())])`.
pub fn rich(ui: &mut Ui, key: &'static str, style: T, vars: &[(&str, T)]) -> Response {
    let mut job = LayoutJob { wrap: TextWrapping { max_width: ui.available_width(), ..Default::default() }, halign: style.align, ..Default::default() };
    let line = Some((style.size * 1.5).round());
    for part in super::tr::parts(key) {
        let piece = match part {
            Part::Text(text) => T { text: text.to_string(), ..style.clone() },
            Part::Var(name) => vars.iter().find(|(n, _)| *n == name).map(|(_, v)| v.clone()).unwrap_or_else(|| t(name)),
        };
        job.append(&piece.text, 0.0, TextFormat { line_height: line, ..piece.format() });
    }
    let g = ui.ctx().fonts_mut(|f| f.layout_job(job));
    let (rect, r) = ui.allocate_exact_size(g.size(), Sense::hover());
    ui.painter().galley(rect.min, g, c().text);
    r
}

// ---------------------------------------------------------------- icons

/// Draws an icon into a square.
pub fn icon_at(p: &Painter, icon: Icon, rect: Rect, color: Color32) {
    icon_turned(p, icon, rect, color, 0.0);
}

/// Draws an icon turned by `angle` (radians, clockwise).
pub fn icon_turned(p: &Painter, icon: Icon, rect: Rect, color: Color32, angle: f32) {
    if !p.clip_rect().intersects(rect) {
        return;
    }
    let k = rect.width() / 24.0;
    let (sin, cos) = angle.sin_cos();
    let width = (2.0 * k).max(1.15);
    let at = |q: [f32; 2]| {
        let v = vec2(q[0] - 12.0, q[1] - 12.0) * k;
        rect.center() + vec2(v.x * cos - v.y * sin, v.x * sin + v.y * cos)
    };
    for (closed, points) in icon.0 {
        let pts: Vec<Pos2> = points.iter().map(|q| at(*q)).collect();
        if !closed {
            // Round ends.
            for end in [pts.first(), pts.last()].into_iter().flatten() {
                p.circle_filled(*end, width * 0.46, color);
            }
        }
        let stroke = egui::epaint::PathStroke::new(width, color);
        p.add(Shape::Path(egui::epaint::PathShape { points: pts, closed: *closed, fill: Color32::TRANSPARENT, stroke }));
    }
}

pub fn icon(ui: &mut Ui, icon: Icon, size: f32, color: Color32) -> Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    icon_at(ui.painter(), icon, rect, color);
    r
}

// ---------------------------------------------------------------- tooltips

pub trait Tip: Sized {
    /// The text shown while the pointer rests here.
    fn tip(self, text: impl Into<String>) -> Self;
}

impl Tip for Response {
    fn tip(self, text: impl Into<String>) -> Self {
        // Made only when it is shown: most are never looked at.
        if self.contains_pointer() && self.enabled() {
            let text = text.into();
            if !text.is_empty() {
                let frame = Frame::new().fill(c().raised).stroke(Stroke::new(1.0, c().line)).corner_radius(8).inner_margin(Margin::symmetric(9, 6)).shadow(c().shadow());
                let mut tip = egui::Tooltip::for_enabled(&self);
                tip.popup = tip.popup.frame(frame);
                tip.gap(6.0).show(|ui| {
                    ui.set_max_width(320.0);
                    ui.add(t(text).size(12.0).wrap());
                });
            }
        }
        self
    }
}

// ---------------------------------------------------------------- buttons

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Outline,
    Primary,
    Ghost,
    Danger,
}

pub struct Btn {
    text: String,
    icon: Option<Icon>,
    look: Look,
    small: bool,
    enabled: bool,
    busy: bool,
    full: bool,
    on: bool,
    tip: String,
}

pub fn btn(text: impl Into<String>) -> Btn {
    Btn { text: text.into(), icon: None, look: Look::Outline, small: false, enabled: true, busy: false, full: false, on: false, tip: String::new() }
}

impl Btn {
    pub fn icon(mut self, i: Icon) -> Self {
        self.icon = Some(i);
        self
    }
    pub fn primary(mut self) -> Self {
        self.look = Look::Primary;
        self
    }
    pub fn ghost(mut self) -> Self {
        self.look = Look::Ghost;
        self
    }
    pub fn danger(mut self) -> Self {
        self.look = Look::Danger;
        self
    }
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }
    pub fn enabled(mut self, v: bool) -> Self {
        self.enabled = v;
        self
    }
    /// Shows a turning ring and takes no clicks.
    pub fn busy(mut self, v: bool) -> Self {
        self.busy = v;
        self
    }
    /// As wide as the room it has.
    pub fn full(mut self) -> Self {
        self.full = true;
        self
    }
    pub fn tip(mut self, v: impl Into<String>) -> Self {
        self.tip = v.into();
        self
    }
    /// It is switched on: it looks pressed.
    pub fn on(mut self, v: bool) -> Self {
        self.on = v;
        self
    }
    pub fn clicked(self, ui: &mut Ui) -> bool {
        ui.add(self).clicked()
    }
    /// The width it takes, to place it before it is drawn.
    pub fn width(&self, ui: &Ui) -> f32 {
        let (pad, size) = if self.small { (10.0, 12.0) } else { (14.0, 13.0) };
        let text = if self.text.is_empty() { 0.0 } else { t(&self.text).size(size).w(500.0).width(ui) };
        let gap = if self.icon.is_some() && !self.text.is_empty() { 6.0 } else { 0.0 };
        text + gap + if self.icon.is_some() { self.icon_size() } else { 0.0 } + pad * 2.0
    }
    fn icon_size(&self) -> f32 {
        if self.small {
            13.0
        } else {
            15.0
        }
    }
}

impl Widget for Btn {
    fn ui(self, ui: &mut Ui) -> Response {
        let p = c();
        let (tall, pad, size) = if self.small { (28.0, 10.0, 12.0) } else { (34.0, 14.0, 13.0) };
        let active = self.enabled && !self.busy;
        let natural = self.width(ui);
        let room = ui.available_width();
        let wide = if self.full { room } else { natural.min(room.max(tall)) };
        let (rect, r) = ui.allocate_exact_size(vec2(wide, tall), if active { Sense::click() } else { Sense::hover() });
        if ui.is_rect_visible(rect) {
            let hover = motion::toggle(ui.ctx(), r.id.with("h"), (r.hovered() || self.on) && active, 0.12);
            let down = r.is_pointer_button_down_on() && active;
            let rect = if down && !motion::still() { rect.shrink(1.0) } else { rect };
            let (fill, line, ink) = match self.look {
                Look::Primary => (mix(Color32::WHITE, hover * 0.12, p.accent), Color32::TRANSPARENT, p.accent_ink),
                Look::Outline => (mix(p.hover, hover, p.surface), p.line, p.text),
                Look::Ghost => (fade(p.hover, hover), Color32::TRANSPARENT, mix(p.text, hover, p.muted)),
                Look::Danger => (fade(p.p1, hover * 0.13), p.line, p.p1),
            };
            let dim = if self.enabled { 1.0 } else { 0.45 };
            let paint = ui.painter();
            paint.rect(rect, 8, fade(fill, dim), Stroke::new(1.0, fade(line, dim)), StrokeKind::Inside);
            focus_ring(ui, &r, rect, 8);
            let has_icon = self.icon.is_some() || self.busy;
            let mut x = rect.left() + if self.full { ((wide - natural) / 2.0 + pad).max(pad) } else { pad };
            if has_icon {
                let s = self.icon_size();
                let at = Rect::from_center_size(Pos2::new(x + s / 2.0, rect.center().y), Vec2::splat(s));
                match self.icon {
                    _ if self.busy => ring(ui, at),
                    Some(i) => icon_at(paint, i, at, fade(ink, dim)),
                    None => {}
                }
                x += s + 6.0;
            }
            if !self.text.is_empty() {
                t(&self.text).size(size).w(500.0).color(fade(ink, dim)).paint(ui, Pos2::new(x, rect.center().y), Align2::LEFT_CENTER, rect.right() - pad + 2.0 - x);
            }
        }
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, active, &self.text));
        r.tip(self.tip)
    }
}

pub fn focus_ring(ui: &Ui, r: &Response, rect: Rect, radius: u8) {
    if r.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), radius + 2, Stroke::new(2.0, c().accent), StrokeKind::Middle);
    }
}

/// A square button with only an icon. What it does is in its tooltip.
pub fn icon_btn(ui: &mut Ui, i: Icon, tip: impl Into<String>) -> Response {
    icon_btn_of(ui, i, 28.0, 15.0, c().muted, tip)
}

pub fn icon_btn_of(ui: &mut Ui, i: Icon, side: f32, size: f32, color: Color32, tip: impl Into<String>) -> Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
    icon_btn_in(ui, rect, &r, i, size, color);
    let tip = tip.into();
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &tip));
    r.tip(tip)
}

fn icon_btn_in(ui: &Ui, rect: Rect, r: &Response, i: Icon, size: f32, color: Color32) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let hover = motion::toggle(ui.ctx(), r.id.with("h"), r.hovered(), 0.12);
    ui.painter().rect_filled(rect, 6, fade(c().hover, hover));
    focus_ring(ui, r, rect, 6);
    let color = if color == c().muted { mix(c().text, hover, color) } else { color };
    icon_at(ui.painter(), i, Rect::from_center_size(rect.center(), Vec2::splat(size)), color);
}

/// An icon button at a place chosen by the caller (the corner of a card).
pub fn icon_btn_at(ui: &mut Ui, rect: Rect, id: Id, i: Icon, size: f32, tip: impl Into<String>) -> Response {
    let r = ui.interact(rect, id, Sense::click());
    icon_btn_in(ui, rect, &r, i, size, c().muted);
    r.tip(tip)
}

/// A text that acts as a button.
pub fn link(ui: &mut Ui, text: T) -> Response {
    let g = text.galley(ui, ui.available_width());
    let (rect, r) = ui.allocate_exact_size(g.size(), Sense::click());
    if ui.is_rect_visible(rect) {
        let base = text.color.unwrap_or(c().muted);
        let color = if r.hovered() { mix(c().text, 0.6, base) } else { base };
        let g = text.clone().color(color);
        let g = if r.hovered() { g.underline() } else { g };
        g.paint(ui, rect.min, Align2::LEFT_TOP, rect.width() + 1.0);
        focus_ring(ui, &r, rect, 4);
    }
    r.on_hover_cursor(CursorIcon::PointingHand)
}

/// A key of the keyboard.
pub fn kbd(ui: &mut Ui, text: &str) -> Response {
    let text = t(text).size(10.5).mono().muted();
    let wide = (text.width(ui) + 9.0).max(20.0);
    let (rect, r) = ui.allocate_exact_size(vec2(wide, 20.0), Sense::hover());
    ui.painter().rect(rect, 4, c().raised, Stroke::new(1.0, c().line), StrokeKind::Inside);
    text.paint(ui, rect.center(), Align2::CENTER_CENTER, f32::INFINITY);
    r
}

// ---------------------------------------------------------------- marks

pub fn dot(ui: &mut Ui, color: Color32) -> Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color);
    r
}

/// A dot with a ring that grows out of it, for something going on right now.
pub fn dot_live(ui: &mut Ui, color: Color32) -> Response {
    let r = dot(ui, color);
    if !motion::still() && ui.is_rect_visible(r.rect) {
        // 12 steps a second are enough for a mark of 8 points, and cost next to nothing.
        let k = (ui.input(|i| i.time) % 1.2 / 1.2) as f32;
        ui.painter().circle_filled(r.rect.center(), 4.0 + 5.0 * k, fade(color, 0.5 * (1.0 - k)));
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
    }
    r
}

/// A small label on a tint of its colour.
pub fn chip(ui: &mut Ui, text: impl Into<String>, color: Color32) -> Response {
    chip_of(ui, None, t(text).size(12.0).w(500.0), color)
}

pub fn chip_of(ui: &mut Ui, mark: Option<Icon>, text: T, color: Color32) -> Response {
    let lead = if mark.is_some() { 17.0 } else { 0.0 };
    let g = text.clone().color(color).galley(ui, (ui.available_width() - 12.0 - lead).max(8.0));
    let (rect, r) = ui.allocate_exact_size(vec2(g.size().x + 12.0 + lead, 22.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, 6, fade(color, 0.14));
        if let Some(i) = mark {
            icon_at(ui.painter(), i, Rect::from_center_size(Pos2::new(rect.left() + 12.5, rect.center().y), Vec2::splat(13.0)), color);
        }
        draw(ui.painter(), Pos2::new(rect.left() + 6.0 + lead, rect.center().y - g.size().y / 2.0), &g, color, text.hidden);
    }
    r
}

/// A bar filled to `value` percent. It fills up when it appears and glides to a new value.
pub fn bar(ui: &mut Ui, id: Id, value: f32, color: Color32, width: f32, tall: f32) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(width, tall), Sense::hover());
    bar_at(ui, rect, id, value, color);
    r
}

pub fn bar_at(ui: &Ui, rect: Rect, id: Id, value: f32, color: Color32) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let radius = rect.height() / 2.0;
    ui.painter().rect_filled(rect, radius, c().track);
    let part = motion::glide_from(ui.ctx(), id, 0.0, value.clamp(0.0, 100.0), 0.5) / 100.0;
    if part > 0.002 {
        let fill = Rect::from_min_size(rect.min, vec2((rect.width() * part).max(rect.height()), rect.height()));
        ui.painter().rect_filled(fill, radius, color);
    }
}

fn ring(ui: &Ui, rect: Rect) {
    let p = ui.painter();
    let (r, w) = (rect.width() / 2.0 - 1.0, 2.0);
    p.circle_stroke(rect.center(), r, Stroke::new(w, c().line));
    let a = (ui.input(|i| i.time) * 7.0) as f32;
    let pts = (0..=10).map(|i| rect.center() + Vec2::angled(a + i as f32 * 0.16) * r).collect();
    p.add(Shape::line(pts, Stroke::new(w, c().accent)));
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(if motion::still() { 300 } else { 16 }));
}

pub fn spinner(ui: &mut Ui, size: f32) -> Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if ui.is_rect_visible(rect) {
        ring(ui, rect);
    }
    r
}

/// The black and white squares of the finish line.
pub fn checker(p: &Painter, rect: Rect, cell: f32) {
    let (nx, ny) = ((rect.width() / cell).ceil() as i32, (rect.height() / cell).ceil() as i32);
    let color = fade(c().text, 0.85);
    for x in 0..nx {
        for y in 0..ny {
            if (x + y) % 2 == 0 {
                let r = Rect::from_min_size(rect.min + vec2(x as f32, y as f32) * cell, Vec2::splat(cell)).intersect(rect);
                p.rect_filled(r, 0, color);
            }
        }
    }
}

// ---------------------------------------------------------------- choices

/// A row of options with one chosen: `Some(value)` when another one is clicked.
pub fn segmented<V: PartialEq + Copy>(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, value: V, options: &[(V, String, Option<Icon>)], small: bool) -> Option<V> {
    segmented_of(ui, id, value, options, small, None)
}

/// `width`: options of equal width that fill this much.
pub fn segmented_of<V: PartialEq + Copy>(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, value: V, options: &[(V, String, Option<Icon>)], small: bool, width: Option<f32>) -> Option<V> {
    let id = ui.scope_id().with(&id);
    let (tall, pad, size, isize) = if small { (24.0, 8.0, 12.0, 13.0) } else { (28.0, 12.0, 13.0, 15.0) };
    let label = |s: &str| t(s).size(size).w(500.0);
    let widths: Vec<f32> = match width {
        Some(w) => vec![(w - 6.0) / options.len() as f32; options.len()],
        None => options.iter().map(|(_, s, i)| pad * 2.0 + if s.is_empty() { 0.0 } else { label(s).width(ui) } + i.map_or(0.0, |_| isize) + if i.is_some() && !s.is_empty() { 6.0 } else { 0.0 }).collect(),
    };
    let (rect, _) = ui.allocate_exact_size(vec2(widths.iter().sum::<f32>() + 6.0, tall + 6.0), Sense::hover());
    let mut picked = None;
    let paint = ui.painter().clone();
    paint.rect(rect, 8, c().panel, Stroke::new(1.0, c().line), StrokeKind::Inside);
    let mut x = rect.left() + 3.0;
    let cells: Vec<Rect> = widths
        .iter()
        .map(|w| {
            let r = Rect::from_min_size(Pos2::new(x, rect.top() + 3.0), vec2(*w, tall));
            x += w;
            r
        })
        .collect();
    if let Some(i) = options.iter().position(|o| o.0 == value) {
        // Relative to the row, so it does not glide while the page scrolls.
        let left = motion::glide(ui.ctx(), id.with("x"), cells[i].left() - rect.left(), 0.22);
        let wide = motion::glide(ui.ctx(), id.with("w"), cells[i].width(), 0.22);
        let at = Rect::from_min_size(Pos2::new(rect.left() + left, cells[i].top()), vec2(wide, tall));
        paint.rect(at, 6, c().raised, Stroke::new(1.0, c().line), StrokeKind::Inside);
    }
    for (i, (v, s, ico)) in options.iter().enumerate() {
        let r = ui.interact(cells[i], id.with(i), Sense::click());
        let color = if *v == value || r.hovered() { c().text } else { c().muted };
        let text = label(s).color(color);
        let gap = if ico.is_some() && !s.is_empty() { 6.0 } else { 0.0 };
        let g = text.galley(ui, cells[i].width() - 8.0);
        let mut x = cells[i].center().x - (g.size().x + gap + ico.map_or(0.0, |_| isize)) / 2.0;
        if let Some(ico) = ico {
            icon_at(&paint, *ico, Rect::from_center_size(Pos2::new(x + isize / 2.0, cells[i].center().y), Vec2::splat(isize)), color);
            x += isize + gap;
        }
        paint.galley(Pos2::new(x, cells[i].center().y - g.size().y / 2.0), g, color);
        focus_ring(ui, &r, cells[i], 6);
        if r.clicked() && *v != value {
            picked = Some(*v);
        }
    }
    picked
}

/// A line of a list to choose from.
#[derive(Clone, Default)]
pub struct Opt {
    pub value: String,
    pub label: String,
    pub color: Option<Color32>,
    pub icon: Option<Icon>,
    pub hint: String,
    /// Anonymous mode hides its name.
    pub hidden: bool,
}

pub fn opt(value: impl Into<String>, label: impl Into<String>) -> Opt {
    Opt { value: value.into(), label: label.into(), ..Default::default() }
}

impl Opt {
    pub fn color(mut self, v: Color32) -> Self {
        self.color = Some(v);
        self
    }
    pub fn icon(mut self, v: Icon) -> Self {
        self.icon = Some(v);
        self
    }
    pub fn hint(mut self, v: impl Into<String>) -> Self {
        self.hint = v.into();
        self
    }
    pub fn hide(mut self, v: bool) -> Self {
        self.hidden = v;
        self
    }
}

/// A field that opens a list. `Some(value)` when a line is chosen.
pub fn select(ui: &mut Ui, width: f32, value: &str, options: &[Opt]) -> Option<String> {
    select_of(ui, width, value, options, tr("Choose…"))
}

pub fn select_of(ui: &mut Ui, width: f32, value: &str, options: &[Opt], placeholder: &str) -> Option<String> {
    let (rect, r) = ui.allocate_exact_size(vec2(width, 34.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let line = if r.has_focus() || egui::Popup::is_id_open(ui.ctx(), pop_id(&r)) {
            c().accent
        } else if r.hovered() {
            mix(c().muted, 0.5, c().line)
        } else {
            c().line
        };
        ui.painter().rect(rect, 8, c().bg, Stroke::new(1.0, line), StrokeKind::Inside);
        let mut x = rect.left() + 10.0;
        let current = options.iter().find(|o| o.value == value);
        if let Some(color) = current.and_then(|o| o.color) {
            ui.painter().circle_filled(Pos2::new(x + 4.0, rect.center().y), 4.0, color);
            x += 16.0;
        }
        if let Some(i) = current.and_then(|o| o.icon) {
            icon_at(ui.painter(), i, Rect::from_center_size(Pos2::new(x + 7.0, rect.center().y), Vec2::splat(14.0)), c().muted);
            x += 20.0;
        }
        let text = match current {
            Some(o) => t(&o.label).hide(o.hidden),
            None => t(placeholder).faint(),
        };
        text.paint(ui, Pos2::new(x, rect.center().y), Align2::LEFT_CENTER, rect.right() - 28.0 - x);
        icon_at(ui.painter(), icons::CHEVRON_DOWN, Rect::from_center_size(Pos2::new(rect.right() - 16.0, rect.center().y), Vec2::splat(14.0)), c().muted);
    }
    pick(&r, value, options)
}

fn pop_id(r: &Response) -> Id {
    egui::Popup::default_response_id(r)
}

pub fn pop_frame() -> Frame {
    Frame::new().fill(c().surface).stroke(Stroke::new(1.0, c().line)).corner_radius(12).inner_margin(4).shadow(c().shadow_pop())
}

/// Opens a list under any button. `Some(value)` when a line is chosen.
pub fn pick(r: &Response, value: &str, options: &[Opt]) -> Option<String> {
    let mut picked = None;
    egui::Popup::from_toggle_button_response(r).frame(pop_frame()).gap(6.0).layout(Layout::top_down_justified(Align::LEFT)).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let wide = options.iter().take(200).map(|o| t(&o.label).width(ui) + if o.hint.is_empty() { 0.0 } else { t(&o.hint).size(12.0).width(ui) + 12.0 }).fold(0.0, f32::max) + 66.0;
        ui.set_width(wide.clamp(r.rect.width().max(180.0), 460.0));
        let now = ui.ctx().cumulative_frame_nr();
        let first = ui.data_mut(|d| {
            let at = pop_id(r).with("shown");
            let last = d.get_temp::<u64>(at).unwrap_or(0);
            d.insert_temp(at, now);
            last + 1 < now
        });
        egui::ScrollArea::vertical().max_height(320.0).show_rows(ui, 32.0, options.len(), |ui, rows| {
            for o in &options[rows] {
                let (rect, row) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
                if row.hovered() {
                    ui.painter().rect_filled(rect, 8, c().hover);
                }
                let mut x = rect.left() + 10.0;
                let y = rect.center().y;
                if let Some(color) = o.color {
                    ui.painter().circle_filled(Pos2::new(x + 4.0, y), 4.0, color);
                    x += 16.0;
                }
                if let Some(i) = o.icon {
                    icon_at(ui.painter(), i, Rect::from_center_size(Pos2::new(x + 7.0, y), Vec2::splat(14.0)), c().muted);
                    x += 22.0;
                }
                let mut right = rect.right() - 10.0;
                if o.value == value {
                    icon_at(ui.painter(), icons::CHECK, Rect::from_center_size(Pos2::new(right - 7.0, y), Vec2::splat(14.0)), c().accent);
                    right -= 22.0;
                }
                if !o.hint.is_empty() {
                    right = t(&o.hint).size(12.0).faint().paint(ui, Pos2::new(right, y), Align2::RIGHT_CENTER, 160.0).left() - 8.0;
                }
                t(&o.label).hide(o.hidden).paint(ui, Pos2::new(x, y), Align2::LEFT_CENTER, right - x);
                if row.clicked() {
                    picked = Some(o.value.clone());
                }
            }
        });
        // A long list opens where the current line is.
        if first {
            if let Some(i) = options.iter().position(|o| o.value == value).filter(|i| *i > 8) {
                ui.scroll_to_rect(Rect::from_min_size(ui.min_rect().min + vec2(0.0, i as f32 * 32.0), vec2(1.0, 32.0)), Some(Align::Center));
            }
        }
        if picked.is_some() {
            ui.close();
        }
    });
    picked
}

/// Like `pick`, for lists that stand in every row of a table: the lines are made only while the
/// list is open.
pub fn pick_with(r: &Response, value: &str, options: impl FnOnce() -> Vec<Opt>) -> Option<String> {
    if !r.clicked() && !egui::Popup::is_id_open(&r.ctx, pop_id(r)) {
        return None;
    }
    pick(r, value, &options())
}

/// A panel of its own content under a button.
pub fn popover<R>(r: &Response, width: f32, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    egui::Popup::from_toggle_button_response(r)
        .frame(pop_frame().inner_margin(10))
        .gap(6.0)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_width(width);
            add(ui)
        })
        .map(|r| r.inner)
}

/// An on/off switch. `true` when it is clicked.
pub fn switch(ui: &mut Ui, on: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(36.0, 20.0), Sense::click());
    switch_at(ui, rect, r.id, on, c().ok);
    focus_ring(ui, &r, rect, 10);
    r.clicked()
}

pub fn switch_at(ui: &Ui, rect: Rect, id: Id, on: bool, color: Color32) {
    let k = motion::toggle(ui.ctx(), id.with("on"), on, 0.2);
    let r = rect.height() / 2.0;
    ui.painter().rect_filled(rect, r, mix(color, k, c().line));
    let x = egui::lerp(rect.left() + r..=rect.right() - r, k);
    ui.painter().circle_filled(Pos2::new(x, rect.center().y), r - 2.0, Color32::WHITE);
}

/// A box with a tick. `true` when it is clicked.
pub fn check(ui: &mut Ui, on: bool) -> bool {
    check_r(ui, on).clicked()
}

pub fn check_r(ui: &mut Ui, on: bool) -> Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
    let b = rect.shrink(1.0);
    let line = if on { c().accent } else if r.hovered() { c().muted } else { mix(c().muted, 0.4, c().line) };
    ui.painter().rect(b, 5, if on { c().accent } else { c().bg }, Stroke::new(1.5, line), StrokeKind::Inside);
    if on {
        icon_at(ui.painter(), icons::CHECK, b.shrink(1.5), c().accent_ink);
    }
    focus_ring(ui, &r, b, 5);
    r
}

/// A tick box with its text; the text answers clicks too.
pub fn check_line(ui: &mut Ui, on: bool, text: T) -> bool {
    ui.horizontal(|ui| {
        let a = check(ui, on);
        let b = ui.add(text).interact(Sense::click()).clicked();
        a || b
    })
    .inner
}

// ---------------------------------------------------------------- fields

/// A text field.
pub struct Field<'a> {
    text: &'a mut String,
    hint: String,
    width: Option<f32>,
    rows: usize,
    max: f32,
    id: Option<Id>,
    mono: bool,
    bare: bool,
    size: f32,
    weight: f32,
    password: bool,
    display: bool,
    color: Option<Color32>,
    lead: i8,
    wraps: bool,
}

pub fn field<'a>(text: &'a mut String, hint: impl Into<String>) -> Field<'a> {
    Field { text, hint: hint.into(), width: None, rows: 1, max: 400.0, id: None, mono: false, bare: false, size: 13.0, weight: 400.0, password: false, display: false, color: None, lead: 0, wraps: false }
}

impl Field<'_> {
    /// One line of text that goes on below when it is long; Enter still ends it.
    pub fn wraps(mut self) -> Self {
        self.wraps = true;
        self
    }
    /// Room for an icon before the text.
    pub fn lead(mut self, v: i8) -> Self {
        self.lead = v;
        self
    }
    pub fn width(mut self, v: f32) -> Self {
        self.width = Some(v);
        self
    }
    /// A field of several lines that grows with its text.
    pub fn rows(mut self, v: usize) -> Self {
        self.rows = v;
        self
    }
    /// The tallest a field of several lines gets before it scrolls.
    pub fn max_height(mut self, v: f32) -> Self {
        self.max = v;
        self
    }
    pub fn id(mut self, v: Id) -> Self {
        self.id = Some(v);
        self
    }
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }
    /// Only the text, without the frame.
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }
    pub fn size(mut self, v: f32) -> Self {
        self.size = v;
        self
    }
    pub fn w(mut self, v: f32) -> Self {
        self.weight = v;
        self
    }
    pub fn display(mut self) -> Self {
        self.display = true;
        self
    }
    pub fn password(mut self, v: bool) -> Self {
        self.password = v;
        self
    }
    pub fn color(mut self, v: Color32) -> Self {
        self.color = Some(v);
        self
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let p = c();
        let width = self.width.unwrap_or_else(|| ui.available_width());
        let style = T { face: if self.mono { Face::Mono } else if self.display { Face::Display } else { Face::Ui }, ..t("").size(self.size).w(self.weight).color(self.color.unwrap_or(p.text)) };
        let multi = self.rows > 1 || self.wraps;
        let mut format = style.format();
        format.line_height = multi.then_some((self.size * 1.6).round());
        let pw = self.password;
        let mut layouter = move |ui: &Ui, text: &dyn egui::TextBuffer, wrap: f32| {
            let text = if pw { "•".repeat(text.as_str().chars().count()) } else { text.as_str().to_string() };
            let mut job = LayoutJob::single_section(text, format.clone());
            job.wrap.max_width = if multi { wrap } else { f32::INFINITY };
            job.break_on_newline = multi;
            job.keep_trailing_whitespace = true;
            ui.ctx().fonts_mut(|f| f.layout_job(job))
        };
        let mut pad = if self.bare { Margin::ZERO } else { Margin::symmetric(10, if multi { 8 } else { 9 }) };
        pad.left += self.lead;
        let back = ui.painter().add(Shape::Noop);
        let id = self.id.unwrap_or_else(|| ui.next_auto_id());
        let add = |ui: &mut Ui| {
            let edit = if multi { TextEdit::multiline(self.text) } else { TextEdit::singleline(self.text) };
            let hint = egui::RichText::new(self.hint).size(self.size).color(p.faint).variation(b"wght", self.weight).family(style.font().family);
            ui.add(edit.id(id).frame(Frame::NONE.inner_margin(pad)).desired_width(width).desired_rows(self.rows).hint_text(hint).font(style.font()).layouter(&mut layouter).password(pw))
        };
        let (r, frame) = if multi {
            let out = egui::ScrollArea::vertical().id_salt(id.with("scroll")).max_height(self.max).min_scrolled_height(self.max).auto_shrink([false, true]).show(ui, |ui| {
                ui.set_max_width(width);
                add(ui)
            });
            (out.inner, out.inner_rect.with_max_y(out.inner_rect.bottom().min(out.inner_rect.top() + out.content_size.y)))
        } else {
            let r = add(ui);
            let rect = r.rect;
            (r, rect)
        };
        if !self.bare && ui.is_rect_visible(frame) {
            let line = if r.has_focus() {
                p.accent
            } else if r.hovered() {
                mix(p.muted, 0.5, p.line)
            } else {
                p.line
            };
            let mut shapes = Vec::new();
            if r.has_focus() {
                shapes.push(Shape::rect_filled(frame.expand(3.0), 11, fade(p.accent, 0.2)));
            }
            shapes.push(egui::epaint::RectShape::new(frame, 8, p.bg, Stroke::new(1.0, line), StrokeKind::Inside).into());
            ui.painter().set(back, Shape::Vec(shapes));
        }
        r
    }
}

/// A field that hands over its text when it is left or Enter is pressed. Escape puts the old text
/// back. While nobody types in it, it shows `value`.
pub fn inline(ui: &mut Ui, id: Id, value: &str, make: impl for<'a> FnOnce(&'a mut String) -> Field<'a>) -> Option<String> {
    let draft_id = id.with("draft");
    let mut text = ui.data(|d| d.get_temp::<String>(draft_id)).unwrap_or_else(|| value.to_string());
    let (multi, enter);
    let r = {
        let f = make(&mut text).id(id);
        multi = f.rows > 1;
        enter = f.wraps && ui.memory(|m| m.has_focus(id)) && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
        f.show(ui)
    };
    if r.has_focus() {
        if enter || !multi && ui.input(|i| i.key_pressed(Key::Enter)) {
            r.surrender_focus();
        }
        ui.data_mut(|d| d.insert_temp(draft_id, text.clone()));
        return None;
    }
    if r.lost_focus() {
        ui.data_mut(|d| d.remove::<String>(draft_id));
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            return None;
        }
        return (text != value).then_some(text);
    }
    ui.data_mut(|d| d.remove::<String>(draft_id));
    None
}

/// The name of a field, above it.
pub fn label(ui: &mut Ui, text: &str) {
    ui.add(t(text).size(12.0).w(500.0).muted());
}

/// A field under its name. `ui` inside is as wide as the room it has.
pub fn labeled<R>(ui: &mut Ui, text: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        label(ui, text);
        add(ui)
    })
    .inner
}

/// Asks for the keyboard once, when it is shown for the first time.
pub fn focus_once(ui: &Ui, r: &Response) {
    let id = r.id.with("focused");
    let now = ui.ctx().cumulative_frame_nr();
    let last = ui.data(|d| d.get_temp::<u64>(id));
    if last.is_none_or(|l| l + 1 < now) {
        r.request_focus();
    }
    ui.data_mut(|d| d.insert_temp(id, now));
}

// ---------------------------------------------------------------- places

/// A box with a border, as wide as the room it has.
pub fn panel<R>(ui: &mut Ui, pad: f32, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    Frame::new().fill(c().surface).stroke(Stroke::new(1.0, c().line)).corner_radius(16).inner_margin(pad).shadow(c().shadow()).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        add(ui)
    })
}

/// A box with a name and, on the right, its actions.
pub fn panel_named<R>(ui: &mut Ui, name: &str, actions: impl FnOnce(&mut Ui), add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    panel(ui, 20.0, |ui| {
        row_ends(ui, 28.0, |ui| { ui.add(t(name).w(600.0)); }, actions);
        add(ui)
    })
}

/// One line with something at its left end and something at its right end. The right side is laid
/// out first and keeps its width; the left side gets what is left.
pub fn row_ends(ui: &mut Ui, tall: f32, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), tall), Sense::hover());
    let mut r = ui.new_child(UiBuilder::new().id_salt("right").max_rect(rect).layout(Layout::right_to_left(Align::Center)));
    right(&mut r);
    let used = r.min_rect();
    let edge = if used.width() > 0.5 { used.left() - 8.0 } else { rect.right() };
    let mut l = ui.new_child(UiBuilder::new().id_salt("left").max_rect(Rect::from_min_max(rect.min, Pos2::new(edge.max(rect.left()), rect.bottom()))).layout(Layout::left_to_right(Align::Center)));
    left(&mut l);
}

/// A page: its heading with actions on the right, and its content, which scrolls.
pub fn page(ui: &mut Ui, title: &str, subtitle: &str, actions: impl FnOnce(&mut Ui), body: impl FnOnce(&mut Ui)) {
    page_head(ui, t(title), subtitle, actions);
    scroll(ui, "page", |ui| {
        Frame::new().inner_margin(Margin { left: 32, right: 32, top: 0, bottom: 32 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(16.0, 16.0);
            body(ui)
        });
    });
}

pub fn page_head(ui: &mut Ui, title: T, subtitle: &str, actions: impl FnOnce(&mut Ui)) {
    let tall = if subtitle.is_empty() { 38.0 } else { 60.0 };
    Frame::new().inner_margin(Margin { left: 32, right: 32, top: 26, bottom: 18 }).show(ui, |ui| {
        row_ends(
            ui,
            tall,
            |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add(title.size(28.0).w(600.0).display());
                    if !subtitle.is_empty() {
                        ui.add(t(subtitle).muted());
                    }
                });
            },
            |ui| {
                ui.add_space(0.0);
                // At the foot of the heading.
                actions(ui)
            },
        );
    });
}

/// A part of the window that scrolls and takes all the room left.
pub fn scroll<R>(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(ui, add).inner
}

/// Cells of equal size in as many columns as fit. Only the cells on screen are drawn: how many
/// there are in all does not matter.
pub fn grid(ui: &mut Ui, count: usize, min_width: f32, tall: f32, gap: f32, mut cell: impl FnMut(&mut Ui, usize)) {
    let width = ui.available_width();
    let cols = (((width + gap) / (min_width + gap)).floor() as usize).clamp(1, count.max(1));
    grid_of(ui, count, cols, tall, gap, &mut cell);
}

pub fn grid_of(ui: &mut Ui, count: usize, cols: usize, tall: f32, gap: f32, cell: &mut dyn FnMut(&mut Ui, usize)) {
    if count == 0 {
        return;
    }
    let width = (ui.available_width() - gap * (cols - 1) as f32) / cols as f32;
    let rows = count.div_ceil(cols);
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), rows as f32 * (tall + gap) - gap), Sense::hover());
    for row in seen(ui, area.top(), rows, tall + gap) {
        for i in row * cols..((row + 1) * cols).min(count) {
            let min = area.min + vec2((i - row * cols) as f32 * (width + gap), row as f32 * (tall + gap));
            let rect = Rect::from_min_size(min, vec2(width, tall)).round_ui();
            let mut child = ui.new_child(UiBuilder::new().id_salt(("cell", i)).max_rect(rect).layout(Layout::top_down(Align::LEFT)));
            cell(&mut child, i);
        }
    }
}

/// Lines of equal height, of which only those on screen are drawn.
pub fn rows(ui: &mut Ui, count: usize, tall: f32, mut row: impl FnMut(&mut Ui, usize, Rect)) {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), count as f32 * tall), Sense::hover());
    for i in seen(ui, area.top(), count, tall) {
        let rect = Rect::from_min_size(area.min + vec2(0.0, i as f32 * tall), vec2(area.width(), tall));
        let mut child = ui.new_child(UiBuilder::new().id_salt(("row", i)).max_rect(rect).layout(Layout::left_to_right(Align::Center)));
        row(&mut child, i, rect);
    }
}

/// Which of `count` lines of one height, the first at `top`, are on screen.
pub fn seen(ui: &Ui, top: f32, count: usize, tall: f32) -> std::ops::Range<usize> {
    let clip = ui.clip_rect();
    if !clip.is_positive() {
        return 0..0;
    }
    let from = ((clip.top() - top) / tall).floor().max(0.0) as usize;
    let to = ((clip.bottom() - top) / tall).ceil().max(0.0) as usize;
    from.min(count)..to.min(count)
}

/// Columns of equal width side by side, each as tall as it needs.
pub fn cols(ui: &mut Ui, n: usize, gap: f32, mut add: impl FnMut(&mut Ui, usize)) {
    let w = vec![1.0; n];
    cols_of(ui, &w, gap, |ui, i| add(ui, i));
}

/// Columns whose widths relate like `shares`.
pub fn cols_of(ui: &mut Ui, shares: &[f32], gap: f32, mut add: impl FnMut(&mut Ui, usize)) {
    let area = ui.available_rect_before_wrap();
    let room = area.width() - gap * (shares.len() - 1) as f32;
    let sum: f32 = shares.iter().sum();
    let (mut x, mut tall) = (area.left(), 0.0f32);
    for (i, s) in shares.iter().enumerate() {
        let w = room * s / sum;
        let rect = Rect::from_min_size(Pos2::new(x, area.top()), vec2(w, f32::INFINITY));
        let mut child = ui.new_child(UiBuilder::new().id_salt(("col", i)).max_rect(rect).layout(Layout::top_down(Align::LEFT)));
        child.set_width(w);
        add(&mut child, i);
        tall = tall.max(child.min_rect().height());
        x += w + gap;
    }
    ui.allocate_exact_size(vec2(area.width(), tall), Sense::hover());
}

/// What a page says when it has nothing to show.
pub fn empty(ui: &mut Ui, mark: Option<Icon>, title: &str, text: &str) {
    ui.add_space(48.0);
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        if let Some(i) = mark {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
            ui.painter().rect(rect, 12, c().raised, Stroke::new(1.0, c().line), StrokeKind::Inside);
            icon_at(ui.painter(), i, Rect::from_center_size(rect.center(), Vec2::splat(20.0)), c().muted);
        }
        ui.add(h(title, 16.0).center());
        if !text.is_empty() {
            ui.allocate_ui(vec2(ui.available_width().min(400.0), 0.0), |ui| ui.add(t(text).muted().wrap().center()));
        }
    });
    ui.add_space(12.0);
}

pub fn line(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(1.0, c().line_soft));
}

// ---------------------------------------------------------------- windows over the page

/// A dialog. Returns false when it is to be closed (Escape, a click beside it, its cross).
pub fn modal(ctx: &egui::Context, id: &str, title: &str, width: f32, add: impl FnOnce(&mut Ui)) -> bool {
    modal_keep(ctx, id, title, width, true, add)
}

/// `aside`: a click beside the dialog closes it.
pub fn modal_keep(ctx: &egui::Context, id: &str, title: &str, width: f32, aside: bool, add: impl FnOnce(&mut Ui)) -> bool {
    let id = Id::unique(("modal", id));
    let view = ctx.content_rect();
    let k = motion::entrance(ctx, id.with("in"), 0.2);
    let top = view.height() * 0.12;
    let area = egui::Modal::default_area(id).anchor(Align2::CENTER_TOP, vec2(0.0, top + 10.0 * (1.0 - k)));
    let frame = Frame::new().fill(c().surface).stroke(Stroke::new(1.0, c().line)).corner_radius(16).shadow(c().shadow_pop());
    let mut open = true;
    let out = egui::Modal::new(id).area(area).frame(frame).backdrop_color(c().scrim()).show(ctx, |ui| {
        ui.set_width(width.min(view.width() - 40.0));
        ui.set_max_height(view.height() - top - 20.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        if !title.is_empty() {
            Frame::new().inner_margin(Margin { left: 20, right: 14, top: 14, bottom: 0 }).show(ui, |ui| {
                row_ends(ui, 30.0, |ui| { ui.add(h(title, 16.0)); }, |ui| {
                    if icon_btn(ui, icons::X, tr("Close")).clicked() {
                        open = false;
                    }
                });
            });
        }
        egui::ScrollArea::vertical().max_height((view.height() - top - 90.0).max(200.0)).auto_shrink([false, true]).show(ui, |ui| {
            Frame::new().inner_margin(Margin { left: 20, right: 20, top: if title.is_empty() { 20 } else { 12 }, bottom: 20 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = vec2(10.0, 14.0);
                add(ui)
            });
        });
    });
    // Escape in a field or an open list answers there first.
    let escape = out.is_top_modal && !out.any_popup_open && ctx.input(|i| i.key_pressed(Key::Escape)) && !ctx.text_edit_focused();
    open && !escape && !(aside && out.backdrop_response.clicked() && out.is_top_modal)
}

/// The buttons at the foot of a dialog, from the right.
pub fn foot(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 34.0), Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        add(ui)
    });
}

/// The Space key accepts a confirmation, unless someone types.
pub fn space(ui: &Ui) -> bool {
    !ui.ctx().text_edit_focused() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Space))
}

/// "Press Space to delete", at the left end of the foot of a dialog.
pub fn space_hint(ui: &mut Ui, delete: bool) {
    let parts = if delete { super::tr::parts("Press {key} to delete") } else { super::tr::parts("Press {key} to create") };
    let words = |s: &str| t(s.trim()).size(12.0).faint();
    let wide: f32 = parts.iter().map(|p| match p { Part::Text(s) => words(s).width(ui) + 5.0, Part::Var(_) => t(tr("Space")).size(10.5).mono().width(ui) + 14.0 }).sum();
    // No room beside the buttons: the key works all the same.
    if wide > ui.available_width() {
        return;
    }
    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        for part in &parts {
            match part {
                Part::Text(s) => ui.add(words(s)),
                Part::Var(_) => kbd(ui, tr("Space")),
            };
        }
    });
}

/// A question before something is deleted. `Some(true)`: yes, `Some(false)`: no.
pub fn ask_delete(ctx: &egui::Context, id: &str, title: &str, text: &str, yes: &str) -> Option<bool> {
    let mut answer = None;
    let open = modal(ctx, id, title, 440.0, |ui| {
        ui.add(t(text).muted().wrap());
        foot(ui, |ui| {
            if btn(yes).danger().icon(icons::TRASH_2).clicked(ui) || space(ui) {
                answer = Some(true);
            }
            if btn(tr("Cancel")).clicked(ui) {
                answer = Some(false);
            }
            space_hint(ui, true);
        });
    });
    answer.or((!open).then_some(false))
}

/// The side panel. Returns false when it is to be closed. It is drawn while `k` (how far it is in,
/// 0 to 1) is above zero.
pub fn drawer(ctx: &egui::Context, k: f32, width: f32, add: impl FnOnce(&mut Ui)) -> bool {
    let view = ctx.content_rect();
    let below = Rect::from_min_max(view.min + vec2(0.0, 40.0), view.max);
    let back = egui::Area::new(Id::unique("drawer-back")).order(Order::Middle).fixed_pos(below.min).constrain(false).fade_in(false).show(ctx, |ui| {
        let (rect, r) = ui.allocate_exact_size(below.size(), Sense::click_and_drag());
        ui.painter().rect_filled(rect, 0, fade(c().scrim(), 0.6 * k));
        r
    });
    let wide = width.min(view.width() - 16.0);
    let rect = Rect::from_min_max(Pos2::new(view.right() - 8.0 - wide, view.top() + 48.0), view.max - vec2(8.0, 8.0)).translate(vec2((wide + 24.0) * (1.0 - k), 0.0));
    let area = egui::Area::new(Id::unique("drawer")).order(Order::Middle).fixed_pos(rect.min).constrain(false).fade_in(false).show(ctx, |ui| {
        ui.painter().add(c().shadow_pop().as_shape(rect, CornerRadius::same(16)));
        ui.painter().rect(rect, 16, c().surface, Stroke::new(1.0, c().line), StrokeKind::Inside);
        let mut inner = ui.new_child(UiBuilder::new().max_rect(rect.shrink(1.0)).layout(Layout::top_down(Align::LEFT)));
        inner.set_clip_rect(rect.shrink(1.0));
        add(&mut inner);
        ui.allocate_rect(rect, Sense::hover());
    });
    // The panel stays over its backdrop.
    ctx.set_sublayer(back.response.layer_id, area.response.layer_id);
    !back.inner.clicked()
}

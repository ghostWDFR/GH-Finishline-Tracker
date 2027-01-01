//! A task as a card of the board.
//!
//! A card is planned first (what stands where, how tall it is) and then drawn. The board plans
//! only the cards on screen; of the others it keeps the height.

use super::super::super::icons;
use super::super::super::kit::*;
use super::super::super::meta;
use super::super::super::store::{Rec, Store};
use super::super::super::theme::{c, fade, mix};
use super::super::super::tr::{plural_of, tr, trf};
use egui::{pos2, vec2, Color32, CornerRadius, Galley, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::sync::Arc;

/// What the card says about itself beside the task.
#[derive(Clone, Default)]
pub struct About {
    pub project: Option<String>,
    /// Titles of the open tasks this one waits for.
    pub waits: Vec<String>,
}

enum Mark {
    Claim(String, Arc<Galley>),
    Repeat(&'static str),
    Waits(Arc<Galley>),
    Text(Arc<Galley>),
    Tag(Arc<Galley>),
    Due(Arc<Galley>),
}

pub struct Plan {
    title: Arc<Galley>,
    icon: Option<icons::Icon>,
    marks: Vec<(Mark, Rect)>,
    pub tall: f32,
}

const PAD: Vec2 = vec2(12.0, 10.0);
const LINE: f32 = 18.0;

pub fn plan(ui: &Ui, t: &Rec, about: &About, width: f32) -> Plan {
    let p = c();
    let room = width - PAD.x * 2.0;
    let done = meta::text(t, "status") == "done";
    let icon = icons::task(meta::text(t, "icon"));
    let style = super::super::super::kit::t(t.title()).strike(done).color(if done { p.muted } else { p.text }).wrap().line(18.0);
    let mut job = style.job(room);
    if icon.is_some() {
        job.sections[0].leading_space = 21.0;
    }
    // A long word is cut rather than drawn over the edge.
    job.wrap.break_anywhere = false;
    let title = ui.ctx().fonts_mut(|f| f.layout_job(job));

    let mut marks = Vec::new();
    let small = |s: String, color: Color32| super::super::super::kit::t(s).size(12.0).color(color);
    if let Some((by, until)) = meta::claim_of(t) {
        let text = trf("{agent} until {time}", &[("agent", &by), ("time", &until)]);
        let g = small(text.clone(), p.accent).size(11.0).galley(ui, room - 40.0);
        let w = g.size().x + 42.0;
        marks.push((Mark::Claim(text, g), w));
    }
    if let Some(r) = meta::repeat_label(meta::text(t, "repeat")) {
        marks.push((Mark::Repeat(r), 12.0));
    }
    if !about.waits.is_empty() {
        let g = small(plural_of(about.waits.len(), "open dependency", "open dependencies"), p.faint).galley(ui, room - 16.0);
        let w = g.size().x + 15.0;
        marks.push((Mark::Waits(g), w));
    }
    if let Some(x) = &about.project {
        let g = small(x.clone(), p.muted).galley(ui, 140.0f32.min(room));
        let w = g.size().x;
        marks.push((Mark::Text(g), w));
    }
    for x in meta::list(t, "tags").into_iter().take(3) {
        let g = small(format!("#{x}"), p.muted).size(11.0).galley(ui, room - 12.0);
        let w = g.size().x + 12.0;
        marks.push((Mark::Tag(g), w));
    }
    let due = meta::text(t, "due");
    if !due.is_empty() {
        let late = meta::is_overdue(t);
        let style = |words: String| small(words, if late { p.p1 } else { p.faint }).w(if late { 500.0 } else { 400.0 });
        // "in 5 days · 07.01.2027", or only the words in a narrow card.
        let full = style(meta::rel_day(due));
        let full = if full.width(ui) > room { style(meta::rel_words(due)) } else { full };
        let g = full.galley(ui, room);
        let w = g.size().x;
        marks.push((Mark::Due(g), w));
    }

    let top = PAD.y + title.size().y + 8.0;
    let (mut x, mut y) = (0.0, top);
    let marks: Vec<(Mark, Rect)> = marks
        .into_iter()
        .map(|(m, w)| {
            if x > 0.0 && x + w > room + 0.5 {
                x = 0.0;
                y += LINE + 5.0;
            }
            // The due date stands at the right end of its line.
            let left = if matches!(m, Mark::Due(_)) { room - w } else { x };
            x = left + w + 6.0;
            (m, Rect::from_min_size(pos2(PAD.x + left, y), vec2(w, LINE)))
        })
        .collect();
    let tall = if marks.is_empty() { top + PAD.y - 8.0 } else { y + LINE + PAD.y };
    Plan { title, icon, marks, tall: tall.round() }
}

/// How a card looks at the moment.
#[derive(Clone, Copy, Default)]
pub struct Look {
    /// 0 on the board, 1 in the hand.
    pub lift: f32,
    pub hovered: bool,
    /// How strong the outline of "this was just changed" is, 0 to 1.
    pub flash: f32,
    /// The card answers the pointer.
    pub live: bool,
}

/// Draws a card. Returns true when the claim of an agent is to be released.
pub fn draw_card(ui: &mut Ui, s: &Store, t: &Rec, about: &About, plan: &Plan, rect: Rect, look: Look) -> bool {
    let p = c();
    let hidden = s.hidden(t.project.as_deref());
    let selected = s.editing.as_deref() == Some(t.id.as_str());
    let paint = meta::card_paint(t);
    let (mut fill, mut line) = paint.unwrap_or((p.surface, if look.hovered { p.faint } else { p.line }));
    if paint.is_some() && look.hovered {
        fill = mix(Color32::WHITE, 0.06, fill);
    }
    if selected || look.lift > 0.0 {
        line = mix(p.accent, if selected { 1.0 } else { look.lift }, line);
    }
    if !about.waits.is_empty() && look.lift == 0.0 && !look.hovered {
        ui.multiply_opacity(0.6);
    }
    let radius = CornerRadius::same(12);
    let painter = ui.painter().clone();
    if look.lift > 0.0 {
        let mut shadow = p.shadow_pop();
        shadow.color = fade(shadow.color, look.lift);
        painter.add(shadow.as_shape(rect, radius));
    } else {
        // A shadow drawn as one darker line under the card: a soft one for hundreds of cards
        // would cost more than the cards themselves.
        painter.rect_filled(rect.translate(vec2(0.0, 1.0)), radius, Color32::from_black_alpha(if p.dark { 50 } else { 16 }));
    }
    painter.rect(rect, radius, fill, Stroke::new(1.0, line), StrokeKind::Inside);
    if look.flash > 0.0 {
        painter.rect_stroke(rect, radius, Stroke::new(2.0, fade(p.accent, look.flash)), StrokeKind::Outside);
    }
    let prio = meta::or(meta::text(t, "priority"), "medium");
    painter.rect_filled(Rect::from_min_max(rect.min + vec2(0.0, 12.0), pos2(rect.left() + 3.0, rect.bottom() - 12.0)), CornerRadius { nw: 0, sw: 0, ne: 2, se: 2 }, meta::priority_color(prio));

    let at = rect.min + PAD;
    if let Some(i) = plan.icon {
        icon_at(&painter, i, Rect::from_min_size(at + vec2(0.0, 1.0), Vec2::splat(15.0)), p.muted);
    }
    draw(&painter, at, &plan.title, p.text, hidden);

    let mut release = false;
    for (i, (mark, place)) in plan.marks.iter().enumerate() {
        let r = place.translate(rect.min.to_vec2());
        let text = |g: &Arc<Galley>, x: f32, hide: bool| draw(&painter, pos2(r.left() + x, r.center().y - g.size().y / 2.0), g, p.text, hide);
        let mut tip: Option<String> = None;
        match mark {
            Mark::Claim(words, g) => {
                painter.rect_filled(r, 6, fade(p.accent, 0.14));
                icon_at(&painter, icons::BOT, Rect::from_center_size(pos2(r.left() + 11.5, r.center().y), Vec2::splat(11.0)), p.accent);
                text(g, 20.0, hidden);
                let x = Rect::from_center_size(pos2(r.right() - 10.0, r.center().y), Vec2::splat(16.0));
                if look.live {
                    let b = ui.interact(x, Id::unique(("release", &t.id)), Sense::click());
                    if b.hovered() {
                        painter.rect_filled(x, 4, fade(p.accent, 0.25));
                    }
                    release |= b.tip(tr("Release the task: other agents can take it")).clicked();
                }
                icon_at(&painter, icons::X, x.shrink(3.0), p.accent);
                tip = Some(words.clone());
            }
            Mark::Repeat(words) => {
                icon_at(&painter, icons::REPEAT_2, Rect::from_center_size(r.center(), Vec2::splat(12.0)), p.faint);
                tip = Some(words.to_string());
            }
            Mark::Waits(g) => {
                icon_at(&painter, icons::HOURGLASS, Rect::from_center_size(pos2(r.left() + 5.5, r.center().y), Vec2::splat(11.0)), p.faint);
                text(g, 15.0, hidden);
                tip = Some(trf("Waits for:\n{tasks}", &[("tasks", &about.waits.join("\n"))]));
            }
            Mark::Text(g) | Mark::Due(g) => text(g, 0.0, hidden),
            Mark::Tag(g) => {
                painter.rect_filled(r.shrink2(vec2(0.0, 0.5)), 4, p.raised);
                text(g, 6.0, hidden);
            }
        }
        if let (Some(words), true, false) = (tip, look.live, hidden) {
            ui.interact(r, Id::unique(("mark", &t.id, i)), Sense::hover()).tip(words);
        }
    }
    release
}

pub struct Folder<'a> {
    pub group: &'a Rec,
    pub count: usize,
    pub open: bool,
    /// A card is held over it.
    pub target: bool,
    pub hidden: bool,
}

#[derive(Default)]
pub struct FolderClicks {
    pub toggle: bool,
    pub add: bool,
    pub edit: bool,
    pub drag: bool,
}

/// The row of a folder: a click opens or closes it.
pub fn draw_folder(ui: &mut Ui, f: &Folder, rect: Rect, id: Id, live: bool) -> FolderClicks {
    let p = c();
    let mut out = FolderClicks::default();
    let r = ui.interact(rect, id, if live { Sense::click_and_drag() } else { Sense::hover() });
    let over = live && ui.rect_contains_pointer(rect);
    let fill = if f.target { mix(p.accent, 0.12, p.raised) } else { p.raised };
    let line = if f.target || r.has_focus() { p.accent } else if over { p.faint } else { p.line };
    ui.painter().rect(rect, 12, fill, Stroke::new(1.0, line), StrokeKind::Inside);
    let color = meta::task_color(meta::text(f.group, "color")).unwrap_or(p.muted);
    let size = if f.target { 19.0 } else { 16.0 };
    let icon = if f.open || f.target { icons::FOLDER_OPENED } else { icons::FOLDER_CLOSED };
    icon_at(ui.painter(), icon, Rect::from_center_size(rect.left_center() + vec2(18.0, 0.0), Vec2::splat(size)), color);
    let count = t(f.count.to_string()).size(12.0).faint();
    let mut right = count.width(ui) + 10.0;
    if !over {
        count.paint(ui, rect.right_center() - vec2(10.0, 0.0), egui::Align2::RIGHT_CENTER, 60.0);
    } else {
        // The actions stand at the end of the row, in the place of the count.
        let b = |k: f32| Rect::from_center_size(rect.right_center() - vec2(k, 0.0), Vec2::splat(24.0));
        out.edit = icon_btn_at(ui, b(18.0), id.with("edit"), icons::PENCIL, 12.0, tr("Edit group")).clicked();
        out.add = icon_btn_at(ui, b(43.0), id.with("add"), icons::PLUS, 13.0, tr("Add a task to this group")).clicked();
        right = 60.0;
    }
    t(f.group.title()).w(500.0).hide(f.hidden).paint(ui, rect.left_center() + vec2(34.0, 0.0), egui::Align2::LEFT_CENTER, rect.width() - 34.0 - right - 6.0);
    out.toggle = r.clicked();
    out.drag = r.drag_started_by(egui::PointerButton::Primary);
    out
}

/// Where `a` is on its way to `b`.
pub fn between(a: Pos2, b: Pos2, k: f32) -> Pos2 {
    a + (b - a) * k
}

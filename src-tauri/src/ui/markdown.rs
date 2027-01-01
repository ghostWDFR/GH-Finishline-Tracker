//! Markdown on screen. No raw HTML; links open in the browser of the system.
//!
//! A text is read once and kept. Its parts that are not on screen are not laid out: their height
//! is remembered, so a long document scrolls like a short one.

use super::icons;
use super::kit::{coords, icon_at};
use super::theme::{c, fade};
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{vec2, CursorIcon, FontFamily, FontId, Frame, Id, Margin, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::sync::Arc;

#[derive(Clone, Default, Debug, PartialEq)]
struct Span {
    text: String,
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
    link: Option<Arc<str>>,
}
type Line = Vec<Span>;

#[derive(Debug, PartialEq)]
enum Block {
    Heading(u8, Line),
    Text(Line),
    Code(String),
    Quote(Vec<Block>),
    List(Option<u64>, Vec<Item>),
    Table(Vec<Line>, Vec<Vec<Line>>),
    Rule,
}

#[derive(Debug, PartialEq, Default)]
struct Item {
    done: Option<bool>,
    blocks: Vec<Block>,
}

fn read(text: &str) -> Vec<Block> {
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut r = Reader { events: Parser::new_ext(text, options).collect::<Vec<_>>().into_iter().peekable() };
    let mut out = Vec::new();
    while r.events.peek().is_some() {
        r.blocks(&mut out);
    }
    out
}

struct Reader<'a> {
    events: std::iter::Peekable<std::vec::IntoIter<Event<'a>>>,
}

impl Reader<'_> {
    /// Blocks up to the end of the one that holds them (which is taken too).
    fn blocks(&mut self, out: &mut Vec<Block>) {
        // Text directly inside a tight list item has no paragraph of its own.
        let mut loose: Line = Vec::new();
        let mut style = Span::default();
        while let Some(e) = self.events.next() {
            let block = match e {
                Event::Start(Tag::Paragraph) => Block::Text(self.line()),
                Event::Start(Tag::Heading { level, .. }) => Block::Heading(
                    match level {
                        HeadingLevel::H1 => 1,
                        HeadingLevel::H2 => 2,
                        _ => 3,
                    },
                    self.line(),
                ),
                Event::Start(Tag::CodeBlock(_)) => {
                    let mut code = String::new();
                    for e in self.events.by_ref() {
                        match e {
                            Event::Text(s) => code.push_str(&s),
                            Event::End(TagEnd::CodeBlock) => break,
                            _ => {}
                        }
                    }
                    Block::Code(code.trim_end_matches('\n').to_string())
                }
                Event::Start(Tag::BlockQuote(_)) => {
                    let mut inner = Vec::new();
                    self.blocks(&mut inner);
                    Block::Quote(inner)
                }
                Event::Start(Tag::List(start)) => {
                    let mut items = Vec::new();
                    while let Some(e) = self.events.next() {
                        match e {
                            Event::Start(Tag::Item) => {
                                let mut item = Item::default();
                                if let Some(Event::TaskListMarker(on)) = self.events.peek() {
                                    item.done = Some(*on);
                                    self.events.next();
                                }
                                self.blocks(&mut item.blocks);
                                items.push(item);
                            }
                            Event::End(TagEnd::List(_)) => break,
                            _ => {}
                        }
                    }
                    Block::List(start, items)
                }
                Event::Start(Tag::Table(_)) => {
                    let (mut head, mut rows) = (Vec::new(), Vec::new());
                    let mut row = Vec::new();
                    while let Some(e) = self.events.next() {
                        match e {
                            Event::Start(Tag::TableCell) => row.push(self.line()),
                            Event::End(TagEnd::TableHead) => head = std::mem::take(&mut row),
                            Event::End(TagEnd::TableRow) => rows.push(std::mem::take(&mut row)),
                            Event::End(TagEnd::Table) => break,
                            _ => {}
                        }
                    }
                    Block::Table(head, rows)
                }
                Event::Rule => Block::Rule,
                // A task mark can come inside the first paragraph of a loose item.
                Event::Start(Tag::HtmlBlock) => {
                    for e in self.events.by_ref() {
                        if matches!(e, Event::End(TagEnd::HtmlBlock)) {
                            break;
                        }
                    }
                    continue;
                }
                Event::End(end) if !inline_end(&end) => break,
                other => {
                    inline(other, &mut style, &mut loose);
                    continue;
                }
            };
            if !loose.is_empty() {
                out.push(Block::Text(std::mem::take(&mut loose)));
            }
            out.push(block);
        }
        if !loose.is_empty() {
            out.push(Block::Text(loose));
        }
    }

    /// Text up to the end of the block it stands in.
    fn line(&mut self) -> Line {
        let (mut out, mut style) = (Vec::new(), Span::default());
        for e in self.events.by_ref() {
            match e {
                Event::End(end) if !inline_end(&end) => break,
                e => inline(e, &mut style, &mut out),
            }
        }
        out
    }
}

fn inline_end(e: &TagEnd) -> bool {
    matches!(e, TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link | TagEnd::Image)
}

fn inline(e: Event, style: &mut Span, out: &mut Line) {
    let mut push = |text: &str, code: bool, style: &Span| out.push(Span { text: text.to_string(), code, ..style.clone() });
    match e {
        Event::Text(s) => push(&s, false, style),
        Event::Code(s) => push(&s, true, style),
        Event::SoftBreak => push(" ", false, style),
        Event::HardBreak => push("\n", false, style),
        Event::TaskListMarker(on) => push(if on { "☑ " } else { "☐ " }, false, style),
        Event::Start(Tag::Strong) => style.bold = true,
        Event::Start(Tag::Emphasis) => style.italic = true,
        Event::Start(Tag::Strikethrough) => style.strike = true,
        Event::Start(Tag::Link { dest_url, .. }) => style.link = Some(dest_url.to_string().into()),
        Event::End(TagEnd::Strong) => style.bold = false,
        Event::End(TagEnd::Emphasis) => style.italic = false,
        Event::End(TagEnd::Strikethrough) => style.strike = false,
        Event::End(TagEnd::Link) => style.link = None,
        _ => {}
    }
}

/// A text that was read, and the heights of its parts at one width.
struct Doc {
    blocks: Vec<Block>,
    width: f32,
    heights: Vec<f32>,
}

/// Draws a text, at most 76 letters wide, like a page of a book.
pub fn show(ui: &mut Ui, text: &str) {
    let key = Id::unique(("markdown", egui::util::hash(text)));
    let doc = ui.data(|d| d.get_temp::<Arc<egui::mutex::Mutex<Doc>>>(key)).unwrap_or_else(|| {
        let clean = without_comments(text);
        let doc = Arc::new(egui::mutex::Mutex::new(Doc { blocks: read(&clean), width: 0.0, heights: Vec::new() }));
        ui.data_mut(|d| {
            // Only the last few texts are kept: each edit of a body is a new text.
            let list = d.get_temp_mut_or_default::<Vec<Id>>(Id::unique("markdown-list"));
            list.push(key);
            let old = (list.len() > 12).then(|| list.remove(0));
            if let Some(old) = old {
                d.remove::<Arc<egui::mutex::Mutex<Doc>>>(old);
            }
            d.insert_temp(key, doc.clone());
        });
        doc
    });
    let mut doc = doc.lock();
    let width = ui.available_width().min(680.0);
    if doc.width != width {
        doc.width = width;
        doc.heights.clear();
    }
    let doc = &mut *doc;
    ui.scope(|ui| {
        ui.set_max_width(width);
        ui.spacing_mut().item_spacing.y = 0.0;
        for (i, b) in doc.blocks.iter().enumerate() {
            if let Some(tall) = doc.heights.get(i).copied() {
                let rect = Rect::from_min_size(ui.cursor().min, vec2(width, tall));
                if !ui.is_rect_visible(rect) {
                    ui.allocate_exact_size(rect.size(), Sense::hover());
                    continue;
                }
            }
            let top = ui.cursor().top();
            ui.push_id(i, |ui| {
                ui.set_width(width);
                block(ui, b, i == 0, 14.0);
            });
            let tall = ui.cursor().top() - top;
            if i < doc.heights.len() {
                doc.heights[i] = tall;
            } else {
                doc.heights.push(tall);
            }
        }
    });
}

fn without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(a) = rest.find("<!--") {
        let Some(b) = rest[a..].find("-->") else { break };
        out.push_str(&rest[..a]);
        rest = &rest[a + b + 3..];
    }
    out.push_str(rest);
    out
}

fn blocks(ui: &mut Ui, list: &[Block], size: f32) {
    for (i, b) in list.iter().enumerate() {
        ui.push_id(i, |ui| block(ui, b, i == 0, size));
    }
}

fn block(ui: &mut Ui, b: &Block, first: bool, size: f32) {
    let p = c();
    match b {
        Block::Heading(level, line) => {
            let size = [24.0, 18.0, 15.0][(*level as usize - 1).min(2)];
            if !first {
                ui.add_space(size * 1.3);
            }
            words(ui, line, size, 600.0, true);
            ui.add_space(size * 0.5);
        }
        Block::Text(line) => {
            words(ui, line, size, 400.0, false);
            ui.add_space(10.0);
        }
        Block::Code(code) => {
            Frame::new().fill(p.bg).stroke(Stroke::new(1.0, p.line)).corner_radius(10).inner_margin(Margin::symmetric(14, 12)).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                egui::ScrollArea::horizontal().auto_shrink([false, true]).show(ui, |ui| {
                    ui.add(super::kit::t(code).mono().size(12.5).rows(usize::MAX - 1).line(20.0).select());
                });
            });
            ui.add_space(10.0);
        }
        Block::Quote(inner) => {
            let out = Frame::new().inner_margin(Margin { left: 16, right: 0, top: 2, bottom: 2 }).show(ui, |ui| {
                ui.visuals_mut().override_text_color = Some(p.muted);
                blocks(ui, inner, size);
            });
            let r = out.response.rect;
            ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(3.0, r.height() - 8.0)), 1, p.accent);
            ui.add_space(6.0);
        }
        Block::List(start, items) => {
            for (i, item) in items.iter().enumerate() {
                let top = ui.cursor().min;
                Frame::new().inner_margin(Margin { left: 22, ..Default::default() }).show(ui, |ui| ui.push_id(i, |ui| blocks(ui, &item.blocks, size)));
                // A tight list: the space after a paragraph is taken back.
                ui.add_space(-6.0);
                let y = top.y + size * 0.82;
                match (item.done, start) {
                    (Some(on), _) => {
                        let b = Rect::from_center_size(Pos2::new(top.x + 8.0, y), Vec2::splat(14.0));
                        ui.painter().rect(b, 4, if on { p.accent } else { p.bg }, Stroke::new(1.3, if on { p.accent } else { p.faint }), egui::StrokeKind::Inside);
                        if on {
                            icon_at(ui.painter(), icons::CHECK, b.shrink(1.5), p.accent_ink);
                        }
                    }
                    (None, Some(n)) => {
                        super::kit::t(format!("{}.", n + i as u64)).size(size).muted().paint(ui, Pos2::new(top.x + 16.0, y), egui::Align2::RIGHT_CENTER, 40.0);
                    }
                    (None, None) => {
                        ui.painter().circle_filled(Pos2::new(top.x + 9.0, y), 2.3, p.muted);
                    }
                }
            }
            ui.add_space(12.0);
        }
        Block::Table(head, rows) => {
            egui::ScrollArea::horizontal().auto_shrink([false, true]).show(ui, |ui| table(ui, head, rows));
            ui.add_space(12.0);
        }
        Block::Rule => {
            ui.add_space(12.0);
            super::kit::line(ui);
            ui.add_space(18.0);
        }
    }
}

fn table(ui: &mut Ui, head: &[Line], rows: &[Vec<Line>]) {
    let p = c();
    let n = head.len().max(1);
    let all: Vec<&[Line]> = std::iter::once(head).chain(rows.iter().map(Vec::as_slice)).collect();
    // Natural widths, pressed into the room there is but never below a few words.
    let mut wide = vec![40.0f32; n];
    for row in &all {
        for (i, cell) in row.iter().enumerate().take(n) {
            wide[i] = wide[i].max(layout(ui, cell, 13.0, 400.0, false, f32::INFINITY).0.size().x + 20.0);
        }
    }
    let room = ui.clip_rect().width().min(ui.available_width());
    let sum: f32 = wide.iter().sum();
    if sum > room {
        let fair = room / n as f32;
        let spare: f32 = wide.iter().map(|w| (fair - w).max(0.0)).sum();
        let over: f32 = wide.iter().map(|w| (w - fair).max(0.0)).sum();
        for w in &mut wide {
            if *w > fair {
                *w = (fair + (*w - fair) / over * spare).max(120.0f32.min(*w));
            }
        }
    }
    let origin = ui.cursor().min;
    let mut y = origin.y;
    let total: f32 = wide.iter().sum();
    for (ri, row) in all.iter().enumerate() {
        let cells: Vec<_> = row.iter().take(n).enumerate().map(|(i, cell)| layout(ui, cell, 13.0, if ri == 0 { 600.0 } else { 400.0 }, false, wide[i] - 18.0)).collect();
        let tall = cells.iter().map(|c| c.0.size().y).fold(18.0, f32::max) + 11.0;
        let line = Rect::from_min_size(Pos2::new(origin.x, y), vec2(total, tall));
        if ri == 0 {
            ui.painter().rect_filled(line, 0, p.raised);
        }
        let mut x = origin.x;
        for (i, w) in wide.iter().enumerate() {
            let cell = Rect::from_min_size(Pos2::new(x, y), vec2(*w, tall));
            ui.painter().rect_stroke(cell, 0, Stroke::new(1.0, p.line), egui::StrokeKind::Middle);
            if let Some((g, links)) = cells.get(i) {
                let at = Rect::from_min_size(cell.min + vec2(9.0, 5.5), g.size());
                let r = ui.interact(at, ui.scope_id().with((ri, i)), Sense::click_and_drag());
                text_at(ui, &r, at.min, g, links);
            }
            x += w;
        }
        y += tall;
    }
    ui.allocate_exact_size(vec2(total, y - origin.y), Sense::hover());
}

type Links = Vec<(std::ops::Range<usize>, Arc<str>)>;

/// Lays a line out; the second part says which letters are links.
fn layout(ui: &Ui, line: &Line, size: f32, weight: f32, display: bool, width: f32) -> (Arc<egui::Galley>, Links) {
    let p = c();
    let base = ui.visuals().override_text_color.unwrap_or(p.text);
    let mut job = LayoutJob { wrap: TextWrapping { max_width: width, ..Default::default() }, ..Default::default() };
    let (mut links, mut at) = (Vec::new(), 0);
    for s in line {
        let n = s.text.chars().count();
        if let Some(l) = &s.link {
            links.push((at..at + n, l.clone()));
        }
        at += n;
        let color = if s.link.is_some() { p.p3 } else { base };
        let line = Stroke::new(1.0, color);
        job.append(
            &s.text,
            0.0,
            TextFormat {
                font_id: FontId::new(if s.code { size * 0.9 } else { size }, if s.code { FontFamily::Monospace } else if display { FontFamily::Name(super::kit::DISPLAY.into()) } else { FontFamily::Proportional }),
                color,
                coords: coords(if s.bold { 650.0 } else { weight }),
                italics: s.italic,
                strikethrough: if s.strike { line } else { Stroke::NONE },
                underline: if s.link.is_some() { Stroke::new(1.0, fade(color, 0.6)) } else { Stroke::NONE },
                background: if s.code { p.raised } else { egui::Color32::TRANSPARENT },
                line_height: Some((size * if display { 1.3 } else { 1.65 }).round()),
                valign: egui::Align::Center,
                ..Default::default()
            },
        );
    }
    (ui.ctx().fonts_mut(|f| f.layout_job(job)), links)
}

fn words(ui: &mut Ui, line: &Line, size: f32, weight: f32, display: bool) {
    let (g, links) = layout(ui, line, size, weight, display, ui.available_width());
    let (rect, r) = ui.allocate_exact_size(g.size(), Sense::click_and_drag());
    text_at(ui, &r, rect.min, &g, &links);
}

fn text_at(ui: &Ui, r: &egui::Response, pos: Pos2, g: &Arc<egui::Galley>, links: &Links) {
    if !ui.is_rect_visible(r.rect) {
        return;
    }
    egui::text_selection::LabelSelectionState::label_text_selection(ui, r, pos, g.clone(), c().text, Stroke::NONE);
    let Some(p) = r.hover_pos() else { return };
    let i = g.cursor_from_pos(p - pos).index.0;
    match links.iter().find(|(range, _)| range.contains(&i)) {
        Some((_, url)) => {
            ui.set_cursor_icon(CursorIcon::PointingHand);
            if r.clicked() && (url.starts_with("https://") || url.starts_with("http://")) {
                ui.open_url(egui::OpenUrl::new_tab(&**url));
            }
        }
        None => ui.set_cursor_icon(CursorIcon::Text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_read_into_blocks() {
        let b = read("# Title\n\nSome **bold** [link](https://a.b) `code`\n\n- [x] done\n- [ ] open\n  - inner\n\n1. one\n\n```rs\nlet a;\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n> quote\n\n---\n");
        assert!(matches!(&b[0], Block::Heading(1, l) if l[0].text == "Title"));
        let Block::Text(l) = &b[1] else { panic!("{:?}", b[1]) };
        assert!(l.iter().any(|s| s.bold && s.text == "bold"));
        assert!(l.iter().any(|s| s.link.as_deref() == Some("https://a.b")));
        let Block::List(None, items) = &b[2] else { panic!("{:?}", b[2]) };
        assert_eq!((items[0].done, items[1].done), (Some(true), Some(false)));
        assert!(matches!(&items[1].blocks[1], Block::List(None, inner) if inner.len() == 1));
        assert!(matches!(&b[3], Block::List(Some(1), _)));
        assert_eq!(b[4], Block::Code("let a;".into()));
        assert!(matches!(&b[5], Block::Table(h, r) if h.len() == 2 && r.len() == 1));
        assert!(matches!(&b[6], Block::Quote(_)));
        assert_eq!(b[7], Block::Rule);
    }

    #[test]
    fn comments_are_not_shown() {
        assert_eq!(without_comments("a <!-- b\nc --> d <!-- e"), "a  d <!-- e");
    }
}

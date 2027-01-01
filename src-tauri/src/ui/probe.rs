//! Drives the window from a script, to test it without hands (`cargo build --features probe`).
//! Not part of the published program.
//!
//! `FINISHLINE_PROBE=<file>` names the script, one step a line:
//! `wait <ms>`, `move x y`, `click x y`, `right x y`, `drag x y x2 y2 [ms]`, `scroll x y dy`,
//! `key ctrl+k`, `text …`, `size w h`, `shot <file.png>`, `perf <name> <ms> [dy]`, `say …`,
//! `quick` (the quick entry line), `quit`.

use egui::{pos2, vec2, Context, Event, Key, Modifiers, PointerButton, Pos2, RawInput, ViewportCommand};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub struct Probe {
    steps: VecDeque<String>,
    until: Instant,
    /// Events of the coming frames, one list a frame.
    frames: VecDeque<Vec<Event>>,
    shot: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    perf: Option<Perf>,
    last: Instant,
    pub drawn: u64,
    /// A frame asked for before egui begins one is lost, so it is asked for while drawing.
    again: Option<Duration>,
    /// The script asks for the quick entry line.
    pub quick: bool,
}

struct Perf {
    name: String,
    end: Instant,
    dy: f32,
    gaps: Vec<f32>,
    work: Vec<f32>,
}

impl Probe {
    pub fn start() -> Option<Self> {
        let file = std::env::var_os("FINISHLINE_PROBE")?;
        let text = std::fs::read_to_string(file).ok()?;
        let steps = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(str::to_string).collect();
        Some(Self { steps, until: Instant::now(), frames: VecDeque::new(), shot: None, perf: None, last: Instant::now(), drawn: 0, again: None, quick: false })
    }

    pub fn input(&mut self, ctx: &Context, input: &mut RawInput) {
        let now = Instant::now();
        let gap = (now - self.last).as_secs_f32() * 1000.0;
        self.last = now;
        self.drawn += 1;
        input.focused = true;
        // The real pointer must not take part.
        input.events.retain(|e| !matches!(e, Event::PointerMoved(_) | Event::PointerGone | Event::PointerButton { .. } | Event::MouseMoved(_)) && !matches!(e, Event::WindowFocused(false)));
        if self.shot.as_ref().is_some_and(|s| s.load(std::sync::atomic::Ordering::Relaxed)) {
            self.shot = None;
        }
        if let Some(p) = &mut self.perf {
            p.gaps.push(gap);
            if now >= p.end {
                let p = self.perf.take().unwrap();
                report(&p);
            } else {
                if p.dy != 0.0 {
                    input.events.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, p.dy), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE });
                }
                self.again = Some(Duration::ZERO);
            }
            return;
        }
        if let Some(list) = self.frames.pop_front() {
            input.events.extend(list);
            self.again = Some(Duration::ZERO);
            return;
        }
        if self.shot.is_some() || now < self.until {
            self.again = Some(if self.shot.is_some() { Duration::from_millis(15) } else { self.until - now });
            return;
        }
        let Some(step) = self.steps.pop_front() else { return };
        self.again = Some(Duration::ZERO);
        let (name, rest) = step.split_once(' ').unwrap_or((&step, ""));
        let n: Vec<f32> = rest.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        let press = |at: Pos2, button, pressed| Event::PointerButton { pos: at, button, pressed, modifiers: Modifiers::NONE };
        match name {
            "wait" => self.until = now + Duration::from_millis(n[0] as u64),
            "say" => println!("{rest}"),
            "move" => self.frames.push_back(vec![Event::PointerMoved(pos2(n[0], n[1]))]),
            "click" | "right" => {
                let (at, b) = (pos2(n[0], n[1]), if name == "click" { PointerButton::Primary } else { PointerButton::Secondary });
                self.frames.extend([vec![Event::PointerMoved(at)], vec![], vec![press(at, b, true)], vec![press(at, b, false)], vec![]]);
            }
            "drag" => {
                let (a, b) = (pos2(n[0], n[1]), pos2(n[2], n[3]));
                let steps = (n.get(4).copied().unwrap_or(400.0) / 16.0) as usize;
                self.frames.extend([vec![Event::PointerMoved(a)], vec![press(a, PointerButton::Primary, true)]]);
                self.frames.extend((1..=steps).map(|i| vec![Event::PointerMoved(a + (b - a) * (i as f32 / steps as f32))]));
                if n.len() < 6 {
                    self.frames.extend([vec![], vec![press(b, PointerButton::Primary, false)], vec![]]);
                }
            }
            "release" => self.frames.push_back(vec![press(pos2(n[0], n[1]), PointerButton::Primary, false)]),
            "scroll" => self.frames.extend([vec![Event::PointerMoved(pos2(n[0], n[1]))], vec![Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, n[2]), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE }]]),
            "key" => {
                let mut m = Modifiers::NONE;
                let mut key = None;
                for part in rest.split('+') {
                    match part.to_lowercase().as_str() {
                        "ctrl" => m |= Modifiers::CTRL | Modifiers::COMMAND,
                        "shift" => m |= Modifiers::SHIFT,
                        "alt" => m |= Modifiers::ALT,
                        _ => key = Key::from_name(part),
                    }
                }
                let Some(key) = key else { return println!("no such key: {rest}") };
                let e = |pressed| Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers: m };
                self.frames.extend([vec![Event::ModifiersChanged(m), e(true)], vec![e(false), Event::ModifiersChanged(Modifiers::NONE)]]);
            }
            "text" => self.frames.push_back(vec![Event::Text(rest.to_string())]),
            "size" => ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(n[0], n[1]))),
            "shot" => {
                let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                self.shot = Some(done.clone());
                let (path, ctx2) = (rest.to_string(), ctx.clone());
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |image| {
                    save(&path, &image);
                    println!("shot {path}");
                    done.store(true, std::sync::atomic::Ordering::Relaxed);
                    ctx2.request_repaint();
                })));
            }
            "perf" => {
                let name = rest.split_whitespace().next().unwrap_or("").to_string();
                self.perf = Some(Perf { name, end: now + Duration::from_millis(n[0] as u64), dy: n.get(1).copied().unwrap_or(0.0), gaps: Vec::new(), work: Vec::new() });
            }
            "frames" => println!("frames drawn: {}; {}; asked for by {:?}", self.drawn, usage(), ctx.repaint_causes()),
            "quick" => self.quick = true,
            "quit" => std::process::exit(0),
            _ => println!("no such step: {step}"),
        }
    }

    /// The time the processor spent on the last frame.
    pub fn work(&mut self, ctx: &Context, secs: Option<f32>) {
        if let Some(d) = self.again.take() {
            ctx.request_repaint_after(d);
        }
        if let (Some(p), Some(s)) = (&mut self.perf, secs) {
            p.work.push(s * 1000.0);
        }
    }
}

/// Processor time and memory of the program so far (Linux).
fn usage() -> String {
    let read = |f: &str| std::fs::read_to_string(f).unwrap_or_default();
    let stat = read("/proc/self/stat");
    let n: Vec<u64> = stat.rsplit(')').next().unwrap_or("").split_whitespace().filter_map(|x| x.parse().ok()).collect();
    // After the name and the letter of the state: utime and stime are the 11th and the 12th number.
    let cpu = n.get(10).zip(n.get(11)).map_or(0, |(a, b)| a + b) as f32 / 100.0;
    let of = |key: &str| read("/proc/self/smaps_rollup").lines().find(|l| l.starts_with(key)).and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok()).unwrap_or(0) / 1024;
    format!("processor {cpu:.2} s; memory {} MB, own {} MB", of("Rss:"), of("Private_Dirty:"))
}

fn report(p: &Perf) {
    let stats = |list: &[f32]| {
        let mut l: Vec<f32> = list.iter().skip(2).copied().collect();
        l.sort_by(f32::total_cmp);
        if l.is_empty() {
            return "no frames".to_string();
        }
        let at = |q: f32| l[((l.len() - 1) as f32 * q) as usize];
        format!("mean {:.2} median {:.2} p95 {:.2} p99 {:.2} max {:.2}", l.iter().sum::<f32>() / l.len() as f32, at(0.5), at(0.95), at(0.99), at(1.0))
    };
    println!("perf {}: {} frames; ms between frames: {}; ms of work: {}", p.name, p.gaps.len(), stats(&p.gaps), stats(&p.work));
}

fn save(path: &str, image: &egui::ColorImage) {
    let Ok(file) = std::fs::File::create(path) else { return };
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), image.size()[0] as u32, image.size()[1] as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    let bytes: Vec<u8> = image.pixels().iter().flat_map(|p| p.to_array()).collect();
    if let Ok(mut w) = e.write_header() {
        let _ = w.write_image_data(&bytes);
    }
}

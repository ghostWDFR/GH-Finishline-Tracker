//! Motion that answers what the user does. Everything here stops at once when the system asks for
//! less motion, and nothing asks for a new frame once it has arrived.

use egui::{Context, Id};
use std::cell::Cell;

thread_local! {
    static STILL: Cell<bool> = const { Cell::new(false) };
}

/// The system asks for less motion.
pub fn still() -> bool {
    STILL.with(Cell::get)
}

pub fn set_still(yes: bool) {
    STILL.with(|s| s.set(yes));
}

/// What the system says about motion.
pub fn system_still() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION};
        let mut on: i32 = 1;
        unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&mut on as *mut i32).cast(), 0) };
        on == 0
    }
    #[cfg(target_os = "linux")]
    {
        // KDE keeps it in its settings file ("Animation speed: instant"); GNOME in GSettings.
        let config = std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| std::path::Path::new(&h).join(".config")));
        let kde = config.and_then(|c| std::fs::read_to_string(c.join("kdeglobals")).ok()).is_some_and(|t| t.lines().any(|l| l.strip_prefix("AnimationDurationFactor=").and_then(|v| v.trim().parse::<f32>().ok()) == Some(0.0)));
        let gnome = || std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.contains("GNOME")) && std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "enable-animations"]).output().is_ok_and(|o| o.stdout.starts_with(b"false"));
        kde || gnome()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    false
}

/// Fast at first, then gentle.
pub fn out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(4)
}

/// A curve given by its two control points, as in CSS.
pub fn curve([x1, y1, x2, y2]: [f32; 4], t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let at = |a: f32, b: f32, k: f32| 3.0 * (1.0 - k).powi(2) * k * a + 3.0 * (1.0 - k) * k * k * b + k.powi(3);
    let (mut low, mut high) = (0.0f32, 1.0f32);
    for _ in 0..18 {
        let mid = (low + high) / 2.0;
        if at(x1, x2, mid) < t {
            low = mid;
        } else {
            high = mid;
        }
    }
    at(y1, y2, (low + high) / 2.0)
}

/// 0 to 1 while `on`, back to 0 when not.
pub fn toggle(ctx: &Context, id: Id, on: bool, secs: f32) -> f32 {
    if still() {
        return if on { 1.0 } else { 0.0 };
    }
    ctx.animate_bool_with_time_and_easing(id, on, secs, out)
}

#[derive(Clone, Copy)]
struct Way {
    from: f32,
    to: f32,
    start: f64,
}

/// A number that glides to its new value. The first value is taken as it is.
pub fn glide(ctx: &Context, id: Id, to: f32, secs: f32) -> f32 {
    glide_from(ctx, id, to, to, secs)
}

/// Like `glide`, but the first value starts at `first` (a bar that fills when it appears).
pub fn glide_from(ctx: &Context, id: Id, first: f32, to: f32, secs: f32) -> f32 {
    if still() {
        return to;
    }
    let now = ctx.input(|i| i.time);
    let mut way = ctx.data(|d| d.get_temp::<Way>(id)).unwrap_or(Way { from: first, to: first, start: now });
    let at = |w: &Way| w.from + (w.to - w.from) * out(((now - w.start) as f32) / secs);
    if (way.to - to).abs() > 0.01 {
        way = Way { from: at(&way), to, start: now };
    }
    ctx.data_mut(|d| d.insert_temp(id, way));
    if now - way.start < secs as f64 && way.from != way.to {
        ctx.request_repaint();
    }
    at(&way)
}

/// How far an entrance has come, 0 to 1, since `id` was first asked for. Asked for again after a
/// pause, it starts anew.
pub fn entrance(ctx: &Context, id: Id, secs: f32) -> f32 {
    if still() {
        return 1.0;
    }
    let (now, frame) = (ctx.input(|i| i.time), ctx.cumulative_frame_nr());
    let start = match ctx.data(|d| d.get_temp::<(f64, u64)>(id)) {
        Some((start, last)) if frame <= last + 1 => start,
        _ => now,
    };
    ctx.data_mut(|d| d.insert_temp(id, (start, frame)));
    let t = ((now - start) as f32) / secs;
    if t < 1.0 {
        ctx.request_repaint();
    }
    out(t)
}

//! Turning what was drawn in space: a held card swings like a real one pulled by its top edge.
//!
//! egui has no such transform, so the shapes are made into triangles first and every corner is
//! turned and brought nearer or farther. Only a handful of cards are in the air at a time.

use super::motion;
use egui::epaint::{ClippedShape, Primitive};
use egui::layers::ShapeIdx;
use egui::{pos2, Context, LayerId, Pos2, Shape, Vec2};

/// How far the eye is from the card.
const EYE: f32 = 600.0;
/// Of the swing of a card in the hand.
const SWING: Spring = Spring { stiffness: 260.0, damping: 20.0, mass: 0.6 };
/// Of a card that is taken up.
const LIFT: Spring = Spring { stiffness: 520.0, damping: 38.0, mass: 0.8 };

struct Spring {
    stiffness: f32,
    damping: f32,
    mass: f32,
}

#[derive(Clone, Copy, Default)]
struct Moving {
    at: f32,
    speed: f32,
}

impl Moving {
    /// In short steps, so that a slow frame does not make the spring jump.
    fn step(&mut self, s: &Spring, to: f32, secs: f32) {
        let n = (secs * 500.0).ceil().max(1.0);
        let h = secs / n;
        for _ in 0..n as usize {
            self.speed += (s.stiffness * (to - self.at) - s.damping * self.speed) / s.mass * h;
            self.at += self.speed * h;
        }
    }

    fn rests(&self, to: f32, near: f32) -> bool {
        (self.at - to).abs() < near && self.speed.abs() < near * 20.0
    }
}

/// The swing of a held card. The speed of the hand sets the angles: moved sideways the card swings
/// around its vertical axis and leans the way it goes, moved up or down it swings around its top edge.
#[derive(Clone, Default)]
pub struct Swing {
    yaw: Moving,
    pitch: Moving,
    lean: Moving,
    /// 0 flat on the board, 1 in the hand.
    lift: Moving,
    speed: Vec2,
    last: Option<(Pos2, f64)>,
}

impl Swing {
    /// A frame with the hand at `hand`. True while the card is not at rest.
    pub fn step(&mut self, hand: Pos2, now: f64, held: bool) -> bool {
        if motion::still() {
            self.lift.at = 1.0;
            return false;
        }
        let Some((before, then)) = self.last.replace((hand, now)) else { return true };
        // After a pause nothing was drawn: the first move must not look like a slow one.
        let secs = ((now - then) as f32).clamp(0.0, 0.03);
        if secs > 0.0 {
            let speed = if held { (hand - before) / secs } else { Vec2::ZERO };
            self.speed += (speed - self.speed) * (1.0 - (-secs / 0.02).exp());
        }
        let share = |v: f32, full: f32| (v / full).clamp(-1.0, 1.0);
        self.yaw.step(&SWING, share(self.speed.x, 1200.0) * 42.0, secs);
        self.pitch.step(&SWING, share(self.speed.y, 1200.0) * -36.0, secs);
        self.lean.step(&SWING, share(self.speed.x, 1400.0) * 12.0, secs);
        if held {
            self.lift.step(&LIFT, 1.0, secs);
        }
        let flat = [&self.yaw, &self.pitch, &self.lean].iter().all(|m| m.rests(0.0, 0.05));
        !(flat && self.speed.length() < 2.0 && self.lift.rests(1.0, 0.001))
    }

    pub fn lift(&self) -> f32 {
        self.lift.at
    }

    /// The pose when the card is lifted by `lift`: perfectly flat at 0.
    pub fn pose(&self, pivot: Pos2, lift: f32) -> Pose {
        let k = if motion::still() { 0.0 } else { lift };
        Pose { pivot, yaw: self.yaw.at * k, pitch: self.pitch.at * k, lean: self.lean.at * k, scale: 1.0 + 0.04 * k, shift: Vec2::ZERO }
    }
}

/// Angles in degrees around `pivot`, then the size.
#[derive(Clone, Copy)]
pub struct Pose {
    pub pivot: Pos2,
    pub yaw: f32,
    pub pitch: f32,
    pub lean: f32,
    pub scale: f32,
    pub shift: Vec2,
}

impl Pose {
    pub fn flat(pivot: Pos2, scale: f32) -> Self {
        Self { pivot, yaw: 0.0, pitch: 0.0, lean: 0.0, scale, shift: Vec2::ZERO }
    }

    pub fn place(&self, at: Pos2) -> Pos2 {
        let d = at - self.pivot;
        let ((sy, cy), (sx, cx), (sz, cz)) = (self.yaw.to_radians().sin_cos(), self.pitch.to_radians().sin_cos(), self.lean.to_radians().sin_cos());
        let (x, z) = (d.x * cy, -d.x * sy);
        let (y, z) = (d.y * cx - z * sx, d.y * sx + z * cx);
        let (x, y) = ((x * cz - y * sz) * self.scale, (x * sz + y * cz) * self.scale);
        let near = EYE / (EYE - z).max(1.0);
        self.pivot + self.shift + Vec2::new(x, y) * near
    }

    fn is_none(&self) -> bool {
        self.yaw.abs() < 0.01 && self.pitch.abs() < 0.01 && self.lean.abs() < 0.01 && (self.scale - 1.0).abs() < 0.0005 && self.shift == Vec2::ZERO
    }
}

/// Where the next shape of a layer goes, for `turn`.
pub fn mark(ctx: &Context, layer: LayerId) -> ShapeIdx {
    ctx.graphics_mut(|g| g.entry(layer).next_idx())
}

/// Turns everything drawn in `layer` since `from`.
pub fn turn(ctx: &Context, layer: LayerId, from: ShapeIdx, pose: Pose) {
    if pose.is_none() {
        return;
    }
    let shapes: Vec<ClippedShape> = ctx.graphics_mut(|g| {
        let list = g.entry(layer);
        let shapes = list.all_entries().skip(from.0).cloned().collect();
        for i in from.0..list.next_idx().0 {
            list.reset_shape(ShapeIdx(i));
        }
        shapes
    });
    let meshes = ctx.tessellate(shapes, ctx.pixels_per_point());
    ctx.graphics_mut(|g| {
        let list = g.entry(layer);
        for m in meshes {
            if let Primitive::Mesh(mut mesh) = m.primitive {
                for v in &mut mesh.vertices {
                    v.pos = pose.place(pos2(v.pos.x, v.pos.y));
                }
                list.add(m.clip_rect, Shape::mesh(mesh));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::vec2;

    #[test]
    fn a_card_swings_with_the_hand_and_comes_to_rest() {
        let mut s = Swing::default();
        let (mut at, mut now) = (pos2(0.0, 0.0), 0.0);
        for _ in 0..40 {
            s.step(at, now, true);
            at += vec2(10.0, 0.0);
            now += 1.0 / 165.0;
        }
        assert!(s.yaw.at > 20.0 && s.lean.at > 5.0 && s.pitch.at.abs() < 0.01, "{} {}", s.yaw.at, s.lean.at);
        let mut moves = true;
        for _ in 0..400 {
            moves = s.step(at, now, true);
            now += 1.0 / 165.0;
        }
        assert!(!moves && s.yaw.at.abs() < 0.1 && (s.lift() - 1.0).abs() < 0.01);
    }

    #[test]
    fn a_turned_card_hangs_on_its_top_edge_and_is_drawn_in_perspective() {
        let p = Pose { pitch: 30.0, scale: 1.0, ..Pose::flat(pos2(100.0, 50.0), 1.0) };
        assert_eq!(p.place(pos2(100.0, 50.0)), pos2(100.0, 50.0));
        // The lower edge comes nearer: it is wider than the card, and the card is shorter.
        let (l, r) = (p.place(pos2(0.0, 150.0)), p.place(pos2(200.0, 150.0)));
        assert!(r.x - l.x > 200.0 && l.y < 150.0);
    }
}

use super::prior::surprise;
use super::room::Room;
use super::space::{DepthMap, Vec3, median, minimize, vec3};
use crate::geometry::Rect;
use crate::item::{INCH, Kind};

/// Log spread of the depth model's overall scale, and of how high people hold a camera.
const SCALE_SPREAD: f32 = 0.075;
const EYE: f32 = 1.45;
const EYE_SPREAD: f32 = 0.24;
const EDGE_SPREAD: f32 = 0.055;
const DEPTH_SPREAD: f32 = 0.055;
const RAYS: usize = 13;

struct Ray {
    towards: Vec3,
    seen: f32,
}

pub(super) struct Sight<'a> {
    room: &'a Room,
    map: &'a DepthMap,
    /// Fractions of the image.
    bounds: Rect,
    rays: Vec<Ray>,
    eye: Vec3,
    turn: Option<f32>,
    start: Vec3,
}

/// Position on the floor, turn, log sides, log height, log scale.
pub(super) type Pose = [f32; 7];
const STEP: Pose = [0.15, 0.15, 0.1, 0.2, 0.2, 0.2, 0.1];

pub(super) struct Fit {
    pub cost: f32,
    /// Metres: width, depth, height.
    pub size: [f32; 3],
}

impl<'a> Sight<'a> {
    pub(super) fn new(room: &'a Room, map: &'a DepthMap, bounds: Rect) -> Option<Self> {
        let mut rays = Vec::with_capacity(RAYS * RAYS);
        let eye = vec3(0.0, room.eye, 0.0);
        for i in 0..RAYS * RAYS {
            let at = |n: usize, lo: f32, hi: f32| lo + (hi - lo) * (n as f32 + 0.5) / RAYS as f32;
            let x = at(i % RAYS, bounds.min.x, bounds.max.x) * map.width as f32;
            let y = at(i / RAYS, bounds.min.y, bounds.max.y) * map.height as f32;
            let (px, py) = (x as usize, y as usize);
            if px < map.width && py < map.height && map.point(px, py).is_some() {
                let towards = room.to_floor(map.ray(x, y)) - eye;
                rays.push(Ray { towards, seen: map.z[py * map.width + px] });
            }
        }
        let inside = |x: f32, y: f32| {
            let c = bounds.center();
            (x - c.x).abs() < bounds.width() * 0.35 && (y - c.y).abs() < bounds.height() * 0.35
        };
        let solid: Vec<Vec3> = rays
            .iter()
            .map(|r| eye + r.towards * r.seen)
            .filter(|p| p.y > 0.05 * room.eye)
            .collect();
        let mut away: Vec<f32> = solid.iter().map(|p| p.x.hypot(p.z)).collect();
        away.sort_by(f32::total_cmp);
        let near = *away.get(away.len() / 5)?;
        let mut aside: Vec<f32> = solid.iter().map(|p| p.x.atan2(p.z)).collect();
        let aside = median(&mut aside)?;
        let start = vec3(aside.sin() * near, 0.0, aside.cos() * near);
        let walls = room.normals.iter().filter(|n| inside(n.0, n.1)).filter_map(|n| {
            let m = vec3(n.3.dot(room.right), n.3.dot(room.up), n.3.dot(room.ahead));
            (m.y.abs() < 0.35).then(|| m.x.atan2(m.z))
        });
        Some(Sight { room, map, bounds, turn: main_turn(walls), rays, eye, start })
    }

    /// Whether the piece stands on something other than the floor.
    pub(super) fn raised(&self) -> bool {
        let b = &self.bounds;
        let x = (b.center().x * self.map.width as f32) as usize;
        let y = ((b.max.y - 0.03 * b.height()) * self.map.height as f32) as usize;
        let foot = self.map.point(x.min(self.map.width - 1), y.min(self.map.height - 1));
        foot.is_some_and(|p| self.room.to_floor(p).y > 0.25 * self.room.eye)
    }

    fn edges(&self, corners: &[Vec3; 8]) -> f32 {
        let (mut lo, mut hi) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
        for c in corners {
            let p = self.room.off_floor(*c);
            let z = p.z.max(0.05);
            let u = 0.5 + p.x / z * self.map.focal / self.map.width as f32;
            let v = 0.5 + p.y / z * self.map.focal / self.map.height as f32;
            lo = (lo.0.min(u), lo.1.min(v));
            hi = (hi.0.max(u), hi.1.max(v));
        }
        let (w, h) = (self.bounds.width(), self.bounds.height());
        // An edge on the image border only says the piece reaches at least that far.
        let off = |beyond: f32, cut: bool, size: f32| {
            let beyond = if cut { beyond.min(0.0) } else { beyond };
            let d = (beyond / size / EDGE_SPREAD).abs();
            if d < 4.0 { d * d } else { 8.0 * d - 16.0 }
        };
        let b = &self.bounds;
        off(b.min.x - lo.0, b.min.x < 0.01, w)
            + off(hi.0 - b.max.x, b.max.x > 0.99, w)
            + off(b.min.y - lo.1, b.min.y < 0.01, h)
            + off(hi.1 - b.max.y, b.max.y > 0.99, h)
    }

    fn depths(&self, center: Vec3, sides: [Vec3; 2], half: [f32; 3]) -> f32 {
        let from = self.eye - center;
        let origin = [from.dot(sides[0]), from.dot(sides[1]), from.y];
        let mut total = 0.0;
        for r in &self.rays {
            let along = [r.towards.dot(sides[0]), r.towards.dot(sides[1]), r.towards.y];
            let (mut enter, mut leave) = (0.05f32, f32::MAX);
            for i in 0..3 {
                let inv = 1.0 / if along[i].abs() < 1e-6 { 1e-6 } else { along[i] };
                let (a, b) = ((-half[i] - origin[i]) * inv, (half[i] - origin[i]) * inv);
                enter = enter.max(a.min(b));
                leave = leave.min(a.max(b));
            }
            total += if enter < leave {
                let off = (r.seen / enter).ln() / DEPTH_SPREAD;
                if off < 0.0 { off.max(-3.0).powi(2) } else { off.min(3.6) }
            } else {
                3.0
            };
        }
        total * 13.5 / self.rays.len().max(1) as f32
    }

    fn cost(&self, pose: &Pose, kind: Kind) -> f32 {
        let [x, z, turn, a, b, h, scale] = *pose;
        let half = [a.exp() / 2.0, b.exp() / 2.0, h.exp() / 2.0];
        let sides = [vec3(turn.cos(), 0.0, -turn.sin()), vec3(turn.sin(), 0.0, turn.cos())];
        let center = vec3(x, half[2], z);
        let corners: [Vec3; 8] = std::array::from_fn(|i| {
            let s = |bit: usize| if i >> bit & 1 == 0 { -1.0 } else { 1.0 };
            center
                + sides[0] * (s(0) * half[0])
                + sides[1] * (s(1) * half[1])
                + vec3(0.0, s(2) * half[2], 0.0)
        });
        let square = |v: f32, spread: f32| (v / spread).powi(2);
        let turned = self.turn.map_or(0.0, |t| {
            let quarter = std::f32::consts::FRAC_PI_2;
            let off = (turn - t).rem_euclid(quarter);
            square(off.min(quarter - off), 0.3).min(9.0)
        });
        self.edges(&corners)
            + self.depths(center, sides, half)
            + turned
            + square(scale, SCALE_SPREAD)
            + square((self.room.eye / EYE).ln() + scale, EYE_SPREAD)
            + surprise(kind, size(pose))
    }

    /// A pose to refine for each kind, tried from every plausible direction.
    pub(super) fn explore(&self, kind: Kind) -> Pose {
        let (_, w, d, h) = kind.sizes()[0];
        let [w, d, h] = [w, d, h].map(|v| v * INCH / 100.0);
        let first = self.turn.unwrap_or(0.0);
        let turns = if self.turn.is_some() { 2 } else { 4 };
        let out = 1.0 + w.min(d) / 2.0 / self.start.length().max(0.1);
        let (x, z) = (self.start.x * out, self.start.z * out);
        (0..turns)
            .map(|i| first + i as f32 * std::f32::consts::PI / turns as f32)
            .map(|turn| [x, z, turn, w.ln(), d.ln(), h.ln(), 0.0])
            .map(|start| minimize(start, STEP, 150, |p| self.cost(p, kind)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map_or([0.0; 7], |best| best.0)
    }

    /// The most likely size given the pixels, the usual sizes of this kind and how people take photos.
    pub(super) fn fit(&self, kind: Kind, from: &Pose) -> Fit {
        let (pose, _) = minimize(*from, STEP, 160, |p| self.cost(p, kind));
        let (pose, cost) = minimize(pose, STEP.map(|s| s * 0.4), 100, |p| self.cost(p, kind));
        Fit { cost, size: size(&pose) }
    }
}

fn size(pose: &Pose) -> [f32; 3] {
    let k = pose[6].exp();
    [pose[3].exp() * k, pose[4].exp() * k, pose[5].exp() * k]
}

/// The direction, modulo quarter turns, that most wall-like surfaces face.
fn main_turn(facing: impl Iterator<Item = f32>) -> Option<f32> {
    let facing: Vec<f32> = facing.collect();
    let (s, c) = facing.iter().fold((0.0, 0.0), |(s, c), a| {
        let (ds, dc) = (a * 4.0).sin_cos();
        (s + ds, c + dc)
    });
    let agree = f32::hypot(s, c) / facing.len().max(1) as f32;
    if facing.len() < 12 || agree < 0.35 {
        return None;
    }
    Some(s.atan2(c) / 4.0)
}

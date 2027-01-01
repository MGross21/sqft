use super::judge::{Body, Judge, is_flat};
use super::rules;
use crate::geometry::{Point, Rect, pt};
use crate::item::Kind;
use crate::layout::Placement;

/// The free floor between one side of a piece and whatever is nearest to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gap {
    pub from: Point,
    pub to: Point,
    /// Less than what one of the two needs to be used in comfort.
    pub tight: bool,
}

impl Gap {
    pub fn length(&self) -> f32 {
        self.from.distance(self.to)
    }
}

/// Closer than this counts as touching.
const TOUCHING: f32 = 5.0;
const PROBES: u8 = 9;

impl Judge {
    /// What is left on each side of a placed piece; sides that touch something have no gap.
    pub fn gaps(&self, placements: &[Placement], item: u32) -> Vec<Gap> {
        let bodies = self.bodies(placements);
        let Some(i) = self.items.iter().position(|i| i.id == item) else { return Vec::new() };
        let Some(body) = &bodies[i] else { return Vec::new() };
        let others = bodies.iter().enumerate().filter_map(|(j, b)| Some((j, b.as_ref()?)));
        let others: Vec<_> =
            others.filter(|(j, _)| *j != i && !is_flat(self.items[*j].kind)).collect();
        (0..4)
            .filter_map(|way| {
                let (from, far) = self.to_wall(&body.bounds, way)?;
                let mut nearest = (from, far, self.needs(i, body, way));
                let mut consider = |at: &Rect, needs: f32| {
                    if let Some((from, far)) = between(&body.bounds, at, way)
                        && far < nearest.1
                    {
                        nearest = (from, far, needs);
                    }
                };
                for at in &self.field.built_ins {
                    consider(at, self.needs(i, body, way));
                }
                for &(j, other) in &others {
                    let needs = if self.companions[i][j] {
                        0.0
                    } else {
                        self.needs(i, body, way).max(self.needs(j, other, way + 2))
                    };
                    other.parts().iter().for_each(|part| consider(part, needs));
                }
                let (from, far, needs) = nearest;
                (far > TOUCHING).then(|| Gap {
                    from,
                    to: from + pt(0.0, 1.0).turned(way) * far,
                    tight: far < needs - 1.0,
                })
            })
            .collect()
    }

    /// Where the wall is nearest to this side, and how far away.
    fn to_wall(&self, bounds: &Rect, way: u8) -> Option<(Point, f32)> {
        let (center, ahead) = (bounds.center(), pt(0.0, 1.0).turned(way));
        let (half, side) = reach(bounds, way);
        let inside = 2.0;
        let probe = |n: u8| {
            let across = (f32::from(n) / f32::from(PROBES - 1) * 2.0 - 1.0) * (side - inside);
            let edge = center + ahead * half + ahead.turned(1) * across;
            (edge, (self.field.run(edge - ahead * inside, way) - inside).max(0.0))
        };
        let middle = probe(PROBES / 2);
        let nearest = (0..PROBES).map(probe).min_by(|a, b| a.1.total_cmp(&b.1))?;
        Some(if nearest.1 < middle.1 - TOUCHING { nearest } else { middle })
    }

    /// Free floor a piece wants on the side that faces `way`.
    fn needs(&self, i: usize, body: &Body, way: u8) -> f32 {
        let item = &self.items[i];
        let gap = rules::clearance(item.kind);
        match (way + 4 - body.turn) % 4 {
            _ if body.tilted => 0.0,
            0 => gap.front,
            2 => gap.back,
            // A narrow bed can be got into from one side.
            _ if item.kind == Kind::Bed && item.width < 130.0 => 0.0,
            _ => gap.sides,
        }
    }
}

/// Half the size along `way`, and half the size across it.
fn reach(r: &Rect, way: u8) -> (f32, f32) {
    let (w, h) = (r.width() / 2.0, r.height() / 2.0);
    if way.is_multiple_of(2) { (h, w) } else { (w, h) }
}

/// A point on the edge of `a` and its distance to `b`, if `b` lies straight ahead and the two do not overlap.
fn between(a: &Rect, b: &Rect, way: u8) -> Option<(Point, f32)> {
    let ahead = pt(0.0, 1.0).turned(way);
    let across = pt(ahead.y.abs(), ahead.x.abs());
    let (lo, hi) =
        (a.min.dot(across).max(b.min.dot(across)), a.max.dot(across).min(b.max.dot(across)));
    let edge = a.center().dot(ahead) + reach(a, way).0;
    let far = b.center().dot(ahead) - reach(b, way).0 - edge;
    (hi - lo > 1.0 && far > -TOUCHING)
        .then(|| (ahead * edge + across * f32::midpoint(lo, hi), far.max(0.0)))
}

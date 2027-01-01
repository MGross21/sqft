use super::mesh::{Mesh, Pose};
use crate::draw::{
    furniture::{INK, LINEN, STEEL},
    pen::Color,
    plan::{BuiltIn, Fixture, band, built_ins, cuts, reach, stretches, thickness},
};
use serde::{Deserialize, Serialize};
use sqft_engine::{Opening, OpeningKind, Plan, Point, RoomKind};
use std::f32::consts::FRAC_PI_2;

const DOOR: f32 = 205.0;
const RAIL: f32 = 105.0;
const CUT: f32 = 14.0;
const PLASTER: Color = Color(0xF1EDE4);
const CAP: Color = Color(0x3A4A54);
const TRIM: Color = Color(0xFDFDFB);
const PANE: Color = Color(0xA9D3E8);

/// Centimetres above the floor. Plans do not carry these.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Heights {
    pub ceiling: f32,
    /// Bottom of the windows.
    pub sill: f32,
    /// Top of the windows.
    pub head: f32,
}

impl Default for Heights {
    fn default() -> Self {
        Self { ceiling: 250.0, sill: 85.0, head: 210.0 }
    }
}

impl Heights {
    /// Keeps windows below the ceiling and right way up.
    #[must_use]
    pub const fn sane(self) -> Self {
        let ceiling = self.ceiling.clamp(200.0, 500.0);
        let head = self.head.clamp(60.0, ceiling - 5.0);
        Self { ceiling, sill: self.sill.clamp(0.0, head - 30.0), head }
    }
}

pub struct Floor {
    pub finish: &'static str,
    pub outline: Vec<Point>,
    pub roofed: bool,
    /// Fills in below walls and doorways, a touch lower than the rooms.
    pub below: bool,
}

pub struct Wall {
    pub tall: Mesh,
    /// What is left when the wall is cut away.
    pub low: Mesh,
    pub glass: Mesh,
    pub middle: Point,
    /// Points outdoors when `outer`.
    pub normal: Point,
    pub outer: bool,
    pub rail: bool,
    /// Start and end of every stretch that stops a person, windows included.
    pub stops: Vec<(Point, Point)>,
    pub thickness: f32,
}

pub struct Home {
    pub floors: Vec<Floor>,
    pub walls: Vec<Wall>,
    pub fixtures: Mesh,
}

pub fn home(plan: &Plan, heights: Heights) -> Home {
    let heights = heights.sane();
    let walls: Vec<_> = (0..plan.walls.len()).map(|i| wall(plan, i, heights)).collect();
    let mut fixtures = Mesh::default();
    for b in built_ins(plan) {
        let turn = -f32::from(b.turn) * FRAC_PI_2;
        let at = [b.center.x, 0.0, b.center.y];
        fixtures.append(&built_in(&b), &Pose { at, turn, lean: 0.0 });
    }
    Home { floors: floors(plan, &walls), walls, fixtures }
}

const fn finish(kind: RoomKind) -> &'static str {
    match kind {
        RoomKind::Living | RoomKind::Dining | RoomKind::Hall | RoomKind::Office => "wood",
        RoomKind::Bedroom => "carpet",
        RoomKind::Kitchen => "tile",
        RoomKind::Bathroom => "mosaic",
        RoomKind::Balcony => "deck",
        RoomKind::Closet | RoomKind::Other => "plain",
    }
}

fn floors(plan: &Plan, walls: &[Wall]) -> Vec<Floor> {
    let rooms = plan.rooms.iter().map(|r| Floor {
        finish: finish(r.kind),
        outline: r.outline.clone(),
        roofed: r.kind != RoomKind::Balcony,
        below: false,
    });
    let fill = |a, b, half, roofed| Floor {
        finish: "plain",
        outline: band(a, b, half).to_vec(),
        roofed,
        below: true,
    };
    let under = plan.walls.iter().zip(walls).enumerate().map(|(i, (w, made))| {
        let dir = (w.b - w.a).unit();
        let (a, b) = (w.a - dir * reach(plan, i, w.a), w.b + dir * reach(plan, i, w.b));
        fill(a, b, w.thickness / 2.0, !made.rail)
    });
    let gaps = plan.openings.iter().map(|o| fill(o.a, o.b, thickness(plan, o) / 2.0 + 1.0, true));
    rooms.chain(under).chain(gaps).collect()
}

/// Builds along one wall, measuring from its start.
struct Mason {
    from: Point,
    dir: Point,
}

impl Mason {
    fn at(&self, along: f32, across: f32) -> Point {
        self.from + self.dir * along + self.dir.turned(1) * across
    }

    fn run(
        &self,
        m: &mut Mesh,
        color: Color,
        (s, t): (f32, f32),
        (low, high): (f32, f32),
        (across, thick): (f32, f32),
    ) {
        if t - s < 0.5 || high - low < 0.5 {
            return;
        }
        let c = self.at(f32::midpoint(s, t), across);
        let turn = -self.dir.y.atan2(self.dir.x);
        let pose = Pose { at: [c.x, f32::midpoint(low, high), c.y], turn, lean: 0.0 };
        m.slab(color, &pose, [t - s, high - low, thick], 0.0);
    }
}

fn wall(plan: &Plan, index: usize, heights: Heights) -> Wall {
    let w = &plan.walls[index];
    let mason = Mason { from: w.a, dir: (w.b - w.a).unit() };
    let long = w.a.distance(w.b);
    let whole = (0.0, w.thickness);
    let (indoors, balcony) = sides(plan, &mason, long, w.thickness);
    let rail = indoors == [false; 2] && balcony;
    let top = if rail { RAIL } else { heights.ceiling };
    let (mut tall, mut low, mut glass) = (Mesh::default(), Mesh::default(), Mesh::default());
    let mut stops = Vec::new();
    let mut fill = |tall: &mut Mesh, span, (from, to): (f32, f32)| {
        mason.run(tall, PLASTER, span, (from, to), whole);
        if to >= top {
            mason.run(tall, CAP, span, (to, to + 0.6), whole);
        }
        if from <= 0.0 {
            mason.run(&mut low, PLASTER, span, (0.0, to.min(CUT)), whole);
            mason.run(&mut low, CAP, span, (to.min(CUT), to.min(CUT) + 0.6), whole);
        }
    };
    for span in stretches(plan, index) {
        fill(&mut tall, span, (0.0, top));
        stops.push((mason.at(span.0, 0.0), mason.at(span.1, 0.0)));
    }
    for (s, t, o) in cuts(plan, w) {
        let span = (s.max(0.0), t.min(long));
        if span.1 - span.0 < 1.0 {
            continue;
        }
        match o.kind {
            OpeningKind::Window => {
                let (sill, head) = (heights.sill.min(top), heights.head.min(top));
                fill(&mut tall, span, (0.0, sill));
                fill(&mut tall, span, (head, top));
                window(&mason, &mut tall, &mut glass, span, (sill, head), w.thickness);
                stops.push((mason.at(span.0, 0.0), mason.at(span.1, 0.0)));
            }
            OpeningKind::Door | OpeningKind::Sliding => {
                let door = DOOR.min(top - 5.0);
                fill(&mut tall, span, (door, top));
                if o.kind == OpeningKind::Sliding {
                    let outside = indoors[0] != indoors[1];
                    slider(&mason, &mut tall, &mut glass, span, door, outside);
                } else {
                    leaf(&mut tall, o, w.thickness, door);
                }
            }
            OpeningKind::Passage => {}
        }
    }
    let outer = indoors[0] != indoors[1];
    let side = if indoors[0] { -1.0 } else { 1.0 };
    Wall {
        tall,
        low,
        glass,
        middle: mason.at(long / 2.0, 0.0),
        normal: mason.dir.turned(1) * side,
        outer,
        rail,
        stops,
        thickness: w.thickness,
    }
}

/// Whether there are rooms towards the normal and away from it, and whether a balcony touches.
fn sides(plan: &Plan, mason: &Mason, long: f32, thick: f32) -> ([bool; 2], bool) {
    let mut balcony = false;
    let indoors = [1.0, -1.0].map(|side| {
        let mut found = false;
        for i in 1..12 {
            let p = mason.at(long * i as f32 / 12.0, side * (thick / 2.0 + 8.0));
            match plan.room_at(p).map(|r| plan.rooms[r].kind) {
                Some(RoomKind::Balcony) => balcony = true,
                Some(_) => found = true,
                None => {}
            }
        }
        found
    });
    (indoors, balcony)
}

fn window(
    mason: &Mason,
    m: &mut Mesh,
    glass: &mut Mesh,
    (s, t): (f32, f32),
    (sill, head): (f32, f32),
    thick: f32,
) {
    const FRAME: f32 = 5.0;
    let deep = (0.0, thick.min(7.0));
    let panes = ((t - s) / 85.0).round().max(1.0) as usize;
    mason.run(m, TRIM, (s, t), (sill, sill + FRAME), deep);
    mason.run(m, TRIM, (s, t), (head - FRAME, head), deep);
    mason.run(m, TRIM, (s - 4.0, t + 4.0), (sill - 2.0, sill + 1.0), (0.0, thick + 9.0));
    for i in 0..=panes {
        let x = s + (t - s - FRAME) * i as f32 / panes as f32;
        mason.run(m, TRIM, (x, x + FRAME), (sill + FRAME, head - FRAME), deep);
    }
    mason.run(glass, PANE, (s, t), (sill + FRAME, head - FRAME), (0.0, 1.0));
}

fn slider(
    mason: &Mason,
    m: &mut Mesh,
    glass: &mut Mesh,
    (s, t): (f32, f32),
    door: f32,
    outside: bool,
) {
    let half = (t - s) * 0.52;
    for (span, across) in [((s, s + half), 2.5), ((t - half, t), -2.5)] {
        if !outside {
            mason.run(m, TRIM, span, (1.0, door), (across, 3.0));
            continue;
        }
        mason.run(glass, PANE, span, (4.0, door - 4.0), (across, 1.0));
        for (from, to) in [(0.0, 4.0), (door - 4.0, door)] {
            mason.run(m, TRIM, span, (from, to), (across, 4.0));
        }
        for x in [span.0, span.1 - 4.0] {
            mason.run(m, TRIM, (x, x + 4.0), (4.0, door - 4.0), (across, 4.0));
        }
    }
}

/// Stands ajar on the side the plan says it swings to.
fn leaf(m: &mut Mesh, o: &Opening, thick: f32, door: f32) {
    let shut = (o.b - o.a).unit();
    let side = shut.turned(if o.swings_right { 1 } else { 3 });
    let hinge = Mason {
        from: o.a + side * (thick / 2.0) + shut * 2.0,
        dir: (shut * 0.34 + side * 0.94).unit(),
    };
    let long = o.a.distance(o.b) - 3.0;
    hinge.run(m, TRIM, (0.0, long), (1.0, door - 1.0), (0.0, 4.0));
    for across in [-4.0, 4.0] {
        let c = hinge.at(long - 7.0, across);
        m.ball(STEEL, &Pose::at([c.x, 98.0, c.y]), 0.0, [2.6; 3]);
    }
}

fn built_in(b: &BuiltIn) -> Mesh {
    let (long, short) = (b.long, b.short);
    let steel = STEEL.dark(0.15);
    let mut m = Mesh::default();
    match b.what {
        Fixture::Toilet => {
            m.block(LINEN, [0.0, 36.0, -long / 2.0 + 9.0], [short, 40.0, 17.0], 3.0);
            m.round(LINEN, [0.0, 0.0, 4.0], (11.0, short * 0.42), 38.0);
            m.round(LINEN.dark(0.05), [0.0, 38.0, 6.0], (short * 0.44, short * 0.44), 4.0);
        }
        Fixture::Tub => {
            const RIM: f32 = 7.0;
            m.block(LINEN, [0.0; 3], [long, 16.0, short], 2.0);
            for side in [-1.0, 1.0] {
                let z = side * (short - RIM) / 2.0;
                m.block(LINEN, [0.0, 0.0, z], [long, 56.0, RIM], 3.0);
                let x = side * (long - RIM) / 2.0;
                m.block(LINEN, [x, 0.0, 0.0], [RIM, 56.0, short], 3.0);
            }
            let inside = [long - 12.0, 3.0, short - 12.0];
            m.block(Color(0xDDEAEE), [0.0, 15.0, 0.0], inside, 0.0);
            m.block(steel, [-long / 2.0 + 4.0, 56.0, 0.0], [3.0, 14.0, 3.0], 1.0);
            m.block(steel, [-long / 2.0 + 9.0, 68.0, 0.0], [13.0, 2.6, 3.0], 1.0);
        }
        Fixture::Fridge => {
            let (metal, front) = (Color(0xD5DADD), short / 2.0 - 1.0);
            m.block(metal, [0.0; 3], [long, 182.0, short - 3.0], 2.0);
            for (y, h) in [(4.0, 56.0), (62.0, 118.0)] {
                m.block(metal.light(0.4), [0.0, y, front], [long - 2.0, h, 2.5], 1.0);
                let grip = [-long / 2.0 + 7.0, y + h * 0.25, front + 2.0];
                m.block(steel, grip, [2.0, h * 0.5, 2.5], 0.8);
            }
        }
        Fixture::Vanity => {
            counter(&mut m, long, short);
            sink(&mut m, 0.0, long, short);
        }
        Fixture::Counter { sink: basin, hob } => {
            counter(&mut m, long, short);
            if let Some(x) = basin {
                sink(&mut m, x, long, short);
            }
            if let Some(x) = hob {
                m.block(INK, [x, 90.0, 0.0], [58.0, 0.8, short * 0.8], 0.0);
                for (dx, z, r) in
                    [(-14.0, -11.0, 8.5), (14.0, -11.0, 6.5), (-14.0, 11.0, 6.5), (14.0, 11.0, 8.5)]
                {
                    m.round(INK.light(0.25), [x + dx, 90.6, z], (r, r), 0.5);
                }
            }
        }
    }
    m
}

fn counter(m: &mut Mesh, long: f32, short: f32) {
    let doors = (long / 50.0).round().max(1.0);
    let each = long / doors;
    m.block(CAP, [0.0, 0.0, -3.0], [long, 10.0, short - 8.0], 0.0);
    m.block(PLASTER, [0.0, 9.0, -1.5], [long, 77.5, short - 3.0], 0.0);
    m.block(Color(0xCFD3D2), [0.0, 86.0, 0.0], [long, 4.0, short], 0.8);
    for i in 0..doors as usize {
        let x = -long / 2.0 + each * (i as f32 + 0.5);
        m.block(Color(0xB9C6BD), [x, 11.0, short / 2.0 - 2.9], [each - 1.4, 73.0, 1.8], 0.4);
        m.block(STEEL.dark(0.3), [x, 77.0, short / 2.0 - 1.6], [14.0, 1.3, 1.5], 0.5);
    }
}

fn sink(m: &mut Mesh, x: f32, long: f32, short: f32) {
    let steel = STEEL.dark(0.15);
    m.block(steel, [x, 89.6, 2.0], [(long * 0.6).min(50.0), 0.8, short * 0.58], 0.0);
    m.block(steel, [x, 90.0, -short / 2.0 + 7.0], [2.6, 24.0, 2.6], 1.0);
    m.block(steel, [x, 112.0, -short / 2.0 + 14.0], [2.6, 2.6, 17.0], 1.0);
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::samples::SAMPLES;
    use sqft_engine::geometry::pt;

    pub(in crate::draw::solid) fn assert_sound(mesh: &Mesh, name: &str) {
        let count = mesh.positions.len();
        assert!(count > 0, "{name}");
        assert_eq!((count, count), (mesh.normals.len(), mesh.colors.len()), "{name}");
        assert!(mesh.positions.as_flattened().iter().all(|v| v.is_finite()), "{name}");
        assert!(mesh.colors.as_flattened().iter().all(|v| (0.0..=1.0).contains(v)), "{name}");
        for n in &mesh.normals {
            let l = n.iter().map(|v| v * v).sum::<f32>();
            assert!((l - 1.0).abs() < 1e-3, "{name}: normal of length {l}");
        }
        for t in mesh.indices.as_chunks::<3>().0 {
            assert!(t.iter().all(|i| (*i as usize) < count), "{name}");
            assert!(mesh.facing(*t) > 0.0, "{name}: inside out");
        }
    }

    /// Whether any triangle crosses the line through `p` along `across`, `y` above the floor.
    fn crosses(mesh: &Mesh, p: Point, across: Point, y: f32) -> bool {
        let along = across.turned(1);
        mesh.indices.as_chunks::<3>().0.iter().any(|t| {
            let [a, b, c] = t.map(|i| {
                let v = mesh.positions[i as usize];
                let q = pt(v[0], v[2]) - p;
                assert!(v.iter().all(|v| v.is_finite()));
                (q.dot(along), v[1] - y, q.dot(across))
            });
            let side = |a: (f32, f32, f32), b: (f32, f32, f32)| a.0 * b.1 - a.1 * b.0;
            let s = [side(a, b), side(b, c), side(c, a)];
            let hit = s.iter().all(|v| *v > 0.0) || s.iter().all(|v| *v < 0.0);
            hit && [a, b, c].iter().any(|v| v.2.abs() < 20.0)
        })
    }

    #[test]
    fn windows_are_holes() {
        for s in &SAMPLES {
            let plan = s.plan();
            let made = home(&plan, Heights::default());
            for o in plan.openings.iter().filter(|o| o.kind == OpeningKind::Window) {
                // Off the middle, where a frame may stand.
                let p = o.a + (o.b - o.a) * 0.3;
                let across = (o.b - o.a).unit().turned(1);
                let any = |y: f32, of: fn(&Wall) -> &Mesh| {
                    made.walls.iter().any(|w| crosses(of(w), p, across, y))
                };
                assert!(any(40.0, |w| &w.tall), "{}: no wall under a window", s.name);
                assert!(!any(151.0, |w| &w.tall), "{}: wall in a window", s.name);
                assert!(any(230.0, |w| &w.tall), "{}: no wall over a window", s.name);
                assert!(any(151.0, |w| &w.glass), "{}: no glass", s.name);
            }
        }
    }

    #[test]
    fn walls_and_fixtures_are_sound() {
        for s in &SAMPLES {
            let made = home(&s.plan(), Heights::default());
            assert_sound(&made.fixtures, s.name);
            for w in &made.walls {
                assert_sound(&w.tall, s.name);
                assert_sound(&w.low, s.name);
            }
        }
    }

    #[test]
    fn outer_walls_face_out() {
        for s in &SAMPLES {
            let plan = s.plan();
            let made = home(&plan, Heights::default());
            assert!(made.walls.iter().filter(|w| w.outer).count() >= 4, "{}", s.name);
            for w in made.walls.iter().filter(|w| w.outer) {
                let out = plan.room_at(w.middle + w.normal * 30.0).map(|i| plan.rooms[i].kind);
                assert!(matches!(out, None | Some(RoomKind::Balcony)), "{}", s.name);
            }
        }
    }

    #[test]
    fn only_balconies_have_rails() {
        let rails = SAMPLES
            .each_ref()
            .map(|s| home(&s.plan(), Heights::default()).walls.iter().filter(|w| w.rail).count());
        assert_eq!(rails, [0, 0, 3]);
    }

    #[test]
    fn odd_heights_stay_sane() {
        let plan = SAMPLES[0].plan();
        for (ceiling, sill, head) in
            [(250.0, 210.0, 85.0), (10.0, 0.0, 900.0), (900.0, 900.0, 900.0)]
        {
            let h = Heights { ceiling, sill, head }.sane();
            assert!(h.sill < h.head && h.head < h.ceiling, "{h:?}");
            for w in home(&plan, h).walls {
                assert_sound(&w.tall, "odd heights");
            }
        }
    }

    #[test]
    fn empty_plan_is_empty() {
        let made = home(&Plan::default(), Heights::default());
        assert!(made.walls.is_empty() && made.floors.is_empty());
        assert_eq!(made.fixtures, Mesh::default());
    }
}

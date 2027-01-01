use sqft_engine::{Opening, OpeningKind, Plan, Point, Rect, Room, RoomKind, Wall, geometry::pt};
use std::fmt::Write as _;

pub const DEFS: &str = r##"<defs>
<pattern id="wood" width="68" height="260" patternUnits="userSpaceOnUse"><rect class="plank-a" width="17" height="260"/><rect class="plank-b" x="34" width="17" height="70"/><rect class="plank-a" x="51" y="120" width="17" height="140"/><rect class="plank-b" x="17" y="150" width="17" height="110"/><path class="grain" d="M0 0V260M17 0V260M34 0V260M51 0V260M0 70H17M17 150H34M34 70H51M34 215H51M51 120H68"/></pattern>
<pattern id="tile" width="60" height="60" patternUnits="userSpaceOnUse"><path class="check" d="M0 0H30V30H0ZM30 30H60V60H30Z"/><path class="grain" d="M0 0H60M0 30H60M0 0V60M30 0V60"/></pattern>
<pattern id="mosaic" width="18" height="18" patternUnits="userSpaceOnUse"><path class="grain" d="M0 0H18M0 0V18"/></pattern>
<pattern id="deck" width="12" height="150" patternUnits="userSpaceOnUse"><path class="grain" d="M0 0V150M0 60H12"/></pattern>
<pattern id="carpet" width="13" height="13" patternUnits="userSpaceOnUse" patternTransform="rotate(28)"><path class="tuft" d="M2 3l1.6 1M8 1.6l1.4 -.8M5 8l1.5 .8M11 7l1 -1.2M1.5 11l1.4 -.6M8.6 11.4l1.6 .6"/></pattern>
<pattern id="stone" width="44" height="44" patternUnits="userSpaceOnUse"><path class="tuft" d="M5 6h.6M18 12h.8M31 5h.6M39 19h.7M11 24h.7M25 27h.8M7 38h.6M34 36h.8M20 41h.6"/></pattern>
<radialGradient id="glow"><stop offset="0" stop-color="#ffe9ae" stop-opacity=".85"/><stop offset=".45" stop-color="#ffe3a0" stop-opacity=".32"/><stop offset="1" stop-color="#ffe3a0" stop-opacity="0"/></radialGradient>
</defs>"##;

const fn floor(kind: RoomKind) -> (&'static str, Option<&'static str>) {
    match kind {
        RoomKind::Living | RoomKind::Dining | RoomKind::Hall | RoomKind::Office => {
            ("floor", Some("wood"))
        }
        RoomKind::Bedroom => ("floor floor-soft", Some("carpet")),
        RoomKind::Kitchen => ("floor floor-tile", Some("tile")),
        RoomKind::Bathroom => ("floor floor-wet", Some("mosaic")),
        RoomKind::Balcony => ("floor floor-out", Some("deck")),
        RoomKind::Closet | RoomKind::Other => ("floor floor-plain", None),
    }
}

pub fn polygon(points: &[Point]) -> String {
    let mut out = String::new();
    for p in points {
        let _ = write!(out, "{:.1},{:.1} ", p.x, p.y);
    }
    out
}

pub(super) fn band(a: Point, b: Point, half: f32) -> [Point; 4] {
    let side = (b - a).unit().turned(1) * half;
    [a + side, b + side, b - side, a - side]
}

fn path(points: &[Point]) -> String {
    let mut d = String::new();
    for (i, p) in points.iter().enumerate() {
        let _ = write!(d, "{}{:.1} {:.1}", if i == 0 { 'M' } else { 'L' }, p.x, p.y);
    }
    d.push('Z');
    d
}

/// The wall an opening cuts, if any.
pub fn host(plan: &Plan, o: &Opening) -> Option<usize> {
    let mid = (o.a + o.b) * 0.5;
    plan.walls
        .iter()
        .enumerate()
        .filter(|(_, w)| {
            let along = (w.b - w.a).unit().dot((o.b - o.a).unit()).abs() > 0.97;
            along && mid.distance_to_segment(w.a, w.b) < w.thickness / 2.0 + 6.0
        })
        .min_by(|a, b| {
            let d = |w: &Wall| mid.distance_to_segment(w.a, w.b);
            d(a.1).total_cmp(&d(b.1))
        })
        .map(|(i, _)| i)
}

pub(super) fn thickness(plan: &Plan, o: &Opening) -> f32 {
    let near = |w: &&Wall| [o.a, o.b].iter().any(|p| p.distance_to_segment(w.a, w.b) < w.thickness);
    let wall = host(plan, o).map(|i| &plan.walls[i]).or_else(|| plan.walls.iter().find(near));
    wall.map_or(12.0, |w| w.thickness)
}

/// How far a wall end runs on so that corners close up; zero where it stops at an opening or in the open.
pub(super) fn reach(plan: &Plan, index: usize, end: Point) -> f32 {
    if plan.openings.iter().any(|o| o.a.distance(end) < 4.0 || o.b.distance(end) < 4.0) {
        return 0.0;
    }
    let joins = plan.walls.iter().enumerate().filter(|(i, w)| {
        *i != index && end.distance_to_segment(w.a, w.b) <= w.thickness / 2.0 + 1.0
    });
    joins.map(|(_, w)| w.thickness / 2.0).fold(0.0, f32::max)
}

/// The openings that cut a wall, with where they start and end along it.
pub(super) fn cuts<'a>(plan: &'a Plan, w: &Wall) -> Vec<(f32, f32, &'a Opening)> {
    let dir = (w.b - w.a).unit();
    let mut cuts: Vec<_> = plan
        .openings
        .iter()
        .filter(|o| {
            (o.b - o.a).unit().dot(dir).abs() > 0.97
                && [o.a, o.b].iter().all(|p| {
                    let q = *p - w.a;
                    (q.x * dir.y - q.y * dir.x).abs() < w.thickness / 2.0 + 6.0
                })
        })
        .map(|o| {
            let (s, t) = ((o.a - w.a).dot(dir), (o.b - w.a).dot(dir));
            (s.min(t), s.max(t), o)
        })
        .collect();
    cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
    cuts
}

/// The solid stretches of a wall, as start and end along it.
pub(super) fn stretches(plan: &Plan, index: usize) -> Vec<(f32, f32)> {
    let w = &plan.walls[index];
    let mut at = -reach(plan, index, w.a);
    let end = w.a.distance(w.b) + reach(plan, index, w.b);
    let mut out = Vec::new();
    for (s, t, _) in cuts(plan, w) {
        if s >= end {
            break;
        }
        if s > at + 0.5 {
            out.push((at, s));
        }
        at = at.max(t);
    }
    if end > at + 0.5 {
        out.push((at, end));
    }
    out
}

pub(super) fn wall_pieces(plan: &Plan) -> Vec<[Point; 4]> {
    let mut out = Vec::new();
    for (i, w) in plan.walls.iter().enumerate() {
        let dir = (w.b - w.a).unit();
        let piece = |(s, t)| band(w.a + dir * s, w.a + dir * t, w.thickness / 2.0);
        out.extend(stretches(plan, i).into_iter().map(piece));
    }
    out
}

pub(super) fn floors(plan: &Plan) -> String {
    let mut s = String::new();
    for o in &plan.openings {
        let points = polygon(&band(o.a, o.b, thickness(plan, o) / 2.0));
        let _ = write!(s, r#"<polygon class="floor" points="{points}"/>"#);
    }
    for room in &plan.rooms {
        let points = polygon(&room.outline);
        let (class, texture) = floor(room.kind);
        let _ = write!(s, r#"<polygon class="{class}" points="{points}"/>"#);
        if let Some(id) = texture {
            let _ = write!(s, r#"<polygon fill="url(#{id})" points="{points}"/>"#);
        }
    }
    s
}

pub(super) fn walls(plan: &Plan) -> String {
    let d: String = wall_pieces(plan).iter().map(|p| path(p)).collect();
    format!(r#"<path class="wall" d="{d}"/>"#)
}

pub(super) fn openings(plan: &Plan) -> String {
    plan.openings.iter().map(|o| opening(o, thickness(plan, o))).collect()
}

pub fn opening(o: &Opening, thick: f32) -> String {
    let dir = (o.b - o.a).unit();
    let len = o.a.distance(o.b);
    let side = dir.turned(1);
    let half = thick / 2.0;
    let quad = |class: &str, a: Point, b: Point, half: f32| {
        format!(r#"<polygon class="{class}" points="{}"/>"#, polygon(&band(a, b, half)))
    };
    match o.kind {
        OpeningKind::Door => {
            let side = if o.swings_right { side } else { side * -1.0 };
            let hinge = o.a + side * half;
            let (tip, shut) = (hinge + side * len, o.b + side * half);
            let sweep = u8::from(!o.swings_right);
            let leaf = quad("leaf-door", hinge + dir * 2.0, tip + dir * 2.0, 2.0);
            format!(
                r#"<path class="swing" d="M{:.1} {:.1}A{len:.1} {len:.1} 0 0 {sweep} {:.1} {:.1}"/>{leaf}"#,
                tip.x, tip.y, shut.x, shut.y
            )
        }
        OpeningKind::Sliding => {
            let (off, reach) = (side * (half * 0.32).max(1.6), len * 0.54);
            quad("leaf-door", o.a + off, o.a + off + dir * reach, 1.5)
                + &quad("leaf-door", o.b - off - dir * reach, o.b - off, 1.5)
        }
        OpeningKind::Window => {
            quad("window", o.a, o.b, half) + &quad("glass", o.a, o.b, (half * 0.28).max(1.0))
        }
        OpeningKind::Passage => String::new(),
    }
}

pub(super) enum Fixture {
    Toilet,
    Tub,
    Vanity,
    Fridge,
    /// Where the sink and the hob sit along it, from its middle.
    Counter {
        sink: Option<f32>,
        hob: Option<f32>,
    },
}

/// Its back is up (-y) before turning. A toilet is `long` from back to front, the others from side to side.
pub(super) struct BuiltIn {
    pub what: Fixture,
    pub center: Point,
    /// Quarter turns clockwise.
    pub turn: u8,
    pub long: f32,
    pub short: f32,
}

/// Names the blocked spots by their size and the room they sit in.
pub(super) fn built_ins(plan: &Plan) -> Vec<BuiltIn> {
    let mut kitchen = Kitchen::default();
    let mut order: Vec<&Rect> = plan.blocked.iter().collect();
    order.sort_by(|a, b| (b.width() * b.height()).total_cmp(&(a.width() * a.height())));
    let find = |b: &Rect| plan.rooms.iter().find(|r| r.contains(b.center()));
    order.into_iter().map(|b| built_in(b, find(b), &mut kitchen)).collect()
}

/// Counters, tubs and other built-ins, dressed by the room they sit in.
pub(super) fn fixtures(plan: &Plan) -> String {
    built_ins(plan).iter().map(fixture).collect()
}

#[derive(Default)]
struct Kitchen {
    sink: bool,
    hob: bool,
    fridge: bool,
}

/// Quarter turns that put the back of a fixture against the nearest wall of its room.
fn backing(b: &Rect, room: Option<&Room>, along: bool) -> u8 {
    let Some(r) = room.map(Room::bounds) else { return if along { 0 } else { 3 } };
    let gaps = [b.min.y - r.min.y, r.max.x - b.max.x, r.max.y - b.max.y, b.min.x - r.min.x];
    let choices = if along { [0, 2] } else { [1, 3] };
    if gaps[choices[0]] <= gaps[choices[1]] { choices[0] as u8 } else { choices[1] as u8 }
}

fn built_in(b: &Rect, room: Option<&Room>, kitchen: &mut Kitchen) -> BuiltIn {
    let kind = room.map_or(RoomKind::Other, |r| r.kind);
    let (w, h) = (b.width(), b.height());
    let (long, short) = (w.max(h), w.min(h));
    let toilet = kind == RoomKind::Bathroom && (50.0..80.0).contains(&long) && short < 48.0;
    let turn = backing(b, room, (w >= h) != toilet);
    let cooks = matches!(kind, RoomKind::Kitchen | RoomKind::Living | RoomKind::Dining);
    let what = match kind {
        _ if toilet => Fixture::Toilet,
        RoomKind::Bathroom if long > 115.0 && short > 55.0 => Fixture::Tub,
        RoomKind::Bathroom => Fixture::Vanity,
        _ if cooks && short > 55.0 && long < 95.0 && !kitchen.fridge => {
            kitchen.fridge = true;
            Fixture::Fridge
        }
        _ if cooks && long > 95.0 && short > 45.0 => {
            let (both, had_sink) = (long > 160.0, kitchen.sink);
            let sink = (!had_sink).then_some(if both { -long * 0.2 } else { 0.0 });
            let hob = (!kitchen.hob && (both || had_sink)).then_some(if both {
                long * 0.24
            } else {
                0.0
            });
            kitchen.sink = true;
            kitchen.hob |= hob.is_some();
            Fixture::Counter { sink, hob }
        }
        _ => Fixture::Counter { sink: None, hob: None },
    };
    BuiltIn { what, center: b.center(), turn, long, short }
}

fn fixture(b: &BuiltIn) -> String {
    let BuiltIn { center: c, turn, long, short, .. } = *b;
    let rect = |class: &str, x: f32, y: f32, w: f32, h: f32, r: f32| {
        let (x, y) = (x - w / 2.0, y - h / 2.0);
        format!(
            r#"<rect class="{class}" x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" rx="{r:.1}"/>"#
        )
    };
    let oval = |class: &str, x: f32, y: f32, rx: f32, ry: f32| {
        format!(r#"<ellipse class="{class}" cx="{x:.1}" cy="{y:.1}" rx="{rx:.1}" ry="{ry:.1}"/>"#)
    };
    let tap = |x: f32, y: f32| {
        format!(r#"<path class="tap" d="M{:.1} {y:.1}h10M{x:.1} {y:.1}v9"/>"#, x - 5.0)
    };
    let slab = rect("counter", 0.0, 0.0, long, short, 1.5)
        + &rect("stone", 0.0, 0.0, long, short, 1.5)
        + &format!(
            r#"<path class="counter-edge" d="M{:.1} {:.1}H{:.1}"/>"#,
            -long / 2.0,
            short / 2.0 - 3.5,
            long / 2.0
        );
    let inner = match b.what {
        Fixture::Toilet => {
            rect("counter", 0.0, -long / 2.0 + 9.0, short, 18.0, 3.0)
                + &rect("counter-edge", 0.0, -long / 2.0 + 9.0, 9.0, 4.0, 2.0)
                + &oval("counter", 0.0, 8.0, short * 0.44, long / 2.0 - 9.0)
                + &oval("basin", 0.0, 9.0, short * 0.3, long / 2.0 - 17.0)
        }
        Fixture::Tub => {
            rect("counter", 0.0, 0.0, long, short, 4.0)
                + &rect("basin", 0.0, 0.0, long - 16.0, short - 16.0, 24.0)
                + &rect("counter-edge", 4.0, 0.0, long - 34.0, short - 30.0, 20.0)
                + &oval("ring", -long / 2.0 + 26.0, 0.0, 2.6, 2.6)
                + &format!(r#"<path class="tap" d="M{0:.1} -6v12M{0:.1} 0h9"/>"#, -long / 2.0 + 5.0)
        }
        Fixture::Vanity => {
            let ry = short * 0.3;
            slab + &oval("basin", 0.0, 3.0, (long * 0.3).min(25.0), ry)
                + &oval("ring", 0.0, 4.0, 2.0, 2.0)
                + &tap(0.0, -short / 2.0 + 5.0)
        }
        Fixture::Fridge => {
            rect("counter", 0.0, 0.0, long, short, 3.0)
                + &format!(
                    r#"<path class="ln" d="M{0:.1} {1:.1}H{2:.1}M0 {1:.1}V{3:.1}"/>"#,
                    -long / 2.0,
                    short / 2.0 - 7.0,
                    long / 2.0,
                    short / 2.0
                )
                + &format!(
                    r#"<path class="tap" d="M-5 {0:.1}h-12M5 {0:.1}h12"/>"#,
                    short / 2.0 - 3.0
                )
        }
        Fixture::Counter { sink, hob } => {
            let mut s = slab;
            if let Some(x) = sink {
                s += &rect("basin", x, 3.0, 50.0, short * 0.6, 5.0);
                s += &oval("ring", x, 4.0, 2.4, 2.4);
                s += &tap(x, -short / 2.0 + 6.0);
            }
            if let Some(x) = hob {
                s += &rect("hob", x, 0.0, 58.0, short * 0.8, 3.0);
                for (dx, dy, r) in
                    [(-14.0, -11.0, 8.5), (14.0, -11.0, 6.5), (-14.0, 11.0, 6.5), (14.0, 11.0, 8.5)]
                {
                    s += &oval("ring", x + dx, dy, r, r);
                    s += &oval("ring", x + dx, dy, r * 0.45, r * 0.45);
                }
            }
            s
        }
    };
    format!(
        r#"<g transform="translate({:.1} {:.1}) rotate({})">{inner}</g>"#,
        c.x,
        c.y,
        u32::from(turn) * 90
    )
}

/// Everything but furniture, ready to put inside an `<svg>` that also holds `DEFS`.
pub fn plan(plan: &Plan) -> String {
    [floors(plan), fixtures(plan), walls(plan), openings(plan)].concat()
}

/// Where a `w` by `h` label fits between what stands in a room, close to its middle.
pub fn free_spot(room: &Room, taken: &[Rect], (w, h): (f32, f32)) -> Option<Point> {
    let (b, steps) = (room.bounds(), 24);
    let free = |p: Point| {
        let label = Rect::centered(p, w, h);
        let ends =
            [label.min, label.max, pt(label.min.x, label.max.y), pt(label.max.x, label.min.y)];
        ends.iter().all(|&e| room.contains(e)) && taken.iter().all(|t| t.overlap(&label) == 0.0)
    };
    (1..steps)
        .flat_map(|i| (1..steps).map(move |j| (i, j)))
        .map(|(i, j)| {
            let part = |n: i32| n as f32 / steps as f32;
            b.min + pt(b.width() * part(i), b.height() * part(j))
        })
        .filter(|&p| free(p))
        .min_by(|p, q| p.distance(b.center()).total_cmp(&q.distance(b.center())))
}

/// Somewhere inside the room with space around it, for a label.
pub fn label_spot(plan: &Plan, room: &Room) -> Point {
    let b = room.bounds();
    let n = room.outline.len();
    let clearance = |p: Point| {
        if !room.contains(p) {
            return -1.0;
        }
        (0..n)
            .map(|i| {
                let (a, b) = (room.outline[i], room.outline[(i + 1) % n]);
                let q = p.distance_to_segment(a, b);
                if (a.x - b.x).abs() < (a.y - b.y).abs() { q } else { q * 1.8 }
            })
            .chain(plan.blocked.iter().map(|r| {
                let gap = |v: f32, lo: f32, hi: f32| (lo - v).max(v - hi).max(0.0);
                pt(gap(p.x, r.min.x, r.max.x), gap(p.y, r.min.y, r.max.y) * 1.8).length()
            }))
            .fold(f32::INFINITY, f32::min)
    };
    let mut best = (clearance(b.center()) * 1.15 + 1.0, b.center());
    for i in 1..16 {
        for j in 1..16 {
            let p = b.min + pt(b.width() * i as f32 / 16.0, b.height() * j as f32 / 16.0);
            let c = clearance(p);
            if c > best.0 {
                best = (c, p);
            }
        }
    }
    best.1
}

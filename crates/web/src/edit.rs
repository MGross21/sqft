use crate::draw::host;
use sqft_engine::{Opening, OpeningKind, Plan, Point, Rect, Wall, geometry::pt};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Room,
    Wall,
    Opening(OpeningKind),
    BuiltIn,
    Erase,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Opening(usize),
    /// A stretch between two junctions.
    Wall(usize, Point, Point),
    BuiltIn(usize),
    Room(usize),
}

const NEW_WALL: f32 = 12.0;

fn cross(a: Point, b: Point) -> f32 {
    a.x * b.y - a.y * b.x
}

pub fn wall_thickness(plan: &Plan) -> f32 {
    let mut all: Vec<f32> = plan.walls.iter().map(|w| w.thickness).collect();
    all.sort_by(f32::total_cmp);
    all.get(all.len() / 2).copied().unwrap_or(NEW_WALL)
}

pub fn hit(plan: &Plan, p: Point, slack: f32) -> Option<Hit> {
    let opening = plan
        .openings
        .iter()
        .enumerate()
        .map(|(i, o)| (i, p.distance_to_segment(o.a, o.b)))
        .filter(|(i, d)| {
            let half =
                host(plan, &plan.openings[*i]).map_or(0.0, |w| plan.walls[w].thickness / 2.0);
            *d < half + slack
        })
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((i, _)) = opening {
        return Some(Hit::Opening(i));
    }
    let wall = plan
        .walls
        .iter()
        .enumerate()
        .map(|(i, w)| (i, p.distance_to_segment(w.a, w.b) - w.thickness / 2.0))
        .filter(|(_, d)| *d < slack)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((i, _)) = wall {
        let (a, b) = stretch(plan, i, p);
        return Some(Hit::Wall(i, a, b));
    }
    if let Some(i) = plan.blocked.iter().position(|b| b.contains(p)) {
        return Some(Hit::BuiltIn(i));
    }
    plan.room_at(p).map(Hit::Room)
}

fn stretch(plan: &Plan, index: usize, p: Point) -> (Point, Point) {
    let w = plan.walls[index];
    let (dir, len) = ((w.b - w.a).unit(), w.a.distance(w.b));
    let at = (p - w.a).dot(dir).clamp(0.0, len);
    let (mut from, mut to) = (0.0, len);
    for (i, o) in plan.walls.iter().enumerate() {
        let other = (o.b - o.a).unit();
        let turn = cross(dir, other);
        if i == index || turn.abs() < 0.2 {
            continue;
        }
        let t = cross(o.a - w.a, other) / turn;
        let meets = (w.a + dir * t).distance_to_segment(o.a, o.b) < w.thickness / 2.0 + 2.0;
        if meets && t > 5.0 && t < len - 5.0 {
            if t <= at { from = f32::max(from, t) } else { to = f32::min(to, t) }
        }
    }
    (w.a + dir * from, w.a + dir * to)
}

pub fn erase(plan: &mut Plan, hit: Hit) {
    match hit {
        Hit::Opening(i) => {
            plan.openings.remove(i);
        }
        Hit::BuiltIn(i) => {
            plan.blocked.remove(i);
        }
        Hit::Wall(i, a, b) => {
            let w = plan.walls[i];
            let inside = |o: &Opening| ((o.a + o.b) * 0.5).distance_to_segment(a, b) < w.thickness;
            let gone: Vec<bool> = plan
                .openings
                .iter()
                .map(|o| o.kind != OpeningKind::Passage && host(plan, o) == Some(i) && inside(o))
                .collect();
            let mut gone = gone.into_iter();
            plan.openings.retain(|_| gone.next() != Some(true));
            plan.walls.remove(i);
            for (from, to) in [(w.a, a), (b, w.b)] {
                if from.distance(to) > 5.0 {
                    plan.walls.push(Wall { a: from, b: to, ..w });
                }
            }
        }
        Hit::Room(_) => return,
    }
    plan.find_rooms();
}

/// Pulls a point onto nearby wall ends and centrelines, and keeps lines from `start` square.
pub fn snap(plan: &Plan, p: Point, start: Option<Point>, slack: f32) -> Point {
    let ends = plan.walls.iter().flat_map(|w| [w.a, w.b]).chain(start);
    let near = |v: f32, of: &dyn Fn(Point) -> f32| {
        let best = ends.clone().map(of).min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs()));
        best.filter(|b| (b - v).abs() < slack).unwrap_or_else(|| (v / 5.0).round() * 5.0)
    };
    pt(near(p.x, &|e| e.x), near(p.y, &|e| e.y))
}

pub fn square(start: Point, p: Point) -> Point {
    let d = p - start;
    if d.y.abs() < d.x.abs() * 0.18 {
        pt(p.x, start.y)
    } else if d.x.abs() < d.y.abs() * 0.18 {
        pt(start.x, p.y)
    } else {
        p
    }
}

/// Adds only the parts of the wall that are not already there.
pub fn add_wall(plan: &mut Plan, a: Point, b: Point) {
    let (dir, len) = ((b - a).unit(), a.distance(b));
    if len < 10.0 {
        return;
    }
    let mut taken: Vec<(f32, f32)> = plan
        .walls
        .iter()
        .filter(|w| cross((w.b - w.a).unit(), dir).abs() < 0.02 && cross(w.a - a, dir).abs() < 4.0)
        .map(|w| {
            let (s, t) = ((w.a - a).dot(dir), (w.b - a).dot(dir));
            (s.min(t), s.max(t))
        })
        .collect();
    taken.sort_by(|x, y| x.0.total_cmp(&y.0));
    taken.push((len, len));
    let (mut at, thickness) = (0.0, wall_thickness(plan));
    for (s, t) in taken {
        let end = s.min(len);
        if end - at > 5.0 {
            plan.walls.push(Wall { a: a + dir * at, b: a + dir * end, thickness });
        }
        at = f32::max(at, t);
    }
}

pub fn add_room(plan: &mut Plan, a: Point, b: Point) {
    if (a.x - b.x).abs() < 40.0 || (a.y - b.y).abs() < 40.0 {
        return;
    }
    let corners = [a, pt(b.x, a.y), b, pt(a.x, b.y)];
    for i in 0..4 {
        add_wall(plan, corners[i], corners[(i + 1) % 4]);
    }
}

pub const fn opening_width(kind: OpeningKind) -> f32 {
    match kind {
        OpeningKind::Door => 81.0,
        OpeningKind::Sliding => 150.0,
        OpeningKind::Window => 120.0,
        OpeningKind::Passage => 100.0,
    }
}

pub fn opening_at(plan: &Plan, kind: OpeningKind, p: Point, slack: f32) -> Option<Opening> {
    let w = plan
        .walls
        .iter()
        .min_by(|a, b| p.distance_to_segment(a.a, a.b).total_cmp(&p.distance_to_segment(b.a, b.b)))
        .filter(|w| p.distance_to_segment(w.a, w.b) < w.thickness / 2.0 + slack)?;
    let (dir, len) = ((w.b - w.a).unit(), w.a.distance(w.b));
    let half = (opening_width(kind) / 2.0).min(len / 2.0 - w.thickness);
    if half < 20.0 {
        return None;
    }
    let edge = half + w.thickness / 2.0;
    let mid = w.a + dir * (p - w.a).dot(dir).clamp(edge, len - edge);
    let right = cross(dir, p - w.a) > 0.0;
    Some(Opening { kind, a: mid - dir * half, b: mid + dir * half, swings_right: right })
}

/// Cycles a door through its four hinge and swing positions.
pub const fn flip(o: &mut Opening) {
    if !o.swings_right {
        (o.a, o.b) = (o.b, o.a);
    }
    o.swings_right = !o.swings_right;
}

pub fn resize_opening(o: &mut Opening, width: f32) {
    let (mid, dir) = ((o.a + o.b) * 0.5, (o.b - o.a).unit());
    (o.a, o.b) = (mid - dir * (width / 2.0), mid + dir * (width / 2.0));
}

pub fn add_built_in(plan: &mut Plan, a: Point, b: Point) {
    let r = Rect::around([a, b]);
    if r.width() > 15.0 && r.height() > 15.0 {
        plan.blocked.push(r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair() -> Plan {
        let mut plan = Plan::default();
        add_room(&mut plan, pt(0.0, 0.0), pt(400.0, 300.0));
        add_room(&mut plan, pt(400.0, 0.0), pt(700.0, 300.0));
        plan.find_rooms();
        plan
    }

    #[test]
    fn neighbouring_rooms_share_a_wall() {
        let plan = pair();
        assert_eq!(plan.walls.len(), 7);
        assert_eq!(plan.rooms.len(), 2);
    }

    #[test]
    fn a_door_goes_with_its_wall() {
        let mut plan = pair();
        let door = opening_at(&plan, OpeningKind::Door, pt(395.0, 150.0), 10.0).unwrap();
        plan.openings.push(door);
        let wall = hit(&plan, pt(400.0, 20.0), 5.0).unwrap();
        assert!(matches!(wall, Hit::Wall(..)));
        erase(&mut plan, wall);
        assert!(plan.openings.is_empty());
        assert_eq!(plan.rooms.len(), 1);
    }

    #[test]
    fn erasing_stops_at_junctions() {
        let mut plan = Plan::default();
        add_room(&mut plan, pt(0.0, 0.0), pt(800.0, 300.0));
        add_wall(&mut plan, pt(300.0, 0.0), pt(300.0, 300.0));
        let Some(Hit::Wall(_, a, b)) = hit(&plan, pt(500.0, 0.0), 5.0) else { panic!() };
        assert_eq!((a.x.min(b.x), a.x.max(b.x)), (300.0, 800.0));
    }

    #[test]
    fn a_door_flips_four_ways() {
        let mut o = Opening {
            kind: OpeningKind::Door,
            a: pt(0.0, 0.0),
            b: pt(80.0, 0.0),
            swings_right: true,
        };
        let start = o;
        let mut seen = Vec::new();
        for _ in 0..4 {
            seen.push((o.a.x, o.swings_right));
            flip(&mut o);
        }
        assert_eq!(o, start);
        seen.dedup();
        assert_eq!(seen.len(), 4, "{seen:?}");
    }
}

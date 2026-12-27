use super::raster::Grid;
use super::scale::{correction, first_guess};
use super::segment::{Class, Maps};
use super::text::Text;
use super::vector::{Drawing, Line, Part, spans};
use super::{Reading, ScaleSource};
use crate::geometry::{Point, Rect, polygon_area, pt};
use crate::plan::{Opening, OpeningKind, Plan, Room, RoomKind, Wall};

pub(super) fn assemble(mut drawing: Drawing, maps: &Maps, texts: &[Text]) -> Option<Reading> {
    let doors: Vec<f32> = drawing
        .lines
        .iter()
        .flat_map(|l| &l.parts)
        .filter(|p| p.kind == Some(OpeningKind::Door))
        .map(|p| p.to - p.from)
        .collect();
    let (mut k, mut scale) = first_guess(&doors, &beds(maps), drawing.bounds());
    let mut plan = build(&drawing.lines, maps, k);
    let placed = |k: f32| texts.iter().map(|t| (t.center() * k, t)).collect::<Vec<_>>();
    for _ in 0..2 {
        let mut parted = plan.clone();
        divide(&mut parted, &placed(k), &Hints::new(maps, k));
        if let Some(factor) = correction(&parted, &placed(k)) {
            k *= factor;
            scale = ScaleSource::Dimensions;
            plan = build(&drawing.lines, maps, k);
        }
    }
    if plan.rooms.is_empty() || plan.area() < 2.5e4 {
        return None;
    }
    let texts = placed(k);
    let hints = Hints::new(maps, k);
    plan = doorways(plan, &mut drawing.lines, maps, k);
    plan = thin_out(plan, &mut drawing.lines, maps, &hints);
    trim(&mut plan);
    drop_stubs(&mut plan);
    plan.blocked = hints.blocked(&plan);
    divide(&mut plan, &texts, &hints);
    name(&mut plan, &texts, &hints);
    plan.blocked.retain(|b| b.width() > 0.0 && b.height() > 0.0);
    Some(Reading { plan, scale })
}

/// Lengths of the beds that are drawn whole, in pixels.
fn beds(maps: &Maps) -> Vec<f32> {
    let groups = maps.class.map(|c| c == Class::Bed).groups();
    let long = |g: Vec<(usize, usize)>| {
        let r = Rect::around(g.iter().map(|&(x, y)| pt(x as f32, y as f32)));
        let (long, short) = (r.width().max(r.height()), r.width().min(r.height()));
        let whole = g.len() as f32 > 0.8 * long * short && (1.15..2.4).contains(&(long / short));
        (whole && g.len() > 150).then_some(long)
    };
    groups.into_iter().filter_map(long).collect()
}

/// Splits rooms at gaps in a wall that are as wide as a door.
fn doorways(mut plan: Plan, lines: &mut Vec<Line>, maps: &Maps, k: f32) -> Plan {
    let mut widths: Vec<f32> = lines.iter().map(|l| l.thickness).collect();
    widths.sort_by(f32::total_cmp);
    let usual = widths.get(widths.len() / 2).copied().unwrap_or(0.0);
    let gaps = spans(lines, usual, true);
    let wide = |l: &Line| (55.0..=150.0).contains(&(l.length() * k)) && l.thickness > 0.6 * usual;
    for gap in gaps.into_iter().filter(wide).take(10) {
        lines.push(gap);
        let split = build(lines, maps, k);
        let small = |p: &Plan| p.rooms.iter().filter(|r| r.area() < 1.2e4).count();
        if split.rooms.len() == plan.rooms.len() + 1 && small(&split) <= small(&plan) {
            plan = split;
        } else {
            lines.pop();
        }
    }
    plan
}

/// Takes out lines that only cut a strip or a fixture off a room: shelves, tub and counter edges.
fn thin_out(mut plan: Plan, lines: &mut Vec<Line>, maps: &Maps, hints: &Hints) -> Plan {
    const TRIES: usize = 8;
    let mut kept: Vec<Point> = Vec::new();
    for _ in 0..TRIES {
        let needless = plan.rooms.iter().find(|r| {
            let b = r.bounds();
            let strip = r.area() / b.width().max(b.height()) < 45.0;
            let solid = [Class::Bath, Class::Kitchen, Class::Fixture];
            let filled = || solid.iter().map(|c| hints.share(r, *c)).sum::<f32>() > 0.6;
            !kept.contains(&b.center()) && (strip || r.area() < 2e4 && filled())
        });
        let Some(room) = needless else { break };
        let b = room.bounds();
        kept.push(b.center());
        let near = |l: &Line| {
            let middle = (l.a + l.b) * (0.5 * hints.k);
            let side = (l.b - l.a).unit().turned(1) * (l.thickness * hints.k / 2.0 + 8.0);
            let sides = [plan.room_at(middle + side), plan.room_at(middle - side)];
            let inner = matches!(sides, [Some(p), Some(q)] if p != q);
            inner && b.grown(12.0).contains(middle) && l.parts.iter().all(|p| p.kind.is_none())
        };
        let mut edges: Vec<usize> = (0..lines.len()).filter(|&i| near(&lines[i])).collect();
        edges.sort_by(|&i, &j| lines[i].thickness.total_cmp(&lines[j].thickness));
        for i in edges.into_iter().take(2) {
            let line = lines.remove(i);
            let without = build(lines, maps, hints.k);
            if without.rooms.len() + 1 == plan.rooms.len() && without.area() >= plan.area() {
                plan = without;
                break;
            }
            lines.insert(i, line);
        }
    }
    plan
}

/// Drops walls and openings that border no room, and the ends of walls that run on past the last.
fn trim(plan: &mut Plan) {
    const STEP: f32 = 8.0;
    const OVERHANG: f32 = 40.0;
    let rooms = std::mem::take(&mut plan.rooms);
    let bordering = |a: Point, b: Point, half: f32| -> Option<(f32, f32)> {
        let d = (b - a).unit();
        let side = d.turned(1) * (half + 10.0);
        let length = a.distance(b);
        let steps = (length / STEP).ceil().max(1.0) as usize;
        let mut hits = (0..steps).map(|i| (i as f32 + 0.5) * length / steps as f32).filter(|&s| {
            let p = a + d * s;
            rooms.iter().any(|r| r.contains(p + side) || r.contains(p - side))
        });
        let first = hits.next()?;
        Some((first, hits.next_back().unwrap_or(first)))
    };
    plan.walls.retain_mut(|w| {
        let Some((from, to)) = bordering(w.a, w.b, w.thickness / 2.0) else { return false };
        let (d, length) = ((w.b - w.a).unit(), w.a.distance(w.b));
        let start = w.a;
        if from > OVERHANG {
            w.a = start + d * (from - STEP);
        }
        if length - to > OVERHANG {
            w.b = start + d * (to + STEP);
        }
        true
    });
    plan.openings.retain(|o| bordering(o.a, o.b, 15.0).is_some());
    plan.rooms = rooms;
}

/// Drops scraps of wall that hang free inside a room.
fn drop_stubs(plan: &mut Plan) {
    let walls = plan.walls.clone();
    let openings = &plan.openings;
    plan.walls.retain(|w| {
        let held = |end: Point| {
            let wall = |o: &&Wall| *o != w && end.distance_to_segment(o.a, o.b) < o.thickness;
            walls.iter().any(|o| wall(&o))
                || openings.iter().any(|o| end.distance_to_segment(o.a, o.b) < 12.0)
        };
        let length = w.a.distance(w.b);
        match (held(w.a), held(w.b)) {
            (true, true) => true,
            (false, false) => length > 150.0 || w.thickness > 25.0,
            _ => length >= 40.0,
        }
    });
}

fn build(lines: &[Line], maps: &Maps, k: f32) -> Plan {
    let mut plan = Plan::default();
    for line in lines {
        let d = (line.b - line.a).unit();
        let at = |s: f32| (line.a + d * s) * k;
        let parts = tidy(&line.parts, k);
        let open = |p: &&Part| p.kind == Some(OpeningKind::Passage);
        let lead = parts.iter().take_while(open).count();
        let tail = parts.iter().rev().take_while(open).count();
        if lead < parts.len() {
            plan.walls.push(Wall {
                a: at(parts[lead].from),
                b: at(parts[parts.len() - 1 - tail].to),
                thickness: (line.thickness * k).clamp(4.0, 60.0),
            });
        }
        for part in &parts {
            match part.kind {
                Some(OpeningKind::Door) => plan.openings.extend(doors(line, part, maps, k)),
                Some(kind) => plan.openings.push(Opening {
                    kind,
                    a: at(part.from),
                    b: at(part.to),
                    swings_right: false,
                }),
                None => {}
            }
        }
    }
    plan.find_rooms();
    plan.rooms.retain(|r| indoors(r, maps, k));
    plan
}

/// Folds openings too small to be real into the wall around them.
fn tidy(parts: &[Part], k: f32) -> Vec<Part> {
    let mut out: Vec<Part> = Vec::new();
    for part in parts {
        let least = match part.kind {
            Some(OpeningKind::Door | OpeningKind::Passage) => 42.0,
            Some(OpeningKind::Sliding) => 45.0,
            Some(OpeningKind::Window) => 25.0,
            None => 0.0,
        };
        let kind = part.kind.filter(|_| (part.to - part.from) * k >= least);
        match out.last_mut() {
            Some(last) if last.kind == kind => last.to = part.to,
            _ => out.push(Part { kind, ..*part }),
        }
    }
    out
}

fn indoors(room: &Room, maps: &Maps, k: f32) -> bool {
    let b = room.bounds();
    let (mut inside, mut all) = (0, 0);
    for i in 0..24 {
        for j in 0..24 {
            let u = pt((i as f32 + 0.5) / 24.0, (j as f32 + 0.5) / 24.0);
            let p = pt(b.min.x + b.width() * u.x, b.min.y + b.height() * u.y);
            if room.contains(p) {
                all += 1;
                let class = maps.class.get(p.x / k, p.y / k);
                inside += usize::from(class.is_some_and(|c| c != Class::Outside));
            }
        }
    }
    inside * 2 > all
}

/// Finds the hinge and swing of a door from the floor it sweeps. Wide doors may be a pair.
fn doors(line: &Line, part: &Part, maps: &Maps, k: f32) -> Vec<Opening> {
    const STEPS: usize = 16;
    let width = part.to - part.from;
    let d = (line.b - line.a).unit();
    let at = |s: f32| line.a + d * (part.from + s);
    let sweep = |side: Point| -> [f32; STEPS] {
        std::array::from_fn(|i| {
            let foot = at((i as f32 + 0.5) / STEPS as f32 * width) + side * (line.thickness / 2.0);
            let depth = |j: usize| (j as f32 + 0.5) / STEPS as f32 * width * 1.1;
            let covered = (0..STEPS)
                .filter(|&j| {
                    let p = foot + side * depth(j);
                    maps.swing.get(p.x, p.y).is_some_and(|v| v > 0.5)
                })
                .count();
            covered as f32 / STEPS as f32 * 1.1
        })
    };
    let right = sweep(d.turned(1));
    let left = sweep(d.turned(3));
    let mass = |s: &[f32]| s.iter().sum::<f32>() / STEPS as f32;
    let swings_right = mass(&right) >= mass(&left);
    let reach = if swings_right { right } else { left };
    let leaf = |hinge: f32, tip: f32| Opening {
        kind: OpeningKind::Door,
        a: at(hinge) * k,
        b: at(tip) * k,
        swings_right: swings_right == (tip > hinge),
    };
    if mass(&reach) < 0.12 {
        let kind = if width * k > 170.0 { OpeningKind::Sliding } else { OpeningKind::Door };
        return vec![Opening { kind, ..leaf(0.0, width) }];
    }
    let (first, second) = reach.split_at(STEPS / 2);
    let tallest = reach.iter().copied().fold(0.0, f32::max);
    let (outer, inner) = (reach[1] + reach[STEPS - 2], reach[7] + reach[8]);
    if width * k > 95.0 && tallest < 0.72 && outer > 1.3 * inner {
        return vec![leaf(0.0, width / 2.0), leaf(width, width / 2.0)];
    }
    vec![if mass(first) >= mass(second) { leaf(0.0, width) } else { leaf(width, 0.0) }]
}

/// What the picture shows standing in the rooms.
struct Hints {
    fixed: Vec<(Class, Rect)>,
    class: Grid<Class>,
    k: f32,
}

impl Hints {
    fn new(maps: &Maps, k: f32) -> Self {
        let mut fixed = Vec::new();
        for class in [Class::Kitchen, Class::Bath, Class::Fixture] {
            for group in maps.class.map(|c| c == class).groups() {
                if group.len() as f32 * k * k < 900.0 {
                    continue;
                }
                fixed.extend(cover(&group, k).into_iter().map(|r| (class, r)));
            }
        }
        Self { fixed, class: maps.class.clone(), k }
    }

    /// Fixtures inside rooms, pushed up against walls they nearly touch.
    fn blocked(&self, plan: &Plan) -> Vec<Rect> {
        let mut out = Vec::new();
        for &(_, mut r) in &self.fixed {
            if plan.room_at(r.center()).is_none() {
                continue;
            }
            for w in &plan.walls {
                let half = w.thickness / 2.0;
                let near = |v: f32, face: f32| (v - face).abs() < 14.0;
                if (w.a.x - w.b.x).abs() < 0.5 {
                    let (lo, hi) = (w.a.y.min(w.b.y), w.a.y.max(w.b.y));
                    if r.min.y < hi && r.max.y > lo {
                        if near(r.min.x, w.a.x + half) {
                            r.min.x = w.a.x + half;
                        }
                        if near(r.max.x, w.a.x - half) {
                            r.max.x = w.a.x - half;
                        }
                    }
                } else if (w.a.y - w.b.y).abs() < 0.5 {
                    let (lo, hi) = (w.a.x.min(w.b.x), w.a.x.max(w.b.x));
                    if r.min.x < hi && r.max.x > lo {
                        if near(r.min.y, w.a.y + half) {
                            r.min.y = w.a.y + half;
                        }
                        if near(r.max.y, w.a.y - half) {
                            r.max.y = w.a.y - half;
                        }
                    }
                }
            }
            out.push(r);
        }
        out
    }

    /// Share of a room's floor that shows each class.
    fn share(&self, room: &Room, class: Class) -> f32 {
        let b = room.bounds();
        let (mut hits, mut all) = (0f32, 0f32);
        for i in 0..40 {
            for j in 0..40 {
                let u = pt((i as f32 + 0.5) / 40.0, (j as f32 + 0.5) / 40.0);
                let p = pt(b.min.x + b.width() * u.x, b.min.y + b.height() * u.y);
                if room.contains(p) {
                    all += 1.0;
                    let seen = self.class.get(p.x / self.k, p.y / self.k);
                    hits += f32::from(u8::from(seen == Some(class)));
                }
            }
        }
        hits / all.max(1.0)
    }
}

/// Covers a group of pixels with a few rectangles, in centimetres.
fn cover(group: &[(usize, usize)], k: f32) -> Vec<Rect> {
    let x0 = group.iter().map(|p| p.0).min().unwrap_or(0);
    let y0 = group.iter().map(|p| p.1).min().unwrap_or(0);
    let x1 = group.iter().map(|p| p.0).max().unwrap_or(0) + 1;
    let y1 = group.iter().map(|p| p.1).max().unwrap_or(0) + 1;
    let mut mask = Grid::new(x1 - x0, y1 - y0, false);
    for &(x, y) in group {
        mask.set(x - x0, y - y0, true);
    }
    let mut out = Vec::new();
    while let Some((a, b, c, d)) = mask.largest_rect() {
        let (w, h) = ((c - a) as f32 * k, (d - b) as f32 * k);
        if w * h < 900.0 || out.len() >= 8 {
            break;
        }
        for y in b..d {
            for x in a..c {
                mask.set(x, y, false);
            }
        }
        if w.min(h) >= 18.0 {
            let min = pt((x0 + a) as f32, (y0 + b) as f32) * k;
            out.push(Rect { min, max: min + pt(w, h) });
        }
    }
    out
}

/// Splits open-plan spaces that carry several room names.
fn divide(plan: &mut Plan, texts: &[(Point, &Text)], hints: &Hints) {
    let mut lines = Vec::new();
    for room in &plan.rooms {
        let mut names: Vec<(Point, RoomKind)> = Vec::new();
        for (at, text) in texts {
            let Some(kind) = text.kind() else { continue };
            let open = !matches!(kind, RoomKind::Closet | RoomKind::Bathroom | RoomKind::Balcony);
            if open && room.contains(*at) && names.iter().all(|n| n.1 != kind) {
                names.push((*at, kind));
            }
        }
        split(&room.outline, &names, hints, &mut lines);
    }
    if lines.is_empty() {
        return;
    }
    plan.openings.extend(lines.into_iter().map(|(a, b)| Opening {
        kind: OpeningKind::Passage,
        a,
        b,
        swings_right: false,
    }));
    let before = plan.rooms.clone();
    plan.find_rooms();
    plan.rooms.retain(|r| {
        let b = r.bounds();
        before.iter().any(|o| o.bounds().overlap(&b) > 0.5 * b.width() * b.height())
    });
}

fn split(
    outline: &[Point],
    names: &[(Point, RoomKind)],
    hints: &Hints,
    out: &mut Vec<(Point, Point)>,
) {
    if names.len() < 2 {
        return;
    }
    let mut cuts: Vec<(f32, bool, f32)> = Vec::new();
    for p in outline {
        cuts.extend([(p.x, true, 0.0), (p.y, false, 0.0)]);
    }
    for (i, a) in names.iter().enumerate() {
        for b in &names[..i] {
            let mid = (a.0 + b.0) * 0.5;
            cuts.extend([(mid.x, true, 120.0), (mid.y, false, 120.0)]);
        }
    }
    let kitchen = names.iter().find(|n| n.1 == RoomKind::Kitchen);
    let mut best: Option<(f32, Cut)> = None;
    for (at, vertical, penalty) in cuts {
        for nudge in [-1.0, 1.0] {
            for cut in chords(outline, at + nudge, vertical) {
                let sides = names.iter().filter(|n| within(&cut.one, n.0)).count();
                if sides == 0 || sides == names.len() {
                    continue;
                }
                if polygon_area(&cut.one).min(polygon_area(&cut.two)) < 2.5e4 {
                    continue;
                }
                let mut cost = cut.a.distance(cut.b) + penalty;
                for n in names {
                    cost += 3.0 * (50.0 - n.0.distance_to_segment(cut.a, cut.b)).max(0.0);
                }
                if let Some(home) = kitchen {
                    let side = within(&cut.one, home.0);
                    for (class, r) in &hints.fixed {
                        let c = r.center();
                        let here = within(&cut.one, c) || within(&cut.two, c);
                        if *class == Class::Kitchen && here && within(&cut.one, c) != side {
                            cost += 200.0;
                        }
                    }
                }
                if best.as_ref().is_none_or(|b| cost < b.0) {
                    best = Some((cost, cut));
                }
            }
        }
    }
    let Some((_, cut)) = best else { return };
    out.push((cut.a, cut.b));
    for side in [&cut.one, &cut.two] {
        let mine: Vec<_> = names.iter().copied().filter(|n| within(side, n.0)).collect();
        split(side, &mine, hints, out);
    }
}

fn within(outline: &[Point], p: Point) -> bool {
    crate::geometry::inside_polygon(outline, p)
}

struct Cut {
    a: Point,
    b: Point,
    one: Vec<Point>,
    two: Vec<Point>,
}

/// Every way an axis-aligned line crosses an outline, with the two halves it leaves.
fn chords(outline: &[Point], at: f32, vertical: bool) -> Vec<Cut> {
    let n = outline.len();
    let mut hits: Vec<(f32, usize)> = (0..n)
        .filter_map(|i| {
            let (a, b) = (outline[i], outline[(i + 1) % n]);
            let ((au, av), (bu, bv)) =
                if vertical { ((a.x, a.y), (b.x, b.y)) } else { ((a.y, a.x), (b.y, b.x)) };
            ((au > at) != (bu > at)).then_some((av + (bv - av) * (at - au) / (bu - au), i))
        })
        .collect();
    hits.sort_by(|p, q| p.0.total_cmp(&q.0));
    let mut out = Vec::new();
    for &[first, last] in hits.as_chunks::<2>().0 {
        let point = |v: f32| if vertical { pt(at, v) } else { pt(v, at) };
        let (a, b) = (point(first.0), point(last.0));
        let (i, j) = (first.1, last.1);
        let walk = |from: Point, i: usize, to: Point, j: usize| {
            let mut side = vec![from];
            let mut at = i;
            while at != j {
                at = (at + 1) % n;
                side.push(outline[at]);
            }
            side.push(to);
            side
        };
        out.push(Cut { a, b, one: walk(a, i, b, j), two: walk(b, j, a, i) });
    }
    out
}

fn name(plan: &mut Plan, texts: &[(Point, &Text)], hints: &Hints) {
    let mut named = vec![false; plan.rooms.len()];
    for (i, room) in plan.rooms.iter_mut().enumerate() {
        let mut found: Vec<RoomKind> = texts
            .iter()
            .filter(|(at, _)| room.contains(*at))
            .filter_map(|(_, text)| text.kind())
            .collect();
        // A closet's name often spills into the room beside it.
        let large = room.area() > 6e4;
        found.sort_by_key(|k| large && matches!(k, RoomKind::Closet | RoomKind::Bathroom));
        if let Some(&kind) = found.first() {
            (room.kind, named[i]) = (kind, !(large && kind == RoomKind::Closet));
        }
    }
    let kinds: Vec<RoomKind> = (0..plan.rooms.len())
        .map(|i| {
            let kind = if named[i] { RoomKind::Other } else { guess(plan, i, hints) };
            if kind == RoomKind::Other { plan.rooms[i].kind } else { kind }
        })
        .collect();
    for (room, kind) in plan.rooms.iter_mut().zip(kinds) {
        room.kind = kind;
    }
    let living = |r: &Room| matches!(r.kind, RoomKind::Living);
    if !plan.rooms.iter().any(living) {
        let open = (0..plan.rooms.len())
            .filter(|&i| !named[i] && plan.rooms[i].area() > 9e4)
            .max_by(|&a, &b| plan.rooms[a].area().total_cmp(&plan.rooms[b].area()));
        if let Some(i) = open {
            plan.rooms[i].kind = RoomKind::Living;
        }
    }
}

fn guess(plan: &Plan, i: usize, hints: &Hints) -> RoomKind {
    let room = &plan.rooms[i];
    let square_metres = room.area() / 1e4;
    let b = room.bounds();
    let narrow = b.width().min(b.height());
    let near = b.grown(25.0);
    let count = |kinds: &[OpeningKind]| {
        let here = |o: &&Opening| kinds.contains(&o.kind) && near.contains((o.a + o.b) * 0.5);
        plan.openings.iter().filter(here).count()
    };
    let share = |class| hints.share(room, class) * square_metres;
    if share(Class::Bath) > 0.25 && square_metres < 16.0 {
        return RoomKind::Bathroom;
    }
    if share(Class::Bed) > 0.8 {
        return if share(Class::Kitchen) > 0.8 { RoomKind::Living } else { RoomKind::Bedroom };
    }
    if share(Class::Kitchen) > 0.6 {
        return if square_metres > 22.0 { RoomKind::Living } else { RoomKind::Kitchen };
    }
    if share(Class::Sofa) > 0.7 {
        return RoomKind::Living;
    }
    let ways = count(&[OpeningKind::Door, OpeningKind::Sliding, OpeningKind::Passage]);
    let windows = count(&[OpeningKind::Window]);
    if square_metres < 3.6 && windows == 0 && ways <= 1 || square_metres < 1.6 {
        return RoomKind::Closet;
    }
    if windows == 0 && ways >= 2 && (narrow < 200.0 || square_metres < 9.0) {
        return RoomKind::Hall;
    }
    if (7.0..=24.0).contains(&square_metres) && narrow > 210.0 {
        return RoomKind::Bedroom;
    }
    if square_metres > 24.0 { RoomKind::Living } else { RoomKind::Other }
}

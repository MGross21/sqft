use crate::geometry::{Point, Rect, inside_polygon, polygon_area, pt};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wall {
    pub a: Point,
    pub b: Point,
    pub thickness: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpeningKind {
    Door,
    /// Slides or folds, so it needs no swing space.
    Sliding,
    Window,
    /// A gap, or the imaginary line that splits an open-plan space into rooms.
    Passage,
}

/// Lies along a wall's centreline and cuts it, except for a `Passage` which may stand alone.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Opening {
    pub kind: OpeningKind,
    pub a: Point,
    pub b: Point,
    /// Doors hinge at `a`; true swings towards the right of a→b (clockwise from a→b on screen).
    #[serde(default)]
    pub swings_right: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomKind {
    Living,
    Bedroom,
    Kitchen,
    Dining,
    Bathroom,
    Office,
    Hall,
    Closet,
    Balcony,
    #[default]
    Other,
}

impl RoomKind {
    pub const ALL: [RoomKind; 10] = [
        RoomKind::Living,
        RoomKind::Bedroom,
        RoomKind::Kitchen,
        RoomKind::Dining,
        RoomKind::Bathroom,
        RoomKind::Office,
        RoomKind::Hall,
        RoomKind::Closet,
        RoomKind::Balcony,
        RoomKind::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            RoomKind::Living => "Living room",
            RoomKind::Bedroom => "Bedroom",
            RoomKind::Kitchen => "Kitchen",
            RoomKind::Dining => "Dining room",
            RoomKind::Bathroom => "Bathroom",
            RoomKind::Office => "Office",
            RoomKind::Hall => "Hall",
            RoomKind::Closet => "Closet",
            RoomKind::Balcony => "Balcony",
            RoomKind::Other => "Room",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Room {
    pub kind: RoomKind,
    pub outline: Vec<Point>,
}

impl Room {
    pub fn area(&self) -> f32 {
        polygon_area(&self.outline)
    }

    pub fn bounds(&self) -> Rect {
        Rect::around(self.outline.iter().copied())
    }

    pub fn contains(&self, p: Point) -> bool {
        inside_polygon(&self.outline, p)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub walls: Vec<Wall>,
    pub openings: Vec<Opening>,
    pub rooms: Vec<Room>,
    /// Floor taken by counters, tubs, columns and the like.
    #[serde(default)]
    pub blocked: Vec<Rect>,
}

const CELL: f32 = 2.5;
const MIN_ROOM_AREA: f32 = 4_000.0;
const SOLID: u32 = u32::MAX;

impl Plan {
    pub fn area(&self) -> f32 {
        self.rooms.iter().map(Room::area).sum()
    }

    pub fn bounds(&self) -> Rect {
        let walls = self.walls.iter().flat_map(|w| [w.a, w.b]);
        Rect::around(walls.chain(self.rooms.iter().flat_map(|r| r.outline.iter().copied())))
    }

    pub fn room_at(&self, p: Point) -> Option<usize> {
        self.rooms.iter().position(|r| r.contains(p))
    }

    pub fn rescale(&mut self, k: f32) {
        for w in &mut self.walls {
            (w.a, w.b, w.thickness) = (w.a * k, w.b * k, w.thickness * k);
        }
        for o in &mut self.openings {
            (o.a, o.b) = (o.a * k, o.b * k);
        }
        for p in self.rooms.iter_mut().flat_map(|r| &mut r.outline) {
            *p = *p * k;
        }
        for b in &mut self.blocked {
            (b.min, b.max) = (b.min * k, b.max * k);
        }
    }

    /// Recomputes `rooms` from walls and openings, keeping each old room's kind where it still applies.
    pub fn find_rooms(&mut self) {
        if self.walls.is_empty() {
            self.rooms.clear();
            return;
        }
        let ends = self.walls.iter().flat_map(|w| [w.a, w.b]);
        let bounds = Rect::around(ends.chain(self.openings.iter().flat_map(|o| [o.a, o.b])))
            .grown(20.0 * CELL);
        let origin = bounds.min;
        let (w, h) =
            ((bounds.width() / CELL).ceil() as usize, (bounds.height() / CELL).ceil() as usize);
        let mut grid = vec![0u32; w * h];

        let mut stroke = |a: Point, b: Point, half: f32, cap: f32| {
            let dir = (b - a).unit();
            let (a, b) = (a - dir * cap, b + dir * cap);
            let r = Rect::around([a, b]).grown(half + CELL);
            let clamp = |v: f32, hi: usize| (v / CELL).max(0.0).min(hi as f32) as usize;
            for y in clamp(r.min.y - origin.y, h)..clamp(r.max.y - origin.y + CELL, h) {
                for x in clamp(r.min.x - origin.x, w)..clamp(r.max.x - origin.x + CELL, w) {
                    let p = origin + pt((x as f32 + 0.5) * CELL, (y as f32 + 0.5) * CELL) - a;
                    let along = p.dot(dir);
                    let across = (p.x * dir.y - p.y * dir.x).abs();
                    if along >= 0.0 && along <= (b - a).length() && across <= half {
                        grid[y * w + x] = SOLID;
                    }
                }
            }
        };
        for wall in &self.walls {
            let half = (wall.thickness / 2.0).max(CELL * 0.75);
            stroke(wall.a, wall.b, half, half);
        }
        for o in &self.openings {
            stroke(o.a, o.b, CELL * 0.75, CELL * 2.0);
        }

        let mut labels = 0;
        let mut found = Vec::new();
        for start in 0..grid.len() {
            if grid[start] != 0 {
                continue;
            }
            labels += 1;
            let (mut queue, mut size) = (VecDeque::from([start]), 0usize);
            grid[start] = labels;
            while let Some(i) = queue.pop_front() {
                size += 1;
                let (x, y) = (i % w, i / w);
                let near = [
                    (x > 0).then(|| i - 1),
                    (x + 1 < w).then(|| i + 1),
                    (y > 0).then(|| i - w),
                    (y + 1 < h).then(|| i + w),
                ];
                for j in near.into_iter().flatten() {
                    if grid[j] == 0 {
                        grid[j] = labels;
                        queue.push_back(j);
                    }
                }
            }
            // The first region always touches the grid corner: it is outdoors.
            if labels > 1 && size as f32 * CELL * CELL >= MIN_ROOM_AREA {
                found.push(labels);
            }
        }

        let faces = self.faces();
        let old = std::mem::take(&mut self.rooms);
        for label in found {
            let mut outline = trace(&grid, w, h, label)
                .into_iter()
                .map(|(x, y)| origin + pt(x as f32 * CELL, y as f32 * CELL))
                .collect::<Vec<_>>();
            outline = simplify(&outline, CELL * 1.2);
            snap(&mut outline, &faces);
            if outline.len() < 3 {
                continue;
            }
            self.rooms.push(Room { kind: RoomKind::Other, outline });
        }
        for room in &mut self.rooms {
            let best = old
                .iter()
                .map(|o| (o.bounds().overlap(&room.bounds()), o))
                .filter(|(a, o)| *a > 0.0 && (o.contains(center(room)) || room.contains(center(o))))
                .max_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, o)) = best {
                room.kind = o.kind;
            }
        }
    }

    /// Positions of axis-aligned wall faces and dividers as (xs, ys).
    fn faces(&self) -> (Vec<f32>, Vec<f32>) {
        let (mut xs, mut ys) = (Vec::new(), Vec::new());
        for w in &self.walls {
            let half = w.thickness / 2.0;
            if (w.a.x - w.b.x).abs() < 0.5 {
                xs.extend([w.a.x - half, w.a.x + half]);
            } else if (w.a.y - w.b.y).abs() < 0.5 {
                ys.extend([w.a.y - half, w.a.y + half]);
            }
        }
        for o in self.openings.iter().filter(|o| o.kind == OpeningKind::Passage) {
            if (o.a.x - o.b.x).abs() < 0.5 {
                xs.push(o.a.x);
            } else if (o.a.y - o.b.y).abs() < 0.5 {
                ys.push(o.a.y);
            }
        }
        (xs, ys)
    }
}

fn center(room: &Room) -> Point {
    let n = room.outline.len().max(1) as f32;
    room.outline.iter().fold(pt(0.0, 0.0), |s, &p| s + p) * (1.0 / n)
}

/// Outer boundary of a labelled region, as grid corners.
fn trace(grid: &[u32], w: usize, h: usize, label: u32) -> Vec<(i32, i32)> {
    let at = |x: i32, y: i32| {
        x >= 0
            && y >= 0
            && (x as usize) < w
            && (y as usize) < h
            && grid[y as usize * w + x as usize] == label
    };
    let mut next: HashMap<(i32, i32), Vec<(i32, i32)>> = HashMap::new();
    let mut start = None;
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            if !at(x, y) {
                continue;
            }
            start.get_or_insert((x, y));
            let mut edge = |a, b| next.entry(a).or_default().push(b);
            if !at(x, y - 1) {
                edge((x, y), (x + 1, y));
            }
            if !at(x + 1, y) {
                edge((x + 1, y), (x + 1, y + 1));
            }
            if !at(x, y + 1) {
                edge((x + 1, y + 1), (x, y + 1));
            }
            if !at(x - 1, y) {
                edge((x, y + 1), (x, y));
            }
        }
    }
    let Some(start) = start else { return Vec::new() };
    let (mut out, mut p, mut dir) = (vec![start], start, (1, 0));
    while let Some(options) = next.get_mut(&p) {
        // Where two loops touch at a corner, turning right keeps to the region being traced.
        let turn = |q: &(i32, i32)| {
            let d = (q.0 - p.0, q.1 - p.1);
            dir.0 * d.1 - dir.1 * d.0
        };
        let Some(i) = (0..options.len()).max_by_key(|&i| turn(&options[i])) else { break };
        let q = options.swap_remove(i);
        dir = (q.0 - p.0, q.1 - p.1);
        p = q;
        if p == start {
            break;
        }
        out.push(p);
    }
    out
}

fn simplify(loop_: &[Point], tolerance: f32) -> Vec<Point> {
    fn split(p: &[Point], tolerance: f32, out: &mut Vec<Point>) {
        let (a, b) = (p[0], p[p.len() - 1]);
        let far = (1..p.len() - 1)
            .map(|i| (i, p[i].distance_to_segment(a, b)))
            .max_by(|x, y| x.1.total_cmp(&y.1));
        match far {
            Some((i, d)) if d > tolerance => {
                split(&p[..=i], tolerance, out);
                split(&p[i..], tolerance, out);
            }
            _ => out.push(a),
        }
    }
    if loop_.len() < 4 {
        return loop_.to_vec();
    }
    let far = (0..loop_.len())
        .max_by(|&i, &j| loop_[i].distance(loop_[0]).total_cmp(&loop_[j].distance(loop_[0])))
        .unwrap_or(0);
    let mut closed = loop_.to_vec();
    closed.push(loop_[0]);
    let mut out = Vec::new();
    split(&closed[..=far], tolerance, &mut out);
    split(&closed[far..], tolerance, &mut out);
    out
}

fn snap(outline: &mut [Point], (xs, ys): &(Vec<f32>, Vec<f32>)) {
    let nearest = |v: f32, to: &[f32]| {
        to.iter()
            .copied()
            .filter(|t| (t - v).abs() <= CELL * 1.6)
            .min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs()))
            .unwrap_or(v)
    };
    for p in outline.iter_mut() {
        *p = pt(nearest(p.x, xs), nearest(p.y, ys));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wall(ax: f32, ay: f32, bx: f32, by: f32) -> Wall {
        Wall { a: pt(ax, ay), b: pt(bx, by), thickness: 10.0 }
    }

    fn two_rooms() -> Plan {
        Plan {
            walls: vec![
                wall(0.0, 0.0, 700.0, 0.0),
                wall(700.0, 0.0, 700.0, 400.0),
                wall(700.0, 400.0, 0.0, 400.0),
                wall(0.0, 400.0, 0.0, 0.0),
                wall(300.0, 0.0, 300.0, 150.0),
                wall(300.0, 240.0, 300.0, 400.0),
            ],
            openings: vec![Opening {
                kind: OpeningKind::Door,
                a: pt(300.0, 150.0),
                b: pt(300.0, 240.0),
                swings_right: true,
            }],
            ..Plan::default()
        }
    }

    #[test]
    fn finds_rooms_at_wall_faces() {
        let mut plan = two_rooms();
        plan.find_rooms();
        let mut areas: Vec<_> = plan.rooms.iter().map(|r| r.area() / 1e4).collect();
        areas.sort_by(f32::total_cmp);
        assert_eq!(areas.len(), 2);
        assert!((areas[0] - 2.9 * 3.9).abs() < 0.15, "{areas:?}");
        assert!((areas[1] - 3.9 * 3.9).abs() < 0.15, "{areas:?}");
    }

    #[test]
    fn keeps_room_kinds() {
        let mut plan = two_rooms();
        plan.find_rooms();
        let left = plan.room_at(pt(100.0, 100.0)).unwrap();
        plan.rooms[left].kind = RoomKind::Bedroom;
        plan.walls[4].b.y = 140.0;
        plan.find_rooms();
        let left = plan.room_at(pt(100.0, 100.0)).unwrap();
        assert_eq!(plan.rooms[left].kind, RoomKind::Bedroom);
    }

    #[test]
    fn follows_angled_walls() {
        let mut plan = Plan {
            walls: vec![
                wall(0.0, 0.0, 300.0, 0.0),
                wall(300.0, 0.0, 0.0, 300.0),
                wall(0.0, 300.0, 0.0, 0.0),
            ],
            ..Plan::default()
        };
        plan.find_rooms();
        assert_eq!(plan.rooms.len(), 1);
        assert!(plan.rooms[0].outline.len() <= 5, "{:?}", plan.rooms[0].outline);
    }
}

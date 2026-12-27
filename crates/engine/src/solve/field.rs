use crate::geometry::{Point, Rect, inside_polygon, pt};
use crate::plan::{OpeningKind, Plan, RoomKind};

pub(super) const CELL: f32 = 2.5;
const NO_ROOM: u8 = u8::MAX;
const LANDING: f32 = 70.0;
/// In cells.
const DEEPEST_WALL: u32 = 24;
const WINDOW_REACH: f32 = 45.0;
const COUNTER_REACH: f32 = 90.0;

/// A plan rasterised for constant-time queries.
pub struct Field {
    origin: Point,
    w: usize,
    h: usize,
    room: Vec<u8>,
    /// Cells to the nearest wall along +y, -x, -y, +x, matching where turns 0..4 face.
    runs: [Vec<u16>; 4],
    walls: Sums,
    keep_out: Sums,
    windows: Sums,
    counters: Sums,
    pub rooms: Vec<RoomInfo>,
    /// A point on each side of every doorway.
    pub portals: Vec<Point>,
    pub doorways: Vec<Doorway>,
}

pub struct Doorway {
    pub center: Point,
    pub along: Point,
    pub width: f32,
    /// From the wall's centreline to the farther of its two faces.
    pub depth: f32,
}

pub struct RoomInfo {
    pub kind: RoomKind,
    pub bounds: Rect,
    pub center: Point,
    pub area: f32,
    pub windows: Vec<Entry>,
    /// Doorways people come in through, so not those of closets and bathrooms.
    pub entries: Vec<Entry>,
}

/// A door or window seen from inside a room.
pub struct Entry {
    pub center: Point,
    /// Points into the room.
    pub inward: Point,
    pub width: f32,
}

struct Sums {
    stride: usize,
    data: Vec<u32>,
}

impl Sums {
    fn new(w: usize, h: usize, set: impl Fn(usize) -> bool) -> Self {
        let stride = w + 1;
        let mut data = vec![0; stride * (h + 1)];
        for y in 0..h {
            let mut row = 0;
            for x in 0..w {
                row += u32::from(set(y * w + x));
                data[(y + 1) * stride + x + 1] = data[y * stride + x + 1] + row;
            }
        }
        Self { stride, data }
    }

    fn count(&self, (x0, y0, x1, y1): (usize, usize, usize, usize)) -> u32 {
        let at = |x: usize, y: usize| self.data[y * self.stride + x];
        at(x1, y1) + at(x0, y0) - at(x0, y1) - at(x1, y0)
    }
}

impl Field {
    pub fn new(plan: &Plan) -> Self {
        let bounds = plan.bounds().grown(4.0 * CELL);
        let origin = bounds.min;
        let w = (bounds.width() / CELL).ceil() as usize;
        let h = (bounds.height() / CELL).ceil() as usize;
        let center =
            |i: usize| origin + pt(((i % w) as f32 + 0.5) * CELL, ((i / w) as f32 + 0.5) * CELL);

        let mut room = vec![NO_ROOM; w * h];
        let mut rooms = Vec::new();
        for (r, info) in plan.rooms.iter().enumerate().take(NO_ROOM as usize) {
            let bounds = info.bounds();
            let (mut sum, mut n) = (pt(0.0, 0.0), 0.0);
            for (i, cell) in room.iter_mut().enumerate() {
                let p = center(i);
                if bounds.contains(p) && inside_polygon(&info.outline, p) {
                    (*cell, sum, n) = (r as u8, sum + p, n + 1.0);
                }
            }
            rooms.push(RoomInfo {
                kind: info.kind,
                bounds,
                center: if n > 0.0 { sum * (1.0 / n) } else { bounds.center() },
                area: info.area(),
                windows: Vec::new(),
                entries: Vec::new(),
            });
        }
        let blocked: Vec<bool> =
            (0..w * h).map(|i| plan.blocked.iter().any(|b| b.contains(center(i)))).collect();
        let wall = |i: usize| room[i] == NO_ROOM;

        let mut zones = Vec::new();
        let mut glass = Vec::new();
        let (mut portals, mut doorways) = (Vec::new(), Vec::new());
        let locate = |p: Point| {
            let (x, y) = ((p.x - origin.x) / CELL, (p.y - origin.y) / CELL);
            (x >= 0.0 && y >= 0.0 && x < w as f32 && y < h as f32)
                .then(|| room[y as usize * w + x as usize])
                .filter(|&r| r != NO_ROOM)
        };
        for o in &plan.openings {
            let along = (o.b - o.a).unit();
            let normal = pt(-along.y, along.x);
            let (mid, width) = ((o.a + o.b) * 0.5, o.a.distance(o.b));
            let strip = |depth: f32, side: f32| {
                let edge = normal * (depth * side);
                Rect::around([o.a, o.b, o.a + edge, o.b + edge])
            };
            if o.kind == OpeningKind::Window {
                glass.push(strip(WINDOW_REACH, 1.0));
                glass.push(strip(WINDOW_REACH, -1.0));
                for side in [normal, normal * -1.0] {
                    if let Some(r) = locate(mid + side * 30.0) {
                        rooms[r as usize].windows.push(Entry { center: mid, inward: side, width });
                    }
                }
                continue;
            }
            let faces = [normal, normal * -1.0].map(|side| {
                (0..DEEPEST_WALL)
                    .map(|i| i as f32 * CELL)
                    .find(|&d| locate(mid + side * d).is_some())
            });
            let depth = faces.iter().flatten().copied().fold(0.0, f32::max);
            doorways.push(Doorway { center: mid, along, width, depth });
            if o.kind == OpeningKind::Passage && width > 150.0 {
                zones.push(Rect::around([o.a, o.b]).grown(CELL * 0.75));
                continue;
            }
            let sides = [normal, normal * -1.0].map(|side| locate(mid + side * (depth + 40.0)));
            for (i, side) in [normal, normal * -1.0].into_iter().enumerate() {
                let (Some(r), beyond) = (sides[i], sides[1 - i]) else { continue };
                let service = beyond.is_some_and(|b| {
                    matches!(rooms[b as usize].kind, RoomKind::Closet | RoomKind::Bathroom)
                });
                if !service && beyond != Some(r) {
                    rooms[r as usize].entries.push(Entry { center: mid, inward: side, width });
                }
            }
            for (side, face) in [1.0, -1.0].into_iter().zip(faces) {
                let Some(face) = face else { continue };
                let swings = o.kind == OpeningKind::Door && o.swings_right == (side > 0.0);
                zones.push(strip(face + if swings { width.max(LANDING) } else { LANDING }, side));
                let probe = mid + normal * (side * (face + 40.0));
                if locate(probe).is_some() {
                    portals.push(probe);
                }
            }
        }

        let run = |dx: isize, dy: isize| {
            let mut out = vec![0u16; w * h];
            let mut visit = |i: usize| {
                if !wall(i) {
                    let j = i as isize + dx + dy * w as isize;
                    out[i] = 1 + out[j as usize];
                }
            };
            if dx + dy > 0 {
                (0..w * h).rev().for_each(&mut visit);
            } else {
                (0..w * h).for_each(visit);
            }
            out
        };
        let runs = [run(0, 1), run(-1, 0), run(0, -1), run(1, 0)];
        let counters: Vec<(Rect, u8)> = plan
            .blocked
            .iter()
            .filter_map(|b| Some((b.grown(COUNTER_REACH), locate(b.center())?)))
            .collect();
        let at_counter =
            |i: usize| counters.iter().any(|(reach, r)| room[i] == *r && reach.contains(center(i)));
        let within = |set: &[Rect], i: usize| set.iter().any(|z| z.contains(center(i)));

        Self {
            walls: Sums::new(w, h, |i| wall(i) || blocked[i]),
            keep_out: Sums::new(w, h, |i| wall(i) || blocked[i] || within(&zones, i)),
            windows: Sums::new(w, h, |i| !wall(i) && within(&glass, i)),
            counters: Sums::new(w, h, at_counter),
            origin,
            w,
            h,
            runs,
            room,
            rooms,
            portals,
            doorways,
        }
    }

    pub fn bounds(&self) -> Rect {
        let size = pt(self.w as f32 * CELL, self.h as f32 * CELL);
        Rect { min: self.origin, max: self.origin + size }
    }

    fn cell(&self, p: Point) -> Option<usize> {
        let (x, y) = ((p.x - self.origin.x) / CELL, (p.y - self.origin.y) / CELL);
        (x >= 0.0 && y >= 0.0 && x < self.w as f32 && y < self.h as f32)
            .then(|| y as usize * self.w + x as usize)
    }

    pub fn room_at(&self, p: Point) -> Option<usize> {
        self.cell(p).map(|i| self.room[i]).filter(|&r| r != NO_ROOM).map(usize::from)
    }

    fn cells(&self, r: &Rect, slack: f32) -> Option<(usize, usize, usize, usize)> {
        let k = |v: f32, o: f32| (v - o) / CELL;
        let (x0, y0) = (k(r.min.x + slack, self.origin.x), k(r.min.y + slack, self.origin.y));
        let (x1, y1) = (k(r.max.x - slack, self.origin.x), k(r.max.y - slack, self.origin.y));
        let inside = x0 >= 0.0 && y0 >= 0.0 && x1 < self.w as f32 && y1 < self.h as f32;
        (inside && x1 >= x0 && y1 >= y0)
            .then(|| (x0 as usize, y0 as usize, x1.ceil() as usize, y1.ceil() as usize))
    }

    /// Whether a solid piece can stand here; flat ones may lie across a door's landing.
    pub fn fits(&self, r: &Rect, flat: bool) -> bool {
        let sums = if flat { &self.walls } else { &self.keep_out };
        self.cells(r, CELL * 0.6).is_some_and(|c| sums.count(c) == 0)
    }

    fn fraction(&self, sums: &Sums, r: &Rect) -> Option<f32> {
        let c = self.cells(r, 0.0)?;
        Some(sums.count(c) as f32 / ((c.2 - c.0) * (c.3 - c.1)).max(1) as f32)
    }

    pub fn walled(&self, r: &Rect) -> f32 {
        self.fraction(&self.walls, r).unwrap_or(1.0)
    }

    pub fn glazed(&self, r: &Rect) -> f32 {
        self.fraction(&self.windows, r).unwrap_or(0.0)
    }

    pub fn before_counter(&self, r: &Rect) -> f32 {
        self.fraction(&self.counters, r).unwrap_or(0.0)
    }

    /// Distance to the wall in the direction a piece with this turn faces.
    pub fn run(&self, p: Point, turn: u8) -> f32 {
        let Some(i) = self.cell(p) else { return 0.0 };
        let cells = f32::from(self.runs[turn as usize % 4][i]);
        if cells == 0.0 {
            return 0.0;
        }
        let (fx, fy) =
            (((p.x - self.origin.x) / CELL).fract(), ((p.y - self.origin.y) / CELL).fract());
        let used = match turn % 4 {
            0 => fy,
            1 => 1.0 - fx,
            2 => 1.0 - fy,
            _ => fx,
        };
        (cells - used) * CELL
    }
}

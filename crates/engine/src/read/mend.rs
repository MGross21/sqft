use super::raster::Grid;
use super::segment::{Class, Maps, STRUCTURE};
use super::vector::{Drawing, Line};
use crate::geometry::pt;

/// Side of a cell, in pixels of the maps.
const CELL: usize = 2;
/// Cells left free around the maps, for the outdoors to flow through.
const EDGE: usize = 3;

/// Adds the bridges without which some floor would lie open to the outdoors.
pub(super) fn mend(drawing: &mut Drawing, maps: &Maps) {
    if drawing.bridges.is_empty() {
        return;
    }
    let mut yard = Yard::new(maps);
    for line in &drawing.lines {
        yard.paint(line, 1);
    }
    let floor = yard.floor.data.iter().filter(|f| **f).count();
    let slack = floor / 200 + 8;
    let before = yard.sheltered();
    if before + slack >= floor {
        return;
    }
    let doubt = |l: &Line| l.length() * if l.parts[0].kind.is_some() { 1.2 } else { 1.0 };
    let mut bridges = std::mem::take(&mut drawing.bridges);
    bridges.sort_by(|a, b| doubt(b).total_cmp(&doubt(a)));
    for line in &bridges {
        yard.paint(line, 1);
    }
    let mut best = yard.sheltered();
    if best <= before + slack {
        return;
    }
    for line in bridges {
        yard.paint(&line, -1);
        let now = yard.sheltered();
        if now + slack / 4 < best {
            yard.paint(&line, 1);
            drawing.lines.push(line);
        } else {
            best = now;
        }
    }
}

struct Yard {
    floor: Grid<bool>,
    /// How many lines cover each cell.
    lines: Grid<i16>,
}

impl Yard {
    fn new(maps: &Maps) -> Self {
        let (w, h) = (maps.class.width / CELL + 2 * EDGE, maps.class.height / CELL + 2 * EDGE);
        let mut floor = Grid::new(w, h, false);
        for y in EDGE..h - EDGE {
            for x in EDGE..w - EDGE {
                let class = maps.class.at((x - EDGE) * CELL, (y - EDGE) * CELL);
                floor.set(x, y, class != Class::Outside && !STRUCTURE.contains(&class));
            }
        }
        Self { floor, lines: Grid::new(w, h, 0) }
    }

    fn paint(&mut self, line: &Line, by: i16) {
        let cell = |v: f32| v / CELL as f32 + EDGE as f32;
        let (a, b) = (pt(cell(line.a.x), cell(line.a.y)), pt(cell(line.b.x), cell(line.b.y)));
        let half = (line.thickness / 2.0 / CELL as f32).max(0.8);
        let span = |p: f32, q: f32, end: usize| {
            let (lo, hi) = (p.min(q) - half - 1.0, p.max(q) + half + 1.0);
            lo.max(0.0) as usize..(hi.max(0.0) as usize).min(end)
        };
        for y in span(a.y, b.y, self.lines.height) {
            for x in span(a.x, b.x, self.lines.width) {
                if pt(x as f32 + 0.5, y as f32 + 0.5).distance_to_segment(a, b) <= half {
                    self.lines.set(x, y, self.lines.at(x, y) + by);
                }
            }
        }
    }

    /// Floor cells that the outdoors cannot reach.
    fn sheltered(&self) -> usize {
        let (w, h) = (self.lines.width, self.lines.height);
        let mut seen: Vec<bool> = self.lines.data.iter().map(|&n| n > 0).collect();
        let mut stack = vec![0];
        seen[0] = true;
        let mut reached = 0;
        while let Some(i) = stack.pop() {
            reached += usize::from(self.floor.data[i]);
            let (x, y) = (i % w, i / w);
            let near = [
                (x > 0).then(|| i - 1),
                (x + 1 < w).then(|| i + 1),
                (y > 0).then(|| i - w),
                (y + 1 < h).then(|| i + w),
            ];
            for j in near.into_iter().flatten() {
                if !std::mem::replace(&mut seen[j], true) {
                    stack.push(j);
                }
            }
        }
        let floor = self.floor.data.iter().zip(&self.lines.data);
        floor.filter(|(f, n)| **f && **n == 0).count() - reached
    }
}

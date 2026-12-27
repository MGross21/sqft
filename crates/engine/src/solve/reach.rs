use super::field::Field;
use crate::geometry::{Point, Rect, pt};

const WORDS: usize = 4;
const SPAN: usize = WORDS * 64;
type Row = [u64; WORDS];

/// Where a person of a given width can walk, as one bit per cell.
#[derive(Clone)]
pub(super) struct Walkable {
    origin: Point,
    cell: f32,
    radius: f32,
    rows: Vec<Row>,
}

struct Run {
    start: u16,
    end: u16,
    parent: u32,
    size: u32,
}

/// Connected walkable areas.
#[derive(Default)]
pub(super) struct Areas {
    runs: Vec<Run>,
    first: Vec<u32>,
    main: u32,
}

impl Walkable {
    pub(super) fn new(field: &Field, radius: f32) -> Self {
        let bounds = field.bounds();
        let cell = (bounds.width().max(bounds.height()) / SPAN as f32).max(10.0);
        let count = ((bounds.height() / cell).ceil() as usize).min(SPAN);
        let mut rows = vec![[0; WORDS]; count];
        for (y, row) in rows.iter_mut().enumerate() {
            for x in 0..((bounds.width() / cell).ceil() as usize).min(SPAN) {
                let p = bounds.min + pt((x as f32 + 0.5) * cell, (y as f32 + 0.5) * cell);
                let clear = field.walled(&Rect::centered(p, radius * 2.0, radius * 2.0)) == 0.0;
                let through = field.doorways.iter().any(|d| {
                    let off = p - d.center;
                    let along = off.dot(d.along).abs();
                    let across = off.dot(d.along.turned(1)).abs();
                    along <= (d.width / 2.0 - radius).max(cell * 0.75)
                        && across <= d.depth + radius + cell
                });
                if clear || through {
                    row[x / 64] |= 1 << (x % 64);
                }
            }
        }
        Self { origin: bounds.min, cell, radius, rows }
    }

    pub(super) fn reset(&mut self, from: &Self) {
        self.rows.copy_from_slice(&from.rows);
    }

    pub(super) fn block(&mut self, r: &Rect, radius: f32) {
        let r = r.grown(radius);
        let index = |v: f32, o: f32| ((v - o) / self.cell + 0.5).floor().clamp(0.0, SPAN as f32);
        let (x0, x1) =
            (index(r.min.x, self.origin.x) as usize, index(r.max.x, self.origin.x) as usize);
        let (y0, y1) =
            (index(r.min.y, self.origin.y) as usize, index(r.max.y, self.origin.y) as usize);
        let below = |n: usize, word: usize| match n.saturating_sub(word * 64) {
            0 => 0,
            k if k >= 64 => u64::MAX,
            k => (1 << k) - 1,
        };
        let mask: Row = std::array::from_fn(|i| !(below(x1, i) & !below(x0, i)));
        let end = y1.min(self.rows.len());
        for row in &mut self.rows[y0.min(end)..end] {
            for (word, m) in row.iter_mut().zip(mask) {
                *word &= m;
            }
        }
    }

    pub(super) const fn radius(&self) -> f32 {
        self.radius
    }

    pub(super) fn connect(&self, out: &mut Areas) {
        out.runs.clear();
        out.first.clear();
        let mut above = 0..0;
        for row in &self.rows {
            let here = out.runs.len();
            out.first.push(here as u32);
            let mut x = 0;
            while let Some(start) = next(row, x, false) {
                let end = next(row, start, true).unwrap_or(SPAN);
                let id = out.runs.len() as u32;
                let run = Run {
                    start: start as u16,
                    end: end as u16,
                    parent: id,
                    size: (end - start) as u32,
                };
                out.runs.push(run);
                x = end;
            }
            let (mut i, mut j) = (above.start, here);
            while i < above.end && j < out.runs.len() {
                let (a, b) = (&out.runs[i], &out.runs[j]);
                let (a_end, b_end) = (a.end, b.end);
                if a.start < b.end && b.start < a.end {
                    out.join(i as u32, j as u32);
                }
                if a_end < b_end { i += 1 } else { j += 1 }
            }
            above = here..out.runs.len();
        }
        out.first.push(out.runs.len() as u32);
        out.main = (0..out.runs.len() as u32)
            .filter(|&i| out.runs[i as usize].parent == i)
            .max_by_key(|&i| out.runs[i as usize].size)
            .unwrap_or(0);
    }

    pub(super) fn reaches(&self, areas: &Areas, p: Point) -> bool {
        let (x, y) = ((p.x - self.origin.x) / self.cell, (p.y - self.origin.y) / self.cell);
        if x < 0.0 || y < 0.0 || y as usize >= self.rows.len() {
            return false;
        }
        let (x, y) = (x as u16, y as usize);
        (areas.first[y]..areas.first[y + 1])
            .find(|&i| x < areas.runs[i as usize].end)
            .is_some_and(|i| x >= areas.runs[i as usize].start && areas.root(i) == areas.main)
    }

    pub(super) fn main_area(&self, areas: &Areas) -> f32 {
        areas.runs.get(areas.main as usize).map_or(0.0, |r| r.size as f32) * self.cell * self.cell
    }

    /// Floor covered when the person sweeps over everywhere they can stand.
    pub(super) fn swept_area(&self, areas: &Areas) -> f32 {
        let reach = (self.radius / self.cell).floor() as usize;
        let mut covered = vec![false; SPAN * self.rows.len()];
        for y in 0..self.rows.len() {
            for i in areas.first[y]..areas.first[y + 1] {
                if areas.root(i) != areas.main {
                    continue;
                }
                let run = &areas.runs[i as usize];
                let (x0, x1) = (
                    (run.start as usize).saturating_sub(reach),
                    (run.end as usize + reach).min(SPAN),
                );
                for row in y.saturating_sub(reach)..(y + reach + 1).min(self.rows.len()) {
                    covered[row * SPAN + x0..row * SPAN + x1].fill(true);
                }
            }
        }
        covered.iter().filter(|&&c| c).count() as f32 * self.cell * self.cell
    }
}

impl Areas {
    fn root(&self, mut i: u32) -> u32 {
        while self.runs[i as usize].parent != i {
            i = self.runs[i as usize].parent;
        }
        i
    }

    fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.root(a), self.root(b));
        if a == b {
            return;
        }
        let (big, small) =
            if self.runs[a as usize].size >= self.runs[b as usize].size { (a, b) } else { (b, a) };
        self.runs[small as usize].parent = big;
        self.runs[big as usize].size += self.runs[small as usize].size;
    }
}

/// First bit at or after `from` that is set, or clear when `clear`.
fn next(row: &Row, from: usize, clear: bool) -> Option<usize> {
    let mut mask = u64::MAX.checked_shl(from as u32 % 64).unwrap_or(0);
    for (i, &word) in row.iter().enumerate().skip(from / 64) {
        let word = if clear { !word } else { word } & mask;
        if word != 0 {
            return Some(i * 64 + word.trailing_zeros() as usize);
        }
        mask = u64::MAX;
    }
    None
}

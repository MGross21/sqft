use super::raster::Grid;
use super::segment::{Class, Maps, STRUCTURE};
use crate::geometry::{Point, Rect, pt};
use crate::plan::OpeningKind;

/// A straight run of wall and openings, in pixels.
#[derive(Clone, Debug)]
pub(super) struct Line {
    pub a: Point,
    pub b: Point,
    pub thickness: f32,
    pub parts: Vec<Part>,
}

/// A stretch of a line, as distances from its start. `kind` is None for solid wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Part {
    pub kind: Option<OpeningKind>,
    pub from: f32,
    pub to: f32,
}

impl Line {
    pub(super) fn length(&self) -> f32 {
        self.a.distance(self.b)
    }
}

pub(super) struct Drawing {
    pub lines: Vec<Line>,
    /// Guesses for walls and edges that the picture hides, most of them wrong.
    pub bridges: Vec<Line>,
}

impl Drawing {
    pub(super) fn bounds(&self) -> Rect {
        Rect::around(self.lines.iter().flat_map(|l| [l.a, l.b]))
    }
}

/// An axis-aligned wall: `c` is the fixed coordinate of its centreline.
#[derive(Clone, Copy, Debug)]
struct Band {
    c: f32,
    lo: f32,
    hi: f32,
    t: f32,
}

type Column = (usize, usize, usize);

pub(super) fn trace(maps: &Maps) -> Option<Drawing> {
    let solid = maps.structure();
    let turned = solid.transposed();
    let (across, down) = (solid.runs(), turned.runs().transposed());
    let mut widths: Vec<u16> = (0..solid.data.len())
        .filter(|&i| solid.data[i])
        .map(|i| across.data[i].min(down.data[i]))
        .collect();
    if widths.len() < 50 {
        return None;
    }
    widths.sort_unstable();
    let typical = f32::from(widths[widths.len() / 2]);
    let thick = f32::from(widths[widths.len() * 85 / 100]).min(typical * 2.5).max(3.0);
    let shortest = (1.6 * thick).max(6.0);

    let chance = maps.parts.map(|p| p.iter().sum::<f32>());
    let (mut flat, mut slanted) = bands(&across, &down, &chance, shortest);
    let (mut tall, mirrored) =
        bands(&down.transposed(), &across.transposed(), &chance.transposed(), shortest);
    let swap = |p: Point| pt(p.y, p.x);
    slanted.extend(mirrored.into_iter().map(|(a, b, t)| (swap(a), swap(b), t)));
    align(&mut flat, thick);
    align(&mut tall, thick);

    let mut rest = solid;
    erase(&mut rest, &flat, &tall, &slanted);
    for group in rest.groups() {
        fit(&group, thick, 0, &mut slanted);
    }
    join(&mut flat, &mut tall, thick);

    let mut lines = Vec::new();
    lines.extend(flat.iter().map(|b| (pt(b.lo, b.c), pt(b.hi, b.c), b.t)));
    lines.extend(tall.iter().map(|b| (pt(b.c, b.lo), pt(b.c, b.hi), b.t)));
    attach(&mut lines, &slanted, thick);
    let mut lines: Vec<Line> = lines
        .into_iter()
        .filter(|(a, b, _)| a.distance(*b) >= 2.0)
        .map(|(a, b, thickness)| Line { a, b, thickness, parts: parts(maps, a, b, thickness) })
        .collect();
    drop_strays(&mut lines, thick);
    let mut bridges = edges(maps, &lines, thick);
    bridges.extend(spans(&lines, thick, false));
    (lines.len() >= 3).then_some(Drawing { lines, bridges })
}

/// Follows horizontal strokes column by column. Strokes that slope come back separately.
fn bands(
    along: &Grid<u16>,
    across: &Grid<u16>,
    chance: &Grid<f32>,
    shortest: f32,
) -> (Vec<Band>, Vec<(Point, Point, f32)>) {
    let (w, h) = (along.width, along.height);
    let stroke = |x: usize, y: usize| {
        let (a, c) = (f32::from(along.at(x, y)), f32::from(across.at(x, y)));
        a > 0.0 && (a >= shortest || a > 1.5 * c)
    };
    let mut open: Vec<Vec<Column>> = Vec::new();
    let mut done: Vec<Vec<Column>> = Vec::new();
    for x in 0..=w {
        let mut runs = Vec::new();
        let mut y = 0;
        while x < w && y < h {
            let start = y;
            while y < h && stroke(x, y) {
                y += 1;
            }
            if y > start {
                runs.push((start, y));
            }
            y += 1;
        }
        let mut next = Vec::new();
        for mut track in open {
            let recent = &track[track.len().saturating_sub(5)..];
            let n = recent.len() as f32;
            let y0 = recent.iter().map(|r| r.1 as f32).sum::<f32>() / n;
            let y1 = recent.iter().map(|r| r.2 as f32).sum::<f32>() / n;
            let slack = (0.35 * (y1 - y0)).max(1.6);
            let hit = runs.iter().position(|&(a, b)| {
                (a as f32 - y0).abs() <= slack && (b as f32 - y1).abs() <= slack
            });
            match hit {
                Some(i) => {
                    let (a, b) = runs.swap_remove(i);
                    track.push((x, a, b));
                    next.push(track);
                }
                None => done.push(track),
            }
        }
        next.extend(runs.into_iter().map(|(a, b)| vec![(x, a, b)]));
        open = next;
    }

    let (mut flat, mut slanted) = (Vec::new(), Vec::new());
    for track in done.into_iter().filter(|t| t.len() as f32 >= (0.45 * shortest).max(3.0)) {
        let mut seen: Vec<(f32, f32)> = track
            .iter()
            .map(|&(x, a, b)| {
                let (mut mass, mut moment) = (0.0, 0.0);
                for y in a.saturating_sub(2)..(b + 2).min(h) {
                    let p = chance.at(x, y);
                    mass += p;
                    moment += p * (y as f32 + 0.5);
                }
                (moment / mass.max(1e-3), mass)
            })
            .collect();
        let (lo, hi) = (track[0].0 as f32, track[track.len() - 1].0 as f32 + 1.0);
        let n = seen.len() as f32;
        let mean_x = f32::midpoint(lo, hi);
        let mean_y = seen.iter().map(|s| s.0).sum::<f32>() / n;
        let (mut xy, mut xx) = (0.0, 0.0);
        for (i, s) in seen.iter().enumerate() {
            let dx = lo + i as f32 + 0.5 - mean_x;
            xy += dx * (s.0 - mean_y);
            xx += dx * dx;
        }
        let slope = xy / xx.max(1.0);
        let middle = seen.len() / 2;
        let t = *seen.select_nth_unstable_by(middle, |a, b| a.1.total_cmp(&b.1)).1;
        if slope.abs() * n > (0.4 * t.1).max(3.0) && slope.abs() > 0.07 && n > 2.0 * t.1 {
            let end = |x: f32| pt(x, mean_y + slope * (x - mean_x));
            slanted.push((end(lo), end(hi), t.1 / slope.hypot(1.0)));
            continue;
        }
        let c = seen.select_nth_unstable_by(middle, |a, b| a.0.total_cmp(&b.0)).1.0;
        flat.push(Band { c, lo, hi, t: t.1 });
    }
    (flat, slanted)
}

/// Gives walls that nearly share a line the same line, and merges the touching ones.
fn align(bands: &mut Vec<Band>, thick: f32) {
    let weight = |b: &Band| b.hi - b.lo;
    bands.sort_by(|a, b| weight(b).total_cmp(&weight(a)));
    let mut merged: Vec<Band> = Vec::new();
    for b in bands.drain(..) {
        let host = merged.iter_mut().find(|m| {
            let gap = (b.lo - m.hi).max(m.lo - b.hi);
            let off = (b.c - m.c).abs();
            gap <= 1.6 * thick && off <= (0.35 * b.t.max(m.t)).max(1.6)
                || gap <= 0.0 && off <= f32::midpoint(b.t, m.t)
        });
        match host {
            Some(m) => {
                let (p, q) = (weight(m), weight(&b));
                if (b.c - m.c).abs() <= 0.35 * m.t.max(b.t) {
                    m.c = (m.c * p + b.c * q) / (p + q);
                    m.t = (m.t * p + b.t * q) / (p + q);
                }
                (m.lo, m.hi) = (m.lo.min(b.lo), m.hi.max(b.hi));
            }
            None => merged.push(b),
        }
    }
    let mut order: Vec<usize> = (0..merged.len()).collect();
    order.sort_by(|&a, &b| merged[a].c.total_cmp(&merged[b].c));
    let near = (0.22 * thick).max(1.3);
    let mut from = 0;
    while from < order.len() {
        let mut to = from + 1;
        while to < order.len()
            && merged[order[to]].c - merged[order[to - 1]].c <= near
            && merged[order[to]].c - merged[order[from]].c <= 2.0 * near
        {
            to += 1;
        }
        let total: f32 = order[from..to].iter().map(|&i| weight(&merged[i])).sum();
        let c = order[from..to].iter().map(|&i| merged[i].c * weight(&merged[i])).sum::<f32>();
        for &i in &order[from..to] {
            merged[i].c = c / total;
        }
        from = to;
    }
    *bands = merged;
}

fn erase(solid: &mut Grid<bool>, flat: &[Band], tall: &[Band], slanted: &[(Point, Point, f32)]) {
    let (w, h) = (solid.width as f32, solid.height as f32);
    let mut clear = |x0: f32, y0: f32, x1: f32, y1: f32| {
        for y in y0.max(0.0) as usize..y1.clamp(0.0, h) as usize {
            for x in x0.max(0.0) as usize..x1.clamp(0.0, w) as usize {
                solid.set(x, y, false);
            }
        }
    };
    for b in flat {
        let half = b.t / 2.0 + 2.0;
        clear(b.lo - 2.0, b.c - half, b.hi + 2.0, b.c + half + 1.0);
    }
    for b in tall {
        let half = b.t / 2.0 + 2.0;
        clear(b.c - half, b.lo - 2.0, b.c + half + 1.0, b.hi + 2.0);
    }
    for y in 0..solid.height {
        for x in 0..solid.width {
            let p = pt(x as f32 + 0.5, y as f32 + 0.5);
            let hit = |s: &(Point, Point, f32)| p.distance_to_segment(s.0, s.1) < s.2 / 2.0 + 2.0;
            if solid.at(x, y) && slanted.iter().any(hit) {
                solid.set(x, y, false);
            }
        }
    }
}

/// Fits straight pieces to a leftover group of wall pixels, splitting it where it bends.
fn fit(group: &[(usize, usize)], thick: f32, depth: u32, out: &mut Vec<(Point, Point, f32)>) {
    let n = group.len() as f32;
    if n < 1.2 * thick * thick {
        return;
    }
    let points: Vec<Point> =
        group.iter().map(|&(x, y)| pt(x as f32 + 0.5, y as f32 + 0.5)).collect();
    let mean = points.iter().fold(pt(0.0, 0.0), |s, &p| s + p) * (1.0 / n);
    let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
    for &p in &points {
        let v = p - mean;
        xx += v.x * v.x;
        xy += v.x * v.y;
        yy += v.y * v.y;
    }
    let angle = 0.5 * (2.0 * xy).atan2(xx - yy);
    let d = pt(angle.cos(), angle.sin());
    let side = d.turned(1);
    let (mut lo, mut hi, mut spread) = (0f32, 0f32, 0f32);
    for &p in &points {
        let v = p - mean;
        lo = lo.min(v.dot(d));
        hi = hi.max(v.dot(d));
        spread += v.dot(side).powi(2);
    }
    let length = hi - lo;
    if length < 2.2 * thick {
        return;
    }
    let width = n / length;
    let bent = (12.0 * spread / n).sqrt() > 1.5 * width.max(2.0);
    if bent && depth < 3 {
        let (near, far): (Vec<_>, Vec<_>) = group
            .iter()
            .partition(|&&(x, y)| (pt(x as f32, y as f32) - mean).dot(d) < f32::midpoint(lo, hi));
        fit(&near, thick, depth + 1, out);
        fit(&far, thick, depth + 1, out);
    } else if !bent && width < 2.5 * thick {
        out.push((mean + d * lo, mean + d * hi, width.max(2.0)));
    }
}

/// Runs wall ends up to the centreline of the wall they meet.
fn join(flat: &mut [Band], tall: &mut [Band], thick: f32) {
    let ends = |mine: &[Band], theirs: &[Band]| -> Vec<(f32, f32)> {
        let meet = |b: &Band, end: f32, outward: f32| {
            let reach = |o: &&Band| {
                let ahead = (o.c - end) * outward;
                let close = ahead.abs() <= o.t / 2.0 + 0.8 * thick;
                let close = close || (0.0..=2.0 * thick).contains(&ahead);
                close && b.c >= o.lo - thick && b.c <= o.hi + thick
            };
            let off = |o: &Band| (o.c - end).abs();
            theirs
                .iter()
                .filter(reach)
                .min_by(|p, q| off(p).total_cmp(&off(q)))
                .map_or(end, |o| o.c)
        };
        mine.iter().map(|b| (meet(b, b.lo, -1.0), meet(b, b.hi, 1.0))).collect()
    };
    let (flat_ends, tall_ends) = (ends(flat, tall), ends(tall, flat));
    for (b, (lo, hi)) in flat.iter_mut().zip(flat_ends).chain(tall.iter_mut().zip(tall_ends)) {
        if hi > lo {
            (b.lo, b.hi) = (lo, hi);
        }
    }
}

/// Adds slanted lines, pulling their ends onto the walls next to them.
fn attach(lines: &mut Vec<(Point, Point, f32)>, slanted: &[(Point, Point, f32)], thick: f32) {
    for &(a, b, t) in slanted {
        let reach = 2.2 * thick;
        let snap = |p: Point| {
            let corner = lines
                .iter()
                .flat_map(|l| [l.0, l.1])
                .filter(|q| q.distance(p) < reach)
                .min_by(|x, y| x.distance(p).total_cmp(&y.distance(p)));
            corner.or_else(|| {
                let line = lines.iter().find(|l| p.distance_to_segment(l.0, l.1) < reach)?;
                let along = (line.1 - line.0).unit();
                Some(line.0 + along * (p - line.0).dot(along))
            })
        };
        let (a, b) = (snap(a).unwrap_or(a), snap(b).unwrap_or(b));
        if a.distance(b) > 1.5 * thick {
            lines.push((a, b, t));
        }
    }
}

/// Splits a line into wall and openings with the likeliest labelling that rarely switches.
fn parts(maps: &Maps, a: Point, b: Point, thickness: f32) -> Vec<Part> {
    const SWITCH: f32 = 5.0;
    let length = a.distance(b);
    let d = (b - a).unit();
    let side = d.turned(1);
    let steps = length.ceil().max(1.0) as usize;
    let rows = (thickness * 0.35).max(0.5);
    let mut score = [0f32; 5];
    let mut from: Vec<[u8; 5]> = Vec::with_capacity(steps);
    for i in 0..steps {
        let p = a + d * ((i as f32 + 0.5) * length / steps as f32);
        let mut sum = [0f32; 5];
        for k in [-1.0, -0.5, 0.0, 0.5, 1.0] {
            let q = p + side * (rows * k);
            if let Some(chance) = maps.parts.get(q.x, q.y) {
                sum.iter_mut().zip(chance).for_each(|(s, c)| *s += c / 5.0);
            }
        }
        let best = (0..5).fold(0, |m, k| if score[k] > score[m] { k } else { m });
        let mut back = [0u8; 5];
        let before = score;
        for k in 0..5 {
            let stay = before[k] >= before[best] - SWITCH;
            back[k] = if stay { k as u8 } else { best as u8 };
            let kept = if stay { before[k] } else { before[best] - SWITCH };
            score[k] = kept + (sum[k] + 0.03).ln();
        }
        from.push(back);
    }
    let mut state = (0..5).fold(0, |m, k| if score[k] > score[m] { k } else { m });
    let mut states = vec![0usize; steps];
    for i in (0..steps).rev() {
        states[i] = state;
        state = from[i][state] as usize;
    }
    let unit = length / steps as f32;
    let mut out: Vec<Part> = Vec::new();
    for (i, s) in states.into_iter().enumerate() {
        let kind = match STRUCTURE[s] {
            Class::Door => Some(OpeningKind::Door),
            Class::Sliding => Some(OpeningKind::Sliding),
            Class::Window => Some(OpeningKind::Window),
            Class::Passage => Some(OpeningKind::Passage),
            _ => None,
        };
        match out.last_mut() {
            Some(p) if p.kind == kind => p.to = (i + 1) as f32 * unit,
            _ => out.push(Part { kind, from: i as f32 * unit, to: (i + 1) as f32 * unit }),
        }
    }
    out
}

/// Passages wherever floor meets the outdoors with no wall between them.
fn edges(maps: &Maps, lines: &[Line], thick: f32) -> Vec<Line> {
    let (w, h) = (maps.class.width, maps.class.height);
    let indoors = |x: usize, y: usize| maps.class.at(x, y) != Class::Outside;
    let mut bare = [Grid::new(w, h, false), Grid::new(w, h, false)];
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            if !indoors(x, y) {
                continue;
            }
            let p = pt(x as f32 + 0.5, y as f32 + 0.5);
            let edges = [
                !indoors(x, y - 1) || !indoors(x, y + 1),
                !indoors(x - 1, y) || !indoors(x + 1, y),
            ];
            let walled =
                || lines.iter().any(|l| p.distance_to_segment(l.a, l.b) < l.thickness / 2.0 + 4.0);
            if (edges[0] || edges[1]) && !walled() {
                bare[0].set(x, y, edges[0]);
                bare[1].set(x, y, edges[1]);
            }
        }
    }
    let mut added = Vec::new();
    for (tall, mask) in bare.iter().enumerate() {
        for group in mask.groups() {
            let along = |p: &(usize, usize)| if tall == 1 { p.1 } else { p.0 } as f32;
            let across = |p: &(usize, usize)| if tall == 1 { p.0 } else { p.1 } as f32;
            let lo = group.iter().map(along).fold(f32::INFINITY, f32::min);
            let hi = group.iter().map(along).fold(0.0, f32::max) + 1.0;
            let c = group.iter().map(across).sum::<f32>() / group.len() as f32 + 0.5;
            let spread = group.iter().map(|p| (across(p) - c).abs()).fold(0.0, f32::max);
            if hi - lo < 2.0 * thick || spread > 0.25 * (hi - lo) {
                continue;
            }
            let end = |v: f32| if tall == 1 { pt(c, v) } else { pt(v, c) };
            let hit = |v: f32, outward: f32| {
                let reach = |l: &&Line| {
                    let d = l.b - l.a;
                    let (run, rise) = if tall == 1 { (d.y, d.x) } else { (d.x, d.y) };
                    run.abs() < 0.5 * rise.abs()
                };
                let place = |l: &Line| {
                    let ((au, av), (bu, bv)) = if tall == 1 {
                        ((l.a.y, l.a.x), (l.b.y, l.b.x))
                    } else {
                        ((l.a.x, l.a.y), (l.b.x, l.b.y))
                    };
                    let k = (c - av) / (bv - av);
                    let slack = 2.0 * thick / (bv - av).abs().max(1.0);
                    let u = au + (bu - au) * k.clamp(0.0, 1.0);
                    let near = (u - v) * outward;
                    let fits = (-slack..=1.0 + slack).contains(&k);
                    (fits && (-thick..=3.0 * thick).contains(&near)).then_some(u)
                };
                let found = lines.iter().filter(reach).filter_map(place);
                found.min_by(|p, q| (p - v).abs().total_cmp(&(q - v).abs())).unwrap_or(v)
            };
            let (a, b) = (end(hit(lo, -1.0)), end(hit(hi, 1.0)));
            added.push(bridge(a, b, thick, Some(OpeningKind::Passage)));
        }
    }
    added
}

fn bridge(a: Point, b: Point, thickness: f32, kind: Option<OpeningKind>) -> Line {
    Line { a, b, thickness, parts: vec![Part { kind, from: 0.0, to: a.distance(b) }] }
}

/// Lines from loose wall ends straight on to the next wall. Unless they are to be `open`
/// doorways, also across to the nearest loose ends.
pub(super) fn spans(lines: &[Line], thick: f32, open: bool) -> Vec<Line> {
    let mut loose: Vec<(Point, Point, f32)> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        for (end, start) in [(l.a, l.b), (l.b, l.a)] {
            let held = lines.iter().enumerate().any(|(j, o)| {
                i != j && end.distance_to_segment(o.a, o.b) < 0.6 * o.thickness + 1.0
            });
            if !held {
                loose.push((end, (end - start).unit(), l.thickness));
            }
        }
    }
    let mut out: Vec<Line> = Vec::new();
    for (i, &(p, d, t)) in loose.iter().enumerate() {
        let crossed = lines.iter().filter_map(|l| {
            let e = l.b - l.a;
            let cross = d.x * e.y - d.y * e.x;
            let v = l.a - p;
            let (along, k) = ((v.x * e.y - v.y * e.x) / cross, (v.x * d.y - v.y * d.x) / cross);
            let slack = thick / e.length().max(1.0);
            (along > 1.0 && (-slack..=1.0 + slack).contains(&k)).then_some(along)
        });
        let facing = loose.iter().filter_map(|&(q, e, _)| {
            let along = (q - p).dot(d);
            let off = (q - p).dot(d.turned(1)).abs();
            (along > 1.0 && off < thick && d.dot(e) < -0.9).then_some(along)
        });
        if let Some(along) = crossed.chain(facing).min_by(f32::total_cmp) {
            let kind = open.then_some(OpeningKind::Passage);
            out.push(bridge(p, p + d * along, t, kind));
        }
        if !open {
            let mut others: Vec<Point> = loose[i + 1..].iter().map(|o| o.0).collect();
            others.sort_by(|a, b| a.distance(p).total_cmp(&b.distance(p)));
            let near = others.into_iter().take(2).filter(|q| q.distance(p) < 25.0 * thick);
            out.extend(near.map(|q| bridge(p, q, thick, Some(OpeningKind::Passage))));
        }
    }
    out
}

/// Drops loose groups of lines: car and furniture outlines, frames around the plan. Columns stay.
fn drop_strays(lines: &mut Vec<Line>, thick: f32) {
    let n = lines.len();
    let touch = |p: &Line, q: &Line| {
        let slack = 0.4 * thick + f32::midpoint(p.thickness, q.thickness);
        [p.a, p.b].iter().any(|e| e.distance_to_segment(q.a, q.b) < slack)
            || [q.a, q.b].iter().any(|e| e.distance_to_segment(p.a, p.b) < slack)
            || crosses(p, q)
    };
    let mut group: Vec<usize> = (0..n).collect();
    let mut changed = true;
    while changed {
        changed = false;
        for i in 0..n {
            for j in 0..i {
                if group[i] != group[j] && touch(&lines[i], &lines[j]) {
                    let (low, high) = (group[i].min(group[j]), group[i].max(group[j]));
                    group.iter_mut().filter(|g| **g == high).for_each(|g| *g = low);
                    changed = true;
                }
            }
        }
    }
    let mut total = vec![0f32; n];
    for (line, &g) in lines.iter().zip(&group) {
        total[g] += line.length();
    }
    let most = total.iter().copied().fold(0.0, f32::max);
    let big = |g: usize| total[g] >= 0.15 * most;
    let keep: Vec<bool> =
        (0..n).map(|i| big(group[i]) || lines[i].thickness > 1.3 * thick).collect();
    let mut keep = keep.into_iter();
    lines.retain(|_| keep.next().unwrap_or(false));
}

fn crosses(p: &Line, q: &Line) -> bool {
    let side = |l: &Line, x: Point| {
        let (d, v) = (l.b - l.a, x - l.a);
        d.x * v.y - d.y * v.x > 0.0
    };
    side(p, q.a) != side(p, q.b) && side(q, p.a) != side(q, p.b)
}

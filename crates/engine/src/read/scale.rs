use super::ScaleSource;
use super::text::{Size, Text, squeezed};
use crate::geometry::{Point, Rect};
use crate::plan::{OpeningKind, Plan, Room};

const DOOR: f32 = 81.0;
const BED: f32 = 200.0;
const TYPICAL_AREA: f32 = 70e4;
/// Printed floor areas often count the walls too.
const GROSS: f32 = 1.12;

/// A first scale, in centimetres per pixel, from door widths, bed lengths or the plan's extent.
pub(super) fn first_guess(doors: &[f32], beds: &[f32], extent: Rect) -> (f32, ScaleSource) {
    let area = extent.width() * extent.height() * 0.8;
    let mut votes: Vec<f32> = doors.iter().map(|d| DOOR / d).collect();
    if doors.len() < 4 {
        votes.extend(beds.iter().map(|b| BED / b));
    }
    votes.sort_by(f32::total_cmp);
    let homes = if votes.len() < 3 { 25.0..=200.0 } else { 12.0..=450.0 };
    let sane = |k: &f32| homes.contains(&(area * k * k / 1e4));
    match votes.get(votes.len() / 2).copied().filter(sane) {
        Some(k) if doors.len() >= beds.len().min(4) => (k, ScaleSource::Doors),
        Some(k) => (k, ScaleSource::Guess),
        None => ((TYPICAL_AREA / area.max(1.0)).sqrt(), ScaleSource::Guess),
    }
}

/// One possible correction factor, as a logarithm, and how far to trust it.
type Vote = (f32, f32);

/// How much larger the plan should be than it is now, judging by the sizes printed on it.
const SPREAD: f32 = 0.035;

pub(super) fn correction(plan: &Plan, texts: &[(Point, &Text)]) -> Option<f32> {
    let mut readings: Vec<Vec<Vote>> = Vec::new();
    let bounds = plan.bounds();
    let total = plan.area();
    let spans = [spans(plan, true), spans(plan, false)];
    // Centimetres have three digits; two mean feet and inches that lost their marks.
    let feet = texts.iter().any(|t| matches!(t.1.sizes()[..], [Size::Bare(v)] if v < 100.0));
    for (at, text) in texts {
        let room = plan.room_at(*at).map(|i| &plan.rooms[i]);
        for size in text.sizes() {
            let vote = |area: f32, trust| (0.5 * (size.area() / area.max(1.0)).ln(), trust);
            readings.push(match (size, room) {
                (Size::Pair(a, b), Some(room)) => pair_votes(room, *at, a, b),
                (Size::Pair(..), None) => Vec::new(),
                (Size::Single(v), _) => {
                    let mut votes = span_votes(&spans, *at, v, 0.25);
                    let free = room.map_or(Vec::new(), |r| {
                        vec![reach(&r.outline, *at, false), reach(&r.outline, *at, true)]
                    });
                    votes.extend(free.into_iter().map(|span| ((v / span).ln(), 0.25)));
                    votes
                }
                (Size::Bare(v), _) => {
                    let length = match v {
                        _ if v >= 800.0 => Some(v / 10.0),
                        _ if feet => squeezed(v),
                        _ => Some(v),
                    };
                    length.map_or(Vec::new(), |v| span_votes(&spans, *at, v, 0.15))
                }
                (Size::Area(_), Some(room)) => vec![vote(room.area(), 0.6), vote(total, 0.3)],
                (Size::Area(_), None) => vec![vote(total, 0.7), vote(total * GROSS, 0.7)],
            });
        }
    }
    readings.extend(chains(bounds, texts));
    let mut doors: Vec<f32> = plan
        .openings
        .iter()
        .filter(|o| o.kind == OpeningKind::Door)
        .map(|o| o.a.distance(o.b))
        .collect();
    doors.sort_by(f32::total_cmp);
    let door = doors.get(doors.len() / 2).copied();
    let open = 0.5 / (1.0 + 0.5 * doors.len() as f32);
    let likely = |s: f32| {
        let by_door = door.map_or(1.0, |d| (-0.5 * ((d / DOOR).ln() + s).powi(2) / 0.12).exp());
        let area = total * (2.0 * s).exp() / 1e4;
        let cramped = plan.rooms.len() >= 5 && area < 5.0 * plan.rooms.len() as f32;
        let by_area = match area {
            3.0..=600.0 => {
                if cramped {
                    0.5
                } else {
                    1.0
                }
            }
            _ => 0.1,
        };
        (open + (1.0 - open) * by_door) * by_area
    };
    let support = |s: f32| -> Vec<(f32, f32)> {
        let near = |votes: &Vec<Vote>| {
            let weigh = |&(v, trust): &Vote| (trust * (-0.5 * ((v - s) / SPREAD).powi(2)).exp(), v);
            votes.iter().map(weigh).max_by(|a, b| a.0.total_cmp(&b.0))
        };
        readings.iter().filter_map(near).collect()
    };
    let score = |s: f32| support(s).iter().map(|v| v.0).sum::<f32>() * likely(s);
    let best =
        readings.iter().flatten().map(|v| v.0).max_by(|&a, &b| score(a).total_cmp(&score(b)));
    if let Some(best) = best {
        let near = support(best);
        let agree = near.iter().filter(|v| v.0 >= 0.2).count();
        let needed = if doors.len() < 2 || agree >= 2 { 0.15 } else { 0.3 };
        if score(best) > needed {
            let sum = near.iter().map(|v| v.0).sum::<f32>();
            return Some((near.iter().map(|v| v.0 * v.1).sum::<f32>() / sum).exp());
        }
    }
    // No agreement: move only as far as the most forgiving reading of each size asks for.
    let mut asked: Vec<f32> = readings
        .iter()
        .filter(|votes| votes.iter().any(|v| v.1 >= 0.3))
        .filter_map(|votes| votes.iter().map(|v| v.0).min_by(|a, b| a.abs().total_cmp(&b.abs())))
        .collect();
    asked.sort_by(f32::total_cmp);
    let middle = *asked.get(asked.len() / 2)?;
    (asked.len() >= 2 && middle.abs() > 0.22).then(|| middle.exp())
}

/// Middles and lengths of what a dimension line may measure along one axis: gaps between walls,
/// and openings.
fn spans(plan: &Plan, across_x: bool) -> Vec<(f32, f32)> {
    let on = |p: Point| if across_x { (p.x, p.y) } else { (p.y, p.x) };
    let mut stops = Vec::new();
    for w in &plan.walls {
        let ((au, av), (bu, bv)) = (on(w.a), on(w.b));
        if (au - bu).abs() < 0.2 * (av - bv).abs() {
            let u = f32::midpoint(au, bu);
            stops.extend([u - w.thickness / 2.0, u, u + w.thickness / 2.0]);
        }
    }
    stops.sort_by(f32::total_cmp);
    stops.dedup_by(|a, b| (*a - *b).abs() < 4.0);
    let pairs = stops
        .iter()
        .enumerate()
        .flat_map(|(i, lo)| stops[i + 1..].iter().map(move |hi| ((lo + hi) / 2.0, hi - lo)));
    let openings = plan.openings.iter();
    let openings =
        openings.map(|o| (f32::midpoint(on(o.a).0, on(o.b).0), (on(o.a).0 - on(o.b).0).abs()));
    pairs.chain(openings).filter(|s| s.1 > 40.0).collect()
}

/// A dimension stands at the middle of the stretch it measures.
fn span_votes(spans: &[Vec<(f32, f32)>; 2], at: Point, length: f32, trust: f32) -> Vec<Vote> {
    let mut votes = Vec::new();
    for (spans, c) in spans.iter().zip([at.x, at.y]) {
        let here = spans.iter().filter(|(middle, span)| (middle - c).abs() < 0.06 * span + 8.0);
        votes.extend(here.map(|(_, span)| ((length / span).ln(), trust)));
    }
    votes
}

/// Rows of lengths printed along a side of the plan, which add up to that side.
fn chains(bounds: Rect, texts: &[(Point, &Text)]) -> Vec<Vec<Vote>> {
    let mut rows: Vec<(bool, f32, f32, f32)> = Vec::new();
    for (at, text) in texts {
        let length = match text.sizes()[..] {
            [Size::Single(v)] => v,
            [Size::Bare(v)] if v >= 800.0 => v / 10.0,
            _ => continue,
        };
        let below = !(bounds.min.y..bounds.max.y).contains(&at.y);
        let beside = !(bounds.min.x..bounds.max.x).contains(&at.x);
        if below == beside {
            continue;
        }
        let c = if below { at.y } else { at.x };
        let slack = 0.02 * bounds.width().max(bounds.height());
        match rows.iter_mut().find(|r| r.0 == below && (r.1 - c).abs() < slack) {
            Some(row) => {
                row.2 += length;
                row.3 += 1.0;
            }
            None => rows.push((below, c, length, 1.0)),
        }
    }
    let side = |below| if below { bounds.width() } else { bounds.height() };
    let vote = |r: (bool, f32, f32, f32)| {
        vec![((r.2 / side(r.0)).ln(), if r.3 >= 2.0 { 0.5 } else { 0.3 })]
    };
    rows.into_iter().map(vote).collect()
}

fn pair_votes(room: &Room, at: Point, a: f32, b: f32) -> Vec<Vote> {
    let bounds = room.bounds();
    let widths = [bounds.width(), reach(&room.outline, at, false)];
    let heights = [bounds.height(), reach(&room.outline, at, true)];
    let mut votes = Vec::new();
    for (i, w) in widths.into_iter().enumerate() {
        for (j, h) in heights.into_iter().enumerate() {
            for (x, y, trust) in [(a, b, 1.0), (b, a, 0.8)] {
                let (p, q) = ((x / w).ln(), (y / h).ln());
                let clash = (p - q).abs();
                if clash < 0.25 {
                    let mixed = if i == j { 1.0 } else { 0.9 };
                    let fit = (-0.5 * (clash / 0.1).powi(2)).exp();
                    votes.push((f32::midpoint(p, q), trust * mixed * fit));
                }
                votes.extend([(p, 0.25 * trust * trust), (q, 0.25 * trust * trust)]);
            }
        }
    }
    votes.retain(|v| v.0.is_finite());
    votes
}

/// Free length through a point, from one side of an outline to the other.
fn reach(outline: &[Point], at: Point, vertical: bool) -> f32 {
    let turn = |p: Point| if vertical { (p.y, p.x) } else { (p.x, p.y) };
    let (u, v) = turn(at);
    let (mut lo, mut hi) = (f32::NEG_INFINITY, f32::INFINITY);
    for i in 0..outline.len() {
        let (a, b) = (turn(outline[i]), turn(outline[(i + 1) % outline.len()]));
        if (a.1 > v) != (b.1 > v) {
            let hit = a.0 + (b.0 - a.0) * (v - a.1) / (b.1 - a.1);
            if hit <= u {
                lo = lo.max(hit);
            } else {
                hi = hi.min(hit);
            }
        }
    }
    hi - lo
}

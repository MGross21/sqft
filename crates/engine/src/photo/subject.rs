use super::Measured;
use super::cuboid::Sight;
use super::detect::{Seen, alike, class};
use super::prior::nearest_listed;
use super::room::Room;
use super::space::DepthMap;
use crate::geometry::{Rect, pt};
use crate::item::Kind;

const MOST: usize = 5;
/// Weight of the detector's opinion against how well the size fits a kind.
const OPINION: f32 = 4.0;
const CEILING: f32 = 3.0;

pub(super) fn measure(seen: &[Seen], map: &DepthMap, width: f32, height: f32) -> Vec<Measured> {
    let room = Room::find(map);
    subjects(seen)
        .into_iter()
        .filter_map(|(s, confidence)| {
            let sight = Sight::new(&room, map, s.bounds)?;
            let mut kinds = s.kinds();
            for k in &mut kinds {
                k.1 *= company(k.0, s, seen);
            }
            kinds.retain(|k| k.1 > 0.08);
            if sight.raised() {
                kinds.retain(|k| !matches!(k.0, Kind::Lamp | Kind::Plant));
            }
            let likeliest = kinds.iter().max_by(|a, b| a.1.total_cmp(&b.1))?.0;
            let pose = sight.explore(likeliest);
            let (kind, fit) = kinds
                .into_iter()
                .map(|(kind, likely)| {
                    let fit = sight.fit(kind, &pose);
                    (kind, fit.size, fit.cost - OPINION * likely.ln())
                })
                .min_by(|a, b| a.2.total_cmp(&b.2))
                .map(|(kind, size, _)| (kind, size))?;
            let [w, d, h] = settle(kind, fit);
            if h > CEILING {
                return None;
            }
            let scaled = |p: crate::Point| pt(p.x * width, p.y * height);
            Some(Measured {
                kind,
                confidence,
                width: w * 100.0,
                depth: d * 100.0,
                height: h * 100.0,
                bounds: Rect { min: scaled(s.bounds.min), max: scaled(s.bounds.max) },
            })
        })
        .collect()
}

/// Distinct pieces of furniture, large and central ones first.
fn subjects(seen: &[Seen]) -> Vec<(&Seen, f32)> {
    let mut ranked: Vec<(&Seen, f32)> =
        seen.iter().filter_map(|s| Some((s, s.subject()?))).collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut kept: Vec<(&Seen, f32)> = Vec::new();
    for s in ranked {
        if kept.iter().all(|k| alike(&k.0.bounds, &s.0.bounds) < 0.6) {
            kept.push(s);
        }
    }
    let part_of = |s: &(&Seen, f32), whole: &(&Seen, f32)| {
        let (a, b) = (&s.0.bounds, &whole.0.bounds);
        let share =
            |k: &(Kind, f32)| k.1 > 0.2 && whole.0.kinds().iter().any(|w| w.0 == k.0 && w.1 > 0.2);
        a.width() * a.height() < 0.8 * b.width() * b.height()
            && a.overlap(b) > 0.85 * a.width() * a.height()
            && whole.1 > 0.6 * s.1
            && s.0.kinds().iter().any(share)
    };
    let parts: Vec<bool> = kept.iter().map(|s| kept.iter().any(|w| part_of(s, w))).collect();
    let mut part = parts.into_iter();
    kept.retain(|_| !part.next().unwrap_or(false));
    let weight = |(s, score): &(&Seen, f32)| {
        let c = s.bounds.center();
        let off = (c.x - 0.5).powi(2) + (c.y - 0.55).powi(2);
        let carpet = if s.score(class::CARPET) >= *score { 0.4 } else { 1.0 };
        score * carpet * (s.bounds.width() * s.bounds.height()).sqrt() * (-3.0 * off).exp()
    };
    kept.sort_by(|a, b| weight(b).total_cmp(&weight(a)));
    if let Some(main) = kept.first().map(|(s, _)| s.bounds.width() * s.bounds.height()) {
        kept.retain(|(s, _)| {
            let b = &s.bounds;
            let cut = b.min.x < 0.01 || b.min.y < 0.01 || b.max.x > 0.99 || b.max.y > 0.99;
            !cut || b.width() * b.height() > 0.15 * main
        });
    }
    kept.truncate(MOST);
    kept
}

/// What stands around a piece hints at its use.
fn company(kind: Kind, subject: &Seen, seen: &[Seen]) -> f32 {
    use class::{BED, BOOK, CHAIR, KEYBOARD, LAPTOP, SCREEN};
    let b = &subject.bounds;
    let count = |classes: &[usize], place: &dyn Fn(&Rect) -> bool| {
        seen.iter()
            .filter(|s| classes.iter().any(|c| s.score(*c) > 0.35) && place(&s.bounds))
            .count()
    };
    let above = |o: &Rect| {
        let c = o.center();
        c.x > b.min.x && c.x < b.max.x && c.y < b.center().y && o.max.y > b.min.y - b.height() * 0.6
    };
    let within = |o: &Rect| b.contains(o.center());
    let beside = |o: &Rect| b.grown(b.width() * 0.4).overlap(o) > 0.0;
    let yes = |found: bool| if found { 3.0 } else { 1.0 };
    match kind {
        Kind::TvStand => yes(count(&[SCREEN], &above) > 0),
        Kind::Bookshelf => yes(count(&[BOOK], &within) > 1),
        Kind::Desk => yes(count(&[SCREEN, LAPTOP, KEYBOARD], &above) > 0),
        Kind::DiningTable => yes(count(&[CHAIR], &beside) > 1),
        Kind::Nightstand => yes(count(&[BED], &beside) > 0),
        Kind::OfficeChair => yes(count(&[SCREEN, LAPTOP, KEYBOARD], &beside) > 0),
        _ => 1.0,
    }
}

fn settle(kind: Kind, [w, d, h]: [f32; 3]) -> [f32; 3] {
    match kind {
        Kind::Bed => {
            let [w, d, _] = nearest_listed(kind, [w, d, h]);
            [w, d, h]
        }
        Kind::Rug => [w.max(d), w.min(d), nearest_listed(kind, [w, d, h])[2]],
        _ => [w.max(d), w.min(d), h],
    }
}

#[cfg(test)]
mod tests {
    use super::super::space::{Vec3, vec3};
    use super::*;

    const EYE: f32 = 1.4;
    const TILT: f32 = 0.45;
    const DISTANCE: f32 = 2.0;
    const TURN: f32 = 0.6;

    /// Looks down at a box standing on the floor of an empty room with a wall behind it.
    fn room_with_box([w, d, h]: [f32; 3]) -> (DepthMap, Rect) {
        let mut map = DepthMap { width: 192, height: 256, z: vec![], focal: 200.0 };
        let mut seen = Vec::new();
        for y in 0..map.height {
            for x in 0..map.width {
                let r = map.ray(x as f32 + 0.5, y as f32 + 0.5);
                let up = -r.y * TILT.cos() - TILT.sin();
                let ahead = TILT.cos() - r.y * TILT.sin();
                let turned = |v: Vec3| {
                    let (s, c) = TURN.sin_cos();
                    vec3(v.x * c - v.z * s, v.y, v.x * s + v.z * c)
                };
                let ray = turned(vec3(r.x, up, ahead));
                let eye = turned(vec3(0.0, EYE - h / 2.0, -DISTANCE));
                let span = |from: f32, along: f32, half: f32| {
                    let (a, b) = ((-half - from) / along, (half - from) / along);
                    (a.min(b), a.max(b))
                };
                let spans = [
                    span(eye.x, ray.x, w / 2.0),
                    span(eye.y, ray.y, h / 2.0),
                    span(eye.z, ray.z, d / 2.0),
                ];
                let enter = spans.iter().map(|s| s.0).fold(f32::MIN, f32::max);
                let leave = spans.iter().map(|s| s.1).fold(f32::MAX, f32::min);
                let floor = if up < 0.0 { -EYE / up } else { f32::MAX };
                let wall = (DISTANCE + 1.2) / ahead;
                let hit = enter < leave;
                if hit {
                    seen.push(pt(x as f32 / 192.0, y as f32 / 256.0));
                }
                map.z.push(if hit { enter } else { floor.min(wall) });
            }
        }
        (map, Rect::around(seen))
    }

    #[test]
    fn measures_a_box_of_unusual_size() {
        let (map, bounds) = room_with_box([1.1, 0.5, 0.75]);
        let room = Room::find(&map);
        assert!((room.eye - EYE).abs() < 0.05, "camera height {}", room.eye);
        let sight = Sight::new(&room, &map, bounds).unwrap();
        let fit = sight.fit(Kind::Dresser, &sight.explore(Kind::Dresser));
        for (got, truth) in fit.size.into_iter().zip([1.1, 0.5, 0.75]) {
            assert!((got / truth - 1.0).abs() < 0.12, "{:?}", fit.size);
        }
    }
}

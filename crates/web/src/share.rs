//! Places as links and files. Both may come from anyone, so nothing in them is trusted.
use crate::{
    data::{Home, MAX_COUNT},
    draw::TONES,
};
use base64::{Engine as _, prelude::BASE64_URL_SAFE_NO_PAD as BASE64};
use miniz_oxide::{deflate::compress_to_vec, inflate::decompress_to_vec_with_limit};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqft_engine::{Placement, Point, Rect};
use std::{
    collections::{BTreeSet, hash_map::DefaultHasher},
    hash::{Hash as _, Hasher as _},
};

const KEY: &str = "#place=";
const LONGEST_LINK: usize = 200_000;
const LARGEST_PLACE: usize = 2_000_000;
pub const LARGEST_FILE: f64 = 50e6;
/// Centimetres.
const FARTHEST: f32 = 10_000.0;
const LARGEST_PLAN: f32 = 6_000.0;
const MOST_PIECES: u32 = 200;

#[derive(Serialize, Deserialize)]
struct Backup {
    sqft: u32,
    places: Vec<Home>,
}

/// The part of a link after the page's address. Holds the place itself, with its first layout only.
pub fn to_fragment(home: &Home) -> Option<String> {
    let mut home = home.clone();
    (home.id, home.changed) = (0, 0.0);
    home.layouts.truncate(1);
    for layout in &mut home.layouts {
        layout.score.notes.clear();
    }
    let mut value = serde_json::to_value(home).ok()?;
    round(&mut value);
    let json = serde_json::to_vec(&value).ok()?;
    Some(format!("{KEY}{}", BASE64.encode(compress_to_vec(&json, 9))))
}

/// `None` when the address holds no place at all. The same link always gives the same id.
pub fn from_fragment(fragment: &str) -> Option<Result<Home, ()>> {
    let code = fragment.strip_prefix(KEY)?;
    let read = || {
        let code = (code.len() < LONGEST_LINK).then_some(code)?;
        let packed = BASE64.decode(code).ok()?;
        let json = decompress_to_vec_with_limit(&packed, LARGEST_PLACE).ok()?;
        let home = sound(serde_json::from_slice(&json).ok()?)?;
        let mut hasher = DefaultHasher::new();
        packed.hash(&mut hasher);
        Some(Home { id: hasher.finish() as u32, ..home })
    };
    Some(read().ok_or(()))
}

pub fn to_backup(places: Vec<Home>) -> Option<String> {
    serde_json::to_string(&Backup { sqft: 1, places }).ok()
}

/// Leaves out places that make no sense.
pub fn from_backup(text: &str) -> Option<Vec<Home>> {
    let backup: Backup = serde_json::from_str(text).ok()?;
    Some(backup.places.into_iter().filter_map(sound).collect())
}

/// Tenths of a millimetre only make links longer.
fn round(value: &mut Value) {
    match value {
        Value::Number(n) if !n.is_u64() => {
            if let Some(v) = n.as_f64() {
                *value = ((v * 10.0).round() / 10.0).into();
            }
        }
        Value::Array(all) => all.iter_mut().for_each(round),
        Value::Object(all) => all.values_mut().for_each(round),
        _ => {}
    }
}

fn sound(mut home: Home) -> Option<Home> {
    let near = |p: &Point| p.x.abs() < FARTHEST && p.y.abs() < FARTHEST;
    let rect = |r: &Rect| near(&r.min) && near(&r.max) && r.min.x <= r.max.x && r.min.y <= r.max.y;
    let placed = |p: &Placement| near(&p.center) && p.turn < 4;
    let plan = &home.plan;
    let points = plan.rooms.iter().map(|r| r.outline.len()).sum::<usize>();
    let plan_sound = plan.walls.len() < 1_000
        && plan.openings.len() < 1_000
        && plan.blocked.len() < 1_000
        && plan.rooms.len() < 200
        && points < 10_000
        && plan.rooms.iter().all(|r| r.outline.len() > 2 && r.outline.iter().all(near))
        && plan
            .walls
            .iter()
            .all(|w| near(&w.a) && near(&w.b) && (0.0..200.0).contains(&w.thickness))
        && plan.openings.iter().all(|o| near(&o.a) && near(&o.b))
        && plan.blocked.iter().all(rect);
    if !plan_sound {
        return None;
    }
    if !plan.walls.is_empty() || !plan.rooms.is_empty() {
        let b = plan.bounds();
        if b.width() > LARGEST_PLAN || b.height() > LARGEST_PLAN {
            return None;
        }
    }

    let ids: BTreeSet<u32> = home.pieces.iter().map(|p| p.item.id).collect();
    let pieces_sound = ids.len() == home.pieces.len()
        && home.pieces.iter().all(|p| {
            let size = |v: f32| (0.1..=700.0).contains(&v);
            p.item.id < 1_000_000
                && (1..=MAX_COUNT).contains(&p.count)
                && p.tone.is_none_or(|t| t < TONES)
                && [p.item.width, p.item.depth, p.item.height].into_iter().all(size)
        })
        && home.pieces.iter().map(|p| p.count).sum::<u32>() <= MOST_PIECES;
    let layouts_sound = home.layouts.len() <= 50
        && home
            .layouts
            .iter()
            .all(|l| l.placements.len() <= MOST_PIECES as usize && l.placements.iter().all(placed));
    if !pieces_sound
        || !layouts_sound
        || home.next_piece > 2_000_000
        || !home.keep.values().all(near)
        || !home.pinned.values().all(placed)
    {
        return None;
    }

    home.changed = if home.changed.is_finite() { home.changed } else { 0.0 };
    shorten(&mut home.name);
    home.pieces.iter_mut().for_each(|p| shorten(&mut p.item.name));
    Some(home)
}

fn shorten(name: &mut String) {
    *name = name.chars().filter(|c| !c.is_control()).take(40).collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        data::starter,
        samples::{SAMPLES, furnished},
    };

    fn place() -> Home {
        Home {
            name: "Zoë's flat".into(),
            plan: SAMPLES[2].plan(),
            pieces: starter(false),
            layouts: vec![furnished(2)],
            ..Home::default()
        }
    }

    fn packed(home: &Home) -> String {
        let json = serde_json::to_vec(home).unwrap();
        format!("{KEY}{}", BASE64.encode(compress_to_vec(&json, 6)))
    }

    #[test]
    fn a_link_brings_back_the_same_place() {
        let link = to_fragment(&place()).unwrap();
        assert!(link.len() < 6_000, "{}", link.len());
        let back = from_fragment(&link).unwrap().unwrap();
        assert_eq!(back.id, from_fragment(&link).unwrap().unwrap().id);
        assert_eq!((&back.name, &back.pieces.len()), (&place().name, &place().pieces.len()));
        assert_eq!(back.plan.rooms.len(), place().plan.rooms.len());
        for (a, b) in back.layouts[0].placements.iter().zip(&place().layouts[0].placements) {
            assert!(a.item == b.item && a.center.distance(b.center) < 0.1);
        }
    }

    #[test]
    fn a_backup_brings_back_every_place() {
        let text = to_backup(vec![place(), place()]).unwrap();
        assert_eq!(from_backup(&text).unwrap(), [place(), place()]);
        assert!(from_backup("{}").is_none());
    }

    #[test]
    fn broken_or_hostile_links_are_refused() {
        assert!(from_fragment("").is_none());
        assert!(from_fragment("#top").is_none());
        let refused = |link: &str| assert_eq!(from_fragment(link), Some(Err(())), "{link:.60}");
        refused("#place=");
        refused("#place=not/base64");
        let link = to_fragment(&place()).unwrap();
        refused(&link[..link.len() / 2]);
        let bomb = compress_to_vec(&vec![b' '; 50_000_000], 9);
        refused(&format!("{KEY}{}", BASE64.encode(bomb)));

        let spoil = |change: fn(&mut Home)| {
            let mut home = place();
            change(&mut home);
            refused(&packed(&home));
        };
        spoil(|h| h.plan.walls[0].a.x = 1e30);
        spoil(|h| h.plan.walls[0].a.x = -9_000.0);
        spoil(|h| h.plan.rooms[0].outline.clear());
        spoil(|h| h.pieces[0].item.id = u32::MAX);
        spoil(|h| h.pieces[0].item.id = h.pieces[1].item.id);
        spoil(|h| h.pieces[0].item.width = -5.0);
        spoil(|h| h.pieces[0].count = 4_000_000_000);
        spoil(|h| h.layouts[0].placements[0].turn = 200);
    }
}

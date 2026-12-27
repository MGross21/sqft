use super::field::{Entry, RoomInfo};
use crate::geometry::{Point, pt};
use crate::item::{Item, Kind};

/// How far into a room someone in the doorway notices what stands there.
const GREETING: f32 = 250.0;
pub(super) const TALL: f32 = 110.0;
const FAR_WINDOW: f32 = 600.0;

/// Preferences that settle a choice between layouts which are otherwise alike.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Outlook {
    /// The foot of a bed points at the door.
    pub in_line: f32,
    /// No door can be seen from the pillow.
    pub hidden_door: f32,
    /// A window shines behind a screen or onto it.
    pub screen_glare: f32,
    /// Someone walking in faces a tall piece or the back of a seat.
    pub greeting: f32,
}

impl Outlook {
    pub(super) fn new(item: &Item, center: Point, turn: u8, room: &RoomInfo) -> Self {
        let view = View { item, center, turn };
        let mut outlook = Self::default();
        if item.kind == Kind::Bed && !room.entries.is_empty() {
            let in_line = |e: &Entry| view.across(e.center, e.inward, e.width).max(0.0);
            outlook.in_line = room.entries.iter().map(in_line).fold(0.0, f32::max);
            let head = 20.0 - item.depth / 2.0;
            if room.entries.iter().all(|e| view.local(e.center).y < head) {
                outlook.hidden_door = 0.4;
            }
        }
        if matches!(item.kind, Kind::TvStand | Kind::Desk) {
            let glare = |e: &Entry| {
                let across = view.across(e.center, e.inward, e.width);
                if across < 0.0 {
                    if item.kind == Kind::TvStand { -across } else { 0.0 }
                } else {
                    0.6 * across * (1.0 - view.local(e.center).y / FAR_WINDOW).max(0.0)
                }
            };
            outlook.screen_glare = room.windows.iter().map(glare).fold(0.0, f32::max);
        }
        outlook.greeting = room.entries.iter().map(|e| view.greets(e)).fold(0.0, f32::max);
        outlook
    }

    pub(super) fn total(&self) -> f32 {
        self.in_line + self.hidden_door + self.screen_glare + self.greeting
    }
}

struct View<'a> {
    item: &'a Item,
    center: Point,
    turn: u8,
}

impl View<'_> {
    /// Relative to the piece when it faces +y.
    fn local(&self, p: Point) -> Point {
        (p - self.center).turned((4 - self.turn) % 4)
    }

    /// Share of an opening's width straight ahead of the piece, or negative when straight behind it. Zero for openings to its sides.
    fn across(&self, center: Point, inward: Point, width: f32) -> f32 {
        if inward.turned((4 - self.turn) % 4).y.abs() < 0.7 {
            return 0.0;
        }
        let at = self.local(center);
        shared(at.x, width, self.item.width).copysign(at.y)
    }

    fn greets(&self, entry: &Entry) -> f32 {
        let facing = pt(0.0, 1.0).turned(self.turn);
        let from_behind = facing.dot(entry.inward) > 0.7;
        let weight = match self.item.kind {
            Kind::Bed | Kind::Rug | Kind::Plant | Kind::Lamp => 0.0,
            _ if self.item.height > TALL => 1.0,
            Kind::Sofa | Kind::Sectional | Kind::Armchair if from_behind => 0.6,
            _ => 0.0,
        };
        if weight == 0.0 {
            return 0.0;
        }
        let away = self.center - entry.center;
        let (ahead, aside) = (away.dot(entry.inward), away.dot(entry.inward.turned(1)));
        if ahead <= 0.0 {
            return 0.0;
        }
        let sideways = facing.dot(entry.inward).abs() < 0.7;
        let (w, d) = (self.item.width, self.item.depth);
        let (w, d) = if sideways { (d, w) } else { (w, d) };
        let near = ahead - d / 2.0;
        weight * shared(aside, entry.width, w) * (1.0 - near / GREETING).clamp(0.0, 1.0)
    }
}

/// Overlap of two centred spans `offset` apart, as a share of the narrower one.
fn shared(offset: f32, a: f32, b: f32) -> f32 {
    let both = f32::midpoint(a, b) - offset.abs();
    (both / a.min(b)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Rect;
    use crate::plan::RoomKind;

    fn opening(x: f32, y: f32, inward: Point) -> Entry {
        Entry { center: pt(x, y), inward, width: 90.0 }
    }

    /// 400 cm square, with a door at the bottom edge unless told otherwise.
    fn room(entries: Vec<Entry>, windows: Vec<Entry>) -> RoomInfo {
        let bounds = Rect { min: pt(0.0, 0.0), max: pt(400.0, 400.0) };
        let (kind, center) = (RoomKind::Bedroom, bounds.center());
        RoomInfo { kind, bounds, center, area: 160_000.0, windows, entries }
    }

    fn outlook(kind: Kind, x: f32, y: f32, turn: u8, room: &RoomInfo) -> Outlook {
        Outlook::new(&Item::new(1, kind), pt(x, y), turn, room)
    }

    #[test]
    fn beds_see_the_door_but_do_not_point_at_it() {
        let up = pt(0.0, -1.0);
        let across = room(vec![opening(200.0, 400.0, up)], Vec::new());
        assert!(outlook(Kind::Bed, 200.0, 102.0, 0, &across).in_line > 0.9);
        let corner = room(vec![opening(345.0, 400.0, up)], Vec::new());
        let good = outlook(Kind::Bed, 90.0, 102.0, 0, &corner);
        assert_eq!(good.total(), 0.0, "{good:?}");
        let behind = outlook(Kind::Bed, 90.0, 298.0, 2, &corner);
        assert!(behind.hidden_door > 0.0 && behind.in_line == 0.0, "{behind:?}");
    }

    #[test]
    fn beds_ignore_doors_beside_them() {
        let side = room(vec![opening(400.0, 150.0, pt(-1.0, 0.0))], Vec::new());
        assert_eq!(outlook(Kind::Bed, 200.0, 102.0, 0, &side).total(), 0.0);
    }

    #[test]
    fn screens_like_windows_at_their_side() {
        let window = |x, y, inward| room(Vec::new(), vec![opening(x, y, inward)]);
        let behind = window(200.0, 0.0, pt(0.0, 1.0));
        let opposite = window(200.0, 400.0, pt(0.0, -1.0));
        let beside = window(0.0, 100.0, pt(1.0, 0.0));
        let glare = |kind, room| outlook(kind, 200.0, 30.0, 0, room).screen_glare;
        assert!(glare(Kind::TvStand, &behind) > 0.9);
        assert!(glare(Kind::TvStand, &opposite) > 0.1);
        assert_eq!(glare(Kind::TvStand, &beside), 0.0);
        assert_eq!(glare(Kind::Desk, &behind), 0.0);
        assert!(glare(Kind::Desk, &opposite) > 0.1);
    }

    #[test]
    fn entrances_look_onto_open_space() {
        let door = room(vec![opening(200.0, 0.0, pt(0.0, 1.0))], Vec::new());
        assert!(outlook(Kind::Bookshelf, 200.0, 100.0, 2, &door).greeting > 0.5);
        assert!(outlook(Kind::Sofa, 200.0, 140.0, 0, &door).greeting > 0.2);
        assert_eq!(outlook(Kind::Sofa, 200.0, 340.0, 2, &door).greeting, 0.0);
        assert_eq!(outlook(Kind::Bookshelf, 360.0, 100.0, 1, &door).greeting, 0.0);
        assert_eq!(outlook(Kind::CoffeeTable, 200.0, 100.0, 0, &door).greeting, 0.0);
    }
}

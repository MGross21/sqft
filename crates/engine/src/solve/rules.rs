use crate::geometry::{Point, pt};
use crate::item::{Item, Kind};
use crate::plan::RoomKind;

pub(super) const NEVER: f32 = f32::INFINITY;
pub(super) const WALKWAY: f32 = 91.0;
pub(super) const SQUEEZE: f32 = 60.0;
pub(super) const WHEELCHAIR: f32 = 91.0;
pub(super) const COFFEE_GAP: f32 = 41.0;
const SEAT_DEPTH: f32 = 92.0;

/// Floor that should stay free beside a piece, in centimetres.
#[derive(Clone, Copy, Default)]
pub(super) struct Clearance {
    pub front: f32,
    pub sides: f32,
    pub back: f32,
}

pub(super) const fn clearance(kind: Kind) -> Clearance {
    let (front, sides, back) = match kind {
        Kind::Bed => (75.0, 60.0, 0.0),
        Kind::Dresser | Kind::Wardrobe => (90.0, 0.0, 0.0),
        Kind::Bookshelf => (75.0, 0.0, 0.0),
        Kind::Desk => (95.0, 0.0, 0.0),
        Kind::TvStand => (100.0, 0.0, 0.0),
        Kind::Sofa | Kind::Sectional | Kind::Armchair => (45.0, 0.0, 0.0),
        Kind::DiningTable => (90.0, 80.0, 90.0),
        Kind::OfficeChair | Kind::DiningChair => (0.0, 0.0, 35.0),
        Kind::Nightstand | Kind::Bench | Kind::Other => (35.0, 0.0, 0.0),
        _ => (0.0, 0.0, 0.0),
    };
    Clearance { front, sides, back }
}

/// How much a piece wants its back on a wall.
pub(super) const fn wall_pull(kind: Kind) -> f32 {
    match kind {
        Kind::Wardrobe | Kind::Bookshelf | Kind::Dresser => 5.0,
        Kind::TvStand => 8.0,
        Kind::Bed => 4.0,
        Kind::Desk | Kind::Other => 2.0,
        Kind::Sofa | Kind::Sectional | Kind::Bench => 1.2,
        Kind::Nightstand => 1.0,
        Kind::Plant | Kind::Lamp => 1.5,
        Kind::SideTable | Kind::Armchair => 0.3,
        _ => 0.0,
    }
}

pub(super) fn room_cost(kind: Kind, room: RoomKind) -> f32 {
    use RoomKind::{
        Balcony, Bathroom, Bedroom, Closet, Dining, Hall, Kitchen, Living, Office, Other,
    };
    if matches!(room, Bathroom | Closet) || (room == Balcony && kind != Kind::Plant) {
        return NEVER;
    }
    match kind {
        Kind::Bed | Kind::Nightstand => match room {
            Bedroom => 0.0,
            Other => 1.0,
            Office => 3.0,
            Living => 6.0,
            Dining => 9.0,
            _ => NEVER,
        },
        Kind::Dresser | Kind::Wardrobe => match room {
            Bedroom => 0.0,
            Other | Office => 1.5,
            Hall => 2.5,
            Living => 4.0,
            Dining => 5.0,
            _ => NEVER,
        },
        Kind::Sofa | Kind::Sectional | Kind::CoffeeTable | Kind::TvStand => match room {
            Living => 0.0,
            Other => 2.0,
            Dining | Office => 4.0,
            Bedroom => 6.0,
            _ => NEVER,
        },
        Kind::Armchair | Kind::SideTable | Kind::Lamp | Kind::Rug => match room {
            Living => 0.0,
            Other | Office | Bedroom => 1.0,
            Dining => 2.0,
            Hall => 4.0,
            _ => NEVER,
        },
        Kind::Desk | Kind::OfficeChair => match room {
            Office => 0.0,
            Bedroom | Other => 1.0,
            Living => 1.3,
            Dining => 2.0,
            _ => NEVER,
        },
        Kind::DiningTable | Kind::DiningChair => match room {
            Dining => 0.0,
            Kitchen => 1.0,
            Living | Other => 1.5,
            Office => 5.0,
            Bedroom => 9.0,
            _ => NEVER,
        },
        Kind::Bookshelf => match room {
            Living | Office => 0.0,
            Other | Bedroom | Dining => 0.6,
            Hall => 1.5,
            _ => NEVER,
        },
        Kind::Bench | Kind::Other => match room {
            Kitchen => 4.0,
            _ => 0.5,
        },
        Kind::Plant => match room {
            Living | Balcony => 0.0,
            _ => 0.5,
        },
    }
}

/// Pairs that belong together, so neither counts as crowding the other.
pub(super) fn companions(a: Kind, b: Kind) -> bool {
    let pair = |a, b| match a {
        Kind::Desk => b == Kind::OfficeChair,
        Kind::DiningTable => matches!(b, Kind::DiningChair | Kind::Bench),
        Kind::Bed => matches!(b, Kind::Nightstand | Kind::Bench | Kind::Lamp),
        Kind::DiningChair => matches!(b, Kind::DiningChair | Kind::Bench),
        Kind::Sofa | Kind::Sectional | Kind::Armchair => {
            matches!(b, Kind::CoffeeTable | Kind::SideTable | Kind::Lamp | Kind::Armchair)
        }
        _ => false,
    };
    a == Kind::Rug || b == Kind::Rug || pair(a, b) || pair(b, a)
}

pub(super) struct Slot {
    pub offset: Point,
    pub turn: u8,
    pub tilted: bool,
    pub extra: f32,
}

pub(super) const fn anchors(kind: Kind) -> &'static [Kind] {
    match kind {
        Kind::Nightstand => &[Kind::Bed],
        Kind::CoffeeTable | Kind::Armchair => &[Kind::Sofa, Kind::Sectional],
        Kind::SideTable => &[Kind::Sofa, Kind::Sectional, Kind::Armchair],
        Kind::Lamp => &[Kind::Sofa, Kind::Sectional, Kind::Armchair, Kind::Bed, Kind::Desk],
        Kind::OfficeChair => &[Kind::Desk],
        Kind::DiningChair => &[Kind::DiningTable],
        Kind::Bench => &[Kind::Bed, Kind::DiningTable],
        Kind::Rug => {
            &[Kind::CoffeeTable, Kind::Sofa, Kind::Sectional, Kind::Bed, Kind::DiningTable]
        }
        _ => &[],
    }
}

/// Ideal spots for `item` around `anchor`, relative to the anchor facing turn 0.
pub(super) fn slots(anchor: &Item, item: &Item, out: &mut Vec<Slot>) {
    out.clear();
    let (aw, ad) = (anchor.width / 2.0, anchor.depth / 2.0);
    let (w, d) = (item.width / 2.0, item.depth / 2.0);
    let mut add = |x: f32, y: f32, turn: u8, tilted: bool, extra: f32| {
        out.push(Slot { offset: pt(x, y), turn, tilted, extra });
    };
    let l_shaped = anchor.kind == Kind::Sectional && anchor.depth > SEAT_DEPTH + 10.0;
    let (seat_front, open_x) = if l_shaped {
        (SEAT_DEPTH - ad, if anchor.chaise_right { -SEAT_DEPTH / 2.0 } else { SEAT_DEPTH / 2.0 })
    } else {
        (ad, 0.0)
    };
    if item.kind == Kind::Armchair {
        let (x, y) = (aw + item.tilted_reach() - 10.0, seat_front + COFFEE_GAP + 20.0);
        add(-x, y, 3, true, 0.05);
        add(x, y, 0, true, 0.05);
    }
    let mut slot = |x: f32, y: f32, turn: u8, extra: f32| add(x, y, turn, false, extra);
    match (item.kind, anchor.kind) {
        (Kind::Nightstand, _) => {
            slot(-aw - w - 3.0, d - ad, 0, 0.0);
            slot(aw + w + 3.0, d - ad, 0, 0.0);
        }
        (Kind::CoffeeTable, _) => slot(open_x, seat_front + COFFEE_GAP + d, 0, 0.0),
        (Kind::Armchair, _) => {
            let y = seat_front + COFFEE_GAP + 25.0;
            slot(-aw - d + 15.0, y, 3, 0.0);
            slot(aw + d - 15.0, y, 1, 0.0);
            slot(-aw - w - 15.0, d - ad, 0, 0.3);
            slot(aw + w + 15.0, d - ad, 0, 0.3);
            for x in [-w - 10.0, 0.0, w + 10.0] {
                slot(open_x + x, seat_front + 2.0 * COFFEE_GAP + 60.0 + d, 2, 0.3);
            }
        }
        (Kind::SideTable, _) => {
            slot(-aw - w - 3.0, d - ad + 10.0, 0, 0.0);
            slot(aw + w + 3.0, d - ad + 10.0, 0, 0.0);
        }
        (Kind::Lamp, _) => {
            slot(-aw - w - 4.0, d - ad, 0, 0.1);
            slot(aw + w + 4.0, d - ad, 0, 0.1);
        }
        (Kind::OfficeChair, _) => slot(0.0, ad + d + 2.0, 2, 0.0),
        (Kind::DiningChair, _) => {
            let along = ((anchor.width / (item.width + 6.0)) as u32).max(1);
            let pitch = anchor.width / along as f32;
            for i in 0..along {
                let x = (i as f32 + 0.5) * pitch - aw;
                slot(x, ad + d + 2.0, 2, 0.0);
                slot(x, -ad - d - 2.0, 0, 0.0);
            }
            let end = if along > 1 { 0.35 } else { 0.05 };
            slot(-aw - d - 2.0, 0.0, 3, end);
            slot(aw + d + 2.0, 0.0, 1, end);
        }
        (Kind::Bench, Kind::Bed) => slot(0.0, ad + d + 5.0, 0, 0.0),
        (Kind::Bench, _) => {
            slot(0.0, ad + d + 2.0, 2, 0.1);
            slot(0.0, -ad - d - 2.0, 0, 0.1);
        }
        (Kind::Rug, Kind::Bed) => {
            slot(0.0, ad * 0.35, 0, 0.5);
            slot(0.0, ad * 0.35, 1, 0.6);
        }
        (Kind::Rug, Kind::CoffeeTable) => slot(0.0, 0.0, 0, 0.0),
        (Kind::Rug, Kind::DiningTable) => slot(0.0, 0.0, 0, 0.4),
        (Kind::Rug, _) => slot(open_x, seat_front + (d - 25.0).max(COFFEE_GAP + 31.0), 0, 0.0),
        _ => {}
    }
}

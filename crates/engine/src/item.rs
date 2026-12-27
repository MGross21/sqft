use crate::geometry::{Point, Rect, pt};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Bed,
    Nightstand,
    Dresser,
    Wardrobe,
    Sofa,
    Sectional,
    Armchair,
    CoffeeTable,
    SideTable,
    TvStand,
    Bookshelf,
    Desk,
    OfficeChair,
    DiningTable,
    DiningChair,
    Bench,
    Plant,
    Lamp,
    Rug,
    Other,
}

impl Kind {
    pub const ALL: [Kind; 20] = [
        Kind::Bed,
        Kind::Nightstand,
        Kind::Dresser,
        Kind::Wardrobe,
        Kind::Sofa,
        Kind::Sectional,
        Kind::Armchair,
        Kind::CoffeeTable,
        Kind::SideTable,
        Kind::TvStand,
        Kind::Bookshelf,
        Kind::Desk,
        Kind::OfficeChair,
        Kind::DiningTable,
        Kind::DiningChair,
        Kind::Bench,
        Kind::Plant,
        Kind::Lamp,
        Kind::Rug,
        Kind::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Bed => "Bed",
            Kind::Nightstand => "Nightstand",
            Kind::Dresser => "Dresser",
            Kind::Wardrobe => "Wardrobe",
            Kind::Sofa => "Sofa",
            Kind::Sectional => "Sectional",
            Kind::Armchair => "Armchair",
            Kind::CoffeeTable => "Coffee table",
            Kind::SideTable => "Side table",
            Kind::TvStand => "TV stand",
            Kind::Bookshelf => "Bookshelf",
            Kind::Desk => "Desk",
            Kind::OfficeChair => "Desk chair",
            Kind::DiningTable => "Dining table",
            Kind::DiningChair => "Dining chair",
            Kind::Bench => "Bench",
            Kind::Plant => "Plant",
            Kind::Lamp => "Floor lamp",
            Kind::Rug => "Rug",
            Kind::Other => "Other",
        }
    }

    /// Common sizes as (name, width, depth, height) in inches; the first is the default.
    pub fn sizes(self) -> &'static [(&'static str, f32, f32, f32)] {
        match self {
            Kind::Bed => &[
                ("Queen", 60.0, 80.0, 45.0),
                ("Twin", 38.0, 75.0, 40.0),
                ("Twin XL", 38.0, 80.0, 40.0),
                ("Full", 54.0, 75.0, 45.0),
                ("King", 76.0, 80.0, 48.0),
                ("Cal king", 72.0, 84.0, 48.0),
            ],
            Kind::Nightstand => &[("Standard", 20.0, 16.0, 24.0), ("Wide", 26.0, 18.0, 26.0)],
            Kind::Dresser => &[
                ("6-drawer", 60.0, 18.0, 34.0),
                ("3-drawer", 32.0, 18.0, 32.0),
                ("Tall", 36.0, 18.0, 50.0),
            ],
            Kind::Wardrobe => &[("Two-door", 40.0, 24.0, 76.0), ("Three-door", 59.0, 24.0, 79.0)],
            Kind::Sofa => &[
                ("Three-seat", 84.0, 36.0, 34.0),
                ("Loveseat", 60.0, 36.0, 34.0),
                ("Long", 96.0, 38.0, 34.0),
            ],
            Kind::Sectional => {
                &[("With chaise", 100.0, 64.0, 34.0), ("Large L", 112.0, 86.0, 34.0)]
            }
            Kind::Armchair => &[("Standard", 32.0, 33.0, 34.0), ("Recliner", 36.0, 38.0, 41.0)],
            Kind::CoffeeTable => &[("Standard", 46.0, 24.0, 17.0), ("Square", 34.0, 34.0, 17.0)],
            Kind::SideTable => &[("Standard", 20.0, 20.0, 22.0)],
            Kind::TvStand => &[
                ("Medium", 60.0, 16.0, 22.0),
                ("Small", 48.0, 16.0, 22.0),
                ("Wide", 72.0, 16.0, 22.0),
            ],
            Kind::Bookshelf => &[("Standard", 32.0, 12.0, 72.0), ("Cube 4x2", 58.0, 15.0, 30.0)],
            Kind::Desk => &[
                ("Medium", 55.0, 28.0, 30.0),
                ("Small", 40.0, 22.0, 30.0),
                ("Large", 63.0, 32.0, 30.0),
            ],
            Kind::OfficeChair => &[("Standard", 25.0, 25.0, 40.0)],
            Kind::DiningTable => &[
                ("Seats 4", 48.0, 30.0, 30.0),
                ("Seats 6", 72.0, 36.0, 30.0),
                ("Bistro", 30.0, 30.0, 30.0),
            ],
            Kind::DiningChair => &[("Standard", 18.0, 20.0, 34.0)],
            Kind::Bench => &[("Standard", 48.0, 16.0, 18.0)],
            Kind::Plant => &[("Medium", 16.0, 16.0, 48.0), ("Small", 10.0, 10.0, 20.0)],
            Kind::Lamp => &[("Standard", 14.0, 14.0, 60.0)],
            Kind::Rug => &[
                ("5 x 8", 96.0, 60.0, 0.5),
                ("8 x 10", 120.0, 96.0, 0.5),
                ("4 x 6", 72.0, 48.0, 0.5),
            ],
            Kind::Other => &[("Box", 30.0, 20.0, 30.0)],
        }
    }
}

/// One physical piece. Facing turn 0 its back is up (-y) and its front is down (+y).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: u32,
    pub kind: Kind,
    pub name: String,
    /// Centimetres, side to side.
    pub width: f32,
    /// Centimetres, back to front.
    pub depth: f32,
    pub height: f32,
    /// Sectionals only: the long seat is on the right when seen from above, back up.
    #[serde(default)]
    pub chaise_right: bool,
    /// Index into `Plan::rooms` when the owner insists on a room.
    #[serde(default)]
    pub room: Option<usize>,
}

pub const INCH: f32 = 2.54;
const SEAT_DEPTH: f32 = 92.0;

impl Item {
    pub fn new(id: u32, kind: Kind) -> Item {
        let (_, w, d, h) = kind.sizes()[0];
        Item {
            id,
            kind,
            name: kind.label().into(),
            width: w * INCH,
            depth: d * INCH,
            height: h * INCH,
            chaise_right: false,
            room: None,
        }
    }

    /// Solid footprint parts when placed; two for an L-shaped sectional, otherwise one.
    pub fn footprint(&self, center: Point, turn: u8) -> impl Iterator<Item = Rect> + use<> {
        let (w, d) = (self.width / 2.0, self.depth / 2.0);
        let whole = Rect { min: pt(-w, -d), max: pt(w, d) };
        let (first, second) = if self.kind == Kind::Sectional && self.depth > SEAT_DEPTH + 10.0 {
            let seat = Rect { min: pt(-w, -d), max: pt(w, -d + SEAT_DEPTH) };
            let (l, r) =
                if self.chaise_right { (w - SEAT_DEPTH, w) } else { (-w, -w + SEAT_DEPTH) };
            (seat, Some(Rect { min: pt(l, -d + SEAT_DEPTH), max: pt(r, d) }))
        } else {
            (whole, None)
        };
        std::iter::once(first)
            .chain(second)
            .map(move |r| Rect::around([center + r.min.turned(turn), center + r.max.turned(turn)]))
    }

    pub fn bounds(&self, center: Point, turn: u8) -> Rect {
        let (w, d) = if turn.is_multiple_of(2) {
            (self.width, self.depth)
        } else {
            (self.depth, self.width)
        };
        Rect::centered(center, w, d)
    }
}

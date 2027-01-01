use crate::{
    draw::{Dressed, default_tone},
    engine::Wants,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sqft_engine::{Item, Kind, Layout, Placement, Plan, Point};
use std::collections::BTreeMap;

pub const MAX_COUNT: u32 = 12;

/// One line of the inventory, standing for `count` identical pieces.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    pub item: Item,
    pub count: u32,
    /// Chosen by the owner, otherwise picked for the piece.
    #[serde(default)]
    pub tone: Option<u8>,
}

impl Piece {
    pub const fn new(item: Item, count: u32) -> Self {
        Self { item, count, tone: None }
    }

    pub fn dressed(&self) -> Dressed {
        let tone = self.tone.unwrap_or_else(|| default_tone(self.item.kind, self.item.id));
        Dressed { item: self.item.clone(), tone }
    }

    pub fn copies(&self) -> impl Iterator<Item = Dressed> + use<> {
        let one = self.dressed();
        (0..self.count).map(move |n| {
            let id = copy_id(one.item.id, n);
            Dressed { item: Item { id, ..one.item.clone() }, tone: one.tone }
        })
    }
}

const fn copy_id(piece: u32, n: u32) -> u32 {
    piece * 100 + n
}

pub const fn piece_of(item: u32) -> u32 {
    item / 100
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Home {
    pub id: u32,
    pub name: String,
    pub plan: Plan,
    #[serde(default)]
    pub pieces: Vec<Piece>,
    /// Ids below this have been given out, so tape and layouts never pass to another piece.
    #[serde(default)]
    pub next_piece: u32,
    /// Piece id to a spot inside the room it must stay in.
    #[serde(default)]
    pub keep: BTreeMap<u32, Point>,
    /// By item id.
    #[serde(default)]
    pub pinned: BTreeMap<u32, Placement>,
    #[serde(default)]
    pub wants: Wants,
    #[serde(default)]
    pub layouts: Vec<Layout>,
    /// Milliseconds since 1970.
    #[serde(default)]
    pub changed: f64,
}

impl Home {
    pub fn same_as(&self, other: &Self) -> bool {
        Self { changed: 0.0, ..self.clone() } == Self { changed: 0.0, ..other.clone() }
    }
}

pub fn starter(small: bool) -> Vec<Piece> {
    let full = [
        (Kind::Bed, 0, 1),
        (Kind::Nightstand, 0, 2),
        (Kind::Dresser, 0, 1),
        (Kind::Sofa, 0, 1),
        (Kind::Armchair, 0, 1),
        (Kind::CoffeeTable, 0, 1),
        (Kind::TvStand, 0, 1),
        (Kind::Bookshelf, 0, 1),
        (Kind::DiningTable, 0, 1),
        (Kind::DiningChair, 0, 4),
        (Kind::Desk, 1, 1),
        (Kind::OfficeChair, 0, 1),
        (Kind::Rug, 0, 1),
        (Kind::Lamp, 0, 1),
        (Kind::Plant, 0, 2),
    ];
    let compact = [
        (Kind::Bed, 3, 1),
        (Kind::Nightstand, 0, 1),
        (Kind::Dresser, 1, 1),
        (Kind::Sofa, 1, 1),
        (Kind::CoffeeTable, 1, 1),
        (Kind::TvStand, 1, 1),
        (Kind::Desk, 1, 1),
        (Kind::OfficeChair, 0, 1),
        (Kind::Bookshelf, 0, 1),
        (Kind::Rug, 2, 1),
        (Kind::Plant, 0, 1),
    ];
    let set: &[_] = if small { &compact } else { &full };
    set.iter()
        .zip(1..)
        .map(|(&(kind, size, count), id)| Piece::new(sized(id, kind, size), count))
        .collect()
}

pub fn sized(id: u32, kind: Kind, size: usize) -> Item {
    let (_, w, d, h) = kind.sizes()[size];
    let inch = sqft_engine::item::INCH;
    Item { width: w * inch, depth: d * inch, height: h * inch, ..Item::new(id, kind) }
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

pub fn load<T: DeserializeOwned>(key: &str) -> Option<T> {
    serde_json::from_str(&storage()?.get_item(&format!("sqft.{key}")).ok()??).ok()
}

/// False when the browser refused, usually because its storage is full.
#[must_use]
pub fn save<T: Serialize>(key: &str, value: &T) -> bool {
    let (Some(s), Ok(json)) = (storage(), serde_json::to_string(value)) else { return false };
    s.set_item(&format!("sqft.{key}"), &json).is_ok()
}

const HOME: &str = "home.";

/// Each place has its own record, so tabs only overwrite the one they show.
pub fn load_homes() -> Vec<Home> {
    let mut homes: Vec<Home> = storage().map_or_default(|s| {
        (0..s.length().unwrap_or(0))
            .filter_map(|i| s.key(i).ok()?)
            .filter_map(|key| load(key.strip_prefix("sqft.").filter(|k| k.starts_with(HOME))?))
            .collect()
    });
    homes.sort_by(|a, b| b.changed.total_cmp(&a.changed));
    homes
}

/// Splits the single list of places that earlier versions kept, which shared one furniture list.
pub fn migrate() {
    let Some(old) = load::<Vec<Home>>("homes") else { return };
    let pieces: Vec<Piece> = load("pieces").unwrap_or_default();
    let count = old.len();
    let moved = old.into_iter().enumerate().all(|(i, home)| {
        let changed = (count - i) as f64;
        save_home(&Home { pieces: pieces.clone(), changed, ..home })
    });
    if moved && let Some(s) = storage() {
        let _ = s.remove_item("sqft.homes");
    }
}

pub fn save_home(home: &Home) -> bool {
    let key = format!("{HOME}{}", home.id);
    load::<Home>(&key).is_some_and(|old| old.same_as(home)) || save(&key, home)
}

pub fn forget_home(id: u32) {
    if let Some(s) = storage() {
        let _ = s.remove_item(&format!("sqft.{HOME}{id}"));
    }
}

pub fn is_home_key(key: &str) -> bool {
    key.strip_prefix("sqft.").is_some_and(|k| k.starts_with(HOME))
}

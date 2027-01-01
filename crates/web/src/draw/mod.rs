//! Top-down illustrations as plain SVG markup in centimetres. Rooms take their colours from
//! `drawing.css`; anything drawn needs `DEFS` once in the same page.
mod furniture;
mod pen;
mod plan;
pub mod solid;

pub use furniture::{TONES, Theme, default_tone, furniture, swatch};
pub use plan::{DEFS, free_spot, host, label_spot, opening, plan, polygon};

use sqft_engine::{Item, Kind, Layout, Plan, Rect};
use std::fmt::Write as _;

pub const STYLE: &str = include_str!("../../drawing.css");

#[derive(Clone, Debug, PartialEq)]
pub struct Dressed {
    pub item: Item,
    /// Below `TONES`.
    pub tone: u8,
}

/// Rugs under everything, chairs under tables, tall thin things on top.
pub const fn stacking(kind: Kind) -> u8 {
    match kind {
        Kind::Rug => 0,
        Kind::DiningChair | Kind::OfficeChair => 1,
        Kind::Lamp | Kind::Plant => 3,
        _ => 2,
    }
}

pub fn arrangement(items: &[Dressed], layout: &Layout) -> String {
    let find = |id| items.iter().find(|d| d.item.id == id);
    let mut order: Vec<_> =
        layout.placements.iter().filter_map(|p| find(p.item).map(|d| (d, p))).collect();
    order.sort_by_key(|(d, _)| stacking(d.item.kind));
    let mut s = String::new();
    for (d, p) in order {
        let _ = write!(
            s,
            r#"<g transform="translate({:.1} {:.1}) rotate({})">{}</g>"#,
            p.center.x,
            p.center.y,
            p.degrees(),
            furniture(&d.item, d.tone)
        );
    }
    s
}

/// A self-contained SVG document in the light colours.
pub fn document(plan: &Plan, items: &[Dressed], layout: &Layout, view: Rect) -> String {
    let (x, y, w, h) = (view.min.x, view.min.y, view.width(), view.height());
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{x} {y} {w} {h}"><style>{STYLE}</style>{DEFS}<rect class="sheet" x="{x}" y="{y}" width="{w}" height="{h}"/>{}{}</svg>"#,
        self::plan(plan),
        arrangement(items, layout)
    )
}

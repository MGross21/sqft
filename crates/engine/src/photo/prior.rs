use crate::item::{INCH, Kind};

/// How far real pieces stray from the listed sizes, as log deviations of width, depth and height.
const fn spread(kind: Kind) -> [f32; 3] {
    match kind {
        Kind::Bed => [0.08, 0.07, 0.8],
        Kind::Nightstand => [0.2, 0.2, 0.2],
        Kind::Dresser => [0.3, 0.15, 0.25],
        Kind::Wardrobe => [0.3, 0.15, 0.1],
        Kind::Sofa => [0.15, 0.1, 0.12],
        Kind::Sectional => [0.15, 0.2, 0.12],
        Kind::Armchair => [0.18, 0.18, 0.15],
        Kind::CoffeeTable => [0.25, 0.2, 0.15],
        Kind::SideTable => [0.25, 0.25, 0.17],
        Kind::TvStand => [0.25, 0.2, 0.25],
        Kind::Bookshelf => [0.3, 0.2, 0.25],
        Kind::Desk => [0.2, 0.18, 0.05],
        Kind::OfficeChair => [0.15, 0.15, 0.15],
        Kind::DiningTable => [0.25, 0.15, 0.04],
        Kind::DiningChair => [0.12, 0.13, 0.12],
        Kind::Bench => [0.25, 0.2, 0.12],
        Kind::Plant => [0.5, 0.5, 0.5],
        Kind::Lamp => [0.3, 0.3, 0.2],
        Kind::Rug => [0.3, 0.3, 1.0],
        Kind::Other => [0.7, 0.7, 0.7],
    }
}

fn listed(kind: Kind) -> impl Iterator<Item = [f32; 3]> {
    kind.sizes().iter().map(|s| [s.1, s.2, s.3].map(|v| v * INCH / 100.0))
}

fn strain(kind: Kind, size: [f32; 3], listed: [f32; 3]) -> f32 {
    let spread = spread(kind);
    (0..3).map(|i| ((size[i] / listed[i]).ln() / spread[i]).powi(2)).sum()
}

/// How unlikely a size in metres is for this kind, as twice a negative log likelihood.
pub(super) fn surprise(kind: Kind, size: [f32; 3]) -> f32 {
    let volume: f32 = spread(kind).iter().map(|s| 2.0 * s.ln()).sum();
    listed(kind).map(|l| strain(kind, size, l)).fold(f32::INFINITY, f32::min) + volume
}

pub(super) fn nearest_listed(kind: Kind, size: [f32; 3]) -> [f32; 3] {
    listed(kind)
        .min_by(|a, b| strain(kind, size, *a).total_cmp(&strain(kind, size, *b)))
        .unwrap_or(size)
}

use super::PhotoError;
use crate::geometry::{Rect, pt};
use crate::item::Kind;
use image::RgbImage;
use image::imageops::FilterType;
use rten::Model;
use rten_tensor::NdTensor;
use rten_tensor::prelude::*;

const SIDE: usize = 640;
const LEAST: f32 = 0.3;

/// Objects365 class numbers that matter here.
pub(super) mod class {
    pub(in crate::photo) const CHAIR: usize = 3;
    pub(in crate::photo) const LAMP: usize = 7;
    pub(in crate::photo) const DESK: usize = 10;
    pub(in crate::photo) const CABINET: usize = 13;
    pub(in crate::photo) const BOOK: usize = 19;
    pub(in crate::photo) const STORAGE_BOX: usize = 21;
    pub(in crate::photo) const BENCH: usize = 25;
    pub(in crate::photo) const PLANT: usize = 26;
    pub(in crate::photo) const SCREEN: usize = 38;
    pub(in crate::photo) const STOOL: usize = 48;
    pub(in crate::photo) const COUCH: usize = 51;
    pub(in crate::photo) const CARPET: usize = 61;
    pub(in crate::photo) const LAPTOP: usize = 74;
    pub(in crate::photo) const BED: usize = 76;
    pub(in crate::photo) const DINING_TABLE: usize = 99;
    pub(in crate::photo) const KEYBOARD: usize = 107;
    pub(in crate::photo) const NIGHTSTAND: usize = 122;
    pub(in crate::photo) const FRIDGE: usize = 134;
    pub(in crate::photo) const PIANO: usize = 143;
    pub(in crate::photo) const COFFEE_TABLE: usize = 168;
    pub(in crate::photo) const SIDE_TABLE: usize = 169;
    pub(in crate::photo) const WASHER: usize = 221;
}

/// What each class can turn out to be, and how readily.
const MEANINGS: &[(usize, &[(Kind, f32)])] = &[
    (class::BED, &[(Kind::Bed, 1.0)]),
    (class::COUCH, &[(Kind::Sofa, 1.0), (Kind::Armchair, 0.6), (Kind::Sectional, 0.3)]),
    (class::CHAIR, &[(Kind::DiningChair, 1.0), (Kind::OfficeChair, 0.5), (Kind::Armchair, 0.7)]),
    (class::STOOL, &[(Kind::Other, 0.7)]),
    (class::BENCH, &[(Kind::Bench, 1.0)]),
    (
        class::DESK,
        &[
            (Kind::Desk, 1.0),
            (Kind::DiningTable, 0.9),
            (Kind::CoffeeTable, 0.5),
            (Kind::SideTable, 0.3),
            (Kind::Nightstand, 0.2),
        ],
    ),
    (class::DINING_TABLE, &[(Kind::DiningTable, 1.0)]),
    (class::COFFEE_TABLE, &[(Kind::CoffeeTable, 1.0), (Kind::SideTable, 0.5)]),
    (class::SIDE_TABLE, &[(Kind::SideTable, 1.0), (Kind::Nightstand, 0.4)]),
    (class::NIGHTSTAND, &[(Kind::Nightstand, 1.0), (Kind::Dresser, 0.3)]),
    (
        class::CABINET,
        &[
            (Kind::Dresser, 1.0),
            (Kind::Wardrobe, 0.7),
            (Kind::Bookshelf, 0.6),
            (Kind::TvStand, 0.6),
            (Kind::Nightstand, 0.5),
        ],
    ),
    (class::STORAGE_BOX, &[(Kind::Nightstand, 0.4), (Kind::Dresser, 0.4)]),
    (class::PLANT, &[(Kind::Plant, 1.0)]),
    (class::LAMP, &[(Kind::Lamp, 1.0)]),
    (class::CARPET, &[(Kind::Rug, 1.0)]),
    (class::FRIDGE, &[(Kind::Other, 1.0)]),
    (class::PIANO, &[(Kind::Other, 1.0)]),
    (class::WASHER, &[(Kind::Other, 1.0)]),
];

/// One box with the score of every class.
pub(super) struct Seen {
    /// Fractions of the image.
    pub bounds: Rect,
    scores: Vec<f32>,
}

impl Seen {
    pub(super) fn score(&self, class: usize) -> f32 {
        self.scores[class]
    }

    /// The kinds of furniture this may be, each with its likelihood.
    pub(super) fn kinds(&self) -> Vec<(Kind, f32)> {
        let mut kinds: Vec<(Kind, f32)> = Vec::new();
        for (class, meanings) in MEANINGS {
            for (kind, share) in *meanings {
                let score = self.scores[*class] * share;
                match kinds.iter_mut().find(|k| k.0 == *kind) {
                    Some(k) => k.1 = k.1.max(score),
                    None => kinds.push((*kind, score)),
                }
            }
        }
        kinds
    }

    /// The best furniture score, when it beats the threshold.
    pub(super) fn subject(&self) -> Option<f32> {
        let best = MEANINGS.iter().map(|m| self.scores[m.0]).fold(0.0, f32::max);
        (best >= LEAST).then_some(best)
    }
}

pub(super) struct Detector {
    pub model: Model,
}

impl Detector {
    pub(super) fn run(&self, image: &RgbImage) -> Result<Vec<Seen>, PhotoError> {
        let input = pixels(image, SIDE, SIDE);
        let failed = |e: String| PhotoError::Model(e);
        let outputs = [self.model.output_ids()[0], self.model.output_ids()[1]];
        let [scores, boxes] = self
            .model
            .run_n(vec![(self.model.input_ids()[0], input.view().into())], outputs, None)
            .map_err(|e| failed(e.to_string()))?;
        let scores: NdTensor<f32, 3> = scores.try_into().map_err(|_| failed("scores".into()))?;
        let boxes: NdTensor<f32, 3> = boxes.try_into().map_err(|_| failed("boxes".into()))?;
        let [_, count, classes] = scores.shape();
        let seen = (0..count).map(|i| {
            let side = |j: usize| boxes[[0, i, j]];
            let whole = Rect::centered(pt(side(0), side(1)), side(2), side(3));
            Seen {
                bounds: Rect {
                    min: pt(whole.min.x.max(0.0), whole.min.y.max(0.0)),
                    max: pt(whole.max.x.min(1.0), whole.max.y.min(1.0)),
                },
                scores: (0..classes).map(|c| 1.0 / (1.0 + (-scores[[0, i, c]]).exp())).collect(),
            }
        });
        Ok(seen.filter(|s| s.scores.iter().any(|v| *v >= LEAST)).collect())
    }
}

pub(super) fn alike(a: &Rect, b: &Rect) -> f32 {
    let both = a.overlap(b);
    both / (a.width() * a.height() + b.width() * b.height() - both).max(1e-6)
}

pub(super) fn pixels(image: &RgbImage, width: usize, height: usize) -> NdTensor<f32, 4> {
    let small = image::imageops::resize(image, width as u32, height as u32, FilterType::Triangle);
    let raw = small.as_raw();
    NdTensor::from_fn([1, 3, height, width], |[_, c, y, x]| {
        f32::from(raw[(y * width + x) * 3 + c]) / 255.0
    })
}

use super::raster::{Frame, Grid, Picture};
use super::{ModelError, ReadError};
use crate::geometry::{Point, Rect, pt};
use image::RgbImage;
use rten::{Model, ValueOrView};
use rten_tensor::NdTensor;
use rten_tensor::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI};

/// What a pixel shows, in the order of the network's outputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Class {
    Outside,
    Floor,
    Wall,
    Door,
    Sliding,
    Window,
    Passage,
    Kitchen,
    Bath,
    Fixture,
    Bed,
    Sofa,
    Table,
}

const CLASSES: [Class; 13] = [
    Class::Outside,
    Class::Floor,
    Class::Wall,
    Class::Door,
    Class::Sliding,
    Class::Window,
    Class::Passage,
    Class::Kitchen,
    Class::Bath,
    Class::Fixture,
    Class::Bed,
    Class::Sofa,
    Class::Table,
];

/// Classes a wall line can be made of.
pub(super) const STRUCTURE: [Class; 5] =
    [Class::Wall, Class::Door, Class::Sliding, Class::Window, Class::Passage];

pub(super) struct Maps {
    pub frame: Frame,
    pub class: Grid<Class>,
    /// Chance of each `STRUCTURE` class.
    pub parts: Grid<[f32; 5]>,
    /// How sure the network is of what it sees indoors, from 0 to 1. Low for photos.
    pub certainty: f32,
    /// Chance that a door sweeps over the pixel.
    pub swing: Grid<f32>,
    /// Chance that the pixel lies in a line of text.
    pub text: Grid<f32>,
}

pub(super) struct Segmenter {
    model: Model,
}

impl Segmenter {
    pub(super) fn new(model: Vec<u8>) -> Result<Self, ModelError> {
        Ok(Self { model: Model::load(model).map_err(|e| ModelError(e.to_string()))? })
    }

    pub(super) fn run(&self, image: &RgbImage, frame: Frame) -> Result<Maps, ReadError> {
        let (w, h) = (frame.width, frame.height);
        let pixels = frame.sample(&Picture::new(image, frame.step));
        let planes = (0..3).flat_map(|c| pixels.iter().map(move |p| p[c])).collect::<Vec<_>>();
        let input = NdTensor::from_data([1, 3, h, w], planes);
        let output = self
            .model
            .run_one(ValueOrView::from(input), None)
            .map_err(|_| ReadError::Internal)?
            .into_tensor::<f32>()
            .ok_or(ReadError::Internal)?;
        let scores = output.to_vec();
        let size = w * h;
        if scores.len() != (CLASSES.len() + 2) * size {
            return Err(ReadError::Internal);
        }
        let mut class = Grid::new(w, h, Class::Outside);
        let mut parts = Grid::new(w, h, [0f32; 5]);
        let mut swing = Grid::new(w, h, 0f32);
        let mut text = Grid::new(w, h, 0f32);
        let (mut indoors, mut solid) = (Mean::default(), Mean::default());
        for i in 0..size {
            let p: [f32; 13] = std::array::from_fn(|c| scores[c * size + i]);
            let top = (0..13).fold(0, |m, c| if p[c] > p[m] { c } else { m });
            class.data[i] = CLASSES[top];
            let sum: f32 = p.iter().map(|v| (v - p[top]).exp()).sum();
            parts.data[i] =
                std::array::from_fn(|k| (p[STRUCTURE[k] as usize] - p[top]).exp() / sum);
            if class.data[i] != Class::Outside {
                indoors.add(1.0 / sum);
            }
            let structure = parts.data[i].iter().sum::<f32>();
            if structure > 0.5 {
                solid.add(structure);
            }
            swing.data[i] = 1.0 / (1.0 + (-scores[13 * size + i]).exp());
            text.data[i] = 1.0 / (1.0 + (-scores[14 * size + i]).exp());
        }
        let certainty = f32::midpoint(indoors.value(), solid.value());
        Ok(Maps { frame, class, parts, certainty, swing, text })
    }
}

#[derive(Default)]
struct Mean {
    sum: f32,
    count: f32,
}

impl Mean {
    fn add(&mut self, v: f32) {
        self.sum += v;
        self.count += 1.0;
    }

    fn value(&self) -> f32 {
        self.sum / self.count.max(1.0)
    }
}

impl Maps {
    pub(super) fn structure(&self) -> Grid<bool> {
        self.parts.map(|p| p.iter().sum::<f32>() > 0.5)
    }

    /// A frame that fits the plan and sets it straight. None when there is no plan.
    pub(super) fn closer_frame(&self, image: &RgbImage) -> Option<Frame> {
        let bounds = self.plan_bounds()?;
        let turn = Some(self.tilt()).filter(|t| t.abs() > 1.2f32.to_radians()).unwrap_or(0.0);
        let mid = bounds.center();
        let (s, c) = turn.sin_cos();
        let spread = Rect::around(self.plan_points().into_iter().map(|p| {
            let v = p - mid;
            pt(v.x * c + v.y * s, v.y * c - v.x * s)
        }));
        let back = spread.center();
        let center = mid + pt(back.x * c - back.y * s, back.x * s + back.y * c);
        let margin = spread.width().max(spread.height()) * 0.03 + 4.0;
        let limit = image.width().max(image.height()) as f32 * 1.5;
        let size = |v: f32| ((v + 2.0 * margin) * self.frame.step).min(limit);
        let (width, height) = (size(spread.width()), size(spread.height()));
        Some(Frame::around(self.frame.to_image(center), turn, width, height, Frame::FULL))
    }

    fn plan_groups(&self) -> Vec<Vec<(usize, usize)>> {
        let mut groups = self.class.map(|c| c != Class::Outside).groups();
        let most = groups.iter().map(Vec::len).max().unwrap_or(0);
        groups.retain(|g| g.len() * 8 > most);
        groups
    }

    fn plan_points(&self) -> Vec<Point> {
        let groups = self.plan_groups();
        groups.iter().flatten().map(|&(x, y)| pt(x as f32 + 0.5, y as f32 + 0.5)).collect()
    }

    fn plan_bounds(&self) -> Option<Rect> {
        let points = self.plan_points();
        let total = (self.frame.width * self.frame.height) as f32;
        (points.len() as f32 > total * 0.01).then(|| Rect::around(points))
    }

    /// How far the walls are turned from the picture's axes, in radians within ±45°.
    fn tilt(&self) -> f32 {
        const BINS: usize = 360;
        let solid = self.parts.map(|p| p.iter().sum::<f32>());
        let mut bins = [0f32; BINS];
        for y in 1..solid.height - 1 {
            for x in 1..solid.width - 1 {
                let s = |dx: isize, dy: isize| {
                    solid.at((x as isize + dx) as usize, (y as isize + dy) as usize)
                };
                let gx = s(1, -1) + 2.0 * s(1, 0) + s(1, 1) - s(-1, -1) - 2.0 * s(-1, 0) - s(-1, 1);
                let gy = s(-1, 1) + 2.0 * s(0, 1) + s(1, 1) - s(-1, -1) - 2.0 * s(0, -1) - s(1, -1);
                let strength = gx.hypot(gy);
                if strength > 1.0 {
                    let angle = gy.atan2(gx).rem_euclid(FRAC_PI_2) / FRAC_PI_2;
                    bins[(angle * BINS as f32) as usize % BINS] += strength;
                }
            }
        }
        let near = |i: usize, r: isize| {
            (-r..=r).map(move |d| (d, bins[(i as isize + d).rem_euclid(BINS as isize) as usize]))
        };
        let peak = |i: &usize| near(*i, 4).map(|(_, v)| v).sum::<f32>();
        let best = (0..BINS).max_by(|a, b| peak(a).total_cmp(&peak(b))).unwrap_or(0);
        let mass = peak(&best);
        if mass <= 0.0 {
            return 0.0;
        }
        let mean = near(best, 4).map(|(d, v)| d as f32 * v).sum::<f32>() / mass;
        let turn = (best as f32 + 0.5 + mean) / BINS as f32 * FRAC_PI_2;
        if turn > PI / 4.0 { turn - FRAC_PI_2 } else { turn }
    }
}

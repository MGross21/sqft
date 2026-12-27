use super::PhotoError;
use super::detect::pixels;
use super::space::{DepthMap, minimize};
use image::RgbImage;
use rten::Model;
use rten_tensor::NdTensor;
use rten_tensor::prelude::*;

/// Side of the square patches the network sees, and how many it gets.
const PATCH: usize = 14;
const PATCHES: f32 = 800.0;
/// Diagonal of a 35 mm film frame in millimetres.
const FILM: f32 = 43.267;

pub(super) struct DepthModel {
    pub model: Model,
}

impl DepthModel {
    pub(super) fn run(
        &self,
        image: &RgbImage,
        focal_35mm: Option<f32>,
    ) -> Result<DepthMap, PhotoError> {
        let aspect = image.width() as f32 / image.height() as f32;
        let side = |v: f32| v.sqrt().round().max(1.0) as usize * PATCH;
        let input = pixels(image, side(PATCHES * aspect), side(PATCHES / aspect));
        let outputs = [self.model.output_ids()[0], self.model.output_ids()[1]];
        let failed = |e: String| PhotoError::Model(e);
        let [points, scale] = self
            .model
            .run_n(vec![(self.model.input_ids()[0], input.view().into())], outputs, None)
            .map_err(|e| failed(e.to_string()))?;
        let points: NdTensor<f32, 4> = points.try_into().map_err(|_| failed("points".into()))?;
        let scale: NdTensor<f32, 2> = scale.try_into().map_err(|_| failed("scale".into()))?;
        Ok(recover(&points, scale[[0, 0]], focal_35mm))
    }
}

/// Log difference from the network's own focal length at which the recorded one is not believed.
const CROPPED: f32 = 0.25;

/// The network leaves out a shift along z; rays through the pixels pin it down, and the focal length too.
fn recover(points: &NdTensor<f32, 4>, scale: f32, focal_35mm: Option<f32>) -> DepthMap {
    let [_, _, height, width] = points.shape();
    let diagonal = (width as f32).hypot(height as f32);
    let z: Vec<f32> = points.slice((0, 2)).iter().map(|v| v.exp()).collect();
    let step = (width.max(height) / 48).max(1);
    let mut samples = Vec::new();
    for y in (step / 2..height).step_by(step) {
        for x in (step / 2..width).step_by(step) {
            let z = z[y * width + x];
            let u = (x as f32 + 0.5 - width as f32 / 2.0) / diagonal;
            let v = (y as f32 + 0.5 - height as f32 / 2.0) / diagonal;
            samples.push((points[[0, 0, y, x]] * z, points[[0, 1, y, x]] * z, z, u, v));
        }
    }
    let nearest = samples.iter().map(|s| s.2).fold(f32::MAX, f32::min);
    let miss = |shift: f32, focal: f32| {
        let off = |s: &(f32, f32, f32, f32, f32)| {
            let k = focal / (s.2 + shift).max(0.05 * nearest);
            ((s.0 * k - s.3).hypot(s.1 * k - s.4) / 0.01).min(20.0)
        };
        samples.iter().map(|s| (1.0 + off(s).powi(2)).sqrt()).sum::<f32>()
    };
    let slide = 0.2 * nearest;
    let (guess, own) = minimize([0.0, 0.62], [slide, 0.1], 80, |p| miss(p[0], p[1])).0.into();
    // Cropped photos keep the focal length of the whole picture.
    let recorded = focal_35mm.map(|f| f / FILM).filter(|f| (f / own).ln().abs() < CROPPED);
    let shift = |f: f32| minimize([guess], [slide], 40, |p| miss(p[0], f)).0[0];
    let (shift, focal) = recorded.map_or((guess, own), |f| (shift(f), f));
    let far = |z: f32| if z + shift > 0.0 { (z + shift) * scale } else { 0.0 };
    DepthMap { width, height, z: z.into_iter().map(far).collect(), focal: focal * diagonal }
}

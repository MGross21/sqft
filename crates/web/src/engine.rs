//! The one place that touches the solver and the readers.
pub use sqft_engine::solve::{Gap, Judge, Problem, Solver, Wants, difference, pick_varied};

use crate::protocol::{Found, FromVision};
use image::RgbImage;
use sqft_engine::{
    Point, Rect,
    geometry::pt,
    photo::{PhotoError, PhotoMeasurer, focal_35mm},
    read::{self, ScaleSource},
};

pub const PLAN_MODELS: [&str; 2] = ["plan-reader.rten", "text-recognition.rten"];
pub const PHOTO_MODELS: [&str; 2] = ["furniture.onnx", "depth.onnx"];

pub struct PlanReader(read::PlanReader);

impl PlanReader {
    pub fn new([plan, text]: [Vec<u8>; 2]) -> Result<Self, String> {
        read::PlanReader::new(plan, text)
            .map(PlanReader)
            .map_err(|_| "The plan reader could not start. Reload the page and try again.".into())
    }

    pub fn read(&self, picture: &RgbImage) -> Result<FromVision, String> {
        let reading = self.0.read(picture).map_err(|e| e.to_string())?;
        let sure = reading.scale != ScaleSource::Guess;
        Ok(FromVision::Plan { plan: Box::new(reading.plan), sure })
    }
}

pub struct Photographer(PhotoMeasurer);

impl Photographer {
    pub fn new([detector, depth]: [Vec<u8>; 2]) -> Result<Self, String> {
        PhotoMeasurer::new(detector, depth).map(Photographer).map_err(|e| e.to_string())
    }

    /// `file` is the photo as it was chosen, which still knows the camera's lens.
    pub fn measure(&self, photo: &RgbImage, file: &[u8]) -> Result<Vec<Found>, String> {
        let found = match self.0.measure(photo, focal_35mm(file)) {
            Err(PhotoError::NoFurniture) => Vec::new(),
            other => other.map_err(|e| e.to_string())?,
        };
        let part = |p: Point| pt(p.x / photo.width() as f32, p.y / photo.height() as f32);
        let shown = found.into_iter().map(|m| Found {
            kind: m.kind,
            width: m.width,
            depth: m.depth,
            height: m.height,
            bounds: Rect { min: part(m.bounds.min), max: part(m.bounds.max) },
        });
        Ok(shown.collect())
    }
}

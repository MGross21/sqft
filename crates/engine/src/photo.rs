mod cuboid;
mod depth;
mod detect;
mod file;
mod prior;
mod room;
mod space;
mod subject;

pub use file::{focal_35mm, open};

use crate::geometry::Rect;
use crate::item::Kind;
use image::RgbImage;
use rten::ModelOptions;
use std::fmt;

/// Finds furniture in an ordinary photo and works out its size.
pub struct PhotoMeasurer {
    detector: detect::Detector,
    depth: depth::DepthModel,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measured {
    pub kind: Kind,
    /// 0 to 1: how sure the detector is of what this is.
    pub confidence: f32,
    /// Centimetres, side to side; pieces that could face either way get their longer side here.
    pub width: f32,
    /// Centimetres, back to front.
    pub depth: f32,
    pub height: f32,
    /// Pixels in the photo that was passed in.
    pub bounds: Rect,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PhotoError {
    Model(String),
    Unreadable,
    TooSmall,
    NoFurniture,
}

impl fmt::Display for PhotoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            PhotoError::Model(_) => {
                "The part that measures photos didn't load. Please reload the page and try again."
            }
            PhotoError::Unreadable => {
                "This file couldn't be opened as a photo. Please try a JPEG or PNG."
            }
            PhotoError::TooSmall => "This photo is too small to measure. Please use the original.",
            PhotoError::NoFurniture => {
                "No furniture found. Step back so the whole piece and some floor are in the photo."
            }
        })
    }
}

impl std::error::Error for PhotoError {}

impl PhotoMeasurer {
    /// Takes the two model files that `scripts/models.sh` puts in `/models`.
    pub fn new(detector: Vec<u8>, depth: Vec<u8>) -> Result<Self, PhotoError> {
        let load = |bytes| {
            ModelOptions::with_all_ops().load(bytes).map_err(|e| PhotoError::Model(e.to_string()))
        };
        Ok(PhotoMeasurer {
            detector: detect::Detector { model: load(detector)? },
            depth: depth::DepthModel { model: load(depth)? },
        })
    }

    /// Every piece of furniture that could be measured, the main subject first.
    pub fn measure(
        &self,
        image: &RgbImage,
        focal_35mm: Option<f32>,
    ) -> Result<Vec<Measured>, PhotoError> {
        if image.width().min(image.height()) < 160 {
            return Err(PhotoError::TooSmall);
        }
        let seen = self.detector.run(image)?;
        if seen.iter().all(|s| s.subject().is_none()) {
            return Err(PhotoError::NoFurniture);
        }
        let map = self.depth.run(image, focal_35mm)?;
        let measured = subject::measure(&seen, &map, image.width() as f32, image.height() as f32);
        if measured.is_empty() { Err(PhotoError::NoFurniture) } else { Ok(measured) }
    }
}

mod mend;
mod raster;
mod rooms;
mod scale;
mod segment;
mod text;
mod vector;

use crate::plan::Plan;
use image::RgbImage;
use raster::Frame;
use segment::Segmenter;
use std::fmt;
use text::TextReader;

/// Where the plan's real-world size came from, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScaleSource {
    /// Printed room sizes or floor area.
    Dimensions,
    /// Door widths.
    Doors,
    Guess,
}

#[derive(Clone, Debug)]
pub struct Reading {
    pub plan: Plan,
    pub scale: ScaleSource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadError {
    TooSmall,
    NotAPlan,
    Internal,
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            ReadError::TooSmall => "This picture is too small to read. Try a larger one.",
            ReadError::NotAPlan => {
                "No floor plan found in this picture. Try a flat, top-down plan, cropped closely."
            }
            ReadError::Internal => "Something went wrong while reading this picture.",
        })
    }
}

impl std::error::Error for ReadError {}

#[derive(Debug)]
pub struct ModelError(String);

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "could not load a model: {}", self.0)
    }
}

impl std::error::Error for ModelError {}

/// Photos of rooms come out below this certainty, plans above.
const VAGUE: f32 = 0.79;
/// Certainty asked of a plan with only a room or two.
const CLEAR: f32 = 0.9;

/// Turns pictures of floor plans into plans.
pub struct PlanReader {
    segmenter: Segmenter,
    text: TextReader,
}

impl PlanReader {
    pub fn new(plan_model: Vec<u8>, text_recognise: Vec<u8>) -> Result<Self, ModelError> {
        Ok(PlanReader {
            segmenter: Segmenter::new(plan_model)?,
            text: TextReader::new(text_recognise)?,
        })
    }

    /// Transparent pictures should be flattened onto white first.
    pub fn read(&self, image: &RgbImage) -> Result<Reading, ReadError> {
        if image.width().min(image.height()) < 80 {
            return Err(ReadError::TooSmall);
        }
        let glance = self.segmenter.run(image, Frame::whole(image))?;
        let closer = glance.closer_frame(image).ok_or(ReadError::NotAPlan)?;
        let maps = self.segmenter.run(image, closer)?;
        if maps.certainty < VAGUE {
            return Err(ReadError::NotAPlan);
        }
        let mut drawing = vector::trace(&maps).ok_or(ReadError::NotAPlan)?;
        mend::mend(&mut drawing, &maps);
        let words = self.text.read(image, &maps, drawing.bounds())?;
        rooms::assemble(drawing, &maps, &words)
            .filter(|r| r.plan.rooms.len() >= 3 || maps.certainty > CLEAR)
            .ok_or(ReadError::NotAPlan)
    }
}

use crate::geometry::Point;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    /// `Item::id`.
    pub item: u32,
    pub center: Point,
    /// Quarter turns clockwise.
    pub turn: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub placements: Vec<Placement>,
    /// Items that could not be placed.
    pub left_out: Vec<u32>,
    pub score: Score,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Score {
    /// 0 to 100, higher is better.
    pub total: f32,
    /// 0 to 1 each.
    pub flow: f32,
    pub comfort: f32,
    pub balance: f32,
    pub openness: f32,
    /// Square centimetres of floor a person can comfortably move over, not cut off or too tight.
    pub open_area: f32,
    /// Plain-language problems, worst first.
    pub notes: Vec<String>,
}

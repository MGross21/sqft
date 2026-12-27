use crate::engine::Problem;
use serde::{Deserialize, Serialize};
use sqft_engine::{Kind, Layout, Plan, Rect};

#[derive(Serialize, Deserialize)]
pub enum ToSolver {
    Start { run: u32, seed: u64, problem: Box<Problem> },
    Stop,
}

#[derive(Serialize, Deserialize)]
pub struct FromSolver {
    pub run: u32,
    pub layouts: Vec<Layout>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Look {
    Plan,
    Photo,
}

/// A piece of furniture seen in a photo; sizes in centimetres, bounds in 0 to 1 of the picture.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Found {
    pub kind: Kind,
    pub width: f32,
    pub depth: f32,
    pub height: f32,
    pub bounds: Rect,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum FromVision {
    /// 0 to 1.
    Fetching(f32),
    Thinking,
    Plan {
        plan: Box<Plan>,
        /// False when the lengths are only a guess.
        sure: bool,
    },
    Things(Vec<Found>),
    Failed(String),
}

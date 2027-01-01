use crate::geometry::Point;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    /// `Item::id`.
    pub item: u32,
    pub center: Point,
    /// Quarter turns clockwise.
    pub turn: u8,
    /// Another eighth of a turn clockwise.
    #[serde(default)]
    pub tilted: bool,
}

impl Placement {
    pub fn degrees(&self) -> u32 {
        u32::from(self.turn) * 90 + if self.tilted { 45 } else { 0 }
    }

    pub const fn turn_on(&mut self, by_eighths: bool) {
        if by_eighths && !self.tilted {
            self.tilted = true;
        } else {
            self.tilted = false;
            self.turn = (self.turn + 1) % 4;
        }
    }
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
    pub notes: Vec<Note>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Written")]
pub struct Note {
    pub text: String,
    /// The `Item::id` it is about, if it is about one.
    pub item: Option<u32>,
}

/// Notes used to be saved as plain text.
#[derive(Deserialize)]
#[serde(untagged)]
enum Written {
    Plain(String),
    Full { text: String, item: Option<u32> },
}

impl From<Written> for Note {
    fn from(written: Written) -> Self {
        match written {
            Written::Plain(text) => Self { text, item: None },
            Written::Full { text, item } => Self { text, item },
        }
    }
}

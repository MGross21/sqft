use sqft_engine::{
    Layout, Opening, OpeningKind, Placement, Plan, Rect, RoomKind, Wall, geometry::pt,
};

pub struct Sample {
    pub name: &'static str,
    pub small: bool,
    walls: &'static [[f32; 5]],
    openings: &'static [(OpeningKind, [f32; 4], bool)],
    blocked: &'static [[f32; 4]],
    rooms: &'static [(f32, f32, RoomKind)],
}

/// One good arrangement of `starter` per sample.
const FURNISHED: &str = include_str!("samples.json");

pub fn furnished(sample: usize) -> Layout {
    let all: Vec<Vec<Placement>> = serde_json::from_str(FURNISHED).unwrap_or_default();
    Layout { placements: all.into_iter().nth(sample).unwrap_or_default(), ..Layout::default() }
}

impl Sample {
    pub fn plan(&self) -> Plan {
        let walls = self.walls.iter().map(|&[ax, ay, bx, by, thickness]| Wall {
            a: pt(ax, ay),
            b: pt(bx, by),
            thickness,
        });
        let openings = self.openings.iter().map(|&(kind, [ax, ay, bx, by], swings_right)| {
            Opening { kind, a: pt(ax, ay), b: pt(bx, by), swings_right }
        });
        let blocked =
            self.blocked.iter().map(|&[ax, ay, bx, by]| Rect { min: pt(ax, ay), max: pt(bx, by) });
        let mut plan = Plan {
            walls: walls.collect(),
            openings: openings.collect(),
            blocked: blocked.collect(),
            rooms: Vec::new(),
        };
        plan.find_rooms();
        for &(x, y, kind) in self.rooms {
            if let Some(i) = plan.room_at(pt(x, y)) {
                plan.rooms[i].kind = kind;
            }
        }
        plan
    }
}

const DOOR: OpeningKind = OpeningKind::Door;
const SLIDE: OpeningKind = OpeningKind::Sliding;
const WINDOW: OpeningKind = OpeningKind::Window;
const GAP: OpeningKind = OpeningKind::Passage;

pub const SAMPLES: [Sample; 3] = [
    Sample {
        name: "Studio",
        small: true,
        walls: &[
            [0.0, 0.0, 780.0, 0.0, 18.0],
            [780.0, 0.0, 780.0, 560.0, 18.0],
            [780.0, 560.0, 0.0, 560.0, 18.0],
            [0.0, 560.0, 0.0, 0.0, 18.0],
            [230.0, 0.0, 230.0, 250.0, 11.0],
            [0.0, 250.0, 230.0, 250.0, 11.0],
            [120.0, 250.0, 120.0, 365.0, 11.0],
            [0.0, 365.0, 120.0, 365.0, 11.0],
        ],
        openings: &[
            (DOOR, [0.0, 510.0, 0.0, 420.0], true),
            (DOOR, [215.0, 250.0, 135.0, 250.0], true),
            (SLIDE, [120.0, 266.0, 120.0, 350.0], false),
            (WINDOW, [780.0, 90.0, 780.0, 230.0], false),
            (WINDOW, [780.0, 330.0, 780.0, 470.0], false),
            (WINDOW, [420.0, 560.0, 600.0, 560.0], false),
            (GAP, [235.5, 190.0, 480.0, 190.0], false),
            (GAP, [480.0, 9.0, 480.0, 190.0], false),
        ],
        blocked: &[
            [9.0, 9.0, 84.0, 170.0],
            [104.0, 9.0, 144.0, 79.0],
            [160.0, 9.0, 224.0, 59.0],
            [236.0, 9.0, 306.0, 79.0],
            [306.0, 9.0, 480.0, 71.0],
        ],
        rooms: &[
            (600.0, 300.0, RoomKind::Living),
            (120.0, 200.0, RoomKind::Bathroom),
            (60.0, 310.0, RoomKind::Closet),
            (350.0, 120.0, RoomKind::Kitchen),
        ],
    },
    Sample {
        name: "One bedroom",
        small: false,
        walls: &[
            [0.0, 0.0, 960.0, 0.0, 18.0],
            [960.0, 0.0, 960.0, 640.0, 18.0],
            [960.0, 640.0, 0.0, 640.0, 18.0],
            [0.0, 640.0, 0.0, 0.0, 18.0],
            [580.0, 0.0, 580.0, 640.0, 11.0],
            [580.0, 400.0, 960.0, 400.0, 11.0],
            [800.0, 400.0, 800.0, 640.0, 11.0],
            [300.0, 450.0, 300.0, 640.0, 11.0],
        ],
        openings: &[
            (DOOR, [490.0, 640.0, 400.0, 640.0], true),
            (DOOR, [580.0, 560.0, 580.0, 480.0], true),
            (DOOR, [580.0, 380.0, 580.0, 300.0], true),
            (SLIDE, [825.0, 400.0, 935.0, 400.0], false),
            (WINDOW, [0.0, 110.0, 0.0, 290.0], false),
            (WINDOW, [180.0, 0.0, 400.0, 0.0], false),
            (WINDOW, [690.0, 0.0, 850.0, 0.0], false),
            (WINDOW, [960.0, 120.0, 960.0, 260.0], false),
            (WINDOW, [70.0, 640.0, 190.0, 640.0], false),
            (GAP, [9.0, 420.0, 300.0, 420.0], false),
            (GAP, [300.0, 420.0, 574.5, 420.0], false),
            (GAP, [300.0, 420.0, 300.0, 450.0], false),
        ],
        blocked: &[
            [9.0, 569.0, 224.0, 631.0],
            [224.0, 561.0, 294.0, 631.0],
            [636.0, 556.0, 794.0, 631.0],
            [724.0, 490.0, 794.0, 530.0],
            [630.0, 406.0, 710.0, 456.0],
        ],
        rooms: &[
            (300.0, 200.0, RoomKind::Living),
            (150.0, 500.0, RoomKind::Kitchen),
            (440.0, 500.0, RoomKind::Hall),
            (760.0, 200.0, RoomKind::Bedroom),
            (650.0, 500.0, RoomKind::Bathroom),
            (880.0, 520.0, RoomKind::Closet),
        ],
    },
    Sample {
        name: "Two bedroom",
        small: false,
        walls: &[
            [0.0, 0.0, 1220.0, 0.0, 18.0],
            [1220.0, 0.0, 1220.0, 740.0, 18.0],
            [1220.0, 740.0, 0.0, 740.0, 18.0],
            [0.0, 740.0, 0.0, 0.0, 18.0],
            [360.0, 0.0, 360.0, 740.0, 11.0],
            [860.0, 0.0, 860.0, 740.0, 11.0],
            [0.0, 420.0, 360.0, 420.0, 11.0],
            [860.0, 420.0, 1220.0, 420.0, 11.0],
            [230.0, 420.0, 230.0, 740.0, 11.0],
            [1080.0, 420.0, 1080.0, 740.0, 11.0],
            [560.0, 520.0, 560.0, 740.0, 11.0],
            [364.0, -140.0, 856.0, -140.0, 8.0],
            [364.0, -140.0, 364.0, 0.0, 8.0],
            [856.0, -140.0, 856.0, 0.0, 8.0],
        ],
        openings: &[
            (DOOR, [505.0, 740.0, 415.0, 740.0], true),
            (DOOR, [360.0, 320.0, 360.0, 400.0], true),
            (DOOR, [860.0, 400.0, 860.0, 320.0], true),
            (DOOR, [130.0, 420.0, 210.0, 420.0], true),
            (DOOR, [860.0, 515.0, 860.0, 435.0], true),
            (SLIDE, [250.0, 420.0, 345.0, 420.0], false),
            (SLIDE, [1100.0, 420.0, 1200.0, 420.0], false),
            (SLIDE, [510.0, 0.0, 710.0, 0.0], false),
            (WINDOW, [0.0, 120.0, 0.0, 280.0], false),
            (WINDOW, [100.0, 0.0, 260.0, 0.0], false),
            (WINDOW, [960.0, 0.0, 1120.0, 0.0], false),
            (WINDOW, [1220.0, 120.0, 1220.0, 280.0], false),
            (WINDOW, [0.0, 480.0, 0.0, 540.0], false),
            (GAP, [365.5, 420.0, 560.0, 420.0], false),
            (GAP, [560.0, 420.0, 854.5, 420.0], false),
            (GAP, [560.0, 420.0, 560.0, 520.0], false),
        ],
        blocked: &[
            [566.0, 669.0, 854.0, 731.0],
            [784.0, 599.0, 854.0, 669.0],
            [60.0, 656.0, 224.0, 731.0],
            [9.0, 580.0, 79.0, 620.0],
            [174.0, 540.0, 224.0, 630.0],
            [910.0, 656.0, 1074.0, 731.0],
            [1004.0, 580.0, 1074.0, 620.0],
            [1024.0, 440.0, 1074.0, 530.0],
        ],
        rooms: &[
            (180.0, 200.0, RoomKind::Bedroom),
            (600.0, 200.0, RoomKind::Living),
            (1040.0, 200.0, RoomKind::Bedroom),
            (120.0, 500.0, RoomKind::Bathroom),
            (300.0, 600.0, RoomKind::Closet),
            (460.0, 600.0, RoomKind::Hall),
            (680.0, 550.0, RoomKind::Kitchen),
            (950.0, 580.0, RoomKind::Bathroom),
            (1150.0, 580.0, RoomKind::Closet),
            (600.0, -70.0, RoomKind::Balcony),
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sample_room_is_found_and_named() {
        for s in &SAMPLES {
            let plan = s.plan();
            assert_eq!(plan.rooms.len(), s.rooms.len(), "{}", s.name);
            for &(x, y, kind) in s.rooms {
                let i = plan.room_at(pt(x, y)).unwrap();
                assert_eq!(plan.rooms[i].kind, kind, "{} {x} {y}", s.name);
            }
        }
    }
}

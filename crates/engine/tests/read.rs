#![expect(clippy::unwrap_used, reason = "helpers fail the test they serve")]

use image::{Rgb, RgbImage};
use sqft_engine::RoomKind;
use sqft_engine::read::{PlanReader, ReadError, Reading};
use std::path::Path;
use std::sync::LazyLock;

static READER: LazyLock<PlanReader> = LazyLock::new(|| {
    let load = |path| std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).unwrap();
    let text = load("../../models/text-recognition.rten");
    PlanReader::new(load("models/plan-reader.rten"), text).unwrap()
});

fn read(name: &str) -> Reading {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/plans").join(name);
    READER.read(&image::open(path).unwrap().to_rgb8()).unwrap()
}

fn count(reading: &Reading, kind: RoomKind) -> usize {
    reading.plan.rooms.iter().filter(|r| r.kind == kind).count()
}

fn square_metres(reading: &Reading) -> f32 {
    reading.plan.area() / 1e4
}

#[test]
fn reads_a_hand_drawn_plan() {
    let r = read("hand-drawn-1954.png");
    assert!(count(&r, RoomKind::Bedroom) >= 2);
    assert!(count(&r, RoomKind::Bathroom) >= 1);
    assert!(count(&r, RoomKind::Kitchen) >= 1);
    assert!(count(&r, RoomKind::Living) >= 1);
    // Its handwritten sizes are not understood, so the scale is rough: 72 is right.
    assert!((45.0..110.0).contains(&square_metres(&r)), "{}", square_metres(&r));
}

#[test]
fn reads_an_old_print() {
    let r = read("state-house.jpg");
    assert!(count(&r, RoomKind::Bedroom) >= 2);
    assert!(r.plan.rooms.len() >= 9);
    assert!((85.0..150.0).contains(&square_metres(&r)), "{}", square_metres(&r));
}

#[test]
fn reads_a_drawing_without_filled_walls() {
    let r = read("thirty-by-thirty-five.jpg");
    assert!((8..=13).contains(&r.plan.rooms.len()), "{}", r.plan.rooms.len());
    assert!((60.0..110.0).contains(&square_metres(&r)), "{}", square_metres(&r));
}

#[test]
fn finds_a_small_plan_on_a_large_page() {
    let r = read("small-house.jpg");
    assert!((7..=13).contains(&r.plan.rooms.len()), "{}", r.plan.rooms.len());
}

#[test]
fn rooms_hold_together() {
    for name in ["hand-drawn-1954.png", "state-house.jpg", "small-house.jpg"] {
        let plan = read(name).plan;
        for wall in &plan.walls {
            assert!(wall.a.distance(wall.b) > 1.0 && wall.thickness > 0.0);
        }
        for room in &plan.rooms {
            assert!(room.outline.len() >= 3 && room.area() > 0.0);
        }
    }
}

#[test]
fn refuses_what_is_not_a_plan() {
    let blank = RgbImage::from_pixel(600, 400, Rgb([255; 3]));
    assert_eq!(READER.read(&blank).err(), Some(ReadError::NotAPlan));
    let tiny = RgbImage::new(30, 30);
    assert_eq!(READER.read(&tiny).err(), Some(ReadError::TooSmall));
}

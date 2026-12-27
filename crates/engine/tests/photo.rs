#![expect(clippy::unwrap_used, reason = "helpers fail the test they serve")]

use image::{ExtendedColorType, ImageEncoder as _, Rgb, RgbImage, codecs::jpeg::JpegEncoder};
use sqft_engine::Kind;
use sqft_engine::photo::{Measured, PhotoError, PhotoMeasurer, focal_35mm, open};
use std::fs;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

/// A JPEG whose EXIF block holds these (tag, value) pairs, all 16-bit numbers.
fn jpeg(image: &RgbImage, outer: &[(u16, u16)], inner: &[(u16, u16)]) -> Vec<u8> {
    let entry = |tag: u16, kind: u16, value: u32| {
        let mut e = tag.to_le_bytes().to_vec();
        e.extend(kind.to_le_bytes());
        e.extend(1u32.to_le_bytes());
        e.extend(value.to_le_bytes());
        e
    };
    let mut tiff = b"II\x2a\0\x08\0\0\0".to_vec();
    let inner_at = 8 + 2 + 12 * (outer.len() as u32 + 1) + 4;
    tiff.extend((outer.len() as u16 + 1).to_le_bytes());
    for &(tag, value) in outer {
        tiff.extend(entry(tag, 3, value.into()));
    }
    tiff.extend(entry(0x8769, 4, inner_at));
    tiff.extend([0; 4]);
    tiff.extend((inner.len() as u16).to_le_bytes());
    for &(tag, value) in inner {
        tiff.extend(entry(tag, 3, value.into()));
    }
    tiff.extend([0; 4]);

    let mut out = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut out, 95);
    encoder.set_exif_metadata(tiff).unwrap();
    let (w, h) = image.dimensions();
    encoder.write_image(image, w, h, ExtendedColorType::Rgb8).unwrap();
    out
}

#[test]
fn reads_the_focal_length_and_turns_the_photo_upright() {
    let sideways = RgbImage::from_fn(64, 32, |x, _| Rgb(if x < 32 { [255; 3] } else { [0; 3] }));
    let file = jpeg(&sideways, &[(0x0112, 6)], &[(0xa405, 26)]);
    assert_eq!(focal_35mm(&file), Some(26.0));
    let upright = open(&file).unwrap();
    assert_eq!(upright.dimensions(), (32, 64));
    assert!(upright.get_pixel(16, 5)[0] > 200 && upright.get_pixel(16, 58)[0] < 50);
}

#[test]
fn ignores_missing_or_silly_focal_lengths() {
    let image = RgbImage::new(16, 16);
    assert_eq!(focal_35mm(&jpeg(&image, &[], &[(0xa405, 0)])), None);
    assert_eq!(focal_35mm(&jpeg(&image, &[], &[])), None);
    assert_eq!(focal_35mm(b"not a photo"), None);
}

#[test]
fn explains_unreadable_files() {
    let error = open(b"not a photo").unwrap_err();
    assert_eq!(error, PhotoError::Unreadable);
    assert!(error.to_string().contains("JPEG"));
}

fn measurer() -> Option<PhotoMeasurer> {
    let files = ["../../models/furniture.onnx", "models/depth.onnx"];
    let [Ok(detector), Ok(depth)] = files.map(|f| fs::read(format!("{ROOT}/{f}"))) else {
        eprintln!("skipped: run scripts/models.sh and scripts/export-moge.py first");
        return None;
    };
    Some(PhotoMeasurer::new(detector, depth).unwrap())
}

fn main_subject(name: &str) -> Option<Measured> {
    let file = fs::read(format!("{ROOT}/tests/photos/{name}")).unwrap();
    Some(measurer()?.measure(&open(&file).unwrap(), None).unwrap()[0])
}

fn assert_near(got: f32, truth: f32, share: f32) {
    assert!((got / truth - 1.0).abs() < share, "{got} is not within {share} of {truth}");
}

#[test]
fn measures_a_small_table() {
    let Some(table) = main_subject("table.jpg") else { return };
    assert!(matches!(table.kind, Kind::SideTable | Kind::CoffeeTable), "{table:?}");
    assert_near(table.depth, 55.0, 0.25);
    assert_near(table.height, 45.0, 0.25);
}

#[test]
fn finds_nothing_in_a_blank_photo() {
    let Some(measurer) = measurer() else { return };
    let blank = RgbImage::from_pixel(640, 480, Rgb([200; 3]));
    assert_eq!(measurer.measure(&blank, None), Err(PhotoError::NoFurniture));
    assert_eq!(measurer.measure(&RgbImage::new(50, 50), None), Err(PhotoError::TooSmall));
}

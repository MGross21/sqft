use super::PhotoError;
use exif::{In, Reader, Tag};
use image::{DynamicImage, ImageDecoder as _, ImageReader, RgbImage};
use std::io::Cursor;

/// Decodes a photo and turns it the way up it was taken.
pub fn open(file: &[u8]) -> Result<RgbImage, PhotoError> {
    let decode = || {
        let mut decoder =
            ImageReader::new(Cursor::new(file)).with_guessed_format()?.into_decoder()?;
        let orientation = decoder.orientation()?;
        let mut image = DynamicImage::from_decoder(decoder)?;
        image.apply_orientation(orientation);
        Ok::<_, image::ImageError>(image.into_rgb8())
    };
    decode().map_err(|_| PhotoError::Unreadable)
}

/// The lens's focal length as a 35 mm film equivalent, if the camera recorded it.
pub fn focal_35mm(file: &[u8]) -> Option<f32> {
    let exif = Reader::new().read_from_container(&mut Cursor::new(file)).ok()?;
    let focal = exif.get_field(Tag::FocalLengthIn35mmFilm, In::PRIMARY)?.value.get_uint(0)? as f32;
    (8.0..=400.0).contains(&focal).then_some(focal)
}

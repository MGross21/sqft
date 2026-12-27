use super::raster::{Frame, Grid, Picture};
use super::segment::Maps;
use super::{ModelError, ReadError};
use crate::geometry::{Point, Rect, pt};
use crate::plan::RoomKind;
use image::RgbImage;
use ocrs::{ImageSource, OcrEngine, OcrEngineParams};
use rten::Model;
use rten_imageproc::RotatedRect;
use std::f32::consts::FRAC_PI_2;

/// A printed line of text, placed in the pixels of the maps.
#[derive(Clone, Debug)]
pub(super) struct Text {
    pub at: Rect,
    pub content: String,
}

/// Printed sizes, in centimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Size {
    Pair(f32, f32),
    Single(f32),
    /// A number with no unit, as printed.
    Bare(f32),
    /// Square centimetres.
    Area(f32),
}

impl Size {
    pub(super) fn area(self) -> f32 {
        match self {
            Self::Pair(a, b) => a * b,
            Self::Single(a) | Self::Bare(a) => a * a,
            Self::Area(a) => a,
        }
    }
}

pub(super) struct TextReader {
    engine: OcrEngine,
}

/// Height of a line of text as the recogniser gets to see it.
const LINE: usize = 44;
const GAP: usize = 6;
/// Lines of text read on one plan, to keep the wait short.
const MOST: usize = 40;

impl TextReader {
    pub(super) fn new(recognise: Vec<u8>) -> Result<Self, ModelError> {
        let model = Model::load(recognise).map_err(|e| ModelError(e.to_string()))?;
        let engine = OcrEngine::new(OcrEngineParams {
            recognition_model: Some(model),
            ..Default::default()
        });
        Ok(Self { engine: engine.map_err(|e| ModelError(e.to_string()))? })
    }

    /// Reads the text on the plan and some of what stands around it, more if sizes are lacking.
    pub(super) fn read(
        &self,
        image: &RgbImage,
        maps: &Maps,
        plan: Rect,
    ) -> Result<Vec<Text>, ReadError> {
        let picture = Picture::new(image, 1.0);
        let tall = |r: &Rect| r.width().min(r.height());
        let legible = |r: &Rect| tall(r) * maps.frame.step >= 4.5;
        let all = lines(&maps.text.map(|p| p > 0.5)).into_iter().filter(legible);
        let (mut on, mut around): (Vec<_>, Vec<_>) = all.partition(|r| plan.contains(r.center()));
        for lines in [&mut on, &mut around] {
            lines.sort_by(|a, b| upright(a).cmp(&upright(b)).then(tall(b).total_cmp(&tall(a))));
        }
        on.truncate(MOST);
        let mut out = self.recognise(&picture, maps.frame, &on, false)?;
        let sized = |t: &&Text| t.sizes().iter().any(|s| !matches!(s, Size::Bare(_)));
        let telling = |t: &Text| t.kind().is_some() || sized(&t);
        on.retain(|r| upright(r) && !out.iter().any(|t| upright(&t.at) && telling(t)));
        on.truncate(MOST / 4);
        out.extend(self.recognise(&picture, maps.frame, &on, true)?);
        let sizes = out.iter().filter(sized).count();
        around.truncate(if sizes < 3 { MOST / 2 } else { MOST / 5 });
        out.extend(self.recognise(&picture, maps.frame, &around, false)?);
        Ok(out)
    }

    fn recognise(
        &self,
        picture: &Picture,
        frame: Frame,
        lines: &[Rect],
        downward: bool,
    ) -> Result<Vec<Text>, ReadError> {
        let strips: Vec<Strip> =
            lines.iter().map(|at| Strip::cut(picture, frame, at, downward)).collect();
        let Some(width) = strips.iter().map(|s| s.width).max() else {
            return Ok(Vec::new());
        };
        // The recogniser takes one picture, so the strips are stacked into a page.
        let mut page = vec![255u8; width * strips.len() * (LINE + GAP)];
        let mut rects = Vec::new();
        for (i, strip) in strips.iter().enumerate() {
            let top = i * (LINE + GAP);
            for (y, row) in strip.pixels.chunks(strip.width).enumerate() {
                let start = (top + y) * width;
                page[start..start + strip.width].copy_from_slice(row);
            }
            let center =
                rten_imageproc::Point::from_yx((top + LINE / 2) as f32, strip.width as f32 / 2.0);
            let up = rten_imageproc::Vec2::from_yx(-1.0, 0.0);
            rects.push(vec![RotatedRect::new(center, up, strip.width as f32, LINE as f32)]);
        }
        let failed = |_| ReadError::Internal;
        let size = (width as u32, (strips.len() * (LINE + GAP)) as u32);
        let source = ImageSource::from_bytes(&page, size).map_err(|_| ReadError::Internal)?;
        let input = self.engine.prepare_input(source).map_err(failed)?;
        let found = self.engine.recognize_text(&input, &rects).map_err(failed)?;
        let read = lines.iter().zip(found);
        Ok(read.filter_map(|(&at, t)| Some(Text { at, content: t?.to_string() })).collect())
    }
}

/// One line of text cut out of the picture, dark on light.
struct Strip {
    width: usize,
    pixels: Vec<u8>,
}

impl Strip {
    fn cut(picture: &Picture, frame: Frame, at: &Rect, downward: bool) -> Self {
        let turn = match (upright(at), downward) {
            (false, _) => 0.0,
            (true, false) => -FRAC_PI_2,
            (true, true) => FRAC_PI_2,
        };
        let (long, tall) =
            if turn == 0.0 { (at.width(), at.height()) } else { (at.height(), at.width()) };
        let (long, tall) = (long + 1.6 * tall, tall * 1.55);
        let k = tall / LINE as f32;
        let width = ((long / k) as usize).clamp(LINE / 2, 1600);
        let view = Frame {
            center: frame.to_image(at.center()),
            turn: frame.turn + turn,
            step: frame.step * k,
            width,
            height: LINE,
        };
        let gray: Vec<f32> = view
            .sample(picture)
            .into_iter()
            .map(|[r, g, b]| 0.3 * r + 0.59 * g + 0.11 * b)
            .collect();
        let mut sorted = gray.clone();
        sorted.sort_by(f32::total_cmp);
        let at = |share: f32| sorted[(share * (sorted.len() - 1) as f32) as usize];
        let (lo, mid, hi) = (at(0.02), at(0.5), at(0.98));
        let dark = mid - lo < hi - mid;
        let span = (hi - lo).max(0.1);
        let pixels = gray.into_iter().map(|v| {
            let v = ((v - lo) / span).clamp(0.0, 1.0);
            ((if dark { 1.0 - v } else { v }) * 255.0) as u8
        });
        Self { width, pixels: pixels.collect() }
    }
}

fn upright(r: &Rect) -> bool {
    r.height() > 1.6 * r.width()
}

/// Boxes around lines of text, joining pieces that follow each other closely.
fn lines(mask: &Grid<bool>) -> Vec<Rect> {
    let mut boxes: Vec<Rect> = mask
        .groups()
        .into_iter()
        .filter(|g| g.len() >= 18)
        .map(|g| {
            let corners = g.iter().flat_map(|&(x, y)| {
                let p = pt(x as f32, y as f32);
                [p, p + pt(1.0, 1.0)]
            });
            Rect::around(corners)
        })
        .filter(|r| r.width().min(r.height()) >= 3.0)
        .collect();
    boxes.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
    let mut out: Vec<Rect> = Vec::new();
    for b in boxes {
        let before = out.iter_mut().find(|a| {
            let tall = a.height().min(b.height());
            let shared = a.max.y.min(b.max.y) - a.min.y.max(b.min.y);
            let gap = b.min.x - a.max.x;
            !upright(a) && shared > 0.7 * a.height().max(b.height()) && gap < 0.9 * tall
        });
        match before {
            Some(a) => *a = Rect::around([a.min, a.max, b.min, b.max]),
            None => out.push(b),
        }
    }
    // Single signs and whole sentences say nothing about rooms.
    out.retain(|r| {
        let (long, tall) = (r.width().max(r.height()), r.width().min(r.height()));
        (1.4..24.0).contains(&(long / tall))
    });
    out
}

impl Text {
    pub(super) fn center(&self) -> Point {
        self.at.center()
    }

    pub(super) fn kind(&self) -> Option<RoomKind> {
        room_kind(&self.content)
    }

    pub(super) fn sizes(&self) -> Vec<Size> {
        sizes(&self.content)
    }
}

/// Specific names come before the general words they contain.
const NAMES: [(&str, RoomKind); 59] = [
    ("BATH", RoomKind::Bathroom),
    ("BATHROOM", RoomKind::Bathroom),
    ("POWDER", RoomKind::Bathroom),
    ("SHOWER", RoomKind::Bathroom),
    ("TOILET", RoomKind::Bathroom),
    ("ENSUITE", RoomKind::Bathroom),
    ("WC", RoomKind::Bathroom),
    ("PWDR", RoomKind::Bathroom),
    ("CLOSET", RoomKind::Closet),
    ("CLOSETS", RoomKind::Closet),
    ("CLO", RoomKind::Closet),
    ("CL", RoomKind::Closet),
    ("WIC", RoomKind::Closet),
    ("LINEN", RoomKind::Closet),
    ("STORAGE", RoomKind::Closet),
    ("STOR", RoomKind::Closet),
    ("PANTRY", RoomKind::Closet),
    ("COATS", RoomKind::Closet),
    ("WARDROBE", RoomKind::Closet),
    ("UTILITY", RoomKind::Closet),
    ("LIVING", RoomKind::Living),
    ("GREAT", RoomKind::Living),
    ("FAMILY", RoomKind::Living),
    ("LOUNGE", RoomKind::Living),
    ("SITTING", RoomKind::Living),
    ("STUDIO", RoomKind::Living),
    ("KITCHEN", RoomKind::Kitchen),
    ("KITCHENETTE", RoomKind::Kitchen),
    ("KIT", RoomKind::Kitchen),
    ("DINING", RoomKind::Dining),
    ("DINETTE", RoomKind::Dining),
    ("BREAKFAST", RoomKind::Dining),
    ("NOOK", RoomKind::Dining),
    ("BALCONY", RoomKind::Balcony),
    ("PATIO", RoomKind::Balcony),
    ("DECK", RoomKind::Balcony),
    ("TERRACE", RoomKind::Balcony),
    ("PORCH", RoomKind::Balcony),
    ("LANAI", RoomKind::Balcony),
    ("BEDROOM", RoomKind::Bedroom),
    ("BEDROOMS", RoomKind::Bedroom),
    ("BED", RoomKind::Bedroom),
    ("BDRM", RoomKind::Bedroom),
    ("BEDRM", RoomKind::Bedroom),
    ("BR", RoomKind::Bedroom),
    ("MASTER", RoomKind::Bedroom),
    ("PRIMARY", RoomKind::Bedroom),
    ("GUEST", RoomKind::Bedroom),
    ("OFFICE", RoomKind::Office),
    ("DEN", RoomKind::Office),
    ("STUDY", RoomKind::Office),
    ("HALL", RoomKind::Hall),
    ("HALLWAY", RoomKind::Hall),
    ("FOYER", RoomKind::Hall),
    ("ENTRY", RoomKind::Hall),
    ("ENTRANCE", RoomKind::Hall),
    ("CORRIDOR", RoomKind::Hall),
    ("LAUNDRY", RoomKind::Other),
    ("GARAGE", RoomKind::Other),
];

fn room_kind(text: &str) -> Option<RoomKind> {
    let plain: String = text.to_uppercase().chars().filter(|c| !matches!(c, '.' | '\'')).collect();
    let words: Vec<String> = plain
        .split(|c: char| !c.is_ascii_alphanumeric())
        .map(|w| w.trim_matches(|c: char| c.is_ascii_digit()))
        .map(|w| w.replace('0', "O").replace('1', "I").replace('5', "S").replace('8', "B"))
        .filter(|w| w.len() > 1)
        .collect();
    let hit = |slack: bool| {
        NAMES.iter().find(|(name, _)| {
            words.iter().any(|w| {
                w == name
                    || slack
                        && name.len() >= 5
                        && (w.contains(*name) || distance(w, name) <= 1 + name.len() / 8)
            })
        })
    };
    hit(false).or_else(|| hit(true)).map(|&(_, kind)| kind)
}

fn distance(a: &str, b: &str) -> usize {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, letter) in a.iter().enumerate() {
        let mut before = row[0];
        row[0] = i + 1;
        for j in 0..b.len() {
            let swap = before + usize::from(*letter != b[j]);
            before = row[j + 1];
            row[j + 1] = swap.min(before + 1).min(row[j] + 1);
        }
    }
    row[b.len()]
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Token {
    /// Value, and whether it was written with a decimal point.
    Number(f32, bool),
    Foot,
    Inch,
    Metre,
    Centimetre,
    Square,
    Times,
    Dash,
    /// Something the recogniser saw but could not name, often a mark or an x.
    Smudge,
    Other,
}

fn tokens(text: &str) -> Vec<Token> {
    let text = text.to_lowercase().replace("''", "\"").replace("sq.", "sq").replace("s.f", "sf");
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let start = i;
        if c.is_ascii_digit() {
            let mut decimal = false;
            while i < chars.len() {
                let point = matches!(chars[i], '.' | ',')
                    && !decimal
                    && chars.get(i + 1).is_some_and(char::is_ascii_digit);
                let thousands = chars[i] == ','
                    && chars[i + 1..].iter().take_while(|c| c.is_ascii_digit()).count() == 3;
                if thousands {
                    i += 1;
                    continue;
                }
                if !chars[i].is_ascii_digit() && !point {
                    break;
                }
                decimal |= point;
                i += 1;
            }
            let digits: String = chars[start..i].iter().collect();
            let digits = if decimal { digits.replace(',', ".") } else { digits.replace(',', "") };
            out.push(digits.parse().map_or(Token::Other, |v| Token::Number(v, decimal)));
            continue;
        }
        if c.is_alphabetic() {
            while i < chars.len() && chars[i].is_alphabetic() {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            out.push(match word.as_str() {
                "x" | "by" => Token::Times,
                "ft" | "feet" => Token::Foot,
                "in" | "inches" => Token::Inch,
                "m" => Token::Metre,
                "cm" => Token::Centimetre,
                "sq" | "sqft" | "sf" | "square" | "sqm" => Token::Square,
                _ => Token::Other,
            });
            if word == "sqm" {
                out.push(Token::Metre);
            }
            continue;
        }
        i += 1;
        match c {
            '\'' | '’' | '`' => out.push(Token::Foot),
            '"' | '”' | '″' => out.push(Token::Inch),
            '×' | '*' => out.push(Token::Times),
            '-' => out.push(Token::Dash),
            '²' => out.push(Token::Square),
            '?' => out.push(Token::Smudge),
            ' ' | '.' => {}
            _ => out.push(Token::Other),
        }
    }
    out
}

const FOOT: f32 = 30.48;

/// Feet and inches whose foot mark was lost: 126 is 12'6", 910 is 9'10".
pub(super) fn squeezed(v: f32) -> Option<f32> {
    [10.0, 100.0].into_iter().find_map(|split| {
        let (feet, inch) = ((v / split).floor(), v % split);
        ((2.0..=40.0).contains(&feet) && inch < 12.0).then_some(feet * FOOT + inch * 2.54)
    })
}

/// A length and how it was written: centimetres, whether a unit was printed, tokens used.
/// Whole metres from 20 up have lost their decimal point.
fn length(t: &[Token]) -> Option<(f32, bool, usize)> {
    use Token::{Centimetre, Dash, Foot, Inch, Metre, Number, Smudge};
    let &Number(v, decimal) = t.first()? else { return None };
    match t.get(1..).unwrap_or_default() {
        [Foot, ..] if v >= 100.0 => squeezed(v).map(|v| (v, true, 2)),
        [Foot | Dash | Smudge, Number(inch, false), Inch, ..] if *inch < 12.0 => {
            Some((v * FOOT + inch * 2.54, true, 4))
        }
        [Foot, Dash, Number(inch, false), Inch, ..] if *inch < 12.0 => {
            Some((v * FOOT + inch * 2.54, true, 5))
        }
        [Foot, Number(inch, false), rest @ ..] if *inch < 12.0 && rest.first() != Some(&Foot) => {
            Some((v * FOOT + inch * 2.54, true, 3))
        }
        [Foot, ..] => Some((v * FOOT, true, 2)),
        [Metre, ..] if v >= 100.0 && !decimal => Some((v, true, 2)),
        [Metre, ..] if v >= 20.0 && !decimal => Some((v * 10.0, true, 2)),
        [Metre, ..] => Some((v * 100.0, true, 2)),
        [Centimetre, ..] => Some((v, true, 2)),
        [Inch, ..] if !decimal && v >= 50.0 => squeezed(v).map(|v| (v, true, 2)),
        _ if decimal => Some((v * 100.0, false, 1)),
        _ if v >= 100.0 => Some((v, false, 1)),
        _ => Some((v * FOOT, false, 1)),
    }
}

fn sizes(text: &str) -> Vec<Size> {
    use Token::{Dash, Foot, Metre, Number, Smudge, Square, Times};
    let t = tokens(text);
    let room = 60.0..=2000.0;
    let mut out = Vec::new();
    let mut i = 0;
    let mut words = t.iter().filter(|t| !matches!(t, Dash | Smudge));
    if let (Some(&Number(v, false)), None) = (words.next(), words.next())
        && (30.0..=15000.0).contains(&v)
    {
        return vec![Size::Bare(v)];
    }
    while i < t.len() {
        if let Number(v, _) = t[i] {
            let next = (t.get(i + 1), t.get(i + 2));
            let metric = matches!(next, (Some(Metre), Some(Square | Smudge | Number(2.0, _))))
                || matches!(next, (Some(Square), Some(Metre)));
            let imperial = matches!(next, (Some(Square), _) | (Some(Foot), Some(Square)));
            if metric || imperial {
                out.push(Size::Area(v * if metric { 1e4 } else { 929.03 }));
                i += 3;
                continue;
            }
        }
        let Some((a, marked, used)) = length(&t[i..]) else {
            i += 1;
            continue;
        };
        let gap = usize::from(matches!(t.get(i + used), Some(Times | Smudge)));
        let crossed = t.get(i + used) == Some(&Times);
        let second = length(&t[i + used + gap..])
            .filter(|(b, _, _)| room.contains(b) && room.contains(&a))
            .filter(|(_, too, more)| {
                let smudged = t.get(i + used + gap + more) == Some(&Smudge);
                crossed || marked && (*too || gap == 1 || smudged)
            });
        if let Some((b, _, more)) = second {
            out.push(Size::Pair(a, b));
            i += used + gap + more;
        } else {
            if marked && (60.0..=6000.0).contains(&a) {
                out.push(Size::Single(a));
            }
            i += used;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(text: &str) -> (i32, i32) {
        match sizes(text)[..] {
            [Size::Pair(a, b)] => (a.round() as i32, b.round() as i32),
            ref other => panic!("{text}: {other:?}"),
        }
    }

    #[test]
    fn reads_room_sizes() {
        assert_eq!(pair("12'6\" x 10'3\""), (381, 312));
        assert_eq!(pair("12'-6\" X 10'-0\""), (381, 305));
        assert_eq!(pair("BEDROOM 12' x 10'"), (366, 305));
        assert_eq!(pair("126\" x 103\""), (381, 312));
        assert_eq!(pair("3.8m x 3.1m"), (380, 310));
        assert_eq!(pair("3,80 x 3,10 m"), (380, 310));
        assert_eq!(pair("12 ft 6 in x 10 ft"), (381, 305));
        assert_eq!(pair("9.5' x 14'"), (290, 427));
    }

    #[test]
    fn reads_smudged_sizes() {
        assert_eq!(pair("10'4\"8'5 "), (315, 257));
        assert_eq!(pair("12? 8\" 11' 0\" "), (386, 335));
        assert_eq!(pair("13'3\"?14'6\" "), (404, 442));
        assert_eq!(pair("9'10?12 "), (300, 366));
        assert_eq!(pair("8'5\"9? "), (257, 274));
        assert_eq!(pair("89\"x84\""), (267, 254));
        assert_eq!(pair("811\"X13'"), (272, 396));
        assert_eq!(sizes("5,37 m_"), [Size::Single(537.0)]);
        assert_eq!(sizes("43m "), [Size::Single(430.0)]);
        assert_eq!(sizes("345 m"), [Size::Single(345.0)]);
        assert_eq!(sizes("-178-"), [Size::Bare(178.0)]);
    }

    #[test]
    fn reads_floor_areas() {
        assert_eq!(sizes("1,045 SQ. FT."), [Size::Area(1045.0 * 929.03)]);
        assert_eq!(sizes("Total 71 m2"), [Size::Area(71e4)]);
        assert_eq!(sizes("14.90 m?"), [Size::Area(149e3)]);
        assert_eq!(sizes("BEDROOM 2"), []);
    }

    #[test]
    fn names_rooms() {
        assert_eq!(room_kind("MASTER BATH"), Some(RoomKind::Bathroom));
        assert_eq!(room_kind("W.I.C."), Some(RoomKind::Closet));
        assert_eq!(room_kind("Living/Dining"), Some(RoomKind::Living));
        assert_eq!(room_kind("BEDRO0M 2"), Some(RoomKind::Bedroom));
        assert_eq!(room_kind("KTCHEN"), Some(RoomKind::Kitchen));
        assert_eq!(room_kind("Schedule a tour"), None);
    }
}

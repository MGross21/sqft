use serde::{Deserialize, Serialize};
use std::ops::{Add, Mul, Sub};

/// Centimetres, x right and y down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

pub const fn pt(x: f32, y: f32) -> Point {
    Point { x, y }
}

impl Add for Point {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        pt(self.x + o.x, self.y + o.y)
    }
}

impl Sub for Point {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        pt(self.x - o.x, self.y - o.y)
    }
}

impl Mul<f32> for Point {
    type Output = Self;
    fn mul(self, k: f32) -> Self {
        pt(self.x * k, self.y * k)
    }
}

impl Point {
    pub fn dot(self, o: Self) -> f32 {
        self.x * o.x + self.y * o.y
    }

    pub fn length(self) -> f32 {
        self.dot(self).sqrt()
    }

    pub fn distance(self, o: Self) -> f32 {
        (self - o).length()
    }

    #[must_use]
    pub fn unit(self) -> Self {
        let l = self.length();
        if l > 0.0 { self * (1.0 / l) } else { self }
    }

    /// Quarter turns clockwise on screen.
    #[must_use]
    pub fn turned(self, quarters: u8) -> Self {
        match quarters % 4 {
            0 => self,
            1 => pt(-self.y, self.x),
            2 => pt(-self.x, -self.y),
            _ => pt(self.y, -self.x),
        }
    }

    pub fn distance_to_segment(self, a: Self, b: Self) -> f32 {
        let ab = b - a;
        let t = ((self - a).dot(ab) / ab.dot(ab).max(1e-6)).clamp(0.0, 1.0);
        self.distance(a + ab * t)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub min: Point,
    pub max: Point,
}

impl Rect {
    pub fn centered(c: Point, w: f32, h: f32) -> Self {
        Self { min: pt(c.x - w / 2.0, c.y - h / 2.0), max: pt(c.x + w / 2.0, c.y + h / 2.0) }
    }

    pub fn around(points: impl IntoIterator<Item = Point>) -> Self {
        let (lo, hi) = (f32::INFINITY, f32::NEG_INFINITY);
        points.into_iter().fold(Self { min: pt(lo, lo), max: pt(hi, hi) }, |r, p| Self {
            min: pt(r.min.x.min(p.x), r.min.y.min(p.y)),
            max: pt(r.max.x.max(p.x), r.max.y.max(p.y)),
        })
    }

    pub fn width(&self) -> f32 {
        self.max.x - self.min.x
    }

    pub fn height(&self) -> f32 {
        self.max.y - self.min.y
    }

    pub fn center(&self) -> Point {
        (self.min + self.max) * 0.5
    }

    #[must_use]
    pub fn grown(&self, by: f32) -> Self {
        Self { min: self.min - pt(by, by), max: self.max + pt(by, by) }
    }

    pub fn overlap(&self, o: &Self) -> f32 {
        let w = self.max.x.min(o.max.x) - self.min.x.max(o.min.x);
        let h = self.max.y.min(o.max.y) - self.min.y.max(o.min.y);
        if w > 0.0 && h > 0.0 { w * h } else { 0.0 }
    }

    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.min.x && p.x <= self.max.x && p.y >= self.min.y && p.y <= self.max.y
    }
}

pub fn polygon_area(outline: &[Point]) -> f32 {
    let n = outline.len();
    (0..n)
        .map(|i| {
            let (a, b) = (outline[i], outline[(i + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum::<f32>()
        .abs()
        / 2.0
}

pub fn inside_polygon(outline: &[Point], p: Point) -> bool {
    let n = outline.len();
    (0..n).fold(false, |inside, i| {
        let (a, b) = (outline[i], outline[(i + 1) % n]);
        let crosses =
            (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x;
        inside ^ crosses
    })
}

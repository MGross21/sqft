use crate::geometry::{Point, pt};
use image::RgbImage;

/// Where a processed picture sits in the original: centre, turn, and original pixels per pixel.
#[derive(Clone, Copy, Debug)]
pub(super) struct Frame {
    pub center: Point,
    pub turn: f32,
    pub step: f32,
    pub width: usize,
    pub height: usize,
}

const MULTIPLE: usize = 32;

impl Frame {
    /// Pixels on the long side for reading a plan.
    pub(super) const FULL: f32 = 832.0;
    /// Pixels on the long side for finding a plan.
    const GLANCE: f32 = 512.0;

    pub(super) fn whole(image: &RgbImage) -> Self {
        let (w, h) = (image.width() as f32, image.height() as f32);
        Self::around(pt(w / 2.0, h / 2.0), 0.0, w, h, Self::GLANCE)
    }

    pub(super) fn around(
        center: Point,
        turn: f32,
        width: f32,
        height: f32,
        long_side: f32,
    ) -> Self {
        let step = (width.max(height) / long_side).max(0.4);
        let round = |v: f32| ((v / step).ceil() as usize).div_ceil(MULTIPLE).max(1) * MULTIPLE;
        Self { center, turn, step, width: round(width), height: round(height) }
    }

    pub(super) fn to_image(self, p: Point) -> Point {
        let v = p - pt(self.width as f32, self.height as f32) * 0.5;
        let (s, c) = self.turn.sin_cos();
        self.center + pt(v.x * c - v.y * s, v.x * s + v.y * c) * self.step
    }

    /// Samples the picture in this frame; anything beyond its edge is paper.
    pub(super) fn sample(self, picture: &Picture) -> Vec<[f32; 3]> {
        let (w, h, shrink) = (picture.width, picture.height, picture.shrink);
        let at = |x: isize, y: isize| {
            let inside = (0..w as isize).contains(&x) && (0..h as isize).contains(&y);
            if inside { picture.data[y as usize * w + x as usize] } else { picture.paper }
        };
        let (s, c) = self.turn.sin_cos();
        let k = self.step / shrink as f32;
        let mid = self.center * (1.0 / shrink as f32);
        let mut out = Vec::with_capacity(self.width * self.height);
        for y in 0..self.height {
            for x in 0..self.width {
                let vx = (x as f32 + 0.5 - self.width as f32 / 2.0) * k;
                let vy = (y as f32 + 0.5 - self.height as f32 / 2.0) * k;
                let px = mid.x + vx * c - vy * s - 0.5;
                let py = mid.y + vx * s + vy * c - 0.5;
                let (x0, y0) = (px.floor(), py.floor());
                let (fx, fy) = (px - x0, py - y0);
                let (x0, y0) = (x0 as isize, y0 as isize);
                let (a, b) = (at(x0, y0), at(x0 + 1, y0));
                let (d, e) = (at(x0, y0 + 1), at(x0 + 1, y0 + 1));
                out.push(std::array::from_fn(|i| {
                    (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy)
                        + (d[i] * (1.0 - fx) + e[i] * fx) * fy
                }));
            }
        }
        out
    }
}

/// A picture shrunk by a whole factor, with values from 0 to 1.
pub(super) struct Picture {
    shrink: usize,
    width: usize,
    height: usize,
    data: Vec<[f32; 3]>,
    /// The usual colour along the picture's edge.
    paper: [f32; 3],
}

impl Picture {
    /// Prepares a picture for sampling at about `step` original pixels per pixel.
    pub(super) fn new(image: &RgbImage, step: f32) -> Self {
        shrunk(image, step.floor().max(1.0) as usize)
    }
}

fn shrunk(image: &RgbImage, by: usize) -> Picture {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let (width, height) = ((w / by).max(1), (h / by).max(1));
    let raw = image.as_raw();
    let k = 1.0 / (255 * by * by) as f32;
    let mut data = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0u32; 3];
            for yy in y * by..(y + 1) * by {
                for xx in x * by..(x + 1) * by {
                    let i = (yy * w + xx) * 3;
                    for (s, &v) in sum.iter_mut().zip(&raw[i..i + 3]) {
                        *s += u32::from(v);
                    }
                }
            }
            data.push(sum.map(|s| s as f32 * k));
        }
    }
    let rows = (0..width).flat_map(|x| [x, (height - 1) * width + x]);
    let columns = (0..height).flat_map(|y| [y * width, y * width + width - 1]);
    let mut edge: Vec<[f32; 3]> = rows.chain(columns).map(|i| data[i]).collect();
    let middle = edge.len() / 2;
    let light = |p: &[f32; 3]| p.iter().sum::<f32>();
    let paper = *edge.select_nth_unstable_by(middle, |a, b| light(a).total_cmp(&light(b))).1;
    Picture { shrink: by, width, height, data, paper }
}

/// One value per pixel.
#[derive(Clone, Debug)]
pub(super) struct Grid<T> {
    pub width: usize,
    pub height: usize,
    pub data: Vec<T>,
}

impl<T: Copy> Grid<T> {
    pub(super) fn new(width: usize, height: usize, value: T) -> Self {
        Self { width, height, data: vec![value; width * height] }
    }

    pub(super) fn at(&self, x: usize, y: usize) -> T {
        self.data[y * self.width + x]
    }

    pub(super) fn get(&self, x: f32, y: f32) -> Option<T> {
        (x >= 0.0 && y >= 0.0 && x < self.width as f32 && y < self.height as f32)
            .then(|| self.at(x as usize, y as usize))
    }

    pub(super) fn set(&mut self, x: usize, y: usize, value: T) {
        self.data[y * self.width + x] = value;
    }

    pub(super) fn map<U>(&self, f: impl Fn(T) -> U) -> Grid<U> {
        let data = self.data.iter().map(|&v| f(v)).collect();
        Grid { width: self.width, height: self.height, data }
    }

    pub(super) fn transposed(&self) -> Self {
        let mut data = Vec::with_capacity(self.data.len());
        for x in 0..self.width {
            data.extend((0..self.height).map(|y| self.at(x, y)));
        }
        Self { width: self.height, height: self.width, data }
    }
}

impl Grid<bool> {
    /// Eight-connected groups of set pixels.
    pub(super) fn groups(&self) -> Vec<Vec<(usize, usize)>> {
        let mut left = self.clone();
        let mut out = Vec::new();
        for y in 0..self.height {
            for x in 0..self.width {
                if !left.at(x, y) {
                    continue;
                }
                left.set(x, y, false);
                let (mut group, mut next) = (vec![(x, y)], 0);
                while next < group.len() {
                    let (x, y) = group[next];
                    next += 1;
                    for ny in y.saturating_sub(1)..(y + 2).min(self.height) {
                        for nx in x.saturating_sub(1)..(x + 2).min(self.width) {
                            if left.at(nx, ny) {
                                left.set(nx, ny, false);
                                group.push((nx, ny));
                            }
                        }
                    }
                }
                out.push(group);
            }
        }
        out
    }

    /// For every set pixel, the length of the horizontal run it belongs to.
    pub(super) fn runs(&self) -> Grid<u16> {
        let mut out = Grid::new(self.width, self.height, 0u16);
        for y in 0..self.height {
            let mut x = 0;
            while x < self.width {
                let start = x;
                while x < self.width && self.at(x, y) {
                    x += 1;
                }
                for i in start..x {
                    out.set(i, y, (x - start) as u16);
                }
                x += 1;
            }
        }
        out
    }

    /// The largest set rectangle as (x0, y0, x1, y1), ends excluded.
    pub(super) fn largest_rect(&self) -> Option<(usize, usize, usize, usize)> {
        let mut heights = vec![0usize; self.width + 1];
        let mut best = (0, None);
        for y in 0..self.height {
            let mut stack: Vec<usize> = Vec::new();
            for x in 0..=self.width {
                if x < self.width {
                    heights[x] = if self.at(x, y) { heights[x] + 1 } else { 0 };
                }
                while let Some(&top) = stack.last() {
                    if heights[top] < heights[x] {
                        break;
                    }
                    stack.pop();
                    let left = stack.last().map_or(0, |&l| l + 1);
                    let area = heights[top] * (x - left);
                    if area > best.0 {
                        best = (area, Some((left, y + 1 - heights[top], x, y + 1)));
                    }
                }
                stack.push(x);
            }
        }
        best.1
    }
}

use crate::draw::pen::Color;
use std::f32::consts::{PI, TAU};

type Vector = [f32; 3];

/// Triangles in centimetres with y up. Colours are linear.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<Vector>,
    pub normals: Vec<Vector>,
    pub colors: Vec<Vector>,
    pub indices: Vec<u32>,
}

/// Leans back about x, turns about y (counterclockwise seen from above), then moves.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Pose {
    pub at: Vector,
    pub turn: f32,
    pub lean: f32,
}

impl Pose {
    pub(super) const fn at(at: Vector) -> Self {
        Self { at, turn: 0.0, lean: 0.0 }
    }

    fn place(&self, p: Vector) -> Vector {
        let [x, y, z] = self.rotate(p);
        [x + self.at[0], y + self.at[1], z + self.at[2]]
    }

    fn rotate(&self, [x, y, z]: Vector) -> Vector {
        let (s, c) = self.lean.sin_cos();
        let (y, z) = (y * c - z * s, y * s + z * c);
        let (s, c) = self.turn.sin_cos();
        [x * c + z * s, y, z * c - x * s]
    }
}

fn linear(color: Color) -> Vector {
    [16, 8, 0].map(|shift| {
        let v = (color.0 >> shift & 255) as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    })
}

fn unit([x, y, z]: Vector) -> Vector {
    let l = (x * x + y * y + z * z).sqrt().max(1e-6);
    [x / l, y / l, z / l]
}

impl Mesh {
    /// Points on a grid of `cols` by `rows` cells, each with its normal.
    fn sheet(
        &mut self,
        color: Color,
        pose: &Pose,
        (cols, rows): (usize, usize),
        at: impl Fn(usize, usize) -> (Vector, Vector),
    ) {
        let first = self.positions.len() as u32;
        let color = linear(color);
        for j in 0..=rows {
            for i in 0..=cols {
                let (p, n) = at(i, j);
                self.positions.push(pose.place(p));
                self.normals.push(pose.rotate(unit(n)));
                self.colors.push(color);
            }
        }
        let row = cols as u32 + 1;
        for j in 0..rows as u32 {
            for i in 0..cols as u32 {
                let a = first + j * row + i;
                self.triangle([a, a + 1, a + row]);
                self.triangle([a + 1, a + row + 1, a + row]);
            }
        }
    }

    /// Winds the triangle to face the way its normals point, and drops it when it has no area.
    fn triangle(&mut self, [a, b, c]: [u32; 3]) {
        let facing = self.facing([a, b, c]);
        if facing > 1e-6 {
            self.indices.extend([a, b, c]);
        } else if facing < -1e-6 {
            self.indices.extend([a, c, b]);
        }
    }

    /// Positive when the triangle is wound to face along its normals.
    pub(super) fn facing(&self, corners: [u32; 3]) -> f32 {
        let [a, b, c] = corners.map(|i| self.positions[i as usize]);
        let (u, v) =
            ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
        let cross =
            [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        corners
            .iter()
            .map(|&i| self.normals[i as usize])
            .map(|n| cross[0] * n[0] + cross[1] * n[1] + cross[2] * n[2])
            .sum()
    }

    /// A box with rounded edges, centred on the pose.
    pub(super) fn slab(&mut self, color: Color, pose: &Pose, size: Vector, round: f32) {
        let half = size.map(|v| v.max(0.1) / 2.0);
        let r = round.min(half[0]).min(half[1]).min(half[2]);
        let steps = match r {
            r if r < 0.4 => 0,
            r if r < 3.0 => 1,
            _ => 3,
        };
        // Across a face: a rounded strip, the flat middle, another rounded strip.
        let along = |i: usize| {
            if i <= steps {
                (-1.0, (steps - i) as f32 / steps.max(1) as f32)
            } else {
                (1.0, (i - steps - 1) as f32 / steps.max(1) as f32)
            }
        };
        let r = if steps == 0 { 0.0 } else { r };
        for axis in 0..3 {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            for side in [-1.0, 1.0] {
                self.sheet(color, pose, (2 * steps + 1, 2 * steps + 1), |i, j| {
                    let ((su, a), (sv, b)) = (along(i), along(j));
                    let mut n = [0.0; 3];
                    (n[axis], n[u], n[v]) = (side, su * a, sv * b);
                    let n = unit(n);
                    let mut p = n.map(|n| n * r);
                    p[axis] += side * (half[axis] - r);
                    p[u] += su * (half[u] - r);
                    p[v] += sv * (half[v] - r);
                    (p, n)
                });
            }
        }
    }

    /// A level shape without bulges or dents, painted onto whatever lies just below `y`.
    pub(super) fn paint(&mut self, color: Color, y: f32, outline: &[[f32; 2]]) {
        let first = self.positions.len() as u32;
        for &[x, z] in outline {
            self.positions.push([x, y, z]);
            self.normals.push([0.0, 1.0, 0.0]);
            self.colors.push(linear(color));
        }
        for i in 2..outline.len() as u32 {
            self.triangle([first, first + i - 1, first + i]);
        }
    }

    /// Placed by the middle of its underside.
    pub(super) fn block(&mut self, color: Color, [x, y, z]: Vector, size: Vector, round: f32) {
        self.slab(color, &Pose::at([x, y + size[1] / 2.0, z]), size, round);
    }

    /// Like `block`, with its top leaning back by `lean` radians.
    pub(super) fn tipped(
        &mut self,
        color: Color,
        [x, y, z]: Vector,
        size: Vector,
        round: f32,
        lean: f32,
    ) {
        let pose = Pose { at: [x, y + size[1] / 2.0, z], turn: 0.0, lean: -lean };
        self.slab(color, &pose, size, round);
    }

    /// Placed by the middle of its underside; the radii are at the bottom and the top.
    pub(super) fn round(&mut self, color: Color, at: Vector, (r, top): (f32, f32), h: f32) {
        const SIDES: usize = 28;
        let pose = Pose::at(at);
        let around = |i: usize| (i as f32 * TAU / SIDES as f32).sin_cos();
        self.sheet(color, &pose, (SIDES, 1), |i, j| {
            let ((s, c), k) = (around(i), if j == 0 { r } else { top });
            ([s * k, j as f32 * h, c * k], [s * h, r - top, c * h])
        });
        for (y, r, up) in [(0.0, r, -1.0), (h, top, 1.0)] {
            self.sheet(color, &pose, (SIDES, 1), |i, j| {
                let ((s, c), k) = (around(i), j as f32 * r);
                ([s * k, y, c * k], [0.0, up, 0.0])
            });
        }
    }

    /// An ellipsoid whose middle sits `lift` above the pose, along its lean.
    pub(super) fn ball(&mut self, color: Color, pose: &Pose, lift: f32, radii: Vector) {
        self.sheet(color, pose, (10, 7), |i, j| {
            let (s, c) = (i as f32 * TAU / 10.0).sin_cos();
            let (ring, y) = (j as f32 * PI / 7.0).sin_cos();
            let on = [s * ring, y, c * ring];
            let p = [on[0] * radii[0], on[1] * radii[1] + lift, on[2] * radii[2]];
            (p, [on[0] / radii[0], on[1] / radii[1], on[2] / radii[2]])
        });
    }

    pub(super) fn append(&mut self, other: &Self, pose: &Pose) {
        let first = self.positions.len() as u32;
        self.positions.extend(other.positions.iter().map(|p| pose.place(*p)));
        self.normals.extend(other.normals.iter().map(|n| pose.rotate(*n)));
        self.colors.extend(&other.colors);
        self.indices.extend(other.indices.iter().map(|i| i + first));
    }
}

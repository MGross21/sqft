use std::ops::{Add, Mul, Sub};

/// Camera space: x right, y down, z forward.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

pub(super) const fn vec3(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3 { x, y, z }
}

impl Add for Vec3 {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        vec3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl Sub for Vec3 {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        vec3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl Mul<f32> for Vec3 {
    type Output = Self;
    fn mul(self, k: f32) -> Self {
        vec3(self.x * k, self.y * k, self.z * k)
    }
}

impl Vec3 {
    pub(super) fn dot(self, o: Self) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    pub(super) fn cross(self, o: Self) -> Self {
        vec3(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }

    pub(super) fn length(self) -> f32 {
        self.dot(self).sqrt()
    }

    pub(super) fn unit(self) -> Self {
        self * (1.0 / self.length().max(1e-9))
    }
}

/// Metres per pixel along z; zero where the model gave no answer.
pub(super) struct DepthMap {
    pub width: usize,
    pub height: usize,
    pub z: Vec<f32>,
    /// In pixels of this map.
    pub focal: f32,
}

impl DepthMap {
    pub(super) fn ray(&self, x: f32, y: f32) -> Vec3 {
        vec3(
            (x - self.width as f32 / 2.0) / self.focal,
            (y - self.height as f32 / 2.0) / self.focal,
            1.0,
        )
    }

    pub(super) fn point(&self, x: usize, y: usize) -> Option<Vec3> {
        let z = self.z[y * self.width + x];
        (z > 0.0).then(|| self.ray(x as f32 + 0.5, y as f32 + 0.5) * z)
    }
}

/// Downhill simplex; `step` sets the first simplex size on each axis.
pub(super) fn minimize<const N: usize>(
    start: [f32; N],
    step: [f32; N],
    rounds: usize,
    cost: impl Fn(&[f32; N]) -> f32,
) -> ([f32; N], f32) {
    let mut simplex = vec![(start, cost(&start))];
    for i in 0..N {
        let mut p = start;
        p[i] += step[i];
        simplex.push((p, cost(&p)));
    }
    let along = |from: &[f32; N], to: &[f32; N], t: f32| {
        let p: [f32; N] = std::array::from_fn(|i| from[i] + (to[i] - from[i]) * t);
        (p, cost(&p))
    };
    for _ in 0..rounds {
        simplex.sort_by(|a, b| a.1.total_cmp(&b.1));
        let worst = simplex[N];
        let center: [f32; N] =
            std::array::from_fn(|i| simplex[..N].iter().map(|s| s.0[i]).sum::<f32>() / N as f32);
        let mirrored = along(&worst.0, &center, 2.0);
        simplex[N] = if mirrored.1 < simplex[0].1 {
            let further = along(&worst.0, &center, 3.0);
            if further.1 < mirrored.1 { further } else { mirrored }
        } else if mirrored.1 < simplex[N - 1].1 {
            mirrored
        } else {
            let inner = along(&worst.0, &center, 0.5);
            if inner.1 < worst.1 {
                inner
            } else {
                let best = simplex[0].0;
                for s in &mut simplex[1..] {
                    *s = along(&best, &s.0, 0.5);
                }
                continue;
            }
        };
    }
    simplex.sort_by(|a, b| a.1.total_cmp(&b.1));
    simplex[0]
}

pub(super) fn median(values: &mut [f32]) -> Option<f32> {
    let mid = values.len() / 2;
    (!values.is_empty()).then(|| *values.select_nth_unstable_by(mid, f32::total_cmp).1)
}

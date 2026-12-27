use super::space::{DepthMap, Vec3, vec3};

/// Which way is up and where the floor is, in the depth map's own scale.
pub(super) struct Room {
    pub up: Vec3,
    /// Horizontal axes completing the frame with `up`.
    pub right: Vec3,
    pub ahead: Vec3,
    /// Camera height above the floor.
    pub eye: f32,
    pub normals: Vec<(f32, f32, Vec3, Vec3)>,
}

const GRID: usize = 96;

impl Room {
    pub(super) fn find(map: &DepthMap) -> Self {
        let normals = normals(map);
        let up = upright(&normals);
        let right = up.cross(vec3(0.0, 0.0, 1.0)).cross(up);
        let ahead = if right.length() > 0.2 { right.unit() } else { up.cross(vec3(1.0, 0.0, 0.0)) };
        let right = ahead.cross(up).unit();
        let eye = floor(&normals, up);
        Self { up, right, ahead, eye, normals }
    }

    pub(super) fn to_floor(&self, p: Vec3) -> Vec3 {
        vec3(p.dot(self.right), p.dot(self.up) + self.eye, p.dot(self.ahead))
    }

    pub(super) fn off_floor(&self, p: Vec3) -> Vec3 {
        self.right * p.x + self.up * (p.y - self.eye) + self.ahead * p.z
    }
}

/// (x and y as fractions of the image, point, unit normal towards the camera)
fn normals(map: &DepthMap) -> Vec<(f32, f32, Vec3, Vec3)> {
    let step = (map.width.max(map.height) / GRID).max(1);
    let reach = step.max(3);
    let mut out = Vec::new();
    for y in (reach..map.height.saturating_sub(reach)).step_by(step) {
        for x in (reach..map.width.saturating_sub(reach)).step_by(step) {
            let near = [(x, y), (x - reach, y), (x + reach, y), (x, y - reach), (x, y + reach)]
                .map(|(x, y)| map.point(x, y));
            let [Some(p), Some(l), Some(r), Some(t), Some(b)] = near else { continue };
            let edge = |a: Vec3, b: Vec3| (a.z + b.z - 2.0 * p.z).abs() > 0.03 * p.z;
            if edge(l, r) || edge(t, b) {
                continue;
            }
            let n = (r - l).cross(b - t).unit();
            let n = if n.dot(p) > 0.0 { n * -1.0 } else { n };
            out.push((x as f32 / map.width as f32, y as f32 / map.height as f32, p, n));
        }
    }
    out
}

fn tilted(pitch: f32, roll: f32) -> Vec3 {
    let (p, r) = (pitch.to_radians(), roll.to_radians());
    vec3(r.sin() * p.cos(), -r.cos() * p.cos(), -p.sin())
}

/// Rooms are mostly made of level and upright surfaces.
fn upright(normals: &[(f32, f32, Vec3, Vec3)]) -> Vec3 {
    let score = |pitch: f32, roll: f32, spread: f32| {
        let up = tilted(pitch, roll);
        let fit: f32 = normals
            .iter()
            .step_by(3)
            .map(|n| {
                let c = n.3.dot(up);
                let level = (1.0 - 2.0 * (1.0 - c) / (spread * spread)).max(0.0);
                let wall = (1.0 - c * c / (spread * spread)).max(0.0);
                2.0 * level + wall
            })
            .sum();
        fit * (-(roll / 25.0).powi(2)).exp()
    };
    let best = |center: (f32, f32), reach: i32, step: f32, spread: f32| {
        let around = |c: f32| (-reach..=reach).map(move |i| c + i as f32 * step);
        around(center.0)
            .flat_map(|p| around(center.1).map(move |r| (p, r)))
            .filter(|(p, r)| (-30.0..=80.0).contains(p) && r.abs() <= 30.0)
            .max_by(|a, b| score(a.0, a.1, spread).total_cmp(&score(b.0, b.1, spread)))
            .unwrap_or(center)
    };
    let coarse = best((25.0, 0.0), 11, 5.0, 0.25);
    let fine = best(coarse, 5, 1.0, 0.12);
    tilted(fine.0, fine.1)
}

/// Height of the camera over the lowest sizeable level surface.
fn floor(normals: &[(f32, f32, Vec3, Vec3)], up: Vec3) -> f32 {
    let mut drops: Vec<f32> =
        normals.iter().filter(|n| n.3.dot(up) > 0.93).map(|n| -n.2.dot(up)).collect();
    let mut all: Vec<f32> = normals.iter().map(|n| -n.2.dot(up)).collect();
    all.sort_by(f32::total_cmp);
    let lowest = all.get(all.len() * 98 / 100).copied().unwrap_or(1.4);
    drops.retain(|d| *d > 0.0);
    drops.sort_by(f32::total_cmp);
    let enough = (normals.len() / 60).max(8);
    let mut found = None;
    for (i, d) in drops.iter().enumerate().rev() {
        let band = 0.03 * d;
        let start = drops.partition_point(|v| *v < d - 2.0 * band);
        if i + 1 - start >= enough {
            found = Some(drops[usize::midpoint(start, i)]);
            break;
        }
    }
    found.unwrap_or(lowest).max(0.2)
}

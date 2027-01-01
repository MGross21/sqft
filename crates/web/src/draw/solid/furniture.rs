use super::mesh::{Mesh, Pose};
use crate::draw::{
    furniture::{
        BED_FRAMES, BEDDING, Fabric, INK, LEAVES, LINEN, POTS, RUGS, SHADES, STEEL, TONES, WOODS,
        fabric, is_round,
    },
    pen::{Color, Scatter},
};
use sqft_engine::{Item, Kind};
use std::f32::consts::TAU;

const FABRICS: &[(u32, u32, u32); 6] = &crate::draw::furniture::FABRICS;
const BRASS: Color = Color(0x8A7A63);
const SCREEN: Color = Color(0x2F4350);
const SOIL: Color = Color(0x5A4638);
const SPINES: [u32; 8] =
    [0xCB8F76, 0x8AA2B9, 0xE3C27A, 0x7E9A92, 0xEFE7DA, 0x6B564A, 0x9A6A66, 0x5E7B95];

/// Stands on y = 0 around the origin with its back towards -z.
pub fn furniture(item: &Item, tone: u8) -> Mesh {
    let t = (tone % TONES) as usize;
    let (w, d, h) = (item.width, item.depth, item.height);
    let wood = Color(WOODS[t]);
    let cloth = fabric(FABRICS, t);
    let mut m = Mesh::default();
    match item.kind {
        Kind::Bed => bed(&mut m, w, d, h, t),
        Kind::Nightstand => {
            cabinet(&mut m, [w, h, d], wood, (1, 2), 12.0);
            let (x, z, r) = (-w * 0.18, -d * 0.1, (w.min(d) * 0.27).min(11.0));
            m.round(Color(0xCE8B69), [x, h, z], (5.0, 3.5), 14.0);
            m.round(Color(SHADES[0]), [x, h + 14.0, z], (r, r * 0.72), 16.0);
            m.block(Color(0x8AA2B9), [w * 0.25, h, 0.0], [11.0, 2.5, 16.0], 0.4);
        }
        Kind::Dresser => {
            let cols = (w / 62.0).round().max(1.0) as usize;
            cabinet(&mut m, [w, h, d], wood, (cols, (h / 27.0).round().max(2.0) as usize), 8.0);
            sprig(&mut m, [w * 0.32, h, -2.0], 13.0, LEAVES[0]);
            books(&mut m, [-w * 0.2, h, 0.0]);
        }
        Kind::Wardrobe => wardrobe(&mut m, w, h, d, wood),
        Kind::Sofa => {
            let seats = (w / 66.0).round().clamp(1.0, 5.0) as usize;
            let top = couch(&mut m, [w, h, d], &cloth, seats, 0.0);
            for (side, color) in [(-1.0, cloth.accent), (1.0, cloth.second)] {
                let x = side * (w / 2.0 - ARM - 18.0);
                m.tipped(color, [x, top, -d / 2.0 + BACK + 19.0], [38.0, 36.0, 12.0], 5.0, 0.3);
            }
        }
        Kind::Armchair => {
            let top = couch(&mut m, [w, h, d], &cloth, 1, 0.0);
            let size = [w * 0.42, 30.0, 11.0];
            m.tipped(cloth.accent, [0.0, top, -d / 2.0 + BACK + 17.0], size, 5.0, 0.3);
        }
        Kind::Sectional => sectional(&mut m, item, &cloth),
        Kind::CoffeeTable => {
            legs(&mut m, wood.dark(0.25), w, d, h - 4.0, 4.0);
            m.block(wood, [0.0, h - 5.0, 0.0], [w, 5.0, d], 2.0);
            m.block(wood.dark(0.1), [0.0, h * 0.28, 0.0], [w - 9.0, 2.0, d - 9.0], 0.5);
            books(&mut m, [-w * 0.2, h, 0.0]);
            sprig(&mut m, [w * 0.27, h, -d * 0.08], 11.0, LEAVES[2]);
        }
        Kind::SideTable => {
            table(&mut m, item, wood, 3.5);
            m.block(Color(0xCB8F76), [-w * 0.1, h, -d * 0.08], [w * 0.42, 2.5, w * 0.3], 0.4);
            m.round(LINEN, [w * 0.18, h, d * 0.2], (3.4, 3.8), 8.0);
        }
        Kind::TvStand => {
            cabinet(&mut m, [w, h, d], wood, ((w / 50.0).round().max(2.0) as usize, 1), 12.0);
            screen(&mut m, [0.0, h, -d * 0.15], (w * 0.78).min(150.0), 7.0);
        }
        Kind::Bookshelf => bookshelf(&mut m, item, wood),
        Kind::Desk => {
            m.block(wood, [0.0, h - 4.0, 0.0], [w, 4.0, d], 1.0);
            legs(&mut m, wood.dark(0.35), w, d, h - 4.0, 4.0);
            let drawer = (w * 0.26).min(36.0);
            let at = [w / 2.0 - drawer / 2.0 - 5.0, h - 18.0, 0.0];
            m.block(wood.light(0.06), at, [drawer, 14.5, d - 10.0], 0.6);
            screen(&mut m, [0.0, h, -d * 0.24], (w * 0.5).min(60.0), 11.0);
            m.block(LINEN.dark(0.06), [-3.0, h, d * 0.17], [w * 0.29, 1.8, 13.0], 0.6);
            m.block(LINEN.dark(0.06), [w * 0.2, h, d * 0.17], [6.0, 2.4, 10.0], 1.1);
        }
        Kind::OfficeChair => office_chair(&mut m, w.min(d), h, &cloth),
        Kind::DiningTable => {
            table(&mut m, item, wood, 6.0);
            sprig(&mut m, [0.0, h, 0.0], 13.0, LEAVES[1]);
        }
        Kind::DiningChair => {
            let (frame, seat) = (Color(WOODS[1]).dark(0.1), (h * 0.5).min(45.0));
            legs(&mut m, frame, w, d, seat - 2.0, 3.4);
            m.block(cloth.main, [0.0, seat - 3.0, 0.5], [w - 1.0, 6.0, d - 2.0], 2.4);
            for side in [-1.0, 1.0] {
                let at = [side * (w / 2.0 - 4.0), seat - 3.0, -d / 2.0 + 4.0];
                m.block(frame, at, [3.4, h - seat + 1.0, 3.4], 0.6);
            }
            let back = (h - seat) * 0.55;
            m.block(cloth.main, [0.0, h - back, -d / 2.0 + 4.2], [w - 1.0, back, 4.4], 1.9);
        }
        Kind::Bench => {
            let frame = Color(WOODS[1]);
            legs(&mut m, frame, w, d, h - 8.0, 4.0);
            m.block(frame, [0.0, h - 11.0, 0.0], [w, 4.0, d], 1.0);
            m.block(cloth.main, [0.0, h - 7.5, 0.0], [w - 4.0, 7.5, d - 3.0], 3.0);
        }
        Kind::Plant => plant(&mut m, w.min(d) / 2.0, h, t),
        Kind::Lamp => {
            let (r, metal) = (w.min(d) / 2.0, INK.light(0.12));
            let shade = (h * 0.2).min(30.0);
            m.round(metal, [0.0; 3], (r * 0.75, r * 0.75), 2.4);
            m.round(metal, [0.0, 2.0, 0.0], (1.2, 1.2), h - shade);
            m.round(Color(SHADES[t]), [0.0, h - shade, 0.0], (r, r * 0.74), shade);
        }
        Kind::Rug => rug(&mut m, w, d, t),
        Kind::Other => {
            m.block(Color(0xCFA878), [0.0; 3], [w, h, d], 0.6);
            m.block(Color(0xE4CDA6), [0.0, 0.1, 0.0], [w.min(6.0), h + 0.1, d + 0.3], 0.0);
        }
    }
    m
}

const ARM: f32 = 15.0;
const BACK: f32 = 20.0;

fn legs(m: &mut Mesh, color: Color, w: f32, d: f32, h: f32, thick: f32) {
    for x in [-1.0, 1.0] {
        for z in [-1.0, 1.0] {
            let at = [x * (w / 2.0 - thick / 2.0 - 2.0), 0.0, z * (d / 2.0 - thick / 2.0 - 2.0)];
            m.block(color, at, [thick, h, thick], 0.6);
        }
    }
}

fn cabinet(
    m: &mut Mesh,
    [w, h, d]: [f32; 3],
    wood: Color,
    (cols, rows): (usize, usize),
    feet: f32,
) {
    legs(m, wood.dark(0.45), w, d, feet, 4.0);
    m.block(wood, [0.0, feet, 0.0], [w, h - feet, d], 1.2);
    let (across, tall) = ((w - 4.0) / cols as f32, (h - feet - 5.0) / rows as f32);
    for i in 0..cols {
        for j in 0..rows {
            let x = -w / 2.0 + 2.0 + across * (i as f32 + 0.5);
            let y = feet + 2.5 + tall * j as f32;
            let front = [across - 1.2, tall - 1.2, 1.8];
            m.block(wood.light(0.08), [x, y + 0.6, d / 2.0], front, 0.5);
            let handle = [(across * 0.4).min(12.0), 1.2, 1.4];
            m.block(BRASS, [x, y + tall / 2.0 - 0.6, d / 2.0 + 1.5], handle, 0.5);
        }
    }
}

fn wardrobe(m: &mut Mesh, w: f32, h: f32, d: f32, wood: Color) {
    let doors = (w / 50.0).round().max(2.0) as usize;
    let each = (w - 3.0) / doors as f32;
    m.block(wood, [0.0; 3], [w, h, d], 1.2);
    for i in 0..doors {
        let x = -w / 2.0 + 1.5 + each * (i as f32 + 0.5);
        m.block(wood.light(0.08), [x, 8.0, d / 2.0], [each - 1.0, h - 11.0, 2.4], 0.6);
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        let at = [x + side * (each / 2.0 - 5.0), h * 0.45, d / 2.0 + 1.8];
        m.block(BRASS, at, [1.6, 20.0, 1.6], 0.6);
    }
}

fn books(m: &mut Mesh, [x, y, z]: [f32; 3]) {
    m.block(Color(0x7E95A3), [x, y, z], [26.0, 3.0, 18.0], 0.4);
    m.block(Color(0xE3C27A), [x, y + 3.0, z], [20.0, 2.4, 14.0], 0.4);
}

fn screen(m: &mut Mesh, [x, y, z]: [f32; 3], wide: f32, lift: f32) {
    let tall = wide * 0.565;
    m.block(INK, [x, y, z], [wide * 0.3, 1.4, 14.0], 0.5);
    m.block(INK, [x, y, z - 1.6], [5.0, lift + 6.0, 2.0], 0.4);
    m.block(INK, [x, y + lift, z], [wide, tall, 3.0], 0.8);
    m.block(SCREEN, [x, y + lift + 1.4, z + 1.4], [wide - 2.8, tall - 2.8, 0.6], 0.0);
}

fn leaf(m: &mut Mesh, color: Color, pose: &Pose, long: f32, half: f32) {
    m.ball(color, pose, long / 2.0, [half, long / 2.0, half * 0.22]);
}

fn sprig(m: &mut Mesh, [x, y, z]: [f32; 3], r: f32, green: u32) {
    m.round(LINEN.dark(0.04), [x, y, z], (r * 0.42, r * 0.55), r * 0.8);
    for i in 0..9 {
        let color = if i % 2 == 0 { Color(green) } else { Color(green).light(0.15) };
        let lean = 0.35 + (i % 3) as f32 * 0.32;
        let pose = Pose { at: [x, y + r * 0.75, z], turn: i as f32 * 2.4, lean };
        leaf(m, color, &pose, r * 1.25, r * 0.24);
    }
}

fn table(m: &mut Mesh, item: &Item, wood: Color, leg: f32) {
    let (w, d, h) = (item.width, item.depth, item.height);
    if is_round(item) {
        m.round(wood, [0.0, h - 4.0, 0.0], (w / 2.0, w / 2.0), 4.0);
        m.round(wood.dark(0.2), [0.0, 2.0, 0.0], (w * 0.06, w * 0.05), h - 5.0);
        m.round(wood.dark(0.2), [0.0; 3], (w * 0.3, w * 0.26), 3.0);
        return;
    }
    m.block(wood, [0.0, h - 4.0, 0.0], [w, 4.0, d], 1.8);
    let rail = [w - leg * 2.0 - 4.0, leg, d - leg * 2.0 - 4.0];
    m.block(wood.dark(0.12), [0.0, h - 4.0 - leg, 0.0], rail, 0.6);
    legs(m, wood.dark(0.12), w, d, h - 4.0, leg);
}

fn bed(m: &mut Mesh, w: f32, d: f32, h: f32, t: usize) {
    let Fabric { main: duvet, accent, second: sheet } = fabric(&BEDDING, t);
    let frame = Color(WOODS[BED_FRAMES[t]]);
    let head = -d / 2.0;
    legs(m, frame.dark(0.3), w, d, 14.0, 6.0);
    m.block(frame, [0.0, 12.0, 0.0], [w, 16.0, d], 2.0);
    m.block(frame, [0.0, 12.0, head + 3.0], [w, h - 12.0, 6.0], 2.9);
    m.block(LINEN, [0.0, 26.0, 2.0], [w - 5.0, 24.0, d - 8.0], 6.0);
    m.block(duvet, [0.0, 31.0, d * 0.14], [w + 1.0, 23.0, d * 0.68], 7.0);
    m.block(sheet, [0.0, 47.0, -d * 0.17], [w + 1.5, 8.5, d * 0.13], 4.0);
    m.block(accent, [0.0, 35.0, d * 0.33], [w + 2.5, 20.5, d * 0.2], 6.0);
    let (across, wide): (&[f32], f32) =
        if w > 120.0 { (&[-0.235, 0.235], w * 0.43) } else { (&[0.0], w * 0.62) };
    for x in across {
        let x = x * w;
        m.tipped(LINEN, [x, 49.0, head + 27.0], [wide.min(74.0), 13.0, 36.0], 6.0, 0.3);
        m.tipped(accent, [x, 50.0, head + 41.0], [36.0, 24.0, 10.0], 4.9, 0.6);
    }
}

/// Everything soft but loose pillows; returns the height of the seat.
fn couch(m: &mut Mesh, [w, h, d]: [f32; 3], cloth: &Fabric, seats: usize, z: f32) -> f32 {
    let (main, seat) = (cloth.main, (h * 0.5).min(44.0));
    let back = z - d / 2.0;
    for x in [-1.0, 1.0] {
        for y in [-1.0, 1.0] {
            let at = [x * (w / 2.0 - 7.0), 0.0, z + y * (d / 2.0 - 7.0)];
            m.block(Color(WOODS[4]), at, [4.0, 9.0, 4.0], 0.6);
        }
        let at = [x * (w - ARM) / 2.0, 8.0, z];
        m.block(main, at, [ARM, h * 0.62, d], 6.0);
    }
    m.block(main.dark(0.1), [0.0, 8.0, z], [w - 1.0, seat - 20.0, d - 1.0], 4.0);
    m.block(main, [0.0, 8.0, back + BACK / 2.0], [w, h - 12.0, BACK], 6.0);
    let each = (w - ARM * 2.0) / seats as f32;
    for i in 0..seats {
        let x = -w / 2.0 + ARM + each * (i as f32 + 0.5);
        let size = [each - 1.0, 15.0, d - BACK - 1.0];
        m.block(main.light(0.08), [x, seat - 13.0, z + BACK / 2.0 - 1.0], size, 5.0);
        let size = [each - 2.0, h - seat - 1.0, 14.0];
        m.tipped(main.light(0.08), [x, seat, back + BACK + 5.0], size, 6.0, 0.16);
    }
    seat + 1.0
}

fn sectional(m: &mut Mesh, item: &Item, cloth: &Fabric) {
    let (w, d, h) = (item.width, item.depth, item.height);
    let deep = d.min(92.0);
    let side = if item.chaise_right { 1.0 } else { -1.0 };
    let seats = (w / 80.0).round().max(2.0) as usize;
    let top = couch(m, [w, h, deep], cloth, seats, (deep - d) / 2.0);
    let x = side * (w - deep) / 2.0;
    m.block(cloth.main.dark(0.1), [x, 8.0, 0.0], [deep, top - 21.0, d], 4.0);
    let long = [deep - ARM - 1.0, 15.5, d - BACK - 2.0];
    m.block(cloth.main.light(0.08), [x - side * ARM / 2.0, top - 14.0, BACK / 2.0], long, 5.0);
    let at = [x - side * 6.0, top, -d / 2.0 + BACK + 19.0];
    m.tipped(cloth.accent, at, [40.0, 36.0, 12.0], 5.0, 0.3);
}

fn bookshelf(m: &mut Mesh, item: &Item, wood: Color) {
    const BOARD: f32 = 2.4;
    let (w, d, h) = (item.width, item.depth, item.height);
    let (cols, rows) = ((w / 40.0).round().max(1.0) as usize, (h / 36.0).round().max(1.0) as usize);
    let (across, tall) = ((w - BOARD) / cols as f32, (h - BOARD) / rows as f32);
    m.block(wood.dark(0.18), [0.0, 0.0, -d / 2.0 + 0.6], [w - 0.4, h - 0.4, 1.0], 0.0);
    for i in 0..=cols {
        let x = -w / 2.0 + BOARD / 2.0 + across * i as f32;
        m.block(wood, [x, 0.0, 0.0], [BOARD, h, d], 0.0);
    }
    for j in 0..=rows {
        m.block(wood, [0.0, tall * j as f32, 0.0], [w - 0.2, BOARD, d - 0.2], 0.0);
    }
    let mut s = Scatter::new(item.id * 13 + 5);
    for i in 0..cols {
        for j in 0..rows {
            let left = -w / 2.0 + BOARD + across * i as f32;
            let end = left + (across - BOARD) * s.between(0.55, 1.0);
            let mut x = left + 0.6;
            loop {
                let thick = s.between(2.0, 5.0);
                if x + thick > end {
                    break;
                }
                let size = [thick - 0.3, (tall - BOARD) * s.between(0.6, 0.9), d * 0.66];
                let at = [x + thick / 2.0, tall * j as f32 + BOARD, s.between(-1.0, 1.0)];
                m.block(Color(s.pick(&SPINES)), at, size, 0.0);
                x += thick;
            }
        }
    }
}

fn office_chair(m: &mut Mesh, s: f32, h: f32, cloth: &Fabric) {
    let seat = (h * 0.46).min(48.0);
    for i in 0..5 {
        let turn = i as f32 * TAU / 5.0;
        let (x, z) = turn.sin_cos();
        let at = [x * s * 0.21, 6.5, z * s * 0.21];
        m.slab(INK, &Pose { at, turn, lean: 0.0 }, [3.6, 3.0, s * 0.42], 0.6);
        let caster = Pose::at([x * s * 0.42, 2.8, z * s * 0.42]);
        m.ball(INK, &caster, 0.0, [2.8; 3]);
    }
    m.round(STEEL, [0.0, 7.0, 0.0], (2.4, 2.4), seat - 12.0);
    m.block(cloth.main, [0.0, seat - 6.0, 1.0], [s * 0.8, 9.0, s * 0.76], 4.0);
    m.block(INK, [0.0, seat, -s * 0.4], [5.0, 16.0, 2.5], 0.8);
    let back = [s * 0.72, h - seat - 10.0, 7.0];
    m.tipped(cloth.main, [0.0, seat + 10.0, -s * 0.38], back, 3.4, 0.1);
    for side in [-1.0, 1.0] {
        m.block(INK, [side * s * 0.44, seat + 16.0, 0.0], [5.0, 3.0, s * 0.42], 1.3);
        m.block(INK, [side * s * 0.44, seat - 2.0, -2.0], [2.6, 19.0, 3.0], 0.8);
    }
}

fn plant(m: &mut Mesh, r: f32, h: f32, t: usize) {
    const COUNT: u32 = 24;
    let pot = (h * 0.3).min(r * 1.7);
    let green = Color(LEAVES[t]);
    m.round(Color(POTS[t]), [0.0; 3], (r * 0.62, r * 0.8), pot);
    m.round(SOIL, [0.0, pot - 1.5, 0.0], (r * 0.72, r * 0.72), 1.7);
    let long = (r * 1.3).min((h - pot) * 0.42);
    let stem = h - pot - long * 0.75;
    m.round(green.dark(0.3), [0.0, pot, 0.0], (1.2, 0.7), stem);
    for i in 0..COUNT {
        let up = i as f32 / COUNT as f32;
        let at = [0.0, pot + stem * up, 0.0];
        let pose = Pose { at, turn: i as f32 * 2.4, lean: 1.05 - up * 0.8 };
        let color = if i % 3 == 0 { green.light(0.15) } else { green };
        leaf(m, color, &pose, long * (1.0 - up * 0.25), r * 0.27);
    }
}

/// A pattern is painted in layers, each a little above the last, along the rug's long side.
struct Weave<'a> {
    mesh: &'a mut Mesh,
    across: bool,
}

impl Weave<'_> {
    fn shape<const N: usize>(&mut self, color: Color, layer: u8, points: [(f32, f32); N]) {
        let turned = points.map(|(x, y)| if self.across { [x, y] } else { [-y, x] });
        self.mesh.paint(color, 1.2 + 0.15 * f32::from(layer), &turned);
    }

    fn rect(&mut self, color: Color, layer: u8, (x, y): (f32, f32), (l, s): (f32, f32)) {
        let (l, s) = (l / 2.0, s / 2.0);
        self.shape(color, layer, [(x - l, y - s), (x + l, y - s), (x + l, y + s), (x - l, y + s)]);
    }

    fn diamond(&mut self, color: Color, layer: u8, (x, y): (f32, f32), (a, b): (f32, f32)) {
        self.shape(color, layer, [(x - a, y), (x, y - b), (x + a, y), (x, y + b)]);
    }
}

/// The same three patterns as seen from above in the plan.
fn rug(m: &mut Mesh, w: f32, d: f32, t: usize) {
    let c = fabric(&RUGS, t);
    m.block(c.main, [0.0, 0.0, 0.0], [w, 1.2, d], 0.0);
    let across = w >= d;
    let (l, s) = if across { (w - 10.0, d) } else { (d - 10.0, w) };
    let weave = Weave { mesh: m, across };
    match t % 3 {
        0 => persian(weave, l, s, &c),
        1 => berber(weave, l, s, &c),
        _ => striped(weave, l, s, &c),
    }
}

fn persian(mut p: Weave<'_>, l: f32, s: f32, c: &Fabric) {
    let light = c.accent;
    for (layer, color, inset) in
        [(1, light, 10.0), (2, c.second, 14.0), (3, light, 32.0), (4, c.main, 35.0)]
    {
        p.rect(color, layer, (0.0, 0.0), (l - inset, s - inset));
    }
    for (len, off, flip) in
        [(l - 23.0, (s - 23.0) / 2.0, false), (s - 23.0, (l - 23.0) / 2.0, true)]
    {
        let n = (len / 11.0).round().max(1.0) as u32;
        for i in 0..=n {
            let at = -len / 2.0 + len * i as f32 / n as f32;
            for side in [-off, off] {
                let spot = if flip { (side, at) } else { (at, side) };
                p.diamond(light, 3, spot, (3.0, 3.0));
            }
        }
    }
    let b = (s * 0.3).min(38.0);
    let a = (b * 1.35).min(l * 0.3);
    let rings = [(1.0, light), (0.86, c.second), (0.6, light), (0.46, c.main), (0.2, light)];
    for (layer, (k, color)) in (5..).zip(rings) {
        p.diamond(color, layer, (0.0, 0.0), (a * k, b * k));
    }
    let (ix, iy) = (l / 2.0 - 17.5, s / 2.0 - 17.5);
    let k = (iy * 0.52).min(24.0);
    for (sx, sy) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        let (x, y) = (ix * sx, iy * sy);
        for (layer, size, color) in [(5, k, light), (6, k * 0.8, c.second)] {
            p.shape(color, layer, [(x, y), (x - sx * size * 1.3, y), (x, y - sy * size)]);
        }
    }
}

fn berber(mut p: Weave<'_>, l: f32, s: f32, c: &Fabric) {
    for (layer, color, inset) in [(1, c.accent, 7.0), (2, c.main, 9.5)] {
        p.rect(color, layer, (0.0, 0.0), (l - inset, s - inset));
    }
    let (nx, ny) = ((l / 32.0).round().max(2.0), (s / 32.0).round().max(2.0));
    let (a, b) = ((l - 14.0) / nx, (s - 14.0) / ny);
    for i in 0..nx as u32 {
        for j in 0..ny as u32 {
            let x = -(l - 14.0) / 2.0 + a * (i as f32 + 0.5);
            let y = -(s - 14.0) / 2.0 + b * (j as f32 + 0.5);
            for (layer, color, k) in [(3, c.accent, 0.5), (4, c.main, 0.42), (5, c.second, 0.14)] {
                p.diamond(color, layer, (x, y), (a * k, b * k));
            }
        }
    }
}

fn striped(mut p: Weave<'_>, l: f32, s: f32, c: &Fabric) {
    let half = l / 2.0;
    let bands: [(f32, Color, f32); 4] =
        [(7.0, c.accent, 6.0), (2.0, c.second, 3.0), (2.0, c.accent, 9.0), (4.0, c.second, 12.0)];
    let mut x = 6.0;
    for (thick, color, gap) in bands.into_iter().cycle() {
        if x >= half - 6.0 {
            break;
        }
        for side in [-1.0, 1.0] {
            let wide = thick.min(half - 3.0 - x);
            p.rect(color, 1, (side * (x + thick / 2.0), 0.0), (wide, s - 1.2));
        }
        x += thick + gap;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::sized;

    fn every_piece() -> impl Iterator<Item = (Item, Mesh)> {
        Kind::ALL.into_iter().flat_map(|kind| {
            let sizes = (0..kind.sizes().len()).map(move |i| (sized(7, kind, i), 0));
            sizes.chain((0..TONES).map(move |t| (Item::new(7, kind), t))).map(|(item, t)| {
                let mesh = furniture(&item, t);
                (item, mesh)
            })
        })
    }

    fn range(mesh: &Mesh, axis: usize) -> (f32, f32) {
        let along = mesh.positions.iter().map(|p| p[axis]);
        along.fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)))
    }

    #[test]
    fn every_piece_is_sound() {
        for (item, mesh) in every_piece() {
            super::super::home::tests::assert_sound(&mesh, item.kind.label());
        }
    }

    #[test]
    fn pieces_fill_their_size() {
        for (item, mesh) in every_piece() {
            let name = format!("{} {}x{}", item.kind.label(), item.width, item.depth);
            for (axis, size) in [(0, item.width), (2, item.depth)] {
                let (lo, hi) = range(&mesh, axis);
                assert!((hi - lo - size).abs() < 6.0, "{name}: {} for {size}", hi - lo);
            }
            let (bottom, top) = range(&mesh, 1);
            assert!((-0.1..0.5).contains(&bottom), "{name} floats at {bottom}");
            if item.kind != Kind::Rug {
                assert!(top > item.height * 0.88, "{name} is only {top} tall");
            }
            let topped = matches!(
                item.kind,
                Kind::Nightstand
                    | Kind::Dresser
                    | Kind::CoffeeTable
                    | Kind::SideTable
                    | Kind::TvStand
                    | Kind::Desk
                    | Kind::DiningTable
                    | Kind::Rug
            );
            assert!(topped || top < item.height * 1.12, "{name} is {top} tall");
        }
    }

    #[test]
    fn backs_face_back() {
        for kind in [Kind::Bed, Kind::Sofa, Kind::Armchair, Kind::DiningChair, Kind::OfficeChair] {
            let mesh = furniture(&Item::new(1, kind), 0);
            let top = mesh.positions.iter().max_by(|a, b| a[1].total_cmp(&b[1]));
            assert!(top.is_some_and(|p| p[2] < 0.0), "{}", kind.label());
        }
    }

    #[test]
    fn chaise_is_on_its_side() {
        for chaise_right in [false, true] {
            let item = Item { chaise_right, ..Item::new(1, Kind::Sectional) };
            let mesh = furniture(&item, 0);
            let mut front = mesh.positions.iter().filter(|p| p[2] > item.depth * 0.3);
            assert!(front.all(|p| (p[0] > 0.0) == chaise_right));
        }
    }
}

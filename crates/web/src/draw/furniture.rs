use super::pen::{Color, Pen, Scatter};
use sqft_engine::{Item, Kind, geometry::pt};
use std::fmt::Write as _;

pub const TONES: u8 = 6;

pub(super) const FABRICS: [(u32, u32, u32); 6] = [
    (0x9FB3A4, 0xE3C27A, 0xF0E8DA),
    (0x8AA2B9, 0xD99A7C, 0xEFE7DA),
    (0xDDD1BC, 0x8FA79A, 0xC9826B),
    (0xCB8F76, 0xF0E3CF, 0x7F97A6),
    (0x79848C, 0xD9B45F, 0xE6E0D6),
    (0xD7B466, 0xF2EBDD, 0x7E9A92),
];
pub(super) const BEDDING: [(u32, u32, u32); 6] = [
    (0xAFC1CF, 0xD9A58C, 0xEDE6DA),
    (0xB5C6B3, 0xE2C48A, 0xF1EBDF),
    (0xE0BFB2, 0x9FB1A5, 0xF3ECE2),
    (0xE3CB92, 0x8AA2B9, 0xF3ECE2),
    (0x7D8E9C, 0xD9B98A, 0xDDE3E6),
    (0xEFEAE0, 0xA9BBAF, 0xDCC3A6),
];
pub(super) const WOODS: [u32; 6] = [0xDDBC8C, 0xA97F5A, 0xEBD9B9, 0xF1EEE6, 0x6B564A, 0x93A898];
/// Index into `WOODS` for each bedding.
pub(super) const BED_FRAMES: [usize; 6] = [1, 0, 0, 1, 4, 2];
pub(super) const RUGS: [(u32, u32, u32); 6] = [
    (0xC7826A, 0xF1E4CF, 0x5F7C8A),
    (0x5E7B95, 0xEBE3D3, 0xD5A070),
    (0xE4D5B7, 0xA88C62, 0xC9B38B),
    (0x8AA08B, 0xEFE8D8, 0xD9B56E),
    (0xD9AFA6, 0xF6EDE3, 0x9A6A66),
    (0x79808A, 0xE9E4DA, 0xC98F73),
];
pub(super) const POTS: [u32; 6] = [0xCE8B69, 0xEFEAE0, 0x7E95A3, 0xD9B56E, 0x6C7479, 0xB7C2B4];
pub(super) const LEAVES: [u32; 6] = [0x6F9A6B, 0x5F8F72, 0x86A66A, 0x6F9A6B, 0x79A07F, 0x5C8A62];
pub(super) const SHADES: [u32; 6] = [0xF7EBCF, 0xE9D3B0, 0xF3F0E9, 0xDDB9A4, 0xBFCFC4, 0xD8C07F];

pub(super) const LINEN: Color = Color(0xFBF8F1);
pub(super) const STEEL: Color = Color(0xB9C1C5);
pub(super) const INK: Color = Color(0x333C42);

const fn family(kind: Kind) -> &'static [u8] {
    match kind {
        Kind::Sofa | Kind::Sectional => &[0, 1, 2, 4],
        Kind::Armchair => &[3, 5, 1, 0],
        Kind::Bed => &[0, 1, 2, 3],
        Kind::OfficeChair => &[4, 1, 0],
        Kind::DiningChair | Kind::Bench => &[2, 0, 1],
        Kind::Rug | Kind::Plant | Kind::Lamp => &[0, 1, 2, 3, 4, 5],
        _ => &[0, 0, 1, 2],
    }
}

/// The colour a piece gets until its owner picks one; the same for the same piece every time.
pub fn default_tone(kind: Kind, piece: u32) -> u8 {
    Scatter::new(piece * 31 + kind as u32 + 7).pick(family(kind))
}

/// Colours that go together, as one tone for each group of pieces.
pub struct Theme {
    pub name: &'static str,
    sofa: u8,
    chairs: u8,
    bed: u8,
    wood: u8,
    rug: u8,
    pots: u8,
    lamps: u8,
}

impl Theme {
    pub const ALL: [Self; 5] = [
        Self { name: "Sage", sofa: 0, chairs: 5, bed: 1, wood: 0, rug: 3, pots: 1, lamps: 0 },
        Self { name: "Coast", sofa: 1, chairs: 2, bed: 0, wood: 2, rug: 1, pots: 2, lamps: 2 },
        Self { name: "Clay", sofa: 3, chairs: 2, bed: 2, wood: 1, rug: 0, pots: 0, lamps: 3 },
        Self { name: "Sand", sofa: 2, chairs: 0, bed: 5, wood: 0, rug: 2, pots: 5, lamps: 1 },
        Self { name: "Slate", sofa: 4, chairs: 1, bed: 4, wood: 4, rug: 5, pots: 4, lamps: 4 },
    ];

    pub const fn tone(&self, kind: Kind) -> u8 {
        match kind {
            Kind::Sofa | Kind::Sectional => self.sofa,
            Kind::Armchair | Kind::OfficeChair | Kind::DiningChair | Kind::Bench => self.chairs,
            Kind::Bed => self.bed,
            Kind::Rug => self.rug,
            Kind::Plant => self.pots,
            Kind::Lamp => self.lamps,
            _ => self.wood,
        }
    }
}

pub fn swatch(kind: Kind, tone: u8) -> String {
    let t = (tone % TONES) as usize;
    Color(match kind {
        Kind::Sofa
        | Kind::Sectional
        | Kind::Armchair
        | Kind::OfficeChair
        | Kind::DiningChair
        | Kind::Bench => FABRICS[t].0,
        Kind::Bed => BEDDING[t].0,
        Kind::Rug => RUGS[t].0,
        Kind::Plant => POTS[t],
        Kind::Lamp => SHADES[t],
        Kind::Other => 0xCFA878,
        _ => WOODS[t],
    })
    .hex()
}

pub(super) struct Fabric {
    pub main: Color,
    pub accent: Color,
    pub second: Color,
}

pub(super) const fn fabric(set: &[(u32, u32, u32); 6], tone: usize) -> Fabric {
    let (main, accent, second) = set[tone];
    Fabric { main: Color(main), accent: Color(accent), second: Color(second) }
}

/// Top-down illustration as SVG markup in centimetres, centred on the origin with its back up.
pub fn furniture(item: &Item, tone: u8) -> String {
    let (w, d) = (item.width, item.depth);
    let t = (tone % TONES) as usize;
    let wood = Color(WOODS[t]);
    let cloth = fabric(&FABRICS, t);
    let mut p =
        Pen(r#"<g stroke-width="0.9" stroke-linejoin="round" stroke-linecap="round">"#.into());
    shadow(&mut p, item);
    match item.kind {
        Kind::Bed => bed(&mut p, w, d, &fabric(&BEDDING, t), Color(WOODS[BED_FRAMES[t]])),
        Kind::Nightstand => {
            cabinet(&mut p, w, d, wood, 1);
            let r = (w.min(d) * 0.27).min(13.0);
            glow(&mut p, -w * 0.18, -d * 0.1, r * 2.1);
            lampshade(&mut p, -w * 0.18, -d * 0.1, r, Color(SHADES[0]));
            p.at(w * 0.27, -d * 0.02, 12.0, |p| book(p, 9.0, 13.0, Color(0x8AA2B9)));
        }
        Kind::Dresser => {
            cabinet(&mut p, w, d, wood, (w / 62.0).round().max(1.0) as u32);
            let y = -d * 0.12;
            p.rect(Color(0xC9A36E), -w * 0.26, y, 26.0, 15.0, 7.0);
            p.circle(LINEN, -w * 0.26 - 6.0, y, 3.6);
            p.circle(Color(0xD99A7C), -w * 0.26 + 4.5, y - 1.0, 2.8);
            sprig(&mut p, w * 0.32, y, 11.0, Color(0xEFEAE0), Color(LEAVES[0]));
            if w > 120.0 {
                p.at(w * 0.06, y, -6.0, |p| {
                    book(p, 24.0, 16.0, Color(0xCB8F76));
                    p.at(1.0, -0.5, 9.0, |p| book(p, 19.0, 13.0, LINEN));
                });
            }
        }
        Kind::Wardrobe => wardrobe(&mut p, w, d, wood),
        Kind::Sofa => sofa(&mut p, w, d, &cloth, (w / 66.0).round().clamp(1.0, 5.0) as u32),
        Kind::Armchair => armchair(&mut p, w, d, &cloth),
        Kind::Sectional => sectional(&mut p, item, &cloth),
        Kind::CoffeeTable => {
            table_top(&mut p, w, d, 8.0, wood);
            p.at(-w * 0.2, d * 0.02, -9.0, |p| {
                book(p, 28.0, 20.0, Color(0x7E95A3));
                p.at(-1.0, -1.0, 14.0, |p| book(p, 21.0, 15.0, Color(0xE3C27A)));
            });
            mug(&mut p, w * 0.13, d * 0.18);
            sprig(&mut p, w * 0.27, -d * 0.12, 9.0, Color(0xEFEAE0), Color(LEAVES[2]));
        }
        Kind::SideTable => {
            let r = if is_round(item) { w / 2.0 } else { 5.0 };
            table_top(&mut p, w, d, r, wood);
            p.at(-w * 0.1, -d * 0.08, 18.0, |p| book(p, w * 0.42, w * 0.3, Color(0xCB8F76)));
            mug(&mut p, w * 0.18, d * 0.2);
        }
        Kind::TvStand => {
            cabinet(&mut p, w, d, wood, (w / 50.0).round().max(1.0) as u32);
            let tv = (w * 0.78).min(150.0);
            let y = -d * 0.2;
            p.rect(STEEL.dark(0.35), 0.0, y + 3.0, tv * 0.32, 9.0, 3.0);
            p.rect(INK, 0.0, y, tv, 5.5, 1.6);
            p.line(
                Color(0x9FC4DA),
                0.9,
                1.3,
                &format!("M{:.1} {:.1}h{:.1}", -tv / 2.0 + 3.0, y + 1.7, tv - 6.0),
            );
            if w - tv > 24.0 {
                let side = w / 2.0 - (w - tv) / 4.0;
                sprig(&mut p, side, -d * 0.05, 7.5, Color(0xCE8B69), Color(LEAVES[1]));
            }
            p.at(-w * 0.27, d * 0.16, -4.0, |p| p.rect(INK.light(0.25), 0.0, 0.0, 12.0, 3.4, 1.4));
        }
        Kind::Bookshelf => bookshelf(&mut p, w, d, wood, item.id),
        Kind::Desk => desk(&mut p, w, d, wood),
        Kind::OfficeChair => office_chair(&mut p, w.min(d), &cloth),
        Kind::DiningTable => dining_table(&mut p, w, d, wood),
        Kind::DiningChair => dining_chair(&mut p, w, d, &cloth),
        Kind::Bench => {
            table_top(&mut p, w, d, 4.0, Color(WOODS[1]));
            let (iw, id) = (w - 9.0, d - 7.0);
            cushion(&mut p, 0.0, 0.0, iw, id, 6.0, cloth.main);
            let n = (iw / 24.0).round().max(2.0) as u32;
            for i in 1..n {
                let x = -iw / 2.0 + iw * i as f32 / n as f32;
                p.line(
                    cloth.main.dark(0.35),
                    0.5,
                    0.8,
                    &format!("M{x:.1} {:.1}v{:.1}", -id / 2.0 + 3.0, id - 6.0),
                );
                p.circle(cloth.main.dark(0.2), x, 0.0, 1.1);
            }
        }
        Kind::Plant => plant(&mut p, w.min(d) / 2.0, t),
        Kind::Lamp => {
            let r = w.min(d) / 2.0;
            glow(&mut p, 0.0, 0.0, r * 1.9);
            lampshade(&mut p, 0.0, 0.0, r, Color(SHADES[t]));
        }
        Kind::Rug => rug(&mut p, w, d, t),
        Kind::Other => carton(&mut p, w, d),
    }
    p.raw("</g>");
    p.0
}

/// Spread in centimetres and opacity of each layer.
const SHADOW: [(f32, f32); 8] = [
    (0.8, 0.07),
    (1.8, 0.055),
    (3.0, 0.042),
    (4.4, 0.031),
    (6.0, 0.022),
    (7.8, 0.015),
    (9.8, 0.01),
    (12.0, 0.006),
];

/// Even on all sides, so it holds up when the piece turns.
fn shadow(p: &mut Pen, item: &Item) {
    let spread: &[(f32, f32)] = match item.kind {
        Kind::Rug => &[(1.0, 0.04), (2.2, 0.04)],
        _ if is_round(item) => return round_shadow(p, item.width / 2.0),
        _ => &SHADOW,
    };
    for (s, opacity) in spread {
        for r in item.footprint(pt(0.0, 0.0), 0, false) {
            let (c, r) = (r.center(), r.grown(*s));
            p.flat(Color(0x1E2A33), *opacity, (c.x, c.y + 1.0), (r.width(), r.height()), 5.0 + s);
        }
    }
}

pub(super) fn is_round(item: &Item) -> bool {
    match item.kind {
        Kind::Plant | Kind::Lamp | Kind::OfficeChair => true,
        Kind::SideTable | Kind::DiningTable => (item.width - item.depth).abs() < 8.0,
        _ => false,
    }
}

fn round_shadow(p: &mut Pen, r: f32) {
    for (s, opacity) in SHADOW {
        let side = (r - 2.0 + s) * 2.0;
        p.flat(Color(0x1E2A33), opacity, (0.0, 1.0), (side, side), side);
    }
}

fn glow(p: &mut Pen, x: f32, y: f32, r: f32) {
    p.raw(&format!(
        r#"<circle cx="{x:.1}" cy="{y:.1}" r="{r:.1}" fill="url(#glow)" stroke="none"/>"#
    ));
}

fn lampshade(p: &mut Pen, x: f32, y: f32, r: f32, shade: Color) {
    p.circle(shade, x, y, r);
    let mut pleats = String::new();
    for i in 0..16 {
        let (s, c) = (i as f32 * std::f32::consts::TAU / 16.0).sin_cos();
        let _ = write!(
            pleats,
            "M{:.1} {:.1}L{:.1} {:.1}",
            x + c * r * 0.52,
            y + s * r * 0.52,
            x + c * r * 0.93,
            y + s * r * 0.93
        );
    }
    p.line(shade.dark(0.4), 0.3, 0.6, &pleats);
    p.circle(Color(0xFFF9E4), x, y, r * 0.46);
    p.circle(STEEL, x, y, r * 0.12);
}

fn book(p: &mut Pen, w: f32, h: f32, cover: Color) {
    p.rect(cover, 0.0, 0.0, w, h, 0.8);
    let x = -w / 2.0 + w * 0.1;
    p.line(cover.dark(0.4), 0.5, 0.6, &format!("M{x:.1} {:.1}V{:.1}", -h / 2.0, h / 2.0));
    p.flat(cover.light(0.5), 0.75, (w * 0.06, -h * 0.14), (w * 0.5, h * 0.16), 0.5);
}

fn mug(p: &mut Pen, x: f32, y: f32) {
    p.line(LINEN.dark(0.25), 1.0, 1.8, &format!("M{:.1} {:.1}q4.4 -.4 3.2 3.4", x + 3.4, y - 1.6));
    p.circle(LINEN, x, y, 4.2);
    p.circle(Color(0x8A6248), x, y, 2.9);
}

fn leaf(length: f32, half: f32) -> String {
    format!(
        "M0 0C{:.1} {:.1} {:.1} {:.1} 0 {length:.1}C{:.1} {:.1} {:.1} {:.1} 0 0Z",
        half * 1.3,
        length * 0.25,
        half * 1.1,
        length * 0.75,
        -half * 1.1,
        length * 0.75,
        -half * 1.3,
        length * 0.25
    )
}

fn sprig(p: &mut Pen, x: f32, y: f32, r: f32, pot: Color, green: Color) {
    p.circle(pot, x, y, r * 0.5);
    for i in 0..8 {
        let long = r * if i % 2 == 0 { 1.0 } else { 0.72 };
        let shade = if i % 2 == 0 { green } else { green.light(0.22) };
        p.at(x, y, i as f32 * 45.0 + 10.0, |p| p.shape(shade, &leaf(long, r * 0.24)));
    }
}

fn grain(p: &mut Pen, w: f32, d: f32, wood: Color) {
    let (long, short, turn) = if w >= d { (w, d, 0.0) } else { (d, w, 90.0) };
    let mut s = Scatter::new((w * 7.0 + d * 13.0) as u32);
    let mut strokes = String::new();
    let mut y = -short / 2.0 + 3.5;
    while y < short / 2.0 - 3.0 {
        let mut x = -long / 2.0 + s.between(3.0, 16.0);
        while x < long / 2.0 - 12.0 {
            let run = s.between(14.0, 46.0).min(long / 2.0 - 3.0 - x);
            let lift = s.between(-0.9, 0.9);
            let _ = write!(strokes, "M{x:.1} {y:.1}q{:.1} {lift:.1} {run:.1} 0", run / 2.0);
            x += run + s.between(5.0, 26.0);
        }
        y += s.between(3.4, 5.6);
    }
    p.at(0.0, 0.0, turn, |p| p.line(wood.dark(0.5), 0.26, 0.6, &strokes));
}

fn table_top(p: &mut Pen, w: f32, d: f32, r: f32, wood: Color) {
    p.rect(wood, 0.0, 0.0, w, d, r);
    let inset = if r > 12.0 { 0.68 } else { 1.0 };
    grain(p, w * inset - 2.0, d * inset - 2.0, wood);
    p.raw(&format!(
        r##"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="{:.1}" fill="none" stroke="#fff" stroke-opacity=".4"/>"##,
        -w / 2.0 + 1.6,
        -d / 2.0 + 1.6,
        w - 3.2,
        d - 3.2,
        (r - 1.6).max(0.5)
    ));
}

/// A top with drawer fronts and handles along its front edge.
fn cabinet(p: &mut Pen, w: f32, d: f32, wood: Color, fronts: u32) {
    let lip = 5.0;
    let front = wood.dark(0.16);
    let each = w / fronts as f32;
    for i in 0..fronts {
        let x = -w / 2.0 + each * (i as f32 + 0.5);
        p.rect(front, x, d / 2.0 - lip / 2.0, each - 0.6, lip, 1.0);
        p.rect(Color(0xE7CF98), x, d / 2.0 - lip * 0.42, (each * 0.24).min(13.0), 1.5, 0.7);
    }
    p.at(0.0, -lip / 2.0, 0.0, |p| table_top(p, w, d - lip, 1.8, wood));
}

/// Pinched corners and a soft middle.
fn pillow(p: &mut Pen, w: f32, h: f32, c: Color) {
    let (x, y) = (w / 2.0, h / 2.0);
    let (a, b) = (h * 0.075, w * 0.035);
    p.shape(
        c,
        &format!(
            "M{:.1} {:.1}Q0 {:.1} {x:.1} {:.1}Q{:.1} 0 {x:.1} {y:.1}Q0 {:.1} {:.1} {y:.1}Q{:.1} 0 {:.1} {:.1}Z",
            -x, -y, -y + a, -y, x - b, y - a, -x, -x + b, -x, -y
        ),
    );
    p.flat(c.light(0.6), 0.22, (0.0, -h * 0.03), (w * 0.74, h * 0.66), h * 0.3);
    p.flat(c.light(0.6), 0.2, (0.0, -h * 0.04), (w * 0.54, h * 0.42), h * 0.2);
    let creases = format!(
        "M{:.1} {:.1}l{:.1} {:.1}M{:.1} {:.1}l{:.1} {:.1}M{:.1} {:.1}l{:.1} {:.1}M{:.1} {:.1}l{:.1} {:.1}",
        -x + 2.0,
        -y + 2.0,
        w * 0.09,
        h * 0.12,
        x - 2.0,
        -y + 2.0,
        -w * 0.09,
        h * 0.12,
        -x + 2.0,
        y - 2.0,
        w * 0.09,
        -h * 0.12,
        x - 2.0,
        y - 2.0,
        -w * 0.09,
        -h * 0.12
    );
    p.line(c.dark(0.4), 0.45, 0.7, &creases);
}

/// Rounded and piped, with a lighter crown.
fn cushion(p: &mut Pen, x: f32, y: f32, w: f32, h: f32, r: f32, c: Color) {
    p.rect(c, x, y, w, h, r);
    p.flat(c.light(0.55), 0.3, (x, y - 0.6), (w - 8.0, h - 8.0), (r - 2.0).max(2.0));
    let (w, h) = ((w - 3.6).max(1.0), (h - 3.6).max(1.0));
    p.raw(&format!(
        r#"<rect x="{:.1}" y="{:.1}" width="{w:.1}" height="{h:.1}" rx="{:.1}" fill="none" stroke="{}" stroke-opacity=".34" stroke-width=".6"/>"#,
        x - w / 2.0,
        y - h / 2.0,
        (r - 1.6).max(1.0),
        c.dark(0.5).hex()
    ));
}

fn bed(p: &mut Pen, w: f32, d: f32, c: &Fabric, wood: Color) {
    let (x, y) = (w / 2.0, d / 2.0);
    p.rect(wood, 0.0, 0.0, w, d, 3.0);
    p.rect(LINEN, 0.0, 3.0, w - 4.0, d - 8.0, 7.0);
    p.rect(wood, 0.0, -y + 4.0, w, 8.0, 2.5);
    p.line(wood.light(0.6), 0.6, 0.8, &format!("M{:.1} {:.1}H{:.1}", -x + 4.0, -y + 2.6, x - 4.0));

    let two = w > 118.0;
    let each = if two { (w - 16.0) / 2.0 } else { w - 18.0 };
    let deep = (each * 0.56).clamp(32.0, 42.0);
    let row = -y + 11.0 + deep / 2.0;
    let sides: &[f32] = if two { &[-1.0, 1.0] } else { &[0.0] };
    for s in sides {
        p.at(s * (each / 2.0 + 2.0), row, s * -1.5, |p| pillow(p, each, deep, LINEN));
    }
    for s in sides {
        let small = (each * 0.68).min(52.0);
        p.at(s * (each / 2.0 + 1.0), row + deep * 0.36, s * 2.0, |p| {
            pillow(p, small, small * 0.56, c.second);
        });
    }
    if two {
        p.at(0.0, row + deep * 0.58, 0.0, |p| pillow(p, 36.0, 20.0, c.accent));
    }

    let top = row + deep * 0.86;
    let foot = y - 2.0;
    p.shape(
        c.main,
        &format!(
            "M{:.1} {top:.1}Q{:.1} {:.1} 0 {:.1}T{:.1} {top:.1}V{:.1}Q{:.1} {foot:.1} {:.1} {foot:.1}H{:.1}Q{:.1} {foot:.1} {:.1} {:.1}Z",
            -x + 0.6, -x / 2.0, top + 2.0, top + 0.6, x - 0.6, foot - 8.0,
            x - 0.6, x - 8.0, -x + 8.0, -x + 0.6, -x + 0.6, foot - 8.0
        ),
    );
    let folds = format!(
        "M{:.1} {:.1}q5 {:.1} -1 {:.1}M{:.1} {:.1}q-6 {:.1} 1 {:.1}M{:.1} {:.1}q4 {:.1} 0 {:.1}M{:.1} {:.1}q{:.1} 7 {:.1} 2",
        -w * 0.27,
        top + 22.0,
        (foot - top) * 0.2,
        (foot - top) * 0.34,
        w * 0.24,
        top + 26.0,
        (foot - top) * 0.22,
        (foot - top) * 0.4,
        w * 0.03,
        top + 34.0,
        (foot - top) * 0.12,
        (foot - top) * 0.22,
        -w * 0.42,
        top + 40.0,
        w * 0.08,
        w * 0.17
    );
    p.line(c.main.dark(0.45), 0.35, 1.0, &folds);

    p.shape(
        c.main.light(0.5),
        &format!(
            "M{:.1} {top:.1}Q{:.1} {:.1} 0 {:.1}T{:.1} {top:.1}V{:.1}Q{:.1} {:.1} 0 {:.1}T{:.1} {:.1}Z",
            -x + 0.6, -x / 2.0, top + 2.0, top + 0.6, x - 0.6, top + 15.0,
            x / 2.0, top + 18.0, top + 15.6, -x + 0.6, top + 15.0
        ),
    );
    p.line(
        c.main.dark(0.4),
        0.4,
        0.6,
        &format!("M{:.1} {:.1}H{:.1}", -x + 3.0, top + 12.0, x - 3.0),
    );

    let (from, to) = (foot - (d * 0.2).min(38.0), foot - 7.0);
    let throw = c.accent;
    p.shape(
        throw,
        &format!(
            "M{:.1} {from:.1}Q{:.1} {:.1} {:.1} {:.1}V{:.1}Q{:.1} {:.1} {:.1} {to:.1}Z",
            -x - 0.6,
            0.0,
            from + 5.0,
            x + 0.6,
            from - 2.0,
            to - 3.0,
            0.0,
            to + 4.0,
            -x - 0.6
        ),
    );
    let stripes: String = [0.2, 0.3, 0.7, 0.8]
        .map(|k| {
            let at = from + (to - from) * k;
            format!("M{:.1} {at:.1}Q0 {:.1} {:.1} {:.1}", -x, at + 4.6, x, at - 2.4)
        })
        .concat();
    p.line(LINEN, 0.8, 1.2, &stripes);
}

fn sofa(p: &mut Pen, w: f32, d: f32, c: &Fabric, seats: u32) {
    let (x, y) = (w / 2.0, d / 2.0);
    let arm = (w * 0.1).clamp(12.0, 19.0);
    let back = (d * 0.27).clamp(16.0, 27.0);
    let frame = c.main.dark(0.17);
    p.rect(frame, 0.0, 0.0, w, d - 2.0, 9.0);
    p.rect(c.main.dark(0.06), 0.0, -y + 5.5, w - 3.0, 9.0, 4.5);
    let inner = w - 2.0 * arm - 3.0;
    let each = inner / seats as f32;
    for i in 0..seats {
        let cx = -inner / 2.0 + each * (i as f32 + 0.5);
        let front = y - 1.5;
        let start = -y + back - 2.0;
        cushion(p, cx, f32::midpoint(start, front), each - 0.8, front - start, 7.0, c.main);
        cushion(
            p,
            cx,
            -y + 8.0 + (back - 6.0) / 2.0,
            each - 1.6,
            back - 3.0,
            8.0,
            c.main.light(0.1),
        );
    }
    for s in [-1.0, 1.0] {
        cushion(p, s * (x - arm / 2.0 - 0.6), 0.5, arm, d - 5.0, 7.5, c.main.dark(0.05));
    }
    let py = -y + back + 5.0;
    p.at(-inner / 2.0 + 17.0, py, 16.0, |p| pillow(p, 35.0, 25.0, c.accent));
    p.at(inner / 2.0 - 16.0, py, -13.0, |p| pillow(p, 33.0, 24.0, c.second));
    if seats > 2 {
        p.at(inner / 2.0 - 38.0, py + 3.0, -4.0, |p| pillow(p, 25.0, 18.0, c.accent.light(0.35)));
    }
}

fn armchair(p: &mut Pen, w: f32, d: f32, c: &Fabric) {
    let (x, y) = (w / 2.0, d / 2.0);
    let arm = (w * 0.18).clamp(10.0, 17.0);
    let back = (d * 0.28).clamp(16.0, 26.0);
    p.shape(
        c.main.dark(0.16),
        &format!(
            "M{:.1} {:.1}Q{:.1} {:.1} 0 {:.1}T{:.1} {:.1}V{:.1}q0 6 -6 6H{:.1}q-6 0 -6 -6Z",
            -x,
            -y + 14.0,
            -x,
            -y,
            -y,
            x,
            -y + 14.0,
            y - 8.0,
            -x + 6.0
        ),
    );
    let start = -y + back - 4.0;
    cushion(p, 0.0, f32::midpoint(start, y), w - 2.0 * arm - 1.0, y - start - 1.0, 9.0, c.main);
    p.shape(
        c.main.light(0.08),
        &format!(
            "M{:.1} {:.1}Q{:.1} {:.1} 0 {:.1}Q{:.1} {:.1} {:.1} {:.1}Q{:.1} {:.1} 0 {:.1}Q{:.1} {:.1} {:.1} {:.1}Z",
            -x + 5.0, -y + 14.0, -x + 7.0, -y + 3.5, -y + 3.5,
            x - 7.0, -y + 3.5, x - 5.0, -y + 14.0,
            x - 9.0, -y + back + 1.0, -y + back + 1.0,
            -x + 9.0, -y + back + 1.0, -x + 5.0, -y + 14.0
        ),
    );
    for s in [-1.0, 1.0] {
        let long = d - 17.0;
        cushion(
            p,
            s * (x - arm / 2.0 - 0.8),
            y - long / 2.0 - 2.5,
            arm,
            long,
            7.0,
            c.main.dark(0.05),
        );
    }
    p.at(2.0, start + 9.0, -7.0, |p| pillow(p, (w * 0.42).min(38.0), 21.0, c.accent));
}

fn sectional(p: &mut Pen, item: &Item, c: &Fabric) {
    let (w, d) = (item.width, item.depth);
    let parts: Vec<_> = item.footprint(pt(0.0, 0.0), 0, false).collect();
    let [seat, chaise] = parts[..] else { return sofa(p, w, d, c, 3) };
    let (x, y) = (w / 2.0, d / 2.0);
    let (long, deep) = (chaise.width(), seat.height());
    let (back, arm) = (25.0, 17.0);
    let mirror = if item.chaise_right { -1 } else { 1 };
    p.raw(&format!(r#"<g transform="scale({mirror} 1)">"#));
    p.shape(
        c.main.dark(0.17),
        &format!(
            "M{:.1} {:.1}H{:.1}q9 0 9 9V{:.1}q0 8 -8 8H{:.1}V{:.1}q0 8 -8 8H{:.1}q-8 0 -8 -8V{:.1}q0 -9 9 -9Z",
            -x + 9.0, -y, x - 9.0, -y + deep - 9.0, -x + long, y - 9.0, -x + 8.0, -y + 9.0
        ),
    );
    p.rect(c.main.dark(0.06), 0.0, -y + 5.5, w - 3.0, 9.0, 4.5);
    let start = -y + back - 2.0;
    let (cl, cr) = (-x + arm + 1.5, -x + long - 1.0);
    cushion(
        p,
        f32::midpoint(cl, cr),
        (start + y - 2.0) / 2.0,
        cr - cl,
        y - 2.0 - start,
        8.0,
        c.main,
    );
    let seam = -y + deep;
    p.line(c.main.dark(0.5), 0.3, 0.8, &format!("M{:.1} {seam:.1}H{:.1}", cl + 3.0, cr - 3.0));
    let (from, to) = (cr, x - arm - 1.5);
    let n = ((to - from) / 68.0).round().max(1.0) as u32;
    let each = (to - from) / n as f32;
    let front = -y + deep - 1.5;
    let by = -y + 8.0 + (back - 6.0) / 2.0;
    for i in 0..n {
        let cx = from + each * (i as f32 + 0.5);
        cushion(p, cx, f32::midpoint(start, front), each - 0.8, front - start, 7.0, c.main);
        cushion(p, cx, by, each - 1.6, back - 3.0, 8.0, c.main.light(0.1));
    }
    cushion(p, f32::midpoint(cl, cr), by, cr - cl - 1.0, back - 3.0, 8.0, c.main.light(0.1));
    let side = (d - 5.0).min(deep + 10.0);
    cushion(p, -x + arm / 2.0 + 0.6, -y + side / 2.0 + 3.0, arm, side, 7.5, c.main.dark(0.05));
    cushion(p, x - arm / 2.0 - 0.6, -y + deep / 2.0 + 0.5, arm, deep - 5.0, 7.5, c.main.dark(0.05));
    let py = -y + back + 6.0;
    p.at(cl + 19.0, py, 14.0, |p| pillow(p, 37.0, 26.0, c.accent));
    p.at(to - 17.0, py, -13.0, |p| pillow(p, 35.0, 25.0, c.second));
    p.at(to - 41.0, py + 3.0, -3.0, |p| pillow(p, 26.0, 18.0, c.accent.light(0.35)));
    let throw = y - 30.0;
    if throw > seam - 6.0 {
        let wide = cr - cl + 1.0;
        let mid = f32::midpoint(cl, cr);
        p.rect(c.second, mid, throw + 8.0, wide, 22.0, 2.0);
        let mut fine = String::new();
        for i in 0..4 {
            let y = throw + 1.5 + i as f32 * 4.3;
            let _ = write!(fine, "M{:.1} {y:.1}h{wide:.1}", mid - wide / 2.0);
        }
        p.line(c.accent, 0.8, 1.1, &fine);
    }
    p.raw("</g>");
}

fn wardrobe(p: &mut Pen, w: f32, d: f32, wood: Color) {
    let lip = 5.0;
    p.rect(wood.dark(0.12), 0.0, 0.0, w, d, 1.8);
    p.rect(wood.dark(0.45), 0.0, -lip / 2.0, w - 6.0, d - lip - 5.0, 1.0);
    let y = -lip / 2.0;
    p.line(STEEL, 1.0, 1.8, &format!("M{:.1} {y:.1}H{:.1}", -w / 2.0 + 4.0, w / 2.0 - 4.0));
    let clothes = [0xE3C27A, 0xEFE7DA, 0x8AA2B9, 0xCB8F76, 0x9FB3A4, 0xF6F1E7, 0x79848C, 0xD9AFA6];
    let mut s = Scatter::new(w as u32 + 5);
    let mut x = -w / 2.0 + 7.0;
    let long = d - lip - 13.0;
    while x < w / 2.0 - 7.0 {
        let c = Color(s.pick(&clothes));
        let (lean, h) = (s.between(-7.0, 7.0), long * s.between(0.8, 1.0));
        p.at(x, y, lean, |p| p.rect(c, 0.0, 0.0, 4.6, h, 2.3));
        x += s.between(5.6, 8.2);
    }
    let doors = (w / 50.0).round().max(1.0) as u32;
    let each = w / doors as f32;
    for i in 0..doors {
        let cx = -w / 2.0 + each * (i as f32 + 0.5);
        p.rect(wood, cx, d / 2.0 - lip / 2.0, each - 0.6, lip, 0.8);
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        p.circle(Color(0xE7CF98), cx + side * (each / 2.0 - 4.5), d / 2.0 - lip / 2.0, 1.2);
    }
}

fn bookshelf(p: &mut Pen, w: f32, d: f32, wood: Color, seed: u32) {
    p.rect(wood, 0.0, 0.0, w, d, 1.5);
    p.rect(wood.dark(0.38), 0.0, 0.8, w - 5.0, d - 4.5, 0.8);
    let covers =
        [0xCB8F76, 0xEFE7DA, 0x7E95A3, 0xE3C27A, 0x8AA08B, 0xF6F1E7, 0x5E7B95, 0xB56E5A, 0x9FB3A4];
    let mut s = Scatter::new(seed / 100 + w as u32);
    let bays = (w / 42.0).round().max(1.0) as u32;
    let bay = (w - 5.0) / bays as f32;
    let (back, room) = (-d / 2.0 + 3.4, d - 6.5);
    for b in 0..bays {
        let left = -w / 2.0 + 2.5 + bay * b as f32;
        if b > 0 {
            p.rect(wood, left, 0.8, 2.0, d - 4.5, 0.3);
        }
        let mut x = left + 2.0;
        let end = left + bay - 1.8;
        let ornament = b % 2 == 1 || bays == 1;
        let stop = if ornament { end - 13.0 } else { end };
        while x < stop - 2.4 {
            let thick = s.between(2.6, 5.2).min(stop - x);
            let h = room * s.between(0.66, 0.98);
            let c = Color(s.pick(&covers));
            p.rect(c, x + thick / 2.0, back + h / 2.0, thick - 0.3, h, 0.5);
            let (a, y) = (x + thick * 0.28, back + h * 0.24);
            p.line(c.light(0.7), 0.8, 0.6, &format!("M{a:.1} {y:.1}h{:.1}", thick * 0.44));
            x += thick;
        }
        if ornament {
            let r = (room * 0.42).min(6.2);
            sprig(p, end - 6.2, 0.6, r, Color(0xEFEAE0), Color(LEAVES[b as usize % 6]));
        }
    }
}

fn desk(p: &mut Pen, w: f32, d: f32, wood: Color) {
    table_top(p, w, d, 2.5, wood);
    let y = (d * 0.02).min(3.0);
    p.shape(INK.light(0.12), &format!("M-16 {:.1}H16L17 {:.1}H-17Z", y - 15.0, y - 10.5));
    p.line(Color(0x9FC4DA), 0.9, 1.4, &format!("M-14.6 {:.1}H14.6", y - 11.8));
    p.rect(Color(0xCDD3D6), 0.0, y, 34.0, 21.0, 2.0);
    let mut keys = String::new();
    for row in 0..4 {
        let _ = write!(keys, "M-14 {:.1}H14", y - 7.5 + row as f32 * 2.6);
    }
    p.line(INK, 0.75, 1.9, &keys);
    p.rect(Color(0xBEC5C9), 0.0, y + 6.4, 10.0, 5.2, 0.8);
    p.rect(LINEN, 24.0, y + 2.0, 5.0, 8.0, 2.5);
    if w > 88.0 {
        let (lx, ly) = (-w / 2.0 + 15.0, -d / 2.0 + 15.0);
        glow(p, lx, ly, 22.0);
        lampshade(p, lx, ly, 8.5, Color(SHADES[5]));
        mug(p, w / 2.0 - 13.0, d * 0.1);
    }
    if w > 125.0 {
        p.at(-w * 0.27, d * 0.14, -9.0, |p| {
            p.rect(LINEN, 0.0, 0.0, 17.0, 23.0, 0.8);
            p.line(INK, 0.35, 0.6, "M-5 -7H5M-5 -3.5H6M-5 0H3M-5 3.5H5.5");
        });
        p.at(-w * 0.27 + 13.0, d * 0.15, 14.0, |p| {
            p.rect(Color(0xCB8F76), 0.0, 0.0, 1.6, 14.0, 0.8);
        });
        sprig(p, w / 2.0 - 15.0, -d / 2.0 + 14.0, 9.0, Color(0xCE8B69), Color(LEAVES[1]));
    }
}

fn office_chair(p: &mut Pen, side: f32, c: &Fabric) {
    let r = side / 2.0;
    for i in 0..5 {
        p.at(0.0, r * 0.04, i as f32 * 72.0 + 36.0, |p| {
            p.rect(STEEL, 0.0, r * 0.46, 3.2, r * 0.86, 1.6);
            p.rect(INK, 0.0, r * 0.88, 5.6, 4.0, 2.0);
        });
    }
    for s in [-1.0, 1.0] {
        p.rect(INK.light(0.2), s * r * 0.82, r * 0.08, r * 0.2, r * 0.78, 3.0);
    }
    cushion(p, 0.0, r * 0.06, r * 1.42, r * 1.38, r * 0.42, c.main);
    p.shape(
        c.main.dark(0.14),
        &format!(
            "M{:.1} {:.1}Q0 {:.1} {:.1} {:.1}Q{:.1} {:.1} {:.1} {:.1}Q0 {:.1} {:.1} {:.1}Q{:.1} {:.1} {:.1} {:.1}Z",
            -r * 0.78, -r * 0.62, -r * 1.24, r * 0.78, -r * 0.62,
            r * 0.86, -r * 0.4, r * 0.66, -r * 0.38,
            -r * 0.82, -r * 0.66, -r * 0.38,
            -r * 0.86, -r * 0.4, -r * 0.78, -r * 0.62
        ),
    );
}

fn plate(p: &mut Pen, x: f32, y: f32) {
    p.line(
        STEEL.dark(0.3),
        0.9,
        1.0,
        &format!("M{:.1} {:.1}v10M{:.1} {:.1}v10", x - 14.0, y - 5.0, x + 14.0, y - 5.0),
    );
    p.circle(LINEN, x, y, 11.0);
    p.circle(LINEN.dark(0.05), x, y, 7.2);
}

fn dining_table(p: &mut Pen, w: f32, d: f32, wood: Color) {
    if (w - d).abs() < 8.0 {
        table_top(p, w, d, w.min(d) / 2.0, wood);
        for s in [-1.0, 1.0] {
            plate(p, 0.0, s * (d / 2.0 - 16.0));
        }
        return sprig(p, 0.0, 0.0, 9.0, Color(0x7E95A3), Color(LEAVES[2]));
    }
    table_top(p, w, d, 5.0, wood);
    let (long, short, turn) = if w > d { (w, d, 0.0) } else { (d, w, 90.0) };
    p.at(0.0, 0.0, turn, |p| {
        let runner = long * 0.86;
        p.rect(Color(0xE9E1D1), 0.0, 0.0, runner, short * 0.2, 1.0);
        let edge = runner / 2.0;
        p.line(
            Color(0xCB8F76),
            0.8,
            1.1,
            &format!(
                "M{0:.1} {1:.1}v{2:.1}M{3:.1} {1:.1}v{2:.1}",
                -edge + 4.0,
                -short * 0.1,
                short * 0.2,
                edge - 4.0
            ),
        );
        let n = ((long - 20.0) / 50.0).floor().max(1.0);
        for i in 0..n as u32 {
            let x = (i as f32 - (n - 1.0) / 2.0) * (long - 20.0) / n;
            for s in [-1.0, 1.0] {
                plate(p, x, s * (short / 2.0 - 14.5));
            }
        }
        p.circle(Color(0x7E95A3), 0.0, 0.0, 9.0);
        p.circle(Color(0x7E95A3).dark(0.25), 0.0, 0.0, 7.2);
        for (x, y, c) in [(-2.6, -1.6, 0xD98B4F), (2.6, -0.8, 0xE3B54F), (-0.4, 2.8, 0xB9553F)] {
            p.circle(Color(c), x, y, 3.0);
        }
    });
}

fn dining_chair(p: &mut Pen, w: f32, d: f32, c: &Fabric) {
    let (x, y) = (w / 2.0, d / 2.0);
    let wood = Color(WOODS[1]);
    p.shape(
        wood,
        &format!(
            "M{:.1} {:.1}H{:.1}L{:.1} {:.1}q0 3 -3 3H{:.1}q-3 0 -3 -3Z",
            -x + 3.0,
            -y + 4.0,
            x - 3.0,
            x - 0.4,
            y - 3.0,
            -x + 3.4
        ),
    );
    cushion(p, 0.0, 3.2, w - 7.0, d - 11.0, 7.0, c.main);
    p.shape(
        wood.dark(0.12),
        &format!(
            "M{:.1} {:.1}Q0 {:.1} {:.1} {:.1}Q{:.1} {:.1} {:.1} {:.1}Q0 {:.1} {:.1} {:.1}Q{:.1} {:.1} {:.1} {:.1}Z",
            -x + 0.6, -y + 4.0, -y - 1.6, x - 0.6, -y + 4.0,
            x, -y + 8.4, x - 3.0, -y + 8.4,
            -y + 3.6, -x + 3.0, -y + 8.4,
            -x, -y + 8.4, -x + 0.6, -y + 4.0
        ),
    );
}

fn plant(p: &mut Pen, r: f32, t: usize) {
    let (pot, green) = (Color(POTS[t]), Color(LEAVES[t]));
    let inner = r * 0.66;
    p.circle(pot, 0.0, 0.0, inner);
    p.circle(Color(0x6B5144), 0.0, 0.0, inner * 0.8);
    let mut s = Scatter::new(r as u32 * 3 + t as u32);
    let rings: &[(u32, f32, f32, f32)] = match t % 3 {
        0 => &[(7, 1.0, 0.19, 0.0), (6, 0.72, 0.16, 0.14), (4, 0.42, 0.13, 0.28)],
        1 => &[(12, 1.0, 0.075, 0.0), (9, 0.78, 0.075, 0.14), (6, 0.5, 0.07, 0.3)],
        _ => &[(5, 1.0, 0.29, 0.0), (4, 0.72, 0.24, 0.12), (3, 0.42, 0.18, 0.3)],
    };
    for &(n, long, half, paler) in rings {
        let turn = s.between(0.0, 60.0);
        for i in 0..n {
            let l = r * long * s.between(0.9, 1.0);
            let at = turn + i as f32 * 360.0 / n as f32 + s.between(-6.0, 6.0);
            let c = green.light(paler + s.between(-0.0, 0.08));
            p.at(0.0, 0.0, at, |p| {
                p.shape(c, &leaf(l, r * half));
                let mut veins = format!("M0 {:.1}V{:.1}", l * 0.12, l * 0.9);
                if half > 0.15 {
                    for k in [0.35, 0.52, 0.68] {
                        let (y, out) = (l * k, r * half * 0.55);
                        let _ = write!(
                            veins,
                            "M0 {y:.1}l{out:.1} {0:.1}M0 {y:.1}l{1:.1} {0:.1}",
                            l * 0.1,
                            -out
                        );
                    }
                }
                p.line(c.dark(0.4), 0.45, 0.6, &veins);
            });
        }
    }
}

fn rug(p: &mut Pen, w: f32, d: f32, t: usize) {
    let c = fabric(&RUGS, t);
    let across = w >= d;
    let (l, s) = if across { (w, d) } else { (d, w) };
    p.at(0.0, 0.0, if across { 0.0 } else { 90.0 }, |p| {
        let (x, y) = (l / 2.0, s / 2.0);
        let n = (s / 4.5) as u32;
        let mut fringe = String::new();
        for i in 0..=n {
            let at = -y + 1.5 + (s - 3.0) * i as f32 / n as f32;
            let _ = write!(fringe, "M{:.1} {at:.1}h6M{:.1} {at:.1}h6", -x, x - 6.0);
        }
        p.line(c.second.mix(LINEN, 0.6).dark(0.12), 1.0, 1.3, &fringe);
        p.rect(c.main, 0.0, 0.0, l - 10.0, s, 1.0);
        match t % 3 {
            0 => persian(p, l - 10.0, s, &c),
            1 => berber(p, l - 10.0, s, &c),
            _ => striped(p, l - 10.0, s, &c),
        }
    });
}

fn frame(p: &mut Pen, color: Color, l: f32, s: f32, inset: f32, width: f32) {
    let (w, h) = (l - 2.0 * inset, s - 2.0 * inset);
    p.line(
        color,
        0.9,
        width,
        &format!("M{:.1} {:.1}h{w:.1}v{h:.1}h{:.1}Z", -w / 2.0, -h / 2.0, -w),
    );
}

fn diamond(cx: f32, cy: f32, a: f32, b: f32) -> String {
    format!(
        "M{:.1} {cy:.1}L{cx:.1} {:.1}L{:.1} {cy:.1}L{cx:.1} {:.1}Z",
        cx - a,
        cy - b,
        cx + a,
        cy + b
    )
}

fn persian(p: &mut Pen, l: f32, s: f32, c: &Fabric) {
    let light = c.accent;
    p.flat(light, 1.0, (0.0, 0.0), (l - 10.0, s - 10.0), 0.0);
    p.flat(c.second, 1.0, (0.0, 0.0), (l - 14.0, s - 14.0), 0.0);
    let (bl, bs) = (l - 23.0, s - 23.0);
    let mut beads = String::new();
    for (len, off, flip) in [(bl, bs / 2.0, false), (bs, bl / 2.0, true)] {
        let n = (len / 11.0).round().max(1.0) as u32;
        for i in 0..=n {
            let at = -len / 2.0 + len * i as f32 / n as f32;
            for side in [-off, off] {
                let (x, y) = if flip { (side, at) } else { (at, side) };
                beads += &diamond(x, y, 3.0, 3.0);
            }
        }
    }
    p.raw(&format!(r#"<path d="{beads}" fill="{}" stroke="none"/>"#, light.hex()));
    p.flat(light, 1.0, (0.0, 0.0), (l - 32.0, s - 32.0), 0.0);
    p.flat(c.main, 1.0, (0.0, 0.0), (l - 35.0, s - 35.0), 0.0);
    let b = (s * 0.3).min(38.0);
    let a = (b * 1.35).min(l * 0.3);
    for (k, color) in [(1.0, light), (0.86, c.second), (0.6, light), (0.46, c.main), (0.2, light)] {
        p.raw(&format!(
            r#"<path d="{}" fill="{}" stroke="none"/>"#,
            diamond(0.0, 0.0, a * k, b * k),
            color.hex()
        ));
    }
    let (ix, iy) = (l / 2.0 - 17.5, s / 2.0 - 17.5);
    let k = (iy * 0.52).min(24.0);
    for (sx, sy) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        let (x, y) = (ix * sx, iy * sy);
        for (size, color) in [(k, light), (k * 0.8, c.second)] {
            p.raw(&format!(
                r#"<path d="M{x:.1} {y:.1}h{:.1}L{x:.1} {:.1}Z" fill="{}" stroke="none"/>"#,
                -sx * size * 1.3,
                y - sy * size,
                color.hex()
            ));
        }
        p.circle(light, x * 0.62, y * 0.42, 2.2);
    }
}

fn berber(p: &mut Pen, l: f32, s: f32, c: &Fabric) {
    let (nx, ny) = ((l / 32.0).round().max(2.0), (s / 32.0).round().max(2.0));
    let (a, b) = ((l - 14.0) / nx, (s - 14.0) / ny);
    let mut big = String::new();
    let mut small = String::new();
    for i in 0..nx as u32 {
        for j in 0..ny as u32 {
            let x = -(l - 14.0) / 2.0 + a * (i as f32 + 0.5);
            let y = -(s - 14.0) / 2.0 + b * (j as f32 + 0.5);
            big += &diamond(x, y, a / 2.0, b / 2.0);
            small += &diamond(x, y, a * 0.14, b * 0.14);
        }
    }
    p.line(c.accent, 0.95, 1.8, &big);
    p.raw(&format!(r#"<path d="{small}" fill="{}" stroke="none"/>"#, c.second.hex()));
    frame(p, c.accent, l, s, 4.0, 1.2);
}

fn striped(p: &mut Pen, l: f32, s: f32, c: &Fabric) {
    let half = l / 2.0;
    let mut x = 6.0;
    let mut i = 0;
    while x < half - 6.0 {
        let (thick, color) =
            [(7.0, c.accent), (2.0, c.second), (2.0, c.accent), (4.0, c.second)][i % 4];
        for side in [-1.0, 1.0] {
            p.flat(
                color,
                0.85,
                (side * (x + thick / 2.0), 0.0),
                (thick.min(half - 3.0 - x), s - 1.2),
                0.0,
            );
        }
        x += thick + [6.0, 3.0, 9.0, 12.0][i % 4];
        i += 1;
    }
}

fn carton(p: &mut Pen, w: f32, d: f32) {
    let card = Color(0xD3AC7C);
    p.rect(card, 0.0, 0.0, w, d, 1.2);
    p.flat(card.light(0.4), 0.35, (0.0, -d / 4.0), (w - 4.0, d / 2.0 - 3.0), 0.5);
    p.line(card.dark(0.45), 0.7, 0.9, &format!("M{:.1} 0H{:.1}", -w / 2.0, w / 2.0));
    p.flat(Color(0x3F93CB), 0.85, (0.0, 0.0), (w, 7.0), 0.0);
    let k = (d * 0.14).min(6.0);
    p.at(w / 2.0 - k * 2.0, d / 2.0 - k * 1.8, 0.0, |p| {
        p.line(card.dark(0.5), 0.7, 0.9, &format!("M-3 {k:.1}V{0:.1}M-5 {1:.1}L-3 {0:.1}L-1 {1:.1}M3 {k:.1}V{0:.1}M1 {1:.1}L3 {0:.1}L5 {1:.1}", -k, -k + 2.2));
    });
}

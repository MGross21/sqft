use std::fmt::Write as _;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Color(pub u32);

impl Color {
    pub(super) fn mix(self, o: Self, part: f32) -> Self {
        let channel = |shift: u32| {
            let (a, b) = ((self.0 >> shift & 255) as f32, (o.0 >> shift & 255) as f32);
            ((a + (b - a) * part).round() as u32) << shift
        };
        Self(channel(16) | channel(8) | channel(0))
    }

    pub(super) fn dark(self, part: f32) -> Self {
        self.mix(Self(0x2A2220), part)
    }

    pub(super) fn light(self, part: f32) -> Self {
        self.mix(Self(0xFFFFFF), part)
    }

    pub(super) fn hex(self) -> String {
        format!("#{:06x}", self.0)
    }
}

/// Repeatable scatter for grain, books and leaves.
pub(super) struct Scatter(u32);

impl Scatter {
    pub(super) const fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(2_654_435_761) | 1)
    }

    /// 0 to 1.
    pub(super) fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }

    pub(super) fn between(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next()
    }

    pub(super) fn pick<T: Copy>(&mut self, of: &[T]) -> T {
        of[(self.next() * of.len() as f32) as usize % of.len()]
    }
}

#[derive(Default)]
pub(super) struct Pen(pub String);

impl Pen {
    /// Filled and outlined in a darker shade of the same colour. Measured from the centre.
    pub(super) fn rect(&mut self, fill: Color, cx: f32, cy: f32, w: f32, h: f32, r: f32) {
        let (w, h) = (w.max(0.5), h.max(0.5));
        let r = r.min(w / 2.0).min(h / 2.0);
        let _ = write!(
            self.0,
            r#"<rect x="{:.1}" y="{:.1}" width="{w:.1}" height="{h:.1}" rx="{r:.1}" fill="{}" stroke="{}"/>"#,
            cx - w / 2.0,
            cy - h / 2.0,
            fill.hex(),
            fill.dark(0.42).hex()
        );
    }

    pub(super) fn flat(
        &mut self,
        fill: Color,
        opacity: f32,
        (cx, cy): (f32, f32),
        (w, h): (f32, f32),
        r: f32,
    ) {
        let (w, h) = (w.max(0.5), h.max(0.5));
        let _ = write!(
            self.0,
            r#"<rect x="{:.1}" y="{:.1}" width="{w:.1}" height="{h:.1}" rx="{:.1}" fill="{}" fill-opacity="{opacity}" stroke="none"/>"#,
            cx - w / 2.0,
            cy - h / 2.0,
            r.min(w / 2.0).min(h / 2.0),
            fill.hex()
        );
    }

    pub(super) fn circle(&mut self, fill: Color, cx: f32, cy: f32, r: f32) {
        let _ = write!(
            self.0,
            r#"<circle cx="{cx:.1}" cy="{cy:.1}" r="{r:.1}" fill="{}" stroke="{}"/>"#,
            fill.hex(),
            fill.dark(0.42).hex()
        );
    }

    pub(super) fn shape(&mut self, fill: Color, d: &str) {
        let _ = write!(
            self.0,
            r#"<path d="{d}" fill="{}" stroke="{}"/>"#,
            fill.hex(),
            fill.dark(0.42).hex()
        );
    }

    pub(super) fn line(&mut self, color: Color, opacity: f32, width: f32, d: &str) {
        let _ = write!(
            self.0,
            r#"<path d="{d}" fill="none" stroke="{}" stroke-opacity="{opacity}" stroke-width="{width}"/>"#,
            color.hex()
        );
    }

    pub(super) fn at(&mut self, x: f32, y: f32, degrees: f32, draw: impl FnOnce(&mut Self)) {
        let _ = write!(self.0, r#"<g transform="translate({x:.1} {y:.1}) rotate({degrees:.0})">"#);
        draw(self);
        self.0.push_str("</g>");
    }

    pub(super) fn raw(&mut self, markup: &str) {
        self.0.push_str(markup);
    }
}

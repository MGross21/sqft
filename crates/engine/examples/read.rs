use image::{GenericImageView as _, RgbImage};
use sqft_engine::read::PlanReader;
use sqft_engine::{OpeningKind, Plan, RoomKind};
use std::error::Error;
use std::fmt::Write as _;
use std::path::Path;
use std::time::Instant;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [out, pictures @ ..] = args.as_slice() else {
        return Err("usage: read OUT_DIR PICTURE...".into());
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let plan_model = match std::env::var("PLAN_MODEL") {
        Ok(path) => std::fs::read(path)?,
        Err(_) => std::fs::read(root.join("models/plan-reader.rten"))?,
    };
    let text = root.join("../../models");
    let reader = PlanReader::new(plan_model, std::fs::read(text.join("text-recognition.rten"))?)?;
    std::fs::create_dir_all(out)?;
    for path in pictures {
        let name = Path::new(path).file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let picture = flatten(&image::open(path)?);
        let start = Instant::now();
        let reading = reader.read(&picture);
        let ms = start.elapsed().as_millis();
        let target = Path::new(out).join(format!("{name}.svg"));
        match reading {
            Ok(r) => {
                let area = r.plan.area() / 1e4;
                println!(
                    "{name}: {ms} ms, {} rooms, {area:.0} m², {:?}",
                    r.plan.rooms.len(),
                    r.scale
                );
                let caption = format!("{name}  {area:.0} m²  {:?}", r.scale);
                std::fs::write(target, side_by_side(&picture, Some(&r.plan), &caption)?)?;
            }
            Err(e) => {
                println!("{name}: {ms} ms, {e}");
                std::fs::write(target, side_by_side(&picture, None, &format!("{name}  {e}"))?)?;
            }
        }
    }
    Ok(())
}

fn flatten(picture: &image::DynamicImage) -> RgbImage {
    RgbImage::from_fn(picture.width(), picture.height(), |x, y| {
        let [r, g, b, a] = picture.get_pixel(x, y).0;
        let on_white =
            |v: u8| ((u32::from(v) * u32::from(a) + 255 * (255 - u32::from(a))) / 255) as u8;
        image::Rgb([on_white(r), on_white(g), on_white(b)])
    })
}

fn side_by_side(
    picture: &RgbImage,
    plan: Option<&Plan>,
    caption: &str,
) -> Result<String, Box<dyn Error>> {
    const SIDE: f32 = 700.0;
    let mut jpeg = std::io::Cursor::new(Vec::new());
    let small = image::DynamicImage::from(picture.clone()).thumbnail(SIDE as u32, SIDE as u32);
    small.write_to(&mut jpeg, image::ImageFormat::Jpeg)?;
    let mut s = String::new();
    write!(
        s,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1440" height="740" font-family="DejaVu Sans" text-anchor="middle"><rect width="1440" height="740" fill="#ccc"/><text x="720" y="22" font-size="16">{caption}</text><image x="10" y="30" width="{}" height="{}" href="data:image/jpeg;base64,{}"/><rect x="730" y="30" width="700" height="700" fill="#fff"/>"##,
        small.width(),
        small.height(),
        base64(jpeg.get_ref())
    )?;
    if let Some(plan) = plan {
        draw(&mut s, plan)?;
    }
    s.push_str("</svg>");
    Ok(s)
}

fn draw(s: &mut String, plan: &Plan) -> std::fmt::Result {
    let bounds = plan.bounds().grown(30.0);
    let k = 700.0 / bounds.width().max(bounds.height());
    write!(
        s,
        r#"<g transform="translate(730 30) scale({k}) translate({} {})">"#,
        -bounds.min.x, -bounds.min.y
    )?;
    let font = 11.0 / k;
    for room in &plan.rooms {
        let points: Vec<String> = room.outline.iter().map(|p| format!("{},{}", p.x, p.y)).collect();
        write!(s, r#"<polygon points="{}" fill="{}"/>"#, points.join(" "), tint(room.kind))?;
    }
    for b in &plan.blocked {
        write!(
            s,
            r##"<rect x="{}" y="{}" width="{}" height="{}" fill="#8886" stroke="#555" stroke-width="2"/>"##,
            b.min.x,
            b.min.y,
            b.width(),
            b.height()
        )?;
    }
    for w in &plan.walls {
        write!(
            s,
            r##"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="#222" stroke-width="{}" stroke-linecap="square"/>"##,
            w.a.x, w.a.y, w.b.x, w.b.y, w.thickness
        )?;
    }
    for o in &plan.openings {
        let (color, width) = match o.kind {
            OpeningKind::Door => ("#fff", 14.0),
            OpeningKind::Sliding => ("#f4f", 12.0),
            OpeningKind::Window => ("#39f", 10.0),
            OpeningKind::Passage => ("#3b3", 6.0),
        };
        write!(
            s,
            r#"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="{color}" stroke-width="{width}"/>"#,
            o.a.x, o.a.y, o.b.x, o.b.y
        )?;
        if o.kind == OpeningKind::Door {
            let leaf = o.b - o.a;
            let tip = o.a + leaf.turned(if o.swings_right { 1 } else { 3 });
            write!(
                s,
                r##"<path d="M{} {}L{} {}A{r} {r} 0 0 {} {} {}" fill="#f002" stroke="#d00" stroke-width="3"/>"##,
                o.a.x,
                o.a.y,
                tip.x,
                tip.y,
                u8::from(!o.swings_right),
                o.b.x,
                o.b.y,
                r = leaf.length()
            )?;
        }
    }
    for room in &plan.rooms {
        let b = room.bounds();
        let c = b.center();
        write!(
            s,
            r#"<text x="{}" y="{}" font-size="{font}">{}</text><text x="{}" y="{}" font-size="{font}">{:.0}×{:.0}</text>"#,
            c.x,
            c.y,
            room.kind.label(),
            c.x,
            c.y + 1.2 * font,
            b.width(),
            b.height()
        )?;
    }
    s.push_str("</g>");
    Ok(())
}

const fn tint(kind: RoomKind) -> &'static str {
    match kind {
        RoomKind::Living => "#fde9c0",
        RoomKind::Bedroom => "#cfe3ff",
        RoomKind::Kitchen => "#ffd9c7",
        RoomKind::Dining => "#fff3a8",
        RoomKind::Bathroom => "#c4f0ee",
        RoomKind::Office => "#e2d4ff",
        RoomKind::Hall => "#ececec",
        RoomKind::Closet => "#e0d6c8",
        RoomKind::Balcony => "#d3efc8",
        RoomKind::Other => "#f7cfe6",
    }
}

fn base64(bytes: &[u8]) -> String {
    const SET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().fold(0u32, |n, &b| n << 8 | u32::from(b)) << (8 * (3 - chunk.len()));
        for i in 0..4 {
            let digit = SET[(n >> (18 - 6 * i)) as usize & 63] as char;
            out.push(if i <= chunk.len() { digit } else { '=' });
        }
    }
    out
}

//! cargo run --example catalogue > sheet.html
use sqft_engine::{Item, Kind};
use sqft_web::{data::sized, draw};

fn main() {
    println!(
        "<!doctype html><style>{}body{{margin:20px;background:#f0e6d5;font:13px sans-serif}}section{{display:flex;flex-wrap:wrap;gap:14px;margin-bottom:10px}}figure{{margin:0;text-align:center}}svg{{overflow:visible}}</style><svg width=0 height=0 style=position:absolute>{}</svg>",
        draw::STYLE,
        draw::DEFS
    );
    for kind in Kind::ALL {
        println!("<section>");
        for (i, (name, ..)) in kind.sizes().iter().enumerate() {
            figure(&sized(i as u32, kind, i), draw::default_tone(kind, i as u32), name);
        }
        for tone in 0..draw::TONES {
            figure(&Item::new(tone as u32, kind), tone, "");
        }
        if kind == Kind::Sectional {
            figure(&Item { chaise_right: true, ..Item::new(1, kind) }, 3, "Right");
        }
        println!("</section>");
    }
}

fn figure(item: &Item, tone: u8, name: &str) {
    let (w, d) = (item.width, item.depth);
    println!(
        r#"<figure><svg width="{w}" height="{d}" viewBox="{} {} {w} {d}">{}</svg><br>{} {name}</figure>"#,
        -w / 2.0,
        -d / 2.0,
        draw::furniture(item, tone),
        item.kind.label()
    );
}

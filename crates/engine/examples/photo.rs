use sqft_engine::photo::{PhotoMeasurer, focal_35mm, open};
use std::{env, error::Error, fs, time::Instant};

fn main() -> Result<(), Box<dyn Error>> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/");
    let measurer = PhotoMeasurer::new(
        fs::read(format!("{root}../../models/furniture.onnx"))?,
        fs::read(format!("{root}models/depth.onnx"))?,
    )?;
    println!("{:24} {:14} {:>5} {:>7} {:>7} {:>7}  cm", "photo", "kind", "sure", "w", "d", "h");
    for path in env::args().skip(1) {
        let file = fs::read(&path)?;
        let start = Instant::now();
        let name = path.rsplit('/').next().unwrap_or(&path);
        match open(&file).and_then(|image| measurer.measure(&image, focal_35mm(&file))) {
            Ok(found) => {
                for m in found {
                    println!(
                        "{name:24} {:14} {:4.0}% {:7.0} {:7.0} {:7.0}",
                        m.kind.label(),
                        m.confidence * 100.0,
                        m.width,
                        m.depth,
                        m.height
                    );
                }
            }
            Err(e) => println!("{name:24} {e}"),
        }
        println!("{:24} {:.1} s", "", start.elapsed().as_secs_f32());
    }
    Ok(())
}

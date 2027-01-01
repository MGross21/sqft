//! cargo run --release --example arrange -- <problem.json> <out.svg> [seconds] [threads]
use sqft_engine::plan::OpeningKind;
use sqft_engine::solve::{Problem, Solver, pick_varied};
use sqft_engine::{Kind, Layout, Point};
use std::error::Error;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().collect();
    let problem: Problem = serde_json::from_str(&std::fs::read_to_string(&args[1])?)?;
    let seconds: f32 = args.get(3).map_or(Ok(2.0), |s| s.parse())?;
    let threads = args.get(4).map_or(Ok(8), |s| s.parse())?;
    let runs: Vec<(u32, Vec<Layout>)> = std::thread::scope(|s| {
        let work = |seed| {
            let problem = &problem;
            s.spawn(move || {
                let mut solver = Solver::new(problem, seed);
                let (start, mut steps) = (Instant::now(), 0);
                while start.elapsed() < Duration::from_secs_f32(seconds) {
                    solver.run(1000);
                    steps += 1000;
                }
                (steps, solver.layouts())
            })
        };
        let handles: Vec<_> = (0..threads).map(work).collect();
        handles
            .into_iter()
            .map(|h| h.join().map_err(|_| "a solver panicked"))
            .collect::<Result<_, _>>()
    })?;
    let steps: u32 = runs.iter().map(|r| r.0).sum();
    let all: Vec<Layout> = runs.into_iter().flat_map(|r| r.1).collect();
    println!(
        "{:.0}k steps/s/thread, {} layouts",
        steps as f32 / seconds / threads as f32 / 1e3,
        all.len()
    );
    let picked = pick_varied(&problem, all, 6);
    for l in &picked {
        let s = &l.score;
        println!(
            "{:5.1} flow {:.2} comfort {:.2} balance {:.2} open {:.2} {:.0} sqft out {:?} {:?}",
            s.total,
            s.flow,
            s.comfort,
            s.balance,
            s.openness,
            s.open_area / 929.0,
            l.left_out,
            s.notes
        );
    }
    std::fs::write(&args[2], sheet(&problem, &picked))?;
    Ok(())
}

fn sheet(problem: &Problem, layouts: &[Layout]) -> String {
    let b = problem.plan.bounds().grown(20.0);
    let (w, h) = (b.width(), b.height() + 40.0);
    let mut svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {} {}' width='1500'><rect width='100%' height='100%' fill='white'/>",
        w * 3.0,
        h * 2.0
    );
    for (n, layout) in layouts.iter().enumerate() {
        let (x, y) = ((n % 3) as f32 * w - b.min.x, (n / 3) as f32 * h - b.min.y + 40.0);
        let _ = write!(
            svg,
            "<g transform='translate({x},{y})'><text x='{}' y='{}' font-size='26'>{:.0}</text>",
            b.min.x + 20.0,
            b.min.y - 10.0,
            layout.score.total
        );
        for room in &problem.plan.rooms {
            let points: Vec<_> = room.outline.iter().map(|p| format!("{},{}", p.x, p.y)).collect();
            let _ = write!(svg, "<polygon points='{}' fill='#f3efe8'/>", points.join(" "));
        }
        for wall in &problem.plan.walls {
            line(&mut svg, wall.a, wall.b, wall.thickness, "#333");
        }
        for o in &problem.plan.openings {
            let color = if o.kind == OpeningKind::Window { "#8cc8ee" } else { "#f3efe8" };
            line(&mut svg, o.a, o.b, 17.0, color);
        }
        for r in &problem.plan.blocked {
            let _ = write!(
                svg,
                "<rect x='{}' y='{}' width='{}' height='{}' fill='#bbb'/>",
                r.min.x,
                r.min.y,
                r.width(),
                r.height()
            );
        }
        let find = |id| problem.items.iter().find(|i| i.id == id);
        let mut order = layout.placements.clone();
        order.sort_by_key(|p| find(p.item).is_some_and(|i| i.kind != Kind::Rug));
        for p in order {
            let Some(item) = find(p.item) else { continue };
            let fill = if item.kind == Kind::Rug { "#e6d3c0" } else { "#a9c3b1" };
            for r in item.footprint(p.center, p.turn, p.tilted) {
                let _ = write!(
                    svg,
                    "<rect x='{}' y='{}' width='{}' height='{}' fill='{fill}' stroke='#456'/>",
                    r.min.x,
                    r.min.y,
                    r.width(),
                    r.height()
                );
            }
            let front = p.center + sqft_engine::geometry::pt(0.0, item.depth / 2.0).turned(p.turn);
            line(&mut svg, p.center, front, 2.0, "#456");
            let _ = write!(
                svg,
                "<text x='{}' y='{}' font-size='13' text-anchor='middle'>{}</text>",
                p.center.x, p.center.y, item.name
            );
        }
        svg.push_str("</g>");
    }
    svg + "</svg>"
}

fn line(svg: &mut String, a: Point, b: Point, width: f32, color: &str) {
    let _ = write!(
        svg,
        "<line x1='{}' y1='{}' x2='{}' y2='{}' stroke='{color}' stroke-width='{width}' stroke-linecap='butt'/>",
        a.x, a.y, b.x, b.y
    );
}

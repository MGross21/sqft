#![expect(clippy::unwrap_used, reason = "helpers fail the test they serve")]

use sqft_engine::geometry::pt;
use sqft_engine::solve::{Judge, Problem, Solver, evaluate, pick_varied};
use sqft_engine::{Item, Kind, Layout, Placement, Plan, RoomKind};

fn home(name: &str) -> Problem {
    let path = format!("{}/tests/homes/{name}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn solve(problem: &Problem, steps: u32) -> Solver {
    let mut solver = Solver::new(problem, 1);
    solver.run(steps);
    solver
}

fn assert_physical(problem: &Problem, layout: &Layout) {
    let judge = Judge::new(&problem.plan, &problem.items);
    let bodies: Vec<_> = layout
        .placements
        .iter()
        .map(|p| {
            let i = problem.items.iter().position(|i| i.id == p.item).unwrap();
            (i, judge.body(i, p.center, p.turn))
        })
        .collect();
    for (n, (i, a)) in bodies.iter().enumerate() {
        assert!(a.legal, "{} is in a wall", problem.items[*i].name);
        for (j, b) in &bodies[..n] {
            assert!(
                !judge.clashes(*i, a, *j, b),
                "{} overlaps {}",
                problem.items[*i].name,
                problem.items[*j].name
            );
        }
    }
    assert_eq!(layout.placements.len() + layout.left_out.len(), problem.items.len());
}

fn room_of(problem: &Problem, layout: &Layout, kind: Kind) -> Vec<RoomKind> {
    let of_kind = |p: &&Placement| problem.items.iter().any(|i| i.id == p.item && i.kind == kind);
    let room = |p: &Placement| problem.plan.rooms[problem.plan.room_at(p.center).unwrap()].kind;
    layout.placements.iter().filter(of_kind).map(room).collect()
}

fn furnishes(name: &str) {
    let problem = home(name);
    let solver = solve(&problem, 60_000);
    for layout in solver.layouts() {
        assert_physical(&problem, &layout);
    }
    let best = solver.best();
    assert!(best.left_out.is_empty(), "{:?}", best.left_out);
    assert!(best.score.total > 80.0 && best.score.flow > 0.8, "{:?}", best.score);
    if name != "studio" {
        assert!(room_of(&problem, &best, Kind::Bed).iter().all(|r| *r == RoomKind::Bedroom));
        assert!(room_of(&problem, &best, Kind::TvStand).iter().all(|r| *r == RoomKind::Living));
    }
}

#[test]
fn furnishes_studio() {
    furnishes("studio");
}

#[test]
fn furnishes_one_bed() {
    furnishes("one-bed");
}

#[test]
fn furnishes_two_bed() {
    furnishes("two-bed");
}

#[test]
fn leaves_out_what_does_not_fit() {
    let mut problem = home("studio");
    for copy in 1..4 {
        let more = home("two-bed").items.into_iter().map(|i| Item { id: i.id + 100 * copy, ..i });
        problem.items.extend(more);
    }
    let best = solve(&problem, 60_000).best();
    assert_physical(&problem, &best);
    assert!(!best.left_out.is_empty());
    assert!(!room_of(&problem, &best, Kind::Bed).is_empty());
}

#[test]
fn pinned_pieces_stay_put() {
    let mut problem = home("one-bed");
    let sofa = problem.items.iter().find(|i| i.kind == Kind::Sofa).unwrap().id;
    let pin = Placement { item: sofa, center: pt(800.0, 200.0), turn: 1 };
    problem.pinned = vec![pin];
    for layout in solve(&problem, 40_000).layouts() {
        assert!(layout.placements.contains(&pin));
        assert_physical(&problem, &layout);
    }
}

#[test]
fn same_seed_same_layout() {
    let problem = home("studio");
    assert_eq!(solve(&problem, 30_000).best(), solve(&problem, 30_000).best());
}

#[test]
fn hand_made_mess_scores_low_with_reasons() {
    let problem = home("studio");
    let heap: Vec<_> = problem
        .items
        .iter()
        .map(|i| Placement { item: i.id, center: pt(400.0, 250.0), turn: 0 })
        .collect();
    let layout = evaluate(&problem, &heap);
    assert!(layout.score.total < 10.0, "{}", layout.score.total);
    assert!(layout.score.notes.iter().any(|n| n.contains("overlaps")));
}

#[test]
fn variations_differ_and_best_leads() {
    let problem = home("studio");
    let layouts = solve(&problem, 200_000).layouts();
    let picked = pick_varied(&problem, layouts.clone(), 5);
    assert!(picked.len() >= 3, "{}", picked.len());
    let top = layouts.iter().map(|l| l.score.total).fold(0.0, f32::max);
    assert_eq!(picked[0].score.total, top);
}

#[test]
fn empty_inputs_are_fine() {
    let problem = Problem { items: Vec::new(), ..home("studio") };
    assert!(solve(&problem, 1_000).best().placements.is_empty());
    let problem = Problem { plan: Plan::default(), ..home("studio") };
    assert_eq!(solve(&problem, 1_000).best().left_out.len(), problem.items.len());
}

#[test]
fn uses_every_main_room_when_it_can() {
    let mut problem = home("two-bed");
    let beds: Vec<u32> =
        problem.items.iter().filter(|i| i.kind == Kind::Bed).map(|i| i.id).collect();
    problem.items.retain(|i| i.id != beds[1]);
    for room in &mut problem.plan.rooms {
        if room.kind == RoomKind::Office {
            room.kind = RoomKind::Hall;
        }
    }
    let best = solve(&problem, 90_000).best();
    for room in problem.plan.rooms.iter().filter(|r| r.kind == RoomKind::Bedroom) {
        assert!(best.placements.iter().any(|p| room.contains(p.center)));
    }
}

#[test]
fn thick_walls_do_not_cut_rooms_off() {
    let mut problem = home("one-bed");
    let before = Judge::new(&problem.plan, &problem.items).evaluate(&[]).score.open_area;
    for wall in &mut problem.plan.walls {
        wall.thickness = 36.0;
    }
    problem.plan.find_rooms();
    let after = Judge::new(&problem.plan, &problem.items).evaluate(&[]).score;
    assert!(after.open_area > 0.7 * before, "{} of {before}", after.open_area);
    assert!(solve(&problem, 60_000).best().score.flow > 0.8);
}

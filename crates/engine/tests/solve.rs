#![expect(clippy::unwrap_used, reason = "helpers fail the test they serve")]

use sqft_engine::geometry::pt;
use sqft_engine::layout::Note;
use sqft_engine::solve::{Judge, Problem, Solver, Wants, evaluate, pick_varied};
use sqft_engine::{Item, Kind, Layout, OpeningKind, Placement, Plan, Point, Rect, RoomKind, Wall};

fn home(name: &str) -> Problem {
    let path = format!("{}/tests/homes/{name}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn solve(problem: &Problem, steps: u32) -> Solver {
    let mut solver = Solver::new(problem, 1);
    solver.run(steps);
    solver
}

fn best_of_four(problem: &Problem) -> Layout {
    let run = |seed| {
        let mut solver = Solver::new(problem, seed);
        solver.run(150_000);
        solver.best()
    };
    std::thread::scope(|s| {
        let runs: Vec<_> = (1..=4).map(|seed| s.spawn(move || run(seed))).collect();
        let layouts = runs.into_iter().map(|r| r.join().unwrap());
        layouts.max_by(|a, b| a.score.total.total_cmp(&b.score.total)).unwrap()
    })
}

fn assert_physical(problem: &Problem, layout: &Layout) {
    let judge = Judge::new(&problem.plan, &problem.items);
    let bodies: Vec<_> = layout
        .placements
        .iter()
        .map(|p| {
            let i = problem.items.iter().position(|i| i.id == p.item).unwrap();
            (i, judge.body(i, p.center, p.turn, p.tilted))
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
    assert!(best.score.total > 75.0 && best.score.flow > 0.8, "{:?}", best.score);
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
    let pin = Placement { item: sofa, center: pt(800.0, 200.0), turn: 1, tilted: false };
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
        .map(|i| Placement { item: i.id, center: pt(400.0, 250.0), turn: 0, tilted: false })
        .collect();
    let layout = evaluate(&problem, &heap);
    assert!(layout.score.total < 10.0, "{}", layout.score.total);
    assert!(layout.score.notes.iter().any(|n| n.text.contains("overlaps")));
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

#[test]
fn an_open_passage_is_not_a_wall() {
    let problem = home("two-bed");
    let judge = Judge::new(&problem.plan, &problem.items);
    let passages: Vec<Point> = problem
        .plan
        .openings
        .iter()
        .filter(|o| o.kind == OpeningKind::Passage)
        .map(|o| (o.a + o.b) * 0.5)
        .collect();
    assert!(!passages.is_empty());
    for p in passages {
        assert!(judge.field.open(&Rect::centered(p, 20.0, 20.0)) > 0.9);
    }
}

#[test]
fn a_living_room_works_as_one_group() {
    for name in ["one-bed", "two-bed"] {
        let problem = home(name);
        let best = best_of_four(&problem);
        let at = |kind: Kind| {
            let id = problem.items.iter().find(|i| i.kind == kind).unwrap().id;
            *best.placements.iter().find(|p| p.item == id).unwrap()
        };
        let (tv, chair) = (at(Kind::TvStand), at(Kind::Armchair));
        let facing = (chair.degrees() as f32).to_radians();
        let to_tv = (tv.center - chair.center).unit();
        assert!(pt(-facing.sin(), facing.cos()).dot(to_tv) > 0.6, "{name}: {chair:?} {tv:?}");
        let off = at(Kind::Rug).center.distance(at(Kind::CoffeeTable).center);
        assert!(off < 10.0, "{name}: rug {off} cm off");
    }
}

#[test]
fn a_tilted_piece_stays_inside_its_footprint() {
    let item = Item::new(1, Kind::Armchair);
    let parts: Vec<_> = item.footprint(pt(0.0, 0.0), 0, true).collect();
    let (w, d) = (item.width / 2.0, item.depth / 2.0);
    for i in 0..=20 {
        for j in 0..=20 {
            let (x, y) = (w * (i as f32 / 10.0 - 1.0), d * (j as f32 / 10.0 - 1.0));
            let p = pt(x - y, x + y) * std::f32::consts::FRAC_1_SQRT_2;
            assert!(parts.iter().any(|r| r.grown(0.01).contains(p)), "{p:?}");
        }
    }
}

#[test]
fn turning_by_eighths_goes_all_the_way_round() {
    let mut p = Placement { item: 1, center: pt(0.0, 0.0), turn: 0, tilted: false };
    for step in 1..=8 {
        p.turn_on(true);
        assert_eq!(p.degrees(), step * 45 % 360);
    }
}

#[test]
fn halls_stoves_and_doors_stay_clear() {
    for name in ["studio", "one-bed", "two-bed"] {
        let problem = home(name);
        let judge = Judge::new(&problem.plan, &problem.items);
        let best = solve(&problem, 200_000).best();
        for p in &best.placements {
            let item = problem.items.iter().find(|i| i.id == p.item).unwrap();
            let bounds = item.bounds(p.center, p.turn, p.tilted);
            if item.kind != Kind::Rug {
                assert!(judge.field.blocks_hall(&bounds) < 0.1, "{name}: {} in a hall", item.name);
            }
            if item.kind == Kind::Bed {
                assert!(judge.field.by_stove(&bounds) < 0.1, "{name}: bed by the stove");
            }
        }
    }
}

#[test]
fn a_sofa_across_the_hall_costs_more_than_any_preference() {
    let problem = home("one-bed");
    let judge = Judge::new(&problem.plan, &problem.items);
    let sofa = problem.items.iter().find(|i| i.kind == Kind::Sofa).unwrap().id;
    let at = |x: f32, y: f32| {
        let p = Placement { item: sofa, center: pt(x, y), turn: 2, tilted: false };
        judge.terms(&[p]).iter().find(|t| t.0 == "Off limits").unwrap().1
    };
    assert!(at(563.0, 400.0) >= 10.0);
    assert_eq!(at(850.0, 60.0), 0.0);
}

#[test]
fn an_armchair_gains_nothing_by_leaving_the_tv() {
    let problem = home("one-bed");
    let judge = Judge::new(&problem.plan, &problem.items);
    let id = |kind: Kind| problem.items.iter().find(|i| i.kind == kind).unwrap().id;
    let tv = Placement { item: id(Kind::TvStand), center: pt(800.0, 30.0), turn: 0, tilted: false };
    let grouping = |x: f32, y: f32, turn: u8| {
        let chair = Placement { item: id(Kind::Armchair), center: pt(x, y), turn, tilted: false };
        judge.terms(&[tv, chair]).iter().find(|t| t.0 == "Grouping").unwrap().1
    };
    let exiled = grouping(200.0, 200.0, 2);
    assert!(exiled >= grouping(800.0, 300.0, 0));
    assert!(exiled > grouping(800.0, 300.0, 2) + 3.0);
}

#[test]
fn a_tv_nobody_can_see_costs_more_than_any_preference() {
    let problem = home("one-bed");
    let judge = Judge::new(&problem.plan, &problem.items);
    let id = |kind: Kind| problem.items.iter().find(|i| i.kind == kind).unwrap().id;
    let tv = Placement { item: id(Kind::TvStand), center: pt(800.0, 30.0), turn: 0, tilted: false };
    let grouping = |turn: u8| {
        let sofa =
            Placement { item: id(Kind::Sofa), center: pt(800.0, 300.0), turn, tilted: false };
        judge.terms(&[tv, sofa]).iter().find(|t| t.0 == "Grouping").unwrap().1
    };
    assert!(grouping(0) - grouping(2) > 10.0);
}

#[test]
fn gaps_measure_to_the_nearest_wall_or_piece() {
    let mut plan = Plan::default();
    let corners = [pt(0.0, 0.0), pt(500.0, 0.0), pt(500.0, 400.0), pt(0.0, 400.0)];
    for i in 0..4 {
        plan.walls.push(Wall { a: corners[i], b: corners[(i + 1) % 4], thickness: 10.0 });
    }
    plan.find_rooms();
    let items = [Item::new(1, Kind::Dresser), Item::new(2, Kind::Bookshelf)];
    let judge = Judge::new(&plan, &items);
    let (dresser, shelf) = (&items[0], &items[1]);
    let at = |item, x, y, turn| Placement { item, center: pt(x, y), turn, tilted: false };
    let back = 5.0 + dresser.depth / 2.0;
    let gaps = |y| judge.gaps(&[at(1, 200.0, back, 0), at(2, 200.0, y, 2)], 1);
    let ahead = |y| gaps(y).into_iter().find(|g| g.to.y > g.from.y + 1.0).unwrap();

    assert_eq!(gaps(300.0).len(), 3, "the back touches the wall");
    let free = 300.0 - shelf.depth / 2.0 - 5.0 - dresser.depth;
    assert!((ahead(300.0).length() - free).abs() < 0.1);
    assert!(!ahead(300.0).tight && ahead(120.0).tight);
    let left = gaps(300.0).into_iter().find(|g| g.to.x < g.from.x - 1.0).unwrap();
    assert!((left.length() - (195.0 - dresser.width / 2.0)).abs() < 3.0);
}

#[test]
fn notes_saved_as_plain_text_still_load() {
    let notes: Vec<Note> = serde_json::from_str(r#"["old",{"text":"new","item":3}]"#).unwrap();
    assert_eq!(notes[0], Note { text: "old".into(), item: None });
    assert_eq!(notes[1], Note { text: "new".into(), item: Some(3) });
}

#[test]
fn wide_paths_need_more_than_a_squeeze() {
    let mut plan = Plan::default();
    let corners = [pt(0.0, 0.0), pt(700.0, 0.0), pt(700.0, 310.0), pt(0.0, 310.0)];
    for i in 0..4 {
        plan.walls.push(Wall { a: corners[i], b: corners[(i + 1) % 4], thickness: 10.0 });
    }
    plan.find_rooms();
    let screen = Item { width: 225.0, depth: 40.0, ..Item::new(1, Kind::Other) };
    let items = vec![screen, Item::new(2, Kind::Dresser)];
    let placements = [
        Placement { item: 1, center: pt(400.0, 118.0), turn: 1, tilted: false },
        Placement { item: 2, center: pt(600.0, 30.0), turn: 0, tilted: false },
    ];
    let hard_to_reach = |wide_paths: bool| {
        let wants = Wants { wide_paths, ..Wants::default() };
        let problem = Problem { plan: plan.clone(), items: items.clone(), wants, pinned: vec![] };
        let notes = evaluate(&problem, &placements).score.notes;
        notes.iter().any(|n| n.text == "The dresser is hard to get to")
    };
    assert!(!hard_to_reach(false));
    assert!(hard_to_reach(true));
}

#[test]
fn a_quiet_desk_leaves_the_living_room() {
    let mut problem = home("one-bed");
    problem.items.retain(|i| matches!(i.kind, Kind::Bed | Kind::Sofa | Kind::Desk));
    problem.wants.quiet_desk = true;
    let layout = best_of_four(&problem);
    assert!(!room_of(&problem, &layout, Kind::Desk).contains(&RoomKind::Living));
}

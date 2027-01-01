use super::Problem;
use super::judge::{Bodies, Body, Judge, is_flat};
use super::rules::{self, NEVER, Slot};
use crate::geometry::{Point, pt};
use crate::item::Kind;
use crate::layout::Layout;

const HOT: f32 = 6.0;
const WARM: f32 = 1.5;
const COLD: f32 = 0.03;
const KEEP: usize = 32;

/// Simulated annealing over arrangements that never overlap. Each cycle ends in one finished layout.
pub struct Solver {
    judge: Judge,
    rng: fastrand::Rng,
    pinned: Vec<bool>,
    free: Vec<usize>,
    fixed: Bodies,
    now: Bodies,
    cost: f32,
    shares: Vec<f32>,
    trial: Bodies,
    trial_shares: Vec<f32>,
    moved: Vec<usize>,
    slots: Vec<Slot>,
    step: u32,
    cycle: u32,
    heat: f32,
    best: (f32, Bodies),
    found: Vec<(f32, Bodies)>,
}

impl Solver {
    pub fn new(problem: &Problem, seed: u64) -> Self {
        let judge = Judge::new(&problem.plan, &problem.items);
        let mut fixed: Bodies = vec![None; problem.items.len()];
        for p in &problem.pinned {
            if let Some(i) = problem.items.iter().position(|i| i.id == p.item) {
                fixed[i] = Some(judge.body(i, p.center, p.turn, p.tilted));
            }
        }
        let cost = judge.cost(&fixed);
        Self {
            free: (0..fixed.len()).filter(|&i| fixed[i].is_none()).collect(),
            rng: fastrand::Rng::with_seed(seed),
            pinned: fixed.iter().map(Option::is_some).collect(),
            now: fixed.clone(),
            shares: judge.shares(&fixed),
            trial_shares: Vec::new(),
            trial: fixed.clone(),
            best: (cost, fixed.clone()),
            fixed,
            cost,
            moved: Vec::new(),
            slots: Vec::new(),
            step: 0,
            cycle: 0,
            heat: HOT,
            found: Vec::new(),
            judge,
        }
    }

    pub const fn judge(&self) -> &Judge {
        &self.judge
    }

    const fn cycle_length(&self) -> u32 {
        8_000 + 1_500 * self.free.len() as u32
    }

    pub fn run(&mut self, steps: u32) {
        if self.free.is_empty() {
            return;
        }
        for _ in 0..steps {
            let progress = self.step as f32 / self.cycle_length() as f32;
            self.advance(self.heat * (COLD / self.heat).powf(progress));
            self.step += 1;
            if self.step >= self.cycle_length() {
                self.finish_cycle();
            }
        }
    }

    fn finish_cycle(&mut self) {
        let (cost, layout) = std::mem::replace(&mut self.best, (NEVER, self.fixed.clone()));
        let seen = self.found.iter().any(|(c, _)| (c - cost).abs() < 1e-3);
        if !seen {
            let at = self.found.partition_point(|(c, _)| *c < cost);
            self.found.insert(at, (cost, layout));
            self.found.truncate(KEEP);
        }
        self.step = 0;
        self.cycle += 1;
        if self.cycle % 3 == 2 {
            let pick = self.rng.usize(..self.found.len().min(4));
            self.now.clone_from(&self.found[pick].1);
            self.heat = WARM;
        } else {
            self.now.clone_from(&self.fixed);
            self.heat = HOT;
        }
        self.shares = self.judge.shares(&self.now);
        self.cost = self.judge.total(&self.now, &self.shares, NEVER);
        self.best = (self.cost, self.now.clone());
    }

    pub fn best(&self) -> Layout {
        let found = self.found.first().filter(|f| f.0 <= self.best.0).unwrap_or(&self.best);
        self.judge.layout(&found.1)
    }

    /// Every distinct finished layout so far, best first; until one is finished, the best attempt.
    pub fn layouts(&self) -> Vec<Layout> {
        let current = self.found.is_empty().then_some(&self.best);
        self.found.iter().chain(current).map(|(_, bodies)| self.judge.layout(bodies)).collect()
    }

    fn advance(&mut self, heat: f32) {
        self.trial.clone_from(&self.now);
        self.moved.clear();
        if !self.propose(heat) {
            return;
        }
        let limit = self.cost - heat * self.rng.f32().max(1e-9).ln();
        self.trial_shares.clone_from(&self.shares);
        self.judge.update(&self.now, &self.trial, &self.moved, &mut self.trial_shares);
        let cost = self.judge.total(&self.trial, &self.trial_shares, limit);
        if cost <= limit {
            std::mem::swap(&mut self.now, &mut self.trial);
            std::mem::swap(&mut self.shares, &mut self.trial_shares);
            self.cost = cost;
            if cost < self.best.0 - 1e-4 {
                self.best.0 = cost;
                self.best.1.clone_from(&self.now);
            }
        }
    }

    fn propose(&mut self, heat: f32) -> bool {
        let n = self.now.len();
        let mut i = self.free[self.rng.usize(..self.free.len())];
        if self.rng.f32() < 0.3
            && let Some(missing) = (0..n).map(|k| (i + k) % n).find(|&k| self.now[k].is_none())
        {
            i = missing;
        }
        let Some(old) = self.now[i] else {
            return self.spot(i).is_some_and(|b| self.place(i, b));
        };
        let roll = self.rng.f32();
        if roll < 0.40 {
            let reach = [2.0, 8.0, 30.0, 80.0][self.rng.usize(..if heat < 0.3 { 3 } else { 4 })];
            let by = (self.rng.f32() * 2.0 - 1.0) * reach;
            let mut center = old.center
                + match self.rng.u8(..3) {
                    0 => pt(by, 0.0),
                    1 => pt(0.0, by),
                    _ => pt(by, (self.rng.f32() * 2.0 - 1.0) * reach),
                };
            if rules::wall_pull(self.judge.items[i].kind) > 0.0 && self.rng.bool() {
                center = self.pushed_back(i, center, old.turn, 25.0);
            }
            self.carry(i, old, center, old.turn, old.tilted)
        } else if roll < 0.48 {
            let (turn, tilted) = if self.judge.items[i].kind.tilts() {
                let eighths = old.turn * 2 + u8::from(old.tilted) + self.rng.u8(1..8);
                (eighths / 2 % 4, eighths % 2 == 1)
            } else {
                ((old.turn + self.rng.u8(1..4)) % 4, false)
            };
            self.carry(i, old, old.center, turn, tilted)
        } else if roll < 0.56 {
            self.swap(i, old)
        } else {
            let Some(new) = self.spot(i) else { return false };
            if self.rng.f32() < 0.85 {
                self.carry(i, old, new.center, new.turn, new.tilted)
            } else {
                self.place(i, new)
            }
        }
    }

    fn swap(&mut self, i: usize, a: Body) -> bool {
        let j = self.rng.usize(..self.now.len());
        let (Some(b), false) = (self.now[j], self.pinned[j] || i == j) else { return false };
        let to = |judge: &Judge, k: usize, target: &Body, own: &Body| {
            let turn = if judge.items[k].width > judge.items[k].depth * 1.2 {
                target.turn
            } else {
                own.turn
            };
            judge.body(k, target.center, turn, own.tilted)
        };
        let (new_a, new_b) = (to(&self.judge, i, &b, &a), to(&self.judge, j, &a, &b));
        self.trial[i] = None;
        self.trial[j] = None;
        self.moved.push(j);
        self.place(i, new_a) && self.place(j, new_b)
    }

    /// Moves a piece together with everything grouped around it.
    fn carry(&mut self, i: usize, old: Body, center: Point, turn: u8, tilted: bool) -> bool {
        let new = self.judge.body(i, center, turn, tilted);
        if !new.legal {
            return false;
        }
        let spin = (turn + 4 - old.turn) % 4;
        let mut group = Vec::new();
        for k in 0..self.now.len() {
            let Some(b) = self.now[k] else { continue };
            let follows =
                rules::anchors(self.judge.items[k].kind).contains(&self.judge.items[i].kind);
            if k != i
                && follows
                && !self.pinned[k]
                && self.judge.nearest_slot(k, &b, i, &old).1 < 40.0
            {
                group.push((k, b));
                self.trial[k] = None;
                self.moved.push(k);
            }
        }
        if !self.place(i, new) {
            return false;
        }
        for (k, b) in group {
            let to = center + (b.center - old.center).turned(spin);
            let body = self.judge.body(k, to, b.turn + spin, b.tilted);
            if body.legal && !self.clashing(k, &body) {
                self.trial[k] = Some(body);
            } else {
                self.resettle(k);
            }
        }
        let seat = self.judge.tv_anchors.contains(&self.judge.items[i].kind);
        if seat && self.rng.bool() {
            let tv = (0..self.now.len()).find(|&k| {
                self.judge.items[k].kind == Kind::TvStand
                    && !self.pinned[k]
                    && !self.moved.contains(&k)
            });
            if let Some(k) = tv
                && let Some(b) = self.opposite(k, i)
            {
                return self.place(k, b);
            }
        }
        true
    }

    fn clashing(&self, i: usize, body: &Body) -> bool {
        self.trial
            .iter()
            .enumerate()
            .any(|(j, b)| j != i && b.as_ref().is_some_and(|b| self.judge.clashes(i, body, j, b)))
    }

    /// Puts a piece down and finds a new home for whatever was there.
    fn place(&mut self, i: usize, body: Body) -> bool {
        if !body.legal {
            return false;
        }
        self.moved.push(i);
        self.trial[i] = Some(body);
        let mut homeless = Vec::new();
        for j in 0..self.trial.len() {
            let Some(b) = self.trial[j] else { continue };
            if j != i && self.judge.clashes(i, &body, j, &b) {
                if self.pinned[j] || self.moved.contains(&j) {
                    return false;
                }
                homeless.push(j);
            }
        }
        for &j in &homeless {
            self.trial[j] = None;
        }
        for j in homeless {
            self.resettle(j);
        }
        true
    }

    fn resettle(&mut self, i: usize) {
        self.moved.push(i);
        for _ in 0..8 {
            if let Some(b) = self.spot(i)
                && !self.clashing(i, &b)
            {
                self.trial[i] = Some(b);
                return;
            }
        }
    }

    /// A promising legal place, judged against the walls only.
    fn spot(&mut self, i: usize) -> Option<Body> {
        let kind = self.judge.items[i].kind;
        if self.rng.f32() < 0.75 {
            let body = match kind {
                Kind::TvStand => {
                    let seat = self.partner(self.judge.tv_anchors);
                    seat.and_then(|j| self.opposite(i, j))
                }
                Kind::Sofa | Kind::Sectional if self.rng.bool() => {
                    self.partner(&[Kind::TvStand]).and_then(|j| self.opposite(i, j))
                }
                _ => self.partner(rules::anchors(kind)).and_then(|j| self.beside(i, j)),
            };
            if body.is_some_and(|b| b.legal) {
                return body;
            }
        }
        (0..6).find_map(|_| self.anywhere(i)).filter(|b| b.legal)
    }

    fn partner(&mut self, kinds: &[Kind]) -> Option<usize> {
        let is = |j: &usize| self.trial[*j].is_some() && kinds.contains(&self.judge.items[*j].kind);
        let count = (0..self.trial.len()).filter(is).count();
        if count == 0 {
            return None;
        }
        let pick = self.rng.usize(..count);
        (0..self.trial.len()).filter(is).nth(pick)
    }

    fn beside(&mut self, i: usize, j: usize) -> Option<Body> {
        let anchor = self.trial[j]?;
        rules::slots(&self.judge.items[j], &self.judge.items[i], &mut self.slots);
        let start = self.rng.usize(..self.slots.len().max(1));
        (0..self.slots.len()).find_map(|k| {
            let slot = &self.slots[(start + k) % self.slots.len()];
            let center = anchor.center + slot.offset.turned(anchor.turn);
            let body = self.judge.body(i, center, anchor.turn + slot.turn, slot.tilted);
            (body.legal && !self.clashing(i, &body)).then_some(body)
        })
    }

    /// Facing the partner across the room, on the far wall when that is close enough.
    fn opposite(&mut self, i: usize, j: usize) -> Option<Body> {
        let other = self.trial[j]?;
        let (item, partner) = (&self.judge.items[i], &self.judge.items[j]);
        let edge = other.center + other.facing() * (partner.depth / 2.0 - 2.0);
        let room = self.judge.field.run(edge, other.turn);
        let wall = room - item.depth / 2.0 - 1.0;
        let near = 200.0 + self.rng.f32() * 120.0;
        let gap = if wall < 380.0 && self.rng.f32() < 0.8 { wall } else { near.min(wall) };
        Some(self.judge.body(i, edge + other.facing() * gap, other.turn + 2, false))
    }

    fn anywhere(&mut self, i: usize) -> Option<Body> {
        let kind = self.judge.items[i].kind;
        let field = &self.judge.field;
        let weight =
            |r: usize| (-self.judge.room_costs[i][r] / 2.0).exp() * field.rooms[r].area.sqrt();
        let total: f32 = (0..field.rooms.len()).map(weight).sum();
        let mut pick = self.rng.f32() * total;
        let room = (0..field.rooms.len()).find(|&r| {
            pick -= weight(r);
            pick <= 0.0 && weight(r) > 0.0
        })?;
        let b = field.rooms[room].bounds;
        let p = b.min + pt(self.rng.f32() * b.width(), self.rng.f32() * b.height());
        if field.room_at(p) != Some(room) {
            return None;
        }
        let turn = self.rng.u8(..4);
        let mut center = p;
        if rules::wall_pull(kind) > 0.0 && self.rng.f32() < 0.9 {
            center = self.pushed_back(i, center, turn, f32::MAX);
        }
        let style = self.rng.f32();
        if style < 0.6 {
            let field = &self.judge.field;
            let half = self.judge.items[i].width / 2.0;
            let (left, right) = (field.run(center, turn + 1), field.run(center, turn + 3));
            let shift = if style < 0.2 {
                (right - left) / 2.0
            } else if style < 0.4 {
                half + 1.0 - left
            } else {
                right - half - 1.0
            };
            center = center + pt(shift, 0.0).turned(turn);
        }
        Some(self.judge.body(i, center, turn, false)).filter(|b| b.legal || is_flat(kind))
    }

    fn pushed_back(&self, i: usize, center: Point, turn: u8, within: f32) -> Point {
        let depth = self.judge.items[i].depth / 2.0;
        let gap = self.judge.field.run(center, turn + 2) - depth - 1.0;
        if gap < within { center - pt(0.0, 1.0).turned(turn) * gap } else { center }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(name: &str) -> Problem {
        let path = format!("{}/tests/homes/{name}.json", env!("CARGO_MANIFEST_DIR"));
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn terms_add_up_to_the_cost() {
        for name in ["studio", "one-bed", "two-bed"] {
            let mut solver = Solver::new(&home(name), 7);
            solver.run(3_000);
            let terms = solver.judge.terms(&solver.judge.layout(&solver.now).placements);
            let sum: f32 = terms.iter().map(|t| t.1).sum();
            let cost = solver.judge.cost(&solver.now);
            assert!((sum - cost).abs() < 1e-2, "{name}: {sum} vs {cost}");
        }
    }

    #[test]
    fn incremental_cost_matches_full_cost() {
        for name in ["studio", "one-bed", "two-bed"] {
            let mut solver = Solver::new(&home(name), 7);
            for step in 0..6_000 {
                solver.run(1);
                if step % 3 == 0 {
                    let full = solver.judge.shares(&solver.now);
                    for (i, (a, b)) in full.iter().zip(&solver.shares).enumerate() {
                        assert!((a - b).abs() < 1e-3, "{name} step {step} item {i}: {a} vs {b}");
                    }
                }
            }
        }
    }
}

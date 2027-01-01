use super::field::Field;
use super::outlook::{Outlook, TALL};
use super::reach::{Areas, Walkable};
use super::rules::{self, NEVER, Slot, WALKWAY};
use super::{Problem, Wants};
use crate::geometry::{Point, Rect, pt};
use crate::item::{Item, Kind};
use crate::layout::{Layout, Note, Placement, Score};
use crate::plan::{Plan, RoomKind};
use std::cell::RefCell;

/// Knows how good any arrangement of these items in this plan is.
pub struct Judge {
    pub field: Field,
    pub items: Vec<Item>,
    pub room_costs: Vec<Vec<f32>>,
    pub tv_anchors: &'static [Kind],
    zones: Vec<Vec<Zone>>,
    /// `anchored[i][j]`: item `i` groups around item `j`.
    anchored: Vec<Vec<bool>>,
    pub(super) companions: Vec<Vec<bool>>,
    coffee_table: bool,
    bedrooms: usize,
    main_rooms: Vec<usize>,
    anchor_pieces: usize,
    narrow: Walkable,
    wide: Walkable,
    portals: Vec<Point>,
    empty_area: f32,
    /// The narrowest path that counts as one.
    path: f32,
    openness: f32,
    desk_glare: f32,
    scratch: RefCell<Scratch>,
}

struct Scratch {
    walkable: Walkable,
    areas: Areas,
    slots: Vec<Slot>,
}

#[derive(Clone, Copy)]
struct Zone {
    at: Rect,
    weight: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub center: Point,
    pub turn: u8,
    pub tilted: bool,
    pub bounds: Rect,
    pub room: Option<usize>,
    pub legal: bool,
    parts: [Rect; 2],
    count: usize,
}

impl Body {
    pub fn parts(&self) -> &[Rect] {
        &self.parts[..self.count]
    }

    pub fn facing(&self) -> Point {
        let straight = pt(0.0, 1.0).turned(self.turn);
        if self.tilted { (straight + straight.turned(1)).unit() } else { straight }
    }
}

pub(super) type Bodies = Vec<Option<Body>>;

#[derive(Clone, Copy, Default)]
struct Piece {
    crowding: f32,
    position: f32,
    glare: f32,
    grouping: f32,
    room: f32,
    illegal: f32,
    off_limits: f32,
    outlook: Outlook,
}

impl Piece {
    fn total(&self) -> f32 {
        self.crowding
            + self.position
            + self.glare
            + self.grouping
            + self.room
            + self.illegal
            + self.off_limits
            + self.outlook.total()
    }
}

#[derive(Default)]
struct Flow {
    cut_doors: usize,
    unreachable: Vec<usize>,
    tight_doors: usize,
    open: f32,
}

/// Further than any clearance zone extends from its piece.
const REACH: f32 = SEATING_DEPTH + 1.0;
/// Floor in front of a sofa that belongs to its own group.
const SEATING_DEPTH: f32 = 150.0;
const TV_VIEW: f32 = 4.0;
/// Outweighs any preference, but is cheaper than leaving a piece out.
const OFF_LIMITS: f32 = 10.0;
/// Nothing up to this height hides a screen.
const LOW: f32 = 50.0;
const ILLEGAL: f32 = 25.0;
const OPENNESS: f32 = 12.0;
const EXTRA_OPENNESS: f32 = 30.0;
const BARE_ROOM: f32 = 5.0;

pub(super) fn is_flat(kind: Kind) -> bool {
    kind == Kind::Rug
}

pub(super) fn clash(a: &Body, b: &Body) -> bool {
    a.bounds.overlap(&b.bounds) > 0.0
        && a.parts()
            .iter()
            .any(|p| b.parts().iter().any(|q| p.grown(-0.5).overlap(&q.grown(-0.5)) > 0.0))
}

const fn movable(kind: Kind) -> bool {
    matches!(kind, Kind::DiningChair | Kind::OfficeChair)
}

const fn grouping_weight(kind: Kind) -> f32 {
    match kind {
        Kind::TvStand => 16.0,
        Kind::OfficeChair => 5.0,
        Kind::Nightstand | Kind::CoffeeTable | Kind::DiningChair | Kind::Rug | Kind::Armchair => {
            4.0
        }
        _ => 1.5,
    }
}

impl Judge {
    pub fn new(plan: &Plan, items: &[Item]) -> Self {
        Self::with_wants(plan, items, Wants::default())
    }

    pub fn of(problem: &Problem) -> Self {
        Self::with_wants(&problem.plan, &problem.items, problem.wants)
    }

    fn with_wants(plan: &Plan, items: &[Item], wants: Wants) -> Self {
        let field = Field::new(plan);
        let items = items.to_vec();
        let zones = items.iter().map(zones).collect();
        let room_costs = items
            .iter()
            .map(|item| {
                let costs: Vec<f32> = field
                    .rooms
                    .iter()
                    .enumerate()
                    .map(|(r, room)| match item.room {
                        Some(wanted) if wanted < field.rooms.len() => {
                            if wanted == r {
                                0.0
                            } else {
                                NEVER
                            }
                        }
                        _ => {
                            let quiet = wants.quiet_desk
                                && matches!(item.kind, Kind::Desk | Kind::OfficeChair)
                                && matches!(room.kind, RoomKind::Living | RoomKind::Dining);
                            rules::room_cost(item.kind, room.kind) + if quiet { 6.0 } else { 0.0 }
                        }
                    })
                    .collect();
                let least = costs.iter().copied().fold(NEVER, f32::min);
                costs.into_iter().map(|c| if c == NEVER { c } else { c - least }).collect()
            })
            .collect();
        let has = |kinds: &[Kind]| items.iter().any(|i| kinds.contains(&i.kind));
        let tv_anchors: &[Kind] = if has(&[Kind::Sofa, Kind::Sectional]) {
            &[Kind::Sofa, Kind::Sectional]
        } else {
            &[Kind::Bed]
        };
        let table = |test: &dyn Fn(&Item, &Item) -> bool| -> Vec<Vec<bool>> {
            items.iter().map(|i| items.iter().map(|j| test(i, j)).collect()).collect()
        };
        let coffee_table = has(&[Kind::CoffeeTable]);
        let anchored = table(&|i, j| match (i.kind, j.kind) {
            (Kind::TvStand, kind) => tv_anchors.contains(&kind),
            (Kind::Rug, Kind::Sofa | Kind::Sectional) if coffee_table => false,
            (_, kind) => rules::anchors(i.kind).contains(&kind),
        });
        let companions = table(&|i, j| rules::companions(i.kind, j.kind));

        let path = if wants.wide_paths { rules::WHEELCHAIR } else { rules::SQUEEZE };
        let narrow = Walkable::new(&field, path / 2.0);
        let wide = Walkable::new(&field, (WALKWAY / 2.0 - 5.0).max(path / 2.0));
        let mut areas = Areas::default();
        wide.connect(&mut areas);
        let empty_area = wide.main_area(&areas).max(1.0);
        narrow.connect(&mut areas);
        let portals =
            field.portals.iter().copied().filter(|&p| narrow.reaches(&areas, p)).collect();
        let scratch = Scratch { walkable: narrow.clone(), areas, slots: Vec::new() };
        let main = |r: &usize| {
            matches!(field.rooms[*r].kind, RoomKind::Living | RoomKind::Bedroom | RoomKind::Office)
        };
        let anchor =
            |i: &&Item| matches!(i.kind, Kind::Bed | Kind::Sofa | Kind::Sectional | Kind::Desk);
        Self {
            main_rooms: (0..field.rooms.len()).filter(main).collect(),
            anchor_pieces: items.iter().filter(anchor).count(),
            bedrooms: field.rooms.iter().filter(|r| r.kind == RoomKind::Bedroom).count(),
            scratch: RefCell::new(scratch),
            field,
            items,
            room_costs,
            tv_anchors,
            zones,
            anchored,
            companions,
            coffee_table,
            narrow,
            wide,
            portals,
            empty_area,
            path,
            openness: if wants.open_floor { EXTRA_OPENNESS } else { OPENNESS },
            desk_glare: if wants.quiet_desk { 3.0 } else { 1.0 },
        }
    }

    pub fn body(&self, i: usize, center: Point, turn: u8, tilted: bool) -> Body {
        let item = &self.items[i];
        let mut parts = [Rect::default(); 2];
        let mut count = 0;
        for part in item.footprint(center, turn, tilted) {
            parts[count] = part;
            count += 1;
        }
        let room = self.field.room_at(center);
        let flat = is_flat(item.kind);
        let legal = room.is_some_and(|r| self.room_costs[i][r] < NEVER)
            && parts[..count].iter().all(|p| self.field.fits(p, flat));
        Body {
            center,
            turn: turn % 4,
            tilted,
            bounds: item.bounds(center, turn, tilted),
            room,
            legal,
            parts,
            count,
        }
    }

    /// Ids of the pieces that are grouped with one, such as the chairs of a table. Rugs can stay.
    pub fn partners(&self, item: u32) -> Vec<u32> {
        let Some(i) = self.items.iter().position(|i| i.id == item) else { return Vec::new() };
        let together = |j: &usize| {
            !is_flat(self.items[*j].kind) && (self.anchored[i][*j] || self.anchored[*j][i])
        };
        (0..self.items.len()).filter(together).map(|j| self.items[j].id).collect()
    }

    pub fn clashes(&self, i: usize, a: &Body, j: usize, b: &Body) -> bool {
        is_flat(self.items[i].kind) == is_flat(self.items[j].kind) && clash(a, b)
    }

    /// Cost of leaving an item out.
    pub fn missing(&self, i: usize) -> f32 {
        let item = &self.items[i];
        match item.kind {
            Kind::Bed => 60.0,
            Kind::Sofa | Kind::Sectional | Kind::Desk | Kind::DiningTable => 35.0,
            Kind::Plant | Kind::Lamp | Kind::Rug | Kind::SideTable => 12.0,
            _ => 20.0,
        }
    }

    fn share(&self, i: usize, bodies: &Bodies) -> f32 {
        match &bodies[i] {
            Some(body) => self.piece(i, body, bodies).total(),
            None => self.missing(i),
        }
    }

    /// Each item's own part of the cost.
    pub fn shares(&self, bodies: &Bodies) -> Vec<f32> {
        (0..bodies.len()).map(|i| self.share(i, bodies)).collect()
    }

    pub fn cost(&self, bodies: &Bodies) -> f32 {
        self.total(bodies, &self.shares(bodies), NEVER)
    }

    /// Updates `shares` from those of `before`, given the only items that differ between the two.
    pub fn update(&self, before: &Bodies, bodies: &Bodies, moved: &[usize], shares: &mut [f32]) {
        for i in 0..bodies.len() {
            let touched = moved.contains(&i)
                || self.items[i].kind == Kind::TvStand
                || bodies[i].as_ref().is_some_and(|b| {
                    let near = b.bounds.grown(REACH);
                    moved.iter().any(|&m| {
                        self.anchored[i][m]
                            || [&before[m], &bodies[m]]
                                .into_iter()
                                .flatten()
                                .any(|o| o.bounds.overlap(&near) > 0.0)
                            || self.items[i].kind == Kind::Bed && self.items[m].kind == Kind::Bed
                            || self.items[i].kind == Kind::Armchair
                                && self.items[m].kind == Kind::TvStand
                    })
                });
            if touched {
                shares[i] = self.share(i, bodies);
            }
        }
    }

    /// The full cost, or some number above `limit` once it is certain to exceed that.
    pub fn total(&self, bodies: &Bodies, shares: &[f32], limit: f32) -> f32 {
        let mut cost = shares.iter().sum::<f32>();
        if cost > limit {
            return cost;
        }
        cost += self.balance(bodies) + BARE_ROOM * self.bare_rooms(bodies) as f32;
        if cost > limit {
            return cost;
        }
        let mut flow = self.walk(bodies);
        if cost + Self::flow_cost(&flow) > limit {
            return cost + Self::flow_cost(&flow);
        }
        self.stroll(bodies, &mut flow);
        cost + Self::flow_cost(&flow) + self.openness * (1.0 - flow.open)
    }

    fn flow_cost(flow: &Flow) -> f32 {
        flow.cut_doors as f32 * 12.0
            + flow.unreachable.len() as f32 * 6.0
            + flow.tight_doors as f32 * 0.8
    }

    fn piece(&self, i: usize, body: &Body, bodies: &Bodies) -> Piece {
        let item = &self.items[i];
        let others = || {
            bodies
                .iter()
                .enumerate()
                .filter_map(move |(j, b)| Some((j, b.as_ref()?)))
                .filter(move |(j, _)| *j != i)
        };
        let mut piece = Piece::default();
        if !body.legal {
            piece.illegal += ILLEGAL;
        }
        for (j, other) in others() {
            if j < i && self.clashes(i, body, j, other) {
                piece.illegal += ILLEGAL;
            }
            if j < i
                && item.kind == Kind::Bed
                && self.items[j].kind == Kind::Bed
                && self.bedrooms > 1
                && body.room == other.room
            {
                piece.room += 6.0;
            }
        }

        let blocked = |zone: &Zone| {
            let at = if body.tilted {
                let side = zone.at.height();
                let ahead = item.tilted_reach() + side / 2.0;
                Rect::centered(body.center + body.facing() * ahead, side, side)
            } else {
                Rect::around([
                    body.center + zone.at.min.turned(body.turn),
                    body.center + zone.at.max.turned(body.turn),
                ])
            };
            let taken: f32 = others()
                .filter(|(j, _)| !self.companions[i][*j])
                .filter(|(_, b)| b.bounds.overlap(&at) > 0.0)
                .flat_map(|(_, b)| b.parts())
                .map(|p| p.overlap(&at))
                .sum();
            let area = (at.width() * at.height()).max(1.0);
            zone.weight * (self.field.walled(&at) + taken / area).min(1.0)
        };
        let zones = &self.zones[i];
        if item.kind == Kind::Bed && item.width < 130.0 {
            piece.crowding += blocked(&zones[0]) + blocked(&zones[1]).min(blocked(&zones[2]));
        } else {
            piece.crowding += zones.iter().map(blocked).sum::<f32>();
        }

        if !is_flat(item.kind) {
            piece.crowding += 3.0 * self.field.before_counter(&body.bounds);
            piece.off_limits += (4.0 * self.field.blocks_hall(&body.bounds)).min(1.0);
        }
        if matches!(item.kind, Kind::Bed | Kind::Sofa | Kind::Sectional) {
            piece.off_limits += (6.0 * self.field.beside_door(&body.bounds, body.room)).min(1.0);
        }
        if matches!(item.kind, Kind::Bed | Kind::Nightstand) {
            piece.off_limits += (4.0 * self.field.by_stove(&body.bounds)).min(1.0);
        }
        piece.off_limits *= OFF_LIMITS;
        if item.kind == Kind::Rug {
            let straddling = others().filter(|(j, b)| {
                let covered =
                    b.bounds.overlap(&body.bounds) / (b.bounds.width() * b.bounds.height());
                let legs = matches!(
                    self.items[*j].kind,
                    Kind::DiningTable
                        | Kind::DiningChair
                        | Kind::Desk
                        | Kind::OfficeChair
                        | Kind::TvStand
                        | Kind::Bookshelf
                        | Kind::Dresser
                        | Kind::Wardrobe
                );
                let clipped = self.items[*j].kind == Kind::Bed && covered < 0.25;
                let stray = self.coffee_table
                    && matches!(
                        self.items[*j].kind,
                        Kind::DiningTable | Kind::DiningChair | Kind::Desk | Kind::OfficeChair
                    );
                (legs || clipped) && covered > 0.005 && (covered < 0.95 || stray)
            });
            piece.crowding += 2.5 * straddling.count() as f32;
        }

        piece.position = self.position(item, body);
        piece.glare = match (item.kind, item.height) {
            (Kind::Bed, _) => 1.0,
            (Kind::Plant | Kind::Lamp, _) => 0.0,
            (_, h) if h > 95.0 => 5.0,
            (_, h) if h > 70.0 => 0.7,
            _ => 0.0,
        } * self.field.glazed(&body.bounds);
        if self.anchored[i].contains(&true) {
            piece.grouping = grouping_weight(item.kind) * self.grouping(i, body, bodies);
        }
        if item.kind == Kind::Armchair {
            let tvs = others().filter(|(j, _)| self.items[*j].kind == Kind::TvStand);
            let away = |(_, tv): (usize, &Body)| {
                let towards = body.facing().dot((tv.center - body.center).unit());
                if tv.room == body.room { (1.0 - towards).min(1.0) } else { 1.0 }
            };
            piece.grouping += TV_VIEW * tvs.map(away).reduce(f32::min).unwrap_or(0.0);
        }
        if let Some(r) = body.room {
            piece.outlook = Outlook::new(item, body.center, body.turn, &self.field.rooms[r]);
            if item.kind == Kind::Desk {
                piece.outlook.screen_glare *= self.desk_glare;
            }
        }
        piece.room += body.room.map_or(0.0, |r| self.room_costs[i][r]).min(10.0);
        piece
    }

    fn position(&self, item: &Item, body: &Body) -> f32 {
        let run = |x: f32, y: f32, turn: u8| {
            self.field.run(body.center + pt(x, y).turned(body.turn), body.turn + turn)
        };
        let (w, d) = (item.width / 2.0 - 2.0, item.depth / 2.0 - 2.0);
        let pull = rules::wall_pull(item.kind);
        let mut cost = 0.0;
        let (left, right) = (run(-w, 0.0, 1), run(w, 0.0, 3));
        if matches!(item.kind, Kind::Plant | Kind::Lamp) {
            let (up, down) = (run(0.0, -d, 2), run(0.0, d, 0));
            let gap = left.min(right) + up.min(down);
            cost += pull * (gap / 200.0).min(1.0);
        } else if pull > 0.0 {
            let gap = [-w, 0.0, w].map(|x| (run(x, -d, 2) - 2.0).max(0.0));
            let behind = [pt(-w, -d - 12.0), pt(w, -d)].map(|p| body.center + p.turned(body.turn));
            let backless = self.field.open(&Rect::around(behind));
            cost += pull * (gap.iter().sum::<f32>() / 90.0 + backless).min(1.0);
            if pull >= 1.2 {
                let awkward = |g: f32| if g > 6.0 && g < 45.0 { 0.6 } else { 0.0 };
                cost += awkward(left) + awkward(right);
            }
        }
        if matches!(item.kind, Kind::Bed | Kind::Sofa | Kind::TvStand | Kind::DiningTable) {
            cost += 0.8 * (left - right).abs() / (left + right + 30.0);
        }
        let room = body.room.map(|r| &self.field.rooms[r]);
        if let Some(room) = room.filter(|r| !r.windows.is_empty())
            && matches!(item.kind, Kind::Desk | Kind::Plant)
        {
            let near = room
                .windows
                .iter()
                .map(|w| w.center.distance(body.center))
                .fold(f32::MAX, f32::min);
            cost += ((near - 100.0) / 250.0).clamp(0.0, 1.0);
        }
        cost
    }

    /// 0 when the item sits exactly where it belongs beside its partner, 1 when unrelated.
    fn grouping(&self, i: usize, body: &Body, bodies: &Bodies) -> f32 {
        let item = &self.items[i];
        let mut best = 1.0f32;
        for (j, anchor) in bodies.iter().enumerate() {
            let Some(anchor) = anchor else { continue };
            if !self.anchored[i][j] || anchor.room != body.room {
                continue;
            }
            let miss = if item.kind == Kind::TvStand {
                self.viewing(i, body, j, anchor, bodies)
            } else {
                self.nearest_slot(i, body, j, anchor).0
            };
            best = best.min(miss);
        }
        best
    }

    pub fn nearest_slot(&self, i: usize, body: &Body, j: usize, anchor: &Body) -> (f32, f32) {
        let item = &self.items[i];
        let slots = &mut self.scratch.borrow_mut().slots;
        rules::slots(&self.items[j], item, slots);
        let mut best = (1.0f32, f32::MAX);
        for slot in slots.iter() {
            let away = body.center.distance(anchor.center + slot.offset.turned(anchor.turn));
            let twist = (body.turn + 8 - anchor.turn - slot.turn) % 4;
            let twist = match item.kind {
                Kind::Lamp | Kind::SideTable => 0,
                Kind::Rug | Kind::CoffeeTable => twist % 2,
                _ => twist,
            };
            let square = twist == 0 && body.tilted == slot.tilted;
            let slack = if item.kind == Kind::Rug { 60.0 } else { 120.0 };
            let miss = (away / slack + if square { 0.0 } else { 0.6 } + slot.extra).min(1.0);
            if miss < best.0 {
                best = (miss, away);
            }
        }
        best
    }

    fn viewing(&self, i: usize, tv: &Body, j: usize, seat: &Body, bodies: &Bodies) -> f32 {
        let to = tv.center - seat.center;
        let ahead = to.dot(seat.facing());
        let aside = (to.length().powi(2) - ahead * ahead).max(0.0).sqrt();
        if ahead <= 0.0 || (tv.turn + 2) % 4 != seat.turn {
            return 1.0;
        }
        let distance = ahead - self.items[j].depth / 2.0;
        let width = self.items[i].width;
        let off = (1.1 * width - distance).max(2.0 * (distance - 2.4 * width)).max(0.0);
        let half = pt(width.min(self.items[j].width) / 2.0, 0.0).turned(seat.turn);
        let front = seat.center + seat.facing() * (self.items[j].depth / 2.0);
        let lane = Rect::around([front - half, front + half, tv.center - half, tv.center + half]);
        let taken: f32 = bodies
            .iter()
            .enumerate()
            .filter(|(k, _)| *k != i && *k != j && self.items[*k].height > LOW)
            .filter_map(|(_, b)| b.as_ref())
            .flat_map(Body::parts)
            .map(|p| p.overlap(&lane))
            .sum();
        let blocked = 4.0 * taken / (lane.width() * lane.height()).max(1.0);
        (aside / 200.0 + off / 200.0 + blocked).min(1.0)
    }

    fn balance(&self, bodies: &Bodies) -> f32 {
        self.field
            .rooms
            .iter()
            .enumerate()
            .map(|(r, room)| {
                let (mut mass, mut lean) = (0.0, pt(0.0, 0.0));
                for (i, body) in bodies.iter().enumerate() {
                    let Some(body) = body.as_ref().filter(|b| b.room == Some(r)) else { continue };
                    let item = &self.items[i];
                    if is_flat(item.kind) {
                        continue;
                    }
                    let m = item.width * item.depth * (1.0 + item.height / 100.0);
                    mass += m;
                    lean = lean + (body.center - room.center) * m;
                }
                let half = pt(room.bounds.width(), room.bounds.height()).length() / 2.0;
                if mass > 0.0 { (lean.length() / mass / half).min(1.0) } else { 0.0 }
            })
            .sum::<f32>()
            * 1.5
    }

    /// Main rooms left bare although there is enough furniture to use them all.
    fn bare_rooms(&self, bodies: &Bodies) -> usize {
        let lived_in = |r: &usize| {
            bodies.iter().zip(&self.items).any(|(b, item)| {
                item.width * item.depth > 3_500.0
                    && !is_flat(item.kind)
                    && b.as_ref().is_some_and(|b| b.room == Some(*r))
            })
        };
        let bare = self.main_rooms.iter().filter(|r| !lived_in(r)).count();
        bare.saturating_sub(self.main_rooms.len().saturating_sub(self.anchor_pieces))
    }

    fn flow(&self, bodies: &Bodies) -> Flow {
        let mut flow = self.walk(bodies);
        self.stroll(bodies, &mut flow);
        flow
    }

    fn fill<T>(
        &self,
        from: &Walkable,
        bodies: &Bodies,
        then: impl FnOnce(&Walkable, &Areas) -> T,
    ) -> T {
        let Scratch { walkable, areas, .. } = &mut *self.scratch.borrow_mut();
        walkable.reset(from);
        for (item, body) in self.items.iter().zip(bodies) {
            let Some(body) = body.as_ref().filter(|_| !is_flat(item.kind)) else { continue };
            let radius = from.radius() * if movable(item.kind) { 0.4 } else { 1.0 };
            body.parts().iter().for_each(|p| walkable.block(p, radius));
        }
        walkable.connect(areas);
        then(walkable, areas)
    }

    /// What a person squeezing through can get to.
    fn walk(&self, bodies: &Bodies) -> Flow {
        self.fill(&self.narrow, bodies, |walkable, areas| {
            let reaches = |p| walkable.reaches(areas, p);
            Flow {
                cut_doors: self.portals.iter().filter(|&&p| !reaches(p)).count(),
                unreachable: (0..bodies.len())
                    .filter(|&i| {
                        bodies[i].as_ref().is_some_and(|b| !self.accessible(i, b, reaches))
                    })
                    .collect(),
                ..Flow::default()
            }
        })
    }

    /// What is left for walking comfortably.
    fn stroll(&self, bodies: &Bodies, flow: &mut Flow) {
        self.fill(&self.wide, bodies, |walkable, areas| {
            let tight = self.portals.iter().filter(|&&p| !walkable.reaches(areas, p)).count();
            flow.tight_doors = tight.saturating_sub(flow.cut_doors);
            flow.open = (walkable.main_area(areas) / self.empty_area).min(1.0);
        });
    }

    fn accessible(&self, i: usize, body: &Body, reaches: impl Fn(Point) -> bool) -> bool {
        let item = &self.items[i];
        let (w, d) = if body.tilted {
            (item.tilted_reach(), item.tilted_reach())
        } else {
            (item.width / 2.0, item.depth / 2.0)
        };
        let away = self.path / 2.0 + 11.0;
        let probe = |x: f32, y: f32| reaches(body.center + pt(x, y).turned(body.turn));
        let front = || [0.0, -w * 0.6, w * 0.6].into_iter().any(|x| probe(x, d + away));
        let sides =
            || [-w - away, w + away].into_iter().any(|x| probe(x, 0.0) || probe(x, d * 0.7));
        match item.kind {
            Kind::Rug
            | Kind::Lamp
            | Kind::Plant
            | Kind::DiningChair
            | Kind::OfficeChair
            | Kind::SideTable
            | Kind::Nightstand
            | Kind::CoffeeTable => true,
            Kind::Dresser | Kind::Wardrobe | Kind::Bookshelf | Kind::TvStand => front(),
            _ => front() || sides(),
        }
    }

    /// Scores any arrangement, including one with overlaps made by hand.
    pub fn evaluate(&self, placements: &[Placement]) -> Layout {
        self.layout(&self.bodies(placements))
    }

    pub(super) fn bodies(&self, placements: &[Placement]) -> Bodies {
        let mut bodies: Bodies = vec![None; self.items.len()];
        for p in placements {
            if let Some(i) = self.items.iter().position(|i| i.id == p.item) {
                bodies[i] = Some(self.body(i, p.center, p.turn, p.tilted));
            }
        }
        bodies
    }

    /// What each rule adds to the cost, lower being better. Together they make up the full cost.
    pub fn terms(&self, placements: &[Placement]) -> [(&'static str, f32); 13] {
        let bodies = self.bodies(placements);
        let flow = self.flow(&bodies);
        let mut sum = Piece::default();
        let (mut outlook, mut missing) = (0.0, 0.0);
        for (i, body) in bodies.iter().enumerate() {
            let Some(body) = body else {
                missing += self.missing(i);
                continue;
            };
            let piece = self.piece(i, body, &bodies);
            sum.crowding += piece.crowding;
            sum.position += piece.position;
            sum.glare += piece.glare;
            sum.grouping += piece.grouping;
            sum.room += piece.room;
            sum.illegal += piece.illegal;
            sum.off_limits += piece.off_limits;
            outlook += piece.outlook.total();
        }
        [
            ("Clearance", sum.crowding),
            ("Position", sum.position),
            ("Covered windows", sum.glare),
            ("Grouping", sum.grouping),
            ("Right room", sum.room),
            ("Overlap", sum.illegal),
            ("Off limits", sum.off_limits),
            ("Outlook", outlook),
            ("Left out", missing),
            ("Balance", self.balance(&bodies)),
            ("Bare rooms", BARE_ROOM * self.bare_rooms(&bodies) as f32),
            ("Flow", Self::flow_cost(&flow)),
            ("Openness", self.openness * (1.0 - flow.open)),
        ]
    }

    pub fn layout(&self, bodies: &Bodies) -> Layout {
        let flow = self.flow(bodies);
        let mut sum = Piece::default();
        let mut outlook = 0.0;
        let mut worst: Vec<(f32, Note)> = Vec::new();
        let (mut placements, mut left_out) = (Vec::new(), Vec::new());
        for (i, body) in bodies.iter().enumerate() {
            let item = &self.items[i];
            let name = in_sentence(&item.name);
            let Some(body) = body else {
                left_out.push(item.id);
                continue;
            };
            placements.push(Placement {
                item: item.id,
                center: body.center,
                turn: body.turn,
                tilted: body.tilted,
            });
            let piece = self.piece(i, body, bodies);
            sum.crowding += piece.crowding;
            sum.position += piece.position;
            sum.grouping += piece.grouping;
            sum.glare += piece.glare;
            outlook += piece.outlook.total();
            let mut note = |weight: f32, text: String| {
                worst.push((weight, Note { text, item: Some(item.id) }));
            };
            if !body.legal {
                note(20.0, format!("The {name} is in a wall or doorway"));
            } else if piece.illegal > 0.0 {
                note(20.0, format!("The {name} overlaps something"));
            } else if flow.unreachable.contains(&i) {
                note(6.0, format!("The {name} is hard to get to"));
            } else if piece.crowding > 1.2 {
                note(piece.crowding, format!("It is tight around the {name}"));
            }
            if piece.off_limits > 0.3 * OFF_LIMITS {
                note(
                    piece.off_limits,
                    format!("The {name} is in the way of a door, hall or stove"),
                );
            }
            if piece.glare > 1.0 {
                note(piece.glare, format!("The {name} covers a window"));
            }
            if piece.outlook.in_line > 0.5 {
                note(piece.outlook.in_line, format!("The {name} is in line with the door"));
            }
            if piece.outlook.screen_glare > 0.5 {
                note(piece.outlook.screen_glare, format!("A window may cause glare on the {name}"));
            }
            if piece.outlook.greeting > 0.5 {
                let text = if item.height > TALL {
                    format!("The {name} looms over you as you walk in")
                } else {
                    format!("The {name} has its back to the door")
                };
                note(piece.outlook.greeting, text);
            }
            if item.kind == Kind::TvStand && piece.grouping > 7.0 {
                note(piece.grouping, "The TV is hard to see from the seating".into());
            }
        }
        let mut note = |weight: f32, text: &str| {
            worst.push((weight, Note { text: text.into(), item: None }));
        };
        if flow.cut_doors > 0 {
            note(12.0, "A doorway is blocked");
        }
        if flow.open < 0.35 && !left_out.is_empty() {
            note(3.0, "This is more furniture than the space can take");
        } else if flow.open < 0.35 {
            note(3.0, "It all fits, but leaves little room to move");
        }
        worst.sort_by(|a, b| b.0.total_cmp(&a.0));
        worst.dedup_by(|a, b| a.1.text == b.1.text);

        let open_area = {
            let Scratch { walkable, areas, .. } = &mut *self.scratch.borrow_mut();
            walkable.swept_area(areas)
        };
        let n = placements.len().max(1) as f32;
        let ease = |cost: f32| (-cost).exp();
        let comfort = ease((sum.crowding + sum.grouping + sum.glare + outlook) / n / 1.6);
        let balance = ease((self.balance(bodies) + sum.position) / n / 1.6);
        let walk = ease(Self::flow_cost(&flow) / 10.0);
        let cost = self.cost(bodies);
        Layout {
            placements,
            left_out,
            score: Score {
                total: 100.0 * ease(cost / (12.0 + 2.5 * self.items.len() as f32)),
                flow: walk,
                comfort,
                balance,
                openness: flow.open,
                open_area,
                notes: worst.into_iter().map(|(_, note)| note).collect(),
            },
        }
    }
}

/// "Coffee table" to "coffee table", but "TV stand" stays.
fn in_sentence(name: &str) -> String {
    let mut chars = name.chars();
    match (chars.next(), chars.clone().next()) {
        (Some(first), second) if !second.is_some_and(char::is_uppercase) => {
            first.to_lowercase().chain(chars).collect()
        }
        _ => name.into(),
    }
}

fn zones(item: &Item) -> Vec<Zone> {
    let gap = rules::clearance(item.kind);
    let (w, d) = (item.width / 2.0, item.depth / 2.0);
    let zone = |x0: f32, y0: f32, x1: f32, y1: f32, weight: f32| Zone {
        at: Rect { min: pt(x0, y0), max: pt(x1, y1) },
        weight,
    };
    let (front, side) = match item.kind {
        Kind::Dresser | Kind::Wardrobe | Kind::Desk => (4.0, 0.0),
        Kind::Bed => (1.5, 2.0),
        Kind::DiningTable => (2.5, 2.5),
        _ => (2.0, 0.0),
    };
    let mut out = Vec::new();
    if gap.front > 0.0 {
        out.push(zone(-w, d, w, d + gap.front, front));
    }
    if matches!(item.kind, Kind::Sofa | Kind::Sectional) {
        out.push(zone(-w, d + gap.front, w, d + SEATING_DEPTH, 2.5));
    }
    if gap.sides > 0.0 {
        let head = if item.kind == Kind::Bed { 45.0 } else { 0.0 };
        out.push(zone(-w - gap.sides, head - d, -w, d, side));
        out.push(zone(w, head - d, w + gap.sides, d, side));
    }
    if gap.back > 0.0 {
        out.push(zone(-w, -d - gap.back, w, -d, front));
    }
    out
}

use crate::{
    data::{self, Home, Piece},
    draw::Dressed,
    edit::Tool,
    engine::{Judge, Problem},
    protocol::Found,
    samples::Sample,
    units::Units,
    workers::{Eyes, Pool},
};
use leptos::prelude::*;
use sqft_engine::{Item, Layout, Placement, Plan, Point, RoomKind};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub enum Seeing {
    Idle,
    /// 0 to 1.
    Fetching(f32),
    Thinking,
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialog {
    Add,
    Photo,
}

#[derive(Clone, Copy)]
pub struct App {
    pub units: RwSignal<Units>,
    pub dark: RwSignal<bool>,
    pub pieces: RwSignal<Vec<Piece>>,
    pub homes: RwSignal<Vec<Home>>,
    pub open: RwSignal<Option<u32>>,
    pub name: RwSignal<String>,
    pub plan: RwSignal<Plan>,
    pub keep: RwSignal<BTreeMap<u32, Point>>,
    pub pinned: RwSignal<BTreeMap<u32, Placement>>,
    pub layouts: RwSignal<Vec<Layout>>,
    pub chosen: RwSignal<usize>,
    pub live: RwSignal<Option<Layout>>,
    pub busy: RwSignal<bool>,
    pub editing: RwSignal<bool>,
    /// Showing the 3D preview, which cannot change anything.
    pub solid: RwSignal<bool>,
    pub tool: RwSignal<Tool>,
    pub undo: RwSignal<Vec<Plan>>,
    pub selected: RwSignal<Option<u32>>,
    pub expanded: RwSignal<Option<u32>>,
    pub seeing: RwSignal<Seeing>,
    pub picture: RwSignal<Option<String>>,
    /// The lengths read from the picture are only a guess.
    pub unsure: RwSignal<bool>,
    pub photo: RwSignal<Option<String>>,
    pub found: RwSignal<Option<Vec<Found>>>,
    pub dialog: RwSignal<Option<Dialog>>,
    pub removed: RwSignal<Option<(usize, Piece)>>,
    pub dressed: Memo<Vec<Dressed>>,
    pub items: Memo<Vec<Item>>,
    pub judge: StoredValue<Option<Judge>, LocalStorage>,
    pub pool: StoredValue<Pool, LocalStorage>,
    pub eyes: StoredValue<Eyes, LocalStorage>,
    dirty: StoredValue<bool>,
}

pub fn app() -> App {
    expect_context()
}

impl App {
    pub fn new() -> Self {
        let pieces = RwSignal::new(data::load::<Vec<Piece>>("pieces").unwrap_or_default());
        let night = window()
            .match_media("(prefers-color-scheme: dark)")
            .ok()
            .flatten()
            .is_some_and(|m| m.matches());
        let dressed = Memo::new(move |_| {
            pieces.with(|p| p.iter().flat_map(Piece::copies).collect::<Vec<_>>())
        });
        let app = Self {
            units: RwSignal::new(data::load("units").unwrap_or_default()),
            dark: RwSignal::new(data::load("dark").unwrap_or(night)),
            pieces,
            homes: RwSignal::new(data::load("homes").unwrap_or_default()),
            open: RwSignal::new(None),
            name: RwSignal::default(),
            plan: RwSignal::default(),
            keep: RwSignal::default(),
            pinned: RwSignal::default(),
            layouts: RwSignal::default(),
            chosen: RwSignal::new(0),
            live: RwSignal::new(None),
            busy: RwSignal::new(false),
            editing: RwSignal::new(false),
            solid: RwSignal::new(false),
            tool: RwSignal::new(Tool::Select),
            undo: RwSignal::default(),
            selected: RwSignal::new(None),
            expanded: RwSignal::new(None),
            seeing: RwSignal::new(Seeing::Idle),
            picture: RwSignal::new(None),
            unsure: RwSignal::new(false),
            photo: RwSignal::new(None),
            found: RwSignal::new(None),
            dialog: RwSignal::new(None),
            removed: RwSignal::new(None),
            dressed,
            items: Memo::new(move |_| dressed.with(|d| d.iter().map(|d| d.item.clone()).collect())),
            judge: StoredValue::new_local(None),
            pool: StoredValue::new_local(Pool::default()),
            eyes: StoredValue::new_local(Eyes::default()),
            dirty: StoredValue::new(false),
        };
        app.watch();
        app
    }

    fn watch(self) {
        Effect::new(move |_| {
            let dark = self.dark.get();
            if let Some(root) = document().document_element() {
                let _ = root.set_attribute("data-theme", if dark { "dark" } else { "light" });
            }
        });
        Effect::new(move |_| {
            self.name.track();
            self.plan.track();
            self.keep.track();
            self.pinned.track();
            self.layouts.track();
            self.pieces.track();
            self.open.track();
            self.dirty.set_value(true);
        });
        Effect::new(move |_| {
            self.plan.track();
            self.items.track();
            self.judge.set_value(None);
            untrack(|| self.refresh());
        });
        set_interval(move || self.flush(), std::time::Duration::from_millis(700));
        let leave = window_event_listener(leptos::ev::pagehide, move |_| self.flush());
        on_cleanup(move || leave.remove());
    }

    pub fn flush(self) {
        if !self.dirty.get_value() {
            return;
        }
        self.dirty.set_value(false);
        self.pieces.with_untracked(|p| data::save("pieces", p));
        let Some(id) = self.open.get_untracked() else { return };
        let home = Home {
            id,
            name: self.name.get_untracked(),
            plan: self.plan.get_untracked(),
            keep: self.keep.get_untracked(),
            pinned: self.pinned.get_untracked(),
            layouts: self.layouts.get_untracked(),
        };
        self.homes.update(|all| match all.iter_mut().find(|h| h.id == id) {
            Some(h) => *h = home,
            None => all.insert(0, home),
        });
        self.homes.with_untracked(|h| data::save("homes", h));
    }

    pub fn set_units(self, units: Units) {
        self.units.set(units);
        data::save("units", &units);
    }

    pub fn toggle_dark(self) {
        self.dark.update(|d| *d = !*d);
        data::save("dark", &self.dark.get_untracked());
    }

    pub fn begin(self, name: &str, plan: Plan) {
        self.close();
        let id = self.homes.with_untracked(|h| h.iter().map(|h| h.id).max().unwrap_or(0) + 1);
        self.show(Home { id, name: self.fresh_name(name), plan, ..Home::default() });
    }

    fn fresh_name(self, name: &str) -> String {
        self.homes.with_untracked(|homes| {
            let taken = |n: &str| homes.iter().any(|h| h.name == n);
            if !taken(name) {
                return name.to_owned();
            }
            let mut i = 2;
            loop {
                let next = format!("{name} {i}");
                if !taken(&next) {
                    return next;
                }
                i += 1;
            }
        })
    }

    pub fn begin_sample(self, sample: &Sample) {
        if self.pieces.with_untracked(Vec::is_empty) {
            self.pieces.set(data::starter(sample.small));
        }
        self.begin(sample.name, sample.plan());
        self.arrange();
    }

    pub fn begin_empty(self) {
        self.begin("My place", Plan::default());
        self.edit(Tool::Room);
    }

    pub fn edit(self, tool: Tool) {
        self.halt();
        self.selected.set(None);
        self.tool.set(tool);
        self.solid.set(false);
        self.editing.set(true);
    }

    pub fn show_solid(self, on: bool) {
        self.selected.set(None);
        self.solid.set(on);
    }

    pub fn finish_editing(self) {
        self.editing.set(false);
        let changed = !self.undo.with_untracked(Vec::is_empty);
        self.undo.set(Vec::new());
        if changed && !self.layouts.with_untracked(Vec::is_empty) {
            self.arrange();
        }
    }

    pub fn show(self, home: Home) {
        self.name.set(home.name);
        self.plan.set(home.plan);
        self.keep.set(home.keep);
        self.pinned.set(home.pinned);
        self.live.set(home.layouts.first().cloned());
        self.layouts.set(home.layouts);
        self.chosen.set(0);
        self.undo.set(Vec::new());
        self.selected.set(None);
        self.editing.set(false);
        self.solid.set(false);
        self.open.set(Some(home.id));
        window().scroll_to_with_x_and_y(0.0, 0.0);
    }

    pub fn close(self) {
        self.halt();
        self.dirty.set_value(true);
        self.flush();
        self.open.set(None);
        self.picture.set(None);
        self.unsure.set(false);
    }

    pub fn forget(self, id: u32) {
        self.homes.update(|h| h.retain(|h| h.id != id));
        self.homes.with_untracked(|h| data::save("homes", h));
    }

    pub fn change_plan(self, change: impl FnOnce(&mut Plan)) {
        let before = self.plan.get_untracked();
        self.plan.update(change);
        if self.plan.with_untracked(|p| *p != before) {
            self.undo.update(|u| {
                u.push(before);
                if u.len() > 60 {
                    u.remove(0);
                }
            });
        }
    }

    pub fn rescale(self, k: f32) {
        if !(0.02..50.0).contains(&k) {
            return;
        }
        self.unsure.set(false);
        self.change_plan(|p| p.rescale(k));
        self.keep.update(|m| m.values_mut().for_each(|p| *p = *p * k));
        self.pinned.update(|m| m.values_mut().for_each(|p| p.center = p.center * k));
        self.live.update(|l| {
            l.iter_mut().flat_map(|l| &mut l.placements).for_each(|p| p.center = p.center * k);
        });
    }

    pub fn undo(self) {
        if let Some(plan) = self.undo.try_update(Vec::pop).flatten() {
            self.plan.set(plan);
        }
    }

    pub fn problem(self) -> Problem {
        let plan = self.plan.get_untracked();
        let mut items = self.items.get_untracked();
        self.keep.with_untracked(|keep| {
            for item in &mut items {
                item.room = keep.get(&data::piece_of(item.id)).and_then(|&p| plan.room_at(p));
            }
        });
        let has = |id: &u32| items.iter().any(|i| i.id == *id);
        let pinned = self
            .pinned
            .with_untracked(|p| p.iter().filter(|(id, _)| has(id)).map(|(_, p)| *p).collect());
        Problem { plan, items, pinned }
    }

    pub fn score(self, placements: &[Placement]) -> Layout {
        self.judge
            .try_update_value(|slot| {
                slot.get_or_insert_with(|| {
                    let p = self.problem();
                    Judge::new(&p.plan, &p.items)
                })
                .evaluate(placements)
            })
            .unwrap_or_default()
    }

    /// Brings the shown layout in line with the current plan and furniture.
    fn refresh(self) {
        let Some(live) = self.live.get_untracked() else { return };
        let known = self.items.get_untracked();
        let kept: Vec<_> = live
            .placements
            .iter()
            .filter(|p| known.iter().any(|i| i.id == p.item))
            .copied()
            .collect();
        self.live.set(Some(self.score(&kept)));
    }

    pub fn arrange(self) {
        self.editing.set(false);
        self.selected.set(None);
        crate::workers::start(self);
    }

    pub fn halt(self) {
        crate::workers::stop(self);
    }

    pub fn choose(self, index: usize) {
        self.halt();
        let Some(layout) = self.layouts.with_untracked(|l| l.get(index).cloned()) else { return };
        self.chosen.set(index);
        self.live.set(Some(layout));
        self.refresh();
    }

    pub fn flip(self, by: isize) {
        let n = self.layouts.with_untracked(Vec::len) as isize;
        if n > 0 {
            self.choose((self.chosen.get_untracked() as isize + by).rem_euclid(n) as usize);
        }
    }

    pub fn placement(self, id: u32) -> Option<Placement> {
        self.live
            .with(|l| l.as_ref().and_then(|l| l.placements.iter().find(|p| p.item == id).copied()))
    }

    pub fn is_pinned(self, id: u32) -> bool {
        let at = self.placement(id);
        at.is_some() && self.pinned.with(|p| p.get(&id).copied()) == at
    }

    pub fn move_piece(self, id: u32, change: impl Fn(&mut Placement)) {
        let was_pinned = untrack(|| self.is_pinned(id));
        let Some(live) = self.live.get_untracked() else { return };
        let mut placements = live.placements;
        let Some(p) = placements.iter_mut().find(|p| p.item == id) else { return };
        change(p);
        let moved = *p;
        self.live.set(Some(self.score(&placements)));
        if was_pinned {
            self.pinned.update(|m| {
                m.insert(id, moved);
            });
        }
    }

    pub fn keep_move(self) {
        if let Some(live) = self.live.get_untracked() {
            let at = self.chosen.get_untracked();
            self.layouts.update(|l| {
                if let Some(slot) = l.get_mut(at) {
                    *slot = live;
                }
            });
        }
    }

    pub fn turn(self, id: u32) {
        self.halt();
        let tilts =
            self.items.with_untracked(|all| all.iter().any(|i| i.id == id && i.kind.tilts()));
        self.move_piece(id, |p| p.turn_on(tilts));
        self.keep_move();
    }

    pub fn toggle_pin(self, id: u32) {
        self.halt();
        let Some(at) = untrack(|| self.placement(id)) else { return };
        let on = !untrack(|| self.is_pinned(id));
        self.pinned.update(|p| {
            if on {
                p.insert(id, at)
            } else {
                p.remove(&id)
            };
        });
    }

    pub fn add(self, mut item: Item, count: u32) -> u32 {
        item.id = self.pieces.with_untracked(|p| data::next_id(p));
        let id = item.id;
        self.pieces.update(|p| p.push(Piece::new(item, count)));
        id
    }

    pub fn change_piece(self, id: u32, change: impl FnOnce(&mut Piece)) {
        self.pieces.update(|all| {
            if let Some(p) = all.iter_mut().find(|p| p.item.id == id) {
                change(p);
            }
        });
    }

    pub fn duplicate(self, id: u32) {
        self.pieces.update(|all| {
            if let Some(i) = all.iter().position(|p| p.item.id == id) {
                let mut copy = all[i].clone();
                copy.item.id = data::next_id(all);
                all.insert(i + 1, copy);
            }
        });
    }

    pub fn remove(self, id: u32) {
        self.selected.set(None);
        let gone = self.pieces.try_update(|all| {
            let i = all.iter().position(|p| p.item.id == id)?;
            Some((i, all.remove(i)))
        });
        self.removed.set(gone.flatten());
    }

    pub fn put_back(self) {
        if let Some((at, piece)) = self.removed.get_untracked() {
            self.pieces.update(|all| all.insert(at.min(all.len()), piece));
        }
        self.removed.set(None);
    }

    /// Room names, numbered where a kind repeats.
    pub fn room_names(self) -> Vec<String> {
        self.plan.with(|plan| {
            let same = |k: RoomKind| plan.rooms.iter().filter(move |r| r.kind == k).count();
            let mut seen = BTreeMap::<&str, u32>::new();
            plan.rooms
                .iter()
                .map(|r| {
                    let name = r.kind.label();
                    if same(r.kind) == 1 {
                        return name.to_owned();
                    }
                    let n = seen.entry(name).or_default();
                    *n += 1;
                    format!("{name} {n}")
                })
                .collect()
        })
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

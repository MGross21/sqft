use crate::{
    data::{self, Home, Piece},
    draw::{Dressed, Theme},
    edit::Tool,
    engine::{Gap, Judge, Problem, Wants},
    protocol::Found,
    samples::Sample,
    share,
    units::Units,
    workers::{Aim, Eyes, Pool, RoomTask},
};
use leptos::prelude::*;
use sqft_engine::{Item, Layout, Placement, Plan, Point, RoomKind, geometry::pt, layout::Note};
use std::collections::BTreeMap;
use wasm_bindgen::JsValue;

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
    Compare,
}

/// Everything undo brings back.
#[derive(Clone, PartialEq)]
struct Moment {
    plan: Plan,
    pieces: Vec<Piece>,
    keep: BTreeMap<u32, Point>,
    pinned: BTreeMap<u32, Placement>,
    wants: Wants,
    layouts: Vec<Layout>,
    chosen: usize,
    live: Option<Layout>,
}

#[derive(Clone, Default)]
struct History {
    past: Vec<Moment>,
    future: Vec<Moment>,
    /// How much of `past` came before editing the plan began.
    floor: usize,
    /// What the last step changed and when, so a run of small steps counts as one.
    last: Option<(Step, f64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Never joins the step before it.
    Alone,
    Nudge(u32),
    Piece(u32),
}

/// Said in passing at the bottom of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Remark {
    pub text: &'static str,
    /// Offers to take the last change back.
    pub undo: bool,
}

const LONGEST_PAST: usize = 60;
const ONE_STEP_MS: f64 = 1_000.0;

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
    pub wants: RwSignal<Wants>,
    pub layouts: RwSignal<Vec<Layout>>,
    pub chosen: RwSignal<usize>,
    pub live: RwSignal<Option<Layout>>,
    pub busy: RwSignal<bool>,
    pub editing: RwSignal<bool>,
    /// Showing the 3D preview, which cannot change anything.
    pub solid: RwSignal<bool>,
    pub tool: RwSignal<Tool>,
    history: RwSignal<History>,
    before_edit: StoredValue<Option<Plan>>,
    pub selected: RwSignal<Option<u32>>,
    pub expanded: RwSignal<Option<u32>>,
    pub seeing: RwSignal<Seeing>,
    pub picture: RwSignal<Option<String>>,
    /// The lengths read from the picture are only a guess.
    pub unsure: RwSignal<bool>,
    pub photo: RwSignal<Option<String>>,
    pub found: RwSignal<Option<Vec<Found>>>,
    pub dialog: RwSignal<Option<Dialog>>,
    /// The browser refused to keep the last change.
    pub unsaved: RwSignal<bool>,
    /// The solver could not be loaded.
    pub stuck: RwSignal<bool>,
    next_piece: StoredValue<u32>,
    /// Furniture that came with a link, which new places should not start with.
    borrowed: StoredValue<Vec<Piece>>,
    pub remark: RwSignal<Option<Remark>>,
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
        data::migrate();
        let pieces = RwSignal::new(Vec::<Piece>::new());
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
            homes: RwSignal::new(data::load_homes()),
            open: RwSignal::new(None),
            name: RwSignal::default(),
            plan: RwSignal::default(),
            keep: RwSignal::default(),
            pinned: RwSignal::default(),
            wants: RwSignal::default(),
            layouts: RwSignal::default(),
            chosen: RwSignal::new(0),
            live: RwSignal::new(None),
            busy: RwSignal::new(false),
            editing: RwSignal::new(false),
            solid: RwSignal::new(false),
            tool: RwSignal::new(Tool::Select),
            history: RwSignal::default(),
            before_edit: StoredValue::new(None),
            selected: RwSignal::new(None),
            expanded: RwSignal::new(None),
            seeing: RwSignal::new(Seeing::Idle),
            picture: RwSignal::new(None),
            unsure: RwSignal::new(false),
            photo: RwSignal::new(None),
            found: RwSignal::new(None),
            dialog: RwSignal::new(None),
            unsaved: RwSignal::new(false),
            stuck: RwSignal::new(false),
            next_piece: StoredValue::new(1),
            borrowed: StoredValue::default(),
            remark: RwSignal::new(None),
            removed: RwSignal::new(None),
            dressed,
            items: Memo::new(move |_| dressed.with(|d| d.iter().map(|d| d.item.clone()).collect())),
            judge: StoredValue::new_local(None),
            pool: StoredValue::new_local(Pool::default()),
            eyes: StoredValue::new_local(Eyes::default()),
            dirty: StoredValue::new(false),
        };
        app.watch();
        app.open_link();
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
            self.wants.track();
            self.layouts.track();
            self.pieces.track();
            self.open.track();
            self.dirty.set_value(true);
        });
        Effect::new(move |_| {
            self.plan.track();
            self.items.track();
            self.wants.track();
            self.judge.set_value(None);
            untrack(|| self.refresh());
        });
        set_interval(move || self.flush(), std::time::Duration::from_millis(700));
        let leave = window_event_listener(leptos::ev::pagehide, move |_| self.flush());
        let other = window_event_listener(leptos::ev::storage, move |e| {
            if e.key().is_none_or(|k| data::is_home_key(&k)) {
                self.catch_up();
            }
        });
        let link = window_event_listener(leptos::ev::hashchange, move |_| self.open_link());
        on_cleanup(move || {
            link.remove();
            leave.remove();
            other.remove();
        });
    }

    /// Takes in what another tab saved, unless this tab is the one being used.
    fn catch_up(self) {
        self.homes.set(data::load_homes());
        let Some(id) = self.open.get_untracked() else { return };
        let home = self.homes.with_untracked(|all| all.iter().find(|h| h.id == id).cloned());
        if let Some(home) = home.filter(|_| document().hidden()) {
            self.show(home);
        }
    }

    /// Opens the place in the page's address. Its id comes from the link, so a reload finds it again.
    fn open_link(self) {
        let fragment = window().location().hash().unwrap_or_default();
        match share::from_fragment(&fragment) {
            Some(Ok(home)) => {
                self.leave();
                let known =
                    self.homes.with_untracked(|all| all.iter().find(|h| h.id == home.id).cloned());
                let name = self.fresh_name(&home.name);
                self.borrowed.set_value(home.pieces.clone());
                self.show(known.unwrap_or(Home { name, ..home }));
            }
            Some(Err(())) => self.say("This link is broken or incomplete. Ask for it again."),
            None => {}
        }
    }

    pub fn say(self, text: &'static str) {
        self.remark.set(Some(Remark { text, undo: false }));
    }

    /// The open place as part of a link, with the layout on show.
    pub fn fragment(self) -> Option<String> {
        let home = self.home(self.open.get_untracked()?);
        share::to_fragment(&Home {
            layouts: self.live.get_untracked().into_iter().collect(),
            ..home
        })
    }

    /// Adds the places of a backup. Those changed since stay next to their older version.
    pub fn restore(self, places: Option<Vec<Home>>) {
        let Some(places) = places else {
            return self.say("This file is not a sqft backup.");
        };
        let mut saved = true;
        for mut home in places {
            let same = |h: &Home| h.id == home.id;
            match self.homes.with_untracked(|all| all.iter().find(|h| same(h)).cloned()) {
                Some(known) if known.same_as(&home) => continue,
                Some(_) => {
                    home.id = new_home_id();
                    home.name = self.fresh_name(&home.name);
                }
                None => {}
            }
            saved &= data::save_home(&home);
            self.homes.update(|all| all.push(home));
        }
        self.unsaved.set(!saved);
        self.homes.set(data::load_homes());
        if saved {
            self.say("Your places are here now.");
        }
    }

    pub fn flush(self) {
        if !self.dirty.get_value() {
            return;
        }
        self.dirty.set_value(false);
        let Some(id) = self.open.get_untracked() else { return };
        let home = self.home(id);
        let own = self.borrowed.with_value(|b| *b != home.pieces);
        let saved = data::save_home(&home) && (!own || data::save("pieces", &home.pieces));
        self.unsaved.set(!saved);
        self.homes.update(|all| match all.iter_mut().find(|h| h.id == id) {
            Some(h) => *h = home,
            None => all.insert(0, home),
        });
    }

    fn home(self, id: u32) -> Home {
        Home {
            id,
            name: self.name.get_untracked(),
            plan: self.plan.get_untracked(),
            pieces: self.pieces.get_untracked(),
            next_piece: self.next_piece.get_value(),
            keep: self.keep.get_untracked(),
            pinned: self.pinned.get_untracked(),
            wants: self.wants.get_untracked(),
            layouts: self.layouts.get_untracked(),
            changed: js_sys::Date::now(),
        }
    }

    pub fn set_units(self, units: Units) {
        self.units.set(units);
        let _ = data::save("units", &units);
    }

    pub fn toggle_dark(self) {
        self.dark.update(|d| *d = !*d);
        let _ = data::save("dark", &self.dark.get_untracked());
    }

    pub fn begin(self, name: &str, plan: Plan) {
        self.close();
        let id = new_home_id();
        let pieces = Self::latest_pieces();
        self.show(Home { id, name: self.fresh_name(name), plan, pieces, ..Home::default() });
    }

    /// A new place starts with the furniture of the one used last.
    fn latest_pieces() -> Vec<Piece> {
        data::load("pieces").unwrap_or_default()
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
        self.begin(sample.name, sample.plan());
        if self.pieces.with_untracked(Vec::is_empty) {
            self.set_pieces(data::starter(sample.small));
        }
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
        self.before_edit.set_value(Some(self.plan.get_untracked()));
        self.history.update(|h| h.floor = h.past.len());
        self.editing.set(true);
    }

    pub fn show_solid(self, on: bool) {
        self.selected.set(None);
        self.solid.set(on);
    }

    pub fn finish_editing(self) {
        self.editing.set(false);
        let before = self.before_edit.try_update_value(Option::take).flatten();
        let changed = before.is_some_and(|b| self.plan.with_untracked(|p| *p != b));
        self.history.update(|h| h.floor = 0);
        if changed && !self.layouts.with_untracked(Vec::is_empty) {
            self.arrange();
        }
    }

    pub fn show(self, home: Home) {
        let next = home.pieces.iter().map(|p| p.item.id + 1).max().unwrap_or(1);
        self.next_piece.set_value(home.next_piece.max(next));
        self.name.set(home.name);
        self.pieces.set(home.pieces);
        self.plan.set(home.plan);
        self.keep.set(home.keep);
        self.pinned.set(home.pinned);
        self.wants.set(home.wants);
        self.live.set(home.layouts.first().cloned());
        self.layouts.set(home.layouts);
        self.chosen.set(0);
        self.history.set(History::default());
        self.removed.set(None);
        self.remark.set(None);
        self.expanded.set(None);
        self.selected.set(None);
        self.editing.set(false);
        self.solid.set(false);
        self.open.set(Some(home.id));
        window().scroll_to_with_x_and_y(0.0, 0.0);
    }

    pub fn close(self) {
        self.leave();
        let bare = window().location().pathname().unwrap_or_default();
        if let Ok(history) = window().history() {
            let _ = history.replace_state_with_url(&JsValue::NULL, "", Some(&bare));
        }
    }

    fn leave(self) {
        self.halt();
        self.dirty.set_value(true);
        self.flush();
        self.open.set(None);
        self.picture.set(None);
        self.unsure.set(false);
    }

    pub fn forget(self, id: u32) {
        self.homes.update(|h| h.retain(|h| h.id != id));
        data::forget_home(id);
    }

    fn moment(self) -> Moment {
        Moment {
            plan: self.plan.get_untracked(),
            pieces: self.pieces.get_untracked(),
            keep: self.keep.get_untracked(),
            pinned: self.pinned.get_untracked(),
            wants: self.wants.get_untracked(),
            layouts: self.layouts.get_untracked(),
            chosen: self.chosen.get_untracked(),
            live: self.live.get_untracked(),
        }
    }

    /// Call before a change that undo should be able to take back.
    pub fn remember(self, step: Step) {
        self.remark.set(None);
        let now = js_sys::Date::now();
        let joins = self.history.with_untracked(|h| {
            step != Step::Alone && h.last.is_some_and(|(s, at)| s == step && now - at < ONE_STEP_MS)
        });
        let moment = (!joins).then(|| self.moment());
        self.history.update(|h| {
            h.last = Some((step, now));
            let Some(moment) = moment else { return };
            h.future.clear();
            h.past.push(moment);
            if h.past.len() > LONGEST_PAST {
                h.past.remove(0);
                h.floor = h.floor.saturating_sub(1);
            }
        });
    }

    pub fn can_undo(self) -> bool {
        self.history.with(|h| h.past.len() > h.floor)
    }

    pub fn can_redo(self) -> bool {
        self.history.with(|h| !h.future.is_empty())
    }

    pub fn undo(self) {
        self.halt();
        let now = self.moment();
        let back = self.history.try_update(|h| {
            let back = (h.past.len() > h.floor).then(|| h.past.pop()).flatten()?;
            h.future.push(now);
            h.last = None;
            Some(back)
        });
        self.go_to(back.flatten());
    }

    pub fn redo(self) {
        self.halt();
        let now = self.moment();
        let next = self.history.try_update(|h| {
            let next = h.future.pop()?;
            h.past.push(now);
            h.last = None;
            Some(next)
        });
        self.go_to(next.flatten());
    }

    fn go_to(self, moment: Option<Moment>) {
        let Some(m) = moment else { return };
        self.selected.set(None);
        self.removed.set(None);
        self.remark.set(None);
        self.plan.set(m.plan);
        self.pieces.set(m.pieces);
        self.keep.set(m.keep);
        self.pinned.set(m.pinned);
        self.wants.set(m.wants);
        self.layouts.set(m.layouts);
        self.chosen.set(m.chosen);
        self.live.set(m.live);
    }

    pub fn change_plan(self, change: impl FnOnce(&mut Plan)) {
        let mut plan = self.plan.get_untracked();
        change(&mut plan);
        if self.plan.with_untracked(|p| *p != plan) {
            self.remember(Step::Alone);
            self.plan.set(plan);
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
        let stretch = |l: &mut Layout| {
            l.placements.iter_mut().for_each(|p| p.center = p.center * k);
        };
        self.live.update(|l| l.iter_mut().for_each(stretch));
        self.layouts.update(|l| l.iter_mut().for_each(stretch));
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
        Problem { plan, items, pinned, wants: self.wants.get_untracked() }
    }

    fn judged<T: Default>(self, ask: impl FnOnce(&Judge) -> T) -> T {
        let answer = self
            .judge
            .try_update_value(|slot| ask(slot.get_or_insert_with(|| Judge::of(&self.problem()))));
        answer.unwrap_or_default()
    }

    pub fn score(self, placements: &[Placement]) -> Layout {
        self.judged(|j| j.evaluate(placements))
    }

    pub fn gaps(self, id: u32) -> Vec<Gap> {
        self.live.with(|l| {
            l.as_ref().map_or_default(|l| untrack(|| self.judged(|j| j.gaps(&l.placements, id))))
        })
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
        if self.layouts.with_untracked(|l| !l.is_empty()) {
            self.remember(Step::Alone);
        }
        crate::workers::start(self);
    }

    /// Ids of the placed pieces that stand in a room.
    pub fn inside(self, room: usize) -> Vec<u32> {
        let live = self.live.get_untracked().unwrap_or_default();
        self.plan.with_untracked(|plan| {
            let here = |p: &&Placement| plan.room_at(p.center) == Some(room);
            live.placements.iter().filter(here).map(|p| p.item).collect()
        })
    }

    pub fn fix(self, note: &Note) {
        let Some(at) = note.item.and_then(|id| untrack(|| self.placement(id))) else { return };
        let room = self.plan.with_untracked(|plan| {
            plan.room_at(at.center).or_else(|| {
                let away = |r: usize| {
                    let b = plan.rooms[r].bounds();
                    let (x, y) = (at.center.x, at.center.y);
                    pt(x.clamp(b.min.x, b.max.x), y.clamp(b.min.y, b.max.y)).distance(at.center)
                };
                (0..plan.rooms.len()).min_by(|&a, &b| away(a).total_cmp(&away(b)))
            })
        });
        if let Some(room) = room {
            self.rearrange(room, note.item, Aim::FixNear(note.text.clone()));
        }
    }

    pub fn shuffle_room(self, room: usize) {
        self.rearrange(room, None, Aim::Another);
    }

    /// Moves only what stands in one room, along with `also`.
    pub fn rearrange(self, room: usize, also: Option<u32>, aim: Aim) {
        self.halt();
        let Some(before) = self.live.get_untracked() else { return };
        let mut ids = self.inside(room);
        if let (Some(id), Aim::FixNear(_)) = (also, &aim) {
            let partners = untrack(|| self.judged(|j| j.partners(id)));
            ids.retain(|i| partners.contains(i));
        }
        ids.extend(also);
        ids.sort_unstable();
        ids.dedup();
        ids.retain(|&id| !untrack(|| self.is_pinned(id)));
        if ids.is_empty() {
            let text = "Everything in this room is taped down.";
            return self.remark.set(Some(Remark { text, undo: false }));
        }
        let mut problem = self.problem();
        problem.items.retain(|i| before.placements.iter().any(|p| p.item == i.id));
        for item in &mut problem.items {
            if ids.contains(&item.id) {
                item.room = Some(room);
            }
        }
        problem.pinned =
            before.placements.iter().filter(|p| !ids.contains(&p.item)).copied().collect();
        let moving = problem.items.iter().filter(|i| ids.contains(&i.id)).cloned().collect();
        crate::workers::start_room(self, &problem, RoomTask { room, also, before, moving, aim });
    }

    /// Takes over a layout of the same pieces, or explains why there is none.
    pub fn settle_room(self, found: Result<Layout, &'static str>) {
        let remark = match found {
            Ok(layout) => {
                self.remember(Step::Alone);
                self.live.set(Some(layout));
                self.keep_move();
                Remark { text: "Room rearranged", undo: true }
            }
            Err(text) => Remark { text, undo: false },
        };
        self.remark.set(Some(remark));
    }

    pub fn tape_all(self, ids: &[u32], on: bool) {
        self.halt();
        self.remember(Step::Alone);
        let at: Vec<_> = ids.iter().filter_map(|&id| untrack(|| self.placement(id))).collect();
        self.pinned.update(|pinned| {
            for p in at {
                if on {
                    pinned.insert(p.item, p);
                } else {
                    pinned.remove(&p.item);
                }
            }
        });
    }

    /// Changes what matters, and arranges anew if there was an arrangement.
    pub fn change_wants(self, change: impl FnOnce(&mut Wants)) {
        self.halt();
        self.remember(Step::Alone);
        self.wants.update(change);
        if self.layouts.with_untracked(|l| !l.is_empty()) {
            self.selected.set(None);
            crate::workers::start(self);
        }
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
        self.remember(Step::Alone);
        self.move_piece(id, |p| p.turn_on(tilts));
        self.keep_move();
    }

    pub fn toggle_pin(self, id: u32) {
        self.halt();
        let Some(at) = untrack(|| self.placement(id)) else { return };
        let on = !untrack(|| self.is_pinned(id));
        self.remember(Step::Alone);
        self.pinned.update(|p| {
            if on {
                p.insert(id, at)
            } else {
                p.remove(&id)
            };
        });
    }

    fn new_id(self) -> u32 {
        let id = self.next_piece.get_value();
        self.next_piece.set_value(id + 1);
        id
    }

    pub fn set_pieces(self, pieces: Vec<Piece>) {
        let numbered = pieces.into_iter().map(|mut p| {
            p.item.id = self.new_id();
            p
        });
        self.pieces.set(numbered.collect());
    }

    /// How many placed pieces are taped down.
    pub fn taped(self) -> usize {
        self.items
            .with(|all| self.pinned.with(|p| all.iter().filter(|i| p.contains_key(&i.id)).count()))
    }

    pub fn add(self, mut item: Item, count: u32) -> u32 {
        self.remember(Step::Alone);
        item.id = self.new_id();
        let id = item.id;
        self.pieces.update(|p| p.push(Piece::new(item, count)));
        id
    }

    pub fn change_piece(self, id: u32, change: impl FnOnce(&mut Piece)) {
        self.remember(Step::Piece(id));
        self.pieces.update(|all| {
            if let Some(p) = all.iter_mut().find(|p| p.item.id == id) {
                change(p);
            }
        });
    }

    pub fn dress(self, theme: &Theme) {
        self.remember(Step::Alone);
        self.pieces.update(|all| {
            for p in all {
                p.tone = Some(theme.tone(p.item.kind));
            }
        });
    }

    pub fn duplicate(self, id: u32) {
        self.remember(Step::Alone);
        let new = self.new_id();
        self.pieces.update(|all| {
            if let Some(i) = all.iter().position(|p| p.item.id == id) {
                let mut copy = all[i].clone();
                copy.item.id = new;
                all.insert(i + 1, copy);
            }
        });
    }

    pub fn remove(self, id: u32) {
        self.selected.set(None);
        self.remember(Step::Alone);
        let gone = self.pieces.try_update(|all| {
            let i = all.iter().position(|p| p.item.id == id)?;
            Some((i, all.remove(i)))
        });
        self.removed.set(gone.flatten());
    }

    pub fn put_back(self) {
        if let Some((at, piece)) = self.removed.get_untracked() {
            self.remember(Step::Alone);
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

/// Random, because another tab may be making a place too.
fn new_home_id() -> u32 {
    (js_sys::Math::random() * f64::from(u32::MAX)) as u32
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

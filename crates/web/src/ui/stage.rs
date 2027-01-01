use super::parts::{Icon, icon};
use crate::{
    draw::{self, Dressed},
    edit::{self, Hit, Tool},
    engine::Gap,
    state::{App, Step, app},
};
use leptos::{ev, html, prelude::*};
use sqft_engine::{
    Kind, Opening, OpeningKind, Plan, Point, Rect, RoomKind, Wall, geometry::pt, item::INCH,
};
use std::collections::BTreeMap;
use wasm_bindgen::prelude::*;

const EMPTY: Rect = Rect { min: pt(0.0, 0.0), max: pt(900.0, 620.0) };

/// Bounds of the plan, or of a blank page when there is nothing on it yet.
pub(super) fn plan_box(plan: &Plan) -> Rect {
    if plan.walls.is_empty() {
        EMPTY
    } else {
        plan.bounds().grown(edit::wall_thickness(plan) / 2.0)
    }
}

#[derive(Clone, Copy, PartialEq)]
struct View {
    center: Point,
    /// Centimetres per screen pixel.
    scale: f32,
}

#[derive(Clone, Copy, Default)]
enum Gesture {
    #[default]
    None,
    Swipe {
        from: Point,
        tap: bool,
    },
    Pan {
        from: Point,
        tap: bool,
        view: View,
    },
    Pinch {
        apart: f32,
        anchor: Point,
        scale: f32,
    },
    Piece {
        id: u32,
        grip: Point,
        start: Point,
        moved: bool,
    },
    Draw(Point),
}

#[derive(Clone, Copy, PartialEq)]
enum Pop {
    Room(usize),
    Opening(usize),
    Furnished { room: usize, at: Point },
    Length { now: f32, at: Point },
}

#[derive(Clone, Copy)]
struct Stage {
    app: App,
    size: RwSignal<(f32, f32)>,
    zoom: RwSignal<Option<View>>,
    fit: Memo<View>,
    /// Pointer in plan space, when the current tool wants a preview.
    hover: RwSignal<Option<Point>>,
    drawing: RwSignal<Option<(Point, Point)>>,
    dragging: RwSignal<bool>,
    pop: RwSignal<Option<Pop>>,
    gesture: StoredValue<Gesture>,
    fingers: StoredValue<BTreeMap<i32, Point>>,
    frame: NodeRef<html::Div>,
}

impl Stage {
    fn view(self) -> View {
        self.zoom.get().unwrap_or_else(|| self.fit.get())
    }

    fn corner(self, view: View) -> Point {
        let (w, h) = self.size.get();
        view.center - pt(w, h) * (view.scale / 2.0)
    }

    fn to_screen(self, p: Point) -> Point {
        let v = self.view();
        (p - self.corner(v)) * (1.0 / v.scale)
    }

    fn screen(self, e: &ev::PointerEvent) -> Point {
        let r = self.frame.get_untracked().map(|f| f.get_bounding_client_rect());
        let (x, y) = r.map_or((0.0, 0.0), |r| (r.left(), r.top()));
        pt(e.client_x() as f32 - x as f32, e.client_y() as f32 - y as f32)
    }

    fn to_plan(self, s: Point) -> Point {
        untrack(|| {
            let v = self.view();
            self.corner(v) + s * v.scale
        })
    }

    /// A finger-sized reach, in centimetres.
    fn slack(self) -> f32 {
        untrack(|| self.view().scale * 9.0).clamp(4.0, 30.0)
    }

    fn zoom_about(self, s: Point, k: f32) {
        untrack(|| {
            let (v, fit) = (self.view(), self.fit.get());
            let scale = (v.scale * k).clamp(fit.scale / 8.0, fit.scale);
            if scale >= fit.scale * 0.995 {
                return self.zoom.set(None);
            }
            let (w, h) = self.size.get();
            let under = self.to_plan(s);
            self.zoom.set(Some(View { center: under - (s - pt(w, h) * 0.5) * scale, scale }));
        });
    }

    fn piece_at(self, p: Point) -> Option<u32> {
        let live = self.app.live.get_untracked()?;
        let slack = self.slack() * 0.4;
        self.app.items.with_untracked(|items| {
            let hits = live.placements.iter().filter_map(|at| {
                let item = items.iter().find(|i| i.id == at.item)?;
                let on = item
                    .footprint(at.center, at.turn, at.tilted)
                    .any(|r| r.grown(slack).contains(p));
                on.then_some((draw::stacking(item.kind), item))
            });
            hits.max_by(|a, b| {
                let area = |i: &sqft_engine::Item| i.width * i.depth;
                a.0.cmp(&b.0).then(area(b.1).total_cmp(&area(a.1)))
            })
            .map(|(_, i)| i.id)
        })
    }

    fn down(self, e: &ev::PointerEvent) {
        if e.button() != 0 {
            return;
        }
        let s = self.screen(e);
        self.fingers.update_value(|f| {
            f.insert(e.pointer_id(), s);
        });
        if let Some(frame) = self.frame.get_untracked() {
            let _ = frame.set_pointer_capture(e.pointer_id());
        }
        let touching = self.fingers.with_value(|f| f.values().copied().collect::<Vec<_>>());
        if let [a, b, ..] = touching[..] {
            self.drawing.set(None);
            self.dragging.set(false);
            let v = untrack(|| self.view());
            return self.gesture.set_value(Gesture::Pinch {
                apart: a.distance(b).max(1.0),
                anchor: self.to_plan((a + b) * 0.5),
                scale: v.scale,
            });
        }
        let p = self.to_plan(s);
        let had_pop = self.pop.get_untracked().is_some();
        self.pop.set(None);
        let next = if self.app.editing.get_untracked() {
            self.edit_down(p, s)
        } else if let Some(id) = self.piece_at(p) {
            self.app.halt();
            self.app.selected.set(Some(id));
            let center = untrack(|| self.app.placement(id)).map_or(p, |at| at.center);
            Gesture::Piece { id, grip: p - center, start: s, moved: false }
        } else {
            let tap = self.app.selected.get_untracked().is_none() && !had_pop;
            self.app.selected.set(None);
            self.empty_down(s, tap)
        };
        self.gesture.set_value(next);
    }

    /// `tap`: a press without moving opens the room's menu.
    fn empty_down(self, from: Point, tap: bool) -> Gesture {
        match self.zoom.get_untracked() {
            Some(view) => Gesture::Pan { from, tap, view },
            None => Gesture::Swipe { from, tap },
        }
    }

    fn edit_down(self, p: Point, s: Point) -> Gesture {
        let app = self.app;
        let slack = self.slack();
        let found = app.plan.with_untracked(|plan| edit::hit(plan, p, slack * 0.6));
        match app.tool.get_untracked() {
            Tool::Select => {
                match found {
                    Some(Hit::Room(i)) => self.pop.set(Some(Pop::Room(i))),
                    Some(Hit::Opening(i)) => self.pop.set(Some(Pop::Opening(i))),
                    _ => {}
                }
                return self.empty_down(s, false);
            }
            Tool::Erase => {
                if let Some(hit) = found {
                    app.change_plan(|plan| edit::erase(plan, hit));
                }
            }
            Tool::Opening(kind) => {
                let new =
                    app.plan.with_untracked(|plan| edit::opening_at(plan, kind, p, slack * 2.0));
                if let Some(o) = new {
                    app.change_plan(|plan| {
                        plan.openings.push(o);
                        plan.find_rooms();
                    });
                }
            }
            Tool::Room | Tool::Wall | Tool::BuiltIn => {
                let at = app.plan.with_untracked(|plan| edit::snap(plan, p, None, slack));
                self.drawing.set(Some((at, at)));
                return Gesture::Draw(at);
            }
        }
        Gesture::None
    }

    fn moved(self, e: &ev::PointerEvent) {
        let s = self.screen(e);
        let known = self.fingers.try_update_value(|f| {
            let known = f.contains_key(&e.pointer_id());
            if known {
                f.insert(e.pointer_id(), s);
            }
            known
        });
        let p = self.to_plan(s);
        if known != Some(true) {
            if self.app.editing.get_untracked() {
                self.hover.set((e.pointer_type() == "mouse").then_some(p));
            }
            return;
        }
        match self.gesture.get_value() {
            Gesture::None | Gesture::Swipe { .. } => {}
            Gesture::Pan { from, view, .. } => {
                let center = view.center - (s - from) * view.scale;
                self.zoom.set(Some(View { center, ..view }));
            }
            Gesture::Pinch { apart, anchor, scale } => {
                let touching = self.fingers.with_value(|f| f.values().copied().collect::<Vec<_>>());
                let [a, b, ..] = touching[..] else { return };
                let fit = self.fit.get_untracked().scale;
                let scale = (scale * apart / a.distance(b).max(1.0)).clamp(fit / 8.0, fit);
                let (w, h) = self.size.get_untracked();
                let center = anchor - ((a + b) * 0.5 - pt(w, h) * 0.5) * scale;
                self.zoom.set((scale < fit * 0.99).then_some(View { center, scale }));
            }
            Gesture::Piece { id, grip, start, moved } => {
                if !moved && s.distance(start) < 5.0 {
                    return;
                }
                if !moved {
                    self.app.remember(Step::Alone);
                }
                self.dragging.set(true);
                self.gesture.set_value(Gesture::Piece { id, grip, start, moved: true });
                let to = self.settle(id, p - grip);
                self.app.move_piece(id, |at| at.center = to);
            }
            Gesture::Draw(from) => {
                let slack = self.slack();
                let tool = self.app.tool.get_untracked();
                let p = if tool == Tool::Wall { edit::square(from, p) } else { p };
                let to =
                    self.app.plan.with_untracked(|plan| edit::snap(plan, p, Some(from), slack));
                self.drawing.set(Some((from, to)));
            }
        }
    }

    /// Rounds to the inch and lines edges up with walls close by.
    fn settle(self, id: u32, center: Point) -> Point {
        let app = self.app;
        let Some(at) = untrack(|| app.placement(id)) else { return center };
        let Some(b) = app.items.with_untracked(|items| {
            items.iter().find(|i| i.id == id).map(|i| i.bounds(center, at.turn, at.tilted))
        }) else {
            return center;
        };
        app.plan.with_untracked(|plan| {
            let Some(room) = plan.room_at(center) else { return center };
            let corners = &plan.rooms[room].outline;
            let pull = |lo: f32, hi: f32, mid: f32, of: fn(&Point) -> f32| {
                let near = corners
                    .iter()
                    .map(of)
                    .flat_map(|c| [c - lo, c - hi])
                    .min_by(|a, b| a.abs().total_cmp(&b.abs()));
                match near.filter(|n| n.abs() < 9.0) {
                    Some(n) => mid + n,
                    None => (mid / INCH).round() * INCH,
                }
            };
            pt(pull(b.min.x, b.max.x, center.x, |p| p.x), pull(b.min.y, b.max.y, center.y, |p| p.y))
        })
    }

    fn up(self, e: &ev::PointerEvent) {
        let s = self.screen(e);
        let left = self
            .fingers
            .try_update_value(|f| {
                f.remove(&e.pointer_id());
                f.len()
            })
            .unwrap_or(0);
        let ended = self.gesture.get_value();
        self.gesture.set_value(Gesture::None);
        self.dragging.set(false);
        if let Gesture::Swipe { from, tap: true } | Gesture::Pan { from, tap: true, .. } = ended
            && left == 0
            && e.type_() == "pointerup"
            && s.distance(from) < 6.0
        {
            let at = self.to_plan(s);
            let room = self.app.plan.with_untracked(|plan| plan.room_at(at));
            if let Some(room) = room.filter(|&r| !self.app.inside(r).is_empty()) {
                self.pop.set(Some(Pop::Furnished { room, at }));
            }
            return;
        }
        match ended {
            Gesture::Swipe { from, .. } if left == 0 && !self.app.editing.get_untracked() => {
                let d = s - from;
                if d.x.abs() > 45.0 && d.x.abs() > d.y.abs() * 1.5 {
                    self.app.flip(if d.x < 0.0 { 1 } else { -1 });
                }
            }
            Gesture::Piece { moved: true, .. } => self.app.keep_move(),
            Gesture::Draw(_) => {
                let Some((a, b)) = self.drawing.get_untracked() else { return };
                self.drawing.set(None);
                let tool = self.app.tool.get_untracked();
                self.app.change_plan(|plan| {
                    match tool {
                        Tool::Room => edit::add_room(plan, a, b),
                        Tool::Wall => edit::add_wall(plan, a, b),
                        _ => edit::add_built_in(plan, a, b),
                    }
                    if tool != Tool::BuiltIn {
                        plan.find_rooms();
                    }
                });
            }
            _ => {}
        }
    }
}

/// On a phone the plan may have been scrolled out of sight.
pub(super) fn show_plan() {
    window().scroll_to_with_x_and_y(0.0, 0.0);
}

const PRINT_WIDTH: f32 = 590.0;

#[component]
pub(super) fn Stage() -> impl IntoView {
    let app = app();
    let size = RwSignal::new((0.0f32, 0.0f32));
    let fit = Memo::new(move |_| {
        let b = app.plan.with(plan_box);
        let (w, h) = size.get();
        let (side, top) = match (app.editing.get(), w < 600.0) {
            (true, true) => (34.0, 34.0),
            (false, true) => (12.0, 12.0),
            (_, false) => (62.0, if app.editing.get() { 44.0 } else { 26.0 }),
        };
        let scale = (b.width() / (w - 2.0 * side).max(40.0))
            .max(b.height() / (h - 2.0 * top).max(40.0))
            .max(0.05);
        View { center: b.center(), scale }
    });
    let stage = Stage {
        app,
        size,
        fit,
        zoom: RwSignal::new(None),
        hover: RwSignal::new(None),
        drawing: RwSignal::new(None),
        dragging: RwSignal::new(false),
        pop: RwSignal::new(None),
        gesture: StoredValue::new(Gesture::None),
        fingers: StoredValue::default(),
        frame: NodeRef::new(),
    };
    Effect::new(move |_| {
        let Some(frame) = stage.frame.get() else { return };
        let measured = frame.clone();
        let measure = move || {
            size.set((measured.client_width() as f32, measured.client_height() as f32));
        };
        let before = window_event_listener(ev::beforeprint, move |_| {
            let b = app.plan.with_untracked(plan_box);
            stage.zoom.set(None);
            size.set((PRINT_WIDTH, PRINT_WIDTH * b.height() / b.width()));
        });
        let after = window_event_listener(ev::afterprint, {
            let measure = measure.clone();
            move |_| measure()
        });
        on_cleanup(move || {
            before.remove();
            after.remove();
        });
        let measure = Closure::<dyn Fn()>::new(measure);
        if let Ok(watcher) = web_sys::ResizeObserver::new(measure.into_js_value().unchecked_ref()) {
            watcher.observe(&frame);
            let watcher = StoredValue::new_local(watcher);
            on_cleanup(move || {
                watcher.try_with_value(web_sys::ResizeObserver::disconnect);
            });
        }
    });
    Effect::new(move |_| {
        app.open.track();
        app.editing.track();
        stage.zoom.set(None);
        stage.pop.set(None);
        stage.hover.set(None);
    });
    Effect::new(move |_| {
        app.tool.track();
        app.plan.track();
        stage.hover.set(None);
        if !matches!(stage.pop.get_untracked(), Some(Pop::Room(_) | Pop::Opening(_))) {
            stage.pop.set(None);
        }
    });

    let frame = move || {
        let v = stage.view();
        let (c, (w, h)) = (stage.corner(v), size.get());
        format!("{:.2} {:.2} {:.2} {:.2}", c.x, c.y, (w * v.scale).max(1.0), (h * v.scale).max(1.0))
    };
    let plan = Memo::new(move |_| app.plan.with(draw::plan));
    let cursor = move || match (app.editing.get(), app.tool.get()) {
        (true, Tool::Select) | (false, _) => "",
        _ => "crosshair",
    };
    let wheel = move |e: ev::WheelEvent| {
        if !(e.ctrl_key() || e.meta_key()) {
            return;
        }
        e.prevent_default();
        let r = stage.frame.get_untracked().map(|f| f.get_bounding_client_rect());
        let (x, y) = r.map_or((0.0, 0.0), |r| (r.left(), r.top()));
        let s = pt(e.client_x() as f32 - x as f32, e.client_y() as f32 - y as f32);
        stage.zoom_about(s, (e.delta_y() as f32 * 0.002).exp());
    };
    let middle = move || {
        let (w, h) = size.get_untracked();
        pt(w / 2.0, h / 2.0)
    };
    let labelled = move || app.editing.get() || app.live.with(Option::is_none);
    view! {
        <div
            class="stage"
            class:zoomed=move || stage.zoom.get().is_some()
            node_ref=stage.frame
            style:cursor=cursor
            style=("--shape", move || app.plan.with(|p| {
                let b = plan_box(p);
                format!("{:.3}", b.height() / b.width())
            }))
            on:pointerdown=move |e| stage.down(&e)
            on:pointermove=move |e| stage.moved(&e)
            on:pointerup=move |e| stage.up(&e)
            on:pointercancel=move |e| stage.up(&e)
            on:pointerleave=move |_| stage.hover.set(None)
            on:wheel=wheel
        >
            <svg class="sheet-svg" class:dragging=stage.dragging viewBox=frame>
                <Show when=move || app.editing.get() && app.plan.with(|p| p.walls.is_empty())>
                    <rect
                        class="blank-page"
                        x=EMPTY.min.x
                        y=EMPTY.min.y
                        width=EMPTY.width()
                        height=EMPTY.height()
                    ></rect>
                    <Show when=move || stage.drawing.get().is_none()>
                        <text
                            class="room-name"
                            x=EMPTY.center().x
                            y=EMPTY.center().y
                            font-size=move || stage.view().scale * 17.0
                        >
                            "Drag here to draw your first room"
                        </text>
                    </Show>
                </Show>
                <g inner_html=plan></g>
                <Show when=move || !app.editing.get()>
                    <Names stage/>
                    <Pieces stage/>
                    <Gaps stage/>
                </Show>
                <Show when=labelled>
                    <Labels stage/>
                </Show>
                <Show when=move || app.editing.get()>
                    <Lengths stage/>
                    <Preview stage/>
                </Show>
            </svg>
            <Show when=move || !app.editing.get() && !stage.dragging.get()>
                <PieceMenu stage/>
            </Show>
            <Popover stage/>
            <div class="zoom" on:pointerdown=|e| e.stop_propagation()>
                <button aria-label="Zoom in" on:click=move |_| stage.zoom_about(middle(), 0.7)>
                    {icon(Icon::Plus)}
                </button>
                <button
                    aria-label="Zoom out"
                    disabled=move || stage.zoom.get().is_none()
                    on:click=move |_| stage.zoom_about(middle(), 1.0 / 0.7)
                >
                    {icon(Icon::Minus)}
                </button>
            </div>
        </div>
    }
}

#[component]
fn Pieces(stage: Stage) -> impl IntoView {
    let app = stage.app;
    let ordered = move || {
        let mut all = app.dressed.get();
        all.sort_by_key(|d| draw::stacking(d.item.kind));
        all
    };
    let key = |d: &Dressed| {
        let i = &d.item;
        (i.id, i.kind, i.width.to_bits(), i.depth.to_bits(), i.chaise_right, d.tone)
    };
    view! { <For each=ordered key=key children=move |d| view! { <Piece stage dressed=d/> }/> }
}

#[component]
fn Piece(stage: Stage, dressed: Dressed) -> impl IntoView {
    let app = stage.app;
    let Dressed { item, tone } = dressed;
    let (id, name) = (item.id, item.name.clone());
    let at = Memo::new(move |_| app.placement(id));
    let angle = StoredValue::new(None::<f32>);
    let resting = StoredValue::new(String::new());
    let transform = move || {
        let Some(p) = at.get() else { return resting.get_value() };
        let goal = p.degrees() as f32;
        let now = angle.get_value().unwrap_or(goal);
        let next = now + (goal - now + 180.0).rem_euclid(360.0) - 180.0;
        angle.set_value(Some(next));
        let t = format!("translate({:.2}px, {:.2}px) rotate({next}deg)", p.center.x, p.center.y);
        resting.set_value(t.clone());
        t
    };
    let label = move || {
        let room = at.get().and_then(|p| app.plan.with(|plan| plan.room_at(p.center)));
        let room = room.and_then(|i| app.room_names().get(i).cloned());
        let pinned = if app.is_pinned(id) { ", taped down" } else { "" };
        match room {
            Some(room) => format!("{name}, {room}{pinned}"),
            None => format!("{name}{pinned}"),
        }
    };
    let selected = move || app.selected.get() == Some(id);
    let (w, d) = (item.width, item.depth);
    let round = matches!(item.kind, Kind::Plant | Kind::Lamp);
    let tape = move || {
        let long = (w.min(d) * 0.5).clamp(12.0, 44.0);
        let inset = if round { w * 0.13 } else { 1.0 };
        let (x, y) = (w / 2.0 - inset, d / 2.0 - inset);
        [(-x, -y, -45.0), (x, -y, 45.0), (x, y, -45.0), (-x, y, 45.0)]
            .map(|(x, y, a)| {
                let (h, t) = (long / 2.0, long * 0.15);
                let d = format!(
                    "M{:.1} {:.1}L{h:.1} {:.1}l-1.6 {t:.1}l1.6 {t:.1}L{:.1} {t:.1}l1.6 {:.1}Z",
                    -h, -t, -t, -h, -t
                );
                view! { <path d=d transform=format!("translate({x} {y}) rotate({a})")></path> }
            })
            .collect_view()
    };
    view! {
        <g
            class="piece"
            class:away=move || at.get().is_none()
            class:selected=selected
            role="button"
            tabindex=move || if at.get().is_some() { "0" } else { "-1" }
            aria-label=label
            style:transform=transform
            on:focus=move |_| {
                if matches!(stage.gesture.get_value(), Gesture::None) && at.get_untracked().is_some() {
                    app.selected.set(Some(id));
                }
            }
        >
            <g inner_html=draw::furniture(&item, tone)></g>
            <Show when=selected>
                <rect
                    class="outline"
                    x=-w / 2.0 - 5.0
                    y=-d / 2.0 - 5.0
                    width=w + 10.0
                    height=d + 10.0
                    rx="5"
                    stroke-width=move || stage.view().scale * 2.5
                ></rect>
            </Show>
            <Show when=move || app.is_pinned(id)>
                <g class="tape">{tape()}</g>
            </Show>
        </g>
    }
}

/// Small room names wherever the furniture leaves space for them.
#[component]
fn Names(stage: Stage) -> impl IntoView {
    let app = stage.app;
    let names = Memo::new(move |old: Option<&Vec<(String, Point)>>| {
        if let (true, Some(old)) = (stage.dragging.get(), old) {
            return old.clone();
        }
        let scale = stage.view().scale;
        let Some(live) = app.live.get() else { return Vec::new() };
        let furniture = app.items.with(|items| {
            let of = |p: &sqft_engine::Placement| {
                let item = items.iter().find(|i| i.id == p.item)?;
                Some(item.bounds(p.center, p.turn, p.tilted))
            };
            live.placements.iter().filter_map(of).collect::<Vec<_>>()
        });
        app.plan.with(|plan| {
            let doors = plan.openings.iter().filter(|o| o.kind == OpeningKind::Door);
            let swings = doors.map(|o| {
                let way = (o.b - o.a).turned(if o.swings_right { 1 } else { 3 });
                Rect::around([o.a, o.b, o.a + way, o.b + way])
            });
            let taken: Vec<Rect> = furniture
                .iter()
                .chain(&plan.blocked)
                .copied()
                .chain(swings)
                .map(|r| r.grown(3.0 * scale))
                .collect();
            let place = |(room, name): (&sqft_engine::Room, String)| {
                let wide = name.chars().count() as f32 * 7.0 + 4.0;
                let at = draw::free_spot(room, &taken, (wide * scale, 15.0 * scale))?;
                (room.kind != RoomKind::Other).then_some((name, at))
            };
            plan.rooms.iter().zip(app.room_names()).filter_map(place).collect()
        })
    });
    move || {
        let scale = stage.view().scale;
        let text = |(name, at): (String, Point)| {
            view! {
                <text x=at.x y=at.y + 4.3 * scale font-size=12.5 * scale>
                    {name}
                </text>
            }
        };
        view! { <g class="names">{names.get().into_iter().map(text).collect_view()}</g> }
    }
}

/// How far the selected piece is from what surrounds it.
#[component]
fn Gaps(stage: Stage) -> impl IntoView {
    let app = stage.app;
    let gap = move |g: Gap| {
        let scale = stage.view().scale;
        let text = app.units.get().size(g.length());
        let (from, to) = (g.from, g.to);
        let tick = (to - from).unit().turned(1) * (4.0 * scale);
        let end = |p: Point| {
            let (a, b) = (p + tick, p - tick);
            format!("M{} {}L{} {}", a.x, a.y, b.x, b.y)
        };
        let (wide, high) = ((text.chars().count() as f32 * 7.2 + 8.0) * scale, 19.0 * scale);
        let level = (to.y - from.y).abs() < 0.1;
        let room = if level { wide } else { high } + 8.0 * scale;
        let aside = match (g.length() < room, level) {
            (false, _) => pt(0.0, 0.0),
            (true, true) => pt(0.0, high * 0.5 + 6.0 * scale),
            (true, false) => pt(wide * 0.5 + 6.0 * scale, 0.0),
        };
        let at = (from + to) * 0.5 + aside;
        view! {
            <g class="gap" class:tight=g.tight>
                <path
                    stroke-width=1.5 * scale
                    d=format!("M{} {}L{} {}{}{}", from.x, from.y, to.x, to.y, end(from), end(to))
                ></path>
                <rect
                    x=at.x - wide / 2.0
                    y=at.y - high / 2.0
                    width=wide
                    height=high
                    rx=4.0 * scale
                ></rect>
                <text x=at.x y=at.y + 4.4 * scale font-size=12.5 * scale>
                    {text}
                </text>
            </g>
        }
    };
    move || {
        let id = app.selected.get()?;
        Some(app.gaps(id).into_iter().map(gap).collect_view())
    }
}

#[component]
fn PieceMenu(stage: Stage) -> impl IntoView {
    let app = stage.app;
    move || {
        let id = app.selected.get()?;
        let at = app.placement(id)?;
        let item = app.items.with(|all| all.iter().find(|i| i.id == id).cloned())?;
        let b = item.bounds(at.center, at.turn, at.tilted);
        let (w, _) = stage.size.get();
        let above = stage.to_screen(pt(at.center.x, b.min.y));
        let below = stage.to_screen(pt(at.center.x, b.max.y));
        let y = if above.y > 62.0 { above.y - 56.0 } else { below.y + 14.0 };
        let half = 118.0f32.min(w / 2.0);
        let x = above.x.clamp(half + 6.0, (w - half - 6.0).max(half + 6.0));
        let pinned = app.is_pinned(id);
        Some(view! {
            <div
                class="piece-menu"
                style:left=format!("{x:.0}px")
                style:top=format!("{y:.0}px")
                on:pointerdown=|e| e.stop_propagation()
            >
                <button on:click=move |_| app.turn(id) title="R">
                    {icon(Icon::Turn)}
                    "Turn"
                </button>
                <button
                    aria-pressed=pinned.to_string()
                    on:click=move |_| app.toggle_pin(id)
                    title="P"
                >
                    {icon(Icon::Tape)}
                    {if pinned { "Untape" } else { "Tape down" }}
                </button>
            </div>
        })
    }
}

#[component]
fn Labels(stage: Stage) -> impl IntoView {
    let app = stage.app;
    move || {
        let scale = stage.view().scale;
        let units = app.units.get();
        app.plan.with(|plan| {
            plan.rooms
                .iter()
                .map(|room| {
                    let at = draw::label_spot(plan, room);
                    let b = room.bounds();
                    let wide = b.width() / scale;
                    let name = match room.kind {
                        RoomKind::Other => "Name this room",
                        k => k.label(),
                    };
                    let size = (wide * 0.92 / (name.len() as f32 * 0.55)).min(15.0);
                    let dims =
                        format!("{} × {}", units.length(b.width()), units.length(b.height()));
                    let small = (wide * 0.92 / (dims.chars().count() as f32 * 0.5)).min(12.5);
                    let both = small >= 8.5 && b.height() / scale > 44.0;
                    let lift = if both { size * -0.15 } else { size * 0.35 };
                    view! {
                        <g class="room-label" class:unnamed=room.kind == RoomKind::Other>
                            {(size >= 7.5)
                                .then(|| {
                                    view! {
                                        <text
                                            class="room-name"
                                            x=at.x
                                            y=at.y + lift * scale
                                            font-size=size * scale
                                            stroke-width=4.0 * scale
                                        >
                                            {name}
                                        </text>
                                    }
                                })}
                            {both
                                .then(|| {
                                    view! {
                                        <text
                                            class="room-size"
                                            x=at.x
                                            y=at.y + (lift + 16.0) * scale
                                            font-size=small * scale
                                            stroke-width=4.0 * scale
                                        >
                                            {dims}
                                        </text>
                                    }
                                })}
                        </g>
                    }
                })
                .collect_view()
        })
    }
}

/// Overall lengths along the top and left, with the slanted ticks of a drafted plan.
#[component]
fn Lengths(stage: Stage) -> impl IntoView {
    let app = stage.app;
    move || {
        let scale = stage.view().scale;
        if app.plan.with(|p| p.walls.is_empty()) {
            return None;
        }
        let b = app.plan.with(plan_box);
        let off = 17.0 * scale;
        let tick = 5.0 * scale;
        let line = |a: Point, z: Point, angle: f32| {
            let mid = (a + z) * 0.5;
            let long = a.distance(z);
            let text = app.units.get().length(long);
            let width = (text.chars().count() as f32 * 7.4 + 18.0) * scale;
            let slash =
                |p: Point| format!("M{} {}L{} {}", p.x - tick, p.y + tick, p.x + tick, p.y - tick);
            let open = move |e: ev::Event| {
                e.stop_propagation();
                stage.pop.set(Some(Pop::Length { now: long, at: mid }));
            };
            view! {
                <path
                    class="length-line"
                    stroke-width=scale
                    d=format!("M{} {}L{} {}{}{}", a.x, a.y, z.x, z.y, slash(a), slash(z))
                ></path>
                <g
                    class="length"
                    role="button"
                    tabindex="0"
                    aria-label=format!("Length {text}. Change")
                    transform=format!("translate({} {}) rotate({angle})", mid.x, mid.y)
                    on:pointerdown=|e| e.stop_propagation()
                    on:click=move |e| open(e.into())
                    on:keydown=move |e| {
                        if matches!(e.key().as_str(), "Enter" | " ") {
                            e.prevent_default();
                            open(e.into());
                        }
                    }
                >
                    <rect
                        x=-width / 2.0
                        y=-12.0 * scale
                        width=width
                        height=24.0 * scale
                        rx=5.0 * scale
                        stroke-width=scale
                    ></rect>
                    <text y=4.6 * scale font-size=13.0 * scale>
                        {text.clone()}
                    </text>
                </g>
            }
        };
        let top = b.min.y - off;
        let left = b.min.x - off;
        Some((
            line(pt(b.min.x, top), pt(b.max.x, top), 0.0),
            line(pt(left, b.min.y), pt(left, b.max.y), -90.0),
        ))
    }
}

fn band(a: Point, b: Point, half: f32) -> String {
    let n = (b - a).unit().turned(1) * half;
    draw::polygon(&[a + n, b + n, b - n, a - n])
}

/// What a click would do, before it is made.
#[component]
fn Preview(stage: Stage) -> impl IntoView {
    let app = stage.app;
    let hovered = move || {
        let p = stage.hover.get()?;
        let slack = stage.view().scale * 9.0;
        app.plan.with(|plan| match app.tool.get() {
            Tool::Erase => {
                let points = match edit::hit(plan, p, slack * 0.6)? {
                    Hit::Room(_) => return None,
                    Hit::Wall(i, a, b) => band(a, b, plan.walls[i].thickness / 2.0 + 2.0),
                    Hit::Opening(i) => band(plan.openings[i].a, plan.openings[i].b, 10.0),
                    Hit::BuiltIn(i) => {
                        let b = plan.blocked[i];
                        let (c, half) = (b.center(), b.height() / 2.0);
                        band(pt(b.min.x, c.y), pt(b.max.x, c.y), half)
                    }
                };
                Some(view! { <polygon class="going" points=points></polygon> }.into_any())
            }
            Tool::Opening(kind) => {
                let o: Opening = edit::opening_at(plan, kind, p, slack * 2.0)?;
                let thick = edit::wall_thickness(plan);
                let points = band(o.a, o.b, thick / 2.0 + 2.0);
                Some(
                    view! {
                        <polygon class="coming" points=points></polygon>
                        <g inner_html=draw::opening(&o, thick)></g>
                    }
                    .into_any(),
                )
            }
            _ => None,
        })
    };
    let drawn = move || {
        let (a, b) = stage.drawing.get()?;
        let scale = stage.view().scale;
        let units = app.units.get();
        let r = Rect::around([a, b]);
        let thick = app.plan.with(edit::wall_thickness);
        let label = |p: Point, text: String| {
            view! {
                <text
                    class="room-name"
                    x=p.x
                    y=p.y
                    font-size=14.0 * scale
                    stroke-width=5.0 * scale
                >
                    {text}
                </text>
            }
        };
        let (shape, text) = match app.tool.get() {
            Tool::Wall => {
                let w = Wall { a, b, thickness: thick };
                let points = band(w.a, w.b, thick / 2.0);
                (
                    view! { <polygon class="drawn" points=points></polygon> }.into_any(),
                    units.length(a.distance(b)),
                )
            }
            tool => {
                let class = if tool == Tool::Room { "drawn-room" } else { "coming" };
                let line = if tool == Tool::Room { thick } else { 1.5 * scale };
                (
                    view! {
                        <rect
                            class=class
                            x=r.min.x
                            y=r.min.y
                            width=r.width()
                            height=r.height()
                            stroke-width=line
                        ></rect>
                    }
                    .into_any(),
                    format!("{} × {}", units.length(r.width()), units.length(r.height())),
                )
            }
        };
        let spot = if app.tool.get() == Tool::Wall {
            (a + b) * 0.5 - pt(0.0, 14.0 * scale)
        } else {
            r.center()
        };
        (a.distance(b) > 5.0).then(|| (shape, label(spot, text)))
    };
    view! {
        <g class="preview">{hovered} {drawn}</g>
    }
}

#[component]
fn Popover(stage: Stage) -> impl IntoView {
    let app = stage.app;
    let place = move |p: Point| {
        let (w, h) = stage.size.get();
        let s = stage.to_screen(p);
        let half = 150.0f32.min(w / 2.0 - 8.0);
        let x = s.x.clamp(half + 8.0, (w - half - 8.0).max(half + 8.0));
        let up = s.y > h * 0.55;
        (x, if up { h - s.y + 18.0 } else { s.y + 18.0 }, up)
    };
    move || {
        let pop = stage.pop.get()?;
        let anchor = match pop {
            Pop::Length { at, .. } | Pop::Furnished { at, .. } => at,
            Pop::Room(i) => app.plan.with(|p| p.rooms.get(i).map(|r| draw::label_spot(p, r)))?,
            Pop::Opening(i) => app.plan.with(|p| p.openings.get(i).map(|o| (o.a + o.b) * 0.5))?,
        };
        let (x, mut y, up) = place(anchor);
        if let Pop::Opening(i) = pop {
            let long = app.plan.with(|p| p.openings.get(i).map_or(0.0, |o| o.a.distance(o.b)));
            y += long / stage.view().scale;
        }
        let tall = match pop {
            Pop::Room(_) => 380.0,
            Pop::Furnished { .. } => 120.0,
            _ => 220.0,
        };
        y = y.min(stage.size.get().1 - tall).max(8.0);
        let inside = match pop {
            Pop::Room(i) => view! { <RoomPop stage index=i/> }.into_any(),
            Pop::Opening(i) => view! { <OpeningPop stage index=i/> }.into_any(),
            Pop::Furnished { room, .. } => view! { <FurnishedPop stage room/> }.into_any(),
            Pop::Length { now, .. } => view! { <LengthPop stage now/> }.into_any(),
        };
        Some(view! {
            <div
                class="pop"
                role="dialog"
                aria-label=if matches!(pop, Pop::Furnished { .. }) { "Change room" } else { "Change plan" }
                style:left=format!("{x:.0}px")
                style:top=if up { "auto".to_owned() } else { format!("{y:.0}px") }
                style:bottom=if up { format!("{y:.0}px") } else { "auto".to_owned() }
                on:pointerdown=|e| e.stop_propagation()
                on:keydown=move |e| {
                    if e.key() == "Escape" {
                        stage.pop.set(None);
                    }
                }
            >
                {inside}
            </div>
        })
    }
}

#[component]
fn RoomPop(stage: Stage, index: usize) -> impl IntoView {
    let app = stage.app;
    let kind = move || app.plan.with(|p| p.rooms.get(index).map(|r| r.kind));
    let sides = app
        .plan
        .with_untracked(|p| p.rooms.get(index).map(|r| (r.bounds().width(), r.bounds().height())))
        .unwrap_or_default();
    view! {
        <h3>"What is this room?"</h3>
        <div class="chips">
            {RoomKind::ALL
                .map(|k| {
                    view! {
                        <button
                            class="chip"
                            aria-pressed=move || (kind() == Some(k)).to_string()
                            on:click=move |_| {
                                app.change_plan(|p| p.rooms[index].kind = k);
                                stage.pop.set(None);
                            }
                        >
                            {if k == RoomKind::Other { "Other" } else { k.label() }}
                        </button>
                    }
                })
                .collect_view()}
        </div>
        <div class="lengths">
            <LengthInput stage label="Width" now=sides.0/>
            <LengthInput stage label="Length" now=sides.1/>
        </div>
        <p class="hint">"Changing a length resizes the whole plan to match."</p>
    }
}

#[component]
fn FurnishedPop(stage: Stage, room: usize) -> impl IntoView {
    let app = stage.app;
    let ids = app.inside(room);
    let name = app.room_names().get(room).cloned();
    let taped = untrack(|| ids.iter().all(|&id| app.is_pinned(id)));
    view! {
        <h3>{name}</h3>
        <div class="row">
            <button
                class="quiet"
                disabled=taped
                on:click=move |_| {
                    stage.pop.set(None);
                    app.shuffle_room(room);
                }
            >
                {icon(Icon::Shuffle)}
                "Shuffle this room"
            </button>
            <button
                class="quiet"
                on:click=move |_| {
                    stage.pop.set(None);
                    app.tape_all(&ids, !taped);
                }
            >
                {icon(Icon::Tape)}
                {if taped { "Untape all" } else { "Tape all" }}
            </button>
        </div>
    }
}

#[component]
fn LengthPop(stage: Stage, now: f32) -> impl IntoView {
    view! {
        <h3>"What is the true length?"</h3>
        <LengthInput stage label="Wall to wall" now focus=true/>
        <p class="hint">"The whole plan resizes to match."</p>
    }
}

#[component]
fn LengthInput(
    stage: Stage,
    label: &'static str,
    now: f32,
    #[prop(optional)] focus: bool,
) -> impl IntoView {
    let app = stage.app;
    let wrong = RwSignal::new(false);
    let node = NodeRef::<html::Input>::new();
    if focus {
        Effect::new(move |_| {
            if let Some(input) = node.get() {
                request_animation_frame(move || {
                    let _ = input.focus();
                    input.select();
                });
            }
        });
    }
    let submit = move |e: ev::SubmitEvent| {
        e.prevent_default();
        let typed = node.get_untracked().map_or_default(|i| i.value());
        match app.units.get_untracked().parse_length(&typed) {
            Some(cm) if (20.0..10_000.0).contains(&cm) => {
                stage.pop.set(None);
                if (cm - now).abs() > 0.6 {
                    app.rescale(cm / now);
                }
            }
            _ => wrong.set(true),
        }
    };
    view! {
        <form class="length-form" on:submit=submit>
            <label>
                <span>{label}</span>
                <input
                    node_ref=node
                    autocomplete="off"
                    aria-invalid=move || wrong.get().to_string()
                    prop:value=move || app.units.get().length(now)
                />
            </label>
            <button class="quiet">"Set"</button>
        </form>
        <Show when=move || wrong.get()>
            <p class="wrong" role="alert">"Type a length such as 12' 4\" or 376 cm."</p>
        </Show>
    }
}

#[component]
fn OpeningPop(stage: Stage, index: usize) -> impl IntoView {
    let app = stage.app;
    let first = app.plan.with_untracked(|p| p.openings.get(index).copied());
    let kind = first.map(|o| o.kind);
    let title = match kind {
        Some(OpeningKind::Door) => "Door",
        Some(OpeningKind::Sliding) => "Sliding door",
        Some(OpeningKind::Window) => "Window",
        _ => "Opening",
    };
    let resize = move |k: f32| {
        app.change_plan(|p| {
            let o = &mut p.openings[index];
            let width = (o.a.distance(o.b) + k).clamp(45.0, 400.0);
            edit::resize_opening(o, width);
            p.find_rooms();
        });
    };
    view! {
        <h3>
            {title}
            {move || {
                let width = app.plan.with(|p| p.openings.get(index).map(|o| o.a.distance(o.b)));
                width.map(|w| format!(", {}", app.units.get().size(w)))
            }}
        </h3>
        <div class="row">
            {(kind == Some(OpeningKind::Door))
                .then(|| {
                    view! {
                        <button
                            class="quiet"
                            on:click=move |_| app.change_plan(|p| edit::flip(&mut p.openings[index]))
                        >
                            {icon(Icon::Turn)}
                            "Flip"
                        </button>
                    }
                })}
            <button class="quiet" on:click=move |_| resize(-4.0 * INCH)>"Narrower"</button>
            <button class="quiet" on:click=move |_| resize(4.0 * INCH)>"Wider"</button>
            <button
                class="quiet"
                on:click=move |_| {
                    stage.pop.set(None);
                    app.change_plan(|p| edit::erase(p, Hit::Opening(index)));
                }
            >
                {icon(Icon::Trash)}
                "Remove"
            </button>
        </div>
    }
}

use crate::{
    engine::{Problem, difference, pick_varied},
    image::Picture,
    protocol::{FromSolver, FromVision, Look, ToSolver},
    state::{App, Seeing},
};
use js_sys::{Array, Uint8Array};
use leptos::prelude::*;
use sqft_engine::{Item, Layout};
use std::{cell::RefCell, rc::Rc, time::Duration};
use wasm_bindgen::prelude::*;
use web_sys::{MessageEvent, Worker};

const VARIATIONS: usize = 6;
const REFRESH_MS: u64 = 500;
const SHORTEST_MS: f64 = 2_000.0;
const LONGEST_MS: f64 = 10_000.0;
/// The search ends once the best score has not risen for this long.
const QUIET_MS: f64 = 1_500.0;
const RISE: f32 = 0.25;
/// Enough finished layouts to pick different ones from.
const PLENTY: usize = 3 * VARIATIONS;

#[derive(Default)]
struct Queue {
    ready: bool,
    waiting: Vec<JsValue>,
}

/// Holds messages back until the worker says it is listening.
struct Hand {
    worker: Worker,
    queue: Rc<RefCell<Queue>>,
}

impl Hand {
    fn new(
        script: &str,
        receive: impl Fn(String) + 'static,
        fail: impl Fn() + 'static,
    ) -> Option<Self> {
        let worker = Worker::new(script).ok()?;
        let broken = Closure::<dyn Fn()>::new(fail);
        worker.set_onerror(Some(broken.into_js_value().unchecked_ref()));
        let queue = Rc::<RefCell<Queue>>::default();
        let handler = Closure::<dyn Fn(MessageEvent)>::new({
            let (worker, queue) = (worker.clone(), Rc::clone(&queue));
            move |e: MessageEvent| {
                let Some(text) = e.data().as_string() else { return };
                if text != "ready" {
                    return receive(text);
                }
                let mut q = queue.borrow_mut();
                q.ready = true;
                for m in q.waiting.drain(..) {
                    let _ = worker.post_message(&m);
                }
            }
        });
        worker.set_onmessage(Some(handler.into_js_value().unchecked_ref()));
        Some(Self { worker, queue })
    }

    fn send(&self, message: JsValue) {
        let mut q = self.queue.borrow_mut();
        if q.ready {
            let _ = self.worker.post_message(&message);
        } else {
            q.waiting.push(message);
        }
    }

    fn tell(&self, message: &ToSolver) {
        if let Ok(json) = serde_json::to_string(message) {
            self.send(JsValue::from_str(&json));
        }
    }
}

#[derive(Default)]
pub struct Pool {
    hands: Vec<Hand>,
    found: Vec<Vec<Layout>>,
    lost: usize,
    run: u32,
    started: f64,
    best: f32,
    rose: f64,
    /// Set while only one room is being rearranged.
    room: Option<RoomTask>,
}

pub struct RoomTask {
    pub room: usize,
    /// A piece that belongs to the room without standing in it.
    pub also: Option<u32>,
    pub before: Layout,
    pub moving: Vec<Item>,
    pub aim: Aim,
}

pub enum Aim {
    /// Get rid of the note with this text by moving only the piece it is about and its partners.
    FixNear(String),
    /// The same by moving the whole room.
    Fix(String),
    Another,
}

/// Points a fix may cost elsewhere.
const WORTH_FIXING: f32 = 4.0;
/// A room is not rearranged into something this much worse than the best way found.
const WORSE: f32 = 12.0;

impl RoomTask {
    fn choose(&self, found: Vec<Layout>) -> Result<Layout, &'static str> {
        let moving = Problem { items: self.moving.clone(), ..Problem::default() };
        let changed = |l: &Layout| difference(&moving, &self.before, l);
        match &self.aim {
            Aim::FixNear(note) | Aim::Fix(note) => {
                let value = |l: &Layout| l.score.total - 10.0 * changed(l);
                found
                    .into_iter()
                    .filter(|l| l.score.notes.iter().all(|n| n.text != *note))
                    .filter(|l| l.score.total > self.before.score.total - WORTH_FIXING)
                    .max_by(|a, b| value(a).total_cmp(&value(b)))
                    .ok_or("Moving things within this room does not fix that.")
            }
            Aim::Another => {
                let best = found.iter().map(|l| l.score.total).fold(f32::MIN, f32::max);
                let other = |l: &Layout| l.score.total > best - WORSE && changed(l) > 0.2;
                let found = found.into_iter().filter(other).collect();
                let mut picked = pick_varied(&moving, found, VARIATIONS);
                let at = js_sys::Math::random() * picked.len() as f64;
                (!picked.is_empty())
                    .then(|| picked.swap_remove(at as usize))
                    .ok_or("No other good way to arrange this room turned up.")
            }
        }
    }
}

pub fn start(app: App) {
    start_with(app, &app.problem(), None);
    app.chosen.set(0);
}

pub fn start_room(app: App, problem: &Problem, task: RoomTask) {
    start_with(app, problem, Some(task));
}

fn start_with(app: App, problem: &Problem, room: Option<RoomTask>) {
    stop(app);
    if problem.items.is_empty() || problem.plan.rooms.is_empty() {
        return;
    }
    let seed = js_sys::Date::now() as u64;
    app.pool.update_value(|pool| {
        if pool.hands.is_empty() {
            pool.lost = 0;
            let cores = window().navigator().hardware_concurrency() as usize;
            pool.hands = (0..cores.saturating_sub(1).clamp(1, 8))
                .filter_map(|i| {
                    let hear = move |text: String| receive(app, i, &text);
                    Hand::new("worker.js?solver", hear, move || lose(app))
                })
                .collect();
        }
        pool.run += 1;
        pool.room = room;
        pool.started = js_sys::Date::now();
        (pool.best, pool.rose) = (f32::MIN, pool.started);
        pool.found = vec![Vec::new(); pool.hands.len()];
        for (i, hand) in pool.hands.iter().enumerate() {
            hand.tell(&ToSolver::Start {
                run: pool.run,
                seed: seed.wrapping_mul(31).wrapping_add(i as u64),
                problem: Box::new(problem.clone()),
            });
        }
    });
    app.stuck.set(false);
    app.busy.set(true);
    let run = app.pool.with_value(|p| p.run);
    follow(app, run);
}

fn follow(app: App, run: u32) {
    let look = move || {
        if !app.pool.with_value(|p| p.run == run) || !app.busy.get_untracked() {
            return;
        }
        if app.pool.with_value(|p| p.room.is_none()) {
            refresh(app, run);
        }
        if app.pool.try_update_value(Pool::settled) != Some(true) {
            return follow(app, run);
        }
        let found = app.pool.try_update_value(|p| Some((p.room.take()?, p.found.concat())));
        let Some((task, found)) = found.flatten() else { return stop(app) };
        let whole = found.iter().filter(|l| l.left_out.is_empty());
        let scored = whole.map(|l| app.score(&l.placements)).collect();
        let choice = task.choose(scored);
        let early = app.pool.with_value(|p| js_sys::Date::now() - p.started < LONGEST_MS);
        if choice.is_err() && matches!(task.aim, Aim::Another) && early {
            app.pool.update_value(|p| p.room = Some(task));
            return follow(app, run);
        }
        stop(app);
        match (choice, task.aim) {
            (Err(_), Aim::FixNear(note)) => app.rearrange(task.room, task.also, Aim::Fix(note)),
            (found, _) => app.settle_room(found),
        }
    };
    set_timeout(look, Duration::from_millis(REFRESH_MS));
}

impl Pool {
    fn settled(&mut self) -> bool {
        let value = |l: &Layout| l.score.total - 100.0 * l.left_out.len() as f32;
        let best = self.found.iter().flatten().map(value).fold(f32::MIN, f32::max);
        let now = js_sys::Date::now();
        if best > self.best + RISE {
            (self.best, self.rose) = (best, now);
        }
        let count = self.found.iter().map(Vec::len).sum::<usize>();
        let long = now - self.started;
        // One room has far fewer ways to be arranged.
        let (part, plenty) = match self.room.as_ref().map(|r| &r.aim) {
            None => (1.0, PLENTY),
            Some(Aim::Another) => (0.5, 2 * PLENTY),
            Some(_) => (0.5, 1),
        };
        let quiet = now - self.rose > part * QUIET_MS && long > part * SHORTEST_MS;
        count > 0 && (quiet && count >= plenty || long > part * LONGEST_MS)
    }
}

/// Gives up once no solver is left. The next try starts new ones.
fn lose(app: App) {
    let none_left = app.pool.try_update_value(|pool| {
        pool.lost += 1;
        pool.lost >= pool.hands.len()
    });
    if none_left == Some(true) {
        app.pool.update_value(|pool| pool.hands.drain(..).for_each(|h| h.worker.terminate()));
        app.busy.set(false);
        app.stuck.set(true);
    }
}

pub fn stop(app: App) {
    if app.busy.get_untracked() {
        app.busy.set(false);
        app.pool.with_value(|p| p.hands.iter().for_each(|h| h.tell(&ToSolver::Stop)));
    }
}

fn receive(app: App, from: usize, text: &str) {
    let Ok(news) = serde_json::from_str::<FromSolver>(text) else { return };
    app.pool.update_value(|pool| {
        if news.run == pool.run {
            pool.found[from] = news.layouts;
        }
    });
}

fn refresh(app: App, run: u32) {
    let found = app.pool.with_value(|p| (p.run == run).then(|| p.found.concat()));
    let Some(found) = found.filter(|f| !f.is_empty() && app.busy.get_untracked()) else { return };
    let mut picked = pick_varied(&app.problem(), found, VARIATIONS);
    picked.sort_by(|a, b| {
        a.left_out.len().cmp(&b.left_out.len()).then(b.score.total.total_cmp(&a.score.total))
    });
    app.live.set(picked.first().cloned());
    app.layouts.set(picked);
}

#[derive(Default)]
pub struct Eyes(Option<Hand>);

pub fn look(app: App, what: Look, picture: &Picture) {
    app.seeing.set(Seeing::Thinking);
    app.eyes.update_value(|eyes| {
        if eyes.0.is_none() {
            let fail = move || {
                app.eyes.update_value(|eyes| eyes.0 = None);
                app.seeing.set(Seeing::Failed(
                    "The picture reader could not load. Check your connection and try again."
                        .into(),
                ));
            };
            eyes.0 = Hand::new("worker.js?vision", move |text| see(app, &text), fail);
        }
        let Some(hand) = &eyes.0 else { return };
        let what = serde_json::to_string(&what).unwrap_or_default();
        hand.send(
            Array::of5(
                &what.into(),
                &picture.width.into(),
                &picture.height.into(),
                &Uint8Array::from(&picture.pixels[..]),
                &Uint8Array::from(&picture.file[..]),
            )
            .into(),
        );
    });
}

fn see(app: App, text: &str) {
    match serde_json::from_str(text) {
        Ok(FromVision::Fetching(part)) => app.seeing.set(Seeing::Fetching(part)),
        Ok(FromVision::Thinking) => app.seeing.set(Seeing::Thinking),
        Ok(FromVision::Failed(why)) => app.seeing.set(Seeing::Failed(why)),
        Ok(FromVision::Things(found)) => {
            app.seeing.set(Seeing::Idle);
            app.found.set(Some(found));
        }
        Ok(FromVision::Plan { plan, sure }) => {
            app.seeing.set(Seeing::Idle);
            let picture = app.picture.get_untracked();
            app.begin("My place", *plan);
            app.picture.set(picture);
            app.unsure.set(!sure);
            app.edit(crate::edit::Tool::Select);
        }
        Err(_) => {}
    }
}

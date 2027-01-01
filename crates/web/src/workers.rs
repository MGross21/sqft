use crate::{
    engine::pick_varied,
    image::Picture,
    protocol::{FromSolver, FromVision, Look, ToSolver},
    state::{App, Seeing},
};
use js_sys::{Array, Uint8Array};
use leptos::prelude::*;
use sqft_engine::Layout;
use std::{cell::RefCell, rc::Rc, time::Duration};
use wasm_bindgen::prelude::*;
use web_sys::{MessageEvent, Worker};

const VARIATIONS: usize = 6;
const SEARCH_MS: u64 = 5_000;
const REFRESH_MS: u64 = 600;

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
}

pub fn start(app: App) {
    stop(app);
    let problem = app.problem();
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
    app.chosen.set(0);
    let run = app.pool.with_value(|p| p.run);
    for beat in 1..=SEARCH_MS / REFRESH_MS {
        set_timeout(move || refresh(app, run), Duration::from_millis(beat * REFRESH_MS));
    }
    finish_later(app, run, SEARCH_MS);
}

fn finish_later(app: App, run: u32, after: u64) {
    let finish = move || {
        let (current, empty) =
            app.pool.with_value(|p| (p.run == run, p.found.iter().all(Vec::is_empty)));
        if !current || !app.busy.get_untracked() {
            return;
        }
        if empty {
            return finish_later(app, run, 500);
        }
        refresh(app, run);
        stop(app);
    };
    set_timeout(finish, Duration::from_millis(after));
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

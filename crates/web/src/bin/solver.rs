use js_sys::Function;
use sqft_web::{
    engine::Solver,
    protocol::{FromSolver, ToSolver},
};
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::prelude::*;
use web_sys::{DedicatedWorkerGlobalScope, MessageEvent};

const SLICE_MS: f64 = 30.0;
const REPORT_MS: f64 = 350.0;

struct Job {
    run: u32,
    solver: Solver,
    reported: f64,
}

fn main() {
    let scope: DedicatedWorkerGlobalScope = js_sys::global().unchecked_into();
    let job: Rc<RefCell<Option<Job>>> = Rc::default();
    let ticking = Rc::new(std::cell::Cell::new(false));

    let tick: Rc<RefCell<Option<Function>>> = Rc::default();
    let work = Closure::<dyn Fn()>::new({
        let (scope, job, tick, ticking) =
            (scope.clone(), Rc::clone(&job), Rc::clone(&tick), Rc::clone(&ticking));
        move || {
            let mut slot = job.borrow_mut();
            let Some(job) = slot.as_mut() else { return ticking.set(false) };
            let start = js_sys::Date::now();
            while js_sys::Date::now() - start < SLICE_MS {
                job.solver.run(200);
            }
            if js_sys::Date::now() - job.reported > REPORT_MS {
                job.reported = js_sys::Date::now();
                post(&scope, &FromSolver { run: job.run, layouts: job.solver.layouts() });
            }
            later(&scope, tick.borrow().as_ref());
        }
    });
    *tick.borrow_mut() = Some(work.into_js_value().unchecked_into());

    let receive = Closure::<dyn Fn(MessageEvent)>::new({
        let scope = scope.clone();
        move |e: MessageEvent| {
            let Some(text) = e.data().as_string() else { return };
            match serde_json::from_str(&text) {
                Ok(ToSolver::Start { run, seed, problem }) => {
                    let solver = Solver::new(&problem, seed);
                    *job.borrow_mut() = Some(Job { run, solver, reported: js_sys::Date::now() });
                    if !ticking.replace(true) {
                        later(&scope, tick.borrow().as_ref());
                    }
                }
                _ => *job.borrow_mut() = None,
            }
        }
    });
    scope.set_onmessage(Some(receive.into_js_value().unchecked_ref()));
    let _ = scope.post_message(&JsValue::from_str("ready"));
}

fn later(scope: &DedicatedWorkerGlobalScope, tick: Option<&Function>) {
    if let Some(f) = tick {
        let _ = scope.set_timeout_with_callback(f);
    }
}

fn post(scope: &DedicatedWorkerGlobalScope, message: &FromSolver) {
    if let Ok(json) = serde_json::to_string(message) {
        let _ = scope.post_message(&JsValue::from_str(&json));
    }
}

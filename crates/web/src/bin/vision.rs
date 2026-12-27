use image::{RgbImage, RgbaImage, buffer::ConvertBuffer as _};
use js_sys::{Array, Uint8Array};
use sqft_web::{
    engine::{PHOTO_MODELS, PLAN_MODELS, Photographer, PlanReader},
    protocol::{FromVision, Look},
};
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    Cache, DedicatedWorkerGlobalScope, MessageEvent, ReadableStreamDefaultReader, Response,
};

#[derive(Default)]
struct Eyes {
    plans: Option<Rc<PlanReader>>,
    photos: Option<Rc<Photographer>>,
}

fn main() {
    let eyes: Rc<RefCell<Eyes>> = Rc::default();
    let receive = Closure::<dyn Fn(MessageEvent)>::new(move |e: MessageEvent| {
        let eyes = Rc::clone(&eyes);
        spawn_local(async move {
            let answer = look(&eyes, &Array::from(&e.data())).await;
            tell(&answer.unwrap_or_else(FromVision::Failed));
        });
    });
    scope().set_onmessage(Some(receive.into_js_value().unchecked_ref()));
    spawn_local(async {
        #[cfg(target_feature = "atomics")]
        threads::start().await;
        let _ = scope().post_message(&JsValue::from_str("ready"));
    });
}

fn scope() -> DedicatedWorkerGlobalScope {
    js_sys::global().unchecked_into()
}

fn tell(message: &FromVision) {
    if let Ok(json) = serde_json::to_string(message) {
        let _ = scope().post_message(&JsValue::from_str(&json));
    }
}

async fn look(eyes: &RefCell<Eyes>, ask: &Array) -> Result<FromVision, String> {
    let what: Look = ask
        .get(0)
        .as_string()
        .and_then(|s| serde_json::from_str(&s).ok())
        .ok_or("That picture could not be opened.")?;
    let size = |i| ask.get(i).as_f64().unwrap_or(0.0) as u32;
    let pixels = Uint8Array::new(&ask.get(3)).to_vec();
    let picture: RgbImage = RgbaImage::from_raw(size(1), size(2), pixels)
        .ok_or("That picture could not be opened.")?
        .convert();
    match what {
        Look::Plan => {
            let ready = eyes.borrow().plans.clone();
            let reader = if let Some(r) = ready {
                r
            } else {
                let r = Rc::new(PlanReader::new(fetch_all(PLAN_MODELS).await?)?);
                eyes.borrow_mut().plans = Some(Rc::clone(&r));
                r
            };
            tell(&FromVision::Thinking);
            reader.read(&picture)
        }
        Look::Photo => {
            let ready = eyes.borrow().photos.clone();
            let measurer = if let Some(m) = ready {
                m
            } else {
                let m = Rc::new(Photographer::new(fetch_all(PHOTO_MODELS).await?)?);
                eyes.borrow_mut().photos = Some(Rc::clone(&m));
                m
            };
            tell(&FromVision::Thinking);
            let file = Uint8Array::new(&ask.get(4)).to_vec();
            measurer.measure(&picture, &file).map(FromVision::Things)
        }
    }
}

async fn fetch_all<const N: usize>(names: [&str; N]) -> Result<[Vec<u8>; N], String> {
    let mut out = std::array::from_fn(|_| Vec::new());
    for (i, name) in names.iter().enumerate() {
        let report = |part: f32| tell(&FromVision::Fetching((i as f32 + part) / N as f32));
        out[i] = fetch(name, report)
            .await
            .map_err(|_| "The download did not finish. Check your connection and try again.")?;
    }
    Ok(out)
}

async fn fetch(name: &str, report: impl Fn(f32)) -> Result<Vec<u8>, JsValue> {
    let url = format!("models/{name}");
    let cache: Option<Cache> = match scope().caches() {
        Ok(c) => JsFuture::from(c.open("sqft-models-1")).await.ok().map(JsCast::unchecked_into),
        Err(_) => None,
    };
    if let Some(cache) = &cache {
        let hit = JsFuture::from(cache.match_with_str(&url)).await?;
        if let Ok(hit) = hit.dyn_into::<Response>() {
            let bytes = JsFuture::from(hit.array_buffer()?).await?;
            report(1.0);
            return Ok(Uint8Array::new(&bytes).to_vec());
        }
    }
    let response: Response = JsFuture::from(scope().fetch_with_str(&url)).await?.dyn_into()?;
    if !response.ok() {
        return Err(JsValue::NULL);
    }
    if let Some(cache) = &cache {
        let keep = cache.put_with_str(&url, &response.clone()?);
        spawn_local(async move { drop(JsFuture::from(keep).await) });
    }
    let total = response.headers().get("content-length")?.and_then(|s| s.parse::<f32>().ok());
    let body = response.body().ok_or(JsValue::NULL)?;
    let reader: ReadableStreamDefaultReader = body.get_reader().dyn_into()?;
    let mut bytes = Vec::new();
    loop {
        let chunk = JsFuture::from(reader.read()).await?;
        if js_sys::Reflect::get(&chunk, &"done".into())?.is_truthy() {
            return Ok(bytes);
        }
        let value = Uint8Array::new(&js_sys::Reflect::get(&chunk, &"value".into())?);
        let from = bytes.len();
        bytes.resize(from + value.length() as usize, 0);
        value.copy_to(&mut bytes[from..]);
        report((bytes.len() as f32 / total.unwrap_or(2e7)).min(1.0));
    }
}

#[cfg(target_feature = "atomics")]
mod threads {
    use super::scope;
    use js_sys::{Array, Function, Promise};
    use rayon::{ThreadBuilder, ThreadPoolBuilder};
    use std::sync::{Condvar, Mutex, PoisonError};
    use wasm_bindgen::prelude::*;
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{Worker, WorkerOptions};

    static JOBS: Mutex<Vec<ThreadBuilder>> = Mutex::new(Vec::new());
    static ADDED: Condvar = Condvar::new();

    /// Lends the calling worker to the thread pool. Does not return while the pool lives.
    #[expect(unreachable_pub, reason = "`#[wasm_bindgen]` only exports public functions")]
    #[wasm_bindgen]
    pub fn help() {
        let _ = scope().post_message(&JsValue::NULL);
        let jobs = JOBS.lock().unwrap_or_else(PoisonError::into_inner);
        let mut jobs =
            ADDED.wait_while(jobs, |j| j.is_empty()).unwrap_or_else(PoisonError::into_inner);
        let job = jobs.pop();
        drop(jobs);
        if let Some(job) = job {
            job.run();
        }
    }

    /// Everything still works on one thread when this fails.
    pub(super) async fn start() {
        let cores = scope().navigator().hardware_concurrency() as usize;
        let count = cores.clamp(1, 8);
        let helpers: Result<Array, JsValue> = (0..count).map(|_| helper()).collect();
        let Ok(helpers) = helpers else { return };
        // Building the pool blocks until every helper takes a job.
        if JsFuture::from(Promise::all(&helpers)).await.is_err() {
            return;
        }
        let _ = ThreadPoolBuilder::new()
            .num_threads(count)
            .spawn_handler(|job| {
                JOBS.lock().unwrap_or_else(PoisonError::into_inner).push(job);
                ADDED.notify_one();
                Ok(())
            })
            .build_global();
    }

    fn helper() -> Result<Promise, JsValue> {
        let options = WorkerOptions::new();
        options.set_name("helper");
        let worker = Worker::new_with_options("worker.js?vision", &options)?;
        worker.post_message(&Array::of2(&wasm_bindgen::module(), &wasm_bindgen::memory()))?;
        Ok(Promise::new(&mut |up: Function, down: Function| {
            worker.set_onmessage(Some(&up));
            worker.set_onerror(Some(&down));
        }))
    }
}

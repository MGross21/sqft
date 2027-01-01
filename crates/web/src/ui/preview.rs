use super::parts::{Icon, SizeInput, icon};
use crate::{
    data,
    draw::{
        Dressed,
        solid::{self, Heights, Mesh},
    },
    state::{Dialog, app},
};
use js_sys::{Array, Float32Array, Object, Promise, Reflect, Uint32Array};
use leptos::{html, prelude::*, task::spawn_local};
use sqft_engine::{Kind, Placement, Plan, Rect};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

#[wasm_bindgen]
extern "C" {
    type Module;
    #[wasm_bindgen(method, structural, catch)]
    fn open(this: &Module, canvas: &web_sys::HtmlCanvasElement) -> Result<Viewer, JsValue>;

    /// What `open` in view3d/view.js returns.
    #[derive(Clone)]
    type Viewer;
    #[wasm_bindgen(method, structural)]
    fn home(this: &Viewer, home: &JsValue, moved: bool);
    #[wasm_bindgen(method, structural)]
    fn pieces(this: &Viewer, list: &Array);
    #[wasm_bindgen(method, structural)]
    fn walk(this: &Viewer, on: bool);
    #[wasm_bindgen(method, structural)]
    fn cut(this: &Viewer, on: bool);
    #[wasm_bindgen(method, structural)]
    fn sun(this: &Viewer, degrees: f32);
    #[wasm_bindgen(method, structural)]
    fn paper(this: &Viewer, color: &str);
    #[wasm_bindgen(method, structural)]
    fn close(this: &Viewer);
}

/// Fetches the viewer and three.js on first use; the browser keeps them after that.
async fn load(canvas: &web_sys::HtmlCanvasElement) -> Result<Viewer, JsValue> {
    let import = js_sys::Function::new_no_args("return import('./view3d/view.js')");
    let module = JsFuture::from(import.call0(&JsValue::NULL)?.unchecked_into::<Promise>()).await?;
    module.unchecked_into::<Module>().open(canvas)
}

fn object<const N: usize>(fields: [(&str, JsValue); N]) -> JsValue {
    let o = Object::new();
    for (name, value) in fields {
        let _ = Reflect::set(&o, &name.into(), &value);
    }
    o.into()
}

fn list(values: impl IntoIterator<Item = JsValue>) -> JsValue {
    values.into_iter().collect::<Array>().into()
}

fn numbers(values: &[f32]) -> JsValue {
    values.iter().map(|v| JsValue::from_f64(f64::from(*v))).collect::<Array>().into()
}

fn mesh(m: &Mesh) -> JsValue {
    object([
        ("positions", Float32Array::from(m.positions.as_flattened()).into()),
        ("normals", Float32Array::from(m.normals.as_flattened()).into()),
        ("colors", Float32Array::from(m.colors.as_flattened()).into()),
        ("indices", Uint32Array::from(m.indices.as_slice()).into()),
    ])
}

fn rect(r: &Rect) -> JsValue {
    numbers(&[r.min.x, r.min.y, r.max.x, r.max.y])
}

fn home(plan: &Plan, heights: Heights) -> JsValue {
    let made = solid::home(plan, heights);
    let floors = made.floors.iter().map(|f| {
        let points: Vec<f32> = f.outline.iter().flat_map(|p| [p.x, p.y]).collect();
        object([
            ("finish", f.finish.into()),
            ("outline", numbers(&points)),
            ("roofed", f.roofed.into()),
            ("below", f.below.into()),
        ])
    });
    let walls = made.walls.iter().map(|w| {
        object([
            ("tall", mesh(&w.tall)),
            ("low", mesh(&w.low)),
            ("glass", mesh(&w.glass)),
            ("normal", numbers(&[w.normal.x, w.normal.y])),
            ("outer", w.outer.into()),
            ("rail", w.rail.into()),
            ("thickness", w.thickness.into()),
            ("stops", list(w.stops.iter().map(|(a, b)| numbers(&[a.x, a.y, b.x, b.y])))),
        ])
    });
    object([
        ("floors", list(floors)),
        ("walls", list(walls)),
        ("fixtures", mesh(&made.fixtures)),
        ("ceiling", heights.sane().ceiling.into()),
        ("bounds", rect(&plan.bounds())),
        ("boxes", list(plan.blocked.iter().map(rect))),
    ])
}

fn piece(Dressed { item, tone }: &Dressed, p: &Placement) -> JsValue {
    let flat = item.kind == Kind::Rug;
    let boxes: Vec<_> =
        if flat { Vec::new() } else { item.footprint(p.center, p.turn, p.tilted).collect() };
    object([
        ("mesh", mesh(&solid::furniture(item, *tone))),
        ("x", p.center.x.into()),
        ("z", p.center.y.into()),
        ("degrees", p.degrees().into()),
        ("casts", (!flat).into()),
        ("boxes", list(boxes.iter().map(rect))),
    ])
}

/// How the preview is looked at; shared by its toolbar and the picture.
#[derive(Clone, Copy)]
pub(super) struct View {
    walking: RwSignal<bool>,
    cut: RwSignal<bool>,
    /// Degrees; plans do not say where north is.
    sun: RwSignal<f32>,
    heights: RwSignal<Heights>,
    ready: RwSignal<bool>,
}

impl View {
    pub(super) fn new() -> Self {
        Self {
            walking: RwSignal::new(false),
            cut: RwSignal::new(false),
            sun: RwSignal::new(300.0),
            heights: RwSignal::new(data::load::<Heights>("heights").unwrap_or_default().sane()),
            ready: RwSignal::new(false),
        }
    }

    fn change_heights(self, change: impl Fn(&mut Heights)) {
        self.heights.update(|h| {
            change(h);
            *h = h.sane();
        });
        let _ = data::save("heights", &self.heights.get_untracked());
    }
}

#[component]
pub(super) fn Preview(view: View) -> impl IntoView {
    let app = app();
    let canvas = NodeRef::<html::Canvas>::new();
    let viewer = RwSignal::new_local(None::<Viewer>);
    let failed = RwSignal::new(false);
    view.ready.set(false);

    Effect::new(move |_| {
        let Some(canvas) = canvas.get() else { return };
        spawn_local(async move {
            let loaded = load(&canvas).await;
            // The preview may have been closed while three.js was on its way.
            let closed = failed.try_get_untracked().is_none();
            match loaded {
                Ok(v) if closed => v.close(),
                Ok(v) => {
                    viewer.set(Some(v));
                    view.ready.set(true);
                }
                Err(_) if closed => {}
                Err(e) => {
                    leptos::logging::warn!("3D preview: {e:?}");
                    failed.set(true);
                }
            }
        });
    });
    on_cleanup(move || {
        if let Some(v) = viewer.try_get_untracked().flatten() {
            v.close();
        }
    });
    Effect::new(move |shown: Option<Option<Rect>>| {
        let viewer = viewer.get()?;
        let heights = view.heights.get();
        app.plan.with(|plan| {
            let bounds = plan.bounds();
            viewer.home(&home(plan, heights), shown.flatten() != Some(bounds));
            Some(bounds)
        })
    });
    Effect::new(move |_| {
        let Some(viewer) = viewer.get() else { return };
        let pieces = app.dressed.with(|all| {
            app.live.with(|live| {
                let placed = live.iter().flat_map(|l| &l.placements);
                let dressed = |p: &Placement| all.iter().find(|d| d.item.id == p.item);
                placed.filter_map(|p| Some(piece(dressed(p)?, p))).collect()
            })
        });
        viewer.pieces(&pieces);
    });
    Effect::new(move |_| {
        app.dark.track();
        let style = document().body().and_then(|b| window().get_computed_style(&b).ok().flatten());
        let paper = style.and_then(|s| s.get_property_value("background-color").ok());
        if let (Some(viewer), Some(paper)) = (viewer.get(), paper) {
            viewer.paper(&paper);
        }
    });
    Effect::new(move |_| viewer.get().map(|v| v.cut(view.cut.get())));
    Effect::new(move |_| viewer.get().map(|v| v.sun(view.sun.get())));
    Effect::new(move |_| {
        let walking = view.walking.get();
        if let Some(v) = viewer.get() {
            v.walk(walking);
        }
    });

    let note = move || {
        if failed.get() {
            "3D could not start. It needs a connection the first time, and a browser with WebGL 2. Switch to 2D and back to try again."
        } else {
            "Building the rooms"
        }
    };
    view! {
        <div class="solid-view">
            <canvas
                node_ref=canvas
                role="img"
                aria-label="The furnished plan in 3D. Drag to look around."
            ></canvas>
            <Show when=move || !view.ready.get()>
                <p class="solid-note" role="status">
                    {note}
                </p>
            </Show>
            <Show when=move || view.ready.get() && view.walking.get()>
                <p class="solid-hint">
                    <span class="by-mouse">
                        "Drag to look. Walk with W A S D, the arrow keys, or a click on the floor."
                    </span>
                    <span class="by-touch">"Drag to look. Tap the floor to walk there."</span>
                </p>
            </Show>
        </div>
    }
}

/// Two buttons of which one is pressed.
#[component]
fn Either(
    label: &'static str,
    #[prop(into)] on: Signal<bool>,
    #[prop(into)] set: Callback<bool>,
    names: [&'static str; 2],
) -> impl IntoView {
    view! {
        <div class="switch" role="group" aria-label=label>
            {[false, true]
                .map(|is| {
                    view! {
                        <button
                            aria-pressed=move || (on.get() == is).to_string()
                            on:click=move |_| set.run(is)
                        >
                            {names[usize::from(is)]}
                        </button>
                    }
                })
                .collect_view()}
        </div>
    }
}

#[component]
pub(super) fn ViewBar(view: View, #[prop(into)] solid: Signal<bool>) -> impl IntoView {
    let app = app();
    let adjusting = RwSignal::new(false);
    view! {
        <div class="view-bar">
            <Either label="View" on=solid set=move |on| app.show_solid(on) names=["2D", "3D"]/>
            <Show when=move || solid.get() && view.ready.get()>
                <Either
                    label="Viewpoint"
                    on=view.walking
                    set=move |on| view.walking.set(on)
                    names=["Above", "Walk"]
                />
                <button
                    class="quiet adjust"
                    aria-expanded=move || adjusting.get().to_string()
                    on:click=move |_| adjusting.update(|a| *a = !*a)
                >
                    {icon(Icon::Sliders)}
                    <span>"Walls and light"</span>
                </button>
                <Show when=move || adjusting.get()>
                    <Adjust view/>
                </Show>
            </Show>
            <Show when=move || { !solid.get() && app.layouts.with(|l| l.len() > 1) }>
                <button class="quiet contrast" on:click=move |_| app.dialog.set(Some(Dialog::Compare))>
                    {icon(Icon::Columns)}
                    "Compare"
                </button>
            </Show>
            <div class="steps">
                <button
                    class="plain round"
                    aria-label="Undo"
                    disabled=move || !app.can_undo()
                    on:click=move |_| app.undo()
                >
                    {icon(Icon::Undo)}
                </button>
                <button
                    class="plain round"
                    aria-label="Redo"
                    disabled=move || !app.can_redo()
                    on:click=move |_| app.redo()
                >
                    {icon(Icon::Redo)}
                </button>
            </div>
        </div>
    }
}

#[component]
fn Adjust(view: View) -> impl IntoView {
    let View { cut, sun, heights, .. } = view;
    view! {
        <div class="solid-panel">
            <Either
                label="Walls"
                on=cut
                set=move |on| cut.set(on)
                names=["Full walls", "Cut away"]
            />
            <label>
                <span>"Sun direction"</span>
                <input
                    type="range"
                    min="0"
                    max="360"
                    prop:value=move || sun.get().to_string()
                    on:input=move |e| {
                        if let Ok(degrees) = event_target_value(&e).parse() {
                            sun.set(degrees);
                        }
                    }
                />
            </label>
            <div class="sizes">
                <SizeInput
                    label="Ceiling"
                    value=Signal::derive(move || heights.get().ceiling)
                    on_change=move |cm| view.change_heights(|h| h.ceiling = cm)
                />
                <SizeInput
                    label="Window from"
                    value=Signal::derive(move || heights.get().sill)
                    on_change=move |cm| view.change_heights(|h| h.sill = cm)
                />
                <SizeInput
                    label="Window to"
                    value=Signal::derive(move || heights.get().head)
                    on_change=move |cm| view.change_heights(|h| h.head = cm)
                />
            </div>
        </div>
    }
}

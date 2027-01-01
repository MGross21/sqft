use super::{
    parts::{Icon, icon},
    stage::plan_box,
};
use crate::{
    data::{Home, Piece, starter},
    draw, export, image,
    protocol::Look,
    samples::{SAMPLES, furnished},
    state::{App, Seeing, app},
    workers,
};
use leptos::{html, prelude::*, task::spawn_local};
use sqft_engine::Plan;
use wasm_bindgen::JsCast as _;
use web_sys::{ClipboardEvent, DragEvent, File, FileList};

const LONGEST_PLAN: u32 = 2400;

fn read(app: App, file: File) {
    app.seeing.set(Seeing::Thinking);
    spawn_local(async move {
        match image::open(file, LONGEST_PLAN).await {
            Some(picture) => {
                app.picture.set(Some(picture.url.clone()));
                workers::look(app, Look::Plan, &picture);
            }
            None => app.seeing.set(Seeing::Failed(
                "This file can't be opened as a picture. Try a PNG or JPEG screenshot.".into(),
            )),
        }
    });
}

fn first(files: Option<FileList>) -> Option<File> {
    files.and_then(|f| f.get(0))
}

#[component]
pub(super) fn Start() -> impl IntoView {
    let app = app();
    let input = NodeRef::<html::Input>::new();
    let over = RwSignal::new(false);
    app.seeing.set(Seeing::Idle);
    let paste = window_event_listener(leptos::ev::paste, move |e: ClipboardEvent| {
        if let Some(file) = first(e.clipboard_data().and_then(|d| d.files())) {
            read(app, file);
        }
    });
    on_cleanup(move || paste.remove());
    let dropped = move |e: DragEvent| {
        e.prevent_default();
        over.set(false);
        if let Some(file) = first(e.data_transfer().and_then(|d| d.files())) {
            read(app, file);
        }
    };
    let busy = move || matches!(app.seeing.get(), Seeing::Fetching(_) | Seeing::Thinking);
    view! {
        <main class="start">
            <section class="intro">
                <h1>"See how your furniture fits before you move"</h1>
                <p>
                    "Start with a picture of the floor plan. It gets redrawn to scale, then your furniture is arranged in it several different ways."
                </p>
            </section>
            <section
                class="empty-room"
                class:over=over
                class:reading=busy
                on:dragover=move |e: DragEvent| {
                    e.prevent_default();
                    over.set(true);
                }
                on:dragleave=move |_| over.set(false)
                on:drop=dropped
            >
                <i class="room-window"></i>
                <i class="room-door"></i>
                <div class="taped">
                    {move || match app.seeing.get() {
                        Seeing::Idle | Seeing::Failed(_) => {
                            let failed = match app.seeing.get() {
                                Seeing::Failed(why) => Some(why),
                                _ => None,
                            };
                            view! {
                                {failed.map(|why| view! { <p class="wrong" role="alert">{why}</p> })}
                                <button
                                    class="main"
                                    on:click=move |_| {
                                        if let Some(i) = input.get_untracked() {
                                            i.click();
                                        }
                                    }
                                >
                                    {icon(Icon::Picture)}
                                    "Choose a floor plan"
                                </button>
                                <p class="hint">
                                    <span class="wide-only">"Or drop or paste a screenshot here. "</span>
                                    "It stays on your device."
                                </p>
                            }
                                .into_any()
                        }
                        Seeing::Fetching(part) => {
                            view! {
                                <p class="reading-text" role="status">"Getting ready, first time only"</p>
                                <div class="tape-bar">
                                    <i style:width=format!("{:.0}%", part * 100.0)></i>
                                </div>
                            }
                                .into_any()
                        }
                        Seeing::Thinking => {
                            view! {
                                <p class="reading-text" role="status">"Reading your floor plan..."</p>
                                <div class="tape-bar endless"><i></i></div>
                            }
                                .into_any()
                        }
                    }}
                </div>
                <input
                    node_ref=input
                    type="file"
                    accept="image/*"
                    hidden
                    on:change=move |e| {
                        let i = event_target::<web_sys::HtmlInputElement>(&e);
                        if let Some(file) = first(i.files()) {
                            read(app, file);
                        }
                        i.set_value("");
                    }
                />
            </section>
            <Saved/>
            <section class="samples">
                <h2>"No floor plan at hand? Try one of these"</h2>
                <div class="plans">
                    {SAMPLES
                        .iter()
                        .enumerate()
                        .map(|(i, s)| {
                            let plan = s.plan();
                            let items: Vec<_> =
                                starter(s.small).iter().flat_map(Piece::copies).collect();
                            let furnished = draw::arrangement(&items, &furnished(i));
                            view! {
                                <button class="plan-card" on:click=move |_| app.begin_sample(s)>
                                    <PlanPicture plan=plan.clone() furnished/>
                                    <b>{s.name}</b>
                                    <span>{move || app.units.get().area(plan.area())}</span>
                                </button>
                            }
                        })
                        .collect_view()}
                    <button class="plan-card blank" on:click=move |_| app.begin_empty()>
                        <span class="blank-sheet">{icon(Icon::Pencil)}</span>
                        <b>"Draw your own"</b>
                        <span>"From an empty page"</span>
                    </button>
                </div>
            </section>
            <section class="backup">
                <p>"Your places are kept in this browser only. Take them to another one with a backup."</p>
                <div class="row">
                    <Show when=move || app.homes.with(|h| !h.is_empty())>
                        <button class="quiet" on:click=move |_| export::backup(app)>
                            {icon(Icon::Save)}
                            "Save a backup"
                        </button>
                    </Show>
                    <label class="quiet file">
                        {icon(Icon::Open)}
                        "Open a backup"
                        <input
                            type="file"
                            accept=".json,application/json"
                            on:change=move |e| {
                                if let Some(file) = chosen_file(&e) {
                                    export::restore(app, file);
                                }
                            }
                        />
                    </label>
                </div>
            </section>
        </main>
    }
}

#[component]
fn PlanPicture(plan: Plan, furnished: String) -> impl IntoView {
    let b = plan_box(&plan).grown(12.0);
    let frame = format!("{} {} {} {}", b.min.x, b.min.y, b.width(), b.height());
    view! {
        <svg
            viewBox=frame
            preserveAspectRatio="xMinYMid meet"
            aria-hidden="true"
            inner_html=draw::plan(&plan) + &furnished
        ></svg>
    }
}

#[component]
fn Saved() -> impl IntoView {
    let app = app();
    let card = move |home: Home| {
        let (id, name) = (home.id, home.name.clone());
        let items: Vec<_> = home.pieces.iter().flat_map(Piece::copies).collect();
        let furnished = home.layouts.first().map_or_default(|l| draw::arrangement(&items, l));
        let (plan, area) = (home.plan.clone(), home.plan.area());
        view! {
            <div class="saved">
                <button class="plan-card" on:click=move |_| app.show(home.clone())>
                    <PlanPicture plan furnished/>
                    <b>{name.clone()}</b>
                    <span>{move || app.units.get().area(area)}</span>
                </button>
                <button
                    class="plain round forget"
                    aria-label=format!("Delete {name}")
                    on:click=move |_| {
                        let sure = window()
                            .confirm_with_message(&format!("Delete {name}? This can't be undone."));
                        if sure == Ok(true) {
                            app.forget(id);
                        }
                    }
                >
                    {icon(Icon::Trash)}
                </button>
            </div>
        }
    };
    view! {
        <Show when=move || app.homes.with(|h| !h.is_empty())>
            <section class="samples">
                <h2>"Your places"</h2>
                <div class="plans">
                    <For each=move || app.homes.get() key=|h| (h.id, h.changed.to_bits()) children=card/>
                </div>
            </section>
        </Show>
    }
}

pub(super) fn chosen_file(e: &leptos::ev::Event) -> Option<File> {
    let input: web_sys::HtmlInputElement = e.target()?.dyn_into().ok()?;
    let file = first(input.files());
    input.set_value("");
    file
}

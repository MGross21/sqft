use super::{
    open_dialog,
    parts::{Drawing, Icon, SizeInput, icon},
    shelf::Sizes,
    start::chosen_file,
};
use crate::{
    data::{self, Piece},
    image,
    protocol::{Found, Look},
    state::{Dialog, Seeing, app},
    workers,
};
use leptos::{html, prelude::*, task::spawn_local};
use sqft_engine::{Item, Kind};

const LONGEST_PHOTO: u32 = 1600;

#[component]
pub(super) fn Modal(which: Dialog, title: &'static str, children: ChildrenFn) -> impl IntoView {
    let app = app();
    let node = NodeRef::<html::Dialog>::new();
    let children = StoredValue::new(children);
    let open = Memo::new(move |_| app.dialog.get() == Some(which));
    Effect::new(move |_| {
        let (Some(d), open) = (node.get(), open.get()) else { return };
        if open && !d.open() {
            let _ = d.show_modal();
        } else if !open && d.open() {
            d.close();
        }
    });
    view! {
        <dialog
            node_ref=node
            aria-label=title
            on:close=move |_| {
                if app.dialog.get_untracked() == Some(which) {
                    app.dialog.set(None);
                }
            }
            on:click=move |e| {
                let on_backdrop = node
                    .get_untracked()
                    .is_some_and(|d| e.target().as_ref() == Some(AsRef::<web_sys::EventTarget>::as_ref(&*d)));
                if on_backdrop {
                    app.dialog.set(None);
                }
            }
        >
            <Show when=move || open.get()>
                <div class="sheet-body">
                    <div class="sheet-head">
                        <h2>{title}</h2>
                        <button
                            class="plain round"
                            aria-label="Close"
                            on:click=move |_| app.dialog.set(None)
                        >
                            {icon(Icon::Close)}
                        </button>
                    </div>
                    {children.with_value(|c| c())}
                </div>
            </Show>
        </dialog>
    }
}

#[component]
pub(super) fn AddDialog() -> impl IntoView {
    let app = app();
    let added = RwSignal::new(0u32);
    Effect::new(move |_| {
        if app.dialog.get() == Some(Dialog::Add) {
            added.set(0);
        }
    });
    view! {
        <Modal which=Dialog::Add title="Add furniture">
            <div class="kinds">
                {Kind::ALL
                    .map(|kind| {
                        let item = Item::new(0, kind);
                        let (w, d) = (item.width, item.depth);
                        view! {
                            <button
                                class="kind"
                                on:click=move |_| {
                                    let id = app.add(Item::new(0, kind), 1);
                                    app.expanded.set(Some(id));
                                    added.update(|n| *n += 1);
                                }
                            >
                                <Drawing of=Signal::stored(Piece::new(item, 1).dressed()) least=130.0/>
                                <b>{kind.label()}</b>
                                <span>
                                    {move || {
                                        let u = app.units.get();
                                        format!("{} × {}", u.size(w), u.size(d))
                                    }}
                                </span>
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
            <div class="sheet-foot">
                <p role="status">
                    {move || match added.get() {
                        0 => "Sizes can be changed once a piece is on your list.".to_owned(),
                        1 => "1 piece added".into(),
                        n => format!("{n} pieces added"),
                    }}
                </p>
                <button class="quiet" on:click=move |_| open_dialog(app, Dialog::Photo)>
                    {icon(Icon::Camera)}
                    "From photo"
                </button>
                <button class="main" on:click=move |_| app.dialog.set(None)>
                    "Done"
                </button>
            </div>
        </Modal>
    }
}

#[component]
pub(super) fn PhotoDialog() -> impl IntoView {
    let app = app();
    Effect::new(move |_| {
        if app.dialog.get() == Some(Dialog::Photo) {
            app.found.set(None);
            app.photo.set(None);
            app.seeing.set(Seeing::Idle);
        }
    });
    view! {
        <Modal which=Dialog::Photo title="Add from a photo">
            <PhotoSteps/>
        </Modal>
    }
}

#[component]
fn PhotoSteps() -> impl IntoView {
    let app = app();
    let picked = move |e: leptos::ev::Event| {
        let Some(file) = chosen_file(&e) else { return };
        app.found.set(None);
        app.seeing.set(Seeing::Thinking);
        spawn_local(async move {
            match image::open(file, LONGEST_PHOTO).await {
                Some(picture) => {
                    app.photo.set(Some(picture.url.clone()));
                    workers::look(app, Look::Photo, &picture);
                }
                None => app
                    .seeing
                    .set(Seeing::Failed("This photo can't be opened. Try a JPEG or PNG.".into())),
            }
        });
    };
    let nothing = move || app.found.with(|f| f.as_ref().is_some_and(Vec::is_empty));
    view! {
        <Show when=move || app.photo.get().is_some()>
            <div class="photo">
                <img src=move || app.photo.get().unwrap_or_default() alt="Your photo"/>
                {move || {
                    app.found
                        .get()
                        .unwrap_or_default()
                        .into_iter()
                        .enumerate()
                        .map(|(i, f)| {
                            let b = f.bounds;
                            view! {
                                <i
                                    class="seen"
                                    style:left=format!("{}%", b.min.x * 100.0)
                                    style:top=format!("{}%", b.min.y * 100.0)
                                    style:width=format!("{}%", b.width() * 100.0)
                                    style:height=format!("{}%", b.height() * 100.0)
                                >
                                    <span>{i + 1}</span>
                                </i>
                            }
                        })
                        .collect_view()
                }}
            </div>
        </Show>
        {move || match app.seeing.get() {
            Seeing::Idle => ().into_any(),
            Seeing::Failed(why) => view! { <p class="wrong" role="alert">{why}</p> }.into_any(),
            Seeing::Fetching(part) => {
                view! {
                    <p role="status">"Getting ready, first time only"</p>
                    <div class="tape-bar">
                        <i style:width=format!("{:.0}%", part * 100.0)></i>
                    </div>
                }
                    .into_any()
            }
            Seeing::Thinking => {
                view! {
                    <p role="status">"Measuring your furniture. This can take a minute..."</p>
                    <div class="tape-bar endless"><i></i></div>
                }
                    .into_any()
            }
        }}
        {move || {
            app.found
                .get()
                .unwrap_or_default()
                .into_iter()
                .enumerate()
                .map(|(i, found)| view! { <Suggestion number=i + 1 found/> })
                .collect_view()
        }}
        <Show when=nothing>
            <p>
                "No furniture found in this photo. Step back so the whole piece is in view, or add it from the list."
            </p>
        </Show>
        <Show when=move || app.photo.get().is_none()>
            <p>
                "Stand back so the whole piece and some floor are in the picture. You get an estimate of its size to check."
            </p>
        </Show>
        <div class="sheet-foot">
            <button class="quiet" on:click=move |_| open_dialog(app, Dialog::Add)>
                "Choose from the list"
            </button>
            <label class="quiet file pick">
                {icon(Icon::Picture)}
                "Choose a photo"
                <input type="file" accept="image/*" on:change=picked/>
            </label>
            <label class="main file camera">
                {icon(Icon::Camera)}
                "Take a photo"
                <input type="file" accept="image/*" capture="environment" on:change=picked/>
            </label>
        </div>
    }
}

#[component]
fn Suggestion(number: usize, found: Found) -> impl IntoView {
    let app = app();
    let done = RwSignal::new(false);
    let item = RwSignal::new(Item {
        width: found.width,
        depth: found.depth,
        height: found.height,
        ..Item::new(0, found.kind)
    });
    let set = move |f: fn(&mut Item, f32)| Callback::new(move |v: f32| item.update(|i| f(i, v)));
    view! {
        <div class="suggestion" class:done=done>
            <span class="number">{number}</span>
            <Drawing of=Signal::derive(move || Piece::new(item.get(), 1).dressed()) least=130.0/>
            <div class="editor">
                <label class="name">
                    <span>"Looks like a"</span>
                    <select on:change=move |e| {
                        let picked = event_target_value(&e);
                        if let Some(k) = Kind::ALL.into_iter().find(|k| k.label() == picked) {
                            item.update(|i| {
                                i.kind = k;
                                i.name = k.label().into();
                            });
                        }
                    }>
                        {Kind::ALL
                            .map(|k| {
                                view! {
                                    <option value=k.label() selected=move || item.with(|i| i.kind == k)>
                                        {k.label()}
                                    </option>
                                }
                            })
                            .collect_view()}
                    </select>
                </label>
                <Show when=move || { item.with(|i| i.kind.sizes().len() > 1) }>
                <Sizes
                    item
                    on_pick=Callback::new(move |n| {
                        item.update(|i| *i = Item { name: i.name.clone(), ..data::sized(0, i.kind, n) });
                    })
                />
                </Show>
                <div class="sizes">
                    <SizeInput
                        label="Width"
                        value=Signal::derive(move || item.get().width)
                        on_change=set(|i, v| i.width = v)
                    />
                    <SizeInput
                        label="Depth"
                        value=Signal::derive(move || item.get().depth)
                        on_change=set(|i, v| i.depth = v)
                    />
                    <SizeInput
                        label="Height"
                        value=Signal::derive(move || item.get().height)
                        on_change=set(|i, v| i.height = v)
                    />
                </div>
                <button
                    class="quiet"
                    disabled=done
                    on:click=move |_| {
                        app.add(item.get_untracked(), 1);
                        done.set(true);
                    }
                >
                    {move || {
                        if done.get() { "Added to your list" } else { "Add to your list" }
                    }}
                </button>
            </div>
        </div>
    }
}

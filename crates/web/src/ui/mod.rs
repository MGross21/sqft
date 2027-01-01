#![expect(unreachable_pub, reason = "`#[component]` makes its props public")]

mod add;
mod compare;
mod parts;
mod plan_tools;
mod preview;
mod results;
mod shelf;
mod stage;
mod start;

use crate::{
    data::MAX_COUNT,
    draw,
    edit::Tool,
    state::{App, Dialog, Step, app},
    units::Units,
};
use leptos::{ev::KeyboardEvent, prelude::*};
use parts::{Icon, icon};
use wasm_bindgen::JsCast as _;

#[component]
pub fn Page() -> impl IntoView {
    let app = App::new();
    provide_context(app);
    let keys = window_event_listener(leptos::ev::keydown, move |e| on_key(app, &e));
    on_cleanup(move || keys.remove());
    view! {
        <style>{draw::STYLE}</style>
        <svg class="defs" aria-hidden="true" inner_html=draw::DEFS></svg>
        <Header/>
        <Show when=move || app.unsaved.get()>
            <p class="alarm" role="alert">
                "Your browser has no room left, so changes are not being saved. Delete a place you no longer need."
            </p>
        </Show>
        <Show when=move || app.open.get().is_some() fallback=start::Start>
            <Workspace/>
        </Show>
        <add::AddDialog/>
        <add::PhotoDialog/>
        <compare::CompareDialog/>
        <Removed/>
    }
}

fn on_key(app: App, e: &KeyboardEvent) {
    let typing = e
        .target()
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        .is_some_and(|t| t.closest("input, select, dialog").ok().flatten().is_some());
    if typing || app.open.get_untracked().is_none() {
        return;
    }
    let editing = app.editing.get_untracked();
    let selected = app.selected.get_untracked().filter(|_| !app.solid.get_untracked());
    let step = if e.shift_key() { 10.0 } else { 2.54 };
    let nudge = match e.key().as_str() {
        "ArrowLeft" => (-step, 0.0),
        "ArrowRight" => (step, 0.0),
        "ArrowUp" => (0.0, -step),
        "ArrowDown" => (0.0, step),
        _ => (0.0, 0.0),
    };
    match (e.key().as_str(), selected) {
        ("z" | "Z", _) if (e.ctrl_key() || e.meta_key()) && !e.shift_key() => app.undo(),
        ("z" | "Z" | "y", _) if e.ctrl_key() || e.meta_key() => app.redo(),
        _ if e.ctrl_key() || e.meta_key() || e.alt_key() => return,
        ("Escape", _) if editing => app.tool.set(Tool::Select),
        ("Escape", _) => app.selected.set(None),
        _ if editing => return,
        ("r" | "R", Some(id)) => app.turn(id),
        ("p" | "P", Some(id)) => app.toggle_pin(id),
        (_, Some(id)) if nudge != (0.0, 0.0) => {
            app.halt();
            app.remember(Step::Nudge(id));
            app.move_piece(id, |p| {
                p.center.x += nudge.0;
                p.center.y += nudge.1;
            });
            app.keep_move();
        }
        ("ArrowLeft", None) => app.flip(-1),
        ("ArrowRight", None) => app.flip(1),
        _ => return,
    }
    e.prevent_default();
}

#[component]
fn Header() -> impl IntoView {
    let app = app();
    view! {
        <header class="top">
            <button class="mark" on:click=move |_| app.close() aria-label="sqft, all places">
                "sqft"
            </button>
            <Show when=move || app.open.get().is_some()>
                <input
                    class="home-name"
                    aria-label="Name of this place"
                    maxlength="40"
                    prop:value=app.name
                    on:change=move |e| {
                        let name = event_target_value(&e).trim().to_owned();
                        if !name.is_empty() {
                            app.name.set(name);
                        }
                        app.name.notify();
                    }
                />
            </Show>
            <Show when=move || app.open.get().is_some() && !app.editing.get()>
                <button class="quiet edit" on:click=move |_| app.edit(Tool::Select)>
                    {icon(Icon::Pencil)}
                    <span>"Edit plan"</span>
                </button>
            </Show>
            <div class="switch" role="group" aria-label="Units">
                {[(Units::Feet, "ft"), (Units::Metric, "cm")]
                    .map(|(u, label)| {
                        view! {
                            <button
                                aria-pressed=move || (app.units.get() == u).to_string()
                                on:click=move |_| app.set_units(u)
                            >
                                {label}
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
            <button
                class="plain round"
                on:click=move |_| app.toggle_dark()
                aria-label=move || {
                    if app.dark.get() { "Use light colours" } else { "Use dark colours" }
                }
            >
                {move || icon(if app.dark.get() { Icon::Sun } else { Icon::Moon })}
            </button>
        </header>
    }
}

#[component]
fn Workspace() -> impl IntoView {
    let app = app();
    let empty = move || app.pieces.with(Vec::is_empty);
    let bare = move || app.plan.with(|p| p.rooms.is_empty());
    let arranged = Memo::new(move |_| app.layouts.with(|l| !l.is_empty()));
    let solid = Memo::new(move |_| app.solid.get() && arranged.get() && !app.editing.get());
    let view = preview::View::new();
    // On a phone the report and the furniture take turns.
    let listing = RwSignal::new(false);
    let waiting = move || {
        app.live.with(|l| {
            l.as_ref().is_some_and(|l| {
                app.items.with(|all| {
                    let new = |id| all.iter().any(|i| i.id == id);
                    let ever = app.layouts.with(|ls| ls.first().map(|f| f.left_out.clone()));
                    l.left_out
                        .iter()
                        .any(|id| new(*id) && !ever.as_ref().is_some_and(|e| e.contains(id)))
                })
            })
        })
    };
    view! {
        <main class="workspace" class:editing=app.editing class:arranged=arranged>
            <section class="stage-area" aria-label="Floor plan">
                <Show when=move || app.editing.get()>
                    <plan_tools::Toolbar/>
                </Show>
                <Show when=move || arranged.get() && !app.editing.get()>
                    <preview::ViewBar view solid/>
                </Show>
                <div class="viewport" class:solid=solid>
                    <stage::Stage/>
                    <Show when=move || solid.get()>
                        <preview::Preview view/>
                    </Show>
                </div>
                <Show when=move || arranged.get() && !app.editing.get()>
                    <results::Strip/>
                </Show>
            </section>
            <aside class="side" class:on-furniture=listing>
                <div class="tabs switch" role="group" aria-label="Show">
                    {[(false, "Layout"), (true, "Furniture")]
                        .map(|(on, label)| {
                            view! {
                                <button
                                    aria-pressed=move || (listing.get() == on).to_string()
                                    on:click=move |_| listing.set(on)
                                >
                                    {label}
                                </button>
                            }
                        })
                        .collect_view()}
                </div>
                <Show
                    when=move || app.editing.get()
                    fallback=move || {
                        view! {
                            <Show when=move || arranged.get()>
                                <results::Report/>
                            </Show>
                        }
                    }
                >
                    <plan_tools::Help/>
                </Show>
                <Show when=move || !app.editing.get()>
                    <shelf::Shelf/>
                </Show>
            </aside>
            <Show when=move || !app.editing.get()>
                <div class="act">
                    <button
                        class="main"
                        class:calling=waiting
                        disabled=move || empty() || bare()
                        on:click=move |_| app.arrange()
                    >
                        {move || icon(if arranged.get() { Icon::Shuffle } else { Icon::Sparkle })}
                        {move || match (app.busy.get(), arranged.get(), waiting()) {
                            (true, ..) => "Trying arrangements",
                            (_, false, _) => "Arrange",
                            (_, _, true) => "Arrange again",
                            _ => "Shuffle",
                        }}
                    </button>
                    <Show when=move || app.stuck.get()>
                        <p class="act-hint wrong" role="alert">
                            "The arranger could not load. Check your connection and try again."
                        </p>
                    </Show>
                    <p class="act-hint">
                        {move || {
                            let pins = app.taped();
                            if bare() {
                                "Draw a room first, then arrange.".to_owned()
                            } else if empty() {
                                "Add some furniture first.".into()
                            } else if waiting() {
                                "Your list has changed since this arrangement.".into()
                            } else if pins > 0 {
                                format!(
                                    "{pins} taped {} will stay put.",
                                    if pins == 1 { "piece" } else { "pieces" },
                                )
                            } else {
                                String::new()
                            }
                        }}
                    </p>
                </div>
            </Show>
        </main>
    }
}

#[component]
fn Removed() -> impl IntoView {
    let app = app();
    Effect::new(move |timer: Option<Option<TimeoutHandle>>| {
        if let Some(timer) = timer.flatten() {
            timer.clear();
        }
        app.remark.get()?;
        let hide = move || app.remark.set(None);
        set_timeout_with_handle(hide, std::time::Duration::from_secs(6)).ok()
    });
    Effect::new(move |_| {
        if let Some((_, piece)) = app.removed.get() {
            let id = piece.item.id;
            set_timeout(
                move || {
                    let same = |r: &Option<(usize, crate::data::Piece)>| {
                        r.as_ref().is_some_and(|r| r.1.item.id == id)
                    };
                    if app.removed.with_untracked(same) {
                        app.removed.set(None);
                    }
                },
                std::time::Duration::from_secs(7),
            );
        }
    });
    view! {
        <div class="toast-spot" role="status">
            {move || {
                app.remark
                    .get()
                    .map(|remark| {
                        view! {
                            <div class="toast">
                                <span>{remark.text}</span>
                                {remark
                                    .undo
                                    .then(|| {
                                        view! { <button on:click=move |_| app.undo()>"Undo"</button> }
                                    })}
                            </div>
                        }
                    })
            }}
            {move || {
                app.removed
                    .get()
                    .map(|(_, piece)| {
                        view! {
                            <div class="toast">
                                <span>{format!("{} removed", piece.item.name)}</span>
                                <button on:click=move |_| app.put_back()>"Undo"</button>
                            </div>
                        }
                    })
            }}
        </div>
    }
}

fn set_count(app: App, id: u32, by: i32) {
    app.change_piece(id, |p| {
        p.count = p.count.saturating_add_signed(by).clamp(1, MAX_COUNT);
    });
}

fn open_dialog(app: App, which: Dialog) {
    app.dialog.set(Some(which));
}

use super::parts::{Icon, icon};
use crate::{edit::Tool, state::app};
use leptos::prelude::*;
use sqft_engine::OpeningKind;

const TOOLS: [(Tool, Icon, &str); 9] = [
    (Tool::Select, Icon::Pointer, "Select"),
    (Tool::Room, Icon::Room, "Room"),
    (Tool::Wall, Icon::Wall, "Wall"),
    (Tool::Opening(OpeningKind::Door), Icon::Door, "Door"),
    (Tool::Opening(OpeningKind::Sliding), Icon::Sliding, "Slider"),
    (Tool::Opening(OpeningKind::Window), Icon::Window, "Window"),
    (Tool::Opening(OpeningKind::Passage), Icon::Gap, "Gap"),
    (Tool::BuiltIn, Icon::BuiltIn, "Built-in"),
    (Tool::Erase, Icon::Eraser, "Erase"),
];

#[component]
pub(super) fn Toolbar() -> impl IntoView {
    let app = app();
    view! {
        <div class="tools" role="toolbar" aria-label="Plan tools">
            {TOOLS
                .map(|(tool, picture, label)| {
                    view! {
                        <button
                            aria-pressed=move || (app.tool.get() == tool).to_string()
                            on:click=move |_| app.tool.set(tool)
                        >
                            {icon(picture)}
                            <span>{label}</span>
                        </button>
                    }
                })
                .collect_view()}
            <button
                class="apart"
                disabled=move || app.undo.with(Vec::is_empty)
                on:click=move |_| app.undo()
            >
                {icon(Icon::Undo)}
                <span>"Undo"</span>
            </button>
        </div>
    }
}

#[component]
pub(super) fn Help() -> impl IntoView {
    let app = app();
    let hint = move || match app.tool.get() {
        Tool::Select if app.plan.with(|p| p.walls.is_empty()) => {
            "Pick Room, then drag on the page to draw the first one."
        }
        Tool::Select => {
            "Pick a room to say what it is. Pick a length and type the real one, and the whole plan follows."
        }
        Tool::Room => "Drag from corner to corner. Rooms drawn side by side share a wall.",
        Tool::Wall => "Drag to draw a wall. It snaps to the walls already there.",
        Tool::Opening(OpeningKind::Door) => {
            "Pick a wall to put a door in it, on the side it should swing to. Pick it again with Select to flip it."
        }
        Tool::Opening(OpeningKind::Sliding) => {
            "Pick a wall to put a sliding or folding door in it."
        }
        Tool::Opening(OpeningKind::Window) => "Pick a wall to put a window in it.",
        Tool::Opening(OpeningKind::Passage) => "Pick a wall to open a doorway without a door.",
        Tool::BuiltIn => {
            "Drag over anything that can't move, such as kitchen counters, a tub or a column."
        }
        Tool::Erase => "Pick a wall, door, window or built-in to take it out.",
    };
    let zoom = RwSignal::new(false);
    let bare = move || app.plan.with(|p| p.rooms.is_empty());
    view! {
        <section class="check">
            <h2>{move || if bare() { "Draw your plan" } else { "Check your plan" }}</h2>
            <Show when=move || app.unsure.get()>
                <p class="ask">
                    "The picture shows no measurements, so the size is a guess. Pick any length on the plan and type the real one."
                </p>
            </Show>
            <p>{hint}</p>
            <p class="total">
                {move || {
                    let (n, area) = app.plan.with(|p| (p.rooms.len(), p.area()));
                    let rooms = if n == 1 { "room" } else { "rooms" };
                    (n > 0).then(|| format!("{n} {rooms}, {}", app.units.get().area(area)))
                }}
            </p>
            {move || {
                app.picture
                    .get()
                    .map(|url| {
                        view! {
                            <button
                                class="original"
                                class:large=zoom
                                on:click=move |_| zoom.update(|z| *z = !*z)
                            >
                                <img src=url alt="The picture you chose"/>
                                <span>
                                    {move || {
                                        if zoom.get() { "Close picture" } else { "Compare with your picture" }
                                    }}
                                </span>
                            </button>
                        }
                    })
            }}
            <button
                class="main"
                disabled=bare
                on:click=move |_| app.finish_editing()
            >
                {icon(Icon::Check)}
                "Looks right"
            </button>
        </section>
    }
}

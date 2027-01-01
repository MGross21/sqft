use crate::{
    draw::{self, Dressed},
    state::app,
};
use leptos::{ev::Event, html, prelude::*};

#[derive(Clone, Copy)]
pub(super) enum Icon {
    Plus,
    Minus,
    Camera,
    Turn,
    Tape,
    Trash,
    Copy,
    Undo,
    Redo,
    Sun,
    Moon,
    Sliders,
    Save,
    Open,
    Link,
    Columns,
    Print,
    Shuffle,
    Sparkle,
    Left,
    Right,
    Check,
    Close,
    Pencil,
    Picture,
    Pointer,
    Room,
    Wall,
    Door,
    Sliding,
    Window,
    Gap,
    BuiltIn,
    Eraser,
}

pub(super) fn icon(which: Icon) -> impl IntoView {
    let d = match which {
        Icon::Plus => "M10 4V16M4 10H16",
        Icon::Minus => "M4 10H16",
        Icon::Camera => {
            "M3 6.5H6.2L7.6 4.5H12.4L13.8 6.5H17V15.5H3ZM10 8.2A2.7 2.7 0 1 0 10 13.6A2.7 2.7 0 1 0 10 8.2"
        }
        Icon::Turn => "M15.5 8A6 6 0 1 0 16 11.5M16 4V8.2H11.8",
        Icon::Tape => "M3.5 13.5L13.5 3.5L16.5 6.5L6.5 16.5ZM7 10L10 13M10 7L13 10",
        Icon::Trash => "M4 6H16M8 6V4H12V6M5.5 6L6.3 16H13.7L14.5 6M8.6 9V13M11.4 9V13",
        Icon::Copy => "M7 7H16V16H7ZM4 13V4H13",
        Icon::Undo => "M4 8H12A4 4 0 0 1 12 16H8M4 8L7.5 4.5M4 8L7.5 11.5",
        Icon::Redo => "M16 8H8A4 4 0 0 0 8 16H12M16 8L12.5 4.5M16 8L12.5 11.5",
        Icon::Sun => {
            "M10 6.8A3.2 3.2 0 1 0 10 13.2A3.2 3.2 0 1 0 10 6.8M10 2.5V4M10 16V17.5M2.5 10H4M16 10H17.5M4.7 4.7L5.8 5.8M14.2 14.2L15.3 15.3M4.7 15.3L5.8 14.2M14.2 5.8L15.3 4.7"
        }
        Icon::Moon => "M15.8 12.2A6.6 6.6 0 0 1 7.8 4.2A6.6 6.6 0 1 0 15.8 12.2Z",
        Icon::Sliders => "M3 6.5H9M13 6.5H17M11 4.5V8.5M3 13.5H5M9 13.5H17M7 11.5V15.5",
        Icon::Save => "M10 3.5V12.5M6.5 9L10 12.5L13.5 9M4 16H16",
        Icon::Open => "M10 12.5V3.5M6.5 7L10 3.5L13.5 7M4 16H16",
        Icon::Link => {
            "M8.5 11.5L11.5 8.5M9 6.5L11 4.5A3.2 3.2 0 0 1 15.5 9L13.5 11M11 13.5L9 15.5A3.2 3.2 0 0 1 4.5 11L6.5 9"
        }
        Icon::Columns => "M3.5 4H8.5V16H3.5ZM11.5 4H16.5V16H11.5Z",
        Icon::Print => "M6 8V3.5H14V8M6 14H3.5V8H16.5V14H14M6 12H14V16.5H6Z",
        Icon::Shuffle => {
            "M3 6H6C9.5 6 10.5 14 14 14H17M3 14H6C7.4 14 8.4 12.7 9.2 11.2M10.8 8.8C11.6 7.3 12.6 6 14 6H17M14.8 3.8L17 6L14.8 8.2M14.8 11.8L17 14L14.8 16.2"
        }
        Icon::Sparkle => {
            "M3.5 3.5H10.5V9H3.5ZM13 3.5H16.5V9H13ZM3.5 11.5H7V16.5H3.5ZM9.5 11.5H16.5V16.5H9.5Z"
        }
        Icon::Left => "M12.5 4L6.5 10L12.5 16",
        Icon::Right => "M7.5 4L13.5 10L7.5 16",
        Icon::Check => "M4 10.5L8.2 14.5L16 5.5",
        Icon::Close => "M5 5L15 15M15 5L5 15",
        Icon::Pencil => "M4 16L4.8 12.6L13.2 4.2L15.8 6.8L7.4 15.2ZM11.5 5.9L14.1 8.5",
        Icon::Picture => "M3 4H17V16H3ZM3 13L7.5 9L11 12.2L13.2 10.2L17 13.5M12.8 7.3H13",
        Icon::Pointer => "M5 3.5L15.5 9.5L10.8 10.9L8.5 15.5Z",
        Icon::Room => "M3.5 3.5H16.5V16.5H3.5ZM16.5 10H16.6",
        Icon::Wall => "M3 8H17V12H3ZM7 8V12M12 8V12",
        Icon::Door => "M4 16.5V4M4 4A12 12 0 0 1 16 16.5M2.5 16.5H17.5",
        Icon::Sliding => "M2.5 8.5H11.5M8.5 11.5H17.5M2.5 6V14M17.5 6V14",
        Icon::Window => "M3 7.5H17V12.5H3ZM3 10H17",
        Icon::Gap => "M2.5 10H6M14 10H17.5M6 7V13M14 7V13M8.5 10H8.6M11.5 10H11.6",
        Icon::BuiltIn => "M3 5H17V15H3ZM6 7.5H11V12.5H6ZM14 8V8.1M14 12V12.1",
        Icon::Eraser => "M8 16H16.5M3.6 12.4L11.4 4.6L16 9.2L9.2 16H7.2ZM7.4 8.6L12 13.2",
    };
    view! {
        <svg class="icon" viewBox="0 0 20 20" aria-hidden="true">
            <path d=d></path>
        </svg>
    }
}

/// The piece drawn to fill a square, never larger than `least` centimetres would show it.
#[component]
pub(super) fn Drawing(#[prop(into)] of: Signal<Dressed>, least: f32) -> impl IntoView {
    let frame = move || {
        let side = of.with(|d| d.item.width.max(d.item.depth)).max(least) * 1.08;
        format!("{} {} {side} {side}", -side / 2.0, -side / 2.0)
    };
    view! {
        <svg
            class="drawing"
            viewBox=frame
            aria-hidden="true"
            inner_html=move || of.with(|d| draw::furniture(&d.item, d.tone))
        ></svg>
    }
}

#[component]
pub(super) fn SizeInput(
    label: &'static str,
    #[prop(into)] value: Signal<f32>,
    #[prop(into)] on_change: Callback<f32>,
) -> impl IntoView {
    let app = app();
    let wrong = RwSignal::new(false);
    let node = NodeRef::<html::Input>::new();
    let changed = move |e: Event| {
        let parsed = app.units.get_untracked().parse_size(&event_target_value(&e));
        match parsed.filter(|cm| (1.0..=700.0).contains(cm)) {
            Some(cm) => {
                wrong.set(false);
                on_change.run(cm);
                if let Some(input) = node.get_untracked() {
                    let units = app.units.get_untracked();
                    input.set_value(&units.size_value(value.get_untracked()));
                }
            }
            None => wrong.set(true),
        }
    };
    view! {
        <label class="size">
            <span>{label}</span>
            <span class="field">
                <input
                    node_ref=node
                    inputmode="decimal"
                    autocomplete="off"
                    aria-invalid=move || wrong.get().to_string()
                    prop:value=move || app.units.get().size_value(value.get())
                    on:change=changed
                    on:focus=move |e| {
                        let input: web_sys::HtmlInputElement = event_target(&e);
                        input.select();
                    }
                />
                <i>{move || app.units.get().size_name()}</i>
            </span>
        </label>
    }
}

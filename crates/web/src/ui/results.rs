use super::parts::{Icon, icon};
use crate::{
    draw, export,
    state::{App, app},
    ui::stage::show_plan,
};
use leptos::{html, prelude::*};
use sqft_engine::{
    Kind, Layout,
    layout::{Note, Score},
};

type Part = fn(&Score) -> f32;

/// Says what sets each layout apart. `rooms` names the room of a piece of some kind in a layout.
fn titles(layouts: &[Layout], rooms: impl Fn(&Layout, Kind) -> Option<String>) -> Vec<String> {
    let mut titles: Vec<String> = (0..layouts.len())
        .map(|i| if i == 0 { "Top pick".into() } else { String::new() })
        .collect();
    let Some(top) = layouts.first() else { return titles };
    let strengths: [(_, Part); 2] = [("Most open", |s| s.openness), ("Comfiest", |s| s.comfort)];
    for (title, of) in strengths {
        let most = (0..layouts.len())
            .max_by(|&a, &b| of(&layouts[a].score).total_cmp(&of(&layouts[b].score)));
        if let Some(i) = most
            && titles[i].is_empty()
            && of(&layouts[i].score) > of(&top.score) + 0.01
        {
            titles[i] = title.into();
        }
    }
    for i in 1..layouts.len() {
        let moved = || {
            let kinds = [
                (Kind::Desk, "Desk"),
                (Kind::Bed, "Bed"),
                (Kind::Sofa, "Sofa"),
                (Kind::DiningTable, "Dining"),
            ];
            kinds.into_iter().find_map(|(kind, name)| {
                let room = rooms(&layouts[i], kind)?;
                let title = format!("{name} in {}", room.to_lowercase());
                (Some(&room) != rooms(top, kind).as_ref() && !titles.contains(&title))
                    .then_some(title)
            })
        };
        if titles[i].is_empty() {
            titles[i] = moved().unwrap_or_else(|| format!("Option {}", i + 1));
        }
    }
    titles
}

fn verdict(score: f32) -> &'static str {
    match score {
        s if s >= 85.0 => "Fits beautifully",
        s if s >= 75.0 => "Fits well",
        s if s >= 65.0 => "Fits, a bit snug",
        s if s >= 50.0 => "A tight fit",
        _ => "Needs some shifting",
    }
}

/// The layouts with their titles.
pub(super) fn looks(app: App) -> Vec<(Layout, String)> {
    let names = app.room_names();
    let layouts = app.layouts.get();
    let room = |l: &Layout, kind: Kind| {
        let id = app.items.with(|all| all.iter().find(|i| i.kind == kind).map(|i| i.id))?;
        let at = l.placements.iter().find(|p| p.item == id)?.center;
        names.get(app.plan.with(|plan| plan.room_at(at))?).cloned()
    };
    let titles = titles(&layouts, room);
    layouts.into_iter().zip(titles).collect()
}

/// For a picture that is filled by `drawn`.
pub(super) fn sheet(app: App) -> Memo<String> {
    Memo::new(move |_| {
        let b = app.plan.with(super::stage::plan_box).grown(12.0);
        format!("{} {} {} {}", b.min.x, b.min.y, b.width(), b.height())
    })
}

/// Uses the plan that `Strip` keeps in the page.
pub(super) fn drawn(app: App, layout: &Layout) -> String {
    let furniture = app.dressed.with(|items| draw::arrangement(items, layout));
    format!(r##"<use href="#base"/>{furniture}"##)
}

#[component]
pub(super) fn Strip() -> impl IntoView {
    let app = app();
    let strip = NodeRef::<html::Div>::new();
    let frame = sheet(app);
    let base = Memo::new(move |_| app.plan.with(draw::plan));
    Effect::new(move |_| {
        let at = app.chosen.get();
        let Some(strip) = strip.get() else { return };
        if let Some(thumb) = strip.children().item(at as u32) {
            let thumb: web_sys::HtmlElement = wasm_bindgen::JsCast::unchecked_into(thumb);
            let middle = thumb.offset_left() - (strip.client_width() - thumb.offset_width()) / 2;
            strip.set_scroll_left(middle);
        }
    });
    view! {
        <svg class="defs" aria-hidden="true">
            <defs>
                <g id="base" inner_html=base></g>
            </defs>
        </svg>
        <div class="strip-row">
            <button class="plain round" aria-label="Previous layout" on:click=move |_| app.flip(-1)>
                {icon(Icon::Left)}
            </button>
            <div class="strip" node_ref=strip role="group" aria-label="Layouts, best first">
                {move || {
                    looks(app)
                        .into_iter()
                        .enumerate()
                        .map(|(i, (l, title))| {
                            let inner = drawn(app, &l);
                            let score = l.score.total.round();
                            view! {
                                <button
                                    class="thumb"
                                    title=title.clone()
                                    aria-label=format!("{title}, score {score}")
                                    aria-current=move || (app.chosen.get() == i).to_string()
                                    on:click=move |_| app.choose(i)
                                >
                                    <svg viewBox=frame aria-hidden="true" inner_html=inner></svg>
                                    <span>{title.clone()}</span>
                                </button>
                            }
                        })
                        .collect_view()
                }}
            </div>
            <button class="plain round" aria-label="Next layout" on:click=move |_| app.flip(1)>
                {icon(Icon::Right)}
            </button>
        </div>
    }
}

#[component]
pub(super) fn Report() -> impl IntoView {
    let app = app();
    let score = Memo::new(move |_| app.live.get().map_or_default(|l| l.score));
    let share = move || {
        let whole = app.plan.with(sqft_engine::Plan::area).max(1.0);
        (score.get().open_area / whole * 100.0).round()
    };
    let left_out = move || {
        let ids = app.live.get().map_or_default(|l| l.left_out);
        app.items.with(|all| {
            let names = all.iter().filter(|i| ids.contains(&i.id)).map(|i| i.name.clone());
            names.collect::<Vec<_>>()
        })
    };
    let meters: [(_, Part); 4] = [
        ("Walkways", |s| s.flow),
        ("Comfort", |s| s.comfort),
        ("Balance", |s| s.balance),
        ("Openness", |s| s.openness),
    ];
    view! {
        <section class="report" aria-label="About this layout">
            <div class="verdict">
                <h2>{move || verdict(score.get().total)}</h2>
                <output aria-label="Score out of 100">{move || score.get().total.round()}</output>
            </div>
            <p class="room-to-move">
                <b>{move || app.units.get().area(score.get().open_area)}</b>
                {move || format!(" of room to move, {}% of the floor", share())}
            </p>
            <details class="details">
                <summary>"Score details"</summary>
                <dl class="meters">
                    {meters
                        .map(|(name, of)| {
                            let part = move || (of(&score.get()).clamp(0.0, 1.0) * 100.0).round();
                            view! {
                                <div>
                                    <dt>{name}</dt>
                                    <dd>
                                        <div
                                            class="tape-bar"
                                            role="meter"
                                            aria-label=name
                                            aria-valuemin="0"
                                            aria-valuemax="100"
                                            aria-valuenow=move || part().to_string()
                                        >
                                            <i style:width=move || format!("{}%", part())></i>
                                        </div>
                                    </dd>
                                </div>
                            }
                        })
                        .collect_view()}
                </dl>
            </details>
            {move || {
                let notes = score.get().notes;
                (!notes.is_empty())
                    .then(|| {
                        view! {
                            <ul class="notes">
                                {notes.into_iter().take(4).map(|note| view! { <Remedy note/> }).collect_view()}
                            </ul>
                        }
                    })
            }}
            {move || {
                let names = left_out();
                (!names.is_empty())
                    .then(|| {
                        view! {
                            <div class="left-out">
                                <h3>"No good spot for"</h3>
                                <p>{names.join(", ")}</p>
                            </div>
                        }
                    })
            }}
            <div class="row">
                <button class="quiet" on:click=move |_| export::copy_link(app)>
                    {icon(Icon::Link)}
                    "Copy link"
                </button>
                <button class="quiet" on:click=move |_| export::png(app)>
                    {icon(Icon::Save)}
                    "Save picture"
                </button>
                <button class="quiet" on:click=move |_| drop(window().print())>
                    {icon(Icon::Print)}
                    "Print"
                </button>
            </div>
        </section>
    }
}

#[component]
fn Remedy(note: Note) -> impl IntoView {
    let app = app();
    let Some(id) = note.item else { return view! { <li>{note.text}</li> }.into_any() };
    let text = note.text.clone();
    view! {
        <li>
            <button
                class="about"
                on:click=move |_| {
                    app.show_solid(false);
                    app.selected.set(Some(id));
                    show_plan();
                }
            >
                {text}
            </button>
            <button
                class="fix"
                aria-label=format!("Fix: {}", note.text)
                disabled=app.busy
                on:click=move |_| app.fix(&note)
            >
                "Fix"
            </button>
        </li>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_layout_gets_its_own_title() {
        let layout = |openness: f32, comfort: f32| Layout {
            score: Score { openness, comfort, ..Score::default() },
            ..Layout::default()
        };
        let layouts = [
            layout(0.5, 0.5),
            layout(0.5, 0.4),
            layout(0.7, 0.5),
            layout(0.5, 0.5),
            layout(0.4, 0.4),
        ];
        let desk = |l: &Layout, kind: Kind| {
            (kind == Kind::Desk)
                .then(|| if l.score.comfort < 0.45 { "Bedroom" } else { "Office" }.to_owned())
        };
        let expected = ["Top pick", "Desk in bedroom", "Most open", "Option 4", "Option 5"];
        assert_eq!(titles(&layouts, desk), expected);
        assert!(titles(&[], desk).is_empty());
    }
}

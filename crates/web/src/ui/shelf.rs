use super::{
    open_dialog,
    parts::{Drawing, Icon, SizeInput, icon},
    set_count,
};
use crate::{
    data::{self, Piece},
    draw::{self, Theme},
    engine::Wants,
    state::{Dialog, Step, app},
};
use leptos::{html, prelude::*};
use sqft_engine::{Item, Kind, item::INCH};

static THEMES: [Theme; 5] = Theme::ALL;

#[component]
pub(super) fn Shelf() -> impl IntoView {
    let app = app();
    let empty = move || app.pieces.with(Vec::is_empty);
    let ids = move || app.pieces.with(|p| p.iter().map(|p| p.item.id).collect::<Vec<_>>());
    view! {
        <section class="shelf" aria-label="Your furniture">
            <div class="shelf-head">
                <h2>"Your furniture"</h2>
                <div class="row">
                    <button class="quiet" on:click=move |_| open_dialog(app, Dialog::Photo)>
                        {icon(Icon::Camera)}
                        "From photo"
                    </button>
                    <button class="quiet" on:click=move |_| open_dialog(app, Dialog::Add)>
                        {icon(Icon::Plus)}
                        "Add"
                    </button>
                </div>
            </div>
            <Show when=empty>
                <div class="nothing">
                    <p>"Add the pieces you own, or photograph them and get their sizes estimated."</p>
                    <button class="quiet" on:click=move |_| app.set_pieces(data::starter(false))>
                        "Start with a typical set"
                    </button>
                </div>
            </Show>
            <ul class="pieces">
                <For each=ids key=|id| *id children=|id| view! { <Row id/> }/>
            </ul>
            <Show when=move || !empty()>
                <Matters/>
                <Themes/>
            </Show>
        </section>
    }
}

#[component]
fn Matters() -> impl IntoView {
    let app = app();
    let wish = move |name, hint, of: fn(&mut Wants) -> &mut bool| {
        view! {
            <label class="wish">
                <input
                    type="checkbox"
                    prop:checked=move || *of(&mut app.wants.get())
                    on:change=move |_| app.change_wants(|w| *of(w) = !*of(w))
                />
                <span>
                    <b>{name}</b>
                    <span>{hint}</span>
                </span>
            </label>
        }
    };
    let wide =
        move || format!("{} to every door and piece, for a wheelchair", app.units.get().size(91.0));
    view! {
        <div class="matters" role="group" aria-label="What matters to you">
            <h3>"What matters to you"</h3>
            {wish("Wide paths", Signal::derive(wide), |w| &mut w.wide_paths)}
            {wish(
                "Open floor",
                Signal::stored("Room to play, stretch or dance".to_owned()),
                |w| &mut w.open_floor,
            )}
            {wish(
                "Quiet desk",
                Signal::stored("Away from the living room, without glare on the screen".to_owned()),
                |w| &mut w.quiet_desk,
            )}
        </div>
    }
}

#[component]
fn Themes() -> impl IntoView {
    let app = app();
    let button = |theme: &'static Theme| {
        let worn = move || {
            app.pieces.with(|all| all.iter().all(|p| p.dressed().tone == theme.tone(p.item.kind)))
        };
        let dots = [Kind::Sofa, Kind::Bed, Kind::Rug, Kind::Desk]
            .map(|k| view! { <i style:background=draw::swatch(k, theme.tone(k))></i> });
        view! {
            <button
                class="theme"
                aria-pressed=move || worn().to_string()
                on:click=move |_| app.dress(theme)
            >
                <span aria-hidden="true">{dots}</span>
                {theme.name}
            </button>
        }
    };
    view! {
        <div class="themes" role="group" aria-label="Colours for everything">
            <h3>"Colours"</h3>
            <div>{THEMES.iter().map(button).collect_view()}</div>
        </div>
    }
}

#[component]
fn Row(id: u32) -> impl IntoView {
    let app = app();
    let piece = Memo::new(move |old: Option<&Piece>| {
        let now = app.pieces.with(|all| all.iter().find(|p| p.item.id == id).cloned());
        now.or_else(|| old.cloned()).unwrap_or_else(|| Piece::new(Item::new(id, Kind::Other), 1))
    });
    let item = Memo::new(move |_| piece.get().item);
    let open = move || app.expanded.get() == Some(id);
    let node = NodeRef::<html::Li>::new();
    Effect::new(move |_| {
        if let (Some(row), true, None) = (node.get(), open(), app.dialog.get()) {
            let how = web_sys::ScrollIntoViewOptions::new();
            how.set_block(web_sys::ScrollLogicalPosition::Nearest);
            row.scroll_into_view_with_scroll_into_view_options(&how);
        }
    });
    view! {
        <li class="piece-row" node_ref=node class:open=open>
            <button
                class="piece-line"
                aria-expanded=move || open().to_string()
                on:click=move |_| {
                    app.expanded.update(|e| *e = if *e == Some(id) { None } else { Some(id) });
                }
            >
                <Drawing of=Signal::derive(move || piece.get().dressed()) least=110.0/>
                <span class="piece-text">
                    <b>{move || item.get().name}</b>
                    <span>
                        {move || {
                            let (u, i) = (app.units.get(), item.get());
                            format!("{} × {}", u.size(i.width), u.size(i.depth))
                        }}
                    </span>
                </span>
                {move || {
                    let n = piece.get().count;
                    (n > 1).then(|| view! { <span class="times">{format!("{n}×")}</span> })
                }}
            </button>
            <Show when=open>
                <Editor id piece/>
            </Show>
        </li>
    }
}

#[component]
fn Editor(id: u32, piece: Memo<Piece>) -> impl IntoView {
    let app = app();
    let item = Memo::new(move |_| piece.get().item);
    let kind = Memo::new(move |_| item.get().kind);
    let change = move |f: fn(&mut Item, f32)| {
        Callback::new(move |v: f32| app.change_piece(id, |p| f(&mut p.item, v)))
    };
    view! {
        <div class="editor">
            <label class="name">
                <span>"Name"</span>
                <input
                    maxlength="40"
                    autocomplete="off"
                    prop:value=move || item.get().name
                    on:change=move |e| {
                        let name = event_target_value(&e).trim().to_owned();
                        app.change_piece(
                            id,
                            |p| {
                                p.item.name = if name.is_empty() {
                                    p.item.kind.label().into()
                                } else {
                                    name
                                };
                            },
                        );
                    }
                />
            </label>
            {move || {
                let kind = kind.get();
                (kind.sizes().len() > 1)
                    .then(|| {
                        view! {
                            <Sizes
                                item
                                on_pick=Callback::new(move |i: usize| {
                                    let size = data::sized(id, kind, i);
                                    app.change_piece(
                                        id,
                                        |p| {
                                            (p.item.width, p.item.depth, p.item.height) = (
                                                size.width,
                                                size.depth,
                                                size.height,
                                            );
                                        },
                                    );
                                })
                            />
                        }
                    })
            }}
            <div class="sizes">
                <SizeInput
                    label="Width"
                    value=Signal::derive(move || item.get().width)
                    on_change=change(|i, v| i.width = v)
                />
                <SizeInput
                    label="Depth"
                    value=Signal::derive(move || item.get().depth)
                    on_change=change(|i, v| i.depth = v)
                />
                <SizeInput
                    label="Height"
                    value=Signal::derive(move || item.get().height)
                    on_change=change(|i, v| i.height = v)
                />
            </div>
            <Show when=move || kind.get() != Kind::Other>
                <div class="swatches" role="group" aria-label="Colour">
                    {(0..draw::TONES)
                        .map(|tone| {
                            view! {
                                <button
                                    aria-label=format!("Colour {}", tone + 1)
                                    aria-pressed=move || {
                                        (piece.get().dressed().tone == tone).to_string()
                                    }
                                    style:background=move || draw::swatch(kind.get(), tone)
                                    on:click=move |_| app.change_piece(id, |p| p.tone = Some(tone))
                                ></button>
                            }
                        })
                        .collect_view()}
                </div>
            </Show>
            <Show when=move || kind.get() == Kind::Sectional>
                <button
                    class="quiet"
                    on:click=move |_| {
                        app.change_piece(id, |p| p.item.chaise_right = !p.item.chaise_right);
                    }
                >
                    "Put the long seat on the other side"
                </button>
            </Show>
            <div class="pair">
                <div class="count" role="group" aria-label="How many">
                    <span>"How many"</span>
                    <div class="stepper">
                        <button
                            aria-label="One fewer"
                            disabled=move || { piece.get().count <= 1 }
                            on:click=move |_| set_count(app, id, -1)
                        >
                            {icon(Icon::Minus)}
                        </button>
                        <output>{move || piece.get().count}</output>
                        <button
                            aria-label="One more"
                            disabled=move || { piece.get().count >= data::MAX_COUNT }
                            on:click=move |_| set_count(app, id, 1)
                        >
                            {icon(Icon::Plus)}
                        </button>
                    </div>
                </div>
                <KeepIn id/>
            </div>
            <div class="row">
                <button class="quiet" on:click=move |_| app.duplicate(id)>
                    {icon(Icon::Copy)}
                    "Duplicate"
                </button>
                <button class="quiet" on:click=move |_| app.remove(id)>
                    {icon(Icon::Trash)}
                    "Remove"
                </button>
            </div>
        </div>
    }
}

#[component]
pub(super) fn Sizes(#[prop(into)] item: Signal<Item>, on_pick: Callback<usize>) -> impl IntoView {
    let is = move |w: f32, d: f32| {
        item.with(|i| (i.width - w * INCH).abs() < 1.0 && (i.depth - d * INCH).abs() < 1.0)
    };
    view! {
        <div class="chips" role="group" aria-label="Common sizes">
            {move || {
                item.with(|i| i.kind)
                    .sizes()
                    .iter()
                    .enumerate()
                    .map(|(n, &(name, w, d, _))| {
                        view! {
                            <button
                                class="chip"
                                aria-pressed=move || is(w, d).to_string()
                                on:click=move |_| on_pick.run(n)
                            >
                                {name}
                            </button>
                        }
                    })
                    .collect_view()
            }}
        </div>
    }
}

#[component]
fn KeepIn(id: u32) -> impl IntoView {
    let app = app();
    let current = move || {
        let spot = app.keep.with(|k| k.get(&id).copied());
        spot.and_then(|p| app.plan.with(|plan| plan.room_at(p)))
    };
    let changed = move |e| {
        let room = event_target_value(&e).parse::<usize>().ok();
        let spot = room.and_then(|i| {
            app.plan.with_untracked(|p| p.rooms.get(i).map(|r| draw::label_spot(p, r)))
        });
        app.remember(Step::Alone);
        app.keep.update(|k| {
            match spot {
                Some(p) => k.insert(id, p),
                None => k.remove(&id),
            };
        });
    };
    view! {
        <label class="keep">
            <span>"Keep in"</span>
            <select on:change=changed>
                <option value="" selected=move || current().is_none()>
                    "Any room"
                </option>
                {move || {
                    app.room_names()
                        .into_iter()
                        .enumerate()
                        .map(|(i, name)| {
                            view! {
                                <option value=i.to_string() selected=move || current() == Some(i)>
                                    {name}
                                </option>
                            }
                        })
                        .collect_view()
                }}
            </select>
        </label>
    }
}

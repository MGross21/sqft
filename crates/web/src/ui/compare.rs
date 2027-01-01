use super::{
    add::Modal,
    parts::{Icon, icon},
    results::{drawn, looks, sheet},
};
use crate::state::{Dialog, app};
use leptos::prelude::*;

#[component]
pub(super) fn CompareDialog() -> impl IntoView {
    let app = app();
    let shown = RwSignal::new([0, 1]);
    Effect::new(move |_| {
        if app.dialog.get() == Some(Dialog::Compare) {
            let (n, now) =
                (app.layouts.with_untracked(Vec::len).max(1), app.chosen.get_untracked());
            shown.set([now, (now + 1) % n]);
        }
    });
    view! {
        <Modal which=Dialog::Compare title="Compare layouts">
            <div class="compare">
                <Side shown which=0/>
                <Side shown which=1/>
            </div>
        </Modal>
    }
}

#[component]
fn Side(shown: RwSignal<[usize; 2]>, which: usize) -> impl IntoView {
    let app = app();
    let frame = sheet(app);
    let all = Memo::new(move |_| looks(app));
    let at = move || shown.get()[which];
    let step = move |by: isize| {
        let n = app.layouts.with_untracked(Vec::len).max(1) as isize;
        shown.update(|s| {
            let next = |i: usize| (i as isize + by).rem_euclid(n) as usize;
            s[which] = next(s[which]);
            if n > 1 && s[which] == s[1 - which] {
                s[which] = next(s[which]);
            }
        });
    };
    let score = move || all.with(|a| a.get(at()).map(|(l, _)| l.score.clone())).unwrap_or_default();
    view! {
        <article class="option">
            <header>
                <button class="plain round" aria-label="Previous layout" on:click=move |_| step(-1)>
                    {icon(Icon::Left)}
                </button>
                <h3 aria-live="polite">{move || all.with(|a| a.get(at()).map(|(_, t)| t.clone()))}</h3>
                <button class="plain round" aria-label="Next layout" on:click=move |_| step(1)>
                    {icon(Icon::Right)}
                </button>
            </header>
            <svg
                viewBox=frame
                aria-hidden="true"
                inner_html=move || all.with(|a| a.get(at()).map(|(l, _)| drawn(app, l)))
            ></svg>
            <dl>
                <div>
                    <dt>"Score"</dt>
                    <dd>{move || score().total.round()}</dd>
                </div>
                <div>
                    <dt>"Room to move"</dt>
                    <dd>{move || app.units.get().area(score().open_area)}</dd>
                </div>
            </dl>
            <ul class="notes">
                {move || {
                    let notes = score().notes;
                    if notes.is_empty() {
                        view! { <li>"No problems"</li> }.into_any()
                    } else {
                        let first = notes.into_iter().take(3);
                        first.map(|n| view! { <li>{n.text}</li> }).collect_view().into_any()
                    }
                }}
            </ul>
            <button
                class="main"
                on:click=move |_| {
                    app.choose(at());
                    app.dialog.set(None);
                }
            >
                "Use this one"
            </button>
        </article>
    }
}

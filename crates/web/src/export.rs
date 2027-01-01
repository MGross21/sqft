use crate::{draw, image, share, state::App};
use leptos::prelude::*;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Blob, BlobPropertyBag, File, HtmlAnchorElement, Url};

const LONGEST: f32 = 2400.0;

pub fn png(app: App) {
    let layout = app.live.get_untracked().unwrap_or_default();
    let view = app.plan.with_untracked(sqft_engine::Plan::bounds).grown(50.0);
    let svg = app
        .plan
        .with_untracked(|plan| draw::document(plan, &app.dressed.get_untracked(), &layout, view));
    let k = LONGEST / view.width().max(view.height());
    let (w, h) = ((view.width() * k) as u32, (view.height() * k) as u32);
    let svg = svg.replacen("<svg ", &format!(r#"<svg width="{w}" height="{h}" "#), 1);
    let name = format!("{}.png", app.name.get_untracked());
    leptos::task::spawn_local(async move {
        if let Err(e) = save(&svg, w, h, name).await {
            leptos::logging::error!("{e:?}");
        }
    });
}

async fn save(svg: &str, w: u32, h: u32, name: String) -> Result<(), JsValue> {
    let kind = BlobPropertyBag::new();
    kind.set_type("image/svg+xml");
    let blob = Blob::new_with_str_sequence_and_options(&js_sys::Array::of1(&svg.into()), &kind)?;
    let url = Url::create_object_url_with_blob(&blob)?;
    let img = image::load(&url).await?;
    let (canvas, context) = image::canvas(w, h).ok_or(JsValue::NULL)?;
    context.draw_image_with_html_image_element_and_dw_and_dh(
        &img,
        0.0,
        0.0,
        f64::from(w),
        f64::from(h),
    )?;
    Url::revoke_object_url(&url)?;
    let done = Closure::once_into_js(move |blob: Option<Blob>| {
        if let Some(blob) = blob {
            let _ = download(&blob, &name);
        }
    });
    canvas.to_blob(done.unchecked_ref())
}

fn download(blob: &Blob, name: &str) -> Result<(), JsValue> {
    let url = Url::create_object_url_with_blob(blob)?;
    let link: HtmlAnchorElement = document().create_element("a")?.dyn_into()?;
    link.set_href(&url);
    link.set_download(name);
    link.click();
    set_timeout(move || drop(Url::revoke_object_url(&url)), std::time::Duration::from_secs(10));
    Ok(())
}

pub fn backup(app: App) {
    let Some(text) = share::to_backup(app.homes.get_untracked()) else { return };
    let kind = BlobPropertyBag::new();
    kind.set_type("application/json");
    let parts = js_sys::Array::of1(&text.into());
    if let Ok(blob) = Blob::new_with_str_sequence_and_options(&parts, &kind) {
        let _ = download(&blob, "sqft-backup.json");
    }
}

pub fn restore(app: App, file: File) {
    leptos::task::spawn_local(async move {
        let text = if file.size() < share::LARGEST_FILE {
            JsFuture::from(file.text()).await.ok().and_then(|t| t.as_string())
        } else {
            None
        };
        app.restore(text.and_then(|t| share::from_backup(&t)));
    });
}

pub fn copy_link(app: App) {
    let location = window().location();
    let (Ok(page), Some(fragment)) = (location.href(), app.fragment()) else { return };
    let link = page.split('#').next().unwrap_or_default().to_owned() + &fragment;
    leptos::task::spawn_local(async move {
        let clipboard = window().navigator().clipboard();
        if JsFuture::from(clipboard.write_text(&link)).await.is_ok() {
            app.say("Link copied. Whoever opens it gets their own copy.");
        } else {
            let _ = window().prompt_with_message_and_default("Copy this link", &link);
        }
    });
}

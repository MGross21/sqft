use crate::{draw, image, state::App};
use leptos::prelude::*;
use wasm_bindgen::prelude::*;
use web_sys::{Blob, BlobPropertyBag, HtmlAnchorElement, Url};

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
        let Some(url) = blob.and_then(|b| Url::create_object_url_with_blob(&b).ok()) else {
            return;
        };
        let link = document().create_element("a").ok().and_then(|a| a.dyn_into().ok());
        if let Some(link) = link {
            let link: HtmlAnchorElement = link;
            link.set_href(&url);
            link.set_download(&name);
            link.click();
        }
        set_timeout(move || drop(Url::revoke_object_url(&url)), std::time::Duration::from_secs(10));
    });
    canvas.to_blob(done.unchecked_ref())
}

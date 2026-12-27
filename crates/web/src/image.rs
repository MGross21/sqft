use leptos::prelude::*;
use wasm_bindgen::{Clamped, prelude::*};
use wasm_bindgen_futures::JsFuture;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, HtmlImageElement, Url};

pub struct Picture {
    pub url: String,
    pub width: u32,
    pub height: u32,
    /// RGBA.
    pub pixels: Vec<u8>,
    /// The file as chosen, for its camera details.
    pub file: Vec<u8>,
}

pub fn canvas(width: u32, height: u32) -> Option<(HtmlCanvasElement, CanvasRenderingContext2d)> {
    let canvas: HtmlCanvasElement = document().create_element("canvas").ok()?.dyn_into().ok()?;
    canvas.set_width(width);
    canvas.set_height(height);
    let context = canvas.get_context("2d").ok()??.dyn_into().ok()?;
    Some((canvas, context))
}

pub async fn load(url: &str) -> Result<HtmlImageElement, JsValue> {
    let img = HtmlImageElement::new()?;
    img.set_src(url);
    JsFuture::from(img.decode()).await?;
    Ok(img)
}

pub async fn open(file: web_sys::File, longest: u32) -> Option<Picture> {
    let url = Url::create_object_url_with_blob(&file).ok()?;
    let img = load(&url).await.ok()?;
    let (w, h) = (f64::from(img.natural_width()), f64::from(img.natural_height()));
    let k = (f64::from(longest) / w.max(h)).min(1.0);
    let (width, height) = ((w * k).round().max(1.0) as u32, (h * k).round().max(1.0) as u32);
    let (_, context) = canvas(width, height)?;
    context.set_fill_style_str("#fff");
    context.fill_rect(0.0, 0.0, f64::from(width), f64::from(height));
    context
        .draw_image_with_html_image_element_and_dw_and_dh(
            &img,
            0.0,
            0.0,
            f64::from(width),
            f64::from(height),
        )
        .ok()?;
    let Clamped(pixels) =
        context.get_image_data(0.0, 0.0, f64::from(width), f64::from(height)).ok()?.data();
    let bytes = JsFuture::from(file.array_buffer()).await.ok()?;
    Some(Picture { url, width, height, pixels, file: js_sys::Uint8Array::new(&bytes).to_vec() })
}

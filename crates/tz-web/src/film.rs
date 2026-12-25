// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! The small picture that belongs to a link to YouTube. The sender gets it from the own server, and
//! passes it on with the message. See `tz_wire::tube`.

use js_sys::Uint8Array;
use tz_wire::tube::{self, SMALL, TITLE_LINE};
use wasm_bindgen::JsCast;
use web_sys::{
    AbortSignal, Blob, CanvasRenderingContext2d, HtmlCanvasElement, ImageBitmap, RequestInit,
    Response,
};

use crate::dom::{Result, document, wait, window};
use crate::shot::jpeg;

const WIDE: u32 = 400;
const HIGH: u32 = 225;
const PATIENCE_MS: u32 = 10_000;

/// The title and the picture of a film, small enough for a message.
pub struct Film {
    pub name: String,
    pub title: String,
    pub picture: Vec<u8>,
}

/// Asks the own server about a film.
pub async fn find(name: String) -> Result<Film> {
    let options = RequestInit::new();
    options.set_signal(Some(&AbortSignal::timeout_with_u32(PATIENCE_MS)));
    let ask = window().fetch_with_str_and_init(&tube::path(&name), &options);
    let answer: Response = wait(ask).await?.dyn_into()?;
    if !answer.ok() {
        return Err("no such film".into());
    }
    let title = answer.headers().get(TITLE_LINE)?.unwrap_or_default();
    let title = js_sys::decode_uri_component(&title).map_or(title, String::from);
    let picture: Blob = wait(answer.blob()?).await?.dyn_into()?;
    Ok(Film {
        name,
        title,
        picture: shrink(&picture).await?,
    })
}

/// Cuts off the black bars above and below, and makes the picture small.
async fn shrink(picture: &Blob) -> Result<Vec<u8>> {
    let picture: ImageBitmap = wait(window().create_image_bitmap_with_blob(picture)?)
        .await?
        .dyn_into()?;
    let canvas: HtmlCanvasElement = document().create_element("canvas")?.unchecked_into();
    canvas.set_width(WIDE);
    canvas.set_height(HIGH);
    let pen: CanvasRenderingContext2d = canvas.get_context("2d")?.ok_or("no pen")?.unchecked_into();
    let [across, down] = [picture.width(), picture.height()].map(f64::from);
    let (wide, high) = (f64::from(WIDE), f64::from(HIGH));
    let zoom = (wide / across).max(high / down);
    pen.draw_image_with_image_bitmap_and_dw_and_dh(
        &picture,
        (wide - across * zoom) / 2.0,
        (high - down * zoom) / 2.0,
        across * zoom,
        down * zoom,
    )?;
    for good in [0.82, 0.65, 0.4] {
        let file = jpeg(&canvas, good).await?;
        let bytes = Uint8Array::new(&wait(file.array_buffer()).await?).to_vec();
        if bytes.len() <= SMALL {
            return Ok(bytes);
        }
    }
    Err("too large".into())
}

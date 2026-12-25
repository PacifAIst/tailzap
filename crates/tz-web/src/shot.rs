// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! A picture of the call, as this person sees it: both people, and a splash if there is one.

use std::cell::Cell;

use js_sys::{Date, Function, Promise};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    Blob, CanvasRenderingContext2d, DomRect, Element, HtmlCanvasElement, HtmlImageElement,
    HtmlVideoElement,
};

use crate::dom::{Result, by_id, document, page, wait, window};
use crate::splash::Splashes;

/// The longest side of the picture, in points.
const LONGEST: f64 = 2_560.0;
const FIELD: &str = "#2b3cff";
/// What is beside a picture that doesn't fill its place.
const DEEP: &str = "#131b73";

thread_local! {
    /// The style sheet has two names for the flash, so that it starts again each time.
    static TURN: Cell<bool> = const { Cell::new(false) };
}

/// A place on the picture.
#[derive(Clone, Copy)]
struct Place {
    x: f64,
    y: f64,
    wide: f64,
    high: f64,
}

/// Takes the picture.
pub async fn take(splashes: Option<&Splashes>) -> Result<Blob> {
    let frame = by_id::<Element>("frame").get_bounding_client_rect();
    let scale = window()
        .device_pixel_ratio()
        .max(2.0)
        .min(LONGEST / frame.width().max(frame.height()));
    let canvas: HtmlCanvasElement = document().create_element("canvas")?.unchecked_into();
    canvas.set_width(points(frame.width() * scale));
    canvas.set_height(points(frame.height() * scale));
    let pen: CanvasRenderingContext2d = canvas.get_context("2d")?.ok_or("no pen")?.unchecked_into();
    let icon = HtmlImageElement::new()?;
    icon.set_src("icon.svg");
    wait(icon.decode()).await?;

    pen.scale(scale, scale)?;
    let is = |name: &str, value: &str| {
        let body = document().body();
        let found = body.and_then(|body| body.get_attribute(&format!("data-{name}")));
        found.as_deref() == Some(value)
    };
    let them = Person {
        video: by_id("them"),
        place: place(&by_id::<Element>("them").get_bounding_client_rect(), &frame),
        dark: !by_id::<Element>("them-dark").has_attribute("hidden"),
        mirrored: false,
    };
    let me = Person {
        video: by_id("me"),
        place: place(
            &by_id::<Element>("me-box").get_bounding_client_rect(),
            &frame,
        ),
        dark: is("camera", "off"),
        mirrored: is("mirror", "yes"),
    };
    let (large, small) = if is("swap", "yes") {
        (me, them)
    } else {
        (them, me)
    };
    large.draw(&pen, &icon, false)?;
    small.draw(&pen, &icon, true)?;
    if let Some(splashes) = splashes {
        // The browser forgets what was drawn in 3D as soon as it has shown it.
        splashes.draw_again();
        let layer: HtmlCanvasElement = by_id("fx");
        pen.draw_image_with_html_canvas_element_and_dw_and_dh(
            &layer,
            0.0,
            0.0,
            frame.width(),
            frame.height(),
        )?;
    }
    // Our name, small, in the corner.
    pen.set_font("400 21px \"Mochiy Pop One\"");
    pen.set_shadow_color("rgb(0 0 0 / .55)");
    pen.set_shadow_blur(7.0 * scale);
    pen.set_fill_style_str("#fff");
    pen.fill_text("tailzap", 18.0, frame.height() - 20.0)?;
    jpeg(&canvas, 0.92).await
}

struct Person {
    video: HtmlVideoElement,
    place: Place,
    dark: bool,
    mirrored: bool,
}

impl Person {
    /// The `small` one has round corners and a white line around it.
    fn draw(&self, pen: &CanvasRenderingContext2d, icon: &HtmlImageElement, small: bool) -> Result {
        let Place { x, y, wide, high } = self.place;
        let round = if small { 22.0 } else { 0.0 };
        if small {
            corners(pen, self.place, round, 3.0)?;
            pen.set_fill_style_str("#fff");
            pen.fill();
        }
        pen.save();
        corners(pen, self.place, round, 0.0)?;
        pen.clip();
        let [across, down] = [self.video.video_width(), self.video.video_height()].map(f64::from);
        if self.dark || across < 1.0 || down < 1.0 {
            pen.set_fill_style_str(FIELD);
            pen.fill_rect(x, y, wide, high);
            let size = 0.62 * wide.min(high);
            pen.draw_image_with_html_image_element_and_dw_and_dh(
                icon,
                x + (wide - size) / 2.0,
                y + (high - size) / 2.0,
                size,
                size,
            )?;
        } else {
            pen.set_fill_style_str(DEEP);
            pen.fill_rect(x, y, wide, high);
            let whole = self.video.get_attribute("data-fit").as_deref() == Some("whole");
            let (a, b) = (wide / across, high / down);
            let zoom = if whole { a.min(b) } else { a.max(b) };
            let (large_x, large_y) = (across * zoom, down * zoom);
            pen.translate(x + wide / 2.0, y + high / 2.0)?;
            if self.mirrored {
                pen.scale(-1.0, 1.0)?;
            }
            pen.draw_image_with_html_video_element_and_dw_and_dh(
                &self.video,
                -large_x / 2.0,
                -large_y / 2.0,
                large_x,
                large_y,
            )?;
        }
        pen.restore();
        Ok(())
    }
}

/// The way around a place with round corners. `more` makes it larger on every side.
fn corners(pen: &CanvasRenderingContext2d, place: Place, round: f64, more: f64) -> Result {
    let Place { x, y, wide, high } = place;
    let (left, top, right, bottom) = (x - more, y - more, x + wide + more, y + high + more);
    let r = if round > 0.0 { round + more } else { 0.0 };
    pen.begin_path();
    pen.move_to(left + r, top);
    pen.arc_to(right, top, right, bottom, r)?;
    pen.arc_to(right, bottom, left, bottom, r)?;
    pen.arc_to(left, bottom, left, top, r)?;
    pen.arc_to(left, top, right, top, r)?;
    pen.close_path();
    Ok(())
}

/// Where something is, seen from the corner of the frame.
fn place(what: &DomRect, frame: &DomRect) -> Place {
    Place {
        x: what.x() - frame.x(),
        y: what.y() - frame.y(),
        wide: what.width(),
        high: what.height(),
    }
}

/// What is on a canvas, as a JPEG file. `good` goes from 0 to 1.
pub async fn jpeg(canvas: &HtmlCanvasElement, good: f64) -> Result<Blob> {
    pack(canvas, "image/jpeg", good).await
}

/// What is on a canvas, as a PNG file, which keeps every point as it is.
pub async fn png(canvas: &HtmlCanvasElement) -> Result<Blob> {
    pack(canvas, "image/png", 1.0).await
}

async fn pack(canvas: &HtmlCanvasElement, kind: &str, good: f64) -> Result<Blob> {
    let promise = Promise::new(&mut |done: Function, failed: Function| {
        let started =
            canvas.to_blob_with_type_and_encoder_options(&done, kind, &JsValue::from_f64(good));
        if let Err(error) = started {
            let _ = failed.call1(&JsValue::NULL, &error);
        }
    });
    wait(promise).await?.dyn_into()
}

/// Lights up the call for a moment.
pub fn flash() {
    TURN.set(!TURN.get());
    page("shot", if TURN.get() { "1" } else { "0" });
}

/// Such as "tailzap 2026-12-24 09.14.05.jpg".
pub fn name() -> String {
    let now = Date::new_0();
    format!(
        "tailzap {}-{:02}-{:02} {:02}.{:02}.{:02}.jpg",
        now.get_full_year(),
        now.get_month() + 1,
        now.get_date(),
        now.get_hours(),
        now.get_minutes(),
        now.get_seconds()
    )
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "screens are small"
)]
fn points(length: f64) -> u32 {
    length.round().max(1.0) as u32
}

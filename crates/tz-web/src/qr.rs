// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! The link as a QR code: on the page, and as a picture that can be sent.

use std::fmt::Write as _;

use js_sys::Array;
use qrcodegen::{QrCode, QrCodeEcc};
use wasm_bindgen::JsCast;
use web_sys::{
    Blob, CanvasRenderingContext2d, Element, HtmlCanvasElement, HtmlImageElement, Path2d,
};

use crate::dom::{Result, document, wait, window};
use crate::language::say;
use crate::shot::png;

/// The size of the picture, the white sheet in it, and how far the sheet is from the top.
const WIDE: f64 = 1_080.0;
const HIGH: f64 = 1_320.0;
const SHEET: f64 = 900.0;
const ABOVE: f64 = 222.0;
/// How wide our tail is above it.
const TAIL: f64 = 92.0;
/// Readers need this many empty squares around a code.
const EDGE: i32 = 4;

fn code(text: &str) -> Option<QrCode> {
    QrCode::encode_text(text, QrCodeEcc::Medium).ok()
}

/// The dark squares, as one SVG path, and how many squares wide the code is.
pub fn draw(text: &str) -> Option<(String, i32)> {
    let code = code(text)?;
    let mut path = String::new();
    for y in 0..code.size() {
        let mut x = 0;
        while x < code.size() {
            let run = (x..code.size())
                .take_while(|x| code.get_module(*x, y))
                .count();
            let run = i32::try_from(run).ok()?;
            if run > 0 {
                write!(path, "M{x} {y}h{run}v1h-{run}z").ok()?;
            }
            x += run + 1;
        }
    }
    Some((path, code.size()))
}

/// The code on a white sheet, with our name above it, and below it what to do with it. A PNG file.
pub async fn picture(text: &str) -> Result<Blob> {
    let code = code(text).ok_or("too long")?;
    let canvas: HtmlCanvasElement = document().create_element("canvas")?.unchecked_into();
    canvas.set_width(1_080);
    canvas.set_height(1_320);
    let pen: CanvasRenderingContext2d = canvas.get_context("2d")?.ok_or("no pen")?.unchecked_into();
    let page: Element = document().document_element().ok_or("no page")?;
    let style = window()
        .get_computed_style(&page)?
        .ok_or("no style sheet")?;
    let [field, letters, words] =
        ["--field", "--pop", "--text"].map(|name| style.get_property_value(name));

    pen.set_fill_style_str(&field?);
    pen.fill_rect(0.0, 0.0, WIDE, HIGH);
    let wall = image("zigzag.svg").await?;
    if let Some(wall) = pen.create_pattern_with_html_image_element(&wall, "repeat")? {
        pen.set_fill_style_canvas_pattern(&wall);
        pen.fill_rect(0.0, 0.0, WIDE, HIGH);
    }

    // Our tail and our name, side by side in the middle.
    let name = format!("400 88px {}", letters?);
    pen.set_font(&name);
    pen.set_fill_style_str("#fff");
    pen.set_text_baseline("middle");
    let start = (WIDE - TAIL - 30.0 - pen.measure_text("tailzap")?.width()) / 2.0;
    pen.fill_text("tailzap", start + TAIL + 30.0, 114.0)?;
    draw_tail(&pen, start, 48.0)?;

    // Whole points for every square keep its edges sharp.
    let left = (WIDE - SHEET) / 2.0;
    pen.begin_path();
    // Old versions of Safari don't know round corners.
    if pen
        .round_rect_with_f64(left, ABOVE, SHEET, SHEET, 58.0)
        .is_err()
    {
        pen.rect(left, ABOVE, SHEET, SHEET);
    }
    pen.fill();
    let size = code.size();
    let square = (SHEET / f64::from(size + 2 * EDGE)).floor();
    let inside = ((SHEET - square * f64::from(size)) / 2.0).floor();
    pen.set_fill_style_str("#000");
    for y in 0..size {
        for x in (0..size).filter(|x| code.get_module(*x, y)) {
            let [right, down] = [x, y].map(|at| inside + square * f64::from(at));
            pen.fill_rect(left + right, ABOVE + down, square, square);
        }
    }

    let hint = say!("Scan this to join my video call").now();
    let words = words?;
    let font = |size: f64| format!("800 {size:.0}px {words}");
    // The other letters of a language may still be on their way.
    let _ = wait(document().fonts().load_with_text(&font(48.0), hint)).await;
    pen.set_font(&font(48.0));
    let wide = pen.measure_text(hint)?.width();
    pen.set_font(&font(48.0 * (SHEET / wide).min(1.0)));
    pen.set_fill_style_str("#fff");
    pen.set_text_align("center");
    pen.fill_text(hint, WIDE / 2.0, (ABOVE + SHEET + HIGH) / 2.0)?;
    png(&canvas).await
}

/// The same tail as `#i-tail` of the page, this wide.
fn draw_tail(pen: &CanvasRenderingContext2d, x: f64, y: f64) -> Result {
    let path = |line: &str| Path2d::new_with_path_string(line);
    let body = path("M330 560C330 470 118 470 128 356c9-98 214-64 214-178")?;
    let tip = path("M318 214 236 128l72-8-44-88 158 118-72 8 58 66Z")?;
    pen.save();
    pen.begin_path();
    // The end of the tail is cut off straight, as in the icon.
    pen.rect(x, y, TAIL * 1.2, TAIL * 1.28);
    pen.clip();
    pen.translate(x, y)?;
    // The drawing is 340 points wide, and starts at 82.
    pen.scale(TAIL / 340.0, TAIL / 340.0)?;
    pen.translate(-82.0, -24.0)?;
    pen.set_line_width(92.0);
    pen.set_line_cap("round");
    pen.set_stroke_style_str("#ff8a1f");
    pen.stroke_with_path(&body);
    pen.set_line_cap("butt");
    pen.set_stroke_style_str("#e05a00");
    pen.set_line_dash(&Array::of2(&32.into(), &62.into()))?;
    pen.set_line_dash_offset(-40.0);
    pen.stroke_with_path(&body);
    pen.set_line_dash(&Array::new())?;
    pen.set_line_width(16.0);
    pen.set_line_join("round");
    for paint in [
        CanvasRenderingContext2d::set_fill_style_str,
        CanvasRenderingContext2d::set_stroke_style_str,
    ] {
        paint(pen, "#ffe03d");
    }
    pen.fill_with_path_2d(&tip);
    pen.stroke_with_path(&tip);
    pen.restore();
    Ok(())
}

async fn image(name: &str) -> Result<HtmlImageElement> {
    let image = HtmlImageElement::new()?;
    image.set_src(name);
    wait(image.decode()).await?;
    Ok(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_fits_into_a_small_code() {
        let (path, size) = draw(&format!("https://tailzap.com/#{}", "x".repeat(47))).unwrap();
        assert!(size <= 37, "{size} squares");
        assert!(path.starts_with("M0 0h7v1h-7z"), "the corner mark");
    }
}

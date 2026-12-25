// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Reads the QR code of a link, with the camera or from a picture. Both stay on this device.

use std::cell::Cell;
use std::rc::Rc;

use js_sys::Reflect;
use quircs::Quirc;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::{
    Blob, CanvasRenderingContext2d, ContextAttributes2d, HtmlCanvasElement, HtmlInputElement,
    HtmlVideoElement, ImageBitmap, MediaStream, MediaStreamTrack,
};

use crate::dom::{Listener, Result, by_id, document, play, set, sleep, wait, window};
use crate::event::{Event, Events};
use crate::media::Picture;

/// The camera's picture is looked at this often, and in these sizes in turn. Small and distant codes
/// need a large one. In a small one, codes that are too close to be sharp become readable.
const PAUSE_MS: i32 = 110;
const SIZES: [u32; 2] = [640, 400];
/// For pictures, the longest side.
const PICTURE_SIZES: [u32; 4] = [1_600, 1_000, 640, 400];

/// The camera, while it looks for a code. Dropping this switches it off.
pub struct Scan {
    going: Rc<Cell<bool>>,
    _camera: Picture,
}

impl Scan {
    /// Shows what the camera sees. [`Event::Scanned`] follows for every code in it.
    pub fn start(events: &Events, camera: Picture) -> Result<Self> {
        let view: HtmlVideoElement = by_id("scan-view");
        let stream = MediaStream::new()?;
        stream.add_track(&camera.track);
        view.set_src_object(Some(&stream));
        // A camera beside the screen is easier to aim with when its picture is like a mirror.
        let mirror = if looks_away(&camera.track) {
            "no"
        } else {
            "yes"
        };
        set("scan-view", "data-mirror", mirror);
        play(&view);
        let going = Rc::new(Cell::new(true));
        let (still, events) = (Rc::clone(&going), events.clone());
        spawn_local(async move {
            let _ = watch(&view, &still, &events).await;
        });
        Ok(Self {
            going,
            _camera: camera,
        })
    }
}

impl Drop for Scan {
    fn drop(&mut self) {
        self.going.set(false);
        by_id::<HtmlVideoElement>("scan-view").set_src_object(None);
    }
}

/// Whether this is a camera at the back of a phone.
fn looks_away(track: &MediaStreamTrack) -> bool {
    let settings = track.get_settings();
    let side = Reflect::get(&settings, &"facingMode".into());
    side.is_ok_and(|side| side.as_string().as_deref() == Some("environment"))
}

/// Tells when the window is closed, and when a picture was chosen in it.
pub fn listen(events: &Events) {
    let send = events.clone();
    Listener::new(&by_id("scan"), "close", move |_| {
        send.send(Event::Do("scan-end".to_owned()));
    })
    .forever();
    let send = events.clone();
    Listener::new(&by_id("scan-file"), "change", move |_| {
        let field: HtmlInputElement = by_id("scan-file");
        let file = field.files().and_then(|files| files.item(0));
        // The same picture again is another try.
        field.set_value("");
        if let Some(file) = file {
            let send = send.clone();
            spawn_local(async move {
                let text = read_picture(&file).await.ok().flatten();
                send.send(Event::ScannedPicture(text));
            });
        }
    })
    .forever();
}

/// Looks for a code in the middle of the picture, which is the part that the person sees.
async fn watch(view: &HtmlVideoElement, going: &Cell<bool>, events: &Events) -> Result {
    let desk = Desk::new()?;
    for size in SIZES.into_iter().cycle() {
        sleep(PAUSE_MS).await;
        if !going.get() {
            break;
        }
        let (wide, high) = (view.video_width(), view.video_height());
        if view.ready_state() < 2 || wide == 0 || high == 0 {
            continue;
        }
        let side = f64::from(wide.min(high));
        let (left, top) = (
            (f64::from(wide) - side) / 2.0,
            (f64::from(high) - side) / 2.0,
        );
        let place = desk.clear(size, size);
        desk.pen
            .draw_image_with_html_video_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(
                view, left, top, side, side, 0.0, 0.0, place.0, place.1,
            )?;
        if let Some(text) = desk.read()? {
            events.send(Event::Scanned(text));
        }
    }
    Ok(())
}

async fn read_picture(file: &Blob) -> Result<Option<String>> {
    let picture = window().create_image_bitmap_with_blob(file)?;
    let picture: ImageBitmap = wait(picture).await?.dyn_into()?;
    let desk = Desk::new()?;
    let (wide, high) = (picture.width().max(1), picture.height().max(1));
    for size in PICTURE_SIZES {
        let share = |side: u32| (side * size / wide.max(high)).max(1);
        let place = desk.clear(share(wide), share(high));
        desk.pen
            .draw_image_with_image_bitmap_and_dw_and_dh(&picture, 0.0, 0.0, place.0, place.1)?;
        if let Some(text) = desk.read()? {
            return Ok(Some(text));
        }
    }
    Ok(None)
}

/// Where pictures are laid to look at them.
struct Desk {
    canvas: HtmlCanvasElement,
    pen: CanvasRenderingContext2d,
}

impl Desk {
    fn new() -> Result<Self> {
        let canvas: HtmlCanvasElement = document().create_element("canvas")?.unchecked_into();
        let wish = ContextAttributes2d::new();
        wish.set_will_read_frequently(true);
        let pen = canvas.get_context_with_context_options("2d", &wish)?;
        let pen = pen.ok_or("no pen")?.unchecked_into();
        Ok(Self { canvas, pen })
    }

    /// Makes room for a picture of this size.
    fn clear(&self, wide: u32, high: u32) -> (f64, f64) {
        if (self.canvas.width(), self.canvas.height()) != (wide, high) {
            self.canvas.set_width(wide);
            self.canvas.set_height(high);
        }
        (wide.into(), high.into())
    }

    /// What the code in the picture says.
    fn read(&self) -> Result<Option<String>> {
        let (wide, high) = (self.canvas.width(), self.canvas.height());
        let [across, down] = [wide, high].map(|side| i32::try_from(side).unwrap_or_default());
        let picture = self.pen.get_image_data(0, 0, across, down)?;
        let grey: Vec<u8> = picture.data().chunks_exact(4).map(grey).collect();
        Ok(read(&grey, wide as usize, high as usize))
    }
}

/// How light a point is.
fn grey(point: &[u8]) -> u8 {
    let [red, green, blue] = [0, 1, 2].map(|at| u32::from(point[at]));
    u8::try_from((77 * red + 150 * green + 29 * blue) >> 8).unwrap_or(u8::MAX)
}

/// Finds a QR code in a grey picture, and reads it.
fn read(grey: &[u8], wide: usize, high: usize) -> Option<String> {
    let mut eye = Quirc::default();
    let codes = eye.identify(wide, high, grey);
    codes
        .flatten()
        .filter_map(|code| code.decode().ok())
        .find_map(|code| String::from_utf8(code.payload).ok())
}

#[cfg(test)]
mod tests {
    use qrcodegen::{QrCode, QrCodeEcc};

    use super::*;

    const LINK: &str =
        "https://tailzap.example.workers.dev/#ASjDjfvJWUHrgL-dOlnJARKElaqftLDx1A2TViwI1rKBuU4";

    /// A code as a camera sees it: turned by this angle, and this large, as a part of the picture.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss,
        reason = "small numbers"
    )]
    fn seen(text: &str, side: usize, large: f64, angle: f64) -> Vec<u8> {
        let code = QrCode::encode_text(text, QrCodeEcc::Medium).unwrap();
        let count = f64::from(code.size());
        let (sin, cos) = angle.sin_cos();
        let light = |x: f64, y: f64| {
            let (x, y) = (
                (x / side as f64 - 0.5) / large,
                (y / side as f64 - 0.5) / large,
            );
            let (x, y) = (cos * x + sin * y, cos * y - sin * x);
            let [x, y] = [x, y].map(|at| ((at + 0.5) * count).floor() as i32);
            // The room behind the sheet of paper is grey, and it is darker on the right.
            let edge = -4..code.size() + 4;
            match (
                edge.contains(&x) && edge.contains(&y),
                code.get_module(x, y),
            ) {
                (false, _) => 90.0,
                (true, true) => 30.0,
                (true, false) => 235.0,
            }
        };
        let mut picture = Vec::with_capacity(side * side);
        for y in 0..side {
            for x in 0..side {
                let (x, y) = (x as f64, y as f64);
                let four = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];
                let sum: f64 = four.iter().map(|(a, b)| light(x + a, y + b)).sum();
                picture.push((sum / 4.0 * (1.0 - 0.3 * x / side as f64)) as u8);
            }
        }
        picture
    }

    /// A few angles don't work in one of the sizes, but then they do in the other one.
    #[test]
    fn a_link_is_read_at_any_angle() {
        for large in [0.35, 0.62] {
            let mut missed = 0;
            for angle in 0..36 {
                let angle = f64::from(angle) * 10_f64.to_radians();
                let found = SIZES.map(|side| {
                    let side = side as usize;
                    read(&seen(LINK, side, large, angle), side, side)
                });
                missed += found.iter().filter(|text| text.is_none()).count();
                let text = found.into_iter().flatten().next();
                assert_eq!(text.as_deref(), Some(LINK), "{angle} {large}");
            }
            assert!(missed <= 7, "{missed} of 72 at {large}");
        }
    }

    #[test]
    fn pictures_without_a_code_say_nothing() {
        assert_eq!(read(&[128; 100 * 80], 100, 80), None);
        assert_eq!(read(&[7], 1, 1), None);
        // Half of a code.
        let mut picture = seen(LINK, 400, 0.6, 0.0);
        picture[..400 * 200].fill(200);
        assert_eq!(read(&picture, 400, 400), None);
    }

    #[test]
    fn colours_become_grey() {
        assert_eq!(grey(&[0, 0, 0, 255]), 0);
        assert_eq!(grey(&[255, 255, 255, 255]), 255);
        assert!(grey(&[0, 255, 0, 255]) > grey(&[255, 0, 0, 255]));
    }
}

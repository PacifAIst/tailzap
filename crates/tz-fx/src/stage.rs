// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Draws the splashes on a transparent canvas that lies over the picture.

use tz_wire::face::Head;
use wasm_bindgen::JsValue;
use web_sys::HtmlCanvasElement;

use crate::figure::Figure;
use crate::math::Pose;
use crate::painter::Painter;
use crate::scene::{Actor, SECONDS, Splash, TALL, scene};
use crate::wear::{Item, dress};

/// How far away the camera is.
const DISTANCE: f32 = 14.0;
/// More splashes at once would only be a mess.
const MOST: usize = 4;

/// A canvas on which splashes play.
pub struct Stage {
    canvas: HtmlCanvasElement,
    painter: Painter,
    playing: Vec<(Splash, f64)>,
    /// For people who like less movement: every figure stands still.
    calm: bool,
}

impl Stage {
    /// Prepares a canvas. With `calm`, figures appear without moving.
    ///
    /// # Errors
    ///
    /// Fails if the browser has no WebGL 2.
    pub fn new(canvas: HtmlCanvasElement, calm: bool) -> Result<Self, JsValue> {
        Ok(Self {
            painter: Painter::new(&canvas, true)?,
            canvas,
            playing: Vec::new(),
            calm,
        })
    }

    /// Makes one figure that is still missing. Returns whether there are more. Call it in quiet
    /// moments, so that the first splash doesn't have to wait.
    ///
    /// # Errors
    ///
    /// Fails if the graphics card has no memory left.
    pub fn prepare(&mut self) -> Result<bool, JsValue> {
        let missing = |painter: &Painter| {
            let mut figures = Figure::SPLASHES.into_iter();
            figures.find(|figure| !painter.knows(*figure))
        };
        if let Some(figure) = missing(&self.painter) {
            self.painter.learn(figure)?;
        }
        Ok(missing(&self.painter).is_some())
    }

    /// Starts a splash. `now` is in milliseconds.
    pub fn play(&mut self, splash: Splash, now: f64) {
        if self.playing.len() == MOST {
            self.playing.remove(0);
        }
        self.playing.push((splash, now));
    }

    /// Draws the picture for this moment. Returns whether anything is still moving.
    ///
    /// # Errors
    ///
    /// Fails if the graphics card has no memory left.
    pub fn draw(&mut self, now: f64) -> Result<bool, JsValue> {
        self.fit();
        self.painter.clear();
        // What is over must not stay on the screen, not even as a still picture.
        self.playing
            .retain(|(_, start)| seconds(now - start) < SECONDS);
        for (splash, start) in self.playing.clone() {
            if self.calm {
                self.figures(splash, moment(splash).0, 1.0)?;
            } else {
                let aspect = self.painter.aspect();
                let view = Pose::camera(TALL, DISTANCE, aspect);
                let picture = scene(splash, seconds(now - start), TALL * aspect);
                self.painter.paint_scene(&view, DISTANCE, &picture)?;
            }
        }
        Ok(!self.playing.is_empty())
    }

    /// With `calm`, figures appear without moving, for people who like it that way.
    pub fn set_calm(&mut self, calm: bool) {
        self.calm = calm;
    }

    /// Draws one moment of a splash that says what it is, for its button.
    ///
    /// # Errors
    ///
    /// Fails if the graphics card has no memory left.
    pub fn still(&mut self, splash: Splash, size: u32) -> Result<&HtmlCanvasElement, JsValue> {
        self.square(size);
        let (t, closer) = moment(splash);
        self.figures(splash, t, closer)?;
        Ok(&self.canvas)
    }

    /// Draws something to wear, for its button.
    ///
    /// # Errors
    ///
    /// Fails if the graphics card has no memory left.
    pub fn item(&mut self, item: Item, size: u32) -> Result<&HtmlCanvasElement, JsValue> {
        self.square(size);
        let (middle, tall) = item.portrait();
        // From a little above, and turned to the side. A ring needs to be seen from further above.
        let nod = if item == Item::Halo { 0.22 } else { 0.07 };
        let head = Head {
            turn: [nod, -0.16, 0., 0.985],
            place: [0.; 3],
            near: [[0.; 3]; 4],
        };
        let far = tall * 3.0;
        let view = Pose::camera(tall, far, 1.0);
        let mut actors = dress(&[item], &head, 0.0);
        // Nobody is wearing it.
        actors.retain(|actor| !matches!(actor.figure, Figure::Skull | Figure::Throat));
        let turned = Pose::at(0., 0., 0.).turned(head.turn).apply(middle);
        for Actor { pose, .. } in &mut actors {
            *pose = Pose::at(-turned.x, -turned.y, -turned.z).then(*pose);
        }
        self.painter.paint(&view, far, &actors)?;
        Ok(&self.canvas)
    }

    fn square(&self, size: u32) {
        self.canvas.set_width(size);
        self.canvas.set_height(size);
        self.painter.clear();
    }

    /// Only the figures of a splash, without its light. `closer` is 1 for the whole scene and more for a
    /// part of it, as with a zoom lens.
    fn figures(&mut self, splash: Splash, t: f32, closer: f32) -> Result<(), JsValue> {
        let aspect = self.painter.aspect();
        let view = Pose::camera(TALL / closer, DISTANCE, aspect);
        self.painter
            .paint(&view, DISTANCE, &scene(splash, t, TALL * aspect).actors)
    }

    /// As many pixels as the screen can show, but not more than two per unit of length.
    fn fit(&self) {
        let sharp = web_sys::window()
            .map_or(1.0, |window| window.device_pixel_ratio())
            .min(2.0);
        let [wide, high] = [self.canvas.client_width(), self.canvas.client_height()]
            .map(|length| round(f64::from(length) * sharp));
        if (self.canvas.width(), self.canvas.height()) != (wide, high) {
            self.canvas.set_width(wide);
            self.canvas.set_height(high);
        }
    }
}

/// The moment of a splash that says best what it is, and how close to look at it.
fn moment(splash: Splash) -> (f32, f32) {
    match splash {
        Splash::Hearts => (0.3, 2.2),
        Splash::Clap => (0.4, 1.35),
        Splash::Fine => (0.78, 1.4),
        Splash::Star => (0.8, 1.75),
        Splash::Angry => (0.5, 2.3),
        Splash::Zap => (0.42, 1.12),
        Splash::Smile => (1.3, 1.75),
        Splash::Bye => (0.34, 1.2),
    }
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "splashes last for seconds, not for ages"
)]
fn seconds(ms: f64) -> f32 {
    (ms / 1_000.0) as f32
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "screens are small"
)]
fn round(length: f64) -> u32 {
    length.round().max(1.0) as u32
}

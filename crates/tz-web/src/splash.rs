// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Splashes on the canvas over the picture, and the pictures on the buttons of both trays.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use tz_fx::{Item, Splash, Stage};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::dom::{Result, by_id, document, now, sleep, window};
use crate::settings::is_calm;
use crate::sound::{Speaker, score};

/// Sharp enough for every screen.
const BUTTON: u32 = 144;

struct Show {
    stage: RefCell<Stage>,
    /// Whether the next picture has been asked for.
    running: RefCell<bool>,
    next: RefCell<Option<Closure<dyn Fn()>>>,
    /// Whether the things to wear have their pictures.
    items: Cell<bool>,
}

/// Plays splashes. Does nothing if the browser can't draw in 3D: a call is still a call.
#[derive(Clone)]
pub struct Splashes(Option<Rc<Show>>);

impl Splashes {
    pub fn new() -> Self {
        Self(Show::new().ok())
    }

    pub fn can_draw(&self) -> bool {
        self.0.is_some()
    }

    /// Makes the figures and the pictures on the buttons, one at a time, so that the call doesn't
    /// notice.
    pub fn prepare(&self) {
        let Some(show) = self.0.clone() else { return };
        spawn_local(async move {
            while show.stage.borrow_mut().prepare().unwrap_or_default() {
                sleep(60).await;
            }
            show.finish().await;
            for splash in Splash::ALL {
                let _ = show.label("splash", splash as u8, |stage| stage.still(splash, BUTTON));
            }
        });
    }

    /// Makes the pictures of the things to wear.
    pub fn prepare_items(&self) {
        let Some(show) = self.0.clone() else { return };
        if show.items.replace(true) {
            return;
        }
        spawn_local(async move {
            for item in Item::ALL {
                show.finish().await;
                let _ = show.label("wear", item as u8, |stage| stage.item(item, BUTTON));
                sleep(30).await;
            }
        });
    }

    /// With `calm`, splashes are still pictures from now on.
    pub fn set_calm(&self, calm: bool) {
        if let Some(show) = &self.0 {
            show.stage.borrow_mut().set_calm(calm);
        }
    }

    /// Draws the picture for this moment once more, for someone who wants to copy it right now.
    pub fn draw_again(&self) {
        if let Some(show) = &self.0 {
            let _ = show.stage.borrow_mut().draw(now());
        }
    }

    /// Plays a splash. Without a speaker it makes no sound.
    pub fn play(&self, number: u8, speaker: Option<&Speaker>) {
        if let (Some(show), Some(splash)) = (&self.0, Splash::from_number(number)) {
            if let Some(speaker) = speaker {
                let _ = speaker.play(score(splash));
            }
            show.stage.borrow_mut().play(splash, now());
            show.run();
        }
    }
}

impl Show {
    fn new() -> Result<Rc<Self>> {
        let stage = RefCell::new(Stage::new(by_id("fx"), is_calm())?);
        let show = Rc::new(Self {
            stage,
            running: RefCell::new(false),
            next: RefCell::new(None),
            items: Cell::new(false),
        });
        let this = Rc::downgrade(&show);
        *show.next.borrow_mut() = Some(Closure::<dyn Fn()>::new(move || {
            let Some(show) = this.upgrade() else { return };
            let more = show.stage.borrow_mut().draw(now()).unwrap_or_default();
            *show.running.borrow_mut() = more;
            if more {
                show.ask();
            }
        }));
        Ok(show)
    }

    fn run(&self) {
        if !self.running.replace(true) {
            self.ask();
        }
    }

    fn ask(&self) {
        if let Some(next) = &*self.next.borrow() {
            let _ = window().request_animation_frame(next.as_ref().unchecked_ref());
        }
    }

    /// Waits until no splash is playing, because everything is drawn on the same canvas.
    async fn finish(&self) {
        while *self.running.borrow() {
            sleep(300).await;
        }
    }

    /// Puts a picture on a button.
    fn label(
        &self,
        name: &str,
        number: u8,
        draw: impl FnOnce(&mut Stage) -> Result<&HtmlCanvasElement>,
    ) -> Result {
        let Some(button) = document().get_element_by_id(&format!("{name}-{number}")) else {
            return Ok(());
        };
        let button: HtmlCanvasElement = button
            .query_selector("canvas")?
            .ok_or("a button without a canvas")?
            .unchecked_into();
        button.set_width(BUTTON);
        button.set_height(BUTTON);
        let pen: CanvasRenderingContext2d =
            button.get_context("2d")?.ok_or("no pen")?.unchecked_into();
        let mut stage = self.stage.borrow_mut();
        let picture = draw(&mut stage)?;
        pen.draw_image_with_html_canvas_element(picture, 0.0, 0.0)?;
        // Leaves the large canvas empty again.
        stage.draw(now()).map(drop)
    }
}

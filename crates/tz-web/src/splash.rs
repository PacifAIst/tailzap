//! Splashes: the tray with the eight buttons, and the canvas over the picture.

use std::cell::RefCell;
use std::rc::Rc;

use tz_fx::{Splash, Stage};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;
use web_sys::{CanvasRenderingContext2d, Element, HtmlCanvasElement};

use crate::dom::{Result, by_id, document, is_calm, now, sleep, window};
use crate::sound::Speaker;

/// Sharp enough for every screen.
const BUTTON: u32 = 144;

struct Show {
    stage: RefCell<Stage>,
    speaker: Option<Speaker>,
    /// Whether the next picture has been asked for.
    running: RefCell<bool>,
    next: RefCell<Option<Closure<dyn Fn()>>>,
}

/// Plays splashes. Does nothing if the browser can't draw in 3D: a call is still a call.
#[derive(Clone)]
pub struct Splashes(Option<Rc<Show>>);

impl Splashes {
    pub fn new() -> Self {
        Self(Show::new().ok())
    }

    /// Makes the figures and the pictures on the buttons, one at a time, so that the call doesn't
    /// notice.
    pub fn prepare(&self) {
        let Some(show) = self.0.clone() else { return };
        spawn_local(async move {
            while show.stage.borrow_mut().prepare().unwrap_or_default() {
                sleep(60).await;
            }
            // A splash from the other side may be playing on the same canvas.
            while *show.running.borrow() {
                sleep(300).await;
            }
            for splash in Splash::ALL {
                let _ = show.label(splash);
            }
        });
    }

    pub fn play(&self, number: u8, quiet: bool) {
        if let (Some(show), Some(splash)) = (&self.0, Splash::from_number(number)) {
            if let (Some(speaker), false) = (&show.speaker, quiet) {
                let _ = speaker.play(splash);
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
            speaker: Speaker::new().ok(),
            running: RefCell::new(false),
            next: RefCell::new(None),
        });
        let this = Rc::downgrade(&show);
        *show.next.borrow_mut() = Some(Closure::<dyn Fn()>::new(move || {
            let Some(show) = this.upgrade() else { return };
            let more = show.stage.borrow_mut().draw(now()).unwrap_or_default();
            *show.running.borrow_mut() = more;
            if more {
                show.ask();
            } else if let Some(speaker) = &show.speaker {
                speaker.rest();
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

    /// Draws the picture on one button.
    fn label(&self, splash: Splash) -> Result {
        let id = format!("splash-{}", splash as u8);
        let Some(button) = document().get_element_by_id(&id) else {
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
        let picture = stage.still(splash, BUTTON)?;
        pen.draw_image_with_html_canvas_element(picture, 0.0, 0.0)?;
        // Leaves the large canvas empty again.
        stage.draw(now()).map(drop)
    }
}

/// Opens or closes the tray.
pub fn toggle_tray() {
    let tray: Element = by_id("tray");
    let open = tray.has_attribute("hidden");
    show_tray(open);
}

pub fn show_tray(open: bool) {
    crate::dom::show("tray", open);
    crate::dom::set(
        "splash",
        "aria-expanded",
        if open { "true" } else { "false" },
    );
}

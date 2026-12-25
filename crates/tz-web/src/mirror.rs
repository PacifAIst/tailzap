// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! The own picture before it leaves: with things to wear on it, and something else behind the person.
//!
//! For every picture of the camera: keep it, cut out what the tracker (a worker, see `tz-face`) has
//! to see, and ask it where the head is and which points belong to a person. When the answer comes,
//! draw exactly that picture with everything on it. So nothing lags behind. Other pictures may wait
//! meanwhile.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use js_sys::{Array, Float32Array, Function, Reflect, Uint8Array};
use tz_fx::{Backdrop, Change, Item, Portrait};
use tz_wire::face::{Cut, Look, MASK, Seen, Skill};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;
use web_sys::{
    CanvasRenderingContext2d, ContextAttributes2d, HtmlCanvasElement, HtmlImageElement,
    HtmlVideoElement, MediaStream, MediaStreamTrack, MessageEvent, Worker, WorkerOptions,
    WorkerType,
};

use crate::dom::{Listener, Result, by_id, document, now, play, wait, window};
use crate::event::{Event, Events};

/// Without a face for this long, the person gets a hint.
const LOST_MS: f64 = 1_500.0;

pub enum News {
    /// The tracker is ready for something.
    Learned(Skill),
    /// The first changed picture is finished.
    Dressed,
    /// The face was found, or lost for a while.
    Face(bool),
    /// The tracker did not load, or it crashed.
    Broken,
    /// The browser has taken the graphics card away, as phones do with pages in the background.
    Lost,
}

/// Changes the own picture.
pub struct Mirror {
    glass: Rc<Glass>,
    _listeners: [Listener; 3],
}

struct Glass {
    this: Weak<Self>,
    events: Events,
    worker: Worker,
    /// What the tracker was asked to learn, and what it can do already.
    asked: RefCell<Vec<Skill>>,
    skills: RefCell<Vec<Skill>>,
    /// At most one item for each place.
    worn: RefCell<Vec<Item>>,
    /// What should be behind the person. Its drawing may still be loading.
    backdrop: Cell<Option<Backdrop>>,
    /// Plays the camera's own picture. Nobody sees it.
    camera: HtmlVideoElement,
    /// Cuts out what the tracker wants to see: the face, and the whole picture in small.
    face: CanvasRenderingContext2d,
    whole: CanvasRenderingContext2d,
    portrait: RefCell<Portrait>,
    /// What comes out.
    dressed: MediaStreamTrack,
    work: RefCell<Work>,
}

#[derive(Default)]
struct Work {
    running: bool,
    /// Goes up with every start, so that what belongs to an earlier one ends by itself.
    round: u32,
    /// What the tracker wants to see next.
    next: Option<Cut>,
    /// The pictures that wait for an answer, oldest first.
    waiting: VecDeque<usize>,
    /// The number of pictures so far.
    count: usize,
    /// When the last picture came, and the place in the video where it was.
    last: f64,
    time: f64,
    /// Since when no face has been there, and whether the page knows it.
    faceless: Option<f64>,
    hinted: bool,
    shown: bool,
}

impl Mirror {
    /// Prepares everything. Nothing is loaded yet.
    pub fn new(events: &Events) -> Result<Self> {
        let options = WorkerOptions::new();
        options.set_type(WorkerType::Module);
        let worker = Worker::new_with_options("face.js", &options)?;

        let canvas: HtmlCanvasElement = document().create_element("canvas")?.unchecked_into();
        let portrait = RefCell::new(Portrait::new(canvas.clone())?);
        let dressed: MediaStreamTrack = canvas
            .capture_stream()?
            .get_video_tracks()
            .get(0)
            .unchecked_into();
        // Like a camera, and not like a drawing.
        Reflect::set(&dressed, &"contentHint".into(), &"motion".into())?;

        let lost = events.clone();
        let lost = Listener::new(&canvas, "webglcontextlost", move |_| {
            lost.send(Event::Mirror(News::Lost));
        });
        let (face, whole) = (scissors()?, scissors()?);
        let glass = Rc::new_cyclic(|this| Glass {
            this: this.clone(),
            events: events.clone(),
            worker: worker.clone(),
            asked: RefCell::default(),
            skills: RefCell::default(),
            worn: RefCell::default(),
            backdrop: Cell::default(),
            camera: by_id("raw"),
            face,
            whole,
            portrait,
            dressed,
            work: RefCell::default(),
        });
        let (this, broken) = (Rc::downgrade(&glass), events.clone());
        let listeners = [
            Listener::new(&worker, "message", move |event| {
                if let Some(this) = this.upgrade() {
                    this.hear(&event.unchecked_into::<MessageEvent>().data());
                }
            }),
            Listener::new(&worker, "error", move |_| {
                broken.send(Event::Mirror(News::Broken));
            }),
            lost,
        ];
        Ok(Self {
            glass,
            _listeners: listeners,
        })
    }

    /// Starts to load what a skill needs. [`News::Learned`] follows.
    pub fn learn(&self, skill: Skill) {
        let mut asked = self.glass.asked.borrow_mut();
        if !asked.contains(&skill) {
            asked.push(skill);
            let _ = self.glass.worker.post_message(&skill.name().into());
        }
    }

    pub fn can(&self, skill: Skill) -> bool {
        self.glass.skills.borrow().contains(&skill)
    }

    /// Puts something on, or takes it off if it is on already.
    pub fn change(&self, item: Item) {
        let mut worn = self.glass.worn.borrow_mut();
        let on = worn.contains(&item);
        worn.retain(|other| other.place() != item.place());
        if !on {
            worn.push(item);
        }
    }

    pub fn wears(&self, item: Item) -> bool {
        self.glass.worn.borrow().contains(&item)
    }

    pub fn wears_something(&self) -> bool {
        !self.glass.worn.borrow().is_empty()
    }

    /// Everything that is worn.
    pub fn outfit(&self) -> Vec<Item> {
        self.glass.worn.borrow().clone()
    }

    pub fn undress(&self) {
        self.glass.worn.borrow_mut().clear();
    }

    /// Chooses what is behind the person. The one before stays until the new one is loaded.
    pub fn stand_before(&self, backdrop: Option<Backdrop>) {
        self.glass.backdrop.set(backdrop);
        let glass = Rc::clone(&self.glass);
        spawn_local(async move {
            let made = match backdrop {
                Some(new) => {
                    let drawing = match new.drawing() {
                        Some(file) => match load(file).await {
                            Ok(drawing) => Some(drawing),
                            Err(_) => return glass.events.send(Event::Mirror(News::Broken)),
                        },
                        None => None,
                    };
                    Some((new, drawing))
                }
                None => None,
            };
            // Something else may have been chosen meanwhile.
            if glass.backdrop.get() == backdrop
                && glass.portrait.borrow_mut().stand_before(made).is_err()
            {
                glass.events.send(Event::Mirror(News::Broken));
            }
        });
    }

    pub fn backdrop(&self) -> Option<Backdrop> {
        self.glass.backdrop.get()
    }

    /// Whether the camera's own picture can go out as it is.
    pub fn is_empty(&self) -> bool {
        !self.wears_something() && self.backdrop().is_none()
    }

    /// The changed picture. It never ends, and it stands still while there is nothing to change.
    pub fn track(&self) -> MediaStreamTrack {
        // Tracks have a function of their own called `clone`, which makes a new track. Not this one.
        Clone::clone(&self.glass.dressed)
    }

    /// Starts to change the pictures of a camera. [`News::Dressed`] tells when there is something to
    /// see.
    pub fn start(&self, camera: &MediaStreamTrack) {
        let glass = &self.glass;
        let Ok(stream) = MediaStream::new() else {
            return;
        };
        stream.add_track(camera);
        glass.camera.set_src_object(Some(&stream));
        play(&glass.camera);
        let mut work = glass.work.borrow_mut();
        let round = work.round + 1;
        // Answers that are still on their way belong to pictures that are still kept.
        *work = Work {
            running: true,
            round,
            waiting: std::mem::take(&mut work.waiting),
            count: work.count,
            last: now(),
            ..Work::default()
        };
        drop(work);
        glass.ask(round);
    }

    pub fn is_running(&self) -> bool {
        self.glass.work.borrow().running
    }

    /// Lets go of the camera.
    pub fn stop(&self) {
        self.glass.work.borrow_mut().running = false;
        self.glass.camera.set_src_object(None);
    }
}

impl Drop for Mirror {
    fn drop(&mut self) {
        self.stop();
        self.glass.worker.terminate();
        self.glass.dressed.stop();
    }
}

impl Glass {
    /// Asks the browser to call when the camera has a new picture.
    fn ask(&self, round: u32) {
        let this = self.this.clone();
        let ask = Reflect::get(&self.camera, &"requestVideoFrameCallback".into());
        let ask = ask.unwrap_or_default().dyn_into::<Function>().ok();
        let exact = ask.is_some();
        let next = Closure::once_into_js(move || {
            if let Some(this) = this.upgrade()
                && this.goes_on(round)
            {
                this.ask(round);
                // A picture that can't be used is no reason to stop.
                let _ = this.look(exact);
            }
        });
        let next = next.unchecked_ref::<Function>();
        let _ = match ask {
            Some(ask) => ask.call1(&self.camera, next).map(drop),
            // Older versions of Firefox. This calls more often than there are new pictures.
            None => window().request_animation_frame(next).map(drop),
        };
    }

    fn goes_on(&self, round: u32) -> bool {
        let work = self.work.borrow();
        work.running && work.round == round
    }

    /// Sends the newest picture to the tracker. `exact` means that it is new for sure.
    fn look(&self, exact: bool) -> Result {
        let mut work = self.work.borrow_mut();
        let (wide, high) = (self.camera.video_width(), self.camera.video_height());
        let time = self.camera.current_time();
        let same = !exact && time.total_cmp(&work.time).is_eq();
        let skills = self.skills.borrow();
        let face = skills.contains(&Skill::Face) && !self.worn.borrow().is_empty();
        let person = skills.contains(&Skill::Person) && self.portrait.borrow().backdrop().is_some();
        // If the tracker can't keep up, some pictures are left out.
        let late = work.waiting.len() >= Portrait::WAITING - 1;
        if !(face || person) || wide == 0 || same || late {
            return Ok(());
        }
        let seconds = short((now() - work.last) / 1_000.0);
        (work.time, work.last) = (time, now());
        let number = work.count;
        self.portrait.borrow_mut().keep(number, &self.camera)?;

        let (wide, high) = (short(wide.into()), short(high.into()));
        // The whole picture, as long as nobody has been found.
        let cut = work.next.unwrap_or(Cut {
            x: wide / 2.0,
            y: high / 2.0,
            size: wide.max(high),
            turn: 0.0,
            pixels: 128,
        });
        let nothing = JsValue::UNDEFINED;
        let around = if face {
            self.cut(&cut)?
        } else {
            nothing.clone()
        };
        let all = if person { self.shrink()? } else { nothing };
        let numbers = Look {
            cut,
            wide,
            high,
            seconds,
        }
        .pack();
        let message = Array::of3(&Float32Array::from(numbers.as_slice()), &around, &all);
        // The worker gets the points themselves, not a copy.
        let points = [around, all].into_iter().filter(JsValue::is_object);
        self.worker
            .post_message_with_transfer(&message, &points.collect::<Array>())?;
        work.waiting.push_back(number);
        work.count += 1;
        Ok(())
    }

    /// Cuts a turned square out of the picture. Returns its points.
    fn cut(&self, cut: &Cut) -> Result<JsValue> {
        let pen = &self.face;
        let side = u32::from(cut.pixels);
        fit(pen, side)?;
        let half = f64::from(side) / 2.0;
        let scale = f64::from(side) / f64::from(cut.size);
        pen.reset_transform()?;
        pen.clear_rect(0.0, 0.0, side.into(), side.into());
        pen.translate(half, half)?;
        pen.scale(scale, scale)?;
        pen.rotate((-cut.turn).into())?;
        pen.translate((-cut.x).into(), (-cut.y).into())?;
        pen.draw_image_with_html_video_element(&self.camera, 0.0, 0.0)?;
        points(pen, side)
    }

    /// Squeezes the whole picture into a small square. Returns its points.
    fn shrink(&self) -> Result<JsValue> {
        let (pen, side) = (&self.whole, f64::from(MASK));
        fit(pen, MASK)?;
        pen.draw_image_with_html_video_element_and_dw_and_dh(&self.camera, 0.0, 0.0, side, side)?;
        points(pen, MASK)
    }

    /// The tracker has said something.
    fn hear(&self, message: &JsValue) {
        if let Some(skill) = message.as_string().and_then(|name| Skill::from_name(&name)) {
            self.skills.borrow_mut().push(skill);
            self.events.send(Event::Mirror(News::Learned(skill)));
        } else if let Some(parts) = message.dyn_ref::<Array>() {
            self.answer(parts);
        } else {
            self.events.send(Event::Mirror(News::Broken));
        }
    }

    /// The tracker has answered. Draws the picture that it has looked at.
    fn answer(&self, parts: &Array) {
        let seen = parts.get(0).dyn_into::<Float32Array>().ok();
        let seen = seen.and_then(|numbers| Seen::unpack(&numbers.to_vec()));
        let mask = parts.get(1).dyn_into::<Uint8Array>().ok();
        let mask = mask.map(|mask| mask.to_vec());

        let mut work = self.work.borrow_mut();
        let Some(number) = work.waiting.pop_front() else {
            return;
        };
        if let Some(seen) = &seen {
            work.next = Some(seen.next);
        }
        if !work.running {
            return;
        }
        // The room must not be seen, so without a mask there is no picture.
        if self.backdrop.get().is_some() && mask.is_none() {
            return;
        }
        let head = seen.and_then(|seen| seen.head);
        let drawn = self.portrait.borrow_mut().draw(
            number,
            &Change {
                head: head.as_ref(),
                items: &self.worn.borrow(),
                mask: mask.as_deref(),
                t: short(now() / 1_000.0),
            },
        );
        if drawn.is_ok_and(|drawn| drawn) && !std::mem::replace(&mut work.shown, true) {
            self.events.send(Event::Mirror(News::Dressed));
        }
        let faceless = match (seen, work.faceless) {
            (Some(Seen { head: None, .. }), since) => Some(since.unwrap_or_else(now)),
            _ => None,
        };
        work.faceless = faceless;
        let hint = faceless.is_some_and(|since| now() - since > LOST_MS);
        if hint != std::mem::replace(&mut work.hinted, hint) {
            self.events.send(Event::Mirror(News::Face(!hint)));
        }
    }
}

/// A small canvas whose points are read often.
fn scissors() -> Result<CanvasRenderingContext2d> {
    let options = ContextAttributes2d::new();
    options.set_will_read_frequently(true);
    let canvas: HtmlCanvasElement = document().create_element("canvas")?.unchecked_into();
    let pen = canvas.get_context_with_context_options("2d", &options)?;
    Ok(pen.ok_or("no canvas")?.unchecked_into())
}

/// Gives the canvas of a pen this many points along each side.
fn fit(pen: &CanvasRenderingContext2d, side: u32) -> Result {
    let paper = pen.canvas().ok_or("no canvas")?;
    if paper.width() != side || paper.height() != side {
        paper.set_width(side);
        paper.set_height(side);
        // The picture is made much smaller. Without this, points would be left out.
        Reflect::set(pen, &"imageSmoothingQuality".into(), &"medium".into())?;
    }
    Ok(())
}

/// The red, green, blue and one unused byte of all points.
fn points(pen: &CanvasRenderingContext2d, side: u32) -> Result<JsValue> {
    let points = pen.get_image_data(0, 0, side.cast_signed(), side.cast_signed())?;
    Reflect::get(&Reflect::get(&points, &"data".into())?, &"buffer".into())
}

/// A drawing that belongs to the page.
async fn load(file: &str) -> Result<HtmlImageElement> {
    let image = HtmlImageElement::new()?;
    image.set_src(file);
    wait(image.decode()).await?;
    Ok(image)
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "seconds and points of a picture are few"
)]
fn short(number: f64) -> f32 {
    number as f32
}

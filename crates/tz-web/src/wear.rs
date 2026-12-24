//! Things to wear. The camera's pictures go through the face tracker and come back dressed.
//!
//! For every picture: keep it, cut out the face, and ask the tracker (a worker, see `tz-face`) where
//! the head is. When the answer comes, draw exactly that picture together with the hat. So nothing
//! lags behind the head. Other pictures may wait meanwhile.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use js_sys::{Array, Float32Array, Function, Reflect};
use tz_fx::{Item, Portrait};
use tz_wire::face::{Cut, Look, Seen};
use wasm_bindgen::prelude::*;
use web_sys::{
    CanvasRenderingContext2d, ContextAttributes2d, HtmlCanvasElement, HtmlVideoElement,
    MediaStream, MediaStreamTrack, MessageEvent, Worker, WorkerOptions, WorkerType,
};

use crate::dom::{Listener, Result, by_id, document, now, window};
use crate::event::{Event, Events};

/// Without a face for this long, the person gets a hint.
const LOST_MS: f64 = 1_500.0;

pub enum News {
    /// The tracker is loaded.
    Ready,
    /// The first dressed picture is finished.
    Dressed,
    /// The face was found, or lost for a while.
    Face(bool),
    /// The tracker did not load, or it crashed.
    Broken,
}

/// Everything there is to wear, and what the person has on.
pub struct Closet {
    mirror: Rc<Mirror>,
    _listeners: [Listener; 2],
}

struct Mirror {
    this: Weak<Self>,
    events: Events,
    worker: Worker,
    ready: Cell<bool>,
    /// At most one item for each place.
    worn: RefCell<Vec<Item>>,
    /// Plays the camera's own picture. Nobody sees it.
    camera: HtmlVideoElement,
    /// Cuts out what the tracker wants to see.
    scissors: CanvasRenderingContext2d,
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

impl Closet {
    /// Starts to load the tracker. [`News::Ready`] follows.
    pub fn open(events: &Events) -> Result<Self> {
        let options = WorkerOptions::new();
        options.set_type(WorkerType::Module);
        let worker = Worker::new_with_options("face.js", &options)?;

        let create = |name: &str| document().create_element(name);
        let options = ContextAttributes2d::new();
        options.set_will_read_frequently(true);
        let scissors = create("canvas")?
            .unchecked_into::<HtmlCanvasElement>()
            .get_context_with_context_options("2d", &options)?
            .ok_or("no canvas")?
            .unchecked_into();
        let canvas: HtmlCanvasElement = create("canvas")?.unchecked_into();
        let portrait = RefCell::new(Portrait::new(canvas.clone())?);
        let dressed: MediaStreamTrack = canvas
            .capture_stream()?
            .get_video_tracks()
            .get(0)
            .unchecked_into();
        // Like a camera, and not like a drawing.
        Reflect::set(&dressed, &"contentHint".into(), &"motion".into())?;

        let mirror = Rc::new_cyclic(|this| Mirror {
            this: this.clone(),
            events: events.clone(),
            worker: worker.clone(),
            ready: Cell::new(false),
            worn: RefCell::default(),
            camera: by_id("raw"),
            scissors,
            portrait,
            dressed,
            work: RefCell::default(),
        });
        let (this, broken) = (Rc::downgrade(&mirror), events.clone());
        let listeners = [
            Listener::new(&worker, "message", move |event| {
                if let Some(this) = this.upgrade() {
                    this.answer(&event.unchecked_into::<MessageEvent>().data());
                }
            }),
            Listener::new(&worker, "error", move |_| {
                broken.send(Event::Closet(News::Broken));
            }),
        ];
        Ok(Self {
            mirror,
            _listeners: listeners,
        })
    }

    pub fn is_ready(&self) -> bool {
        self.mirror.ready.get()
    }

    /// Puts something on, or takes it off if it is on already.
    pub fn change(&self, item: Item) {
        let mut worn = self.mirror.worn.borrow_mut();
        let on = worn.contains(&item);
        worn.retain(|other| other.place() != item.place());
        if !on {
            worn.push(item);
        }
    }

    pub fn wears(&self, item: Item) -> bool {
        self.mirror.worn.borrow().contains(&item)
    }

    pub fn is_empty(&self) -> bool {
        self.mirror.worn.borrow().is_empty()
    }

    pub fn undress(&self) {
        self.mirror.worn.borrow_mut().clear();
    }

    /// The dressed picture. It never ends, and it stands still while nothing is worn.
    pub fn track(&self) -> MediaStreamTrack {
        // Tracks have a function of their own called `clone`, which makes a new track. Not this one.
        Clone::clone(&self.mirror.dressed)
    }

    /// Starts to dress the pictures of a camera. [`News::Dressed`] tells when there is something to
    /// see.
    pub fn start(&self, camera: &MediaStreamTrack) {
        let mirror = &self.mirror;
        let Ok(stream) = MediaStream::new() else {
            return;
        };
        stream.add_track(camera);
        mirror.camera.set_src_object(Some(&stream));
        let _ = mirror.camera.play();
        let mut work = mirror.work.borrow_mut();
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
        mirror.ask(round);
    }

    /// Lets go of the camera.
    pub fn stop(&self) {
        self.mirror.work.borrow_mut().running = false;
        self.mirror.camera.set_src_object(None);
    }
}

impl Drop for Closet {
    fn drop(&mut self) {
        self.stop();
        self.mirror.worker.terminate();
        self.mirror.dressed.stop();
    }
}

impl Mirror {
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

    /// Sends the face in the newest picture to the tracker. `exact` means that it is new for sure.
    fn look(&self, exact: bool) -> Result {
        let mut work = self.work.borrow_mut();
        let (wide, high) = (self.camera.video_width(), self.camera.video_height());
        let time = self.camera.current_time();
        let same = !exact && time.total_cmp(&work.time).is_eq();
        // If the tracker can't keep up, some pictures are left out.
        if !self.ready.get() || wide == 0 || same || work.waiting.len() >= Portrait::WAITING - 1 {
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
        let side = u32::from(cut.pixels);
        let pen = &self.scissors;
        let paper = pen.canvas().ok_or("no canvas")?;
        if paper.width() != side {
            paper.set_width(side);
            paper.set_height(side);
        }
        let half = f64::from(side) / 2.0;
        let scale = f64::from(side) / f64::from(cut.size);
        pen.reset_transform()?;
        pen.clear_rect(0.0, 0.0, side.into(), side.into());
        pen.translate(half, half)?;
        pen.scale(scale, scale)?;
        pen.rotate((-cut.turn).into())?;
        pen.translate((-cut.x).into(), (-cut.y).into())?;
        pen.draw_image_with_html_video_element(&self.camera, 0.0, 0.0)?;
        let points = pen.get_image_data(0, 0, side.cast_signed(), side.cast_signed())?;

        let points = Reflect::get(&Reflect::get(&points, &"data".into())?, &"buffer".into())?;
        let numbers = Look {
            cut,
            wide,
            high,
            seconds,
        }
        .pack();
        let message = Array::of2(&Float32Array::from(numbers.as_slice()), &points);
        // The worker gets the points themselves, not a copy.
        self.worker
            .post_message_with_transfer(&message, &Array::of1(&points))?;
        work.waiting.push_back(number);
        work.count += 1;
        Ok(())
    }

    /// The tracker has answered. Draws the picture that it has looked at.
    fn answer(&self, message: &JsValue) {
        let Some(numbers) = message.dyn_ref::<Float32Array>() else {
            return self.events.send(Event::Closet(News::Broken));
        };
        let numbers = numbers.to_vec();
        if numbers.is_empty() {
            self.ready.set(true);
            return self.events.send(Event::Closet(News::Ready));
        }
        let mut work = self.work.borrow_mut();
        let (Some(seen), Some(number)) = (Seen::unpack(&numbers), work.waiting.pop_front()) else {
            return;
        };
        work.next = Some(seen.next);
        if !work.running {
            return;
        }
        let drawn = self.portrait.borrow_mut().draw(
            number,
            seen.head.as_ref(),
            &self.worn.borrow(),
            short(now() / 1_000.0),
        );
        if drawn.is_ok() && !std::mem::replace(&mut work.shown, true) {
            self.events.send(Event::Closet(News::Dressed));
        }
        let faceless = match (seen.head, work.faceless) {
            (Some(_), _) => None,
            (None, Some(since)) => Some(since),
            (None, None) => Some(now()),
        };
        work.faceless = faceless;
        let hint = faceless.is_some_and(|since| now() - since > LOST_MS);
        if hint != std::mem::replace(&mut work.hinted, hint) {
            self.events.send(Event::Closet(News::Face(!hint)));
        }
    }
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "seconds and points of a picture are few"
)]
fn short(number: f64) -> f32 {
    number as f32
}

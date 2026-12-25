// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Connects the tracker to the page. It runs in a worker of its own, so that the page and the
//! encryption never wait for it.

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::{Array, ArrayBuffer, Float32Array, Uint8Array};
use tz_wire::face::{Look, Seen, Skill};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{DedicatedWorkerGlobalScope, MessageEvent, Response};

use crate::{Cutter, Tracker};

struct Worker {
    scope: DedicatedWorkerGlobalScope,
    tracker: RefCell<Option<Tracker>>,
    cutter: RefCell<Option<Cutter>>,
}

/// Starts the tracker. It can't do anything yet: the page says what it should learn.
#[wasm_bindgen(start)]
fn start() {
    let worker = Rc::new(Worker {
        scope: js_sys::global().unchecked_into(),
        tracker: RefCell::default(),
        cutter: RefCell::default(),
    });
    let this = Rc::clone(&worker);
    let on_message = Closure::<dyn Fn(MessageEvent)>::new(move |event: MessageEvent| {
        let data = event.data();
        if let Some(name) = data.as_string() {
            let this = Rc::clone(&this);
            spawn_local(async move {
                let learned = match Skill::from_name(&name) {
                    Some(skill) => this.learn(skill).await,
                    None => None,
                };
                // Nothing means that something is broken.
                let _ = this.scope.post_message(&learned.into());
            });
        } else {
            this.look(&data.unchecked_into());
        }
    });
    worker
        .scope
        .set_onmessage(Some(on_message.as_ref().unchecked_ref()));
    on_message.forget();
}

impl Worker {
    /// Loads the networks for something. Returns its name.
    async fn learn(&self, skill: Skill) -> Option<&'static str> {
        match skill {
            Skill::Face => {
                let find = self.load("networks/detect.tflite").await?;
                let follow = self.load("networks/landmark.tflite").await?;
                *self.tracker.borrow_mut() = Some(Tracker::read(&find, &follow)?);
            }
            Skill::Person => {
                let person = self.load("networks/person.tflite").await?;
                *self.cutter.borrow_mut() = Some(Cutter::read(&person)?);
            }
        }
        Some(skill.name())
    }

    /// A file that belongs to the page.
    async fn load(&self, name: &str) -> Option<Vec<u8>> {
        let answer = JsFuture::from(self.scope.fetch_with_str(name)).await.ok()?;
        let answer: Response = answer.unchecked_into();
        if !answer.ok() {
            return None;
        }
        let bytes = JsFuture::from(answer.array_buffer().ok()?).await.ok()?;
        Some(Uint8Array::new(&bytes).to_vec())
    }

    /// Looks at one picture: the numbers, the points around the face, and all points.
    fn look(&self, parts: &Array) {
        let numbers = parts.get(0).unchecked_into::<Float32Array>().to_vec();
        let Some(look) = Look::unpack(&numbers) else {
            return;
        };
        let points = |at: u32| {
            let points = parts.get(at).dyn_into::<ArrayBuffer>().ok()?;
            Some(Uint8Array::new(&points).to_vec())
        };
        let seen = || {
            let (points, mut tracker) = (points(1)?, self.tracker.borrow_mut());
            let tracker = tracker.as_mut()?;
            let head = tracker.look(&look, &points);
            let next = tracker.cut(look.wide, look.high);
            Some(Float32Array::from(Seen { head, next }.pack().as_slice()))
        };
        let mask = || {
            let (points, mut cutter) = (points(2)?, self.cutter.borrow_mut());
            let mask = cutter.as_mut()?.look(&points, look.seconds);
            Some(Uint8Array::from(mask.as_slice()))
        };
        let (seen, mask) = (seen(), mask());
        let answer = Array::of2(&seen.into(), &mask.into());
        let _ = self.scope.post_message(&answer);
    }
}

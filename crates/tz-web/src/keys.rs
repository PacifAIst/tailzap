// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! The page's side of the worker that holds the keys. See the crate `tz-cipher`.

use js_sys::Uint8Array;
use tz_wire::keys::{Order, Report};
use wasm_bindgen::JsCast;
use web_sys::{MessageEvent, RtcRtpScriptTransform, Worker, WorkerOptions, WorkerType};

use crate::dom::{Listener, Result};
use crate::event::{Event, Events};

pub struct Keys(Worker);

impl Keys {
    /// Starts the worker. It says [`Report::Ready`] when it is running.
    pub fn start(events: &Events) -> Result<Self> {
        let options = WorkerOptions::new();
        options.set_type(WorkerType::Module);
        let worker = Worker::new_with_options("keys.js", &options)?;
        let news = events.clone();
        Listener::new(&worker, "message", move |event| {
            let data = event
                .unchecked_into::<MessageEvent>()
                .data()
                .dyn_into::<Uint8Array>();
            if let Some(report) = data.ok().and_then(|bytes| Report::unpack(&bytes.to_vec())) {
                news.send(Event::Keys(report));
            }
        })
        .forever();
        let news = events.clone();
        Listener::new(&worker, "error", move |_| news.send(Event::KeysBroken)).forever();
        Ok(Self(worker))
    }

    pub fn order(&self, order: &Order) {
        let message = Uint8Array::from(order.pack().as_slice());
        // The worker gets the message itself, not a copy, so no secret stays behind.
        let _ = self
            .0
            .post_message_with_transfer(&message, &js_sys::Array::of1(&message.buffer()));
    }

    /// Sends the frames of one track through the worker. `way` is one of "audio out", "audio in",
    /// "video out" and "video in".
    pub fn transform(&self, way: &str) -> Result<RtcRtpScriptTransform> {
        RtcRtpScriptTransform::new_with_options(&self.0, &way.into())
    }
}

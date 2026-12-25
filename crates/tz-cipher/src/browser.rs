// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Connects the cipher to the browser: messages to and from the page, frames to and from the call.

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::{Object, Reflect, Uint8Array};
use tz_crypto::{Stream, SystemEntropy};
use tz_wire::keys::{Order, Report};
use wasm_bindgen::prelude::*;
use web_sys::{
    DedicatedWorkerGlobalScope, MessageEvent, Performance, RtcEncodedAudioFrame,
    RtcEncodedVideoFrame, RtcEncodedVideoFrameType, RtcRtpScriptTransformer, RtcTransformEvent,
    TransformStream, TransformStreamDefaultController,
};

use crate::Cipher;

const TICK_MS: i32 = 1_000;

struct Worker {
    scope: DedicatedWorkerGlobalScope,
    clock: Performance,
    cipher: RefCell<Cipher>,
    /// The frame that is being worked on. Reused, so that no memory is asked for on every frame.
    frame: RefCell<Vec<u8>>,
}

/// Starts the cipher. The page waits for [`Report::Ready`].
#[wasm_bindgen(start)]
fn start() -> Result<(), JsValue> {
    let scope: DedicatedWorkerGlobalScope = js_sys::global().unchecked_into();
    let clock = scope.performance().ok_or("this browser has no clock")?;
    let worker = Rc::new(Worker {
        scope,
        clock,
        cipher: RefCell::default(),
        frame: RefCell::default(),
    });

    let this = Rc::clone(&worker);
    let on_message = Closure::<dyn Fn(MessageEvent)>::new(move |event: MessageEvent| {
        let Ok(message) = event.data().dyn_into::<Uint8Array>() else {
            return;
        };
        let order = Order::unpack(&message.to_vec());
        // It may contain the secret of the link.
        message.fill(0, 0, message.length());
        if let Some(order) = order {
            let reports = this
                .cipher
                .borrow_mut()
                .handle(this.now(), order, &mut SystemEntropy);
            this.report(&reports);
        }
    });
    worker
        .scope
        .set_onmessage(Some(on_message.as_ref().unchecked_ref()));
    on_message.forget();

    let this = Rc::clone(&worker);
    let on_transform =
        Closure::<dyn Fn(RtcTransformEvent)>::new(move |event: RtcTransformEvent| {
            // Without this, the browser holds the frames back, and none of them leaves unencrypted.
            let _ = this.attach(&event.transformer());
        });
    Reflect::set(
        &worker.scope,
        &"onrtctransform".into(),
        on_transform.as_ref(),
    )?;
    on_transform.forget();

    let this = Rc::clone(&worker);
    let on_tick = Closure::<dyn Fn()>::new(move || {
        let mut reports = this
            .cipher
            .borrow_mut()
            .tick(this.now(), &mut SystemEntropy);
        reports.push(Report::Second);
        this.report(&reports);
    });
    worker
        .scope
        .set_interval_with_callback_and_timeout_and_arguments_0(
            on_tick.as_ref().unchecked_ref(),
            TICK_MS,
        )?;
    on_tick.forget();

    worker.report(&[Report::Ready]);
    Ok(())
}

impl Worker {
    /// Milliseconds since the worker started. Never goes back.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn now(&self) -> u64 {
        self.clock.now() as u64
    }

    fn report(&self, reports: &[Report]) {
        for report in reports {
            let _ = self
                .scope
                .post_message(&Uint8Array::from(report.pack().as_slice()));
        }
    }

    /// Puts the cipher into one of the four ways that frames take: sound or picture, out or in.
    fn attach(self: &Rc<Self>, transformer: &RtcRtpScriptTransformer) -> Result<(), JsValue> {
        let (stream, out) = match transformer.options().as_string().as_deref() {
            Some("audio out") => (Stream::Audio, true),
            Some("audio in") => (Stream::Audio, false),
            Some("video out") => (Stream::Video, true),
            Some("video in") => (Stream::Video, false),
            _ => return Err("unknown way".into()),
        };
        let this = Rc::clone(self);
        let work = Closure::<dyn Fn(JsValue, TransformStreamDefaultController)>::new(
            move |frame: JsValue, next: TransformStreamDefaultController| {
                if this.work(stream, out, &frame) {
                    let _ = next.enqueue_with_chunk(&frame);
                }
            },
        );
        let steps = Object::new();
        Reflect::set(&steps, &"transform".into(), &work.into_js_value())?;
        let cipher = TransformStream::new_with_transformer(&steps)?;
        // The pipe breaks when the call ends. That is not an error.
        let ignore = Closure::<dyn FnMut(JsValue)>::new(|_| {}).into_js_value();
        let ignore = ignore.unchecked_ref::<js_sys::Function>();
        for end in [
            transformer.readable().pipe_to(&cipher.writable()),
            cipher.readable().pipe_to(&transformer.writable()),
        ] {
            Reflect::get(&end, &"catch".into())?
                .unchecked_into::<js_sys::Function>()
                .call1(&end, ignore)?;
        }
        Ok(())
    }

    /// Encrypts or decrypts one frame. Returns whether it may go on.
    fn work(&self, stream: Stream, out: bool, frame: &JsValue) -> bool {
        let video = frame.unchecked_ref::<RtcEncodedVideoFrame>();
        let audio = frame.unchecked_ref::<RtcEncodedAudioFrame>();
        let is_video = stream == Stream::Video;
        let data = if is_video { video.data() } else { audio.data() };
        let data = Uint8Array::new(&data);
        let mut bytes = self.frame.borrow_mut();
        bytes.resize(data.length() as usize, 0);
        data.copy_to(&mut bytes);

        let mut cipher = self.cipher.borrow_mut();
        let good = if out {
            let key_frame = is_video && video.type_() == RtcEncodedVideoFrameType::Key;
            cipher.seal(self.now(), stream, key_frame, &mut bytes)
        } else {
            let (good, reports) = cipher.open(self.now(), stream, &mut bytes, &mut SystemEntropy);
            self.report(&reports);
            good
        };
        if good {
            let data = Uint8Array::from(bytes.as_slice()).buffer();
            if is_video {
                video.set_data(&data);
            } else {
                audio.set_data(&data);
            }
        }
        good
    }
}

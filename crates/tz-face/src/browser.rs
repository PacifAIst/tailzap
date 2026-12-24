//! Connects the tracker to the page. It runs in a worker of its own, so that the page and the
//! encryption never wait for it.

use std::cell::RefCell;

use js_sys::{Array, ArrayBuffer, Float32Array, Uint8Array};
use tz_wire::face::{Look, Seen};
use wasm_bindgen::prelude::*;
use web_sys::{DedicatedWorkerGlobalScope, MessageEvent};

use crate::Tracker;

/// Starts the tracker. An empty message tells the page that it is ready.
#[wasm_bindgen(start)]
fn start() {
    let scope: DedicatedWorkerGlobalScope = js_sys::global().unchecked_into();
    let tracker = RefCell::new(Tracker::new());
    let answer = scope.clone();
    let on_message = Closure::<dyn Fn(MessageEvent)>::new(move |event: MessageEvent| {
        // The numbers, and the points of the cut.
        let parts: Array = event.data().unchecked_into();
        let numbers = parts.get(0).unchecked_into::<Float32Array>().to_vec();
        let Some(look) = Look::unpack(&numbers) else {
            return;
        };
        let points = Uint8Array::new(&parts.get(1).unchecked_into::<ArrayBuffer>()).to_vec();
        let mut tracker = tracker.borrow_mut();
        let head = tracker.look(&look, &points);
        let next = tracker.cut(look.wide, look.high);
        let seen = Seen { head, next }.pack();
        let _ = answer.post_message(&Float32Array::from(seen.as_slice()));
    });
    scope.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
    on_message.forget();
    let _ = scope.post_message(&Float32Array::new_with_length(0));
}

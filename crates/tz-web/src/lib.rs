//! The page of tailzap.
//!
//! `app` decides what happens. `call` is the connection between the two browsers, `server` the one
//! to the handshake server, and `keys` the one to the worker that encrypts everything.

mod app;
mod call;
mod dom;
mod event;
mod keys;
mod media;
mod over;
mod qr;
mod server;
mod settings;
mod sound;
mod splash;
mod tail;
mod tray;
mod turn;
mod wear;

use wasm_bindgen::prelude::*;

/// Starts the page.
#[wasm_bindgen(start)]
pub fn start() {
    std::panic::set_hook(Box::new(|info| {
        web_sys::console::error_1(&info.to_string().into());
    }));
    wasm_bindgen_futures::spawn_local(app::run());
}

// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! The page of tailzap.
//!
//! `app` decides what happens. `call` is the connection between the two browsers, `server` the one
//! to the handshake server, and `keys` the one to the worker that encrypts everything. `mirror`
//! changes the own picture before it leaves, and `booth` the own voice. `language` and `words` are about
//! what the page says.

mod app;
mod booth;
mod call;
mod chat;
mod dom;
mod event;
mod files;
mod film;
mod full;
mod keys;
mod language;
mod media;
mod mirror;
mod over;
mod phone;
mod qr;
mod scan;
mod server;
mod settings;
mod shot;
mod sound;
mod splash;
mod tail;
mod tray;
mod turn;
mod words;
mod zap;

use wasm_bindgen::prelude::*;

/// Starts the page.
#[wasm_bindgen(start)]
pub fn start() {
    std::panic::set_hook(Box::new(|info| {
        web_sys::console::error_1(&info.to_string().into());
    }));
    wasm_bindgen_futures::spawn_local(app::run());
}

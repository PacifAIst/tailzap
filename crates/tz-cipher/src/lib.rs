// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! The part of tailzap that holds the keys.
//!
//! It runs in a worker, apart from the page. The page gives it an [`Order`](tz_wire::keys::Order)
//! and gets a [`Report`](tz_wire::keys::Report) back, but never a key. Everything that leaves the browser is written and sealed here: the
//! handshake, the key rounds, the text messages, and every frame of sound and picture.
//!
//! [`Cipher`] has the rules and knows nothing about browsers. `browser` connects it to one.

#[cfg(target_arch = "wasm32")]
mod browser;
mod cipher;
mod letter;

pub use cipher::Cipher;

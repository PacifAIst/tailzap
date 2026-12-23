//! The part of tailzap that holds the keys.
//!
//! It runs in a worker, apart from the page. The page gives it an [`Order`] and gets a [`Report`]
//! back, but never a key. Everything that leaves the browser is written and sealed here: the
//! handshake, the key rounds, the text messages, and every frame of sound and picture.
//!
//! [`Cipher`] has the rules and knows nothing about browsers. `browser` connects it to one.

#[cfg(target_arch = "wasm32")]
mod browser;
mod cipher;
mod wire;

pub use cipher::Cipher;
pub use wire::{Order, Report};

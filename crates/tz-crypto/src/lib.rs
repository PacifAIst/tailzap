// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! The encryption of tailzap.
//!
//! Everything here is pure computation: no network, no clock, no browser. The caller passes in the
//! time and the random numbers, so every rule can be tested on any computer.
//!
//! - [`LinkSecret`]: the 32 random bytes that travel in the link, and nowhere else.
//! - [`Session`]: one call. It seals the handshake so that the server in the middle can't read it,
//!   agrees on a fresh X25519 + ML-KEM-1024 key every two minutes, and encrypts each audio frame,
//!   video frame and data message with it.
//!
//! X25519, ML-KEM and ChaCha20-Poly1305 come from existing libraries. Only the protocol around
//! them is written here. It follows the key pump of `PostQPN`. `docs/PROTOCOL.md` describes every
//! byte of it.

mod entropy;
mod error;
mod frames;
mod hybrid;
mod kdf;
mod link;
mod session;
mod signal;

pub use entropy::{Entropy, SystemEntropy};
pub use error::{Error, LinkError};
pub use frames::{OVERHEAD, Stream};
pub use link::LinkSecret;
pub use session::{Reply, Session, Timers};

/// The two sides of a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Who was in the room first, normally the person who made the link. Starts every key round.
    A,
    /// Who came second. Answers.
    B,
}

impl Role {
    /// The names of what this side sends and what it receives.
    fn directions(self) -> (&'static str, &'static str) {
        match self {
            Self::A => ("a2b", "b2a"),
            Self::B => ("b2a", "a2b"),
        }
    }
}

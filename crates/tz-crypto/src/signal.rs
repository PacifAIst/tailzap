// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Seals the messages that go through the handshake server.

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use zeroize::Zeroizing;

use crate::entropy::{Entropy, random};
use crate::{Error, Role};

const NONCE: usize = 24;
const COUNT: usize = 4;
const TAG: usize = 16;

/// One pair of keys for the handshake channel.
///
/// The keys made from the link stay the same if a page is reloaded, so every message gets a random
/// 24-byte nonce. A counter inside each message stops the server from sending an old one again.
pub(crate) struct Seal {
    tx: XChaCha20Poly1305,
    rx: XChaCha20Poly1305,
    sent: u32,
    seen: u32,
}

impl Seal {
    /// `key` derives the key of one direction from its name.
    pub(crate) fn new(role: Role, key: impl Fn(&[u8]) -> Zeroizing<[u8; 32]>) -> Self {
        let cipher = |direction: &str| XChaCha20Poly1305::new(&(*key(direction.as_bytes())).into());
        let (tx, rx) = role.directions();
        Self {
            tx: cipher(tx),
            rx: cipher(rx),
            sent: 0,
            seen: 0,
        }
    }

    pub(crate) fn seal(&mut self, message: &[u8], rng: &mut dyn Entropy) -> Result<Vec<u8>, Error> {
        self.sent = self.sent.checked_add(1).ok_or(Error::NoKey)?;
        let nonce = random::<NONCE>(rng);
        let numbered = [self.sent.to_le_bytes().as_slice(), message].concat();
        let sealed = self
            .tx
            .encrypt(&XNonce::from(*nonce), numbered.as_slice())
            .map_err(|_| Error::Malformed)?;
        Ok([nonce.as_slice(), &sealed].concat())
    }

    pub(crate) fn open(&mut self, sealed: &[u8]) -> Result<Vec<u8>, Error> {
        if sealed.len() < NONCE + COUNT + TAG {
            return Err(Error::Malformed);
        }
        let (nonce, sealed) = sealed.split_at(NONCE);
        let nonce = XNonce::try_from(nonce).map_err(|_| Error::Malformed)?;
        let mut message = self
            .rx
            .decrypt(&nonce, sealed)
            .map_err(|_| Error::Undecryptable)?;
        let count: [u8; COUNT] = message[..COUNT].try_into().map_err(|_| Error::Malformed)?;
        let count = u32::from_le_bytes(count);
        if count <= self.seen {
            return Err(Error::Replayed);
        }
        self.seen = count;
        Ok(message.split_off(COUNT))
    }
}

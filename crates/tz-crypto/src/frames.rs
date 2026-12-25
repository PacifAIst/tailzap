// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Encrypts audio frames, video frames, messages and files with the keys of one epoch.
//!
//! ```text
//! [clear bytes][ciphertext][tag 16][number of clear bytes 1][epoch 1][counter 4]
//! ```

use chacha20poly1305::aead::{AeadInOut, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Nonce, Tag};

use crate::kdf::{Root, expand};
use crate::{Error, Role};

const TAG: usize = 16;
const COUNTER: usize = 4;

/// The bytes that encryption adds to a frame.
pub const OVERHEAD: usize = TAG + 1 + 1 + COUNTER;

/// What a frame carries. Each kind has its own key in each direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    /// Sound.
    Audio,
    /// Picture.
    Video,
    /// Splashes, text and other short messages.
    Data,
    /// The content of files.
    File,
}

/// The four streams of the page, plus one for the key rounds themselves.
const STREAMS: [&str; 5] = ["audio", "video", "data", "file", "round"];
/// The stream that the key rounds use.
pub(crate) const ROUND: usize = 4;

/// The keys and counters of one epoch.
pub(crate) struct Epoch {
    pub(crate) number: u32,
    /// When this side switched to it.
    pub(crate) since: u64,
    tx: [(ChaCha20Poly1305, u32); STREAMS.len()],
    rx: [(ChaCha20Poly1305, Window); STREAMS.len()],
}

impl Epoch {
    pub(crate) fn new(number: u32, root: &Root, role: Role) -> Self {
        let cipher = |direction: &str, stream: &str| {
            let context = [direction, " ", stream].concat();
            ChaCha20Poly1305::new(
                &(*expand::<32>(root, "tailzap v1 frame", context.as_bytes())).into(),
            )
        };
        let (tx, rx) = role.directions();
        Self {
            number,
            since: 0,
            tx: STREAMS.map(|stream| (cipher(tx, stream), 0)),
            rx: STREAMS.map(|stream| (cipher(rx, stream), Window::default())),
        }
    }

    /// The byte that tells the receiver which keys to use.
    pub(crate) fn mark(&self) -> u8 {
        self.number.to_le_bytes()[0]
    }

    /// Encrypts `frame` in place, except for its first `clear` bytes. Those stay readable, but the
    /// receiver notices if they change.
    pub(crate) fn seal(
        &mut self,
        stream: usize,
        clear: u8,
        frame: &mut Vec<u8>,
    ) -> Result<(), Error> {
        let mark = self.mark();
        let (cipher, counter) = &mut self.tx[stream];
        let now = *counter;
        *counter = now.checked_add(1).ok_or(Error::NoKey)?;
        // A frame that is shorter than its clear part stays readable as a whole.
        let clear = clear.min(u8::try_from(frame.len()).unwrap_or(u8::MAX));
        let (header, body) = frame.split_at_mut(clear.into());
        let tag = cipher
            .encrypt_inout_detached(&nonce(now), header, body.into())
            .map_err(|_| Error::Malformed)?;
        frame.extend_from_slice(&tag);
        frame.extend_from_slice(&[clear, mark]);
        frame.extend_from_slice(&now.to_le_bytes());
        Ok(())
    }

    /// Checks and decrypts `frame` in place. On an error its content is useless and must be
    /// dropped.
    pub(crate) fn open(&mut self, stream: usize, frame: &mut Vec<u8>) -> Result<(), Error> {
        let body = frame.len().checked_sub(OVERHEAD).ok_or(Error::Malformed)?;
        let tag: [u8; TAG] = frame[body..body + TAG]
            .try_into()
            .map_err(|_| Error::Malformed)?;
        let counter: [u8; COUNTER] = frame[body + TAG + 2..]
            .try_into()
            .map_err(|_| Error::Malformed)?;
        let counter = u32::from_le_bytes(counter);
        let clear = usize::from(frame[body + TAG]);
        if clear > body {
            return Err(Error::Malformed);
        }
        let (cipher, window) = &mut self.rx[stream];
        if window.seen(counter) {
            return Err(Error::Replayed);
        }
        frame.truncate(body);
        let (header, body) = frame.split_at_mut(clear);
        cipher
            .decrypt_inout_detached(&nonce(counter), header, body.into(), &Tag::from(tag))
            .map_err(|_| Error::Undecryptable)?;
        window.mark(counter);
        Ok(())
    }
}

/// The epoch byte of a sealed frame.
pub(crate) fn mark_of(frame: &[u8]) -> Result<u8, Error> {
    if frame.len() < OVERHEAD {
        return Err(Error::Malformed);
    }
    Ok(frame[frame.len() - COUNTER - 1])
}

fn nonce(counter: u32) -> Nonce {
    let mut nonce = [0; 12];
    nonce[8..].copy_from_slice(&counter.to_le_bytes());
    nonce.into()
}

const SPAN: u32 = 1024;
const WORDS: usize = (SPAN / 64) as usize;

/// Remembers which of the last 1,024 counters have arrived, so that no frame is accepted twice.
#[derive(Default)]
struct Window {
    /// One more than the highest counter so far.
    next: u32,
    bits: [u64; WORDS],
}

impl Window {
    fn slot(counter: u32) -> (usize, u64) {
        let at = counter % SPAN;
        ((at / 64) as usize, 1 << (at % 64))
    }

    /// Whether this counter has arrived before, or is too old to tell. The very last counter is
    /// never used.
    fn seen(&self, counter: u32) -> bool {
        let (word, bit) = Self::slot(counter);
        counter == u32::MAX
            || counter < self.next && (self.next - counter > SPAN || self.bits[word] & bit != 0)
    }

    fn mark(&mut self, counter: u32) {
        if counter >= self.next {
            // Forget what the skipped counters' places said about older ones.
            for skipped in self.next..self.next.saturating_add((counter - self.next).min(SPAN)) {
                let (word, bit) = Self::slot(skipped);
                self.bits[word] &= !bit;
            }
            self.next = counter.saturating_add(1);
        }
        let (word, bit) = Self::slot(counter);
        self.bits[word] |= bit;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks the window against the obvious, slow way to do the same.
    #[test]
    fn window_matches_a_plain_list() {
        let mut state = 7_u32;
        let mut random = move |limit: u32| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) % limit
        };
        let (mut window, mut list, mut top) = (Window::default(), Vec::new(), 0_u32);
        for _ in 0..200_000 {
            let counter = match random(10) {
                0 => top + random(3_000),
                1..=4 => top.saturating_sub(random(1_100)),
                _ => top + 1,
            };
            let expected = list.contains(&counter) || counter + SPAN <= top;
            assert_eq!(
                window.seen(counter),
                expected,
                "counter {counter}, highest {top}"
            );
            if !expected {
                window.mark(counter);
                list.push(counter);
                top = top.max(counter);
                list.retain(|c| c + SPAN > top);
            }
        }
    }

    #[test]
    fn window_survives_the_last_counter() {
        let mut window = Window::default();
        window.mark(u32::MAX - 1);
        assert!(window.seen(u32::MAX - 1));
        assert!(window.seen(5));
    }
}

// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Files on their way, in both directions. See `tz_wire::files` for what the two pages say.
//!
//! A file is read in slices, and every slice leaves in pieces. Not more than a little is on the way
//! at any time, so that a large file doesn't fill the memory, and a key that is thrown away meanwhile
//! costs only a few pieces. Those are sent again.

use js_sys::{Array, Uint8Array};
use tz_wire::files::{LARGEST, Note, PIECE, clean, piece, read_piece};
use wasm_bindgen_futures::spawn_local;
use web_sys::{Blob, BlobPropertyBag, File};

use crate::chat::{self, State};
use crate::dom::{now, wait};
use crate::event::{Event, Events};
use crate::language::say;

/// How many bytes are read from the disk at once.
const SLICE: u64 = 8 * PIECE as u64;
/// How far the sender may be ahead of what the receiver has confirmed.
const AHEAD: u64 = 2 << 20;
/// Nothing more is read while this much waits in the browser.
const QUEUE: f64 = 512.0 * 1_024.0;
/// The receiver confirms after every so many bytes.
const CONFIRM: u64 = 128 * 1_024;
/// Small parts are put together when they are this large, which lets the browser move them to disk.
const HEAP: u32 = 4 << 20;
/// Ask again for a missing piece after this long.
const AGAIN_MS: f64 = 1_900.0;
/// More offers than this at a time are not normal.
const MOST: usize = 20;

/// How far a file is on its way out.
#[derive(Debug, Default)]
struct Out {
    size: u64,
    /// Whether the other side wants it.
    wanted: bool,
    /// The next byte to send, and how many have arrived for sure.
    next: u64,
    had: u64,
}

impl Out {
    /// The next slice to read, if one may leave now.
    fn slice(&self) -> Option<(u64, u64)> {
        let end = self.size.min(self.next + SLICE);
        (self.wanted && self.next < end && self.next < self.had + AHEAD).then_some((self.next, end))
    }

    /// The other side wants everything from here on.
    fn want(&mut self, from: u64) {
        self.wanted = true;
        self.next = from.min(self.size);
        self.had = self.next;
    }

    fn have(&mut self, upto: u64) {
        self.had = self.had.max(upto.min(self.next));
    }

    fn is_done(&self) -> bool {
        self.wanted && self.had == self.size
    }
}

/// How far a file is on its way in.
#[derive(Debug, Default)]
struct In {
    size: u64,
    wanted: bool,
    got: u64,
    /// When it was last confirmed, in bytes.
    confirmed: u64,
}

/// What to do with a piece.
#[derive(Debug, PartialEq, Eq)]
enum Take {
    Keep,
    /// It has arrived before, or nobody wants it.
    Drop,
    /// Something before it is missing.
    Missing,
}

impl In {
    fn take(&mut self, at: u64, count: u64) -> Take {
        if !self.wanted || at < self.got || count == 0 || count > self.size - self.got {
            Take::Drop
        } else if at > self.got {
            Take::Missing
        } else {
            self.got += count;
            Take::Keep
        }
    }

    fn is_done(&self) -> bool {
        self.wanted && self.got == self.size
    }

    /// Whether it is time to say how much has arrived.
    fn confirms(&mut self) -> bool {
        let due = self.got - self.confirmed >= CONFIRM || self.is_done();
        if due {
            self.confirmed = self.got;
        }
        due
    }
}

struct Outgoing {
    id: u32,
    file: File,
    way: Out,
}

struct Incoming {
    id: u32,
    name: String,
    way: In,
    /// Pieces that belong together, and the parts that they have become.
    pieces: Array,
    held: u32,
    parts: Array,
    /// Which missing place was asked for last, and when.
    asked: Option<(u64, f64)>,
    /// How much had arrived a second ago.
    before: u64,
}

/// All files of a call.
#[derive(Default)]
pub struct Files {
    going: Vec<Outgoing>,
    coming: Vec<Incoming>,
    /// The number of the next file. The two sides use even and odd ones.
    next: u32,
    reading: bool,
    /// Bytes that the worker is sealing right now.
    sealing: f64,
}

impl Files {
    pub fn new(first: bool) -> Self {
        Self {
            next: u32::from(!first),
            ..Self::default()
        }
    }

    /// Offers a file to the other person.
    pub fn offer(&mut self, file: File) -> Option<Note> {
        let (id, size) = (self.next, whole(file.size()));
        self.next = self.next.wrapping_add(2);
        let name = clean(&file.name());
        let state = if size > LARGEST {
            State::Stopped(say!("Too large. The most is 1 GB."))
        } else if self.going.len() >= MOST {
            State::Stopped(say!("Too many files at once."))
        } else {
            State::Offered
        };
        let refused = matches!(state, State::Stopped(_));
        chat::file(id, &name, size, true);
        chat::file_state(id, &state);
        if refused {
            return None;
        }
        chat::file_content(id, &name, &file);
        self.going.push(Outgoing {
            id,
            file,
            way: Out {
                size,
                ..Out::default()
            },
        });
        Some(Note::Offer { id, size, name })
    }

    /// The other page has said something about a file. Returns what to answer.
    pub fn hear(&mut self, note: Note) -> Option<Note> {
        match note {
            Note::Offer { id, size, name } => {
                // Numbers of files from this side are not theirs to use.
                let known = id % 2 == self.next % 2 || self.coming.iter().any(|file| file.id == id);
                if known || size > LARGEST || self.coming.len() >= MOST {
                    return Some(Note::Stop { id });
                }
                let name = clean(&name);
                chat::file(id, &name, size, false);
                chat::file_state(id, &State::Asking);
                self.coming.push(Incoming {
                    id,
                    name,
                    way: In {
                        size,
                        ..In::default()
                    },
                    pieces: Array::new(),
                    held: 0,
                    parts: Array::new(),
                    asked: None,
                    before: 0,
                });
            }
            Note::Want { id, from } => {
                let file = self.going.iter_mut().find(|file| file.id == id)?;
                file.way.want(from);
                self.show_going(id);
            }
            Note::Have { id, upto } => {
                let file = self.going.iter_mut().find(|file| file.id == id)?;
                file.way.have(upto);
                self.show_going(id);
            }
            Note::Stop { id } => {
                let before = self.going.len() + self.coming.len();
                self.going.retain(|file| file.id != id);
                self.coming.retain(|file| file.id != id);
                if self.going.len() + self.coming.len() < before {
                    let mine = id % 2 == self.next % 2;
                    chat::file_state(
                        id,
                        &State::Stopped(if mine {
                            say!("They didn’t take it.")
                        } else {
                            say!("They took it back.")
                        }),
                    );
                }
            }
        }
        None
    }

    /// The person wants an offered file.
    pub fn accept(&mut self, id: u32) -> Option<Note> {
        let file = self.coming.iter_mut().find(|file| file.id == id)?;
        if std::mem::replace(&mut file.way.wanted, true) {
            return None;
        }
        chat::file_state(id, &State::Moving(0.0));
        if file.way.is_done() {
            self.finish(id);
        }
        Some(Note::Want { id, from: 0 })
    }

    /// The person doesn't want a file, or not any more.
    pub fn stop(&mut self, id: u32) -> Note {
        self.going.retain(|file| file.id != id);
        self.coming.retain(|file| file.id != id);
        chat::file_state(id, &State::Stopped(say!("Cancelled.")));
        Note::Stop { id }
    }

    /// Reads the next slice of a file, if there is room for it. `queued` bytes wait in the browser.
    /// [`Event::Read`] follows.
    pub fn go_on(&mut self, events: &Events, queued: f64) {
        if self.reading || queued + self.sealing > QUEUE {
            return;
        }
        let next = self
            .going
            .iter()
            .find_map(|file| file.way.slice().map(|slice| (file, slice)));
        let Some((file, (from, to))) = next else {
            return;
        };
        let slice = file.file.slice_with_f64_and_f64(float(from), float(to));
        let (Ok(slice), id, events) = (slice, file.id, events.clone()) else {
            return;
        };
        self.reading = true;
        spawn_local(async move {
            let bytes = wait(slice.array_buffer()).await.ok();
            let bytes = bytes.map(|bytes| Uint8Array::new(&bytes).to_vec());
            events.send(Event::Read(id, from, bytes));
        });
    }

    /// A slice has been read. Returns the pieces to send.
    pub fn has_read(
        &mut self,
        id: u32,
        at: u64,
        bytes: Option<Vec<u8>>,
    ) -> Result<Vec<Vec<u8>>, Note> {
        self.reading = false;
        let Some(file) = self.going.iter_mut().find(|file| file.id == id) else {
            return Ok(Vec::new());
        };
        // The file was deleted or changed meanwhile.
        let Some(bytes) = bytes else {
            let note = self.stop(id);
            chat::file_state(
                id,
                &State::Stopped(say!("tailzap can’t read this file any more.")),
            );
            return Err(note);
        };
        // The other side may have asked for another place meanwhile.
        if file.way.next != at {
            return Ok(Vec::new());
        }
        file.way.next += bytes.len() as u64;
        let places = (at..).step_by(PIECE);
        let pieces = places.zip(bytes.chunks(PIECE));
        let pieces: Vec<_> = pieces.map(|(at, bytes)| piece(id, at, bytes)).collect();
        self.sealing += pieces
            .iter()
            .map(|piece| float(piece.len() as u64))
            .sum::<f64>();
        Ok(pieces)
    }

    /// The worker has sealed a piece of this length.
    pub fn sealed(&mut self, count: usize) {
        self.sealing = (self.sealing - float(count as u64)).max(0.0);
    }

    /// A piece has arrived. Returns what to say about it.
    pub fn take(&mut self, message: &[u8]) -> Option<Note> {
        let (id, at, bytes) = read_piece(message)?;
        let file = self.coming.iter_mut().find(|file| file.id == id)?;
        match file.way.take(at, bytes.len() as u64) {
            Take::Drop => return None,
            Take::Missing => return file.ask(),
            Take::Keep => {}
        }
        file.pieces.push(&Uint8Array::from(bytes));
        file.held += u32::try_from(bytes.len()).unwrap_or(HEAP);
        if file.held >= HEAP {
            file.pack();
        }
        if !file.way.confirms() {
            return None;
        }
        let upto = file.way.got;
        chat::file_state(id, &State::Moving(float(upto) / float(file.way.size)));
        if file.way.is_done() {
            self.finish(id);
        }
        Some(Note::Have { id, upto })
    }

    /// Asks again for files that got stuck.
    pub fn second(&mut self) -> Vec<Note> {
        // If a piece was not sealed, because the key was too old, nobody will say so.
        self.sealing = 0.0;
        let mut notes = Vec::new();
        for file in &mut self.coming {
            let moved = file.before != file.way.got;
            file.before = file.way.got;
            if file.way.wanted && !moved {
                notes.extend(file.ask());
            }
        }
        notes
    }

    /// A complete file.
    fn finish(&mut self, id: u32) {
        let Some(place) = self.coming.iter().position(|file| file.id == id) else {
            return;
        };
        let mut file = self.coming.swap_remove(place);
        file.pack();
        // Never the type that the other side says. A browser must only save it, not open it.
        let options = BlobPropertyBag::new();
        options.set_type("application/octet-stream");
        let all = Blob::new_with_blob_sequence_and_options(&file.parts, &options);
        match all {
            Ok(all) => {
                chat::file_state(id, &State::Here(&all));
                chat::file_content(id, &file.name, &all);
            }
            Err(_) => chat::file_state(
                id,
                &State::Stopped(say!("There is not enough memory for it.")),
            ),
        }
    }

    fn show_going(&mut self, id: u32) {
        let Some(file) = self.going.iter().find(|file| file.id == id) else {
            return;
        };
        if file.way.is_done() {
            chat::file_state(id, &State::There);
            self.going.retain(|file| file.id != id);
        } else {
            let share = float(file.way.had) / float(file.way.size.max(1));
            chat::file_state(id, &State::Moving(share));
        }
    }
}

impl Incoming {
    /// Asks for everything from the first missing piece on. Pieces that were already on the way go on
    /// arriving for a while, so once is enough.
    fn ask(&mut self) -> Option<Note> {
        let from = self.way.got;
        if matches!(self.asked, Some((place, when)) if place == from && now() - when < AGAIN_MS) {
            return None;
        }
        self.asked = Some((from, now()));
        Some(Note::Want { id: self.id, from })
    }

    /// Puts the small pieces together.
    fn pack(&mut self) {
        if self.pieces.length() > 0
            && let Ok(part) = Blob::new_with_u8_array_sequence(&self.pieces)
        {
            self.parts.push(&part);
        }
        self.pieces = Array::new();
        self.held = 0;
    }
}

/// Files are smaller than what a number can hold exactly.
#[allow(clippy::cast_precision_loss, reason = "less than 2^53 bytes")]
fn float(count: u64) -> f64 {
    count as f64
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "sizes are whole and not negative"
)]
fn whole(size: f64) -> u64 {
    size as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sends a file over a line that loses some pieces, one of `odds` if that isn't 0. Returns how
    /// many slices it took.
    fn carry(size: u64, odds: u32) -> u64 {
        let mut dice = 7_u32;
        let mut lost = || {
            dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            odds > 0 && (dice >> 16).is_multiple_of(odds)
        };
        let mut out = Out {
            size,
            ..Out::default()
        };
        let mut into = In {
            size,
            wanted: true,
            ..In::default()
        };
        out.want(0);
        let mut slices = 0;
        for round in 0..100_000 {
            if out.is_done() {
                assert_eq!(into.got, size);
                return slices;
            }
            if let Some((from, to)) = out.slice() {
                slices += 1;
                out.next = to;
                let mut at = from;
                while at < to {
                    let count = (to - at).min(PIECE as u64);
                    if !lost() && into.take(at, count) == Take::Keep && into.confirms() {
                        out.have(into.got);
                    }
                    at += count;
                }
            } else {
                // Nothing moves, so the receiver asks again.
                assert!(round < 99_000, "stuck at {} of {size}", into.got);
                out.want(into.got);
            }
            assert!(out.next <= out.had + AHEAD + SLICE);
        }
        panic!("never finished");
    }

    #[test]
    fn a_file_arrives_as_a_whole_even_if_pieces_get_lost() {
        for size in [1, 100, PIECE as u64, SLICE + 1, 5 * AHEAD + 77] {
            let least = size.div_ceil(SLICE);
            assert_eq!(carry(size, 0), least);
            for odds in [2, 7, 100] {
                assert!(carry(size, odds) >= least);
            }
        }
    }

    #[test]
    fn nobody_can_send_more_than_was_offered() {
        let mut into = In {
            size: 100,
            ..In::default()
        };
        assert_eq!(into.take(0, 10), Take::Drop, "it was not accepted yet");
        into.wanted = true;
        assert_eq!(into.take(0, 101), Take::Drop);
        assert_eq!(into.take(50, 10), Take::Missing);
        assert_eq!(into.take(0, 60), Take::Keep);
        assert_eq!(into.take(0, 60), Take::Drop);
        assert_eq!(into.take(60, 41), Take::Drop);
        assert_eq!(into.take(60, 40), Take::Keep);
        assert!(into.is_done());
        assert_eq!(into.take(100, 1), Take::Drop);
    }

    #[test]
    fn an_empty_file_needs_no_pieces() {
        let mut out = Out::default();
        assert!(!out.is_done(), "nobody wants it yet");
        out.want(0);
        assert!(out.is_done() && out.slice().is_none());
    }
}

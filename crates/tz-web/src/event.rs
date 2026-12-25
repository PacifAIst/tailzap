// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Everything that can happen, in one queue.
//!
//! Buttons, timers, the server, the keys and the call all put their news here, and one loop takes
//! them out in order. So two things never happen at the same time.

use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use tz_wire::keys::Report;
use web_sys::File;

use crate::booth::Booth;
use crate::film::Film;
use crate::language::Say;
use crate::media::{Media, Picture, Problem};
use crate::phone::Way;
use crate::{call, mirror, server};

pub enum Event {
    /// A button, by its `data-do` name.
    Do(String),
    /// The person has typed a message.
    Typed(String),
    /// Another link was opened in this tab.
    Address,
    /// What was in the clipboard, if the browser lets us see it.
    Pasted(Option<String>),
    /// The person looks at something else.
    Away,
    /// The person has come back to this tab after this many milliseconds.
    Back(f64),

    /// The browser has answered whether tailzap may use camera and microphone.
    Media(Result<Media, Problem>),
    /// The camera was switched on or changed.
    Picture(Result<Picture, Problem>),
    /// From the worker that holds the keys.
    Keys(Report),
    /// The worker that holds the keys has crashed or did not load.
    KeysBroken,
    /// From the server connection with this number.
    Server(u32, server::News),
    /// From the call with this number.
    Call(u32, call::News),
    /// From the changed own picture.
    Mirror(mirror::News),
    /// The sound booth is ready, or it can't be used here.
    Booth(Option<Booth>),
    /// The person wants to send these files.
    Files(Vec<File>),
    /// A part of a file was read from the disk: the number of the file, the place, and the bytes.
    Read(u32, u64, Option<Vec<u8>>),
    /// How loud the other person is, from 0 to 1.
    Loud(f64),
    /// How loud this person is, from 0 to 1. Nothing if the browser doesn't tell.
    Own(Option<f64>),
    /// Only in our app: where the other person's voice comes out now.
    Way(Way),
    /// The picture of a film that this person has sent a link to.
    Film(Film),
    /// Whether the TURN server in the settings works.
    TurnTested(Say),
    /// The camera for reading a QR code is on.
    Scan(Result<Picture, Problem>),
    /// What a QR code in front of the camera says.
    Scanned(String),
    /// What the QR code in a picture says, if there is one.
    ScannedPicture(Option<String>),
}

/// Puts news into the queue.
#[derive(Clone)]
pub struct Events(UnboundedSender<Event>);

impl Events {
    pub fn new() -> (Self, UnboundedReceiver<Event>) {
        let (sender, receiver) = unbounded();
        (Self(sender), receiver)
    }

    pub fn send(&self, event: Event) {
        let _ = self.0.unbounded_send(event);
    }
}

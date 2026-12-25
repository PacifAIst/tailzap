// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! The connection to the handshake server.

use std::cell::Cell;
use std::rc::Rc;

use js_sys::{ArrayBuffer, Uint8Array};
use tz_wire::room;
use wasm_bindgen::JsCast;
use web_sys::{BinaryType, CloseEvent, MessageEvent, WebSocket};

use crate::dom::{Listener, Result, now, window};
use crate::event::{Event, Events};

/// Without an answer to a ping for this long, the connection is dead.
const PATIENCE_MS: f64 = 10_000.0;
/// A connection that needs longer than this to open is not going to.
const OPENING_MS: f64 = 4_000.0;

pub enum News {
    /// The connection stands.
    Open,
    /// The other person is here, and this side was first.
    First,
    /// The other person is here, and this side came second.
    Second,
    /// The other person has left.
    Gone,
    /// A third person has opened the link, and was sent away.
    Knock,
    /// A sealed message from the other browser.
    Message(Vec<u8>),
    /// The connection has ended, with the code that says why.
    Closed(u16),
}

pub struct Server {
    socket: WebSocket,
    _listeners: [Listener; 3],
    since: f64,
    pinged: f64,
    heard: Rc<Cell<f64>>,
}

impl Server {
    /// Enters a room. `number` comes back with every piece of news.
    pub fn enter(events: &Events, number: u32, room: &str, device: &str) -> Result<Self> {
        let place = window().location();
        let scheme = if place.protocol()? == "http:" {
            "ws"
        } else {
            "wss"
        };
        let url = format!("{scheme}://{}{}", place.host()?, room::path(room, device));
        let socket = WebSocket::new(&url)?;
        socket.set_binary_type(BinaryType::Arraybuffer);
        let since = now();
        let heard = Rc::new(Cell::new(since));

        let (send, last) = (events.clone(), Rc::clone(&heard));
        let on_message = Listener::new(&socket, "message", move |event| {
            last.set(now());
            let data = event.unchecked_into::<MessageEvent>().data();
            let news = match data.dyn_into::<ArrayBuffer>() {
                Ok(bytes) => News::Message(Uint8Array::new(&bytes).to_vec()),
                Err(text) => match text.as_string().as_deref() {
                    Some(room::FIRST) => News::First,
                    Some(room::SECOND) => News::Second,
                    Some(room::GONE) => News::Gone,
                    Some(room::KNOCK) => News::Knock,
                    _ => return,
                },
            };
            send.send(Event::Server(number, news));
        });
        let send = events.clone();
        let on_open = Listener::new(&socket, "open", move |_| {
            send.send(Event::Server(number, News::Open));
        });
        let send = events.clone();
        let on_close = Listener::new(&socket, "close", move |event| {
            let code = event.unchecked_into::<CloseEvent>().code();
            send.send(Event::Server(number, News::Closed(code)));
        });
        let listeners = [on_message, on_open, on_close];
        Ok(Self {
            socket,
            _listeners: listeners,
            since,
            // As if an answer had just come, so that the first ping leaves in 20 seconds.
            pinged: since,
            heard,
        })
    }

    pub fn send(&self, message: &[u8]) {
        // Fails while the connection is down. The other side asks again if it matters.
        let _ = self.socket.send_with_u8_array(message);
    }

    /// Keeps the connection awake. Returns false if it is dead.
    pub fn tick(&mut self) -> bool {
        if self.socket.ready_state() == WebSocket::CONNECTING {
            return now() - self.since < OPENING_MS;
        }
        let quiet = self.pinged > self.heard.get() && now() - self.pinged > PATIENCE_MS;
        if now() - self.pinged >= f64::from(room::PING_SECONDS) * 1_000.0 {
            self.pinged = now();
            let _ = self.socket.send_with_str(room::PING);
        }
        !quiet
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.socket.close();
    }
}

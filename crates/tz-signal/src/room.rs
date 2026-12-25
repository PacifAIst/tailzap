// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! One room for two people.
#![allow(
    missing_docs,
    reason = "the durable_object macro adds functions without any"
)]

use std::time::Duration;

use serde::{Deserialize, Serialize};
use tz_wire::room::{FIRST, GONE, KNOCK, MAX_MESSAGE, MAX_MESSAGES, PING, PONG, SECOND, closed};
use worker::js_sys::{Date, Function, Reflect};
use worker::wasm_bindgen::{self, JsCast, JsValue};
use worker::worker_sys::{DurableObjectState, WebSocketRequestResponsePair};
use worker::{
    DurableObject, Env, Request, Response, Result, State, WebSocket, WebSocketIncomingMessage,
    WebSocketPair, durable_object,
};

/// Someone who has been silent for this long, although the page sends a ping every 20 seconds, has
/// lost the connection and gives up the place.
const SILENT_MS: f64 = 90_000.0;
/// Rooms close after a day. The variable `ROOM_SECONDS` changes that.
const DAY_SECONDS: u64 = 24 * 60 * 60;

/// It sleeps whenever nobody is talking to it.
#[durable_object]
pub struct Room {
    state: State,
    /// The same object as `state`, for a function that the library doesn't offer.
    raw: JsValue,
    lifetime: Duration,
}

/// What the room remembers about a connection while it sleeps.
#[derive(Serialize, Deserialize)]
struct Visitor {
    since: f64,
    messages: u32,
}

impl DurableObject for Room {
    fn new(state: State, env: Env) -> Self {
        let raw = JsValue::from(state._inner());
        let state = State::from(raw.clone().unchecked_into::<DurableObjectState>());
        if let Ok(pair) = WebSocketRequestResponsePair::new(PING, PONG) {
            state.set_websocket_auto_response(&pair);
        }
        let seconds = env
            .var("ROOM_SECONDS")
            .ok()
            .and_then(|value| value.to_string().parse().ok());
        Self {
            state,
            raw,
            lifetime: Duration::from_secs(seconds.unwrap_or(DAY_SECONDS)),
        }
    }

    async fn fetch(&self, req: Request) -> Result<Response> {
        let url = req.url()?;
        let Some((_, device)) = tz_wire::room::parse(url.path()) else {
            return Response::error("Not found", 404);
        };
        let now = Date::now();
        let mut others = self.people();
        others.retain(|other| {
            let same_device = self.state.get_tags(other).iter().any(|tag| tag == device);
            let silent = now - self.last_seen(other) > SILENT_MS;
            if same_device {
                dismiss(other, closed::REPLACED, "connected again");
            } else if silent {
                dismiss(other, closed::EXPIRED, "silent for too long");
            }
            !same_device && !silent
        });
        let WebSocketPair { client, server } = WebSocketPair::new()?;
        if others.len() > 1 {
            // A refused connection would look like a network error. A closed one can say why.
            server.accept()?;
            server.close(Some(closed::FULL), Some("room is full"))?;
            // The two should know that someone else has their link.
            for other in &others {
                let _ = other.send_with_str(KNOCK);
            }
            return Response::from_websocket(client);
        }
        self.state.accept_websocket_with_tags(&server, &[device]);
        server.serialize_attachment(Visitor {
            since: now,
            messages: 0,
        })?;
        self.state.storage().set_alarm(self.lifetime).await?;
        if let Some(other) = others.first() {
            other.send_with_str(FIRST)?;
            server.send_with_str(SECOND)?;
        }
        Response::from_websocket(client)
    }

    async fn websocket_message(
        &self,
        from: WebSocket,
        message: WebSocketIncomingMessage,
    ) -> Result<()> {
        // Only the server speaks in text, so nobody can pretend to be the server.
        let WebSocketIncomingMessage::Binary(message) = message else {
            return Ok(());
        };
        let Some(mut visitor) = visitor(&from) else {
            return Ok(());
        };
        visitor.messages += 1;
        let too_big = message.len() > MAX_MESSAGE;
        if too_big || visitor.messages > MAX_MESSAGES {
            let code = if too_big {
                closed::TOO_BIG
            } else {
                closed::FLOOD
            };
            dismiss(&from, code, "too much");
            return self.tell_everyone(GONE);
        }
        from.serialize_attachment(visitor)?;
        for other in self.people().iter().filter(|other| **other != from) {
            let _ = other.send_with_bytes(&message);
        }
        Ok(())
    }

    async fn websocket_close(&self, socket: WebSocket, _: usize, _: String, _: bool) -> Result<()> {
        self.leave(&socket).await
    }

    async fn websocket_error(&self, socket: WebSocket, _: worker::Error) -> Result<()> {
        self.leave(&socket).await
    }

    async fn alarm(&self) -> Result<Response> {
        for socket in self.people() {
            dismiss(&socket, closed::EXPIRED, "room has expired");
        }
        Response::empty()
    }
}

impl Room {
    /// The connections of the people who are here. A connection that the room has let go of may
    /// take a while to end, but it no longer counts.
    fn people(&self) -> Vec<WebSocket> {
        let mut sockets = self.state.get_websockets();
        sockets.retain(|socket| visitor(socket).is_some());
        sockets
    }

    fn tell_everyone(&self, notice: &str) -> Result<()> {
        self.people()
            .iter()
            .try_for_each(|socket| socket.send_with_str(notice))
    }

    /// When this connection was opened or sent its last ping, whichever was later.
    fn last_seen(&self, socket: &WebSocket) -> f64 {
        let ping = Reflect::get(&self.raw, &"getWebSocketAutoResponseTimestamp".into())
            .and_then(JsCast::dyn_into::<Function>)
            .and_then(|ask| ask.call1(&self.raw, socket.as_ref()))
            .and_then(JsCast::dyn_into::<Date>);
        let since = visitor(socket).map_or(0.0, |visitor| visitor.since);
        since.max(ping.map_or(0.0, |date| date.get_time()))
    }

    /// Someone has closed the page or lost the connection.
    async fn leave(&self, socket: &WebSocket) -> Result<()> {
        if visitor(socket).is_some() {
            // The answer to a goodbye. The browser waits for it.
            dismiss(socket, 1000, "bye");
            self.tell_everyone(GONE)?;
        }
        if self.people().is_empty() {
            self.state.storage().delete_alarm().await?;
        }
        Ok(())
    }
}

fn visitor(socket: &WebSocket) -> Option<Visitor> {
    socket.deserialize_attachment().ok().flatten()
}

/// Lets go of a connection. The room forgets it at once, however long it takes to end.
fn dismiss(socket: &WebSocket, code: u16, reason: &str) {
    let _ = socket.serialize_attachment(None::<Visitor>);
    let _ = socket.close(Some(code), Some(reason));
}

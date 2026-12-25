// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! The handshake server of tailzap.
//!
//! It introduces two browsers to each other. After that, sound, picture and text go directly from
//! one to the other. The messages that it carries are sealed with a key from the link, which it
//! never sees. It writes no log and stores nothing but the time when the room expires.
//!
//! It also fetches the small picture that belongs to a link to YouTube, so that nobody's browser has
//! to talk to YouTube for that.

mod film;
mod room;

use worker::{Context, Env, Request, Response, Result, event};

#[event(fetch)]
async fn fetch(req: Request, env: Env, _ctx: Context) -> Result<Response> {
    let url = req.url()?;
    if let Some(film) = tz_wire::tube::parse(url.path()) {
        return film::show(&req, film).await;
    }
    let Some((room, _)) = tz_wire::room::parse(url.path()) else {
        return Response::error("Not found", 404);
    };
    if req
        .headers()
        .get("Upgrade")?
        .is_none_or(|value| !value.eq_ignore_ascii_case("websocket"))
    {
        return Response::error("This address is for the tailzap page only", 426);
    }
    // Browsers always say which site opens a connection. Other sites have no business here.
    if req.headers().get("Origin")? != Some(url.origin().ascii_serialization()) {
        return Response::error("This room belongs to another site", 403);
    }
    // There is no TLS version when the server runs on your own computer, without HTTPS.
    let modern = match req.cf() {
        Some(cf) => cf.tls_version() == "TLSv1.3",
        None => url.scheme() == "http",
    };
    if !modern {
        return Response::error("tailzap needs TLS 1.3", 403);
    }
    env.durable_object("ROOM")?
        .id_from_name(room)?
        .get_stub()?
        .fetch_with_request(req)
        .await
}

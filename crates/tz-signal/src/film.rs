// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! The picture and the title of a film on YouTube, for the chat.
//!
//! The page can't ask YouTube itself: it talks to no other site, and YouTube would learn who is
//! interested in the film. So this server asks, and says nothing about the person.

use serde::Deserialize;
use tz_wire::tube::{LARGEST, TITLE_LINE};
use worker::js_sys::encode_uri_component;
use worker::{Fetch, Headers, Request, Response, Result, Url};

/// What YouTube says about a film. There is more in the answer.
#[derive(Default, Deserialize)]
struct About {
    title: String,
}

/// Answers a page that wants to show this film.
pub async fn show(req: &Request, film: &str) -> Result<Response> {
    // Browsers say where a request comes from. Only our own page needs this.
    if req.headers().get("Sec-Fetch-Site")?.as_deref() != Some("same-origin") {
        return Response::error("This address is for the tailzap page only", 403);
    }
    let address = format!("https://i.ytimg.com/vi/{film}/hqdefault.jpg");
    let mut picture = Fetch::Url(Url::parse(&address)?).send().await?;
    let is_picture = picture.headers().get("Content-Type")?.as_deref() == Some("image/jpeg");
    if picture.status_code() != 200 || !is_picture {
        return Response::error("There is no such film", 404);
    }
    let picture = picture.bytes().await?;
    if picture.len() > LARGEST {
        return Response::error("There is no such film", 404);
    }
    let headers = Headers::new();
    headers.set("Content-Type", "image/jpeg")?;
    headers.set("X-Content-Type-Options", "nosniff")?;
    headers.set("Cross-Origin-Resource-Policy", "same-origin")?;
    headers.set("Cache-Control", "no-store")?;
    let title = title(film).await.unwrap_or_default();
    headers.set(TITLE_LINE, &String::from(encode_uri_component(&title)))?;
    Ok(Response::from_bytes(picture)?.with_headers(headers))
}

async fn title(film: &str) -> Result<String> {
    let film = format!("https://www.youtube.com/watch?v={film}");
    let film = String::from(encode_uri_component(&film));
    let address = format!("https://www.youtube.com/oembed?format=json&url={film}");
    let about: About = Fetch::Url(Url::parse(&address)?)
        .send()
        .await?
        .json()
        .await?;
    Ok(about.title)
}

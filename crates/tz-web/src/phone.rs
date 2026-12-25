// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Our Android app, if the page runs inside it.
//!
//! The app shows this same page, and does a few things that a page can't do there by itself. It is
//! an object of the window with the name `tailzapApp`. See `android/`.

use js_sys::{Array, Function, Reflect, Uint8Array};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::Blob;

use crate::dom::{Result, has, page, wait, window};

/// How much of a file is handed over at once.
const PART: f64 = 384.0 * 1_024.0;

fn app() -> Option<JsValue> {
    Reflect::get(&window(), &"tailzapApp".into())
        .ok()
        .filter(JsValue::is_object)
}

fn call(name: &str, with: &[JsValue]) -> Result<JsValue> {
    let app = app().ok_or("not in the app")?;
    let function: Function = Reflect::get(&app, &name.into())?.dyn_into()?;
    function.apply(&app, &with.iter().collect::<Array>())
}

/// Tells the style sheet whether this is the app.
pub fn start() {
    if app().is_some() {
        page("app", "yes");
    }
}

pub fn is_app() -> bool {
    app().is_some()
}

/// Opens Android's list of apps to share something with.
pub fn share(text: &str) -> bool {
    call("share", &[text.into()]).is_ok()
}

/// Shares a picture of a QR code, or copies it. Returns whether that worked.
pub async fn qr(picture: &Blob, share: bool) -> bool {
    let text = as_text(picture).await;
    text.and_then(|text| call("qr", &[text.into(), share.into()]))
        .is_ok_and(|done| done.is_truthy())
}

/// Copies something. Pages inside an app are not always allowed to.
pub fn copy(text: &str) -> bool {
    call("copy", &[text.into()]).is_ok()
}

/// The name of the server that introduces two people. Empty if nobody has chosen one yet.
pub fn server() -> String {
    call("server", &[])
        .ok()
        .and_then(|name| name.as_string())
        .unwrap_or_default()
}

/// Uses another server from now on, and shows the page from the start. Returns whether what the
/// person has typed is an address.
pub fn use_server(typed: &str) -> bool {
    call("useServer", &[typed.into()]).is_ok_and(|done| done.is_truthy())
}

/// The language that the person has chosen in the app, whatever server it uses now.
pub fn language() -> Option<String> {
    let name = call("language", &[]).ok()?.as_string()?;
    (!name.is_empty()).then_some(name)
}

/// Lets the app say its own few words in this language too.
pub fn speak(language: &str) {
    let _ = call("speak", &[language.into()]);
}

/// Opens a link that came by message. Returns whether it is one of ours.
pub fn open(link: &str) -> bool {
    call("open", &[link.into()]).is_ok_and(|done| done.is_truthy())
}

/// What the microphone and the camera are used for right now.
#[derive(Clone, Copy)]
pub enum Busy {
    /// Nothing. They are off.
    No = 0,
    /// The person waits for the other one.
    Waiting = 1,
    Call = 2,
}

/// While someone waits or talks, the screen stays on, and Android lets the app go on in the
/// background. During a call, it may shrink to a small picture.
pub fn busy(busy: Busy) {
    let _ = call("busy", &[(busy as u8).into()]);
}

/// Makes the phone buzz. If the person looks at another app, Android shows a few words there.
pub fn zap() {
    let _ = call("zap", &[]);
}

/// Uses the whole screen of the phone, or stops that. With `wide`, it is turned to the side.
pub fn full(on: bool, wide: bool) {
    let _ = call("full", &[on.into(), wide.into()]);
}

/// Where the other person's voice comes out. The app tells with an event called `tailzap-sound`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Loud = 0,
    Ear = 1,
    Head = 2,
    /// Wherever Android wants. Phones that play the voice like music let nobody choose.
    Free = 3,
}

/// Lets the voice come out somewhere else.
pub fn speaker() {
    let _ = call("speaker", &[]);
}

/// What is in the clipboard. Pages inside an app can't look into it.
pub fn paste() -> Option<String> {
    call("paste", &[]).ok()?.as_string()
}

/// The person wants to go away from here. A call becomes a small picture, everything else disappears.
pub fn shrink() {
    let _ = call("shrink", &[]);
}

/// Opens the place where the person can allow the camera after having said no.
pub fn permissions() {
    let _ = call("permissions", &[]);
}

/// Saves a file in the phone's downloads. Returns whether that worked.
pub async fn save(name: &str, content: &Blob) -> bool {
    let place = call("begin", &[name.into(), content.size().into()]);
    write(place, content).await.is_ok_and(|done| done)
}

/// Puts a picture where the phone keeps its pictures. Returns whether that worked.
pub async fn save_picture(name: &str, content: &Blob) -> bool {
    let place = call("picture", &[name.into()]);
    write(place, content).await.is_ok_and(|done| done)
}

async fn write(place: Result<JsValue>, content: &Blob) -> Result<bool> {
    let file = place?;
    if file.as_f64().is_none_or(|number| number < 0.0) {
        return Ok(false);
    }
    let mut at = 0.0;
    while at < content.size() {
        let part = content.slice_with_f64_and_f64(at, (at + PART).min(content.size()))?;
        let text = as_text(&part).await?;
        if !call("write", &[file.clone(), text.into()])?.is_truthy() {
            return Ok(false);
        }
        at += PART;
    }
    Ok(call("end", &[file])?.is_truthy())
}

/// The way into the app only carries text.
async fn as_text(content: &Blob) -> Result<String> {
    let bytes = Uint8Array::new(&wait(content.array_buffer()).await?);
    window().btoa(&letters(&bytes.to_vec()))
}

/// Every byte as one character, which is what `btoa` wants.
fn letters(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| char::from(*byte)).collect()
}

/// Whether there is anything like it in this browser.
pub fn can_share() -> bool {
    is_app() || has(&window().navigator(), "share")
}

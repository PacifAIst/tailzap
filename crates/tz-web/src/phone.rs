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

/// Copies something. Pages inside an app are not always allowed to.
pub fn copy(text: &str) -> bool {
    call("copy", &[text.into()]).is_ok()
}

/// Opens a link that came by message. Returns whether it is one of ours.
pub fn open(link: &str) -> bool {
    call("open", &[link.into()]).is_ok_and(|done| done.is_truthy())
}

/// During a call, the screen stays on, and the app may shrink to a small picture.
pub fn in_call(on: bool) {
    let _ = call("inCall", &[on.into()]);
}

/// Saves a file in the phone's downloads. Returns whether that worked.
pub async fn save(name: &str, content: &Blob) -> bool {
    write(name, content).await.is_ok_and(|done| done)
}

async fn write(name: &str, content: &Blob) -> Result<bool> {
    let file = call("begin", &[name.into(), content.size().into()])?;
    if file.as_f64().is_none_or(|number| number < 0.0) {
        return Ok(false);
    }
    let mut at = 0.0;
    while at < content.size() {
        let part = content.slice_with_f64_and_f64(at, (at + PART).min(content.size()))?;
        let bytes = Uint8Array::new(&wait(part.array_buffer()).await?);
        // The way into the app only carries text.
        let text = window().btoa(&letters(&bytes.to_vec()))?;
        if !call("write", &[file.clone(), text.into()])?.is_truthy() {
            return Ok(false);
        }
        at += PART;
    }
    Ok(call("end", &[file])?.is_truthy())
}

/// Every byte as one character, which is what `btoa` wants.
fn letters(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| char::from(*byte)).collect()
}

/// Whether there is anything like it in this browser.
pub fn can_share() -> bool {
    is_app() || has(&window().navigator(), "share")
}

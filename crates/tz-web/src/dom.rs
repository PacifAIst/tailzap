// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Small helpers for the page.

use js_sys::{Function, Promise};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    Blob, Document, Element, EventTarget, HtmlAnchorElement, HtmlDialogElement, HtmlElement,
    HtmlVideoElement, Url, Window,
};

use crate::language::{self, Say};

/// Whatever a browser function may throw.
pub type Result<T = (), E = JsValue> = std::result::Result<T, E>;

pub fn window() -> Window {
    web_sys::window().expect("a page has a window")
}

pub fn document() -> Document {
    window().document().expect("a window has a document")
}

/// An element of `index.html`.
pub fn by_id<T: JsCast>(id: &str) -> T {
    let found = document().get_element_by_id(id);
    found
        .unwrap_or_else(|| panic!("index.html has no #{id}"))
        .unchecked_into()
}

pub fn set_text(id: &str, text: &str) {
    let element: Element = by_id(id);
    // Setting the same text again would make screen readers repeat it.
    if element.text_content().as_deref() != Some(text) {
        element.set_text_content(Some(text));
    }
}

pub fn show(id: &str, visible: bool) {
    by_id::<HtmlElement>(id).set_hidden(!visible);
}

pub fn set(id: &str, name: &str, value: &str) {
    let _ = by_id::<Element>(id).set_attribute(name, value);
}

/// A new element with a class and some text.
pub fn make(kind: &str, class: &str, text: &str) -> Result<Element> {
    let element = document().create_element(kind)?;
    if !class.is_empty() {
        element.set_class_name(class);
    }
    if !text.is_empty() {
        element.set_text_content(Some(text));
    }
    Ok(element)
}

/// Shows a button as pressed or not.
pub fn press(id: &str, pressed: bool, icon: &str, label: Say) {
    let button: Element = by_id(id);
    let _ = button.set_attribute("aria-pressed", if pressed { "true" } else { "false" });
    language::label(id, label);
    if let Ok(Some(picture)) = button.query_selector("use") {
        let icon = if pressed {
            format!("#{icon}-off")
        } else {
            format!("#{icon}")
        };
        let _ = picture.set_attribute("href", &icon);
    }
}

/// Changes a number that the style sheet uses, such as `--keyboard`.
pub fn style(element: &HtmlElement, name: &str, value: &str) {
    let _ = element.style().set_property(name, value);
}

/// Whether an object of the browser has something of this name.
pub fn has(object: &JsValue, name: &str) -> bool {
    js_sys::Reflect::get(object, &name.into()).is_ok_and(|value| !value.is_undefined())
}

pub fn is_touch() -> bool {
    let query = window().match_media("(pointer: coarse)").ok().flatten();
    query.is_some_and(|query| query.matches())
}

/// Changes a `data-` attribute of the page. The style sheet decides what that looks like.
pub fn page(name: &str, value: &str) {
    if let Some(body) = document().body() {
        let _ = body.set_attribute(&format!("data-{name}"), value);
    }
}

pub fn open_dialog(id: &str) {
    let dialog: HtmlDialogElement = by_id(id);
    if !dialog.open() {
        let _ = dialog.show_modal();
    }
}

pub fn is_open(id: &str) -> bool {
    by_id::<HtmlDialogElement>(id).open()
}

/// Closes the open one. Returns whether there was one.
pub fn close_dialogs() -> bool {
    let ids = ["settings", "safety", "about", "paste", "scan"];
    let any = ids.iter().any(|id| is_open(id));
    for id in ids {
        by_id::<HtmlDialogElement>(id).close();
    }
    any
}

/// What a click was meant for: the value of this attribute, at the element or around it.
pub fn clicked(event: JsValue, name: &str) -> Option<String> {
    let target = event.unchecked_into::<web_sys::Event>().target()?;
    let place = target.dyn_into::<Element>().ok()?;
    let button = place.closest(&format!("[{name}]")).ok()??;
    button.get_attribute(name)
}

/// Listens to something until this is dropped.
pub struct Listener {
    target: EventTarget,
    name: &'static str,
    work: Closure<dyn Fn(JsValue)>,
}

impl Listener {
    pub fn new(target: &EventTarget, name: &'static str, work: impl Fn(JsValue) + 'static) -> Self {
        let listener = Self {
            target: target.clone(),
            name,
            work: Closure::<dyn Fn(JsValue)>::new(work),
        };
        let _ = target.add_event_listener_with_callback(name, listener.function());
        listener
    }

    /// Goes on listening for as long as the page is open.
    pub fn forever(self) {
        std::mem::forget(self);
    }

    fn function(&self) -> &Function {
        self.work.as_ref().unchecked_ref()
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self
            .target
            .remove_event_listener_with_callback(self.name, self.function());
    }
}

/// Whether the person has asked their device for less movement. This is for what moves by itself. For
/// splashes, there is a button.
pub fn is_calm() -> bool {
    let query = window().match_media("(prefers-reduced-motion: reduce)");
    query.ok().flatten().is_some_and(|query| query.matches())
}

/// Lets the browser save a file, as if the person had clicked on a link to it.
pub fn download(name: &str, content: &Blob) -> Result {
    let address = Url::create_object_url_with_blob(content)?;
    let link: HtmlAnchorElement = make("a", "", "")?.unchecked_into();
    link.set_href(&address);
    link.set_download(name);
    document().body().ok_or("no page")?.append_child(&link)?;
    link.click();
    link.remove();
    // The browser still needs the address for a moment.
    spawn_local(async move {
        sleep(60_000).await;
        let _ = Url::revoke_object_url(&address);
    });
    Ok(())
}

/// Waits for a browser function to finish.
pub async fn wait(promise: Promise) -> Result<JsValue> {
    JsFuture::from(promise).await
}

pub async fn sleep(ms: i32) {
    let promise = Promise::new(&mut |done, _| {
        let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(&done, ms);
    });
    let _ = wait(promise).await;
}

/// Milliseconds since the page was opened. Never goes back.
pub fn now() -> f64 {
    window().performance().map_or(0.0, |clock| clock.now())
}

/// Something that was thrown, as text.
pub fn describe(error: &JsValue) -> String {
    js_sys::Reflect::get(error, &"name".into())
        .ok()
        .and_then(|name| name.as_string())
        .unwrap_or_else(|| format!("{error:?}"))
}

/// Starts a video. It doesn't matter if something else is shown before it could start.
pub fn play(video: &HtmlVideoElement) {
    let Ok(started) = video.play() else { return };
    spawn_local(async move {
        let _ = wait(started).await;
    });
}

// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! The call on the whole screen. After a few seconds without a touch, the buttons get out of the way.

use std::cell::Cell;

use js_sys::{Array, Function, Promise, Reflect};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::spawn_local;
use web_sys::{Element, HtmlVideoElement, PointerEvent};

use crate::dom::{
    Listener, Result, by_id, document, is_open, now, page, press, sleep, wait, window,
};
use crate::language::say;
use crate::{chat, phone, tray};

/// How long the buttons stay after the last touch.
const REST_MS: f64 = 3_000.0;

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    /// When the person touched something for the last time.
    static TOUCHED: Cell<f64> = const { Cell::new(0.0) };
    /// Whether the buttons are hidden.
    static IDLE: Cell<bool> = const { Cell::new(false) };
}

pub fn is_on() -> bool {
    ON.get()
}

/// Whether the buttons are hidden.
pub fn is_idle() -> bool {
    IDLE.get()
}

/// Listens to what happens on the page. Call it once.
pub fn start() {
    Listener::new(&document(), "fullscreenchange", |_| {
        // The person has left it with the Escape key.
        if ON.get() && !browser_is_full() {
            turn(false);
        }
    })
    .forever();
    Listener::new(&window(), "pointermove", |event| {
        // A finger that rests on the screen is not a wish to see the buttons.
        if event.unchecked_into::<PointerEvent>().pointer_type() == "mouse" {
            wake();
        }
    })
    .forever();
    Listener::new(&window(), "keydown", |_| wake()).forever();
}

/// Shows the buttons again.
pub fn wake() {
    TOUCHED.set(now());
    if IDLE.replace(false) {
        page("idle", "no");
    }
}

/// Hides the buttons.
pub fn rest() {
    if ON.get() && !IDLE.replace(true) {
        page("idle", "yes");
    }
}

/// Uses the whole screen, or stops that.
pub fn turn(on: bool) {
    if ON.replace(on) == on {
        return;
    }
    page("full", if on { "yes" } else { "no" });
    press(
        "full",
        on,
        "i-full",
        if on {
            say!("Leave full screen")
        } else {
            say!("Full screen")
        },
    );
    wake();
    let wide = on && turns_better();
    phone::full(on, wide);
    if !phone::is_app() {
        spawn_local(async move {
            let _ = ask_browser(on, wide).await;
        });
    }
    if on {
        spawn_local(watch());
    }
}

/// Whether a phone that is held upright would show a wide picture much larger if it were turned.
fn turns_better() -> bool {
    let them: HtmlVideoElement = by_id("them");
    let upright = window()
        .match_media("(orientation: portrait) and (pointer: coarse)")
        .ok()
        .flatten()
        .is_some_and(|query| query.matches());
    upright && f64::from(them.video_width()) > 1.2 * f64::from(them.video_height())
}

async fn watch() {
    while ON.get() {
        sleep(300).await;
        let busy = tray::is_open()
            || chat::is_open()
            || ["safety", "about", "settings"].iter().any(|id| is_open(id));
        if busy {
            TOUCHED.set(now());
        } else if now() - TOUCHED.get() > REST_MS {
            rest();
        }
    }
}

/// iPhones have no such thing for pages. There, the picture only fills the page.
async fn ask_browser(on: bool, wide: bool) -> Result {
    if !on {
        if browser_is_full() {
            finish(call(&document(), "exitFullscreen", &[])?).await?;
        }
        return Ok(());
    }
    let page: Element = document().document_element().ok_or("no page")?;
    finish(call(&page, "requestFullscreen", &[])?).await?;
    if wide {
        let screen = Reflect::get(&window(), &"screen".into())?;
        let orientation = Reflect::get(&screen, &"orientation".into())?;
        finish(call(&orientation, "lock", &["landscape".into()])?).await?;
    }
    Ok(())
}

fn browser_is_full() -> bool {
    Reflect::get(&document(), &"fullscreenElement".into()).is_ok_and(|element| element.is_object())
}

/// Calls a function that not every browser has.
fn call(object: &JsValue, name: &str, with: &[JsValue]) -> Result<JsValue> {
    let function: Function = Reflect::get(object, &name.into())?.dyn_into()?;
    function.apply(object, &with.iter().collect::<Array>())
}

async fn finish(promise: JsValue) -> Result {
    if let Ok(promise) = promise.dyn_into::<Promise>() {
        wait(promise).await?;
    }
    Ok(())
}

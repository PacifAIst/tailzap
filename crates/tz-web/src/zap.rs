// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! The zap: a flash, a buzz, and the other person's screen shakes for a moment.

use std::cell::Cell;

use wasm_bindgen_futures::spawn_local;
use web_sys::Element;

use crate::dom::{by_id, document, has, page, set, sleep, window};
use crate::phone;
use crate::sound::{Speaker, ZAP};

/// How long it takes to recharge.
pub const RECHARGE_MS: f64 = 8_000.0;
/// Zaps on the way may come closer together than they left.
pub const LEAST_MS: f64 = 7_000.0;
/// The title of the page, as long as nothing happens.
const TITLE: &str = "tailzap: video calls for two";

thread_local! {
    /// The style sheet has two names for every movement, so that it starts again each time.
    static TURN: Cell<bool> = const { Cell::new(false) };
}

/// The other person has zapped this one.
pub fn strike(speaker: Option<&Speaker>) {
    if let Some(speaker) = speaker {
        let _ = speaker.play(ZAP);
    }
    TURN.set(!TURN.get());
    page("struck", if TURN.get() { "1" } else { "0" });
    if phone::is_app() {
        return phone::zap();
    }
    let navigator = window().navigator();
    if has(&navigator, "vibrate") {
        let beats =
            js_sys::Array::of5(&70.into(), &60.into(), &110.into(), &60.into(), &200.into());
        navigator.vibrate_with_pattern(&beats);
    }
    if document().hidden() {
        spawn_local(call_from_the_title());
    }
}

/// The page is behind another one, so its title has to make itself noticed.
async fn call_from_the_title() {
    for turn in 0..60 {
        if !document().hidden() {
            break;
        }
        document().set_title(if turn % 2 == 0 {
            "⚡ ZAP! They want you back"
        } else {
            TITLE
        });
        sleep(800).await;
    }
    document().set_title(TITLE);
}

/// Shows that the button has been used, and when it can be used again.
pub fn recharge() {
    set("zap", "aria-disabled", "true");
    spawn_local(async {
        #[allow(clippy::cast_possible_truncation, reason = "a few seconds")]
        sleep(RECHARGE_MS as i32).await;
        ready();
    });
}

pub fn ready() {
    let _ = by_id::<Element>("zap").remove_attribute("aria-disabled");
}

// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! The four trays over the picture: splashes, things to wear, backgrounds and voices. At most one of
//! them is open.

use web_sys::Element;

use crate::dom::{by_id, set, show};

/// Each tray, and the button that opens it.
const TRAYS: [(&str, &str); 4] = [
    ("tray", "splash"),
    ("closet", "wear"),
    ("places", "place"),
    ("voices", "voice"),
];

/// Opens a tray, or closes it if it is open. Returns whether it is open now.
pub fn toggle(name: &str) -> bool {
    let open = by_id::<Element>(name).has_attribute("hidden");
    close();
    if open {
        turn(name, true);
    }
    open
}

/// Whether one of them is open.
pub fn is_open() -> bool {
    TRAYS
        .iter()
        .any(|(name, _)| !by_id::<Element>(name).has_attribute("hidden"))
}

/// Closes the open one. Returns whether there was one.
pub fn close() -> bool {
    let any = is_open();
    for (name, _) in TRAYS {
        turn(name, false);
    }
    any
}

fn turn(name: &str, open: bool) {
    show(name, open);
    for (_, button) in TRAYS.iter().filter(|(tray, _)| *tray == name) {
        set(button, "aria-expanded", if open { "true" } else { "false" });
    }
}

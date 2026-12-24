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

pub fn close() {
    for (name, _) in TRAYS {
        turn(name, false);
    }
}

fn turn(name: &str, open: bool) {
    show(name, open);
    for (_, button) in TRAYS.iter().filter(|(tray, _)| *tray == name) {
        set(button, "aria-expanded", if open { "true" } else { "false" });
    }
}

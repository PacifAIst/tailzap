// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! The connection settings, and where they are kept.

use js_sys::{Array, Object, Reflect};
use web_sys::{HtmlInputElement, Storage};

use crate::dom::{by_id, window};
use crate::language::{Say, say};

const STUN: &str = "stun:stun.cloudflare.com:3478";
const PLACE: &str = "tailzap.settings";
const QUIET: &str = "tailzap.quiet";
const CALM: &str = "tailzap.calm";
const BACKDROP: &str = "tailzap.backdrop";
const DARK: &str = "tailzap.dark";
const LANGUAGE: &str = "tailzap.language";

/// How this browser finds a way to the other one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// Tells the browser its own public address. Empty for Cloudflare's.
    pub stun: String,
    /// Passes the call on when there is no direct way. Empty for none.
    pub turn: String,
    pub user: String,
    pub password: String,
    /// Always go through the TURN server.
    pub relay: bool,
    /// Keep the settings after this tab is closed.
    pub remember: bool,
}

impl Settings {
    /// Fills in what people leave out, and says what is wrong.
    fn check(mut self) -> Result<Self, Say> {
        for text in [&mut self.stun, &mut self.turn, &mut self.user] {
            *text = text.trim().to_owned();
        }
        complete(&mut self.stun, "stun:", "stuns:");
        complete(&mut self.turn, "turn:", "turns:");
        if self.stun.contains(char::is_whitespace) || self.turn.contains(char::is_whitespace) {
            return Err(say!("A server address can’t contain spaces."));
        }
        if !self.turn.is_empty() && (self.user.is_empty() || self.password.is_empty()) {
            return Err(say!("Your TURN server needs a username and a password."));
        }
        if self.relay && self.turn.is_empty() {
            return Err(say!("“Relay only” needs a TURN server."));
        }
        Ok(self)
    }

    /// One line per value. None of them can contain a line break.
    fn write(&self) -> String {
        let flag = |on: bool| if on { "1" } else { "0" };
        let lines = [
            &self.stun,
            &self.turn,
            &self.user,
            &self.password,
            flag(self.relay),
        ];
        [lines.as_slice(), &[flag(self.remember)]]
            .concat()
            .join("\n")
    }

    fn read(text: &str) -> Option<Self> {
        let lines: Vec<&str> = text.split('\n').collect();
        let [stun, turn, user, password, relay, remember] = lines[..] else {
            return None;
        };
        let settings = Self {
            stun: stun.to_owned(),
            turn: turn.to_owned(),
            user: user.to_owned(),
            password: password.to_owned(),
            relay: relay == "1",
            remember: remember == "1",
        };
        settings.check().ok()
    }

    pub fn load() -> Self {
        [session(), local()]
            .into_iter()
            .flatten()
            .find_map(|place| Self::read(&place.get_item(PLACE).ok()??))
            .unwrap_or_default()
    }

    fn save(&self) {
        if let Some(place) = session() {
            let _ = place.set_item(PLACE, &self.write());
        }
        if let Some(place) = local() {
            let _ = if self.remember {
                place.set_item(PLACE, &self.write())
            } else {
                place.remove_item(PLACE)
            };
        }
    }

    pub fn to_form(&self) {
        for (id, text) in [
            ("stun", &self.stun),
            ("turn", &self.turn),
            ("turn-user", &self.user),
            ("turn-pass", &self.password),
        ] {
            by_id::<HtmlInputElement>(id).set_value(text);
        }
        by_id::<HtmlInputElement>("relay").set_checked(self.relay);
        by_id::<HtmlInputElement>("remember").set_checked(self.remember);
    }

    /// Reads the form. Says what is wrong with it if something is.
    pub fn from_form() -> Result<Self, Say> {
        let text = |id: &str| by_id::<HtmlInputElement>(id).value();
        let ticked = |id: &str| by_id::<HtmlInputElement>(id).checked();
        Self {
            stun: text("stun"),
            turn: text("turn"),
            user: text("turn-user"),
            password: text("turn-pass"),
            relay: ticked("relay"),
            remember: ticked("remember"),
        }
        .check()
        .inspect(Self::save)
    }

    /// The servers in the form that browsers expect. `only_turn` is for testing the TURN server.
    pub fn servers(&self, only_turn: bool) -> Array {
        let list = Array::new();
        if !only_turn {
            let stun = if self.stun.is_empty() {
                STUN
            } else {
                &self.stun
            };
            list.push(&object(&[("urls", stun.into())]));
        }
        if !self.turn.is_empty() {
            let urls: Array = ways(&self.turn)
                .iter()
                .map(|url| js_sys::JsString::from(url.as_str()))
                .collect();
            list.push(&object(&[
                ("urls", urls.into()),
                ("username", self.user.as_str().into()),
                ("credential", self.password.as_str().into()),
            ]));
        }
        list
    }
}

/// Networks that block UDP often let TCP through, so try both unless the address says which.
fn ways(turn: &str) -> Vec<String> {
    if turn.contains('?') || turn.starts_with("turns:") {
        vec![turn.to_owned()]
    } else {
        vec![turn.to_owned(), format!("{turn}?transport=tcp")]
    }
}

fn complete(address: &mut String, plain: &str, secure: &str) {
    if !address.is_empty() && !address.starts_with(plain) && !address.starts_with(secure) {
        address.insert_str(0, plain);
    }
}

fn object(entries: &[(&str, wasm_bindgen::JsValue)]) -> Object {
    let object = Object::new();
    for (name, value) in entries {
        let _ = Reflect::set(&object, &(*name).into(), value);
    }
    object
}

/// The language that the person has chosen on this device.
pub fn language() -> Option<String> {
    local()?.get_item(LANGUAGE).ok()?
}

pub fn keep_language(name: &str) {
    if let Some(place) = local() {
        let _ = place.set_item(LANGUAGE, name);
    }
}

/// Whether the person wanted no camera in this tab. When the page is loaded again in the middle of
/// something, the camera must not go on by itself.
pub fn is_dark() -> bool {
    session().is_some_and(|place| matches!(place.get_item(DARK), Ok(Some(_))))
}

pub fn keep_dark(dark: bool) {
    if let Some(place) = session() {
        let _ = if dark {
            place.set_item(DARK, "1")
        } else {
            place.remove_item(DARK)
        };
    }
}

/// Whether splashes make no sound.
pub fn is_quiet() -> bool {
    is_ticked(QUIET)
}

pub fn keep_quiet(quiet: bool) {
    tick(QUIET, quiet);
}

/// Whether splashes are still pictures, and nothing shakes. Splashes move for everybody else, also on
/// devices that ask for less movement: someone has just chosen one to see it move.
pub fn is_calm() -> bool {
    is_ticked(CALM)
}

pub fn keep_calm(calm: bool) {
    tick(CALM, calm);
}

/// The background of the last call. Someone who hid their room once wants it hidden the next time too,
/// from the first moment.
pub fn backdrop() -> Option<u8> {
    local()?.get_item(BACKDROP).ok()??.parse().ok()
}

pub fn keep_backdrop(backdrop: Option<u8>) {
    if let Some(place) = local() {
        let _ = match backdrop {
            Some(number) => place.set_item(BACKDROP, &number.to_string()),
            None => place.remove_item(BACKDROP),
        };
    }
}

fn is_ticked(name: &str) -> bool {
    local()
        .and_then(|place| place.get_item(name).ok()?)
        .is_some()
}

fn tick(name: &str, on: bool) {
    if let Some(place) = local() {
        let _ = if on {
            place.set_item(name, "1")
        } else {
            place.remove_item(name)
        };
    }
}

/// Kept until the tab is closed.
pub fn session() -> Option<Storage> {
    window().session_storage().ok()?
}

/// Kept on this device.
fn local() -> Option<Storage> {
    window().local_storage().ok()?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(address: &str) -> Settings {
        Settings {
            turn: address.to_owned(),
            user: "me".to_owned(),
            password: " secret ".to_owned(),
            ..Settings::default()
        }
    }

    #[test]
    fn addresses_are_completed() {
        let settings = Settings {
            stun: " stun.example.com ".to_owned(),
            ..turn("example.com:3478")
        };
        let settings = settings.check().unwrap();
        assert_eq!(settings.stun, "stun:stun.example.com");
        assert_eq!(settings.turn, "turn:example.com:3478");
        assert_eq!(
            settings.password, " secret ",
            "a password may contain spaces"
        );
        assert_eq!(
            turn("turns:example.com:443").check().unwrap().turn,
            "turns:example.com:443"
        );
        assert_eq!(Settings::default().check(), Ok(Settings::default()));
    }

    #[test]
    fn mistakes_are_named() {
        assert!(turn("turn:a b").check().is_err());
        assert!(
            Settings {
                password: String::new(),
                ..turn("a.example")
            }
            .check()
            .is_err()
        );
        assert!(
            Settings {
                relay: true,
                ..Settings::default()
            }
            .check()
            .is_err()
        );
        assert!(
            Settings {
                relay: true,
                ..turn("a.example")
            }
            .check()
            .is_ok()
        );
    }

    #[test]
    fn settings_survive_writing() {
        for settings in [
            Settings::default(),
            Settings {
                relay: true,
                remember: true,
                ..turn("turn:a.example")
            },
        ] {
            assert_eq!(Settings::read(&settings.write()), Some(settings));
        }
        for broken in ["", "a\nb", "\n\n\n\n1\n0"] {
            assert_eq!(Settings::read(broken), None);
        }
    }

    #[test]
    fn udp_and_tcp_are_both_tried() {
        assert_eq!(ways("turn:a"), ["turn:a", "turn:a?transport=tcp"]);
        assert_eq!(ways("turn:a?transport=udp"), ["turn:a?transport=udp"]);
        assert_eq!(ways("turns:a"), ["turns:a"]);
    }
}

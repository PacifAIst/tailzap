// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! The chat: what was said, files with their buttons, and emoji.
//!
//! While the panel is closed, new messages float over the picture for a while.

use std::cell::RefCell;
use std::collections::HashMap;

use js_sys::{Array, Uint8Array};
use tz_wire::files::{Playable, can_run, picture, playable};
use tz_wire::tube;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::{
    Blob, BlobPropertyBag, Element, HtmlElement, HtmlInputElement, HtmlMediaElement,
    HtmlProgressElement, Url,
};

use crate::dom::{
    Listener, Result, by_id, document, is_touch, make, page, set, set_text, show, sleep,
};
use crate::language::{self, Language, Say, say};

/// More messages than this are not kept.
const MOST: u32 = 500;
/// How many messages float at the same time.
const FLOATING: u32 = 6;

/// The usual ones, in the usual order: faces, hands, hearts, animals, food, things and signs.
const EMOJI: &str = "😀 😃 😄 😁 😆 😅 😂 🤣 😊 😇 🙂 😉 😍 🥰 😘 😋 😜 🤪 😎 🤩 🥳 😏 😌 😴 🤤 😔 😢 😭 😤 😡 🤬 🤯 😳 🥵 🥶 😱 😨 🤗 🤔 🤭 🤫 🙄 😬 😮 🤢 🤮 🤧 😷 🤠 😈 💀 👻 👽 🤖 💩 \
    👍 👎 👌 🤞 🤟 🤘 🤙 👈 👉 👆 👇 👋 👏 🙌 🙏 💪 👊 🤝 🫶 \
    ❤️ 🧡 💛 💚 💙 💜 🖤 🤍 💔 💕 💖 💘 💋 \
    🐶 🐱 🐭 🐰 🦊 🐻 🐼 🐸 🐵 🐔 🐧 🦄 🐝 🦋 🐢 🐙 🐬 🐟 \
    🍎 🍌 🍓 🍉 🍕 🍔 🍟 🌮 🍿 🍩 🍪 🎂 🍫 🍦 ☕ 🍺 🍷 🥂 \
    ⚽ 🏀 🎮 🎸 🎧 🎬 🚗 ✈️ 🚀 🏖️ 🏠 💻 📱 📷 🎁 🎈 🎉 💡 💰 🔒 🔑 ⏰ \
    ☀️ 🌙 ⭐ 🌈 🔥 ⚡ ❄️ 💧 🌸 🌹 🌲 🫒 ✅ ❌ ❓ ❗ 💯 💤 🆗 🆘";

/// How a file is doing.
pub enum State<'a> {
    /// Offered to the other person.
    Offered,
    /// The other person offers it.
    Asking,
    /// On its way. From 0 to 1.
    Moving(f64),
    /// It has arrived over there.
    There,
    /// It has arrived here.
    Here(&'a Blob),
    /// It will not arrive, and why.
    Stopped(Say),
}

thread_local! {
    /// The files that have arrived, by their number.
    static HERE: RefCell<HashMap<u32, Blob>> = RefCell::default();
    /// The addresses of films and sounds. They are needed for as long as someone can play them.
    static PLAYERS: RefCell<Vec<String>> = RefCell::default();
    /// The line after the last emoji was put into it, and where that one ends. Several versions of
    /// Chromium forget the cursor of a line that nobody is writing in.
    static PUT: RefCell<Option<(String, u32)>> = const { RefCell::new(None) };
}

pub fn is_open() -> bool {
    !by_id::<Element>("chat").has_attribute("hidden")
}

/// Opens or closes the panel.
pub fn open(open: bool) {
    show("chat", open);
    page("chat", if open { "open" } else { "" });
    set(
        "chat-open",
        "aria-expanded",
        if open { "true" } else { "false" },
    );
    if open {
        by_id::<Element>("words").set_inner_html("");
        to_the_end();
        // On phones, the keyboard would hide half of the picture at once.
        if !is_touch() {
            let _ = by_id::<HtmlElement>("say-text").focus();
        }
    } else {
        emoji(false);
    }
}

/// How many messages wait behind the closed panel.
pub fn unread(count: u32) {
    show("unread", count > 0);
    set_text("unread", &count.min(99).to_string());
}

/// Empties everything, for the next call. Files that have arrived are moved to the last page.
pub fn clear() {
    open(false);
    unread(0);
    by_id::<HtmlInputElement>("say-text").set_value("");
    by_id::<Element>("words").set_inner_html("");
    stop_players(None);
    let (talk, got): (Element, Element) = (by_id("talk"), by_id("got-files"));
    if let Ok(files) = talk.query_selector_all("[data-here]") {
        for at in 0..files.length() {
            if let Some(file) = files.item(at) {
                let _ = got.append_child(&file);
            }
        }
    }
    show("got", got.child_element_count() > 0);
    // The first line says that all of this is safe, and stays.
    while talk.child_element_count() > 1 {
        let Some(last) = talk.last_element_child() else {
            break;
        };
        last.remove();
    }
}

/// Forgets the files of the last call too.
pub fn forget_files() {
    HERE.with_borrow_mut(HashMap::clear);
    by_id::<Element>("got-files").set_inner_html("");
    for address in PLAYERS.take() {
        let _ = Url::revoke_object_url(&address);
    }
    show("got", false);
}

/// A message.
pub fn say(text: &str, mine: bool) {
    let write = || -> Result<Element> {
        let item = make("li", if mine { "mine" } else { "" }, "")?;
        if is_emoji(text) {
            item.class_list().add_1("large")?;
        }
        with_links(&item, text)?;
        if let Some(film) = tube::film(text) {
            item.set_attribute("data-film", film)?;
        }
        Ok(item)
    };
    if let Ok(item) = write() {
        add(&item);
    }
    if !is_open()
        && let Ok(item) = write()
    {
        float(item);
    }
}

/// Puts the picture and the title of a film below the message that links to it.
pub fn film(name: &str, title: &str, picture: &[u8], mine: bool) {
    let parts = Array::of1(&Uint8Array::from(picture));
    let kind = BlobPropertyBag::new();
    kind.set_type("image/jpeg");
    let Ok(picture) = Blob::new_with_u8_array_sequence_and_options(&parts, &kind) else {
        return;
    };
    let side = if mine { ".mine" } else { ":not(.mine)" };
    for list in ["talk", "words"] {
        // Only where someone has really sent this link, and only once.
        let place = format!("#{list} li{side}[data-film=\"{name}\"]:not(.has-film)");
        let messages = document().query_selector_all(&place);
        let last = messages
            .ok()
            .and_then(|all| all.item(all.length().checked_sub(1)?));
        if let Some(message) = last {
            let _ = add_film(&message.unchecked_into(), name, title, &picture);
        }
    }
    to_the_end();
}

fn add_film(message: &Element, name: &str, title: &str, picture: &Blob) -> Result {
    let card = make("a", "film", "")?;
    // Always this address, whatever the other person says.
    card.set_attribute("href", &format!("https://www.youtube.com/watch?v={name}"))?;
    card.set_attribute("target", "_blank")?;
    card.set_attribute("rel", "noopener noreferrer")?;
    card.set_inner_html(
        "<img alt=\"\"><svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"M4 1.5v21L22 12z\"/></svg>\
         <strong></strong><small>youtube.com</small>",
    );
    if let Some(words) = card.query_selector("strong")? {
        words.set_text_content(Some(title));
    }
    let image = card.query_selector("img")?.ok_or("no picture")?;
    let address = Url::create_object_url_with_blob(picture)?;
    image.set_attribute("src", &address)?;
    Listener::new(&image, "load", move |_| {
        drop(Url::revoke_object_url(&address));
        to_the_end();
    })
    .forever();
    message.append_child(&card)?;
    message.class_list().add_1("has-film")
}

/// Something that happened, and that the person should notice also when the chat is closed.
pub fn announce(what: Say) {
    tell(what);
    if !is_open()
        && let Ok(item) = make("li", "tells", what.now())
    {
        float(item);
    }
}

/// Something that happened.
pub fn tell(what: Say) {
    if let Ok(item) = make("li", "tells", what.now()) {
        add(&item);
    }
}

fn add(item: &Element) {
    let talk: Element = by_id("talk");
    let _ = talk.append_child(item);
    // The first line stays.
    if talk.child_element_count() > MOST
        && let Some(old) = talk.children().item(1)
    {
        old.remove();
    }
    to_the_end();
}

fn to_the_end() {
    let talk: Element = by_id("talk");
    talk.set_scroll_top(talk.scroll_height().into());
}

/// A message that floats over the picture for a while.
fn float(item: Element) {
    let list: Element = by_id("words");
    let _ = list.append_child(&item);
    while list.child_element_count() > FLOATING {
        let Some(oldest) = list.first_element_child() else {
            break;
        };
        oldest.remove();
    }
    spawn_local(async move {
        sleep(9_000).await;
        item.remove();
    });
}

/// Writes text into an element. Addresses of web pages become links.
fn with_links(item: &Element, text: &str) -> Result {
    let mut plain = String::new();
    for part in text.split_inclusive(char::is_whitespace) {
        let word = part.trim_end();
        let is_address = ["https://", "http://"]
            .iter()
            .any(|start| word.len() > start.len() && word.starts_with(start));
        if !is_address {
            plain.push_str(part);
            continue;
        }
        item.append_with_str_1(&std::mem::take(&mut plain))?;
        let link = make("a", "", word)?;
        link.set_attribute("href", word)?;
        link.set_attribute("target", "_blank")?;
        link.set_attribute("rel", "noopener noreferrer")?;
        item.append_child(&link)?;
        plain.push_str(&part[word.len()..]);
    }
    item.append_with_str_1(&plain)
}

/// Whether a message is just a few emoji. Those are shown large.
fn is_emoji(text: &str) -> bool {
    let joins = |c: char| matches!(c, '\u{200d}' | '\u{fe0f}' | '\u{1f3fb}'..='\u{1f3ff}');
    let draws = |c: char| matches!(c, '\u{1f000}'..='\u{1faff}' | '\u{2600}'..='\u{27bf}' | '\u{2b00}'..='\u{2bff}' | '\u{2300}'..='\u{23ff}');
    let count = text.chars().filter(|c| draws(*c) && !joins(*c)).count();
    (1..=5).contains(&count) && text.chars().all(|c| draws(c) || joins(c) || c == ' ')
}

// ---- Emoji ----------------------------------------------------------------------------------

/// Opens or closes the emoji.
pub fn emoji(open: bool) {
    let box_: Element = by_id("emoji");
    if open && box_.child_element_count() == 0 {
        // From then on, the cursor is wherever the person has put it.
        let line: Element = by_id("say-text");
        Listener::new(&line, "focus", |_| drop(PUT.take())).forever();
        for one in EMOJI.split_whitespace() {
            if let Ok(button) = make("button", "", one) {
                let _ = button.set_attribute("type", "button");
                let _ = button.set_attribute("data-do", &format!("put-{one}"));
                let _ = box_.append_child(&button);
            }
        }
    }
    show("emoji", open);
    set(
        "emoji-open",
        "aria-expanded",
        if open { "true" } else { "false" },
    );
    to_the_end();
}

pub fn emoji_is_open() -> bool {
    !by_id::<Element>("emoji").has_attribute("hidden")
}

/// Puts an emoji where the cursor is.
pub fn put(one: &str) {
    let field: HtmlInputElement = by_id("say-text");
    let text = field.value();
    let end = u32::try_from(text.encode_utf16().count()).unwrap_or_default();
    let last = PUT.take().filter(|(line, _)| *line == text);
    let (from, to) = last.map_or_else(
        || {
            let [from, to] = [field.selection_start(), field.selection_end()];
            let place = |at: Result<Option<u32>>| at.ok().flatten().unwrap_or(end);
            (place(from), place(to))
        },
        |(_, after)| (after, after),
    );
    let _ = field.set_range_text_with_start_and_end(one, from, to);
    let after = from + u32::try_from(one.encode_utf16().count()).unwrap_or_default();
    let _ = field.set_selection_range(after, after);
    PUT.set(Some((field.value(), after)));
}

// ---- Files ----------------------------------------------------------------------------------

fn file_id(id: u32) -> String {
    format!("file-{id}")
}

/// A line for a file. [`file_state`] fills in the rest.
pub fn file(id: u32, name: &str, size: u64, mine: bool) {
    let write = || -> Result<Element> {
        let item = make("li", if mine { "file mine" } else { "file" }, "")?;
        item.set_id(&file_id(id));
        item.set_attribute("data-name", name)?;
        item.set_inner_html(
            "<svg aria-hidden=\"true\"><use href=\"#i-file\"/></svg><div><strong></strong><small></small></div>\
             <progress max=\"1\" value=\"0\" hidden></progress><p class=\"warn\" hidden></p><div class=\"acts\"></div>",
        );
        if let Some(title) = item.query_selector("strong")? {
            title.set_text_content(Some(name));
        }
        item.set_attribute("data-size", &size.to_string())?;
        Ok(item)
    };
    if let Ok(item) = write() {
        add(&item);
    }
}

/// The page has another language now. The files that have arrived say everything again.
pub fn speak_again() {
    let here = HERE.with_borrow(HashMap::clone);
    for (id, content) in &here {
        file_state(*id, &State::Here(content));
    }
}

/// Shows how a file is doing, and what can be done about it.
pub fn file_state(id: u32, state: &State) {
    let Some(item) = document().get_element_by_id(&file_id(id)) else {
        return;
    };
    let _ = draw_state(&item, id, state);
}

fn draw_state(item: &Element, id: u32, state: &State) -> Result {
    let part = |name: &str| -> Result<Element> {
        let part = item.query_selector(name)?;
        Ok(part.ok_or("a file without parts")?)
    };
    let name = item.get_attribute("data-name").unwrap_or_default();
    let size = item.get_attribute("data-size").unwrap_or_default();
    let size = readable(size.parse().unwrap_or_default(), language::now());
    let (small, warning, acts): (Element, HtmlElement, Element) = (
        part("small")?,
        part(".warn")?.unchecked_into(),
        part(".acts")?,
    );
    let bar: HtmlProgressElement = part("progress")?.unchecked_into();
    let button = |action: &str, words: Say, main: bool| -> Result {
        let kind = if main { "small yes" } else { "small" };
        let button = make("button", kind, words.now())?;
        button.set_attribute("type", "button")?;
        button.set_attribute("data-do", &format!("{action}-{id}"))?;
        acts.append_child(&button).map(drop)
    };
    let words = match state {
        State::Offered => say!("Waiting for their yes").to_string(),
        State::Asking => say!("For you. Get it?").to_string(),
        State::Moving(share) => format!("{:.0}%", share * 100.0),
        State::There => say!("They have it").to_string(),
        State::Here(_) => say!("Here, and checked").to_string(),
        State::Stopped(why) => why.to_string(),
    };
    small.set_text_content(Some(&format!("{size}. {words}")));
    // Moving changes many times a second, and the button must stay under the finger.
    let moving = matches!(state, State::Moving(_));
    if let State::Moving(share) = state {
        bar.set_value(*share);
    }
    if !moving || bar.hidden() {
        acts.set_inner_html("");
        match state {
            State::Offered | State::Moving(_) => button("no", say!("Cancel"), false)?,
            State::Asking => {
                button("get", say!("Get it"), true)?;
                button("no", say!("No, thanks"), false)?;
            }
            State::Here(content) => {
                HERE.with_borrow_mut(|here| here.insert(id, Clone::clone(*content)));
                item.set_attribute("data-here", "")?;
                button("keep", say!("Save"), true)?;
            }
            State::There | State::Stopped(_) => {}
        }
    }
    bar.set_hidden(!moving);
    let risky = can_run(&name) && matches!(state, State::Asking | State::Here(_));
    warning.set_hidden(!risky);
    if risky {
        let words = say!("This kind of file can start a program. Only open it if you expected it.");
        warning.set_text_content(Some(words.now()));
    }
    to_the_end();
    Ok(())
}

/// Shows what is in a picture, a film or a sound. Only the kinds that can't contain programs.
pub fn file_content(id: u32, name: &str, content: &Blob) {
    let show = || -> Result {
        let item = document()
            .get_element_by_id(&file_id(id))
            .ok_or("no such file")?;
        let (tag, kind) = if let Some(kind) = picture(name) {
            ("img", kind)
        } else {
            match playable(name).ok_or("nothing to see or hear")? {
                Playable::Film(kind) => ("video", kind),
                Playable::Sound(kind) => ("audio", kind),
            }
        };
        let all = content.slice_with_f64_and_f64_and_content_type(0.0, content.size(), kind)?;
        let address = Url::create_object_url_with_blob(&all)?;
        let element = make(tag, "", "")?;
        if tag == "img" {
            element.set_attribute("alt", "")?;
            let address = address.clone();
            // The picture is in the page now, so nobody needs the address any more.
            Listener::new(&element, "load", move |_| {
                drop(Url::revoke_object_url(&address));
            })
            .forever();
        } else {
            element.set_attribute("controls", "")?;
            element.set_attribute("playsinline", "")?;
            element.set_attribute("preload", "metadata")?;
            element.set_attribute("aria-label", name)?;
            // Two at once are only noise.
            let this: HtmlMediaElement = element.clone().unchecked_into();
            Listener::new(&element, "play", move |_| stop_players(Some(&this))).forever();
            PLAYERS.with_borrow_mut(|players| players.push(address.clone()));
        }
        element.set_attribute("src", &address)?;
        // Something that only pretends to be a picture, or that this browser can't play.
        let broken = element.clone();
        Listener::new(&element, "error", move |_| broken.remove()).forever();
        item.insert_before(&element, item.first_child().as_ref())
            .map(drop)
    };
    let _ = show();
}

/// Stops all films and sounds from files, except one.
fn stop_players(but: Option<&HtmlMediaElement>) {
    let Ok(players) = document().query_selector_all(".file :is(video, audio)") else {
        return;
    };
    for at in 0..players.length() {
        let player = players
            .item(at)
            .map(JsCast::unchecked_into::<HtmlMediaElement>);
        if let Some(player) = player.filter(|player| Some(player) != but) {
            let _ = player.pause();
        }
    }
}

/// The name and the content of a file that has arrived.
pub fn arrived(id: u32) -> Option<(String, Blob)> {
    let item = document().get_element_by_id(&file_id(id))?;
    let content = HERE.with_borrow(|here| here.get(&id).cloned())?;
    Some((item.get_attribute("data-name")?, content))
}

/// A size that people can read.
fn readable(bytes: u64, language: Language) -> String {
    #[allow(clippy::cast_precision_loss, reason = "only one digit is shown")]
    let size = bytes as f64;
    let text = if bytes < 1_000 {
        return say!("{count} bytes").with(&[("count", &bytes)]);
    } else if bytes < 1_000_000 {
        format!("{:.0} KB", size / 1e3)
    } else if bytes < 1_000_000_000 {
        format!("{:.1} MB", size / 1e6)
    } else {
        format!("{:.1} GB", size / 1e9)
    };
    if language == Language::Spanish {
        text.replace('.', ",")
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_can_be_read() {
        for (bytes, text) in [
            (0, "0 bytes"),
            (999, "999 bytes"),
            (1_000, "1 KB"),
            (2_345_678, "2.3 MB"),
            (1_073_741_824, "1.1 GB"),
        ] {
            assert_eq!(readable(bytes, Language::English), text);
        }
        assert_eq!(readable(2_345_678, Language::Spanish), "2,3 MB");
    }

    #[test]
    fn a_few_emoji_are_large_and_everything_else_is_text() {
        for one in EMOJI.split_whitespace() {
            assert!(is_emoji(one), "{one}");
        }
        for text in ["😂😂😂", "👍🏽", "❤️ 🔥", "👨‍👩‍👧"] {
            assert!(is_emoji(text), "{text}");
        }
        for text in ["", " ", "ok 👍", "1", "😂😂😂😂😂😂", "猫"] {
            assert!(!is_emoji(text), "{text}");
        }
    }

    #[test]
    fn every_emoji_is_there_once() {
        let mut all: Vec<_> = EMOJI.split_whitespace().collect();
        let count = all.len();
        assert!((120..200).contains(&count), "{count}");
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count);
    }
}

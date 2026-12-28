// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! The language of the page: English, Spanish, Japanese or Chinese. One tap changes it.
//!
//! `index.html` is written in English. At the start, this file goes through it once and remembers every
//! place that has words. What the code says goes through [`tell`], which remembers it too. So when the
//! person chooses another language, everything on the page changes at once. The words are in `words.rs`.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fmt::{Display, Formatter};

use wasm_bindgen::JsCast;
use web_sys::{Element, Node};

use crate::dom::{Listener, by_id, clicked, document, set, set_text, window};
use crate::words::WORDS;
use crate::{chat, phone, settings};

/// A text in all languages: a line of [`WORDS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Say(usize);

/// The text with these English words. Doesn't compile if `words.rs` doesn't have them.
macro_rules! say {
    ($english:literal) => {{
        const SAY: $crate::language::Say = $crate::language::Say::of($english);
        SAY
    }};
}
pub(crate) use say;

impl Say {
    /// For [`say!`], which calls this while compiling.
    pub const fn of(english: &str) -> Self {
        let mut line = 0;
        while line < WORDS.len() {
            if is_same(WORDS[line][0], english) {
                return Self(line);
            }
            line += 1;
        }
        panic!("words.rs doesn't have this text")
    }

    /// For words that come from `index.html`.
    fn find(english: &str) -> Option<Self> {
        WORDS.iter().position(|line| line[0] == english).map(Self)
    }

    /// The words in the language of the page.
    pub fn now(self) -> &'static str {
        WORDS[self.0][NOW.get() as usize]
    }

    /// The words, with something filled in for each of those in curly brackets.
    pub fn with(self, values: &[(&str, &dyn Display)]) -> String {
        let mut text = self.now().to_owned();
        for (name, value) in values {
            text = text.replace(&format!("{{{name}}}"), &value.to_string());
        }
        text
    }
}

impl Display for Say {
    fn fmt(&self, out: &mut Formatter<'_>) -> std::fmt::Result {
        out.write_str(self.now())
    }
}

/// The standard library can't do this while compiling.
const fn is_same(one: &str, other: &str) -> bool {
    let (one, other) = (one.as_bytes(), other.as_bytes());
    if one.len() != other.len() {
        return false;
    }
    let mut at = 0;
    while at < one.len() {
        if one[at] != other[at] {
            return false;
        }
        at += 1;
    }
    true
}

/// In the order of [`WORDS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    English,
    Spanish,
    Japanese,
    Chinese,
}

impl Language {
    pub const ALL: [Self; 4] = [Self::English, Self::Spanish, Self::Japanese, Self::Chinese];

    /// The short name, which is also at the end of its button's name.
    fn name(self) -> &'static str {
        ["en", "es", "ja", "zh"][self as usize]
    }

    /// From a name such as "es" or "es-MX".
    fn from_name(name: &str) -> Option<Self> {
        let start = name.split(['-', '_']).next()?.to_ascii_lowercase();
        Self::ALL.into_iter().find(|one| one.name() == start)
    }

    /// These two put no space between a word and the next thing.
    fn is_dense(self) -> bool {
        matches!(self, Self::Japanese | Self::Chinese)
    }
}

/// A place in `index.html` that has words.
enum Place {
    /// With the empty space before and after them, which belongs there in English and Spanish.
    Text(Node, String, String),
    Attribute(Element, &'static str),
}

/// The attributes that people see or hear.
const ATTRIBUTES: [&str; 3] = ["aria-label", "placeholder", "title"];

thread_local! {
    static NOW: Cell<Language> = const { Cell::new(Language::English) };
    static PAGE: RefCell<Vec<(Place, Say)>> = const { RefCell::new(Vec::new()) };
    /// What the code has said since, by the name of the element, and of the attribute if it's not the
    /// text itself.
    static TOLD: RefCell<BTreeMap<(String, &'static str), Say>> = const { RefCell::new(BTreeMap::new()) };
}

pub fn now() -> Language {
    NOW.get()
}

/// Finds all the words of the page, and shows them in the language of the last time. The first time, it
/// is the one that the browser prefers.
pub fn start() {
    if let Some(body) = document().body() {
        PAGE.with_borrow_mut(|page| look(&body, page));
    }
    let kept = phone::language().or_else(settings::language);
    let last = kept.and_then(|name| Language::from_name(&name));
    speak(last.or_else(preferred).unwrap_or(Language::English));
    // This works on every page, also when nothing else does any more.
    Listener::new(&document(), "click", |event| {
        let name = clicked(event, "data-speak");
        if let Some(language) = name.and_then(|name| Language::from_name(&name)) {
            settings::keep_language(language.name());
            phone::speak(language.name());
            speak(language);
        }
    })
    .forever();
}

/// The first of the languages that the person has told the browser about and that we speak.
fn preferred() -> Option<Language> {
    let wanted = window().navigator().languages();
    let mut names = wanted.iter().filter_map(|name| name.as_string());
    names.find_map(|name| Language::from_name(&name))
}

/// Collects every place below an element that has words.
fn look(element: &Element, page: &mut Vec<(Place, Say)>) {
    for name in ATTRIBUTES {
        let words = element.get_attribute(name);
        if let Some(say) = words.and_then(|words| Say::find(&words)) {
            page.push((Place::Attribute(element.clone(), name), say));
        }
    }
    let mut next = element.first_child();
    while let Some(node) = next {
        next = node.next_sibling();
        if let Some(element) = node.dyn_ref::<Element>() {
            look(element, page);
        } else if let Some(text) = node.node_value() {
            let words = text.trim();
            if let Some(say) = Say::find(words) {
                let start = text.len() - text.trim_start().len();
                let (before, after) = (&text[..start], &text[start + words.len()..]);
                page.push((Place::Text(node, before.to_owned(), after.to_owned()), say));
            }
        }
    }
}

/// Shows the whole page in this language.
fn speak(language: Language) {
    NOW.set(language);
    if let Some(page) = document().document_element() {
        let _ = page.set_attribute("lang", language.name());
    }
    document().set_title(say!("tailzap: video calls for two").now());
    PAGE.with_borrow(|page| {
        for (place, say) in page {
            match place {
                Place::Text(node, ..) if language.is_dense() => {
                    node.set_node_value(Some(say.now()));
                }
                Place::Text(node, before, after) => {
                    node.set_node_value(Some(&format!("{before}{say}{after}")));
                }
                Place::Attribute(element, name) => {
                    let _ = element.set_attribute(name, say.now());
                }
            }
        }
    });
    TOLD.with_borrow(|told| {
        for ((id, name), say) in told {
            write(id, name, say.now());
        }
    });
    for one in Language::ALL {
        let pressed = if one == language { "true" } else { "false" };
        set(&format!("speak-{}", one.name()), "aria-pressed", pressed);
    }
    chat::speak_again();
}

fn write(id: &str, name: &str, words: &str) {
    if name.is_empty() {
        set_text(id, words);
    } else {
        let _ = by_id::<Element>(id).set_attribute(name, words);
    }
}

/// Puts words into an element, or empties it.
pub fn tell(id: &str, say: impl Into<Option<Say>>) {
    remember(id, "", say.into());
}

/// Tells what a button does, for people who hear the page.
pub fn label(id: &str, say: Say) {
    remember(id, "aria-label", Some(say));
}

fn remember(id: &str, name: &'static str, say: Option<Say>) {
    let place = (id.to_owned(), name);
    TOLD.with_borrow_mut(|told| match say {
        Some(say) => told.insert(place, say),
        None => told.remove(&place),
    });
    write(id, name, say.map_or("", Say::now));
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    const PAGE: &str = include_str!("../../../web/index.html");

    /// Texts of the page that are the same in every language, or that the code replaces.
    const SAME: [&str; 14] = [
        "ExpressTURN",
        "tailzap",
        "© 2026 Manuel Herrador Muñoz.",
        "English",
        "Español",
        "日本語",
        "中文",
        "1",
        "tailzap.example.com",
        "stun:stun.cloudflare.com:3478",
        "turn:turn.example.com:3478",
        "https://",
        "youtube.com",
        "",
    ];

    /// All words in curly brackets, in the order of the alphabet.
    fn gaps(text: &str) -> BTreeSet<&str> {
        let parts = text.split('{').skip(1);
        parts
            .filter_map(|part| part.split_once('}'))
            .map(|(name, _)| name)
            .collect()
    }

    #[test]
    fn every_line_is_complete() {
        for line in WORDS {
            for text in line {
                assert!(!text.is_empty() && text.trim() == *text, "{line:?}");
                assert_eq!(gaps(text), gaps(line[0]), "{line:?}");
                assert!(!text.contains(['\'', '"']), "curly quotes, please: {text}");
            }
            let [english, spanish, japanese, chinese] = line;
            let asian = |c: char| matches!(c, '\u{3000}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}');
            assert!(
                !english.contains(asian) && !spanish.contains(asian),
                "{line:?}"
            );
            if *english != "OK" && !gaps(english).contains("group") {
                assert!(
                    japanese.contains(asian) && chinese.contains(asian),
                    "{line:?}"
                );
            }
            // A sentence stays a sentence.
            let ends = |text: &str| text.ends_with(['.', '?', '。', '？']);
            assert_eq!(ends(english), ends(spanish), "{line:?}");
            assert_eq!(ends(english), ends(japanese), "{line:?}");
            assert_eq!(ends(english), ends(chinese), "{line:?}");
        }
    }

    #[test]
    fn every_text_is_there_once() {
        let mut seen = BTreeSet::new();
        for [english, ..] in WORDS {
            assert!(seen.insert(*english), "twice: {english}");
        }
    }

    /// Everything that people can read or hear in a part of the page.
    fn words_of(page: &str) -> Vec<String> {
        let mut found = Vec::new();
        let mut rest = page;
        while let Some((text, tail)) = rest.split_once('<') {
            found.push(text.split_ascii_whitespace().collect::<Vec<_>>().join(" "));
            let (tag, after) = if let Some(comment) = tail.strip_prefix("!--") {
                ("", comment.split_once("-->").unwrap().1)
            } else if tail.starts_with("noscript") {
                ("", tail.split_once("</noscript>").unwrap().1)
            } else {
                tail.split_once('>').unwrap()
            };
            for name in ATTRIBUTES {
                if let Some((_, value)) = tag.split_once(&format!(" {name}=\"")) {
                    found.push(value.split_once('"').unwrap().0.to_owned());
                }
            }
            rest = after;
        }
        found
    }

    #[test]
    fn the_whole_page_can_be_translated() {
        let body = PAGE
            .split_once("<body")
            .unwrap()
            .1
            .split_once('>')
            .unwrap()
            .1;
        let words = words_of(body);
        assert!(words.len() > 300, "{}", words.len());
        for text in words {
            let known = SAME.contains(&text.as_str()) || Say::find(&text).is_some();
            assert!(known, "not in words.rs: {text}");
        }
    }

    /// Otherwise the table fills up with texts that nobody ever sees.
    #[test]
    fn every_line_is_used() {
        let words: BTreeSet<String> = words_of(PAGE).into_iter().collect();
        let mut code = String::new();
        for folder in ["src", "src/app"] {
            let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(folder);
            for file in std::fs::read_dir(folder).unwrap() {
                let file = file.unwrap().path();
                if file.extension().is_some_and(|kind| kind == "rs") && !file.ends_with("words.rs")
                {
                    code += &std::fs::read_to_string(file).unwrap();
                }
            }
        }
        let code: String = code.split_whitespace().collect::<Vec<_>>().join(" ");
        for [english, ..] in WORDS {
            let used = words.contains(*english)
                || code.contains(&format!("say!(\"{english}\")"))
                || code.contains(&format!("say!( \"{english}\" )"));
            assert!(used, "nobody says this: {english}");
        }
    }

    #[test]
    fn languages_are_found_by_their_names() {
        for (name, language) in [
            ("en", Some(Language::English)),
            ("en-GB", Some(Language::English)),
            ("es-MX", Some(Language::Spanish)),
            ("ja_JP", Some(Language::Japanese)),
            ("zh-Hant-TW", Some(Language::Chinese)),
            ("ZH", Some(Language::Chinese)),
            ("de", None),
            ("", None),
            ("est", None),
        ] {
            assert_eq!(Language::from_name(name), language, "{name}");
        }
    }

    #[test]
    fn gaps_are_filled() {
        let text = say!("Key {number}, new in {time}").with(&[("number", &3), ("time", &"1:05")]);
        assert_eq!(text, "Key 3, new in 1:05");
    }
}

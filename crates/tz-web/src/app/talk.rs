//! What the two people do with each other during a call: messages, files, splashes and zaps.

use std::cell::Cell;
use std::rc::Rc;

use tz_wire::files::Note;
use tz_wire::keys::Order;
use tz_wire::tube;
use wasm_bindgen_futures::spawn_local;
use web_sys::{Blob, Element, File, HtmlAnchorElement, HtmlInputElement, Url};

use super::studio::number;
use super::{App, Stage};
use crate::dom::{Result, by_id, document, make, now, page, press, set, set_text, show, sleep};
use crate::event::Event;
use crate::film::{self, Film};
use crate::over::Reason;
use crate::phone::Way;
use crate::{call, chat, phone, settings, shot, sound, tray, zap};

use wasm_bindgen::JsCast as _;

/// The first byte of what the two pages say to each other during a call. Files have some more, see
/// `tz_wire::files`.
pub(super) const BYE: u8 = 1;
const TEXT: u8 = 2;
/// One more byte follows: 1 if the microphone is on, plus 2 if the camera is on.
const SENSES: u8 = 3;
/// One more byte follows: the number of the splash.
const SPLASH: u8 = 4;
const ZAP: u8 = 5;
/// The other person has taken a picture of the call.
const SHOT: u8 = 10;
/// The picture of a film follows, see `tz_wire::tube`.
const FILM: u8 = 11;
/// Splashes that come faster than this are ignored, on both sides.
const SPLASH_MS: f64 = 300.0;
/// Nobody needs to hear more often than this that someone else tries to get in.
const KNOCK_MS: f64 = 30_000.0;

/// The longest message, in bytes.
const LONGEST: usize = 8_000;

impl App {
    pub(super) async fn act_in_talk(&mut self, name: &str) {
        match name {
            "swap" => {
                let body = document().body();
                let swapped = body.and_then(|body| body.get_attribute("data-swap"));
                let swapped = swapped.as_deref() == Some("yes");
                page("swap", if swapped { "no" } else { "yes" });
            }
            "tray" => {
                tray::toggle("tray");
            }
            "hush" => {
                self.quiet = !self.quiet;
                settings::keep_quiet(self.quiet);
                self.show_quiet();
            }
            "calm" => {
                let calm = !settings::is_calm();
                settings::keep_calm(calm);
                if let Some(splashes) = &self.splashes {
                    splashes.set_calm(calm);
                }
                show_calm();
            }
            "zap" => self.zap(),
            "shot" => self.take_picture().await,
            "speaker" => {
                self.turning = true;
                phone::speaker();
            }
            "chat" => self.open_chat(!chat::is_open()),
            "emoji" => chat::emoji(!chat::emoji_is_open()),
            "attach" => by_id::<HtmlInputElement>("files").click(),
            "same" => {
                show("compare", false);
                set_text("lock-word", "Locked and checked");
                chat::tell("You compared the digits. Nobody is in between.");
            }
            "different" => {
                self.say(&[BYE]);
                sleep(200).await;
                self.end(Reason::Different);
            }
            _ => {
                let file = |start: &str| name.strip_prefix(start)?.parse::<u32>().ok();
                if let Some(splash) = number(name, "splash-") {
                    // Nothing may stand in front of it.
                    tray::close();
                    if now() - self.splashed > SPLASH_MS {
                        self.splashed = now();
                        self.say(&[SPLASH, splash]);
                        self.splash(splash);
                    }
                } else if let Some(one) = name.strip_prefix("put-") {
                    chat::put(one);
                } else if let Some(note) = file("get-").and_then(|id| self.files.accept(id)) {
                    self.say(&note.pack());
                } else if let Some(id) = file("no-") {
                    let note = self.files.stop(id);
                    self.say(&note.pack());
                } else if let Some((name, content)) = file("keep-").and_then(chat::arrived) {
                    save(&name, &content).await;
                }
            }
        }
    }

    pub(super) fn say(&self, message: &[u8]) {
        self.keys.order(&Order::Say(message.to_vec()));
    }

    /// Something from the other person.
    pub(super) fn hear(&mut self, message: &[u8]) {
        match message.split_first() {
            Some((&BYE, _)) => self.end(Reason::TheyEnded),
            Some((&TEXT, text)) if text.len() <= LONGEST => {
                if let Ok(text) = std::str::from_utf8(text) {
                    chat::say(text, false);
                    self.count_unread();
                }
            }
            Some((&SENSES, &[senses])) => {
                let (audible, visible) = (senses & 1 != 0, senses & 2 != 0);
                if visible != self.visible {
                    self.see(visible);
                }
                if audible != self.audible {
                    self.audible = audible;
                    self.note();
                }
            }
            Some((&SPLASH, &[number])) if now() - self.surprised > SPLASH_MS => {
                self.surprised = now();
                self.splash(number);
            }
            Some((&ZAP, _)) if now() - self.struck > zap::LEAST_MS => {
                self.struck = now();
                zap::strike(self.speaker.as_ref().filter(|_| !self.quiet));
                chat::tell("They zapped you");
            }
            Some((&SHOT, _)) if now() - self.pictured > 1_000.0 => {
                self.pictured = now();
                shot::flash();
                if let Some(speaker) = self.speaker.as_ref().filter(|_| !self.quiet) {
                    let _ = speaker.play(sound::CLICK);
                }
                chat::announce("They took a picture of the call");
            }
            Some((&FILM, film)) => {
                if let Some((name, title, picture)) = tube::unpack(film) {
                    chat::film(name, title, picture, false);
                }
            }
            // About a file, or from a newer version of tailzap.
            _ => {
                if let Some(note) = Note::unpack(message) {
                    self.hear_about_file(note);
                }
            }
        }
    }

    /// The other person has switched their camera on or off.
    fn see(&mut self, visible: bool) {
        self.visible = visible;
        show("them-dark", !visible);
        self.listening.set(false);
        if visible {
            return;
        }
        let Some(call) = &self.call else { return };
        // Our tail shines when they speak.
        self.listening = Rc::new(Cell::new(true));
        let (going, connection, events) = (
            Rc::clone(&self.listening),
            call.connection(),
            self.events.clone(),
        );
        spawn_local(async move {
            while going.get() {
                events.send(Event::Loud(call::loudness(&connection).await));
                sleep(130).await;
            }
        });
    }

    pub(super) fn tell_senses(&self) {
        let media = self.media.as_ref();
        let sound = media.is_some_and(|media| media.sound.is_some()) && !self.muted;
        let picture = media.is_some_and(|media| media.picture.is_some());
        self.say(&[SENSES, u8::from(sound) + 2 * u8::from(picture)]);
    }

    // ---- Splashes and zaps ------------------------------------------------------------------

    fn splash(&self, number: u8) {
        if let (Stage::Call, Some(splashes)) = (self.stage, &self.splashes) {
            splashes.play(number, self.speaker.as_ref().filter(|_| !self.quiet));
        }
    }

    pub(super) fn show_quiet(&self) {
        let label = if self.quiet {
            "Turn sounds on"
        } else {
            "Turn sounds off"
        };
        press("hush", self.quiet, "i-sound", label);
    }

    /// The other person's voice comes out somewhere else now.
    pub(super) fn show_way(&mut self, way: Way) {
        let (icon, words) = match way {
            Way::Loud => ("#i-sound", "Loudspeaker"),
            Way::Ear => ("#i-ear", "Speaker at the ear"),
            Way::Head => ("#i-head", "Headset"),
            Way::Free => return show("speaker", false),
        };
        show("speaker", true);
        let label = format!("Sound: {words}. Change it");
        set("speaker", "aria-label", &label);
        if let Ok(Some(picture)) = by_id::<Element>("speaker").query_selector("use") {
            let _ = picture.set_attribute("href", icon);
        }
        if std::mem::take(&mut self.turning) {
            chat::announce(words);
        }
    }

    /// Takes a picture of the call and saves it. The other person is told, because it shows them.
    async fn take_picture(&mut self) {
        if self.stage != Stage::Call {
            return;
        }
        tray::close();
        let Ok(picture) = shot::take(self.splashes.as_ref()).await else {
            return chat::announce("This browser can’t take a picture.");
        };
        shot::flash();
        if let Some(speaker) = self.speaker.as_ref().filter(|_| !self.quiet) {
            let _ = speaker.play(sound::CLICK);
        }
        self.say(&[SHOT]);
        let name = shot::name();
        let done = if phone::is_app() {
            if phone::save_picture(&name, &picture).await {
                "Picture saved in your gallery"
            } else {
                "tailzap can’t save pictures here."
            }
        } else {
            save(&name, &picture).await;
            "Picture saved in your downloads"
        };
        chat::announce(done);
    }

    fn zap(&mut self) {
        if self.stage != Stage::Call || now() - self.zapped < zap::RECHARGE_MS {
            return;
        }
        self.zapped = now();
        zap::recharge();
        self.say(&[ZAP]);
        chat::tell("You zapped them");
    }

    // ---- Chat -------------------------------------------------------------------------------

    pub(super) fn open_chat(&mut self, open: bool) {
        tray::close();
        chat::open(open);
        self.unread = 0;
        chat::unread(0);
    }

    fn count_unread(&mut self) {
        if !chat::is_open() {
            self.unread += 1;
            chat::unread(self.unread);
        }
    }

    pub(super) fn type_text(&self, text: &str) {
        if !text.is_empty() && text.len() <= LONGEST && self.stage == Stage::Call {
            self.say(&[&[TEXT], text.as_bytes()].concat());
            chat::say(text, true);
            chat::emoji(false);
            if let Some(name) = tube::film(text).map(str::to_owned) {
                let events = self.events.clone();
                // Without an answer, there is just the link.
                spawn_local(async move {
                    if let Ok(film) = film::find(name).await {
                        events.send(Event::Film(film));
                    }
                });
            }
        }
    }

    /// The picture of a film has come from the server. The other person gets it from here.
    pub(super) fn has_film(&self, film: &Film) {
        if self.stage != Stage::Call {
            return;
        }
        let Film {
            name,
            title,
            picture,
        } = film;
        chat::film(name, title, picture, true);
        self.say(&[&[FILM][..], &tube::pack(name, title, picture)].concat());
    }

    /// A third person has opened the link. The server has sent them away already.
    pub(super) fn has_knocked(&mut self) {
        if self.stage == Stage::Call && now() - self.knocked > KNOCK_MS {
            self.knocked = now();
            chat::announce("Someone else opened your link. They can’t get in: a call is for two.");
        }
    }

    // ---- Files ------------------------------------------------------------------------------

    /// The person has chosen, dropped or pasted files.
    pub(super) fn offer(&mut self, files: Vec<File>) {
        if self.stage != Stage::Call {
            return;
        }
        self.open_chat(true);
        for file in files {
            if let Some(note) = self.files.offer(file) {
                self.say(&note.pack());
            }
        }
    }

    fn hear_about_file(&mut self, note: Note) {
        let is_offer = matches!(note, Note::Offer { .. });
        if let Some(answer) = self.files.hear(note) {
            self.say(&answer.pack());
        } else if is_offer {
            // It needs an answer, so it must not hide behind a button.
            self.open_chat(true);
        }
        self.send_files();
    }

    /// Reads the next part of a file, if there is room for it.
    pub(super) fn send_files(&mut self) {
        if let Some(call) = self.call.as_ref().filter(|call| call.takes_files()) {
            self.files.go_on(&self.events, call.queued());
        }
    }

    /// A part of a file was read.
    pub(super) fn has_read(&mut self, id: u32, at: u64, bytes: Option<Vec<u8>>) {
        match self.files.has_read(id, at, bytes) {
            Ok(pieces) => {
                for piece in pieces {
                    self.keys.order(&Order::Give(piece));
                }
            }
            Err(note) => self.say(&note.pack()),
        }
        self.send_files();
    }

    /// Once a second: pieces that got lost are asked for again. The senses are told again too, because
    /// at the start of a call, the other side may not have its key yet.
    pub(super) fn second_of_talk(&mut self) {
        self.tell_senses();
        for note in self.files.second() {
            self.say(&note.pack());
        }
        self.send_files();
    }
}

/// Saves a file that has arrived.
async fn save(name: &str, content: &Blob) {
    if phone::is_app() {
        let done = phone::save(name, content).await;
        chat::tell(if done {
            "Saved in your downloads."
        } else {
            "tailzap can’t save this here."
        });
        return;
    }
    let download = || -> Result<String> {
        let address = Url::create_object_url_with_blob(content)?;
        let link: HtmlAnchorElement = make("a", "", "")?.unchecked_into();
        link.set_href(&address);
        link.set_download(name);
        by_id::<Element>("talk").append_child(&link)?;
        link.click();
        link.remove();
        Ok(address)
    };
    if let Ok(address) = download() {
        // The browser still needs it for a moment.
        spawn_local(async move {
            sleep(60_000).await;
            let _ = Url::revoke_object_url(&address);
        });
    }
}

/// The switch for still pictures shows what it is set to.
pub(super) fn show_calm() {
    let calm = settings::is_calm();
    page("calm", if calm { "yes" } else { "no" });
    let label = if calm {
        "Let splashes move"
    } else {
        "Show splashes as still pictures"
    };
    press("calm", calm, "i-moves", label);
}

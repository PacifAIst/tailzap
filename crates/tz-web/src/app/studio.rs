// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! The own picture and sound: camera, microphone, things to wear, backgrounds and voices.

use std::rc::Rc;

use tz_fx::{Backdrop, Item};
use tz_wire::face::Skill;
use tz_wire::voice::Voice;
use wasm_bindgen_futures::spawn_local;
use web_sys::{HtmlVideoElement, MediaStream};

use super::{App, DEAF_MS, Stage, own};
use crate::booth::Booth;
use crate::call::{self, Own};
use crate::dom::{Result, by_id, has, is_touch, now, page, press, set, show, sleep, style, window};
use crate::event::Event;
use crate::language::{Say, say, tell};
use crate::media::{self, Picture, Problem};
use crate::mirror::{self, Mirror};
use crate::phone::{self, Busy};
use crate::settings;
use crate::splash::Splashes;
use crate::tray;

const LOADING: Say = say!("Loading. Only the first time takes a moment.");
const DARK: Say = say!("Your camera is off. This shows once you turn it on.");
const HIDDEN: Say = say!("Your background doesn’t work here, so your camera is off.");
/// What the trays say when all is well.
const PLACES: Say = say!("Your real room is never sent while one of these is on.");
const VOICES: Say = say!("Just for fun. It doesn’t hide who you are.");

/// The number at the end of a button's name.
pub(super) fn number(name: &str, start: &str) -> Option<u8> {
    name.strip_prefix(start)?.parse().ok()
}

impl App {
    /// Buttons for the own picture and sound. Returns whether this was one.
    pub(super) async fn act_in_studio(&mut self, name: &str) -> bool {
        match name {
            "mic" => self.mute(!self.muted),
            "camera" => {
                let dark = !self.dark;
                self.want_dark(dark);
                if !dark && self.is_stuck() {
                    // They have read that the background doesn't work, and want to be seen anyway.
                    self.hides = false;
                }
                self.darken(dark).await;
            }
            "flip" => {
                if !self.dark {
                    self.front = !self.front;
                    self.want_picture().await;
                }
            }
            "wear" => self.open_closet(),
            "undress" => self.change_clothes(None).await,
            "place" => self.open_places(),
            "home-again" => self.stand_before(None).await,
            "voice" => {
                tray::toggle("voices");
            }
            "own-voice" => self.choose_voice(None).await,
            _ => {
                if let Some(item) = number(name, "wear-").and_then(Item::from_number) {
                    self.change_clothes(Some(item)).await;
                } else if let Some(place) = number(name, "place-").and_then(Backdrop::from_number) {
                    // The same one again takes it away.
                    let on = self.mirror.as_ref().and_then(Mirror::backdrop) == Some(place);
                    self.stand_before((!on).then_some(place)).await;
                } else if let Some(voice) = number(name, "voice-").and_then(Voice::from_number) {
                    let on = self.voice == Some(voice);
                    self.choose_voice((!on).then_some(voice)).await;
                } else {
                    return false;
                }
            }
        }
        true
    }

    /// What goes out to the other person.
    pub(super) fn own(&self) -> Own<'_> {
        own(self.media.as_ref(), self.hides)
    }

    /// The person wants their room hidden, but that doesn't work here.
    pub(super) fn is_stuck(&self) -> bool {
        self.hides && self.mirror.as_ref().and_then(Mirror::backdrop).is_none()
    }

    // ---- Microphone and camera --------------------------------------------------------------

    pub(super) fn mute(&mut self, muted: bool) {
        self.muted = muted;
        if let Some(track) = self.media.as_ref().and_then(|media| media.sound.as_ref()) {
            track.set_enabled(!muted);
        }
        let label = if muted { say!("Unmute") } else { say!("Mute") };
        press("mic", muted, "i-mic", label);
        self.tell_senses();
    }

    /// The button of the microphone shows how loud this person is. So everybody can see whether the
    /// microphone works, without asking the other one.
    pub(super) fn listen_to_myself(&mut self) {
        let Some(call) = &self.call else { return };
        self.unheard = Some(now());
        let (connection, events, number) =
            (call.connection(), self.events.clone(), self.call_number);
        let still = Rc::clone(&self.speaking);
        still.set(number);
        spawn_local(async move {
            while still.get() == number {
                events.send(Event::Own(call::own_loudness(&connection).await));
                sleep(220).await;
            }
        });
    }

    pub(super) fn has_spoken(&mut self, level: Option<f64>) {
        let Some(level) = level else { return };
        style(&by_id("mic"), "--voice", &format!("{level:.2}"));
        if level > 0.0 || self.muted {
            self.unheard = (level <= 0.0).then(now);
            if std::mem::take(&mut self.deaf) {
                self.note();
            }
        } else if self.unheard.is_some_and(|since| now() - since > DEAF_MS) && !self.deaf {
            self.deaf = true;
            self.note();
        }
    }

    /// The person has decided about the camera. That holds until they decide again.
    pub(super) fn want_dark(&mut self, dark: bool) {
        self.start_dark = dark;
        settings::keep_dark(dark);
    }

    pub(super) fn show_camera_button(&mut self, dark: bool) {
        self.dark = dark;
        let label = if dark {
            say!("Turn camera on")
        } else {
            say!("Turn camera off")
        };
        press("camera", dark, "i-camera", label);
        show("flip", !dark && is_touch());
    }

    /// Switches the camera off for real, light included, or on again.
    pub(super) async fn darken(&mut self, dark: bool) {
        self.show_camera_button(dark);
        self.warn(None);
        if !dark {
            return self.want_picture().await;
        }
        self.drop_picture().await;
        page("camera", "off");
        self.tell_senses();
    }

    async fn drop_picture(&mut self) {
        if let Some(call) = &self.call {
            call.show(None).await;
        }
        if let Some(media) = &mut self.media {
            media.picture = None;
            media.dressed = None;
        }
        if let Some(mirror) = &self.mirror {
            mirror.stop();
        }
    }

    /// Phones can't use two cameras at once, so the old one goes off first.
    async fn want_picture(&mut self) {
        self.drop_picture().await;
        let (events, front) = (self.events.clone(), self.front);
        spawn_local(async move { events.send(Event::Picture(media::picture(front).await)) });
    }

    pub(super) async fn has_picture(&mut self, answer: Result<Picture, Problem>) {
        let Some(media) = &mut self.media else {
            return;
        };
        if self.dark {
            return;
        }
        match answer {
            Ok(picture) => media.picture = Some(picture),
            Err(problem) => {
                self.show_camera_button(true);
                page("camera", "off");
                self.tell_senses();
                return self.warn(no_camera(problem));
            }
        }
        self.dress();
        self.show_picture().await;
        self.tell_senses();
        // Android has to know that the camera is used too.
        phone::busy(if self.stage == Stage::Call {
            Busy::Call
        } else {
            Busy::Waiting
        });
    }

    pub(super) fn show_me(&self) {
        let shown = self.own().picture;
        page("camera", if shown.is_some() { "on" } else { "off" });
        let Some(track) = shown else { return };
        let picture = self.media.as_ref().and_then(|media| media.picture.as_ref());
        let front = picture.is_some_and(|picture| picture.front);
        page("mirror", if front { "yes" } else { "no" });
        if let Ok(stream) = MediaStream::new() {
            stream.add_track(track);
            by_id::<HtmlVideoElement>("me").set_src_object(Some(&stream));
        }
    }

    /// Gives both people the picture that they should see now.
    async fn show_picture(&self) {
        if let Some(call) = &self.call {
            call.show(self.own().picture).await;
        }
        self.show_me();
    }

    // ---- The changed picture ----------------------------------------------------------------

    /// Everything that is drawn in 3D over the picture, and the pictures on the buttons.
    pub(super) fn prepare_splashes(&mut self) -> &Splashes {
        self.splashes.get_or_insert_with(Splashes::new)
    }

    /// Hides the buttons that can't do anything in this browser, and puts up the background of the
    /// last call before the camera is on. Returns whether the camera may go on.
    pub(super) fn prepare_mirror(&mut self) -> bool {
        let draws = self.prepare_splashes().can_draw();
        show("wear", draws);
        show("place", draws);
        show("voice", has(&window(), "AudioWorkletNode"));
        let Some(last) = settings::backdrop().and_then(Backdrop::from_number) else {
            return true;
        };
        self.hides = true;
        let Some(mirror) = self.mirror().filter(|_| draws) else {
            self.warn(HIDDEN);
            return false;
        };
        if mirror.backdrop().is_none() {
            mirror.learn(Skill::Person);
            mirror.stand_before(Some(last));
            self.show_places();
            tell("places-note", LOADING);
        }
        true
    }

    fn mirror(&mut self) -> Option<&Mirror> {
        if self.mirror.is_none() {
            self.mirror = Mirror::new(&self.events).ok();
        }
        self.mirror.as_ref()
    }

    /// Opens the tray for something that the tracker has to learn first.
    fn open_tray(&mut self, name: &str, skill: Skill, ready: Option<Say>) {
        if !tray::toggle(name) {
            return;
        }
        let ready = if self.dark { Some(DARK) } else { ready };
        let note = match self.mirror() {
            Some(mirror) if mirror.can(skill) => ready,
            Some(mirror) => {
                mirror.learn(skill);
                Some(LOADING)
            }
            None => Some(say!("This browser can’t draw these.")),
        };
        tell(&format!("{name}-note"), note);
    }

    fn open_closet(&mut self) {
        self.open_tray("closet", Skill::Face, None);
        self.prepare_splashes().prepare_items();
    }

    fn open_places(&mut self) {
        self.open_tray("places", Skill::Person, Some(PLACES));
    }

    /// Puts one thing on or off, or takes everything off.
    async fn change_clothes(&mut self, item: Option<Item>) {
        let Some(mirror) = &self.mirror else { return };
        match item {
            Some(item) => mirror.change(item),
            None => mirror.undress(),
        }
        // Marks the buttons of everything that is worn.
        for item in Item::ALL {
            let id = format!("wear-{}", item as u8);
            tick(&id, mirror.wears(item));
        }
        let worn = mirror.wears_something();
        show("undress", worn);
        if !worn {
            self.warn(None);
        }
        self.look_again().await;
    }

    /// Chooses what is behind the person.
    async fn stand_before(&mut self, place: Option<Backdrop>) {
        let Some(mirror) = &self.mirror else { return };
        mirror.stand_before(place);
        self.hides = place.is_some();
        settings::keep_backdrop(place.map(|place| place as u8));
        self.show_places();
        self.look_again().await;
    }

    /// Marks the button of the background that is on.
    fn show_places(&self) {
        let on = self.mirror.as_ref().and_then(Mirror::backdrop);
        for place in Backdrop::ALL {
            tick(&format!("place-{}", place as u8), on == Some(place));
        }
        show("home-again", on.is_some());
    }

    /// Something was put on or taken off.
    async fn look_again(&mut self) {
        let Some(mirror) = &self.mirror else { return };
        if mirror.is_empty() {
            mirror.stop();
            if let Some(media) = &mut self.media {
                media.dressed = None;
            }
        } else {
            self.dress();
        }
        self.show_picture().await;
    }

    /// Sends the camera's pictures through the mirror, if there is something to change.
    pub(super) fn dress(&self) {
        let picture = self.media.as_ref().and_then(|media| media.picture.as_ref());
        if let (Some(mirror), Some(picture)) = (&self.mirror, picture)
            && !mirror.is_empty()
            && !mirror.is_running()
        {
            mirror.start(&picture.track);
        }
    }

    /// Browsers stop drawing in the background. So while the person looks at something else, the
    /// camera's own picture goes out, unless a background hides the room. Then the last picture stays.
    pub(super) async fn show_plain(&mut self, plain: bool) {
        let running = self.mirror.as_ref().filter(|mirror| mirror.is_running());
        let (Some(mirror), Some(media)) = (running, &mut self.media) else {
            return;
        };
        if mirror.backdrop().is_none() {
            media.dressed = (!plain).then(|| mirror.track());
            self.show_picture().await;
        }
    }

    pub(super) async fn mirror_news(&mut self, news: mirror::News) {
        use mirror::News;
        match news {
            News::Learned(Skill::Face) => {
                tell("closet-note", self.dark.then_some(DARK));
            }
            News::Learned(Skill::Person) => {
                tell("places-note", if self.dark { DARK } else { PLACES });
            }
            News::Dressed => {
                let on = self.mirror.as_ref().filter(|mirror| !mirror.is_empty());
                if let (Some(mirror), Some(media)) = (on, &mut self.media)
                    && media.picture.is_some()
                {
                    media.dressed = Some(mirror.track());
                    self.show_picture().await;
                    self.tell_senses();
                }
            }
            // The other camera rarely shows the person who holds the phone.
            News::Face(seen) if seen || self.front => {
                self.warn((!seen).then_some(say!("tailzap can’t see your face")));
            }
            News::Face(_) => {}
            // Once more, with the same things. If that doesn't last, it doesn't work here.
            News::Lost if now() - self.renewed > 10_000.0 => {
                self.renewed = now();
                let old = self.mirror.take();
                let Some(old) = old.map(|old| (old.outfit(), old.backdrop())) else {
                    return;
                };
                if let Some(media) = &mut self.media {
                    media.dressed = None;
                }
                let Some(new) = self.mirror() else {
                    return self.events.send(Event::Mirror(News::Broken));
                };
                let (outfit, place) = old;
                if !outfit.is_empty() {
                    new.learn(Skill::Face);
                }
                for item in outfit {
                    new.change(item);
                }
                if place.is_some() {
                    new.learn(Skill::Person);
                    new.stand_before(place);
                }
                self.look_again().await;
            }
            News::Broken | News::Lost => {
                self.mirror = None;
                self.show_places();
                for item in Item::ALL {
                    tick(&format!("wear-{}", item as u8), false);
                }
                show("undress", false);
                for note in ["closet-note", "places-note"] {
                    tell(
                        note,
                        say!("This did not load. Update your browser, or try again later."),
                    );
                }
                if self.hides {
                    self.darken(true).await;
                    self.warn(HIDDEN);
                } else {
                    if let Some(media) = &mut self.media {
                        media.dressed = None;
                    }
                    self.show_picture().await;
                }
            }
        }
    }

    // ---- The changed voice ------------------------------------------------------------------

    async fn choose_voice(&mut self, voice: Option<Voice>) {
        self.voice = voice;
        self.show_voices();
        if voice.is_none() {
            if let Some(booth) = &self.booth {
                booth.rest();
            }
            if let Some(media) = &mut self.media {
                media.voiced = None;
            }
            self.send_voice().await;
        } else if self.booth.is_some() {
            self.take_voice();
            self.send_voice().await;
        } else if !std::mem::replace(&mut self.opening, true) {
            tell("voices-note", LOADING);
            let events = self.events.clone();
            spawn_local(async move { events.send(Event::Booth(Booth::open().await.ok())) });
        }
    }

    pub(super) async fn has_booth(&mut self, booth: Option<Booth>) {
        self.opening = false;
        if booth.is_none() {
            self.voice = None;
            self.show_voices();
            return tell("voices-note", say!("This browser can’t change voices."));
        }
        self.booth = booth;
        tell("voices-note", VOICES);
        self.take_voice();
        self.send_voice().await;
    }

    /// Lets the microphone speak through the chosen voice.
    pub(super) fn take_voice(&mut self) {
        let (Some(voice), Some(booth), Some(media)) = (self.voice, &self.booth, &mut self.media)
        else {
            return;
        };
        if let Some(sound) = &media.sound {
            media.voiced = booth.speak(voice, sound).ok();
            self.asleep = 0;
        }
    }

    async fn send_voice(&self) {
        if let Some(call) = &self.call {
            call.speak(self.own().sound).await;
        }
    }

    /// Phones sometimes stop the sound booth. Then it is better to be heard with the own voice than
    /// not at all.
    pub(super) async fn watch_voice(&mut self) {
        let voiced = self
            .media
            .as_ref()
            .is_some_and(|media| media.voiced.is_some());
        let Some(booth) = self.booth.as_ref().filter(|_| voiced) else {
            return;
        };
        if booth.is_awake() {
            self.asleep = 0;
            return;
        }
        booth.wake();
        self.asleep += 1;
        if self.asleep > 3 {
            self.choose_voice(None).await;
            self.warn(say!(
                "Your browser stopped the voice. They hear your own one now."
            ));
        }
    }

    fn show_voices(&self) {
        for voice in Voice::ALL {
            tick(&format!("voice-{}", voice as u8), self.voice == Some(voice));
        }
        show("own-voice", self.voice.is_some());
    }
}

/// Why there is no picture.
pub(super) fn no_camera(problem: Problem) -> Say {
    match problem {
        Problem::Blocked if phone::is_app() => say!("Android doesn’t let tailzap use the camera."),
        Problem::Blocked => say!("Your browser blocks the camera. Allow it in the site settings."),
        Problem::Missing => say!("There is no camera here."),
        Problem::Busy => say!("Another program is using your camera."),
    }
}

fn tick(id: &str, on: bool) {
    set(id, "aria-pressed", if on { "true" } else { "false" });
}

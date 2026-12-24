//! The page as a whole: what happens after a tap, a message or a lost connection.
//!
//! This file is about getting together and staying together. `studio` changes the own picture and
//! sound, and `talk` is what the two people do with each other: messages, files, splashes and zaps.

mod studio;
mod talk;

use std::cell::Cell;
use std::rc::Rc;

use futures_util::StreamExt as _;
use tz_crypto::{Entropy as _, LinkError, LinkSecret, SystemEntropy};
use tz_wire::keys::{Order, Report};
use tz_wire::room::closed;
use tz_wire::voice::Voice;
use wasm_bindgen::prelude::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::spawn_local;
use web_sys::{
    Element, File, FileList, HtmlElement, HtmlInputElement, HtmlVideoElement, ResizeObserver,
    RtcPeerConnectionState, RtcSdpType, ShareData, WakeLockType,
};

use crate::booth::Booth;
use crate::call::{self, Call, Own};
use crate::dom::{
    Listener, Result, by_id, close_dialogs, document, has, is_open, is_touch, now, open_dialog,
    page, play, set, set_text, show, sleep, style, wait, window,
};
use crate::event::{Event, Events};
use crate::files::Files;
use crate::keys::Keys;
use crate::media::{self, Media, Problem};
use crate::mirror::Mirror;
use crate::over::Reason;
use crate::phone::{Busy, Way};
use crate::server::{self, Server};
use crate::settings::{self, Settings};
use crate::sound::Speaker;
use crate::splash::Splashes;
use crate::{chat, full, phone, qr, tail, tray, turn, zap};

/// Where the link is kept until the tab is closed, so that reloading the page doesn't lose it.
const LINK: &str = "tailzap.link";
const MINE: &str = "tailzap.mine";
const DEVICE: &str = "tailzap.device";

/// Say that it takes long, and give up.
const SLOW_MS: f64 = 10_000.0;
const GIVE_UP_MS: f64 = 30_000.0;
/// When nothing arrives for this long, the connection is lost.
const SILENCE_MS: f64 = 3_000.0;
/// After losing it: how often to look for a new way, and when to give up.
const REROUTE_AGAIN_MS: f64 = 6_000.0;
const LOST_MS: f64 = 60_000.0;
/// One offer needs about this long to do its work.
const OFFER_MS: f64 = 1_500.0;
/// Someone with the link could sit in between and try until both sides show the same security code.
/// That takes about a million tries, so a few are enough for bad luck and too few for that.
const MAX_TRIES: u32 = 8;

/// Two taps within this time are one double tap.
const DOUBLE_TAP_MS: f64 = 330.0;
/// Phones may cut the connections of a page that was in the background for longer than this.
const AWAY_MS: f64 = 10_000.0;
/// A microphone that has given nothing at all for this long doesn't work.
const DEAF_MS: f64 = 9_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Home,
    Join,
    /// Camera on, waiting for the other person or for the connection.
    Invite,
    Call,
    Over,
}

struct Link {
    secret: LinkSecret,
    /// Made here, not received.
    mine: bool,
}

#[allow(
    clippy::struct_excessive_bools,
    reason = "they are independent switches"
)]
struct App {
    events: Events,
    settings: Settings,
    keys: Keys,
    /// A random name for this tab, so that it can take back its place in the room.
    device: String,
    stage: Stage,
    link: Option<Link>,
    media: Option<Media>,
    server: Option<Server>,
    /// When to connect to the server again, and how often that has failed in a row.
    server_again: Option<f64>,
    server_failed: u32,
    server_number: u32,
    call: Option<Call>,
    call_number: u32,
    /// How many handshakes this link has seen.
    tries: u32,
    /// Since when both people are here, but not connected.
    connecting: Option<f64>,
    /// Since when the connection is lost, and when a new way was asked for last.
    lost: Option<f64>,
    asked: f64,
    /// When the last offer went out.
    offered: f64,
    /// Whether the browser has given up on the current way.
    failed: bool,
    /// The kind of network, if the browser tells: "wifi" or "cellular".
    network: Option<String>,
    has_key: bool,
    /// The number of the current key, and since when both sides use it.
    key_since: Option<f64>,
    key_number: u32,

    /// Whether the other person's microphone and camera are on.
    audible: bool,
    visible: bool,
    /// The 3D figures, and when this side and the other one sent the last one.
    splashes: Option<Splashes>,
    splashed: f64,
    surprised: f64,
    /// When this side and the other one zapped last.
    zapped: f64,
    struck: f64,
    /// When the other person took a picture, and when a third person knocked.
    pictured: f64,
    knocked: f64,
    speaker: Option<Speaker>,
    /// Splashes and zaps make no sound.
    quiet: bool,
    /// The person has just asked for another way out for the sound.
    turning: bool,
    files: Files,
    unread: u32,

    /// The person wants no camera, also in the next call.
    start_dark: bool,
    /// The person wants their room hidden. As long as this is set, the camera's own picture never
    /// leaves, whatever else goes wrong.
    hides: bool,
    muted: bool,
    dark: bool,
    front: bool,
    /// Something is wrong with the own picture or voice.
    trouble: &'static str,
    /// Changes the own picture, once the person has asked for that.
    mirror: Option<Mirror>,
    /// When the mirror had to be made again.
    renewed: f64,
    /// Changes the own voice, once the person has asked for that.
    booth: Option<Booth>,
    voice: Option<Voice>,
    /// The voices are being loaded.
    opening: bool,
    /// For how many seconds the browser has stopped the changed voice.
    asleep: u32,
    /// Whether anybody still wants to know how loud the other person is.
    listening: Rc<Cell<bool>>,
    /// In which call this person's own loudness is measured.
    speaking: Rc<Cell<u32>>,
    /// Since when this person can speak, until the microphone has given the first sound.
    unheard: Option<f64>,
    /// The microphone gives nothing.
    deaf: bool,
}

/// Runs the page until it is closed.
pub async fn run() {
    phone::start();
    tail::start();
    if !supported() {
        return page("stage", "old");
    }
    if !window().is_secure_context() {
        return Reason::NoHttps.show();
    }
    let (events, mut inbox) = Events::new();
    let Ok(keys) = Keys::start(&events) else {
        return Reason::NoKeys.show();
    };
    listen(&events);
    let mut app = App::new(events, keys);
    if phone::is_app() && phone::server().is_empty() {
        ask_for_server();
    } else {
        app.arrive();
    }
    // The browsers inside some apps have no camera at all.
    if !has(&window().navigator(), "mediaDevices") {
        app.end(Reason::InsideApp);
    }

    // Nothing can happen before the encryption runs. Taps wait until then.
    let mut early = Vec::new();
    loop {
        match inbox.next().await {
            Some(Event::Keys(Report::Ready)) => break,
            Some(Event::KeysBroken) | None => return Reason::NoKeys.show(),
            Some(event) => early.push(event),
        }
    }
    for event in early {
        app.handle(event).await;
    }
    while let Some(event) = inbox.next().await {
        app.handle(event).await;
    }
}

/// Whether this browser lets a page encrypt frames.
fn supported() -> bool {
    [
        "RTCRtpScriptTransform",
        "RTCPeerConnection",
        "HTMLDialogElement",
    ]
    .iter()
    .all(|name| has(&window(), name))
}

/// Only in our app: asks who introduces the two people.
fn ask_for_server() {
    let server = phone::server();
    by_id::<HtmlInputElement>("server-name").set_value(&server);
    set_text("server-problem", "");
    show("server-back", !server.is_empty());
    page("stage", "server");
}

/// Turns taps, keys and changes of the page into events.
fn listen(events: &Events) {
    let send = events.clone();
    Listener::new(&document(), "click", move |event| {
        let target = event.unchecked_into::<web_sys::Event>().target();
        let button = target
            .and_then(|target| target.dyn_into::<Element>().ok())
            .and_then(|element| element.closest("[data-do]").ok()?);
        if let Some(name) = button.and_then(|button| button.get_attribute("data-do")) {
            send.send(Event::Do(name));
        }
    })
    .forever();
    let send = events.clone();
    Listener::new(&by_id("say"), "submit", move |event| {
        event.unchecked_into::<web_sys::Event>().prevent_default();
        let field: HtmlInputElement = by_id("say-text");
        send.send(Event::Typed(field.value()));
        field.set_value("");
    })
    .forever();
    let send = events.clone();
    Listener::new(&by_id("settings-form"), "submit", move |event| {
        event.unchecked_into::<web_sys::Event>().prevent_default();
        send.send(Event::Do("settings-save".to_owned()));
    })
    .forever();
    let send = events.clone();
    Listener::new(&by_id("paste-form"), "submit", move |event| {
        event.unchecked_into::<web_sys::Event>().prevent_default();
        send.send(Event::Do("paste-open".to_owned()));
    })
    .forever();
    let send = events.clone();
    Listener::new(&by_id("server-form"), "submit", move |event| {
        event.unchecked_into::<web_sys::Event>().prevent_default();
        send.send(Event::Do("server-use".to_owned()));
    })
    .forever();
    // Tap twice on the picture for hearts, once to close what is open.
    let (send, last) = (events.clone(), Cell::new(f64::MIN));
    Listener::new(&by_id("them"), "pointerup", move |_| {
        // On the whole screen, a tap shows the buttons, and the next one hides them again.
        if full::is_idle() {
            full::wake();
        } else if !tray::close() && is_touch() {
            full::rest();
        }
        if chat::is_open() && is_touch() {
            send.send(Event::Do("chat".to_owned()));
        }
        if now() - last.replace(now()) < DOUBLE_TAP_MS {
            last.set(f64::MIN);
            send.send(Event::Do("splash-0".to_owned()));
        }
    })
    .forever();
    let send = events.clone();
    Listener::new(&window(), "tailzap-back", move |_| {
        send.send(Event::Do("back".to_owned()));
    })
    .forever();
    let send = events.clone();
    Listener::new(&window(), "tailzap-sound", move |event| {
        let way = js_sys::Reflect::get(&event, &"detail".into());
        send.send(Event::Way(match way.ok().and_then(|way| way.as_f64()) {
            Some(0.0) => Way::Loud,
            Some(1.0) => Way::Ear,
            Some(2.0) => Way::Head,
            _ => Way::Free,
        }));
    })
    .forever();
    let send = events.clone();
    Listener::new(&window(), "hashchange", move |_| send.send(Event::Address)).forever();
    listen_for_files(events);
    follow_the_keyboard();
    fit_the_pictures();
    full::start();

    let (send, left) = (events.clone(), Cell::new(0.0));
    Listener::new(&document(), "visibilitychange", move |_| {
        if document().hidden() {
            left.set(now());
            send.send(Event::Away);
        } else {
            send.send(Event::Back(now() - left.get()));
        }
    })
    .forever();
    // A slip of the finger must not end a call.
    Listener::new(&window(), "beforeunload", |event| {
        let stage = document()
            .body()
            .and_then(|body| body.get_attribute("data-stage"));
        if stage.as_deref() == Some("call") {
            event.unchecked_into::<web_sys::Event>().prevent_default();
        }
    })
    .forever();
}

/// Files come from the button, or are dropped or pasted onto the page.
fn listen_for_files(events: &Events) {
    let send = |events: &Events, list: Option<FileList>| {
        let list = list.map_or_else(Vec::new, |list| {
            (0..list.length())
                .filter_map(|at| list.item(at))
                .collect::<Vec<File>>()
        });
        if !list.is_empty() {
            events.send(Event::Files(list));
        }
    };
    let picked = events.clone();
    Listener::new(&by_id("files"), "change", move |_| {
        let field: HtmlInputElement = by_id("files");
        send(&picked, field.files());
        // The same file again is another choice.
        field.set_value("");
    })
    .forever();
    // Without this, a browser would open the file in place of the call.
    Listener::new(&document(), "dragover", |event| {
        event.unchecked_into::<web_sys::Event>().prevent_default();
    })
    .forever();
    let dropped = events.clone();
    Listener::new(&document(), "drop", move |event| {
        let event = event.unchecked_into::<web_sys::DragEvent>();
        event.prevent_default();
        send(
            &dropped,
            event.data_transfer().and_then(|data| data.files()),
        );
    })
    .forever();
    let pasted = events.clone();
    Listener::new(&document(), "paste", move |event| {
        let event = event.unchecked_into::<web_sys::ClipboardEvent>();
        let files = event.clipboard_data().and_then(|data| data.files());
        send(&pasted, files);
    })
    .forever();
}

/// Pictures fill their place. But a vertical one on a wide screen would only show a nose, so it's shown
/// as a whole.
fn fit(video: &HtmlVideoElement) {
    let shape = f64::from(video.video_height()) / f64::from(video.video_width().max(1));
    let place = f64::from(video.client_height()) / f64::from(video.client_width().max(1));
    // The part of its height that would remain. On the whole screen, people want to see more of it.
    let enough = if full::is_on() { 0.75 } else { 0.6 };
    let whole = place < enough * shape;
    let _ = video.set_attribute("data-fit", if whole { "whole" } else { "full" });
}

fn look_at_the_pictures() {
    for name in ["them", "me"] {
        fit(&by_id(name));
    }
}

/// Looks again whenever a picture or its place gets another shape.
fn fit_the_pictures() {
    let look = Closure::<dyn Fn()>::new(look_at_the_pictures);
    let observer = ResizeObserver::new(look.as_ref().unchecked_ref());
    for video in ["them", "me"].map(by_id::<HtmlVideoElement>) {
        if let Ok(observer) = &observer {
            observer.observe(&video);
        }
        let this = video.clone();
        Listener::new(&video, "resize", move |_| fit(&this)).forever();
    }
    look.forget();
}

/// On iPhones, the keyboard covers the page instead of making it smaller.
fn follow_the_keyboard() {
    let Some(view) = window().visual_viewport() else {
        return;
    };
    let this = view.clone();
    Listener::new(&view, "resize", move |_| {
        let all = window().inner_height().ok().and_then(|high| high.as_f64());
        let hidden = all.unwrap_or_default() - this.height() * this.scale();
        let root = document().document_element();
        if let Some(root) = root.and_then(|root| root.dyn_into::<HtmlElement>().ok()) {
            // Small differences are bars of the browser.
            let hidden = if hidden > 90.0 { hidden } else { 0.0 };
            style(&root, "--keyboard", &format!("{hidden:.0}px"));
        }
    })
    .forever();
}

impl App {
    fn new(events: Events, keys: Keys) -> Self {
        Self {
            events,
            settings: Settings::load(),
            keys,
            device: device(),
            stage: Stage::Home,
            link: None,
            media: None,
            server: None,
            server_again: None,
            server_failed: 0,
            server_number: 0,
            call: None,
            call_number: 0,
            tries: 0,
            connecting: None,
            lost: None,
            asked: 0.0,
            offered: 0.0,
            failed: false,
            network: None,
            has_key: false,
            key_since: None,
            key_number: 0,
            audible: true,
            visible: true,
            splashes: None,
            splashed: f64::MIN,
            surprised: f64::MIN,
            zapped: f64::MIN,
            struck: f64::MIN,
            pictured: f64::MIN,
            knocked: f64::MIN,
            speaker: None,
            quiet: settings::is_quiet(),
            turning: false,
            files: Files::default(),
            unread: 0,
            start_dark: settings::is_dark(),
            hides: settings::backdrop().is_some(),
            muted: false,
            dark: false,
            front: true,
            trouble: "",
            mirror: None,
            renewed: f64::MIN,
            booth: None,
            voice: None,
            opening: false,
            asleep: 0,
            listening: Rc::default(),
            speaking: Rc::default(),
            unheard: None,
            deaf: false,
        }
    }

    async fn handle(&mut self, event: Event) {
        match event {
            Event::Do(name) => self.act(&name).await,
            Event::Typed(text) => self.type_text(text.trim()),
            Event::Address => self.arrive(),
            Event::Pasted(text) => has_pasted(text.as_deref()),
            Event::Away => self.show_plain(true).await,
            Event::Back(away) => {
                self.show_plain(false).await;
                if let Some(booth) = &self.booth {
                    booth.wake();
                }
                if away > AWAY_MS && self.server.is_some() {
                    self.connect();
                }
            }

            Event::Media(answer) => self.has_media(answer),
            Event::Picture(answer) => self.has_picture(answer).await,
            Event::Keys(report) => self.report(report).await,
            Event::KeysBroken => self.end(Reason::NoKeys),
            Event::Server(number, news) if number == self.server_number => {
                self.server_news(news).await;
            }
            Event::Call(number, news) if number == self.call_number => self.call_news(news),
            Event::Server(..) | Event::Call(..) => {}
            Event::Mirror(news) => self.mirror_news(news).await,
            Event::Booth(booth) => self.has_booth(booth).await,
            Event::Files(files) => self.offer(files),
            Event::Read(id, at, bytes) => self.has_read(id, at, bytes),
            Event::Loud(level) => {
                style(&by_id("them-dark"), "--loud", &format!("{level:.2}"));
            }
            Event::Own(level) => self.has_spoken(level),
            Event::Way(way) => self.show_way(way),
            Event::Film(film) => self.has_film(&film),
            Event::TurnTested(result) => {
                set_text("test-result", result);
            }
        }
    }

    // ---- Links ------------------------------------------------------------------------------

    /// The page was opened, or another link was opened in this tab.
    fn arrive(&mut self) {
        let place = window().location();
        let fragment = place.hash().unwrap_or_default();
        let fragment = fragment.trim_start_matches('#');
        if fragment.is_empty() {
            match Self::kept_link() {
                Some(link) if link.mine => {
                    self.link = Some(link);
                    self.enter();
                }
                Some(link) => {
                    self.link = Some(link);
                    self.go(Stage::Join);
                }
                None if self.stage == Stage::Home => self.go(Stage::Home),
                None => {}
            }
            return;
        }
        // The secret must not stay in the address bar, where others could see or copy it.
        let clean = place.pathname().unwrap_or_else(|_| "/".to_owned());
        if let Ok(history) = window().history() {
            let _ = history.replace_state_with_url(&JsValue::NULL, "", Some(&clean));
        }
        self.leave();
        // The page behind a window has changed, so nobody would notice.
        close_dialogs();
        match LinkSecret::from_fragment(fragment) {
            Ok(secret) => {
                self.keep_link(Link {
                    secret,
                    mine: false,
                });
                self.go(Stage::Join);
            }
            Err(LinkError::Damaged) => self.end(Reason::Damaged),
            Err(LinkError::Newer) => self.end(Reason::Newer),
        }
    }

    fn kept_link() -> Option<Link> {
        let place = settings::session()?;
        let secret = LinkSecret::from_fragment(&place.get_item(LINK).ok()??).ok()?;
        Some(Link {
            secret,
            mine: place.get_item(MINE).ok()?.is_some(),
        })
    }

    fn keep_link(&mut self, link: Link) {
        if let Some(place) = settings::session() {
            let _ = place.set_item(LINK, &link.secret.to_fragment());
            let _ = if link.mine {
                place.set_item(MINE, "1")
            } else {
                place.remove_item(MINE)
            };
        }
        self.tries = 0;
        self.link = Some(link);
    }

    fn forget_link(&mut self) {
        if let Some(place) = settings::session() {
            let _ = place.remove_item(LINK);
            let _ = place.remove_item(MINE);
        }
        self.link = None;
    }

    /// The whole address that the other person opens.
    fn address(&self) -> String {
        let place = window().location();
        let (origin, path) = (
            place.origin().unwrap_or_default(),
            place.pathname().unwrap_or_default(),
        );
        let secret = self
            .link
            .as_ref()
            .map(|link| link.secret.to_fragment())
            .unwrap_or_default();
        format!("{origin}{path}#{secret}")
    }

    // ---- Buttons ----------------------------------------------------------------------------

    async fn act(&mut self, name: &str) {
        match name {
            "start" | "start-dark" => {
                self.want_dark(name == "start-dark");
                if settings::notice_skipped() || !self.settings.turn.is_empty() {
                    self.invite();
                } else {
                    open_dialog("direct");
                }
            }
            "direct-ok" | "direct-settings" => {
                if by_id::<HtmlInputElement>("direct-skip").checked() {
                    settings::skip_notice();
                }
                close_dialogs();
                if name == "direct-ok" {
                    self.invite();
                } else {
                    self.open_settings();
                }
            }
            "join" | "join-dark" => {
                self.want_dark(name == "join-dark");
                self.enter();
            }
            "again" => self.enter(),
            "copy" => self.copy().await,
            "share" => self.share().await,
            "copy-invitation" => {
                copy(&self.address()).await;
                set_text("over-first", "Copied");
            }
            "leave" | "home" => self.go_home(),
            "end" => {
                self.say(&[talk::BYE]);
                // The goodbye needs a moment to leave.
                sleep(200).await;
                self.end(Reason::Ended);
            }
            "safety" => {
                open_dialog("safety");
                self.show_route().await;
            }
            "about" => {
                close_dialogs();
                open_dialog("about");
            }
            "close" => {
                close_dialogs();
            }
            "full" => {
                let on = !full::is_on();
                if on {
                    self.open_chat(false);
                }
                full::turn(on);
                look_at_the_pictures();
            }
            "back" => self.back(),
            "reload" => {
                let _ = window().location().reload();
            }
            _ if self.act_in_settings(name) => {}
            _ if self.act_in_studio(name).await => {}
            _ => self.act_in_talk(name).await,
        }
    }

    /// Buttons for the connection, and for what only the Android app has. Returns whether this was one.
    fn act_in_settings(&mut self, name: &str) -> bool {
        match name {
            "settings" => self.open_settings(),
            "settings-save" => match Settings::from_form() {
                Ok(settings) => {
                    self.settings = settings;
                    close_dialogs();
                }
                Err(problem) => set_text("settings-problem", problem),
            },
            "test" => match Settings::from_form() {
                Ok(settings) if settings.turn.is_empty() => {
                    set_text("test-result", "Enter a TURN server first.");
                }
                Ok(settings) => {
                    set_text("settings-problem", "");
                    set_text("test-result", "Testing");
                    let events = self.events.clone();
                    spawn_local(async move {
                        events.send(Event::TurnTested(turn::test(&settings).await));
                    });
                }
                Err(problem) => set_text("settings-problem", problem),
            },
            "paste" => {
                set_text("paste-problem", "");
                by_id::<HtmlInputElement>("paste-text").set_value("");
                open_dialog("paste");
            }
            "paste-clip" => {
                let events = self.events.clone();
                spawn_local(async move { events.send(Event::Pasted(clipboard().await)) });
            }
            "paste-open" => {
                let text = by_id::<HtmlInputElement>("paste-text").value();
                open_link(&text);
            }
            "permissions" => phone::permissions(),
            "server" => {
                close_dialogs();
                self.leave();
                ask_for_server();
            }
            "server-use" => {
                let typed = by_id::<HtmlInputElement>("server-name").value();
                let problem = if phone::use_server(typed.trim()) {
                    ""
                } else {
                    "This is not an address. It should look like tailzap.example.com."
                };
                set_text("server-problem", problem);
            }
            _ => return false,
        }
        true
    }

    fn go_home(&mut self) {
        self.leave();
        self.forget_link();
        self.go(Stage::Home);
    }

    /// Android's back button: closes whatever is open, and leaves the app when nothing is left.
    fn back(&mut self) {
        let place = document()
            .body()
            .and_then(|body| body.get_attribute("data-stage"));
        let asked_for_server = place.as_deref() == Some("server") && !phone::server().is_empty();
        if close_dialogs() || tray::close() {
            return;
        }
        if full::is_on() {
            return full::turn(false);
        }
        if chat::is_open() {
            self.open_chat(false);
        } else if asked_for_server
            || matches!(self.stage, Stage::Join | Stage::Invite | Stage::Over)
        {
            self.go_home();
        } else {
            phone::shrink();
        }
    }

    fn open_settings(&self) {
        self.settings.to_form();
        set_text("served", &phone::server());
        set_text("settings-problem", "");
        set_text("test-result", "");
        open_dialog("settings");
    }

    async fn copy(&self) {
        if !copy(&self.address()).await {
            // Old way: show and select the text, so that the person can copy it.
            show("share", false);
            by_id::<HtmlInputElement>("link").select();
            return;
        }
        set_text("copy", "Copied");
        sleep(1_600).await;
        set_text("copy", "Copy link");
    }

    async fn share(&self) {
        if phone::is_app() {
            phone::share(&self.address());
            return;
        }
        let data = ShareData::new();
        data.set_title("Video call on tailzap");
        data.set_url(&self.address());
        let _ = wait(window().navigator().share_with_data(&data)).await;
    }

    // ---- Getting together -------------------------------------------------------------------

    /// Makes a new link and waits for the other person.
    fn invite(&mut self) {
        self.leave();
        self.keep_link(Link {
            secret: LinkSecret::generate(&mut SystemEntropy),
            mine: true,
        });
        self.enter();
    }

    /// Switches the camera on and goes into the room.
    fn enter(&mut self) {
        let Some(link) = &self.link else {
            return self.go(Stage::Home);
        };
        let mine = link.mine;
        self.stop_call();
        self.go(Stage::Invite);
        show("invite-link", mine);
        if mine {
            let address = self.address();
            by_id::<HtmlInputElement>("link").set_value(&address);
            if let Some((path, size)) = qr::draw(&address) {
                set("qr", "viewBox", &format!("0 0 {size} {size}"));
                by_id::<Element>("qr").set_inner_html(&format!("<path d=\"{path}\"/>"));
            }
            show("share", phone::can_share() && is_touch());
        }
        if self.media.is_some() {
            return self.connect();
        }
        let picture = self.prepare_mirror() && !self.start_dark;
        self.show_camera_button(!picture);
        set_text(
            "status",
            if picture {
                "Allow the camera and the microphone"
            } else {
                "Allow the microphone"
            },
        );
        page("camera", if picture { "" } else { "off" });
        let events = self.events.clone();
        // The question can stay open for long. Other things must go on meanwhile.
        spawn_local(async move { events.send(Event::Media(media::open(picture).await)) });
    }

    fn has_media(&mut self, answer: Result<Media, Problem>) {
        // If the person has left meanwhile, the camera goes off again right here.
        if self.stage != Stage::Invite || self.media.is_some() {
            return;
        }
        match answer {
            Ok(mut media) => {
                if self.dark || self.is_stuck() {
                    media.picture = None;
                }
                self.show_camera_button(media.picture.is_none());
                self.media = Some(media);
                self.dress();
                self.show_me();
                self.take_voice();
                self.mute(self.muted);
                phone::busy(Busy::Waiting);
                self.connect();
            }
            Err(problem) => self.end(Reason::NoCamera(problem, self.start_dark)),
        }
    }

    /// Connects to the handshake server.
    fn connect(&mut self) {
        let Some(link) = &self.link else { return };
        self.server_again = None;
        self.server_number += 1;
        let room = link.secret.room_id();
        self.server = Server::enter(&self.events, self.server_number, &room, &self.device).ok();
        if self.server.is_none() {
            self.server_again = Some(now() + 2_000.0);
        }
        if self.stage == Stage::Invite {
            set_text("status", self.waiting());
        }
    }

    fn waiting(&self) -> &'static str {
        if phone::is_app() {
            "Waiting for the other person. You can look at other apps meanwhile."
        } else if self.link.as_ref().is_some_and(|link| link.mine) {
            "Waiting for them to open it. Keep this page open."
        } else {
            "Waiting for the other person. They need to have the page open too."
        }
    }

    async fn server_news(&mut self, news: server::News) {
        use server::News;
        match news {
            News::Open => self.server_failed = 0,
            News::First | News::Second if self.has_key => {
                // The server connection is back in the middle of a call. If the call itself is
                // lost, this is the moment to look for a new way.
                if self.lost.is_some() {
                    self.reroute().await;
                }
            }
            News::First => self.begin(true).await,
            News::Second => self.begin(false).await,
            News::Gone if !self.has_key => {
                self.stop_call();
                set_text("status", self.waiting());
            }
            News::Gone => {}
            News::Knock => self.has_knocked(),
            News::Message(message) => self.keys.order(&Order::FromServer(message)),
            News::Closed(code) => {
                self.server = None;
                match code {
                    closed::FULL => self.end(Reason::Full),
                    closed::REPLACED => self.end(Reason::Elsewhere),
                    closed::EXPIRED if !self.has_key => self.end(Reason::Expired),
                    _ => {
                        self.server_failed += 1;
                        if self.server_failed > 4 && !self.has_key {
                            return self.end(Reason::NoServer);
                        }
                        let pause = f64::from(1 << self.server_failed.min(5)) * 500.0;
                        let pause = if self.lost.is_some() { 1_000.0 } else { pause };
                        self.server_again = Some(now() + pause);
                    }
                }
            }
        }
    }

    /// Both people are here. Starts the handshake.
    async fn begin(&mut self, first: bool) {
        self.stop_call();
        self.tries += 1;
        if self.tries > MAX_TRIES {
            return self.end(Reason::Blocked);
        }
        let (Some(link), Some(_)) = (&self.link, &self.media) else {
            return;
        };
        self.call_number += 1;
        self.files = Files::new(first);
        self.keys.order(&Order::Begin {
            first,
            secret: *link.secret.as_bytes(),
        });
        let call = Call::new(&self.events, self.call_number, first, &self.settings);
        let Ok(mut call) = call else {
            return self.end(Reason::Blocked);
        };
        by_id::<HtmlVideoElement>("them").set_src_object(Some(&call.theirs));
        if first {
            match call.offer(&self.keys, self.own()).await {
                Ok(text) => self.keys.order(&Order::Details { number: 0, text }),
                Err(error) => return self.broken(&error),
            }
        }
        self.call = Some(call);
        self.connecting = Some(now());
        set("progress", "data-step", "1");
        set_text("status", "They’re here. Connecting");
    }

    async fn report(&mut self, report: Report) {
        match report {
            Report::Ready => {}
            Report::ToServer(message) => {
                if let Some(server) = &self.server {
                    server.send(&message);
                }
            }
            Report::ToChannel(message) => {
                if let Some(call) = &self.call {
                    call.send(&message);
                }
            }
            Report::ToFiles(piece) => {
                self.files.sealed(piece.len());
                if let Some(call) = &self.call {
                    call.send_piece(&piece);
                }
                self.send_files();
            }
            Report::Given(piece) => {
                if let Some(note) = self.files.take(&piece) {
                    self.say(&note.pack());
                }
            }
            Report::Details { number, text } => {
                let own = own(self.media.as_ref(), self.hides);
                let Some(call) = &mut self.call else {
                    return;
                };
                let done = if call.first {
                    // An answer to an offer that was taken back meanwhile is of no use.
                    if number != call.number {
                        return;
                    }
                    call.accept(RtcSdpType::Answer, &text).await
                } else {
                    let answer = call.answer(&text, &self.keys, own).await;
                    answer.map(|text| self.keys.order(&Order::Details { number, text }))
                };
                if let Err(error) = done {
                    return self.broken(&error);
                }
                if !self.has_key {
                    set("progress", "data-step", "2");
                }
            }
            Report::Address(address) => {
                if let Some(call) = &self.call {
                    call.add_address(&address).await;
                }
            }
            Report::Reroute => self.reroute().await,
            Report::NewKey { number, code } => {
                self.has_key = true;
                (self.key_number, self.key_since) = (number, Some(now()));
                set_text("code", &code);
                set_text("compare-code", &code);
                set_text("key-number", &number.to_string());
                self.show_key();
                page("key", if number % 2 == 1 { "1" } else { "0" });
                if number == 1 {
                    set("progress", "data-step", "3");
                    self.start_call();
                }
            }
            Report::Said(message) => self.hear(&message),
            Report::Refused => self.end(Reason::Unsafe),
            Report::Second => self.second().await,
        }
    }

    fn call_news(&mut self, news: call::News) {
        use call::News;
        match news {
            News::Address(address) => self.keys.order(&Order::Address(address)),
            News::State(RtcPeerConnectionState::Connected) => {
                self.connecting = None;
                self.failed = false;
                self.start_call();
            }
            News::State(RtcPeerConnectionState::Failed) => self.failed = true,
            News::Open => self.tell_senses(),
            News::Message(message) => self.keys.order(&Order::FromChannel(message)),
            News::Piece(piece) => self.keys.order(&Order::FromFiles(piece)),
            News::Room => self.send_files(),
            News::Closed if self.stage == Stage::Call => self.end(Reason::TheyEnded),
            News::State(_) | News::Closed => {}
        }
    }

    /// Shows the other person as soon as there is a key and a connection.
    fn start_call(&mut self) {
        let connected = self.call.as_ref().is_some_and(Call::is_connected);
        if self.stage != Stage::Invite || !self.has_key || !connected {
            return;
        }
        set("progress", "data-step", "4");
        self.tries = 0;
        self.go(Stage::Call);
        play(&by_id("them"));
        phone::busy(Busy::Call);
        self.show_quiet();
        talk::show_calm();
        self.listen_to_myself();
        if self.speaker.is_none() {
            self.speaker = Speaker::new().ok();
        }
        let splashes = self.prepare_splashes();
        splashes.prepare();
        show("splash", splashes.can_draw());
        // Without comparing the digits, nobody knows whether someone is in between. So ask once.
        show("compare", true);
        // Large screens have room for the chat.
        if !is_touch()
            && window()
                .match_media("(min-width: 1100px) and (min-height: 561px)")
                .ok()
                .flatten()
                .is_some_and(|wide| wide.matches())
        {
            self.open_chat(true);
        }
    }

    /// The browser refused something that should always work. In a call there is another chance a few
    /// seconds later.
    fn broken(&mut self, error: &JsValue) {
        web_sys::console::warn_2(&"tailzap could not connect:".into(), error);
        if self.stage != Stage::Call {
            self.end(Reason::Blocked);
        }
    }

    // ---- Every second -----------------------------------------------------------------------

    async fn second(&mut self) {
        let now = now();
        if self.server.as_mut().is_some_and(|server| !server.tick()) {
            self.server = None;
            self.server_again = Some(now);
        }
        if self.server_again.is_some_and(|time| now >= time) {
            self.connect();
        }
        if let (Stage::Invite, Some(since)) = (self.stage, self.connecting) {
            if now - since > GIVE_UP_MS {
                return self.end(Reason::Blocked);
            }
            if now - since > SLOW_MS {
                set_text("status", "Still trying. Some networks block direct calls.");
            }
            // The first try has failed. One more often helps.
            if self.failed && now - self.asked > REROUTE_AGAIN_MS {
                self.reroute().await;
            }
        }
        self.watch_voice().await;
        if let Some(speaker) = &self.speaker {
            speaker.rest();
        }
        if self.stage == Stage::Call {
            self.watch().await;
            self.show_key();
            self.second_of_talk();
            if is_open("safety") {
                self.show_route().await;
            }
        }
    }

    /// Notices when the call is lost, and looks for a new way.
    async fn watch(&mut self) {
        let Some(call) = &mut self.call else { return };
        let silent = call.silence().await > SILENCE_MS;
        let network = network();
        let moved = self.network.is_some() && network != self.network;
        self.network = network;
        if !silent && !moved {
            self.lost = None;
            return self.note();
        }
        let now = now();
        if self.lost.is_none() {
            // The connection to the server is probably gone too. As soon as a new one stands, the
            // server says that both are here, and that starts the search.
            (self.lost, self.asked) = (Some(now), now);
            self.connect();
        }
        if self.lost.is_some_and(|since| now - since > LOST_MS) {
            return self.end(Reason::Lost);
        }
        self.note();
        if now - self.asked > REROUTE_AGAIN_MS {
            self.reroute().await;
        }
    }

    /// Only the first side makes offers. The second side asks it to.
    async fn reroute(&mut self) {
        let Some(call) = &mut self.call else { return };
        let now = now();
        self.asked = now;
        if !call.first {
            return self.keys.order(&Order::Reroute);
        }
        // Both sides may ask at the same time.
        if now - self.offered < OFFER_MS {
            return;
        }
        self.offered = now;
        match call.reroute().await {
            Ok(text) => self.keys.order(&Order::Details {
                number: call.number,
                text,
            }),
            Err(error) => web_sys::console::warn_1(&error),
        }
    }

    /// The line at the top of the picture.
    fn note(&self) {
        let note = if self.lost.is_some() {
            "Looking for a new way"
        } else if !self.trouble.is_empty() {
            self.trouble
        } else if self
            .media
            .as_ref()
            .is_some_and(|media| media.sound.is_none())
        {
            "There is no microphone here, so they can’t hear you"
        } else if self.deaf && !self.muted {
            "Your microphone is silent. Is it switched on?"
        } else if !self.audible {
            "They are muted"
        } else {
            ""
        };
        set_text("call-note", note);
    }

    /// Something about the own picture or voice that the person should know. Nothing if all is well.
    fn warn(&mut self, trouble: &'static str) {
        self.trouble = trouble;
        self.note();
    }

    /// Which key protects the call, and how long it still does.
    fn show_key(&self) {
        let left = self
            .key_since
            .map_or(0.0, |since| 120.0 - (now() - since) / 1_000.0);
        let (number, left) = (self.key_number, left.max(0.0));
        let text = if left < 1.0 {
            format!("Key {number}, changing")
        } else {
            format!(
                "Key {number}, new in {:.0}:{:02.0}",
                (left / 60.0).floor(),
                (left % 60.0).floor()
            )
        };
        set_text("lock-note", &text);
    }

    async fn show_route(&self) {
        let Some(call) = &self.call else { return };
        if let Some(route) = call.route().await {
            set_text("dtls", &route.dtls);
            let words = if route.relayed {
                "Through your TURN server, which only sees encrypted data."
            } else {
                "Direct, from your device to theirs. No server in between."
            };
            set_text("route", words);
            let sent = route.sent.map(|[wide, high, speed]| {
                format!("{wide} by {high} points, {speed:.0} times per second.")
            });
            set_text("sent", sent.as_deref().unwrap_or("None at the moment."));
            let words = match route.steady {
                Some(true) => {
                    "All packets have the same size, so nobody can guess words from their length."
                }
                Some(false) => {
                    "This browser doesn’t make all packets the same size. What you say is still locked."
                }
                None => "Nothing is sent at the moment.",
            };
            set_text("steady", words);
        }
    }

    // ---- Changing the stage -----------------------------------------------------------------

    fn go(&mut self, stage: Stage) {
        self.stage = stage;
        let name = match stage {
            Stage::Home => "home",
            Stage::Join => "join",
            Stage::Invite => "invite",
            Stage::Call => "call",
            Stage::Over => return,
        };
        page("stage", name);
        if stage == Stage::Call {
            stay_awake();
        } else {
            chat::forget_files();
        }
    }

    fn stop_call(&mut self) {
        self.call = None;
        self.keys.order(&Order::End);
        self.has_key = false;
        self.connecting = None;
        self.lost = None;
        self.asked = 0.0;
        self.failed = false;
        (self.audible, self.visible) = (true, true);
        self.listening.set(false);
        self.speaking.set(0);
        (self.unheard, self.deaf) = (None, false);
        full::turn(false);
        set_text("lock-word", "Locked");
        self.key_since = None;
        self.network = None;
        self.files = Files::default();
        self.unread = 0;
        self.note();
        set("progress", "data-step", "0");
        show("them-dark", false);
        show("compare", false);
        page("swap", "no");
        page("struck", "");
        tray::close();
        page("key", "");
        chat::clear();
        zap::ready();
        (self.zapped, self.struck) = (f64::MIN, f64::MIN);
    }

    /// Ends everything: the call, the server connection and the camera.
    fn leave(&mut self) {
        self.stop_call();
        phone::busy(Busy::No);
        self.server = None;
        self.server_again = None;
        self.server_failed = 0;
        self.server_number += 1;
        self.media = None;
        // What was worn is put on again in the next call.
        if let Some(mirror) = &self.mirror {
            mirror.stop();
        }
        if let Some(booth) = &self.booth {
            booth.rest();
        }
        self.trouble = "";
        self.note();
        self.front = true;
        self.show_camera_button(false);
        by_id::<HtmlVideoElement>("me").set_src_object(None);
        by_id::<HtmlVideoElement>("them").set_src_object(None);
    }

    fn end(&mut self, reason: Reason) {
        let was_call = self.stage == Stage::Call;
        self.leave();
        close_dialogs();
        self.go(Stage::Over);
        reason.show();
        show("over-safe", was_call);
    }
}

/// The sound and the picture that the other person gets. While a background is on but not ready yet,
/// there is no picture: the real room must not be seen, not even for a moment.
fn own(media: Option<&Media>, hides: bool) -> Own<'_> {
    let picture = media.and_then(|media| {
        let picture = media.picture.as_ref()?;
        media
            .dressed
            .as_ref()
            .or((!hides).then_some(&picture.track))
    });
    Own {
        sound: media.and_then(Media::heard),
        picture,
    }
}

/// Opens a link that the person has pasted, if it is one of ours. The page notices by itself.
fn open_link(text: &str) {
    let text = text.trim();
    let opened = if phone::is_app() {
        phone::open(text)
    } else {
        text.split_whitespace().any(follow)
    };
    let problem = if opened {
        ""
    } else {
        "This is not a tailzap link."
    };
    set_text("paste-problem", problem);
}

/// The person has pressed "Paste the link".
fn has_pasted(text: Option<&str>) {
    match text.map(str::trim) {
        Some(text) if !text.is_empty() => {
            by_id::<HtmlInputElement>("paste-text").set_value(text);
            open_link(text);
        }
        Some(_) => set_text(
            "paste-problem",
            "There is nothing to paste. Copy the link first.",
        ),
        None => {
            set_text(
                "paste-problem",
                "Your browser doesn’t let tailzap paste. Please do it yourself, in the line above.",
            );
            let _ = by_id::<HtmlElement>("paste-text").focus();
        }
    }
}

/// In a browser: goes to the address of a call. It may be on another server.
fn follow(word: &str) -> bool {
    let Ok(address) = web_sys::Url::new(word) else {
        return false;
    };
    let secret = address.hash();
    let secret = secret.trim_start_matches('#');
    let place = window().location();
    let is_web = matches!(address.protocol().as_str(), "https:" | "http:");
    // A newer or a damaged link is ours too, and the page explains what is wrong with it.
    if !is_web || secret.is_empty() || LinkSecret::from_fragment(secret).is_err() {
        return false;
    }
    if place.origin().is_ok_and(|ours| ours == address.origin()) {
        place.set_hash(secret).is_ok()
    } else {
        place.set_href(word).is_ok()
    }
}

/// What is in the clipboard. Nothing if the browser or the person doesn't want that.
async fn clipboard() -> Option<String> {
    if phone::is_app() {
        return phone::paste();
    }
    let clipboard = window().navigator().clipboard();
    if !has(&clipboard, "readText") {
        return None;
    }
    wait(clipboard.read_text()).await.ok()?.as_string()
}

/// Puts text into the clipboard. Returns whether that worked.
async fn copy(text: &str) -> bool {
    phone::copy(text) || {
        let copied = window().navigator().clipboard().write_text(text);
        wait(copied).await.is_ok()
    }
}

/// "wifi" or "cellular". Only phones tell.
fn network() -> Option<String> {
    let network = js_sys::Reflect::get(&window().navigator(), &"connection".into()).ok()?;
    js_sys::Reflect::get(&network, &"type".into())
        .ok()?
        .as_string()
}

/// Keeps the screen of a phone on during the call. It ends by itself when the page is hidden.
fn stay_awake() {
    if has(&window().navigator(), "wakeLock") {
        let lock = window()
            .navigator()
            .wake_lock()
            .request(WakeLockType::Screen);
        spawn_local(async move {
            let _ = wait(lock.unchecked_into()).await;
        });
    }
}

/// The name of this tab in the room: 32 random hexadecimal digits, kept until the tab is closed.
fn device() -> String {
    let place = settings::session();
    let kept = place
        .as_ref()
        .and_then(|place| place.get_item(DEVICE).ok()?);
    if let Some(name) = kept.filter(|name| name.len() == 32) {
        return name;
    }
    let mut bytes = [0; 16];
    SystemEntropy.fill(&mut bytes);
    let name = u128::from_le_bytes(bytes);
    let name = format!("{name:032x}");
    if let Some(place) = place {
        let _ = place.set_item(DEVICE, &name);
    }
    name
}

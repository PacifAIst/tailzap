//! The page as a whole: what happens after a tap, a message or a lost connection.

use futures_util::StreamExt as _;
use tz_crypto::{Entropy as _, LinkError, LinkSecret, SystemEntropy};
use tz_fx::Item;
use tz_wire::keys::{Order, Report};
use tz_wire::room::closed;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::spawn_local;
use web_sys::{
    Element, HtmlButtonElement, HtmlInputElement, HtmlVideoElement, MediaStream,
    RtcPeerConnectionState, RtcSdpType, ShareData, WakeLockType,
};

use crate::call::{self, Call};
use crate::dom::{
    Listener, Result, by_id, close_dialogs, document, is_open, now, open_dialog, page, set,
    set_text, show, sleep, wait, window,
};
use crate::event::{Event, Events};
use crate::keys::Keys;
use crate::media::{self, Media, Picture, Problem};
use crate::over::Reason;
use crate::server::{self, Server};
use crate::settings::{self, Settings};
use crate::splash::Splashes;
use crate::wear::{self, Closet};
use crate::{qr, tail, tray, turn};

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

/// The first byte of what the two pages say to each other during a call.
const BYE: u8 = 1;
const TEXT: u8 = 2;
/// One more byte follows: 1 if the microphone is on, plus 2 if the camera is on.
const SENSES: u8 = 3;
/// One more byte follows: the number of the splash.
const SPLASH: u8 = 4;
/// Splashes that come faster than this are ignored, on both sides.
const SPLASH_MS: f64 = 300.0;
/// Two taps within this time are one double tap.
const DOUBLE_TAP_MS: f64 = 330.0;
/// Phones may cut the connections of a page that was in the background for longer than this.
const AWAY_MS: f64 = 10_000.0;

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
    /// Whether the other person's microphone is on.
    audible: bool,
    /// The 3D figures, and when this side and the other one sent the last one.
    splashes: Option<Splashes>,
    splashed: f64,
    surprised: f64,
    /// Splashes make no sound.
    quiet: bool,
    /// Things to wear, once the person has asked for them.
    closet: Option<Closet>,
    /// Something is worn, but there is no face.
    faceless: bool,
    muted: bool,
    dark: bool,
    front: bool,
}

/// Runs the page until it is closed.
pub async fn run() {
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
    app.arrive();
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

/// Whether an object of the browser has something of this name.
fn has(object: &JsValue, name: &str) -> bool {
    js_sys::Reflect::get(object, &name.into()).is_ok_and(|value| !value.is_undefined())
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
    // Tap twice on the picture for hearts, once to close the tray.
    let (send, last) = (events.clone(), std::cell::Cell::new(f64::MIN));
    Listener::new(&by_id("them"), "pointerup", move |_| {
        tray::close();
        if now() - last.replace(now()) < DOUBLE_TAP_MS {
            last.set(f64::MIN);
            send.send(Event::Do("splash-0".to_owned()));
        }
    })
    .forever();
    let send = events.clone();
    Listener::new(&window(), "hashchange", move |_| send.send(Event::Address)).forever();

    let (send, left) = (events.clone(), std::cell::Cell::new(0.0));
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
            audible: true,
            splashes: None,
            splashed: 0.0,
            surprised: 0.0,
            quiet: settings::is_quiet(),
            closet: None,
            faceless: false,
            muted: false,
            dark: false,
            front: true,
        }
    }

    async fn handle(&mut self, event: Event) {
        match event {
            Event::Do(name) => self.act(&name).await,
            Event::Typed(text) => self.type_text(text.trim()),
            Event::Address => self.arrive(),
            Event::Away => self.show_plain(true).await,
            Event::Back(away) => {
                self.show_plain(false).await;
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
            Event::Closet(news) => self.closet_news(news).await,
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
            "start" if settings::notice_skipped() || !self.settings.turn.is_empty() => {
                self.invite();
            }
            "start" => open_dialog("direct"),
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
            "join" | "again" => self.enter(),
            "copy" => self.copy().await,
            "share" => self.share().await,
            "copy-invitation" => {
                let _ = wait(window().navigator().clipboard().write_text(&self.address())).await;
                set_text("over-first", "Copied");
            }
            "leave" | "home" => {
                self.leave();
                self.forget_link();
                self.go(Stage::Home);
            }
            "end" => {
                self.say(&[BYE]);
                // The goodbye needs a moment to leave.
                sleep(200).await;
                self.end(Reason::Ended);
            }
            "safety" => {
                open_dialog("safety");
                self.show_route().await;
            }
            "about" => open_dialog("about"),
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
            "close" => close_dialogs(),
            "reload" => {
                let _ = window().location().reload();
            }
            _ => self.act_in_call(name).await,
        }
    }

    async fn act_in_call(&mut self, name: &str) {
        match name {
            "mic" => self.mute(!self.muted),
            "camera" => self.darken(!self.dark).await,
            "flip" if !self.dark => {
                self.front = !self.front;
                self.want_picture().await;
            }
            "swap" => {
                let swapped = document()
                    .body()
                    .and_then(|body| body.get_attribute("data-swap"));
                page(
                    "swap",
                    if swapped.as_deref() == Some("yes") {
                        "no"
                    } else {
                        "yes"
                    },
                );
            }
            "tray" => {
                tray::toggle("tray");
            }
            "wear" => self.open_closet(),
            "undress" => self.change_clothes(None).await,
            name if name.starts_with("wear-") => {
                let number = name["wear-".len()..].parse();
                if let Some(item) = number.ok().and_then(Item::from_number) {
                    self.change_clothes(Some(item)).await;
                }
            }
            "hush" => {
                self.quiet = !self.quiet;
                settings::keep_quiet(self.quiet);
                self.show_quiet();
            }
            name if name.starts_with("splash-") => {
                let number = name["splash-".len()..].parse();
                if let (Ok(number), true) = (number, now() - self.splashed > SPLASH_MS) {
                    self.splashed = now();
                    self.say(&[SPLASH, number]);
                    self.splash(number);
                }
            }
            _ => {}
        }
    }

    fn open_settings(&self) {
        self.settings.to_form();
        set_text("settings-problem", "");
        set_text("test-result", "");
        open_dialog("settings");
    }

    async fn copy(&self) {
        let copied = wait(window().navigator().clipboard().write_text(&self.address())).await;
        if copied.is_err() {
            // Old way: select the text, so that the person can copy it.
            by_id::<HtmlInputElement>("link").select();
            return;
        }
        set_text("copy", "Copied");
        sleep(1_600).await;
        set_text("copy", "Copy link");
    }

    async fn share(&self) {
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
            show("share", has(&window().navigator(), "share") && is_touch());
        }
        if self.media.is_some() {
            return self.connect();
        }
        set_text("status", "Allow the camera and the microphone");
        let events = self.events.clone();
        // The question can stay open for long. Other things must go on meanwhile.
        spawn_local(async move { events.send(Event::Media(media::open().await)) });
    }

    fn has_media(&mut self, answer: Result<Media, Problem>) {
        // If the person has left meanwhile, the camera goes off again right here.
        if self.stage != Stage::Invite || self.media.is_some() {
            return;
        }
        match answer {
            Ok(media) => {
                self.media = Some(media);
                self.dress();
                self.show_me();
                self.mute(self.muted);
                self.connect();
            }
            Err(problem) => self.end(Reason::NoCamera(problem)),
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
        if self.link.as_ref().is_some_and(|link| link.mine) {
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
        let (Some(link), Some(media)) = (&self.link, &self.media) else {
            return;
        };
        self.call_number += 1;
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
            match call.offer(&self.keys, media).await {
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
            Report::Details { number, text } => {
                let (Some(call), Some(media)) = (&mut self.call, &self.media) else {
                    return;
                };
                let done = if call.first {
                    // An answer to an offer that was taken back meanwhile is of no use.
                    if number != call.number {
                        return;
                    }
                    call.accept(RtcSdpType::Answer, &text).await
                } else {
                    let answer = call.answer(&text, &self.keys, media).await;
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
                set_text("code", &code);
                set_text("key-number", &number.to_string());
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
        let _ = by_id::<HtmlVideoElement>("them").play();
        show("flip", is_touch());
        self.show_quiet();
        let splashes = self.splashes.get_or_insert_with(Splashes::new);
        splashes.prepare();
        // Without 3D, a call is still a call.
        for button in ["splash", "wear"] {
            show(button, splashes.can_draw());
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
        if self.stage == Stage::Call {
            self.watch().await;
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
        let note = match (self.lost, self.audible) {
            (Some(_), _) => "Looking for a new way",
            (None, false) => "They are muted",
            (None, true) if self.faceless => "tailzap can’t see your face",
            (None, true) => "",
        };
        set_text("call-note", note);
    }

    // ---- During the call --------------------------------------------------------------------

    fn say(&self, message: &[u8]) {
        self.keys.order(&Order::Say(message.to_vec()));
    }

    /// Something from the other person.
    fn hear(&mut self, message: &[u8]) {
        match message.split_first() {
            Some((&BYE, _)) => self.end(Reason::TheyEnded),
            Some((&TEXT, text)) => {
                if let Ok(text) = std::str::from_utf8(text) {
                    float(text, false);
                }
            }
            Some((&SENSES, &[senses])) => {
                show("them-dark", senses & 2 == 0);
                self.audible = senses & 1 != 0;
                self.note();
            }
            Some((&SPLASH, &[number])) if now() - self.surprised > SPLASH_MS => {
                self.surprised = now();
                self.splash(number);
            }
            // From a newer version of tailzap.
            _ => {}
        }
    }

    fn splash(&self, number: u8) {
        if let (Stage::Call, Some(splashes)) = (self.stage, &self.splashes) {
            splashes.play(number, self.quiet);
        }
    }

    fn show_quiet(&self) {
        press(
            "hush",
            self.quiet,
            "i-sound",
            if self.quiet {
                "Turn splash sounds on"
            } else {
                "Turn splash sounds off"
            },
        );
    }

    fn type_text(&self, text: &str) {
        if !text.is_empty() && self.stage == Stage::Call {
            self.say(&[&[TEXT], text.as_bytes()].concat());
            float(text, true);
        }
    }

    fn tell_senses(&self) {
        let sound = self
            .media
            .as_ref()
            .is_some_and(|media| media.sound.is_some())
            && !self.muted;
        let picture = self
            .media
            .as_ref()
            .is_some_and(|media| media.picture.is_some());
        self.say(&[SENSES, u8::from(sound) + 2 * u8::from(picture)]);
    }

    fn mute(&mut self, muted: bool) {
        self.muted = muted;
        if let Some(track) = self.media.as_ref().and_then(|media| media.sound.as_ref()) {
            track.set_enabled(!muted);
        }
        press("mic", muted, "i-mic", if muted { "Unmute" } else { "Mute" });
        self.tell_senses();
    }

    /// Switches the camera off for real, light included, or on again.
    async fn darken(&mut self, dark: bool) {
        self.dark = dark;
        press(
            "camera",
            dark,
            "i-camera",
            if dark {
                "Turn camera on"
            } else {
                "Turn camera off"
            },
        );
        if !dark {
            return self.want_picture().await;
        }
        if let Some(call) = &self.call {
            call.show(None).await;
        }
        if let Some(media) = &mut self.media {
            media.picture = None;
        }
        if let Some(closet) = &self.closet {
            closet.stop();
        }
        self.see_face(true);
        page("camera", "off");
        self.tell_senses();
    }

    /// Phones can't use two cameras at once, so the old one goes off first.
    async fn want_picture(&mut self) {
        if let Some(call) = &self.call {
            call.show(None).await;
        }
        if let Some(media) = &mut self.media {
            media.picture = None;
        }
        let (events, front) = (self.events.clone(), self.front);
        spawn_local(async move { events.send(Event::Picture(media::picture(front).await)) });
    }

    async fn has_picture(&mut self, answer: Result<Picture, Problem>) {
        let (Some(media), Ok(picture)) = (&mut self.media, answer) else {
            return;
        };
        if self.dark {
            return;
        }
        media.picture = Some(picture);
        self.dress();
        self.show_picture().await;
        self.tell_senses();
    }

    fn show_me(&self) {
        let picture = self.media.as_ref().and_then(|media| media.picture.as_ref());
        page("camera", if picture.is_some() { "on" } else { "off" });
        let Some(picture) = picture else { return };
        page("mirror", if picture.front { "yes" } else { "no" });
        let shown = self.media.as_ref().and_then(Media::shown);
        if let (Ok(stream), Some(track)) = (MediaStream::new(), shown) {
            stream.add_track(track);
            by_id::<HtmlVideoElement>("me").set_src_object(Some(&stream));
        }
    }

    /// Gives both people the picture that they should see now.
    async fn show_picture(&self) {
        let shown = self.media.as_ref().and_then(Media::shown);
        if let Some(call) = &self.call {
            call.show(shown).await;
        }
        self.show_me();
    }

    // ---- Things to wear ---------------------------------------------------------------------

    fn open_closet(&mut self) {
        if !tray::toggle("closet") {
            return;
        }
        if let Some(splashes) = &self.splashes {
            splashes.prepare_items();
        }
        if self.closet.is_none() {
            self.closet = Closet::open(&self.events).ok();
            let note = if self.closet.is_some() {
                "Loading. Only the first time takes a moment."
            } else {
                "This browser can’t draw these."
            };
            set_text("closet-note", note);
        }
    }

    /// Puts one thing on or off, or takes everything off.
    async fn change_clothes(&mut self, item: Option<Item>) {
        let Some(closet) = &self.closet else { return };
        let was_empty = closet.is_empty();
        match item {
            Some(item) => closet.change(item),
            None => closet.undress(),
        }
        let empty = closet.is_empty();
        self.show_clothes();
        if empty {
            self.undress().await;
        } else if was_empty {
            self.dress();
        }
    }

    /// Marks the buttons of everything that is worn.
    fn show_clothes(&self) {
        let closet = self.closet.as_ref();
        for item in Item::ALL {
            let worn = closet.is_some_and(|closet| closet.wears(item));
            let id = format!("wear-{}", item as u8);
            set(&id, "aria-pressed", if worn { "true" } else { "false" });
        }
        show("undress", closet.is_some_and(|closet| !closet.is_empty()));
    }

    /// Sends the camera's pictures through the closet, if there is something to put on.
    fn dress(&self) {
        let picture = self.media.as_ref().and_then(|media| media.picture.as_ref());
        if let (Some(closet), Some(picture)) = (&self.closet, picture)
            && closet.is_ready()
            && !closet.is_empty()
        {
            closet.start(&picture.track);
        }
    }

    async fn undress(&mut self) {
        if let Some(closet) = &self.closet {
            closet.stop();
        }
        if let Some(media) = &mut self.media {
            media.dressed = None;
        }
        self.see_face(true);
        self.show_picture().await;
    }

    /// Browsers stop drawing in the background. So while the person looks at something else, the
    /// camera's own picture goes out.
    async fn show_plain(&mut self, plain: bool) {
        let worn = self
            .closet
            .as_ref()
            .filter(|closet| closet.is_ready() && !closet.is_empty());
        let (Some(closet), Some(media)) = (worn, &mut self.media) else {
            return;
        };
        media.dressed = (!plain).then(|| closet.track());
        self.show_picture().await;
    }

    fn see_face(&mut self, seen: bool) {
        self.faceless = !seen;
        self.note();
    }

    async fn closet_news(&mut self, news: wear::News) {
        use wear::News;
        match news {
            News::Ready => {
                set_text("closet-note", "");
                self.dress();
            }
            News::Dressed => {
                let worn = self.closet.as_ref().filter(|closet| !closet.is_empty());
                if let (Some(closet), Some(media)) = (worn, &mut self.media) {
                    media.dressed = Some(closet.track());
                    self.show_picture().await;
                }
            }
            // The other camera rarely shows the person who holds the phone.
            News::Face(seen) => self.see_face(seen || !self.front),
            News::Broken => {
                self.undress().await;
                self.closet = None;
                self.show_clothes();
                set_text(
                    "closet-note",
                    "This did not load. Update your browser, or try again later.",
                );
            }
        }
    }

    async fn show_route(&self) {
        let Some(call) = &self.call else { return };
        if let Some(route) = call.route().await {
            set_text("dtls", route.dtls);
            let words = if route.relayed {
                "Through a TURN server, which only sees encrypted data."
            } else {
                "Direct, from browser to browser."
            };
            set_text("route", words);
            let sent = route.sent.map(|[wide, high, speed]| {
                format!("{wide} by {high} points, {speed:.0} times per second.")
            });
            set_text("sent", sent.as_deref().unwrap_or("None at the moment."));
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
        self.audible = true;
        self.network = None;
        self.note();
        set("progress", "data-step", "0");
        show("them-dark", false);
        page("swap", "no");
        tray::close();
        page("key", "");
        by_id::<Element>("words").set_inner_html("");
    }

    /// Ends everything: the call, the server connection and the camera.
    fn leave(&mut self) {
        self.stop_call();
        self.server = None;
        self.server_again = None;
        self.server_failed = 0;
        self.server_number += 1;
        self.media = None;
        // What was worn is put on again in the next call.
        if let Some(closet) = &self.closet {
            closet.stop();
        }
        self.see_face(true);
        self.dark = false;
        self.front = true;
        press("camera", false, "i-camera", "Turn camera off");
        by_id::<HtmlVideoElement>("me").set_src_object(None);
        by_id::<HtmlVideoElement>("them").set_src_object(None);
    }

    fn end(&mut self, reason: Reason) {
        self.leave();
        close_dialogs();
        self.go(Stage::Over);
        reason.show();
    }
}

/// A message that floats over the picture for a while.
fn float(text: &str, mine: bool) {
    let list: Element = by_id("words");
    let Ok(item) = document().create_element("li") else {
        return;
    };
    item.set_text_content(Some(text));
    if mine {
        item.set_class_name("mine");
    }
    let _ = list.append_child(&item);
    while list.child_element_count() > 6 {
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

/// Shows a button as pressed or not.
fn press(id: &str, pressed: bool, icon: &str, label: &str) {
    let button: HtmlButtonElement = by_id(id);
    let _ = button.set_attribute("aria-pressed", if pressed { "true" } else { "false" });
    let _ = button.set_attribute("aria-label", label);
    if let Ok(Some(picture)) = button.query_selector("use") {
        let icon = if pressed {
            format!("#{icon}-off")
        } else {
            format!("#{icon}")
        };
        let _ = picture.set_attribute("href", &icon);
    }
}

/// "wifi" or "cellular". Only phones tell.
fn network() -> Option<String> {
    let network = js_sys::Reflect::get(&window().navigator(), &"connection".into()).ok()?;
    js_sys::Reflect::get(&network, &"type".into())
        .ok()?
        .as_string()
}

fn is_touch() -> bool {
    let query = window().match_media("(pointer: coarse)").ok().flatten();
    query.is_some_and(|query| query.matches())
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

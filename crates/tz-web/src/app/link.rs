// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! How links get in and out: opened, pasted, typed or scanned, and copied or shared.

use js_sys::{Array, Object, Reflect};
use tz_crypto::{LinkError, LinkSecret};
use wasm_bindgen::JsValue;
use wasm_bindgen_futures::{future_to_promise, spawn_local};
use web_sys::{
    Blob, ClipboardItem, Element, File, FilePropertyBag, HtmlElement, HtmlInputElement, ShareData,
};

use super::studio::no_camera;
use super::{App, Stage};
use crate::dom::{
    Result, by_id, close_dialogs, download, has, is_open, is_touch, open_dialog, set, show, sleep,
    wait, window,
};
use crate::event::Event;
use crate::language::{Say, say, tell};
use crate::media::{self, Picture, Problem};
use crate::over::Reason;
use crate::scan::Scan;
use crate::{phone, qr, settings};

/// The name of the picture of a QR code.
const PICTURE: &str = "tailzap.png";
/// Where the link is kept until the tab is closed, so that reloading the page doesn't lose it.
const LINK: &str = "tailzap.link";
const MINE: &str = "tailzap.mine";

pub(super) struct Link {
    pub secret: LinkSecret,
    /// Made here, not received.
    pub mine: bool,
}

impl App {
    /// Buttons for links. Returns whether this was one.
    pub(super) async fn act_on_links(&mut self, name: &str) -> bool {
        match name {
            "copy" => self.copy().await,
            "share" => self.share().await,
            "copy-invitation" => {
                copy(&self.address()).await;
                tell("over-first", say!("Copied"));
            }
            "qr-copy" => {
                let done = self.copy_qr().await;
                answer("qr-copy", done, say!("Copy QR"));
            }
            "qr-share" => {
                if !self.share_qr().await {
                    answer("qr-share", false, share_or_save().0);
                }
            }
            "paste" => {
                tell("paste-problem", None);
                by_id::<HtmlInputElement>("paste-text").set_value("");
                open_dialog("paste");
            }
            "paste-clip" => {
                let events = self.events.clone();
                spawn_local(async move { events.send(Event::Pasted(clipboard().await)) });
            }
            "paste-open" => paste(&by_id::<HtmlInputElement>("paste-text").value()),
            "scan" => {
                open_dialog("scan");
                self.look_for_a_code();
            }
            // The window can be closed in several ways, so it says itself when that happens.
            "scan-end" => {
                if !is_open("scan") {
                    self.scan = None;
                }
            }
            "scan-picture" => by_id::<HtmlInputElement>("scan-file").click(),
            _ => return false,
        }
        true
    }

    // ---- In ---------------------------------------------------------------------------------

    /// The page was opened, or another link was opened in this tab.
    pub(super) fn arrive(&mut self) {
        let place = window().location();
        let fragment = place.hash().unwrap_or_default();
        let fragment = fragment.trim_start_matches('#');
        if fragment.is_empty() {
            match kept() {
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

    pub(super) fn keep_link(&mut self, link: Link) {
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

    pub(super) fn forget_link(&mut self) {
        if let Some(place) = settings::session() {
            let _ = place.remove_item(LINK);
            let _ = place.remove_item(MINE);
        }
        self.link = None;
    }

    /// Switches a camera on, and looks for a QR code with it. The one at the back, if there is one.
    pub(super) fn look_for_a_code(&mut self) {
        self.scan = None;
        show("scan-allow", false);
        tell("scan-note", say!("Allow the camera"));
        let events = self.events.clone();
        spawn_local(async move { events.send(Event::Scan(media::picture(false).await)) });
    }

    pub(super) fn has_scanner(&mut self, answer: Result<Picture, Problem>) {
        // If the person has closed the window meanwhile, the camera goes off again right here.
        if !is_open("scan") {
            return;
        }
        match answer {
            Ok(camera) => {
                self.scan = Scan::start(&self.events, camera).ok();
                tell("scan-note", None);
            }
            Err(problem) => {
                show("scan-allow", phone::is_app() && problem == Problem::Blocked);
                tell("scan-note", no_camera(problem));
            }
        }
    }

    /// There is a QR code in front of the camera.
    pub(super) fn has_scanned(&mut self, text: &str) {
        if self.scan.is_none() {
            return;
        }
        if open(text) {
            self.scan = None;
        } else {
            tell("scan-note", say!("This QR code is not from tailzap."));
        }
    }

    /// The person has chosen a picture of a QR code, such as one that came by message.
    pub(super) fn has_scanned_picture(&mut self, text: Option<&str>) {
        let problem = match text {
            None => say!("There is no QR code in this picture."),
            Some(text) if open(text) => return self.scan = None,
            Some(_) => say!("This QR code is not from tailzap."),
        };
        tell("scan-note", problem);
    }

    // ---- Out --------------------------------------------------------------------------------

    /// The whole address that the other person opens.
    pub(super) fn address(&self) -> String {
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

    async fn copy(&self) {
        if !copy(&self.address()).await {
            // Old way: show and select the text, so that the person can copy it.
            show("share", false);
            by_id::<HtmlInputElement>("link").select();
            return;
        }
        answer("copy", true, say!("Copy link"));
    }

    async fn share(&self) {
        if phone::is_app() {
            phone::share(&self.address());
            return;
        }
        let data = ShareData::new();
        data.set_title(say!("Video call on tailzap").now());
        data.set_url(&self.address());
        let _ = wait(window().navigator().share_with_data(&data)).await;
    }

    /// Puts a picture of the QR code into the clipboard. Returns whether that worked.
    async fn copy_qr(&self) -> bool {
        let address = self.address();
        if phone::is_app() {
            return match qr::picture(&address).await {
                Ok(picture) => phone::qr(&picture, false).await,
                Err(_) => false,
            };
        }
        copy_picture(address).await.is_ok()
    }

    /// Hands a picture of the QR code to another app, or saves it where that isn't possible. Returns
    /// whether that worked.
    async fn share_qr(&self) -> bool {
        let Ok(picture) = qr::picture(&self.address()).await else {
            return false;
        };
        if phone::is_app() {
            return phone::qr(&picture, true).await;
        }
        match to_share(&picture) {
            // Going back without a choice is fine too.
            Some(data) => {
                let _ = wait(window().navigator().share_with_data(&data)).await;
                true
            }
            None => download(PICTURE, &picture).is_ok(),
        }
    }
}

/// Says on a button how it went, and after a moment again what it does.
fn answer(id: &'static str, worked: bool, does: Say) {
    let how = if worked {
        say!("Copied")
    } else {
        say!("Didn’t work")
    };
    tell(id, how);
    spawn_local(async move {
        sleep(1_600).await;
        tell(id, does);
    });
}

/// Not every browser can share pictures. The others save them. What that button says, and its icon.
fn share_or_save() -> (Say, &'static str) {
    let can = || to_share(&Blob::new().ok()?).map(drop);
    if phone::is_app() || can().is_some() {
        (say!("Share QR"), "#i-share")
    } else {
        (say!("Save QR"), "#i-save")
    }
}

/// Shows the own link, also as a QR code, and the buttons for it.
pub(super) fn show_link(address: &str) {
    by_id::<HtmlInputElement>("link").set_value(address);
    if let Some((path, size)) = qr::draw(address) {
        set("qr", "viewBox", &format!("0 0 {size} {size}"));
        by_id::<Element>("qr").set_inner_html(&format!("<path d=\"{path}\"/>"));
    }
    show("share", phone::can_share() && is_touch());
    let (words, icon) = share_or_save();
    tell("qr-share", words);
    set("qr-share-icon", "href", icon);
}

/// A picture in the form that browsers want, if this one can share it.
fn to_share(picture: &Blob) -> Option<ShareData> {
    let navigator = window().navigator();
    if !has(&navigator, "canShare") {
        return None;
    }
    let kind = FilePropertyBag::new();
    kind.set_type("image/png");
    let parts = Array::of1(picture);
    let file = File::new_with_blob_sequence_and_options(&parts, PICTURE, &kind).ok()?;
    let data = ShareData::new();
    data.set_files(&Array::of1(&file));
    navigator.can_share_with_data(&data).then_some(data)
}

/// Browsers want to hear of this while the click is fresh. So they only get the promise of a picture.
async fn copy_picture(address: String) -> Result {
    let picture = future_to_promise(async move { qr::picture(&address).await.map(JsValue::from) });
    let kinds = Object::new();
    Reflect::set(&kinds, &"image/png".into(), &picture)?;
    let item = ClipboardItem::new_with_record_from_str_to_blob_promise(&kinds)?;
    let clipboard = window().navigator().clipboard();
    wait(clipboard.write(&Array::of1(&item))).await.map(drop)
}

fn kept() -> Option<Link> {
    let place = settings::session()?;
    let secret = LinkSecret::from_fragment(&place.get_item(LINK).ok()??).ok()?;
    Some(Link {
        secret,
        mine: place.get_item(MINE).ok()?.is_some(),
    })
}

/// Opens the link in a text, if there is one of ours. The page notices by itself.
fn open(text: &str) -> bool {
    if phone::is_app() {
        phone::open(text)
    } else {
        text.split_whitespace().any(follow)
    }
}

fn paste(text: &str) {
    let problem = say!("This is not a tailzap link.");
    tell("paste-problem", (!open(text)).then_some(problem));
}

/// The person has pressed "Paste the link".
pub(super) fn has_pasted(text: Option<&str>) {
    match text.map(str::trim) {
        Some(text) if !text.is_empty() => {
            by_id::<HtmlInputElement>("paste-text").set_value(text);
            paste(text);
        }
        Some(_) => tell(
            "paste-problem",
            say!("There is nothing to paste. Copy the link first."),
        ),
        None => {
            tell(
                "paste-problem",
                say!(
                    "Your browser doesn’t let tailzap paste. Please do it yourself, in the line above."
                ),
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
    if !is_web || secret.is_empty() {
        return false;
    }
    if place.origin().is_ok_and(|ours| ours == address.origin()) {
        // If it is damaged, or needs a newer page, this one explains that.
        place.set_hash(secret).is_ok()
    } else {
        LinkSecret::from_fragment(secret).is_ok() && place.set_href(word).is_ok()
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

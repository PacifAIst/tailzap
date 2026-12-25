// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! What the page says when a call ends or can't start.

use crate::dom::{by_id, page, set};
use crate::language::{Say, say, tell};
use crate::media::Problem;
use crate::phone;

/// Why there is no call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Ended,
    TheyEnded,
    Lost,
    Blocked,
    Full,
    Damaged,
    Newer,
    Expired,
    Elsewhere,
    Unsafe,
    /// The two people saw different digits.
    Different,
    NoServer,
    NoKeys,
    NoHttps,
    InsideApp,
    /// Without the second one, the person only wanted to be heard.
    NoCamera(Problem, bool),
}

/// A button: its words, and what it does.
type Button = (Say, &'static str);
/// The title, the text, and one or two buttons.
type Words = (Say, Say, Button, Option<Button>);

const AGAIN: Button = (say!("Meet again"), "again");
const RETRY: Button = (say!("Try again"), "again");
const START: Button = (say!("Start a call"), "start");
const HOME: Button = (say!("Back to the start"), "home");

impl Reason {
    /// What is different in the Android app.
    fn words_in_app(self) -> Option<Words> {
        Some(match self {
            Self::Newer => (
                say!("This link needs a newer tailzap."),
                say!("Update the app, then open the link again."),
                HOME,
                None,
            ),
            Self::NoServer => (
                say!("tailzap can’t reach its server."),
                say!("Check your internet connection, then try again."),
                RETRY,
                Some((say!("Change the server"), "server")),
            ),
            Self::NoCamera(Problem::Blocked, only_sound) => (
                if only_sound {
                    say!("tailzap can’t hear you yet.")
                } else {
                    say!("tailzap can’t see you yet.")
                },
                say!(
                    "Android doesn’t let tailzap use the microphone or the camera. Allow them under “Permissions”, then try again."
                ),
                (say!("Open the settings"), "permissions"),
                Some(RETRY),
            ),
            _ => return None,
        })
    }

    #[allow(clippy::too_many_lines, reason = "it is only a table")]
    fn words(self) -> Words {
        match self {
            Self::Ended => (
                say!("Call ended."),
                say!("You can meet again with the same link, or make a new one."),
                AGAIN,
                Some(HOME),
            ),
            Self::TheyEnded => (
                say!("They hung up."),
                say!("You can meet again with the same link, or make a new one."),
                AGAIN,
                Some(HOME),
            ),
            Self::Lost => (
                say!("The connection is gone."),
                say!(
                    "Check your internet connection. If you both tap “Meet again”, the same link still works."
                ),
                AGAIN,
                Some(HOME),
            ),
            Self::Blocked => (
                say!("Your networks don’t let you connect."),
                say!("Try mobile data or another Wi-Fi, on your side or on theirs."),
                RETRY,
                Some((say!("Connection settings"), "settings")),
            ),
            Self::Full => (
                say!("Two people are already in this call."),
                say!("tailzap is only for two. Ask for a new link, or make your own."),
                START,
                Some(RETRY),
            ),
            Self::Damaged => (
                say!("This link is not complete."),
                say!("Part of it is missing. Ask them to send it again, and open it in one piece."),
                START,
                None,
            ),
            Self::Newer => (
                say!("This link needs a newer tailzap."),
                say!("Reload this page, then open the link again."),
                (say!("Reload"), "reload"),
                None,
            ),
            Self::Expired => (
                say!("This link has expired."),
                say!("A link stops working after a day. Make a new one."),
                START,
                None,
            ),
            Self::Elsewhere => (
                say!("This call is open in another tab."),
                say!("You can close this one, or bring the call here."),
                (say!("Bring it here"), "again"),
                None,
            ),
            Self::Unsafe => (
                say!("This call was not safe."),
                say!(
                    "The keys of the two sides don’t match, so someone may be in between. Make a new link and send it another way."
                ),
                (say!("Make a new link"), "start"),
                Some(HOME),
            ),
            Self::Different => (
                say!("Good that you checked."),
                say!(
                    "The digits were not the same, so someone may be in between. Make a new link and send it another way."
                ),
                (say!("Make a new link"), "start"),
                Some(HOME),
            ),
            Self::NoServer => (
                say!("tailzap can’t reach its server."),
                say!("Check your internet connection, then try again."),
                RETRY,
                Some(HOME),
            ),
            Self::NoKeys => (
                say!("The encryption did not start."),
                say!("Without it there is no call. Reload the page, or update your browser."),
                (say!("Reload"), "reload"),
                None,
            ),
            Self::NoHttps => (
                say!("This address is not secure."),
                say!("Browsers only allow the camera on addresses that start with https."),
                (say!("Reload"), "reload"),
                None,
            ),
            Self::InsideApp => (
                say!("Open this in your browser."),
                say!(
                    "You opened the link inside another app, and that app can’t use your camera. Open the link in Safari, Chrome or Firefox instead."
                ),
                (say!("Copy link"), "copy-invitation"),
                None,
            ),
            Self::NoCamera(problem, only_sound) => camera_words(problem, only_sound),
        }
    }

    pub fn show(self) {
        let app = phone::is_app().then(|| self.words_in_app()).flatten();
        let (title, text, first, second) = app.unwrap_or_else(|| self.words());
        tell("over-title", title);
        tell("over-text", text);
        for (id, button) in [("over-first", Some(first)), ("over-second", second)] {
            tell(id, button.map(|(words, _)| words));
            set(id, "data-do", button.map_or("", |(_, action)| action));
            crate::dom::show(id, button.is_some());
        }
        page("stage", "over");
        let _ = by_id::<web_sys::HtmlElement>("over-first").focus();
    }
}

fn camera_words(problem: Problem, only_sound: bool) -> Words {
    let (title, text) = match problem {
        Problem::Blocked if only_sound => (
            say!("tailzap can’t hear you yet."),
            say!(
                "Your browser blocks the microphone for this site. Allow it in the site settings, then try again. If you opened the link inside another app, open it in Safari or Chrome instead."
            ),
        ),
        Problem::Missing if only_sound => (
            say!("No microphone here."),
            say!("Connect one, then try again."),
        ),
        Problem::Busy if only_sound => (
            say!("Another program is using your microphone."),
            say!("Close that program, then try again."),
        ),
        Problem::Blocked => (
            say!("tailzap can’t see you yet."),
            say!(
                "Your browser blocks the camera or the microphone for this site. Allow both in the site settings, then try again. If you opened the link inside another app, open it in Safari or Chrome instead."
            ),
        ),
        Problem::Missing => (
            say!("No camera or microphone here."),
            say!("Connect one of them, then try again."),
        ),
        Problem::Busy => (
            say!("Another program is using your camera."),
            say!("Close that program, then try again."),
        ),
    };
    (title, text, RETRY, Some(HOME))
}

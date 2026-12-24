//! What the page says when a call ends or can't start.

use crate::dom::{by_id, page, set, set_text};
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
type Button = (&'static str, &'static str);
/// The title, the text, and one or two buttons.
type Words = (&'static str, &'static str, Button, Option<Button>);

const AGAIN: Button = ("Meet again", "again");
const RETRY: Button = ("Try again", "again");
const START: Button = ("Start a call", "start");
const HOME: Button = ("Back to the start", "home");

impl Reason {
    /// What is different in the Android app.
    fn words_in_app(self) -> Option<Words> {
        Some(match self {
            Self::Newer => (
                "This link needs a newer tailzap.",
                "Update the app, then open the link again.",
                HOME,
                None,
            ),
            Self::NoServer => (
                "tailzap can’t reach its server.",
                "Check your internet connection, then try again.",
                RETRY,
                Some(("Change the server", "server")),
            ),
            Self::NoCamera(Problem::Blocked, only_sound) => (
                if only_sound {
                    "tailzap can’t hear you yet."
                } else {
                    "tailzap can’t see you yet."
                },
                "Android doesn’t let tailzap use the microphone or the camera. Allow them under “Permissions”, then try again.",
                ("Open the settings", "permissions"),
                Some(RETRY),
            ),
            _ => return None,
        })
    }

    fn words(self) -> Words {
        match self {
            Self::Ended => (
                "Call ended.",
                "You can meet again with the same link, or make a new one.",
                AGAIN,
                Some(HOME),
            ),
            Self::TheyEnded => (
                "They hung up.",
                "You can meet again with the same link, or make a new one.",
                AGAIN,
                Some(HOME),
            ),
            Self::Lost => (
                "The connection is gone.",
                "Check your internet connection. If you both tap “Meet again”, the same link still works.",
                AGAIN,
                Some(HOME),
            ),
            Self::Blocked => (
                "Your networks block direct calls.",
                "Try mobile data or another Wi-Fi on one side. Or add your own TURN server, which passes the call on.",
                RETRY,
                Some(("Add my server", "settings")),
            ),
            Self::Full => (
                "Two people are already in this call.",
                "tailzap is only for two. Ask for a new link, or make your own.",
                START,
                Some(RETRY),
            ),
            Self::Damaged => (
                "This link is not complete.",
                "Part of it is missing. Ask them to send it again, and open it in one piece.",
                START,
                None,
            ),
            Self::Newer => (
                "This link needs a newer tailzap.",
                "Reload this page, then open the link again.",
                ("Reload", "reload"),
                None,
            ),
            Self::Expired => (
                "This link has expired.",
                "A link stops working after a day. Make a new one.",
                START,
                None,
            ),
            Self::Elsewhere => (
                "This call is open in another tab.",
                "You can close this one, or bring the call here.",
                ("Bring it here", "again"),
                None,
            ),
            Self::Unsafe => (
                "This call was not safe.",
                "The keys of the two sides don’t match, so someone may be in between. Make a new link and send it another way.",
                ("Make a new link", "start"),
                Some(HOME),
            ),
            Self::Different => (
                "Good that you checked.",
                "The digits were not the same, so someone may be in between. Make a new link and send it another way.",
                ("Make a new link", "start"),
                Some(HOME),
            ),
            Self::NoServer => (
                "tailzap can’t reach its server.",
                "Check your internet connection, then try again.",
                RETRY,
                Some(HOME),
            ),
            Self::NoKeys => (
                "The encryption did not start.",
                "Without it there is no call. Reload the page, or update your browser.",
                ("Reload", "reload"),
                None,
            ),
            Self::NoHttps => (
                "This address is not secure.",
                "Browsers only allow the camera on addresses that start with https.",
                ("Reload", "reload"),
                None,
            ),
            Self::InsideApp => (
                "Open this in your browser.",
                "You opened the link inside another app, and that app can’t use your camera. Open the link in Safari, Chrome or Firefox instead.",
                ("Copy the link", "copy-invitation"),
                None,
            ),
            Self::NoCamera(problem, only_sound) => camera_words(problem, only_sound),
        }
    }

    pub fn show(self) {
        let app = phone::is_app().then(|| self.words_in_app()).flatten();
        let (title, text, first, second) = app.unwrap_or_else(|| self.words());
        set_text("over-title", title);
        set_text("over-text", text);
        for (id, button) in [("over-first", Some(first)), ("over-second", second)] {
            let (words, action) = button.unwrap_or_default();
            set_text(id, words);
            set(id, "data-do", action);
            crate::dom::show(id, button.is_some());
        }
        page("stage", "over");
        let _ = by_id::<web_sys::HtmlElement>("over-first").focus();
    }
}

fn camera_words(problem: Problem, only_sound: bool) -> Words {
    let (title, text) = match problem {
        Problem::Blocked if only_sound => (
            "tailzap can’t hear you yet.",
            "Your browser blocks the microphone for this site. Allow it in the site settings, then try again. If you opened the link inside another app, open it in Safari or Chrome instead.",
        ),
        Problem::Missing if only_sound => ("No microphone here.", "Connect one, then try again."),
        Problem::Busy if only_sound => (
            "Another program is using your microphone.",
            "Close that program, then try again.",
        ),
        Problem::Blocked => (
            "tailzap can’t see you yet.",
            "Your browser blocks the camera or the microphone for this site. Allow both in the site settings, then try again. If you opened the link inside another app, open it in Safari or Chrome instead.",
        ),
        Problem::Missing => (
            "No camera or microphone here.",
            "Connect one of them, then try again.",
        ),
        Problem::Busy => (
            "Another program is using your camera.",
            "Close that program, then try again.",
        ),
    };
    (title, text, RETRY, Some(HOME))
}

// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! What the page and the handshake server say to each other.
//!
//! The server's own messages are text. Messages from the other person are binary, and sealed.

/// To the person who was here first: the other one has arrived, so start.
pub const FIRST: &str = "first";
/// To the person who came second: wait for the other one to start.
pub const SECOND: &str = "second";
/// The other person has left the room.
pub const GONE: &str = "gone";
/// To both: a third person has opened the link, and was sent away.
pub const KNOCK: &str = "knock";

/// The page sends this every [`PING_SECONDS`], so that nobody on the way closes a quiet connection.
pub const PING: &str = "ping";
/// The answer to [`PING`]. Cloudflare gives it without waking the room.
pub const PONG: &str = "pong";
/// The time between two pings.
pub const PING_SECONDS: u32 = 20;

/// The largest message that the server passes on.
pub const MAX_MESSAGE: usize = 16 * 1024;
/// How many messages one connection may send. A call needs about twenty.
pub const MAX_MESSAGES: u32 = 500;

/// Why the server closed a connection.
pub mod closed {
    /// Two people are in the room already.
    pub const FULL: u16 = 4001;
    /// The room has been open for too long.
    pub const EXPIRED: u16 = 4002;
    /// The same device has connected again.
    pub const REPLACED: u16 = 4003;
    /// Too many messages.
    pub const FLOOD: u16 = 4004;
    /// A message larger than [`MAX_MESSAGE`](super::MAX_MESSAGE).
    pub const TOO_BIG: u16 = 1009;
}

/// The address of a room for one device. The device's name is random and only lets it take back its
/// own place after a lost connection.
#[must_use]
pub fn path(room: &str, device: &str) -> String {
    format!("/r/{room}/{device}")
}

/// Splits an address made by [`path`] into the room and the device.
#[must_use]
pub fn parse(path: &str) -> Option<(&str, &str)> {
    let is_name = |text: &str| {
        text.len() == 32 && text.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
    };
    path.strip_prefix("/r/")?
        .split_once('/')
        .filter(|(room, device)| is_name(room) && is_name(device))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_complete_addresses_are_accepted() {
        let (room, device) = ("0123456789abcdef".repeat(2), "f".repeat(32));
        assert_eq!(
            parse(&path(&room, &device)),
            Some((room.as_str(), device.as_str()))
        );
        for wrong in [
            "/".to_owned(),
            format!("/r/{room}"),
            format!("/r/{room}/"),
            format!("/r/{room}/{device}/"),
            format!("/r/{room}/{device}0"),
            format!("/r/{}/{device}", room.to_uppercase()),
            format!("/x/{room}/{device}"),
        ] {
            assert_eq!(parse(&wrong), None, "{wrong}");
        }
    }
}

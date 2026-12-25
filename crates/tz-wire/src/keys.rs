// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! What the page and the worker that holds the keys say to each other.

use crate::bytes::{nothing, number, one_part, one_text, pack, parts, text};

/// From the page to the cipher.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    /// The other person is here. Start over with new keys.
    Begin {
        /// Whether this side was in the room first.
        first: bool,
        /// The secret from the link.
        secret: [u8; 32],
    },
    /// This browser's connection details.
    Details {
        /// The number of the offer. An answer carries the number of the offer that it answers.
        number: u32,
        /// The details, as the browser wrote them.
        text: String,
    },
    /// One more address where this browser can be reached.
    Address(String),
    /// The connection is lost. Ask the other side to look for a new way.
    Reroute,
    /// A message has come from the handshake server.
    FromServer(Vec<u8>),
    /// A message has come through the call's own channel.
    FromChannel(Vec<u8>),
    /// Something for the other person.
    Say(Vec<u8>),
    /// A piece of a file for the other person.
    Give(Vec<u8>),
    /// A message has come through the channel for files.
    FromFiles(Vec<u8>),
    /// The call is over. Forget every key.
    End,
}

/// From the cipher to the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Report {
    /// The cipher is running.
    Ready,
    /// Give this to the handshake server.
    ToServer(Vec<u8>),
    /// Send this through the call's own channel.
    ToChannel(Vec<u8>),
    /// The other browser's connection details.
    Details {
        /// The number of the offer that this is, or answers.
        number: u32,
        /// The details, as the browser wrote them.
        text: String,
    },
    /// One more address where the other browser can be reached.
    Address(String),
    /// The other side has lost the connection and asks for a new way.
    Reroute,
    /// Both sides have switched to a new key.
    NewKey {
        /// 1 for the first key of a call.
        number: u32,
        /// Six digits that both people can compare.
        code: String,
    },
    /// Something from the other person.
    Said(Vec<u8>),
    /// Send this through the channel for files.
    ToFiles(Vec<u8>),
    /// A piece of a file from the other person.
    Given(Vec<u8>),
    /// The other side does not hold the same keys. The call must end.
    Refused,
    /// One second has passed. Browsers slow down the timers of pages in the background, but not
    /// those of workers.
    Second,
}

impl Order {
    /// Writes the order as bytes.
    #[must_use]
    pub fn pack(&self) -> Vec<u8> {
        match self {
            Self::Begin { first, secret } => pack(0, &[&[u8::from(*first)], secret]),
            Self::Details { number, text } => pack(1, &[&number.to_le_bytes(), text.as_bytes()]),
            Self::Address(text) => pack(2, &[text.as_bytes()]),
            Self::Reroute => pack(3, &[]),
            Self::FromServer(message) => pack(4, &[message]),
            Self::FromChannel(message) => pack(5, &[message]),
            Self::Say(message) => pack(6, &[message]),
            Self::End => pack(7, &[]),
            Self::Give(piece) => pack(8, &[piece]),
            Self::FromFiles(message) => pack(9, &[message]),
        }
    }

    /// Reads an order.
    #[must_use]
    pub fn unpack(message: &[u8]) -> Option<Self> {
        Some(match message.first()? {
            0 => {
                let [first, secret] = parts(message)?;
                Self::Begin {
                    first: first == [1],
                    secret: secret.try_into().ok()?,
                }
            }
            1 => {
                let [which, details] = parts(message)?;
                Self::Details {
                    number: number(which)?,
                    text: text(details)?,
                }
            }
            2 => Self::Address(one_text(message)?),
            3 => nothing(message).map(|()| Self::Reroute)?,
            4 => Self::FromServer(one_part(message)?),
            5 => Self::FromChannel(one_part(message)?),
            6 => Self::Say(one_part(message)?),
            7 => nothing(message).map(|()| Self::End)?,
            8 => Self::Give(one_part(message)?),
            9 => Self::FromFiles(one_part(message)?),
            _ => return None,
        })
    }
}

impl Report {
    /// Writes the report as bytes.
    #[must_use]
    pub fn pack(&self) -> Vec<u8> {
        match self {
            Self::Ready => pack(0, &[]),
            Self::ToServer(message) => pack(1, &[message]),
            Self::ToChannel(message) => pack(2, &[message]),
            Self::Details { number, text } => pack(3, &[&number.to_le_bytes(), text.as_bytes()]),
            Self::Address(text) => pack(4, &[text.as_bytes()]),
            Self::Reroute => pack(5, &[]),
            Self::NewKey { number, code } => pack(6, &[&number.to_le_bytes(), code.as_bytes()]),
            Self::Said(message) => pack(7, &[message]),
            Self::Refused => pack(8, &[]),
            Self::Second => pack(9, &[]),
            Self::ToFiles(message) => pack(10, &[message]),
            Self::Given(piece) => pack(11, &[piece]),
        }
    }

    /// Reads a report.
    #[must_use]
    pub fn unpack(message: &[u8]) -> Option<Self> {
        Some(match message.first()? {
            0 => nothing(message).map(|()| Self::Ready)?,
            1 => Self::ToServer(one_part(message)?),
            2 => Self::ToChannel(one_part(message)?),
            3 => {
                let [which, details] = parts(message)?;
                Self::Details {
                    number: number(which)?,
                    text: text(details)?,
                }
            }
            4 => Self::Address(one_text(message)?),
            5 => nothing(message).map(|()| Self::Reroute)?,
            6 => {
                let [which, code] = parts(message)?;
                Self::NewKey {
                    number: number(which)?,
                    code: text(code)?,
                }
            }
            7 => Self::Said(one_part(message)?),
            8 => nothing(message).map(|()| Self::Refused)?,
            9 => nothing(message).map(|()| Self::Second)?,
            10 => Self::ToFiles(one_part(message)?),
            11 => Self::Given(one_part(message)?),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn everything_comes_out_as_it_went_in() {
        let (text, bytes) = ("v=0 é 猫".to_owned(), vec![0, 1, 255]);
        for order in [
            Order::Begin {
                first: true,
                secret: [9; 32],
            },
            Order::Begin {
                first: false,
                secret: [0; 32],
            },
            Order::Details {
                number: 7,
                text: text.clone(),
            },
            Order::Address(String::new()),
            Order::Reroute,
            Order::FromServer(bytes.clone()),
            Order::FromChannel(Vec::new()),
            Order::Say(bytes.clone()),
            Order::Give(bytes.clone()),
            Order::FromFiles(bytes.clone()),
            Order::End,
        ] {
            assert_eq!(Order::unpack(&order.pack()), Some(order));
        }
        for report in [
            Report::Ready,
            Report::ToServer(bytes.clone()),
            Report::ToChannel(bytes.clone()),
            Report::Details {
                number: 7,
                text: text.clone(),
            },
            Report::Address(text.clone()),
            Report::Reroute,
            Report::NewKey {
                number: 70_000,
                code: "042 917".to_owned(),
            },
            Report::Said(bytes.clone()),
            Report::ToFiles(bytes.clone()),
            Report::Given(bytes.clone()),
            Report::Refused,
            Report::Second,
        ] {
            assert_eq!(Report::unpack(&report.pack()), Some(report));
        }
    }

    proptest! {
        #[test]
        fn noise_never_crashes(noise in proptest::collection::vec(any::<u8>(), 0..80)) {
            let _ = (Order::unpack(&noise), Report::unpack(&noise));
        }
    }
}

//! How messages are written as bytes: `[kind 1]`, then for each part `[length 4][bytes]`.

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
    Details(String),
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
    Details(String),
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
    /// The other side does not hold the same keys. The call must end.
    Refused,
}

/// From one browser to the other through the handshake server, always sealed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Letter {
    /// Connection details, together with the key round message that belongs to them.
    Details { text: String, round: Vec<u8> },
    /// One more address.
    Address(String),
    /// A key round message.
    Round(Vec<u8>),
    /// Look for a new way.
    Reroute,
    /// The first key works. Nothing is sealed with the link from here on.
    Settled,
}

fn pack(kind: u8, parts: &[&[u8]]) -> Vec<u8> {
    let mut out = vec![kind];
    for part in parts {
        let length = u32::try_from(part.len()).expect("messages are far smaller than 4 GB");
        out.extend_from_slice(&length.to_le_bytes());
        out.extend_from_slice(part);
    }
    out
}

/// Splits a message into its kind and exactly `N` parts.
fn parts<const N: usize>(message: &[u8]) -> Option<[&[u8]; N]> {
    let mut rest = message.get(1..)?;
    let mut parts = [&[][..]; N];
    for part in &mut parts {
        let (length, after) = rest.split_first_chunk::<4>()?;
        let length = usize::try_from(u32::from_le_bytes(*length)).ok()?;
        (*part, rest) = after.split_at_checked(length)?;
    }
    rest.is_empty().then_some(parts)
}

fn text(bytes: &[u8]) -> Option<String> {
    String::from_utf8(bytes.to_vec()).ok()
}

fn one_text(message: &[u8]) -> Option<String> {
    parts(message).and_then(|[part]| text(part))
}

fn one_part(message: &[u8]) -> Option<Vec<u8>> {
    parts(message).map(|[part]| part.to_vec())
}

fn nothing(message: &[u8]) -> Option<()> {
    parts(message).map(|[]| ())
}

impl Order {
    /// Writes the order as bytes.
    #[must_use]
    pub fn pack(&self) -> Vec<u8> {
        match self {
            Self::Begin { first, secret } => pack(0, &[&[u8::from(*first)], secret]),
            Self::Details(text) => pack(1, &[text.as_bytes()]),
            Self::Address(text) => pack(2, &[text.as_bytes()]),
            Self::Reroute => pack(3, &[]),
            Self::FromServer(message) => pack(4, &[message]),
            Self::FromChannel(message) => pack(5, &[message]),
            Self::Say(message) => pack(6, &[message]),
            Self::End => pack(7, &[]),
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
            1 => Self::Details(one_text(message)?),
            2 => Self::Address(one_text(message)?),
            3 => nothing(message).map(|()| Self::Reroute)?,
            4 => Self::FromServer(one_part(message)?),
            5 => Self::FromChannel(one_part(message)?),
            6 => Self::Say(one_part(message)?),
            7 => nothing(message).map(|()| Self::End)?,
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
            Self::Details(text) => pack(3, &[text.as_bytes()]),
            Self::Address(text) => pack(4, &[text.as_bytes()]),
            Self::Reroute => pack(5, &[]),
            Self::NewKey { number, code } => pack(6, &[&number.to_le_bytes(), code.as_bytes()]),
            Self::Said(message) => pack(7, &[message]),
            Self::Refused => pack(8, &[]),
        }
    }

    /// Reads a report.
    #[must_use]
    pub fn unpack(message: &[u8]) -> Option<Self> {
        Some(match message.first()? {
            0 => nothing(message).map(|()| Self::Ready)?,
            1 => Self::ToServer(one_part(message)?),
            2 => Self::ToChannel(one_part(message)?),
            3 => Self::Details(one_text(message)?),
            4 => Self::Address(one_text(message)?),
            5 => nothing(message).map(|()| Self::Reroute)?,
            6 => {
                let [number, code] = parts(message)?;
                Self::NewKey {
                    number: u32::from_le_bytes(number.try_into().ok()?),
                    code: text(code)?,
                }
            }
            7 => Self::Said(one_part(message)?),
            8 => nothing(message).map(|()| Self::Refused)?,
            _ => return None,
        })
    }
}

impl Letter {
    pub(crate) fn pack(&self) -> Vec<u8> {
        match self {
            Self::Details { text, round } => pack(1, &[text.as_bytes(), round]),
            Self::Address(text) => pack(2, &[text.as_bytes()]),
            Self::Round(message) => pack(3, &[message]),
            Self::Reroute => pack(4, &[]),
            Self::Settled => pack(5, &[]),
        }
    }

    pub(crate) fn unpack(message: &[u8]) -> Option<Self> {
        Some(match message.first()? {
            1 => {
                let [details, round] = parts(message)?;
                Self::Details {
                    text: text(details)?,
                    round: round.to_vec(),
                }
            }
            2 => Self::Address(one_text(message)?),
            3 => Self::Round(one_part(message)?),
            4 => nothing(message).map(|()| Self::Reroute)?,
            5 => nothing(message).map(|()| Self::Settled)?,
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
            Order::Details(text.clone()),
            Order::Address(String::new()),
            Order::Reroute,
            Order::FromServer(bytes.clone()),
            Order::FromChannel(Vec::new()),
            Order::Say(bytes.clone()),
            Order::End,
        ] {
            assert_eq!(Order::unpack(&order.pack()), Some(order));
        }
        for report in [
            Report::Ready,
            Report::ToServer(bytes.clone()),
            Report::ToChannel(bytes.clone()),
            Report::Details(text.clone()),
            Report::Address(text.clone()),
            Report::Reroute,
            Report::NewKey {
                number: 70_000,
                code: "042 917".to_owned(),
            },
            Report::Said(bytes.clone()),
            Report::Refused,
        ] {
            assert_eq!(Report::unpack(&report.pack()), Some(report));
        }
        for letter in [
            Letter::Details {
                text: text.clone(),
                round: bytes.clone(),
            },
            Letter::Address(text),
            Letter::Round(bytes),
            Letter::Reroute,
            Letter::Settled,
        ] {
            assert_eq!(Letter::unpack(&letter.pack()), Some(letter));
        }
    }

    proptest! {
        #[test]
        fn noise_never_crashes(noise in proptest::collection::vec(any::<u8>(), 0..80)) {
            let _ = (Order::unpack(&noise), Report::unpack(&noise));
            if let Some(letter) = Letter::unpack(&noise) {
                prop_assert_eq!(letter.pack(), noise);
            }
        }
    }
}

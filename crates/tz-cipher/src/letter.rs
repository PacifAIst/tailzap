// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! What one browser writes to the other through the handshake server. Always sealed.

use tz_wire::bytes::{nothing, number, one_part, one_text, pack, parts, text};

/// A message to the other browser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Letter {
    /// Connection details, together with the key round message that belongs to them.
    Details {
        number: u32,
        text: String,
        round: Vec<u8>,
    },
    /// One more address.
    Address(String),
    /// A key round message.
    Round(Vec<u8>),
    /// Look for a new way.
    Reroute,
    /// The first key works. Nothing is sealed with the link from here on.
    Settled,
}

impl Letter {
    pub(crate) fn pack(&self) -> Vec<u8> {
        match self {
            Self::Details {
                number,
                text,
                round,
            } => pack(1, &[&number.to_le_bytes(), text.as_bytes(), round]),
            Self::Address(text) => pack(2, &[text.as_bytes()]),
            Self::Round(message) => pack(3, &[message]),
            Self::Reroute => pack(4, &[]),
            Self::Settled => pack(5, &[]),
        }
    }

    pub(crate) fn unpack(message: &[u8]) -> Option<Self> {
        Some(match message.first()? {
            1 => {
                let [which, details, round] = parts(message)?;
                Self::Details {
                    number: number(which)?,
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
    fn letters_come_out_as_they_went_in() {
        let (text, bytes) = ("v=0 é 猫".to_owned(), vec![0, 1, 255]);
        for letter in [
            Letter::Details {
                number: 3,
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
            if let Some(letter) = Letter::unpack(&noise) {
                prop_assert_eq!(letter.pack(), noise);
            }
        }
    }
}

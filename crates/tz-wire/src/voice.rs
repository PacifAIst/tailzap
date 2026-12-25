// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! The voices that the page can ask for.

/// Another voice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Voice {
    /// As if you had breathed in helium.
    High,
    /// A giant.
    Deep,
    /// Everything at one pitch.
    Robot,
    /// Between mountains.
    Echo,
}

impl Voice {
    /// All of them, in the order of their numbers.
    pub const ALL: [Self; 4] = [Self::High, Self::Deep, Self::Robot, Self::Echo];

    /// The voice with this number.
    #[must_use]
    pub fn from_number(number: u8) -> Option<Self> {
        Self::ALL.get(usize::from(number)).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_voices_belong_together() {
        for (number, voice) in (0..).zip(Voice::ALL) {
            assert_eq!(voice as u8, number);
            assert_eq!(Voice::from_number(number), Some(voice));
        }
        assert_eq!(Voice::from_number(4), None);
    }
}

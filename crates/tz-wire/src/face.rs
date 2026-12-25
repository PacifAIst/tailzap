// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! What the page and the tracker say to each other.
//!
//! First the page says what the tracker should be able to do ([`Skill`]). The tracker loads what it
//! needs for that and then says the same word back.
//!
//! For every picture, the page sends three things: numbers ([`Look`]), the part of the picture around
//! the face, and the whole picture. The last two may be missing. The tracker answers with where the
//! head is and which part of the next picture it wants ([`Seen`]), and with a mask that says which
//! points belong to a person. Either is missing if nobody has asked for it.

/// Something that the tracker can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skill {
    /// Follow a face.
    Face,
    /// Cut people out of the picture.
    Person,
}

impl Skill {
    /// The word for it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Face => "face",
            Self::Person => "person",
        }
    }

    /// The skill with this name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        [Self::Face, Self::Person]
            .into_iter()
            .find(|skill| skill.name() == name)
    }
}

/// How many points the whole picture and the mask have along each side.
pub const MASK: u32 = 256;

/// Cameras don't say how strongly they zoom. This is typical for phones: at this many times the
/// longer side of the picture, one centimetre looks as large as one point of it.
pub const ZOOM: f32 = 0.816;

/// A square to cut out of a picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    /// The middle, in points of the picture.
    pub x: f32,
    /// The middle, counted from the top.
    pub y: f32,
    /// The length of a side, in points of the picture.
    pub size: f32,
    /// How far it is turned clockwise, in radians.
    pub turn: f32,
    /// How many points it has along each side after cutting.
    pub pixels: u16,
}

/// A head in front of the camera. The camera is at 0 and looks along minus z, x goes to the right of
/// the picture and y up. All lengths are in centimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Head {
    /// How it is turned, as a quaternion: x, y, z, w.
    pub turn: [f32; 4],
    /// Where its middle is.
    pub place: [f32; 3],
    /// How far forehead, eyes, upper lip and chin are from where the average face has them.
    pub near: [[f32; 3]; 4],
}

/// To the tracker, together with the red, green, blue and one unused byte of every point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// What was cut.
    pub cut: Cut,
    /// The size of the whole picture.
    pub wide: f32,
    /// The size of the whole picture.
    pub high: f32,
    /// The time since the last picture.
    pub seconds: f32,
}

/// From the tracker.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    /// The head, if there is one.
    pub head: Option<Head>,
    /// What to cut out of the next picture.
    pub next: Cut,
}

impl Cut {
    fn pack(&self) -> [f32; 5] {
        [self.x, self.y, self.size, self.turn, f32::from(self.pixels)]
    }

    fn unpack(numbers: &[f32]) -> Option<Self> {
        let [x, y, size, turn, pixels] = *numbers else {
            return None;
        };
        // Numbers of points are small and whole.
        let pixels = (1..=512).find(|n| (f32::from(*n) - pixels).abs() < 0.5)?;
        Some(Self {
            x,
            y,
            size,
            turn,
            pixels,
        })
    }
}

impl Look {
    /// As numbers.
    #[must_use]
    pub fn pack(&self) -> Vec<f32> {
        [
            self.cut.pack().as_slice(),
            &[self.wide, self.high, self.seconds],
        ]
        .concat()
    }

    /// From numbers. Returns nothing if they are not a message of this kind.
    #[must_use]
    pub fn unpack(numbers: &[f32]) -> Option<Self> {
        let (cut, rest) = numbers.split_at_checked(5)?;
        let [wide, high, seconds] = *rest else {
            return None;
        };
        Some(Self {
            cut: Cut::unpack(cut)?,
            wide,
            high,
            seconds,
        })
    }
}

impl Seen {
    /// As numbers.
    #[must_use]
    pub fn pack(&self) -> Vec<f32> {
        let mut numbers = self.next.pack().to_vec();
        if let Some(head) = &self.head {
            numbers.extend(head.turn);
            numbers.extend(head.place);
            numbers.extend(head.near.as_flattened());
        }
        numbers
    }

    /// From numbers. Returns nothing if they are not a message of this kind.
    #[must_use]
    pub fn unpack(numbers: &[f32]) -> Option<Self> {
        let (next, head) = numbers.split_at_checked(5)?;
        let head = if head.is_empty() {
            None
        } else {
            let numbers: &[f32; 19] = head.try_into().ok()?;
            Some(Head {
                turn: std::array::from_fn(|n| numbers[n]),
                place: std::array::from_fn(|n| numbers[4 + n]),
                near: std::array::from_fn(|n| {
                    std::array::from_fn(|axis| numbers[7 + 3 * n + axis])
                }),
            })
        };
        Some(Self {
            head,
            next: Cut::unpack(next)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skills_have_names() {
        for skill in [Skill::Face, Skill::Person] {
            assert_eq!(Skill::from_name(skill.name()), Some(skill));
        }
        assert_eq!(Skill::from_name("juggling"), None);
    }

    #[test]
    fn messages_come_back_as_they_were() {
        let cut = Cut {
            x: 360.5,
            y: 512.0,
            size: 480.25,
            turn: -0.3,
            pixels: 192,
        };
        let look = Look {
            cut,
            wide: 720.0,
            high: 1280.0,
            seconds: 0.033,
        };
        assert_eq!(Look::unpack(&look.pack()), Some(look));
        let near = [
            [0.1, 0.2, 0.3],
            [0.4, 0.5, 0.6],
            [0.7, 0.8, 0.9],
            [1.0, 1.1, 1.2],
        ];
        let head = Head {
            turn: [0.1, 0.2, 0.3, 0.9],
            place: [1.0, -2.0, -45.0],
            near,
        };
        for head in [None, Some(head)] {
            let seen = Seen { head, next: cut };
            assert_eq!(Seen::unpack(&seen.pack()), Some(seen));
        }
        assert_eq!(Look::unpack(&[1.0; 7]), None);
        assert_eq!(Seen::unpack(&[1.0; 20]), None);
        assert_eq!(Seen::unpack(&[]), None);
    }
}

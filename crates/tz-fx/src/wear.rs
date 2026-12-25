// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! What people can wear, and where it goes on a head.

use tz_wire::face::Head;

use crate::figure::Figure;
use crate::math::{Pose, V3, v};
use crate::outfit::curve;
use crate::scene::Actor;

/// Where something is worn. There is one thing per place, so a hat, glasses and a chain go together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// On the head.
    Head = 0,
    /// Over the eyes.
    Eyes = 1,
    /// Around nose and mouth.
    Face = 2,
    /// Around the neck.
    Neck = 3,
}

/// Something to wear.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    /// A top hat.
    Hat = 0,
    /// A golden crown.
    Crown = 1,
    /// The ears of our cat.
    Ears = 2,
    /// Red horns.
    Horns = 3,
    /// A ring of light above the head.
    Halo = 4,
    /// Sunglasses.
    Shades = 5,
    /// Glasses in the shape of hearts.
    HeartShades = 6,
    /// A waxed moustache.
    Moustache = 7,
    /// The nose and whiskers of our cat.
    Whiskers = 8,
    /// Rosy cheeks.
    Blush = 9,
    /// A golden chain with our bolt.
    Chain = 10,
    /// A bow tie with dots.
    Bow = 11,
}

/// The joint between neck and head. The body follows only a part of what the head does.
const JOINT: V3 = v(0., -7.5, -4.);
const FOLLOWS: f32 = 0.35;

impl Item {
    /// Everything, in the order of the buttons.
    pub const ALL: [Self; 12] = [
        Self::Hat,
        Self::Crown,
        Self::Ears,
        Self::Horns,
        Self::Halo,
        Self::Shades,
        Self::HeartShades,
        Self::Moustache,
        Self::Whiskers,
        Self::Blush,
        Self::Chain,
        Self::Bow,
    ];

    /// The item with this number.
    #[must_use]
    pub fn from_number(number: u8) -> Option<Self> {
        Self::ALL.get(usize::from(number)).copied()
    }

    /// Where it is worn.
    #[must_use]
    pub fn place(self) -> Place {
        match self {
            Self::Hat | Self::Crown | Self::Ears | Self::Horns | Self::Halo => Place::Head,
            Self::Shades | Self::HeartShades => Place::Eyes,
            Self::Moustache | Self::Whiskers | Self::Blush => Place::Face,
            Self::Chain | Self::Bow => Place::Neck,
        }
    }

    fn figure(self) -> Figure {
        match self {
            Self::Hat => Figure::Hat,
            Self::Crown => Figure::Crown,
            Self::Ears => Figure::Ears,
            Self::Horns => Figure::Horns,
            Self::Halo => Figure::Halo,
            Self::Shades => Figure::Shades,
            Self::HeartShades => Figure::HeartShades,
            Self::Moustache => Figure::Moustache,
            Self::Whiskers => Figure::Whiskers,
            Self::Blush => Figure::Blush,
            Self::Chain => Figure::Link,
            Self::Bow => Figure::Bow,
        }
    }

    /// For the picture on its button: the middle, and how much of the world to show around it.
    pub(crate) fn portrait(self) -> (V3, f32) {
        match self {
            Self::Hat => (v(0., 13.4, -2.), 26.0),
            Self::Crown => (v(0., 11.6, -2.), 20.5),
            Self::Ears => (v(0., 12.9, 0.), 18.5),
            Self::Horns => (v(0., 12.6, 1.), 16.0),
            Self::Halo => (v(0., 16.4, -2.), 18.5),
            Self::Shades | Self::HeartShades => (v(0., 2.5, 3.), 16.5),
            Self::Moustache => (v(0., -2.2, 5.), 13.5),
            Self::Whiskers => (v(0., -1.5, 5.), 24.0),
            Self::Blush => (v(0., -1.5, 4.), 17.0),
            Self::Chain => (v(0., -17.4, 1.), 15.5),
            Self::Bow => (v(0., -14.4, 2.), 13.5),
        }
    }
}

/// All figures for one picture. `t` is the time in seconds, for the things that move by themselves.
pub(crate) fn dress(items: &[Item], head: &Head, t: f32) -> Vec<Actor> {
    let turn = head.turn;
    let [x, y, z] = head.place;
    let skull = Pose::at(x, y, z).turned(turn);
    let joint = skull.moved(JOINT.x, JOINT.y, JOINT.z);
    let body = Pose::at(joint.0[12], joint.0[13], joint.0[14])
        .turned(part_of(turn, FOLLOWS))
        .moved(-JOINT.x, -JOINT.y, -JOINT.z);
    let mut actors = vec![actor(Figure::Skull, skull), actor(Figure::Throat, body)];
    for item in items {
        let place = item.place();
        // Every face is a little different from the average one.
        let [x, y, z] = head.near[place as usize].map(|n| n.clamp(-2.5, 2.5));
        let on = if place == Place::Neck { body } else { skull }.moved(x, y, z);
        match item {
            Item::Chain => chain(&mut actors, on, t),
            Item::Bow => actors.push(actor(Figure::Bow, on.moved(0., -14.4, 2.2).turned_x(-14.))),
            Item::Halo => {
                let up = 0.28 * (t * 2.1).sin();
                actors.push(actor(Figure::Halo, on.moved(0., up, 0.)));
            }
            _ => actors.push(actor(item.figure(), on)),
        }
    }
    actors
}

fn actor(figure: Figure, pose: Pose) -> Actor {
    Actor {
        figure,
        pose,
        glow: 0.0,
    }
}

/// A part of a turn, from 0 to 1.
fn part_of([x, y, z, w]: [f32; 4], share: f32) -> [f32; 4] {
    let same = if w < 0.0 { -share } else { share };
    let q = [x * same, y * same, z * same, w * same + 1.0 - share];
    let length = q.iter().map(|n| n * n).sum::<f32>().sqrt();
    q.map(|n| n / length)
}

/// Links around the neck and down to the chest, every second one on its edge, and the bolt.
fn chain(actors: &mut Vec<Actor>, on: Pose, t: f32) {
    const APART: f32 = 1.42;
    let path = curve(&[
        (v(-5.7, -10.6, -4.4), 0.),
        (v(-5.7, -13.6, -0.6), 0.),
        (v(-3.7, -17.2, 2.3), 0.),
        (v(0., -19.0, 3.3), 0.),
        (v(3.7, -17.2, 2.3), 0.),
        (v(5.7, -13.6, -0.6), 0.),
        (v(5.7, -10.6, -4.4), 0.),
    ]);
    let (mut due, mut flat) = (0.0, true);
    for ends in path.windows(2) {
        let (from, to) = (ends[0].0, ends[1].0);
        let (way, long) = ((to - from).unit(), (to - from).length());
        while due <= long {
            let link = on.along(from + way * due, way);
            // Lies on the body, not quite flat.
            let link = link.turned_x(if flat { 24.0 } else { -66.0 });
            actors.push(actor(Figure::Link, link));
            flat = !flat;
            due += APART;
        }
        due -= long;
    }
    let swing = 5.0 * (t * 2.6).sin();
    let bolt = on.moved(0., -19.3, 3.7).turned_z(swing).moved(0., -2.2, 0.);
    actors.push(actor(Figure::Pendant, bolt.scaled(2.0)));
}

#[cfg(test)]
mod tests {
    use super::*;

    const STRAIGHT: Head = Head {
        turn: [0., 0., 0., 1.],
        place: [0., 0., -45.],
        near: [[0.; 3]; 4],
    };

    #[test]
    fn everything_has_a_number_and_a_place() {
        for (number, item) in (0..).zip(Item::ALL) {
            assert_eq!(Item::from_number(number), Some(item));
            assert_eq!(item as u8, number);
            let worn = dress(&[item], &STRAIGHT, 0.0);
            assert!(worn.len() > 2, "{item:?}");
        }
        assert_eq!(Item::from_number(12), None);
    }

    #[test]
    fn things_move_with_the_head_and_the_body_follows() {
        // Turned to the side by 60 degrees.
        let (s, c) = 30.0_f32.to_radians().sin_cos();
        let head = Head {
            turn: [0., s, 0., c],
            ..STRAIGHT
        };
        let front = |item| {
            let worn = dress(&[item], &head, 0.0);
            let pose = worn.last().map(|actor| actor.pose).unwrap();
            let (from, to) = (pose.apply(v(0., 0., 0.)), pose.apply(v(0., 0., 1.)));
            (to - from).unit().x.asin().to_degrees()
        };
        assert!(
            (front(Item::Hat) - 60.0).abs() < 0.1,
            "{}",
            front(Item::Hat)
        );
        assert!(
            (15.0..25.0).contains(&front(Item::Bow)),
            "{}",
            front(Item::Bow)
        );
    }

    #[test]
    fn a_chain_has_its_links_side_by_side() {
        let worn = dress(&[Item::Chain], &STRAIGHT, 0.0);
        let links: Vec<V3> = worn
            .iter()
            .filter(|actor| actor.figure == Figure::Link)
            .map(|actor| actor.pose.apply(v(0., 0., 0.)))
            .collect();
        assert!((14..40).contains(&links.len()), "{} links", links.len());
        for two in links.windows(2) {
            let apart = (two[1] - two[0]).length();
            assert!((1.2..1.6).contains(&apart), "{apart} cm apart");
        }
    }
}

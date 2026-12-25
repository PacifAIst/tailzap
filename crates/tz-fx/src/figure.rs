// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! The figures, made of sticks and eggs.

use crate::math::{V3, v};
use crate::mesh::{Mesh, mesh, tube};
use crate::outfit;
use crate::shape::{Shape, above, arc, cookie, cut, egg, flat, melt, stick, union, wire};

/// What can appear in a splash.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Figure {
    Heart,
    /// A right hand, seen from the palm, with a sleeve in the colours of our cat.
    Hand,
    /// A hand that says OK.
    Fine,
    Star,
    Angry,
    Smile,
    Tail,
    Bolt,
    /// A ball of steam.
    Puff,
    /// Of joy.
    Tear,
    Hat,
    Crown,
    Ears,
    Horns,
    Halo,
    Shades,
    HeartShades,
    Moustache,
    Whiskers,
    Blush,
    Link,
    Pendant,
    Bow,
    /// Never seen. They hide what is behind the head and the neck.
    Skull,
    Throat,
}

impl Figure {
    /// Everything that splashes need.
    pub(crate) const SPLASHES: [Self; 10] = [
        Self::Heart,
        Self::Hand,
        Self::Fine,
        Self::Star,
        Self::Angry,
        Self::Smile,
        Self::Tail,
        Self::Bolt,
        Self::Puff,
        Self::Tear,
    ];
}

/// What a surface looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Finish {
    Clay = 0,
    Metal = 1,
    /// Shines by itself.
    Light = 2,
    /// Dark, and one can see a little through it.
    Glass = 3,
    /// A soft spot on the skin.
    Glow = 4,
    /// Lines on the skin.
    Ink = 5,
    /// The air around something that shines.
    Shine = 6,
}

/// One colour of a figure.
pub(crate) struct Part {
    pub(crate) color: [f32; 3],
    pub(crate) finish: Finish,
    pub(crate) mesh: Mesh,
}

const SKIN: u32 = 0xff_c9_3c;
const FUR: u32 = 0xff_8a_1f;
const RING: u32 = 0xe0_5a_00;
const ZAP: u32 = 0xff_e0_3d;
const DARK: u32 = 0x3b_1d_08;

/// Makes all parts of a figure. This takes a few milliseconds, so do it once.
pub(crate) fn build(figure: Figure) -> Vec<Part> {
    match figure {
        Figure::Heart => vec![part(0xf5_1b_3f, &heart(), v(0., 0., 0.), 1.1, 40)],
        Figure::Star => vec![part(0xff_c4_12, &star(), v(0., 0., 0.), 1.15, 40)],
        Figure::Bolt => vec![part(ZAP, &bolt(), v(0., 0., 0.), 1.15, 52)],
        Figure::Puff => vec![part(
            0xf4_f6_ff,
            &egg(v(0., 0., 0.), ONE),
            v(0., 0., 0.),
            1.1,
            18,
        )],
        Figure::Tear => vec![part(
            0x3f_b4_ff,
            &stick(v(0., -0.42, 0.), v(0., 0.95, 0.), 0.56, 0.05),
            v(0., 0.1, 0.),
            1.15,
            26,
        )],
        Figure::Hand => with_arm(&hand(&[
            [v(0.36, 0.95, 0.), v(0.47, 1.62, 0.03)],
            [v(0.12, 1.0, 0.), v(0.15, 1.8, 0.02)],
            [v(-0.13, 1.0, 0.), v(-0.18, 1.7, 0.02)],
            [v(-0.36, 0.9, 0.), v(-0.49, 1.44, 0.03)],
            [v(0.36, 0.42, 0.05), v(0.93, 0.93, 0.12)],
        ])),
        Figure::Fine => with_arm(&fine()),
        Figure::Smile => smile(),
        Figure::Angry => angry(),
        Figure::Tail => tail(),
        Figure::Hat => outfit::hat(),
        Figure::Crown => outfit::crown(),
        Figure::Ears => outfit::ears(),
        Figure::Horns => outfit::horns(),
        Figure::Halo => outfit::halo(),
        Figure::Shades => outfit::shades(),
        Figure::HeartShades => outfit::heart_shades(),
        Figure::Moustache => outfit::moustache(),
        Figure::Whiskers => outfit::whiskers(),
        Figure::Blush => outfit::blush(),
        Figure::Link => outfit::link(),
        Figure::Pendant => outfit::pendant(),
        Figure::Bow => outfit::bow(),
        Figure::Skull => outfit::skull(),
        Figure::Throat => outfit::throat(),
    }
}

const ONE: V3 = v(1., 1., 1.);

/// See [`mesh`] for the last three.
pub(crate) fn part(color: u32, shape: &Shape, middle: V3, size: f32, fine: u16) -> Part {
    Part {
        color: linear(color),
        finish: Finish::Clay,
        mesh: mesh(shape, middle, size, fine),
    }
}

/// Light adds up correctly only in linear colours.
pub(crate) fn linear(color: u32) -> [f32; 3] {
    let [_, r, g, b] = color.to_be_bytes();
    [r, g, b].map(|c| (f32::from(c) / 255.0).powf(2.2))
}

/// Two drops that lean against each other, with a third one between them.
fn heart() -> Shape {
    let drop = |x: f32, y: f32, thick: f32| stick(v(0., -0.88, 0.), v(x, y, 0.), 0.06, thick);
    let halves = melt(drop(-0.42, 0.3, 0.52), drop(0.42, 0.3, 0.52), 0.12);
    flat(melt(halves, drop(0., -0.12, 0.6), 0.3), 0.72)
}

fn star() -> Shape {
    let arms = (0..5_u8).map(|arm| {
        let (s, c) = (f32::from(arm) * 72.0).to_radians().sin_cos();
        stick(v(0., 0., 0.), v(s * 0.92, c * 0.92, 0.), 0.46, 0.12)
    });
    let arms = arms
        .reduce(|star, arm| melt(star, arm, 0.16))
        .expect("a star has arms");
    flat(arms, 0.62)
}

/// The tip of our cat's tail.
pub(crate) fn bolt() -> Shape {
    let outline = [
        [0.62, 1.0],
        [-0.56, 0.18],
        [0.0, 0.06],
        [-0.4, -0.34],
        [-0.66, -1.0],
        [0.56, -0.16],
        [0.02, -0.04],
        [0.36, 0.34],
    ];
    cookie(&outline.map(|[x, y]| [x * 0.93, y * 0.93]), 0.44, 0.1)
}

/// A palm with fingers. The fingers melt into the palm, and only a little into each other.
fn hand(fingers: &[[V3; 2]]) -> Shape {
    let fingers = fingers
        .iter()
        .map(|[root, tip]| -> Shape { melt(palm(), stick(*root, *tip, 0.17, 0.145), 0.13) });
    fingers
        .reduce(|hand, finger| melt(hand, finger, 0.09))
        .expect("a hand has fingers")
}

fn palm() -> Shape {
    let side = |x: f32| stick(v(x, 0.3, 0.), v(x * 1.15, 0.78, 0.), 0.3, 0.29);
    flat(melt(side(-0.19), side(0.19), 0.2), 0.62)
}

/// Thumb and first finger make a ring.
fn fine() -> Shape {
    let index = [
        v(0.34, 0.9, 0.02),
        v(0.42, 1.36, 0.16),
        v(0.7, 1.46, 0.26),
        v(0.92, 1.24, 0.3),
    ];
    let thumb = [
        v(0.34, 0.42, 0.05),
        v(0.74, 0.62, 0.24),
        v(0.95, 0.94, 0.3),
        v(0.94, 1.17, 0.3),
    ];
    let bent = |points: &[V3]| melt(palm(), wire(points, 0.155), 0.12);
    let straight = hand(&[
        [v(0.1, 1.0, -0.02), v(0.2, 1.8, -0.1)],
        [v(-0.13, 1.0, 0.), v(-0.16, 1.74, -0.04)],
        [v(-0.36, 0.9, 0.), v(-0.55, 1.46, 0.02)],
    ]);
    melt(melt(straight, bent(&index), 0.09), bent(&thumb), 0.09)
}

/// A hand on an arm with the fur of our cat. The arm is long, so that it comes from the edge of the
/// picture.
fn with_arm(hand: &Shape) -> Vec<Part> {
    let arm: Vec<(V3, f32)> = (0..=26_u8)
        .map(|n| {
            let down = f32::from(n) * 0.13;
            // Round at the wrist, then slowly thicker.
            let round = (1.0 - (1.0 - (down / 0.3).min(1.0)).powi(2)).sqrt();
            (
                v(0., 0.12 - down, 0.),
                (0.4 + 0.05 * down) * round.max(0.02),
            )
        })
        .collect();
    let [fur, rings] = tube(&arm, v(0., 0., 1.), 28, |piece| {
        piece % 5 == 4 || piece % 5 == 3
    });
    vec![
        part(SKIN, hand, v(0.2, 0.9, 0.05), 1.15, 54),
        Part {
            color: linear(FUR),
            finish: Finish::Clay,
            mesh: fur,
        },
        Part {
            color: linear(RING),
            finish: Finish::Clay,
            mesh: rings,
        },
    ]
}

/// Puts something on the front of a face: the ball has the radius 1.
fn on_face(points: Vec<V3>, high: f32) -> Vec<V3> {
    let lift = |p: V3| {
        v(
            p.x,
            p.y,
            (high * high - p.x * p.x - p.y * p.y).max(0.0).sqrt(),
        )
    };
    points.into_iter().map(lift).collect()
}

fn smile() -> Vec<Part> {
    let eye = |side: f32| {
        wire(
            &on_face(arc(v(side * 0.36, 0.14, 0.), 0.17, 15., 165.), 1.0),
            0.06,
        )
    };
    let mouth = cut(egg(v(0., -0.16, 0.72), v(0.52, 0.5, 0.36)), above(-0.14));
    let tongue = egg(v(0., -0.52, 0.86), v(0.27, 0.15, 0.1));
    let cheek = |side: f32| egg(v(side * 0.6, -0.12, 0.76), v(0.15, 0.1, 0.07));
    vec![
        part(0xff_cf_2e, &egg(v(0., 0., 0.), ONE), v(0., 0., 0.), 1.1, 34),
        part(
            DARK,
            &union(vec![eye(-1.), eye(1.)]),
            v(0., 0.2, 0.9),
            0.62,
            44,
        ),
        part(0x7a_10_1c, &mouth, v(0., -0.4, 0.8), 0.62, 40),
        part(0xff_6b_81, &tongue, v(0., -0.52, 0.86), 0.32, 22),
        part(
            0xff_97_4a,
            &union(vec![cheek(-1.), cheek(1.)]),
            v(0., -0.12, 0.76),
            0.8,
            40,
        ),
    ]
}

fn angry() -> Vec<Part> {
    let brow = |side: f32| {
        let ends = vec![
            v(side * 0.62, 0.4, 0.),
            v(side * 0.4, 0.28, 0.),
            v(side * 0.15, 0.12, 0.),
        ];
        wire(&on_face(ends, 1.04), 0.085)
    };
    let eye = |side: f32| egg(v(side * 0.36, 0.02, 0.94), v(0.12, 0.13, 0.08));
    let mouth = wire(&on_face(arc(v(0., -0.72, 0.), 0.33, 25., 155.), 1.0), 0.07);
    let dark = union(vec![brow(-1.), brow(1.), eye(-1.), eye(1.), mouth]);
    vec![
        part(0xf2_2a_1c, &egg(v(0., 0., 0.), ONE), v(0., 0., 0.), 1.1, 34),
        part(DARK, &dark, v(0., -0.05, 0.9), 0.76, 58),
    ]
}

/// The path of the tail in our icon: from the root at the bottom to the tip.
pub(crate) fn tail_path() -> Vec<V3> {
    const JOINTS: u8 = 22;
    let (mut x, mut y) = (0.35, -1.5);
    let mut points = vec![v(x, y, 0.)];
    for joint in 1..=JOINTS {
        let s = f32::from(joint) / f32::from(JOINTS);
        let angle = -62.0 * (std::f32::consts::TAU * 1.06 * s).sin();
        let (sin, cos) = angle.to_radians().sin_cos();
        x += 0.142 * sin;
        y += 0.142 * cos;
        points.push(v(x, y, 0.));
    }
    points
}

fn tail() -> Vec<Part> {
    // Finer than the joints, so that the bends are round. The ends are round too.
    const STEPS: u8 = 110;
    let joints = tail_path();
    let last = f32::from(u8::try_from(joints.len() - 1).unwrap_or(u8::MAX));
    let path: Vec<(V3, f32)> = (0..=STEPS)
        .map(|step| {
            let s = f32::from(step) / f32::from(STEPS);
            let place = s * last;
            let at = joints
                .iter()
                .zip(&joints[1..])
                .zip(0_u8..)
                .find_map(|((a, b), n)| {
                    let share = place - f32::from(n);
                    (share <= 1.0).then(|| *a + (*b - *a) * share)
                });
            let end = (s.min(1.0 - s) / 0.07).min(1.0);
            let round = (1.0 - (1.0 - end).powi(2)).sqrt().max(0.02);
            (at.unwrap_or(joints[joints.len() - 1]), 0.27 * round)
        })
        .collect();
    let [fur, rings] = tube(&path, v(0., 0., 1.), 28, |piece| {
        (12..100).contains(&piece) && piece % 14 < 6
    });
    vec![
        Part {
            color: linear(FUR),
            finish: Finish::Clay,
            mesh: fur,
        },
        Part {
            color: linear(RING),
            finish: Finish::Clay,
            mesh: rings,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_figure_has_a_body_inside_its_space() {
        for figure in Figure::SPLASHES {
            for (at, part) in build(figure).iter().enumerate() {
                let corners = part.mesh.corners.len() / 6;
                assert!(
                    corners > 60,
                    "{figure:?} part {at} has only {corners} corners"
                );
                assert!(
                    part.mesh
                        .triangles
                        .iter()
                        .all(|c| usize::from(*c) < corners)
                );
                assert!(part.mesh.corners.iter().all(|c| c.is_finite()));
            }
        }
    }
}

// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! How the splashes move. Everything is a function of the time, so nothing has to be remembered.

use std::f32::consts::{PI, TAU};

use crate::figure::{Figure, tail_path};
use crate::light::{Kind, Spark};
use crate::math::{Pose, v};

/// How long a splash lasts. Then it is gone, whatever happens.
pub const SECONDS: f32 = 2.0;
/// The height of the scene. The width depends on the screen.
pub(crate) const TALL: f32 = 6.0;

/// The eight splashes. The number is what travels between the two browsers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Splash {
    /// Red hearts.
    Hearts = 0,
    /// Clapping hands.
    Clap = 1,
    /// A hand that says OK.
    Fine = 2,
    /// A shining star.
    Star = 3,
    /// An angry red face.
    Angry = 4,
    /// Our icon: the cat's tail with the bolt.
    Zap = 5,
    /// A smiling face.
    Smile = 6,
    /// A hand that waves goodbye.
    Bye = 7,
}

impl Splash {
    /// All splashes in the order of the buttons.
    pub const ALL: [Self; 8] = [
        Self::Hearts,
        Self::Clap,
        Self::Fine,
        Self::Star,
        Self::Angry,
        Self::Zap,
        Self::Smile,
        Self::Bye,
    ];

    /// The splash with this number.
    #[must_use]
    pub fn from_number(number: u8) -> Option<Self> {
        Self::ALL.get(usize::from(number)).copied()
    }
}

/// One figure in one picture.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Actor {
    pub(crate) figure: Figure,
    pub(crate) pose: Pose,
    /// Light that comes from the figure itself, from 0 to 1.
    pub(crate) glow: f32,
}

/// One picture: the figures, and all the light around them.
#[derive(Debug, Default)]
pub(crate) struct Scene {
    pub(crate) actors: Vec<Actor>,
    pub(crate) sparks: Vec<Spark>,
}

type Color = [f32; 3];
type Point = (f32, f32);

const WHITE: Color = [1.0, 1.0, 1.0];
const GOLD: Color = [1.0, 0.8, 0.22];
const ROSE: Color = [1.0, 0.24, 0.46];
const FLAME: Color = [1.0, 0.36, 0.08];
const ZAP: Color = [1.0, 0.9, 0.35];
const SKY: Color = [0.35, 0.72, 1.0];
const MINT: Color = [0.36, 0.95, 0.62];
const PARTY: [Color; 7] = [
    [1.0, 0.88, 0.24],
    [1.0, 0.33, 0.56],
    [0.25, 0.82, 1.0],
    [0.36, 0.9, 0.5],
    [1.0, 0.54, 0.12],
    [0.62, 0.45, 1.0],
    [1.0, 1.0, 1.0],
];

/// The picture of a splash, `t` seconds after its start. `wide` is the width of the scene.
pub(crate) fn scene(splash: Splash, t: f32, wide: f32) -> Scene {
    // Everything fits on narrow screens too.
    let size = (wide / 3.4).clamp(0.6, 1.0);
    let mut moment = Moment {
        t,
        wide,
        size,
        scene: Scene::default(),
    };
    match splash {
        Splash::Hearts => moment.hearts(),
        Splash::Clap => moment.clap(),
        Splash::Fine => moment.fine(),
        Splash::Star => moment.star(),
        Splash::Angry => moment.angry(),
        Splash::Zap => moment.zap(),
        Splash::Smile => moment.smile(),
        Splash::Bye => moment.bye(),
    }
    moment.scene
}

struct Moment {
    t: f32,
    wide: f32,
    /// The size of the main figure, so that it fits on the screen.
    size: f32,
    scene: Scene,
}

/// Many small things that fly away from one point.
#[derive(Clone, Copy)]
struct Throw {
    /// When, and for how long they can be seen.
    start: f32,
    long: f32,
    count: u8,
    /// Another number gives another firework.
    seed: u8,
    from: Point,
    /// In which direction, and how far to both sides of it. In degrees.
    way: f32,
    spread: f32,
    speed: f32,
    size: f32,
    /// In front of the main figure, or behind it if this is below 0.
    front: f32,
}

/// In all directions, unless something else is said.
const AROUND: Throw = Throw {
    start: 0.0,
    long: 0.9,
    count: 12,
    seed: 1,
    from: (0., 0.),
    way: 90.0,
    spread: 180.0,
    speed: 8.0,
    size: 0.1,
    front: 1.5,
};

impl Moment {
    fn add(&mut self, figure: Figure, pose: Pose, glow: f32) {
        self.scene.actors.push(Actor { figure, pose, glow });
    }

    /// 1 until `from`, then softly down to 0 at the end of the splash.
    fn end(&self, from: f32) -> f32 {
        1.0 - ease(span(self.t, from, SECONDS - 0.02))
    }

    /// Where something is between `start` and `start + long`, from 0 to 1. Nothing before and after.
    fn age(&self, start: f32, long: f32) -> Option<f32> {
        let age = (self.t - start) / long;
        (0.0..1.0).contains(&age).then_some(age)
    }

    // ---- Light ------------------------------------------------------------------------------

    /// The stage: everything gets a little darker, and beams of light turn behind the figure.
    fn shine(&mut self, color: Color, (x, y): Point, strong: f32) {
        let on = ease(span(self.t, 0.0, 0.2)) * self.end(1.55);
        let large = self.wide.max(0.55 * TALL);
        let piece = |kind, size: [f32; 2], color, power, solid| Spark {
            kind,
            place: v(x, y, -2.5),
            size,
            turn: 26.0 * self.t,
            color,
            power: f32::min(power, 1.0),
            solid,
            behind: true,
        };
        let pieces = [
            piece(
                Kind::Glow,
                [2.4 * large, 2.4 * large],
                [0.03, 0.0, 0.1],
                0.55 * on,
                1.0,
            ),
            piece(
                Kind::Beams,
                [4.3 * self.size; 2],
                color,
                0.95 * on * strong,
                0.3,
            ),
            piece(
                Kind::Glow,
                [2.5 * self.size; 2],
                color,
                0.85 * on * strong,
                0.25,
            ),
        ];
        self.scene.sparks.extend(pieces);
    }

    /// A ring runs away from a point.
    fn ring(&mut self, start: f32, (x, y): Point, large: f32, color: Color) {
        // Even the last one is over before the splash is.
        let long = (SECONDS - 0.02 - start).min(0.5);
        if let Some(age) = self.age(start, long) {
            let far = large * self.size * (1.0 - (1.0 - age).powi(3));
            self.scene.sparks.push(Spark {
                kind: Kind::Ring,
                place: v(x, y, -0.6),
                size: [far; 2],
                turn: 0.0,
                color,
                power: (1.0 - age).powf(1.3),
                solid: 0.35,
                behind: false,
            });
        }
    }

    /// Bright for a moment.
    fn flash(&mut self, start: f32, (x, y): Point, large: f32, color: Color) {
        if let Some(age) = self.age(start, 0.24) {
            self.scene.sparks.push(Spark {
                kind: Kind::Glow,
                place: v(x, y, 1.6),
                size: [large * self.size * (0.7 + 0.6 * age); 2],
                turn: 0.0,
                color,
                power: 0.75 * (1.0 - age).powi(2),
                solid: 0.4,
                behind: false,
            });
        }
    }

    /// A glint appears, turns a little and is gone.
    fn glint(&mut self, start: f32, long: f32, (x, y): Point, large: f32, color: Color) {
        if let Some(age) = self.age(start, long) {
            self.scene.sparks.push(Spark {
                kind: Kind::Glint,
                place: v(x, y, 1.7),
                size: [large * self.size * (age * PI).sin(); 2],
                turn: 45.0 * age - 20.0,
                color,
                power: 1.0,
                solid: 0.55,
                behind: false,
            });
        }
    }

    /// Glints in a circle around a point, one after the other.
    fn twinkle(&mut self, from: f32, to: f32, (x, y): Point, far: f32, color: Color) {
        for n in 0..9_u8 {
            let start = from + (to - from) * f32::from(n) / 9.0;
            let (s, c) = (f32::from(n) * 137.5 + 30.0).to_radians().sin_cos();
            let far = far * self.size * (0.8 + 0.35 * chance(n, 31));
            let large = 0.2 + 0.22 * chance(n, 32);
            self.glint(start, 0.42, (x + c * far, y + s * far), large, color);
        }
    }

    /// Goes through everything that was thrown: its number, its age from 0 to 1, where it is, and in
    /// which direction it left.
    fn thrown(&self, throw: Throw, drag: f32, fall: f32) -> Vec<(u8, f32, Point, f32)> {
        let one = |n: u8| {
            let late = 0.05 * chance(n, throw.seed + 40);
            let age = self.age(
                throw.start + late,
                throw.long * (0.75 + 0.25 * chance(n, throw.seed)),
            )?;
            let share = (f32::from(n) + chance(n, throw.seed + 1)) / f32::from(throw.count);
            let way = throw.way + throw.spread * (2.0 * share - 1.0);
            let speed = throw.speed * self.size * (0.45 + 0.55 * chance(n, throw.seed + 2));
            let seconds = age * throw.long;
            // The air slows it down, and it falls.
            let gone = (1.0 - (-drag * seconds).exp()) / drag;
            let (s, c) = way.to_radians().sin_cos();
            let x = throw.from.0 + c * speed * gone;
            let y = throw.from.1 + s * speed * gone - fall * (seconds - gone) / drag;
            Some((n, age, (x, y), way))
        };
        (0..throw.count).filter_map(one).collect()
    }

    fn confetti(&mut self, throw: Throw) {
        let end = self.end(1.6);
        for (n, age, (x, y), _) in self.thrown(throw, 3.4, 9.0) {
            let spin = 5.0 + 9.0 * chance(n, throw.seed + 3);
            let flip = (age * spin + TAU * chance(n, throw.seed + 4)).cos();
            let color = PARTY[usize::from(n.wrapping_add(throw.seed)) % PARTY.len()];
            // The side that looks away from the light is darker.
            let light = 0.78 + 0.22 * flip;
            let size = throw.size * (0.7 + 0.6 * chance(n, throw.seed + 5)) * end * pop(age * 9.0);
            self.scene.sparks.push(Spark {
                kind: Kind::Paper,
                place: v(x, y, if n % 3 == 0 { -1.0 } else { throw.front }),
                size: [size, size * 0.62 * flip.abs().max(0.08)],
                turn: 360.0
                    * (chance(n, throw.seed + 6) + age * (chance(n, throw.seed + 7) - 0.5) * 3.0),
                color: color.map(|c| c * light),
                power: 1.0,
                solid: 1.0,
                behind: false,
            });
        }
    }

    /// Glowing dust that is thrown and falls.
    fn dust(&mut self, throw: Throw, color: Color) {
        for (n, age, (x, y), _) in self.thrown(throw, 4.0, 5.0) {
            let glints = n % 2 == 0;
            let size = throw.size * (1.0 - age * age) * if glints { 1.7 } else { 0.8 };
            self.scene.sparks.push(Spark {
                kind: if glints { Kind::Glint } else { Kind::Glow },
                place: v(x, y, throw.front),
                size: [size; 2],
                turn: age * 120.0,
                color: if n % 3 == 0 { WHITE } else { color },
                power: 1.0 - age * age,
                solid: 0.4,
                behind: false,
            });
        }
    }

    /// Clouds that grow, get darker and are gone.
    fn smoke(&mut self, throw: Throw) {
        for (n, age, (x, y), _) in self.thrown(throw, 5.0, -2.0) {
            let size =
                throw.size * self.size * (0.5 + 0.9 * age) * (0.75 + 0.5 * chance(n, throw.seed));
            // Lit by the fire at first.
            let warm = (1.0 - 2.6 * age).max(0.0);
            let gray = 0.94 - 0.4 * age - 0.12 * chance(n, throw.seed + 1);
            self.scene.sparks.push(Spark {
                kind: Kind::Glow,
                place: v(x, y, throw.front),
                size: [size; 2],
                turn: 0.0,
                color: [gray, gray - 0.32 * warm, gray - 0.62 * warm],
                power: (1.0 - age).powf(1.2),
                solid: 1.0,
                behind: false,
            });
        }
    }

    /// Short lines of light, as in a comic when something hits hard.
    fn impact(&mut self, start: f32, (x, y): Point, from: f32, to: f32, color: Color) {
        let Some(age) = self.age(start, 0.24) else {
            return;
        };
        for n in 0..10_u8 {
            let way = f32::from(n) * 36.0 + 14.0 * chance(n, 50);
            let (s, c) = way.to_radians().sin_cos();
            let far = from + (to - from) * (1.0 - (1.0 - age).powi(2));
            let long = 0.34 * (1.0 - age) * (0.7 + 0.6 * chance(n, 51));
            self.scene.sparks.push(Spark {
                kind: Kind::Streak,
                place: v(x + c * far * self.size, y + s * far * self.size, 1.5),
                size: [long * self.size, 0.055 * self.size],
                turn: way,
                color,
                power: 1.0,
                solid: 0.7,
                behind: false,
            });
        }
    }

    /// Small figures fly away in all directions, and get smaller until they are gone.
    fn figures(&mut self, figure: Figure, throw: Throw) {
        for (n, age, (x, y), way) in self.thrown(throw, 3.6, 2.0) {
            let size = throw.size * (0.7 + 0.5 * chance(n, throw.seed + 8));
            let size = size * self.size * pop(age * 7.0) * (1.0 - ease(span(age, 0.45, 1.0)));
            let pose = Pose::at(x, y, throw.front)
                .turned_z(way - 90.0)
                .turned_y(age * 300.0 * (chance(n, throw.seed + 9) - 0.4));
            self.add(figure, pose.scaled(size), 0.2);
        }
    }

    // ---- The eight splashes -----------------------------------------------------------------

    /// A big heart beats, small ones fly around it, and at the end it bursts into many.
    fn hearts(&mut self) {
        const BURST: f32 = 1.62;
        let (t, wide, size) = (self.t, self.wide, self.size);
        let middle = (0., 0.15);
        self.shine(ROSE, middle, 1.0);
        let beat: f32 = [0.48, 0.68, 1.08, 1.28]
            .map(|at| bump(t, at, 0.055))
            .iter()
            .sum();
        let swell = 0.32 * ease(span(t, 1.46, BURST));
        let gone = 1.0 - span(t, BURST, BURST + 0.04);
        let big = pop(t / 0.3) * (1.0 + 0.2 * beat + swell) * gone * 1.12 * size;
        let pose = Pose::at(middle.0, middle.1, 0.)
            .turned_z(5.0 * (t * 5.0).sin())
            .turned_y(20.0 * (t * 3.4).sin());
        self.add(Figure::Heart, pose.scaled(big), 0.22 * beat + swell);
        for start in [0.1, 0.48, 1.08, BURST] {
            self.ring(start, middle, 3.0, ROSE);
        }
        self.flash(BURST, middle, 2.6, [1.0, 0.75, 0.85]);
        let hearts = Throw {
            from: middle,
            ..AROUND
        };
        for (start, count, seed, speed, large) in [
            (0.1, 9, 3, 8.5, 0.24),
            (0.48, 7, 13, 9.5, 0.2),
            (1.08, 7, 23, 9.5, 0.2),
            (BURST, 16, 33, 13.0, 0.3),
        ] {
            let long = (SECONDS - 0.06 - start).min(0.8);
            self.figures(
                Figure::Heart,
                // As long as the big heart is there, they come from behind it.
                Throw {
                    start,
                    long,
                    count,
                    seed,
                    speed,
                    size: large,
                    front: if start < BURST { -0.9 } else { 0.8 },
                    ..hearts
                },
            );
        }
        self.dust(
            Throw {
                start: BURST,
                long: 0.32,
                count: 20,
                seed: 60,
                speed: 13.0,
                size: 0.14,
                ..hearts
            },
            ROSE,
        );
        for n in 0..12 {
            let [x, late, sway, large] = [0, 1, 2, 3].map(|salt| chance(n, salt));
            let Some(age) = self.age(0.05 + 0.65 * late, 1.2) else {
                continue;
            };
            let x = (x - 0.5) * wide * 1.05 + 0.22 * (age * 6.0 + sway * TAU).sin();
            let y = TALL * (1.15 * age.powf(0.85) - 0.58);
            let turn = 26.0 * (age * 5.0 + sway * TAU).sin();
            let grow = pop(age * 5.0) * (1.0 - ease(span(age, 0.7, 1.0)));
            let pose = Pose::at(x, y, -0.8).turned_z(turn).turned_y(turn * 1.6);
            self.add(
                Figure::Heart,
                pose.scaled((0.14 + 0.2 * large) * grow),
                0.05,
            );
        }
        self.twinkle(0.3, 1.5, middle, 1.7, [1.0, 0.86, 0.92]);
    }

    /// Two arms come from the lower corners and clap six times. Every clap throws confetti.
    fn clap(&mut self) {
        /// When the hands meet for the first time, and how long until the next time.
        const FIRST: f32 = 0.28;
        const AGAIN: f32 = 0.24;
        let (t, size) = (self.t, self.size);
        let place = (0., 0.75 * size);
        self.shine(GOLD, place, 0.8);
        let last = FIRST + 5.0 * AGAIN;
        let apart = if (FIRST..last).contains(&t) {
            0.62 * ((t - FIRST) / AGAIN * PI).sin().abs()
        } else {
            1.3 * (1.0 - ease(span(t, 0.0, FIRST)) + ease(span(t, last + 0.08, 1.9)))
        };
        let away = 4.8 * (1.0 - ease(span(t, 0.0, 0.24)) + ease(span(t, 1.62, SECONDS - 0.04)));
        let hit: f32 = (0..6_u8)
            .map(|n| bump(t, FIRST + AGAIN * f32::from(n), 0.035))
            .sum();
        for side in [-1.0_f32, 1.0] {
            let pose = Pose::at(
                side * (0.47 + apart) * size,
                (-1.1 + 0.1 * hit) * size - away,
                0.,
            )
            .turned_z(side * (12.0 + 12.0 * apart))
            .turned_y(side * 66.0)
            .scaled((1.3 + 0.06 * hit) * size);
            // There is only a right hand, so the left one is its mirror image.
            let pose = if side < 0.0 {
                pose
            } else {
                pose.sized(-1., 1., 1.)
            };
            self.add(Figure::Hand, pose, 0.12 * hit);
        }
        for n in 0..6_u8 {
            let start = FIRST + AGAIN * f32::from(n);
            self.flash(start, place, 1.15, [1.0, 0.95, 0.7]);
            self.impact(start, place, 0.75, 1.65, WHITE);
            if n % 2 == 0 {
                self.ring(start, place, 2.2, GOLD);
            }
            let paper = Throw {
                start,
                long: 1.3,
                count: 14,
                seed: 70 + n * 9,
                from: place,
                spread: 100.0,
                speed: 13.0,
                size: 0.1,
                ..AROUND
            };
            self.confetti(paper);
        }
    }

    /// The hand swings in, and a ring of light runs out of the ring of its fingers.
    fn fine(&mut self) {
        const TING: f32 = 0.5;
        let (t, size) = (self.t, self.size);
        let middle = (0., 0.35 * size);
        self.shine(MINT, middle, 0.9);
        let nod = bump(t, 0.95, 0.09) + bump(t, 1.25, 0.09);
        let leave = ease(span(t, 1.62, SECONDS - 0.04));
        let y = -0.95 * size + 0.05 * (t * 11.0).sin() - 5.4 * (1.0 - pop(t / 0.42) + leave);
        let swing = 1.0 - ease(span(t, 0.0, 0.5));
        let pose = Pose::at((-0.26 + 0.9 * swing) * size, y, 0.)
            .turned_z(-5.0 - 38.0 * swing + 4.0 * (t * 6.0).sin())
            .turned_y(-150.0 * swing - 8.0)
            .turned_x(16.0 * nod);
        let hit = bump(t, TING, 0.08);
        self.add(
            Figure::Fine,
            pose.scaled((1.42 + 0.16 * hit + 0.12 * nod) * size),
            0.25 * hit,
        );
        // Where the ring of the fingers is.
        let ring = (0.86 * size, 0.62 * size);
        self.flash(TING, ring, 1.0, WHITE);
        for (start, large, color) in [
            (TING, 3.4, MINT),
            (TING + 0.1, 2.6, GOLD),
            (0.95, 2.6, MINT),
            (1.25, 2.6, GOLD),
        ] {
            self.ring(start, ring, large, color);
        }
        self.glint(TING, 0.55, ring, 0.95, WHITE);
        let sparks = Throw {
            start: TING,
            count: 22,
            seed: 90,
            from: ring,
            speed: 11.0,
            size: 0.13,
            ..AROUND
        };
        self.dust(sparks, MINT);
        for (start, seed) in [(TING, 100), (0.95, 120), (1.25, 140)] {
            self.confetti(Throw {
                start,
                long: 1.1,
                count: 13,
                seed,
                from: ring,
                speed: 11.0,
                size: 0.09,
                ..AROUND
            });
        }
        self.twinkle(0.6, 1.5, middle, 1.75, WHITE);
    }

    /// A shooting star flies in, stops, and shines.
    fn star(&mut self) {
        const STOP: f32 = 0.42;
        let (t, wide, size) = (self.t, self.wide, self.size);
        let middle = (0., 0.15);
        self.shine(
            GOLD,
            middle,
            span(t, 0.2, 0.55) * (1.0 + 0.4 * bump(t, 1.0, 0.2)),
        );
        // From the lower left, in a bow.
        let fly = |t: f32| {
            let s = 1.0 - (1.0 - span(t, 0.0, STOP)).powi(2);
            let x = -(0.62 * wide + 0.6) * (1.0 - s);
            (x, middle.1 - 3.6 * (1.0 - s) + 1.7 * (s * PI).sin())
        };
        let (x, y) = fly(t);
        let spin = 900.0 * (1.0 - (1.0 - span(t, 0.0, 1.0)).powi(3));
        let shine = bump(t, 1.0, 0.16);
        let leave = 1.0 - ease(span(t, 1.66, 1.8));
        let grow = (0.45 + 0.55 * span(t, 0.0, STOP))
            * (1.0 + 0.3 * bump(t, STOP + 0.05, 0.07) + 0.12 * shine);
        let pose = Pose::at(x, y, 0.)
            .turned_z(-8.0 + 5.0 * (t * 5.0).sin())
            .turned_y(spin)
            .scaled(1.4 * size * grow * leave * span(t, 0.0, 0.03));
        self.add(
            Figure::Star,
            pose,
            0.1 + 0.6 * shine + 0.5 * span(t, 1.55, 1.66),
        );
        // Its tail of light.
        for n in 0..26_u8 {
            let back = f32::from(n) * 0.017;
            if t > back && t - back < STOP {
                let (x, y) = fly(t - back);
                let off = 0.3 * size * (chance(n, 1) - 0.5) * (1.0 + 4.0 * back);
                let fade = 1.0 - f32::from(n) / 26.0;
                self.scene.sparks.push(Spark {
                    kind: if n % 3 == 0 { Kind::Glint } else { Kind::Glow },
                    place: v(x + off, y - off, -0.5),
                    size: [(0.2 + 0.42 * fade) * size; 2],
                    turn: f32::from(n) * 33.0,
                    color: if n % 3 == 0 { WHITE } else { GOLD },
                    power: fade,
                    solid: 0.3,
                    behind: false,
                });
            }
        }
        self.flash(STOP, middle, 1.9, [1.0, 0.95, 0.7]);
        self.ring(STOP, middle, 3.3, GOLD);
        self.impact(STOP, middle, 1.4, 2.5, WHITE);
        for (start, count, seed) in [(STOP, 9, 3), (1.0, 9, 13)] {
            self.figures(
                Figure::Star,
                Throw {
                    start,
                    long: 0.8,
                    count,
                    seed,
                    from: middle,
                    speed: 13.0,
                    size: 0.24,
                    front: -0.9,
                    ..AROUND
                },
            );
        }
        self.ring(1.0, middle, 3.3, WHITE);
        // The glint in the middle: two long, thin rays, once small and once large.
        self.glint(0.86, 0.5, (0.42 * size, 0.75 * size), 1.9, WHITE);
        for (start, seed) in [(STOP, 60), (1.0, 80), (1.66, 100)] {
            let long = (SECONDS - 0.04 - start).min(0.9);
            self.dust(
                Throw {
                    start,
                    long,
                    count: 24,
                    seed,
                    from: middle,
                    speed: 15.0,
                    size: 0.15,
                    front: if start > 1.5 { 1.5 } else { -0.7 },
                    ..AROUND
                },
                GOLD,
            );
        }
        self.flash(1.66, middle, 1.9, WHITE);
        self.twinkle(0.55, 1.5, middle, 1.9, [1.0, 0.95, 0.7]);
    }

    /// The face swells, burns and steams until it explodes.
    fn angry(&mut self) {
        const BOOM: f32 = 1.55;
        let (t, size) = (self.t, self.size);
        let rage = ease(span(t, 0.2, 1.45));
        let alive = 1.0 - span(t, BOOM, BOOM + 0.05);
        self.shine([1.0, 0.16, 0.05], (0., 0.), 0.6 + 0.5 * rage);
        let shake = (0.03 + 0.12 * rage) * alive;
        let (x, y) = (shake * (t * 71.0).sin(), shake * 0.6 * (t * 57.0).cos());
        let throb = 0.07 * rage * (t * 24.0).sin();
        let last = 0.3 * ease(span(t, BOOM - 0.14, BOOM));
        let grow = pop(t / 0.28) * (1.0 + 0.2 * rage + throb + last) * alive * 1.1 * size;
        let pose = Pose::at(x, y - 0.1, 0.)
            .turned_z(6.0 * (t * 33.0).sin() * rage)
            .turned_x(8.0 * rage)
            .scaled(grow);
        self.add(Figure::Angry, pose, 0.12 + 0.4 * rage + last);
        // Flames on its head. Each one rises for a third of a second.
        let burn = span(t, 0.25, 0.7) * alive;
        for n in 0..64_u8 {
            let long = 0.36 + 0.16 * chance(n, 3);
            let age = (t / long + chance(n, 1)).fract();
            let across = 2.0 * chance(n, 2) - 1.0;
            let crown = (1.0 - across * across * 0.72).sqrt();
            let high = age * (0.7 + 1.15 * (1.0 - across.abs())) * (0.5 + 0.6 * rage);
            let sway = 0.1 * (t * 13.0 + f32::from(n)).sin() * age;
            let large = 0.46
                * (1.0 - age).powf(0.6)
                * (0.75 + 0.5 * chance(n, 4))
                * burn
                * (0.8 + 0.3 * rage);
            // Yellow at the root, then orange, then red.
            let color = [1.0, 0.86 - 0.74 * age, 0.3 * (1.0 - 1.6 * age).max(0.0)];
            self.scene.sparks.push(Spark {
                kind: Kind::Glow,
                place: v(
                    x + (across * 0.86 + sway) * grow,
                    y - 0.1 + (0.62 * crown + high) * grow,
                    -0.4,
                ),
                size: [large * size, 1.35 * large * size],
                turn: 0.0,
                color,
                power: 0.95 * (1.0 - age * age),
                solid: 0.45,
                behind: false,
            });
        }
        // Steam shoots out of its ears.
        for n in 0..20_u8 {
            let Some(age) = self.age(0.6 + 0.045 * f32::from(n), 0.4) else {
                continue;
            };
            let ear = if n % 2 == 0 { -1.0 } else { 1.0 };
            let x = ear * (1.05 + 1.5 * age.sqrt()) * size;
            let y = (0.12 + (0.25 + 0.7 * chance(n, 1)) * age) * size;
            let puff = (0.14 + 0.26 * age) * (1.0 - ease(span(age, 0.4, 1.0))) * size;
            self.add(Figure::Puff, Pose::at(x, y, 0.2).scaled(puff), 0.1);
        }
        let middle = (0., 0.);
        self.flash(BOOM, middle, 3.4, [1.0, 0.85, 0.5]);
        self.ring(BOOM, middle, 3.8, FLAME);
        self.impact(BOOM, middle, 0.9, 2.9, [1.0, 0.8, 0.3]);
        let boom = Throw {
            start: BOOM,
            long: 0.42,
            from: middle,
            speed: 15.0,
            ..AROUND
        };
        self.smoke(Throw {
            count: 22,
            seed: 7,
            size: 0.62,
            speed: 11.0,
            ..boom
        });
        self.dust(
            Throw {
                count: 30,
                seed: 27,
                size: 0.17,
                ..boom
            },
            FLAME,
        );
        self.dust(
            Throw {
                start: 0.5,
                long: 1.0,
                count: 16,
                seed: 47,
                from: (0., 0.7 * size),
                spread: 60.0,
                speed: 9.0,
                size: 0.1,
                ..AROUND
            },
            FLAME,
        );
    }

    /// The tail whips up, and its tip strikes three times.
    fn zap(&mut self) {
        const STRIKES: [f32; 3] = [0.5, 0.85, 1.2];
        let (t, size) = (self.t, self.size);
        let strike: f32 = STRIKES.map(|at| bump(t, at + 0.02, 0.045)).iter().sum();
        let leave = ease(span(t, 1.62, 1.95));
        let grow = pop(t / 0.36) * 1.18 * size;
        let whip = 34.0 * (1.0 - ease(span(t, 0.0, 0.42))) * (t * 15.0).cos();
        let sway = whip + 7.0 * (t * 6.0).sin() * self.end(1.4);
        let tail = Pose::at(0., -0.4 * size + 5.6 * leave * leave, 0.)
            .turned_y(16.0 * (t * 3.0).sin())
            .turned_z(sway)
            .scaled(grow * (1.0 - 0.6 * leave));
        let path = tail_path();
        let tip = path[path.len() - 1];
        let bolt = tail.moved(tip.x - 0.08, tip.y + 0.42, 0.08).turned_z(8.0);
        let at = bolt.apply(v(0., 0., 0.));
        let point = (at.x, at.y);
        self.shine(SKY, point, 0.75 + 0.6 * strike);
        self.add(Figure::Tail, tail, 0.0);
        let large = pop((t - 0.24) / 0.26) * (1.0 + 0.45 * strike);
        self.add(Figure::Bolt, bolt.scaled(large), 0.1 + strike);
        for (n, start) in (0_u8..).zip(STRIKES) {
            self.flash(start, point, 1.8, [0.85, 0.95, 1.0]);
            self.ring(start, point, 3.2, if n == 1 { SKY } else { ZAP });
            self.dust(
                Throw {
                    start,
                    long: 0.7,
                    count: 20,
                    seed: 30 + 20 * n,
                    from: point,
                    speed: 13.0,
                    size: 0.14,
                    ..AROUND
                },
                ZAP,
            );
            self.lightning(start, n, point);
        }
        self.figures(
            Figure::Bolt,
            Throw {
                start: STRIKES[0],
                long: 0.9,
                count: 9,
                seed: 5,
                from: point,
                speed: 13.0,
                size: 0.3,
                front: -0.9,
                ..AROUND
            },
        );
        self.twinkle(0.5, 1.6, point, 1.6, WHITE);
    }

    /// Crooked lines of light in several directions, for a moment.
    fn lightning(&mut self, start: f32, turn: u8, (x, y): Point) {
        const LONG: f32 = 0.26;
        let Some(age) = self.age(start, LONG) else {
            return;
        };
        // It jumps to another way four times.
        let jump = f32_to_u8(age * 4.0);
        for arm in 0..5_u8 {
            let seed = 60 + arm * 7 + turn * 35 + jump * 3;
            let mut way = f32::from(arm) * 72.0 + 50.0 * chance(arm, seed) + 40.0 * f32::from(turn);
            let mut from = v(x, y, 0.9);
            for joint in 0..6_u8 {
                way += 90.0 * (chance(joint, seed) - 0.5);
                let long = (0.3 + 0.22 * chance(joint, seed + 1)) * self.size;
                let (s, c) = way.to_radians().sin_cos();
                let to = from + v(c * long, s * long, 0.);
                let middle = (from + to) * 0.5;
                let thin = 1.0 - f32::from(joint) / 7.0;
                for (wide, color, power) in [(0.2, SKY, 0.7), (0.055, WHITE, 1.0)] {
                    self.scene.sparks.push(Spark {
                        kind: Kind::Streak,
                        place: middle,
                        size: [0.72 * long, wide * thin * self.size],
                        turn: way,
                        color,
                        power: power * (1.0 - age * age),
                        solid: 0.4,
                        behind: false,
                    });
                }
                from = to;
            }
        }
    }

    /// The face falls in, bounces, laughs until it cries, and jumps away.
    fn smile(&mut self) {
        let (t, size) = (self.t, self.size);
        let (high, squash) = bounce(t);
        let laugh = span(t, 0.82, 0.95) * self.end(1.5);
        let ha = (t * 27.0).sin().abs();
        // Before it jumps, it goes down a little.
        let crouch = bump(t, 1.6, 0.06);
        let jump = ease(span(t, 1.62, SECONDS - 0.05));
        let y = -0.2 + high * 3.6 + 0.12 * laugh * ha - 0.25 * crouch + 5.6 * jump * jump;
        let broad = 1.0 + squash + 0.05 * laugh * (1.0 - ha) + 0.2 * crouch - 0.12 * jump;
        self.shine([1.0, 0.72, 0.15], (0., -0.1), 0.95 * span(t, 0.2, 0.4));
        let lean = 13.0 * (t * 8.5).sin() * laugh;
        let pose = Pose::at(0., y, 0.)
            .turned_z(lean + 12.0 * (t * 4.2).sin() * (1.0 - laugh) * self.end(1.4))
            .turned_x(-6.0 - 10.0 * laugh)
            .turned_y(360.0 * jump);
        let large = 1.42 * size;
        self.add(
            Figure::Smile,
            pose.sized(broad, 1.0 / (broad * broad), broad)
                .scaled(large),
            0.05,
        );
        // Where it lands.
        let ground = (0., -0.2 - 0.9 * large);
        for (start, count) in [(0.3, 22), (0.62, 10)] {
            self.ring(start, ground, 2.4, GOLD);
            self.confetti(Throw {
                start,
                long: 1.4,
                count,
                seed: 150 + count,
                from: ground,
                spread: 75.0,
                speed: 17.0,
                size: 0.1,
                ..AROUND
            });
        }
        self.impact(0.3, ground, 0.9, 2.0, WHITE);
        // Tears of joy fly to both sides.
        for n in 0..18_u8 {
            let Some(age) = self.age(0.9 + 0.038 * f32::from(n), 0.42) else {
                continue;
            };
            let eye = if n % 2 == 0 { -1.0 } else { 1.0 };
            let out = 1.0 + 0.5 * chance(n, 1);
            let x = eye * (0.62 + 1.25 * age * out) * large * 0.8;
            let up = 0.9 + 0.5 * chance(n, 2);
            let y = y + (0.12 + up * age - 1.9 * age * age) * large * 0.9;
            let falls = eye * -(90.0 - 90.0 * age * 1.4);
            let drop = 0.17 * size * pop(age * 6.0) * (1.0 - ease(span(age, 0.7, 1.0)));
            let pose = Pose::at(x, y, 1.2).turned_z(falls);
            self.add(Figure::Tear, pose.scaled(drop), 0.15);
        }
        self.twinkle(0.35, 1.5, (0., 0.), 1.85, WHITE);
    }

    /// The hand rises and waves, and small hearts come with it.
    fn bye(&mut self) {
        let (t, size) = (self.t, self.size);
        let middle = (0., 0.35 * size);
        self.shine(SKY, middle, 0.85);
        let waving = span(t, 0.25, 0.4) * (1.0 - span(t, 1.5, 1.65));
        let wave = 27.0 * ((t - 0.3) * 13.5).sin() * waving;
        let leave = ease(span(t, 1.62, SECONDS - 0.04));
        let y = -1.3 * size - 5.4 * (1.0 - pop(t / 0.4) + leave);
        let pose = Pose::at(0., y, 0.)
            .turned_z(wave)
            .turned_y(-12.0 + 14.0 * (t * 6.7).cos() * waving)
            .turned_x(-6.0);
        self.add(Figure::Hand, pose.scaled(1.46 * size), 0.05);
        // Lines beside the hand show how fast it waves.
        for side in [-1.0_f32, 1.0] {
            for n in 0..3_u8 {
                let near = (side * wave / 27.0).max(0.0);
                let place = 28.0 - 9.0 * f32::from(n);
                let (s, c) = (90.0 - side * (place + 20.0)).to_radians().sin_cos();
                let far = (3.0 + 0.14 * f32::from(n)) * size;
                self.scene.sparks.push(Spark {
                    kind: Kind::Streak,
                    place: v(c * far, y + s * far, 0.8),
                    size: [0.3 * size, 0.07 * size],
                    turn: 90.0 - side * (place + 20.0) - 90.0,
                    color: WHITE,
                    power: near * waving,
                    solid: 0.8,
                    behind: false,
                });
            }
        }
        for (start, seed) in [(0.35, 10), (0.8, 20), (1.25, 30)] {
            self.figures(
                Figure::Heart,
                Throw {
                    start,
                    long: 0.75,
                    count: 6,
                    seed,
                    from: middle,
                    spread: 80.0,
                    speed: 13.0,
                    size: 0.24,
                    front: -0.9,
                    ..AROUND
                },
            );
            self.confetti(Throw {
                start,
                long: 1.1,
                count: 10,
                seed: 170 + seed,
                from: middle,
                spread: 95.0,
                speed: 13.0,
                size: 0.09,
                ..AROUND
            });
        }
        self.ring(0.32, middle, 2.8, SKY);
        self.twinkle(0.35, 1.55, middle, 1.8, WHITE);
    }
}

/// The height of a bouncing ball and how flat it is pressed.
fn bounce(t: f32) -> (f32, f32) {
    // Each flight: when it starts, how long it takes and how high it goes.
    const HOPS: [(f32, f32, f32); 3] = [(-0.3, 0.6, 1.5), (0.3, 0.32, 0.22), (0.62, 0.2, 0.07)];
    // Each landing: when, and how hard.
    const HITS: [(f32, f32); 3] = [(0.3, 0.25), (0.62, 0.14), (0.82, 0.06)];
    let high = HOPS.iter().map(|(start, long, top)| {
        let s = ((t - start) / long).clamp(0.0, 1.0);
        4.0 * top * s * (1.0 - s)
    });
    let squash = HITS.iter().map(|(at, hard)| hard * bump(t, *at, 0.07));
    (high.sum(), squash.sum())
}

/// 0 before `from`, 1 after `to`, and a straight line between them.
fn span(t: f32, from: f32, to: f32) -> f32 {
    ((t - from) / (to - from)).clamp(0.0, 1.0)
}

/// Starts and stops softly.
fn ease(s: f32) -> f32 {
    s * s * (3.0 - 2.0 * s)
}

/// Goes from 0 to 1, shoots past it once and comes back.
fn pop(s: f32) -> f32 {
    let s = s.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.9 * s * s * s + 1.9 * s * s
}

/// A soft hill of height 1 around the time `at`.
fn bump(t: f32, at: f32, wide: f32) -> f32 {
    let s = (t - at) / wide;
    (-s * s * 2.0).exp()
}

/// The whole part of a small number.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "it is small and never negative"
)]
fn f32_to_u8(number: f32) -> u8 {
    number as u8
}

/// A number from 0 to 1 that looks random, but is the same every time.
fn chance(n: u8, salt: u8) -> f32 {
    let mut mixed = (u32::from(n) << 8 | u32::from(salt)).wrapping_add(0x6d2b_79f5);
    for shift in [15, 13, 16] {
        mixed = (mixed ^ mixed >> shift).wrapping_mul(0x85eb_ca6b);
    }
    f32::from((mixed >> 20).to_le_bytes()[0]) / 255.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v;

    /// The lowest and highest point that a figure can reach, and how large it is.
    fn extent(actor: &Actor) -> (f32, f32, f32) {
        let middle = actor.pose.apply(v(0., 0., 0.));
        let size = (actor.pose.apply(v(0., 1., 0.)) - middle).length();
        let (down, up) = match actor.figure {
            Figure::Hand | Figure::Fine => (-3.3, 2.0),
            Figure::Tail => (-1.8, 1.8),
            _ => (-1.1, 1.1),
        };
        (middle.y + down * size, middle.y + up * size, size)
    }

    #[test]
    fn numbers_and_splashes_belong_together() {
        for splash in Splash::ALL {
            assert_eq!(Splash::from_number(splash as u8), Some(splash));
        }
        assert_eq!(Splash::from_number(8), None);
    }

    /// The size of the largest thing that can be seen at a moment, and how bright the light is.
    fn seen(splash: Splash, t: f32, wide: f32) -> (f32, f32) {
        let picture = scene(splash, t, wide);
        let on_screen = |actor: &Actor| {
            let (low, high, size) = extent(actor);
            (high > -TALL / 2.0 && low < TALL / 2.0 && size > 0.02).then_some(size)
        };
        let large = picture.actors.iter().filter_map(on_screen);
        let bright = picture.sparks.iter().map(|spark| {
            let [wide, high] = spark.size;
            spark.power * wide.min(high).min(1.0)
        });
        (large.fold(0.0, f32::max), bright.fold(0.0, f32::max))
    }

    #[test]
    fn every_splash_starts_and_ends_empty() {
        for splash in Splash::ALL {
            for wide in [2.7, 6.0, 10.0] {
                let (large, bright) = seen(splash, 0.0, wide);
                assert!(
                    large < 0.05 && bright < 0.05,
                    "{splash:?} starts with {large}, {bright}"
                );
                let (large, bright) = seen(splash, SECONDS - 0.001, wide);
                assert!(
                    large < 0.07 && bright < 0.12,
                    "{splash:?} ends with {large}, {bright}"
                );
                let (large, bright) = seen(splash, 1.0, wide);
                assert!(
                    large > 0.4 && bright > 0.4,
                    "{splash:?} shows nothing in the middle"
                );
            }
        }
    }

    #[test]
    fn every_splash_moves_all_the_time() {
        for splash in Splash::ALL {
            // At the end, some have burst already.
            for step in 2..=15_u8 {
                let at = |t| scene(splash, t, 3.0).actors;
                let t = f32::from(step) / 10.0;
                let now = at(t);
                // Something that turns round stands still for a moment, so look twice.
                let moved = [at(t + 0.05), at(t + 0.1)].iter().any(|then| {
                    now.len() != then.len()
                        || now.iter().zip(then).any(|(a, b)| {
                            let far = |at| (a.pose.apply(at) - b.pose.apply(at)).length();
                            far(v(0., 1., 0.)).max(far(v(1., 0., 0.))) > 0.01
                        })
                });
                assert!(moved, "{splash:?} stands still at {t}");
            }
        }
    }

    #[test]
    fn nothing_leaves_the_world_of_numbers() {
        for splash in Splash::ALL {
            for step in 0..=200_u8 {
                let picture = scene(splash, f32::from(step) / 100.0, 3.0);
                for actor in picture.actors {
                    assert!(
                        actor.pose.0.iter().all(|n| n.is_finite()),
                        "{splash:?} at {step}"
                    );
                }
                // The graphics card gets all of them at once.
                assert!(picture.sparks.len() < 320, "{}", picture.sparks.len());
                for spark in picture.sparks {
                    let [wide, high] = spark.size;
                    let all = [
                        spark.place.x,
                        spark.place.y,
                        wide,
                        high,
                        spark.turn,
                        spark.power,
                    ];
                    assert!(all.iter().all(|n| n.is_finite()), "{splash:?} at {step}");
                    assert!(
                        (0.0..=1.01).contains(&spark.power.max(0.0)),
                        "{splash:?} at {step}: {}",
                        spark.power
                    );
                }
            }
        }
    }
}

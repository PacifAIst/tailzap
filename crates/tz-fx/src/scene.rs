//! How the figures move. Everything is a function of the time, so nothing has to be remembered.

use std::f32::consts::{PI, TAU};

use crate::figure::{Figure, tail_path};
use crate::math::Pose;

/// How long a splash lasts.
pub const SECONDS: f32 = 2.2;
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

/// The figures of a splash, `t` seconds after its start. `wide` is the width of the scene.
pub(crate) fn scene(splash: Splash, t: f32, wide: f32) -> Vec<Actor> {
    // Everything fits on narrow screens too.
    let size = (wide / 3.4).clamp(0.6, 1.0);
    let mut moment = Moment {
        t,
        wide,
        size,
        actors: Vec::new(),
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
    moment.actors
}

struct Moment {
    t: f32,
    wide: f32,
    /// The size of the main figure, so that it fits on the screen.
    size: f32,
    actors: Vec<Actor>,
}

/// A firework of small figures.
struct Burst {
    figure: Figure,
    count: u8,
    /// Another number gives another firework.
    seed: u8,
    from: (f32, f32),
    far: f32,
    size: f32,
}

impl Moment {
    fn add(&mut self, figure: Figure, pose: Pose, glow: f32) {
        self.actors.push(Actor { figure, pose, glow });
    }

    /// 1 until `from`, then softly down to 0 at the end of the splash.
    fn end(&self, from: f32) -> f32 {
        1.0 - ease(span(self.t, from, SECONDS))
    }

    /// Where something is between `start` and `start + long`, from 0 to 1. Nothing before and after.
    fn age(&self, start: f32, long: f32) -> Option<f32> {
        let age = (self.t - start) / long;
        (0.0..1.0).contains(&age).then_some(age)
    }

    /// A big heart beats twice, and small ones rise around it.
    fn hearts(&mut self) {
        let (t, wide) = (self.t, self.wide);
        let beat = 1.0 + 0.16 * bump(t, 0.55, 0.16) + 0.16 * bump(t, 0.95, 0.16);
        let big = pop(t / 0.4) * beat * self.end(1.75) * 1.05 * self.size;
        let turn = 16.0 * (t * 2.4).sin();
        self.add(
            Figure::Heart,
            Pose::at(0., 0.1, 0.).turned_y(turn).scaled(big),
            0.,
        );
        for n in 0..18 {
            let [x, late, sway, large] = [0, 1, 2, 3].map(|salt| chance(n, salt));
            let Some(age) = self.age(0.75 * late, 1.4) else {
                continue;
            };
            let x = (x - 0.5) * wide * 1.05 + 0.25 * (age * 6.0 + sway * TAU).sin();
            let y = TALL * (1.12 * age.powf(0.8) - 0.58);
            let turn = 26.0 * (age * 5.0 + sway * TAU).sin();
            let grow = pop(age * 5.0) * (1.0 - ease(span(age, 0.72, 1.0)));
            let pose = Pose::at(x, y, 0.).turned_z(turn).turned_y(turn * 1.6);
            self.add(Figure::Heart, pose.scaled((0.16 + 0.2 * large) * grow), 0.);
        }
    }

    /// Two arms come from the lower corners. The hands meet at 0.35 s, and then every 0.3 s.
    fn clap(&mut self) {
        let (t, size) = (self.t, self.size);
        let apart = if (0.35..1.85).contains(&t) {
            0.75 * ((t - 0.35) / 0.3 * PI).sin().abs()
        } else {
            1.4 * (1.0 - ease(span(t, 0.0, 0.35)) + ease(span(t, 1.85, 2.15)))
        };
        let away = 4.6 * (1.0 - ease(span(t, 0.0, 0.3)) + ease(span(t, 1.85, SECONDS)));
        for side in [-1.0_f32, 1.0] {
            let pose = Pose::at(side * (0.5 + apart) * size, -size - away, 0.)
                .turned_z(side * (13.0 + 7.0 * apart))
                .turned_y(side * 66.0)
                .scaled(1.25 * size);
            // There is only a right hand, so the left one is its mirror image.
            let pose = if side < 0.0 {
                pose
            } else {
                pose.sized(-1., 1., 1.)
            };
            self.add(Figure::Hand, pose, 0.);
        }
        for seed in 0..5 {
            if let Some(age) = self.age(0.35 + 0.3 * f32::from(seed), 0.42) {
                let from = (0., 1.1 * size);
                let stars = Burst {
                    figure: Figure::Star,
                    count: 7,
                    seed,
                    from,
                    far: 1.9,
                    size: 0.17,
                };
                self.burst(&stars, age);
            }
        }
    }

    /// The hand turns towards us, and nods twice.
    fn fine(&mut self) {
        let (t, size) = (self.t, self.size);
        let nod = 9.0 * bump(t, 0.95, 0.18) + 9.0 * bump(t, 1.35, 0.18);
        let y = -0.9 * size - 5.0 * (1.0 - pop(t / 0.5) + ease(span(t, 1.75, SECONDS)));
        let pose = Pose::at(-0.12 * size, y, 0.)
            .turned_y(-80.0 * (1.0 - ease(span(t, 0.0, 0.7))) - 8.0)
            .turned_x(nod)
            .turned_z(-5.0);
        self.add(Figure::Fine, pose.scaled(1.4 * size), 0.);
        for n in 0..4_u8 {
            let (s, c) = (f32::from(n) * 97.0 + 35.0).to_radians().sin_cos();
            self.twinkle(
                0.55 + 0.22 * f32::from(n),
                0.7,
                (c * 1.35, 0.7 + s * 1.5),
                0.27,
            );
        }
    }

    /// The star spins, stops, and shines.
    fn star(&mut self) {
        let (t, size) = (self.t, self.size);
        let spin = 720.0 * (1.0 - (1.0 - span(t, 0.0, 1.25)).powi(3));
        let grow = pop(t / 0.45) * self.end(1.85) * (1.0 + 0.12 * bump(t, 1.3, 0.2));
        let pose = Pose::at(0., 0.1, 0.).turned_z(-8.).turned_y(spin);
        self.add(
            Figure::Star,
            pose.scaled(1.35 * size * grow),
            0.55 * bump(t, 1.3, 0.22),
        );
        if let Some(age) = self.age(1.2, 0.75) {
            let from = (0., 0.1);
            let stars = Burst {
                figure: Figure::Star,
                count: 10,
                seed: 9,
                from,
                far: 2.7,
                size: 0.24,
            };
            self.burst(&stars, age);
        }
        for n in 0..5_u8 {
            let (s, c) = (f32::from(n) * 144.0 + 20.0).to_radians().sin_cos();
            self.twinkle(
                0.3 + 0.17 * f32::from(n),
                0.6,
                (c * 1.75, 0.1 + s * 1.9),
                0.2,
            );
        }
    }

    /// The face swells and shakes until steam comes out of its ears.
    fn angry(&mut self) {
        let (t, size) = (self.t, self.size);
        let rage = ease(span(t, 0.25, 1.2));
        let shake = 0.11 * rage * (t * 61.0).sin() * self.end(1.6);
        let grow = pop(t / 0.35) * (1.0 + 0.24 * rage) * self.end(1.85) * 1.05 * size;
        let pose = Pose::at(shake, 0.05, 0.)
            .turned_z(shake * 40.0)
            .turned_x(8.0 * rage);
        self.add(Figure::Angry, pose.scaled(grow), 0.25 * rage);
        for n in 0..14 {
            let Some(age) = self.age(0.75 + 0.06 * f32::from(n), 0.6) else {
                continue;
            };
            let ear = if n % 2 == 0 { -1.0 } else { 1.0 };
            let x = ear * (1.12 + 0.9 * age.sqrt()) * size;
            let y = (0.62 + (0.5 + 0.7 * chance(n, 1)) * age) * size;
            let puff = (0.13 + 0.2 * age) * (1.0 - ease(span(age, 0.45, 1.0))) * size;
            self.add(Figure::Puff, Pose::at(x, y, 0.).scaled(puff), 0.);
        }
    }

    /// The tail appears, and its tip strikes.
    fn zap(&mut self) {
        let (t, size) = (self.t, self.size);
        let grow = pop(t / 0.45) * self.end(1.85) * 1.12 * size;
        let sway = 7.0 * (t * 5.0).sin() * self.end(1.2);
        let turn = 14.0 * (t * 2.6).sin();
        let tail = Pose::at(0., -0.35 * size, 0.)
            .turned_y(turn)
            .turned_z(sway)
            .scaled(grow);
        self.add(Figure::Tail, tail, 0.);
        let path = tail_path();
        let tip = path[path.len() - 1];
        let strike = bump(t, 0.95, 0.12);
        let bolt = tail.moved(tip.x - 0.08, tip.y + 0.42, 0.08).turned_z(8.0);
        let large = 0.95 * pop((t - 0.35) / 0.35) * (1.0 + 0.55 * strike);
        self.add(Figure::Bolt, bolt.scaled(large), strike);
        if let Some(age) = self.age(0.92, 0.8) {
            let from = ((tip.x - 0.1) * size, (tip.y + 0.1) * size);
            let bolts = Burst {
                figure: Figure::Bolt,
                count: 9,
                seed: 5,
                from,
                far: 2.6,
                size: 0.27,
            };
            self.burst(&bolts, age);
        }
    }

    /// The face falls in, bounces twice and laughs.
    fn smile(&mut self) {
        let (t, size) = (self.t, self.size);
        let (high, squash) = bounce(t);
        let laugh = 0.05 * (t * 21.0).sin().abs() * span(t, 1.1, 1.2) * self.end(1.6);
        let y = -0.25 + high * 3.6 + laugh - 5.4 * ease(span(t, 1.75, SECONDS));
        let broad = 1.0 + squash;
        let pose = Pose::at(0., y, 0.)
            .turned_z(10.0 * (t * 4.2).sin() * self.end(1.4))
            .turned_x(-6.0)
            .sized(broad, 1.0 / (broad * broad), broad);
        self.add(Figure::Smile, pose.scaled(1.38 * size), 0.);
    }

    /// The hand rises, waves three times and is gone.
    fn bye(&mut self) {
        let (t, size) = (self.t, self.size);
        let calm = span(t, 0.3, 0.5) * (1.0 - span(t, 1.65, 1.85));
        let wave = 24.0 * ((t - 0.35) * 9.4).sin() * calm;
        let y = -1.25 * size - 5.0 * (1.0 - pop(t / 0.5) + ease(span(t, 1.75, SECONDS)));
        let pose = Pose::at(0., y, 0.).turned_z(wave).turned_y(-12.0);
        self.add(Figure::Hand, pose.scaled(1.4 * size), 0.);
    }

    /// Small figures fly away from one point in all directions. `age` goes from 0 to 1.
    fn burst(&mut self, burst: &Burst, age: f32) {
        let small = burst.size * (1.0 - ease(span(age, 0.4, 1.0))) * pop(age * 6.0);
        // They start a little away from their middle, so that they don't hide in the main figure.
        let gone = 0.34 + 0.66 * (1.0 - (1.0 - age).powi(3));
        for n in 0..burst.count {
            let place = f32::from(n) + 0.35 * chance(n, burst.seed);
            let angle = place / f32::from(burst.count) * TAU;
            let far = burst.far * self.size * (0.72 + 0.28 * chance(n, burst.seed + 7)) * gone;
            let (s, c) = angle.sin_cos();
            let pose = Pose::at(burst.from.0 + c * far, burst.from.1 + s * far, 0.4)
                .turned_z(angle.to_degrees() - 90.0)
                .turned_y(age * 260.0);
            self.add(burst.figure, pose.scaled(small), 0.35);
        }
    }

    /// A small star appears, turns and is gone.
    fn twinkle(&mut self, start: f32, long: f32, (x, y): (f32, f32), large: f32) {
        if let Some(age) = self.age(start, long) {
            let pose = Pose::at(x * self.size, y * self.size, 0.5).turned_z(age * 90.0);
            self.add(
                Figure::Star,
                pose.scaled(large * self.size * (age * PI).sin()),
                0.6,
            );
        }
    }
}

/// The height of a bouncing ball and how flat it is pressed.
fn bounce(t: f32) -> (f32, f32) {
    // Each flight: when it starts, how long it takes and how high it goes.
    const HOPS: [(f32, f32, f32); 3] = [(-0.36, 0.72, 1.5), (0.36, 0.44, 0.2), (0.8, 0.28, 0.07)];
    // Each landing: when, and how hard.
    const HITS: [(f32, f32); 3] = [(0.36, 0.3), (0.8, 0.13), (1.08, 0.06)];
    let high = HOPS.iter().map(|(start, long, top)| {
        let s = ((t - start) / long).clamp(0.0, 1.0);
        4.0 * top * s * (1.0 - s)
    });
    let squash = HITS.iter().map(|(at, hard)| hard * bump(t, *at, 0.09));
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

    #[test]
    fn every_splash_starts_and_ends_empty() {
        for splash in Splash::ALL {
            for wide in [2.7, 6.0, 10.0] {
                let visible = |t: f32| {
                    let seen = |actor: &Actor| {
                        let (low, high, size) = extent(actor);
                        (high > -TALL / 2.0 && low < TALL / 2.0 && size > 0.02).then_some(size)
                    };
                    scene(splash, t, wide)
                        .iter()
                        .filter_map(seen)
                        .fold(0.0, f32::max)
                };
                for t in [0.0, SECONDS - 0.001] {
                    let size = visible(t);
                    assert!(
                        size < 0.05,
                        "{splash:?} shows something of size {size} at {t}"
                    );
                }
                assert!(visible(1.0) > 0.4, "{splash:?} shows nothing in the middle");
            }
        }
    }

    #[test]
    fn nothing_leaves_the_world_of_numbers() {
        for splash in Splash::ALL {
            for step in 0..=220_u8 {
                for actor in scene(splash, f32::from(step) / 100.0, 3.0) {
                    assert!(
                        actor.pose.0.iter().all(|n| n.is_finite()),
                        "{splash:?} at {step}"
                    );
                }
            }
        }
    }
}

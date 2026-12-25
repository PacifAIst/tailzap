// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Moves every sound up or down.
//!
//! The sound goes into a ring and is read again faster or slower. So the reader comes too close to
//! the writer, or falls too far behind, and has to jump. It jumps by a whole number of periods of the
//! voice, to where the sound looks most like where it is, and fades from one place to the other. So
//! nobody hears the jump.

use crate::{long, samples};

/// How much sound the ring holds, in seconds. More than the reader ever falls behind.
const RING: f32 = 0.12;
/// The shortest and the longest jump. Between them is a period of every voice.
const JUMP: [f32; 2] = [0.003, 0.021];
/// How much sound is compared to find the best jump, and how long the fade takes.
const LOOK: f32 = 0.008;
const FADE: f32 = 0.007;

pub(crate) struct Shift {
    /// Its length is a power of two.
    ring: Vec<f32>,
    write: usize,
    /// How fast the reader is. 2 is an octave up.
    speed: f32,
    /// How far the reader is behind the writer.
    behind: f32,
    /// The place that is being left, while one fades into the other: how far behind it is, and how
    /// many samples of the fade are left.
    old: Option<(f32, usize)>,
    least: f32,
    jump: [usize; 2],
    look: usize,
    fade: usize,
    /// Which samples are enough for a rough comparison.
    rough: usize,
}

impl Shift {
    pub(crate) fn new(rate: f32, speed: f32) -> Self {
        let size = samples(RING, rate).next_power_of_two();
        let [look, fade] = [LOOK, FADE].map(|seconds| samples(seconds, rate));
        // The reader must not overtake the writer while it compares or fades.
        let least = long(look) + long(fade) * (speed - 1.0).max(0.0) + 4.0;
        // And a jump must win more than the fade loses.
        let [shortest, longest] = JUMP.map(|seconds| samples(seconds, rate));
        let shortest = shortest.max(whole(long(fade) * (speed - 1.0).abs() * 1.2));
        Self {
            ring: vec![0.0; size],
            write: 0,
            speed,
            behind: least,
            old: None,
            least,
            jump: [shortest, longest],
            look,
            fade,
            rough: samples(1.0 / 12_000.0, rate).max(1),
        }
    }

    pub(crate) fn next(&mut self, sample: f32) -> f32 {
        self.ring[self.write] = sample;
        self.write = (self.write + 1) & (self.ring.len() - 1);

        let mut out = self.at(self.behind);
        if let Some((behind, left)) = self.old {
            let share = long(left) / long(self.fade);
            // Rises and falls smoothly, and both shares add up to one.
            let share = share * share * (3.0 - 2.0 * share);
            out += (self.at(behind) - out) * share;
            self.old = (left > 1).then_some((behind + 1.0 - self.speed, left - 1));
        }
        self.behind += 1.0 - self.speed;
        if self.old.is_none() {
            let far = long(self.jump[1]);
            if self.speed > 1.0 && self.behind < self.least {
                self.jump(1.0);
            } else if self.speed < 1.0 && self.behind > self.least + far {
                self.jump(-1.0);
            }
        }
        out
    }

    /// Jumps back (1) or ahead (-1).
    fn jump(&mut self, way: f32) {
        // First roughly, with a few samples, and then exactly around the best place. The sound thread
        // has only a moment for this.
        let [shortest, longest] = self.jump;
        let rough = self.best(way, (shortest..=longest).step_by(self.rough), self.rough);
        let from = rough.saturating_sub(self.rough).max(shortest);
        let exact = self.best(way, from..=(rough + self.rough).min(longest), 2);
        self.old = Some((self.behind, self.fade));
        self.behind += way * long(exact);
    }

    /// The jump after which the sound is most alike, comparing only every `step`th sample. In silence,
    /// everything is alike, and the longest jump is the best one.
    fn best(&self, way: f32, jumps: impl Iterator<Item = usize>, step: usize) -> usize {
        let here = self.start(0.0);
        let all = |start: usize| {
            (0..self.look)
                .step_by(step)
                .map(move |n| self.ring[(start + n) & (self.ring.len() - 1)])
        };
        let mut best = (0.0, self.jump[1]);
        for far in jumps {
            let (mut both, mut there) = (0.0, 1e-9);
            for (a, b) in all(here).zip(all(self.start(way * long(far)))) {
                both += a * b;
                there += b * b;
            }
            // Among equals, the longer jump: then the next one comes later.
            let like = both / there.sqrt() * (1.0 + 0.02 * long(far) / long(self.jump[1]));
            if like > best.0 {
                best = (like, far);
            }
        }
        best.1
    }

    /// Where the reader would be in the ring, if it jumped by `far`.
    fn start(&self, far: f32) -> usize {
        self.write + 2 * self.ring.len() - whole(self.behind + far) - 1
    }

    /// The sound this far behind the writer, between two samples too.
    fn at(&self, behind: f32) -> f32 {
        let back = whole(behind);
        let share = 1.0 - (behind - long(back));
        let last = self.write + 2 * self.ring.len() - back;
        let [a, b, c, d] =
            [3, 2, 1, 0].map(|more| self.ring[(last - more) & (self.ring.len() - 1)]);
        // A curve through four samples.
        let (x, y, z) = (
            0.5 * (c - a),
            a - 2.5 * b + 2.0 * c - 0.5 * d,
            0.5 * (d - a) + 1.5 * (b - c),
        );
        ((z * share + y) * share + x) * share + b
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "never negative, and shorter than the ring"
)]
fn whole(behind: f32) -> usize {
    behind.max(0.0) as usize
}

// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Comes back from far away.

use crate::samples;

/// After how many seconds the sound comes back, and how much of it.
const NEAR: (f32, f32) = (0.17, 0.32);
const FAR: (f32, f32) = (0.31, 0.45);

pub(crate) struct Echo {
    ring: Vec<f32>,
    at: usize,
    near: usize,
    far: usize,
    /// Mountains swallow the high tones.
    dull: f32,
    dullness: f32,
}

impl Echo {
    pub(crate) fn new(rate: f32) -> Self {
        let [near, far] = [NEAR.0, FAR.0].map(|seconds| samples(seconds, rate).max(1));
        Self {
            ring: vec![0.0; far],
            at: 0,
            near,
            far,
            dull: 0.0,
            dullness: 1.0 - (-std::f32::consts::TAU * 2_600.0 / rate).exp(),
        }
    }

    pub(crate) fn next(&mut self, sample: f32) -> f32 {
        let near = self.ring[(self.at + self.far - self.near) % self.far];
        let far = self.ring[self.at];
        self.dull += (NEAR.1 * near + FAR.1 * far - self.dull) * self.dullness;
        self.ring[self.at] = sample + 0.55 * self.dull;
        self.at = (self.at + 1) % self.far;
        0.85 * sample + self.dull
    }
}

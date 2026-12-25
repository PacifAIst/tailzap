// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Says everything at the same pitch.
//!
//! A hundred times a second, this takes the last bit of sound apart, forgets when each of its tones
//! started, and puts them together so that all start at once. What was a vowel is still that vowel,
//! but now it is a pulse, and a hundred pulses a second make one steady tone.

use crate::fourier::Fourier;
use crate::{long, samples};

/// Pulses per second.
pub(crate) const PITCH: f32 = 100.0;

pub(crate) struct Robot {
    fourier: Fourier,
    window: Vec<f32>,
    /// The last sound, as a ring.
    heard: Vec<f32>,
    /// What is going to be said, as a ring. Every pulse is added to it.
    said: Vec<f32>,
    work: Vec<[f32; 2]>,
    at: usize,
    /// Samples between two pulses, and until the next one.
    every: usize,
    wait: usize,
}

impl Robot {
    pub(crate) fn new(rate: f32) -> Self {
        let every = samples(1.0 / PITCH, rate).max(1);
        let size = (every * 2).next_power_of_two();
        let window = (0..size).map(|n| {
            let turn = std::f32::consts::TAU * (long(n) + 0.5) / long(size);
            0.5 - 0.5 * turn.cos()
        });
        Self {
            fourier: Fourier::new(size),
            window: window.collect(),
            heard: vec![0.0; size],
            said: vec![0.0; size],
            work: vec![[0.0; 2]; size],
            at: 0,
            every,
            wait: every,
        }
    }

    pub(crate) fn next(&mut self, sample: f32) -> f32 {
        let size = self.heard.len();
        self.heard[self.at] = sample;
        let out = std::mem::take(&mut self.said[self.at]);
        self.at = (self.at + 1) % size;
        self.wait -= 1;
        if self.wait == 0 {
            self.wait = self.every;
            self.pulse();
        }
        out
    }

    fn pulse(&mut self) {
        let size = self.heard.len();
        for (n, (work, share)) in self.work.iter_mut().zip(&self.window).enumerate() {
            *work = [self.heard[(self.at + n) % size] * share, 0.0];
        }
        self.fourier.run(&mut self.work);
        for tone in &mut self.work {
            *tone = [tone[0].hypot(tone[1]), 0.0];
        }
        self.fourier.run(&mut self.work);
        // A pulse is short, and so less loud than a voice. This makes up for it.
        let times = 1.5 / long(size);
        for (n, share) in self.window.iter().enumerate() {
            // The pulse starts at the first number. Its middle belongs into the middle of the window.
            let [x, _] = self.work[(n + size / 2) % size];
            self.said[(self.at + n) % size] += x * share * times;
        }
    }
}

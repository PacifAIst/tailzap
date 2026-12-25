// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Cuts people out of the picture, so that something else can be behind them.

use tz_wire::face::MASK;

use crate::graph::Graph;

/// How many points along each side the network looks at, and how many the mask has.
const PIXELS: usize = MASK as usize;
/// How much of the last mask stays where the network has doubts, at 30 pictures a second. Without
/// this, edges flicker.
const KEEP: f32 = 0.6;
/// The answers of the network are between about -12 and 12. Beyond this, they mean "sure".
const MOST: f32 = 8.0;

/// Finds everything that belongs to a person.
pub struct Cutter {
    graph: Graph,
    /// From 0 for the background to 1 for a person.
    mask: Vec<f32>,
    /// What the answers of the network mean, from `-MOST` to `MOST`.
    meaning: Vec<f32>,
}

impl Cutter {
    /// Loads the network from its file.
    #[must_use]
    pub fn read(file: &[u8]) -> Option<Self> {
        let steps = 1_024_u16;
        let meaning = (0..=steps).map(|at| {
            let answer = (f32::from(at) / f32::from(steps) * 2.0 - 1.0) * MOST;
            1.0 / (1.0 + (-answer).exp())
        });
        Some(Self {
            graph: Graph::read(file)?,
            mask: Vec::new(),
            meaning: meaning.collect(),
        })
    }

    /// Looks at the whole picture, squeezed into a square of [`MASK`] by [`MASK`] points and given as
    /// red, green, blue and one unused byte for each. Returns the mask, with one byte for each point:
    /// 255 for a person. `seconds` have passed since the last picture.
    pub fn look(&mut self, rgba: &[u8], seconds: f32) -> Vec<u8> {
        let input = self.graph.input();
        for (y, row) in rgba.chunks_exact(4 * PIXELS).take(PIXELS).enumerate() {
            for (x, colors) in row.chunks_exact(4).enumerate() {
                for (to, color) in input.point_mut(x, y).iter_mut().zip(colors) {
                    *to = f32::from(*color) / 255.0;
                }
            }
        }
        let answers = self.graph.run();

        let keep = KEEP.powf(seconds.clamp(0.005, 0.5) * 30.0);
        let first = self.mask.is_empty();
        self.mask.resize(PIXELS * PIXELS, 0.0);
        let mut bytes = Vec::with_capacity(PIXELS * PIXELS);
        for (y, row) in self.mask.chunks_exact_mut(PIXELS).enumerate() {
            for (x, mask) in row.iter_mut().enumerate() {
                // Four answers side by side belong to four neighbours.
                let answer = answers.point(x / 2, y / 2)[y % 2 * 2 + x % 2];
                let new = self.meaning[place(answer, self.meaning.len() - 1)];
                let doubt = if first { 0.0 } else { 4.0 * new * (1.0 - new) };
                *mask = new + (*mask - new) * doubt * keep;
                bytes.push(byte(*mask));
            }
        }
        bytes
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "between 0 and `last`, which is small"
)]
fn place(answer: f32, last: usize) -> usize {
    ((answer / MOST).clamp(-1.0, 1.0).mul_add(0.5, 0.5) * last as f32 + 0.5) as usize
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "between 0 and 255"
)]
fn byte(share: f32) -> u8 {
    (share * 255.0 + 0.5) as u8
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    const PERSON: &[u8] = include_bytes!("../models/person.tflite");

    /// The same picture as in `vectors/face.py`.
    fn pattern() -> Vec<u8> {
        let points = (0..PIXELS * PIXELS).map(|at| (at % PIXELS, at / PIXELS));
        points
            .flat_map(|(x, y)| {
                [0, 1, 2, 3].map(|color| {
                    let value = x * 3 + y * 5 + color * 60 + (x * y) % 97;
                    value.to_le_bytes()[0]
                })
            })
            .collect()
    }

    #[test]
    fn the_network_answers_like_googles_own_engine() {
        let vectors = include_str!("../../../vectors/face.json");
        let vectors: Value = serde_json::from_str(vectors).unwrap();
        let mut cutter = Cutter::read(PERSON).unwrap();
        cutter.look(&pattern(), 0.03);
        let answers = cutter.graph.run();
        let theirs = vectors["person"].as_object().unwrap();
        assert!(theirs.len() > 100);
        for (at, answer) in theirs {
            let at: usize = at.parse().unwrap();
            let (x, y) = (at % PIXELS, at / PIXELS);
            let ours = answers.point(x / 2, y / 2)[y % 2 * 2 + x % 2];
            let answer = answer.as_f64().unwrap();
            assert!(
                (f64::from(ours) - answer).abs() < 0.001 + answer.abs() / 100_000.0,
                "{ours} is not {answer}, at {x}, {y}"
            );
        }
    }

    #[test]
    fn nobody_is_cut_out_of_an_empty_wall() {
        let mut cutter = Cutter::read(PERSON).unwrap();
        let mask = cutter.look(&vec![200; PIXELS * PIXELS * 4], 0.03);
        let people = mask.iter().filter(|share| **share > 127).count();
        assert!(people < 2_000, "{people} points");
    }
}

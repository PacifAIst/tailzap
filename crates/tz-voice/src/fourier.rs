// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Takes sound apart into its frequencies, and puts it together again.

use std::f32::consts::TAU;

/// The transform for one length, which is a power of two.
pub(crate) struct Fourier {
    /// Cosine and sine of the steps around the circle.
    circle: Vec<[f32; 2]>,
}

impl Fourier {
    pub(crate) fn new(size: usize) -> Self {
        let step = TAU / crate::long(size);
        let circle = (0..size / 2).map(|n| {
            let (s, c) = (step * crate::long(n)).sin_cos();
            [c, s]
        });
        Self {
            circle: circle.collect(),
        }
    }

    /// Changes numbers with a real and an imaginary part in place. Doing it twice gives the numbers
    /// back in reverse order, `size` times as large.
    pub(crate) fn run(&self, data: &mut [[f32; 2]]) {
        let size = data.len();
        let bits = size.trailing_zeros();
        for n in 0..size {
            let other = n.reverse_bits() >> (usize::BITS - bits);
            if other > n {
                data.swap(n, other);
            }
        }
        let mut half = 1;
        while half < size {
            let step = size / (2 * half);
            for start in (0..size).step_by(2 * half) {
                for n in 0..half {
                    let [c, s] = self.circle[n * step];
                    let [x, y] = data[start + n + half];
                    let (x, y) = (x * c + y * s, y * c - x * s);
                    let [a, b] = data[start + n];
                    data[start + n] = [a + x, b + y];
                    data[start + n + half] = [a - x, b - y];
                }
            }
            half *= 2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_has_one_frequency_and_comes_back() {
        let size = 64;
        let fourier = Fourier::new(size);
        let tone: Vec<[f32; 2]> = (0..size)
            .map(|n| [(TAU * 5.0 * crate::long(n) / 64.0).cos(), 0.0])
            .collect();
        let mut data = tone.clone();
        fourier.run(&mut data);
        for (at, [x, y]) in data.iter().enumerate() {
            let much = if at == 5 || at == 59 { 32.0 } else { 0.0 };
            assert!((x.hypot(*y) - much).abs() < 0.001, "{at}: {x} {y}");
        }
        fourier.run(&mut data);
        for (n, [x, _]) in tone.iter().enumerate() {
            assert!((data[(size - n) % size][0] / 64.0 - x).abs() < 0.001);
        }
    }
}

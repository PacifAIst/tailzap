// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

//! Takes the trembling out of measured numbers.

/// The "one euro filter" of Casiez, Roussel and Vogel (2012): calm while something stands still, and
/// quick when it moves, so that nothing lags behind.
pub(crate) struct Smooth<const N: usize> {
    /// Changes slower than this pass while nothing moves, in hertz.
    calm: f32,
    /// How much quicker it gets with speed.
    quick: f32,
    last: Option<([f32; N], [f32; N])>,
}

/// How much a new number counts if changes up to `limit` should pass.
fn share(limit: f32, seconds: f32) -> f32 {
    let time = std::f32::consts::TAU * limit * seconds;
    time / (time + 1.0)
}

impl<const N: usize> Smooth<N> {
    pub(crate) const fn new(calm: f32, quick: f32) -> Self {
        Self {
            calm,
            quick,
            last: None,
        }
    }

    /// Starts anew with the next numbers.
    pub(crate) fn forget(&mut self) {
        self.last = None;
    }

    pub(crate) fn next(&mut self, new: [f32; N], seconds: f32) -> [f32; N] {
        let Some((old, speed)) = self.last else {
            self.last = Some((new, [0.0; N]));
            return new;
        };
        let much = share(4.0, seconds);
        let speed: [f32; N] =
            std::array::from_fn(|n| speed[n] + much * ((new[n] - old[n]) / seconds - speed[n]));
        let fast = speed.iter().map(|s| s * s).sum::<f32>().sqrt();
        let much = share(self.calm + self.quick * fast, seconds);
        let new = std::array::from_fn(|n| old[n] + much * (new[n] - old[n]));
        self.last = Some((new, speed));
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stands_still_calmly_and_follows_quickly() {
        let mut filter = Smooth::<1>::new(1.0, 0.5);
        // Trembles by 1 around 0.
        let still: Vec<f32> = (0..90)
            .map(|n| filter.next([if n % 2 == 0 { 1.0 } else { -1.0 }], 1.0 / 30.0)[0])
            .skip(30)
            .collect();
        assert!(still.iter().all(|value| value.abs() < 0.75), "{still:?}");
        // Moves by 60 per second.
        filter.forget();
        let moving = (0..30_u8).map(|n| {
            (
                f32::from(n) * 2.0,
                filter.next([f32::from(n) * 2.0], 1.0 / 30.0)[0],
            )
        });
        let late: Vec<f32> = moving.skip(10).map(|(real, seen)| real - seen).collect();
        assert!(late.iter().all(|value| value.abs() < 0.5), "{late:?}");
    }
}

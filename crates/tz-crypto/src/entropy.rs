// Copyright (C) 2026 Manuel Herrador Muñoz
// SPDX-License-Identifier: AGPL-3.0-only

/// A source of random bytes. Tests use a fixed one, so results can be repeated.
pub trait Entropy {
    /// Fills `out` with random bytes.
    fn fill(&mut self, out: &mut [u8]);
}

/// The random numbers of the operating system or the browser.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemEntropy;

impl Entropy for SystemEntropy {
    /// # Panics
    ///
    /// Panics if the system can't give secure random numbers. Going on without them would be worse.
    fn fill(&mut self, out: &mut [u8]) {
        getrandom::fill(out).expect("the system has no secure random numbers");
    }
}

/// Fresh random bytes as an array.
pub(crate) fn random<const N: usize>(rng: &mut dyn Entropy) -> zeroize::Zeroizing<[u8; N]> {
    let mut out = zeroize::Zeroizing::new([0; N]);
    rng.fill(out.as_mut_slice());
    out
}
